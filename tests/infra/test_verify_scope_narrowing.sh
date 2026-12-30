#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_verify_scope_narrowing.sh —
# Affected-crate narrowing of the plan (REIFY_AFFECTED_CRATES_OVERRIDE, --narrow)
# and the role guards that defeat it: DF_VERIFY_ROLE=merge and background force
# --scope all, and the merge gate's narrowing axis carries no -p selector.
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

echo "=== verify.sh affected-crate narrowing and role guards ==="

FIX=""
make_fixture FIX
FIX_B=""
make_branch_fixture FIX_B

# ===========================================================================
# Branch-scope narrowing scenarios: REIFY_AFFECTED_CRATES_OVERRIDE drives
# -p flag wiring for clippy, nextest tail, and cargo check.
# ===========================================================================

# ---------------------------------------------------------------------------
# Scenario B2-narrow: non-OCCT branch + override -> -p flags, no --workspace
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B2-narrow: branch + override -> narrowed -p flags ---"
plan_for_branch_narrowed "$FIX_B" "reify-doc reify-ir" crates/reify-doc/src/lib.rs
assert "B2-narrow: PLAN_OUT non-empty (verify.sh exited OK)" \
    bash -c '[ -n "$1" ]' _ "$PLAN_OUT"
assert "B2-narrow: PLAN_OUT_NARROW_TC non-empty (typecheck plan exited OK)" \
    bash -c '[ -n "$1" ]' _ "$PLAN_OUT_NARROW_TC"
# action=all: clippy must use -p flags, NOT --workspace
assert "B2-narrow/all: clippy has -p reify-doc" \
    bash -c 'printf "%s\n" "$1" | grep -q "cargo clippy.*-p reify-doc"' _ "$PLAN_OUT"
assert "B2-narrow/all: clippy has -p reify-ir" \
    bash -c 'printf "%s\n" "$1" | grep -q "cargo clippy.*-p reify-ir"' _ "$PLAN_OUT"
assert "B2-narrow/all: clippy LACKS --workspace" \
    bash -c '! printf "%s\n" "$1" | grep -qE "cargo clippy --workspace"' _ "$PLAN_OUT"
# action=all: nextest tail must use -p flag, NOT --workspace
assert "B2-narrow/all: nextest tail has -p reify-doc" \
    bash -c 'printf "%s\n" "$1" | grep -qE "build-test-programs\.py .* -- .*-p reify-doc"' _ "$PLAN_OUT"
assert "B2-narrow/all: nextest tail LACKS --workspace" \
    bash -c '! printf "%s\n" "$1" | grep -qE "(cargo (test|nextest run)|build-test-programs\.py .* --) --workspace"' _ "$PLAN_OUT"
# action=typecheck: cargo check must use -p flag, NOT --workspace
assert "B2-narrow/typecheck: cargo check has -p reify-doc" \
    bash -c 'printf "%s\n" "$1" | grep -q "cargo check .*-p reify-doc"' _ "$PLAN_OUT_NARROW_TC"
assert "B2-narrow/typecheck: cargo check LACKS --workspace" \
    bash -c '! printf "%s\n" "$1" | grep -qE "cargo check --workspace"' _ "$PLAN_OUT_NARROW_TC"

# ---------------------------------------------------------------------------
# Scenario Intersect/C3: non-OCCT change but OCCT in override -> gated fires
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario Intersect/C3: non-OCCT change, OCCT in override -> gated pass fires ---"
# changed=crates/reify-doc/src/lib.rs -> RUN_OCCT_GATE=0 from scope decision.
# But override includes reify-eval (OCCT) -> affected ∩ OCCT non-empty -> gate runs.
plan_for_branch_narrowed "$FIX_B" "reify-doc reify-eval" crates/reify-doc/src/lib.rs
assert "Intersect/C3: PLAN_OUT non-empty (verify.sh exited OK)" \
    bash -c '[ -n "$1" ]' _ "$PLAN_OUT"
assert "Intersect/C3: RUN_OCCT_GATE=0 from changed file (reify-doc is non-OCCT)" \
    plan_header_fields_are "$PLAN_OUT" scope RUN_OCCT_GATE 0
assert "Intersect/C3: no cargo-test-occt-gated.sh in plan (task 4451: OCCT folded into nextest pool)" \
    bash -c '! printf "%s\n" "$1" | grep -q "cargo-test-occt-gated\.sh"' _ "$PLAN_OUT"
# Same runner-agnostic convention as the plan_has/plan_lacks asserts above
# (task 5604): the `grep -qE` bodies below also match the
# `cargo (test|nextest run)` alternation, because the tokens they check
# (-p <crate>, --workspace, --release) are emitted identically by verify.sh's
# nextest and cargo-test branches. These sites were already `grep -qE`, so
# only the pattern changed — no BRE/ERE switch was needed.
assert "Intersect/C3: nextest pass has -p reify-eval (OCCT crate in narrowed nextest pass, task 4451)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "build-test-programs\.py .* -- .*-p reify-eval"' _ "$PLAN_OUT"
assert "Intersect/C3: nextest pass LACKS reify-kernel-occt (only affected ∩ OCCT, not full OCCT set)" \
    bash -c '! printf "%s\n" "$1" | grep -qE "(cargo (test|nextest run)|build-test-programs\.py .* --) .*-p reify-kernel-occt"' _ "$PLAN_OUT"
assert "Intersect/C3: nextest tail has -p reify-doc" \
    bash -c 'printf "%s\n" "$1" | grep -qE "build-test-programs\.py .* -- .*-p reify-doc"' _ "$PLAN_OUT"
assert "Intersect/C3: nextest tail LACKS --workspace (narrowed to affected set)" \
    bash -c '! printf "%s\n" "$1" | grep -qE "(cargo (test|nextest run)|build-test-programs\.py .* --) --workspace"' _ "$PLAN_OUT"

# ---------------------------------------------------------------------------
# Scenario C1-guard: scope=all + override -> --workspace preserved, override ignored
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario C1-guard: scope=all + override -> --workspace kept (C1 contract) ---"
FIX_C1=""
make_branch_fixture FIX_C1
git -C "$FIX_C1" checkout -q -b task-branch
mkdir -p "$FIX_C1/crates/reify-doc/src"
printf 'x\n' > "$FIX_C1/crates/reify-doc/src/lib.rs"
git -C "$FIX_C1" add crates
git -C "$FIX_C1" commit -q -m "task changes"
fixture_plan "$FIX_C1" "Scenario C1-guard: PLAN_C1" PLAN_C1 REIFY_AFFECTED_CRATES_OVERRIDE="reify-doc reify-ir" bash scripts/verify.sh all --profile debug --scope all --include-infra --print-plan
git -C "$FIX_C1" checkout -q main
git -C "$FIX_C1" branch -q -D task-branch
assert "C1-guard: PLAN_C1 non-empty (verify.sh exited OK)" \
    bash -c '[ -n "$1" ]' _ "$PLAN_C1"
assert "C1-guard: clippy keeps --workspace (override ignored for scope=all)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "cargo clippy --workspace"' _ "$PLAN_C1"
assert "C1-guard: ungated tail keeps --workspace (override ignored for scope=all)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "build-test-programs\.py .* -- --workspace"' _ "$PLAN_C1"
assert "C1-guard: NO affected -p reify-doc in clippy (override ignored for scope=all)" \
    bash -c '! printf "%s\n" "$1" | grep -qE "cargo clippy.*-p reify-doc"' _ "$PLAN_C1"

# ===========================================================================
# B7 and B9 scenarios:
#   B7: branch, Cargo.lock changed -> affected_crates returns ALL (C4 path-match)
#       -> no narrowing, --workspace kept. Regression guard.
#   B9-default: staged without --narrow -> --workspace preserved (current behavior).
#       Regression guard.
#   B9-narrowed: staged + --narrow + override -> narrowed -p flags.
# ===========================================================================

# ---------------------------------------------------------------------------
# Scenario B7: branch, Cargo.lock -> ALL fallback, --workspace preserved
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B7: branch Cargo.lock -> affected=ALL, --workspace preserved ---"
plan_for_branch "$FIX_B" Cargo.lock
assert "B7/Cargo.lock: PLAN_OUT non-empty (verify.sh exited OK)" \
    bash -c '[ -n "$1" ]' _ "$PLAN_OUT"
assert "B7/Cargo.lock: clippy keeps --workspace (affected=ALL, no narrowing)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "cargo clippy --workspace"' _ "$PLAN_OUT"
assert "B7/Cargo.lock: ungated tail keeps --workspace (affected=ALL, no narrowing)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "build-test-programs\.py .* -- --workspace"' _ "$PLAN_OUT"
assert "B7/Cargo.lock: NO affected -p narrowing (affected=ALL, no narrowing)" \
    refute plan_narrowing_axis_match "$PLAN_OUT" 'cargo clippy.*-p reify-'

# ---------------------------------------------------------------------------
# Scenario B9-default: staged without --narrow -> current --workspace behavior
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B9-default: staged without --narrow -> --workspace preserved ---"
plan_for "$FIX" staged crates/reify-doc/src/lib.rs
assert "B9-default: NARROW_ACTIVE=0 (coupling invariant — clippy & nextest --workspace both derive from this single global)" \
    test "$(plan_narrow_active "$PLAN_OUT")" = "0"
assert "B9-default: nextest workspace pass keeps --workspace (staged, no --narrow flag, task 4451)" \
    plan_has 'build-test-programs\.py .* -- --workspace'
assert "B9-default: nextest workspace pass has NO --exclude (OCCT folded in, task 4451)" \
    plan_lacks 'build-test-programs\.py .* -- --workspace.*--exclude'
assert "B9-default: clippy keeps --workspace (staged, no --narrow flag)" \
    plan_has 'cargo clippy --workspace'

# ---------------------------------------------------------------------------
# Scenario B9-narrowed: staged + --narrow + override -> narrowed -p flags
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario B9-narrowed: staged --narrow + override -> narrowed -p flags ---"
plan_for_staged_narrowed "$FIX" "reify-doc reify-ir" crates/reify-doc/src/lib.rs
assert "B9-narrowed: PLAN_OUT non-empty (verify.sh exited OK)" \
    bash -c '[ -n "$1" ]' _ "$PLAN_OUT"
assert "B9-narrowed: PLAN_OUT_NARROW_TC non-empty (typecheck plan exited OK)" \
    bash -c '[ -n "$1" ]' _ "$PLAN_OUT_NARROW_TC"
assert "B9-narrowed/all: clippy has -p reify-doc" \
    bash -c 'printf "%s\n" "$1" | grep -q "cargo clippy.*-p reify-doc"' _ "$PLAN_OUT"
assert "B9-narrowed/all: clippy LACKS --workspace" \
    bash -c '! printf "%s\n" "$1" | grep -qE "cargo clippy --workspace"' _ "$PLAN_OUT"
assert "B9-narrowed/all: nextest tail has -p reify-doc" \
    bash -c 'printf "%s\n" "$1" | grep -qE "build-test-programs\.py .* -- .*-p reify-doc"' _ "$PLAN_OUT"
assert "B9-narrowed/all: nextest tail LACKS --workspace" \
    bash -c '! printf "%s\n" "$1" | grep -qE "(cargo (test|nextest run)|build-test-programs\.py .* --) --workspace"' _ "$PLAN_OUT"
assert "B9-narrowed/typecheck: cargo check has -p reify-doc" \
    bash -c 'printf "%s\n" "$1" | grep -q "cargo check .*-p reify-doc"' _ "$PLAN_OUT_NARROW_TC"
assert "B9-narrowed/typecheck: cargo check LACKS --workspace" \
    bash -c '! printf "%s\n" "$1" | grep -qE "cargo check --workspace"' _ "$PLAN_OUT_NARROW_TC"

# ===========================================================================
# Merge-gate contract guard (T2 / PRD §4 B5+B6, contract C2)
#
# MG-* labels follow PRD §4 table labels; they are DISTINCT from
# test_verify_scope_branch.sh's local B4/B5/B6 labels (which cover unrelated
# branch-scope cases and already diverge from the PRD §4 table labels).
# ===========================================================================
echo ""
echo "=== Merge-gate contract guard (T2 / contract C2) ==="

# ---------------------------------------------------------------------------
# Scenario MG-B6a: role=merge defeats active narrowing
# ---------------------------------------------------------------------------
# Fixture: resolvable local main, no MERGE_HEAD — the ONLY path to scope=all
# is the new role-guard. REIFY_AFFECTED_CRATES_OVERRIDE is set to prove the
# guard defeats active branch-diff narrowing (the strongest form of the
# invariant: would-be-narrowed plan is forced back to full --workspace).
echo ""
echo "--- Scenario MG-B6a: role=merge + --scope branch + override -> scope=all forced, narrowing defeated ---"
FIX_MG_B6A=""
make_branch_fixture FIX_MG_B6A
git -C "$FIX_MG_B6A" checkout -q -b task-branch
mkdir -p "$FIX_MG_B6A/crates/reify-doc/src"
printf 'x\n' > "$FIX_MG_B6A/crates/reify-doc/src/lib.rs"
git -C "$FIX_MG_B6A" add crates
git -C "$FIX_MG_B6A" commit -q -m "task changes"
fixture_plan "$FIX_MG_B6A" "Scenario MG-B6a: PLAN_MG_B6A" PLAN_MG_B6A DF_VERIFY_ROLE=merge REIFY_AFFECTED_CRATES_OVERRIDE="reify-doc reify-ir" bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
git -C "$FIX_MG_B6A" checkout -q main
git -C "$FIX_MG_B6A" branch -q -D task-branch
assert "MG-B6a: scope=all in plan header (role=merge forces full scope)" \
    plan_header_fields_are "$PLAN_MG_B6A" plan scope all
assert "MG-B6a: RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1 (forced scope=all -> full workspace)" \
    plan_header_fields_are "$PLAN_MG_B6A" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1
assert "MG-B6a: clippy keeps --workspace (override narrowing defeated by role-guard)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "cargo clippy --workspace"' _ "$PLAN_MG_B6A"
assert "MG-B6a: ungated tail keeps --workspace (override narrowing defeated by role-guard)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "build-test-programs\.py .* -- --workspace"' _ "$PLAN_MG_B6A"
# Same #6391 hardening as MG-B5: assert the absence ON THE NARROWING AXIS rather
# than blanket-forbidding a crate name anywhere in the plan. Behaviour-preserving
# here (a --profile debug merge-gate plan has no ` -p ` on the axis at all), but
# it removes the twin landmine — MG-B6a was latently safe only because
# --profile debug emits no release-sensitivity pass.
#
# Non-vacuity lower bound, carried over from MG-B5 (#6391): an ABSENCE assertion
# over a FILTERED line subset is worthless if the filter matches nothing. Without
# it, a plan_is_narrowing_axis_line model gone stale for the --profile debug shape
# (say a new flag on the clippy/check/nextest lines tripping the ` --release` or
# `--features gui` exclusion) would empty the subset and silently retire the guard
# below, with every assertion still green. MG-B6a's --workspace assertions above
# mitigate but do not cover this: they are whole-plan greps and never exercise the
# classifier. >= 2 (clippy + debug nextest) is a lower bound, not an exact count,
# so adding a narrowable command cannot false-RED it.
assert "MG-B6a: narrowing axis non-empty (clippy + debug nextest present — the absence assertion below cannot go vacuous)" \
    test "$(plan_narrowing_axis_count "$PLAN_MG_B6A")" -ge 2
assert "MG-B6a: narrowing axis carries NO -p selector at all (override narrowing defeated by role-guard)" \
    refute plan_narrowing_axis_match "$PLAN_MG_B6A" " -p reify-"

# ---------------------------------------------------------------------------
# Scenario MG-B6b: role=merge force is unconditional
# ---------------------------------------------------------------------------
# Docs-only branch => scope=branch classifies RUN_RUST=0 RUN_GUI=0 -> empty
# plan. With the role-guard, SCOPE is forced to all before decide_scope,
# so the plan becomes the full workspace: RUN_RUST=1 RUN_GUI=1 RUN_OCCT_GATE=1.
echo ""
echo "--- Scenario MG-B6b: role=merge + --scope branch on docs-only branch -> unconditional scope=all ---"
FIX_MG_B6B=""
make_branch_fixture FIX_MG_B6B
git -C "$FIX_MG_B6B" checkout -q -b task-branch
mkdir -p "$FIX_MG_B6B/docs"
printf 'x\n' > "$FIX_MG_B6B/docs/note.md"
git -C "$FIX_MG_B6B" add docs
git -C "$FIX_MG_B6B" commit -q -m "task changes"
fixture_plan "$FIX_MG_B6B" "Scenario MG-B6b: PLAN_MG_B6B" PLAN_MG_B6B DF_VERIFY_ROLE=merge bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
git -C "$FIX_MG_B6B" checkout -q main
git -C "$FIX_MG_B6B" branch -q -D task-branch
assert "MG-B6b: scope=all in plan header (docs-only branch forced to full scope)" \
    plan_header_fields_are "$PLAN_MG_B6B" plan scope all
assert "MG-B6b: RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1 (forced full scope, not empty docs plan)" \
    plan_header_fields_are "$PLAN_MG_B6B" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1

# ---------------------------------------------------------------------------
# Scenario MG-B5: merge gate full; no narrowing ON THE NARROWING AXIS
# ---------------------------------------------------------------------------
# role=merge + --profile both + --scope all: scope=all ignores the override
# (C1 contract: no branch-diff narrowing). The assertions below are AXIS-AWARE
# and SENTINEL-FREE (#6391): they scope WHICH LINES are examined rather than
# which crate name is forbidden.
#
# The NARROWING AXIS is the three verify.sh $AFFECTED_ALL_FLAGS construction
# sites — see plan_is_narrowing_axis_line in tests/infra/plan_capture_lib.sh for
# the definition and the site anchors (single source of truth; not restated
# here). Under scope=all those sites emit `--workspace`, so the whole contract
# is "the narrowing axis carries NO ` -p ` selector at all" — a statement no
# crate name appears in, and that no crate joining any declared list can break.
#
# WHY IT IS NOT A BLANKET GREP. --profile both legitimately emits ` -p <crate>`
# on axes the override does NOT narrow: the release-sensitivity nextest pass, the
# fixed `-p reify-gui --features gui` lines, and the fixed
# `cargo build --release -p reify-audit/-p reify-cli` pre-builds. The pre-#6391
# assertion was a whole-plan `! grep -qE " -p <sentinel>"`, which conflated
# "appeared VIA the narrowing axis" with "appeared AT ALL" and could only be kept
# green by choosing a sentinel crate that was on none of those axes.
#
# WHY THAT SENTINEL RULE WAS NEVER DURABLE. Release-sensitivity is GREP-DERIVED,
# not declared-by-hand: `release_sensitive_set` (scripts/release-scope-lib.sh)
# scans crates/ for `#[cfg_attr(debug_assertions, ignore`, `cfg(not(debug_assertions))`
# and `cfg!(debug_assertions)`. ANY crate can therefore become release-sensitive
# as an ordinary side effect of someone writing a release-only test — which is
# exactly what happened to the old sentinel reify-ir, and is part of why task 5166
# sat in infra-hold 2026-07-20 -> 2026-08-20. A rule of the form "pick a crate on
# neither list" can be invalidated by an unrelated commit; scoping by axis cannot.
#
# The override is now `reify-doc reify-constraints` and reify-constraints is
# DELIBERATELY a crate that IS release-sensitive today
# (its Cargo.toml declares release_sensitive): its ` -p reify-constraints` on the
# release pass is expected, permitted, and no longer confusable with a narrowing
# leak. That retires the old SENTINEL REQUIREMENT outright rather than
# re-parameterising it.
#
# STILL-LIVE TRAP for any FUTURE prefix-based rework: ` -p reify-doc` is a string
# PREFIX of ` -p reify-doc-build`, so a per-crate pattern would need an explicit
# end anchor. The axis-scoped form below sidesteps this by scoping which LINES
# are grepped instead of tightening the pattern — do not reintroduce a per-crate
# grep here without solving the prefix problem first. MG-B5-control below is the
# one place a per-crate pattern IS unavoidable (its job is "THESE override crates
# reached the axis", which cannot be said crate-agnostically); it solves the trap
# with an explicit `( |$)` end anchor — see its header before copying its shape.
#
# Non-vacuity and classifier drift are covered by Scenario MG-B5-control below,
# which reruns the SAME fixture and SAME override with only the role/scope varied.
echo ""
echo "--- Scenario MG-B5: merge gate full (both profiles); off-axis -p permitted, narrowing axis carries none (regression guard) ---"
FIX_MG_B5=""
make_branch_fixture FIX_MG_B5
git -C "$FIX_MG_B5" checkout -q -b task-branch
mkdir -p "$FIX_MG_B5/crates/reify-doc/src"
printf 'x\n' > "$FIX_MG_B5/crates/reify-doc/src/lib.rs"
git -C "$FIX_MG_B5" add crates
git -C "$FIX_MG_B5" commit -q -m "task changes"
# (verify_scope_fixture_lib.sh's REIFY_RELEASE_DELTA_SKIP=0 export keeps
# this capture's release-pass-present assertion below hermetic against the
# ambient knob)
fixture_plan "$FIX_MG_B5" "Scenario MG-B5: PLAN_MG_B5" PLAN_MG_B5 DF_VERIFY_ROLE=merge REIFY_AFFECTED_CRATES_OVERRIDE="reify-doc reify-constraints" bash scripts/verify.sh all --profile both --scope all --include-infra --print-plan
# MG-B5-control (see the scenario below): the SAME fixture and the SAME
# override, captured here because --scope branch needs task-branch still
# checked out, and the branch restore immediately below deletes it. Exactly ONE
# variable differs from the capture above: NO DF_VERIFY_ROLE=merge, so the role-guard
# that MG-B6a/MG-B6b prove forces scope=all is not armed and narrowing
# engages. --profile both is retained so the release-sensitivity pass is
# present in the control too — that is what makes its off-axis drift guard
# meaningful.
fixture_plan "$FIX_MG_B5" "Scenario MG-B5: PLAN_MG_B5_CONTROL" PLAN_MG_B5_CONTROL REIFY_AFFECTED_CRATES_OVERRIDE="reify-doc reify-constraints" bash scripts/verify.sh all --profile both --scope branch --include-infra --print-plan
git -C "$FIX_MG_B5" checkout -q main
git -C "$FIX_MG_B5" branch -q -D task-branch
assert "MG-B5: scope=all in plan header" \
    plan_header_fields_are "$PLAN_MG_B5" plan scope all
assert "MG-B5: clippy keeps --workspace (scope=all ignores override, C1 contract)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "cargo clippy --workspace"' _ "$PLAN_MG_B5"
assert "MG-B5: nextest debug tail keeps --workspace (task 4451: OCCT folded in, no --exclude)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "build-test-programs\.py .* -- --workspace"' _ "$PLAN_MG_B5"
assert "MG-B5: nextest --workspace pass has NO --exclude (task 4451: OCCT in pool)" \
    bash -c '! printf "%s\n" "$1" | grep -qE "(cargo (test|nextest run)|build-test-programs\.py .* --) --workspace.*--exclude"' _ "$PLAN_MG_B5"
# Lower bound, not an exact count: the absence assertion that follows is
# worthless if the axis filter matches nothing. >= 2 (clippy + debug nextest)
# so a future added narrowable command cannot false-RED this.
assert "MG-B5: narrowing axis non-empty (clippy + debug nextest present — absence assertion cannot go vacuous)" \
    test "$(plan_narrowing_axis_count "$PLAN_MG_B5")" -ge 2
assert "MG-B5: narrowing axis carries NO -p selector at all (scope=all -> --workspace; C1 no branch-diff narrowing)" \
    refute plan_narrowing_axis_match "$PLAN_MG_B5" " -p reify-"
assert "MG-B5: plan DOES carry -p selectors off the narrowing axis (release-sensitivity + fixed reify-audit/reify-cli/gui-feature axes) — permitted, and what the pre-6391 blanket grep wrongly forbade" \
    plan_offaxis_match "$PLAN_MG_B5" " -p reify-"
assert "MG-B5: no cargo-test-occt-gated.sh in plan (task 4451: OCCT folded into nextest pool)" \
    bash -c '! printf "%s\n" "$1" | grep -qE "cargo-test-occt-gated\.sh"' _ "$PLAN_MG_B5"
assert "MG-B5: release-sensitivity pass present with -p reify- (permitted axis: release scope)" \
    bash -c 'printf "%s\n" "$1" | grep -qE "build-test-programs\.py .* -- .*-p reify-.*--release"' _ "$PLAN_MG_B5"

# ---------------------------------------------------------------------------
# Scenario MG-B5-control: the non-vacuity + classifier-drift control for MG-B5
# ---------------------------------------------------------------------------
# MG-B5 proves an ABSENCE on the narrowing axis. An absence assertion is worth
# nothing if the axis filter matches no lines, or if the override's crates could
# never have reached the plan in the first place. This scenario is the positive
# control: it runs the SAME fixture with the SAME override and varies exactly one
# thing — the merge role / scope — so narrowing actually engages and the very
# same ` -p ` selectors MG-B5 asserts are absent show up on the very same axis.
#
# (Scenario B2-narrow above used to serve as that control for reify-ir. It no
# longer covers MG-B5's override, and being a separate fixture with a different
# profile it was never a single-variable control for it.)
#
# The last assertion is the load-bearing one: plan_is_narrowing_axis_line
# (tests/infra/plan_capture_lib.sh) encodes a MODEL of verify.sh's three
# $AFFECTED_ALL_FLAGS sites, and a model can go stale. reify-doc is in neither
# declared set (occt-touching-crates.txt, the release_sensitive crates) and on
# no fixed axis, so under an active override it can ONLY reach the plan via
# narrowing. Finding it OFF the axis therefore means verify.sh grew a narrowing
# site the classifier does not recognise — which would silently turn MG-B5's
# absence assertion vacuous. This is the behavioural guard that stops that
# (#6391); it is what MG-B5 and plan_is_narrowing_axis_line's header both point
# at instead of trusting a comment.
echo ""
echo "--- Scenario MG-B5-control: same fixture + same override, narrowing ACTIVE -> the axis DOES carry the override's -p (non-vacuity control) ---"
assert "MG-B5-control: PLAN_MG_B5_CONTROL non-empty (verify.sh exited OK)" \
    bash -c '[ -n "$1" ]' _ "$PLAN_MG_B5_CONTROL"
assert "MG-B5-control: NARROW_ACTIVE=1 (narrowing really engaged — the -p presence below is not accidental)" \
    test "$(plan_narrow_active "$PLAN_MG_B5_CONTROL")" = "1"
assert "MG-B5-control: narrowing axis LACKS --workspace (it was narrowed, not left full)" \
    refute plan_narrowing_axis_match "$PLAN_MG_B5_CONTROL" "--workspace"
# THE PREFIX ANCHOR, and why these three patterns carry `( |$)` while MG-B5's
# do not. MG-B5 scopes by AXIS and greps the crate-agnostic " -p reify-", so no
# crate name is load-bearing there. This control cannot do that — its whole job
# is "THESE override crates reached the axis", so it must name them, which walks
# straight back into the prefix trap MG-B5's header flags: ` -p reify-doc` is a
# string PREFIX of ` -p reify-doc-build`, and crates/reify-doc-build is a real
# crate in this workspace. Unanchored, an off-axis ` -p reify-doc-build` (which
# reify-doc-build would acquire on the release-sensitivity pass the moment anyone
# writes a release-only test in it — release sensitivity is GREP-derived, see
# MG-B5's header) would satisfy the drift guard's pattern and false-RED this
# scenario for a reason having nothing to do with classifier drift. That is the
# 2026-07-20 -> 2026-08-20 infra-hold failure mode #6391 exists to retire, so it
# is closed here rather than left to be rediscovered.
#
# `( |$)` is the anchor because plan_narrowing_axis_match / plan_offaxis_match
# apply `[[ =~ ]]` PER LINE, so `$` binds to end-of-line, not end-of-dump. The
# ` -p reify-constraints` case takes the same anchor for consistency: it has no
# prefix sibling today, but that is a fact about the current crate list, not a
# contract.
assert "MG-B5-control: narrowing axis HAS -p reify-doc (the override DOES reach the axis — MG-B5's absence assertion is not vacuous)" \
    plan_narrowing_axis_match "$PLAN_MG_B5_CONTROL" ' -p reify-doc( |$)'
assert "MG-B5-control: narrowing axis HAS -p reify-constraints (same override; a release-sensitive crate reaches the axis when narrowing is active)" \
    plan_narrowing_axis_match "$PLAN_MG_B5_CONTROL" ' -p reify-constraints( |$)'
assert "MG-B5-control: NO -p reify-doc off the narrowing axis (classifier drift guard — reify-doc is on neither declared list and on no fixed axis, so an off-axis hit means verify.sh grew a narrowing site plan_is_narrowing_axis_line does not recognise)" \
    refute plan_offaxis_match "$PLAN_MG_B5_CONTROL" ' -p reify-doc( |$)'

# ---------------------------------------------------------------------------
# Scenario MG-hook: pre-merge-commit hook drift guard
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario MG-hook: pre-merge-commit invokes verify.sh --scope all, not --scope branch/staged (drift guard) ---"
assert "MG-hook: pre-merge-commit calls verify.sh with --scope all" \
    grep -qE 'verify\.sh.*--scope all' "$REPO_ROOT/hooks/pre-merge-commit"
assert "MG-hook: pre-merge-commit does NOT pass --scope branch or --scope staged" \
    bash -c '! grep -qE "verify\.sh.*--scope (branch|staged)" "$1"' _ "$REPO_ROOT/hooks/pre-merge-commit"

# ---------------------------------------------------------------------------
# Scenario PT-CTRL-MERGE: DF_VERIFY_ROLE=merge -> the selective ptodo leaf is
# ABSENT (INV-5 exactly-one, task 5125/6817). Reuses the inline merge-role
# capture idiom established by MG-B6a/MG-B6b/MG-B5 above (make_branch_fixture
# + commit on a branch + a bare `DF_VERIFY_ROLE=merge ... --print-plan`
# capture) rather than a new helper. role=merge forces --scope all before
# decide_scope even runs (contract C2), so CHANGED_FILES_RAW stays "" and
# select_cheap_ptodo_gate's own `[ "$SCOPE" = "staged" ]` guard already
# no-ops; the selective-infra emission block is ALSO unconditionally
# suppressed under DF_VERIFY_ROLE=merge (verify.sh's add_tool site). Either
# mechanism alone would suffice; this scenario just pins the observable
# result — a selective copy here would double-run the ratchet the full
# run_all.sh pool already runs wholesale at merge.
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario PT-CTRL-MERGE: role=merge + --scope staged requested -> scope=all forced, selective ptodo leaf ABSENT (control, INV-5) ---"
FIX_PT_MERGE=""
make_branch_fixture FIX_PT_MERGE
git -C "$FIX_PT_MERGE" checkout -q -b task-branch
mkdir -p "$FIX_PT_MERGE/tests/prd-gate/fixtures"
printf 'x\n' > "$FIX_PT_MERGE/tests/prd-gate/fixtures/new_prd_fixture.ri"
git -C "$FIX_PT_MERGE" add tests/prd-gate/fixtures/new_prd_fixture.ri
git -C "$FIX_PT_MERGE" commit -q -m "task changes"
fixture_plan "$FIX_PT_MERGE" "Scenario PT-CTRL-MERGE: PLAN_PT_MERGE" PLAN_PT_MERGE DF_VERIFY_ROLE=merge bash scripts/verify.sh all --profile debug --scope staged --include-infra --print-plan
git -C "$FIX_PT_MERGE" checkout -q main
git -C "$FIX_PT_MERGE" branch -q -D task-branch
assert "PT-CTRL-MERGE: scope=all in plan header (role=merge forces full scope even though --scope staged was requested)" \
    plan_header_fields_are "$PLAN_PT_MERGE" plan scope all
assert "PT-CTRL-MERGE: plan lacks the selective ptodo leaf (INV-5 exactly-one — the full run_all.sh pool already runs test_reify_audit_ptodo.sh wholesale at merge; a selective copy would double-run it)" \
    bash -c '! printf "%s\n" "$1" | grep -qE "tests/infra/test_reify_audit_ptodo\.sh"' _ "$PLAN_PT_MERGE"

# ===========================================================================
# Background-gate contract guard (task 5210, mirrors T2/C2 for
# DF_VERIFY_ROLE=background — a main-tip integrity sweep must never narrow)
# ===========================================================================
echo ""
echo "=== Background-gate contract guard (task 5210) ==="

# ---------------------------------------------------------------------------
# Scenario BG-B6b: role=background defeats an attempted --scope branch
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario BG-B6b: role=background + --scope branch on changed-crate branch -> unconditional scope=all ---"
FIX_BG_B6B=""
make_branch_fixture FIX_BG_B6B
git -C "$FIX_BG_B6B" checkout -q -b task-branch
mkdir -p "$FIX_BG_B6B/crates/reify-doc/src"
printf 'x\n' > "$FIX_BG_B6B/crates/reify-doc/src/lib.rs"
git -C "$FIX_BG_B6B" add crates
git -C "$FIX_BG_B6B" commit -q -m "task changes"
fixture_plan "$FIX_BG_B6B" "Scenario BG-B6b: PLAN_BG_B6B" PLAN_BG_B6B DF_VERIFY_ROLE=background bash scripts/verify.sh all --profile both --scope branch --print-plan
git -C "$FIX_BG_B6B" checkout -q main
git -C "$FIX_BG_B6B" branch -q -D task-branch
assert "BG-B6b: scope=all in plan header (background forces full scope despite --scope branch)" \
    plan_header_fields_are "$PLAN_BG_B6B" plan scope all
assert "BG-B6b: RUN_RUST=1, RUN_GUI=1, RUN_OCCT_GATE=1 (forced full scope, not a narrowed branch plan)" \
    plan_header_fields_are "$PLAN_BG_B6B" scope RUN_RUST 1 RUN_GUI 1 RUN_OCCT_GATE 1

test_summary
