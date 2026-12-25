#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 4378.
# Drift catcher for the gui-feature lint pass in scripts/verify.sh (a cargo
# check when task 4378 added it, a clippy pass since task 6964).
#
# Drives verify.sh via --print-plan (hermetic: never builds anything) and
# asserts the `cargo clippy -p reify-gui --features gui --all-targets -- -D warnings`
# gate is:
#   (a) PRESENT for a Rust change (gui/src-tauri/src/main.rs) under lint/all;
#   (b) ABSENT  for a frontend-only change (gui/src/foo.ts — RUN_RUST=0);
#   (c) ABSENT  for a docs-only change (docs/x.md — RUN_RUST=0);
#   (d) ABSENT  for action=test (DO_LINT=0) even with a staged Rust file;
#   (e) PRESENT for action=lint with a staged Rust file;
#   (f) the cargo clippy line carries the nice/ionice role prefix while the
#       ensure-gui-sidecar-placeholder.sh && portion does NOT.
#
# Reuses the make_fixture / plan_has / plan_lacks pattern from
# test_verify_scope.sh (isolated git repo holding a verify sandbox built by
# copy_list_preflight_lib.sh::copy_verify_sandbox, --print-plan oracle).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"
[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || {
    echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"
[ -f "$SCRIPT_DIR/copy_list_preflight_lib.sh" ] || {
    echo "ERROR: copy_list_preflight_lib.sh not found at $SCRIPT_DIR/copy_list_preflight_lib.sh"; exit 1; }
source "$SCRIPT_DIR/copy_list_preflight_lib.sh"

_TMPDIRS=()
cleanup() { for d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$d"; done; }
trap cleanup EXIT

echo "=== verify.sh gui-feature clippy wiring tests ==="

# ---------------------------------------------------------------------------
# Fixture setup
# ---------------------------------------------------------------------------
# make_fixture VARNAME — create an isolated git repo holding a verify sandbox
# built by copy_verify_sandbox (nothing staged or committed).
make_fixture() {
    local _var="$1" dir
    dir="$(mktemp -d)"
    _TMPDIRS+=("$dir")
    copy_verify_sandbox "$dir" || exit 1
    git -C "$dir" init -q
    git -C "$dir" config user.email "test@test.com"
    git -C "$dir" config user.name "Test"
    printf -v "$_var" '%s' "$dir"
}

FIX=""
make_fixture FIX

# plan_for ACTION <file...> — stage the given files, capture the verify.sh plan
# for `<ACTION> --scope staged --profile debug`, then clean up.
# Output is written to PLAN_OUT.
PLAN_OUT=""
plan_for() {
    local action="$1"; shift
    local f
    for f in "$@"; do
        mkdir -p "$FIX/$(dirname "$f")"
        printf 'x\n' > "$FIX/$f"
        git -C "$FIX" add "$f"
    done
    capture_print_plan PLAN_OUT "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -C "$FIX" bash scripts/verify.sh "$action" --profile debug --scope staged --print-plan 2>/dev/null || true
    assert "plan_for $action $*: plan capture is complete" plan_capture_complete "$PLAN_OUT"
    git -C "$FIX" reset -q -- . 2>/dev/null || true
    for f in "$@"; do rm -f "$FIX/$f"; done
}

# Convenience predicates over PLAN_OUT.
plan_has()   { printf '%s\n' "$PLAN_OUT" | grep -qE "$1"; }
plan_lacks() { ! printf '%s\n' "$PLAN_OUT" | grep -qE "$1"; }

# ---------------------------------------------------------------------------
# Scenario (a): Rust change under `all` → gui-feature clippy PRESENT
# ---------------------------------------------------------------------------
echo ""
echo "--- (a) gui/src-tauri/src/main.rs + action=all → clippy PRESENT ---"
plan_for all gui/src-tauri/src/main.rs
assert "(a) RUN_RUST=1 (Rust change sets rust scope)" \
    bash -c 'printf "%s\n" "$1" | grep -q "RUN_RUST=1"' _ "$PLAN_OUT"
assert "(a) gui-feature clippy line present (ensure-placeholder && cargo clippy)" \
    plan_has 'ensure-gui-sidecar-placeholder\.sh &&.*cargo clippy -p reify-gui --features gui --all-targets -- -D warnings'

# ---------------------------------------------------------------------------
# Scenario (b): frontend-only TS change → gui-feature clippy ABSENT (RUN_RUST=0)
# ---------------------------------------------------------------------------
echo ""
echo "--- (b) gui/src/foo.ts (frontend-only) → clippy ABSENT ---"
plan_for all gui/src/foo.ts
assert "(b) RUN_RUST=0 (frontend-only change)" \
    bash -c 'printf "%s\n" "$1" | grep -q "RUN_RUST=0"' _ "$PLAN_OUT"
assert "(b) gui-feature clippy absent (RUN_RUST=0 gating)" \
    plan_lacks 'cargo clippy -p reify-gui --features gui'

# ---------------------------------------------------------------------------
# Scenario (c): docs-only change → gui-feature clippy ABSENT
# ---------------------------------------------------------------------------
echo ""
echo "--- (c) docs/x.md (docs-only) → clippy ABSENT ---"
plan_for all docs/x.md
assert "(c) RUN_RUST=0 (docs-only change)" \
    bash -c 'printf "%s\n" "$1" | grep -q "RUN_RUST=0"' _ "$PLAN_OUT"
assert "(c) gui-feature clippy absent (docs-only)" \
    plan_lacks 'cargo clippy -p reify-gui --features gui'

# ---------------------------------------------------------------------------
# Scenario (d): action=test with a staged Rust file → clippy ABSENT (DO_LINT=0)
# ---------------------------------------------------------------------------
echo ""
echo "--- (d) action=test + staged Rust → clippy ABSENT (lint-side only) ---"
plan_for test gui/src-tauri/src/main.rs
assert "(d) RUN_RUST=1 (Rust change)" \
    bash -c 'printf "%s\n" "$1" | grep -q "RUN_RUST=1"' _ "$PLAN_OUT"
assert "(d) gui-feature clippy absent for action=test (DO_LINT=0)" \
    plan_lacks 'cargo clippy -p reify-gui --features gui'

# ---------------------------------------------------------------------------
# Scenario (e): action=lint with a staged Rust file → clippy PRESENT
# ---------------------------------------------------------------------------
echo ""
echo "--- (e) action=lint + staged Rust → clippy PRESENT ---"
plan_for lint gui/src-tauri/src/main.rs
assert "(e) RUN_RUST=1 (Rust change)" \
    bash -c 'printf "%s\n" "$1" | grep -q "RUN_RUST=1"' _ "$PLAN_OUT"
assert "(e) gui-feature clippy present for action=lint" \
    plan_has 'ensure-gui-sidecar-placeholder\.sh &&.*cargo clippy -p reify-gui --features gui --all-targets -- -D warnings'

# ---------------------------------------------------------------------------
# Scenario (f): prefix-purity — cargo clippy line has nice/ionice; ensure
# script does NOT carry the prefix (DF_VERIFY_ROLE=task, action=all scope=all)
# ---------------------------------------------------------------------------
echo ""
echo "--- (f) prefix-purity: cargo clippy prefixed, ensure line clean ---"
ROLE_PLAN=""
capture_print_plan ROLE_PLAN "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
    env DF_VERIFY_ROLE=task bash "$FIX/scripts/verify.sh" all --scope all --profile debug --print-plan 2>/dev/null || true
assert "(f) plan capture is complete" plan_capture_complete "$ROLE_PLAN"
# f1: the gui-feature cargo clippy line carries the task role prefix
assert "(f) cargo clippy line has 'nice -n 15 ionice -c 2 -n 7 cargo'" \
    bash -c 'printf "%s\n" "$1" | grep -qE "nice -n 15 ionice -c 2 -n 7 cargo clippy -p reify-gui --features gui"' \
    _ "$ROLE_PLAN"
# f2: the ensure-gui-sidecar-placeholder.sh invocation is NOT preceded by the nice/ionice prefix
assert "(f) ensure-gui-sidecar-placeholder.sh portion NOT preceded by nice/ionice" \
    bash -c '! printf "%s\n" "$1" | grep -qE "nice -n.*ensure-gui-sidecar-placeholder"' \
    _ "$ROLE_PLAN"

test_summary
