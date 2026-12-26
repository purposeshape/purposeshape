#!/usr/bin/env bash
# run-all-bucket: pool
# Tests for tests/infra/sync_ref_helpers.sh: assert_sync_ref_exists's verdicts
# on fixture SYNC comments, and that a source-time failure leaves the caller's
# shell alive.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SYNC_REF_HELPERS_FILE="$SCRIPT_DIR/sync_ref_helpers.sh"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

check() { assert "$1" [ "$2" = true ]; }

echo "=== sync_ref_helpers.sh tests ==="

# ==============================================================================
# assert_sync_ref_exists behavioral test (sourceable helper)
# Sources sync_ref_helpers.sh directly — no sed text extraction.
# S3+S5 hardening: bash -eu catches unset-var/missing-cmd regressions via rc;
# anchored PASS/FAIL greps verify assertion output.
# ==============================================================================

echo ""
echo "--- assert_sync_ref_exists behavioral test (sourceable helper) ---"

_src_beh_rc=0
_src_beh_out=$(bash -eu -c "
    tmp_src=\$(mktemp)
    tmp_tgt=\$(mktemp)
    trap 'rm -f \"\$tmp_src\" \"\$tmp_tgt\"' EXIT
    echo '// SYNC: reify-bogus::missing_fn' > \"\$tmp_src\"
    echo 'pub fn other_thing() {}' > \"\$tmp_tgt\"
    source '${SYNC_REF_HELPERS_FILE}'
    PASS=0; FAIL=0
    assert_sync_ref_exists src-crate reify-nonexistent \"\$tmp_src\" \"\$tmp_tgt\"
" 2>&1) || _src_beh_rc=$?

if [ "$_src_beh_rc" -eq 0 ]; then
    check "behavioral subshell exits cleanly (rc=0)" "true"
else
    check "behavioral subshell exits cleanly (rc=0, got rc=$_src_beh_rc)" "false"
fi

if echo "$_src_beh_out" | grep -q '^  FAIL:'; then
    check "guard fires: assert records anchored FAIL when ref_fn extraction yields nothing" "true"
else
    check "guard fires: assert records anchored FAIL when ref_fn extraction yields nothing (got: $_src_beh_out)" "false"
fi

# happy-path: SYNC comment references a fn that exists in target file → PASS
_src_beh_happy_rc=0
_src_beh_happy_out=$(bash -eu -c "
    tmp_src=\$(mktemp)
    tmp_tgt=\$(mktemp)
    trap 'rm -f \"\$tmp_src\" \"\$tmp_tgt\"' EXIT
    echo '// SYNC: mirror of reify-bogus::some_fn' > \"\$tmp_src\"
    echo 'pub fn some_fn() {}' > \"\$tmp_tgt\"
    source '${SYNC_REF_HELPERS_FILE}'
    PASS=0; FAIL=0
    assert_sync_ref_exists src-crate reify-bogus \"\$tmp_src\" \"\$tmp_tgt\"
" 2>&1) || _src_beh_happy_rc=$?

if [ "$_src_beh_happy_rc" -eq 0 ]; then
    check "happy-path subshell exits cleanly (rc=0)" "true"
else
    check "happy-path subshell exits cleanly (rc=0, got rc=$_src_beh_happy_rc)" "false"
fi

if echo "$_src_beh_happy_out" | grep -q '^  PASS:'; then
    check "happy-path: assert records anchored PASS when referenced fn exists in target" "true"
else
    check "happy-path: assert records anchored PASS when referenced fn exists in target (got: $_src_beh_happy_out)" "false"
fi

# mismatch-path: SYNC comment references a fn that does NOT exist in target → FAIL
_src_beh_mismatch_rc=0
_src_beh_mismatch_out=$(bash -eu -c "
    tmp_src=\$(mktemp)
    tmp_tgt=\$(mktemp)
    trap 'rm -f \"\$tmp_src\" \"\$tmp_tgt\"' EXIT
    echo '// SYNC: mirror of reify-bogus::expected_fn' > \"\$tmp_src\"
    echo 'pub fn different_fn() {}' > \"\$tmp_tgt\"
    source '${SYNC_REF_HELPERS_FILE}'
    PASS=0; FAIL=0
    assert_sync_ref_exists src-crate reify-bogus \"\$tmp_src\" \"\$tmp_tgt\"
" 2>&1) || _src_beh_mismatch_rc=$?

if [ "$_src_beh_mismatch_rc" -eq 0 ]; then
    check "mismatch-path subshell exits cleanly (rc=0)" "true"
else
    check "mismatch-path subshell exits cleanly (rc=0, got rc=$_src_beh_mismatch_rc)" "false"
fi

if echo "$_src_beh_mismatch_out" | grep -q '^  FAIL:'; then
    check "mismatch-path: assert records anchored FAIL when referenced fn absent from target" "true"
else
    check "mismatch-path: assert records anchored FAIL when referenced fn absent from target (got: $_src_beh_mismatch_out)" "false"
fi

if echo "$_src_beh_mismatch_out" | grep '^  FAIL:' | grep -q 'expected_fn'; then
    check "mismatch-path FAIL message names the missing fn (fn-existence path, not guard path)" "true"
else
    check "mismatch-path FAIL message names the missing fn (fn-existence path, not guard path) (got: $_src_beh_mismatch_out)" "false"
fi

# ==============================================================================
# sync_ref_helpers.sh sourceable-failure test (S5)
# Verify: sourcing the helper when test_helpers.sh is absent does NOT kill the
# caller's shell (i.e., uses return 1 rather than exit 1 on failure).
# ==============================================================================

echo ""
echo "--- sync_ref_helpers.sh sourceable-failure test (S5) ---"

_s5_tmp_dir=$(mktemp -d)
cp "$SYNC_REF_HELPERS_FILE" "$_s5_tmp_dir/sync_ref_helpers.sh"
# Deliberately do NOT copy test_helpers.sh — we want the helper to hit the
# "ERROR: test_helpers.sh not found" branch.
_s5_out=$(bash -c "source '$_s5_tmp_dir/sync_ref_helpers.sh' 2>&1; echo CALLER_SURVIVED" 2>&1) || true
rm -rf "$_s5_tmp_dir"

# Use bash-native substring matching (`[[ == *substr* ]]`) rather than
# `echo "$_s5_out" | grep -q`: the pipe-to-grep form forks a subshell and a
# grep that read from a pipe, and under heavy concurrent test load that grep
# can transiently fail (broken pipe / EINTR) and return non-zero EVEN WHEN the
# content matches — which silently flips this check to its else branch and
# produces a spurious FAIL (observed in esc-4574-42: the got: output plainly
# contained the expected string yet the grep "missed" it). Native matching
# does no fork and no pipe, so the assertion is purely a function of $_s5_out.
if [[ "$_s5_out" == *CALLER_SURVIVED* ]]; then
    check "S5: caller shell survives source-time failure (return 1 not exit 1)" "true"
else
    check "S5: caller shell survives source-time failure (return 1 not exit 1) (got: $_s5_out)" "false"
fi

if [[ "$_s5_out" == *"ERROR: test_helpers.sh not found"* ]]; then
    check "S5: error diagnostic still emitted when test_helpers.sh is absent" "true"
else
    check "S5: error diagnostic still emitted when test_helpers.sh is absent (got: $_s5_out)" "false"
fi

test_summary
