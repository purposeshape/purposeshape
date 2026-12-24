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

Every subprocess env is the hermetic env minus every REIFY_* key, so an
inherited status-oracle or worktrees variable never reaches a case. Every
oracle stub is an executable in a private temp dir the case removes.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its thin
wrapper tests/infra/test_lib_task_status.sh.
"""

import os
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
BASH = shutil.which("bash")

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


# Records the sourcing shell's state before and after `source "$1"` into the
# dir named by $2. Every name this script itself creates exists before the
# first snapshot, so a variable or function the lib adds is the only diff.
# compgen exits 1 when nothing matches (no function exists before the source),
# which pipefail would turn into the probe's own failure, hence the `|| true`.
PURITY_PROBE = r"""
set -euo pipefail
lib="$1" out="$2"
printf '%s\n' "$-" > "$out/flags.before"
shopt -po > "$out/set-o.before"
shopt -p > "$out/shopt.before"
compgen -v | sort > "$out/vars.before"
{ compgen -A function || true; } | sort > "$out/fns.before"
source "$lib" > "$out/source.stdout" 2> "$out/source.stderr"
printf '%s\n' "$-" > "$out/flags.after"
shopt -po > "$out/set-o.after"
shopt -p > "$out/shopt.after"
compgen -v | sort > "$out/vars.after"
{ compgen -A function || true; } | sort > "$out/fns.after"
"""


class Purity(StubDirCase):
    def probe(self, lib):
        run = subprocess.run(
            [BASH, "-c", PURITY_PROBE, "purity-probe", str(lib), str(self.dir)],
            env=lib_env(),
            capture_output=True,
            text=True,
        )
        self.assertEqual(run.returncode, 0, run.stderr)
        return lambda name: (self.dir / name).read_text()

    def lines(self, read, name):
        return set(read(name).splitlines())

    def test_the_probe_sees_no_change_for_an_empty_lib(self):
        # Control: the snapshots themselves add nothing, so a diff below is the lib's.
        empty = self.dir / "empty.sh"
        empty.write_text("")
        read = self.probe(empty)
        for before, after in (
            ("vars.before", "vars.after"),
            ("fns.before", "fns.after"),
        ):
            self.assertEqual(self.lines(read, before), self.lines(read, after))

    def test_sourcing_prints_nothing(self):
        read = self.probe(LIB)
        self.assertEqual(read("source.stdout"), "")
        self.assertEqual(read("source.stderr"), "")

    def test_sourcing_leaves_shell_options_unchanged(self):
        read = self.probe(LIB)
        for stem in ("flags", "set-o", "shopt"):
            with self.subTest(snapshot=stem):
                self.assertEqual(read(f"{stem}.before"), read(f"{stem}.after"))

    def test_sourcing_adds_no_shell_variable(self):
        read = self.probe(LIB)
        added = self.lines(read, "vars.after") - self.lines(read, "vars.before")
        self.assertEqual(added, set())

    def test_sourcing_adds_exactly_the_three_functions(self):
        read = self.probe(LIB)
        before = self.lines(read, "fns.before")
        after = self.lines(read, "fns.after")
        self.assertEqual(after - before, LIB_FUNCTIONS)
        self.assertEqual(before - after, set())


if __name__ == "__main__":
    unittest.main()
