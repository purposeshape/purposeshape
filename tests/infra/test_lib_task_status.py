#!/usr/bin/env python3
"""
test_lib_task_status.py — the warm-lane status-oracle contract, whose one home
is scripts/lib_task_status.sh (task 8641, warm-lane S20 L3).

The subject is how a consumer reads a status oracle: an executable invoked as
`<cmd> <task_id>` that prints the task's status. Every case drives the lib's
public seam in a fresh `bash -c 'set -euo pipefail; source LIB; <fn> ...'`, so
each case runs under the same shell options as the consumers:

  task_status_raw <cmd> <id>   the oracle's stdout, every whitespace deleted
  task_status_bucket <raw>     terminal | non-terminal | unknown
  task_branch_id <branch>      the numeric id of a task/NNNN branch

ThreeCliAgreement carries the user-observable signal: the three consumers
(warm-lane-audit.sh, warm-lane-preflight.sh Check 6 and
warm-lane-degenerate-ref-check.sh --audit), run against one fixture lane with
one oracle stub, agree on whether the lane's task is terminal.

Every subprocess env is the hermetic env minus every REIFY_* key, so an
inherited status-oracle or worktrees variable never reaches a case. Every
oracle stub is an executable in a private temp dir the case removes.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its thin
wrapper tests/infra/test_lib_task_status.sh.
"""

import os
import shlex
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from verify_ledger_env import hermetic_env  # noqa: E402  (imported after sys.path manipulation)

REPO_ROOT = Path(__file__).resolve().parents[2]
LIB = REPO_ROOT / "scripts" / "lib_task_status.sh"
AUDIT = REPO_ROOT / "scripts" / "warm-lane-audit.sh"
PREFLIGHT = REPO_ROOT / "scripts" / "warm-lane-preflight.sh"
DEGENERATE = REPO_ROOT / "scripts" / "warm-lane-degenerate-ref-check.sh"
BASH = shutil.which("bash")

GIT_ENV = {
    "GIT_CONFIG_GLOBAL": "/dev/null",
    "GIT_CONFIG_NOSYSTEM": "1",
    "GIT_AUTHOR_NAME": "lib-task-status fixture",
    "GIT_AUTHOR_EMAIL": "fixture@lib-task-status.invalid",
    "GIT_AUTHOR_DATE": "2026-01-01T00:00:00+00:00",
    "GIT_COMMITTER_NAME": "lib-task-status fixture",
    "GIT_COMMITTER_EMAIL": "fixture@lib-task-status.invalid",
    "GIT_COMMITTER_DATE": "2026-01-01T00:00:00+00:00",
}

# $1 is the lib; the remaining words are the function and its arguments.
SEAM = 'set -euo pipefail; source "$1"; shift; "$@"'

LIB_FUNCTIONS = {"task_status_raw", "task_status_bucket", "task_branch_id"}


def lib_env(**overrides):
    """hermetic_env() with every REIFY_* key dropped, then `overrides`."""
    env = {k: v for k, v in hermetic_env().items() if not k.startswith("REIFY_")}
    env.update(overrides)
    return env


def write_executable(path, text):
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
    return path


def call(fn, *args):
    """Run `<fn> <args...>` with the lib sourced under set -euo pipefail."""
    return subprocess.run(
        [BASH, "-c", SEAM, "lib-task-status", str(LIB), fn, *args],
        env=lib_env(),
        capture_output=True,
        text=True,
    )


class StubDirCase(unittest.TestCase):
    def setUp(self):
        self.dir = Path(os.path.realpath(tempfile.mkdtemp(prefix="task-status-")))
        self.addCleanup(shutil.rmtree, self.dir, True)

    def stub(self, body, name="oracle.sh"):
        return write_executable(self.dir / name, "#!/usr/bin/env bash\n" + body + "\n")

    def assertAnswer(self, run, stdout):
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(run.stdout, stdout)


class TaskStatusRaw(StubDirCase):
    def test_an_empty_cmd_prints_nothing(self):
        self.assertAnswer(call("task_status_raw", "", "4242"), "")

    def test_an_empty_id_prints_nothing_and_never_invokes_the_oracle(self):
        marker = self.dir / "invoked"
        oracle = self.stub(f"touch '{marker}'\necho done")
        self.assertAnswer(call("task_status_raw", str(oracle), ""), "")
        self.assertFalse(marker.exists(), "the oracle ran for an empty id")

    def test_the_oracle_receives_the_id_as_its_first_argument(self):
        oracle = self.stub('echo "seen-$1"')
        self.assertAnswer(call("task_status_raw", str(oracle), "4242"), "seen-4242")

    def test_surrounding_whitespace_is_stripped(self):
        oracle = self.stub("printf '  in-progress \\n'")
        self.assertAnswer(call("task_status_raw", str(oracle), "4242"), "in-progress")

    def test_embedded_whitespace_is_deleted(self):
        oracle = self.stub("printf 'in pro\\tgress\\n'")
        self.assertAnswer(call("task_status_raw", str(oracle), "4242"), "inprogress")

    def test_the_oracle_stderr_never_reaches_the_caller(self):
        oracle = self.stub("echo 'oracle noise' >&2\necho pending")
        run = call("task_status_raw", str(oracle), "4242")
        self.assertAnswer(run, "pending")
        self.assertEqual(run.stderr, "")

    def test_an_oracle_failing_with_no_output_reads_as_empty(self):
        oracle = self.stub("exit 3")
        self.assertAnswer(call("task_status_raw", str(oracle), "4242"), "")

    def test_a_cmd_that_does_not_exist_reads_as_empty(self):
        missing = self.dir / "no-such-oracle"
        self.assertAnswer(call("task_status_raw", str(missing), "4242"), "")


class TaskStatusBucket(unittest.TestCase):
    CASES = (
        ("done", "terminal"),
        ("cancelled", "terminal"),
        ("", "unknown"),
        ("superseded", "non-terminal"),
        ("pending", "non-terminal"),
        ("in-progress", "non-terminal"),
        ("unknown", "non-terminal"),
        ("Done", "non-terminal"),
    )

    def test_each_raw_status_maps_to_its_bucket(self):
        for raw, bucket in self.CASES:
            with self.subTest(raw=raw):
                run = call("task_status_bucket", raw)
                self.assertEqual(run.returncode, 0, run.stderr)
                self.assertEqual(run.stdout, bucket)


class TaskBranchId(unittest.TestCase):
    def test_a_numeric_task_branch_yields_its_id(self):
        run = call("task_branch_id", "task/4242")
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(run.stdout, "4242")

    def test_every_other_branch_yields_nothing(self):
        for branch in (
            "task/",
            "task/12a",
            "task/12/x",
            "feature/4242",
            "xtask/4242",
            "heads/task/4242",
            "",
        ):
            with self.subTest(branch=branch):
                run = call("task_branch_id", branch)
                self.assertEqual(run.returncode, 0, run.stderr)
                self.assertEqual(run.stdout, "")


# Records the sourcing shell's state at three points into the dir named by $2:
# before `source "$1"`, after it (`sourced`), and after `eval "$3"` (`called`),
# which runs every lib function at least once. The snapshot function and every
# name this script itself creates exist before the first snapshot, so a
# variable or function the lib's source or one of its calls adds is the only
# diff. compgen exits 1 when nothing matches (no function but `snapshot` exists
# before the source), which pipefail would turn into the probe's own failure,
# hence the `|| true`. Under set -e a call that returns non-zero fails the probe.
PURITY_PROBE = r"""
set -euo pipefail
lib="$1" out="$2" calls="$3"
snapshot() {
    printf '%s\n' "$-" > "$out/flags.$1"
    shopt -po > "$out/set-o.$1"
    shopt -p > "$out/shopt.$1"
    compgen -v | sort > "$out/vars.$1"
    { compgen -A function || true; } | sort > "$out/fns.$1"
}
snapshot before
source "$lib" > "$out/source.stdout" 2> "$out/source.stderr"
snapshot sourced
eval "$calls" > "$out/calls.stdout" 2> "$out/calls.stderr"
snapshot called
"""

STAGES = ("before", "sourced", "called")
SNAPSHOTS = ("flags", "set-o", "shopt", "vars", "fns")


def every_function_call(oracle):
    """A probe `calls` script running each lib function, every branch taken once."""
    o = shlex.quote(str(oracle))
    return "\n".join((
        f"task_status_raw {o} 4242",
        "task_status_raw '' 4242",
        f"task_status_raw {o} ''",
        "task_status_bucket done",
        "task_status_bucket ''",
        "task_status_bucket pending",
        "task_branch_id task/4242",
        "task_branch_id task/12a",
        "task_branch_id feature/4242",
    ))


class Purity(StubDirCase):
    def setUp(self):
        super().setUp()
        self.out = self.dir / "snapshots"
        self.out.mkdir()
        self.calls = every_function_call(self.stub("echo ' done '"))

    def probe(self, lib, calls=None):
        run = subprocess.run(
            [BASH, "-c", PURITY_PROBE, "purity-probe", str(lib), str(self.out),
             self.calls if calls is None else calls],
            env=lib_env(),
            capture_output=True,
            text=True,
        )
        self.assertEqual(run.returncode, 0, run.stderr)
        return lambda name: (self.out / name).read_text()

    def lines(self, read, name):
        return set(read(name).splitlines())

    def test_the_probe_sees_no_change_for_an_empty_lib(self):
        # Control: the snapshots themselves add nothing, so a diff below is the lib's.
        empty = self.dir / "empty.sh"
        empty.write_text("")
        read = self.probe(empty, calls=":")
        for stem in SNAPSHOTS:
            for stage in STAGES[1:]:
                with self.subTest(snapshot=stem, stage=stage):
                    self.assertEqual(read(f"{stem}.before"), read(f"{stem}.{stage}"))

    def test_the_probe_sees_a_global_a_called_function_leaves_behind(self):
        # Control: the `called` snapshot really runs after the calls, so a
        # function that assigns a global without `local` is caught.
        leaky = self.dir / "leaky.sh"
        leaky.write_text("leaky_fn() { leaked=1; }\n")
        read = self.probe(leaky, calls="leaky_fn")
        added = self.lines(read, "vars.called") - self.lines(read, "vars.sourced")
        self.assertEqual(added, {"leaked"})

    def test_sourcing_prints_nothing(self):
        read = self.probe(LIB)
        self.assertEqual(read("source.stdout"), "")
        self.assertEqual(read("source.stderr"), "")

    def test_sourcing_leaves_shell_options_unchanged(self):
        read = self.probe(LIB)
        for stem in ("flags", "set-o", "shopt"):
            with self.subTest(snapshot=stem):
                self.assertEqual(read(f"{stem}.before"), read(f"{stem}.sourced"))

    def test_sourcing_adds_no_shell_variable(self):
        read = self.probe(LIB)
        added = self.lines(read, "vars.sourced") - self.lines(read, "vars.before")
        self.assertEqual(added, set())

    def test_sourcing_adds_exactly_the_three_functions(self):
        read = self.probe(LIB)
        before = self.lines(read, "fns.before")
        after = self.lines(read, "fns.sourced")
        self.assertEqual(after - before, LIB_FUNCTIONS)
        self.assertEqual(before - after, set())

    def test_the_calls_reach_every_function_and_print_no_stderr(self):
        # Guards the probe's own input: a calls script that skipped a function
        # would let a leak in that function go unseen by the cases below.
        for fn in LIB_FUNCTIONS:
            with self.subTest(function=fn):
                self.assertIn(fn, self.calls)
        read = self.probe(LIB)
        self.assertEqual(read("calls.stdout"), "doneterminalunknownnon-terminal4242")
        self.assertEqual(read("calls.stderr"), "")

    def test_calling_every_function_leaves_shell_options_unchanged(self):
        read = self.probe(LIB)
        for stem in ("flags", "set-o", "shopt"):
            with self.subTest(snapshot=stem):
                self.assertEqual(read(f"{stem}.sourced"), read(f"{stem}.called"))

    def test_calling_every_function_leaves_no_variable_behind(self):
        read = self.probe(LIB)
        added = self.lines(read, "vars.called") - self.lines(read, "vars.sourced")
        self.assertEqual(added, set())

    def test_calling_every_function_defines_no_function(self):
        read = self.probe(LIB)
        self.assertEqual(read("fns.sourced"), read("fns.called"))


def fields(line):
    """`key=value` tokens of one report line, as a dict."""
    return dict(tok.split("=", 1) for tok in line.split() if "=" in tok)


class ThreeCliAgreement(unittest.TestCase):
    """One assigned, idle lane on a degenerate task/4242, read by all three CLIs.

    MOUNT/base/target is non-empty, its build-config stamp
    MOUNT/base/target.buildconfig holds empty RUSTFLAGS= and INVOCATION=
    lines, RUSTFLAGS='', and PATH stubs `mountpoint` and `cp` exit 0, so preflight
    reaches Check 6. MOUNT/worktrees/_lane-1 is checked out on task/4242 with no
    commit of its own (so the ref is degenerate), and its lane-state record
    says assigned to 4242 with no lock file beside it (so the audit pins it).
    """

    CASES = (
        ("superseded", "non-terminal"),
        ("done", "terminal"),
        ("cancelled", "terminal"),
        ("", "unknown"),
        (" done \n", "terminal"),
    )

    def setUp(self):
        self.root = Path(os.path.realpath(tempfile.mkdtemp(prefix="three-cli-")))
        self.addCleanup(shutil.rmtree, self.root, True)
        self.mount = self.root / "mount"
        self.worktrees = self.mount / "worktrees"
        self.lane = self.worktrees / "_lane-1"
        base = self.mount / "base"
        (base / "target").mkdir(parents=True)
        (base / "target" / "seeded").write_text("seeded\n")
        # The build-config stamp warm-lane-preflight.sh Checks 4/5 read.
        (base / "target.buildconfig").write_text("RUSTFLAGS=\nINVOCATION=\n")

        self.lane.mkdir(parents=True)
        self.git("init", "-q", "-b", "main")
        (self.lane / "README").write_text("fixture\n")
        self.git("add", "README")
        self.git("commit", "-q", "-m", "initial")
        self.git("checkout", "-q", "-b", "task/4242")
        self.tip = self.git("rev-parse", "refs/heads/task/4242").strip()

        state = self.worktrees / ".lane-state"
        state.mkdir()
        (state / "_lane-1.json").write_text('{"state": "assigned", "task_id": "4242"}\n')

        self.stubs = self.root / "stubs"
        self.stubs.mkdir()
        for tool in ("mountpoint", "cp"):
            write_executable(self.stubs / tool, "#!/usr/bin/env bash\nexit 0\n")

    def git(self, *args):
        run = subprocess.run(
            ["git", "-C", str(self.lane), *args],
            env=lib_env(**GIT_ENV), capture_output=True, text=True,
        )
        self.assertEqual(run.returncode, 0, run.stderr)
        return run.stdout

    def oracle(self, n, text):
        answer = self.root / f"answer-{n}"
        answer.write_text(text)
        return write_executable(
            self.root / f"oracle-{n}.sh", f"#!/usr/bin/env bash\ncat '{answer}'\n")

    def cli(self, script, *args, **env):
        run = subprocess.run(
            [BASH, str(script), *args],
            env=lib_env(RUSTFLAGS="", **GIT_ENV, **env),
            capture_output=True, text=True,
        )
        self.assertEqual(run.returncode, 0, f"{script.name}: {run.stderr}")
        return run

    def audit(self, oracle):
        run = self.cli(AUDIT, "--mount", str(self.worktrees), "--status-cmd", str(oracle))
        lines = run.stdout.splitlines()
        (row,) = [line for line in lines if line.startswith("lane=_lane-1 ")]
        (pinned,) = [line for line in lines if line.startswith("PINNED ")]
        return fields(row), fields(pinned)

    def preflight_terminal(self, oracle):
        run = self.cli(
            PREFLIGHT, "--mount", str(self.mount),
            PATH=f"{self.stubs}:{os.environ.get('PATH', '')}",
            REIFY_LANE_LEAK_STATUS_CMD=str(oracle),
        )
        if "LANE LEAK detected" in run.stderr:
            return True
        self.assertIn("no terminal-task lane leaks detected", run.stderr)
        return False

    def degenerate(self, oracle):
        run = self.cli(
            DEGENERATE, "--audit", "--repo", str(self.lane), "--status-cmd", str(oracle))
        lines = run.stdout.splitlines()
        (summary,) = [line for line in lines if line.startswith("audit: ")]
        rows = [line for line in lines if not line.startswith("audit: ")]
        return rows, fields(summary)

    def test_the_three_clis_agree_on_terminal_ness(self):
        for n, (text, bucket) in enumerate(self.CASES):
            with self.subTest(oracle_prints=text):
                oracle = self.oracle(n, text)
                row, _pinned = self.audit(oracle)
                _rows, summary = self.degenerate(oracle)
                observed = (
                    row["status"],
                    self.preflight_terminal(oracle),
                    summary["flagged"] == "0",
                )
                terminal = bucket == "terminal"
                self.assertEqual(observed, (bucket, terminal, terminal))

    def test_a_non_terminal_status_reaches_the_pin_and_degenerate_columns(self):
        oracle = self.oracle("superseded", "superseded")
        row, pinned = self.audit(oracle)
        self.assertEqual(row["pin"], "superseded")
        self.assertEqual(pinned["other"], "1")
        rows, _summary = self.degenerate(oracle)
        self.assertEqual(rows, [f"4242 degenerate {self.tip} superseded"])


if __name__ == "__main__":
    unittest.main()
