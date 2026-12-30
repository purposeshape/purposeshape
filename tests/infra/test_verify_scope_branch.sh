#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_verify_scope_branch.sh —
# --scope branch classification of a task branch's diff: the scope header,
# the B-LAYOUT, PDIAG, PDOCCOVER and PDROP selectors across add/modify/delete/rename,
# MERGE_HEAD and missing-main fail-wide, and deletion-aware classification (DEL-*).
#
# One of the verify-scope members: test_verify_scope.sh (staged-scope
# family), test_verify_scope_branch.sh, test_verify_scope_narrowing.sh,
# test_verify_scope_infra_map.sh and test_verify_scope_gui_vitest.sh. Each
# drives throwaway verify sandboxes with `--print-plan`; the helpers and the
# fixture contract come from tests/infra/verify_scope_fixture_lib.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"

[ -f "$SCRIPT_DIR/verify_scope_fixture_lib.sh" ] || { echo "ERROR: verify_scope_fixture_lib.sh not found at $SCRIPT_DIR/verify_scope_fixture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/verify_scope_fixture_lib.sh"

trap cleanup EXIT

echo "=== verify.sh --scope branch classification ==="

# ===========================================================================
# Branch-scope scenarios (--scope branch): verify.sh derives changed files
# from `git diff --name-only "$merge_base"` instead of `git diff --cached`.
# ===========================================================================

FIX=""
make_fixture FIX
FIX_B=""
make_branch_fixture FIX_B

# FIX_MOD — shared fixture for the MODIFY, DELETE and RENAME vectors of the
# B-LAYOUT-*, B-PDIAG-*, B-PDOCCOVER-* and B-PDROP-* scenario families below. An `M`, `D` or
# `R` status requires each target file to already exist at the merge-base, so
# (like B-LAYOUT-mod-*'s dedicated fixture used to) it can't reuse
# plan_for_branch's shared FIX_B — seeding these targets into FIX_B's `main`
# would leak them into every OTHER branch scenario's diff (they all share
# FIX_B's base). Unlike a private per-scenario fixture, ALL targets are seeded
# into ONE fixture's merge-base commit, up front, a single time: a file
# committed at the merge-base but left untouched on a given scenario's
# task-branch simply never appears in that scenario's `git diff <merge-base>`,
# so sharing one fixture is behaviourally identical to giving each scenario its
# own — at a quarter of the setup cost (one mktemp + copy_verify_sandbox +
# git init instead of four). Left dirty;
# reclaimed by the existing EXIT trap via _TMPDIRS (FIX_B5/FIX_C5/
# FIX_LAYOUT_MERGE dedicated-inline-fixture idiom).
FIX_MOD=""
make_branch_fixture FIX_MOD
for _f in crates/reify-eval/tests/harness_probe/nested.rs \
          crates/reify-eval/tests/harness_probe.rs \
          crates/reify-eval/tests/zz_grandfathered.rs \
          crates/reify-eval/tests/foo.rs \
          crates/reify-eval/src/lib.rs \
          crates/reify-mcp/src/tools/chunks/pdoccover_probe.md \
          crates/reify-compiler/src/pdoccover_probe.rs \
          crates/reify-audit/pdoccover-baseline.txt \
          crates/reify-compiler/stdlib/pdrop_probe.ri \
          crates/reify-audit/pdrop-baseline.txt; do
    mkdir -p "$FIX_MOD/$(dirname "$_f")"
    printf 'seed\n' > "$FIX_MOD/$_f"
    git -C "$FIX_MOD" add "$_f"
done
git -C "$FIX_MOD" commit -q -m "seed MODIFY/DELETE/RENAME-vector targets"

# ---------------------------------------------------------------------------
# Scenario B1: docs-only branch -> nothing heavy (empty plan)
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B1: docs-only branch -> no Rust, no GUI, empty plan ---"
plan_for_branch "$FIX_B" docs/note.md
assert "branch/docs: scope decision RUN_RUST=0, RUN_GUI=0, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 0 RUN_OCCT_GATE 0
assert "branch/docs: scope=branch reported in plan header" \
    plan_header_fields_are "$PLAN_OUT" plan scope branch
assert "branch/docs: zero command leaves (empty plan)" \
    test "$(plan_cmdcount)" -eq 0

# ---------------------------------------------------------------------------
# Scenario B2: non-OCCT crate branch -> ungated Rust tail, no gated pass
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B2: crates/reify-doc (non-OCCT) branch -> ungated tail, NO gated ---"
plan_for_branch "$FIX_B" crates/reify-doc/src/lib.rs
assert "branch/reify-doc: scope decision RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 0
assert "branch/reify-doc: clippy present" plan_has 'cargo clippy --workspace'
assert "branch/reify-doc: nextest workspace pass present (no --exclude, task 4451)" plan_has 'build-test-programs\.py .* -- --workspace'
assert "branch/reify-doc: nextest workspace pass has NO --exclude (OCCT folded in, task 4451)" plan_lacks 'build-test-programs\.py .* -- --workspace.*--exclude'
assert "branch/reify-doc: gated OCCT pass ABSENT" plan_lacks 'cargo-test-occt-gated\.sh'

# ---------------------------------------------------------------------------
# Scenario B3: gui/src frontend-only branch -> GUI only, no cargo
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B3: gui/src/*.ts branch -> GUI only (Rust skipped) ---"
plan_for_branch "$FIX_B" gui/src/editor/foo.ts
assert "branch/gui/src: scope decision RUN_RUST=0, RUN_GUI=1, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 1 RUN_OCCT_GATE 0
assert "branch/gui/src: GUI npm block present" plan_has 'cd gui &&'
assert "branch/gui/src: no cargo clippy" plan_lacks 'cargo clippy'
assert "branch/gui/src: no cargo test/nextest pass" plan_lacks '(cargo (test|nextest run)|build-test-programs\.py .* --) --workspace'
assert "branch/gui/src: no gated OCCT pass" plan_lacks 'cargo-test-occt-gated\.sh'
assert "branch/gui/src: no tree-sitter generate" plan_lacks 'tree-sitter-generate'

# ---------------------------------------------------------------------------
# Scenario B5: staged-but-uncommitted working-tree change -> still classified
# ---------------------------------------------------------------------------
# plan_for_branch always commits changes, so the branch scenarios above only
# exercise the committed path of `git diff $MERGE_BASE`. This scenario
# exercises the uncommitted (staged) path: a file `git add`-ed but not yet
# committed is still visible to `git diff $MERGE_BASE` because that command
# compares the merge-base commit to the WORKING TREE (not to HEAD), and a
# staged file exists on disk with its new content.
echo ""
echo "--- Scenario B5: staged-but-not-committed change -> --scope branch still classifies it ---"
FIX_B5=""
make_branch_fixture FIX_B5
git -C "$FIX_B5" checkout -q -b task-branch
mkdir -p "$FIX_B5/crates/reify-doc/src"
printf 'x\n' > "$FIX_B5/crates/reify-doc/src/lib.rs"
git -C "$FIX_B5" add crates/reify-doc/src/lib.rs
# Intentionally NOT committed — the staged file is on disk, so
# `git diff "$_MERGE_BASE"` sees it via the working-tree comparison.
fixture_plan "$FIX_B5" "Scenario B5: PLAN_B5" PLAN_B5 bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
# FIX_B5 left dirty; cleaned up by the EXIT trap via _TMPDIRS.
assert "B5/staged-uncommitted: RUN_RUST=1 (staged file classified by --scope branch)" \
    plan_header_fields_are "$PLAN_B5" scope RUN_RUST 1
assert "B5/staged-uncommitted: gated OCCT pass ABSENT (reify-doc is non-OCCT)" \
    bash -c '! printf "%s\n" "$1" | grep -qE "cargo-test-occt-gated"' _ "$PLAN_B5"

# ---------------------------------------------------------------------------
# Scenario B6: OCCT-touching crate branch -> gated pass present
# ---------------------------------------------------------------------------
# The staged-scope suite covers the OCCT->gate path (Scenarios 4/5/6/9).
# This scenario verifies that --scope branch also correctly sets RUN_OCCT_GATE=1
# and includes cargo-test-occt-gated.sh when a declared OCCT crate is changed —
# i.e. the fail-wide paths (B4/C5) are not the only way to reach RUN_OCCT_GATE=1
# under branch scope.
echo ""
echo "--- Scenario B6: crates/reify-eval (OCCT-touching) branch -> gated pass present ---"
plan_for_branch "$FIX_B" crates/reify-eval/src/lib.rs
assert "branch/reify-eval: scope decision RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1
assert "branch/reify-eval: no gated OCCT pass (task 4451: OCCT folded into nextest pool)" plan_lacks 'cargo-test-occt-gated\.sh'
assert "branch/reify-eval: nextest workspace pass present (OCCT in pool, task 4451)" plan_has 'build-test-programs\.py .* -- --workspace'
assert "branch/reify-eval: nextest workspace pass has NO --exclude (task 4451)" plan_lacks 'build-test-programs\.py .* -- --workspace.*--exclude'
assert "branch/reify-eval: clippy present" plan_has 'cargo clippy --workspace'

# ---------------------------------------------------------------------------
# Scenario B4: MERGE_HEAD present + --scope branch -> forces scope=all
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B4: MERGE_HEAD + --scope branch -> forced scope=all ---"
# Use a branch fixture, commit a task change, plant MERGE_HEAD, run branch scope.
FIX_B4=""
make_branch_fixture FIX_B4
git -C "$FIX_B4" checkout -q -b task-branch
mkdir -p "$FIX_B4/crates/reify-doc/src"
printf 'x\n' > "$FIX_B4/crates/reify-doc/src/lib.rs"
git -C "$FIX_B4" add crates
git -C "$FIX_B4" commit -q -m "task changes"
: > "$FIX_B4/.git/MERGE_HEAD"
fixture_plan "$FIX_B4" "Scenario B4: PLAN_B4" PLAN_B4 bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
rm -f "$FIX_B4/.git/MERGE_HEAD"
git -C "$FIX_B4" checkout -q main
git -C "$FIX_B4" branch -q -D task-branch
assert "B4/MERGE_HEAD+branch: scope=all in plan header (merge forces full scope)" \
    plan_header_fields_are "$PLAN_B4" plan scope all
assert "B4/MERGE_HEAD+branch: full scope (RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1)" \
    plan_header_fields_are "$PLAN_B4" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1

# ---------------------------------------------------------------------------
# Scenario C5: no local main ref -> fail-wide to scope=all (contract C5)
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario C5: no local main ref -> fail-wide to scope=all ---"
FIX_C5=""
make_branch_fixture FIX_C5
git -C "$FIX_C5" branch -m main work  # rename main so no local 'main' ref exists
fixture_plan "$FIX_C5" "Scenario C5: PLAN_C5" PLAN_C5 bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
assert "C5/no-main: scope=all in plan header (fail-wide, contract C5)" \
    plan_header_fields_are "$PLAN_C5" plan scope all
assert "C5/no-main: full scope forced (RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1)" \
    plan_header_fields_are "$PLAN_C5" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1

# ---------------------------------------------------------------------------
# Scenario B-LAYOUT: a test unit a branch grows in a consolidatable crate
# selects the harness-layout member, tests/infra/test_harness_layout.sh
# (scripts/reify_verify/selection.py::_harness_layout_triggers; the crate set
# is what harness_layout_consolidatable_crates in
# tests/infra/harness-layout-lib.sh prints). The trigger shapes, read from the
# branch's `git diff --name-status --diff-filter=AM` against the merge-base: a
# harness root or any file below a tests/harness_<topic>/ directory,
# recursively (A or M), and a top-level tests/<f>.rs standalone (A only; the
# status policy is in the B-LAYOUT-mod-* block below). A change to such a
# crate's Cargo.toml selects the member too
# (tests/infra/test_verify_narrowing_selection.py's manifest scenarios).
# Positive cases pin two of the consolidatable crates through the top-level
# shape and a further two through the nested shape, one recursing below the
# unit directory. Boundary cases guard against firing on a source file, a
# nested file outside any harness_*/ directory, and a non-consolidatable
# crate's test in either shape.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B-LAYOUT: new crates/reify-eval/tests/*.rs branch -> harness-layout member selected ---"
plan_for_branch "$FIX_B" crates/reify-eval/tests/zz_prd_probe.rs
assert "B-LAYOUT/reify-eval: plan contains test_harness_layout.sh (member wired as a selective pole)" \
    plan_has 'tests/infra/test_harness_layout\.sh'

echo ""
echo "--- Scenario B-LAYOUT-2: new crates/reify-compiler/tests/*.rs branch -> harness-layout member selected (pins >1 consolidatable crate) ---"
plan_for_branch "$FIX_B" crates/reify-compiler/tests/zz_probe.rs
assert "B-LAYOUT-2/reify-compiler: plan contains test_harness_layout.sh" \
    plan_has 'tests/infra/test_harness_layout\.sh'

echo ""
echo "--- Scenario B-LAYOUT-src: crates/reify-eval/src/lib.rs branch (source file, not a test) -> member NOT selected (no-op boundary) ---"
plan_for_branch "$FIX_B" crates/reify-eval/src/lib.rs
assert "B-LAYOUT-src: plan LACKS test_harness_layout.sh (src file, not a test unit)" \
    plan_lacks 'tests/infra/test_harness_layout\.sh'

echo ""
echo "--- Scenario B-LAYOUT-nested: crates/reify-eval/tests/harness_probe/nested.rs branch (file below a unit directory) -> member selected ---"
plan_for_branch "$FIX_B" crates/reify-eval/tests/harness_probe/nested.rs
assert "B-LAYOUT-nested: plan contains test_harness_layout.sh (a file below a harness_*/ directory is a trigger shape)" \
    plan_has 'tests/infra/test_harness_layout\.sh'

echo ""
echo "--- Scenario B-LAYOUT-nested-deep: crates/reify-cli/tests/harness_cli/sub/deep.rs branch (recursion below the unit directory) -> member selected (2nd crate) ---"
plan_for_branch "$FIX_B" crates/reify-cli/tests/harness_cli/sub/deep.rs
assert "B-LAYOUT-nested-deep: plan contains test_harness_layout.sh (recursive file below a harness_*/ directory)" \
    plan_has 'tests/infra/test_harness_layout\.sh'

echo ""
echo "--- Scenario B-LAYOUT-nested-nonharness: crates/reify-eval/tests/common/helper.rs branch (nested, NOT below a harness_*/ directory) -> member NOT selected (no-op boundary) ---"
plan_for_branch "$FIX_B" crates/reify-eval/tests/common/helper.rs
assert "B-LAYOUT-nested-nonharness: plan LACKS test_harness_layout.sh (a nested file outside any harness_*/ directory is not a trigger shape)" \
    plan_lacks 'tests/infra/test_harness_layout\.sh'

echo ""
echo "--- Scenario B-LAYOUT-nested-noncons: crates/reify-doc/tests/harness_probe/nested.rs branch (nested shape, crate NOT consolidatable) -> member NOT selected (no-op boundary) ---"
plan_for_branch "$FIX_B" crates/reify-doc/tests/harness_probe/nested.rs
assert "B-LAYOUT-nested-noncons: plan LACKS test_harness_layout.sh (reify-doc is not consolidatable, even for the nested shape)" \
    plan_lacks 'tests/infra/test_harness_layout\.sh'

echo ""
echo "--- Scenario B-LAYOUT-noncons: crates/reify-doc/tests/probe.rs branch (crate NOT consolidatable) -> member NOT selected (no-op boundary) ---"
plan_for_branch "$FIX_B" crates/reify-doc/tests/probe.rs
assert "B-LAYOUT-noncons: plan LACKS test_harness_layout.sh (reify-doc is not consolidatable)" \
    plan_lacks 'tests/infra/test_harness_layout\.sh'

# ---------------------------------------------------------------------------
# Scenario B-LAYOUT-mod-*: the MODIFY vector. The diff filter is A+M for a
# harness root and the files below a harness_<topic>/ directory: an edit there
# can break the unit's registration or membership as an add can, and a
# rename-based absorb leaves only the root's M in the diff (git's rename
# detection drops the moved file; pinned by Scenario B-LAYOUT-rename). A
# modified top-level standalone stays ADDS-ONLY: an added standalone is what
# the registration rule refuses, and widening that shape to M would fire on
# every ordinary edit to an existing standalone.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B-LAYOUT-mod-nested: crates/reify-eval/tests/harness_probe/nested.rs branch MODIFY -> member selected ---"
plan_for_branch_modify "$FIX_MOD" crates/reify-eval/tests/harness_probe/nested.rs
assert "B-LAYOUT-mod-nested: plan contains test_harness_layout.sh (a modified file below a harness_*/ directory is a trigger shape)" \
    plan_has 'tests/infra/test_harness_layout\.sh'

echo ""
echo "--- Scenario B-LAYOUT-mod-root: crates/reify-eval/tests/harness_probe.rs branch MODIFY -> member selected ---"
plan_for_branch_modify "$FIX_MOD" crates/reify-eval/tests/harness_probe.rs
assert "B-LAYOUT-mod-root: plan contains test_harness_layout.sh (a modified harness root; also the only visible trace of a rename-based absorb)" \
    plan_has 'tests/infra/test_harness_layout\.sh'

echo ""
echo "--- Scenario B-LAYOUT-rename: crates/reify-eval/tests/foo.rs branch RENAME into harness_probe/ + root #[path] mod edit -> member selected (pins the rename-absorb vector the A+M filter exists for) ---"
plan_for_branch_rename "$FIX_MOD" crates/reify-eval/tests/foo.rs crates/reify-eval/tests/harness_probe/foo.rs \
    crates/reify-eval/tests/harness_probe.rs '#[path = "harness_probe/foo.rs"] mod foo;'
assert "B-LAYOUT-rename: plan contains test_harness_layout.sh (rename-based absorb: git's default rename detection excludes the R100 mv, so the root's M carries the trigger)" \
    plan_has 'tests/infra/test_harness_layout\.sh'

echo ""
echo "--- Scenario B-LAYOUT-mod-standalone: crates/reify-eval/tests/zz_grandfathered.rs branch MODIFY -> member NOT selected (adds-only boundary) ---"
plan_for_branch_modify "$FIX_MOD" crates/reify-eval/tests/zz_grandfathered.rs
assert "B-LAYOUT-mod-standalone: plan LACKS test_harness_layout.sh (a top-level standalone stays adds-only; modifying an existing one is a no-op)" \
    plan_lacks 'tests/infra/test_harness_layout\.sh'
assert "B-LAYOUT-mod-standalone: plan non-empty (helper produced a real plan — an empty capture can't masquerade as this negative result)" \
    plan_has 'cargo clippy --workspace'

echo ""
echo "--- Scenario B-LAYOUT-mod-src: crates/reify-eval/src/lib.rs branch MODIFY -> member NOT selected (helper sanity) ---"
plan_for_branch_modify "$FIX_MOD" crates/reify-eval/src/lib.rs
assert "B-LAYOUT-mod-src: plan LACKS test_harness_layout.sh (a modified non-test file never fires)" \
    plan_lacks 'tests/infra/test_harness_layout\.sh'
assert "B-LAYOUT-mod-src: plan non-empty (helper produced a real plan — a modified crates/reify-eval/src/lib.rs forces the Rust poles)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1

# ---------------------------------------------------------------------------
# Scenario B-LAYOUT-merge: DF_VERIFY_ROLE=merge + a consolidatable-crate test
# add -> the selective harness-layout pole is NOT emitted (anti-double-fire,
# INV-5). The merge role forces scope=all, so the branch-scope selector never
# scans the diff, and the selective-infra emission is suppressed under the
# merge and background roles besides. Either guard alone is sufficient; this
# scenario locks the observable outcome, the pole absent from the merge-role
# plan, so a regression to either is caught. run_all.sh runs the member
# wholesale at the merge tier.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B-LAYOUT-merge: DF_VERIFY_ROLE=merge + crate-test add -> selective harness-layout pole NOT emitted (anti-double-fire, INV-5) ---"
FIX_LAYOUT_MERGE=""
make_branch_fixture FIX_LAYOUT_MERGE
git -C "$FIX_LAYOUT_MERGE" checkout -q -b task-branch
mkdir -p "$FIX_LAYOUT_MERGE/crates/reify-eval/tests"
printf 'x\n' > "$FIX_LAYOUT_MERGE/crates/reify-eval/tests/zz_prd_probe.rs"
git -C "$FIX_LAYOUT_MERGE" add crates/reify-eval/tests/zz_prd_probe.rs
git -C "$FIX_LAYOUT_MERGE" commit -q -m "task changes"
fixture_plan "$FIX_LAYOUT_MERGE" "Scenario B-LAYOUT-merge: PLAN_LAYOUT_MERGE" PLAN_LAYOUT_MERGE DF_VERIFY_ROLE=merge bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
git -C "$FIX_LAYOUT_MERGE" checkout -q main
git -C "$FIX_LAYOUT_MERGE" branch -q -D task-branch
# FIX_LAYOUT_MERGE left dirty; cleaned up by the EXIT trap via _TMPDIRS.
assert "B-LAYOUT-merge: scope=all in plan header (DF_VERIFY_ROLE=merge forces full scope)" \
    plan_header_fields_are "$PLAN_LAYOUT_MERGE" plan scope all
assert "B-LAYOUT-merge: selective harness-layout pole ABSENT (run_all.sh owns it wholesale at the merge tier)" \
    bash -c '! printf "%s\n" "$1" | grep -qE "tests/infra/test_harness_layout\.sh"' _ "$PLAN_LAYOUT_MERGE"


# ===========================================================================
# B-PDIAG-* scenarios (task #7691): the branch-scope PDIAG ratchet selector,
# select_pdiag_ratchet in scripts/verify.sh. Lives here, beside the B-LAYOUT-*
# family it mirrors, because it needs plan_for_branch and FIX_MOD.
# ===========================================================================
echo ""
echo "=== Branch-scope PDIAG ratchet selector (task #7691 B-PDIAG-* scenarios) ==="
_PDIAG_LEAF='tests/infra/test_reify_audit_pdiag\.sh'

# ---------------------------------------------------------------------------
# Scenario B-PDIAG-*: the diff-status, scope and role boundaries. Which paths
# feed the ratchet is tests/infra/test_verify_audit_scope.py's subject. The
# MODIFY, RENAME and DELETE vectors run on FIX_MOD, whose merge-base already
# carries crates/reify-eval/src/lib.rs.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B-PDIAG-mod: MODIFY of a swept file (crates/reify-eval/src/lib.rs) -> PDIAG leaf emitted ---"
plan_for_branch_modify "$FIX_MOD" crates/reify-eval/src/lib.rs
assert "B-PDIAG-mod: plan contains test_reify_audit_pdiag.sh (M can raise a row: Exceeded is High)" \
    plan_has "$_PDIAG_LEAF"

echo ""
echo "--- Scenario B-PDIAG-rename: pure RENAME of a swept file -> PDIAG leaf emitted (the moved sites have no baseline row) ---"
# The root argument is a NON-swept file, so the only swept trace in the diff is
# the rename itself; without --no-renames it would be an R entry that
# --diff-filter=AM drops, and this would go RED.
plan_for_branch_rename "$FIX_MOD" crates/reify-eval/src/lib.rs crates/reify-eval/src/moved.rs \
    crates/reify-eval/tests/foo.rs '// touched'
assert "B-PDIAG-rename: plan contains test_reify_audit_pdiag.sh (a moved file is a High NewFile until the baseline is regenerated)" \
    plan_has "$_PDIAG_LEAF"

echo ""
echo "--- Scenario B-PDIAG-del: DELETE-only of a swept file -> NO PDIAG leaf (an OrphanRow is Medium, never RED) ---"
git -C "$FIX_MOD" checkout -q -b task-branch
git -C "$FIX_MOD" rm -q crates/reify-eval/src/lib.rs
git -C "$FIX_MOD" commit -q -m "delete a swept file"
fixture_plan "$FIX_MOD" "Scenario B-PDIAG-del: PLAN_OUT" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
git -C "$FIX_MOD" checkout -q main
git -C "$FIX_MOD" branch -q -D task-branch
assert "B-PDIAG-del-vacuity: the deletion reached decide_scope (RUN_RUST=1), so the absence below is the selector's choice" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1
assert "B-PDIAG-del: plan LACKS test_reify_audit_pdiag.sh" \
    plan_lacks "$_PDIAG_LEAF"

echo ""
echo "--- Scenario B-PDIAG-baseline: the baseline manifest alone -> PDIAG leaf emitted (the ratchet's other operand) ---"
plan_for_branch "$FIX_B" crates/reify-audit/pdiag-baseline.txt
assert "B-PDIAG-baseline: plan contains test_reify_audit_pdiag.sh" \
    plan_has "$_PDIAG_LEAF"

echo ""
echo "--- Scenario B-PDIAG-neg: tests/ path, non-.rs under src/, docs-only -> NO PDIAG leaf ---"
plan_for_branch "$FIX_B" crates/reify-eval/tests/pdiag_probe.rs
assert "B-PDIAG-neg/tests: crates/reify-eval/tests/*.rs -> plan LACKS test_reify_audit_pdiag.sh" \
    plan_lacks "$_PDIAG_LEAF"
plan_for_branch "$FIX_B" crates/reify-eval/src/pdiag_probe.txt
assert "B-PDIAG-neg/non-rs: crates/reify-eval/src/*.txt -> plan LACKS test_reify_audit_pdiag.sh" \
    plan_lacks "$_PDIAG_LEAF"
plan_for_branch "$FIX_B" docs/note.md
assert "B-PDIAG-neg/docs: docs-only branch -> plan LACKS test_reify_audit_pdiag.sh" \
    plan_lacks "$_PDIAG_LEAF"
assert "B-PDIAG-neg/docs: docs-only branch stays a zero-command plan" \
    test "$(plan_cmdcount)" -eq 0

echo ""
echo "--- Scenario B-PDIAG-staged: a staged swept .rs -> NO PDIAG leaf (the selector is branch-scope only) ---"
plan_for "$FIX" staged crates/reify-eval/src/pdiag_probe.rs
assert "B-PDIAG-staged: plan LACKS test_reify_audit_pdiag.sh" \
    plan_lacks "$_PDIAG_LEAF"

# ---------------------------------------------------------------------------
# Scenario B-PDIAG-merge / B-PDIAG-all: no SELECTIVE PDIAG leaf under the
# merge role or --scope all — run_all.sh runs the file wholesale there
# (exactly-once, INV-5). Same two-guard reasoning as B-LAYOUT-merge.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B-PDIAG-merge / B-PDIAG-all: swept add under DF_VERIFY_ROLE=merge, and under --scope all -> no selective PDIAG leaf ---"
git -C "$FIX_B" checkout -q -b task-branch
mkdir -p "$FIX_B/crates/reify-eval/src"
printf 'x\n' > "$FIX_B/crates/reify-eval/src/pdiag_probe.rs"
git -C "$FIX_B" add crates/reify-eval/src/pdiag_probe.rs
git -C "$FIX_B" commit -q -m "task changes"
fixture_plan "$FIX_B" "Scenario B-PDIAG-merge / B-PDIAG-all: _PDIAG_PLAN_MERGE" _PDIAG_PLAN_MERGE DF_VERIFY_ROLE=merge bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
fixture_plan "$FIX_B" "Scenario B-PDIAG-merge / B-PDIAG-all: _PDIAG_PLAN_ALL" _PDIAG_PLAN_ALL bash scripts/verify.sh all --profile debug --scope all --include-infra --print-plan
fixture_plan "$FIX_B" "Scenario B-PDIAG-merge / B-PDIAG-all: PLAN_OUT" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
git -C "$FIX_B" checkout -q main
git -C "$FIX_B" branch -q -D task-branch
rm -f "$FIX_B/crates/reify-eval/src/pdiag_probe.rs"
assert "B-PDIAG-merge-vacuity: the SAME branch under plain --scope branch DOES emit the PDIAG leaf" \
    plan_has "$_PDIAG_LEAF"
assert "B-PDIAG-merge: scope=all in plan header (DF_VERIFY_ROLE=merge forces full scope)" \
    plan_header_fields_are "$_PDIAG_PLAN_MERGE" plan scope all
assert "B-PDIAG-merge: selective PDIAG leaf ABSENT (run_all.sh owns it wholesale at the merge tier)" \
    refute plan_match "$_PDIAG_PLAN_MERGE" "$_PDIAG_LEAF"
assert "B-PDIAG-all: selective PDIAG leaf ABSENT under --scope all" \
    refute plan_match "$_PDIAG_PLAN_ALL" "$_PDIAG_LEAF"

# ===========================================================================
# B-PDOCCOVER-* scenarios (task #7987): the branch-scope PDOCCOVER ratchet
# selector, select_pdoccover_ratchet in scripts/verify.sh — the twin of the
# B-PDIAG-* block above, on the same two fixtures (FIX_B for adds, FIX_MOD for
# the diff-status vectors).
# ===========================================================================
echo ""
echo "=== Branch-scope PDOCCOVER ratchet selector (task #7987 B-PDOCCOVER-* scenarios) ==="
_PDOCCOVER_LEAF='tests/infra/test_reify_audit_pdoccover\.sh'

# ---------------------------------------------------------------------------
# Scenario B-PDOCCOVER-*: the diff-status, scope and role boundaries. Which
# paths feed the ratchet is tests/infra/test_verify_audit_scope.py's subject.
# The MODIFY, DELETE and RENAME vectors run on FIX_MOD, whose merge-base already
# carries a seeded chunk, oracle file and baseline.
#
# The DELETE and RENAME scenarios are where PDOCCOVER's selector DIVERGES from
# PDIAG's (B-PDIAG-del asserts the leaf is ABSENT, because a PDIAG delete can
# only yield a Medium OrphanRow): every status on a PDOCCOVER input can red the
# gate, so a deletion, and a rename out of the corpus, must emit the leaf.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B-PDOCCOVER-mod: MODIFY of a chunk (crates/reify-mcp/src/tools/chunks/pdoccover_probe.md) -> PDOCCOVER leaf emitted ---"
plan_for_branch_modify "$FIX_MOD" crates/reify-mcp/src/tools/chunks/pdoccover_probe.md
assert "B-PDOCCOVER-mod: plan contains test_reify_audit_pdoccover.sh (an edited chunk can drop a documented name or add a fabricated one)" \
    plan_has "$_PDOCCOVER_LEAF"

echo ""
echo "--- Scenario B-PDOCCOVER-del-chunk: DELETE of a chunk -> PDOCCOVER leaf emitted (the names only it documented become undocumented-name debt) ---"
plan_for_branch_delete "$FIX_MOD" crates/reify-mcp/src/tools/chunks/pdoccover_probe.md
assert "B-PDOCCOVER-del-chunk: plan contains test_reify_audit_pdoccover.sh (a deleted chunk orphans the names only it documented — undocumented-name, High — and stales its <chunk>:<name> ledger rows)" \
    plan_has "$_PDOCCOVER_LEAF"

echo ""
echo "--- Scenario B-PDOCCOVER-del-oracle: DELETE of an oracle-scope file -> PDOCCOVER leaf emitted (a chunk call it alone vouched for becomes fabricated-name debt) ---"
plan_for_branch_delete "$FIX_MOD" crates/reify-compiler/src/pdoccover_probe.rs
assert "B-PDOCCOVER-del-oracle: plan contains test_reify_audit_pdoccover.sh (a deleted literal un-vouches a chunk call — fabricated-name, High)" \
    plan_has "$_PDOCCOVER_LEAF"

echo ""
echo "--- Scenario B-PDOCCOVER-del-baseline: DELETE of the ledger -> PDOCCOVER leaf emitted (every accepted debt row becomes new debt) ---"
plan_for_branch_delete "$FIX_MOD" crates/reify-audit/pdoccover-baseline.txt
assert "B-PDOCCOVER-del-baseline: plan contains test_reify_audit_pdoccover.sh (with the ledger gone every baselined debt row is new debt)" \
    plan_has "$_PDOCCOVER_LEAF"

echo ""
echo "--- Scenario B-PDOCCOVER-rename-out: a chunk RENAMED out of the corpus -> PDOCCOVER leaf emitted (only its D side carries the trigger) ---"
# The root argument is a NON-input file and the destination (docs/) is outside
# the input set, so the only PDOCCOVER trace in the diff is the chunk's own D
# side. That pins BOTH D-inclusion and --no-renames: without --no-renames the
# entry is an R whose --name-only destination is docs/pdoccover_probe.md.
plan_for_branch_rename "$FIX_MOD" crates/reify-mcp/src/tools/chunks/pdoccover_probe.md docs/pdoccover_probe.md \
    crates/reify-eval/tests/foo.rs '// touched'
assert "B-PDOCCOVER-rename-out: plan contains test_reify_audit_pdoccover.sh (a chunk moved out of the corpus leaves the names only it documented undocumented)" \
    plan_has "$_PDOCCOVER_LEAF"

echo ""
echo "--- Scenario B-PDOCCOVER-neg: a non-chunk .rs in the chunk corpus's crate -> NO PDOCCOVER leaf ---"
plan_for_branch "$FIX_B" crates/reify-mcp/src/tools/pdoccover_probe.rs
assert "B-PDOCCOVER-neg: crates/reify-mcp/src/tools/*.rs (same crate as the chunks, not a chunk) -> plan LACKS test_reify_audit_pdoccover.sh" \
    plan_lacks "$_PDOCCOVER_LEAF"

echo ""
echo "--- Scenario B-PDOCCOVER-staged: a staged chunk -> NO PDOCCOVER leaf (the selector is branch-scope only) ---"
plan_for "$FIX" staged crates/reify-mcp/src/tools/chunks/pdoccover_probe.md
assert "B-PDOCCOVER-staged: plan LACKS test_reify_audit_pdoccover.sh" \
    plan_lacks "$_PDOCCOVER_LEAF"

# ---------------------------------------------------------------------------
# Scenario B-PDOCCOVER-merge / B-PDOCCOVER-all: no SELECTIVE PDOCCOVER leaf
# under the merge role or --scope all — run_all.sh runs the file wholesale there
# (exactly-once, INV-5). Same two-guard reasoning as B-PDIAG-merge.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B-PDOCCOVER-merge / B-PDOCCOVER-all: chunk add under DF_VERIFY_ROLE=merge, and under --scope all -> no selective PDOCCOVER leaf ---"
git -C "$FIX_B" checkout -q -b task-branch
mkdir -p "$FIX_B/crates/reify-mcp/src/tools/chunks"
printf 'x\n' > "$FIX_B/crates/reify-mcp/src/tools/chunks/pdoccover_merge_probe.md"
git -C "$FIX_B" add crates/reify-mcp/src/tools/chunks/pdoccover_merge_probe.md
git -C "$FIX_B" commit -q -m "task changes"
fixture_plan "$FIX_B" "Scenario B-PDOCCOVER-merge / B-PDOCCOVER-all: _PDOCCOVER_PLAN_MERGE" _PDOCCOVER_PLAN_MERGE DF_VERIFY_ROLE=merge bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
fixture_plan "$FIX_B" "Scenario B-PDOCCOVER-merge / B-PDOCCOVER-all: _PDOCCOVER_PLAN_ALL" _PDOCCOVER_PLAN_ALL bash scripts/verify.sh all --profile debug --scope all --include-infra --print-plan
fixture_plan "$FIX_B" "Scenario B-PDOCCOVER-merge / B-PDOCCOVER-all: PLAN_OUT" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
git -C "$FIX_B" checkout -q main
git -C "$FIX_B" branch -q -D task-branch
rm -f "$FIX_B/crates/reify-mcp/src/tools/chunks/pdoccover_merge_probe.md"
assert "B-PDOCCOVER-merge-vacuity: the SAME branch under plain --scope branch DOES emit the PDOCCOVER leaf" \
    plan_has "$_PDOCCOVER_LEAF"
assert "B-PDOCCOVER-merge: scope=all in plan header (DF_VERIFY_ROLE=merge forces full scope)" \
    plan_header_fields_are "$_PDOCCOVER_PLAN_MERGE" plan scope all
assert "B-PDOCCOVER-merge: selective PDOCCOVER leaf ABSENT (run_all.sh owns it wholesale at the merge tier)" \
    refute plan_match "$_PDOCCOVER_PLAN_MERGE" "$_PDOCCOVER_LEAF"
assert "B-PDOCCOVER-all: selective PDOCCOVER leaf ABSENT under --scope all" \
    refute plan_match "$_PDOCCOVER_PLAN_ALL" "$_PDOCCOVER_LEAF"

# ===========================================================================
# B-PDROP-* scenarios (task 13055): the branch-scope PDROP ratchet selector,
# PDOCCOVER's shape (every diff status, rename detection off), on the same two
# fixtures (FIX_B for adds, FIX_MOD for the diff-status vectors). Which paths
# feed the ratchet is tests/infra/test_verify_audit_scope.py's subject. This
# block pins what that member does not: the M/D/R statuses, PDROP's own scanner
# sources, and the scope and role boundaries.
# ===========================================================================
echo ""
echo "=== Branch-scope PDROP ratchet selector (task 13055 B-PDROP-* scenarios) ==="
_PDROP_LEAF='tests/infra/test_reify_audit_pdrop\.sh'

echo ""
echo "--- Scenario B-PDROP-add: an added stdlib .ri, and an added declaration-scope .rs -> PDROP leaf emitted ---"
plan_for_branch "$FIX_B" crates/reify-compiler/stdlib/pdrop_probe.ri
assert "B-PDROP-add/stdlib: crates/reify-compiler/stdlib/*.ri (the census) -> plan contains test_reify_audit_pdrop.sh" \
    plan_has "$_PDROP_LEAF"
plan_for_branch "$FIX_B" crates/reify-eval/src/compute_targets/pdrop_probe.rs
assert "B-PDROP-add/decl: crates/reify-eval/src/compute_targets/*.rs (the declaration scope) -> plan contains test_reify_audit_pdrop.sh" \
    plan_has "$_PDROP_LEAF"

echo ""
echo "--- Scenario B-PDROP-mod: MODIFY of a stdlib .ri -> PDROP leaf emitted ---"
plan_for_branch_modify "$FIX_MOD" crates/reify-compiler/stdlib/pdrop_probe.ri
assert "B-PDROP-mod: plan contains test_reify_audit_pdrop.sh (an edited structure can grow a field no trampoline reads)" \
    plan_has "$_PDROP_LEAF"

echo ""
echo "--- Scenario B-PDROP-del-decl: DELETE of a declaration-scope file -> PDROP leaf emitted (diverges from B-PDIAG-del) ---"
plan_for_branch_delete "$FIX_MOD" crates/reify-eval/src/lib.rs
assert "B-PDROP-del-decl: plan contains test_reify_audit_pdrop.sh (a deleted declaration leaves its trampoline undeclared, High)" \
    plan_has "$_PDROP_LEAF"

echo ""
echo "--- Scenario B-PDROP-del-baseline: DELETE of the ledger -> PDROP leaf emitted ---"
plan_for_branch_delete "$FIX_MOD" crates/reify-audit/pdrop-baseline.txt
assert "B-PDROP-del-baseline: plan contains test_reify_audit_pdrop.sh (with the ledger gone every undeclared target is High)" \
    plan_has "$_PDROP_LEAF"

echo ""
echo "--- Scenario B-PDROP-rename-out: a stdlib .ri RENAMED out of the census -> PDROP leaf emitted (only its D side carries the trigger) ---"
# The root argument is a test path, outside the declaration scope, and the
# destination (docs/) is outside the census, so the only PDROP trace in the
# diff is the .ri's own D side. That pins BOTH D-inclusion and --no-renames.
plan_for_branch_rename "$FIX_MOD" crates/reify-compiler/stdlib/pdrop_probe.ri docs/pdrop_probe.ri \
    crates/reify-eval/tests/foo.rs '// touched'
assert "B-PDROP-rename-out: plan contains test_reify_audit_pdrop.sh (a structure moved out of the census stales its ledger rows)" \
    plan_has "$_PDROP_LEAF"

echo ""
echo "--- Scenario B-PDROP-scanner: PDROP's own sources and its matrix .py -> PDROP leaf emitted; another reify-audit source -> none ---"
plan_for_branch "$FIX_B" crates/reify-audit/src/pdrop/pdrop_probe.rs
assert "B-PDROP-scanner: crates/reify-audit/src/pdrop/*.rs (the scanner) -> plan contains test_reify_audit_pdrop.sh" \
    plan_has "$_PDROP_LEAF"
plan_for_branch "$FIX_B" crates/reify-audit/src/bin/pdrop-baseline-gen.rs
assert "B-PDROP-scanner: crates/reify-audit/src/bin/pdrop-baseline-gen.rs (the ledger writer) -> plan contains test_reify_audit_pdrop.sh" \
    plan_has "$_PDROP_LEAF"
plan_for_branch "$FIX_B" tests/infra/test_reify_audit_pdrop.py
assert "B-PDROP-scanner: tests/infra/test_reify_audit_pdrop.py (the matrix, through the infra map) -> plan contains test_reify_audit_pdrop.sh" \
    plan_has "$_PDROP_LEAF"
plan_for_branch "$FIX_B" crates/reify-audit/src/pdiag_probe.rs
assert "B-PDROP-scanner/control: crates/reify-audit/src/pdiag_probe.rs (not a PDROP source) -> plan LACKS test_reify_audit_pdrop.sh" \
    plan_lacks "$_PDROP_LEAF"

echo ""
echo "--- Scenario B-PDROP-neg: a test path in a declaring crate, docs-only -> NO PDROP leaf ---"
plan_for_branch "$FIX_B" crates/reify-eval/tests/pdrop_probe.rs
assert "B-PDROP-neg/tests: crates/reify-eval/tests/*.rs -> plan LACKS test_reify_audit_pdrop.sh" \
    plan_lacks "$_PDROP_LEAF"
plan_for_branch "$FIX_B" docs/note.md
assert "B-PDROP-neg/docs: docs-only branch -> plan LACKS test_reify_audit_pdrop.sh" \
    plan_lacks "$_PDROP_LEAF"

echo ""
echo "--- Scenario B-PDROP-staged: a staged stdlib .ri -> NO PDROP leaf (the selector is branch-scope only) ---"
plan_for "$FIX" staged crates/reify-compiler/stdlib/pdrop_probe.ri
assert "B-PDROP-staged: plan LACKS test_reify_audit_pdrop.sh" \
    plan_lacks "$_PDROP_LEAF"

# ---------------------------------------------------------------------------
# Scenario B-PDROP-merge / B-PDROP-all: no SELECTIVE PDROP leaf under the merge
# role or --scope all — run_all.sh runs the file wholesale there (exactly-once,
# INV-5). Same two-guard reasoning as B-PDIAG-merge.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B-PDROP-merge / B-PDROP-all: stdlib .ri add under DF_VERIFY_ROLE=merge, and under --scope all -> no selective PDROP leaf ---"
git -C "$FIX_B" checkout -q -b task-branch
mkdir -p "$FIX_B/crates/reify-compiler/stdlib"
printf 'x\n' > "$FIX_B/crates/reify-compiler/stdlib/pdrop_merge_probe.ri"
git -C "$FIX_B" add crates/reify-compiler/stdlib/pdrop_merge_probe.ri
git -C "$FIX_B" commit -q -m "task changes"
fixture_plan "$FIX_B" "Scenario B-PDROP-merge / B-PDROP-all: _PDROP_PLAN_MERGE" _PDROP_PLAN_MERGE DF_VERIFY_ROLE=merge bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
fixture_plan "$FIX_B" "Scenario B-PDROP-merge / B-PDROP-all: _PDROP_PLAN_ALL" _PDROP_PLAN_ALL bash scripts/verify.sh all --profile debug --scope all --include-infra --print-plan
fixture_plan "$FIX_B" "Scenario B-PDROP-merge / B-PDROP-all: PLAN_OUT" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
git -C "$FIX_B" checkout -q main
git -C "$FIX_B" branch -q -D task-branch
rm -f "$FIX_B/crates/reify-compiler/stdlib/pdrop_merge_probe.ri"
assert "B-PDROP-merge-vacuity: the SAME branch under plain --scope branch DOES emit the PDROP leaf" \
    plan_has "$_PDROP_LEAF"
assert "B-PDROP-merge: scope=all in plan header (DF_VERIFY_ROLE=merge forces full scope)" \
    plan_header_fields_are "$_PDROP_PLAN_MERGE" plan scope all
assert "B-PDROP-merge: selective PDROP leaf ABSENT (run_all.sh owns it wholesale at the merge tier)" \
    refute plan_match "$_PDROP_PLAN_MERGE" "$_PDROP_LEAF"
assert "B-PDROP-all: selective PDROP leaf ABSENT under --scope all" \
    refute plan_match "$_PDROP_PLAN_ALL" "$_PDROP_LEAF"

# ===========================================================================
# DEL-* scenarios (task 5140): scope classification must be deletion-aware.
# The planner derives its changed-file list with one `git diff` for both
# scopes (scripts/reify_verify/scope.py::gather_changed: the index under
# --scope staged, the merge base under --scope branch). Its filter must keep
# D: an ACMR filter silently omits Deleted (D) paths, so a branch/stage whose
# ONLY change deletes a file would be invisible to decide_scope. A D-status diff requires the file to already
# exist at the diff base, so each scenario seeds its artifact into the
# fixture's committed base via make_branch_fixture, then deletes it on a
# task-branch (branch scope) / stages its removal (staged scope). Dedicated
# inline fixtures (FIX_B5/FIX_C5 idiom), left dirty and reclaimed by the
# EXIT trap.
#
# Every scenario in this block requires the ACMRD diff-filter: a filter
# without D drops the deletion from `_files`, so decide_scope classifies
# nothing (RUN_RUST=0 RUN_GUI=0 RUN_OCCT_GATE=0) and the scenario reds. That
# includes DEL-crate-branch's companion REIFY_AFFECTED_CRATES_OVERRIDE
# measurement (narrowing is unreachable while RUN_RUST=0) and DEL-occt-branch
# (locks the gate=1-via-deletion outcome alongside DEL-crate-branch's gate=0
# case).
# ===========================================================================
echo ""
echo "=== Deletion-aware scope classification (task 5140 DEL-* scenarios) ==="

# ---------------------------------------------------------------------------
# Scenario DEL-crate-branch: deleting a non-OCCT crate file on a branch is
# still classified into scope. Locks gather_changed's branch diff.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario DEL-crate-branch: delete crates/reify-doc file on branch -> still classified ---"
FIX_DEL_CRATE=""
make_branch_fixture FIX_DEL_CRATE
# Seed the artifact into the committed base on `main` — a Deleted-status diff
# requires the file to already exist at $_MERGE_BASE.
mkdir -p "$FIX_DEL_CRATE/crates/reify-doc/src"
printf 'x\n' > "$FIX_DEL_CRATE/crates/reify-doc/src/lib.rs"
git -C "$FIX_DEL_CRATE" add crates/reify-doc/src/lib.rs
git -C "$FIX_DEL_CRATE" commit -q -m "seed reify-doc"
git -C "$FIX_DEL_CRATE" checkout -q -b task-branch
git -C "$FIX_DEL_CRATE" rm -q crates/reify-doc/src/lib.rs
git -C "$FIX_DEL_CRATE" commit -q -m "delete reify-doc"
fixture_plan "$FIX_DEL_CRATE" "Scenario DEL-crate-branch: PLAN_DEL_CRATE" PLAN_DEL_CRATE bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
# Companion measurement on the SAME committed deletion, captured before
# fixture cleanup below: with REIFY_AFFECTED_CRATES_OVERRIDE set, this
# non-global crate deletion DOES narrow (NARROW_ACTIVE=1, affected=<crate>,
# not ALL). The override bypasses affected_crates() entirely
# (scripts/reify_verify/narrowing.py::_closure returns it verbatim), so this
# does NOT exercise affected_crates' C4
# short-circuit on the module's `is_global` fact (scripts/
# reify_path_attribution.py) — it exists only to prove the ALL-vs-narrowed
# distinction is reachable in this suite at all. Without an override, every
# real call into affected_crates() in this workspace-less fixture fails wide
# to ALL (`cargo metadata` has no workspace to inspect — the C5 fallback), so
# DEL-global-branch's "affected=ALL" below can't by itself distinguish the
# deliberate `is_global` short-circuit from that fixture-wide fallback. This
# companion shows narrowing IS achievable for the identical
# deleted-non-OCCT-crate input, which is what makes DEL-global-branch's
# "deleted global defeats narrowing" claim meaningful.
fixture_plan "$FIX_DEL_CRATE" "Scenario DEL-crate-branch: PLAN_DEL_CRATE_NARROWED" PLAN_DEL_CRATE_NARROWED REIFY_AFFECTED_CRATES_OVERRIDE="reify-doc" bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
git -C "$FIX_DEL_CRATE" checkout -q main
git -C "$FIX_DEL_CRATE" branch -q -D task-branch
# FIX_DEL_CRATE left dirty; cleaned up by the EXIT trap via _TMPDIRS.
assert "DEL-crate-branch: scope=branch reported in plan header" \
    plan_header_fields_are "$PLAN_DEL_CRATE" plan scope branch
assert "DEL-crate-branch: RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=0 (deleted non-OCCT crate classified)" \
    plan_header_fields_are "$PLAN_DEL_CRATE" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 0
assert "DEL-crate-branch/override: NARROW_ACTIVE=1 affected=reify-doc (non-global deletion narrows when override set)" \
    plan_header_fields_are "$PLAN_DEL_CRATE_NARROWED" narrowing NARROW_ACTIVE 1 affected reify-doc

# ---------------------------------------------------------------------------
# Scenario DEL-occt-branch: deleting an OCCT-touching crate file on a branch
# still routes through decide_scope's `crates/*` case and sets the
# conservative OCCT gate (RUN_OCCT_GATE=1). Contrasts with DEL-crate-branch
# above (non-OCCT crate deletion -> RUN_OCCT_GATE=0): classification is
# diff-filter-agnostic once ACMRD lets the deleted path reach decide_scope,
# so a deletion under a declared OCCT crate (occt-touching-crates.txt) must
# still gate exactly like an Added/Modified change would (Scenario B6).
# Locks gather_changed's branch diff for the gate=1-via-deletion outcome.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario DEL-occt-branch: delete crates/reify-eval file on branch -> gate=1 ---"
FIX_DEL_OCCT=""
make_branch_fixture FIX_DEL_OCCT
# Seed the artifact into the committed base on `main` — a Deleted-status diff
# requires the file to already exist at $_MERGE_BASE.
mkdir -p "$FIX_DEL_OCCT/crates/reify-eval/src"
printf 'x\n' > "$FIX_DEL_OCCT/crates/reify-eval/src/lib.rs"
git -C "$FIX_DEL_OCCT" add crates/reify-eval/src/lib.rs
git -C "$FIX_DEL_OCCT" commit -q -m "seed reify-eval"
git -C "$FIX_DEL_OCCT" checkout -q -b task-branch
git -C "$FIX_DEL_OCCT" rm -q crates/reify-eval/src/lib.rs
git -C "$FIX_DEL_OCCT" commit -q -m "delete reify-eval"
fixture_plan "$FIX_DEL_OCCT" "Scenario DEL-occt-branch: PLAN_DEL_OCCT" PLAN_DEL_OCCT bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
git -C "$FIX_DEL_OCCT" checkout -q main
git -C "$FIX_DEL_OCCT" branch -q -D task-branch
# FIX_DEL_OCCT left dirty; cleaned up by the EXIT trap via _TMPDIRS.
assert "DEL-occt-branch: RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1 (deleted OCCT-touching crate forces gate)" \
    plan_header_fields_are "$PLAN_DEL_OCCT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1

# ---------------------------------------------------------------------------
# Scenario DEL-global-branch: deleting a workspace-global (Cargo.lock) on a
# branch hits decide_scope's conservative-gate case AND forces affected=ALL
# in Phase-2 narrowing. Locks gather_changed's branch diff.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario DEL-global-branch: delete Cargo.lock on branch -> conservative gate + affected=ALL ---"
FIX_DEL_GLOBAL=""
make_branch_fixture FIX_DEL_GLOBAL
printf '# lockfile\n' > "$FIX_DEL_GLOBAL/Cargo.lock"
git -C "$FIX_DEL_GLOBAL" add Cargo.lock
git -C "$FIX_DEL_GLOBAL" commit -q -m "seed Cargo.lock"
git -C "$FIX_DEL_GLOBAL" checkout -q -b task-branch
git -C "$FIX_DEL_GLOBAL" rm -q Cargo.lock
git -C "$FIX_DEL_GLOBAL" commit -q -m "delete Cargo.lock"
fixture_plan "$FIX_DEL_GLOBAL" "Scenario DEL-global-branch: PLAN_DEL_GLOBAL" PLAN_DEL_GLOBAL bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
git -C "$FIX_DEL_GLOBAL" checkout -q main
git -C "$FIX_DEL_GLOBAL" branch -q -D task-branch
# FIX_DEL_GLOBAL left dirty; cleaned up by the EXIT trap via _TMPDIRS.
assert "DEL-global-branch: RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1 (deleted workspace-global -> conservative gate)" \
    plan_header_fields_are "$PLAN_DEL_GLOBAL" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1
assert "DEL-global-branch: NARROW_ACTIVE=0 affected=ALL (deleted global defeats narrowing)" \
    plan_header_fields_are "$PLAN_DEL_GLOBAL" narrowing NARROW_ACTIVE 0 affected ALL

# ---------------------------------------------------------------------------
# Scenario DEL-crate-staged: staging the deletion of a non-OCCT crate file
# (index-vs-HEAD = D) is still classified into scope. Locks gather_changed's
# staged (index) diff.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario DEL-crate-staged: stage deletion of crates/reify-doc file -> still classified ---"
FIX_DEL_STAGED=""
make_branch_fixture FIX_DEL_STAGED
mkdir -p "$FIX_DEL_STAGED/crates/reify-doc/src"
printf 'x\n' > "$FIX_DEL_STAGED/crates/reify-doc/src/lib.rs"
git -C "$FIX_DEL_STAGED" add crates/reify-doc/src/lib.rs
git -C "$FIX_DEL_STAGED" commit -q -m "seed reify-doc"
git -C "$FIX_DEL_STAGED" rm -q crates/reify-doc/src/lib.rs
fixture_plan "$FIX_DEL_STAGED" "Scenario DEL-crate-staged: PLAN_DEL_STAGED" PLAN_DEL_STAGED bash scripts/verify.sh all --profile debug --scope staged --include-infra --print-plan
# FIX_DEL_STAGED left dirty (deletion staged, uncommitted); cleaned up by the
# EXIT trap via _TMPDIRS.
assert "DEL-crate-staged: RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=0 (staged deletion of non-OCCT crate classified)" \
    plan_header_fields_are "$PLAN_DEL_STAGED" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 0

test_summary
