#!/usr/bin/env python3
"""
test_reify_audit_pvac.py — the PVAC hard gate (INV-PD-2, task #7102): its
hermetic behaviour matrix over staged fixture repos, and its real-tree case,
both driven through the real reify-audit binary.

WHAT RUNS THIS: tests/infra/test_reify_audit_pvac.sh, the member run_all.sh
discovers. It provisions the binary and exports three variables, each
REQUIRED here (a missing one fails the run rather than skipping it):

  REIFY_AUDIT_BIN               the reify-audit binary under test.
  REIFY_GIT_ENV_SCRUB_VARS      names removed from every fixture `git` spawn;
                                scripts/lib_git_env_scrub.sh is the one list.
  REIFY_PVAC_BIN_MAY_BE_STALE   "1" when the wrapper could not vouch for the
                                binary's freshness.

A binary that predates PVAC does not know the `--pattern PVAC` token, so no
case here holds for it: every case is skipped when the binary may be stale.

Each fixture repo holds one stdlib file under crates/reify-compiler/stdlib/
(the result structure `Res` with fields a, b, c) and one C1′
FieldDispositionDeclaration in a crate src file: `a` populated, `b` degraded,
`c` allowlisted to #1. Some add a C1′-2 UndeclaredWrite registry entry
admitting `Res.extra` to #3, or a `--statuses-file` census.

Every case asserts the EXACT exit code (reify-audit exits with its High
count) AND findings of the expected kind and severity: an exit code alone is
satisfied by any failure. The real-tree case also holds the stdout scan line
to a non-vacuous scan and counts the Low allowlist and registry lines against
it, which is what tells a working gate from a silent one (PRD D9). No case
asserts a wall-clock bound.

The staged-repo harness, the transient-failure retry and the findings reader
are GateCase, in tests/infra/reify_audit_gate_case.py.
"""

import json
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from reify_audit_gate_case import GateCase, required_env, scrubbed_env  # noqa: E402  (after sys.path manipulation)

WRAPPER = "tests/infra/test_reify_audit_pvac.sh"

AUDIT_BIN = required_env("REIFY_AUDIT_BIN", WRAPPER)
SCRUB_VARS = required_env("REIFY_GIT_ENV_SCRUB_VARS", WRAPPER).split()
BIN_MAY_BE_STALE = required_env("REIFY_PVAC_BIN_MAY_BE_STALE", WRAPPER) == "1"

GIT_ENV = scrubbed_env(SCRUB_VARS)

REPO_ROOT = Path(__file__).resolve().parents[2]

STDLIB = "crates/reify-compiler/stdlib/res.ri"
DECL = "crates/demo/src/decl.rs"
REGISTRY = "crates/demo/src/registry.rs"

STDLIB_RI = """\
structure def Res {
    param a : Int = 1
    param b : Int = 2
    param c : Int = 3
}

structure def Other {
    param x : Int = 1
}
"""

CLEAN_DECL = """\
use reify_ir::field_disposition::{AllowlistedField, DegradedField, FieldDispositionDeclaration};

#[rustfmt::skip]
pub(crate) const DEMO_RES_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "demo::produce",
    structure: "Res",
    populated: &[
        "a",
    ],
    degraded: &[
        DegradedField { field: "b", reason: "the demo solve never computes it", upgrade: None },
    ],
    allowlisted: &[
        AllowlistedField { field: "c", owner: 1 },
    ],
};
"""

REGISTRY_RS = """\
use reify_ir::field_disposition::UndeclaredWrite;

#[rustfmt::skip]
pub(crate) const RES_EXTRA_UNDECLARED_WRITE: UndeclaredWrite = UndeclaredWrite { structure: "Res", field: "extra", owner: 3 };
"""

SCAN_LINE = re.compile(r"^reify-audit: PVAC scan: (?P<counts>.*)$", re.MULTILINE)

# One stdout summary line per Low allowlist or registry entry: the summary's
# `[Low] PVac task=<path>: <kind>: line <n>: <detail>` shape.
LOW_ENTRY_LINE = re.compile(
    r"^\s+\[Low\] PVac task=\S+: (?P<kind>allowlist-entry|undeclared-write): (?P<rest>.*)$",
    re.MULTILINE,
)


def edited(base, old, new):
    """`base` with its one occurrence of `old` replaced by `new`."""
    assert base.count(old) == 1, f"{old!r} must occur once"
    return base.replace(old, new, 1)


def scan_counts(stdout):
    """The labelled counts of the run's one PVAC scan line, or None when the
    run printed no such line, or more than one."""
    lines = SCAN_LINE.findall(stdout)
    if len(lines) != 1:
        return None
    counts = {}
    for pair in lines[0].split():
        label, _, value = pair.partition("=")
        counts[label] = int(value)
    return counts


@unittest.skipIf(BIN_MAY_BE_STALE, "reify-audit may predate --pattern PVAC")
class PvacGate(GateCase):
    """The PVAC gate over staged fixture repos."""

    pattern = "PVAC"
    audit_bin = AUDIT_BIN
    git_env = GIT_ENV

    def statuses_file(self, statuses):
        """A `--statuses-file` census: a recorded `get_statuses` reply."""
        path = self.work / "statuses.json"
        path.write_text(json.dumps({"statuses": statuses}))
        return ["--statuses-file", str(path)]

    def assert_only_pvac(self, findings, tail):
        for finding in findings:
            self.assertEqual(finding.get("pattern"), "PVac", tail)

    def test_a_clean_declaration_exits_zero_and_lists_its_allowlist_owner(self):
        self.stage({STDLIB: STDLIB_RI, DECL: CLEAN_DECL})
        findings, tail = self.run_gate(0)
        self.assert_only_pvac(findings, tail)
        lows = [f for f in findings if f.get("severity") == "Low"]
        self.assertEqual(len(lows), len(findings), tail)
        entry = self.assert_one(findings, tail, "allowlist-entry", "Low",
                                "the `demo::produce` declaration allowlists `Res.c` to #1")
        self.assertEqual(entry.get("subject_key"), DECL, tail)
        listed = LOW_ENTRY_LINE.findall(self.last_stdout)
        self.assertEqual(len(listed), 1, tail)
        self.assertIn("#1", listed[0][1], tail)
        self.assertEqual(
            scan_counts(self.last_stdout),
            {"declarations": 1, "producers": 1, "structures": 1, "allowlisted": 1,
             "undeclared-writes": 0, "stdlib-structures": 2},
            tail,
        )

    def test_a_field_in_no_set_is_one_high(self):
        """Contract C4′ (a), the gate's teeth: a declared field no set names
        is a field the producer leaves vacuous."""
        decl = edited(CLEAN_DECL, '        "a",\n', "")
        self.stage({STDLIB: STDLIB_RI, DECL: decl})
        findings, tail = self.run_gate(1)
        self.assert_only_pvac(findings, tail)
        finding = self.assert_one(findings, tail, "field-in-no-set", "High",
                                  "`Res.a` is a declared field of the stdlib result structure")
        self.assertEqual(finding.get("subject_key"), DECL, tail)
        self.assertEqual(len([f for f in findings if f.get("severity") == "High"]), 1, tail)

    def test_a_cancelled_allowlist_owner_is_one_high_owner_terminal(self):
        """C4′ (c): an allowlist entry whose owner is done or cancelled."""
        self.stage({STDLIB: STDLIB_RI, DECL: CLEAN_DECL})
        findings, tail = self.run_gate(1, self.statuses_file({"1": "cancelled"}))
        self.assert_only_pvac(findings, tail)
        self.assertEqual([f.get("kind") for f in findings], ["owner-terminal"], tail)
        self.assert_one(findings, tail, "owner-terminal", "High",
                        "the `demo::produce` declaration allowlists `Res.c` to #1")

    def test_a_cancelled_registry_owner_is_one_high_undeclared_write_unowned(self):
        """C4′ (b′): a C1′-2 registry entry whose owner is dead is a kind of
        its own, not the allowlist's owner-terminal."""
        self.stage({STDLIB: STDLIB_RI, DECL: CLEAN_DECL, REGISTRY: REGISTRY_RS})
        findings, tail = self.run_gate(
            1, self.statuses_file({"1": "pending", "3": "cancelled"}))
        self.assert_only_pvac(findings, tail)
        finding = self.assert_one(findings, tail, "undeclared-write-unowned", "High",
                                  "the C1′-2 registry admits `Res.extra`")
        self.assertEqual(finding.get("subject_key"), REGISTRY, tail)
        self.assertEqual(self.of_kind(findings, "owner-terminal"), [], tail)
        self.assertEqual(len([f for f in findings if f.get("severity") == "High"]), 1, tail)

    def test_a_producer_free_tree_is_one_high_scan_vacuous_never_zero(self):
        """C4′ (e): a scan that read no declaration checked nothing."""
        self.stage({STDLIB: STDLIB_RI, DECL: "pub fn produce() {}\n"})
        findings, tail = self.run_gate(1)
        self.assert_only_pvac(findings, tail)
        finding = self.assert_one(findings, tail, "scan-vacuous", "High",
                                  "the scan is vacuous: no FieldDispositionDeclaration")
        self.assertEqual(finding.get("subject"), "run", tail)
        self.assertEqual(len(findings), 1, tail)
        counts = scan_counts(self.last_stdout)
        self.assertIsNotNone(counts, tail)
        self.assertEqual(counts["declarations"], 0, tail)

    def test_an_unknown_pattern_token_is_a_setup_error_exiting_125(self):
        """An unknown token is exit 125, never the findings exit 1."""
        self.stage({STDLIB: STDLIB_RI, DECL: CLEAN_DECL})
        result = self.audit(pattern="PVACX")
        self.assertEqual(result.returncode, 125, result.stderr[-3000:])
        self.assertIn("unknown --pattern value 'PVACX'", result.stderr)

    def test_the_real_tree_exits_zero_with_a_non_vacuous_scan_listing_every_owner(self):
        """V6: the live tree is clean of Highs, its scan read the producer
        family, and each allowlist and registry entry is one stdout line
        naming its owner, as many as the scan line counts."""
        findings, tail = self.run_gate(0, project_root=REPO_ROOT)
        self.assert_only_pvac(findings, tail)
        counts = scan_counts(self.last_stdout)
        self.assertIsNotNone(counts, f"no single PVAC scan line; {tail}")
        for label in ("declarations", "producers", "stdlib-structures"):
            self.assertGreater(counts.get(label, 0), 0,
                               f"{label} must be non-zero on the real tree; {tail}")
        listed = LOW_ENTRY_LINE.findall(self.last_stdout)
        for kind, rest in listed:
            self.assertRegex(rest, r"#\d+", f"a {kind} line names its owner; {tail}")
        self.assertEqual(
            len(listed), counts["allowlisted"] + counts["undeclared-writes"],
            f"one Low line per allowlisted field and registry entry; {tail}",
        )


if __name__ == "__main__":
    unittest.main()
