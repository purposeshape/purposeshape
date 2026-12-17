"""confirm — the --confirm-failed runner: which tests a recording run saw fail on this tree still fail (PRD D10 Confirm).

dark-factory reads the run's two streams merged, and every non-blank line as
one still-failing test id. So run makes fds 1 and 2 a private log before it
resolves any other knob, and everything the runner starts writes there: the
planner's and the generator's diagnostics, and each step's output. Only the
answer reaches the caller, through the fds saved before the log took theirs:
the ids, sorted, on stdout, each followed by its profile's confirm_id_suffix
(a debug id by ` (debug profile)`, a release id bare), and exit 100;
nothing, and exit 0; or one
`verify.sh: ERROR — confirm refused: …` line on stderr, and exit 64, a line
the consumer already discards. A seam that fails while the run's env is built
leaves the line verify prints for a planning seam in the log alone, and exit
1, as bash's load-time failure does. An exception gives the fds back first,
so its internal-error line reaches the caller too.

For each profile with a recorded manifest, the sidecar beside it must pin
HEAD's tree. The runner then plans the profile's own test run, steered to
exactly the manifest's ids by the REIFY_VERIFY_RETRY_* inputs the merge-gate
retry supplies, runs only the CARGO steps of its test region, and reads the
failing ids from the JUnit report they leave. A step's failure is part of
the answer, never the end of the run; a report missing afterwards is a
refusal, since printing nothing would claim a clean tree.

The confirm also re-checks the gui vitest record (REIFY_VERIFY_CONFIRM_RECORD_GUI,
written by the offline plan's gui step; schema: vitestrecord). No record, or
one whose step passed, adds nothing; but the step's event stream with no
record beside it is a step that ended unrecorded, and is refused. Otherwise the
record must pin HEAD's tree, and must name a failing test or module: a
failed step that named none (npm ci or typecheck failed, or a kill before
vitest started a module) is refused, naming the step and its exit, since the
confirm has nothing to rerun yet must not answer "nothing failed". The
runner plans the role's test run steered by REIFY_GUI_RETRY_SPECS to the
recorded modules, runs only its VitestRecorded step, recording to scratch,
and prints each recorded entry the rerun still fails as `gui/<module> >
<test>` (or `gui/<module>`); a role whose plan has no such step, a rerun
that leaves no record, and one that fails naming no test are refused.

A leg's refusal discards no id another leg confirmed: those ids are the
answer, and the refusal is one WARNING line in the log alone, since the
caller reads every line beside exit 100 as an id. Only when no leg
confirmed an id is the first refusal the answer.

The steps run under the run's planning env without BASH_ENV/ENV, which the
confirm overrides never reach, in verify's process group, with no teardown
and no signal handling. Importing this module has no side effect.
"""

import contextlib
import os
import subprocess
from collections.abc import Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path

from reify_verify import bashcall, build, environment, gitcall, knobs, render, retry, stepproc, vitestrecord
from reify_verify.bashcall import ScriptCall
from reify_verify.diagnostics import ERROR, WARNING, emit
from reify_verify.invocation import Action, Invocation, PlanFormat, Scope
from reify_verify.nextest import generate_config
from reify_verify.plan import (
    CONFIRM_RECORDER,
    Plan,
    Refused,
    SemaphoreAcquire,
    SemaphoreRelease,
    Step,
    StepKind,
    VitestRecorded,
)
from reify_verify.policy import PROFILE_TABLE, ROLE_TABLE, Profile, ProfileSelection
from reify_verify.vitestrecord import Entry, GuiRecord

RECORDER = ScriptCall(CONFIRM_RECORDER)
CONFIRMED = 100
REFUSED = 64
DEFAULT_LOG = "target/reify-confirm-failed.log"
SCRATCH_DIR = "confirm-child"
IDS_PIPELINE = "grep . | sort -u"
LOG_MODE = 0o666
LEFT_OUT = f"{WARNING}confirm: the answer leaves this profile out: "


@dataclass(frozen=True)
class Refusal:
    """Why the runner cannot answer: the text after `confirm refused: `."""

    reason: str


@dataclass(frozen=True)
class Confirmed:
    """The still-failing ids, one per line; '' when none still fails or nothing was recorded."""

    ids: str


@dataclass(frozen=True)
class Caller:
    """The caller's stdout and stderr, saved while fds 1 and 2 are the log, and the log's path."""

    stdout: int
    stderr: int
    log: str


@dataclass(frozen=True)
class ConfirmRun:
    """What every profile's confirmation shares."""

    invocation: Invocation
    raw_env: Mapping[str, str]
    run_env: Mapping[str, str]
    repo_root: Path
    tree: str
    junit: str
    log: str


@dataclass(frozen=True)
class Recorded:
    """One profile's recording: its manifest of failing ids and the sidecar pinning its tree."""

    profile: Profile
    manifest: str
    sidecar: str


def run(invocation: Invocation, env: Mapping[str, str], repo_root: Path) -> int:
    log = knobs.resolve(knobs.CONFIRM_LOG, env).value or f"{repo_root}/{DEFAULT_LOG}"
    with _private_log(str(log)) as caller:
        confirm_run = _start(invocation, env, repo_root, caller.log)
        if isinstance(confirm_run, Refused):
            emit(confirm_run.lines)
            return confirm_run.exit_code
        return _report(_answer(confirm_run), caller, confirm_run)


@contextlib.contextmanager
def _private_log(path: str) -> Iterator[Caller]:
    stdout, stderr = os.dup(1), os.dup(2)
    log, fd = _open_log(path)
    try:
        os.dup2(fd, 1)
        os.dup2(fd, 2)
        os.close(fd)
        yield Caller(stdout, stderr, log)
    finally:
        os.dup2(stdout, 1)
        os.dup2(stderr, 2)
        os.close(stdout)
        os.close(stderr)


def _open_log(path: str) -> tuple[str, int]:
    """The log made, truncated and open to append; /dev/null, named so, when it cannot be written."""
    with contextlib.suppress(OSError):
        os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    try:
        return path, os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_APPEND, LOG_MODE)
    except OSError:
        return os.devnull, os.open(os.devnull, os.O_WRONLY | os.O_APPEND)


def _start(invocation: Invocation, env: Mapping[str, str], repo_root: Path, log: str) -> ConfirmRun | Refused:
    """What every profile's confirmation shares; plan_or_refused's refusal, for the log, when a seam
    building the run's env fails, as bash's load-time failure leaves its line in the log alone."""
    try:
        step_env = environment.build(invocation.role, ROLE_TABLE[invocation.role], env, repo_root)
    except bashcall.BashCallError as err:
        return build.seam_refusal(err)
    emit(step_env.warnings)
    run_env = {
        name: value
        for name, value in step_env.planning.items()
        if name not in environment.STEP_DROPPED_ENV
    }
    return ConfirmRun(
        invocation,
        env,
        run_env,
        repo_root,
        _head_tree(repo_root, run_env),
        str(knobs.resolve(knobs.CONFIRM_JUNIT, env).value),
        log,
    )


def _head_tree(repo_root: Path, env: Mapping[str, str]) -> str:
    """HEAD's tree, or '' when git cannot say, which no sidecar matches."""
    result = gitcall.run(repo_root, env, "rev-parse", "HEAD:")
    return result.stdout.rstrip("\n") if result.returncode == 0 else ""


def _answer(confirm_run: ConfirmRun) -> Confirmed | Refusal:
    """The ids still failing in each profile tested and in the gui record, each refusal written to the log;
    the first refusal when no leg confirmed an id."""
    profiles = tuple(_confirm_profile(confirm_run, recorded) for recorded in _recordings(confirm_run))
    gui = _confirm_gui(confirm_run)
    answers = (*profiles, gui if isinstance(gui, Refusal) else _gui_lines(gui))
    refusals = tuple(answer for answer in answers if isinstance(answer, Refusal))
    ids = "".join(answer for answer in answers if not isinstance(answer, Refusal))
    if refusals and not ids:
        return refusals[0]
    emit(tuple(f"{LEFT_OUT}{refusal.reason}" for refusal in refusals))
    return Confirmed(ids)


def _recordings(confirm_run: ConfirmRun) -> Iterator[Recorded]:
    """Each tested profile's recording: the --profile given, else the role's default profiles."""
    invocation = confirm_run.invocation
    selection = invocation.profile_arg or ROLE_TABLE[invocation.role].default_profile
    for profile in selection.profiles:
        policy = PROFILE_TABLE[profile]
        yield Recorded(
            profile,
            str(knobs.resolve(policy.confirm_manifest, confirm_run.raw_env).value),
            str(knobs.resolve(policy.confirm_sidecar, confirm_run.raw_env).value),
        )


def _confirm_profile(confirm_run: ConfirmRun, recorded: Recorded) -> str | Refusal:
    """The profile's still-failing ids, each followed by the profile's confirm_id_suffix and its line
    ended; '' when it recorded none. The manifest and the subset filter keep the bare ids nextest names."""
    repo_root, profile = confirm_run.repo_root, recorded.profile.value
    if not _records_ids(repo_root / recorded.manifest):
        return ""
    recorded_tree = retry.read_sidecar_tree_oid(repo_root / recorded.sidecar)
    if not confirm_run.tree or recorded_tree != confirm_run.tree:
        return Refusal(
            f"tree drift — the {profile} manifest was recorded against tree {recorded_tree or '<absent>'}, "
            f"but HEAD's tree is now {confirm_run.tree or '<unknown>'}"
        )
    if not _subset_pass(confirm_run, recorded):
        return Refusal(
            f"no report — the {profile} subset pass produced no JUnit report at {confirm_run.junit} "
            f"(see {confirm_run.log})"
        )
    extracted = bashcall.run_script(RECORDER, ("extract", confirm_run.junit), repo_root, confirm_run.run_env)
    os.write(2, extracted.stderr.encode("utf-8", "surrogateescape"))
    if extracted.returncode != 0:
        return Refusal(f"unreadable report — could not parse {confirm_run.junit} (see {confirm_run.log})")
    suffix = PROFILE_TABLE[recorded.profile].confirm_id_suffix
    return "".join(f"{test_id}{suffix}\n" for test_id in extracted.stdout.splitlines() if test_id)


def _records_ids(manifest: Path) -> bool:
    """Whether the manifest has a line with anything on it; an absent or unreadable one records nothing."""
    try:
        return any(manifest.read_bytes().split(b"\n"))
    except OSError:
        return False


def _subset_pass(confirm_run: ConfirmRun, recorded: Recorded) -> bool:
    """Whether re-running exactly the recorded ids left a JUnit report.

    The report is deleted first, so one found afterwards is this pass's. Every
    line the generator, the planner and the steps print goes to the log, and
    the config generated for the pass is removed however it ends.
    """
    repo_root = confirm_run.repo_root
    with contextlib.suppress(FileNotFoundError):
        (repo_root / confirm_run.junit).unlink()
    config = generate_config(confirm_run.run_env, confirm_run.invocation.test_threads, repo_root)
    if isinstance(config, Refused):
        emit(config.lines)
        return False
    emit(config.diagnostics)
    try:
        planned = build.plan_or_refused(
            _profile_invocation(confirm_run.invocation, recorded.profile),
            _planner_env(confirm_run, recorded, config.path),
            repo_root,
        )
        if isinstance(planned, Refused):
            emit(planned.lines)
            return False
        emit(planned.diagnostics)
        for step in _test_region(planned.plan):
            stepproc.spawn(render.render_step(step), confirm_run.run_env, repo_root, own_session=False).wait()
    finally:
        config.discard()
    return (repo_root / confirm_run.junit).is_file()


def _profile_invocation(invocation: Invocation, profile: Profile) -> Invocation:
    """The profile's own test run, planned as print mode plans it: nothing is generated for it."""
    return Invocation(
        action=Action.TEST,
        profile_arg=ProfileSelection(profile.value),
        scope=Scope.ALL,
        narrow=False,
        include_infra=False,
        plan_format=PlanFormat.TEXT,
        confirm_failed=False,
        test_threads=invocation.test_threads,
        role=invocation.role,
        query=None,
    )


def _planner_env(confirm_run: ConfirmRun, recorded: Recorded, config: str) -> dict[str, str]:
    """The raw env, steered to the recorded ids and the generated config.

    The planned run's own recording is aimed at scratch paths beside the
    report: it observes the narrowed subset, and overwriting the recording
    would shrink what a later confirm re-checks.
    """
    scratch = _scratch_dir(confirm_run)
    return {
        **confirm_run.raw_env,
        knobs.RETRY_SCOPE.name: retry.RETRY_SCOPE_NARROWED,
        knobs.RETRY_NEXTEST_FILTER_FILE_DEBUG.name: recorded.manifest,
        knobs.RETRY_NEXTEST_FILTER_FILE_RELEASE.name: recorded.manifest,
        knobs.RETRY_TREE_OID.name: confirm_run.tree,
        knobs.ATTEMPT_SIDECAR.name: recorded.sidecar,
        knobs.NEXTEST_CONFIG.name: config,
        **{PROFILE_TABLE[profile].confirm_manifest.name: f"{scratch}/manifest-{profile.value}.txt" for profile in Profile},
        **{PROFILE_TABLE[profile].confirm_sidecar.name: f"{scratch}/sidecar-{profile.value}.json" for profile in Profile},
    }


def _scratch_dir(confirm_run: ConfirmRun) -> str:
    """Where the runs the confirm plans keep their own recordings: SCRATCH_DIR beside the report, made
    when it can be. Both legs record there, so neither overwrites the detect run's recording."""
    junit = confirm_run.junit
    scratch = f"{junit.rpartition('/')[0] if '/' in junit else junit}/{SCRATCH_DIR}"
    with contextlib.suppress(OSError):
        (confirm_run.repo_root / scratch).mkdir(parents=True, exist_ok=True)
    return scratch


def _test_region(plan: Plan) -> tuple[Step, ...]:
    """The CARGO steps between the plan's slot acquire and its release."""
    region, inside = [], False
    for step in plan.steps:
        match step.command:
            case SemaphoreAcquire():
                inside = True
            case SemaphoreRelease():
                inside = False
            case _ if inside and step.kind is StepKind.CARGO:
                region.append(step)
    return tuple(region)


def _report(answer: Confirmed | Refusal, caller: Caller, confirm_run: ConfirmRun) -> int:
    """Write the answer to the caller's own fds; its exit status."""
    match answer:
        case Refusal(reason=reason):
            os.write(caller.stderr, f"{ERROR}confirm refused: {reason}\n".encode("utf-8"))
            return REFUSED
        case Confirmed(ids=""):
            return 0
        case Confirmed(ids=ids):
            subprocess.run(
                ["bash", "-c", IDS_PIPELINE],
                input=ids.encode("utf-8", "surrogateescape"),
                stdout=caller.stdout,
                cwd=confirm_run.repo_root,
                env=dict(confirm_run.run_env),
                close_fds=True,
                check=False,
            )
            return CONFIRMED


@dataclass(frozen=True)
class GuiAnswer:
    """The gui leg's answer: every entry the gui record named, and those a rerun still fails.

    The entries recorded but not still failing are the ones the rerun cleared.
    """

    recorded: tuple[Entry, ...]
    still_failing: tuple[Entry, ...]


NOTHING_RECORDED = GuiAnswer((), ())
GUI_EXIT_NOTES = {124: " (its outer timeout)", 137: " (killed after its outer timeout)"}


def _exit_named(status: int) -> str:
    return f"exit {status}{GUI_EXIT_NOTES.get(status, '')}"


def _gui_lines(answer: GuiAnswer) -> str:
    """The still-failing entries as the caller reads them: one wire id per line."""
    return "".join(f"{vitestrecord.wire_id(entry)}\n" for entry in answer.still_failing)


def _gui_record_path(confirm_run: ConfirmRun) -> str:
    """The detect run's gui record, as REIFY_VERIFY_CONFIRM_RECORD_GUI names it."""
    return str(knobs.resolve(knobs.CONFIRM_RECORD_GUI, confirm_run.raw_env).value)


def _confirm_gui(confirm_run: ConfirmRun) -> GuiAnswer | Refusal:
    """The gui vitest record's entries, and those a rerun of their modules still fails; nothing recorded
    when there is no record or the recorded step passed.

    The recording step empties its stream and removes the old record before it runs, so a stream with
    no record beside it is a step that ended unrecorded (its recorder failed, or a kill ended the step
    before the recorder ran), refused rather than read as nothing recorded."""
    path = _gui_record_path(confirm_run)
    try:
        recorded = vitestrecord.read(confirm_run.repo_root / path)
    except ValueError as err:
        return Refusal(f"unreadable record — {err}")
    if recorded is None:
        events = str(knobs.resolve(knobs.CONFIRM_EVENTS_GUI, confirm_run.raw_env).value)
        if (confirm_run.repo_root / events).exists():
            return Refusal(
                f"no record — the gui vitest step left its event stream {events} but no record at {path}: "
                "its recorder failed, or never ran"
            )
        return NOTHING_RECORDED
    if recorded.step_exit == 0:
        return NOTHING_RECORDED
    if not confirm_run.tree or recorded.tree_oid != confirm_run.tree:
        return Refusal(
            f"tree drift — the gui vitest record {path} was recorded against tree "
            f"{recorded.tree_oid or '<absent>'}, but HEAD's tree is now {confirm_run.tree or '<unknown>'}"
        )
    if not recorded.entries:
        return Refusal(
            f"no test named — the gui vitest step failed with {_exit_named(recorded.step_exit)} and named "
            "no failing test, so there is nothing to rerun"
        )
    rerun = _gui_rerun(confirm_run, recorded)
    if isinstance(rerun, Refusal):
        return rerun
    return GuiAnswer(recorded.entries, vitestrecord.still_failing(recorded, rerun))


def _gui_rerun(confirm_run: ConfirmRun, recorded: GuiRecord) -> GuiRecord | Refusal:
    """The record a rerun of the recorded modules leaves, through the plan's own gui step.

    The role's test run is planned in print mode, steered to the recorded
    modules by REIFY_GUI_RETRY_SPECS, and only its VitestRecorded step runs.
    That step records to scratch paths beside the report: overwriting the
    detect run's record would shrink what a later confirm re-checks.
    """
    repo_root = confirm_run.repo_root
    scratch = _scratch_dir(confirm_run)
    record = f"{scratch}/record-gui.json"
    with contextlib.suppress(FileNotFoundError):
        (repo_root / record).unlink()
    env = {
        **confirm_run.raw_env,
        knobs.GUI_RETRY_SPECS.name: " ".join(vitestrecord.rerun_specs(recorded)),
        knobs.CONFIRM_RECORD_GUI.name: record,
        knobs.CONFIRM_EVENTS_GUI.name: f"{scratch}/events-gui.jsonl",
    }
    invocation = confirm_run.invocation
    profile = ROLE_TABLE[invocation.role].default_profile.profiles[0]
    planned = build.plan_or_refused(_profile_invocation(invocation, profile), env, repo_root)
    steps: tuple[Step, ...] = ()
    if isinstance(planned, Refused):
        emit(planned.lines)
    else:
        emit(planned.diagnostics)
        steps = tuple(step for step in planned.plan.steps if isinstance(step.command, VitestRecorded))
        if not steps:
            return Refusal(
                f"no recording step — the {invocation.role.value} role's test plan runs no recording gui "
                f"vitest step, so the gui vitest record {_gui_record_path(confirm_run)} cannot be rerun"
            )
    for step in steps:
        stepproc.spawn(render.render_step(step), confirm_run.run_env, repo_root, own_session=False).wait()
    try:
        rerun = vitestrecord.read(repo_root / record)
    except ValueError as err:
        emit((f"{WARNING}confirm: {err}",))
        rerun = None
    if rerun is None:
        return Refusal(f"no report — the gui vitest rerun left no record at {record} (see {confirm_run.log})")
    if rerun.step_exit != 0 and not rerun.entries:
        return Refusal(
            f"no test named — the gui vitest rerun failed with {_exit_named(rerun.step_exit)} and named "
            f"no failing test (see {confirm_run.log})"
        )
    return rerun
