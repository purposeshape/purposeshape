#!/usr/bin/env python3
"""
test_verify_narrowing_selection.py — the `narrowing` and `infra_selection`
sections of the Python --print-scope record, in the shared clone (S18 β, task
9097; PRD docs/prds/v0_6/verify-structured-plan-and-role-table.md D5, D6, D13,
D14).

Every check drives a public seam as a subprocess: `python3 -I -B
scripts/verify.py ... --print-scope` direct and scripts/verify.sh, the shim the
gate runs, for its `--print-plan` text. This module never imports
reify_verify. The record and the text plan are two projections of one plan:
the closure, the narrowing, the vitest lane and the selective-infra leaves,
degraded inputs included, must read the same in both. Both projections render
one plan, so agreement alone pins no selector: each scenario also states the
narrowing or the leaves it must produce. The consolidatable crate set, whose
test units select the harness-layout member, is probed through the manifests that
declare it, and its failure through the lib function the planner calls,
harness_layout_consolidatable_crates. The lock-charter leaf is
probed through the allowlist of the guard the planner asks, scripts/lock-charter-guard.sh. Which paths feed
the reify-audit ratchets is tests/infra/test_verify_audit_scope.py's subject.

The shared clone, the hermetic env and the side-by-side runner live in
tests/infra/scope_record_harness.py. The clone replays `cargo metadata`
answers through tests/infra/cargo_metadata_replay.py.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_narrowing_selection.sh.
"""

import os
import re
import sys
import tempfile
import unittest
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from cargo_metadata_replay import ReplayMode  # noqa: E402
from scope_record_harness import (  # noqa: E402
    BRANCH_SCOPE,
    CLOSURE_WITHOUT_GUI,
    DOCS_PATH,
    ERROR_PREFIX,
    GATHER_FAILURES,
    NARROWING_HEADER,
    STAGED_SCOPE,
    FailingGit,
    InClone,
    base_env,
    discard_clone,
    header_fields,
    leaf_globs,
    scope_record,
)

RETRY_SPECS_MARK = "REIFY_GUI_RETRY_SPECS"
SELECTED_LEAF = re.compile(
    r'\( for _vt in (\S+); do \[ -f "\$_vt" \] \|\| continue; '
    r"((?:[A-Za-z_][A-Za-z0-9_]*=\S* )*)timeout "
)
LAYOUT_LEAF = "tests/infra/test_harness_layout.sh"
CRATE_SET_LIB = "tests/infra/harness-layout-lib.sh"
CONSOLIDATABLE_CRATE_TEST = "crates/reify-eval/tests/zz_probe.rs"
INFRA_MAP = "scripts/verify-pipeline-infra-tests.txt"
MAPPED_ARTIFACT = "scripts/verify-pipeline-guard.sh"
MAPPED_ARTIFACT_LEAF = "tests/infra/test_verify_pipeline_guard.sh"
CLOSURE_WITH_GUI = "crates/reify-eval/src/lib.rs"
WARNING_PREFIX = "verify.sh: WARNING — "
LOCK_CHARTER_GUARD = "scripts/lock-charter-guard.sh"
LOCK_CHARTER_EXTS = re.compile(r'^_EXTS="', re.MULTILINE)
OFF_ALLOWLIST_EXTENSION = "zzprobe"
OFF_ALLOWLIST_PATH = f"docs/zz-probe.{OFF_ALLOWLIST_EXTENSION}"
ALLOWLISTED_PATH = "docs/zz-probe.md"
NON_ASCII_ALLOWLISTED_PATH = "docs/zz-prob\u00e9.md"


def tearDownModule():
    discard_clone()


def plan_narrowing(stdout):
    """A text plan's one-line `# narrowing —` header, its crate lists comma-joined."""
    fields = header_fields(stdout, NARROWING_HEADER)
    return {
        "narrow_active": int(fields["NARROW_ACTIVE"]),
        "affected": crate_list(fields["affected"]),
        "closure": crate_list(fields["closure"]),
        "from_diff": int(fields["from_diff"]),
        "run_gui_vitest": int(header_fields(stdout)["RUN_GUI_VITEST"]),
    }


def crate_list(text):
    return text.split(",") if text else []


def plan_leaves(stdout):
    """A text plan's selective-infra leaves, in plan order, as (glob, {name: value})."""
    return [
        (glob, dict(token.split("=", 1) for token in assignments.split()))
        for glob, assignments in SELECTED_LEAF.findall(stdout)
    ]


def python_leaves(record):
    return [(leaf["glob"], leaf["env"]) for leaf in record["infra_selection"]]


class TestNarrowingMatchesPlanText(InClone):
    """The record's closure, narrowing and vitest lane, as the shim's text plan states them."""

    CARGO_METADATA_REPLAY = ReplayMode.SERVE

    def assert_narrowing(self, scope, change=None, env=None, flags=(), label=""):
        if change is not None:
            change(self.clone)
        record, py, shim = self.side_by_side(scope, env, flags)
        expected = plan_narrowing(shim.stdout)
        narrowing = record["narrowing"]
        for key, value in expected.items():
            self.assertEqual(narrowing[key], value, f"{label}: {key}")
        self.assert_record_stderr_within_plan_stderr(py, shim, label)
        return narrowing, py, shim

    def test_staged_crate_computes_the_closure(self):
        narrowing, _, _ = self.assert_narrowing("staged", lambda c: c.stage(CLOSURE_WITHOUT_GUI))
        self.assertEqual((narrowing["from_diff"], narrowing["narrow_active"]), (1, 0))
        self.assertGreater(len(narrowing["closure"]), 1, "premise: a multi-crate closure")
        self.assertIn("reify-doc", narrowing["closure"])
        self.assertEqual(narrowing["run_gui_vitest"], 0, "a closure without reify-gui skips vitest")

    def test_staged_narrow_narrows_to_the_closure(self):
        narrowing, _, _ = self.assert_narrowing(
            "staged", lambda c: c.stage(CLOSURE_WITHOUT_GUI), flags=("--narrow",)
        )
        self.assertEqual(narrowing["narrow_active"], 1)
        self.assertEqual(narrowing["affected"], narrowing["closure"])
        self.assertEqual(narrowing["packages"], narrowing["closure"])

    def test_branch_narrows(self):
        def change(clone):
            clone.start_branch()
            clone.commit_change(CLOSURE_WITHOUT_GUI)

        narrowing, _, _ = self.assert_narrowing("branch", change)
        self.assertEqual(narrowing["narrow_active"], 1)

    def branch_closure(self, change):
        """The affected closure of the branch `change` builds, as a set; it must be a crate list, not ALL."""
        self.clone.reset()
        narrowing, _, _ = self.assert_narrowing("branch", change)
        self.assertEqual((narrowing["from_diff"], narrowing["narrow_active"]), (1, 1), narrowing)
        return set(narrowing["closure"])

    def test_a_branch_rename_keeps_the_crate_that_lost_the_file(self):
        moved = "crates/reify-gcode/src/zz_probe.rs"
        self.assertNotIn(
            "reify-doc", self.branch_closure(branch_commit(moved)),
            "premise: a file added to reify-gcode does not reach reify-doc",
        )
        self.assertIn("reify-doc", self.branch_closure(branch_rename("crates/reify-doc/src/util.rs", moved)))

    def test_a_branch_spec_rename_keeps_the_crates_that_read_the_spec(self):
        def change(clone):
            branch_rename("docs/reify-language-spec.md", ALLOWLISTED_PATH)(clone)
            clone.commit_change(CLOSURE_WITHOUT_GUI)

        readers = {"reify-spec-conformance", "tree-sitter-reify", "reify-syntax"}
        self.assertLessEqual({"reify-doc", *readers}, self.branch_closure(change))

    def test_computed_empty_closure(self):
        narrowing, _, _ = self.assert_narrowing("staged", lambda c: c.stage("tests/infra/test_helpers.sh"))
        self.assertEqual((narrowing["from_diff"], narrowing["closure"]), (1, []))
        self.assertEqual(narrowing["run_gui_vitest"], 1, "gui_path_signal still runs vitest")

    def test_a_closure_reaching_reify_gui_runs_vitest(self):
        narrowing, _, _ = self.assert_narrowing("staged", lambda c: c.stage(CLOSURE_WITH_GUI))
        self.assertIn("reify-gui", narrowing["closure"])
        self.assertEqual(narrowing["run_gui_vitest"], 1)

    def test_the_override_shapes(self):
        """The override is taken verbatim; ALL and a blank one narrow nothing."""
        expected = {
            "reify-eval": (1, ["reify-eval"], ["reify-eval"], 0),
            "   ": (0, [], [], 1),
            "*": (1, ["*"], ["*"], 1),
            "ALL": (0, ["ALL"], [], 1),
            "reify-gui": (1, ["reify-gui"], ["reify-gui"], 1),
            "reify-eval\nreify-gui": (1, ["reify-eval", "reify-gui"], ["reify-eval", "reify-gui"], 1),
        }
        for override, (narrow_active, affected, packages, run_gui_vitest) in expected.items():
            with self.subTest(override=override):
                self.clone.reset()
                narrowing, _, _ = self.assert_narrowing(
                    "staged",
                    lambda c: c.stage(CLOSURE_WITHOUT_GUI),
                    env=base_env(REIFY_AFFECTED_CRATES_OVERRIDE=override),
                    flags=("--narrow",),
                    label=f"override {override!r}",
                )
                self.assertEqual(narrowing["from_diff"], 0)
                self.assertEqual(
                    (narrowing["narrow_active"], narrowing["affected"], narrowing["packages"],
                     narrowing["run_gui_vitest"]),
                    (narrow_active, affected, packages, run_gui_vitest),
                )

    def test_retry_specs_without_a_vitest_lane_warn(self):
        env = base_env(REIFY_GUI_RETRY_SPECS="src/__tests__/bridge.test.ts")
        narrowing, py, shim = self.assert_narrowing("staged", lambda c: c.stage(DOCS_PATH), env=env)
        self.assertEqual(narrowing["run_gui_vitest"], 0)
        py_warnings = [line for line in py.stderr.splitlines() if RETRY_SPECS_MARK in line]
        shim_warnings = [line for line in shim.stderr.splitlines() if RETRY_SPECS_MARK in line]
        self.assertEqual(len(py_warnings), 1, py.stderr)
        self.assertEqual(py_warnings, shim_warnings)

    def test_retry_specs_force_the_vitest_lane(self):
        env = base_env(REIFY_GUI_RETRY_SPECS="src/__tests__/bridge.test.ts")
        narrowing, py, _ = self.assert_narrowing("staged", lambda c: c.stage(CLOSURE_WITHOUT_GUI), env=env)
        self.assertEqual(narrowing["run_gui_vitest"], 1)
        self.assertNotIn(RETRY_SPECS_MARK, py.stderr)

    def test_no_closure_without_rust(self):
        narrowing, _, _ = self.assert_narrowing("staged", lambda c: c.stage(DOCS_PATH))
        self.assertEqual((narrowing["from_diff"], narrowing["closure"]), (0, []))

    def test_scope_all(self):
        narrowing, _, _ = self.assert_narrowing("all")
        self.assertEqual(narrowing["run_gui_vitest"], 1)

    def test_a_fail_wide_scope_never_reads_a_closure(self):
        rename_failure = next(case for case in GATHER_FAILURES if case.git.label == "staged rename source")
        with tempfile.TemporaryDirectory() as scratch:
            env = rename_failure.git.env(Path(scratch))
            narrowing, _, _ = self.assert_narrowing(
                "staged", lambda c: c.stage(CLOSURE_WITHOUT_GUI), env=env
            )
        self.assertEqual((narrowing["from_diff"], narrowing["run_gui_vitest"]), (0, 1))


def staged(*paths):
    def change(clone):
        for path in paths:
            clone.stage(path)

    return change


def staged_rename(source, destination):
    """Stage `git mv source destination`."""
    return lambda clone: clone.git("mv", "--", source, destination)


def staged_manifest_rename(clone):
    """Stage the rename of a manifest the workspace does not hold: a plan needs every member's."""
    clone.commit_change("docs/zz-probe/Cargo.toml", "[package]\n")
    clone.git("mv", "--", "docs/zz-probe/Cargo.toml", "docs/zz-probe/manifest.toml")


def branch_commit(*paths, removed=()):
    """Start a branch at HEAD, then commit `paths` (appended or created) and `removed`."""

    def change(clone):
        clone.start_branch()
        for path in paths:
            clone.stage(path)
        for path in removed:
            clone.git("rm", "-q", "--", path)
        clone.commit("scope-record probe: branch change")

    return change


def branch_rename(source, destination):
    """Start a branch at HEAD, then commit `git mv source destination`."""

    def change(clone):
        clone.start_branch()
        clone.git("mv", "--", source, destination)
        clone.commit("scope-record probe: branch rename")

    return change


def branch_undeclare(scope_class, path):
    """Start a branch at HEAD, then commit the manifest `path` without its `scope_class` declaration."""

    def change(clone):
        clone.start_branch()
        manifest = clone.root / path
        text = manifest.read_text(encoding="utf-8")
        declaration = f"\n{scope_class} = true\n"
        assert text.count(declaration) == 1, f"premise: {path} declares {scope_class}"
        manifest.write_text(text.replace(declaration, "\n"), encoding="utf-8")
        clone.git("add", "--", path)
        clone.commit(f"scope-record probe: {path} drops {scope_class}")

    return change


MAPPED_DOC = "docs/notes/verify-pipeline-knobs.md"
MAPPED_DOC_LEAVES = ("tests/infra/test_verify_compile_gate.sh", "tests/infra/test_verify_policy.sh")
MAPPED_DOC_RENAMED = "docs/notes/zz-probe-knobs.md"
PTODO_STAGED = ("tests/infra/test_reify_audit_ptodo.sh", {"REIFY_PTODO_RATCHET_REQUIRED": "1"})
CITED_TEST_PATHS = ("tests/infra/test_cited_test_paths_resolve.sh", {})
CANONICAL_CONFIG_PATH = ("tests/infra/test_orchestrator_config_canonical_path.sh", {})
PRD_GATE_FIXTURE = "tests/prd-gate/fixtures/surface_finish_functional.ri"
EXAMPLE_RI = "examples/surface_finish_functional.ri"
MANIFEST_FIXTURE_CITATIONS = ("tests/infra/test_manifest_fixture_citations.sh", {})
LAYOUT = (LAYOUT_LEAF, {})
PDIAG = ("tests/infra/test_reify_audit_pdiag.sh", {})
PDOCCOVER = ("tests/infra/test_reify_audit_pdoccover.sh", {})
PDROP = ("tests/infra/test_reify_audit_pdrop.sh", {})
LOCK_CHARTER = ("tests/infra/test_lock_charter_guard.sh", {})
STAGED_WHOLE_TREE = (CITED_TEST_PATHS, CANONICAL_CONFIG_PATH, MANIFEST_FIXTURE_CITATIONS)
SELECTOR_LEAF_GLOBS = frozenset(
    glob
    for glob, _ in (
        PTODO_STAGED, CITED_TEST_PATHS, CANONICAL_CONFIG_PATH, MANIFEST_FIXTURE_CITATIONS,
        LAYOUT, PDIAG, PDOCCOVER, PDROP, LOCK_CHARTER,
    )
)


@dataclass(frozen=True)
class SelectionScenario:
    """A change, and the leaves it selects.

    `selected` is every leaf a built-in selector adds, in plan order, with its
    env. `mapped` names leaves the infra map must add too; the map's other
    rows are its own data, so they are not enumerated here.
    """

    scope: str
    change: Callable | None
    selected: tuple = ()
    mapped: tuple = ()


SELECTION_SCENARIOS = {
    "staged infra-map artifact": SelectionScenario(
        "staged", staged(MAPPED_ARTIFACT), (PTODO_STAGED, *STAGED_WHOLE_TREE), (MAPPED_ARTIFACT_LEAF,)
    ),
    "staged crate source": SelectionScenario(
        "staged", staged("crates/reify-doc/src/lib.rs"), (PTODO_STAGED, *STAGED_WHOLE_TREE)
    ),
    "staged docs only": SelectionScenario("staged", staged(DOCS_PATH), STAGED_WHOLE_TREE),
    "staged upper-case extension": SelectionScenario(
        "staged", staged("docs/Probe.TS"), (PTODO_STAGED, *STAGED_WHOLE_TREE, LOCK_CHARTER)
    ),
    "staged added path outside the allowlist": SelectionScenario(
        "staged", staged(OFF_ALLOWLIST_PATH), (*STAGED_WHOLE_TREE, LOCK_CHARTER)
    ),
    "staged added allowlisted path": SelectionScenario("staged", staged(ALLOWLISTED_PATH), STAGED_WHOLE_TREE),
    "staged added non-ASCII allowlisted path": SelectionScenario(
        "staged", staged(NON_ASCII_ALLOWLISTED_PATH), STAGED_WHOLE_TREE
    ),
    "staged deletion": SelectionScenario(
        "staged",
        lambda c: c.git("rm", "-q", "--", "crates/reify-doc/src/util.rs"),
        (PTODO_STAGED, *STAGED_WHOLE_TREE),
    ),
    "staged edit of a mapped doc": SelectionScenario(
        "staged", staged(MAPPED_DOC), STAGED_WHOLE_TREE, MAPPED_DOC_LEAVES
    ),
    "staged rename of a mapped doc": SelectionScenario(
        "staged", staged_rename(MAPPED_DOC, MAPPED_DOC_RENAMED), STAGED_WHOLE_TREE, MAPPED_DOC_LEAVES
    ),
    "branch rename of a mapped doc": SelectionScenario(
        "branch", branch_rename(MAPPED_DOC, MAPPED_DOC_RENAMED), (), MAPPED_DOC_LEAVES
    ),
    "staged crate source renamed to a doc": SelectionScenario(
        "staged",
        staged_rename("crates/reify-doc/src/util.rs", ALLOWLISTED_PATH),
        (PTODO_STAGED, *STAGED_WHOLE_TREE),
    ),
    "staged manifest renamed to another basename": SelectionScenario(
        "staged", staged_manifest_rename, (LAYOUT, *STAGED_WHOLE_TREE)
    ),
    "staged .task/ only": SelectionScenario("staged", lambda c: c.stage_ignored(".task/zz-scope-record")),
    "branch added top-level test": SelectionScenario(
        "branch", branch_commit(CONSOLIDATABLE_CRATE_TEST), (LAYOUT,)
    ),
    "branch modified harness root": SelectionScenario(
        "branch", branch_commit("crates/reify-eval/tests/harness_cache/main.rs"), (LAYOUT,)
    ),
    "branch modified consolidatable crate manifest": SelectionScenario(
        "branch", branch_commit("crates/reify-eval/Cargo.toml"), (LAYOUT,)
    ),
    "staged modified consolidatable crate manifest": SelectionScenario(
        "staged", staged("crates/reify-eval/Cargo.toml"), (LAYOUT, *STAGED_WHOLE_TREE)
    ),
    "branch consolidatable crate manifest drops its declaration": SelectionScenario(
        "branch", branch_undeclare("harness_consolidatable", "crates/reify-eval/Cargo.toml"), (LAYOUT,)
    ),
    "branch modified undeclared crate manifest": SelectionScenario(
        "branch", branch_commit("crates/reify-doc/Cargo.toml"), (LAYOUT,)
    ),
    "branch modified manifest outside crates/": SelectionScenario(
        "branch", branch_commit("gui/src-tauri/Cargo.toml"), (LAYOUT,)
    ),
    "branch modified standalone": SelectionScenario(
        "branch", branch_commit("crates/reify-eval/tests/achieved_repr_tol.rs")
    ),
    "branch added nested non-harness": SelectionScenario(
        "branch", branch_commit("crates/reify-eval/tests/common/zz.rs")
    ),
    "branch added non-consolidatable crate test": SelectionScenario(
        "branch", branch_commit("crates/reify-doc/tests/zz.rs")
    ),
    "branch new compiler source": SelectionScenario(
        "branch", branch_commit("crates/reify-compiler/src/zz.rs"), (PDIAG, PDOCCOVER, PDROP)
    ),
    "branch new compiler _tests source": SelectionScenario(
        "branch", branch_commit("crates/reify-compiler/src/zz_tests.rs"), (PDOCCOVER,)
    ),
    "branch pdiag baseline": SelectionScenario(
        "branch", branch_commit("crates/reify-audit/pdiag-baseline.txt"), (PDIAG,)
    ),
    "branch deleted pdoccover baseline": SelectionScenario(
        "branch",
        branch_commit(removed=("crates/reify-audit/pdoccover-baseline.txt",)),
        (PDOCCOVER,),
    ),
    "branch-only rust change": SelectionScenario(
        "branch", branch_commit("crates/reify-doc/src/lib.rs"), (PDIAG, PDROP)
    ),
    "branch added fixture": SelectionScenario(
        "branch", branch_commit("tests/prd-gate/fixtures/zz_probe.ri"), (MANIFEST_FIXTURE_CITATIONS,)
    ),
    "branch added crate fixture": SelectionScenario(
        "branch", branch_commit("crates/reify-cli/tests/fixtures/zz_probe.ri"), (MANIFEST_FIXTURE_CITATIONS,)
    ),
    "branch deleted fixture": SelectionScenario(
        "branch", branch_commit(removed=(PRD_GATE_FIXTURE,)), (MANIFEST_FIXTURE_CITATIONS,)
    ),
    "branch renamed a fixture out of a fixtures directory": SelectionScenario(
        "branch", branch_rename(PRD_GATE_FIXTURE, "examples/zz_probe.ri"), (MANIFEST_FIXTURE_CITATIONS,)
    ),
    "branch edited markdown capability manifest": SelectionScenario(
        "branch",
        branch_commit("docs/prds/v0_6/implicit-solids.capability-manifest.md"),
        (MANIFEST_FIXTURE_CITATIONS,),
    ),
    "branch edited yaml capability manifest": SelectionScenario(
        "branch",
        branch_commit("docs/prds/v0_6/implicit-solids.capability-manifest.yaml"),
        (MANIFEST_FIXTURE_CITATIONS,),
    ),
    "branch edited .ri outside a fixtures directory": SelectionScenario("branch", branch_commit(EXAMPLE_RI)),
    "branch deleted .ri outside a fixtures directory": SelectionScenario(
        "branch", branch_commit(removed=(EXAMPLE_RI,)), (MANIFEST_FIXTURE_CITATIONS,)
    ),
    "branch docs other than a manifest": SelectionScenario("branch", branch_commit(DOCS_PATH)),
    "branch added path outside the allowlist": SelectionScenario(
        "branch", branch_commit(OFF_ALLOWLIST_PATH), (LOCK_CHARTER,)
    ),
    "branch added extensionless path outside the allowlist": SelectionScenario(
        "branch", branch_commit("docs/zz-probe-extensionless"), (LOCK_CHARTER,)
    ),
    "branch renamed to a path outside the allowlist": SelectionScenario(
        "branch", branch_rename(DOCS_PATH, OFF_ALLOWLIST_PATH), (LOCK_CHARTER,)
    ),
    "branch added non-ASCII allowlisted path": SelectionScenario("branch", branch_commit(NON_ASCII_ALLOWLISTED_PATH)),
    "branch edited lock-charter guard": SelectionScenario(
        "branch", branch_commit(LOCK_CHARTER_GUARD), (), ("tests/infra/test_lock_charter_*.sh",)
    ),
    "scope all": SelectionScenario("all", None),
}


class TestInfraSelectionMatchesPlanText(InClone):
    """Each scenario selects its expected leaves, and the record's are the shim's text-plan leaves, in order, with their env."""

    CARGO_METADATA_REPLAY = ReplayMode.SERVE

    def test_each_selector(self):
        for label, scenario in SELECTION_SCENARIOS.items():
            with self.subTest(scenario=label):
                self.clone.reset()
                if scenario.change is not None:
                    scenario.change(self.clone)
                record, py, shim = self.side_by_side(scenario.scope)
                leaves = python_leaves(record)
                self.assertEqual(
                    [leaf for leaf in leaves if leaf[0] in SELECTOR_LEAF_GLOBS],
                    list(scenario.selected),
                    f"{label}: the built-in selectors' leaves",
                )
                for glob in scenario.mapped:
                    self.assertIn(glob, [leaf_glob for leaf_glob, _ in leaves], f"{label}: the mapped leaf")
                self.assertEqual(
                    [leaf_glob for leaf_glob, _ in leaves if not any(self.clone.root.glob(leaf_glob))],
                    [],
                    f"{label}: every selected leaf names a member the tree holds, so a deleted one is never selected",
                )
                self.assertEqual(
                    leaves,
                    plan_leaves(shim.stdout),
                    f"{label}: the record's infra_selection differs from the text plan's selective-infra leaves",
                )
                self.assert_record_stderr_within_plan_stderr(py, shim, label)

    def test_premise_the_scenarios_select_something(self):
        self.clone.reset()
        branch_commit("crates/reify-compiler/src/zz.rs")(self.clone)
        _, _, shim = self.side_by_side("branch")
        self.assertGreaterEqual(len(plan_leaves(shim.stdout)), 2, "the leaf reader reads the text plan")

    def test_a_failing_selector_diff_selects_no_leaf(self):
        branch_commit(CONSOLIDATABLE_CRATE_TEST)(self.clone)
        self.assertIn(
            LAYOUT_LEAF,
            leaf_globs(scope_record(self.clone.py(BRANCH_SCOPE, base_env()))),
            "premise: the branch selects the harness-layout member",
        )
        diff = FailingGit("harness-layout selector diff", "diff --name-status --diff-filter=AM")
        with tempfile.TemporaryDirectory() as scratch:
            record, py, shim = self.side_by_side("branch", diff.env(Path(scratch)))
        self.assertNotIn(LAYOUT_LEAF, leaf_globs(record))
        self.assertEqual(python_leaves(record), plan_leaves(shim.stdout))
        self.assertNotIn(diff.reason, py.stderr, "the selectors drop git's stderr")
        self.assert_record_stderr_within_plan_stderr(py, shim)

    def test_a_missing_infra_map_selects_no_mapped_leaf(self):
        self.clone.stage(MAPPED_ARTIFACT)
        mapped = set(leaf_globs(scope_record(self.clone.py(STAGED_SCOPE, base_env()))))
        self.clone.reset()
        self.clone.git("rm", "-q", "--", INFRA_MAP)
        self.clone.commit("scope-record probe: no infra map")
        self.clone.stage(MAPPED_ARTIFACT)
        record, py, shim = self.side_by_side("staged")
        self.assertLess(set(leaf_globs(record)), mapped, "premise: the map's rows selected a leaf")
        self.assertEqual(python_leaves(record), plan_leaves(shim.stdout))
        self.assert_record_stderr_within_plan_stderr(py, shim)

    def test_an_infra_map_that_is_no_file_selects_no_mapped_leaf(self):
        self.clone.stage(MAPPED_ARTIFACT)
        mapped = set(leaf_globs(scope_record(self.clone.py(STAGED_SCOPE, base_env()))))
        infra_map = self.clone.root / INFRA_MAP
        infra_map.unlink()
        infra_map.mkdir()
        self.addCleanup(infra_map.rmdir)
        record, py, shim = self.side_by_side("staged")
        self.assertLess(set(leaf_globs(record)), mapped, "premise: the map's rows selected a leaf")
        self.assertEqual(python_leaves(record), plan_leaves(shim.stdout))
        self.assert_record_stderr_within_plan_stderr(py, shim)

    @unittest.skipIf(os.geteuid() == 0, "root reads a mode-000 file")
    def test_an_unreadable_infra_map_selects_no_mapped_leaf_and_says_so(self):
        self.clone.stage(MAPPED_ARTIFACT)
        mapped = set(leaf_globs(scope_record(self.clone.py(STAGED_SCOPE, base_env()))))
        infra_map = self.clone.root / INFRA_MAP
        infra_map.chmod(0)
        self.addCleanup(infra_map.chmod, 0o644)
        py = self.clone.py(STAGED_SCOPE, base_env())
        self.assertLess(set(leaf_globs(scope_record(py))), mapped, "premise: the map's rows selected a leaf")
        lines = py.stderr.splitlines()
        self.assertEqual(len(lines), 1, py.stderr)
        self.assertTrue(lines[0].startswith(f"verify.sh: WARNING — {INFRA_MAP} is unreadable ("), lines[0])


def warnings_naming(outcome, *parts):
    """The outcome's stderr warning lines that carry every one of `parts`."""
    return [
        line
        for line in outcome.stderr.splitlines()
        if line.startswith(WARNING_PREFIX) and all(part in line for part in parts)
    ]


ADDS_OFF_ALLOWLIST_PATH = {"staged": staged(OFF_ALLOWLIST_PATH), "branch": branch_commit(OFF_ALLOWLIST_PATH)}


@dataclass(frozen=True)
class AddedPathDiffFailure:
    """An allowlisted add whose added-path diff `git` fails under `--scope scope`; `widened` is
    what the scope stage makes of the same git."""

    scope: str
    change: Callable
    git: FailingGit
    widened: str | None = None


ADDED_PATH_DIFF_FAILURES = (
    AddedPathDiffFailure(
        "branch",
        branch_commit(ALLOWLISTED_PATH),
        FailingGit("branch added-path diff", "--no-renames --diff-filter=A"),
    ),
    AddedPathDiffFailure(
        "staged",
        staged(ALLOWLISTED_PATH),
        FailingGit("staged added-path diff", "diff --cached --name-only --no-renames --diff-filter=A"),
    ),
    AddedPathDiffFailure(
        "staged",
        staged(ALLOWLISTED_PATH),
        FailingGit("every staged diff", "diff --cached"),
        "changed_paths_unread",
    ),
)


class TestLockCharterSelectionFollowsTheAllowlist(InClone):
    """A diff adding a path scripts/lock-charter-guard.sh rejects selects the guard's test, and
    names the path; once the guard's allowlist takes the extension, the same diff selects nothing."""

    CARGO_METADATA_REPLAY = ReplayMode.SERVE

    def selected(self, scope, env=None):
        """(the record's leaves, the direct outcome, the record), after the record==text-plan and stderr checks."""
        record, py, shim = self.side_by_side(scope, env)
        leaves = python_leaves(record)
        self.assertEqual(leaves, plan_leaves(shim.stdout), f"{scope}: record vs text-plan leaves")
        self.assert_record_stderr_within_plan_stderr(py, shim, scope)
        return leaves, py, record

    def allow_extension(self, extension):
        """Commit the clone's guard with `extension` first on its _EXTS allowlist."""
        guard = self.clone.root / LOCK_CHARTER_GUARD
        text, count = LOCK_CHARTER_EXTS.subn(f'_EXTS="{extension} ', guard.read_text(encoding="utf-8"))
        self.assertEqual(count, 1, "premise: the guard has one _EXTS assignment")
        guard.write_text(text, encoding="utf-8")
        self.clone.git("add", "--", LOCK_CHARTER_GUARD)
        self.clone.commit(f"scope-record probe: the lock-charter allowlist takes {extension}")

    def test_the_leaf_follows_the_allowlist(self):
        for scope, change in ADDS_OFF_ALLOWLIST_PATH.items():
            with self.subTest(scope=scope):
                self.clone.reset()
                change(self.clone)
                leaves, py, _ = self.selected(scope)
                self.assertIn(LOCK_CHARTER, leaves)
                self.assertTrue(
                    warnings_naming(py, OFF_ALLOWLIST_PATH, LOCK_CHARTER_GUARD),
                    f"a warning names the rejected path and the guard:\n{py.stderr}",
                )

                self.clone.reset()
                self.allow_extension(OFF_ALLOWLIST_EXTENSION)
                change(self.clone)
                leaves, py, _ = self.selected(scope)
                self.assertNotIn(LOCK_CHARTER, leaves)
                self.assertNotIn(OFF_ALLOWLIST_PATH, py.stderr)

    def test_a_failing_added_path_diff_selects_the_guard(self):
        for case in ADDED_PATH_DIFF_FAILURES:
            with self.subTest(scope=case.scope, git=case.git.label):
                self.clone.reset()
                case.change(self.clone)
                with tempfile.TemporaryDirectory() as scratch:
                    leaves, py, record = self.selected(case.scope, case.git.env(Path(scratch)))
                self.assertEqual(record["scope"]["widened"], case.widened, "premise: the scope stage's own outcome")
                self.assertIn(LOCK_CHARTER, leaves)
                self.assertTrue(
                    warnings_naming(py, case.git.reason, LOCK_CHARTER[0]),
                    f"a fail-wide warning carries git's reason and the leaf:\n{py.stderr}",
                )

    def test_a_guard_that_cannot_answer_selects_the_guard(self):
        guard = self.clone.root / LOCK_CHARTER_GUARD
        guard.write_text("#!/usr/bin/env bash\nexit 2\n", encoding="utf-8")
        guard.chmod(0o755)
        self.clone.git("add", "--", LOCK_CHARTER_GUARD)
        self.clone.commit("scope-record probe: a lock-charter guard that cannot answer")
        branch_commit(ALLOWLISTED_PATH)(self.clone)
        leaves, py, _ = self.selected("branch")
        self.assertIn(LOCK_CHARTER, leaves)
        self.assertTrue(
            warnings_naming(py, LOCK_CHARTER_GUARD, "exited 2"),
            f"a fail-wide warning names the guard and its exit status:\n{py.stderr}",
        )


class TestHarnessLayoutCrateSetIsTheDeclaringCrates(InClone):
    """The harness-layout member's crate set is the crates declaring harness_consolidatable (PRD D6, §2.3).

    Each clone edit is committed before branch_commit starts the branch, so no infra-map row selects the leaf.
    """

    CARGO_METADATA_REPLAY = ReplayMode.SERVE

    PROBE = "crates/reify-doc/tests/zz.rs"

    def test_the_layout_leaf_follows_the_declarations(self):
        self.assertEqual(
            (
                LAYOUT_LEAF in self.clone.branch_leaves([self.PROBE]),
                LAYOUT_LEAF in self.clone.branch_leaves([CONSOLIDATABLE_CRATE_TEST]),
            ),
            (False, True),
            "premise: reify-eval declares harness_consolidatable and reify-doc does not",
        )
        for probe, selected in ((self.PROBE, True), (CONSOLIDATABLE_CRATE_TEST, False)):
            with self.subTest(probe=probe):
                self.clone.reset()
                self.clone.declare_scope_class("harness_consolidatable", "reify-doc")
                self.clone.git("add", "-u")
                self.clone.commit("scope-record probe: reify-doc alone declares harness_consolidatable")
                branch_commit(probe)(self.clone)
                record = scope_record(self.clone.py(BRANCH_SCOPE, base_env()))
                self.assertEqual(
                    LAYOUT_LEAF in leaf_globs(record),
                    selected,
                    "the planner's consolidatable crate set is the crates that declare it (D6, §2.3)",
                )

    def test_a_failing_crate_set_call_ends_the_query(self):
        self.clone.git("rm", "-q", "--", CRATE_SET_LIB)
        self.clone.commit("scope-record probe: no harness-layout lib")
        branch_commit(self.PROBE)(self.clone)
        py = self.clone.py(BRANCH_SCOPE, base_env())
        self.assertEqual((py.returncode, py.stdout), (1, ""), py.stderr)
        lines = py.stderr.splitlines()
        self.assertEqual(len(lines), 1, py.stderr)
        self.assertTrue(
            lines[0].startswith(f"{ERROR_PREFIX}{CRATE_SET_LIB}::harness_layout_consolidatable_crates exited 1 ("),
            lines[0],
        )
        self.assertIn("No such file or directory", lines[0])


if __name__ == "__main__":
    unittest.main(verbosity=2)
