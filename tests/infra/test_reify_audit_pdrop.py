#!/usr/bin/env python3
"""
test_reify_audit_pdrop.py — the PDROP hard gate's hermetic behaviour matrix,
driven through the real reify-audit and pdrop-baseline-gen binaries over
staged fixture repos.

WHAT RUNS THIS: tests/infra/test_reify_audit_pdrop.sh, the member run_all.sh
discovers. It provisions the binaries and exports four variables, each
REQUIRED here (a missing one fails the run rather than skipping it):

  REIFY_AUDIT_BIN               the reify-audit binary under test.
  PDROP_GEN_BIN                 its sibling pdrop-baseline-gen.
  REIFY_GIT_ENV_SCRUB_VARS      names removed from every fixture `git` spawn;
                                scripts/lib_git_env_scrub.sh is the one list.
  REIFY_PDROP_BIN_MAY_BE_STALE  "1" when the wrapper could not vouch for the
                                binaries' freshness.

A binary that predates PDROP does not know the `--pattern PDROP` token, so no
case here holds for it: the whole matrix is skipped when the binary may be
stale, and the wrapper's ratchet is skipped with it.

Each fixture repo holds one stdlib file under crates/reify-compiler/stdlib/
(the structure `Opts` and an `@optimized` target) and one C1
HonoredSetDeclaration in a crate src file. No status file is given, as in the
wrapper's ratchet, so the owner-liveness lane never runs and only the
structural and coverage lanes can red.

Every case asserts the EXACT exit code (reify-audit exits with its High
count) AND findings of the expected kind, severity and detail prefix: an exit
code alone is satisfied by any failure. The staged-repo harness, the
transient-failure retry and the findings reader are GateCase, in
tests/infra/reify_audit_gate_case.py.
"""

import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from reify_audit_gate_case import GateCase, required_env, scrubbed_env  # noqa: E402  (after sys.path manipulation)

WRAPPER = "tests/infra/test_reify_audit_pdrop.sh"

AUDIT_BIN = required_env("REIFY_AUDIT_BIN", WRAPPER)
GEN_BIN = required_env("PDROP_GEN_BIN", WRAPPER)
SCRUB_VARS = required_env("REIFY_GIT_ENV_SCRUB_VARS", WRAPPER).split()
BIN_MAY_BE_STALE = required_env("REIFY_PDROP_BIN_MAY_BE_STALE", WRAPPER) == "1"

GIT_ENV = scrubbed_env(SCRUB_VARS)

BASELINE = "crates/reify-audit/pdrop-baseline.txt"
STDLIB = "crates/reify-compiler/stdlib/opts.ri"
DECL = "crates/demo/src/decl.rs"

STDLIB_RI = """\
structure def Opts {
    param a : Int = 1
    param b : Int = 2
    param c : Int = 3
}

@optimized("solver::demo")
pub fn solve_demo(options : Opts = Opts()) -> Int { 0 }
"""

# A second trampoline consuming Opts, which no declaration names.
UNDECLARED_RI = STDLIB_RI + """
@optimized("solver::other")
pub fn solve_other(options : Opts = Opts()) -> Int { 0 }
"""

CLEAN_DECL = """\
use reify_ir::honored_set::{HonoredSetDeclaration, IgnoredParam};

#[rustfmt::skip]
pub(crate) const DEMO_OPTS_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "solver::demo",
    structure: "Opts",
    honored: &[
        "a",
        "b",
    ],
    ignored: &[
        IgnoredParam { param: "c", owner: 1 },
    ],
    not_applicable: &[],
};
"""


def edited(base, old, new):
    """`base` with its one occurrence of `old` replaced by `new`."""
    assert base.count(old) == 1, f"{old!r} must occur once"
    return base.replace(old, new, 1)


@unittest.skipIf(BIN_MAY_BE_STALE, "reify-audit may predate --pattern PDROP")
class PdropGate(GateCase):
    """The PDROP gate over staged fixture repos."""

    pattern = "PDROP"
    audit_bin = AUDIT_BIN
    git_env = GIT_ENV

    def assert_pdrop(self, finding, tail, subject):
        self.assertEqual(finding.get("pattern"), "PDrop", tail)
        self.assertEqual(finding.get("subject_key"), subject, tail)

    def test_a_clean_declaration_exits_zero(self):
        self.stage({STDLIB: STDLIB_RI, DECL: CLEAN_DECL})
        findings, tail = self.run_gate(0)
        self.assertEqual(findings, [], tail)

    def test_a_declaration_missing_a_param_is_one_high_param_in_no_set(self):
        """Contract C4 (a), the gate's teeth: a structure param no set names
        is a dropped param."""
        decl = edited(CLEAN_DECL, '        "b",\n', "")
        self.stage({STDLIB: STDLIB_RI, DECL: decl})
        findings, tail = self.run_gate(1)
        self.assertEqual(len(findings), 1, tail)
        finding = self.assert_one(findings, tail, "param-in-no-set", "High",
                                  "`Opts.b` is a param of the stdlib structure ")
        self.assert_pdrop(finding, tail, DECL)
        self.assertIn("`solver::demo` declaration", finding.get("detail", ""), tail)

    def test_an_undeclared_target_the_ledger_lacks_is_one_high_trampoline_undeclared(self):
        """Shape 2: a stdlib target with no declaration must be ledgered."""
        self.stage({STDLIB: UNDECLARED_RI, DECL: CLEAN_DECL})
        findings, tail = self.run_gate(1)
        self.assertEqual(len(findings), 1, tail)
        finding = self.assert_one(findings, tail, "trampoline-undeclared", "High",
                                  "`solver::other` is an @optimized target ")
        self.assert_pdrop(finding, tail, STDLIB)

    def test_the_generator_ledgers_the_undeclared_target_and_the_gate_accepts_it(self):
        """The remedy closes the loop: `--admit-new --write` ledgers the
        target, and the gate then exits 0 over the staged ledger."""
        self.stage({STDLIB: UNDECLARED_RI, DECL: CLEAN_DECL})
        # The generator writes into the ledger's crate directory, which every
        # real tree has; this fixture has no file there yet.
        (self.repo / BASELINE).parent.mkdir(parents=True, exist_ok=True)
        result = subprocess.run(
            [GEN_BIN, "--project-root", str(self.repo), "--admit-new", "--write"],
            capture_output=True, text=True, env=GIT_ENV,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        rows = [line for line in (self.repo / BASELINE).read_text().splitlines()
                if line and not line.startswith("#")]
        self.assertEqual(rows, ["solver::other"], result.stderr)
        self.git("add", "-A")

        findings, tail = self.run_gate(0)
        self.assertEqual(findings, [], tail)


if __name__ == "__main__":
    unittest.main()
