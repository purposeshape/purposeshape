#!/usr/bin/env python3
"""
test_verify_narrow_merge_gate.py — what `verify.sh --narrow-merge-gate` plans
(task 11729).

The switch is dark-factory's narrow merge gate's docs command for reify: DF
runs `./scripts/verify.sh all --scope branch --include-infra
--narrow-merge-gate` at DF_VERIFY_ROLE=merge for a merge its classifier
ruled docs-only or Rust-comments-only. It is the one sanctioned exception to
contract C2 (the merge gate never narrows; docs/prds/verify-scope-contract.md
§C2), and it is valid only with an explicit `--scope branch`.

Every case runs scripts/verify.sh through its public CLI, as dark-factory
runs it, in the shared scratch clone of the tree under test. Each commits its
delta on a branch off the clone's `main` and reads `--print-plan=json` (or
`--print-scope`), so nothing is executed. This module never imports
reify_verify.

Cases:
  (a) a docs/notes/*.md delta: scope branch, not widened, every check family
      off; the plan holds only selective-infra leaves, among them the two
      whole-tree leaves, so the set is non-vacuous, and no cargo step;
  (b) a docs path that keys a scripts/verify-pipeline-infra-tests.txt row:
      that row's glob is among the leaves, whether the branch edits the doc
      or renames it away;
  (c) a comment-only change to a crates/*/src/*.rs: the Rust-comment
      readers run (PTODO, with its ratchet required; PLINECITE; nan-safe;
      trampoline; event inventory; sync_comments; the Rust ratchet members
      whose scan keeps comment text), and no cargo step but the reify-audit
      release pre-build and its binary assertion, ahead of every leaf;
  (d) C2 regression: merge role, --scope branch, no switch, is widened by
      role_forces_all;
  (e) the switch with any scope but an explicit branch exits 64 naming it;
  (f) a narrow run with no merge base fails wide (C5) to the full gate;
  (g) a narrow run with MERGE_HEAD present fails wide (C5) to the full gate:
      the merge-in-progress check comes before the narrow exception;
  (h) a narrow run whose changed paths cannot be read fails wide (C5) to
      the full gate, not to a narrow plan over no paths.

run_all.sh discovers `test_*.sh` only; the gate runs this file through its
thin wrapper tests/infra/test_verify_narrow_merge_gate.sh.
"""

import json
import sys
import tempfile
import unittest
from pathlib import Path

INFRA_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(INFRA_DIR))
from infra_test_map import INFRA_MAP, map_rows  # noqa: E402
from scope_record_harness import FailingGit, InClone, discard_clone  # noqa: E402
from verify_scenarios import shared_env  # noqa: E402

SWITCH = "--narrow-merge-gate"
NARROW_DOCS_COMMAND = ("all", "--scope", "branch", "--include-infra", SWITCH)
JSON_PLAN = "--print-plan=json"
MERGE = {"DF_VERIFY_ROLE": "merge"}
EX_USAGE = 64

CITED_TEST_PATH_LEAF = "tests/infra/test_cited_test_paths_resolve.sh"
CANONICAL_CONFIG_PATH_LEAF = "tests/infra/test_orchestrator_config_canonical_path.sh"
PTODO_LEAF = "tests/infra/test_reify_audit_ptodo.sh"
PLINECITE_LEAF = "tests/infra/test_reify_audit_plinecite.sh"
RUST_COMMENT_STATIC_CHECKS = (
    "scripts/check-nan-safe-ordering.sh",
    "scripts/check-compute-trampoline-registration.sh",
    "scripts/check_event_inventory.sh",
    "tests/sync_comments_test.sh",
)
# Members whose Rust scan keeps some comment text (a `/* */` body, an escape or allow comment, a `//`
# line inside an attribute run), so a comment-only change can red them (docs/notes/narrow-merge-gate.md).
RUST_COMMENT_LEAVES = (
    "tests/infra/test_analysis_stratum_ratchet.sh",
    "tests/infra/test_compiler_namespace_ratchet.sh",
    "tests/infra/test_debug_server_gating_boundary.sh",
    "tests/infra/test_heavy_filter_atoms.sh",
    "tests/infra/test_infra_adoption_ratchet.sh",
    "tests/infra/test_no_new_wallclock_rust_deadlines.sh",
    "tests/infra/test_no_prebuilt_reify_bin_spawn.sh",
    "tests/infra/test_type_walker_adoption_ratchet.sh",
)
RENAMED_DOC = "docs/notes/zz-narrow-merge-gate-probe.md"
RUST_CHANGE = "crates/reify-doc/src/lib.rs"
RUST_COMMENT = "// narrow-merge-gate probe: a comment-only change\n"

# The only phases a narrow plan may hold beside its audit pre-build: selective-infra
# leaves and the static infra scripts. Every cargo, nextest, clippy, gui-feature,
# node-lane, static-gate, compile-gate, freshness, dep-info or pool step is in another.
NARROW_PHASES = frozenset({"infra_selective", "infra_static"})
# A .rs delta's leaves drive reify-audit, so the plan pre-builds it under the prebuild
# wall and asserts the binary exists, ahead of every leaf; nothing else is in these phases.
AUDIT_PREBUILD_PHASES = ("release_prebuild", "bookkeeping")
AUDIT_PREBUILD = "cargo build --release -p reify-audit"
AUDIT_BINARY = "target/release/reify-audit"
# Texts no narrow step may render, named so a failure says which step leaked.
FORBIDDEN_TEXTS = (
    "cargo ",
    "nextest",
    "clippy",
    "npm ",
    "check-dep-info",
    "tree-sitter-freshness.sh",
    "compile-gate",
    "check-manifold-deps.sh",
    "tests/infra/run_all.sh",
)
FAMILIES = ("run_rust", "run_gui", "run_occt_gate", "gui_path_signal")
# Phases only the full gate plans: a narrow run that fails wide (C5) holds them.
FULL_GATE_PHASES = ("clippy", "debug_nextest")
# The branch diff verify reads its changed paths from, failing as git would.
UNREADABLE_BRANCH_DIFF = FailingGit("branch primary", "--name-only --diff-filter=ACMRD", "--cached")


def tearDownModule():
    discard_clone()


class NarrowMergeGate(InClone):
    def plan(self, argv, env_overrides=MERGE):
        """The records of a `--print-plan=json` run, by kind; the outcome must be exit 0."""
        outcome = self.clone.shim((*argv, JSON_PLAN), shared_env(self.clone, env_overrides))
        self.assertEqual(outcome.returncode, 0, f"{argv}: exit {outcome.returncode}\n{outcome.stderr}")
        records = [json.loads(line) for line in outcome.stdout.splitlines()]
        scope = [record for record in records if record["record"] == "scope"]
        self.assertEqual(len(scope), 1, outcome.stdout)
        steps = [record for record in records if record["record"] == "step"]
        return scope[0], steps

    def commit_delta(self, path, text):
        self.clone.start_branch()
        self.clone.commit_change(path, text)

    def leaves(self, steps):
        """{glob: env} of the plan's selective-infra leaves."""
        return {
            step["command"]["glob"]: dict(map(tuple, step["command"]["env"]))
            for step in steps
            if step["phase"] == "infra_selective"
        }

    def static_checks(self, steps):
        return [step["gate_path"] for step in steps if step["phase"] == "infra_static"]

    def assert_narrow(self, label, scope, steps, audit_prebuild=False):
        self.assertEqual((scope["mode"], scope["widened"]), ("branch", None), f"{label}: C2 did not widen")
        for family in FAMILIES:
            self.assertEqual(scope[family], 0, f"{label}: a narrow run turns {family} off")
        prebuild = [step for step in steps if step["phase"] in AUDIT_PREBUILD_PHASES]
        if audit_prebuild:
            self.assert_audit_prebuild(label, prebuild, steps)
        else:
            self.assertEqual(prebuild, [], f"{label}: no leaf drives reify-audit, so nothing pre-builds it")
        for step in steps:
            if step in prebuild:
                continue
            self.assertIn(
                step["phase"], NARROW_PHASES,
                f"{label}: step {step['index']} is a {step['phase']} step: {step['render']}",
            )
            for text in FORBIDDEN_TEXTS:
                self.assertNotIn(text, step["render"], f"{label}: step {step['index']} runs {text!r}")

    def assert_audit_prebuild(self, label, prebuild, steps):
        self.assertEqual(
            [step["phase"] for step in prebuild], list(AUDIT_PREBUILD_PHASES),
            f"{label}: one reify-audit pre-build, then its binary assertion",
        )
        build, assertion = prebuild
        self.assertIn(AUDIT_PREBUILD, build["render"], f"{label}: the pre-build builds reify-audit only")
        self.assertEqual(
            (assertion["command"]["type"], assertion["command"]["artifact"]), ("ArtifactAssertion", AUDIT_BINARY),
            f"{label}: a missing binary after the pre-build fails the run",
        )
        leaves = [step["index"] for step in steps if step["phase"] == "infra_selective"]
        self.assertLess(assertion["index"], min(leaves), f"{label}: the pre-build runs ahead of every leaf")

    def tracked(self, *pathspecs):
        return self.clone.git("ls-files", "--", *pathspecs).splitlines()

    def infra_rows(self):
        return map_rows(self.clone.root)

    def test_a_docs_delta_plans_only_selective_infra(self):
        keyed = {artifact for artifact, _ in self.infra_rows()}
        unmapped = [path for path in self.tracked("docs/notes/*.md") if path not in keyed]
        self.assertTrue(unmapped, "premise: a docs/notes/*.md keys no infra-map row")
        self.commit_delta(unmapped[0], "\nnarrow-merge-gate probe.\n")
        scope, steps = self.plan(NARROW_DOCS_COMMAND)
        self.assert_narrow("docs delta", scope, steps)
        self.assertEqual(scope["changed_paths"], [unmapped[0]])
        leaves = self.leaves(steps)
        for leaf in (CITED_TEST_PATH_LEAF, CANONICAL_CONFIG_PATH_LEAF):
            self.assertIn(leaf, leaves, f"the whole-tree leaves run on a docs delta: {sorted(leaves)}")
        self.assertEqual(self.static_checks(steps), [], "a docs delta runs no Rust-comment reader")

    def assert_selects_its_rows(self, change):
        """A branch on which `change(doc)` changes a mapped doc is narrow and selects every row the doc keys."""
        rows = self.infra_rows()
        tracked_docs = set(self.tracked("docs/*.md"))
        artifact = next((a for a, _ in rows if a in tracked_docs), None)
        self.assertIsNotNone(artifact, f"premise: a tracked docs/**.md keys a {INFRA_MAP} row")
        globs = [glob for a, glob in rows if a == artifact]
        change(artifact)
        scope, steps = self.plan(NARROW_DOCS_COMMAND)
        self.assert_narrow(f"mapped docs delta {artifact}", scope, steps)
        leaves = self.leaves(steps)
        for glob in globs:
            self.assertIn(glob, leaves, f"{artifact}'s map row selects {glob}: {sorted(leaves)}")

    def test_b_a_mapped_docs_path_selects_its_row(self):
        self.assert_selects_its_rows(lambda doc: self.commit_delta(doc, "\nnarrow-merge-gate probe.\n"))

    def test_b_a_mapped_docs_path_renamed_away_selects_its_row(self):
        def rename(doc):
            self.clone.start_branch()
            self.clone.git("mv", "--", doc, RENAMED_DOC)
            self.clone.commit(f"narrow-merge-gate probe: {doc} renamed")

        self.assert_selects_its_rows(rename)

    def test_c_a_rust_comment_delta_runs_the_comment_readers(self):
        self.assertIn(RUST_CHANGE, self.tracked(RUST_CHANGE), "premise: the probe crate file is tracked")
        self.commit_delta(RUST_CHANGE, RUST_COMMENT)
        scope, steps = self.plan(NARROW_DOCS_COMMAND)
        self.assert_narrow("rust comment delta", scope, steps, audit_prebuild=True)
        leaves = self.leaves(steps)
        self.assertIn(PTODO_LEAF, leaves, sorted(leaves))
        self.assertEqual(
            leaves[PTODO_LEAF].get("REIFY_PTODO_RATCHET_REQUIRED"), "1",
            "a stale binary must not make the PTODO leaf vacuous",
        )
        self.assertIn(PLINECITE_LEAF, leaves, sorted(leaves))
        for leaf in (CITED_TEST_PATH_LEAF, CANONICAL_CONFIG_PATH_LEAF, *RUST_COMMENT_LEAVES):
            self.assertIn(leaf, leaves, sorted(leaves))
        checks = self.static_checks(steps)
        for check in RUST_COMMENT_STATIC_CHECKS:
            self.assertIn(check, checks, f"a .rs delta runs {check}")

    def test_d_merge_branch_without_the_switch_is_widened(self):
        self.commit_delta(RUST_CHANGE, RUST_COMMENT)
        outcome = self.clone.shim(
            ("all", "--scope", "branch", "--print-scope"), shared_env(self.clone, MERGE)
        )
        self.assertEqual(outcome.returncode, 0, outcome.stderr)
        scope = json.loads(outcome.stdout.splitlines()[0])["scope"]
        self.assertEqual(
            (scope["mode"], scope["widened"]), ("all", "role_forces_all"),
            "C2: without --narrow-merge-gate the merge gate never narrows",
        )

    def test_e_the_switch_needs_an_explicit_branch_scope(self):
        for scope_args in (("--scope", "all"), ("--scope", "staged"), ()):
            with self.subTest(scope=scope_args):
                outcome = self.clone.shim(
                    ("all", *scope_args, "--include-infra", SWITCH, JSON_PLAN),
                    shared_env(self.clone, MERGE),
                )
                self.assertEqual(outcome.returncode, EX_USAGE, outcome.stderr)
                self.assertEqual(outcome.stdout, "", "a usage error plans nothing")
                self.assertIn(SWITCH, outcome.stderr)
                self.assertIn("--scope branch", outcome.stderr)
                self.assertNotIn("unknown argument", outcome.stderr)

    def assert_full_gate(self, label, scope, steps, expected):
        self.assertEqual((scope["mode"], scope["widened"]), expected, label)
        self.assertEqual(scope["narrow_merge_gate"], 0, f"{label}: the run is no longer narrow")
        phases = {step["phase"] for step in steps}
        for phase in FULL_GATE_PHASES:
            self.assertIn(phase, phases, f"{label}: a narrow run that fails wide is the full gate")

    def test_f_no_merge_base_fails_wide_to_the_full_gate(self):
        self.clone.git("branch", "-D", "main")
        scope, steps = self.plan(NARROW_DOCS_COMMAND)
        self.assert_full_gate("no merge base", scope, steps, ("all", "no_merge_base"))

    def test_g_merge_in_progress_fails_wide_to_the_full_gate(self):
        self.commit_delta(RUST_CHANGE, RUST_COMMENT)
        self.clone.merge_head().write_text(self.clone.git("rev-parse", "HEAD") + "\n", encoding="utf-8")
        scope, steps = self.plan(NARROW_DOCS_COMMAND)
        self.assert_full_gate("MERGE_HEAD present", scope, steps, ("all", "merge_in_progress"))

    def test_h_unread_changed_paths_fail_wide_to_the_full_gate(self):
        self.commit_delta(RUST_CHANGE, RUST_COMMENT)
        with tempfile.TemporaryDirectory() as scratch:
            farm = UNREADABLE_BRANCH_DIFF.env(Path(scratch))
            scope, steps = self.plan(NARROW_DOCS_COMMAND, {**MERGE, "PATH": farm["PATH"]})
        self.assert_full_gate("changed paths unread", scope, steps, ("branch", "changed_paths_unread"))


if __name__ == "__main__":
    unittest.main()
