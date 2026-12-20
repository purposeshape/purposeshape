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

# slot_holder_handshake_lib.sh (task 6247) — causal holder-handshake primitives.
# A fixed pause after backgrounding a holder can be OUTRUN under load: the
# holder is not yet holding, so the code under test finds the resource FREE and
# silently stops testing contention at all.
[ -f "$SCRIPT_DIR/slot_holder_handshake_lib.sh" ] || { echo "ERROR: slot_holder_handshake_lib.sh not found at $SCRIPT_DIR/slot_holder_handshake_lib.sh"; exit 1; }
source "$SCRIPT_DIR/slot_holder_handshake_lib.sh"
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

# -- Test 18: serial retry-once of failed pool members + FLAKY ledger ----------
# (deflake, esc-4959-53/56/57 lineage): proves tests/infra/run_all.sh
# self-heals a transient pool-bucket flake -- a pool member that fails on its
# first (concurrent-pool) attempt but passes on a single serial retry does
# NOT fail the run, is ledgered via a `=== FLAKY (passed on serial retry):`
# line, and both attempts are archived under the SAME discovered-order
# `--- Running: ---` header (so test_run_all_pool.sh T9a's header-list
# assertion stays intact).
# Deterministic (fail-twice) pool failures and all-pass runs must NOT emit
# the FLAKY line -- the seam must still classify real failures via the bare
# `^FAILED ` marker (18b/18c live in test_run_all_pool.sh, where they reuse
# Test 9's/Test 11's already-captured output rather than paying for new
# concurrent-pool fixtures).
echo ""
echo "--- Test 18: serial retry-once + FLAKY ledger (deflake) ---"

TMPDIR_T18="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T18")

# _mk_flaky_counter_member <path> — an executable test_flaky_pool.sh mock at
# <path> that counts its invocations in $FLAKY_COUNTER_FILE: invocation 1
# exits 1, invocation 2+ exits 0.
_mk_flaky_counter_member() {
    cat > "$1" <<'MOCKBODY'
#!/usr/bin/env bash
set -euo pipefail
counter_file="$FLAKY_COUNTER_FILE"
count=$(( $(cat "$counter_file" 2>/dev/null || echo 0) + 1 ))
echo "$count" > "$counter_file"
echo "test_flaky_pool.sh invocation $count"
if [ "$count" -eq 1 ]; then
    exit 1
else
    exit 0
fi
MOCKBODY
    chmod +x "$1"
}

# -- 18a: FLAKY direction -- fails invocation 1, passes invocation 2+ -----
# Deterministic on tmpfile-counter STATE, not timing/host load (no
# wall-clock, no host-baked constant).
MANIFEST_T18A="$TMPDIR_T18/classification-flaky.manifest"
printf 'test_flaky_pool.sh pool\n' > "$MANIFEST_T18A"

_mk_flaky_counter_member "$TMPDIR_T18/test_flaky_pool.sh"

t18a_rc=0
t18a_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T18A" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T18/pool-flaky.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    FLAKY_COUNTER_FILE="$TMPDIR_T18/flaky-counter" \
    REIFY_RUN_ALL_FLAKY_LEDGER="$TMPDIR_T18/flaky-ledger.jsonl" \
    bash "$RUN_ALL" "$TMPDIR_T18" 2>&1)" || t18a_rc=$?

assert "T18a: run_all.sh exits 0 when a pool member passes on serial retry" \
    test "$t18a_rc" -eq 0

if [[ "$t18a_out" == *"=== FLAKY (passed on serial retry):"*"test_flaky_pool.sh"* ]]; then
    assert "T18a: FLAKY ledger line names test_flaky_pool.sh" true
else
    assert "T18a: FLAKY ledger line names test_flaky_pool.sh (got: $t18a_out)" false
fi

if [[ "$t18a_out" == *"--- attempt 1 (concurrent pool) ---"* ]] && [[ "$t18a_out" == *"--- attempt 2 (serial retry) ---"* ]]; then
    assert "T18a: both attempt markers are present" true
else
    assert "T18a: both attempt markers are present (got: $t18a_out)" false
fi

t18a_headers="$(echo "$t18a_out" | grep -E '^--- Running: ' | sed -E 's/^--- Running: (.*) ---$/\1/')" || true
if [ "$t18a_headers" = "test_flaky_pool.sh" ]; then
    assert "T18a: exactly one discovered-order header for the retried member" true
else
    assert "T18a: exactly one discovered-order header for the retried member (got: $t18a_headers)" false
fi

if ! echo "$t18a_out" | grep -qE '^FAILED[[:space:]]'; then
    assert "T18a: no ^FAILED classifier marker (flake is not misclassified as test_failure)" true
else
    assert "T18a: no ^FAILED classifier marker (got: $t18a_out)" false
fi

if [[ "$t18a_out" == *"=== Summary: 1 discovered, 0 failed"* ]]; then
    assert "T18a: Summary line shows 0 failed" true
else
    assert "T18a: Summary line shows 0 failed (got: $t18a_out)" false
fi

# Truthful summary: the flaky pass is neither reported as a hard failure
# nor silently swallowed -- the Summary line itself carries the
# flaky-retried COUNT (byte-exact), not just the separate FLAKY line.
if [[ "$t18a_out" == *"=== Summary: 1 discovered, 0 failed, 1 flaky-retried ==="* ]]; then
    assert "T18a: Summary line carries the flaky-retried count (byte-exact)" true
else
    assert "T18a: Summary line carries the flaky-retried count (byte-exact) (got: $t18a_out)" false
fi

# -- Test 23: FLAKY ledger persistence (task #5142) ------------------------------
# Proves each `=== FLAKY (passed on serial retry): ... ===` emission (Phase 3,
# same fixture as Test 18a) is ALSO persisted to a durable append-only JSONL
# ledger (REIFY_RUN_ALL_FLAKY_LEDGER) -- one valid-JSON line per flaky member,
# with non-empty ts/role/run_id -- while the byte-exact Summary contract
# (T18a) stays intact. A run with zero flaky members must write NO ledger
# file at all (flake-triggered-only: a healthy suite leaves no trace).
# 23c/23d additionally prove the chronic-offender scan: once a member
# appears in >=REIFY_RUN_ALL_FLAKY_CHRONIC_N distinct recorded runs, a loud
# `WARNING: chronic flaky member` line fires WITHOUT hard-failing the run or
# touching the Summary contract (observability only, policy deferred to
# Leo -- task #5142); a single sub-threshold occurrence must NOT warn.
echo ""
echo "--- Test 23: FLAKY ledger persistence ---"

if command -v jq >/dev/null 2>&1; then
    # -- 23a: FLAKY direction -- reuses Test 18a's counter-file mock verbatim
    # (invocation 1 exits 1, invocation 2+ exits 0), adding
    # REIFY_RUN_ALL_FLAKY_LEDGER pointed at a fresh temp path.
    TMPDIR_T23A="$(mktemp -d)"
    _TMPDIRS+=("$TMPDIR_T23A")

    MANIFEST_T23A="$TMPDIR_T23A/classification-flaky.manifest"
    printf 'test_flaky_pool.sh pool\n' > "$MANIFEST_T23A"

    _mk_flaky_counter_member "$TMPDIR_T23A/test_flaky_pool.sh"

    LEDGER_T23A="$TMPDIR_T23A/flaky-ledger.jsonl"

    t23a_rc=0
    t23a_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T23A" \
        REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T23A/pool-flaky.lock" \
        REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
        FLAKY_COUNTER_FILE="$TMPDIR_T23A/flaky-counter" \
        REIFY_RUN_ALL_FLAKY_LEDGER="$LEDGER_T23A" \
        bash "$RUN_ALL" "$TMPDIR_T23A" 2>&1)" || t23a_rc=$?

    assert "T23a: run_all.sh exits 0 when a pool member passes on serial retry" \
        test "$t23a_rc" -eq 0

    assert "T23a: ledger file exists after a flaky-pass run" \
        test -f "$LEDGER_T23A"

    if [ -f "$LEDGER_T23A" ]; then
        t23a_lines="$(wc -l < "$LEDGER_T23A" 2>/dev/null | tr -d ' ' || true)"
    else
        t23a_lines=""
    fi
    if [ "$t23a_lines" = "1" ]; then
        assert "T23a: ledger has exactly 1 line" true
    else
        assert "T23a: ledger has exactly 1 line (got: '$t23a_lines' lines; content: $(cat "$LEDGER_T23A" 2>/dev/null || true))" false
    fi

    if [ -f "$LEDGER_T23A" ] && jq -e . "$LEDGER_T23A" >/dev/null 2>&1; then
        assert "T23a: ledger line is valid JSON" true
    else
        assert "T23a: ledger line is valid JSON (got: $(cat "$LEDGER_T23A" 2>/dev/null || true))" false
    fi

    t23a_test_field="$(jq -r '.test' "$LEDGER_T23A" 2>/dev/null || true)"
    if [ "$t23a_test_field" = "test_flaky_pool.sh" ]; then
        assert "T23a: ledger .test field names test_flaky_pool.sh" true
    else
        assert "T23a: ledger .test field names test_flaky_pool.sh (got: '$t23a_test_field')" false
    fi

    if [ -f "$LEDGER_T23A" ] \
        && [ "$(jq -r '.ts // ""' "$LEDGER_T23A" 2>/dev/null)" != "" ] \
        && [ "$(jq -r '.role // ""' "$LEDGER_T23A" 2>/dev/null)" != "" ] \
        && [ "$(jq -r '.run_id // ""' "$LEDGER_T23A" 2>/dev/null)" != "" ]; then
        assert "T23a: ledger .ts/.role/.run_id are all non-empty" true
    else
        assert "T23a: ledger .ts/.role/.run_id are all non-empty (got: $(cat "$LEDGER_T23A" 2>/dev/null || true))" false
    fi

    if [[ "$t23a_out" == *"=== Summary: 1 discovered, 0 failed, 1 flaky-retried ==="* ]]; then
        assert "T23a: Summary line stays byte-exact (stdout contract regression lock)" true
    else
        assert "T23a: Summary line stays byte-exact (stdout contract regression lock) (got: $t23a_out)" false
    fi

    # -- 23b: negative direction -- an all-pass run (no flake) with a FRESH
    # temp ledger path must leave the ledger file NON-EXISTENT (flake-
    # triggered-only: a healthy run leaves no trace).
    TMPDIR_T23B="$(mktemp -d)"
    _TMPDIRS+=("$TMPDIR_T23B")

    MANIFEST_T23B="$TMPDIR_T23B/classification-pass.manifest"
    printf 'test_pool_pass.sh pool\n' > "$MANIFEST_T23B"
    printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T23B/test_pool_pass.sh"
    chmod +x "$TMPDIR_T23B/test_pool_pass.sh"

    LEDGER_T23B="$TMPDIR_T23B/flaky-ledger.jsonl"

    t23b_rc=0
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T23B" \
        REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T23B/pool-pass.lock" \
        REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
        REIFY_RUN_ALL_FLAKY_LEDGER="$LEDGER_T23B" \
        bash "$RUN_ALL" "$TMPDIR_T23B" >/dev/null 2>&1 || t23b_rc=$?

    assert "T23b: run_all.sh exits 0 on an all-pass run" \
        test "$t23b_rc" -eq 0

    if [ ! -e "$LEDGER_T23B" ]; then
        assert "T23b: all-pass run writes NO ledger file (flake-triggered-only)" true
    else
        assert "T23b: all-pass run writes NO ledger file (flake-triggered-only) (got: $(cat "$LEDGER_T23B" 2>/dev/null || true))" false
    fi

    # -- 23c: chronic-offender direction -- pre-seed the ledger with 2 prior
    # DISTINCT-run_id occurrences of the same member, then let this run's
    # flaky-pass append a 3rd (member now flaky in 3 distinct runs).
    # Crossing REIFY_RUN_ALL_FLAKY_CHRONIC_N=3 must emit a loud WARNING,
    # WITHOUT hard-failing the run or altering the byte-exact Summary
    # contract (observability only; policy deferred, task #5142).
    TMPDIR_T23C="$(mktemp -d)"
    _TMPDIRS+=("$TMPDIR_T23C")

    MANIFEST_T23C="$TMPDIR_T23C/classification-flaky.manifest"
    printf 'test_flaky_pool.sh pool\n' > "$MANIFEST_T23C"

    _mk_flaky_counter_member "$TMPDIR_T23C/test_flaky_pool.sh"

    LEDGER_T23C="$TMPDIR_T23C/flaky-ledger.jsonl"
    printf '{"ts":"2026-01-01T00:00:00Z","test":"test_flaky_pool.sh","role":"task","task":"unknown","branch":"unknown","run_id":"seed-1"}\n' > "$LEDGER_T23C"
    printf '{"ts":"2026-01-01T00:00:01Z","test":"test_flaky_pool.sh","role":"task","task":"unknown","branch":"unknown","run_id":"seed-2"}\n' >> "$LEDGER_T23C"

    t23c_rc=0
    t23c_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T23C" \
        REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T23C/pool-flaky.lock" \
        REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
        FLAKY_COUNTER_FILE="$TMPDIR_T23C/flaky-counter" \
        REIFY_RUN_ALL_FLAKY_LEDGER="$LEDGER_T23C" \
        REIFY_RUN_ALL_FLAKY_CHRONIC_N=3 \
        bash "$RUN_ALL" "$TMPDIR_T23C" 2>&1)" || t23c_rc=$?

    assert "T23c: run_all.sh exits 0 despite a chronic-flaky WARNING (observability only, no hard-fail)" \
        test "$t23c_rc" -eq 0

    if [[ "$t23c_out" == *"WARNING: chronic flaky member"* ]] && [[ "$t23c_out" == *"test_flaky_pool.sh"* ]]; then
        assert "T23c: chronic-offender WARNING names test_flaky_pool.sh" true
    else
        assert "T23c: chronic-offender WARNING names test_flaky_pool.sh (got: $t23c_out)" false
    fi

    if [[ "$t23c_out" == *"=== Summary: 1 discovered, 0 failed, 1 flaky-retried ==="* ]]; then
        assert "T23c: Summary line stays byte-exact despite the chronic WARNING (stdout contract regression lock)" true
    else
        assert "T23c: Summary line stays byte-exact despite the chronic WARNING (stdout contract regression lock) (got: $t23c_out)" false
    fi

    if [ -f "$LEDGER_T23C" ]; then
        t23c_lines="$(wc -l < "$LEDGER_T23C" 2>/dev/null | tr -d ' ' || true)"
    else
        t23c_lines=""
    fi
    if [ "$t23c_lines" = "3" ]; then
        assert "T23c: ledger has exactly 3 lines (2 pre-seeded + this run's append)" true
    else
        assert "T23c: ledger has exactly 3 lines (2 pre-seeded + this run's append) (got: '$t23c_lines' lines; content: $(cat "$LEDGER_T23C" 2>/dev/null || true))" false
    fi

    # -- 23d: non-vacuity control -- a single occurrence (< N) must NOT emit
    # the chronic WARNING (proves 23c's assert is threshold-gated, not
    # always-on).
    TMPDIR_T23D="$(mktemp -d)"
    _TMPDIRS+=("$TMPDIR_T23D")

    MANIFEST_T23D="$TMPDIR_T23D/classification-flaky.manifest"
    printf 'test_flaky_pool.sh pool\n' > "$MANIFEST_T23D"

    _mk_flaky_counter_member "$TMPDIR_T23D/test_flaky_pool.sh"

    LEDGER_T23D="$TMPDIR_T23D/flaky-ledger.jsonl"

    t23d_rc=0
    t23d_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T23D" \
        REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T23D/pool-flaky.lock" \
        REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
        FLAKY_COUNTER_FILE="$TMPDIR_T23D/flaky-counter" \
        REIFY_RUN_ALL_FLAKY_LEDGER="$LEDGER_T23D" \
        REIFY_RUN_ALL_FLAKY_CHRONIC_N=3 \
        bash "$RUN_ALL" "$TMPDIR_T23D" 2>&1)" || t23d_rc=$?

    assert "T23d: run_all.sh exits 0 on a single (sub-threshold) flaky occurrence" \
        test "$t23d_rc" -eq 0

    if [[ "$t23d_out" != *"WARNING: chronic flaky member"* ]]; then
        assert "T23d: a single occurrence (< N) emits NO chronic WARNING (non-vacuity lock)" true
    else
        assert "T23d: a single occurrence (< N) emits NO chronic WARNING (non-vacuity lock) (got: $t23d_out)" false
    fi

    # -- 23e (task 11421): with REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1 and no
    # explicit ledger path, a run on a linked _merge-verify worktree of a main
    # checkout at /home/verify/src/reify (a remote verify host's layout) appends
    # to <that main checkout>/data/verify-logs/flaky-ledger.jsonl, never to the
    # lane. The empty REIFY_RUN_ALL_FLAKY_LEDGER overrides this suite's export.
    TMPDIR_T23E="$(mktemp -d)"
    _TMPDIRS+=("$TMPDIR_T23E")
    T23E_MAIN="$TMPDIR_T23E/home/verify/src/reify"
    mkdir -p "$T23E_MAIN"
    git -C "$T23E_MAIN" init -q
    git -C "$T23E_MAIN" config user.email "test@test.com"
    git -C "$T23E_MAIN" config user.name "Test"
    git -C "$T23E_MAIN" config commit.gpgsign false
    git -C "$T23E_MAIN" config core.hooksPath /dev/null

    MANIFEST_T23E="$TMPDIR_T23E/classification-flaky.manifest"
    printf 'test_flaky_pool.sh pool\n' > "$MANIFEST_T23E"

    _mk_flaky_counter_member "$T23E_MAIN/test_flaky_pool.sh"
    git -C "$T23E_MAIN" add -A
    git -C "$T23E_MAIN" commit -q -m "base"
    T23E_LANE="$T23E_MAIN/.worktrees/_merge-verify"
    git -C "$T23E_MAIN" worktree add -q --detach "$T23E_LANE"
    LEDGER_T23E="$(cd "$T23E_MAIN" && pwd -P)/data/verify-logs/flaky-ledger.jsonl"

    t23e_rc=0
    t23e_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T23E" \
        REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T23E/pool-flaky.lock" \
        REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
        FLAKY_COUNTER_FILE="$TMPDIR_T23E/flaky-counter" \
        REIFY_RUN_ALL_FLAKY_LEDGER= \
        REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1 \
        REIFY_MAIN_CHECKOUT= \
        HOME="$TMPDIR_T23E/home/verify" \
        bash "$RUN_ALL" "$T23E_LANE" 2>&1)" || t23e_rc=$?

    assert "T23e: run_all.sh exits 0 when a pool member passes on serial retry" \
        test "$t23e_rc" -eq 0
    assert "T23e: the flaky ledger is in the main checkout's data/verify-logs/" \
        test -f "$LEDGER_T23E"
    t23e_lines=""
    [ -f "$LEDGER_T23E" ] && t23e_lines="$(wc -l < "$LEDGER_T23E" | tr -d ' ')"
    assert "T23e: the main checkout's ledger holds exactly 1 line (got: $t23e_lines)" \
        test "$t23e_lines" = "1"
    t23e_test="$(jq -r '.test' "$LEDGER_T23E" 2>/dev/null || true)"
    assert "T23e: the ledger line names test_flaky_pool.sh (got: $t23e_test)" \
        test "$t23e_test" = "test_flaky_pool.sh"
    assert "T23e: no flaky ledger is written in the linked lane" \
        test ! -e "$T23E_LANE/data/verify-logs/flaky-ledger.jsonl"
else
    # jq is missing:
    # run_all.sh's own ledger writer/chronic-scan is itself jq-gated and
    # fails open in this exact case (INV-4), so these JSON-shape assertions
    # would false-fail rather than exercise a real defect. Genuinely SKIP
    # (no PASS/FAIL impact), mirroring the jq-guard idiom used for F10 in
    # test_relocate_worktrees_to_warm_lane.sh.
    echo "  SKIP: T23a/T23b/T23c/T23d/T23e (FLAKY ledger persistence) - jq not on PATH; run_all.sh's ledger writer fails open without jq"
fi

# -- Test 24: pool slot_acquire wait emits a live clock-stop reason marker (task #5147) --
# On a REAL host-global pool-lock wait (forced here via an externally held
# slot-1, test_run_all_host_infra.sh's T16b/T17c external-holder pattern), the pool worker's
# slot_acquire call must emit a LIVE @@REIFY_CLOCK_STOP@@ reason=<token>
# marker to stderr -- the exact span dark_factory:1916 reads to pause/resume
# its wall-clock verify-timeout budget (scripts/lib_clock_stop.sh). Today the
# pool worker's slot_acquire call (run_all.sh) passes only 3 args (no REASON),
# so no marker is emitted on a real wait -- this is the RED case. Intra-
# invocation the pool never self-contends (worker-shell throttle == slot
# count N), so this can only be forced via cross-invocation contention on a
# shared lock: REIFY_RUN_ALL_POOL_CONCURRENCY=1 makes the lock have exactly
# one slot (.slot-1), which is pre-held externally before invoking run_all.sh.
echo ""
echo "--- Test 24: pool slot_acquire wait emits a live clock-stop reason marker ---"

TMPDIR_T24="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T24")

MANIFEST_T24="$TMPDIR_T24/classification.manifest"
printf 'test_pool_1.sh pool\n' > "$MANIFEST_T24"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T24/test_pool_1.sh"
chmod +x "$TMPDIR_T24/test_pool_1.sh"

LOCK_T24="$TMPDIR_T24/pool-t24.lock"

# Background holder: acquire the sole slot (.slot-1) and hold it for 30s
# (well past the REIFY_RUN_ALL_POOL_WAIT=2 deadline below), forcing the
# pool worker's own slot_acquire call to actually wait.
( flock -x 9; sleep 30 ) 9>>"${LOCK_T24}.slot-1" &
_HOLDER_T24=$!

# Bounded poll (not a fixed sleep) confirming the holder actually owns
# slot-1 before invoking run_all.sh: under host load the holder's own
# `flock -x` might not land within a fixed 0.2s window, letting the pool
# worker acquire the uncontended slot with no wait and emit no marker --
# a false T24a.
# A non-blocking acquire attempt on the same slot file that FAILS is proof
# the holder holds it. That barrier is now stated once, in
# tests/infra/slot_holder_handshake_lib.sh, together with its self-healing
# `9>>` open and the BROKEN-INFRA BACKSTOP rationale for the poll budget;
# this was the third divergent copy of it (task 6247).
holder_wait_until_held "${LOCK_T24}.slot-1" || true

# Separate stdout/stderr capture files (test_run_all_pool.sh's T22 pattern) -- the assertions
# below need to distinguish which stream the marker lands on.
T24_STDOUT="$TMPDIR_T24/stdout.txt"
T24_STDERR="$TMPDIR_T24/stderr.txt"
t24_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T24" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T24" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=1 \
    REIFY_RUN_ALL_POOL_WAIT=2 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T24" >"$T24_STDOUT" 2>"$T24_STDERR" || t24_rc=$?

kill "$_HOLDER_T24" 2>/dev/null || true
wait "$_HOLDER_T24" 2>/dev/null || true
rm -f "$LOCK_T24" "${LOCK_T24}.slot-1"

if grep -Fq '@@REIFY_CLOCK_STOP@@ reason=test_slot_starvation' "$T24_STDERR"; then
    assert "T24a: stderr contains a live @@REIFY_CLOCK_STOP@@ reason=test_slot_starvation marker" true
else
    assert "T24a: stderr contains a live @@REIFY_CLOCK_STOP@@ reason=test_slot_starvation marker (got stderr: $(sed 's/^/  | /' "$T24_STDERR"))" false
fi

if grep -Fq '@@REIFY_QUOTED_CLOCK_STOP@@' "$T24_STDERR"; then
    assert "T24b: stderr does NOT contain the sanitized @@REIFY_QUOTED_CLOCK_STOP@@ form (marker rode the unsanitized parent stream) (got stderr: $(sed 's/^/  | /' "$T24_STDERR"))" false
else
    assert "T24b: stderr does NOT contain the sanitized @@REIFY_QUOTED_CLOCK_STOP@@ form (marker rode the unsanitized parent stream)" true
fi

if grep -Fq '@@REIFY_CLOCK_STOP@@' "$T24_STDOUT"; then
    assert "T24c: STOP marker is on stderr, NOT stdout (got stdout: $(sed 's/^/  | /' "$T24_STDOUT"))" false
else
    assert "T24c: STOP marker is on stderr, NOT stdout" true
fi

if [[ "$(cat "$T24_STDOUT")" == *"=== Summary: 1 discovered, 0 failed ==="* ]]; then
    assert "T24d: byte-exact Summary line intact (1 discovered, 0 failed)" true
else
    assert "T24d: byte-exact Summary line intact (1 discovered, 0 failed) (got: $(sed 's/^/  | /' "$T24_STDOUT"))" false
fi

assert "T24e: run_all.sh exits 0 (soft-admit past the wait deadline, member passes)" \
    test "$t24_rc" -eq 0

# -- Test 25: partial FAILED/INTERRUPTED marker on outer-timeout SIGTERM (task #5147) --
# The merge-tier outer envelope (verify.sh's run_all.sh add_tool line) wraps
# run_all.sh in `timeout --kill-after=...`. timeout sends SIGTERM first (SIGKILL only after the kill-after
# grace period), so a TERM trap gets a real window to emit a reclassification
# marker before death. Without one, a mid-run SIGTERM leaves no Summary/FAILED
# line and dark-factory's classifier falls through to a tree_sitter_generate_error
# mislabel instead of test_failure. RED sub-case: a fast-failing pool member
# ("boom") plus a pool member ("hang") that is held until the test releases it,
# under REIFY_RUN_ALL_POOL_CONCURRENCY=1 (one member admitted at a time on a
# private lock, so no lock contention -- keeps this test's markers independent
# of Test 24's). The harness waits (bounded, not a fixed sleep) on the run's
# verify event channel for the second member_start: under a bound of 1 that
# means boom's attempt is over, and its failure is on record. It then waits for
# hang's READY announcement, confirming the run is still mid-flight, before
# firing SIGTERM itself -- decoupling the signal's timing from absolute
# wall-clock guesswork under host load -- while the parent is blocked in the
# Phase-1 `wait` for hang, into the new trap. Output is captured to a FILE, not
# `$(...)`: the orphaned hang-worker subshell (reparented on run_all.sh's
# death, still holding an inherited copy of the original pipe's write end until
# the test releases it) would otherwise hold a command-substitution pipe open
# long past run_all.sh's own death. GREEN regression sub-case: an all-pass run
# with NO timeout must stay byte-identical (no INTERRUPTED/(partial), byte-exact
# Summary) -- proves the trap is signal-only and never fires on the normal path.
echo ""
echo "--- Test 25: partial FAILED/INTERRUPTED marker on outer-timeout SIGTERM ---"

# _t25_write_hold_member <script-path> <hold-dir> -- writes an executable member
# that announces READY with its PID (tmp+mv, so READY is never seen empty), then
# stays until the test releases it. <hold-dir>/{ready,release,outcome} are its
# READY/RELEASE/OUTCOME paths. Its 600-iteration wait is only a broken-infra
# backstop and is recorded as `backstop` if it ever ends the hold.
_t25_write_hold_member() {
    local _script="$1" _hold_dir="$2"
    {
        printf '#!/usr/bin/env bash\nset -euo pipefail\n'
        printf 'source %q\n' "$SCRIPT_DIR/slot_holder_handshake_lib.sh"
        printf 'READY=%q\nRELEASE=%q\nOUTCOME=%q\n' \
            "$_hold_dir/ready" "$_hold_dir/release" "$_hold_dir/outcome"
        cat <<'HANGBODY'
echo "$$" > "$READY.tmp" && mv "$READY.tmp" "$READY"
if holder_wait_for_marker "$RELEASE" 600; then echo released > "$OUTCOME"; else echo backstop > "$OUTCOME"; fi
exit 0
HANGBODY
    } > "$_script"
    chmod +x "$_script"
}

# -- RED sub-case: mid-run SIGTERM ---------------------------------------
TMPDIR_T25="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T25")

# Paths the hang member owns: ready (its PID), release (created by this
# test) and outcome (how its hold ended).
T25_HANG_DIR="$TMPDIR_T25/hang"
mkdir -p "$T25_HANG_DIR"

MANIFEST_T25="$TMPDIR_T25/classification.manifest"
cat > "$MANIFEST_T25" <<'EOF'
test_pool_boom.sh pool
test_pool_hang.sh pool
EOF
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T25/test_pool_boom.sh"
chmod +x "$TMPDIR_T25/test_pool_boom.sh"
_t25_write_hold_member "$TMPDIR_T25/test_pool_hang.sh" "$T25_HANG_DIR"

LOCK_T25="$TMPDIR_T25/pool-t25.lock"
T25_OUT="$TMPDIR_T25/out.txt"
T25_CHANNEL="$TMPDIR_T25/events.jsonl"
t25_rc=0

# Launch run_all.sh directly (rather than under a fixed `timeout N`) so
# the SIGTERM can be fired once the run's event channel shows boom's
# attempt is over and hang has announced READY. The bounded wait below
# reacts as soon as the record lands rather than always waiting the full
# window. A background SIGKILL fallback mirrors `timeout`'s -k grace
# period, in case the TERM trap somehow doesn't reap it.
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T25" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T25" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=1 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_VERIFY_EVENT_LOG="$T25_CHANNEL" \
    bash "$RUN_ALL" "$TMPDIR_T25" >"$T25_OUT" 2>&1 &
t25_pid=$!

# Under the pool bound of 1, the second member_start means the first
# member's attempt has closed. hang is held until released, so the closed
# one is boom, and its failure is recorded before SIGTERM. The timeout is a
# broken-infra backstop only: 10s x the load factor (at most 80s), under
# hang's own backstop, 600 x 0.2s = 120s.
source "$LOAD_TOLERANCE_LIB"
t25_wait_secs="$(load_tolerant_attempts 10)"
if python3 -I "$VERIFY_EVENTS" wait "$T25_CHANNEL" --event member_start --where attempt=1 --count 2 --timeout "$t25_wait_secs"; then t25_both_started=1; else t25_both_started=0; fi

# SIGTERM must land on a run still mid-flight: wait for hang's READY
# rather than assuming it from timing.
if holder_wait_for_marker "$T25_HANG_DIR/ready"; then t25_hang_started=1; else t25_hang_started=0; fi
kill -TERM "$t25_pid" 2>/dev/null || true
# Same main-shell kill -0 backstop as T25s below, and for the same reason: a
# `( sleep; kill ) &` helper TERMed straight after its fork still runs this
# script's EXIT trap and wipes the fixtures before the assertions read them.
t25_budget="$(load_tolerant_attempts 25)"
t25_polls=0
while kill -0 "$t25_pid" 2>/dev/null && [ "$t25_polls" -lt "$t25_budget" ]; do
    sleep 0.2
    t25_polls=$((t25_polls + 1))
done
if kill -0 "$t25_pid" 2>/dev/null; then kill -KILL "$t25_pid" 2>/dev/null || true; fi
wait "$t25_pid" 2>/dev/null || t25_rc=$?

# End the orphaned hang member now rather than leaving it to its backstop.
t25_hang_pid="$(cat "$T25_HANG_DIR/ready" 2>/dev/null || true)"
if [ -n "$t25_hang_pid" ]; then
    holder_release "$T25_HANG_DIR/release" "$t25_hang_pid" || true
else
    touch "$T25_HANG_DIR/release"
fi

if grep -q 'INTERRUPTED' "$T25_OUT"; then
    assert "T25a: mid-run SIGTERM output contains an INTERRUPTED summary line" true
else
    assert "T25a: mid-run SIGTERM output contains an INTERRUPTED summary line (got: $(sed 's/^/  | /' "$T25_OUT"))" false
fi

if grep -Eq '^FAILED .*\(partial\)' "$T25_OUT"; then
    assert "T25b: mid-run SIGTERM output has a '^FAILED ... (partial)' classifier line" true
else
    assert "T25b: mid-run SIGTERM output has a '^FAILED ... (partial)' classifier line (got: $(sed 's/^/  | /' "$T25_OUT"))" false
fi

if grep -Eq '^FAILED .*test_pool_boom\.sh.*\(partial\)' "$T25_OUT"; then
    assert "T25c: the partial FAILED line names test_pool_boom.sh" true
else
    assert "T25c: the partial FAILED line names test_pool_boom.sh (got: $(sed 's/^/  | /' "$T25_OUT"))" false
fi

# 25p: the member still running when TERM lands is named, and ONLY it: the exact
# whole line proves it is hang, whose attempt was in flight, and not boom, whose
# attempt had ended (boom is already on the FAILED lines above).
if grep -qxF '=== IN-FLIGHT/HUNG: test_pool_hang.sh ===' "$T25_OUT"; then
    assert "T25p: the mid-run SIGTERM output names the member still running: '=== IN-FLIGHT/HUNG: test_pool_hang.sh ==='" true
else
    assert "T25p: the mid-run SIGTERM output names the member still running: '=== IN-FLIGHT/HUNG: test_pool_hang.sh ===' (got: $(sed 's/^/  | /' "$T25_OUT"))" false
fi

# 25q: the in-flight line comes before both classifier lines, so it never shifts
# a line dark-factory's `^FAILED\s` attribution reads. A missing line is a failure.
t25q_inflight_line="$(grep -n -m1 -F '=== IN-FLIGHT/HUNG:' "$T25_OUT" | cut -d: -f1)" || t25q_inflight_line=""
t25q_banner_line="$(grep -n -m1 -E '^=== FAILED: .*\(partial\) ===$' "$T25_OUT" | cut -d: -f1)" || t25q_banner_line=""
t25q_failed_line="$(grep -n -m1 -E '^FAILED .*\(partial\)$' "$T25_OUT" | cut -d: -f1)" || t25q_failed_line=""
if [ -n "$t25q_inflight_line" ] && [ -n "$t25q_banner_line" ] && [ -n "$t25q_failed_line" ] \
    && [ "$t25q_inflight_line" -lt "$t25q_banner_line" ] && [ "$t25q_inflight_line" -lt "$t25q_failed_line" ]; then
    assert "T25q: the IN-FLIGHT/HUNG line precedes both '(partial)' FAILED lines" true
else
    assert "T25q: the IN-FLIGHT/HUNG line precedes both '(partial)' FAILED lines (IN-FLIGHT/HUNG at line '${t25q_inflight_line}', FAILED banner at '${t25q_banner_line}', FAILED at '${t25q_failed_line}'; got: $(sed 's/^/  | /' "$T25_OUT"))" false
fi

# 25i: the channel closes the interrupted run with the same names T25c reads
# off the text line. A list field matches by its JSON spelling.
t25i_closes="$(events_count "$T25_CHANNEL" run_finish interrupted=true 'failed=["test_pool_boom.sh"]')" || t25i_closes=reader-failed
assert "T25i: the event channel closes the interrupted run with failed=[test_pool_boom.sh] (got $t25i_closes matching run_finish records)" \
    test "$t25i_closes" = 1

assert "T25d: run_all.sh did NOT exit 0 (interrupted mid-run)" \
    test "$t25_rc" -ne 0

assert "T25 control: both pool members had started under a pool bound of 1 before SIGTERM fired (two member_start records) -- boom's attempt was over" \
    test "$t25_both_started" -eq 1

assert "T25 control: the hang member had started before SIGTERM fired (READY observed) -- the signal landed on a run still mid-flight" \
    test "$t25_hang_started" -eq 1

t25_hang_outcome="$(cat "$T25_HANG_DIR/outcome" 2>/dev/null || true)"
if [ "$t25_hang_outcome" = released ]; then
    assert "T25 control: the hang member held until the test released it (outcome: released), not until its own backstop" true
else
    assert "T25 control: the hang member held until the test released it (outcome: ${t25_hang_outcome:-none}), not until its own backstop" false
fi

# -- GREEN regression sub-case: normal (untouched) path stays byte-identical --
TMPDIR_T25B="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T25B")

MANIFEST_T25B="$TMPDIR_T25B/classification.manifest"
printf 'test_pool_1.sh pool\n' > "$MANIFEST_T25B"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T25B/test_pool_1.sh"
chmod +x "$TMPDIR_T25B/test_pool_1.sh"

t25b_rc=0
t25b_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T25B" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T25B/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_VERIFY_EVENT_LOG="$TMPDIR_T25B/events.jsonl" \
    bash "$RUN_ALL" "$TMPDIR_T25B" 2>&1)" || t25b_rc=$?

if [[ "$t25b_out" == *"=== Summary: 1 discovered, 0 failed ==="* ]]; then
    assert "T25e: GREEN regression -- byte-exact Summary line on the normal (untouched) path" true
else
    assert "T25e: GREEN regression -- byte-exact Summary line on the normal (untouched) path (got: $t25b_out)" false
fi

if [[ "$t25b_out" != *"INTERRUPTED"* ]]; then
    assert "T25f: GREEN regression -- normal path emits no INTERRUPTED marker" true
else
    assert "T25f: GREEN regression -- normal path emits no INTERRUPTED marker (got: $t25b_out)" false
fi

if [[ "$t25b_out" != *"(partial)"* ]]; then
    assert "T25g: GREEN regression -- normal path emits no (partial) marker" true
else
    assert "T25g: GREEN regression -- normal path emits no (partial) marker (got: $t25b_out)" false
fi

if [[ "$t25b_out" != *"IN-FLIGHT/HUNG"* ]]; then
    assert "T25r: GREEN regression -- normal path emits no IN-FLIGHT/HUNG line" true
else
    assert "T25r: GREEN regression -- normal path emits no IN-FLIGHT/HUNG line (got: $t25b_out)" false
fi

assert "T25h: GREEN regression -- normal path exits 0" \
    test "$t25b_rc" -eq 0

# 25j/25k: the same normal run, read from its own channel. 25j shows the member
# really ran and passed; 25k is the channel twin of 25f -- the trap never fired.
t25j_passes="$(events_count "$TMPDIR_T25B/events.jsonl" member_finish member=test_pool_1.sh verdict=PASS)" || t25j_passes=reader-failed
assert "T25j: GREEN regression -- the event channel records exactly one PASS member_finish for test_pool_1.sh (got $t25j_passes)" \
    test "$t25j_passes" = 1

t25k_clean_ends="$(events_count "$TMPDIR_T25B/events.jsonl" run_finish interrupted=false)" || t25k_clean_ends=reader-failed
assert "T25k: GREEN regression -- the event channel records exactly one run_finish, not interrupted (got $t25k_clean_ends)" \
    test "$t25k_clean_ends" = 1

# -- Test 25 (continued): the same markers when SIGTERM lands during a
# CAPTURE-mode serial member (task 9412) -----------------------------------
# The TERM trap runs in the main shell, and so does a Phase-2 serial member:
# `_ra_run_member` capture mode redirects fd 1/2 to the member's out file for
# the whole spawn. Bash defers the trap until the foreground member exits and
# then runs it INSIDE that still-active redirect, so a handler that writes to
# plain fd 1 puts its markers in the member's capture file and the verify
# stream shows no Summary/FAILED line at all. The pool-phase sub-case above
# cannot see this: there the parent is blocked in the `wait` builtin with fd 1
# untouched. stdout and stderr go to SEPARATE files, so "on run_all's own
# stdout" is asserted literally.
echo ""
echo "--- Test 25 (continued): partial FAILED/INTERRUPTED marker reaches run_all's own stdout when SIGTERM lands during a capture-mode serial member ---"

TMPDIR_T25S="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T25S")

T25S_HANG_DIR="$TMPDIR_T25S/hang"
mkdir -p "$T25S_HANG_DIR"
# TMPDIR points at a test-owned dir: T25t reads it, to confirm run_all.sh leaves
# nothing behind in it when the deferred TERM trap ends the run.
mkdir "$TMPDIR_T25S/tmp"

MANIFEST_T25S="$TMPDIR_T25S/classification.manifest"
cat > "$MANIFEST_T25S" <<'EOF'
test_pool_boom.sh pool
test_serial_hang.sh intra-run-serial
EOF
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T25S/test_pool_boom.sh"
chmod +x "$TMPDIR_T25S/test_pool_boom.sh"
_t25_write_hold_member "$TMPDIR_T25S/test_serial_hang.sh" "$T25S_HANG_DIR"

T25S_OUT="$TMPDIR_T25S/stdout.txt"
T25S_ERR="$TMPDIR_T25S/stderr.txt"
T25S_CHANNEL="$TMPDIR_T25S/events.jsonl"
t25s_rc=0

env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY \
    -u REIFY_RUN_ALL_CONTENT_SKIP -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T25S" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T25S/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_VERIFY_EVENT_LOG="$T25S_CHANNEL" \
    TMPDIR="$TMPDIR_T25S/tmp" \
    bash "$RUN_ALL" "$TMPDIR_T25S" >"$T25S_OUT" 2>"$T25S_ERR" &
t25s_pid=$!

# Phase 2 starts only after the Phase-1 join, so the capture-mode member_start
# means boom's rc=1 is already on record. The timeout is a broken-infra
# backstop only: 10s x the load factor, under the hold member's own backstop.
t25s_wait_secs="$(load_tolerant_attempts 10)"
if python3 -I "$VERIFY_EVENTS" wait "$T25S_CHANNEL" --event member_start --where member=test_serial_hang.sh --where mode=capture --where attempt=1 --timeout "$t25s_wait_secs"; then t25s_serial_started=1; else t25s_serial_started=0; fi
if holder_wait_for_marker "$T25S_HANG_DIR/ready"; then t25s_hang_started=1; else t25s_hang_started=0; fi

# The member is the foreground child, so this TERM stays pending until the
# release below ends the member; the deferred trap then fires inside the
# capture redirect.
kill -TERM "$t25s_pid" 2>/dev/null || true
t25s_hang_pid="$(cat "$T25S_HANG_DIR/ready" 2>/dev/null || true)"
if [ -n "$t25s_hang_pid" ]; then
    holder_release "$T25S_HANG_DIR/release" "$t25s_hang_pid" || true
else
    touch "$T25S_HANG_DIR/release"
fi
# run_all must now die of its re-raised SIGTERM: wait for that, and SIGKILL it
# only if a broken run_all outlives the load-scaled backstop. No `( sleep; kill )
# &` helper here: killed straight after its fork (run_all is usually dead by
# now), such a subshell still runs this script's EXIT trap and wipes the
# fixtures before the assertions read them.
t25s_budget="$(load_tolerant_attempts 25)"
t25s_polls=0
while kill -0 "$t25s_pid" 2>/dev/null && [ "$t25s_polls" -lt "$t25s_budget" ]; do
    sleep 0.2
    t25s_polls=$((t25s_polls + 1))
done
if kill -0 "$t25s_pid" 2>/dev/null; then kill -KILL "$t25s_pid" 2>/dev/null || true; fi
wait "$t25s_pid" 2>/dev/null || t25s_rc=$?

t25s_dump="stdout: $(sed 's/^/  | /' "$T25S_OUT" 2>&1) stderr: $(sed 's/^/  | /' "$T25S_ERR" 2>&1)" || true

if grep -qxF '=== Summary: INTERRUPTED (outer timeout; partial results) ===' "$T25S_OUT"; then
    assert "T25l: SIGTERM during a capture-mode serial member puts the INTERRUPTED summary line on run_all's own stdout" true
else
    assert "T25l: SIGTERM during a capture-mode serial member puts the INTERRUPTED summary line on run_all's own stdout (got: $t25s_dump)" false
fi

if grep -Eq '^FAILED .*test_pool_boom\.sh.*\(partial\)$' "$T25S_OUT"; then
    assert "T25m: SIGTERM during a capture-mode serial member puts the '^FAILED ... test_pool_boom.sh ... (partial)' classifier line on run_all's own stdout" true
else
    assert "T25m: SIGTERM during a capture-mode serial member puts the '^FAILED ... test_pool_boom.sh ... (partial)' classifier line on run_all's own stdout (got: $t25s_dump)" false
fi

if grep -Eq '^=== FAILED: .*test_pool_boom\.sh.* \(partial\) ===$' "$T25S_OUT"; then
    assert "T25n: SIGTERM during a capture-mode serial member puts the '=== FAILED: ... test_pool_boom.sh ... (partial) ===' line on run_all's own stdout" true
else
    assert "T25n: SIGTERM during a capture-mode serial member puts the '=== FAILED: ... test_pool_boom.sh ... (partial) ===' line on run_all's own stdout (got: $t25s_dump)" false
fi

assert "T25o: run_all.sh exits 143 (the handler re-raises SIGTERM) after a SIGTERM during a capture-mode serial member (got rc $t25s_rc)" \
    test "$t25s_rc" -eq 143

# 25s: the capture-mode member the deferred trap cut short is named, on
# run_all's own stdout (not in the member's capture file).
if grep -qxF '=== IN-FLIGHT/HUNG: test_serial_hang.sh ===' "$T25S_OUT"; then
    assert "T25s: SIGTERM during a capture-mode serial member names it on run_all's own stdout: '=== IN-FLIGHT/HUNG: test_serial_hang.sh ==='" true
else
    assert "T25s: SIGTERM during a capture-mode serial member names it on run_all's own stdout: '=== IN-FLIGHT/HUNG: test_serial_hang.sh ===' (got: $t25s_dump)" false
fi

# 25t: run_all.sh removes its own scratch before it dies of the re-raised TERM.
# The deferred trap runs only after the member, and the removal of that member's
# private TMPDIR, has finished, so the test-owned TMPDIR must hold no entry.
if [ -z "$(find "$TMPDIR_T25S/tmp" -mindepth 1 -print -quit 2>/dev/null)" ]; then
    assert "T25t: the test-owned TMPDIR holds no entry after run_all.sh dies of SIGTERM during a capture-mode serial member" true
else
    assert "T25t: the test-owned TMPDIR holds no entry after run_all.sh dies of SIGTERM during a capture-mode serial member (left: $(ls -A "$TMPDIR_T25S/tmp" 2>&1 | tr '\n' ' '))" false
fi

assert "T25 (continued) control: the capture-mode member_start record for test_serial_hang.sh was observed before SIGTERM fired -- boom's Phase-1 failure was already on record" \
    test "$t25s_serial_started" -eq 1

assert "T25 (continued) control: the serial hang member had started (READY observed) before SIGTERM fired -- the signal landed on a run still mid-member" \
    test "$t25s_hang_started" -eq 1

t25s_hang_outcome="$(cat "$T25S_HANG_DIR/outcome" 2>/dev/null || true)"
if [ "$t25s_hang_outcome" = released ]; then
    assert "T25 (continued) control: the serial hang member held until the test released it (outcome: released), not until its own backstop" true
else
    assert "T25 (continued) control: the serial hang member held until the test released it (outcome: ${t25s_hang_outcome:-none}), not until its own backstop" false
fi

# -- Test 25 (continued): the legacy serial branch names its in-flight member
# and leaves TMPDIR empty on SIGTERM (task 9414) ------------------------------
# The legacy branch (REIFY_RUN_ALL_POOL_DISABLE=1) keeps its out and rc files
# in a name-keyed serial workdir, not the pool's index-keyed one, and the member
# is the foreground stream pipeline. As in the capture-mode sub-case above, the
# TERM stays pending until the member exits; the deferred trap then runs inside
# _ra_run_member, before the rc file is written, so the member is still in
# flight and must be named. The trap removes the serial workdir before it
# re-raises, so the test-owned TMPDIR must hold nothing afterwards.
echo ""
echo "--- Test 25 (continued): the legacy serial branch names its in-flight member and leaves TMPDIR empty on SIGTERM ---"

TMPDIR_T25L="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T25L")

T25L_HANG_DIR="$TMPDIR_T25L/hang"
mkdir -p "$T25L_HANG_DIR"
mkdir "$TMPDIR_T25L/tmp"

MANIFEST_T25L="$TMPDIR_T25L/classification.manifest"
printf 'test_legacy_hang.sh pool\n' > "$MANIFEST_T25L"
_t25_write_hold_member "$TMPDIR_T25L/test_legacy_hang.sh" "$T25L_HANG_DIR"

T25L_OUT="$TMPDIR_T25L/stdout.txt"
T25L_ERR="$TMPDIR_T25L/stderr.txt"
t25l_rc=0

env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY \
    -u REIFY_RUN_ALL_CONTENT_SKIP -u REIFY_RUN_ALL_SKIP_STATE \
    REIFY_RUN_ALL_POOL_DISABLE=1 \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T25L" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T25L/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_VERIFY_EVENT_LOG="$TMPDIR_T25L/events.jsonl" \
    TMPDIR="$TMPDIR_T25L/tmp" \
    bash "$RUN_ALL" "$TMPDIR_T25L" >"$T25L_OUT" 2>"$T25L_ERR" &
t25l_pid=$!

if holder_wait_for_marker "$T25L_HANG_DIR/ready"; then t25l_hang_started=1; else t25l_hang_started=0; fi

# The member is the foreground child, so this TERM stays pending until the
# release below ends the member.
kill -TERM "$t25l_pid" 2>/dev/null || true
t25l_hang_pid="$(cat "$T25L_HANG_DIR/ready" 2>/dev/null || true)"
if [ -n "$t25l_hang_pid" ]; then
    holder_release "$T25L_HANG_DIR/release" "$t25l_hang_pid" || true
else
    touch "$T25L_HANG_DIR/release"
fi
# Same wait as above: run_all must die of its re-raised SIGTERM, with a
# load-scaled SIGKILL backstop and no `( sleep; kill ) &` helper.
t25l_budget="$(load_tolerant_attempts 25)"
t25l_polls=0
while kill -0 "$t25l_pid" 2>/dev/null && [ "$t25l_polls" -lt "$t25l_budget" ]; do
    sleep 0.2
    t25l_polls=$((t25l_polls + 1))
done
if kill -0 "$t25l_pid" 2>/dev/null; then kill -KILL "$t25l_pid" 2>/dev/null || true; fi
wait "$t25l_pid" 2>/dev/null || t25l_rc=$?

t25l_dump="stdout: $(sed 's/^/  | /' "$T25L_OUT" 2>&1) stderr: $(sed 's/^/  | /' "$T25L_ERR" 2>&1)" || true

if grep -qxF '=== IN-FLIGHT/HUNG: test_legacy_hang.sh ===' "$T25L_OUT"; then
    assert "T25u: SIGTERM in the legacy serial branch names the member still running: '=== IN-FLIGHT/HUNG: test_legacy_hang.sh ==='" true
else
    assert "T25u: SIGTERM in the legacy serial branch names the member still running: '=== IN-FLIGHT/HUNG: test_legacy_hang.sh ===' (got: $t25l_dump)" false
fi

if [ -z "$(find "$TMPDIR_T25L/tmp" -mindepth 1 -print -quit 2>/dev/null)" ]; then
    assert "T25v: the test-owned TMPDIR holds no entry after run_all.sh dies of SIGTERM in the legacy serial branch" true
else
    assert "T25v: the test-owned TMPDIR holds no entry after run_all.sh dies of SIGTERM in the legacy serial branch (left: $(ls -A "$TMPDIR_T25L/tmp" 2>&1 | tr '\n' ' '))" false
fi

assert "T25w: run_all.sh exits 143 (the handler re-raises SIGTERM) after a SIGTERM in the legacy serial branch (got rc $t25l_rc)" \
    test "$t25l_rc" -eq 143

assert "T25 (legacy serial) control: the hang member had started (READY observed) before SIGTERM fired -- the signal landed on a run still mid-member" \
    test "$t25l_hang_started" -eq 1

t25l_hang_outcome="$(cat "$T25L_HANG_DIR/outcome" 2>/dev/null || true)"
if [ "$t25l_hang_outcome" = released ]; then
    assert "T25 (legacy serial) control: the hang member held until the test released it (outcome: released), not until its own backstop" true
else
    assert "T25 (legacy serial) control: the hang member held until the test released it (outcome: ${t25l_hang_outcome:-none}), not until its own backstop" false
fi

# -- Test 25 (continued): a pool worker still queued for its slot is not in
# flight (task 9414) ---------------------------------------------------------
# Two claims about the IN-FLIGHT/HUNG line that every sub-case above leaves
# open, because each of them has a member running when the TERM lands:
#   - the line is printed only when some member is in flight (an empty one
#     would read `=== IN-FLIGHT/HUNG:  ===`, a line naming nothing);
#   - a pool worker still waiting in slot_acquire has not started, so it is
#     not named.
# The pool bound is 1 and the test itself holds the only slot, so the sole
# worker is queued behind it. Its first failed acquire emits the live
# clock-stop marker on run_all's stderr, which is the observable fact that the
# worker is queued; the TERM is sent only after that. The holder is released
# only after run_all is dead and its stdout has been read, so the worker can
# never be admitted ahead of the TERM.
echo ""
echo "--- Test 25 (continued): SIGTERM while the only pool worker is queued for its slot names no member ---"

# _t25_wait_for_text <file> <text> -- returns 0 once <file> contains the fixed
# string <text>. The load-scaled budget is a broken-infra backstop, not a timing
# assertion: reaching it means the text never came.
_t25_wait_for_text() {
    local _file="$1" _text="$2" _polls=0 _budget
    _budget="$(load_tolerant_attempts 100)"
    while [ "$_polls" -lt "$_budget" ]; do
        if grep -qF -- "$_text" "$_file" 2>/dev/null; then
            return 0
        fi
        sleep 0.2
        _polls=$((_polls + 1))
    done
    return 1
}

TMPDIR_T25Q="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T25Q")

MANIFEST_T25Q="$TMPDIR_T25Q/classification.manifest"
printf 'test_queued.sh pool\n' > "$MANIFEST_T25Q"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T25Q/test_queued.sh"
chmod +x "$TMPDIR_T25Q/test_queued.sh"

LOCK_T25Q="$TMPDIR_T25Q/pool.lock"
T25Q_OUT="$TMPDIR_T25Q/stdout.txt"
T25Q_ERR="$TMPDIR_T25Q/stderr.txt"
t25q_rc=0

t25q_holder_pid="$(holder_spawn_gated "${LOCK_T25Q}.slot-1" "$TMPDIR_T25Q/holder.ready" "$TMPDIR_T25Q/holder.release")"
if holder_wait_until_held "${LOCK_T25Q}.slot-1"; then t25q_slot_held=1; else t25q_slot_held=0; fi

env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY \
    -u REIFY_RUN_ALL_CONTENT_SKIP -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T25Q" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T25Q" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=1 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T25Q" >"$T25Q_OUT" 2>"$T25Q_ERR" &
t25q_pid=$!

if _t25_wait_for_text "$T25Q_ERR" '@@REIFY_CLOCK_STOP@@ reason=test_slot_starvation'; then t25q_queued=1; else t25q_queued=0; fi

# run_all's main shell is blocked in the Phase-1 `wait`, so the trap runs at once.
kill -TERM "$t25q_pid" 2>/dev/null || true
t25q_budget="$(load_tolerant_attempts 25)"
t25q_polls=0
while kill -0 "$t25q_pid" 2>/dev/null && [ "$t25q_polls" -lt "$t25q_budget" ]; do
    sleep 0.2
    t25q_polls=$((t25q_polls + 1))
done
if kill -0 "$t25q_pid" 2>/dev/null; then kill -KILL "$t25q_pid" 2>/dev/null || true; fi
wait "$t25q_pid" 2>/dev/null || t25q_rc=$?

# Read run_all's stdout before the holder lets the orphaned worker through.
t25q_stdout="$(cat "$T25Q_OUT" 2>&1)" || true
t25q_dump="stdout: $(sed 's/^/  | /' <<<"$t25q_stdout") stderr: $(sed 's/^/  | /' "$T25Q_ERR" 2>&1)" || true
holder_release "$TMPDIR_T25Q/holder.release" "$t25q_holder_pid" || true

if [[ "$t25q_stdout" == *'IN-FLIGHT/HUNG'* ]]; then
    assert "T25x: SIGTERM while the only pool worker is queued for its slot prints no IN-FLIGHT/HUNG line (got: $t25q_dump)" false
else
    assert "T25x: SIGTERM while the only pool worker is queued for its slot prints no IN-FLIGHT/HUNG line" true
fi

if grep -qxF 'FAILED (partial)' <<<"$t25q_stdout"; then
    assert "T25y: SIGTERM while the only pool worker is queued for its slot still prints the 'FAILED (partial)' classifier line" true
else
    assert "T25y: SIGTERM while the only pool worker is queued for its slot still prints the 'FAILED (partial)' classifier line (got: $t25q_dump)" false
fi

assert "T25z: run_all.sh exits 143 (the handler re-raises SIGTERM) after a SIGTERM while the only pool worker is queued for its slot (got rc $t25q_rc)" \
    test "$t25q_rc" -eq 143

assert "T25 (queued worker) control: the test held the only pool slot before run_all.sh started" \
    test "$t25q_slot_held" -eq 1

assert "T25 (queued worker) control: the worker's live clock-stop marker was observed before SIGTERM fired -- the signal landed on a worker queued in slot_acquire" \
    test "$t25q_queued" -eq 1

# -- Test 26: INTERRUPTED-worktree marker (task #5261, PRD merge-gate-health.md W4e) --
# Proves run_all.sh detects its OWN worktree (INFRA_DIR) being removed out
# from under it mid-run -- e.g. the _merge-verify worktree gutted by a
# restart -- and reclassifies that as ONE line-anchored
# `=== INTERRUPTED (worktree removed) ===` marker + a distinct exit code
# (99), instead of letting Phase 2/2.5/3 emit N per-member
# "No such file or directory" (rc 127) failures that dark-factory would
# otherwise misclassify as N genuine test_failure results. The self-check is
# only "armed" when INFRA_DIR held a `run_all.sh` sentinel at startup --
# every fixture below deliberately plants a dummy `run_all.sh` file in its
# temp INFRA_DIR to arm it (a real merge-tier invocation runs `bash
# run_all.sh` with no arg, so INFRA_DIR == SCRIPT_DIR naturally satisfies
# this). `run_all.sh` never matches the `test_*.sh` discovery glob, so
# planting the sentinel is inert to discovery/partition/Summary counts.
echo ""
echo "--- Test 26: INTERRUPTED-worktree marker ---"

# -- 26a: POOL path -- the sole pool member nukes its own INFRA_DIR ------
# Deterministic (no wall-clock/race): with exactly one pool member, the
# Phase-1 `wait` join always completes only after this member (and its
# rm -rf) has finished, so the post-join self-check fires reliably.
TMPDIR_T26A="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T26A")
touch "$TMPDIR_T26A/run_all.sh"

MANIFEST_T26A="$TMPDIR_T26A/classification.manifest"
printf 'test_nuke_pool.sh pool\n' > "$MANIFEST_T26A"
cat > "$TMPDIR_T26A/test_nuke_pool.sh" <<'MOCKBODY'
#!/usr/bin/env bash
rm -rf "$NUKE_DIR"
exit 0
MOCKBODY
chmod +x "$TMPDIR_T26A/test_nuke_pool.sh"

t26a_rc=0
t26a_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T26A" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T26A/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    NUKE_DIR="$TMPDIR_T26A" \
    bash "$RUN_ALL" "$TMPDIR_T26A" 2>&1)" || t26a_rc=$?

if grep -qE '^=== INTERRUPTED \(worktree removed\) ===$' <<<"$t26a_out"; then
    assert "T26a: POOL path -- worktree removal emits the line-anchored INTERRUPTED marker" true
else
    assert "T26a: POOL path -- worktree removal emits the line-anchored INTERRUPTED marker (got: $t26a_out)" false
fi

assert "T26a: POOL path -- worktree removal exits 99" \
    test "$t26a_rc" -eq 99

# -- 26b: LEGACY path (REIFY_RUN_ALL_POOL_DISABLE=1) -- first of two
# members nukes INFRA_DIR; the between-members top-of-loop check must
# catch it before the second member's `[ -f ]` discovery guard would
# otherwise silently `continue` right past it (a silent false success,
# not even a 127) ---------------------------------------------------
TMPDIR_T26B="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T26B")
touch "$TMPDIR_T26B/run_all.sh"

cat > "$TMPDIR_T26B/test_a_nuke.sh" <<'MOCKBODY'
#!/usr/bin/env bash
rm -rf "$NUKE_DIR"
exit 0
MOCKBODY
chmod +x "$TMPDIR_T26B/test_a_nuke.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T26B/test_b_second.sh"
chmod +x "$TMPDIR_T26B/test_b_second.sh"

t26b_rc=0
t26b_out="$(REIFY_RUN_ALL_POOL_DISABLE=1 \
    NUKE_DIR="$TMPDIR_T26B" \
    bash "$RUN_ALL" "$TMPDIR_T26B" 2>&1)" || t26b_rc=$?

if grep -qE '^=== INTERRUPTED \(worktree removed\) ===$' <<<"$t26b_out"; then
    assert "T26b: LEGACY path -- worktree removal between members emits the INTERRUPTED marker" true
else
    assert "T26b: LEGACY path -- worktree removal between members emits the INTERRUPTED marker (got: $t26b_out)" false
fi

assert "T26b: LEGACY path -- worktree removal exits 99" \
    test "$t26b_rc" -eq 99

# -- 26c: GREEN regression -- armed sentinel present but NEVER nuked must
# never false-fire: no INTERRUPTED marker, exit 0, byte-exact Summary --
TMPDIR_T26C="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T26C")
touch "$TMPDIR_T26C/run_all.sh"

MANIFEST_T26C="$TMPDIR_T26C/classification.manifest"
printf 'test_pool_ok.sh pool\n' > "$MANIFEST_T26C"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T26C/test_pool_ok.sh"
chmod +x "$TMPDIR_T26C/test_pool_ok.sh"

t26c_rc=0
t26c_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T26C" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T26C/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T26C" 2>&1)" || t26c_rc=$?

if [[ "$t26c_out" != *"INTERRUPTED"* ]]; then
    assert "T26c: GREEN regression -- armed-but-intact run emits no INTERRUPTED marker" true
else
    assert "T26c: GREEN regression -- armed-but-intact run emits no INTERRUPTED marker (got: $t26c_out)" false
fi

if [[ "$t26c_out" == *"=== Summary: 1 discovered, 0 failed ==="* ]]; then
    assert "T26c: GREEN regression -- byte-exact Summary line when armed but intact" true
else
    assert "T26c: GREEN regression -- byte-exact Summary line when armed but intact (got: $t26c_out)" false
fi

assert "T26c: GREEN regression -- armed-but-intact run exits 0" \
    test "$t26c_rc" -eq 0

# -- 26d/26e: --scope host-infra and member-subset -- the same two-member nuke
# as 26b. The per-member check must fire BEFORE the second member is spawned:
# no header for it, no rc-127 FAIL, just the marker. 26d keeps its manifest and
# Lane-X lock OUTSIDE the nuked dir, so only the members' dir disappears.
_mk_t26_nuke_fixture() {  # <dir>
    touch "$1/run_all.sh"
    cat > "$1/test_a_nuke.sh" <<'MOCKBODY'
#!/usr/bin/env bash
rm -rf "$NUKE_DIR"
exit 0
MOCKBODY
    chmod +x "$1/test_a_nuke.sh"
    printf '#!/usr/bin/env bash\nexit 0\n' > "$1/test_b_second.sh"
    chmod +x "$1/test_b_second.sh"
}

TMPDIR_T26D="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T26D")
T26D_INFRA="$TMPDIR_T26D/infra"
mkdir "$T26D_INFRA"
_mk_t26_nuke_fixture "$T26D_INFRA"
MANIFEST_T26D="$TMPDIR_T26D/classification.manifest"
printf 'test_a_nuke.sh host-exclusive\ntest_b_second.sh host-exclusive\n' > "$MANIFEST_T26D"
LOCK_T26D="$TMPDIR_T26D/lane-x.lock"

t26d_rc=0
t26d_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_MEMBER_SUBSET \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T26D" \
    REIFY_LANE_X_FLOCK_LOCK="$LOCK_T26D" \
    NUKE_DIR="$T26D_INFRA" \
    bash "$RUN_ALL" --scope host-infra "$T26D_INFRA" 2>&1)" || t26d_rc=$?
rm -f "$LOCK_T26D" "${LOCK_T26D}.slot-1"

TMPDIR_T26E="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T26E")
_mk_t26_nuke_fixture "$TMPDIR_T26E"

t26e_rc=0
t26e_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    -u REIFY_RUN_ALL_SUBSET_COUNT_ONLY -u REIFY_RUN_ALL_CONTENT_SKIP \
    -u REIFY_RUN_ALL_SKIP_STATE -u REIFY_RUN_ALL_POOL_DISABLE \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_a_nuke.sh test_b_second.sh" \
    NUKE_DIR="$TMPDIR_T26E" \
    bash "$RUN_ALL" "$TMPDIR_T26E" 2>&1)" || t26e_rc=$?

for _t26_leg in d e; do
    case "$_t26_leg" in
        d) _t26_out="$t26d_out"; _t26_rc="$t26d_rc"; _t26_branch="HOST-INFRA" ;;
        e) _t26_out="$t26e_out"; _t26_rc="$t26e_rc"; _t26_branch="SUBSET" ;;
    esac
    _t26_markers="$(grep -cE '^=== INTERRUPTED \(worktree removed\) ===$' <<<"$_t26_out")" || true
    assert "T26$_t26_leg: $_t26_branch path -- worktree removal between members emits the INTERRUPTED marker once (got $_t26_markers)" \
        test "$_t26_markers" -eq 1
    assert "T26$_t26_leg: $_t26_branch path -- worktree removal exits 99 (got $_t26_rc)" \
        test "$_t26_rc" -eq 99
    _t26_second="$(grep -cF -- '--- Running: test_b_second.sh ---' <<<"$_t26_out")" || true
    assert "T26$_t26_leg: $_t26_branch path -- the per-member check fires before the second member is spawned (second-member headers: $_t26_second)" \
        test "$_t26_second" -eq 0
done

# -- Test 27: Phase-2.5 serial-retry + FLAKY ledger extended to
# intra-run-serial members (task #5261, PRD merge-gate-health.md W5b) ----------
# Phase 2.5 previously retried ONLY `pool`-bucket members, so an
# intra-run-serial member (e.g. test_verify_semaphore_e2e.sh) that
# transiently failed could never be exonerated as flaky -- it went straight
# to failed_names/^FAILED. Proves retry now also covers intra-run-serial
# members (same-mode serial re-run -- cheap and sound, they already ran
# serially in Phase 2), while a deterministic fail-twice member still fails
# the run (but IS still retried, proving the loop actually covers it), and
# retry stays scoped to pool UNION intra-run-serial only -- a host-exclusive
# member (real burn/cgroup/reflink work, non-hermetic) is deliberately NOT
# retried.
echo ""
echo "--- Test 27: intra-run-serial serial-retry + FLAKY ledger ---"

# Each sub-case below gets its OWN temp INFRA_DIR (TMPDIR_T27A/B/D, mirroring
# Test 23's per-sub-case isolation) -- discovery is a filesystem glob over
# test_*.sh in INFRA_DIR, INDEPENDENT of which names a given injected
# manifest declares, so sharing one dir across sub-cases with different
# intended member sets would let an earlier sub-case's leftover mock get
# silently rediscovered (and UNCLASSIFIED-serial) by a later sub-case.

# -- 27a: FLAKY direction -- Test 18a's tmpfile-counter mock (fails
# invocation 1, passes invocation 2+), but declared intra-run-serial ---
TMPDIR_T27A="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T27A")

MANIFEST_T27A="$TMPDIR_T27A/classification-flaky-serial.manifest"
printf 'test_flaky_serial.sh intra-run-serial\n' > "$MANIFEST_T27A"

cat > "$TMPDIR_T27A/test_flaky_serial.sh" <<'MOCKBODY'
#!/usr/bin/env bash
set -euo pipefail
counter_file="$FLAKY_SERIAL_COUNTER_FILE"
count=$(( $(cat "$counter_file" 2>/dev/null || echo 0) + 1 ))
echo "$count" > "$counter_file"
echo "test_flaky_serial.sh invocation $count"
if [ "$count" -eq 1 ]; then
    exit 1
else
    exit 0
fi
MOCKBODY
chmod +x "$TMPDIR_T27A/test_flaky_serial.sh"

t27a_rc=0
t27a_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T27A" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T27A/pool-flaky-serial.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    FLAKY_SERIAL_COUNTER_FILE="$TMPDIR_T27A/flaky-serial-counter" \
    REIFY_RUN_ALL_FLAKY_LEDGER="$TMPDIR_T27A/flaky-ledger-27a.jsonl" \
    bash "$RUN_ALL" "$TMPDIR_T27A" 2>&1)" || t27a_rc=$?

assert "T27a: run_all.sh exits 0 when an intra-run-serial member passes on serial retry" \
    test "$t27a_rc" -eq 0

if [[ "$t27a_out" == *"=== FLAKY (passed on serial retry):"*"test_flaky_serial.sh"* ]]; then
    assert "T27a: FLAKY line names test_flaky_serial.sh" true
else
    assert "T27a: FLAKY line names test_flaky_serial.sh (got: $t27a_out)" false
fi

if [[ "$t27a_out" == *"--- attempt 1 (serial) ---"* ]] && [[ "$t27a_out" == *"--- attempt 2 (serial retry) ---"* ]]; then
    assert "T27a: both attempt markers are present, labeled serial (not concurrent pool)" true
else
    assert "T27a: both attempt markers are present, labeled serial (not concurrent pool) (got: $t27a_out)" false
fi

if [[ "$t27a_out" != *"--- attempt 1 (concurrent pool) ---"* ]]; then
    assert "T27a: attempt-1 label is truthful -- NOT 'concurrent pool' for an intra-run-serial member" true
else
    assert "T27a: attempt-1 label is truthful -- NOT 'concurrent pool' for an intra-run-serial member (got: $t27a_out)" false
fi

t27a_headers="$(echo "$t27a_out" | grep -E '^--- Running: ' | sed -E 's/^--- Running: (.*) ---$/\1/')" || true
if [ "$t27a_headers" = "test_flaky_serial.sh" ]; then
    assert "T27a: exactly one discovered-order header for the retried member" true
else
    assert "T27a: exactly one discovered-order header for the retried member (got: $t27a_headers)" false
fi

if ! echo "$t27a_out" | grep -qE '^FAILED[[:space:]]'; then
    assert "T27a: no ^FAILED classifier marker (flake is not misclassified as test_failure)" true
else
    assert "T27a: no ^FAILED classifier marker (got: $t27a_out)" false
fi

if [[ "$t27a_out" == *"=== Summary: 1 discovered, 0 failed, 1 flaky-retried ==="* ]]; then
    assert "T27a: Summary line carries the flaky-retried count (byte-exact)" true
else
    assert "T27a: Summary line carries the flaky-retried count (byte-exact) (got: $t27a_out)" false
fi

# -- 27b: determinism/non-vacuity -- an intra-run-serial member that
# fails BOTH attempts still fails the run, with no FLAKY
# misclassification, but IS still retried (both attempt markers
# archived, proving the retry loop actually covers it rather than
# silently skipping it) -------------------------------------------------
TMPDIR_T27B="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T27B")

MANIFEST_T27B="$TMPDIR_T27B/classification-boom-serial.manifest"
printf 'test_boom_serial.sh intra-run-serial\n' > "$MANIFEST_T27B"
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T27B/test_boom_serial.sh"
chmod +x "$TMPDIR_T27B/test_boom_serial.sh"

t27b_rc=0
t27b_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T27B" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T27B/pool-boom-serial.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T27B" 2>&1)" || t27b_rc=$?

assert "T27b: deterministic fail-twice intra-run-serial member exits 1" \
    test "$t27b_rc" -eq 1

if echo "$t27b_out" | grep -qE '^FAILED[[:space:]].*test_boom_serial\.sh'; then
    assert "T27b: deterministic fail-twice still emits the ^FAILED classifier" true
else
    assert "T27b: deterministic fail-twice still emits the ^FAILED classifier (got: $t27b_out)" false
fi

if [[ "$t27b_out" != *"=== FLAKY"* ]]; then
    assert "T27b: deterministic fail-twice emits NO === FLAKY line" true
else
    assert "T27b: deterministic fail-twice emits NO === FLAKY line (got: $t27b_out)" false
fi

if [[ "$t27b_out" != *"flaky-retried"* ]]; then
    assert "T27b: deterministic fail-twice Summary carries NO flaky-retried clause" true
else
    assert "T27b: deterministic fail-twice Summary carries NO flaky-retried clause (got: $t27b_out)" false
fi

if [[ "$t27b_out" == *"--- attempt 1 (serial) ---"* ]] && [[ "$t27b_out" == *"--- attempt 2 (serial retry) ---"* ]]; then
    assert "T27b: deterministic fail-twice still archives both attempt markers (proves it WAS retried)" true
else
    assert "T27b: deterministic fail-twice still archives both attempt markers (proves it WAS retried) (got: $t27b_out)" false
fi

# -- 27d: scope guard -- a FAILING host-exclusive member is NOT retried
# (retry stays scoped to pool UNION intra-run-serial only) --------------
TMPDIR_T27D="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T27D")

MANIFEST_T27D="$TMPDIR_T27D/classification-hostx-boom.manifest"
printf 'test_hostx_boom.sh host-exclusive\n' > "$MANIFEST_T27D"
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T27D/test_hostx_boom.sh"
chmod +x "$TMPDIR_T27D/test_hostx_boom.sh"

t27d_rc=0
t27d_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T27D" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T27D/pool-hostx-boom.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T27D" 2>&1)" || t27d_rc=$?

assert "T27d: FAILING host-exclusive member run_all.sh exits 1" \
    test "$t27d_rc" -eq 1

if echo "$t27d_out" | grep -qE '^FAILED[[:space:]].*test_hostx_boom\.sh'; then
    assert "T27d: FAILING host-exclusive member still emits the ^FAILED classifier" true
else
    assert "T27d: FAILING host-exclusive member still emits the ^FAILED classifier (got: $t27d_out)" false
fi

if [[ "$t27d_out" != *"--- attempt 2"* ]]; then
    assert "T27d: FAILING host-exclusive member is NOT retried (no attempt-2 archival)" true
else
    assert "T27d: FAILING host-exclusive member is NOT retried (no attempt-2 archival) (got: $t27d_out)" false
fi

if [[ "$t27d_out" != *"=== FLAKY"* ]] && [[ "$t27d_out" != *"flaky-retried"* ]]; then
    assert "T27d: FAILING host-exclusive member triggers no FLAKY/flaky-retried misclassification" true
else
    assert "T27d: FAILING host-exclusive member triggers no FLAKY/flaky-retried misclassification (got: $t27d_out)" false
fi

# -- Test 27 (continued): ledger persistence for a flaky intra-run-serial
# member (task #5261, W5b) -- jq-gated ------------------------------------
# Mirrors Test 23's exact jq-presence SKIP-guard idiom: run_all.sh's ledger
# writer/chronic-scan is itself jq-gated and fails open without jq, so these
# JSON-shape assertions would false-fail (not exercise a real defect)
# without it -- genuinely SKIP instead.
echo ""
echo "--- Test 27 (continued): FLAKY ledger persistence for an intra-run-serial member ---"

if command -v jq >/dev/null 2>&1; then
    TMPDIR_T27C="$(mktemp -d)"
    _TMPDIRS+=("$TMPDIR_T27C")

    MANIFEST_T27C="$TMPDIR_T27C/classification-flaky-serial.manifest"
    printf 'test_flaky_serial.sh intra-run-serial\n' > "$MANIFEST_T27C"

    cat > "$TMPDIR_T27C/test_flaky_serial.sh" <<'MOCKBODY'
#!/usr/bin/env bash
set -euo pipefail
counter_file="$FLAKY_SERIAL_COUNTER_FILE"
count=$(( $(cat "$counter_file" 2>/dev/null || echo 0) + 1 ))
echo "$count" > "$counter_file"
echo "test_flaky_serial.sh invocation $count"
if [ "$count" -eq 1 ]; then
    exit 1
else
    exit 0
fi
MOCKBODY
    chmod +x "$TMPDIR_T27C/test_flaky_serial.sh"

    LEDGER_T27C="$TMPDIR_T27C/flaky-ledger.jsonl"

    t27c_rc=0
    t27c_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T27C" \
        REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T27C/pool-flaky-serial.lock" \
        REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
        FLAKY_SERIAL_COUNTER_FILE="$TMPDIR_T27C/flaky-serial-counter" \
        REIFY_RUN_ALL_FLAKY_LEDGER="$LEDGER_T27C" \
        bash "$RUN_ALL" "$TMPDIR_T27C" 2>&1)" || t27c_rc=$?

    assert "T27c: run_all.sh exits 0 when an intra-run-serial member passes on serial retry" \
        test "$t27c_rc" -eq 0

    assert "T27c: ledger file exists after a flaky-pass run" \
        test -f "$LEDGER_T27C"

    if [ -f "$LEDGER_T27C" ]; then
        t27c_lines="$(wc -l < "$LEDGER_T27C" 2>/dev/null | tr -d ' ' || true)"
    else
        t27c_lines=""
    fi
    if [ "$t27c_lines" = "1" ]; then
        assert "T27c: ledger has exactly 1 line" true
    else
        assert "T27c: ledger has exactly 1 line (got: '$t27c_lines' lines; content: $(cat "$LEDGER_T27C" 2>/dev/null || true))" false
    fi

    if [ -f "$LEDGER_T27C" ] && jq -e . "$LEDGER_T27C" >/dev/null 2>&1; then
        assert "T27c: ledger line is valid JSON" true
    else
        assert "T27c: ledger line is valid JSON (got: $(cat "$LEDGER_T27C" 2>/dev/null || true))" false
    fi

    t27c_test_field="$(jq -r '.test' "$LEDGER_T27C" 2>/dev/null || true)"
    if [ "$t27c_test_field" = "test_flaky_serial.sh" ]; then
        assert "T27c: ledger .test field names test_flaky_serial.sh" true
    else
        assert "T27c: ledger .test field names test_flaky_serial.sh (got: '$t27c_test_field')" false
    fi
else
    echo "  SKIP: T27c (FLAKY ledger persistence for intra-run-serial member) - jq not on PATH; run_all.sh's ledger writer fails open without jq"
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
# retry framing is pool-only and stays pinned by T18/T27/T30f.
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
