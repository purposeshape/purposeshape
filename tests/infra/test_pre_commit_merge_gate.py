#!/usr/bin/env python3
"""
test_pre_commit_merge_gate.py — stdlib unittest: which gate hooks/pre-commit runs
for a commit that concludes a merge into main (task 9194).

git runs hooks/pre-merge-commit only for a merge commit it creates itself. A
`git commit` or `git merge --continue` that concludes a conflicted merge, or a
merge run with --no-commit, fires hooks/pre-commit instead. On main such a commit
must still run the merge gate (role=merge, --profile both, --scope all), not the
per-commit gate (--profile debug --scope staged), and must be refused when the
merge gate is missing or red.

FIXTURE: a canon_run_fixture tree (the real scripts/canon_run.py, which passes
straight through with no target/ dir), committed on main, carrying COPIES of the
real hooks/pre-commit, project-checks, pre-merge-commit, main-gate-lib.sh and
reference-transaction, plus a recording scripts/verify.sh stub that logs its argv
and DF_VERIFY_ROLE to a file outside the tree and exits $VERIFY_STUB_EXIT. Only
the commit under test runs with core.hooksPath=hooks, under
REIFY_MAIN_GATE_ENFORCE=1, except that the two refusal cases switch the
reference-transaction tripwire's ENFORCE off so only the hook's own refusal can
stop the commit. Assertions read exit codes, the recorded calls, git state and
the main-gate log; nothing reads hook source.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_pre_commit_merge_gate.sh.
"""

import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import canon_run_fixture as fx  # noqa: E402  (imported after sys.path manipulation)
import seed_warm_lane_harness as harness  # noqa: E402

REPO_ROOT = fx.REPO_ROOT
HOOKS = ("pre-commit", "project-checks", "pre-merge-commit", "main-gate-lib.sh",
         "reference-transaction")
MERGE_GATE_ARGV_TAIL = ["all", "--profile", "both", "--scope", "all"]
COMMIT_GATE_ARGV_TAIL = ["all", "--profile", "debug", "--scope", "staged", "--include-infra"]
# An explicit non-"1" REIFY_MAIN_GATE_ENFORCE forces hooks/reference-transaction's
# abort off (main-gate-lib.sh gate_switch_on), as in production's warn-only
# default, so a refusal case can only be stopped by hooks/pre-commit itself.
TRIPWIRE_OFF = {"REIFY_MAIN_GATE_ENFORCE": "0"}

VERIFY_STUB = f"""#!{fx.PYTHON} -I
import json, os, sys
record = {{"argv": sys.argv, "DF_VERIFY_ROLE": os.environ.get("DF_VERIFY_ROLE")}}
with open(os.environ["VERIFY_STUB_LOG"], "a") as log:
    log.write(json.dumps(record) + "\\n")
sys.exit(int(os.environ.get("VERIFY_STUB_EXIT", "0")))
"""


def _diag(completed):
    return (f"\n--- exit {completed.returncode} ---\n--- stdout ---\n"
            f"{completed.stdout}\n--- stderr ---\n{completed.stderr}")


class MergeGateFixture(unittest.TestCase):
    """A committed tree on main with the real hooks and a recording verify.sh."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="test-pre-commit-merge-gate-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()
        self.stub_log = self.tmp / "verify-stub.jsonl"
        self.env = fx.scratch_env(self.tmp, VERIFY_STUB_LOG=str(self.stub_log),
                                  REIFY_MAIN_GATE_ENFORCE="1", REIFY_MAIN_GATE_BYPASS="0")
        self.env.update(harness.isolated_git_env(self.tmp))

        self.tree = Path(fx.make_tree(self.tmp, "tree"))
        hooks = self.tree / "hooks"
        hooks.mkdir()
        for name in HOOKS:
            shutil.copy2(REPO_ROOT / "hooks" / name, hooks / name)
            (hooks / name).chmod(0o755)
        harness.write_executable(self.tree / "scripts" / "verify.sh", VERIFY_STUB)
        (self.tree / ".gitignore").write_text("target/\n")
        (self.tree / "f.txt").write_text("base\n")
        self.git("init", "-q", "-b", "main")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "fixture tree")

    def git(self, *args):
        """git in the tree with no hooks configured; fails the test on a non-zero exit."""
        completed = subprocess.run(["git", "-C", str(self.tree), *args], env=self.env,
                                   capture_output=True, text=True)
        if completed.returncode != 0:
            self.fail(f"git {' '.join(args)} failed" + _diag(completed))
        return completed.stdout.strip()

    def hooked(self, *args, **extra_env):
        """git <args> with the tree's hooks armed; unchecked."""
        return subprocess.run(["git", "-c", "core.hooksPath=hooks", *args],
                              cwd=self.tree, env={**self.env, **extra_env},
                              capture_output=True, text=True)

    def stub_calls(self):
        if not self.stub_log.exists():
            return []
        return [json.loads(line) for line in self.stub_log.read_text().splitlines()]

    def commit_file(self, name, text, message):
        (self.tree / name).write_text(text)
        self.git("add", "--", name)
        self.git("commit", "-q", "-m", message)

    def make_conflict(self, into="main", side="side"):
        """Leave a conflicted merge of `side` into `into`, resolved and staged; return into's pre-merge tip."""
        self.git("checkout", "-q", "-b", side, into)
        self.commit_file("f.txt", f"{side}\n", f"{side}: change f.txt")
        self.git("checkout", "-q", into)
        self.commit_file("f.txt", f"{into}\n", f"{into}: change f.txt")
        old = self.git("rev-parse", "HEAD")
        merge = subprocess.run(["git", "-C", str(self.tree), "merge", side], env=self.env,
                               capture_output=True, text=True)
        self.assertNotEqual(merge.returncode, 0, "the fixture merge did not conflict" + _diag(merge))
        (self.tree / "f.txt").write_text("resolved\n")
        self.git("add", "--", "f.txt")
        return old

    def gate_log(self):
        log = self.tree / ".git" / "reify-main-gate.log"
        return log.read_text() if log.exists() else ""

    def merge_head_resolves(self):
        return subprocess.run(["git", "-C", str(self.tree), "rev-parse", "-q", "--verify",
                               "MERGE_HEAD"], env=self.env, capture_output=True,
                              text=True).returncode == 0

    def assert_one_merge_gate_call(self, completed):
        calls = self.stub_calls()
        self.assertEqual(len(calls), 1, f"verify calls: {calls}" + _diag(completed))
        self.assertEqual(calls[0]["argv"][1:], MERGE_GATE_ARGV_TAIL, _diag(completed))
        self.assertEqual(calls[0]["DF_VERIFY_ROLE"], "merge", _diag(completed))

    def assert_merge_landed(self, completed, old, side):
        self.assertEqual(completed.returncode, 0, _diag(completed))
        self.assert_one_merge_gate_call(completed)
        head = self.git("rev-parse", "HEAD")
        self.assertEqual(self.git("rev-parse", "HEAD^1"), old)
        self.assertEqual(self.git("rev-parse", "HEAD^2"), self.git("rev-parse", side))
        self.assertEqual(self.git("rev-list", "--count", "--no-walk", "--merges", "HEAD"), "1")
        return head


class ConcludedMergeIntoMain(MergeGateFixture):
    """A commit that concludes a merge into main runs hooks/pre-merge-commit's merge gate."""

    def test_a_conflicted_merge_concluded_with_git_commit_runs_the_merge_gate(self):
        old = self.make_conflict()
        completed = self.hooked("commit", "--no-edit")
        head = self.assert_merge_landed(completed, old, "side")
        self.assertIn(f"sanctioned main move {old} -> {head}", self.gate_log(), _diag(completed))

    def test_a_conflicted_merge_concluded_with_merge_continue_runs_the_merge_gate(self):
        old = self.make_conflict()
        completed = self.hooked("merge", "--continue", GIT_EDITOR="true")
        head = self.assert_merge_landed(completed, old, "side")
        self.assertIn(f"sanctioned main move {old} -> {head}", self.gate_log(), _diag(completed))

    def test_a_no_commit_merge_concluded_with_git_commit_runs_the_merge_gate(self):
        self.git("checkout", "-q", "-b", "side2", "main")
        self.commit_file("new2.txt", "new\n", "side2: add new2.txt")
        self.git("checkout", "-q", "main")
        old = self.git("rev-parse", "HEAD")
        self.git("merge", "-q", "--no-ff", "--no-commit", "side2")
        completed = self.hooked("commit", "--no-edit")
        self.assert_merge_landed(completed, old, "side2")

    def test_a_red_merge_gate_refuses_the_commit(self):
        old = self.make_conflict()
        completed = self.hooked("commit", "--no-edit", VERIFY_STUB_EXIT="1", **TRIPWIRE_OFF)
        self.assertNotEqual(completed.returncode, 0, _diag(completed))
        self.assert_one_merge_gate_call(completed)
        self.assertEqual(self.git("rev-parse", "HEAD"), old)
        self.assertTrue(self.merge_head_resolves(), "the refused commit cleared MERGE_HEAD")
        self.assertFalse((self.tree / ".git" / "reify-main-gate-ok").exists(),
                         "a red merge gate marked the main-gate sentinel")
        self.assertNotIn("main move", self.gate_log(), _diag(completed))

    def test_a_missing_merge_gate_refuses_the_commit(self):
        (self.tree / "hooks" / "pre-merge-commit").unlink()
        old = self.make_conflict()
        completed = self.hooked("commit", "--no-edit", **TRIPWIRE_OFF)
        self.assertNotEqual(completed.returncode, 0, _diag(completed))
        self.assertEqual(self.stub_calls(), [], _diag(completed))
        self.assertEqual(self.git("rev-parse", "HEAD"), old)
        self.assertIn("hooks/pre-merge-commit", completed.stdout + completed.stderr,
                      _diag(completed))
        self.assertNotIn("main move", self.gate_log(), _diag(completed))


class Controls(MergeGateFixture):
    """Commits that conclude no merge into main keep their existing gate."""

    def test_an_ordinary_main_commit_runs_the_per_commit_gate(self):
        (self.tree / "new.txt").write_text("new\n")
        self.git("add", "--", "new.txt")
        completed = self.hooked("commit", "-q", "-m", "fixture: new file")
        self.assertEqual(completed.returncode, 0, _diag(completed))
        calls = self.stub_calls()
        self.assertEqual(len(calls), 1, f"verify calls: {calls}" + _diag(completed))
        self.assertEqual(calls[0]["argv"][1:], COMMIT_GATE_ARGV_TAIL, _diag(completed))
        self.assertIsNone(calls[0]["DF_VERIFY_ROLE"], _diag(completed))

    def test_a_merge_concluded_on_another_branch_runs_no_gate(self):
        self.git("branch", "task", "main")
        self.make_conflict(into="task")
        completed = self.hooked("commit", "--no-edit")
        self.assertEqual(completed.returncode, 0, _diag(completed))
        self.assertEqual(self.stub_calls(), [], _diag(completed))


if __name__ == "__main__":
    unittest.main()
