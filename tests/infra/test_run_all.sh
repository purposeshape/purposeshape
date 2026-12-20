#!/usr/bin/env bash
# Tests for tests/infra/run_all.sh discovery runner.
# Verifies: existence, executability, exclusion of test_helpers.sh,
# discovery of test_*.sh files, exit-code aggregation, and
# dark-factory-orchestrator.yaml wiring.
#
# IMPORTANT: All tests that exercise run_all.sh use temp dirs with mock
# scripts to avoid infinite recursion (this file is itself auto-discovered
# by run_all.sh when it runs on the real tests/infra/ directory).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

# The preamble shared with the satellites: RUN_ALL, LOAD_TOLERANCE_LIB,
# VERIFY_EVENTS, the _TMPDIRS/cleanup EXIT trap, the flaky-ledger isolation
# export, mk_test_mock and events_count.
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

# Every Test below drives run_all.sh, and the pool Tests source
# load_tolerance_lib.sh; Test 1 has already named the missing one, so stop here.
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
t2_output="$(bash "$RUN_ALL" "$TMPDIR_T2" 2>&1)" || true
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
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T3/test_test_helpers.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T3/test_helpers.sh"
chmod +x "$TMPDIR_T3/test_portable_sha256.sh" \
          "$TMPDIR_T3/test_test_helpers.sh" \
          "$TMPDIR_T3/test_helpers.sh"
t3_output="$(bash "$RUN_ALL" "$TMPDIR_T3" 2>&1)" || true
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
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_PASS/test_beta.sh"
chmod +x "$TMPDIR_PASS/test_alpha.sh" "$TMPDIR_PASS/test_beta.sh"

t4a_rc=0
bash "$RUN_ALL" "$TMPDIR_PASS" >/dev/null 2>&1 || t4a_rc=$?
rm -rf "$TMPDIR_PASS"

assert "run_all.sh exits 0 when all tests pass" \
    test "$t4a_rc" -eq 0

# 4b: any-fail scenario — should exit 1
TMPDIR_FAIL="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_FAIL")
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_FAIL/test_pass.sh"
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_FAIL/test_fail.sh"
chmod +x "$TMPDIR_FAIL/test_pass.sh" "$TMPDIR_FAIL/test_fail.sh"

t4b_rc=0
bash "$RUN_ALL" "$TMPDIR_FAIL" >/dev/null 2>&1 || t4b_rc=$?
rm -rf "$TMPDIR_FAIL"

assert "run_all.sh exits 1 when any test fails" \
    test "$t4b_rc" -eq 1

# 4c: no test_*.sh files scenario — should exit 0 (empty suite is success)
TMPDIR_EMPTY="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_EMPTY")
t4c_rc=0
bash "$RUN_ALL" "$TMPDIR_EMPTY" >/dev/null 2>&1 || t4c_rc=$?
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
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T7A/test_boom.sh"
chmod +x "$TMPDIR_T7A/test_pass.sh" "$TMPDIR_T7A/test_boom.sh"
t7a_out="$(bash "$RUN_ALL" "$TMPDIR_T7A" 2>&1)" || true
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
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T7B/test_beta.sh"
chmod +x "$TMPDIR_T7B/test_alpha.sh" "$TMPDIR_T7B/test_beta.sh"
t7b_out="$(bash "$RUN_ALL" "$TMPDIR_T7B" 2>&1)" || true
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
chmod +x "$TMPDIR_T7C/test_fail2.sh"
t7c_out="$(bash "$RUN_ALL" "$TMPDIR_T7C" 2>&1)" || true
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
chmod +x "$TMPDIR_T8A/test_boom.sh"
t8a_rc=0
t8a_out="$(bash "$RUN_ALL" "$TMPDIR_T8A" 2>&1)" || t8a_rc=$?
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
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T8B/test_beta.sh"
chmod +x "$TMPDIR_T8B/test_alpha.sh" "$TMPDIR_T8B/test_beta.sh"
t8b_out="$(bash "$RUN_ALL" "$TMPDIR_T8B" 2>&1)" || true
rm -rf "$TMPDIR_T8B"

if ! grep -qE '^FAILED ' <<<"$t8b_out"; then
    assert "no ^FAILED line emitted on all-pass (failure-path only)" true
else
    assert "no ^FAILED line emitted on all-pass (failure-path only) (got: $t8b_out)" false
fi

# -- Test 28: REIFY_RUN_ALL_MEMBER_SUBSET member-subset knob (task #5288; PRD
# docs/prds/verify-retry-failed-only.md task beta, Sec 4.2/8) ------------------
# On a merge-gate retry, dark-factory names the FAILED members via
# REIFY_RUN_ALL_MEMBER_SUBSET="<space-delimited test_*.sh basenames>" so
# run_all.sh runs ONLY those, reusing the Phase-2.5 per-member serial invoke
# shape via a dedicated branch (mirrors --scope host-infra: sets counters,
# falls through to the shared Summary/FAILED/exit tail). Every other
# discovered member is reported skipped -- acknowledged, never dropped from
# discovery, and never counted as a failure. Discovery is
# classification_discovered_set, which reads no manifest, so these fixtures
# need no manifest and no pool lock. Sentinel files (not just RESULT lines)
# prove a skipped member was genuinely never invoked.
echo ""
echo "--- Test 28: REIFY_RUN_ALL_MEMBER_SUBSET member-subset knob ---"

# -- 26a: subset="test_alpha.sh" -- alpha runs, beta reported skipped -------
TMPDIR_T28A="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T28A")
printf '#!/usr/bin/env bash\ntouch "%s/ran_alpha"\nexit 0\n' "$TMPDIR_T28A" > "$TMPDIR_T28A/test_alpha.sh"
printf '#!/usr/bin/env bash\ntouch "%s/ran_beta"\nexit 1\n' "$TMPDIR_T28A" > "$TMPDIR_T28A/test_beta.sh"
chmod +x "$TMPDIR_T28A/test_alpha.sh" "$TMPDIR_T28A/test_beta.sh"

t26a_rc=0
t26a_out="$(REIFY_RUN_ALL_MEMBER_SUBSET="test_alpha.sh" bash "$RUN_ALL" "$TMPDIR_T28A" 2>&1)" || t26a_rc=$?

assert "T28a: alpha (named in subset) was actually invoked (sentinel exists)" \
    test -f "$TMPDIR_T28A/ran_alpha"

assert "T28a: beta (not named) was NOT invoked (sentinel absent)" \
    test ! -f "$TMPDIR_T28A/ran_beta"

if [[ "$t26a_out" == *"--- Running: test_alpha.sh ---"* ]]; then
    assert "T28a: output has a Running header for alpha" true
else
    assert "T28a: output has a Running header for alpha (got: $t26a_out)" false
fi

if [[ "$t26a_out" == *"  RESULT: PASS (test_alpha.sh)"* ]]; then
    assert "T28a: alpha reported PASS" true
else
    assert "T28a: alpha reported PASS (got: $t26a_out)" false
fi

if [[ "$t26a_out" == *"  RESULT: SKIP (test_beta.sh)"* ]]; then
    assert "T28a: beta reported SKIP" true
else
    assert "T28a: beta reported SKIP (got: $t26a_out)" false
fi

if [[ "$t26a_out" != *"--- Running: test_beta.sh ---"* ]]; then
    assert "T28a: output has NO Running header for beta (never invoked)" true
else
    assert "T28a: output has NO Running header for beta (never invoked) (got: $t26a_out)" false
fi

assert "T28a: run_all.sh exits 0 (skipped failing beta does not sink the run)" \
    test "$t26a_rc" -eq 0

if [[ "$t26a_out" == *"=== Summary: 2 discovered, 0 failed, 1 member-subset-skipped ==="* ]]; then
    assert "T28a: Summary reports the member-subset-skipped count" true
else
    assert "T28a: Summary reports the member-subset-skipped count (got: $t26a_out)" false
fi

# -- 26b: unmatched subset member -- loud stderr WARNING, not a failure -----
TMPDIR_T28B="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T28B")
printf '#!/usr/bin/env bash\ntouch "%s/ran_alpha"\nexit 0\n' "$TMPDIR_T28B" > "$TMPDIR_T28B/test_alpha.sh"
printf '#!/usr/bin/env bash\ntouch "%s/ran_beta"\nexit 1\n' "$TMPDIR_T28B" > "$TMPDIR_T28B/test_beta.sh"
chmod +x "$TMPDIR_T28B/test_alpha.sh" "$TMPDIR_T28B/test_beta.sh"

T28B_STDERR="$TMPDIR_T28B/stderr.txt"
t26b_rc=0
REIFY_RUN_ALL_MEMBER_SUBSET="test_alpha.sh test_ghost.sh" \
    bash "$RUN_ALL" "$TMPDIR_T28B" >/dev/null 2>"$T28B_STDERR" || t26b_rc=$?

if grep -q 'WARNING' "$T28B_STDERR" && grep -q 'test_ghost.sh' "$T28B_STDERR"; then
    assert "T28b: unmatched subset member 'test_ghost.sh' emits a stderr WARNING" true
else
    assert "T28b: unmatched subset member 'test_ghost.sh' emits a stderr WARNING (got stderr: $(sed 's/^/  | /' "$T28B_STDERR"))" false
fi

assert "T28b: unmatched subset member does not sink the run (exits 0)" \
    test "$t26b_rc" -eq 0

# -- 26c: knob UNSET -- additive-default guard: branch is inert -------------
TMPDIR_T28C="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T28C")
printf '#!/usr/bin/env bash\ntouch "%s/ran_alpha"\nexit 0\n' "$TMPDIR_T28C" > "$TMPDIR_T28C/test_alpha.sh"
printf '#!/usr/bin/env bash\ntouch "%s/ran_beta"\nexit 1\n' "$TMPDIR_T28C" > "$TMPDIR_T28C/test_beta.sh"
chmod +x "$TMPDIR_T28C/test_alpha.sh" "$TMPDIR_T28C/test_beta.sh"

t26c_rc=0
t26c_out="$(env -u REIFY_RUN_ALL_MEMBER_SUBSET \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T28C/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T28C" 2>&1)" || t26c_rc=$?

assert "T28c: knob unset -- alpha invoked (sentinel exists)" \
    test -f "$TMPDIR_T28C/ran_alpha"

assert "T28c: knob unset -- beta invoked too (sentinel exists, branch inert)" \
    test -f "$TMPDIR_T28C/ran_beta"

if [[ "$t26c_out" != *"RESULT: SKIP"* ]]; then
    assert "T28c: knob unset -- no SKIP line anywhere" true
else
    assert "T28c: knob unset -- no SKIP line anywhere (got: $t26c_out)" false
fi

assert "T28c: knob unset -- exit reflects beta's failure (nonzero)" \
    test "$t26c_rc" -ne 0

# -- Test 29: subset branch clock-marker sanitization (task #5288 pair 2; task
# 4998 / esc-4791-52 class) -----------------------------------------------------
# The REIFY_RUN_ALL_MEMBER_SUBSET branch runs ON dark-factory's clock-stop-
# parsed verify stream (it IS a merge-gate retry). A named member's output
# must therefore be neutralized through the same sanitizer chain as the
# concurrent-pool Phase-3 replay -- otherwise a quoted clock-marker token in
# a retried member's own assertion text (e.g. a clock-stop test) could
# false-trigger a STOP/START transition in dark-factory's parser. The marker
# prefix is
# assembled at runtime (mirrors test_run_all_clock_marker_sanitize.sh's
# CP/QP idiom) so THIS file's own stdout never becomes a leak source when
# the real outer run_all.sh re-emits test_run_all.sh's own captured output.
echo ""
echo "--- Test 29: subset branch clock-marker sanitization ---"

T29_CP='@@REIFY_CLOCK_'
T29_QP='@@REIFY_QUOTED_CLOCK_'

TMPDIR_T29="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T29")
cat > "$TMPDIR_T29/test_marker.sh" <<MARKEREOF
#!/usr/bin/env bash
echo "  PASS: fixture: stderr contains ${T29_CP}STOP@@ reason=fixture (hold entered)"
exit 0
MARKEREOF
chmod +x "$TMPDIR_T29/test_marker.sh"

t27_rc=0
t27_out="$(REIFY_RUN_ALL_MEMBER_SUBSET="test_marker.sh" bash "$RUN_ALL" "$TMPDIR_T29" 2>&1)" || t27_rc=$?

if [[ "$t27_out" == *"${T29_QP}STOP@@"* ]]; then
    assert "T29a: subset branch output contains the sanitized QUOTED_CLOCK form" true
else
    assert "T29a: subset branch output contains the sanitized QUOTED_CLOCK form (got: $t27_out)" false
fi

if [[ "$t27_out" != *"${T29_CP}STOP@@"* ]]; then
    assert "T29b: subset branch output contains NO live CLOCK_STOP token" true
else
    assert "T29b: subset branch output contains NO live CLOCK_STOP token (got: $t27_out)" false
fi

if [[ "$t27_out" == *"  RESULT: PASS (test_marker.sh)"* ]]; then
    assert "T29c: the member still ran and passed" true
else
    assert "T29c: the member still ran and passed (got: $t27_out)" false
fi

assert "T29c: run_all.sh exits 0" \
    test "$t27_rc" -eq 0

# -- Test 30: failed sub-test structured FAIL-detail re-emission in the --------
# Summary block (task #5329, esc-5056-11 / esc-5053-13) -------------------------
# verify.sh/dark-factory carry the Summary block's tail as the merge-gate block
# reason; today it names only the failing test files, dropping their own
# structured/assertion FAIL lines, so DF's disposition classifier has no cause
# to key off and falls back to commit-overlap heuristics, mislabeling the
# branch's own failure as integration_skew. Proves each failed member's
# bounded structured/assertion FAIL lines are re-emitted inside a
# `--- FAILED-DETAIL: <name> ---` block in the Summary FAILED region, from
# BOTH pool Phase-3 FAIL sites (non-retried `.out` and retried `.retry.out`),
# strictly additively (existing FAILED/classifier lines untouched), bounded
# with a loud truncation indicator, and gracefully absent for a signal-less
# failing test. The verbatim-content assertions below are scoped to the
# Summary TAIL (from `=== Summary:` onward) rather than the whole captured
# output, because Phase 3 already re-emits each member's full captured output
# verbatim in the earlier mid-stream `--- Running: ... ---` section -- an
# unscoped substring check would pass vacuously on that pre-existing replay
# without ever exercising this task's new Summary-tail emission.
echo ""
echo "--- Test 30: failed sub-test structured FAIL-detail re-emission ---"

# -- 30a: non-retried `.out` site -- unclassified fail-safe-serial member,
# canonical HARNESS_KLOC_CAP structured verdict + assert FAIL: lines ------
TMPDIR_T30A="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T30A")
cat > "$TMPDIR_T30A/test_kloc.sh" <<'MOCKEOF'
#!/usr/bin/env bash
echo "HARNESS_KLOC_CAP FAIL crate=synth file=crates/foo/tests/stray.rs reason=unsanctioned-standalone"
echo "  FAIL: harness kLOC assertion 1"
echo "  FAIL: harness kLOC assertion 2"
exit 1
MOCKEOF
chmod +x "$TMPDIR_T30A/test_kloc.sh"

t30a_rc=0
t30a_out="$(bash "$RUN_ALL" "$TMPDIR_T30A" 2>&1)" || t30a_rc=$?

if [[ "$t30a_out" == *"INFO: run_all.sh pool: N="* ]]; then
    assert "T30a: pool path was actually taken (INFO: run_all.sh pool: N= present)" true
else
    assert "T30a: pool path was actually taken (INFO: run_all.sh pool: N= present) (got: $t30a_out)" false
fi

if [[ "$t30a_out" == *"--- FAILED-DETAIL: test_kloc.sh ---"* ]]; then
    assert "T30a: FAILED-DETAIL delimiter present for test_kloc.sh" true
else
    assert "T30a: FAILED-DETAIL delimiter present for test_kloc.sh (got: $t30a_out)" false
fi

t30a_tail="$(sed -n '/^=== Summary:/,$p' <<<"$t30a_out")"
if [[ "$t30a_tail" == *"HARNESS_KLOC_CAP FAIL crate=synth file=crates/foo/tests/stray.rs reason=unsanctioned-standalone"* ]]; then
    assert "T30a: structured HARNESS_KLOC_CAP FAIL line present verbatim in the Summary tail" true
else
    assert "T30a: structured HARNESS_KLOC_CAP FAIL line present verbatim in the Summary tail (got: $t30a_out)" false
fi

t30a_failed_line="$(grep -n '^=== FAILED:' <<<"$t30a_out" | head -1 | cut -d: -f1)" || true
t30a_detail_line="$(grep -n '^--- FAILED-DETAIL: test_kloc\.sh ---' <<<"$t30a_out" | head -1 | cut -d: -f1)" || true
[ -n "$t30a_failed_line" ] || t30a_failed_line=0
[ -n "$t30a_detail_line" ] || t30a_detail_line=-1
if [ "$t30a_detail_line" -gt "$t30a_failed_line" ]; then
    assert "T30a: FAILED-DETAIL block appears after the === FAILED: line" true
else
    assert "T30a: FAILED-DETAIL block appears after the === FAILED: line (got: $t30a_out)" false
fi

# -- 30f: retried `.retry.out` site -- `pool`-classified solo member that
# fails deterministically on both the pool attempt and the serial retry --
TMPDIR_T30F="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T30F")

MANIFEST_T30F="$TMPDIR_T30F/classification.manifest"
printf 'test_pool_kloc.sh pool\n' > "$MANIFEST_T30F"

cat > "$TMPDIR_T30F/test_pool_kloc.sh" <<'MOCKEOF'
#!/usr/bin/env bash
echo "HARNESS_KLOC_CAP FAIL crate=synth file=crates/foo/src/harness_big.rs reason=exceeds-cap lines=21000 cap=20000"
exit 1
MOCKEOF
chmod +x "$TMPDIR_T30F/test_pool_kloc.sh"

t30f_rc=0
t30f_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T30F" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T30F/pool-30f.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T30F" 2>&1)" || t30f_rc=$?

if [[ "$t30f_out" == *"INFO: run_all.sh pool: N="* ]]; then
    assert "T30f: pool path was actually taken (INFO: run_all.sh pool: N= present)" true
else
    assert "T30f: pool path was actually taken (INFO: run_all.sh pool: N= present) (got: $t30f_out)" false
fi

if [[ "$t30f_out" == *"--- attempt 2 (serial retry) ---"* ]]; then
    assert "T30f: member was actually retried (attempt-2 archived, proves the .retry.out site is exercised)" true
else
    assert "T30f: member was actually retried (attempt-2 archived, proves the .retry.out site is exercised) (got: $t30f_out)" false
fi

if [[ "$t30f_out" == *"--- FAILED-DETAIL: test_pool_kloc.sh ---"* ]]; then
    assert "T30f: FAILED-DETAIL delimiter present for test_pool_kloc.sh" true
else
    assert "T30f: FAILED-DETAIL delimiter present for test_pool_kloc.sh (got: $t30f_out)" false
fi

t30f_tail="$(sed -n '/^=== Summary:/,$p' <<<"$t30f_out")"
if [[ "$t30f_tail" == *"HARNESS_KLOC_CAP FAIL crate=synth file=crates/foo/src/harness_big.rs reason=exceeds-cap lines=21000 cap=20000"* ]]; then
    assert "T30f: structured HARNESS_KLOC_CAP FAIL (exceeds-cap) line present verbatim in the Summary tail" true
else
    assert "T30f: structured HARNESS_KLOC_CAP FAIL (exceeds-cap) line present verbatim in the Summary tail (got: $t30f_out)" false
fi

assert "T30f: run_all.sh exits 1 (deterministic fail-twice)" \
    test "$t30f_rc" -eq 1

# -- 30b: bound -- 12 assert FAIL: lines truncate to <=10 with a loud
# truncation indicator (no silent cap) ------------------------------------
TMPDIR_T30B="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T30B")
{
    echo '#!/usr/bin/env bash'
    for _t30b_i in $(seq 1 12); do
        echo "echo \"  FAIL: assertion ${_t30b_i}\""
    done
    echo 'exit 1'
} > "$TMPDIR_T30B/test_many_fails.sh"
chmod +x "$TMPDIR_T30B/test_many_fails.sh"

t30b_rc=0
t30b_out="$(bash "$RUN_ALL" "$TMPDIR_T30B" 2>&1)" || t30b_rc=$?

if [[ "$t30b_out" == *"INFO: run_all.sh pool: N="* ]]; then
    assert "T30b: pool path was actually taken (INFO: run_all.sh pool: N= present)" true
else
    assert "T30b: pool path was actually taken (INFO: run_all.sh pool: N= present) (got: $t30b_out)" false
fi

t30b_detail="$(sed -n '/^--- FAILED-DETAIL: test_many_fails\.sh ---$/,/^--- END FAILED-DETAIL: test_many_fails\.sh ---$/p' <<<"$t30b_out")"
t30b_fail_count="$(grep -cE '^[[:space:]]*FAIL: assertion' <<<"$t30b_detail")" || true
[ -n "$t30b_fail_count" ] || t30b_fail_count=0

if [ "$t30b_fail_count" -eq 10 ]; then
    assert "T30b: FAILED-DETAIL block contains <=10 extracted FAIL lines (bounded; 12 truncated to 10, got: $t30b_fail_count)" true
else
    assert "T30b: FAILED-DETAIL block contains <=10 extracted FAIL lines (bounded; 12 truncated to 10, got: $t30b_fail_count)" false
fi

if [[ "$t30b_detail" == *"omitted"* ]]; then
    assert "T30b: FAILED-DETAIL block contains a truncation indicator (omitted)" true
else
    assert "T30b: FAILED-DETAIL block contains a truncation indicator (omitted) (got: $t30b_out)" false
fi

# -- 30c: all-pass regression -- no FAILED-DETAIL block on an all-pass run --
TMPDIR_T30C="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T30C")
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T30C/test_ok1.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T30C/test_ok2.sh"
chmod +x "$TMPDIR_T30C/test_ok1.sh" "$TMPDIR_T30C/test_ok2.sh"

t30c_out="$(bash "$RUN_ALL" "$TMPDIR_T30C" 2>&1)" || true

if [[ "$t30c_out" == *"INFO: run_all.sh pool: N="* ]]; then
    assert "T30c: pool path was actually taken (INFO: run_all.sh pool: N= present)" true
else
    assert "T30c: pool path was actually taken (INFO: run_all.sh pool: N= present) (got: $t30c_out)" false
fi

if [[ "$t30c_out" != *"--- FAILED-DETAIL:"* ]]; then
    assert "T30c: no FAILED-DETAIL block emitted on all-pass" true
else
    assert "T30c: no FAILED-DETAIL block emitted on all-pass (got: $t30c_out)" false
fi

# -- 30d: signal-less failing mock -- graceful no-op (no empty block) ----
TMPDIR_T30D="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T30D")
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T30D/test_silent_fail.sh"
chmod +x "$TMPDIR_T30D/test_silent_fail.sh"

t30d_rc=0
t30d_out="$(bash "$RUN_ALL" "$TMPDIR_T30D" 2>&1)" || t30d_rc=$?

if [[ "$t30d_out" == *"INFO: run_all.sh pool: N="* ]]; then
    assert "T30d: pool path was actually taken (INFO: run_all.sh pool: N= present)" true
else
    assert "T30d: pool path was actually taken (INFO: run_all.sh pool: N= present) (got: $t30d_out)" false
fi

if [[ "$t30d_out" == *"=== FAILED:"*"test_silent_fail.sh"* ]]; then
    assert "T30d: === FAILED: line still present for a signal-less failing mock" true
else
    assert "T30d: === FAILED: line still present for a signal-less failing mock (got: $t30d_out)" false
fi

if [[ "$t30d_out" != *"--- FAILED-DETAIL:"* ]]; then
    assert "T30d: no FAILED-DETAIL block emitted for a signal-less failing mock (graceful no-op)" true
else
    assert "T30d: no FAILED-DETAIL block emitted for a signal-less failing mock (graceful no-op) (got: $t30d_out)" false
fi

# -- 30g: additive regression -- 30a's pre-existing FAILED/classifier lines
# are BOTH still present alongside the new FAILED-DETAIL block -----------
if [[ "$t30a_out" == *"=== FAILED:"*"test_kloc.sh"* ]]; then
    assert "T30g: pre-existing === FAILED: human line still present (additive regression)" true
else
    assert "T30g: pre-existing === FAILED: human line still present (additive regression) (got: $t30a_out)" false
fi

if grep -qE '^FAILED .*test_kloc\.sh' <<<"$t30a_out"; then
    assert "T30g: pre-existing ^FAILED classifier marker still present (additive regression)" true
else
    assert "T30g: pre-existing ^FAILED classifier marker still present (additive regression) (got: $t30a_out)" false
fi

# -- 30e: clock-marker sanitization of re-emitted FAIL-detail (task #5329
# pair 2; esc-4791-52 class) -- a failing assertion that legitimately
# QUOTES a live-looking clock marker in its own text must be rewritten
# exactly like Phase 3's existing per-member replay
# (_ra_emit_sanitized/_RA_CLOCK_SANITIZE), or the Summary-tail FAILED-
# DETAIL block re-opens the false-timeout-kill hole for this new
# re-emission site. The marker prefix is assembled at runtime (mirrors
# Test 29's CP/QP idiom) so THIS file's own stdout never becomes a leak
# source when the real outer run_all.sh re-emits test_run_all.sh's own
# captured output. -------------------------------------------------------
T30E_CP='@@REIFY_CLOCK_'
T30E_QP='@@REIFY_QUOTED_CLOCK_'

TMPDIR_T30E="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T30E")
cat > "$TMPDIR_T30E/test_clockmark.sh" <<MOCKEOF
#!/usr/bin/env bash
echo "  FAIL: expected stderr to contain ${T30E_CP}STOP@@"
exit 1
MOCKEOF
chmod +x "$TMPDIR_T30E/test_clockmark.sh"

t30e_rc=0
t30e_out="$(bash "$RUN_ALL" "$TMPDIR_T30E" 2>&1)" || t30e_rc=$?

if [[ "$t30e_out" == *"INFO: run_all.sh pool: N="* ]]; then
    assert "T30e: pool path was actually taken (INFO: run_all.sh pool: N= present)" true
else
    assert "T30e: pool path was actually taken (INFO: run_all.sh pool: N= present) (got: $t30e_out)" false
fi

t30e_detail="$(sed -n '/^--- FAILED-DETAIL: test_clockmark\.sh ---$/,/^--- END FAILED-DETAIL: test_clockmark\.sh ---$/p' <<<"$t30e_out")"

if [[ "$t30e_detail" == *"${T30E_QP}STOP@@"* ]]; then
    assert "T30e: FAILED-DETAIL block contains the sanitized QUOTED_CLOCK form" true
else
    assert "T30e: FAILED-DETAIL block contains the sanitized QUOTED_CLOCK form (got: $t30e_out)" false
fi

if [[ "$t30e_detail" != *"${T30E_CP}STOP@@"* ]]; then
    assert "T30e: FAILED-DETAIL block contains NO live CLOCK_STOP token" true
else
    assert "T30e: FAILED-DETAIL block contains NO live CLOCK_STOP token (got: $t30e_out)" false
fi

# -- 30h: REIFY_RUN_ALL_MEMBER_SUBSET dedicated serial branch (task #5331) --
# a named failing subset member's structured/assert FAIL-detail is
# collected too, since the subset retry runs ON dark-factory's
# clock-stop-parsed verify stream just like the concurrent-pool path.
# A two-member fixture (named-failing + un-named sibling) proves the
# subset branch was actually taken via the sibling's RESULT: SKIP line
# (mirrors Test 28a's SKIP-sentinel shape), guarding against a vacuous
# pass through the pool/legacy path. -------------------------------------
TMPDIR_T30H="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T30H")
cat > "$TMPDIR_T30H/test_subset_kloc.sh" <<'MOCKEOF'
#!/usr/bin/env bash
echo "HARNESS_KLOC_CAP FAIL crate=synth file=crates/foo/tests/stray.rs reason=unsanctioned-standalone"
echo "  FAIL: harness kLOC assertion 1"
echo "  FAIL: harness kLOC assertion 2"
exit 1
MOCKEOF
chmod +x "$TMPDIR_T30H/test_subset_kloc.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T30H/test_other.sh"
chmod +x "$TMPDIR_T30H/test_other.sh"

t30h_rc=0
t30h_out="$(REIFY_RUN_ALL_MEMBER_SUBSET="test_subset_kloc.sh" bash "$RUN_ALL" "$TMPDIR_T30H" 2>&1)" || t30h_rc=$?

if [[ "$t30h_out" == *"  RESULT: SKIP (test_other.sh)"* ]]; then
    assert "T30h: subset branch was actually taken (sibling reported SKIP)" true
else
    assert "T30h: subset branch was actually taken (sibling reported SKIP) (got: $t30h_out)" false
fi

if [[ "$t30h_out" == *"--- FAILED-DETAIL: test_subset_kloc.sh ---"* ]]; then
    assert "T30h: FAILED-DETAIL delimiter present for test_subset_kloc.sh" true
else
    assert "T30h: FAILED-DETAIL delimiter present for test_subset_kloc.sh (got: $t30h_out)" false
fi

t30h_tail="$(sed -n '/^=== Summary:/,$p' <<<"$t30h_out")"
if [[ "$t30h_tail" == *"HARNESS_KLOC_CAP FAIL crate=synth file=crates/foo/tests/stray.rs reason=unsanctioned-standalone"* ]]; then
    assert "T30h: structured HARNESS_KLOC_CAP FAIL line present verbatim in the Summary tail" true
else
    assert "T30h: structured HARNESS_KLOC_CAP FAIL line present verbatim in the Summary tail (got: $t30h_out)" false
fi

t30h_failed_line="$(grep -n '^=== FAILED:' <<<"$t30h_out" | head -1 | cut -d: -f1)" || true
t30h_detail_line="$(grep -n '^--- FAILED-DETAIL: test_subset_kloc\.sh ---' <<<"$t30h_out" | head -1 | cut -d: -f1)" || true
[ -n "$t30h_failed_line" ] || t30h_failed_line=0
[ -n "$t30h_detail_line" ] || t30h_detail_line=-1
if [ "$t30h_detail_line" -gt "$t30h_failed_line" ]; then
    assert "T30h: FAILED-DETAIL block appears after the === FAILED: line" true
else
    assert "T30h: FAILED-DETAIL block appears after the === FAILED: line (got: $t30h_out)" false
fi

assert "T30h: run_all.sh exits 1 (named failing subset member sinks the run)" \
    test "$t30h_rc" -eq 1

# -- Test 31: REIFY_RUN_ALL_SUBSET_COUNT_ONLY hermetic count-only probe (task
# #5373) -----------------------------------------------------------------------
# verify.sh's honest `@@REIFY_RETRY_SCOPE=failed_only@@ ... run_all=<n>` marker
# must report the POST-VALIDATION matched member count, not a raw word-count of
# REIFY_RUN_ALL_MEMBER_SUBSET -- a stale/renamed basename that run_all.sh would
# silently drop (loud stderr WARNING, never run) inflates a raw word-count.
# run_all.sh exposes its OWN matched count via a hermetic count-only probe:
# REIFY_RUN_ALL_SUBSET_COUNT_ONLY=1 makes run_all.sh apply ONLY its
# discovery + subset-match predicate, print a single machine token
# `@@REIFY_RUN_ALL_SUBSET_MATCHED=<n>@@`, and exit 0 BEFORE running any member.
# Asserts: (a) the token carries the matched (subset-intersect-present) count --
# 1 present-and-named + 1 present-not-named + 1 named-but-absent => 1 -- and
# (b) NO member was executed (no "--- Running:" line, no stub body marker,
# sentinels absent) -- the hermetic no-execution property that keeps verify.sh's
# --print-plan oracle valid when it forks this probe at plan-build time.
echo ""
echo "--- Test 31: REIFY_RUN_ALL_SUBSET_COUNT_ONLY count-only probe ---"

# -- 31a: one present-and-named + one present-not-named + one named-but-
#         absent => matched=1, and NO member is executed -------------------
TMPDIR_T31A="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T31A")
# test_ra_co_present.sh: present AND named in the subset -> counted.
printf '#!/usr/bin/env bash\ntouch "%s/ran_present"\necho RA_CO_PRESENT_BODY\nexit 0\n' \
    "$TMPDIR_T31A" > "$TMPDIR_T31A/test_ra_co_present.sh"
# test_ra_co_other.sh: present but NOT named -> proves the count is the
# subset-intersect-present count, not the raw discovered count.
printf '#!/usr/bin/env bash\ntouch "%s/ran_other"\necho RA_CO_OTHER_BODY\nexit 0\n' \
    "$TMPDIR_T31A" > "$TMPDIR_T31A/test_ra_co_other.sh"
chmod +x "$TMPDIR_T31A/test_ra_co_present.sh" "$TMPDIR_T31A/test_ra_co_other.sh"
# test_ra_co_bogus.sh: named in the subset but NO file present -> dropped
# (the honesty case: a stale/renamed basename must not inflate the count).

t31a_rc=0
t31a_out="$(REIFY_RUN_ALL_SUBSET_COUNT_ONLY=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_ra_co_present.sh test_ra_co_bogus.sh" \
    bash "$RUN_ALL" "$TMPDIR_T31A" 2>&1)" || t31a_rc=$?

if [[ "$t31a_out" == *"@@REIFY_RUN_ALL_SUBSET_MATCHED=1@@"* ]]; then
    assert "T31a: count-only token reports matched=1 (present-and-named counted, bogus dropped)" true
else
    assert "T31a: count-only token reports matched=1 (present-and-named counted, bogus dropped) (got: $t31a_out)" false
fi

assert "T31a: count-only probe exits 0" \
    test "$t31a_rc" -eq 0

# No member executed: sentinels absent (stronger than an output grep alone).
assert "T31a: named member was NOT executed (sentinel absent -- hermetic probe)" \
    test ! -f "$TMPDIR_T31A/ran_present"

assert "T31a: unnamed member was NOT executed (sentinel absent)" \
    test ! -f "$TMPDIR_T31A/ran_other"

if [[ "$t31a_out" != *"--- Running:"* ]]; then
    assert "T31a: no '--- Running:' line (no member invoked)" true
else
    assert "T31a: no '--- Running:' line (no member invoked) (got: $t31a_out)" false
fi

if [[ "$t31a_out" != *"RA_CO_PRESENT_BODY"* && "$t31a_out" != *"RA_CO_OTHER_BODY"* ]]; then
    assert "T31a: no stub body marker in output (no member body ran)" true
else
    assert "T31a: no stub body marker in output (no member body ran) (got: $t31a_out)" false
fi

# -- 31b: empty subset under count-only => matched=0 (still hermetic) -------
TMPDIR_T31B="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T31B")
printf '#!/usr/bin/env bash\ntouch "%s/ran_present"\nexit 0\n' \
    "$TMPDIR_T31B" > "$TMPDIR_T31B/test_ra_co_present.sh"
chmod +x "$TMPDIR_T31B/test_ra_co_present.sh"

t31b_rc=0
t31b_out="$(env -u REIFY_RUN_ALL_MEMBER_SUBSET \
    REIFY_RUN_ALL_SUBSET_COUNT_ONLY=1 \
    bash "$RUN_ALL" "$TMPDIR_T31B" 2>&1)" || t31b_rc=$?

if [[ "$t31b_out" == *"@@REIFY_RUN_ALL_SUBSET_MATCHED=0@@"* ]]; then
    assert "T31b: empty subset under count-only reports matched=0" true
else
    assert "T31b: empty subset under count-only reports matched=0 (got: $t31b_out)" false
fi

assert "T31b: empty-subset count-only probe exits 0" \
    test "$t31b_rc" -eq 0

assert "T31b: present member NOT executed under empty-subset count-only (sentinel absent)" \
    test ! -f "$TMPDIR_T31B/ran_present"

# -- Test 32: one discovery predicate (task #8678) -------------------------------
# Every run path -- pool, legacy, member-subset, count-only and --scope
# host-infra -- must see the SAME discovered members in the SAME (C-collated)
# order, whatever the ambient locale. The fixture carries every shape a
# predicate can disagree on: a test_*.sh directory, a symlinked member, a
# dangling symlink, a failing test_helpers.sh (any path that ever runs it reds
# its Summary), and mixed-case names that a collating locale orders
# differently from C. 32k holds the classification-gate accessors to the same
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
mk_test_mock "$T32_INFRA/test_alpha.sh" 0
mk_test_mock "$T32_INFRA/test_B.sh" 0
mk_test_mock "$T32_INFRA/test_a_b.sh" 0
mk_test_mock "$T32_INFRA/test_helpers.sh" 1
mkdir "$T32_INFRA/test_dir.sh"
mk_test_mock "$TMPDIR_T32/linked_target.sh" 0
ln -s "$TMPDIR_T32/linked_target.sh" "$T32_INFRA/test_linked.sh"
ln -s "$TMPDIR_T32/no_such_target.sh" "$T32_INFRA/test_dangling.sh"

t32_expected=$'test_B.sh\ntest_a_b.sh\ntest_alpha.sh\ntest_linked.sh'
t32_expected_flat="${t32_expected//$'\n'/ }"

MANIFEST_T32="$TMPDIR_T32/classification.manifest"
cat > "$MANIFEST_T32" <<'EOF'
test_alpha.sh pool
test_linked.sh pool
test_a_b.sh pool
test_B.sh intra-run-serial
EOF

MANIFEST_T32_H9="$TMPDIR_T32/classification-h9.manifest"
cat > "$MANIFEST_T32_H9" <<'EOF'
test_alpha.sh host-exclusive
test_helpers.sh host-exclusive
test_dir.sh host-exclusive
test_dangling.sh host-exclusive
test_B.sh pool
test_a_b.sh pool
test_linked.sh pool
EOF

# (pool) default path.
t32p_rc=0
t32p_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    LC_ALL="$T32_LC" \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T32" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T32/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$T32_INFRA" 2>&1)" || t32p_rc=$?

# (legacy) break-glass all-serial path.
t32l_rc=0
t32l_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE \
    LC_ALL="$T32_LC" \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T32" \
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
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T32" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T32/subset.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_alpha.sh test_B.sh test_a_b.sh test_linked.sh" \
    bash "$RUN_ALL" "$T32_INFRA" 2>&1)" || t32s_rc=$?

# (count-only) the 4 members plus the three non-members, named.
t32c_rc=0
t32c_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    LC_ALL="$T32_LC" \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T32" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T32/count.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_SUBSET_COUNT_ONLY=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_alpha.sh test_B.sh test_a_b.sh test_linked.sh test_helpers.sh test_dir.sh test_dangling.sh" \
    bash "$RUN_ALL" "$T32_INFRA" 2>&1)" || t32c_rc=$?

# (host-infra) H9 over a manifest that also declares non-members host-exclusive.
LOCK_T32="$TMPDIR_T32/lane-x.lock"
t32h_rc=0
t32h_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    LC_ALL="$T32_LC" \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T32_H9" \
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

t32k_rc=0
t32k_out="$(LC_ALL="$T32_LC" bash -c 'source "$1"; classification_undeclared "$2" "$3"; classification_orphaned "$2" "$3"; classification_coverage_diff "$2" "$3"' \
    _ "$SCRIPT_DIR/run-all-classification-lib.sh" "$MANIFEST_T32" "$T32_INFRA" 2>&1)" || t32k_rc=$?
if [ -z "$t32k_out" ] && [ "$t32k_rc" -eq 0 ]; then
    assert "T32k: classification undeclared/orphaned/coverage_diff agree with discovery under LC_ALL=$T32_LC" true
else
    assert "T32k: classification undeclared/orphaned/coverage_diff agree with discovery under LC_ALL=$T32_LC (got: $t32k_out, rc=$t32k_rc)" false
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
# so live tokens are assembled at runtime (the T29 idiom) and every failure
# below reports counts and branch names only, never a capture.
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

MANIFEST_T33="$TMPDIR_T33/classification.manifest"
cat > "$MANIFEST_T33" <<'EOF'
test_a_pool_pass.sh pool
test_b_hx_fail.sh host-exclusive
test_c_hx_pass.sh host-exclusive
EOF

# (pool) default path.
t33p_rc=0
t33p_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T33" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T33/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    bash "$RUN_ALL" "$T33_INFRA" 2>&1)" || t33p_rc=$?

# (legacy) break-glass all-serial path.
t33l_rc=0
t33l_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T33" \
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
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T33" \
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
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T33" \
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

MANIFEST_T34="$TMPDIR_T34/classification.manifest"
printf 'test_p_pool.sh pool\ntest_q_hx.sh host-exclusive\n' > "$MANIFEST_T34"

# (pool) default path; the subset knob is set but whitespace-only.
t34p_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T34" \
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
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T34" \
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
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T34" \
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
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T34" \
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

MANIFEST_T35="$TMPDIR_T35/classification.manifest"
printf 'test_a_holder.sh host-exclusive\ntest_b_next.sh host-exclusive\n' > "$MANIFEST_T35"

# (legacy) break-glass all-serial path.
t35l_rc=0
t35l_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T35" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T35/legacy.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_POOL_DISABLE=1 \
    bash "$RUN_ALL" "$T35_INFRA" 2>&1)" || t35l_rc=$?

# (subset) both members named.
t35s_rc=0
t35s_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T35" \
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
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T35" \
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
