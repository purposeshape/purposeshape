#!/usr/bin/env python3
"""
test_delivered_check_drift.py — stdlib unittest for scripts/delivered_check_drift.py.

The checker compares each PRD capability-manifest sidecar's delivered_check
entries against the producer task's metadata.delivered_checks, the copy the
dispatch gate actually runs.

WHAT RUNS THIS: run_all.sh discovers `test_*.sh` only, so the discovered member
is the thin wrapper tests/infra/test_delivered_check_drift.sh, which invokes
this file.

Every fixture is built inline or under a tempfile directory; no test reads a
committed sidecar or contacts a live fused-memory server.
"""

import sys
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPTS_DIR = REPO_ROOT / "scripts"

sys.path.insert(0, str(SCRIPTS_DIR))

import delivered_check_drift as dcd  # noqa: E402  (after sys.path manipulation)

Kind = dcd.DriftKind
Disp = dcd.Disposition

ROOT = Path("/nonexistent/fixture-root")


# ── fixture builders ─────────────────────────────────────────────────────────

def grep_check(pattern, paths, expect="present", **extra):
    check = {"kind": "grep", "pattern": pattern, "paths": list(paths), "expect": expect}
    check.update(extra)
    return check


def script_check(script, args=(), timeout_secs=None):
    return {"kind": "script", "script": script, "args": list(args), "timeout_secs": timeout_secs}


def manual_check(reason="a judgement call, not a repo pattern"):
    return {"kind": "manual", "reason": reason}


def cap(name, delivered_check=None):
    capability = {"name": name, "binding": f"binding prose for {name}", "verdict": "PASS"}
    if delivered_check is not None:
        capability["delivered_check"] = delivered_check
    return capability


def block(label, task_id, capabilities, **extra):
    entry = {"label": label, "title": f"leaf {label}", "capabilities": list(capabilities)}
    if task_id is not None:
        entry["task_id"] = task_id
    entry.update(extra)
    return entry


def sidecar(relpath, blocks, prd=None):
    doc = {
        "prd": prd or relpath.replace(".capability-manifest.yaml", ".md"),
        "schema_version": 1,
        "tasks": list(blocks),
    }
    return dcd.Sidecar(relpath, doc, None)


def meta_entry(name, check):
    """A metadata.delivered_checks entry the way the stamper writes it: the
    capability's delivered_check plus its name, minus any 'reason'."""
    entry = {k: v for k, v in check.items() if k != "reason"}
    entry["name"] = name
    return entry


def task(task_id, status="pending", **metadata):
    return dcd.TaskRecord(str(task_id), status, metadata)


def tasks_of(*records):
    return {record.task_id: record for record in records}


def run(sidecars, tasks):
    return dcd.audit(list(sidecars), tasks, ROOT)


def kinds(report):
    return [finding.kind for finding in report.findings]


# ── the #6751 incident shape ─────────────────────────────────────────────────

SLT_RELPATH = "docs/prds/v0_6/solver-legibility-telemetry.capability-manifest.yaml"
SLT_PRD = "docs/prds/v0_6/solver-legibility-telemetry.md"

TERMINAL = ("terminal-vocabulary-is-closed",
            grep_check("SHIPPED|SUPERSEDED|WITHDRAWN", [SLT_PRD]))
CITES_6706 = ("p3-multimodality-slot-cites-6706",
              grep_check(r"Completeness vocabulary.*#6706", [SLT_PRD]))
CITES_6711 = ("p3-multimodality-slot-cites-6711",
              grep_check(r"multimodality.*#6711", [SLT_PRD]))


def omega_sidecar():
    return sidecar(SLT_RELPATH, [
        block("ω", 6739, [
            cap(*TERMINAL),
            cap("cancelled-sibling-counts-as-satisfied", manual_check()),
            cap(*CITES_6706),
            cap(*CITES_6711),
        ]),
    ], prd=SLT_PRD)


# ── step-1: the forward direction ────────────────────────────────────────────

class CleanTest(unittest.TestCase):
    def test_abbreviated_metadata_entry_equals_its_full_sidecar_twin(self):
        full_grep = grep_check("needle", ["crates/a/src/lib.rs"],
                               script=None, args=[], timeout_secs=None)
        script = script_check("tests/infra/test_thing.sh", ["--fast"], 120)
        side = sidecar("docs/prds/clean.capability-manifest.yaml", [
            block("α", 101, [
                cap("grep-cap", full_grep),
                cap("script-cap", script),
                cap("manual-cap", manual_check()),
                cap("prose-only-cap"),
            ]),
        ])
        abbreviated_grep = {"name": "grep-cap", "kind": "grep", "pattern": "needle",
                            "paths": ["crates/a/src/lib.rs"], "expect": "present"}
        tasks = tasks_of(task(101, delivered_checks=[
            abbreviated_grep, meta_entry("script-cap", script)]))
        report = run([side], tasks)
        self.assertEqual(report.findings, [])
        self.assertEqual(report.exemptions, [])


class IncidentTest(unittest.TestCase):
    """#6751: capabilities appended to an already-stamped sidecar never reached
    the producer task's metadata, so the dispatch gate never ran them."""

    def test_appended_capabilities_are_named_sidecar_only_live(self):
        tasks = tasks_of(task(6739, delivered_checks=[meta_entry(*TERMINAL)]))
        report = run([omega_sidecar()], tasks)
        self.assertEqual(len(report.findings), 2)
        names = sorted(finding.capability for finding in report.findings)
        self.assertEqual(names, [CITES_6706[0], CITES_6711[0]])
        for finding in report.findings:
            self.assertIs(finding.kind, Kind.SIDECAR_ONLY)
            self.assertIs(finding.disposition, Disp.LIVE)
            self.assertEqual(finding.label, "ω")
            self.assertEqual(finding.task_id, "6739")
            self.assertEqual(finding.sidecar, SLT_RELPATH)

    def test_mirrored_metadata_is_clean(self):
        tasks = tasks_of(task(6739, delivered_checks=[
            meta_entry(*TERMINAL), meta_entry(*CITES_6706), meta_entry(*CITES_6711)]))
        report = run([omega_sidecar()], tasks)
        self.assertEqual(report.findings, [])


class MetadataOnlyTest(unittest.TestCase):
    def test_metadata_entry_with_no_mechanical_capability_of_that_name(self):
        tasks = tasks_of(task(6739, delivered_checks=[
            meta_entry(*TERMINAL), meta_entry(*CITES_6706), meta_entry(*CITES_6711),
            meta_entry("hand-added-check", grep_check("x", ["y"]))]))
        report = run([omega_sidecar()], tasks)
        self.assertEqual(kinds(report), [Kind.METADATA_ONLY])
        finding = report.findings[0]
        self.assertEqual(finding.capability, "hand-added-check")
        self.assertEqual(finding.task_id, "6739")
        self.assertIs(finding.disposition, Disp.LIVE)

    def test_metadata_entry_named_after_a_manual_capability_is_metadata_only(self):
        tasks = tasks_of(task(6739, delivered_checks=[
            meta_entry(*TERMINAL), meta_entry(*CITES_6706), meta_entry(*CITES_6711),
            meta_entry("cancelled-sibling-counts-as-satisfied", grep_check("x", ["y"]))]))
        report = run([omega_sidecar()], tasks)
        self.assertEqual(kinds(report), [Kind.METADATA_ONLY])

    def test_unnamed_and_non_dict_metadata_entries_are_ignored(self):
        tasks = tasks_of(task(6739, delivered_checks=[
            meta_entry(*TERMINAL), meta_entry(*CITES_6706), meta_entry(*CITES_6711),
            {"kind": "grep", "pattern": "nameless", "paths": ["z"]},
            "not-a-dict"]))
        report = run([omega_sidecar()], tasks)
        self.assertEqual(report.findings, [])


class DescriptorMismatchTest(unittest.TestCase):
    def test_same_name_different_pattern_and_paths(self):
        drifted = dict(meta_entry(*TERMINAL), pattern="SHIPPED", paths=["docs/other.md"])
        tasks = tasks_of(task(6739, delivered_checks=[
            drifted, meta_entry(*CITES_6706), meta_entry(*CITES_6711)]))
        report = run([omega_sidecar()], tasks)
        self.assertEqual(kinds(report), [Kind.DESCRIPTOR_MISMATCH])
        finding = report.findings[0]
        self.assertEqual(finding.differing_fields, ("paths", "pattern"))
        self.assertEqual(finding.capability, TERMINAL[0])
        self.assertEqual(finding.label, "ω")
        self.assertIs(finding.disposition, Disp.LIVE)

    def test_a_key_only_one_side_carries_with_a_real_value_differs(self):
        # Comparison is over the union of keys: a schema key neither side's
        # author anticipated still takes part.
        extended = dict(meta_entry(*TERMINAL), premise="a new schema key")
        tasks = tasks_of(task(6739, delivered_checks=[
            extended, meta_entry(*CITES_6706), meta_entry(*CITES_6711)]))
        report = run([omega_sidecar()], tasks)
        self.assertEqual(kinds(report), [Kind.DESCRIPTOR_MISMATCH])
        self.assertEqual(report.findings[0].differing_fields, ("premise",))

    def test_reason_key_is_not_compared(self):
        with_reason = dict(meta_entry(*TERMINAL), reason="metadata-side prose")
        tasks = tasks_of(task(6739, delivered_checks=[
            with_reason, meta_entry(*CITES_6706), meta_entry(*CITES_6711)]))
        self.assertEqual(run([omega_sidecar()], tasks).findings, [])


class CoTenancyTest(unittest.TestCase):
    def test_task_bound_by_two_sidecars_owns_the_union(self):
        first = ("first-sidecar-cap", grep_check("one", ["a.rs"]))
        second = ("second-sidecar-cap", grep_check("two", ["b.rs"]))
        sidecars = [
            sidecar("docs/prds/one.capability-manifest.yaml", [block("α", 7, [cap(*first)])]),
            sidecar("docs/prds/two.capability-manifest.yaml", [block("μ", 7, [cap(*second)])]),
        ]
        tasks = tasks_of(task(7, delivered_checks=[meta_entry(*first), meta_entry(*second)]))
        report = run(sidecars, tasks)
        self.assertNotIn(Kind.METADATA_ONLY, kinds(report))
        self.assertEqual(report.findings, [])


class MissingTaskTest(unittest.TestCase):
    def test_block_task_id_with_no_task_record(self):
        report = run([omega_sidecar()], {})
        self.assertEqual(kinds(report), [Kind.MISSING_TASK])
        finding = report.findings[0]
        self.assertEqual(finding.task_id, "6739")
        self.assertEqual(finding.label, "ω")
        self.assertEqual(finding.sidecar, SLT_RELPATH)
        self.assertIs(finding.disposition, Disp.LIVE)


class UnboundBlocksTest(unittest.TestCase):
    def test_external_and_unstamped_blocks_produce_no_finding(self):
        mech = ("mech-cap", grep_check("n", ["p"]))
        side = sidecar("docs/prds/mixed.capability-manifest.yaml", [
            block("α", None, [cap(*mech)], external_task_id="dark_factory:8275"),
            block("β", None, [cap(*mech)]),
            block("γ", None, [cap("manual-only", manual_check())]),
        ])
        report = run([side], {})
        self.assertEqual(report.findings, [])
        self.assertEqual(report.coverage.unstamped_blocks, 1)


class DispositionTest(unittest.TestCase):
    """One sidecar-only drift (#6751 shape) under each task status."""

    def report_for(self, status, **metadata):
        tasks = tasks_of(task(6739, status, delivered_checks=[meta_entry(*TERMINAL)],
                              **metadata))
        return run([omega_sidecar()], tasks)

    def test_cancelled_is_skipped(self):
        report = self.report_for("cancelled")
        self.assertEqual(report.findings, [])
        self.assertEqual(report.exemptions, [])
        self.assertEqual(report.coverage.skipped_cancelled, 1)

    def test_done_is_settled(self):
        report = self.report_for("done")
        self.assertEqual(kinds(report), [Kind.SIDECAR_ONLY, Kind.SIDECAR_ONLY])
        for finding in report.findings:
            self.assertIs(finding.disposition, Disp.SETTLED)

    def test_pending_and_blocked_are_live(self):
        for status in ("pending", "blocked", "in-progress"):
            with self.subTest(status=status):
                report = self.report_for(status)
                self.assertEqual(kinds(report), [Kind.SIDECAR_ONLY, Kind.SIDECAR_ONLY])
                for finding in report.findings:
                    self.assertIs(finding.disposition, Disp.LIVE)

    def test_deferred_standard_retired_is_exempt(self):
        report = self.report_for("deferred", x_e3_arm="standard-retired")
        self.assertEqual(report.findings, [])
        self.assertEqual(len(report.exemptions), 1)
        exemption = report.exemptions[0]
        self.assertEqual(exemption.task_id, "6739")
        self.assertEqual(exemption.label, "ω")
        self.assertEqual(exemption.sidecar, SLT_RELPATH)
        self.assertEqual(exemption.reason, dcd.STANDARD_RETIRED_REASON)

    def test_deferred_without_the_e3_mark_is_live(self):
        report = self.report_for("deferred")
        self.assertEqual(kinds(report), [Kind.SIDECAR_ONLY, Kind.SIDECAR_ONLY])
        for finding in report.findings:
            self.assertIs(finding.disposition, Disp.LIVE)
        self.assertEqual(report.exemptions, [])

    def test_standard_retired_mark_without_deferred_status_is_live(self):
        # A fired rollback puts the leaf back to pending: comparable again.
        report = self.report_for("pending", x_e3_arm="standard-retired")
        self.assertEqual(kinds(report), [Kind.SIDECAR_ONLY, Kind.SIDECAR_ONLY])
        self.assertEqual(report.exemptions, [])


if __name__ == "__main__":
    unittest.main()
