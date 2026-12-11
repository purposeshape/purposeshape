#!/usr/bin/env python3
"""
test_orchestrator_runtime_dirs_gitignored.py — orchestrator runtime dirs under
data/ are ignored by a TRACKED rule and hold no tracked files.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered
member is the thin wrapper tests/infra/test_orchestrator_runtime_dirs_gitignored.sh,
which invokes this file.

A rule in the machine-local .git/info/exclude (shared by every linked worktree
on the host) or a global excludes file does not count: a fresh clone lacks it.
"""

import subprocess
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]

RUNTIME_DIRS = ("data/verify-logs", "data/digests", "data/redispatch-requests")

PROBE_NAMES = ("probe-6867.json", "nested/probe-6867.json")

CHECK_IGNORE_FIELDS = 4


def _git(*args, stdin=None):
    return subprocess.run(
        ["git", "-C", str(REPO_ROOT), *args],
        input=stdin,
        capture_output=True,
        text=True,
        check=False,
    )


def deciding_rules(paths):
    """Map each path to (source, linenum, pattern) of the last rule matching it; '' source = no rule matches."""
    result = _git("check-ignore", "-v", "-n", "-z", "--stdin",
                  stdin="".join(f"{p}\0" for p in paths))
    if result.returncode not in (0, 1):
        raise RuntimeError(f"git check-ignore exited {result.returncode}: {result.stderr}")
    fields = result.stdout.split("\0")[:-1]
    records = [fields[i:i + CHECK_IGNORE_FIELDS]
               for i in range(0, len(fields), CHECK_IGNORE_FIELDS)]
    return {path: (source, linenum, pattern) for source, linenum, pattern, path in records}


def rule_ignores(rule):
    """A `!` pattern is reported as deciding too, but it re-includes its path."""
    source, _, pattern = rule
    return bool(source) and not pattern.startswith("!")


def is_tracked(path):
    return _git("ls-files", "--error-unmatch", "--", path).returncode == 0


class OrchestratorRuntimeDirsGitignored(unittest.TestCase):
    def test_runtime_dirs_ignored_by_tracked_rule_and_untracked(self):
        for runtime_dir in RUNTIME_DIRS:
            with self.subTest(dir=runtime_dir):
                probes = [f"{runtime_dir}/{name}" for name in PROBE_NAMES]
                decided = deciding_rules(probes)
                for probe in probes:
                    rule = decided.get(probe, ("", "", ""))
                    source, linenum, pattern = rule
                    verdict = f"{source}:{linenum}:{pattern}" if source else "no matching rule"
                    self.assertTrue(
                        rule_ignores(rule) and is_tracked(source),
                        f"{runtime_dir}: probe {probe} must be ignored by a rule in a "
                        f"tracked file; got {verdict}",
                    )

                tracked = _git("ls-files", "--", runtime_dir).stdout.splitlines()
                self.assertEqual(
                    tracked, [],
                    f"{runtime_dir} is runtime state but has tracked files: {tracked}",
                )


if __name__ == "__main__":
    unittest.main()
