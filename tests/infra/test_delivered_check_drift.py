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

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPTS_DIR = REPO_ROOT / "scripts"
INFRA_DIR = REPO_ROOT / "tests" / "infra"
TOOL = SCRIPTS_DIR / "delivered_check_drift.py"

sys.path.insert(0, str(SCRIPTS_DIR))
sys.path.insert(0, str(INFRA_DIR))

import delivered_check_drift as dcd  # noqa: E402  (after sys.path manipulation)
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

    def test_escaping_prd_path_means_no_finding(self):
        report = run([x_sidecar()], x_tasks(unbound_candidate(prd_path="../docs/prds/x.md")))
        self.assertEqual(report.findings, [])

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
        self.assertIn("p3-multimodality-slot-cites-6706", result.stdout)
        self.assertIn(Disp.SETTLED.value, result.stdout.lower())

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


if __name__ == "__main__":
    unittest.main()
