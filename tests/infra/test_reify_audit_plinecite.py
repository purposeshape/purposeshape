#!/usr/bin/env python3
"""
test_reify_audit_plinecite.py — the PLINECITE hard gate's hermetic behaviour
matrix, driven through the real reify-audit and plinecite-baseline-gen
binaries over staged fixture repos.

WHAT RUNS THIS: tests/infra/test_reify_audit_plinecite.sh, the member
run_all.sh discovers. It provisions the binaries and exports four variables,
each REQUIRED here (a missing one fails the run rather than skipping it):

  REIFY_AUDIT_BIN                   the reify-audit binary under test.
  PLINECITE_GEN_BIN                 its sibling plinecite-baseline-gen.
  REIFY_GIT_ENV_SCRUB_VARS          names removed from every fixture `git`
                                    spawn; scripts/lib_git_env_scrub.sh is the
                                    one list.
  REIFY_PLINECITE_BIN_MAY_BE_STALE  "1" when the wrapper could not vouch for
                                    the binaries' freshness.

Two classes. StalenessStable holds for any binary that has PLINECITE, the
pre-gate all-Medium one included: a ledgered cite is absorbed, and a stale
row never reds. Its fixtures therefore cite only a Rust target from a crate
src file, the one shape the pre-gate grammar reads too. GateGrammar exercises
what the merge-time gate added (High new debt across languages, the --rename
remedy, a High scope-empty), which a pre-gate binary cannot know, so it is
skipped when the binary may be stale.

Every case asserts the EXACT exit code (reify-audit exits with its High
count) AND findings of the expected kind, severity and detail prefix: an
exit code alone is satisfied by any failure. The findings array is read with
scripts/reify_audit_findings.py's parse_findings.

This file is in PLINECITE's own scope. Every fixture cite lives in a string
literal, which the detector never reads; no comment here writes a file name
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


def _required_env(name):
    value = os.environ.get(name)
    if value is None:
        sys.exit(f"{Path(__file__).name}: {name} is not set — run this through "
                 "tests/infra/test_reify_audit_plinecite.sh")
    return value


AUDIT_BIN = _required_env("REIFY_AUDIT_BIN")
GEN_BIN = _required_env("PLINECITE_GEN_BIN")
SCRUB_VARS = _required_env("REIFY_GIT_ENV_SCRUB_VARS").split()
BIN_MAY_BE_STALE = _required_env("REIFY_PLINECITE_BIN_MAY_BE_STALE") == "1"

GIT_ENV = {k: v for k, v in os.environ.items() if k not in SCRUB_VARS}

BASELINE = "crates/reify-audit/plinecite-baseline.txt"
SRC = "crates/demo/src/lib.rs"
SCRIPT = "scripts/x.sh"
OLD = "crates/demo/src/old.rs"
NEW = "crates/demo/src/new.rs"

# Exit codes that mean the run itself failed rather than reported: 101 is a
# Rust panic, 125 an IO/argument misconfiguration, a negative code a signal.
TRANSIENT = {101, 125}

SRC_CITING = "fn f() {}\n// see foo.sh:3 for the rule\n"
SRC_RS_CITING = "fn f() {}\n// see foo.rs:3 for the rule\n"
SCRIPT_CITING = "x=1\n# see foo.rs:12 for the rule\n"
MOVED_CITING = "// see foo.rs:12\nfn f() {}\n// see bar.rs:3\n"


def ledger(*rows):
    """A ledger file holding `rows`, each a `(path, cite)` pair."""
    return "".join(f"{path} :: {cite}\n" for path, cite in rows)


class GateCase(unittest.TestCase):
    """One staged fixture repo per test, plus the aux inputs every run needs."""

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

    def stage(self, files):
        for rel, content in files.items():
            path = self.repo / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content)
        self.git("init", "-q")
        self.git("add", "-A")

    def git(self, *args):
        result = subprocess.run(
            ["git", "-C", str(self.repo), *args],
            capture_output=True, text=True, env=GIT_ENV,
        )
        self.assertEqual(result.returncode, 0, f"git {args}: {result.stderr}")

    def audit(self):
        for _ in range(3):
            result = subprocess.run(
                [AUDIT_BIN, "--pattern", "PLINECITE",
                 "--project-root", str(self.repo),
                 "--tasks-file", str(self.tasks_file),
                 "--runs-db", str(self.runs_db),
                 "--no-jcodemunch"],
                capture_output=True, text=True, env=GIT_ENV,
            )
            if result.returncode >= 0 and result.returncode not in TRANSIENT:
                break
        return result

    def run_gate(self, exit_code):
        """Runs the gate, asserts its exact exit code, and returns its parsed
        findings with the tail every failure message carries."""
        result = self.audit()
        tail = f"reify-audit stderr tail:\n{result.stderr[-3000:]}"
        self.assertEqual(result.returncode, exit_code, tail)
        findings = parse_findings(result.stderr)
        self.assertIsNotNone(findings, tail)
        return findings, tail

    def of_kind(self, findings, kind):
        return [f for f in findings if f.get("kind") == kind]

    def assert_one(self, findings, tail, kind, severity, detail_prefix):
        matching = [f for f in self.of_kind(findings, kind)
                    if f.get("detail", "").startswith(detail_prefix)]
        self.assertEqual(len(matching), 1,
                         f"one {kind} finding opening {detail_prefix!r}; {tail}")
        self.assertEqual(matching[0].get("severity"), severity, tail)
        return matching[0]


class StalenessStable(GateCase):
    """Its fixtures cite only a Rust target from a crate src file, the one
    shape both the pre-gate grammar and the gate grammar read."""

    def test_a_ledgered_crate_src_cite_is_absorbed(self):
        self.stage({SRC: SRC_RS_CITING, BASELINE: ledger((SRC, "foo.rs:3"))})
        findings, tail = self.run_gate(0)
        self.assertEqual(findings, [], tail)

    def test_a_row_whose_cite_was_deleted_is_one_medium_stale_row(self):
        """B17 part 2: burning a cite down never reds the gate."""
        self.stage({
            SRC: SRC_RS_CITING,
            BASELINE: ledger((SRC, "foo.rs:3"), (SRC, "gone.rs:9")),
        })
        findings, tail = self.run_gate(0)
        self.assertEqual(len(findings), 1, tail)
        self.assert_one(findings, tail, "stale-baseline-entry", "Medium",
                        f"{SRC} :: gone.rs:9 ")


@unittest.skipIf(BIN_MAY_BE_STALE,
                 "reify-audit may predate the PLINECITE merge-time gate")
class GateGrammar(GateCase):

    def test_cross_language_cites_are_two_high_line_cites(self):
        """B17 part 1: a shell comment citing a Rust file by line number, and
        a Rust comment citing a shell file by line number, are both new debt."""
        self.stage({SCRIPT: SCRIPT_CITING, SRC: SRC_CITING})
        findings, tail = self.run_gate(2)
        self.assertEqual(len(findings), 2, tail)
        self.assertEqual(
            self.assert_one(findings, tail, "line-cite", "High",
                            "foo.rs:12 ").get("subject_key"), SCRIPT, tail)
        self.assertEqual(
            self.assert_one(findings, tail, "line-cite", "High",
                            "foo.sh:3 ").get("subject_key"), SRC, tail)

    def test_a_moved_file_reds_until_rename_carries_its_rows(self):
        """B17 part 3: a moved file is new debt until --rename carries it."""
        self.stage({
            NEW: MOVED_CITING,
            BASELINE: ledger((OLD, "foo.rs:12"), (OLD, "bar.rs:3")),
        })
        findings, tail = self.run_gate(2)
        cites = self.of_kind(findings, "line-cite")
        self.assertEqual(len(cites), 2, tail)
        self.assertTrue(
            all(f"--rename <old-path>={NEW}" in f.get("detail", "") for f in cites),
            f"every moved cite names the --rename remedy; {tail}",
        )

        result = subprocess.run(
            [GEN_BIN, "--project-root", str(self.repo),
             "--rename", f"{OLD}={NEW}", "--write"],
            capture_output=True, text=True, env=GIT_ENV,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.git("add", "-A")

        findings, tail = self.run_gate(0)
        self.assertEqual(self.of_kind(findings, "line-cite"), [], tail)
        self.assertEqual(findings, [], tail)

    def test_a_tree_with_nothing_in_scope_is_one_high_scope_empty(self):
        self.stage({"docs/n.md": "see foo.rs:12\n"})
        findings, tail = self.run_gate(1)
        self.assertEqual(len(findings), 1, tail)
        self.assertEqual(findings[0].get("kind"), "scope-empty", tail)
        self.assertEqual(findings[0].get("severity"), "High", tail)


if __name__ == "__main__":
    unittest.main()
