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
exit code alone is satisfied by any failure. The staged-repo harness, the
transient-failure retry and the findings reader are GateCase, in
tests/infra/reify_audit_gate_case.py.

This file is in PLINECITE's own scope. Every fixture cite lives in a string
literal, which the detector never reads; no comment here writes a file name
followed by a line number.
"""

import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from reify_audit_gate_case import GateCase, required_env, scrubbed_env  # noqa: E402  (after sys.path manipulation)

WRAPPER = "tests/infra/test_reify_audit_plinecite.sh"

AUDIT_BIN = required_env("REIFY_AUDIT_BIN", WRAPPER)
GEN_BIN = required_env("PLINECITE_GEN_BIN", WRAPPER)
SCRUB_VARS = required_env("REIFY_GIT_ENV_SCRUB_VARS", WRAPPER).split()
BIN_MAY_BE_STALE = required_env("REIFY_PLINECITE_BIN_MAY_BE_STALE", WRAPPER) == "1"

GIT_ENV = scrubbed_env(SCRUB_VARS)

BASELINE = "crates/reify-audit/plinecite-baseline.txt"
SRC = "crates/demo/src/lib.rs"
SCRIPT = "scripts/x.sh"
OLD = "crates/demo/src/old.rs"
NEW = "crates/demo/src/new.rs"

SRC_CITING = "fn f() {}\n// see foo.sh:3 for the rule\n"
SRC_RS_CITING = "fn f() {}\n// see foo.rs:3 for the rule\n"
SCRIPT_CITING = "x=1\n# see foo.rs:12 for the rule\n"
MOVED_CITING = "// see foo.rs:12\nfn f() {}\n// see bar.rs:3\n"


def ledger(*rows):
    """A ledger file holding `rows`, each a `(path, cite)` pair."""
    return "".join(f"{path} :: {cite}\n" for path, cite in rows)


class PlineciteCase(GateCase):
    """GateCase over the PLINECITE gate."""

    pattern = "PLINECITE"
    audit_bin = AUDIT_BIN
    git_env = GIT_ENV


class StalenessStable(PlineciteCase):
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
class GateGrammar(PlineciteCase):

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
