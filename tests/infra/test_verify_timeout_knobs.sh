#!/usr/bin/env bash
# run-all-bucket: pool
# The verify planner's timeout knobs and role walls reach the command line: each
# case captures `scripts/verify.sh --print-plan` under one knob or role and
# asserts the wall each pass renders.
#
# SCOPE SPLIT: the RELATIONSHIPS between walls (a role's wall against the nextest
# per-test ceilings, the merge outer wall against the inner ones) are guarded in
# tests/infra/test_verify_role_policy.py (TestHeavyReachability,
# TestMergeOuterWall). This member guards only the RENDERING.
#
# CAPTURE SHAPE (task 6247), the same at every site: capture into a _RAW variable
# via capture_print_plan (which retries until the dump is complete), assert
# plan_capture_complete on that RAW dump, and only THEN reduce it to command
# lines with plan_strip_comments. The order is forced: the completeness markers
# are themselves comment lines, so stripping first destroys the evidence of
# truncation and a short capture reads as "pattern absent", a misleading contract
# failure instead of a retry. Each capture carries `|| true` because
# capture_print_plan returns 1 on exhaustion and would otherwise trip
# `set -euo pipefail` before the completeness assertion can report.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"

# release_declared_set() is the single source of truth for the declared
# release-sensitive crate set, so T17-AMB's non-vacuity guard cannot drift from
# scripts/release-sensitive-crates.txt through a second grep over that file.
[ -f "$REPO_ROOT/scripts/release-scope-lib.sh" ] || { echo "ERROR: release-scope-lib.sh not found at $REPO_ROOT/scripts/release-scope-lib.sh"; exit 1; }
source "$REPO_ROOT/scripts/release-scope-lib.sh"

VERIFY="$REPO_ROOT/scripts/verify.sh"

# capture_merge_plan <raw_var> <errfile> [env args...]
# capture_merge_plan_unpinned <raw_var> <errfile> [env args...]
#
# Capture the merge role's `test` plan into <raw_var>, verify's stderr into
# <errfile>. The env args follow env's own grammar: `-u NAME` first, then
# NAME=VALUE.
#
# THE RULE (#7580, #7581): every DF_VERIFY_ROLE=merge capture in this file goes
# through capture_merge_plan. Only the merge role consults
# REIFY_RELEASE_DELTA_SKIP (scripts/reify_verify/policy.py ROLE_TABLE
# release_delta_skip_eligible; releasescope.decide_release_delta), and
# dark-factory-orchestrator.yaml's verify_env sets it to 1. So on a delta-clean
# merge a capture that inherits the knob renders testregion.RELEASE_SKIP_MARKER
# in place of the release pass, and a release-wall assertion fails for a reason
# that has nothing to do with walls. capture_merge_plan unsets the knob in the
# INNERMOST env, so no caller argument can restore it, not even an explicit
# REIFY_RELEASE_DELTA_SKIP=1.
#
# The unpinned form is T17-AMB-CTRL's alone: it proves that hazard is real.
capture_merge_plan_unpinned() {
    local _cmp_out="$1" _cmp_err="$2"
    shift 2
    capture_print_plan "$_cmp_out" "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env "$@" DF_VERIFY_ROLE=merge \
        bash "$VERIFY" test --profile both --scope all --print-plan 2>"$_cmp_err"
}
capture_merge_plan() {
    local _cmp_out="$1" _cmp_err="$2"
    shift 2
    capture_merge_plan_unpinned "$_cmp_out" "$_cmp_err" "$@" env -u REIFY_RELEASE_DELTA_SKIP
}

echo "=== verify timeout knob and role wall rendering tests ==="

# -- D-series: the default plan ------------------------------------------------
# One capture with no knob and no role set, shared by D10-D17b and T2.
# --scope all makes it the full plan, whatever the index holds.
TEST_PLAN_SEGS_RAW=""
capture_print_plan TEST_PLAN_SEGS_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env bash "$VERIFY" test --profile both --scope all --print-plan || true
assert "TEST_PLAN_SEGS: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$TEST_PLAN_SEGS_RAW"
TEST_PLAN_SEGS="$(plan_strip_comments "$TEST_PLAN_SEGS_RAW")"
export TEST_PLAN_SEGS

echo ""
echo "--- D10: plan has NO cargo-test-occt-gated.sh invocation (task 4451: OCCT folded into nextest pool) ---"

# Task 4451 folds OCCT crates into the nextest pool (the `occt` test-group in
# .config/nextest.toml). The flock-gated debug pass is gone;
# cargo-test-occt-gated.sh is retained only as a standalone/manual runner.
assert "plan contains NO cargo-test-occt-gated.sh invocation (gated pass dropped, task 4451)" \
    bash -c "! printf '%s\n' \"\$TEST_PLAN_SEGS\" | grep -q './scripts/cargo-test-occt-gated\.sh'"

echo ""
echo "--- D11: nextest release pass includes -p reify-eval (sensitivity-scoped, folded, task 4451) ---"

# Release is sensitivity-scoped, and reify-eval is the OCCT crate in that scope.
# No flock wrapper: the nextest occt group handles it.
assert "plan contains nextest release pass with -p reify-eval (folded, no gated wrapper)" \
    bash -c "printf '%s\n' \"\$TEST_PLAN_SEGS\" | grep -v 'cargo-test-occt-gated\.sh' | grep -qE 'build-test-programs\.py .* -- .*-p reify-eval.*--release'"

echo ""
echo "--- D12: nextest --workspace pass has NO --exclude (OCCT folded in, task 4451) ---"

# After the fold the full-workspace debug nextest pass covers ALL crates including
# OCCT ones, and the nextest occt test-group bounds their concurrency. A bare
# --workspace pass WITHOUT --exclude is now the CORRECT form.
assert "full-workspace nextest pass does NOT have --exclude (OCCT no longer excluded, task 4451)" \
    bash -c "! printf '%s\n' \"\$TEST_PLAN_SEGS\" | grep -E 'build-test-programs\.py .* -- --workspace' | grep -q -- '--exclude'"

echo ""
echo "--- D13: nextest --workspace pass present and OCCT not excluded (coverage, task 4451) ---"

assert "plan contains a '-- --workspace' pass build (OCCT folded into the pool, not excluded)" \
    bash -c "printf '%s\n' \"\$TEST_PLAN_SEGS\" | grep -qE 'build-test-programs\.py .* -- --workspace'"

echo ""
echo "--- D17: no gated invocation in the plan; builds inside the held slot; debug nextest pass at its 60m wall ---"

# Task 4451 drops the gated passes: REIFY_OCCT_TEST_TIMEOUT= no longer appears.
#
# The debug pass's 60m outer timeout (knobs.TEST_TIMEOUT) is re-derived from
# η/4521's authoritative measured floor: 798.9s (worst-observed cold real-load) ×
# 4.5 production-weighted margin = ceil(3595.05s) → rounded up to 60m (3600s).
# Bound (3600s) > floor (798.9s) by construction (task 4520). See
# docs/prds/jobserver-merge-priority-balancer.acceptance-report.md. The release
# pass has its own wall, asserted by D17b.
#
# Task 4862 revert: build+test are one unbroken slot-held block; no --no-run
# compile pass exists outside the slot. Every pass is naming, build
# (scripts/build-test-programs.py), listing (`cargo nextest list`) and run, all
# inside the held slot; build, listing and run each have their own wall
# (scripts/reify_verify/testregion.py; tasks 12901, 12926). The wall assertions
# below target the run lines, each named by the reuse files of its pass
# (target/reify-verify/<pass>/).
assert "D17: REIFY_OCCT_TEST_TIMEOUT= does NOT appear in the plan (no gated pass, task 4451)" \
    bash -c "[ \"\$(printf '%s\n' \"\$TEST_PLAN_SEGS\" | grep -oF 'REIFY_OCCT_TEST_TIMEOUT=' | wc -l | tr -d ' ')\" -eq 0 ]"

assert "D17: no ./scripts/cargo-test-occt-gated in the plan at all (folded into nextest, task 4451)" \
    bash -c "! printf '%s\n' \"\$TEST_PLAN_SEGS\" | grep -q './scripts/cargo-test-occt-gated'"

assert "D17: every build-test-programs.py and 'cargo nextest list' line sits inside the held slot (task 4862 revert: build inside slot; tasks 12901, 12926)" \
    bash -c '
        acq=$(printf "%s\n" "$1" | grep -n "test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        rel=$(printf "%s\n" "$1" | grep -n "test-run semaphore.*RELEASE" | head -1 | cut -d: -f1)
        builds=$(printf "%s\n" "$1" | grep -nE "build-test-programs\.py|cargo nextest list" | grep -v "^[0-9]*:#" | cut -d: -f1)
        [ -n "$acq" ] && [ -n "$rel" ] && [ -n "$builds" ] || exit 1
        for ln in $builds; do [ "$ln" -gt "$acq" ] && [ "$ln" -lt "$rel" ] || exit 1; done
    ' _ "$TEST_PLAN_SEGS_RAW"

assert "D17: debug full-workspace nextest pass uses its 60m outer timeout (η/4521 floor 798.9s × 4.5, task 4520; build inside slot, task 4862)" \
    bash -c "printf '%s\n' \"\$TEST_PLAN_SEGS\" | grep -qE 'timeout --kill-after=60 60m .*cargo nextest run --binaries-metadata target/reify-verify/debug/'"

echo ""
echo "--- D17b: release nextest pass uses cold-aware 90m release inner timeout (task 5382; debug stays 60m) ---"

# The release pass carries its OWN cold-aware inner budget, DECOUPLED from the
# debug pass. The prior unified 60m (task 4520/ζ′) was derived from η/4521's floor
# (798.9s) measured cold-TARGET / WARM-sccache — it NEVER included a cold-SCCACHE
# native-kernel relink of OCCT/OpenVDB/gmsh/manifold, which pushes the combined
# release build+exec pass past 60m and SIGTERM'd it at the inner timeout
# (esc-5370-2, false "integration_skew"). Task 5382 reintroduces a
# release-specific inner budget, knobs.TEST_TIMEOUT_RELEASE (default 90m); the
# debug --workspace pass keeps knobs.TEST_TIMEOUT (60m, asserted by D17).
#
# The merge OUTER wall that must not preempt these two inner budgets is
# merge_verify_cold_command_timeout_secs (sibling task 5383). Its comment block in
# dark-factory-orchestrator.yaml is the SINGLE SOURCE for what that relationship
# does and does NOT model, and test_verify_role_policy.py's TestMergeOuterWall
# mechanises it. Deliberately no arithmetic restated here: the duplicated copy
# drifted once already (esc-5382-1 amendment review).
assert "D17b: release nextest pass uses cold-aware 90m release inner timeout (task 5382; not 60m)" \
    bash -c "printf '%s\n' \"\$TEST_PLAN_SEGS\" | grep -qE 'timeout --kill-after=60 90m .*cargo nextest run --binaries-metadata target/reify-verify/release/'"

# -- Tests T1–T7: host-relative compile timeout knobs (task 4621) ---------------
# Each case sets one REIFY_VERIFY_*_TIMEOUT knob (scripts/reify_verify/knobs.py)
# and checks the timeout token its pass renders.
#
# T1–T3: TEST_TIMEOUT (debug/base nextest budget, default 60m)
# T4–T5: CLIPPY_TIMEOUT (budget of both clippy passes, workspace and gui-feature, default 45m)
# T6–T7: CHECK_TIMEOUT (cargo check budget, default 30m)
# T8–T9: TEST_TIMEOUT_RELEASE (release-pass inner budget, default 90m; task 5382)
echo ""
echo "--- Tests T1–T7 (task 4621): host-relative compile timeout knobs ---"

# T1 (task 5382 DECOUPLING): REIFY_VERIFY_TEST_TIMEOUT=95m drives ONLY the DEBUG
#     (--workspace) nextest pass → `timeout --kill-after=60 95m`, while the RELEASE (--release)
#     pass keeps its OWN default 90m (REIFY_VERIFY_TEST_TIMEOUT_RELEASE explicitly unset, so it
#     falls to its own default regardless of ambient env). This proves the base knob no longer
#     drives the release pass. 95m ≠ the release default 90m so the two tokens are
#     distinguishable.
_T1_ERR="$(mktemp)"
_T1_RAW=""
capture_print_plan _T1_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -u REIFY_VERIFY_TEST_TIMEOUT_RELEASE REIFY_VERIFY_TEST_TIMEOUT=95m \
        bash "$VERIFY" test --profile both --scope all --print-plan 2>"$_T1_ERR" || true
assert "T1: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T1_RAW"
_T1_PLAN="$(plan_strip_comments "$_T1_RAW")"
assert "T1: REIFY_VERIFY_TEST_TIMEOUT=95m: debug nextest pass uses 95m outer timeout" \
    plan_grep_or_dump 'timeout --kill-after=60 95m .*cargo nextest run --binaries-metadata target/reify-verify/debug/' "$_T1_PLAN" "$_T1_ERR"
assert "T1: REIFY_VERIFY_TEST_TIMEOUT=95m: release nextest pass keeps its OWN default 90m (decoupled, task 5382)" \
    plan_grep_or_dump 'timeout --kill-after=60 90m .*cargo nextest run --binaries-metadata target/reify-verify/release/' "$_T1_PLAN" "$_T1_ERR"
rm -f "$_T1_ERR"

# T2: REIFY_VERIFY_TEST_TIMEOUT unset → debug pass uses 60m; release pass uses its OWN
#     default 90m (task 5382 decoupled the release inner budget from the base knob).
#     Guard: D17/D17b already check this via TEST_PLAN_SEGS; this is a direct re-check.
assert "T2: REIFY_VERIFY_TEST_TIMEOUT unset: debug nextest pass uses default 60m" \
    bash -c "printf '%s\n' \"\$TEST_PLAN_SEGS\" | grep -qE 'timeout --kill-after=60 60m .*cargo nextest run --binaries-metadata target/reify-verify/debug/'"
assert "T2: REIFY_VERIFY_TEST_TIMEOUT unset: release nextest pass uses its own default 90m (task 5382)" \
    bash -c "printf '%s\n' \"\$TEST_PLAN_SEGS\" | grep -qE 'timeout --kill-after=60 90m .*cargo nextest run --binaries-metadata target/reify-verify/release/'"

# T3: Malformed REIFY_VERIFY_TEST_TIMEOUT=banana → falls back to 60m (validation guard).
_T3_ERR="$(mktemp)"
_T3_RAW=""
capture_print_plan _T3_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env REIFY_VERIFY_TEST_TIMEOUT=banana \
        bash "$VERIFY" test --profile both --scope all --print-plan 2>"$_T3_ERR" || true
assert "T3: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T3_RAW"
_T3_PLAN="$(plan_strip_comments "$_T3_RAW")"
assert "T3: REIFY_VERIFY_TEST_TIMEOUT=banana (malformed): falls back to 60m default" \
    plan_grep_or_dump 'timeout --kill-after=60 60m .*cargo nextest run --binaries-metadata target/reify-verify/debug/' "$_T3_PLAN" "$_T3_ERR"
rm -f "$_T3_ERR"

# T4: REIFY_VERIFY_CLIPPY_TIMEOUT=70m → the workspace cargo clippy AND the gui-feature
#     cargo clippy both render `timeout --kill-after=60 70m` in verify.sh lint --print-plan.
#     The workspace line is the one that OPENS with its timeout: the gui-feature line
#     opens with the gui-crate guard (`if test -f …`) and also contains `cargo clippy`.
_T4_ERR="$(mktemp)"
_T4_RAW=""
capture_print_plan _T4_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env REIFY_VERIFY_CLIPPY_TIMEOUT=70m \
        bash "$VERIFY" lint --print-plan 2>"$_T4_ERR" || true
assert "T4: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T4_RAW"
_T4_PLAN="$(plan_strip_comments "$_T4_RAW")"
assert "T4: REIFY_VERIFY_CLIPPY_TIMEOUT=70m: clippy pass uses 70m outer timeout" \
    plan_grep_or_dump '^timeout --kill-after=60 70m .*cargo clippy' "$_T4_PLAN" "$_T4_ERR"
assert "T4: REIFY_VERIFY_CLIPPY_TIMEOUT=70m: gui-feature cargo clippy uses 70m outer timeout" \
    plan_grep_or_dump 'timeout --kill-after=60 70m .*cargo clippy -p reify-gui --features gui' "$_T4_PLAN" "$_T4_ERR"
rm -f "$_T4_ERR"

# T5: REIFY_VERIFY_CLIPPY_TIMEOUT unset → clippy uses 45m (workstation default preserved).
_T5_ERR="$(mktemp)"
_T5_RAW=""
capture_print_plan _T5_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -u REIFY_VERIFY_CLIPPY_TIMEOUT \
        bash "$VERIFY" lint --print-plan 2>"$_T5_ERR" || true
assert "T5: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T5_RAW"
_T5_PLAN="$(plan_strip_comments "$_T5_RAW")"
assert "T5: REIFY_VERIFY_CLIPPY_TIMEOUT unset: clippy pass uses default 45m" \
    plan_grep_or_dump '^timeout --kill-after=60 45m .*cargo clippy' "$_T5_PLAN" "$_T5_ERR"
rm -f "$_T5_ERR"

# T6: REIFY_VERIFY_CHECK_TIMEOUT=50m → cargo check --workspace --tests renders
#     `timeout --kill-after=60 50m` in verify.sh typecheck --print-plan.
_T6_ERR="$(mktemp)"
_T6_RAW=""
capture_print_plan _T6_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env REIFY_VERIFY_CHECK_TIMEOUT=50m \
        bash "$VERIFY" typecheck --print-plan 2>"$_T6_ERR" || true
assert "T6: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T6_RAW"
_T6_PLAN="$(plan_strip_comments "$_T6_RAW")"
assert "T6: REIFY_VERIFY_CHECK_TIMEOUT=50m: cargo check --workspace --tests uses 50m outer timeout" \
    plan_grep_or_dump 'timeout --kill-after=60 50m .*cargo check --workspace' "$_T6_PLAN" "$_T6_ERR"
rm -f "$_T6_ERR"

# T7: REIFY_VERIFY_CHECK_TIMEOUT unset → check uses 30m (workstation default preserved).
_T7_ERR="$(mktemp)"
_T7_RAW=""
capture_print_plan _T7_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -u REIFY_VERIFY_CHECK_TIMEOUT \
        bash "$VERIFY" typecheck --print-plan 2>"$_T7_ERR" || true
assert "T7: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T7_RAW"
_T7_PLAN="$(plan_strip_comments "$_T7_RAW")"
assert "T7: REIFY_VERIFY_CHECK_TIMEOUT unset: cargo check --workspace --tests uses default 30m" \
    plan_grep_or_dump 'timeout --kill-after=60 30m .*cargo check --workspace' "$_T7_PLAN" "$_T7_ERR"
rm -f "$_T7_ERR"

# -- Tests T8–T9 (task 5382): release-pass cold-aware inner timeout knob ---------
# The release nextest pass carries its OWN inner budget, decoupled from the
# debug/base one; D17b holds the reason.
echo ""
echo "--- Tests T8–T9 (task 5382): release-pass cold-aware inner timeout knob ---"

# T8: REIFY_VERIFY_TEST_TIMEOUT_RELEASE=100m drives ONLY the RELEASE (--release) nextest
#     pass → `timeout --kill-after=60 100m`, while the DEBUG (--workspace) pass keeps its
#     default 60m (REIFY_VERIFY_TEST_TIMEOUT explicitly unset). Proves the release knob is
#     release-only.
_T8_ERR="$(mktemp)"
_T8_RAW=""
capture_print_plan _T8_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -u REIFY_VERIFY_TEST_TIMEOUT REIFY_VERIFY_TEST_TIMEOUT_RELEASE=100m \
        bash "$VERIFY" test --profile both --scope all --print-plan 2>"$_T8_ERR" || true
assert "T8: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T8_RAW"
_T8_PLAN="$(plan_strip_comments "$_T8_RAW")"
assert "T8: REIFY_VERIFY_TEST_TIMEOUT_RELEASE=100m: release nextest pass uses 100m outer timeout" \
    plan_grep_or_dump 'timeout --kill-after=60 100m .*cargo nextest run --binaries-metadata target/reify-verify/release/' "$_T8_PLAN" "$_T8_ERR"
assert "T8: REIFY_VERIFY_TEST_TIMEOUT_RELEASE=100m: debug nextest pass stays default 60m (release knob is release-only)" \
    plan_grep_or_dump 'timeout --kill-after=60 60m .*cargo nextest run --binaries-metadata target/reify-verify/debug/' "$_T8_PLAN" "$_T8_ERR"
rm -f "$_T8_ERR"

# T9: malformed REIFY_VERIFY_TEST_TIMEOUT_RELEASE=banana → the release pass falls back to its
#     90m default (mirrors T3's malformed-fallback guard through the shared knobs.resolve).
_T9_ERR="$(mktemp)"
_T9_RAW=""
capture_print_plan _T9_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -u REIFY_VERIFY_TEST_TIMEOUT REIFY_VERIFY_TEST_TIMEOUT_RELEASE=banana \
        bash "$VERIFY" test --profile both --scope all --print-plan 2>"$_T9_ERR" || true
assert "T9: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T9_RAW"
_T9_PLAN="$(plan_strip_comments "$_T9_RAW")"
assert "T9: REIFY_VERIFY_TEST_TIMEOUT_RELEASE=banana (malformed): release pass falls back to 90m default" \
    plan_grep_or_dump 'timeout --kill-after=60 90m .*cargo nextest run --binaries-metadata target/reify-verify/release/' "$_T9_PLAN" "$_T9_ERR"
rm -f "$_T9_ERR"

# -- Tests T11–T13 (task 5382, esc-5382-1): merge-path RELEASE pre-build budget -----
# The `cargo build --release -p {reify-audit,reify-cli}` pre-builds
# (scripts/reify_verify/build.py RELEASE_PREBUILDS) render only for a role whose
# infra tier is wholesale (merge, background), and not when verify runs nested in
# an infra suite (knobs.INFRA_SUITE_ACTIVE). An ambient REIFY_INFRA_SUITE_ACTIVE
# would suppress the whole block, so each capture unsets it.
# esc-5382-1: reify-cli was SIGTERM'd mid-`Compiling reify-runtime` by the former fixed 10m
# ceiling on a cold merge lane, with zero failing assertions — same class as esc-5370-2.
echo ""
echo "--- Tests T11–T13 (task 5382): merge-path release pre-build cold-aware timeout ---"

# T11: default → both release pre-builds render the 45m pre-build budget (was a fixed 10m).
_T11_ERR="$(mktemp)"
_T11_RAW=""
capture_merge_plan _T11_RAW "$_T11_ERR" \
        -u REIFY_INFRA_SUITE_ACTIVE -u REIFY_VERIFY_PREBUILD_TIMEOUT || true
assert "T11: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T11_RAW"
_T11_PLAN="$(plan_strip_comments "$_T11_RAW")"
assert "T11: default: reify-cli release pre-build uses the 45m pre-build budget (not the former fixed 10m)" \
    plan_grep_or_dump 'timeout --kill-after=60 45m .*cargo build --release -p reify-cli' "$_T11_PLAN" "$_T11_ERR"
assert "T11: default: reify-audit release pre-build uses the same 45m pre-build budget" \
    plan_grep_or_dump 'timeout --kill-after=60 45m .*cargo build --release -p reify-audit' "$_T11_PLAN" "$_T11_ERR"
rm -f "$_T11_ERR"

# T12: REIFY_VERIFY_PREBUILD_TIMEOUT=40m (knobs.PREBUILD_TIMEOUT) drives the pre-builds ONLY —
#      the two nextest passes keep their own 60m/90m defaults. Proves the pre-build knob is
#      pre-build-scoped.
_T12_ERR="$(mktemp)"
_T12_RAW=""
capture_merge_plan _T12_RAW "$_T12_ERR" \
        -u REIFY_INFRA_SUITE_ACTIVE \
        -u REIFY_VERIFY_TEST_TIMEOUT -u REIFY_VERIFY_TEST_TIMEOUT_RELEASE \
        REIFY_VERIFY_PREBUILD_TIMEOUT=40m || true
assert "T12: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T12_RAW"
_T12_PLAN="$(plan_strip_comments "$_T12_RAW")"
assert "T12: REIFY_VERIFY_PREBUILD_TIMEOUT=40m: reify-cli pre-build uses 40m" \
    plan_grep_or_dump 'timeout --kill-after=60 40m .*cargo build --release -p reify-cli' "$_T12_PLAN" "$_T12_ERR"
assert "T12: REIFY_VERIFY_PREBUILD_TIMEOUT=40m: debug nextest pass stays default 60m (pre-build knob is pre-build-only)" \
    plan_grep_or_dump 'timeout --kill-after=60 60m .*cargo nextest run --binaries-metadata target/reify-verify/debug/' "$_T12_PLAN" "$_T12_ERR"
assert "T12: REIFY_VERIFY_PREBUILD_TIMEOUT=40m: release nextest pass stays default 90m (pre-build knob is pre-build-only)" \
    plan_grep_or_dump 'timeout --kill-after=60 90m .*cargo nextest run --binaries-metadata target/reify-verify/release/' "$_T12_PLAN" "$_T12_ERR"
rm -f "$_T12_ERR"

# T13: malformed REIFY_VERIFY_PREBUILD_TIMEOUT=banana → falls back to the 45m default via the
#      shared knobs.resolve (mirrors T3/T9's malformed-fallback guard).
_T13_ERR="$(mktemp)"
_T13_RAW=""
capture_merge_plan _T13_RAW "$_T13_ERR" \
        -u REIFY_INFRA_SUITE_ACTIVE REIFY_VERIFY_PREBUILD_TIMEOUT=banana || true
assert "T13: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T13_RAW"
_T13_PLAN="$(plan_strip_comments "$_T13_RAW")"
assert "T13: REIFY_VERIFY_PREBUILD_TIMEOUT=banana (malformed): pre-builds fall back to the 45m default" \
    plan_grep_or_dump 'timeout --kill-after=60 45m .*cargo build --release -p reify-cli' "$_T13_PLAN" "$_T13_ERR"
rm -f "$_T13_ERR"

# -- Tests T14–T17 (task 6485; debug pass since task 10837): role-scoped OFFLINE test wall --
# A role may replace a test wall's default (policy.ROLE_TABLE test_wall_default,
# read by policy.test_wall): offline's is 13h, on the debug pass as well as the
# release one. These cases pin that the role default reaches the command line at
# all, and does not leak.
#
# INVARIANT behind it: a heavy-running role's wall must exceed the heavy per-test
# ceiling in .config/nextest.toml by more than the pass takes to reach the test,
# so nextest SIGTERMs the offending test BY NAME before the outer `timeout` can
# fire exit 124 with zero attribution. Tiers, and why offline's wall is 13h:
# docs/prds/offline-deep-test-lane.md DA6.
#
# T14–T16 invoke verify.sh with NO --profile flag on purpose: offline picks both
# profiles itself (its ROLE_TABLE default_profile), and that is part of what is
# under test.
echo ""
echo "--- Tests T14–T17 (task 6485, task 10837): role-scoped offline test walls (13h) ---"

# T14: DF_VERIFY_ROLE=offline with BOTH timeout knobs unset → each nextest pass
#      renders the 13h role default.
_T14_ERR="$(mktemp)"
_T14_RAW=""
capture_print_plan _T14_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -u REIFY_VERIFY_TEST_TIMEOUT -u REIFY_VERIFY_TEST_TIMEOUT_RELEASE \
        -u REIFY_GATE_EXCLUDE_HEAVY DF_VERIFY_ROLE=offline \
        bash "$VERIFY" test --scope all --print-plan 2>"$_T14_ERR" || true
assert "T14: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T14_RAW"
_T14_PLAN="$(plan_strip_comments "$_T14_RAW")"
assert "T14: DF_VERIFY_ROLE=offline (knobs unset): release nextest pass uses the 13h offline wall" \
    plan_grep_or_dump 'timeout --kill-after=60 13h .*cargo nextest run --binaries-metadata target/reify-verify/release/' "$_T14_PLAN" "$_T14_ERR"
# Cheap misconfiguration canary: if the role or profile did not take, the wall
# assertion above would be testing something other than what it claims to.
# Asserted against the RAW capture — plan_strip_comments drops the `#` header line.
assert "T14: plan header confirms role=offline (the assertion above really is exercising the offline role)" \
    plan_grep_or_dump 'role=offline' "$_T14_RAW" "$_T14_ERR"
assert "T14: DF_VERIFY_ROLE=offline (knobs unset): debug nextest pass uses the 13h offline wall too" \
    plan_grep_or_dump 'timeout --kill-after=60 13h .*cargo nextest run --binaries-metadata target/reify-verify/debug/.* -E' "$_T14_PLAN" "$_T14_ERR"
assert "T14: plan header confirms profile=both (offline runs debug and release with no --profile flag)" \
    plan_grep_or_dump 'profile=both' "$_T14_RAW" "$_T14_ERR"
rm -f "$_T14_ERR"

# T15: an EXPLICIT VALID knob still wins verbatim under offline, in each
#      profile (release renders 100m and debug 70m, not 13h). Pins that the role
#      default is a DEFAULT, not an override; a future implementation that
#      force-set 13h unconditionally under offline would fail here.
_T15_ERR="$(mktemp)"
_T15_RAW=""
capture_print_plan _T15_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -u REIFY_GATE_EXCLUDE_HEAVY \
        DF_VERIFY_ROLE=offline REIFY_VERIFY_TEST_TIMEOUT_RELEASE=100m REIFY_VERIFY_TEST_TIMEOUT=70m \
        bash "$VERIFY" test --scope all --print-plan 2>"$_T15_ERR" || true
assert "T15: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T15_RAW"
_T15_PLAN="$(plan_strip_comments "$_T15_RAW")"
assert "T15: DF_VERIFY_ROLE=offline + explicit REIFY_VERIFY_TEST_TIMEOUT_RELEASE=100m: the explicit value wins verbatim (role default is a default, not an override)" \
    plan_grep_or_dump 'timeout --kill-after=60 100m .*cargo nextest run --binaries-metadata target/reify-verify/release/' "$_T15_PLAN" "$_T15_ERR"
assert "T15: DF_VERIFY_ROLE=offline + explicit REIFY_VERIFY_TEST_TIMEOUT=70m: the explicit value wins verbatim on the debug pass" \
    plan_grep_or_dump 'timeout --kill-after=60 70m .*cargo nextest run --binaries-metadata target/reify-verify/debug/.* -E' "$_T15_PLAN" "$_T15_ERR"
rm -f "$_T15_ERR"

# T16: a MALFORMED knob under offline must fall back to 13h, NOT to the pass's
#      base default (90m release, 60m debug; task 10837). This is the assertion
#      that forbids the cheaper-looking "apply the offline default only when the
#      knob is unset" implementation: that form leaves a malformed value sitting
#      on the base default, SILENTLY stripping the offline lane of the whole-run
#      headroom its wall exists to give.
_T16_ERR="$(mktemp)"
_T16_RAW=""
capture_print_plan _T16_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -u REIFY_GATE_EXCLUDE_HEAVY \
        DF_VERIFY_ROLE=offline REIFY_VERIFY_TEST_TIMEOUT_RELEASE=banana REIFY_VERIFY_TEST_TIMEOUT=banana \
        bash "$VERIFY" test --scope all --print-plan 2>"$_T16_ERR" || true
assert "T16: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T16_RAW"
_T16_PLAN="$(plan_strip_comments "$_T16_RAW")"
assert "T16: DF_VERIFY_ROLE=offline + malformed REIFY_VERIFY_TEST_TIMEOUT_RELEASE=banana: falls back to the 13h offline default, NOT the 90m base default" \
    plan_grep_or_dump 'timeout --kill-after=60 13h .*cargo nextest run --binaries-metadata target/reify-verify/release/' "$_T16_PLAN" "$_T16_ERR"
assert "T16: DF_VERIFY_ROLE=offline + malformed REIFY_VERIFY_TEST_TIMEOUT=banana: the debug pass falls back to the 13h offline default, NOT the 60m base default" \
    plan_grep_or_dump 'timeout --kill-after=60 13h .*cargo nextest run --binaries-metadata target/reify-verify/debug/.* -E' "$_T16_PLAN" "$_T16_ERR"
rm -f "$_T16_ERR"

# T17: role scoping must not LEAK. Under DF_VERIFY_ROLE=merge the release pass
#      still renders 90m and the debug pass still renders 60m. T2/D17b already
#      cover the unset-role case; merge is pinned explicitly here because it is
#      the role whose release budget feeds the merge outer-wall check in
#      tests/infra/test_verify_role_policy.py, which reads the merge role's walls
#      from --print-role-policy.
#
# _T17_ENV is shared with T17-AMB and T17-AMB-CTRL, so the three captures differ
# only by the ambient the latter two add and by capture_merge_plan's pin.
_T17_ENV=(-u REIFY_VERIFY_TEST_TIMEOUT -u REIFY_VERIFY_TEST_TIMEOUT_RELEASE -u REIFY_GATE_EXCLUDE_HEAVY)
_T17_ERR="$(mktemp)"
_T17_RAW=""
capture_merge_plan _T17_RAW "$_T17_ERR" "${_T17_ENV[@]}" || true
assert "T17: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T17_RAW"
_T17_PLAN="$(plan_strip_comments "$_T17_RAW")"
assert "T17: DF_VERIFY_ROLE=merge: release nextest pass still renders the 90m default (offline scoping does not leak)" \
    plan_grep_or_dump 'timeout --kill-after=60 90m .*cargo nextest run --binaries-metadata target/reify-verify/release/' "$_T17_PLAN" "$_T17_ERR"
assert "T17: DF_VERIFY_ROLE=merge: debug nextest pass still renders the 60m default (offline scoping does not leak)" \
    plan_grep_or_dump 'timeout --kill-after=60 60m .*cargo nextest run --binaries-metadata target/reify-verify/debug/' "$_T17_PLAN" "$_T17_ERR"
rm -f "$_T17_ERR"

# -- Test T17-AMB (task 7580): merge captures stay ambient-hermetic --------------
# capture_merge_plan's pin is load-bearing: this case runs T17's own capture under
# a hostile ambient REIFY_RELEASE_DELTA_SKIP=1. T17 alone cannot show it: its
# capture carries no ambient knob, and the merge's delta is underivable on a task
# lane's linear HEAD anyway (releasescope.decide_release_delta), so the leak
# reaches only a real merge commit. REIFY_AFFECTED_CRATES_OVERRIDE forces the
# delta-clean decision without deriving a delta, so the guard is deterministic on
# any HEAD shape.
echo ""
echo "--- Test T17-AMB (task 7580): T17's capture stays hermetic against an ambient REIFY_RELEASE_DELTA_SKIP=1 ---"

# Non-vacuity guard: reify-cli must genuinely be absent from the declared
# release-sensitive set, or the override below would force delta-clean for a
# reason unrelated to what this test intends to prove (mirrors
# test_verify_release_delta_skip.sh's guard on its own non-sensitive crate).
_T17AMB_NONSENSITIVE_CRATE="reify-cli"
_t17amb_crate_not_sensitive() { ! release_declared_set | grep -qxF "$1"; }
assert "T17-AMB: chosen non-sensitive crate ($_T17AMB_NONSENSITIVE_CRATE) is genuinely absent from the declared release-sensitive set (guards against a vacuous pass)" \
    _t17amb_crate_not_sensitive "$_T17AMB_NONSENSITIVE_CRATE"

# Fork-free negation predicates for the marker/pass-absence asserts below. Both
# must run in THIS shell via assert's "$@", never through `bash -c`: they are not
# exported, so a `bash -c` child would not see them.
_t17amb_lacks_skip_marker() { ! plan_match "$1" 'RELEASE-PASS: skipped \(delta-clean\)'; }
_t17amb_lacks_release_pass() { ! plan_match "$1" 'timeout --kill-after=60 90m .*cargo nextest run --binaries-metadata target/reify-verify/release/'; }

_T17AMB_ERR="$(mktemp)"
_T17AMB_RAW=""
capture_merge_plan _T17AMB_RAW "$_T17AMB_ERR" "${_T17_ENV[@]}" \
        REIFY_RELEASE_DELTA_SKIP=1 REIFY_AFFECTED_CRATES_OVERRIDE="$_T17AMB_NONSENSITIVE_CRATE" || true
assert "T17-AMB: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T17AMB_RAW"
_T17AMB_PLAN="$(plan_strip_comments "$_T17AMB_RAW")"
assert "T17-AMB: DF_VERIFY_ROLE=merge under an ambient REIFY_RELEASE_DELTA_SKIP=1 (delta forced clean): release nextest pass still renders the 90m default (T17's capture is ambient-hermetic, not merely default-hermetic)" \
    plan_grep_or_dump 'timeout --kill-after=60 90m .*cargo nextest run --binaries-metadata target/reify-verify/release/' "$_T17AMB_PLAN" "$_T17AMB_ERR"
assert "T17-AMB: the frozen 'RELEASE-PASS: skipped (delta-clean)' marker is ABSENT from the plan (the leak this companion guards against)" \
    _t17amb_lacks_skip_marker "$_T17AMB_PLAN"
rm -f "$_T17AMB_ERR"

# T17-AMB-CTRL: positive control — T17-AMB's IDENTICAL arguments through the
# unpinned form. Proves the hostile ambient above is genuinely hostile — not a
# no-op — so T17-AMB's two asserts above cannot be passing vacuously because
# REIFY_AFFECTED_CRATES_OVERRIDE silently stopped forcing delta-clean.
_T17AMBCTRL_ERR="$(mktemp)"
_T17AMBCTRL_RAW=""
capture_merge_plan_unpinned _T17AMBCTRL_RAW "$_T17AMBCTRL_ERR" "${_T17_ENV[@]}" \
        REIFY_RELEASE_DELTA_SKIP=1 REIFY_AFFECTED_CRATES_OVERRIDE="$_T17AMB_NONSENSITIVE_CRATE" || true
assert "T17-AMB-CTRL: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T17AMBCTRL_RAW"
_T17AMBCTRL_PLAN="$(plan_strip_comments "$_T17AMBCTRL_RAW")"
assert "T17-AMB-CTRL: same hostile ambient WITHOUT the -u REIFY_RELEASE_DELTA_SKIP pin: the skip marker IS present (the ambient is genuinely hostile, not a no-op)" \
    plan_grep_or_dump 'RELEASE-PASS: skipped \(delta-clean\)' "$_T17AMBCTRL_PLAN" "$_T17AMBCTRL_ERR"
assert "T17-AMB-CTRL: same hostile ambient WITHOUT the pin: the 90m release nextest pass is ABSENT (the marker replaces it rather than coexisting)" \
    _t17amb_lacks_release_pass "$_T17AMBCTRL_PLAN"
rm -f "$_T17AMBCTRL_ERR"

# -- Test T18-BG (task 7552): the background role's rendered walls and its heavy --
#    membership.
#
# T14-T17 above pin that the OFFLINE role's 13h release default reaches the
# command line and does not leak to merge. This case pins the OTHER heavy-running
# role. It exists because task 7552 re-sized .config/nextest.toml's heavy per-test
# ceiling to fit UNDER this role's walls, and that decision rests on two facts
# about `background` that nothing else renders:
#   - its walls are the BASE defaults (60m debug, 90m release) — offline's
#     role-scoping must not leak here either, the same non-leak property T17 pins
#     for merge. The 60m debug wall is the tighter of the two and is therefore
#     the wall the new ceiling was sized against;
#   - it really does RUN the heavy members. Its ROLE_TABLE `heavy` is NONE where
#     task's and merge's is EXCLUDE_ELIGIBLE (policy.heavy_partition), so setting
#     REIFY_GATE_EXCLUDE_HEAVY=1 — which dark-factory-orchestrator.yaml's
#     verify_env does unconditionally, for every role — excludes nothing here.
#     A ceiling sized for a role that turned out not to run heavy members would
#     be sized against nothing.
# test_verify_role_policy.py's TestHeavyReachability reads both facts from
# --print-role-policy; this is the independent check that the plan matches them.
#
# THE KNOB IS SET, NOT UNSET, and that is load-bearing. The timeout knobs are
# `-u`'d so the wall assertions stay ambient-hermetic, but REIFY_GATE_EXCLUDE_HEAVY
# is pinned to its PRODUCTION value of 1. Under `-u` the exclusion fragment would
# be absent because the knob is unset, and the premise assertion would pass
# whatever background's `heavy` said — vacuous in exactly the direction it exists
# to check. `-u REIFY_RELEASE_DELTA_SKIP` is defensive hermeticity: background is
# not release_delta_skip_eligible today, so the knob cannot reach this plan.
#
# This pins behaviour the ceiling depends on, so it is validated BY MUTATION: set
# background's ROLE_TABLE `heavy` to EXCLUDE_ELIGIBLE in a scratch checkout and
# confirm the premise assertion reds.
#
# No --profile flag, on purpose: both profiles are background's ROLE_TABLE
# default_profile, and that is part of what is under test.
echo ""
echo "--- Test T18-BG (task 7552): background renders the base 60m/90m walls and runs the heavy members ---"

# Matches either spelling of the exclusion: the debug pass's `-E "not (<heavy>)"`
# and the release pass's `-E '(<packages>) & (not (<heavy>))'`.
_t18bg_lacks_heavy_exclusion() { ! plan_match "$1" 'cargo nextest run.*-E .*not \('; }

_T18BG_ERR="$(mktemp)"
_T18BG_RAW=""
capture_print_plan _T18BG_RAW "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -u REIFY_VERIFY_TEST_TIMEOUT -u REIFY_VERIFY_TEST_TIMEOUT_RELEASE \
        -u REIFY_RELEASE_DELTA_SKIP \
        REIFY_GATE_EXCLUDE_HEAVY=1 DF_VERIFY_ROLE=background \
        bash "$VERIFY" test --scope all --print-plan 2>"$_T18BG_ERR" || true
assert "T18-BG: --print-plan capture complete (structural markers present, load-robust)" \
    plan_capture_complete "$_T18BG_RAW"
_T18BG_PLAN="$(plan_strip_comments "$_T18BG_RAW")"

# Misconfiguration canaries first: if the role or the profile did not take, every
# assertion below would be exercising something other than what it names.
# Asserted against the RAW capture — plan_strip_comments drops the `#` header.
assert "T18-BG: plan header confirms role=background (the assertions below really are exercising the background role)" \
    plan_grep_or_dump 'role=background' "$_T18BG_RAW" "$_T18BG_ERR"
assert "T18-BG: plan header confirms profile=both (background's default with no --profile flag, so the tighter DEBUG wall is the one that binds it)" \
    plan_grep_or_dump 'profile=both' "$_T18BG_RAW" "$_T18BG_ERR"

assert "T18-BG: DF_VERIFY_ROLE=background: debug nextest pass renders the base 60m wall — the tighter of its two, and the wall .config/nextest.toml's heavy ceiling is sized under" \
    plan_grep_or_dump 'timeout --kill-after=60 60m .*cargo nextest run --binaries-metadata target/reify-verify/debug/' "$_T18BG_PLAN" "$_T18BG_ERR"
assert "T18-BG: DF_VERIFY_ROLE=background: release nextest pass renders the base 90m wall, NOT offline's 13h (the role-scoping does not leak here either)" \
    plan_grep_or_dump 'timeout --kill-after=60 90m .*cargo nextest run --binaries-metadata target/reify-verify/release/' "$_T18BG_PLAN" "$_T18BG_ERR"

# The premise assertion — the real point of this case.
assert "T18-BG: DF_VERIFY_ROLE=background with REIFY_GATE_EXCLUDE_HEAVY=1 (its production value): NO -E \"not (<heavy>)\" fragment on any nextest line, so the role genuinely runs the heavy members and the ceiling sized under its wall is sized against something real" \
    _t18bg_lacks_heavy_exclusion "$_T18BG_PLAN"
rm -f "$_T18BG_ERR"

test_summary
