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

import contextlib
import io
import json
import os
import subprocess
import sys
import tempfile
import types
import unittest
from pathlib import Path
from unittest import mock

import yaml

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPTS_DIR = REPO_ROOT / "scripts"
INFRA_DIR = REPO_ROOT / "tests" / "infra"
TOOL = SCRIPTS_DIR / "delivered_check_drift.py"

sys.path.insert(0, str(SCRIPTS_DIR))
sys.path.insert(0, str(INFRA_DIR))

import delivered_check_drift as dcd  # noqa: E402  (after sys.path manipulation)
import escalation_mcp  # noqa: E402
from reify_audit_closure_fixture import git  # noqa: E402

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
        # One block binds #6739, so that block is where the capability belongs.
        self.assertEqual(finding.sidecar, SLT_RELPATH)
        self.assertEqual(finding.label, "ω")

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


class DuplicateMetadataEntryTest(unittest.TestCase):
    """Two metadata entries of one name: the gate may run both, so neither may
    hide behind the other."""

    def report_for(self, *extra):
        tasks = tasks_of(task(6739, delivered_checks=[
            meta_entry(*TERMINAL), meta_entry(*CITES_6706), meta_entry(*CITES_6711), *extra]))
        return run([omega_sidecar()], tasks)

    def test_identical_duplicate_is_named(self):
        report = self.report_for(meta_entry(*TERMINAL))
        self.assertEqual(kinds(report), [Kind.DUPLICATE_METADATA_ENTRY])
        finding = report.findings[0]
        self.assertEqual(finding.capability, TERMINAL[0])
        self.assertEqual((finding.sidecar, finding.label, finding.task_id), (SLT_RELPATH, "ω", "6739"))
        self.assertIs(finding.disposition, Disp.LIVE)
        self.assertIn("identical", finding.detail)

    def test_drifting_duplicate_is_compared_against_the_sidecar(self):
        drifted = dict(meta_entry(*TERMINAL), pattern="SHIPPED")
        report = self.report_for(drifted)
        self.assertEqual(kinds(report), [Kind.DESCRIPTOR_MISMATCH, Kind.DUPLICATE_METADATA_ENTRY])
        mismatch, duplicate = report.findings
        self.assertEqual(mismatch.differing_fields, ("pattern",))
        self.assertIn("metadata entry 2 of 2", mismatch.detail)
        self.assertIn("differing in: pattern", duplicate.detail)

    def test_duplicate_of_a_metadata_only_name(self):
        extra = meta_entry("hand-added-check", grep_check("x", ["y"]))
        report = self.report_for(extra, dict(extra))
        self.assertEqual(kinds(report), [Kind.DUPLICATE_METADATA_ENTRY, Kind.METADATA_ONLY])

    def test_done_task_duplicate_is_settled(self):
        tasks = tasks_of(task(6739, "done", delivered_checks=[
            meta_entry(*TERMINAL), meta_entry(*TERMINAL), meta_entry(*CITES_6706),
            meta_entry(*CITES_6711)]))
        report = run([omega_sidecar()], tasks)
        self.assertEqual(kinds(report), [Kind.DUPLICATE_METADATA_ENTRY])
        self.assertIs(report.findings[0].disposition, Disp.SETTLED)


class CoTenancyTest(unittest.TestCase):
    FIRST = ("first-sidecar-cap", grep_check("one", ["a.rs"]))
    SECOND = ("second-sidecar-cap", grep_check("two", ["b.rs"]))
    ONE = "docs/prds/one.capability-manifest.yaml"
    TWO = "docs/prds/two.capability-manifest.yaml"

    def sidecars(self):
        return [sidecar(self.ONE, [block("α", 7, [cap(*self.FIRST)])]),
                sidecar(self.TWO, [block("μ", 7, [cap(*self.SECOND)])])]

    def test_task_bound_by_two_sidecars_owns_the_union(self):
        tasks = tasks_of(task(7, delivered_checks=[meta_entry(*self.FIRST),
                                                   meta_entry(*self.SECOND)]))
        report = run(self.sidecars(), tasks)
        self.assertNotIn(Kind.METADATA_ONLY, kinds(report))
        self.assertEqual(report.findings, [])

    def test_metadata_only_on_a_co_tenant_task_names_no_one_sidecar(self):
        # Neither block owns the stray entry, so the finding is located at the
        # task and lists every block that binds it.
        stray = meta_entry("stray-check", grep_check("s", ["s.rs"]))
        tasks = tasks_of(task(7, delivered_checks=[meta_entry(*self.FIRST),
                                                   meta_entry(*self.SECOND), stray]))
        report = run(self.sidecars(), tasks)
        self.assertEqual(kinds(report), [Kind.METADATA_ONLY])
        finding = report.findings[0]
        self.assertIsNone(finding.sidecar)
        self.assertIsNone(finding.label)
        self.assertEqual(finding.task_id, "7")
        self.assertIn(f"{self.ONE} α", finding.detail)
        self.assertIn(f"{self.TWO} μ", finding.detail)
        text = dcd.render_text(report)
        self.assertIn("LIVE metadata-only task #7 stray-check", text)
        self.assertIsNone(json.loads(dcd.render_json(report))["findings"][0]["sidecar"])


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


class DispositionOfTest(unittest.TestCase):
    def test_each_outcome_is_its_own_value(self):
        cases = [
            (task(1, "cancelled"), {}, dcd.Skip()),
            (task(1, "deferred", x_e3_arm="standard-retired"), {},
             dcd.Exempt(dcd.STANDARD_RETIRED_REASON)),
            (task(1, "pending", x_e3_arm="coarse"), {"unbound": True}, dcd.Exempt(dcd.COARSE_REASON)),
            (task(1, "pending", x_e3_arm="coarse"), {}, Disp.LIVE),
            (task(1, "done"), {}, Disp.SETTLED),
            (task(1, "pending"), {}, Disp.LIVE),
        ]
        for record, options, outcome in cases:
            with self.subTest(status=record.status, metadata=record.metadata, **options):
                self.assertEqual(dcd.disposition_of(record, **options), outcome)



# ── step-3: the reverse direction and the E3 granularity experiment ─────────

SSC_PRD = "docs/prds/v0_6/solution-set-completeness.md"
SSC_RELPATH = "docs/prds/v0_6/solution-set-completeness.capability-manifest.yaml"

SSC_ALPHA = ("completeness-vocabulary-carried", grep_check("Completeness::", ["crates/reify-eval/src"]))
SSC_GAMMA = ("two-root-solutions-enumerated", grep_check("enumerate_roots", ["crates/reify-solver/src"]))
SSC_EPSILON = ("branch-choice-surfaced", grep_check("BranchChoice", ["crates/reify-eval/src"]))
SSC_MU = ("co-tenancy-binding-honoured", grep_check("co_tenant", ["crates/reify-gui/src"]))
E3C2_CHECK = {"name": "two-root-fixtures-committed", "kind": "grep",
              "pattern": "ssc_two_roots_strict", "expect": "present",
              "paths": ["tests/prd-gate/fixtures"]}


def ssc_sidecar():
    """A subset of the 12-leaf E3 A/B sidecar, built inline: the committed
    file belongs to a running experiment and will be terminal-stamped."""
    return sidecar(SSC_RELPATH, [
        block("α", 6706, [cap(*SSC_ALPHA), cap("alpha-judgement", manual_check())]),
        block("γ", 6708, [cap(*SSC_GAMMA)]),
        block("ε", 6710, [cap(*SSC_EPSILON)]),
        block("μ", 6719, [cap(*SSC_MU)]),
    ], prd=SSC_PRD)


def ssc_tasks(**overrides):
    """The E3 task records; `overrides` maps a str id to replacement fields
    (status / metadata keys, None deleting a key)."""
    records = {
        6706: ("done", dict(x_e3_arm="coarse", x_e3_reused=True, prd_path=SSC_PRD,
                            prd_task_label="α", delivered_checks=[meta_entry(*SSC_ALPHA)])),
        6708: ("deferred", dict(x_e3_arm="standard-retired", prd_path=SSC_PRD,
                                prd_task_label="γ", delivered_checks=[meta_entry(*SSC_GAMMA)])),
        6710: ("deferred", dict(x_e3_arm="standard-retired", prd_path=SSC_PRD,
                                prd_task_label="ε")),
        6719: ("pending", dict(x_e3_arm="coarse", prd_path=SSC_PRD, prd_task_label="μ",
                               delivered_checks=[meta_entry(*SSC_MU)])),
        6900: ("pending", dict(x_e3_arm="coarse", prd_path=SSC_PRD,
                               prd_task_label="E3C2=γ+ε+λ", delivered_checks=[dict(E3C2_CHECK)])),
        6901: ("pending", dict(x_e3_arm="coarse", prd_path=SSC_PRD, prd_task_label="E3C3=β+δ")),
    }
    out = {}
    for task_id, (status, metadata) in records.items():
        change = dict(overrides.get(str(task_id), {}))
        status = change.pop("status", status)
        metadata = dict(metadata)
        for key, value in change.items():
            if value is None:
                metadata.pop(key, None)
            else:
                metadata[key] = value
        out[str(task_id)] = dcd.TaskRecord(str(task_id), status, metadata)
    return out


def exemption_index(report):
    return {(e.task_id, e.reason) for e in report.exemptions}


class SolutionSetCompletenessTest(unittest.TestCase):
    def test_the_experiment_as_it_stands_yields_zero_findings(self):
        report = run([ssc_sidecar()], ssc_tasks())
        self.assertEqual(report.findings, [])
        exempt = exemption_index(report)
        self.assertIn(("6708", dcd.STANDARD_RETIRED_REASON), exempt)
        self.assertIn(("6710", dcd.STANDARD_RETIRED_REASON), exempt)
        self.assertIn(("6900", dcd.COARSE_REASON), exempt)
        self.assertNotIn("6901", {e.task_id for e in report.exemptions})
        coarse = [e for e in report.exemptions if e.task_id == "6900"]
        self.assertEqual(len(coarse), 1)
        self.assertEqual(coarse[0].sidecar, SSC_RELPATH)
        self.assertEqual(coarse[0].label, "E3C2=γ+ε+λ")

    def test_fired_rollback_makes_a_retired_leaf_comparable_again(self):
        drifted = dict(meta_entry(*SSC_GAMMA), pattern="enumerate_all_roots")
        report = run([ssc_sidecar()], ssc_tasks(**{
            "6708": {"status": "pending", "delivered_checks": [drifted]}}))
        self.assertEqual(kinds(report), [Kind.DESCRIPTOR_MISMATCH])
        finding = report.findings[0]
        self.assertEqual(finding.task_id, "6708")
        self.assertIs(finding.disposition, Disp.LIVE)

    def test_composite_label_alone_keeps_a_coarse_producer_exempt(self):
        report = run([ssc_sidecar()], ssc_tasks(**{"6900": {"x_e3_arm": None}}))
        self.assertEqual(report.findings, [])
        self.assertIn(("6900", dcd.COARSE_REASON), exemption_index(report))

    def test_without_either_coarse_mark_the_producer_is_unbound(self):
        report = run([ssc_sidecar()], ssc_tasks(**{
            "6900": {"x_e3_arm": None, "prd_task_label": "γ2"}}))
        self.assertEqual(kinds(report), [Kind.UNBOUND_TASK])
        finding = report.findings[0]
        self.assertEqual(finding.task_id, "6900")
        self.assertEqual(finding.sidecar, SSC_RELPATH)
        self.assertIs(finding.disposition, Disp.LIVE)
        self.assertNotIn("6900", {e.task_id for e in report.exemptions})

    def test_a_bound_coarse_task_stays_compared(self):
        # The coarse exemption is reverse-only: #6719 is bound by block μ.
        drifted = dict(meta_entry(*SSC_MU), paths=["crates/elsewhere"])
        report = run([ssc_sidecar()], ssc_tasks(**{"6719": {"delivered_checks": [drifted]}}))
        self.assertEqual(kinds(report), [Kind.DESCRIPTOR_MISMATCH])
        self.assertEqual(report.findings[0].task_id, "6719")
        self.assertEqual(report.findings[0].differing_fields, ("paths",))

    def test_coverage_counts_every_counter(self):
        # #6719 is cancelled here, so only #6706 is compared (one pair);
        # #6708/#6710 are exempt. #6710 and #6901 carry no delivered_checks, so
        # the stamper's reverse population is #6706, #6708, #6719 and #6900.
        report = run([ssc_sidecar()], ssc_tasks(**{"6719": {"status": "cancelled"}}))
        self.assertEqual(report.coverage, dcd.Coverage(
            sidecars_swept=1, bound_blocks=4, unstamped_blocks=0, external_blocks=0,
            tasks_compared=1, pairs_compared=1, reverse_population=4,
            reverse_unresolvable=0, skipped_cancelled=1))


X_PRD = "docs/prds/x.md"
X_RELPATH = "docs/prds/x.capability-manifest.yaml"
X_CHECK = ("x-check", grep_check("needle", ["src/x.rs"]))


def x_sidecar():
    return sidecar(X_RELPATH, [block("α", 55, [cap(*X_CHECK)])], prd=X_PRD)


def x_tasks(candidate):
    return tasks_of(task(55, delivered_checks=[meta_entry(*X_CHECK)]), candidate)


def unbound_candidate(status="pending", **overrides):
    metadata = dict(prd_path=X_PRD, prd_task_label="β",
                    delivered_checks=[meta_entry("beta-check", grep_check("b", ["src/b.rs"]))])
    for key, value in overrides.items():
        if value is None:
            metadata.pop(key, None)
        else:
            metadata[key] = value
    return task(77, status, **metadata)


class ReverseTest(unittest.TestCase):
    def test_task_naming_a_swept_sidecar_that_binds_it_nowhere_is_unbound(self):
        report = run([x_sidecar()], x_tasks(unbound_candidate()))
        self.assertEqual(kinds(report), [Kind.UNBOUND_TASK])
        finding = report.findings[0]
        self.assertEqual(finding.task_id, "77")
        self.assertEqual(finding.sidecar, X_RELPATH)
        self.assertEqual(finding.label, "β")
        self.assertIs(finding.disposition, Disp.LIVE)

    def test_task_without_prd_task_label_is_outside_the_population(self):
        report = run([x_sidecar()], x_tasks(unbound_candidate(prd_task_label=None)))
        self.assertEqual(report.findings, [])

    def test_task_with_empty_delivered_checks_is_outside_the_population(self):
        report = run([x_sidecar()], x_tasks(unbound_candidate(delivered_checks=[])))
        self.assertEqual(report.findings, [])

    def test_sidecar_not_swept_means_no_finding(self):
        report = run([x_sidecar()], x_tasks(unbound_candidate(prd_path="docs/prds/other.md")))
        self.assertEqual(report.findings, [])

    def test_escaping_prd_path_means_no_finding_and_is_counted(self):
        report = run([x_sidecar()], x_tasks(unbound_candidate(prd_path="../docs/prds/x.md")))
        self.assertEqual(report.findings, [])
        self.assertEqual(report.coverage.reverse_unresolvable, 1)
        self.assertEqual(report.coverage.reverse_population, 0)

    def test_absolute_prd_path_under_root_derives_the_same_sidecar(self):
        absolute = str(ROOT / X_PRD)
        report = run([x_sidecar()], x_tasks(unbound_candidate(prd_path=absolute)))
        self.assertEqual(kinds(report), [Kind.UNBOUND_TASK])
        self.assertEqual(report.findings[0].sidecar, X_RELPATH)

    def test_derived_sidecar_rule(self):
        self.assertEqual(dcd.derived_sidecar(X_PRD, ROOT), X_RELPATH)
        self.assertEqual(dcd.derived_sidecar(str(ROOT / X_PRD), ROOT), X_RELPATH)
        for bad in (None, "", 7, "docs/\0x.md", "../x.md", "/elsewhere/x.md"):
            with self.subTest(prd_path=bad):
                self.assertIsNone(dcd.derived_sidecar(bad, ROOT))

    def test_cancelled_unbound_task_is_skipped(self):
        report = run([x_sidecar()], x_tasks(unbound_candidate("cancelled")))
        self.assertEqual(report.findings, [])
        self.assertEqual(report.exemptions, [])

    def test_done_unbound_task_is_settled(self):
        report = run([x_sidecar()], x_tasks(unbound_candidate("done")))
        self.assertEqual(kinds(report), [Kind.UNBOUND_TASK])
        self.assertIs(report.findings[0].disposition, Disp.SETTLED)

    def test_bound_task_is_not_unbound(self):
        bound = task(55, prd_path=X_PRD, prd_task_label="α",
                     delivered_checks=[meta_entry(*X_CHECK)])
        report = run([x_sidecar()], tasks_of(bound))
        self.assertEqual(report.findings, [])



# ── step-5: discovery, the snapshot source and the CLI ───────────────────────

A_YAML = """\
prd: docs/prds/a.md
schema_version: 1
tasks:
- label: α
  task_id: 101
  title: clean leaf
  capabilities:
  - name: a-check
    binding: prose
    verdict: PASS
    delivered_check:
      kind: grep
      pattern: alpha_symbol
      paths:
      - src/a.rs
      expect: present
      script: null
      args: []
      timeout_secs: null
"""

B_YAML = """\
prd: docs/prds/v0_6/b.md
schema_version: 1
tasks:
- label: ω
  task_id: 6739
  title: 'P4-omega: PRD close'
  capabilities:
  - name: terminal-vocabulary-is-closed
    binding: prose
    verdict: PASS
    delivered_check:
      kind: grep
      pattern: SHIPPED|SUPERSEDED|WITHDRAWN
      paths:
      - docs/prds/v0_6/b.md
      expect: present
  - name: cancelled-sibling-counts-as-satisfied
    binding: prose
    verdict: PASS
    delivered_check:
      kind: manual
      reason: a scheduler-disposition rule
  - name: p3-multimodality-slot-cites-6706
    binding: prose
    verdict: PASS
    delivered_check:
      kind: grep
      pattern: 'Completeness vocabulary.*#6706'
      paths:
      - docs/prds/v0_6/b.md
      expect: present
"""

C_YAML = "prd: docs/prds/c.md\ntasks: [unclosed\n"

D_YAML = """\
prd: docs/prds/d.md
schema_version: 1
tasks:
- label: δ
  task_id: 9901
  capabilities:
  - name: untracked-only-capability
    binding: prose
    verdict: PASS
    delivered_check:
      kind: grep
      pattern: never
      paths:
      - src/d.rs
      expect: present
"""

A_REL = "docs/prds/a.capability-manifest.yaml"
B_REL = "docs/prds/v0_6/b.capability-manifest.yaml"
C_REL = "docs/prds/c.capability-manifest.yaml"
D_REL = "docs/prds/d.capability-manifest.yaml"

A_META = {"name": "a-check", "kind": "grep", "pattern": "alpha_symbol",
          "paths": ["src/a.rs"], "expect": "present"}
B_TERMINAL_META = {"name": "terminal-vocabulary-is-closed", "kind": "grep",
                   "pattern": "SHIPPED|SUPERSEDED|WITHDRAWN",
                   "paths": ["docs/prds/v0_6/b.md"], "expect": "present"}


def snapshot_row(task_id, status, metadata):
    return {"id": task_id, "title": f"task {task_id}", "status": status, "metadata": metadata}


def full_snapshot(b_status="pending"):
    return {"tasks": [
        snapshot_row(101, "pending", {"delivered_checks": [A_META]}),
        snapshot_row(6739, b_status, {"delivered_checks": [B_TERMINAL_META]}),
        snapshot_row(9901, "pending", {}),
    ]}


class RepoFixture(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="dcd-")
        self.tmp = Path(self._tmp.name)
        self.repo = self.tmp / "repo"
        self.repo.mkdir()
        git(self.repo, "init", "-q", "-b", "main")

    def tearDown(self):
        self._tmp.cleanup()

    def write(self, relpath, text):
        path = self.repo / relpath
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def commit_files(self, files):
        for relpath, text in files.items():
            self.write(relpath, text)
        git(self.repo, "add", "--", *files)
        git(self.repo, "commit", "-q", "-m", "fixture")

    def snapshot(self, payload, name="snapshot.json"):
        path = self.tmp / name
        path.write_text(payload if isinstance(payload, str) else json.dumps(payload),
                        encoding="utf-8")
        return path

    def cli(self, *args, tasks_file=None):
        argv = [sys.executable, str(TOOL), "--root", str(self.repo)]
        if tasks_file is not None:
            argv += ["--tasks-file", str(tasks_file)]
        return subprocess.run(argv + list(args), capture_output=True, text=True,
                              encoding="utf-8", timeout=120)


class LoadSidecarsTest(RepoFixture):
    def test_tracked_sidecars_sorted_with_unparseable_one_errored(self):
        self.commit_files({A_REL: A_YAML, B_REL: B_YAML, C_REL: C_YAML,
                           "docs/prds/a.md": "# a\n", "docs/prds/notes.yaml": "x: 1\n"})
        self.write(D_REL, D_YAML)
        sidecars = dcd.load_sidecars(self.repo)
        self.assertEqual([s.relpath for s in sidecars], [A_REL, C_REL, B_REL])
        by_path = {s.relpath: s for s in sidecars}
        self.assertIsNone(by_path[A_REL].error)
        self.assertEqual(by_path[A_REL].doc["tasks"][0]["label"], "α")
        self.assertIsNone(by_path[C_REL].doc)
        self.assertTrue(by_path[C_REL].error)

    def test_a_document_without_a_tasks_list_is_errored(self):
        self.commit_files({A_REL: "prd: docs/prds/a.md\ntasks: 7\n",
                           C_REL: "- just\n- a list\n"})
        for sidecar_record in dcd.load_sidecars(self.repo):
            with self.subTest(relpath=sidecar_record.relpath):
                self.assertIsNone(sidecar_record.doc)
                self.assertTrue(sidecar_record.error)

    def test_git_failure_raises_discovery_error(self):
        not_a_repo = self.tmp / "plain"
        not_a_repo.mkdir()
        with self.assertRaises(dcd.DiscoveryError):
            dcd.load_sidecars(not_a_repo)

    def test_a_malformed_block_errors_the_sidecar(self):
        self.commit_files({A_REL: A_YAML.replace("  capabilities:\n", "  capabilities: oops\n", 1)
                           .split("  - name: a-check")[0]})
        [parsed] = dcd.load_sidecars(self.repo)
        self.assertIsNone(parsed.doc)
        self.assertIn("capabilities is not a list", parsed.error)

    def test_pure_python_loader_reads_the_same_documents(self):
        # PyYAML built without libyaml has no CSafeLoader; SafeLoader stands in.
        pure = types.SimpleNamespace(load=yaml.load, SafeLoader=yaml.SafeLoader,
                                     YAMLError=yaml.YAMLError)
        for relpath, text in ((A_REL, A_YAML), (B_REL, B_YAML)):
            with self.subTest(relpath=relpath):
                self.write(relpath, text)
                self.assertEqual(dcd.parse_sidecar(self.repo, relpath, pure),
                                 dcd.parse_sidecar(self.repo, relpath, yaml))
        # The two loaders word a parse error differently; both must report one.
        self.write(C_REL, C_YAML)
        for loader in (pure, yaml):
            parsed = dcd.parse_sidecar(self.repo, C_REL, loader)
            self.assertIsNone(parsed.doc)
            self.assertIn("Error", parsed.error)


class LoadSnapshotTest(RepoFixture):
    def test_rows_become_task_records_keyed_by_string_id(self):
        tasks = dcd.load_snapshot(self.snapshot(full_snapshot()))
        self.assertEqual(sorted(tasks), ["101", "6739", "9901"])
        record = tasks["6739"]
        self.assertEqual(record.task_id, "6739")
        self.assertEqual(record.status, "pending")
        self.assertEqual(record.metadata["delivered_checks"], [B_TERMINAL_META])

    def test_malformed_snapshots_raise_snapshot_error(self):
        for name, payload in [("not-json", "{not json"),
                              ("no-tasks", {"rows": []}),
                              ("tasks-not-list", {"tasks": {"101": {}}}),
                              ("row-without-id", {"tasks": [{"status": "pending"}]}),
                              ("metadata-not-dict", {"tasks": [snapshot_row(1, "pending", [1])]})]:
            with self.subTest(name=name):
                with self.assertRaises(dcd.SnapshotError):
                    dcd.load_snapshot(self.snapshot(payload, f"{name}.json"))

    def test_missing_snapshot_file_raises_snapshot_error(self):
        with self.assertRaises(dcd.SnapshotError):
            dcd.load_snapshot(self.tmp / "absent.json")


class CliTest(RepoFixture):
    def full_repo(self):
        self.commit_files({A_REL: A_YAML, B_REL: B_YAML, C_REL: C_YAML})
        self.write(D_REL, D_YAML)

    def test_live_drift_exits_one_and_names_each_finding(self):
        self.full_repo()
        result = self.cli(tasks_file=self.snapshot(full_snapshot()))
        self.assertEqual(result.returncode, 1, result.stderr)
        out = result.stdout
        self.assertIn("p3-multimodality-slot-cites-6706", out)
        self.assertIn("#6739", out)
        self.assertIn(Kind.SIDECAR_ONLY.value, out)
        self.assertIn(C_REL, out)
        self.assertIn(Kind.UNREADABLE_SIDECAR.value, out)
        self.assertNotIn("untracked-only-capability", out)
        self.assertNotIn(D_REL, out)

    def test_json_report(self):
        self.full_repo()
        result = self.cli("--json", tasks_file=self.snapshot(full_snapshot()))
        self.assertEqual(result.returncode, 1, result.stderr)
        report = json.loads(result.stdout)
        findings = report["findings"]
        sidecar_only = [f for f in findings if f["kind"] == Kind.SIDECAR_ONLY.value]
        self.assertEqual(len(sidecar_only), 1)
        self.assertEqual(sidecar_only[0], {
            "kind": Kind.SIDECAR_ONLY.value, "disposition": Disp.LIVE.value,
            "sidecar": B_REL, "task_id": "6739", "label": "ω",
            "capability": "p3-multimodality-slot-cites-6706", "differing_fields": [],
            "detail": sidecar_only[0]["detail"]})
        unreadable = [f for f in findings if f["kind"] == Kind.UNREADABLE_SIDECAR.value]
        self.assertEqual([f["sidecar"] for f in unreadable], [C_REL])
        self.assertEqual(unreadable[0]["disposition"], Disp.LIVE.value)
        self.assertEqual(len(findings), 2)
        self.assertEqual(report["exemptions"], [])
        self.assertEqual(report["coverage"]["sidecars_swept"], 3)

    def test_clean_repo_exits_zero(self):
        self.commit_files({A_REL: A_YAML})
        result = self.cli(tasks_file=self.snapshot(full_snapshot()))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_settled_only_findings_exit_zero_and_are_reported(self):
        self.commit_files({B_REL: B_YAML})
        result = self.cli(tasks_file=self.snapshot(full_snapshot(b_status="done")))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(f"SETTLED {Kind.SIDECAR_ONLY.value} {B_REL} ω task #6739 "
                      "p3-multimodality-slot-cites-6706", result.stdout)
        self.assertNotIn("LIVE findings", result.stdout)

    def test_no_tracked_sidecar_exits_two(self):
        self.commit_files({"README.md": "# nothing here\n"})
        self.write(D_REL, D_YAML)
        result = self.cli(tasks_file=self.snapshot(full_snapshot()))
        self.assertEqual(result.returncode, 2)
        self.assertTrue(result.stderr.strip())

    def test_malformed_snapshot_exits_two(self):
        self.commit_files({A_REL: A_YAML})
        for name, payload in [("bad", "{not json"), ("shape", {"rows": []})]:
            with self.subTest(name=name):
                result = self.cli(tasks_file=self.snapshot(payload, f"{name}.json"))
                self.assertEqual(result.returncode, 2)
                self.assertTrue(result.stderr.strip())

    def test_non_repo_root_exits_two(self):
        not_a_repo = self.tmp / "plain"
        not_a_repo.mkdir()
        argv = [sys.executable, str(TOOL), "--root", str(not_a_repo),
                "--tasks-file", str(self.snapshot(full_snapshot()))]
        result = subprocess.run(argv, capture_output=True, text=True, timeout=120)
        self.assertEqual(result.returncode, 2)
        self.assertTrue(result.stderr.strip())


class UnreadableSidecarAuditTest(unittest.TestCase):
    def test_errored_sidecar_is_one_live_finding(self):
        report = run([dcd.Sidecar(C_REL, None, "while parsing a flow sequence")], {})
        self.assertEqual(kinds(report), [Kind.UNREADABLE_SIDECAR])
        finding = report.findings[0]
        self.assertEqual(finding.sidecar, C_REL)
        self.assertIs(finding.disposition, Disp.LIVE)
        self.assertIsNone(finding.task_id)


def omega_doc(**changes):
    """omega_sidecar()'s document with block ω's keys replaced."""
    doc = omega_sidecar().doc
    return dict(doc, tasks=[dict(doc["tasks"][0], **changes)])


class SidecarSchemaTest(unittest.TestCase):
    """A parsed sidecar part of the wrong shape makes the sidecar unreadable
    (a LIVE finding naming the part), never a silent skip."""

    MALFORMED = [
        ("block-not-mapping", {"prd": SLT_PRD, "tasks": ["oops"]}, "tasks[0] is not a mapping"),
        ("capabilities-not-list", omega_doc(capabilities="oops"),
         "tasks[0] (label ω).capabilities is not a list"),
        ("capability-not-mapping", omega_doc(capabilities=["oops"]),
         "tasks[0] (label ω).capabilities[0] is not a mapping"),
        ("check-not-mapping", omega_doc(capabilities=[{"name": "c", "delivered_check": "grep"}]),
         "capabilities[0].delivered_check is not a mapping"),
        ("mechanical-without-name", omega_doc(capabilities=[{"delivered_check": TERMINAL[1]}]),
         "capabilities[0] has a mechanical delivered_check but no name"),
        ("task-id-bool", omega_doc(task_id=True), "task_id True is not an integer"),
        ("task-id-list", omega_doc(task_id=[6739]), "task_id [6739] is not an integer"),
        ("task-id-blank", omega_doc(task_id=" "), "task_id ' ' is not an integer"),
    ]

    def test_each_malformed_part_is_named_and_reported(self):
        for name, doc, expected in self.MALFORMED:
            with self.subTest(case=name):
                parsed = dcd.sidecar_from_doc(SLT_RELPATH, doc)
                self.assertIsNone(parsed.doc)
                self.assertIn(expected, parsed.error)
                tasks = tasks_of(task(6739, delivered_checks=[meta_entry(*TERMINAL)]))
                report = run([parsed], tasks)
                self.assertEqual(kinds(report), [Kind.UNREADABLE_SIDECAR])
                self.assertIs(report.findings[0].disposition, Disp.LIVE)

    def test_well_formed_variants_parse(self):
        valid = {
            "no-capabilities-key": {"prd": SLT_PRD, "tasks": [{"label": "α", "task_id": 1}]},
            "null-capabilities": omega_doc(capabilities=None),
            "prose-only-capability": omega_doc(capabilities=[{"name": "p"}]),
            "null-check": omega_doc(capabilities=[{"name": "p", "delivered_check": None}]),
            "unnamed-manual": omega_doc(capabilities=[{"delivered_check": manual_check()}]),
            "null-task-id": omega_doc(task_id=None),
            "string-task-id": omega_doc(task_id="6739"),
            "omega": omega_sidecar().doc,
        }
        for name, doc in valid.items():
            with self.subTest(case=name):
                self.assertIsNone(dcd.sidecar_from_doc(SLT_RELPATH, doc).error)

    def test_problems_beyond_the_limit_are_counted(self):
        parsed = dcd.sidecar_from_doc(SLT_RELPATH, {"tasks": ["x"] * 7})
        self.assertIn("tasks[4] is not a mapping", parsed.error)
        self.assertNotIn("tasks[5]", parsed.error)
        self.assertIn("and 2 more", parsed.error)

    def test_a_sidecar_cannot_be_built_around_a_malformed_doc(self):
        with self.assertRaises(ValueError):
            dcd.Sidecar(SLT_RELPATH, omega_doc(capabilities="oops"), None)
        with self.assertRaises(ValueError):
            dcd.Sidecar(SLT_RELPATH, None, None)



# ── step-7: the live fused-memory task source ────────────────────────────────

PROJECT_ROOT = "/fixture/project-root"


def carrier_row(task_id, status="pending", **metadata):
    """A find_tasks_by_metadata(include_rows=True) result row."""
    return {"task_id": task_id, "title": f"task {task_id}", "status": status,
            "priority": "medium", "updated_at": "2026-12-16T00:00:00Z",
            "metadata": metadata, "dependencies": []}


def get_task_row(task_id, status="pending", **metadata):
    return {"id": task_id, "title": f"task {task_id}", "status": status, "metadata": metadata}


class FakeFusedMemory:
    """A recording call_tool(name, arguments) answering from canned data. It
    serves find_tasks_by_metadata pages of its OWN page size, whatever limit
    is asked for, so a loop that advances by anything but 'returned' skips
    or repeats rows."""

    def __init__(self, carriers=(), known=None, page_size=2, fail=None):
        self.carriers = list(carriers)
        self.known = dict(known or {})  # str id -> get_task row
        self.page_size = page_size
        self.fail = dict(fail or {})
        self.calls = []

    def __call__(self, name, arguments):
        self.calls.append((name, dict(arguments)))
        if name in self.fail:
            raise self.fail[name]
        return getattr(self, "_" + name)(arguments)

    def _find_tasks_by_metadata(self, arguments):
        offset = arguments.get("offset", 0)
        page = self.carriers[offset:offset + self.page_size]
        return {"results": page, "tasks_with_key": len(self.carriers),
                "pagination": {"total": len(self.carriers), "offset": offset,
                               "page_size": self.page_size, "returned": len(page),
                               "has_more": offset + len(page) < len(self.carriers)}}

    def _get_statuses(self, arguments):
        return {"statuses": {i: self.known[i]["status"] for i in arguments["ids"] if i in self.known}}

    def _get_task(self, arguments):
        task_id = arguments["id"]
        if task_id not in self.known:
            raise escalation_mcp.EscalationError(
                "get_task", escalation_mcp.ReplyFault.REFUSED, f"TaskNotFoundError {task_id}")
        return self.known[task_id]

    def calls_to(self, name):
        return [arguments for called, arguments in self.calls if called == name]


class NeededTaskIdsTest(unittest.TestCase):
    def test_bound_ids_whose_blocks_carry_something_mechanical(self):
        mech = ("m", grep_check("n", ["p"]))
        sidecars = [
            sidecar("docs/prds/one.capability-manifest.yaml", [
                block("α", 11, [cap(*mech)]),
                block("β", 12, [cap("manual-only", manual_check())]),
                block("γ", 13, [cap("prose-only")]),
                block("δ", None, [cap(*mech)], external_task_id="dark_factory:1"),
                block("ε", None, [cap(*mech)]),
            ]),
            sidecar("docs/prds/two.capability-manifest.yaml", [
                block("μ", 12, [cap(*mech)]),
                block("ν", "abc", [cap(*mech)]),
            ]),
            dcd.Sidecar("docs/prds/broken.capability-manifest.yaml", None, "YAMLError"),
        ]
        self.assertEqual(dcd.needed_task_ids(sidecars), {"11", "12", "abc"})


class LoadLiveTasksTest(unittest.TestCase):
    def test_carriers_are_paged_by_returned_until_has_more_is_false(self):
        rows = [carrier_row(i, delivered_checks=[{"name": f"c{i}"}]) for i in (5, 6, 7, 8, 9)]
        fake = FakeFusedMemory(rows, page_size=2)
        tasks = dcd.load_live_tasks(fake, PROJECT_ROOT, set())
        self.assertEqual(sorted(tasks, key=int), ["5", "6", "7", "8", "9"])
        self.assertEqual(tasks["7"].metadata["delivered_checks"], [{"name": "c7"}])
        self.assertEqual(tasks["7"].status, "pending")
        finds = fake.calls_to("find_tasks_by_metadata")
        self.assertEqual([call["offset"] for call in finds], [0, 2, 4])
        for call in finds:
            self.assertEqual(call["key"], "delivered_checks")
            self.assertIs(call["include_rows"], True)
            self.assertEqual(call["project_root"], PROJECT_ROOT)
        self.assertEqual(fake.calls_to("get_task"), [])
        self.assertEqual(fake.calls_to("get_statuses"), [])

    def test_truncated_row_is_re_read_with_get_task(self):
        truncated = {"task_id": 6, "title": "task 6", "status": "pending", "truncated_row": True}
        fake = FakeFusedMemory(
            [carrier_row(5, delivered_checks=[{"name": "a"}]), truncated],
            known={"6": get_task_row(6, delivered_checks=[{"name": "big"}])})
        tasks = dcd.load_live_tasks(fake, PROJECT_ROOT, set())
        self.assertEqual(tasks["6"].metadata["delivered_checks"], [{"name": "big"}])
        self.assertEqual(fake.calls_to("get_task"), [{"id": "6", "project_root": PROJECT_ROOT}])

    def test_needed_non_carriers_go_through_one_census_then_get_task(self):
        fake = FakeFusedMemory(
            [carrier_row(5, delivered_checks=[{"name": "a"}])],
            known={"5": get_task_row(5, delivered_checks=[{"name": "a"}]),
                   "21": get_task_row(21, "deferred", prd_task_label="γ")})
        tasks = dcd.load_live_tasks(fake, PROJECT_ROOT, {"5", "21", "404"})
        self.assertEqual(sorted(tasks, key=int), ["5", "21"])
        self.assertEqual(tasks["21"].status, "deferred")
        self.assertNotIn("404", tasks)
        census = fake.calls_to("get_statuses")
        self.assertEqual(len(census), 1)
        self.assertEqual(sorted(census[0]["ids"]), ["21", "404"])
        self.assertEqual(census[0]["project_root"], PROJECT_ROOT)
        self.assertEqual(fake.calls_to("get_task"), [{"id": "21", "project_root": PROJECT_ROOT}])

    def test_census_omission_reaches_audit_as_missing_task(self):
        fake = FakeFusedMemory([])
        tasks = dcd.load_live_tasks(fake, PROJECT_ROOT, dcd.needed_task_ids([omega_sidecar()]))
        self.assertEqual(kinds(run([omega_sidecar()], tasks)), [Kind.MISSING_TASK])

    def test_transport_and_refusal_failures_become_task_source_errors(self):
        failures = [
            ("find_tasks_by_metadata", escalation_mcp.EscalationError(
                "find_tasks_by_metadata", escalation_mcp.ReplyFault.REFUSED, "boom")),
            ("find_tasks_by_metadata", OSError("connection refused")),
            ("get_statuses", TimeoutError("deadline")),
            ("get_task", escalation_mcp.EscalationError(
                "get_task", escalation_mcp.ReplyFault.TOOL_ERROR, "isError")),
        ]
        for tool, error in failures:
            with self.subTest(tool=tool, error=type(error).__name__):
                fake = FakeFusedMemory(
                    [carrier_row(5, delivered_checks=[{"name": "a"}])],
                    known={"21": get_task_row(21)}, fail={tool: error})
                with self.assertRaises(dcd.TaskSourceError) as caught:
                    dcd.load_live_tasks(fake, PROJECT_ROOT, {"21"})
                self.assertEqual(caught.exception.tool, tool)
                self.assertIn(tool, str(caught.exception))

    def test_malformed_payloads_become_task_source_errors(self):
        class Stalled(FakeFusedMemory):
            def _find_tasks_by_metadata(self, arguments):
                return {"results": [], "pagination": {"returned": 0, "has_more": True}}

        class Shapeless(FakeFusedMemory):
            def _find_tasks_by_metadata(self, arguments):
                return {"results": "not-a-list"}

        class BadRow(FakeFusedMemory):
            def _find_tasks_by_metadata(self, arguments):
                return {"results": [{"task_id": 5, "status": "pending", "metadata": [1]}],
                        "pagination": {"returned": 1, "has_more": False}}

        for fake_type in (Stalled, Shapeless, BadRow):
            with self.subTest(fake=fake_type.__name__):
                with self.assertRaises(dcd.TaskSourceError) as caught:
                    dcd.load_live_tasks(fake_type(), PROJECT_ROOT, set())
                self.assertEqual(caught.exception.tool, "find_tasks_by_metadata")


class LiveMainTest(RepoFixture):
    def run_main(self, argv, open_call_tool):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = dcd.main(argv, open_call_tool=open_call_tool)
        return code, out.getvalue(), err.getvalue()

    def argv(self, *extra):
        return ["--root", str(self.repo), "--project-root", PROJECT_ROOT,
                "--fused-memory-url", "http://fixture.invalid/mcp", *extra]

    def test_live_source_feeds_the_audit(self):
        self.commit_files({B_REL: B_YAML})
        fake = FakeFusedMemory([carrier_row(6739, delivered_checks=[B_TERMINAL_META])])
        opened = []

        def open_call_tool(url):
            opened.append(url)
            return fake

        code, out, _ = self.run_main(self.argv(), open_call_tool)
        self.assertEqual(code, dcd.EXIT_DRIFT)
        self.assertEqual(opened, ["http://fixture.invalid/mcp"])
        self.assertIn("p3-multimodality-slot-cites-6706", out)
        for call in fake.calls_to("find_tasks_by_metadata"):
            self.assertEqual(call["project_root"], PROJECT_ROOT)
        self.assertEqual({name for name, _ in fake.calls},
                         {"find_tasks_by_metadata"})

    def test_task_source_error_exits_two(self):
        self.commit_files({B_REL: B_YAML})
        fake = FakeFusedMemory(fail={"find_tasks_by_metadata": OSError("connection refused")})
        code, _, err = self.run_main(self.argv(), lambda url: fake)
        self.assertEqual(code, dcd.EXIT_UNRUNNABLE)
        self.assertIn("find_tasks_by_metadata", err)

    def test_failing_open_exits_two(self):
        self.commit_files({B_REL: B_YAML})

        def open_call_tool(url):
            raise dcd.TaskSourceError("session-open", "connection refused")

        code, _, err = self.run_main(self.argv(), open_call_tool)
        self.assertEqual(code, dcd.EXIT_UNRUNNABLE)
        self.assertIn("session-open", err)

    def test_unreachable_server_through_the_default_opener_exits_two(self):
        self.commit_files({B_REL: B_YAML})
        argv = ["--root", str(self.repo), "--project-root", PROJECT_ROOT,
                "--fused-memory-url", REFUSED_URL]
        with direct_connections():
            code, out, err = self.run_main(argv, None)
        self.assertEqual(code, dcd.EXIT_UNRUNNABLE)
        self.assertEqual(out, "")
        self.assertIn("session-open", err)

    def test_snapshot_source_never_opens_the_live_source(self):
        self.commit_files({A_REL: A_YAML})

        def open_call_tool(url):
            raise AssertionError("the live source was opened")

        code, _, _ = self.run_main(
            self.argv("--tasks-file", str(self.snapshot(full_snapshot()))), open_call_tool)
        self.assertEqual(code, dcd.EXIT_CLEAN)


# Nothing listens on port 1, so a connection is refused at once.
REFUSED_URL = "http://127.0.0.1:1/mcp"


def direct_connections():
    """Keep an inherited proxy setting from routing REFUSED_URL elsewhere."""
    return mock.patch.dict(os.environ, {"no_proxy": "*", "NO_PROXY": "*"})


class OpenFusedMemoryTest(unittest.TestCase):
    def test_unreachable_server_is_a_session_open_task_source_error(self):
        with direct_connections(), self.assertRaises(dcd.TaskSourceError) as caught:
            dcd.open_fused_memory(REFUSED_URL)
        self.assertEqual(caught.exception.tool, "session-open")
        self.assertIn(REFUSED_URL, str(caught.exception))


class StamperRootTest(RepoFixture):
    """The reverse pass resolves prd_path under the task store's project root,
    as commit_planning does, whichever checkout's sidecars are swept."""

    def setUp(self):
        super().setUp()
        self.commit_files({A_REL: A_YAML})
        self.linked = self.tmp / "linked"
        git(self.repo, "worktree", "add", "-q", "-b", "side", str(self.linked))
        absolute_prd = str(self.repo.resolve() / "docs/prds/a.md")
        self.tasks_file = self.snapshot({"tasks": [
            snapshot_row(101, "pending", {"delivered_checks": [A_META]}),
            snapshot_row(77, "pending", {
                "prd_path": absolute_prd, "prd_task_label": "β",
                "delivered_checks": [{"name": "b", "kind": "grep", "pattern": "b"}]}),
        ]})

    def run_json(self, *extra):
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            code = dcd.main(["--root", str(self.linked), "--tasks-file", str(self.tasks_file),
                             "--json", *extra])
        return code, json.loads(out.getvalue())

    def test_absolute_prd_path_under_the_main_checkout_is_read_from_a_linked_worktree(self):
        code, report = self.run_json()
        self.assertEqual(code, dcd.EXIT_DRIFT)
        self.assertEqual([(f["kind"], f["task_id"], f["sidecar"]) for f in report["findings"]],
                         [(Kind.UNBOUND_TASK.value, "77", A_REL)])
        self.assertEqual(report["coverage"]["reverse_population"], 1)
        self.assertEqual(report["coverage"]["reverse_unresolvable"], 0)

    def test_a_prd_path_outside_the_project_root_is_counted_not_dropped(self):
        code, report = self.run_json("--project-root", str(self.linked))
        self.assertEqual(code, dcd.EXIT_CLEAN)
        self.assertEqual(report["findings"], [])
        self.assertEqual(report["coverage"]["reverse_population"], 0)
        self.assertEqual(report["coverage"]["reverse_unresolvable"], 1)


class LiveDefaultsTest(RepoFixture):
    def test_default_project_root_of_a_linked_worktree_is_the_main_checkout(self):
        self.commit_files({A_REL: A_YAML})
        linked = self.tmp / "linked"
        git(self.repo, "worktree", "add", "-q", "-b", "side", str(linked))
        self.assertEqual(dcd.default_project_root(linked), self.repo.resolve())
        self.assertEqual(dcd.default_project_root(self.repo), self.repo.resolve())

    def test_fused_memory_url_resolution(self):
        env = {"FUSED_MEMORY_URL": "http://env.invalid/mcp"}
        self.assertEqual(dcd.fused_memory_url("http://flag.invalid/mcp", env),
                         "http://flag.invalid/mcp")
        self.assertEqual(dcd.fused_memory_url(None, env), "http://env.invalid/mcp")
        self.assertEqual(dcd.fused_memory_url(None, {}), "http://127.0.0.1:8002/mcp")


if __name__ == "__main__":
    unittest.main()
