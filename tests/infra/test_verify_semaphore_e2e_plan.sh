#!/usr/bin/env bash
# run-all-bucket: pool
# pool: only captures `verify.sh --print-plan` and runs gen-nextest-config.sh with injected knobs; mutates no lane state.
# Print-plan oracle of the composed test-run semaphore (PRD task ε, task 4505;
# split out of test_verify_semaphore_e2e.sh by task 9114): through the REAL
# scripts/verify.sh --print-plan, every nextest pass carries the occt cap=24
# --config-file, gen-nextest-config.sh derives the cap from injected host
# knobs, and the gated region holds every test build, listing and run line
# while clippy and the compile-gate sit before its ACQUIRE marker. Static plan
# capture only: no stubs, no timing, no execute-mode run.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"
[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"

echo "=== verify.sh semaphore print-plan oracle (task 4505, PRD task ε) ==="

# capture_plans
# Capture print-plan output for Section D assertions (once each, no stubs needed).
# Sets:
#   PLAN_TEST_FULL — full output of `verify.sh test --scope all --print-plan`
#                    (includes # comment lines for ACQUIRE/RELEASE markers)
#   PLAN_TEST_CMDS — commands-only view (plan_strip_comments of PLAN_TEST_FULL)
#   PLAN_ALL_FULL  — full output of `verify.sh all --scope all --print-plan`
#                    (used for index-based ordering assertions)
# Uses the REAL verify.sh scripts, no env manipulation — print-plan is a pure
# static plan builder, never executes cargo/npm/tree-sitter.
capture_plans() {
    capture_print_plan PLAN_TEST_FULL "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        bash "$REPO_ROOT/scripts/verify.sh" test --scope all --print-plan 2>/dev/null || true
    assert "PLAN_TEST_FULL: plan capture is complete" plan_capture_complete "$PLAN_TEST_FULL"
    PLAN_TEST_CMDS="$(plan_strip_comments "$PLAN_TEST_FULL")"
    capture_print_plan PLAN_ALL_FULL "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        bash "$REPO_ROOT/scripts/verify.sh" all --scope all --print-plan 2>/dev/null || true
    assert "PLAN_ALL_FULL: plan capture is complete" plan_capture_complete "$PLAN_ALL_FULL"
}

# ===========================================================================
# Section D: print-plan oracle — occt cap=24 + gated-region ordering
# ===========================================================================
# Hermetic (no stubs / no timing): asserts the plan STRUCTURE through --print-plan.
#   (a) All `cargo nextest run` lines in test plan carry --config-file with a
#       reify-nextest-occt path (the γ/4503 cap mechanism, NOT inline --config).
#   (b) .config/nextest.toml pins occt max-threads=24; gen-nextest-config.sh is
#       exercised twice via HOST-INJECTED/DETERMINISTIC knobs (env -u
#       REIFY_OCCT_NEXTEST_MAX_THREADS -u REIFY_OCCT_NEXTEST_HARD_CAP -u
#       REIFY_OCCT_GIB_PER_THREAD so all derivation overrides are absent):
#       workstation-class NPROC=32/MEM=128 -> min(24,32,64)=24, and laptop-class
#       NPROC=16/MEM=32 -> min(24,16,16)=16. Does NOT read the real runner's nproc/RAM.
#   (c) Using `all --scope all --print-plan` (full plan), cargo clippy and the
#       gui-feature cargo clippy -p reify-gui --features gui appear BEFORE the
#       ACQUIRE marker, and every
#       cargo nextest run line appears strictly BETWEEN the ACQUIRE and RELEASE
#       markers (re-verifies β gated-region oracle + γ cap as single gate).
# Intentionally re-consolidates β's gated-region oracle and γ's cap=24 here.
echo ""
echo "--- Section D: print-plan oracle (occt cap=24 + gated-region ordering) ---"

capture_plans

assert "test plan: all nextest run lines carry --config-file with reify-nextest-occt path" \
    bash -c 'printf "%s\n" "$1" | grep -q "cargo nextest run" && ! printf "%s\n" "$1" | grep "cargo nextest run" | grep -v -- "--config-file.*reify-nextest-occt"' \
    _ "$PLAN_TEST_CMDS"
assert "test plan: every pass's build and listing line carries the same --config-file kind (task 12926)" \
    bash -c 'printf "%s\n" "$1" | grep -q "cargo nextest list" && printf "%s\n" "$1" | grep -q "scripts/build-test-programs\.py" && ! printf "%s\n" "$1" | grep -E "cargo nextest list|scripts/build-test-programs\.py" | grep -v -- "--config-file.*reify-nextest-occt"' \
    _ "$PLAN_TEST_CMDS"
assert ".config/nextest.toml pins occt max-threads=24" \
    grep -qE 'occt = \{ max-threads = 24 \}' "$REPO_ROOT/.config/nextest.toml"
assert "gen-nextest-config.sh resolves occt cap to 24 (workstation-class injection NPROC=32/MEM=128: min(24,32,64)=24)" \
    bash -c '_p=$(REIFY_OCCT_NPROC=32 REIFY_OCCT_MEMTOTAL_GIB=128 env -u REIFY_OCCT_NEXTEST_MAX_THREADS -u REIFY_OCCT_NEXTEST_HARD_CAP -u REIFY_OCCT_GIB_PER_THREAD bash "$1/scripts/gen-nextest-config.sh"); rc=0; grep -qE "^occt = \{ max-threads = 24 \}" "$_p" || rc=1; rm -f "$_p"; exit $rc' \
    _ "$REPO_ROOT"
assert "gen-nextest-config.sh resolves occt cap to 16 (laptop-class injection NPROC=16/MEM=32: min(24,16,16)=16)" \
    bash -c '_p=$(REIFY_OCCT_NPROC=16 REIFY_OCCT_MEMTOTAL_GIB=32 env -u REIFY_OCCT_NEXTEST_MAX_THREADS -u REIFY_OCCT_NEXTEST_HARD_CAP -u REIFY_OCCT_GIB_PER_THREAD bash "$1/scripts/gen-nextest-config.sh"); rc=0; grep -qE "^occt = \{ max-threads = 16 \}" "$_p" || rc=1; rm -f "$_p"; exit $rc' \
    _ "$REPO_ROOT"
assert "all plan: cargo clippy ordered BEFORE acquire marker (outside gated region)" \
    bash -c '
        ACQ=$(printf "%s\n" "$1" | grep -n "test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        CLIP=$(printf "%s\n" "$1" | grep -n "cargo clippy" | head -1 | cut -d: -f1)
        [ -n "$ACQ" ] && [ -n "$CLIP" ] && [ "$CLIP" -lt "$ACQ" ]
    ' _ "$PLAN_ALL_FULL"
assert "all plan: gui-feature cargo clippy -p reify-gui ordered BEFORE acquire marker (outside gated region)" \
    bash -c '
        ACQ=$(printf "%s\n" "$1" | grep -n "test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        CHK=$(printf "%s\n" "$1" | grep -n "cargo clippy -p reify-gui --features gui" | head -1 | cut -d: -f1)
        [ -n "$ACQ" ] && [ -n "$CHK" ] && [ "$CHK" -lt "$ACQ" ]
    ' _ "$PLAN_ALL_FULL"
# Task 12926 splits each pass into naming, build (scripts/build-test-programs.py),
# listing (`cargo nextest list`) and run: task 4862's slot rule holds every build
# line and every listing line inside the slot too.
assert "all plan: every test build, listing and run line BETWEEN acquire and release markers (task 4862 revert: build inside slot)" \
    bash -c '
        ACQ=$(printf "%s\n" "$1" | grep -n "test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        REL=$(printf "%s\n" "$1" | grep -n "test-run semaphore.*RELEASE" | head -1 | cut -d: -f1)
        PASS="cargo (test|nextest run|nextest list)|scripts/build-test-programs\.py"
        FIRST=$(printf "%s\n" "$1" | grep -nE "$PASS" | head -1 | cut -d: -f1)
        LAST=$(printf "%s\n" "$1" | grep -nE "$PASS" | tail -1 | cut -d: -f1)
        # non-vacuity: the plan holds a build line and a listing line at all
        printf "%s\n" "$1" | grep -c "scripts/build-test-programs\.py" >/dev/null \
            && printf "%s\n" "$1" | grep -c "cargo nextest list" >/dev/null \
            && [ -n "$ACQ" ] && [ -n "$REL" ] && [ -n "$FIRST" ] && [ -n "$LAST" ] \
            && [ "$FIRST" -gt "$ACQ" ] && [ "$LAST" -lt "$REL" ]
    ' _ "$PLAN_ALL_FULL"
# No build line sits before the acquire marker post-4862: neither a build-script
# line, a listing, nor a `--no-run` compile pass.
assert "all plan: NO test build or listing line before acquire marker (task 4862 revert: build inside slot)" \
    bash -c '
        ACQ=$(printf "%s\n" "$1" | grep -n "test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        [ -n "$ACQ" ] || exit 1
        ! printf "%s\n" "$1" | head -n "$ACQ" \
            | grep -qE "cargo (test|nextest run).*--no-run|cargo nextest list|scripts/build-test-programs\.py"
    ' _ "$PLAN_ALL_FULL"

# task 4853: compile-gate ordering on the test path — compile-gate now sits
# BEFORE @@SEMAPHORE_ACQUIRE@@ as a block-entry load gate for the unified build+test block.
# Uses PLAN_TEST_FULL (includes # comment lines) so the ACQUIRE marker is visible.
assert "test plan: compile-gate ordered BEFORE ACQUIRE marker (block-entry load gate, tasks 4853/4862)" \
    bash -c '
        CG=$(printf "%s\n" "$1" | grep -n "verify\.sh compile-gate" | head -1 | cut -d: -f1)
        ACQ=$(printf "%s\n" "$1" | grep -n "test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        [ -n "$CG" ] && [ -n "$ACQ" ] && [ "$CG" -lt "$ACQ" ]
    ' _ "$PLAN_TEST_FULL"

test_summary
