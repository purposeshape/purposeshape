"""
executor_harness.py — the runner the executor members drive (S18 ε, task 9101;
PRD docs/prds/v0_6/verify-structured-plan-and-role-table.md §5 B6, D10):
verify runs that execute their plans, in the shared clone, on a stub farm.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it,
and the members import it via the sys.path idiom. It builds on
scope_record_harness's shared clone and runner and verify_scenarios's stub
helpers rather than keeping copies of its own.

run_both runs a scenario through the scripts/verify.sh shim as an executable, then
`/usr/bin/python3 -I -B scripts/verify.py`, in the shared clone. Each side gets its own scratch root,
so a ledger or TMPDIR one side writes is never the other's input: the root
holds a private TMPDIR, semaphore lock, ledger dir, sweep ledger, PSI
dispatch file, stub log, stub env file and every --confirm-failed path (the
log, the JUnit report, each profile's manifest and sidecar, the gui
vitest record and its event stream, the confirm's outcome record and the
detect record a recording test run leaves). Inputs both sides
read (a pressure file, a recorded manifest) come from the scenario's setup,
under one directory shared by both sides. verify.py alone runs through run_py
the same way; with merged=True a side's two streams are one capture, as
dark-factory's confirm consumer reads them. run_lane runs the clone's
scripts/run-offline-deep.sh the same way, executed from the clone's root as
dark-factory spawns the offline lane. launch starts one side and
returns the running process, for a test that must signal it or know its pid;
await_handshake reads the `<pid> <sid> <pgid>` a stub blocked on a FIFO wrote,
and session_members finds what is left of a session; await_stderr_line
reads a running side's stderr up to a line it names. Admission stays off unless a scenario turns it on, both jobserver FIFO
knobs point at a non-FIFO, and the nextest probe never sleeps. hold_slot
holds a lock's one test-run slot from outside, for contention.

ConfirmFile names each profile's two confirm files, the manifest and the
sidecar: the knob naming one and where a run under a root keeps it.
plant_recording writes one profile's manifest and sidecar in the inputs, as
a recording run leaves them. confirm_state is the setup of a --confirm-failed
run: a planted recording of one profile (debug unless named) and a nextest
stub reporting two failures (nextest_reports_two_failures, one report of
nextest_reports, which plants any report and exit status). combined runs
several setups as one. outcome_record is the confirm's outcome record on
HEAD's tree, and answer_of its stdout. nextest_reports_red_in reports those two
failures in one profile's pass alone, and an all-pass report, or a failed
build, in the other's. nextest_reports_per_pass plants, in every pass, an
all-pass report of that pass's own testcase count (junit_of).
freshness_check_fails reds the postflight tree-sitter freshness check alone.

Every outcome is normalised: pids, the side's scratch root, generated temp
names, timestamps and the seconds a slot acquire waited are replaced by
placeholders.

A scenario that executes steps runs on the stub farm (stubbed()): PATH is a
stub directory, then /usr/bin and /bin, and HOME has no ~/.cargo/env. Every
stub is driven by STUB_* knobs (see _stub_body), and apply_overlay replaces
each repo script an executed step runs with the same kind of stub (for a
script the step launches under python3, a Python file that execs it), so no
executed step does real work or changes the clone another run reads.
"""

import contextlib
import json
import os
import re
import select
import shlex
import signal
import subprocess
import sys
import tempfile
from collections.abc import Callable, Iterable, Iterator, Mapping
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field, replace
from enum import Enum
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from scope_record_harness import (  # noqa: E402,F401
    HANG_GUARD_SECS,
    Clone,
    Outcome,
    base_env,
    run_command,
    the_clone,
)
from verify_scenarios import JOBSERVER_FIFO_KNOBS, SYSTEM_BIN_DIRS, write_stub  # noqa: E402

REPO_ROOT = INFRA_DIR.parents[1]
PYTHON = "/usr/bin/python3"
SEMAPHORE_LIB = "scripts/lib_test_semaphore.sh"
RELEASE_ARTIFACTS = ("target/release/reify-audit",)
CONCURRENT_SCENARIOS = 8
SIDES = ("shim", "py")
LANE = "lane"
LANE_SCRIPT = "scripts/run-offline-deep.sh"
PROFILES = ("debug", "release")
BUILD_FAILED = 101
ADMISSION_OFF = {"REIFY_PSI_GATE_DISABLE": "1", "REIFY_COMPILE_GATE_DISABLE": "1"}
STUB_PROGRAMS = ("cargo", "npm", "npx", "sccache")
NODE_RUNNER = "scripts/gui-vitest-run.sh"
FRESHNESS_SCRIPT = "scripts/tree-sitter-freshness.sh"
# Run for real, never stubbed: all it does is start the infra script after its `--`, which is a stub itself.
UNIT_RUNNER = "scripts/run-test-unit.sh"
PLANNING_INPUTS = frozenset(
    {
        "scripts/verify.sh",
        "scripts/gen-nextest-config.sh",
        "scripts/verify-ledger.py",
        "scripts/confirm-failed-manifest.sh",
        "scripts/cpu-admit.sh",
        "scripts/vitest-confirm-record.py",
    }
)
_LIB_NAME = re.compile(r"(^lib_.*|.*-lib)\.sh$")
SWEEP_LEDGER = "background-sweeps.jsonl"
LEDGER_DIR = "verify-ledger"
STUB_ENV_FILE = "stub-env.log"
CONFIRM_LOG = "confirm.log"
CONFIRM_JUNIT = "junit/reify-confirm.xml"
GUI_RECORD = "confirm-record-gui.json"
GUI_EVENTS = "confirm-events-gui.jsonl"
CONFIRM_OUTCOME = "confirm-outcome.json"
DETECT_RECORD = "confirm-detect.json"

Setup = Callable[[Path], Mapping[str, str | None] | None]


class ConfirmFile(Enum):
    """The two files a recording run writes for each profile, by the extension each carries: the manifest
    of the ids its pass saw fail and the sidecar pinning the tree it ran on."""

    MANIFEST = "txt"
    SIDECAR = "json"

    def knob(self, profile: str) -> str:
        """The REIFY_VERIFY_CONFIRM_* knob naming this file of `profile`."""
        return f"REIFY_VERIFY_CONFIRM_{self.name}_{profile.upper()}"

    def under(self, root: Path, profile: str) -> Path:
        """This file of `profile`, where a run under `root` keeps it."""
        return root / f"confirm-{self.name.lower()}-{profile}.{self.value}"


@dataclass(frozen=True)
class Scenario:
    """One verify invocation both sides execute.

    env: overrides of the scenario env; a None value unsets that variable.
    setup: called with the inputs directory both sides share, before either
    side runs; may return more env overrides (e.g. the path of a file it wrote).
    cwd: the directory both sides run from, relative to the clone root.
    """

    label: str
    argv: tuple[str, ...]
    env: Mapping[str, str | None] = field(default_factory=dict)
    setup: Setup | None = None
    cwd: str | None = None


@dataclass(frozen=True)
class Side:
    """One side's run: its outcome, normalised, the scratch root it wrote under and the shared inputs."""

    outcome: Outcome
    root: Path
    inputs: Path

    @property
    def sweep_ledger(self) -> Path:
        """The REIFY_BACKGROUND_SWEEP_LEDGER this side's run appended to."""
        return self.root / SWEEP_LEDGER

    @property
    def run_ledger(self) -> Path:
        """The verify-runs.jsonl under this side's REIFY_VERIFY_LEDGER_DIR."""
        return self.root / LEDGER_DIR / "verify-runs.jsonl"

    @property
    def stub_env(self) -> Path:
        """The STUB_ENV_FILE this side's stubs append to, unless the scenario names another."""
        return self.root / STUB_ENV_FILE

    @property
    def confirm_log(self) -> Path:
        """The REIFY_VERIFY_CONFIRM_LOG this side's --confirm-failed run wrote."""
        return self.root / CONFIRM_LOG

    def confirm_manifest(self, profile: str) -> Path:
        """The confirm manifest this side's recording run wrote for `profile`, unless the scenario names another."""
        return ConfirmFile.MANIFEST.under(self.root, profile)

    def confirm_sidecar(self, profile: str) -> Path:
        """The sidecar this side's recording run wrote beside `profile`'s manifest, unless the scenario names another."""
        return ConfirmFile.SIDECAR.under(self.root, profile)

    @property
    def gui_record(self) -> Path:
        """The REIFY_VERIFY_CONFIRM_RECORD_GUI this side's recording run wrote, unless the scenario names another."""
        return self.root / GUI_RECORD

    @property
    def confirm_outcome(self) -> Path:
        """The REIFY_VERIFY_CONFIRM_OUTCOME this side's --confirm-failed run wrote, unless the scenario names another."""
        return self.root / CONFIRM_OUTCOME

    @property
    def detect_record(self) -> Path:
        """The REIFY_VERIFY_CONFIRM_DETECT_RECORD this side's recording run wrote, unless the scenario names another."""
        return self.root / DETECT_RECORD


@dataclass(frozen=True)
class Pair:
    shim: Side
    py: Side


def scenario_env(root: Path, overrides: Mapping[str, str | None]) -> dict:
    """The env one side runs under: every write path private to `root`, then `overrides`."""
    tmpdir = root / "tmp"
    tmpdir.mkdir(parents=True, exist_ok=True)
    unpinned = root / "no-jobserver-fifo"
    env = base_env(
        TMPDIR=str(tmpdir),
        REIFY_TEST_SEMAPHORE_LOCK=str(root / "test-semaphore.lock"),
        REIFY_VERIFY_LEDGER_DIR=str(root / LEDGER_DIR),
        REIFY_BACKGROUND_SWEEP_LEDGER=str(root / SWEEP_LEDGER),
        REIFY_PSI_GATE_DISPATCH_FILE=str(root / "psi-dispatch"),
        STUB_LOG=str(root / "stub.log"),
        STUB_ENV_FILE=str(root / STUB_ENV_FILE),
        REIFY_NEXTEST_PROBE_RETRY_SLEEP="0",
        REIFY_VERIFY_CONFIRM_LOG=str(root / CONFIRM_LOG),
        REIFY_VERIFY_CONFIRM_JUNIT=str(root / CONFIRM_JUNIT),
        **{kind.knob(profile): str(kind.under(root, profile)) for kind in ConfirmFile for profile in PROFILES},
        REIFY_VERIFY_CONFIRM_RECORD_GUI=str(root / GUI_RECORD),
        REIFY_VERIFY_CONFIRM_EVENTS_GUI=str(root / GUI_EVENTS),
        REIFY_VERIFY_CONFIRM_OUTCOME=str(root / CONFIRM_OUTCOME),
        REIFY_VERIFY_CONFIRM_DETECT_RECORD=str(root / DETECT_RECORD),
        **ADMISSION_OFF,
        **{knob: str(unpinned / knob.lower()) for knob in JOBSERVER_FIFO_KNOBS},
    )
    for name, value in overrides.items():
        if value is None:
            env.pop(name, None)
        else:
            env[name] = value
    return env


def _command(side: str, clone: Clone, cwd: Path, argv: tuple[str, ...]) -> list[str]:
    """The side's command line, its script named relative to `cwd`; the shim and the lane script are
    executed, as dark-factory does."""
    if side == "shim":
        return [os.path.join(".", os.path.relpath(clone.root / "scripts" / "verify.sh", cwd)), *argv]
    if side == LANE:
        return [os.path.join(".", os.path.relpath(clone.root / LANE_SCRIPT, cwd)), *argv]
    return [PYTHON, "-I", "-B", os.path.relpath(clone.root / "scripts" / "verify.py", cwd), *argv]


def _cwd(clone: Clone, scenario: Scenario) -> Path:
    return clone.root / scenario.cwd if scenario.cwd else clone.root


def run_merged(cmd: list[str], env: Mapping[str, str], cwd: Path) -> Outcome:
    """run_command with stderr joined to stdout in one capture: the outcome's stdout, its stderr ''."""
    proc = subprocess.run(
        cmd,
        cwd=cwd,
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        timeout=HANG_GUARD_SECS,
    )
    return Outcome(proc.returncode, proc.stdout.decode("utf-8"), "")


def _run_side(clone: Clone, scenario: Scenario, side: str, scratch: Path, overrides, merged: bool = False) -> Side:
    root = scratch / side
    env = scenario_env(root, overrides)
    cwd = _cwd(clone, scenario)
    capture = run_merged if merged else run_command
    raw = capture(_command(side, clone, cwd, scenario.argv), env, cwd)
    return Side(normalised(raw, root), root, scratch / "inputs")


def _set_up(scenario: Scenario, scratch: Path) -> dict:
    """Create `scratch`'s shared inputs dir, run the scenario's setup in it; the env overrides."""
    inputs = scratch / "inputs"
    inputs.mkdir()
    overrides = dict(scenario.env)
    if scenario.setup is not None:
        overrides.update(scenario.setup(inputs) or {})
    return overrides


def _run_sides(scenario: Scenario, sides: tuple[str, ...], clone: Clone, keep, merged: bool = False) -> tuple[Side, ...]:
    """Run `scenario` once per side, in order, under one scratch dir deleted on return.

    `keep`, when given, is called with the sides first, while their files are
    still on disk. `merged` joins each side's stderr to its stdout.
    """
    with tempfile.TemporaryDirectory(prefix="executor-run-") as scratch_name:
        scratch = Path(scratch_name)
        overrides = _set_up(scenario, scratch)
        ran = tuple(_run_side(clone, scenario, side, scratch, overrides, merged) for side in sides)
        if keep is not None:
            keep(*ran)
        return ran


def run_both(scenario: Scenario, clone: Clone | None = None, keep: Callable[[Pair], None] | None = None) -> Pair:
    """Run `scenario` through the verify.sh shim, then verify.py, in the shared clone.

    Both scratch roots are deleted on return; `keep`, when given, is called
    with the pair first, while each side's files are still on disk.
    """
    clone = the_clone() if clone is None else clone
    on_disk = None if keep is None else (lambda shim, py: keep(Pair(shim, py)))
    return Pair(*_run_sides(scenario, SIDES, clone, on_disk))


def run_py(
    scenario: Scenario, clone: Clone | None = None, keep: Callable[[Side], None] | None = None, merged: bool = False
) -> Side:
    """Run `scenario` through verify.py alone, in the shared clone; `keep` as run_both's.

    With `merged`, the outcome's stdout is both streams in one capture, and its stderr is ''.
    """
    clone = the_clone() if clone is None else clone
    (side,) = _run_sides(scenario, ("py",), clone, keep, merged)
    return side


def run_lane(
    scenario: Scenario, clone: Clone | None = None, keep: Callable[[Side], None] | None = None, merged: bool = False
) -> Side:
    """Run `scenario` through the clone's LANE_SCRIPT, its argv the script's own; `keep` and `merged` as run_py's.

    The script sets the offline role itself, so the scenario need not.
    """
    clone = the_clone() if clone is None else clone
    (side,) = _run_sides(scenario, (LANE,), clone, keep, merged)
    return side


@dataclass(frozen=True)
class Launched:
    """verify.py started on a scenario and not yet waited for: fds 1-2 are pipes, and it leads its own session."""

    proc: subprocess.Popen
    root: Path
    inputs: Path

    def finish(self) -> Outcome:
        """Drain both streams to EOF and reap; the outcome, normalised."""
        stdout, stderr = self.proc.communicate(timeout=HANG_GUARD_SECS)
        raw = Outcome(self.proc.returncode, stdout.decode("utf-8"), stderr.decode("utf-8"))
        return normalised(raw, self.root)

    def close(self):
        """SIGKILL it if it still runs, reap it and close its pipes, reading neither."""
        if self.proc.poll() is None:
            self.proc.kill()
        self.proc.wait()
        self.proc.stdout.close()
        self.proc.stderr.close()


def launch(
    scenario: Scenario, scratch: Path, side: str = "py", clone: Clone | None = None, stdin=subprocess.DEVNULL
) -> Launched:
    """Start one side on `scenario` as run_both would run it, under `scratch`, which the caller owns.

    `stdin` is verify's stdin: /dev/null unless the caller gives a file or fd.
    """
    clone = the_clone() if clone is None else clone
    overrides = _set_up(scenario, scratch)
    root = scratch / side
    cwd = _cwd(clone, scenario)
    proc = subprocess.Popen(
        _command(side, clone, cwd, scenario.argv),
        cwd=cwd,
        env=scenario_env(root, overrides),
        stdin=stdin,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        start_new_session=True,
    )
    return Launched(proc, root, scratch / "inputs")


@dataclass(frozen=True)
class Handshake:
    """What a stub blocked on its FIFO knob wrote: its pid, session and process group."""

    pid: int
    sid: int
    pgid: int


def open_fifo(path: Path) -> int:
    """Make a FIFO at `path`; a non-blocking read end of it, which the caller closes.

    Holding the read end lets a stub's write open without blocking. A stub
    then blocks reopening the FIFO to read until something writes to it.
    """
    os.mkfifo(path)
    return os.open(path, os.O_RDONLY | os.O_NONBLOCK)


def await_readable(fd: int, what: str, also: int | None = None):
    """Block until `fd` is readable; fail if `also` (a pidfd) becomes readable first, or after the hang guard."""
    poller = select.poll()
    poller.register(fd, select.POLLIN)
    if also is not None:
        poller.register(also, select.POLLIN)
    ready = dict(poller.poll(HANG_GUARD_SECS * 1000))
    if fd not in ready:
        raise AssertionError(f"{what}: {'the run ended first' if ready else 'hang guard expired'}")


def await_stderr_line(launched: Launched, prefix: str) -> str:
    """The first line of `launched`'s stderr that starts with `prefix`, read as it streams; fails if
    verify's stderr ends first, or after the hang guard. What this reads is not in finish()'s outcome."""
    fd = launched.proc.stderr.fileno()
    read = b""
    while True:
        complete = read.decode("utf-8", errors="replace").split("\n")[:-1]
        found = next((line for line in complete if line.startswith(prefix)), None)
        if found is not None:
            return found
        await_readable(fd, f"a stderr line starting {prefix!r}")
        chunk = os.read(fd, 65536)
        if not chunk:
            raise AssertionError(f"verify's stderr ended before a line starting {prefix!r}:\n{read.decode()}")
        read += chunk


def await_handshake(reader: int, launched: Launched, what: str) -> Handshake:
    """The handshake a stub writes to the FIFO `reader` reads; fails if `launched` ends first."""
    verify = os.pidfd_open(launched.proc.pid)
    try:
        await_readable(reader, what, also=verify)
    finally:
        os.close(verify)
    return Handshake(*map(int, os.read(reader, 4096).split()))


def proc_stat(pid: int) -> tuple[str, int, int, int] | None:
    """(state, ppid, pgrp, session) from /proc/<pid>/stat; None once it is gone.

    The fields are read past comm's last `)`, since comm may hold one.
    """
    try:
        stat = Path("/proc", str(pid), "stat").read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    state, ppid, pgrp, session = stat[stat.rindex(")") + 2:].split()[:4]
    return state, int(ppid), int(pgrp), int(session)


def session_members(sid: int) -> list[int]:
    """The live (not zombie) pids whose session is `sid`."""
    members = []
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        stat = proc_stat(int(entry))
        if stat is not None and stat[3] == sid and stat[0] != "Z":
            members.append(int(entry))
    return members


def child_of(ancestor: int, pid: int) -> int:
    """The child of `ancestor` that `pid` descends from (or is)."""
    while True:
        stat = proc_stat(pid)
        if stat is None or stat[1] in (0, 1):
            raise AssertionError(f"premise: {pid} descends from {ancestor}")
        if stat[1] == ancestor:
            return pid
        pid = stat[1]


def kill_pids(pids):
    """SIGKILL each pid; one already gone is skipped."""
    for pid in pids:
        with contextlib.suppress(ProcessLookupError, PermissionError):
            os.kill(pid, signal.SIGKILL)


@contextlib.contextmanager
def hold_slot(lock: Path) -> Iterator[subprocess.Popen]:
    """A contender `bash scripts/lib_test_semaphore.sh --hold`, of the real tree, holding `lock`'s one slot.

    Entered once the contender prints `held`; it is SIGKILLed on exit.
    """
    env = base_env(DF_VERIFY_ROLE="task", REIFY_TEST_SEMAPHORE_LOCK=str(lock))
    contender = subprocess.Popen(
        ["bash", str(REPO_ROOT / SEMAPHORE_LIB), "--hold"],
        env=env,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    )
    try:
        if contender.stdout.readline() != b"held\n":
            raise AssertionError(f"premise: the contender holds {lock}")
        yield contender
    finally:
        contender.kill()
        contender.wait()
        contender.stdin.close()
        contender.stdout.close()


def plant_release_artifacts(clone: Clone | None = None):
    """Create, empty, each release artifact a plan asserts after its (stubbed) pre-build; clone.reset() removes them."""
    clone = the_clone() if clone is None else clone
    for path in RELEASE_ARTIFACTS:
        (clone.root / path).parent.mkdir(parents=True, exist_ok=True)
        (clone.root / path).touch()


def run_many_py(
    scenarios, inspect: Callable[[Side], object], clone: Clone | None = None, merged: bool = False
) -> list[tuple[Side, object]]:
    """run_py over independent scenarios, concurrently: each Side, with what `inspect` read
    from its files while they were still on disk; `merged` as run_py's."""
    scenarios = list(scenarios)
    clone = the_clone() if clone is None else clone

    def one(scenario):
        seen = []
        side = run_py(scenario, clone, lambda ran: seen.append(inspect(ran)), merged)
        return side, seen[0]

    with ThreadPoolExecutor(max_workers=CONCURRENT_SCENARIOS) as pool:
        return list(pool.map(one, scenarios))


_PID = re.compile(r"\bpid=[0-9]+")
_EVENT_ROW = re.compile(r"^[0-9]+ [0-9]+ (ACQUIRE|RELEASE)\b", re.MULTILINE)
_TEMP_NAMES = (
    (re.compile(r"reify-nextest-occt\.[A-Za-z0-9_]+"), "reify-nextest-occt.<tmp>"),
    (re.compile(r"reify-verify-journal\.[A-Za-z0-9_]+"), "reify-verify-journal.<tmp>"),
)
_ISO_TIME = re.compile(r"\b[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(\.[0-9]+)?(Z|[+-][0-9]{2}:?[0-9]{2})?")
_EPOCH = re.compile(r"\b1[0-9]{9}(?:[0-9]{9}|\.[0-9]+)?\b")
_SLOT_WAIT = re.compile(r"(acquired test slot \(slot [0-9]+/[0-9]+\) after )[0-9]+s")


def normalise_text(text: str, root: Path | None = None) -> str:
    """`text` with pids, `root`, generated temp names, timestamps and slot waits replaced by placeholders."""
    if root is not None:
        text = text.replace(str(root), "<scratch>")
    text = _PID.sub("pid=<pid>", text)
    text = _EVENT_ROW.sub(lambda m: f"<ns> <pid> {m.group(1)}", text)
    for pattern, placeholder in _TEMP_NAMES:
        text = pattern.sub(placeholder, text)
    text = _ISO_TIME.sub("<iso-time>", text)
    text = _SLOT_WAIT.sub(r"\g<1><secs>s", text)
    return _EPOCH.sub("<epoch>", text)


def normalised(outcome: Outcome, root: Path | None = None) -> Outcome:
    return Outcome(
        outcome.returncode, normalise_text(outcome.stdout, root), normalise_text(outcome.stderr, root)
    )


def _stub_body(label: str, key: str) -> str:
    """A stub that logs, then exits as its STUB_<key>_* knobs say.

    STUB_LOG: append `<label> <argv>` to this file.
    STUB_ANNOUNCE: write `stub: <label> <argv>` to stderr.
    STUB_ENV_FILE / STUB_ENV_NAMES: append `<label> NAME=value` (or
    `<label> NAME unset`) for each name. One call's lines are one append, so
    the stubs of steps that run at once never mix theirs.
    STUB_<key>_EXEC: exec this program with the stub's argv, before the
    knobs below.
    STUB_<key>_STDIN_FILE: read one line of stdin, then append `<label>
    stdin=data` or `<label> stdin=eof` to this file.
    STUB_<key>_IGNORE_TERM: ignore SIGTERM from here on, so only a KILL ends a
    stub blocked below.
    STUB_<key>_FIFO: write `<pid> <sid> <pgid>` to this FIFO, then block
    reading a line back from it.
    STUB_<key>_SIGNAL: kill itself with this signal.
    STUB_<key>_RC: exit with this status (default 0).
    `key` is shell text, so a stub can compute it from its argv.
    """
    return (
        f"label={shlex.quote(label)}\n"
        f"key={key}\n"
        '[ -z "${STUB_LOG:-}" ] || printf \'%s %s\\n\' "$label" "$*" >> "$STUB_LOG"\n'
        '[ -z "${STUB_ANNOUNCE:-}" ] || printf \'stub: %s %s\\n\' "$label" "$*" >&2\n'
        'if [ -n "${STUB_ENV_FILE:-}" ]; then\n'
        "    _record=$(for _name in ${STUB_ENV_NAMES:-}; do\n"
        '        if _value=$(printenv "$_name"); then\n'
        '            printf \'%s %s=%s\\n\' "$label" "$_name" "$_value"\n'
        "        else\n"
        '            printf \'%s %s unset\\n\' "$label" "$_name"\n'
        "        fi\n"
        "    done)\n"
        '    [ -z "$_record" ] || printf \'%s\\n\' "$_record" >> "$STUB_ENV_FILE"\n'
        "fi\n"
        'eval "_exec=\\${STUB_${key}_EXEC:-}"\n'
        '[ -z "$_exec" ] || exec "$_exec" "$@"\n'
        'eval "_stdin_file=\\${STUB_${key}_STDIN_FILE:-}"\n'
        'if [ -n "$_stdin_file" ]; then\n'
        "    if IFS= read -r _line; then _seen=data; else _seen=eof; fi\n"
        '    printf \'%s stdin=%s\\n\' "$label" "$_seen" >> "$_stdin_file"\n'
        "fi\n"
        'eval "_ignore_term=\\${STUB_${key}_IGNORE_TERM:-}"\n'
        "[ -z \"$_ignore_term\" ] || trap '' TERM\n"
        'eval "_fifo=\\${STUB_${key}_FIFO:-}"\n'
        'if [ -n "$_fifo" ]; then\n'
        "    set -- $(sed 's/^.*) //' /proc/$$/stat)\n"
        '    printf \'%s %s %s\\n\' "$$" "$4" "$3" > "$_fifo"\n'
        '    read -r _ < "$_fifo" || true\n'
        "fi\n"
        'eval "_signal=\\${STUB_${key}_SIGNAL:-}"\n'
        '[ -z "$_signal" ] || kill -s "$_signal" $$\n'
        'eval "exit \\${STUB_${key}_RC:-0}"\n'
    )


_CARGO_PROBE = 'if [ "${1:-}" = nextest ] && [ "${2:-}" = --version ]; then exit 0; fi\n'
# A Rust test pass is eight steps (task 12926; the describe steps task 12928; the two calls task 12929): naming
# (NAMING_SCRIPT), describe begin (DESCRIBE_SCRIPT begin), the begin call (verify's own process, silent with no
# DF_VERIFY_UNITS), build (BUILD_SCRIPT, which drives `cargo nextest list --list-type binaries-only` itself),
# listing (`cargo nextest list …`), describe open (DESCRIBE_SCRIPT open), the open call (as the begin call) and
# run (`cargo nextest run …`). The three scripts run as overlay stubs, so a pass's build is
# driven by tool_knob(BUILD_SCRIPT, …), and a describe stub logs its argv and exits 0. The cargo stub
# keys a listing as NEXTEST_LIST, driven by its own cargo_knob(NEXTEST_LIST, …) knobs, so a
# cargo_knob("nextest", …) setup (a planted JUnit report, an exit status) drives the runs alone, and a
# listing exits 0 printing nothing by default.
NAMING_SCRIPT = "scripts/name-test-programs.py"
DESCRIBE_SCRIPT = "scripts/describe-test-programs.py"
BUILD_SCRIPT = "scripts/build-test-programs.py"
NEXTEST_LIST = "nextest-list"
_NEXTEST_LIST_ARGV = "nextest list"
_CARGO_KEY = (
    f"CARGO_$(if [ \"${{1:-}} ${{2:-}}\" = '{_NEXTEST_LIST_ARGV}' ]; then printf NEXTEST_LIST; "
    "else printf '%s' \"${1:-}\" | tr 'a-z-' 'A-Z_'; fi)"
)
# The cargo stub logs each call as `cargo <argv>`, and an overlay stub as `<script path> <argv>`: a
# run opens with NEXTEST_CALL, a listing with NEXTEST_LIST_CALL and a build with NEXTEST_BUILD_CALL.
NEXTEST_CALL = "cargo nextest run "
NEXTEST_LIST_CALL = f"cargo {_NEXTEST_LIST_ARGV} "
NEXTEST_BUILD_CALL = f"{BUILD_SCRIPT} "


def nextest_builds(stub_log: Iterable[str]) -> tuple[str, ...]:
    """The test-pass builds (the build script's stub lines) among the stub log's lines, in call order."""
    return tuple(line for line in stub_log if line.startswith(NEXTEST_BUILD_CALL))


def nextest_listings(stub_log: Iterable[str]) -> tuple[str, ...]:
    """The `cargo nextest list` calls among the stub log's lines, in call order."""
    return tuple(line for line in stub_log if line.startswith(NEXTEST_LIST_CALL))


def nextest_test_runs(stub_log: Iterable[str]) -> tuple[str, ...]:
    """The `cargo nextest run` calls among the stub log's lines, in call order: every one runs tests."""
    return tuple(line for line in stub_log if line.startswith(NEXTEST_CALL))


def pass_of(line: str) -> str:
    """The NEXTEST_PASSES name of the pass a naming, describe, build, listing or run line (a stub log line or an
    echo) belongs to, told by the target/reify-verify/<PassName>/ files it names; PASS_OF_ARGV is the
    stubs' copy. A line naming no pass's files is refused."""
    for directory, name in (("debug+gui", "gui_feature"), ("release", "release"), ("debug", "debug")):
        if f"target/reify-verify/{directory}/" in line:
            return name
    raise ValueError(f"pass_of: {line!r} names no target/reify-verify/<pass>/ file")


def _knob_word(text: str) -> str:
    return re.sub(r"[^A-Z0-9]", "_", text.upper())


def cargo_knob(subcommand: str, what: str = "RC") -> str:
    """The knob of the cargo stub's `subcommand` (RC, SIGNAL, FIFO, IGNORE_TERM, EXEC or STDIN_FILE);
    NEXTEST_LIST names a nextest listing, "nextest" every other nextest call (a run)."""
    return f"STUB_CARGO_{_knob_word(subcommand)}_{what}"


def _tool_key(path: str) -> str:
    return f"TOOL_{_knob_word(Path(path).stem)}"


def tool_knob(path: str, what: str = "RC") -> str:
    """The knob of the overlay stub replacing the repo script `path` (RC, SIGNAL or FIFO)."""
    return f"STUB_{_tool_key(path)}_{what}"


def program_knob(program: str, what: str = "RC") -> str:
    """The knob of a STUB_PROGRAMS stub other than cargo, or of a write_program_stub stub (RC, SIGNAL or FIFO)."""
    return f"STUB_{_knob_word(program)}_{what}"


def write_program_stub(path: Path, program: str):
    """A stub at `path`, labelled by its file name and driven by program_knob(program, ...)."""
    write_stub(path, _stub_body(path.name, _knob_word(program)))


@dataclass(frozen=True)
class StubFarm:
    """A PATH directory of STUB_PROGRAMS stubs, and a HOME holding no ~/.cargo/env."""

    bin: Path
    home: Path

    @property
    def env(self) -> dict[str, str]:
        return {"PATH": os.pathsep.join((str(self.bin), *map(str, SYSTEM_BIN_DIRS))), "HOME": str(self.home)}

    @classmethod
    def build(cls, dest: Path) -> "StubFarm":
        farm = cls(dest / "bin", dest / "home")
        farm.bin.mkdir(parents=True)
        farm.home.mkdir()
        write_stub(farm.bin / "cargo", _CARGO_PROBE + _stub_body("cargo", _CARGO_KEY))
        for program in STUB_PROGRAMS[1:]:
            write_stub(farm.bin / program, _stub_body(program, _knob_word(program)))
        return farm


_FARM_SCRATCH = None
_FARM = None


def the_farm() -> StubFarm:
    """The process's one stub farm, built on first use."""
    global _FARM_SCRATCH, _FARM
    if _FARM is None:
        _FARM_SCRATCH = tempfile.TemporaryDirectory(prefix="executor-stub-farm-")
        _FARM = StubFarm.build(Path(_FARM_SCRATCH.name))
    return _FARM


def discard_farm():
    global _FARM_SCRATCH, _FARM
    if _FARM_SCRATCH is not None:
        _FARM_SCRATCH.cleanup()
    _FARM_SCRATCH = None
    _FARM = None


def stubbed(label: str, *argv: str, setup: Setup | None = None, cwd: str | None = None, **env: str | None) -> Scenario:
    """A scenario run on the stub farm, `env` over the farm's PATH and HOME."""
    return Scenario(label, argv, env={**the_farm().env, **env}, setup=setup, cwd=cwd)


def json_plan(scenario: Scenario, clone: Clone | None = None) -> list[dict]:
    """verify.py's --print-plan=json records for `scenario`, planned as run_py would run it."""
    side = run_py(replace(scenario, argv=(*scenario.argv, "--print-plan=json")), clone)
    if side.outcome.returncode != 0:
        raise AssertionError(f"premise: {scenario.label} plans\n{side.outcome.stderr}")
    return [json.loads(line) for line in side.outcome.stdout.splitlines()]


def plan_steps(records: list[dict]) -> list[dict]:
    return [record for record in records if record["record"] == "step"]


def executed_steps(records: list[dict]) -> list[dict]:
    """The steps the executor echoes and runs through bash: those whose `executes` is `render`, in plan order."""
    return [step for step in plan_steps(records) if step["executes"] == "render"]


def executed_renders(records: list[dict]) -> list[str]:
    """The render of each step the executor echoes and runs, in plan order."""
    return [step["render"] for step in executed_steps(records)]


PYTHON_LAUNCHER = "python"


def _script_paths(command) -> Iterator[tuple[str, str]]:
    """Each Script node's (path, launcher) in a step's command tree."""
    match command:
        case {"type": "Script", "path": str() as path}:
            yield path, command.get("launcher", "exec")
        case dict():
            for value in command.values():
                yield from _script_paths(value)
        case list():
            for item in command:
                yield from _script_paths(item)


def _planning_input(path: str) -> bool:
    return path in PLANNING_INPUTS or _LIB_NAME.match(Path(path).name) is not None


def overlay_paths(records: list[dict]) -> dict[str, str]:
    """Every repo script an executed step runs, and NODE_RUNNER, less UNIT_RUNNER and the planning inputs, by
    launcher."""
    named = {
        path: launcher
        for step in executed_steps(records)
        for path, launcher in _script_paths(step["command"])
    }
    named.setdefault(NODE_RUNNER, "exec")
    named.pop(UNIT_RUNNER, None)
    return {path: launcher for path, launcher in named.items() if not _planning_input(path)}


def _python_stub(label: str, key: str, prologue: str = "") -> str:
    """A Python file that runs `prologue`, then execs the shell stub `_stub_body(label, key)` with its own argv."""
    body = _stub_body(label, key)
    return (
        "import os, sys\n"
        f"{prologue}"
        f'os.execv("/bin/sh", ["sh", "-c", {body!r}, {label!r}, *sys.argv[1:]])\n'
    )


# The naming script creates its pass's directory under target/reify-verify/ when it writes the
# programs file, and the pass's listing redirects into that directory. The naming stub makes it
# too, so the listing's redirect has a target as it has after real naming, and writes the empty
# run-args file the pass's run reads.
_NAMING_PROLOGUE = (
    "_argv = sys.argv[1:]\n"
    "if '--programs' in _argv[:-1]:\n"
    "    os.makedirs(os.path.dirname(_argv[_argv.index('--programs') + 1]) or '.', exist_ok=True)\n"
    "    open(_argv[_argv.index('--run-args') + 1], 'w').close()\n"
)


def _write_overlay_stub(path: Path, label: str, launcher: str) -> None:
    if launcher == PYTHON_LAUNCHER:
        prologue = _NAMING_PROLOGUE if label == NAMING_SCRIPT else ""
        path.write_text(_python_stub(label, _tool_key(label), prologue), encoding="utf-8")
    else:
        write_stub(path, _stub_body(label, _tool_key(label)))


def apply_overlay(scenarios, clone: Clone | None = None) -> tuple[str, ...]:
    """Replace, in the clone, every overlay path of `scenarios`' plans by a stub; clone.reset() undoes it.

    Only a file that exists is replaced, since a guarded step tests its
    file's existence. Returns the replaced paths, sorted.
    """
    clone = the_clone() if clone is None else clone
    paths = {}
    for scenario in scenarios:
        paths.update(overlay_paths(json_plan(scenario, clone)))
    replaced = sorted(path for path in paths if (clone.root / path).is_file())
    for path in replaced:
        _write_overlay_stub(clone.root / path, path, paths[path])
    return tuple(replaced)


def last_line(text: str) -> str:
    lines = text.splitlines()
    return lines[-1] if lines else ""


FAILED_PREFIX = "verify.sh: FAILED "


def failed_lines(outcome: Outcome) -> list[str]:
    """The executor's `verify.sh: FAILED (exit N): <step>` lines on stderr, in the order printed."""
    return [line for line in outcome.stderr.splitlines() if line.startswith(FAILED_PREFIX)]


D8_FORBIDDEN = (
    re.compile(r"^FAILED "),
    re.compile(r" FAILED$"),
    re.compile(r"^error: could not find"),
    re.compile(r"^flock:"),
    re.compile(r"tree-sitter generate"),
)


def forbidden_lines(outcome: Outcome) -> list[str]:
    """The lines of either stream matching one of PRD D8's forbidden patterns."""
    lines = (*outcome.stdout.splitlines(), *outcome.stderr.splitlines())
    return [line for line in lines if any(pattern.search(line) for pattern in D8_FORBIDDEN)]


STILL_FAILING = ("tests::probe_fail_three", "tests::probe_fail_two")
NOW_PASSES = "tests::probe_now_passes"
RECORDED = (STILL_FAILING[1], NOW_PASSES, STILL_FAILING[0])
CONFIRM_SUMMARY = "     Summary [   0.031s] 3 tests run: 1 passed, 2 failed, 0 skipped"
_FAILING_CASE = """        <testcase name="{name}" classname="junitprobe" timestamp="2026-09-18T06:40:07.302+01:00" time="0.011">
            <failure message="thread &apos;{name}&apos; (3375278) panicked at src/lib.rs:8:29" type="test failure with exit code 101">deliberate probe failure</failure>
            <system-out>
running 1 test
test {name} ... FAILED

failures:
    {name}

</system-out>
        </testcase>
"""
TWO_FAILURES_JUNIT = (
    '<?xml version="1.0" encoding="UTF-8"?>\n'
    '<testsuites name="nextest-run" tests="3" failures="2" errors="0" '
    'uuid="00000000-0000-0000-0000-000000000001" timestamp="2026-09-18T06:40:07.301+01:00" time="0.031">\n'
    '    <testsuite name="junitprobe" tests="3" disabled="0" errors="0" failures="2">\n'
    + _FAILING_CASE.format(name=STILL_FAILING[1])
    + f'        <testcase name="{NOW_PASSES}" classname="junitprobe" '
    'timestamp="2026-09-18T06:40:07.302+01:00" time="0.010">\n'
    "        </testcase>\n"
    + _FAILING_CASE.format(name=STILL_FAILING[0])
    + "    </testsuite>\n</testsuites>\n"
)


def nextest_reports(report: str, rc: int, printed: tuple[str, ...] = ()) -> Setup:
    """A setup making the farm's `cargo nextest run` print each line of `printed` on both streams,
    plant `report` at REIFY_VERIFY_CONFIRM_JUNIT, and exit `rc`."""

    def setup(inputs: Path) -> dict[str, str]:
        planted = inputs / "nextest-report.xml"
        planted.write_text(report, encoding="utf-8")
        lines = "".join(
            f"printf '%s\\n' {shlex.quote(line)}\nprintf '%s\\n' {shlex.quote(line)} >&2\n" for line in printed
        )
        stub = inputs / "nextest-run"
        write_stub(
            stub,
            lines
            + 'mkdir -p "$(dirname "$REIFY_VERIFY_CONFIRM_JUNIT")"\n'
            + f'cp {shlex.quote(str(planted))} "$REIFY_VERIFY_CONFIRM_JUNIT"\n'
            + f"exit {rc}\n",
        )
        return {cargo_knob("nextest", "EXEC"): str(stub)}

    return setup


TWO_FAILURES_PRINTED = (
    f"        PASS [   0.010s] junitprobe {NOW_PASSES}",
    *(f"        FAIL [   0.011s] junitprobe {name}" for name in STILL_FAILING),
    CONFIRM_SUMMARY,
)


def nextest_reports_two_failures(inputs: Path) -> dict[str, str]:
    """A setup making the farm's `cargo nextest run` print per-test and Summary lines on both
    streams, plant TWO_FAILURES_JUNIT at REIFY_VERIFY_CONFIRM_JUNIT, and exit 100."""
    return nextest_reports(TWO_FAILURES_JUNIT, 100, TWO_FAILURES_PRINTED)(inputs)


ALL_PASS_JUNIT = (
    '<?xml version="1.0" encoding="UTF-8"?>\n'
    '<testsuites name="nextest-run" tests="1" failures="0" errors="0" '
    'uuid="00000000-0000-0000-0000-000000000002" timestamp="2026-09-18T06:40:07.301+01:00" time="0.010">\n'
    '    <testsuite name="junitprobe" tests="1" disabled="0" errors="0" failures="0">\n'
    f'        <testcase name="{NOW_PASSES}" classname="junitprobe" '
    'timestamp="2026-09-18T06:40:07.302+01:00" time="0.010">\n'
    "        </testcase>\n"
    "    </testsuite>\n</testsuites>\n"
)


# Shell text setting $_pass to the NEXTEST_PASSES name of the pass whose listing or run this argv
# is: each reads its pass's files under target/reify-verify/<PassName>/ (task 12926), the
# gui-feature pass's PassName being debug+gui.
PASS_OF_ARGV = (
    'case " $* " in *"target/reify-verify/debug+gui/"*) _pass=gui_feature ;;'
    ' *"target/reify-verify/release/"*) _pass=release ;; *) _pass=debug ;; esac\n'
)


def build_reds_in(pass_name: str, rc: int) -> Setup:
    """A setup making the build script's overlay stub exit `rc` in the NEXTEST_PASSES pass `pass_name`
    (told by PASS_OF_ARGV) and 0 in every other pass, writing no file either way."""
    if pass_name not in NEXTEST_PASSES:
        raise ValueError(f"build_reds_in: pass {pass_name!r} is not one of {NEXTEST_PASSES}")

    def setup(inputs: Path) -> dict[str, str]:
        stub = inputs / f"build-reds-in-{pass_name}"
        write_stub(stub, PASS_OF_ARGV + f'if [ "$_pass" = {pass_name} ]; then exit {rc}; fi\nexit 0\n')
        return {tool_knob(BUILD_SCRIPT, "EXEC"): str(stub)}

    return setup


def builds_feed_their_passes(red_pass: str, rc: int) -> Setup:
    """A setup modelling a pass's build and its reuse on the one axis that decides whether a listing or run
    can read its build (task 12926): the build stub removes its --binaries-metadata and --cargo-metadata
    files, as scripts/build-test-programs.py does before it runs, then exits `rc` writing neither in the
    NEXTEST_PASSES pass `red_pass`, and writes both and exits 0 in every other pass. Every `cargo nextest
    list` and `cargo nextest run` exits 1 when the binaries metadata it names is missing, as nextest does;
    otherwise a listing exits 0 and a run plants ALL_PASS_JUNIT at REIFY_VERIFY_CONFIRM_JUNIT and exits 0."""
    if red_pass not in NEXTEST_PASSES:
        raise ValueError(f"builds_feed_their_passes: pass {red_pass!r} is not one of {NEXTEST_PASSES}")
    value_of = (
        '_value_of() { _want="$1"; shift; while [ "$#" -gt 1 ]; do '
        '[ "$1" = "$_want" ] && { printf "%s" "$2"; return; }; shift; done; }\n'
    )

    def setup(inputs: Path) -> dict[str, str]:
        green = inputs / "all-pass.xml"
        green.write_text(ALL_PASS_JUNIT, encoding="utf-8")
        build, reuse = inputs / "build-feeds", inputs / "reuse-reads-build"
        write_stub(
            build,
            value_of
            + PASS_OF_ARGV
            + '_binaries=$(_value_of --binaries-metadata "$@"); _cargo=$(_value_of --cargo-metadata "$@")\n'
            'rm -f "$_binaries" "$_cargo"\n'
            f'if [ "$_pass" = {red_pass} ]; then exit {rc}; fi\n'
            'mkdir -p "$(dirname "$_binaries")"\n'
            'printf "{}\\n" > "$_binaries"; printf "{}\\n" > "$_cargo"\n',
        )
        write_stub(
            reuse,
            value_of
            + '_binaries=$(_value_of --binaries-metadata "$@")\n'
            'if [ ! -f "$_binaries" ]; then echo "error: binaries metadata $_binaries not found" >&2; exit 1; fi\n'
            'if [ "${2:-}" = run ]; then\n'
            '    mkdir -p "$(dirname "$REIFY_VERIFY_CONFIRM_JUNIT")"\n'
            f'    cp {shlex.quote(str(green))} "$REIFY_VERIFY_CONFIRM_JUNIT"\n'
            "fi\n",
        )
        return {
            tool_knob(BUILD_SCRIPT, "EXEC"): str(build),
            cargo_knob(NEXTEST_LIST, "EXEC"): str(reuse),
            cargo_knob("nextest", "EXEC"): str(reuse),
        }

    return setup


def nextest_reports_red_in(profile: str, other_builds: bool = True) -> Setup:
    """A setup making the farm's `cargo nextest run` plant TWO_FAILURES_JUNIT at
    REIFY_VERIFY_CONFIRM_JUNIT and exit 100 in `profile`'s pass, the pass told by the
    target/reify-verify/<pass>/ files its run reads (PASS_OF_ARGV), and plant ALL_PASS_JUNIT and
    exit 0 in the other profile's; unless
    `other_builds`, the other profile's pass instead exits BUILD_FAILED with no report, as a pass
    whose build fails does."""
    if profile not in PROFILES:
        raise ValueError(f"nextest_reports_red_in: profile {profile!r} is not one of {PROFILES}")

    def setup(inputs: Path) -> dict[str, str]:
        red, green = inputs / "two-failures.xml", inputs / "all-pass.xml"
        red.write_text(TWO_FAILURES_JUNIT, encoding="utf-8")
        green.write_text(ALL_PASS_JUNIT, encoding="utf-8")
        other = f"_report={shlex.quote(str(green))}; _rc=0" if other_builds else f"exit {BUILD_FAILED}"
        stub = inputs / "nextest-run"
        write_stub(
            stub,
            PASS_OF_ARGV
            + f'if [ "$_pass" = {profile} ]; then _report={shlex.quote(str(red))}; _rc=100\n'
            f"else {other}; fi\n"
            'mkdir -p "$(dirname "$REIFY_VERIFY_CONFIRM_JUNIT")"\n'
            'cp "$_report" "$REIFY_VERIFY_CONFIRM_JUNIT"\n'
            'exit "$_rc"\n',
        )
        return {cargo_knob("nextest", "EXEC"): str(stub)}

    return setup


def junit_of(passed: int) -> str:
    """A nextest JUnit report of `passed` passing testcases, in ALL_PASS_JUNIT's shape."""
    cases = "".join(
        f'        <testcase name="tests::probe_{n}" classname="junitprobe" '
        'timestamp="2026-09-18T06:40:07.302+01:00" time="0.010">\n'
        "        </testcase>\n"
        for n in range(passed)
    )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        f'<testsuites name="nextest-run" tests="{passed}" failures="0" errors="0" '
        'uuid="00000000-0000-0000-0000-000000000003" timestamp="2026-09-18T06:40:07.301+01:00" time="0.010">\n'
        f'    <testsuite name="junitprobe" tests="{passed}" disabled="0" errors="0" failures="0">\n'
        + cases
        + "    </testsuite>\n</testsuites>\n"
    )


NEXTEST_PASSES = ("debug", "release", "gui_feature")


def nextest_reports_per_pass(passed: Mapping[str, int]) -> Setup:
    """A setup making the farm's `cargo nextest run` plant junit_of(`passed[pass]`) at
    REIFY_VERIFY_CONFIRM_JUNIT and exit 0, the pass told by its argv (PASS_OF_ARGV). `passed`
    names every one of NEXTEST_PASSES."""
    if set(passed) != set(NEXTEST_PASSES):
        raise ValueError(f"nextest_reports_per_pass: name each of {NEXTEST_PASSES}, not {sorted(passed)}")

    def setup(inputs: Path) -> dict[str, str]:
        for name, count in passed.items():
            (inputs / f"{name}.xml").write_text(junit_of(count), encoding="utf-8")
        stub = inputs / "nextest-run"
        write_stub(
            stub,
            PASS_OF_ARGV
            + 'mkdir -p "$(dirname "$REIFY_VERIFY_CONFIRM_JUNIT")"\n'
            f'cp {shlex.quote(str(inputs))}/"$_pass".xml "$REIFY_VERIFY_CONFIRM_JUNIT"\n',
        )
        return {cargo_knob("nextest", "EXEC"): str(stub)}

    return setup


def head_tree(clone: Clone | None = None) -> str:
    """`git rev-parse HEAD:` in the clone: the tree a confirm run pins its manifest to."""
    return (the_clone() if clone is None else clone).git("rev-parse", "HEAD:")


def combined(*setups: Setup) -> Setup:
    """A setup running each of `setups` in order on the same inputs; their knobs merged, a later one's
    winning."""

    def setup(inputs: Path) -> dict[str, str]:
        env: dict[str, str] = {}
        for each in setups:
            env.update(each(inputs) or {})
        return env

    return setup


def freshness_check_fails(inputs: Path) -> dict[str, str]:
    """A setup making the overlay stub of scripts/tree-sitter-freshness.sh exit 1 for `check` alone, so the
    preflight `ensure` passes and the postflight check reds."""
    stub = inputs / "tree-sitter-freshness"
    write_stub(stub, 'if [ "${1:-}" = check ]; then exit 1; fi\nexit 0\n')
    return {tool_knob(FRESHNESS_SCRIPT, "EXEC"): str(stub)}


def outcome_record(reproduced=(), cleared=(), inconclusive=()) -> dict:
    """The outcome record (REIFY_VERIFY_CONFIRM_OUTCOME) of a confirm on head_tree(), each list sorted."""
    return {
        "tree_oid": head_tree(),
        "reproduced": sorted(reproduced),
        "cleared": sorted(cleared),
        "inconclusive": sorted(inconclusive),
    }


def answer_of(*ids: str) -> str:
    """The stdout of a confirm whose answer is `ids`: sorted, one per line."""
    return "".join(f"{each}\n" for each in sorted(ids))


def plant_recording(
    inputs: Path, profile: str, manifest: tuple[str, ...], tree_oid: str | None = None
) -> dict[str, str]:
    """A `profile` manifest of `manifest`'s ids and a sidecar pinning `tree_oid` (default: head_tree()),
    written where ConfirmFile keeps them under `inputs`, as a recording run leaves them; the knobs naming them."""
    if profile not in PROFILES:
        raise ValueError(f"plant_recording: profile {profile!r} is not one of {PROFILES}")
    recorded = ConfirmFile.MANIFEST.under(inputs, profile)
    recorded.write_text("".join(f"{name}\n" for name in manifest), encoding="utf-8")
    sidecar = ConfirmFile.SIDECAR.under(inputs, profile)
    stamp = {"tree_oid": tree_oid or head_tree(), "profiles": profile, "timestamp": "2026-09-18T00:00:00Z"}
    sidecar.write_text(json.dumps(stamp, separators=(",", ":")) + "\n", encoding="utf-8")
    return {ConfirmFile.MANIFEST.knob(profile): str(recorded), ConfirmFile.SIDECAR.knob(profile): str(sidecar)}


def confirm_state(
    manifest: tuple[str, ...] | None = RECORDED, tree_oid: str | None = None, profile: str = "debug"
) -> Setup:
    """The setup of a --confirm-failed run: nextest_reports_two_failures, and unless `manifest` is
    None a planted `profile` recording of its ids whose sidecar pins `tree_oid` (plant_recording)."""
    if profile not in PROFILES:
        raise ValueError(f"confirm_state: profile {profile!r} is not one of {PROFILES}")

    def setup(inputs: Path) -> dict[str, str]:
        env = nextest_reports_two_failures(inputs)
        if manifest is None:
            return env
        return {**env, **plant_recording(inputs, profile, manifest, tree_oid)}

    return setup
