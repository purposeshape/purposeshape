"""
reify_audit_gate_case.py — the staged-fixture-repo harness of the reify-audit
hard-gate matrices. Each test stages its own git repository, runs the real
reify-audit binary over it for one `--pattern`, and asserts the run's exact
exit code and the findings array it printed.

Not a test module itself (no `test_` prefix): run_all.sh never discovers it,
and the suites import it via the sys.path idiom. Its consumers today are
tests/infra/test_reify_audit_plinecite.py, tests/infra/test_reify_audit_pdrop.py
and tests/infra/test_reify_audit_pvac.py; tests/infra/test_reify_audit_pdoccover.py
still carries the copy this harness was extracted from.

A suite subclasses GateCase and sets three class attributes:

  pattern    the `--pattern` token every run sweeps.
  audit_bin  the reify-audit binary under test.
  git_env    the environment of every spawn, fixture git and reify-audit
             alike: scrubbed_env() of the names the suite's wrapper exported
             in REIFY_GIT_ENV_SCRUB_VARS. reify-audit runs git itself, so an
             inherited GIT_DIR would aim it at the wrong repository just as it
             would a fixture git.

A run may pass extra argv after the fixed ones (`extra_args`, e.g. a
`--statuses-file`), and sweep another `--pattern` or `--project-root` than the
suite's own; a run that passes none sends exactly the fixed argv. The last
run's stdout, where reify-audit prints its summary, is `self.last_stdout`.

The findings array is read with scripts/reify_audit_findings.py's
parse_findings.

This file is in PLINECITE's scope: no comment here writes a file name
followed by a line number.
"""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))

from reify_audit_findings import parse_findings  # noqa: E402  (after sys.path manipulation)

# Exit codes that mean the run itself failed rather than reported: 101 is a
# Rust panic, 125 an IO/argument misconfiguration, a negative code a signal.
TRANSIENT = {101, 125}


def required_env(name, wrapper):
    """The value of `name`. A missing one fails the run rather than skipping
    it, and names `wrapper`, the member that exports it."""
    value = os.environ.get(name)
    if value is None:
        sys.exit(f"{Path(sys.argv[0]).name}: {name} is not set — run this through "
                 f"{wrapper}")
    return value


def scrubbed_env(scrub_vars):
    """The caller's environment without the names in `scrub_vars`."""
    return {k: v for k, v in os.environ.items() if k not in scrub_vars}


class GateCase(unittest.TestCase):
    """One staged fixture repo per test, plus the aux inputs every run needs."""

    pattern = None
    audit_bin = None
    git_env = None

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        work = Path(tmp.name)
        self.repo = work / "repo"
        self.repo.mkdir()
        self.tasks_file = work / "tasks.json"
        self.tasks_file.write_text("[]")
        self.runs_db = work / "runs.db"
        self.runs_db.touch()
        self.work = work
        self.last_stdout = None

    def stage(self, files):
        """Write `files` (repo path to content) and stage them in a fresh repo."""
        for rel, content in files.items():
            path = self.repo / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content)
        self.git("init", "-q")
        self.git("add", "-A")

    def git(self, *args):
        result = subprocess.run(
            ["git", "-C", str(self.repo), *args],
            capture_output=True, text=True, env=self.git_env,
        )
        self.assertEqual(result.returncode, 0, f"git {args}: {result.stderr}")

    def audit(self, extra_args=(), pattern=None, project_root=None):
        """One sweep of the fixture repo (or `project_root`) for the suite's
        pattern (or `pattern`), with `extra_args` after the fixed argv,
        retried while it fails transiently. Keeps its stdout in
        `self.last_stdout`."""
        for _ in range(3):
            result = subprocess.run(
                [self.audit_bin, "--pattern", pattern or self.pattern,
                 "--project-root", str(project_root or self.repo),
                 "--tasks-file", str(self.tasks_file),
                 "--runs-db", str(self.runs_db),
                 "--no-jcodemunch", *extra_args],
                capture_output=True, text=True, env=self.git_env,
            )
            if result.returncode >= 0 and result.returncode not in TRANSIENT:
                break
        self.last_stdout = result.stdout
        return result

    def run_gate(self, exit_code, extra_args=(), project_root=None):
        """Runs the gate, asserts its exact exit code, and returns its parsed
        findings with the tail every failure message carries."""
        result = self.audit(extra_args, project_root=project_root)
        tail = (f"reify-audit stdout tail:\n{result.stdout[-2000:]}\n"
                f"reify-audit stderr tail:\n{result.stderr[-3000:]}")
        self.assertEqual(result.returncode, exit_code, tail)
        findings = parse_findings(result.stderr)
        self.assertIsNotNone(findings, tail)
        return findings, tail

    def of_kind(self, findings, kind):
        return [f for f in findings if f.get("kind") == kind]

    def assert_one(self, findings, tail, kind, severity, detail_prefix):
        """The one finding of `kind` whose detail opens with `detail_prefix`,
        asserted to carry `severity`."""
        matching = [f for f in self.of_kind(findings, kind)
                    if f.get("detail", "").startswith(detail_prefix)]
        self.assertEqual(len(matching), 1,
                         f"one {kind} finding opening {detail_prefix!r}; {tail}")
        self.assertEqual(matching[0].get("severity"), severity, tail)
        return matching[0]
