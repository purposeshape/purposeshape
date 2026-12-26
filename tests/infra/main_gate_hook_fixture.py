"""
main_gate_hook_fixture.py — the hook-fixture recipe for unittest suites that run
COPIES of the real main-gate hooks (hooks/pre-commit, project-checks,
pre-merge-commit, main-gate-lib.sh, reference-transaction) against a recording
scripts/verify.sh in a throwaway tree: test_pre_commit_merge_gate.py (task 9194).

Not a test module itself (no `test_` prefix): run_all.sh never discovers it, and
the members import it via the sys.path idiom.

TREE: main_gate_hook_tree() builds a canon_run_fixture tree (the real
scripts/canon_run.py, which passes straight through with no target/ dir),
copies the named real hooks into tree/hooks with mode 0755, installs the
caller's verify stub as scripts/verify.sh, ignores target/, and commits it all
on main with no hooks armed, so only the commit under test runs them.
ENV: hook_env() is canon_run_fixture.scratch_env (an explicit minimal env, so no
ambient DF_VERIFY_ROLE or GIT_INDEX_FILE from an enclosing gate reaches the
hooks) plus seed_warm_lane_harness.isolated_git_env (a private git identity).
"""

import json
import shutil
import subprocess
from pathlib import Path

import canon_run_fixture as fx
import seed_warm_lane_harness as harness

REPO_ROOT = fx.REPO_ROOT


def diag(completed):
    """A CompletedProcess's exit code, stdout and stderr, for a failure message."""
    return (f"\n--- exit {completed.returncode} ---\n--- stdout ---\n"
            f"{completed.stdout}\n--- stderr ---\n{completed.stderr}")


def hook_env(tmp, **overrides):
    """scratch_env(tmp, **overrides) with seed_warm_lane_harness's isolated git env."""
    env = fx.scratch_env(tmp, **overrides)
    env.update(harness.isolated_git_env(tmp))
    return env


def git(tree, env, *args):
    """git in `tree` with no hooks configured; raises AssertionError on a non-zero exit."""
    completed = subprocess.run(["git", "-C", str(tree), *args], env=env,
                               capture_output=True, text=True)
    if completed.returncode != 0:
        raise AssertionError(f"git {' '.join(args)} failed" + diag(completed))
    return completed.stdout.strip()


def main_gate_hook_tree(tmp, hooks, verify_stub, env, *, files=None):
    """tmp/tree carrying copies of the real `hooks`, `verify_stub` as scripts/verify.sh
    and each `files` entry (repo-relative path -> text), committed on main. Returns
    the tree's resolved Path."""
    tree = Path(fx.make_tree(tmp, "tree"))
    hook_dir = tree / "hooks"
    hook_dir.mkdir()
    for name in hooks:
        shutil.copy2(REPO_ROOT / "hooks" / name, hook_dir / name)
        (hook_dir / name).chmod(0o755)
    harness.write_executable(tree / "scripts" / "verify.sh", verify_stub)
    (tree / ".gitignore").write_text("target/\n")
    for relpath, text in (files or {}).items():
        path = tree / relpath
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    git(tree, env, "init", "-q", "-b", "main")
    git(tree, env, "add", "-A")
    git(tree, env, "commit", "-q", "-m", "fixture tree")
    return tree


def stub_calls(stub_log):
    """The JSON records a recording verify stub appended to `stub_log`, oldest first."""
    stub_log = Path(stub_log)
    if not stub_log.exists():
        return []
    return [json.loads(line) for line in stub_log.read_text().splitlines()]
