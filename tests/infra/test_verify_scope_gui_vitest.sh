#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_verify_scope_gui_vitest.sh —
# The GUI vitest lane: RUN_GUI_VITEST and the gui-feature nextest pass follow
# the affected-crate closure and frontend-read paths (GV-*), and a failed
# rename-source diff widens rather than aborts (GV-FAILWIDE-*).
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

echo "=== verify.sh GUI vitest lane ==="

FIX=""
make_fixture FIX
FIX_B=""
make_branch_fixture FIX_B

# ---------------------------------------------------------------------------
# GV-* (task 7427): the vitest lane is gated on the affected-crate closure.
#
# RUN_GUI = rust|gui made EVERY Rust change pay the full node lane — npm ci
# twice, tsc, and the whole vitest suite. tsc stays unconditional (the GUI
# consumes generated Rust->TS bindings, so any Rust change can break it), but
# vitest now runs only when something the frontend actually reads changed:
# a frontend-read path (GUI_PATH_SIGNAL), or an affected-crate closure that
# reaches reify-gui — the same predicate, one implementation, that task 6268's
# gui-feature nextest pass uses — or an explicit spec request (GV-9).
#
# The closure must be driven hermetically here: FIX_B has no cargo workspace,
# so `cargo metadata` always fails and affected_crates() always returns the ALL
# sentinel. plan_for_branch_env supplies REIFY_AFFECTED_CRATES_OVERRIDE.
# The two override values used below are pinned against the REAL repo by
# tests/infra/test_affected_crates_lib.sh (reify-doc's closure excludes
# reify-gui; reify-eval's includes it), so they cannot drift into fiction.
#
# Each classification assertion below reads RUN_RUST, RUN_GUI, RUN_OCCT_GATE and
# RUN_GUI_VITEST by name through plan_header_fields_are, so it holds wherever
# the printer places a field, and a missing field reds it.
# ---------------------------------------------------------------------------

# The gui block's own inner chain. `cd gui && ` tells it apart from the sidecar
# block's, which starts `cd gui/sidecar && `. The trailing quote is what pins
# "typecheck ran and nothing followed it".
_GUI_LANE_WITH_VITEST="cd gui && .*npm ci && npm run typecheck && ../scripts/gui-vitest-run.sh'"
_GUI_LANE_TSC_ONLY="cd gui && .*npm ci && npm run typecheck'"

# The gui-FEATURE nextest pass — a different consumer of the SAME predicate, and
# the discriminating one.  The vitest lane has three routes into it
# (GUI_PATH_SIGNAL, the closure, an explicit spec request), so a RUN_GUI_VITEST
# assertion cannot isolate the closure arm; this pass has exactly one route and
# therefore can.  Used in BOTH directions across the suite — plan_lacks on GV-7's
# computed-empty closure, plan_has on GV-FAILWIDE-1/2's unavailable one — so
# neither reading can go vacuously green on a pattern that stopped matching.
# Since task 12926 the gui-feature pass's build line names what it builds.
_GUI_FEATURE_PASS="build-test-programs\.py .* -- -p reify-gui --features gui"

echo ""
echo "--- Scenario GV-1: crate OUTSIDE reify-gui's cone -> tsc yes, vitest NO ---"
plan_for_branch_env "$FIX_B" "REIFY_AFFECTED_CRATES_OVERRIDE=reify-cli reify-doc reify-doc-build reify-eval" \
    crates/reify-doc/src/lib.rs
assert "GV-1: RUN_GUI_VITEST=0 beside RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=0" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 0 RUN_GUI_VITEST 0
assert "GV-1: gui typecheck still runs (generated bindings)" \
    plan_has "$_GUI_LANE_TSC_ONLY"
assert "GV-1: vitest skipped — no gui-vitest-run.sh anywhere in the plan" \
    plan_lacks 'gui-vitest-run.sh'

echo ""
echo "--- Scenario GV-2: crate INSIDE reify-gui's cone -> full npm ci && typecheck && test ---"
plan_for_branch_env "$FIX_B" "REIFY_AFFECTED_CRATES_OVERRIDE=reify-eval reify-gui reify-cli" \
    crates/reify-eval/src/lib.rs
assert "GV-2: RUN_GUI_VITEST=1 (reify-gui ∈ closure)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1 RUN_GUI_VITEST 1
assert "GV-2: gui lane carries the full npm ci && typecheck && test chain" \
    plan_has "$_GUI_LANE_WITH_VITEST"

echo ""
echo "--- Scenario GV-3: frontend change, no Rust at all -> vitest runs ---"
plan_for_branch_env "$FIX_B" "" gui/src/App.tsx
assert "GV-3: RUN_RUST=0, RUN_GUI=1, RUN_GUI_VITEST=1 (a frontend-read path changed)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 1 RUN_OCCT_GATE 0 RUN_GUI_VITEST 1
assert "GV-3: gui lane carries the vitest runner" \
    plan_has "$_GUI_LANE_WITH_VITEST"

# The three fixtures above cover the SKIP decision and its two positive
# routes. GV-4..GV-8 cover the arms they do not reach — every one of which
# must come out RUNNING the lane, because the whole ladder fails open.

echo ""
echo "--- Scenario GV-4: C5 unmappable path (ALL sentinel) -> vitest runs ---"
plan_for_branch_env "$FIX_B" "" scripts/foo.sh
assert "GV-4: RUN_GUI_VITEST=1 — a widened closure can never SKIP the lane" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1 RUN_GUI_VITEST 1
assert "GV-4: gui lane carries the vitest runner" \
    plan_has "$_GUI_LANE_WITH_VITEST"

# GV-4b isolates what GV-4 cannot. An unmappable path also takes
# decide_scope's conservative `*)` catch-all, which sets GUI_PATH_SIGNAL=1 —
# so GV-4 would pass even if the closure arm were deleted outright. Pairing a
# crates/** path (GUI_PATH_SIGNAL=0) with a malformed knob routes the decision
# through closure_reaches_reify_gui's fail-wide arm and nothing else.
echo ""
echo "--- Scenario GV-4b: malformed closure knob + crates/** path -> fail WIDE to vitest ---"
plan_for_branch_env "$FIX_B" "REIFY_AFFECTED_CRATES_OVERRIDE=   " crates/reify-doc/src/lib.rs
assert "GV-4b: RUN_GUI_VITEST=1 — a whitespace-only knob is 'unavailable', not 'excludes reify-gui'" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 0 RUN_GUI_VITEST 1
assert "GV-4b: gui lane carries the vitest runner" \
    plan_has "$_GUI_LANE_WITH_VITEST"

echo ""
echo "--- Scenario GV-5a: --scope all -> vitest unconditional (C2) ---"
plan_for "$FIX" all crates/reify-doc/src/lib.rs
assert "GV-5a: RUN_GUI_VITEST=1 at scope=all — the merge gate never narrows" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1 RUN_GUI_VITEST 1
assert "GV-5a: gui lane carries the vitest runner" \
    plan_has "$_GUI_LANE_WITH_VITEST"

# The same crate GV-1 skips on. DF_VERIFY_ROLE=merge forces --scope all, so
# the merge gate keeps the lane even for a closure that excludes reify-gui —
# which is what makes a task-tier skip a LATENCY cost and never a coverage
# hole.
echo ""
echo "--- Scenario GV-5b: DF_VERIFY_ROLE=merge --scope branch (forced to all) -> vitest runs ---"
plan_for_branch_env "$FIX_B" "DF_VERIFY_ROLE=merge" crates/reify-doc/src/lib.rs
assert "GV-5b: RUN_GUI_VITEST=1 under the merge role" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1 RUN_GUI_VITEST 1
assert "GV-5b: gui lane carries the vitest runner" \
    plan_has "$_GUI_LANE_WITH_VITEST"

# GV-6 — task 6435 regression guard. A JSON-pinned fixture gets gui=1 for
# exactly one reason: to run the GUI grammar drift ledger for an edit to a
# fixture it pins. A narrowing that skipped vitest here would delete that
# task's whole coverage argument while leaving its RUN_GUI=1 assertion
# (test_verify_scope_record.py::TestDerivedFixtureCoupling) passing. The pin
# is read from the sandbox's own committed pins JSON, so it cannot drift from
# the real pin set, and must be GUI-ONLY: named by no tracked *.rs of the
# sandbox, since a Rust-coupled pin classifies RUN_RUST=1, a different arm.
echo ""
echo "--- Scenario GV-6: JSON-pinned prd-gate fixture -> vitest runs (task 6435) ---"
_GV6_PINS="$(python3 -I -c '
import json, sys
with open(sys.argv[1], encoding="utf-8") as f:
    pins = json.load(f)
for p in pins:
    if isinstance(p, str) and p.startswith("tests/prd-gate/fixtures/") and p.endswith(".ri"):
        print(p)
' "$FIX/gui/src/__tests__/reifyGrammarCorpus.expected-clean.json" | sort -u || true)"
_GV6_RUST_NAMED="$(git -C "$FIX" grep -h -o -E "$_PG_FIX_PAT" -- '*.rs' | sort -u || true)"
_GV6_PIN="$(printf '%s\n' "$_GV6_PINS" \
    | grep -vxF -f <(printf '%s\n' "$_GV6_RUST_NAMED") | sed -n 1p || true)"
assert "GV-6: a pinned fixture was derived (guard is not vacuous)" \
    test -n "$_GV6_PIN"
plan_for "$FIX" staged "$_GV6_PIN"
assert "GV-6: $_GV6_PIN -> RUN_RUST=0, RUN_GUI=1, RUN_GUI_VITEST=1 (the ledger is the point of gui=1)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 0 RUN_GUI 1 RUN_OCCT_GATE 0 RUN_GUI_VITEST 1
assert "GV-6: gui lane carries the vitest runner" \
    plan_has "$_GUI_LANE_WITH_VITEST"

# GV-7 — task 6268's COMPUTED-EMPTY closure, and the one scenario that pins
# both halves of it at once. A tests/infra-only branch diff yields RUN_RUST=1
# from decide_scope's conservative catch-all but an EMPTY closure from
# affected-crates-lib's non-crate allowlist — and that emptiness was DERIVED
# from this run's own changed-file list, so it proves reify-gui is unaffected
# rather than merely failing to say. Cited, not restated: see
# closure_reaches_reify_gui's computed-empty arm.
#
# The two assertions go opposite ways ON PURPOSE, and the difference is
# derived, not incidental. The gui-FEATURE pass is narrowed AWAY: it has one
# route in, this predicate. The VITEST lane is value-preserved: decide_scope's
# `*)` catch-all sets `rust=1; gui=1; gate=1` together for tests/infra/*, so
# GUI_PATH_SIGNAL=1 carries it regardless of what the closure says. That is
# general, not a property of this fixture — a closure can only be
# computed-empty when every changed path is non-crate, and of those classes
# only tests/infra/* reaches RUN_RUST=1, via that same catch-all.
#
# The headline is a NEGATIVE (plan_lacks), so it gets an anti-vacuity control
# FIRST, the same discipline b11/b13/b15 keep in
# test_verify_gui_feature_test_pass.sh. plan_for_branch_env captures
# with `|| true` and asserts nothing itself, so on retry exhaustion PLAN_OUT can
# be a partial dump that still carries the preamble both the scope-header check
# and the vitest-lane grep live in — and then the one assertion pinning the
# COMPUTED-EMPTY arm at the branch tier would go green for the wrong reason.
# GV-FAILWIDE-2's plan_has on the same pattern guards pattern DRIFT, not
# truncation of THIS capture.
echo ""
echo "--- Scenario GV-7: tests/infra-only branch diff (computed-empty closure) -> vitest runs, gui-feature pass narrowed away ---"
plan_for_branch_env "$FIX_B" "" tests/infra/foo.sh
assert "GV-7: plan capture is complete (the plan_lacks below must not be satisfied by a truncated dump)" \
    plan_capture_complete "$PLAN_OUT"
assert "GV-7: RUN_GUI_VITEST=1 on a computed-empty closure (carried by GUI_PATH_SIGNAL, not the closure)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1 RUN_GUI_VITEST 1
assert "GV-7: gui lane carries the vitest runner" \
    plan_has "$_GUI_LANE_WITH_VITEST"
# Positive control on the command BODY specifically: proves test passes were
# emitted at all, and simultaneously pins that a computed-empty closure does not
# activate narrowing for the other passes (NARROW_ACTIVE stays 0, so they keep
# --workspace).
assert "GV-7: the plan is a real full-workspace test plan (carries a --workspace test pass)" \
    plan_has 'build-test-programs\.py .* -- --workspace'
assert "GV-7: the gui-feature nextest pass IS narrowed away (a diff touching zero crates cannot reach reify-gui)" \
    plan_lacks "$_GUI_FEATURE_PASS"

echo ""
echo "--- Scenario GV-8: examples/*.ri branch diff -> vitest runs (grammar ledger reads examples/) ---"
plan_for_branch_env "$FIX_B" "" examples/foo.ri
assert "GV-8: RUN_GUI_VITEST=1 for a corpus edit" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1 RUN_GUI_VITEST 1
assert "GV-8: gui lane carries the vitest runner" \
    plan_has "$_GUI_LANE_WITH_VITEST"

# GV-9 — an explicit spec request is a third route into the lane. dark-factory
# forwards REIFY_GUI_RETRY_SPECS for a narrowed re-run; on GV-1's own fixture
# (a real closure that excludes reify-gui) the gate would otherwise drop them
# and report green having never run the specs it was asked to re-run. Unreachable
# today only because DF_VERIFY_ROLE=merge forces --scope all (GV-5b), i.e. the
# safety rested on an invariant enforced in another subsystem; this pins it here.
#
# Two env values are needed and plan_for_branch_env carries exactly one, so the
# specs ride the exported parent environment while the override takes the hook.
echo ""
echo "--- Scenario GV-9: REIFY_GUI_RETRY_SPECS on a closure that excludes reify-gui -> vitest runs the specs ---"
export REIFY_GUI_RETRY_SPECS="src/__tests__/foo.test.ts"
plan_for_branch_env "$FIX_B" "REIFY_AFFECTED_CRATES_OVERRIDE=reify-cli reify-doc reify-doc-build reify-eval" \
    crates/reify-doc/src/lib.rs
unset REIFY_GUI_RETRY_SPECS
assert "GV-9: RUN_GUI_VITEST=1 — a requested spec is never silently dropped" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 0 RUN_GUI_VITEST 1
assert "GV-9: the gui lane forwards the requested spec, not a bare runner invocation" \
    plan_has "cd gui && .*npm ci && npm run typecheck && ../scripts/gui-vitest-run.sh src/__tests__/foo\.test\.ts'"

# ---------------------------------------------------------------------------
# GV-FAILWIDE-* (task 7427): decide_scope's rename-source fail-wide returns.
#
# The rename-source recovery (task 5536) deliberately fails WIDE when its own
# `git diff --diff-filter=R` fails, rather than silently losing the source
# side of a renamed fixture. Those two returns are the only decide_scope exits
# GV-1..GV-8 never reach — every scenario above leaves decide_scope through
# its normal tail — so the widening tuple they set is untested, and the vitest
# gate reads a variable they never assign.
#
# Driven by a PATH shim that fails ONLY the exact `--diff-filter=R` argument
# and execs the real binary for everything else — notably the primary
# --diff-filter=ACMRD diff, which must keep succeeding for the run to reach
# the vitest gate at all. Same PATH-stub shape as seed_warm_lane_harness_lib.sh
# and test_warm_lane_pool.sh; the shim records each firing so a scenario that
# silently stopped triggering the arm fails instead of passing vacuously
# (both fixtures widen for other reasons too, so "vitest ran" alone is not
# evidence the fail-wide path was taken).
#
# Assert on RUN_GUI_VITEST=1, not merely "the run did not abort": an
# initializer-only fix would leave these returns at GUI_PATH_SIGNAL=0 and
# reach vitest only via closure_reaches_reify_gui's closure-unavailable arm.
# The emitted lane is what distinguishes a deliberate widening from that
# accident.
# ---------------------------------------------------------------------------
FW_SHIM=""
make_rename_diff_fail_shim FW_SHIM

echo ""
echo "--- Scenario GV-FAILWIDE-1: staged rename-source diff fails -> widen, not abort ---"
rm -f "$FW_SHIM/fired" "$FW_SHIM/stderr.log"
plan_for_staged_shimmed "$FIX" "$FW_SHIM" crates/reify-doc/src/lib.rs
assert "GV-FAILWIDE-1: the shim fired (the fail-wide return was actually taken)" \
    test -s "$FW_SHIM/fired"
assert "GV-FAILWIDE-1: the C5 WARNING is still printed" \
    bash -c 'grep -q "rename-source diff failed — failing WIDE" "$1"' _ "$FW_SHIM/stderr.log"
assert "GV-FAILWIDE-1: RUN_GUI_VITEST=1 — failing wide runs the whole lane" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1 RUN_GUI_VITEST 1
assert "GV-FAILWIDE-1: gui lane carries the vitest runner" \
    plan_has "$_GUI_LANE_WITH_VITEST"
# The load-bearing companion to GV-7, and the ONLY fixture that can be one.
# These returns set RUN_RUST=1 and leave CHANGED_FILES_RAW="" — the exact "no
# file list" shape that used to be indistinguishable from "a diff touching zero
# crates", and the reason the empty closure could not be tightened before task
# 6268. GV-7 narrows that shape away; this asserts THIS one still widens, so
# the two stayed distinguished rather than both collapsing to "narrow away".
#
# It discriminates where the RUN_GUI_VITEST assertion above cannot: those
# returns set GUI_PATH_SIGNAL=1 explicitly, so the vitest assertion would hold
# even if the closure arm were deleted outright. The gui-feature pass has no
# second route in — it is emitted ONLY via closure_reaches_reify_gui.
assert "GV-FAILWIDE-1: an UNAVAILABLE closure still emits the gui-feature pass (CHANGED_FILES_RAW='' is not proof of zero crates)" \
    plan_has "$_GUI_FEATURE_PASS"

# The branch twin. plan_for_branch_env's `env ${2:+"$2"}` hook (pre-1) carries
# the shim; its capture discards fd 2 by construction, so the WARNING-text
# assertion lives on the staged scenario above and the shim log is what proves
# this arm fired.
echo ""
echo "--- Scenario GV-FAILWIDE-2: branch rename-source diff fails -> widen, not abort ---"
rm -f "$FW_SHIM/fired"
plan_for_branch_env "$FIX_B" "PATH=$FW_SHIM:$PATH" crates/reify-doc/src/lib.rs
assert "GV-FAILWIDE-2: the shim fired (the fail-wide return was actually taken)" \
    test -s "$FW_SHIM/fired"
assert "GV-FAILWIDE-2: RUN_GUI_VITEST=1 — failing wide runs the whole lane" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1 RUN_GUI_VITEST 1
assert "GV-FAILWIDE-2: gui lane carries the vitest runner" \
    plan_has "$_GUI_LANE_WITH_VITEST"
assert "GV-FAILWIDE-2: an UNAVAILABLE closure still emits the gui-feature pass on the branch tier too" \
    plan_has "$_GUI_FEATURE_PASS"

test_summary
