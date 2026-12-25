#!/usr/bin/env bash
# run-all-bucket: pool
# Tests for tests/infra/run_all.sh discovery runner: discovery, exit-code
# aggregation, the Summary/FAILED output and member spawn hygiene, held
# identically across every branch (pool, legacy, subset, host-infra), plus the
# runner's existence and its verify.sh plan wiring.
#
# Task 8696 split the rest of the family into satellites:
#   test_run_all_pool.sh        the H2 concurrent pool, H3 exclusion, Phase-1
#   test_run_all_host_infra.sh  --scope host-infra
#   test_run_all_flaky.sh       serial retry-once and the FLAKY ledger
#   test_run_all_markers.sh     clock-stop and SIGTERM interruption markers
#   test_run_all_subset.sh      the member-subset knob and FAIL-detail re-emission
#   run_all_test_preamble_lib.sh  the preamble every one of them sources
#
# IMPORTANT: All tests that exercise run_all.sh use temp dirs with mock
# scripts to avoid infinite recursion (this file is itself auto-discovered
# by run_all.sh when it runs on the real tests/infra/ directory).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

# The shared preamble (see run_all_test_preamble_lib.sh's header for what it provides).
[ -f "$SCRIPT_DIR/run_all_test_preamble_lib.sh" ] || { echo "ERROR: run_all_test_preamble_lib.sh not found at $SCRIPT_DIR/run_all_test_preamble_lib.sh"; exit 1; }
source "$SCRIPT_DIR/run_all_test_preamble_lib.sh"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"

echo "=== run_all.sh unit tests ==="

# -- Test 1: suite prerequisites exist (run_all.sh, load_tolerance_lib.sh) ------
echo ""
echo "--- Test 1: suite prerequisites exist (run_all.sh, load_tolerance_lib.sh) ---"

assert "run_all.sh file exists" \
    test -f "$RUN_ALL"

assert "run_all.sh is executable" \
    test -x "$RUN_ALL"

assert "load_tolerance_lib.sh file exists" \
    test -f "$LOAD_TOLERANCE_LIB"

# Every Test below drives run_all.sh, and the satellites source
# load_tolerance_lib.sh through run_all_test_preamble_lib.sh's path; Test 1 has
# already named the missing one, so stop here.
if [ ! -f "$RUN_ALL" ] || [ ! -f "$LOAD_TOLERANCE_LIB" ]; then
    test_summary
    exit 1
fi

# -- Test 2: test_helpers.sh excluded from discovery ----------------------------
# Use a temp dir containing only test_helpers.sh to verify it is excluded.
echo ""
echo "--- Test 2: test_helpers.sh excluded from discovery ---"

TMPDIR_T2="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T2")
cp "$SCRIPT_DIR/test_helpers.sh" "$TMPDIR_T2/test_helpers.sh"
t2_output="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T2" 2>&1)" || true
rm -rf "$TMPDIR_T2"

if ! echo "$t2_output" | grep -q "Running: test_helpers\.sh"; then
    assert "test_helpers.sh not listed as a discovered test" true
else
    assert "test_helpers.sh not listed as a discovered test (got: $t2_output)" false
fi

# -- Test 3: test_*.sh files are discovered, test_helpers.sh excluded -----------
# Use a temp dir with mock test_*.sh scripts and test_helpers.sh to verify
# discovery logic. We do NOT invoke run_all.sh on the real SCRIPT_DIR —
# that would cause infinite recursion since this file is auto-discovered.
echo ""
echo "--- Test 3: test_*.sh discovery (mock dir) ---"

TMPDIR_T3="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T3")
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T3/test_portable_sha256.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T3/test_portable_sha256.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T3/test_test_helpers.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T3/test_test_helpers.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T3/test_helpers.sh"
chmod +x "$TMPDIR_T3/test_portable_sha256.sh" \
          "$TMPDIR_T3/test_test_helpers.sh" \
          "$TMPDIR_T3/test_helpers.sh"
t3_output="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T3" 2>&1)" || true
rm -rf "$TMPDIR_T3"

# Use bash-native substring matching (`[[ == *substr* ]]`) rather than
# `echo "$t3_output" | grep -q`: the pipe-to-grep form forks a subshell and
# a grep reading from a pipe, and under heavy concurrent test load that grep
# can transiently fail (broken pipe / EINTR) and return non-zero EVEN WHEN
# the content matches — silently flipping the check to its else branch and
# producing a spurious FAIL (esc-4574-42 / esc-4707-64: the got: output
# plainly contained the expected string yet grep "missed" it). Native
# matching does no fork and no pipe, so the assertion is purely a function
# of $t3_output.
if [[ "$t3_output" == *"test_portable_sha256"* ]]; then
    assert "test_portable_sha256.sh is discovered" true
else
    assert "test_portable_sha256.sh is discovered (got: $t3_output)" false
fi

if [[ "$t3_output" == *"test_test_helpers"* ]]; then
    assert "test_test_helpers.sh is discovered" true
else
    assert "test_test_helpers.sh is discovered (got: $t3_output)" false
fi

# Use "Running: test_helpers.sh" not "Running.*test_helpers.sh" —
# the latter would also match "test_test_helpers.sh" as a suffix.
if [[ "$t3_output" != *"Running: test_helpers.sh"* ]]; then
    assert "test_helpers.sh is NOT in discovered output" true
else
    assert "test_helpers.sh is NOT in discovered output (got: $t3_output)" false
fi

# -- Test 4: exit-code aggregation using temp dir mock scripts ------------------
echo ""
echo "--- Test 4: exit-code aggregation ---"

# 4a: all-pass scenario — should exit 0
TMPDIR_PASS="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_PASS")
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_PASS/test_alpha.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_PASS/test_alpha.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_PASS/test_beta.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_PASS/test_beta.sh"
chmod +x "$TMPDIR_PASS/test_alpha.sh" "$TMPDIR_PASS/test_beta.sh"

t4a_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_PASS" >/dev/null 2>&1 || t4a_rc=$?
rm -rf "$TMPDIR_PASS"

assert "run_all.sh exits 0 when all tests pass" \
    test "$t4a_rc" -eq 0

# 4b: any-fail scenario — should exit 1
TMPDIR_FAIL="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_FAIL")
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_FAIL/test_pass.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_FAIL/test_pass.sh"
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_FAIL/test_fail.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_FAIL/test_fail.sh"
chmod +x "$TMPDIR_FAIL/test_pass.sh" "$TMPDIR_FAIL/test_fail.sh"

t4b_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_FAIL" >/dev/null 2>&1 || t4b_rc=$?
rm -rf "$TMPDIR_FAIL"

assert "run_all.sh exits 1 when any test fails" \
    test "$t4b_rc" -eq 1

# 4c: no test_*.sh files scenario — should exit 0 (empty suite is success)
TMPDIR_EMPTY="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_EMPTY")
t4c_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_EMPTY" >/dev/null 2>&1 || t4c_rc=$?
rm -rf "$TMPDIR_EMPTY"

assert "run_all.sh exits 0 when no test_*.sh files found" \
    test "$t4c_rc" -eq 0

# -- Test 5: verify.sh plan wiring (merge-tier gating, task 5125) --------------
echo ""
echo "--- Test 5: verify.sh plan wiring — run_all.sh gated to the merge tier ---"

# Since task 3766 the orchestrator runs scripts/verify.sh; run_all.sh is wired
# into the test-side infra of the verify.sh plan, not dark-factory-orchestrator.yaml directly.
#
# task 5125: the wholesale run_all.sh pool (103 tests) moved from the
# per-task INCLUDE_INFRA tier to the DF_VERIFY_ROLE=merge tier, fixing M-way
# shared-pool contention across concurrent per-task verifies (both merge
# seams — hooks/pre-merge-commit and the dark-factory merge-verify command —
# already stamp DF_VERIFY_ROLE=merge). (a) asserts run_all.sh is present in
# the merge-role plan; (b) is the drift guard confirming it is now ABSENT
# from the role=task --include-infra plan (moved, not duplicated). Mirrors
# test_verify_failfast_order.sh Test 6(a)/(e).
T5_MERGE_TEST_PLAN_FULL=""
T5_TASK_INFRA_TEST_PLAN_FULL=""
capture_print_plan T5_MERGE_TEST_PLAN_FULL "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
    env DF_VERIFY_ROLE=merge bash "$REPO_ROOT/scripts/verify.sh" test --scope all --print-plan || true
capture_print_plan T5_TASK_INFRA_TEST_PLAN_FULL "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
    bash "$REPO_ROOT/scripts/verify.sh" test --scope all --include-infra --print-plan || true
assert "verify.sh test plan (role=merge): capture is complete" \
    plan_capture_complete "$T5_MERGE_TEST_PLAN_FULL"
assert "verify.sh test plan (role=task, --include-infra): capture is complete" \
    plan_capture_complete "$T5_TASK_INFRA_TEST_PLAN_FULL"
T5_MERGE_TEST_PLAN="$(plan_strip_comments "$T5_MERGE_TEST_PLAN_FULL")"
T5_TASK_INFRA_TEST_PLAN="$(plan_strip_comments "$T5_TASK_INFRA_TEST_PLAN_FULL")"

assert "verify.sh test plan (role=merge): references tests/infra/run_all.sh" \
    bash -c 'printf "%s\n" "$1" | grep -q "tests/infra/run_all\.sh"' _ "$T5_MERGE_TEST_PLAN"

assert "verify.sh test plan (role=task, --include-infra): LACKS tests/infra/run_all.sh (wholesale suite moved to merge tier, task 5125)" \
    bash -c '! printf "%s\n" "$1" | grep -q "tests/infra/run_all\.sh"' _ "$T5_TASK_INFRA_TEST_PLAN"

# -- Test 7: failed-test diagnostic naming in summary --------------------------
echo ""
echo "--- Test 7: failed-test diagnostic naming in summary ---"

# 7a: mixed pass+fail — FAILED line names the failing test, not the passing one
TMPDIR_T7A="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T7A")
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T7A/test_pass.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T7A/test_pass.sh"
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T7A/test_boom.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T7A/test_boom.sh"
chmod +x "$TMPDIR_T7A/test_pass.sh" "$TMPDIR_T7A/test_boom.sh"
t7a_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T7A" 2>&1)" || true
rm -rf "$TMPDIR_T7A"

if grep -qE '^=== FAILED:' <<<"$t7a_out"; then
    assert "=== FAILED: line is emitted on partial failure" true
else
    assert "=== FAILED: line is emitted on partial failure (got: $t7a_out)" false
fi

if grep -qE '^=== FAILED:.*test_boom' <<<"$t7a_out"; then
    assert "=== FAILED: line names the failing test (test_boom.sh)" true
else
    assert "=== FAILED: line names the failing test test_boom.sh (got: $t7a_out)" false
fi

if ! grep -qE '^=== FAILED:.*test_pass' <<<"$t7a_out"; then
    assert "=== FAILED: line does NOT name the passing test (test_pass.sh)" true
else
    assert "=== FAILED: line must NOT name the passing test test_pass.sh (got: $t7a_out)" false
fi

# 7b: all-pass — no === FAILED: line emitted
TMPDIR_T7B="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T7B")
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T7B/test_alpha.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T7B/test_alpha.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T7B/test_beta.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T7B/test_beta.sh"
chmod +x "$TMPDIR_T7B/test_alpha.sh" "$TMPDIR_T7B/test_beta.sh"
t7b_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T7B" 2>&1)" || true
rm -rf "$TMPDIR_T7B"

if ! grep -qE '^=== FAILED:' <<<"$t7b_out"; then
    assert "no === FAILED: line emitted on all-pass" true
else
    assert "no === FAILED: line emitted on all-pass (got: $t7b_out)" false
fi

# 7c: regression guard — Summary line still present after the FAILED addition
TMPDIR_T7C="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T7C")
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T7C/test_fail2.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T7C/test_fail2.sh"
chmod +x "$TMPDIR_T7C/test_fail2.sh"
t7c_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T7C" 2>&1)" || true
rm -rf "$TMPDIR_T7C"

if grep -qE '^=== Summary:' <<<"$t7c_out"; then
    assert "=== Summary: line still present in run_all.sh output" true
else
    assert "=== Summary: line still present in run_all.sh output (got: $t7c_out)" false
fi

# -- Test 8: failure-path classifier marker (^FAILED <space-joined names>) ------
echo ""
echo "--- Test 8: failure-path classifier marker ---"

# 8a: forced single failure — classifier marker ^FAILED must be emitted.
# Matches dark-factory verify.py pattern #7b `^FAILED\s` -> test_failure,
# ranked before pattern #10 `tree-sitter generate` -> tree_sitter_generate_error.
TMPDIR_T8A="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T8A")
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T8A/test_boom.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T8A/test_boom.sh"
chmod +x "$TMPDIR_T8A/test_boom.sh"
t8a_rc=0
t8a_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T8A" 2>&1)" || t8a_rc=$?
rm -rf "$TMPDIR_T8A"

if grep -qE '^FAILED ' <<<"$t8a_out"; then
    assert "^FAILED classifier marker line is emitted on failure" true
else
    assert "^FAILED classifier marker line is emitted on failure (got: $t8a_out)" false
fi

if grep -qE '^FAILED .*test_boom' <<<"$t8a_out"; then
    assert "^FAILED line names the failing suite (test_boom.sh)" true
else
    assert "^FAILED line names the failing suite test_boom.sh (got: $t8a_out)" false
fi

assert "run_all.sh still exits 1 with classifier marker" \
    test "$t8a_rc" -eq 1

if grep -qE '^=== FAILED:' <<<"$t8a_out"; then
    assert "=== FAILED: human-readable line still present alongside classifier marker" true
else
    assert "=== FAILED: human-readable line still present alongside classifier marker (got: $t8a_out)" false
fi

# 8b: all-pass — NO ^FAILED line emitted (classifier marker is failure-path only)
TMPDIR_T8B="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T8B")
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T8B/test_alpha.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T8B/test_alpha.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T8B/test_beta.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T8B/test_beta.sh"
chmod +x "$TMPDIR_T8B/test_alpha.sh" "$TMPDIR_T8B/test_beta.sh"
t8b_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T8B" 2>&1)" || true
rm -rf "$TMPDIR_T8B"

if ! grep -qE '^FAILED ' <<<"$t8b_out"; then
    assert "no ^FAILED line emitted on all-pass (failure-path only)" true
else
    assert "no ^FAILED line emitted on all-pass (failure-path only) (got: $t8b_out)" false
fi

# -- Test 32: one discovery predicate (task #8678) -------------------------------
# Every run path -- pool, legacy, member-subset, count-only and --scope
# host-infra -- must see the SAME discovered members in the SAME (C-collated)
# order, whatever the ambient locale. The fixture carries every shape a
# predicate can disagree on: a test_*.sh directory, a symlinked member, a
# dangling symlink, a failing test_helpers.sh (any path that ever runs it reds
# its Summary), and mixed-case names that a collating locale orders
# differently from C. 32k holds the classification accessors to the same
# collation, so pinning C on only some of the lib's sorts cannot pass.
echo ""
echo "--- Test 32: one discovery predicate -- pool, legacy, subset, count-only and host-infra agree ---"

# A locale proven (by control) to collate test_a.sh before test_B.sh, unlike C.
T32_LC=C
if command -v locale >/dev/null 2>&1; then
    while IFS= read -r _t32_loc; do
        case "$_t32_loc" in
            ''|C|C.*|POSIX) continue ;;
        esac
        if [ "$(printf 'test_B.sh\ntest_a.sh\n' | LC_ALL="$_t32_loc" sort | sed -n 1p)" = "test_a.sh" ]; then
            T32_LC="$_t32_loc"
            break
        fi
    done < <(locale -a 2>/dev/null || true)
fi
if [ "$T32_LC" = "C" ]; then
    echo "  NOTE: no collating non-C locale on this host; the order leg is not locale-discriminating here"
else
    echo "  Test 32 collating locale: $T32_LC"
fi

TMPDIR_T32="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T32")
T32_INFRA="$TMPDIR_T32/infra"
mkdir "$T32_INFRA"
# One classification serves every leg: the pool leg mixes pool, intra-run-serial
# and host-exclusive members, and H9 runs host-exclusive INTERSECT discovered,
# which test_helpers.sh's own host-exclusive pragma must not widen.
mk_test_mock "$T32_INFRA/test_alpha.sh" 0 host-exclusive
mk_test_mock "$T32_INFRA/test_B.sh" 0 intra-run-serial
mk_test_mock "$T32_INFRA/test_a_b.sh" 0 pool
mk_test_mock "$T32_INFRA/test_helpers.sh" 1 host-exclusive
mkdir "$T32_INFRA/test_dir.sh"
mk_test_mock "$TMPDIR_T32/linked_target.sh" 0 pool
ln -s "$TMPDIR_T32/linked_target.sh" "$T32_INFRA/test_linked.sh"
ln -s "$TMPDIR_T32/no_such_target.sh" "$T32_INFRA/test_dangling.sh"

t32_expected=$'test_B.sh\ntest_a_b.sh\ntest_alpha.sh\ntest_linked.sh'
t32_expected_flat="${t32_expected//$'\n'/ }"



# (pool) default path.
t32p_rc=0
t32p_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    LC_ALL="$T32_LC" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T32/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$T32_INFRA" 2>&1)" || t32p_rc=$?

# (legacy) break-glass all-serial path.
t32l_rc=0
t32l_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE \
    LC_ALL="$T32_LC" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T32/legacy.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_POOL_DISABLE=1 \
    bash "$RUN_ALL" "$T32_INFRA" 2>&1)" || t32l_rc=$?

# (subset) every discovered member named.
t32s_rc=0
t32s_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    LC_ALL="$T32_LC" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T32/subset.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_alpha.sh test_B.sh test_a_b.sh test_linked.sh" \
    bash "$RUN_ALL" "$T32_INFRA" 2>&1)" || t32s_rc=$?

# (count-only) the 4 members plus the three non-members, named.
t32c_rc=0
t32c_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    LC_ALL="$T32_LC" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T32/count.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_SUBSET_COUNT_ONLY=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_alpha.sh test_B.sh test_a_b.sh test_linked.sh test_helpers.sh test_dir.sh test_dangling.sh" \
    bash "$RUN_ALL" "$T32_INFRA" 2>&1)" || t32c_rc=$?

# (host-infra) H9, with the non-member test_helpers.sh also stamped host-exclusive.
LOCK_T32="$TMPDIR_T32/lane-x.lock"
t32h_rc=0
t32h_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    LC_ALL="$T32_LC" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T32/host-infra.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_LANE_X_FLOCK_LOCK="$LOCK_T32" \
    bash "$RUN_ALL" --scope host-infra "$T32_INFRA" 2>&1)" || t32h_rc=$?
rm -f "$LOCK_T32" "${LOCK_T32}.slot-1"

t32p_headers="$(echo "$t32p_out" | grep -E '^--- Running: ' | sed -E 's/^--- Running: (.*) ---$/\1/')" || true
t32l_headers="$(echo "$t32l_out" | grep -E '^--- Running: ' | sed -E 's/^--- Running: (.*) ---$/\1/')" || true
t32s_headers="$(echo "$t32s_out" | grep -E '^--- Running: ' | sed -E 's/^--- Running: (.*) ---$/\1/')" || true
t32h_headers="$(echo "$t32h_out" | grep -E '^--- Running: ' | sed -E 's/^--- Running: (.*) ---$/\1/')" || true
t32p_flat="${t32p_headers//$'\n'/ }"
t32l_flat="${t32l_headers//$'\n'/ }"
t32s_flat="${t32s_headers//$'\n'/ }"
t32h_flat="${t32h_headers//$'\n'/ }"
t32p_summary="$(grep -E '^=== Summary: ' <<<"$t32p_out")" || true
t32l_summary="$(grep -E '^=== Summary: ' <<<"$t32l_out")" || true
t32s_summary="$(grep -E '^=== Summary: ' <<<"$t32s_out")" || true
t32h_summary="$(grep -E '^=== Summary: ' <<<"$t32h_out")" || true
t32c_token="$(grep -oE '@@REIFY_RUN_ALL_SUBSET_MATCHED=[0-9]+@@' <<<"$t32c_out")" || true

if [[ "$t32p_out" == *"INFO: run_all.sh pool: N="* ]]; then
    assert "T32a: pool leg took the pool path (INFO: run_all.sh pool: N= present)" true
else
    assert "T32a: pool leg took the pool path (INFO: run_all.sh pool: N= present) (got: $t32p_out)" false
fi

if [[ "$t32l_out" != *"INFO: run_all.sh pool: N="* ]]; then
    assert "T32b: legacy leg did NOT take the pool path (no INFO: run_all.sh pool: N=)" true
else
    assert "T32b: legacy leg did NOT take the pool path (got: $t32l_out)" false
fi

if [ "$t32p_summary" = "=== Summary: 4 discovered, 0 failed ===" ] && [ "$t32p_rc" -eq 0 ]; then
    assert "T32c: pool leg Summary is '4 discovered, 0 failed' and exits 0" true
else
    assert "T32c: pool leg Summary is '4 discovered, 0 failed' and exits 0 (got: '$t32p_summary', rc=$t32p_rc)" false
fi

if [ "$t32l_summary" = "=== Summary: 4 discovered, 0 failed ===" ] && [ "$t32l_rc" -eq 0 ]; then
    assert "T32d: legacy leg Summary is '4 discovered, 0 failed' and exits 0" true
else
    assert "T32d: legacy leg Summary is '4 discovered, 0 failed' and exits 0 (got: '$t32l_summary', rc=$t32l_rc)" false
fi

if [ "$t32p_headers" = "$t32l_headers" ]; then
    assert "T32e: pool and legacy legs run the same members in the same order" true
else
    assert "T32e: pool and legacy legs run the same members in the same order (got pool: $t32p_flat; legacy: $t32l_flat)" false
fi

if [ "$t32p_headers" = "$t32_expected" ]; then
    assert "T32f: pool/legacy order is the C-collated discovered list under LC_ALL=$T32_LC" true
else
    assert "T32f: pool/legacy order is the C-collated discovered list under LC_ALL=$T32_LC (want: $t32_expected_flat; got: $t32p_flat)" false
fi

if [ "$t32s_summary" = "=== Summary: 4 discovered, 0 failed ===" ] && [ "$t32s_headers" = "$t32_expected" ]; then
    assert "T32g: subset leg runs the discovered list in C order, '4 discovered, 0 failed'" true
else
    assert "T32g: subset leg runs the discovered list in C order, '4 discovered, 0 failed' (want: $t32_expected_flat; got: $t32s_flat; summary: '$t32s_summary')" false
fi

if [ "$t32c_token" = "@@REIFY_RUN_ALL_SUBSET_MATCHED=4@@" ] && [ "$t32c_rc" -eq 0 ] \
    && [[ "$t32c_out" != *"--- Running:"* ]]; then
    assert "T32h: count-only matches exactly the 4 discovered members, exits 0, runs nothing" true
else
    assert "T32h: count-only matches exactly the 4 discovered members, exits 0, runs nothing (got: '$t32c_token', rc=$t32c_rc)" false
fi

t32i_hits=""
for _t32_name in test_helpers.sh test_dir.sh test_dangling.sh; do
    if [[ "$t32p_out$t32l_out$t32s_out" == *"--- Running: $_t32_name ---"* ]]; then
        t32i_hits+="$_t32_name "
    fi
done
if [ -z "$t32i_hits" ]; then
    assert "T32i: no path runs test_helpers.sh, a test_*.sh directory, or a dangling symlink" true
else
    assert "T32i: no path runs test_helpers.sh, a test_*.sh directory, or a dangling symlink (got: $t32i_hits)" false
fi

if [ "$t32h_headers" = "test_alpha.sh" ] && [ "$t32h_summary" = "=== Summary: 1 discovered, 0 failed ===" ] \
    && [ "$t32h_rc" -eq 0 ]; then
    assert "T32j: --scope host-infra runs host-exclusive INTERSECT discovered (test_alpha.sh only)" true
else
    assert "T32j: --scope host-infra runs host-exclusive INTERSECT discovered (test_alpha.sh only) (got: $t32h_flat; summary: '$t32h_summary', rc=$t32h_rc)" false
fi

# 32k: the classification accessors list members in the same C order. Two
# pool members and two unstamped ones, each pair a collating locale reorders.
T32K_INFRA="$TMPDIR_T32/k-infra"
mkdir "$T32K_INFRA"
mk_test_mock "$T32K_INFRA/test_B.sh" 0 pool
mk_test_mock "$T32K_INFRA/test_a_b.sh" 0 pool
mk_test_mock "$T32K_INFRA/test_Z_bare.sh" 0
mk_test_mock "$T32K_INFRA/test_a_bare.sh" 0
t32k_want=$'test_B.sh\ntest_a_b.sh\n--\ntest_Z_bare.sh\ntest_a_bare.sh'
t32k_rc=0
t32k_out="$(LC_ALL="$T32_LC" bash -c 'source "$1"; classification_bucket pool "$2" 2>/dev/null; echo "--"; classification_unclassified "$2" | cut -f1' \
    _ "$SCRIPT_DIR/run-all-classification-lib.sh" "$T32K_INFRA" 2>&1)" || t32k_rc=$?
if [ "$t32k_out" = "$t32k_want" ] && [ "$t32k_rc" -eq 0 ]; then
    assert "T32k: classification_bucket and classification_unclassified list members in C order under LC_ALL=$T32_LC" true
else
    assert "T32k: classification_bucket and classification_unclassified list members in C order under LC_ALL=$T32_LC (got: ${t32k_out//$'\n'/ }, rc=$t32k_rc)" false
fi

# -- Test 33: one output contract across all four branches (task #8681, B6) -----
# Pool, legacy and member-subset must frame the same members identically --
# headers, verdicts, Summary, FAILED markers and FAILED-DETAIL -- and that
# framing must equal a literal golden, so all branches drifting together is
# RED too. --scope host-infra runs only the host-exclusive members, so it is
# held to the same golden over that set. Every branch must also neutralize
# member slot/clock tokens and wrapper deadline lines on BOTH member streams.
# The failing member is host-exclusive, so no branch retries it: the pool's
# retry framing is pool-only and stays pinned by test_run_all_flaky.sh T18/T27
# and test_run_all_subset.sh T30f.
#
# SELF-POLLUTION: the captures hold live tokens until every branch sanitizes,
# so live tokens are assembled at runtime (test_run_all_subset.sh's T29
# idiom) and every failure below reports counts and branch names only, never a
# capture.
echo ""
echo "--- Test 33: one output contract across pool, legacy, subset and host-infra ---"

T33_SP='@@REIFY_SLOT_'
T33_CP='@@REIFY_CLOCK_'
T33_QSP='@@REIFY_QUOTED_SLOT_'
T33_QCP='@@REIFY_QUOTED_CLOCK_'

TMPDIR_T33="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T33")
T33_INFRA="$TMPDIR_T33/infra"
mkdir "$T33_INFRA"

cat > "$T33_INFRA/test_a_pool_pass.sh" <<T33EOF
#!/usr/bin/env bash
echo "  PASS: a quotes ${T33_SP}TIMEOUT@@ reason=fixture"
echo "${T33_CP}STOP@@ reason=fixture" >&2
exit 0
T33EOF
cat > "$T33_INFRA/test_b_hx_fail.sh" <<T33EOF
#!/usr/bin/env bash
echo "${T33_SP}TIMEOUT@@ reason=fixture slots=1 waited=0 disposition=fatal lock=/tmp/x"
echo "lib_lane_x_flock.sh: failed to acquire Lane-X lock within 1s (LOCK=/tmp/m)" >&2
echo "  FAIL: b-detail quotes ${T33_SP}TIMEOUT@@ reason=fixture"
exit 1
T33EOF
cat > "$T33_INFRA/test_c_hx_pass.sh" <<T33EOF
#!/usr/bin/env bash
echo "${T33_CP}START@@ reason=fixture"
echo "lib_test_semaphore.sh: failed to acquire test slot within 0s (LOCK=/tmp/l, N=1)" >&2
exit 0
T33EOF
chmod +x "$T33_INFRA"/test_*.sh


# (pool) default path.
t33p_rc=0
classification_stamp_bucket pool "$T33_INFRA/test_a_pool_pass.sh"
classification_stamp_bucket host-exclusive "$T33_INFRA/test_b_hx_fail.sh"
classification_stamp_bucket host-exclusive "$T33_INFRA/test_c_hx_pass.sh"
t33p_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T33/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    bash "$RUN_ALL" "$T33_INFRA" 2>&1)" || t33p_rc=$?

# (legacy) break-glass all-serial path.
t33l_rc=0
t33l_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T33/legacy.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    REIFY_RUN_ALL_POOL_DISABLE=1 \
    bash "$RUN_ALL" "$T33_INFRA" 2>&1)" || t33l_rc=$?

# (subset) every member named.
t33s_rc=0
t33s_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T33/subset.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_a_pool_pass.sh test_b_hx_fail.sh test_c_hx_pass.sh" \
    bash "$RUN_ALL" "$T33_INFRA" 2>&1)" || t33s_rc=$?

# (host-infra) the host-exclusive members, under a private Lane-X lock.
LOCK_T33="$TMPDIR_T33/lane-x.lock"
t33h_rc=0
t33h_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T33/host-infra.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    REIFY_LANE_X_FLOCK_LOCK="$LOCK_T33" \
    bash "$RUN_ALL" --scope host-infra "$T33_INFRA" 2>&1)" || t33h_rc=$?
rm -f "$LOCK_T33" "${LOCK_T33}.slot-1"

# _t33_project: the framing lines of a run_all capture, in order -- headers,
# verdicts, attempt delimiters, Summary and FAILED markers, plus every
# FAILED-DETAIL block whole.
_t33_project() {
    awk '
        /^--- FAILED-DETAIL: / { in_detail = 1 }
        in_detail { print; if (/^--- END FAILED-DETAIL: /) in_detail = 0; next }
        /^--- Running: |^  RESULT: |^--- attempt |^=== Summary: |^=== FAILED: |^FAILED / { print }
    ' <<<"$1"
}

# _t33_count <haystack> <needle>: occurrences of needle, by bash substring.
_t33_count() {
    local _hay="$1" _needle="$2" _n=0
    while [[ "$_hay" == *"$_needle"* ]]; do
        _hay="${_hay#*"$_needle"}"
        _n=$((_n + 1))
    done
    echo "$_n"
}

_t33_nlines() {
    if [ -z "$1" ]; then echo 0; else printf '%s\n' "$1" | wc -l | tr -d ' '; fi
}

t33p_proj="$(_t33_project "$t33p_out")"
t33l_proj="$(_t33_project "$t33l_out")"
t33s_proj="$(_t33_project "$t33s_out")"
t33h_proj="$(_t33_project "$t33h_out")"

t33_tail_b_c="$(printf '%s\n' \
    '--- Running: test_b_hx_fail.sh ---' \
    '  RESULT: FAIL (test_b_hx_fail.sh)' \
    '--- Running: test_c_hx_pass.sh ---' \
    '  RESULT: PASS (test_c_hx_pass.sh)')"
t33_failed_tail="$(printf '%s\n' \
    '=== FAILED: test_b_hx_fail.sh ===' \
    'FAILED test_b_hx_fail.sh' \
    '--- FAILED-DETAIL: test_b_hx_fail.sh ---' \
    "  FAIL: b-detail quotes ${T33_QSP}TIMEOUT@@ reason=fixture" \
    '--- END FAILED-DETAIL: test_b_hx_fail.sh ---')"
t33_golden="$(printf '%s\n' \
    '--- Running: test_a_pool_pass.sh ---' \
    '  RESULT: PASS (test_a_pool_pass.sh)' \
    "$t33_tail_b_c" \
    '=== Summary: 3 discovered, 1 failed ===' \
    "$t33_failed_tail")"
t33_golden_h9="$(printf '%s\n' \
    "$t33_tail_b_c" \
    '=== Summary: 2 discovered, 1 failed ===' \
    "$t33_failed_tail")"

t33p_n="$(_t33_nlines "$t33p_proj")"
t33l_n="$(_t33_nlines "$t33l_proj")"
t33s_n="$(_t33_nlines "$t33s_proj")"
t33h_n="$(_t33_nlines "$t33h_proj")"
t33_golden_n="$(_t33_nlines "$t33_golden")"
t33_golden_h9_n="$(_t33_nlines "$t33_golden_h9")"

if [[ "$t33p_out" == *"INFO: run_all.sh pool: N="* ]] && [[ "$t33l_out" != *"INFO: run_all.sh pool: N="* ]]; then
    assert "T33a: the pool leg took the pool path and the legacy leg did not" true
else
    assert "T33a: the pool leg took the pool path and the legacy leg did not" false
fi

if [ "$t33p_proj" = "$t33l_proj" ] && [ "$t33p_proj" = "$t33s_proj" ]; then
    assert "T33b: pool, legacy and subset frame the members byte-identically" true
else
    assert "T33b: pool, legacy and subset frame the members byte-identically (projection lines: pool $t33p_n, legacy $t33l_n, subset $t33s_n)" false
fi

if [ "$t33p_proj" = "$t33_golden" ]; then
    assert "T33c: the pool framing equals the literal golden" true
else
    assert "T33c: the pool framing equals the literal golden (projection lines: pool $t33p_n, golden $t33_golden_n)" false
fi

if [ "$t33h_proj" = "$t33_golden_h9" ]; then
    assert "T33d: the host-infra framing equals the golden over its host-exclusive members" true
else
    assert "T33d: the host-infra framing equals the golden over its host-exclusive members (projection lines: host-infra $t33h_n, golden $t33_golden_h9_n)" false
fi

if [ "$t33p_rc" -eq 1 ] && [ "$t33l_rc" -eq 1 ] && [ "$t33s_rc" -eq 1 ] && [ "$t33h_rc" -eq 1 ]; then
    assert "T33e: every branch exits 1 for the one failing member" true
else
    assert "T33e: every branch exits 1 for the one failing member (pool $t33p_rc, legacy $t33l_rc, subset $t33s_rc, host-infra $t33h_rc)" false
fi

for _t33_leg in pool legacy subset host-infra; do
    case "$_t33_leg" in
        pool) _t33_out="$t33p_out" ;;
        legacy) _t33_out="$t33l_out" ;;
        subset) _t33_out="$t33s_out" ;;
        host-infra) _t33_out="$t33h_out" ;;
    esac
    _t33_live_slot="$(_t33_count "$_t33_out" "$T33_SP")"
    _t33_live_clock="$(_t33_count "$_t33_out" "$T33_CP")"
    _t33_live_lanex="$(_t33_count "$_t33_out" "lib_lane_x_flock.sh: failed to acquire ")"
    _t33_live_sem="$(_t33_count "$_t33_out" "lib_test_semaphore.sh: failed to acquire ")"
    _t33_quoted_slot="$(_t33_count "$_t33_out" "${T33_QSP}TIMEOUT@@")"
    _t33_quoted_clock="$(_t33_count "$_t33_out" "$T33_QCP")"
    _t33_quoted_lanex="$(_t33_count "$_t33_out" "lib_lane_x_flock.sh[quoted]: failed to acquire")"
    if [ "$_t33_live_slot" -eq 0 ] && [ "$_t33_live_clock" -eq 0 ] \
        && [ "$_t33_live_lanex" -eq 0 ] && [ "$_t33_live_sem" -eq 0 ]; then
        assert "T33f [$_t33_leg]: no live slot or clock token and no live wrapper deadline line survives" true
    else
        assert "T33f [$_t33_leg]: no live slot or clock token and no live wrapper deadline line survives (live slot $_t33_live_slot, clock $_t33_live_clock, lane-x $_t33_live_lanex, semaphore $_t33_live_sem)" false
    fi
    if [ "$_t33_quoted_slot" -gt 0 ] && [ "$_t33_quoted_clock" -gt 0 ] && [ "$_t33_quoted_lanex" -gt 0 ]; then
        assert "T33g [$_t33_leg]: the member output is present in neutralized form (non-vacuity)" true
    else
        assert "T33g [$_t33_leg]: the member output is present in neutralized form (non-vacuity) (quoted slot $_t33_quoted_slot, clock $_t33_quoted_clock, lane-x $_t33_quoted_lanex)" false
    fi
done

# -- Test 34: member spawn hygiene is uniform across branches (task #8681) ------
# Every branch spawns a member with FD 9 closed, no fd onto run_all.sh's own
# output open (task 9412) and REIFY_RUN_ALL_MEMBER_SUBSET unset. Each probe
# member FAILs if it inherited any. run_all.sh is started with FD 9 already open
# (a command-scoped redirect, as a caller holding a lock would leave it) and
# with its output in a known file, so a probe can tell an inherited copy of the
# run's stdout/stderr from its own fd 1/2, which are never that file. Every leg
# but subset carries the subset knob SET: the pool and legacy legs as
# whitespace-only, which keeps the default path, and the host-infra leg as a
# real name, which --scope host-infra overrides.
echo ""
echo "--- Test 34: member spawn hygiene is uniform across branches ---"

TMPDIR_T34="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T34")
T34_INFRA="$TMPDIR_T34/infra"
mkdir "$T34_INFRA"
# Canonical: a probe's readlink of /proc/<pid>/fd/N resolves symlinks, so a
# symlinked TMPDIR would otherwise never match and the check would pass vacuously.
T34_RUN_OUT="$(readlink -f "$TMPDIR_T34")/run.out"
for _t34_name in test_p_pool.sh test_q_hx.sh; do
    cat > "$T34_INFRA/$_t34_name" <<T34EOF
#!/usr/bin/env bash
bad=0
if [ -e /proc/self/fd/9 ]; then
    echo "  FAIL: $_t34_name inherited fd 9"
    bad=1
fi
for _fd in /proc/\$\$/fd/*; do
    [ "\$(readlink "\$_fd" 2>/dev/null)" = "$T34_RUN_OUT" ] || continue
    echo "  FAIL: $_t34_name inherited fd \${_fd##*/} onto run_all.sh's own output"
    bad=1
done
if [ -n "\${REIFY_RUN_ALL_MEMBER_SUBSET+x}" ]; then
    echo "  FAIL: $_t34_name inherited REIFY_RUN_ALL_MEMBER_SUBSET"
    bad=1
fi
exit \$bad
T34EOF
    chmod +x "$T34_INFRA/$_t34_name"
done


# (pool) default path; the subset knob is set but whitespace-only.
t34p_rc=0
classification_stamp_bucket pool "$T34_INFRA/test_p_pool.sh"
classification_stamp_bucket host-exclusive "$T34_INFRA/test_q_hx.sh"
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T34/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET=' ' \
    bash "$RUN_ALL" "$T34_INFRA" 9>"$TMPDIR_T34/fd9.held" >"$T34_RUN_OUT" 2>&1 || t34p_rc=$?
t34p_out="$(cat "$T34_RUN_OUT")"

# (legacy) the same, all-serial.
t34l_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T34/legacy.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_POOL_DISABLE=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET=' ' \
    bash "$RUN_ALL" "$T34_INFRA" 9>"$TMPDIR_T34/fd9.held" >"$T34_RUN_OUT" 2>&1 || t34l_rc=$?
t34l_out="$(cat "$T34_RUN_OUT")"

# (subset) both probes named.
t34s_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T34/subset.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_p_pool.sh test_q_hx.sh" \
    bash "$RUN_ALL" "$T34_INFRA" 9>"$TMPDIR_T34/fd9.held" >"$T34_RUN_OUT" 2>&1 || t34s_rc=$?
t34s_out="$(cat "$T34_RUN_OUT")"

# (host-infra) --scope host-infra takes precedence over the named subset.
LOCK_T34="$TMPDIR_T34/lane-x.lock"
t34h_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T34/host-infra.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_q_hx.sh" \
    REIFY_LANE_X_FLOCK_LOCK="$LOCK_T34" \
    bash "$RUN_ALL" --scope host-infra "$T34_INFRA" 9>"$TMPDIR_T34/fd9.held" >"$T34_RUN_OUT" 2>&1 || t34h_rc=$?
t34h_out="$(cat "$T34_RUN_OUT")"
rm -f "$LOCK_T34" "${LOCK_T34}.slot-1"

for _t34_leg in pool legacy subset host-infra; do
    case "$_t34_leg" in
        pool) _t34_out="$t34p_out"; _t34_rc="$t34p_rc"; _t34_want="=== Summary: 2 discovered, 0 failed ===" ;;
        legacy) _t34_out="$t34l_out"; _t34_rc="$t34l_rc"; _t34_want="=== Summary: 2 discovered, 0 failed ===" ;;
        subset) _t34_out="$t34s_out"; _t34_rc="$t34s_rc"; _t34_want="=== Summary: 2 discovered, 0 failed ===" ;;
        host-infra) _t34_out="$t34h_out"; _t34_rc="$t34h_rc"; _t34_want="=== Summary: 1 discovered, 0 failed ===" ;;
    esac
    _t34_summary="$(grep -E '^=== Summary: ' <<<"$_t34_out")" || true
    _t34_failed="$(sed -n 's/^  RESULT: FAIL (\(.*\))$/\1/p' <<<"$_t34_out" | tr '\n' ' ')" || true
    _t34_probe_fails="$(grep -E '^  FAIL: ' <<<"$_t34_out" | sort -u | tr '\n' ' ')" || true
    if [ "$_t34_rc" -eq 0 ] && [ "$_t34_summary" = "$_t34_want" ]; then
        assert "T34 [$_t34_leg]: no member inherits fd 9, run_all's own output fds or REIFY_RUN_ALL_MEMBER_SUBSET ('$_t34_want', exit 0)" true
    else
        assert "T34 [$_t34_leg]: no member inherits fd 9, run_all's own output fds or REIFY_RUN_ALL_MEMBER_SUBSET ('$_t34_want', exit 0) (got rc=$_t34_rc, failing: $_t34_failed, probes: $_t34_probe_fails)" false
    fi
done

# -- Test 35: a streamed member's block holds its background writers (#8681) ---
# The serial branches stream each member through a pipe, so a member's block
# closes only when every process holding its stdout has closed it. A child the
# member left running in the background, still writing to the inherited
# stdout, therefore lands inside that member's block: after its header, before
# its verdict and before the next member's header. run_all waits for that child
# instead of attributing its output to a later member.
echo ""
echo "--- Test 35: a streamed member's block holds its background writers ---"

TMPDIR_T35="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T35")
T35_INFRA="$TMPDIR_T35/infra"
mkdir "$T35_INFRA"
T35_LATE="T35 late line from a background holder of the member's stdout"
cat > "$T35_INFRA/test_a_holder.sh" <<T35EOF
#!/usr/bin/env bash
( sleep 1; echo "$T35_LATE" ) &
exit 0
T35EOF
cat > "$T35_INFRA/test_b_next.sh" <<'T35EOF'
#!/usr/bin/env bash
exit 0
T35EOF
chmod +x "$T35_INFRA"/test_*.sh


# (legacy) break-glass all-serial path.
t35l_rc=0
classification_stamp_bucket host-exclusive "$T35_INFRA/test_a_holder.sh"
classification_stamp_bucket host-exclusive "$T35_INFRA/test_b_next.sh"
t35l_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T35/legacy.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_POOL_DISABLE=1 \
    bash "$RUN_ALL" "$T35_INFRA" 2>&1)" || t35l_rc=$?

# (subset) both members named.
t35s_rc=0
t35s_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T35/subset.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_a_holder.sh test_b_next.sh" \
    bash "$RUN_ALL" "$T35_INFRA" 2>&1)" || t35s_rc=$?

# (host-infra) both members are host-exclusive, under a private Lane-X lock.
LOCK_T35="$TMPDIR_T35/lane-x.lock"
t35h_rc=0
t35h_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T35/host-infra.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_LANE_X_FLOCK_LOCK="$LOCK_T35" \
    bash "$RUN_ALL" --scope host-infra "$T35_INFRA" 2>&1)" || t35h_rc=$?
rm -f "$LOCK_T35" "${LOCK_T35}.slot-1"

# _t35_line_of <output> <exact-line> -> the first line number holding it, or 0.
_t35_line_of() {
    awk -v want="$2" '$0 == want { print NR; found = 1; exit } END { if (!found) print 0 }' <<<"$1"
}

for _t35_leg in legacy subset host-infra; do
    case "$_t35_leg" in
        legacy) _t35_out="$t35l_out"; _t35_rc="$t35l_rc" ;;
        subset) _t35_out="$t35s_out"; _t35_rc="$t35s_rc" ;;
        host-infra) _t35_out="$t35h_out"; _t35_rc="$t35h_rc" ;;
    esac
    _t35_header="$(_t35_line_of "$_t35_out" "--- Running: test_a_holder.sh ---")"
    _t35_late="$(_t35_line_of "$_t35_out" "$T35_LATE")"
    _t35_verdict="$(_t35_line_of "$_t35_out" "  RESULT: PASS (test_a_holder.sh)")"
    _t35_next="$(_t35_line_of "$_t35_out" "--- Running: test_b_next.sh ---")"
    if [ "$_t35_rc" -eq 0 ] && [ "$_t35_header" -gt 0 ] \
        && [ "$_t35_header" -lt "$_t35_late" ] \
        && [ "$_t35_late" -lt "$_t35_verdict" ] \
        && [ "$_t35_verdict" -lt "$_t35_next" ]; then
        assert "T35 [$_t35_leg]: a background child's late output lands between its member's header and verdict" true
    else
        assert "T35 [$_t35_leg]: a background child's late output lands between its member's header and verdict (rc=$_t35_rc; line of header $_t35_header, late output $_t35_late, verdict $_t35_verdict, next header $_t35_next)" false
    fi
done

# -- Summary --------------------------------------------------------------------
test_summary
