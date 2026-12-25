#!/usr/bin/env bash
# run-all-bucket: pool
# pool: temp fixtures with private pool locks, PSI disabled or read from a fake file; no real CPU burn, no cgroups.
#
# Tests for tests/infra/run_all.sh's H2 concurrent pool (split out of
# test_run_all.sh by task 8696): concurrency, partition, output contract and
# order; N observability; the PSI soft-gate; verify-pipeline full-gate routing;
# the H3 host-infra exclusion seam (pool and legacy paths); retry-once's
# negative directions; the partition-stage death diagnostic; and the Phase-1
# throttle, fork-EAGAIN degrade and progress heartbeat. Every sub-case drives
# run_all.sh on a temp fixture dir, never the real tests/infra/, which would
# recurse (this file is itself discovered there). It shares
# run_all_test_preamble_lib.sh with test_run_all.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

# The shared preamble (see run_all_test_preamble_lib.sh's header for what it provides).
[ -f "$SCRIPT_DIR/run_all_test_preamble_lib.sh" ] || { echo "ERROR: run_all_test_preamble_lib.sh not found at $SCRIPT_DIR/run_all_test_preamble_lib.sh"; exit 1; }
source "$SCRIPT_DIR/run_all_test_preamble_lib.sh"
run_all_test_require_inputs

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== run_all.sh concurrent pool tests ==="

# -- Test 9: H2 concurrent pool -- concurrency, partition, contract, order ------
# Proves tests/infra/run_all.sh parallelizes the `pool`-classified bucket under
# a host-global semaphore while keeping `intra-run-serial`/`host-exclusive`
# tests serial, and that the exact output contract (Summary/FAILED/discovered
# order) survives the concurrent buffering + replay.
echo ""
echo "--- Test 9: H2 concurrent pool (concurrency/partition/contract/order) ---"

TMPDIR_T9="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T9")

# Probe group directories: each group's counters and per-member outcomes
# log live under its own directory (read back via _h2t9_probe_count).
PROBE_POOL_T9="$TMPDIR_T9/probe-pool"
PROBE_SERIAL_T9="$TMPDIR_T9/probe-serial"

# Fixture manifest: 3 `pool` (one fails), 2 `intra-run-serial`, 1 `host-exclusive`.
MANIFEST_T9="$TMPDIR_T9/classification.manifest"
cat > "$MANIFEST_T9" <<'EOF'
test_pool_1.sh pool
test_pool_2.sh pool
test_pool_3.sh pool
test_serial_1.sh intra-run-serial
test_serial_2.sh intra-run-serial
test_hostx_1.sh host-exclusive
EOF

# _h2t9_probe_group_reset <dir> <budget_base>
# (Re)initialise a probe group: live/peak overlap (cur, max), cumulative
# entries (arrived), the per-member outcomes log, and the window budget
# BASE. Members load-scale the base at run time, so one set of mock files
# serves a lower-bound run and an upper-bound run.
_h2t9_probe_group_reset() {
    local _dir="$1" _budget_base="$2"
    mkdir -p "$_dir"
    echo 0 > "$_dir/cur"; echo 0 > "$_dir/max"; echo 0 > "$_dir/arrived"
    : > "$_dir/outcomes"
    echo "$_budget_base" > "$_dir/budget_base"
}

# _h2t9_write_probe_mock <path> <exit_code> <group_dir> <group_size>
# Successor-rendezvous probe member: takes an arrival ordinal, then holds
# until the next ordinal (capped at <group_size>) has arrived or
# load_tolerant_attempts(budget_base) ticks of 0.1s are spent. Members
# scheduled concurrently overlap by construction; members scheduled
# serially can never see a successor, so each non-last member sits out its
# WHOLE window -- the window an `== 1` claim needs to mean anything. The
# hold ends `met` (successor arrived) or `exhausted` (budget spent), and
# the outcome is recorded either way, never silent. The last member and a
# Phase-2.5 retry (ordinal past the group size) meet at once. Reads use
# `-ge`/equality only -- no wall-clock upper bound.
_h2t9_write_probe_mock() {
    local _path="$1" _exit_code="$2" _group_dir="$3" _group_size="$4"
    {
        printf '#!/usr/bin/env bash\nset -euo pipefail\n'
        printf 'source %q\n' "$LOAD_TOLERANCE_LIB"
        printf 'GROUP_DIR=%q\nGROUP_SIZE=%q\n' "$_group_dir" "$_group_size"
        cat <<'MOCKBODY'
LOCK="$GROUP_DIR/lock"
me=$(
    (
        flock -x 201
        c=$(( $(cat "$GROUP_DIR/cur") + 1 ))
        echo "$c" > "$GROUP_DIR/cur"
        if [ "$c" -gt "$(cat "$GROUP_DIR/max")" ]; then echo "$c" > "$GROUP_DIR/max"; fi
        a=$(( $(cat "$GROUP_DIR/arrived") + 1 ))
        echo "$a" > "$GROUP_DIR/arrived"
        echo "$a"
    ) 201>>"$LOCK"
)

want=$(( me < GROUP_SIZE ? me + 1 : GROUP_SIZE ))
budget=$(load_tolerant_attempts "$(cat "$GROUP_DIR/budget_base")")
outcome=exhausted
i=0
while [ "$i" -lt "$budget" ]; do
    arrived=$( ( flock -x 201; cat "$GROUP_DIR/arrived" ) 201>>"$LOCK" )
    if [ "$arrived" -ge "$want" ]; then outcome=met; break; fi
    sleep 0.1
    i=$((i + 1))
done

(
    flock -x 201
    echo "$outcome" >> "$GROUP_DIR/outcomes"
    echo $(( $(cat "$GROUP_DIR/cur") - 1 )) > "$GROUP_DIR/cur"
) 201>>"$LOCK"
MOCKBODY
        echo "exit $_exit_code"
    } > "$_path"
    chmod +x "$_path"
}

# _h2t9_probe_count <group_dir> <outcome>
# How many members of a probe group recorded <outcome> (`met` or
# `exhausted`) in the group's outcomes log; 0 when it recorded nothing.
_h2t9_probe_count() {
    local _outcomes="$1/outcomes" _outcome="$2"
    [ -f "$_outcomes" ] || { echo 0; return 0; }
    grep -cx -- "$_outcome" "$_outcomes" || true
}

_h2t9_write_probe_mock "$TMPDIR_T9/test_pool_1.sh" 0 "$PROBE_POOL_T9" 3
_h2t9_write_probe_mock "$TMPDIR_T9/test_pool_2.sh" 0 "$PROBE_POOL_T9" 3
_h2t9_write_probe_mock "$TMPDIR_T9/test_pool_3.sh" 1 "$PROBE_POOL_T9" 3
_h2t9_write_probe_mock "$TMPDIR_T9/test_serial_1.sh" 0 "$PROBE_SERIAL_T9" 3
_h2t9_write_probe_mock "$TMPDIR_T9/test_serial_2.sh" 0 "$PROBE_SERIAL_T9" 3
_h2t9_write_probe_mock "$TMPDIR_T9/test_hostx_1.sh" 0 "$PROBE_SERIAL_T9" 3

# Budget base per claim direction: 100 is a lower-bound backstop (members
# leave the moment their successor arrives); 3 is the upper-bound
# exclusive window each non-last member must sit out with no successor.

# -- 9a: REIFY_RUN_ALL_POOL_CONCURRENCY=4 (4 slots, 3 pool members -- all
# admitted concurrently) ------------------------------------------------
_h2t9_probe_group_reset "$PROBE_POOL_T9" 100
_h2t9_probe_group_reset "$PROBE_SERIAL_T9" 3
LOCK_T9A="$TMPDIR_T9/pool-semaphore-a.lock"

t9a_rc=0
t9a_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T9" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T9A" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=4 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T9" 2>&1)" || t9a_rc=$?

t9a_pool_max="$(cat "$PROBE_POOL_T9/max" 2>/dev/null || echo 0)"
t9a_pool_met="$(_h2t9_probe_count "$PROBE_POOL_T9" met)"
t9a_pool_exhausted="$(_h2t9_probe_count "$PROBE_POOL_T9" exhausted)"
assert "T9a: pool group max-concurrency >= 2 (got: $t9a_pool_max; successor rendezvous: $t9a_pool_met met, $t9a_pool_exhausted exhausted)" \
    test "$t9a_pool_max" -ge 2

t9a_serial_max="$(cat "$PROBE_SERIAL_T9/max" 2>/dev/null || echo 0)"
assert "T9a: serial group max-concurrency == 1 (got: $t9a_serial_max)" \
    test "$t9a_serial_max" -eq 1

t9a_serial_exhausted="$(_h2t9_probe_count "$PROBE_SERIAL_T9" exhausted)"
assert "T9a control: serial group -- each of the 2 non-last members held its full exclusive window with no successor arriving (exhausted: $t9a_serial_exhausted of 2)" \
    test "$t9a_serial_exhausted" -eq 2

if [[ "$t9a_out" == *"=== Summary: 6 discovered, 1 failed ==="* ]]; then
    assert "T9a: byte-exact Summary line (6 discovered, 1 failed)" true
else
    assert "T9a: byte-exact Summary line (6 discovered, 1 failed) (got: $t9a_out)" false
fi

if grep -qE '^FAILED .*test_pool_3\.sh' <<<"$t9a_out"; then
    assert "T9a: ^FAILED classifier marker names test_pool_3.sh" true
else
    assert "T9a: ^FAILED classifier marker names test_pool_3.sh (got: $t9a_out)" false
fi

if grep -qE '^=== FAILED:.*test_pool_3\.sh' <<<"$t9a_out"; then
    assert "T9a: === FAILED: human line names test_pool_3.sh" true
else
    assert "T9a: === FAILED: human line names test_pool_3.sh (got: $t9a_out)" false
fi

t9a_headers="$(echo "$t9a_out" | grep -E '^--- Running: ' | sed -E 's/^--- Running: (.*) ---$/\1/')" || true
t9a_expected=$'test_hostx_1.sh\ntest_pool_1.sh\ntest_pool_2.sh\ntest_pool_3.sh\ntest_serial_1.sh\ntest_serial_2.sh'
if [ "$t9a_headers" = "$t9a_expected" ]; then
    assert "T9a: discovered-order headers match sorted order" true
else
    assert "T9a: discovered-order headers match sorted order (got: $t9a_headers)" false
fi

assert "T9a: run_all.sh exits 1 (one pool failure)" \
    test "$t9a_rc" -eq 1

# -- 9b: REIFY_RUN_ALL_POOL_CONCURRENCY=1 (bound honored -- pool serializes) --
_h2t9_probe_group_reset "$PROBE_POOL_T9" 3
_h2t9_probe_group_reset "$PROBE_SERIAL_T9" 3
LOCK_T9B="$TMPDIR_T9/pool-semaphore-b.lock"

t9b_rc=0
t9b_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T9" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T9B" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=1 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T9" 2>&1)" || t9b_rc=$?

t9b_pool_max="$(cat "$PROBE_POOL_T9/max" 2>/dev/null || echo 0)"
assert "T9b: REIFY_RUN_ALL_POOL_CONCURRENCY=1 forces pool max-concurrency == 1 (got: $t9b_pool_max)" \
    test "$t9b_pool_max" -eq 1

t9b_pool_exhausted="$(_h2t9_probe_count "$PROBE_POOL_T9" exhausted)"
assert "T9b control: pool group under REIFY_RUN_ALL_POOL_CONCURRENCY=1 -- each of the 2 non-last members held its full exclusive window (exhausted: $t9b_pool_exhausted of 2)" \
    test "$t9b_pool_exhausted" -eq 2

# -- Test 10: H2 pool N observability (INFO line + knob echo) -------------------
# Proves run_all.sh reports its resolved concurrency bound N via an
# `INFO:`-prefixed stderr line (mirrors cargo-test-occt-gated.sh's own
# `INFO: ... N=` idiom) -- both when the knob is set explicitly and when it
# falls back to the nproc-derived default.
echo ""
echo "--- Test 10: H2 pool N observability (INFO line) ---"

TMPDIR_T10="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T10")
MANIFEST_T10="$TMPDIR_T10/classification.manifest"
printf 'test_pool_only.sh pool\n' > "$MANIFEST_T10"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T10/test_pool_only.sh"
chmod +x "$TMPDIR_T10/test_pool_only.sh"

# 10a: explicit REIFY_RUN_ALL_POOL_CONCURRENCY=7 -- INFO line echoes N=7.
LOCK_T10A="$TMPDIR_T10/pool-a.lock"
t10a_rc=0
t10a_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T10" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T10A" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=7 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T10" 2>&1)" || t10a_rc=$?

if [[ "$t10a_out" == *"INFO:"*"N=7"* ]]; then
    assert "T10a: INFO line reports N=7 with REIFY_RUN_ALL_POOL_CONCURRENCY=7" true
else
    assert "T10a: INFO line reports N=7 with REIFY_RUN_ALL_POOL_CONCURRENCY=7 (got: $t10a_out)" false
fi

# 10b: knob unset -- INFO line still reports a positive-integer default N.
LOCK_T10B="$TMPDIR_T10/pool-b.lock"
t10b_rc=0
t10b_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T10" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T10B" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T10" 2>&1)" || t10b_rc=$?

t10b_n="$(echo "$t10b_out" | grep -oE 'N=[0-9]+' | head -1 | cut -d= -f2)" || true
if [ -n "$t10b_n" ] && [ "$t10b_n" -ge 1 ] 2>/dev/null; then
    assert "T10b: INFO line reports a positive-integer default N (got: $t10b_out)" true
else
    assert "T10b: INFO line reports a positive-integer default N (got: $t10b_out)" false
fi

# -- Test 11: H2 PSI soft-gate (non-blocking + fail-open) -----------------------
# Proves the pool's PSI gate is SOFT (paces spawns under sustained pressure
# but always admits -- never skips a test, never hangs) and fail-open (an
# unreadable PSI source disables gating entirely rather than erroring).
echo ""
echo "--- Test 11: H2 PSI soft-gate ---"

TMPDIR_T11="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T11")
MANIFEST_T11="$TMPDIR_T11/classification.manifest"
printf 'test_pool_p1.sh pool\ntest_pool_p2.sh pool\n' > "$MANIFEST_T11"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T11/test_pool_p1.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T11/test_pool_p2.sh"
chmod +x "$TMPDIR_T11/test_pool_p1.sh" "$TMPDIR_T11/test_pool_p2.sh"

# 11a: hot fixture PSI file (avg10=95, >= threshold 85) -- gate engages
# (soft) but the run STILL completes with both pool mocks executed, and a
# yield/backoff note is present as evidence the gate actually engaged.
PSI_HOT_T11="$TMPDIR_T11/psi_hot"
printf 'some avg10=95.00 avg60=90.00 avg300=80.00 total=1\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n' > "$PSI_HOT_T11"

LOCK_T11A="$TMPDIR_T11/pool-a.lock"
t11a_rc=0
t11a_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T11" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T11A" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=4 \
    REIFY_RUN_ALL_POOL_PSI_PROC_PATH="$PSI_HOT_T11" \
    REIFY_RUN_ALL_POOL_PSI_THRESHOLD=85 \
    REIFY_RUN_ALL_POOL_PSI_ATTEMPTS=2 \
    bash "$RUN_ALL" "$TMPDIR_T11" 2>&1)" || t11a_rc=$?

if [[ "$t11a_out" == *"=== Summary: 2 discovered, 0 failed ==="* ]]; then
    assert "T11a: run completes with both pool mocks under sustained PSI pressure" true
else
    assert "T11a: run completes with both pool mocks under sustained PSI pressure (got: $t11a_out)" false
fi

if [[ "$t11a_out" == *"PSI backoff"* ]]; then
    assert "T11a: a PSI backoff/yield note is present (gate engaged)" true
else
    assert "T11a: a PSI backoff/yield note is present (gate engaged) (got: $t11a_out)" false
fi

# 11b: fail-open -- nonexistent PSI source -> no gating, run completes normally.
LOCK_T11B="$TMPDIR_T11/pool-b.lock"
t11b_rc=0
t11b_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T11" \
    REIFY_RUN_ALL_POOL_LOCK="$LOCK_T11B" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=4 \
    REIFY_RUN_ALL_POOL_PSI_PROC_PATH="$TMPDIR_T11/does-not-exist/psi" \
    bash "$RUN_ALL" "$TMPDIR_T11" 2>&1)" || t11b_rc=$?

if [[ "$t11b_out" == *"=== Summary: 2 discovered, 0 failed ==="* ]]; then
    assert "T11b: run completes normally with an unreadable PSI source (fail-open)" true
else
    assert "T11b: run completes normally with an unreadable PSI source (fail-open) (got: $t11b_out)" false
fi

if [[ "$t11b_out" != *"PSI backoff"* ]]; then
    assert "T11b: no PSI backoff note when source is unreadable (fail-open, no gating)" true
else
    assert "T11b: no PSI backoff note when source is unreadable (fail-open, no gating) (got: $t11b_out)" false
fi

# -- Test 12: H2 verify-pipeline full-gate routing ------------------------------
# run_all.sh is the infra-test runner every verify invocation drives, but it
# is neither sourced by verify.sh nor otherwise listed, so a run_all.sh-only
# diff (like this task's own concurrent-pool change) could take the
# merge-worker config fast-path and never actually exercise the new pool
# machinery. Registering it in scripts/verify-pipeline-paths.txt routes
# run_all.sh edits to the full --scope all gate.
echo ""
echo "--- Test 12: verify-pipeline-guard.sh routes run_all.sh to the full gate ---"

GUARD_T12="$REPO_ROOT/scripts/verify-pipeline-guard.sh"
t12_rc=0
bash "$GUARD_T12" requires-full-gate tests/infra/run_all.sh >/dev/null 2>&1 || t12_rc=$?
assert "run_all.sh requires the full --scope all gate (exit 0)" \
    test "$t12_rc" -eq 0

assert "verify-pipeline-guard.sh --list includes tests/infra/run_all.sh" \
    bash -c "bash '$GUARD_T12' --list | grep -qxF 'tests/infra/run_all.sh'"

# -- Test 13: H3 REIFY_RUN_ALL_EXCLUDE_HOST_INFRA exclusion seam (pool path) ----
# Proves the strict-1 flip-seam knob excludes the `host-exclusive` bucket from
# discovery on the H2 pool path, and that any other value (unset/"0"/empty/
# garbage/whitespace-padded) runs the FULL discovered set unchanged (DA1:
# strictly additive default -- a malformed knob must never silently drop
# host-infra coverage).
echo ""
echo "--- Test 13: H3 exclusion seam (pool path) ---"

TMPDIR_T13="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T13")

# Fixture manifest: 3 `pool` + 1 `host-exclusive` (full discovered = 4).
MANIFEST_T13="$TMPDIR_T13/classification.manifest"
cat > "$MANIFEST_T13" <<'EOF'
test_pool_1.sh pool
test_pool_2.sh pool
test_pool_3.sh pool
test_hostx_1.sh host-exclusive
EOF

printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T13/test_pool_1.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T13/test_pool_2.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T13/test_pool_3.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T13/test_hostx_1.sh"
chmod +x "$TMPDIR_T13/test_pool_1.sh" "$TMPDIR_T13/test_pool_2.sh" \
          "$TMPDIR_T13/test_pool_3.sh" "$TMPDIR_T13/test_hostx_1.sh"

# 13a: knob=1 -- excludes the host-exclusive member.
t13a_rc=0
t13a_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T13" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T13/pool-a.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=1 \
    bash "$RUN_ALL" "$TMPDIR_T13" 2>&1)" || t13a_rc=$?

# Guard against false confidence: if the pool substrate were ever absent,
# run_all.sh silently falls back to the legacy loop, which (via the
# same shared _ra_default_scope_members list) would also print "3 discovered" --
# passing 13a below without ever exercising the pool-path filter code
# (lines under the `if [ "$_H2_POOL_ACTIVE" -eq 1 ]` branch). Assert the
# pool-path-only "INFO: run_all.sh pool: N=" marker is present so this
# test fails loudly instead of silently degrading to Test 14's coverage.
if [[ "$t13a_out" == *"INFO: run_all.sh pool: N="* ]]; then
    assert "T13a: pool path was actually taken (INFO: run_all.sh pool: N= present)" true
else
    assert "T13a: pool path was actually taken (INFO: run_all.sh pool: N= present) (got: $t13a_out)" false
fi

if [[ "$t13a_out" == *"=== Summary: 3 discovered, 0 failed ==="* ]]; then
    assert "T13a: knob=1 excludes host-exclusive member (3 discovered)" true
else
    assert "T13a: knob=1 excludes host-exclusive member (3 discovered) (got: $t13a_out)" false
fi

if [[ "$t13a_out" != *"--- Running: test_hostx_1.sh ---"* ]]; then
    assert "T13a: knob=1 host-exclusive header absent" true
else
    assert "T13a: knob=1 host-exclusive header absent (got: $t13a_out)" false
fi

assert "T13a: knob=1 run_all.sh exits 0" \
    test "$t13a_rc" -eq 0

# 13b: knob UNSET -- full set runs (strictly additive default).
t13b_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T13" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T13/pool-b.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T13" 2>&1)" || true

if [[ "$t13b_out" == *"=== Summary: 4 discovered, 0 failed ==="* ]]; then
    assert "T13b: knob unset runs full set (4 discovered)" true
else
    assert "T13b: knob unset runs full set (4 discovered) (got: $t13b_out)" false
fi

if [[ "$t13b_out" == *"--- Running: test_hostx_1.sh ---"* ]]; then
    assert "T13b: knob unset host-exclusive header present" true
else
    assert "T13b: knob unset host-exclusive header present (got: $t13b_out)" false
fi

# 13c: knob="0" -- strict-1 negative assertion: full set runs.
t13c_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T13" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T13/pool-c.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=0 \
    bash "$RUN_ALL" "$TMPDIR_T13" 2>&1)" || true

if [[ "$t13c_out" == *"=== Summary: 4 discovered, 0 failed ==="* ]]; then
    assert "T13c: knob=0 runs full set (strict-1 negative)" true
else
    assert "T13c: knob=0 runs full set (strict-1 negative) (got: $t13c_out)" false
fi

# 13d: knob="" (empty string) -- full set runs.
t13d_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T13" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T13/pool-d.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_EXCLUDE_HOST_INFRA="" \
    bash "$RUN_ALL" "$TMPDIR_T13" 2>&1)" || true

if [[ "$t13d_out" == *"=== Summary: 4 discovered, 0 failed ==="* ]]; then
    assert "T13d: knob=empty runs full set" true
else
    assert "T13d: knob=empty runs full set (got: $t13d_out)" false
fi

# 13e/13f: garbage values ("2", "true") -- full set runs (malformed knob
# never drops coverage).
t13e_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T13" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T13/pool-e.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=2 \
    bash "$RUN_ALL" "$TMPDIR_T13" 2>&1)" || true

if [[ "$t13e_out" == *"=== Summary: 4 discovered, 0 failed ==="* ]]; then
    assert "T13e: knob=2 (garbage) runs full set" true
else
    assert "T13e: knob=2 (garbage) runs full set (got: $t13e_out)" false
fi

t13f_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T13" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T13/pool-f.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=true \
    bash "$RUN_ALL" "$TMPDIR_T13" 2>&1)" || true

if [[ "$t13f_out" == *"=== Summary: 4 discovered, 0 failed ==="* ]]; then
    assert "T13f: knob=true (garbage) runs full set" true
else
    assert "T13f: knob=true (garbage) runs full set (got: $t13f_out)" false
fi

# 13g: knob=" 1 " (whitespace-padded) -- strict equality, not a loose
# match: full set runs.
t13g_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T13" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T13/pool-g.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=" 1 " \
    bash "$RUN_ALL" "$TMPDIR_T13" 2>&1)" || true

if [[ "$t13g_out" == *"=== Summary: 4 discovered, 0 failed ==="* ]]; then
    assert "T13g: knob=' 1 ' (whitespace) runs full set (strict equality)" true
else
    assert "T13g: knob=' 1 ' (whitespace) runs full set (got: $t13g_out)" false
fi

# -- Test 14: H3 exclusion also applies on the legacy all-serial fallback ------
# Proves the exclusion seam is not pool-path-only: forcing the legacy
# all-serial fallback via REIFY_RUN_ALL_POOL_DISABLE=1 (break-glass) still
# drops the host-exclusive member from discovery when the knob is exactly
# "1", and still runs the full set for any other knob value.
echo ""
echo "--- Test 14: H3 exclusion seam (legacy fallback path) ---"

TMPDIR_T14="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T14")

# Fixture manifest: 1 `pool` + 1 `host-exclusive` (full discovered = 2).
MANIFEST_T14="$TMPDIR_T14/classification.manifest"
cat > "$MANIFEST_T14" <<'EOF'
test_pool_1.sh pool
test_hostx_1.sh host-exclusive
EOF

printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T14/test_pool_1.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T14/test_hostx_1.sh"
chmod +x "$TMPDIR_T14/test_pool_1.sh" "$TMPDIR_T14/test_hostx_1.sh"

# 14a: knob=1 + legacy fallback -- excludes the host-exclusive member.
t14a_rc=0
t14a_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T14" \
    REIFY_RUN_ALL_POOL_DISABLE=1 \
    REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=1 \
    bash "$RUN_ALL" "$TMPDIR_T14" 2>&1)" || t14a_rc=$?

if [[ "$t14a_out" == *"=== Summary: 1 discovered, 0 failed ==="* ]]; then
    assert "T14a: knob=1 + legacy fallback excludes host-exclusive member (1 discovered)" true
else
    assert "T14a: knob=1 + legacy fallback excludes host-exclusive member (1 discovered) (got: $t14a_out)" false
fi

if [[ "$t14a_out" != *"--- Running: test_hostx_1.sh ---"* ]]; then
    assert "T14a: knob=1 + legacy fallback host-exclusive header absent" true
else
    assert "T14a: knob=1 + legacy fallback host-exclusive header absent (got: $t14a_out)" false
fi

assert "T14a: knob=1 + legacy fallback run_all.sh exits 0" \
    test "$t14a_rc" -eq 0

# 14b: knob UNSET + legacy fallback -- full set runs.
t14b_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T14" \
    REIFY_RUN_ALL_POOL_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T14" 2>&1)" || true

if [[ "$t14b_out" == *"=== Summary: 2 discovered, 0 failed ==="* ]]; then
    assert "T14b: knob unset + legacy fallback runs full set (2 discovered)" true
else
    assert "T14b: knob unset + legacy fallback runs full set (2 discovered) (got: $t14b_out)" false
fi

if [[ "$t14b_out" == *"--- Running: test_hostx_1.sh ---"* ]]; then
    assert "T14b: knob unset + legacy fallback host-exclusive header present" true
else
    assert "T14b: knob unset + legacy fallback host-exclusive header present (got: $t14b_out)" false
fi

# 14c: knob="0" + legacy fallback -- strict-1 negative assertion: full set runs.
t14c_out="$(RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T14" \
    REIFY_RUN_ALL_POOL_DISABLE=1 \
    REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=0 \
    bash "$RUN_ALL" "$TMPDIR_T14" 2>&1)" || true

if [[ "$t14c_out" == *"=== Summary: 2 discovered, 0 failed ==="* ]]; then
    assert "T14c: knob=0 + legacy fallback runs full set (strict-1 negative)" true
else
    assert "T14c: knob=0 + legacy fallback runs full set (got: $t14c_out)" false
fi

# -- Test 18b/18c: retry-once leaves a deterministic fail-twice and an all-pass run un-FLAKY --
# Reuses T9a's and T11b's captures from above; T18a lives in test_run_all_flaky.sh.
echo ""
echo "--- Test 18b/18c: retry-once negative directions (reuse T9a/T11b captures) ---"

# -- 18b: determinism direction (guard non-vacuity) -- a pool member that
# fails BOTH attempts keeps the byte-identical FAILED contract and emits
# NO FLAKY line. Reuses Test 9a's own output (test_pool_3.sh, exit 1) --
# T9a already proves the full FAILED/Summary/exit-1 contract; this only
# adds the two deflake-specific assertions against that same run, instead
# of paying for a second concurrent-pool fixture.
#
# 18b/18c reuse t9a_out (Test 9a, captured above) and t11b_out (Test 11b,
# captured above) rather than paying for fresh concurrent-pool fixtures --
# an implicit execution-order coupling on top-level vars populated
# earlier in this same shell process. Guard explicitly so a reorder or a
# skipped upstream test surfaces as an explicit failure here, instead of
# letting the negative-only checks below pass vacuously on an
# empty/unset capture.
if [ -n "${t9a_out:-}" ] && [ -n "${t11b_out:-}" ]; then
    assert "T18b/c: upstream captures t9a_out (Test 9a) and t11b_out (Test 11b) are present" true
else
    assert "T18b/c: upstream captures t9a_out (Test 9a) and t11b_out (Test 11b) are present (t9a_out: $([ -n "${t9a_out:-}" ] && echo present || echo MISSING), t11b_out: $([ -n "${t11b_out:-}" ] && echo present || echo MISSING))" false
fi

if [[ "${t9a_out:-}" != *"=== FLAKY"* ]]; then
    assert "T18b: deterministic fail-twice (test_pool_3.sh) emits NO === FLAKY line" true
else
    assert "T18b: deterministic fail-twice (test_pool_3.sh) emits NO === FLAKY line (got: ${t9a_out:-<unset>})" false
fi

if echo "${t9a_out:-}" | grep -qE '^FAILED[[:space:]].*test_pool_3\.sh'; then
    assert "T18b: deterministic fail-twice (test_pool_3.sh) still emits the ^FAILED classifier" true
else
    assert "T18b: deterministic fail-twice (test_pool_3.sh) still emits the ^FAILED classifier (got: ${t9a_out:-<unset>})" false
fi

# Phase 2.5 retries EVERY failed pool member, not just eventually-flaky
# ones -- test_pool_3.sh fails both attempts, so it still goes through
# the retry path and must still be archived under both attempt markers
# (run_all.sh's fail-twice branch). A regression that dropped the
# attempt-2 archival for permanently-failing members would otherwise go
# uncaught, since the FLAKY/FAILED checks above don't inspect the body.
if [[ "${t9a_out:-}" == *"--- attempt 1 (concurrent pool) ---"* ]] && [[ "${t9a_out:-}" == *"--- attempt 2 (serial retry) ---"* ]]; then
    assert "T18b: deterministic fail-twice (test_pool_3.sh) still archives both attempt markers" true
else
    assert "T18b: deterministic fail-twice (test_pool_3.sh) still archives both attempt markers (got: ${t9a_out:-<unset>})" false
fi

# Negative regression lock: the Summary augmentation is CONDITIONAL on
# flaky_names being non-empty -- a deterministic fail-twice run must keep
# the byte-exact legacy Summary line (no `flaky-retried` clause).
if [[ "${t9a_out:-}" != *"flaky-retried"* ]]; then
    assert "T18b: deterministic fail-twice (test_pool_3.sh) Summary carries NO flaky-retried clause" true
else
    assert "T18b: deterministic fail-twice (test_pool_3.sh) Summary carries NO flaky-retried clause (got: ${t9a_out:-<unset>})" false
fi

# -- 18c: all-pass direction -- no FLAKY line when nothing ever failed.
# Reuses Test 11b's own output (fail-open PSI scenario, both pool mocks
# exit 0) rather than a third concurrent-pool fixture.
#
# Non-vacuity anchor: pin t11b_out to a real Test-11b run (via the same
# byte-exact Summary substring T11b itself asserts) before trusting the
# negative-only FLAKY checks below -- otherwise an empty/missing capture
# would make both negative assertions pass vacuously.
if [[ "${t11b_out:-}" == *"=== Summary: 2 discovered, 0 failed ==="* ]]; then
    assert "T18c: reused output is a genuine Test-11b run (non-vacuity anchor)" true
else
    assert "T18c: reused output is a genuine Test-11b run (non-vacuity anchor) (got: ${t11b_out:-<unset>})" false
fi

if [[ "${t11b_out:-}" != *"=== FLAKY"* ]]; then
    assert "T18c: all-pass run emits NO === FLAKY line" true
else
    assert "T18c: all-pass run emits NO === FLAKY line (got: ${t11b_out:-<unset>})" false
fi

# Negative regression lock: an all-pass run must also keep the byte-exact
# legacy Summary line (no `flaky-retried` clause).
if [[ "${t11b_out:-}" != *"flaky-retried"* ]]; then
    assert "T18c: all-pass run Summary carries NO flaky-retried clause" true
else
    assert "T18c: all-pass run Summary carries NO flaky-retried clause (got: ${t11b_out:-<unset>})" false
fi

# -- Test 19: pool discovery/partition-stage death emits a root-cause diagnostic
# (task #5123, esc-5080-9): under fleet-wide host overload, run_all.sh's pool
# path was observed to die IMMEDIATELY after the "INFO: run_all.sh pool: N="
# line with ZERO diagnostic -- no per-test headers, no Summary, no FAILED
# list, just exit 1 -- because an unguarded command in the discovery/
# partition/pool-setup block returned nonzero under `set -euo pipefail`.
# Proves the new discovery/partition guard (a scoped ERR trap) surfaces an
# actionable root cause -- failing command, exit code, loadavg, PSI avg10 --
# AFTER the INFO line while re-raising the exact same nonzero exit code, and
# that a normal (non-poisoned) pool run emits no such diagnostic at all.
echo ""
echo "--- Test 19: pool discovery/partition-stage death diagnostic ---"

TMPDIR_T19="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T19")

MANIFEST_T19="$TMPDIR_T19/classification.manifest"
printf 'test_pool_1.sh pool\n' > "$MANIFEST_T19"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T19/test_pool_1.sh"
chmod +x "$TMPDIR_T19/test_pool_1.sh"

# Hot PSI fixture (Test 11 idiom) -- a KNOWN avg10 so assertion 19f can
# key on a concrete value instead of merely "some digits are present".
PSI_HOT_T19="$TMPDIR_T19/psi_hot"
printf 'some avg10=95.00 avg60=90.00 avg300=80.00 total=1\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n' > "$PSI_HOT_T19"

# Poisoned TMPDIR: a NONEXISTENT NESTED path (never mkdir'd). It fails
# run_all's pool scratch-workdir setup, which sits inside the guarded
# partition -> workdir-setup span (run_all.sh header, "Partition diagnostic
# guard"). 19g (the marker comes after the INFO line that opens the span) and
# 19i (no run_start, the record written right after the span) bound the death
# to that span from run_all's declared outputs.
# REIFY_RUN_ALL_POOL_LOCK is the private lock every pool fixture here uses.
TMPDIR_T19_POISON="$TMPDIR_T19/nope/deeper"

t19_rc=0
t19_out="$(TMPDIR="$TMPDIR_T19_POISON" \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T19" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T19/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_PROC_PATH="$PSI_HOT_T19" \
    REIFY_VERIFY_EVENT_LOG="$TMPDIR_T19/events-poisoned.jsonl" \
    bash "$RUN_ALL" "$TMPDIR_T19" 2>&1)" || t19_rc=$?

# 19a: re-raise preserved -- run_all.sh still exits nonzero (regression
# lock: green both before and after the fix).
assert "T19a: run_all.sh still exits nonzero on discovery/partition-stage death" \
    test "$t19_rc" -ne 0

# 19b: the guard's own stage marker is present (RED before the fix --
# mktemp's native stderr error has no such marker).
if grep -qE 'ERROR: run_all\.sh pool: discovery/partition' <<<"$t19_out"; then
    assert "T19b: discovery/partition guard marker is present" true
else
    assert "T19b: discovery/partition guard marker is present (got: $t19_out)" false
fi

# 19c: the marker names the failing command (mktemp).
if grep -qE 'discovery/partition.*command:.*mktemp' <<<"$t19_out"; then
    assert "T19c: marker names the failing command (mktemp)" true
else
    assert "T19c: marker names the failing command (mktemp) (got: $t19_out)" false
fi

# 19d: the marker carries the exit code / re-raise value.
if grep -qE 'discovery/partition.*exit[[:space:]]+[0-9]' <<<"$t19_out"; then
    assert "T19d: marker carries the exit code" true
else
    assert "T19d: marker carries the exit code (got: $t19_out)" false
fi

# 19e: a run_all.sh pool: diagnostic line reports loadavg.
if grep -qE 'run_all\.sh pool:.*loadavg=' <<<"$t19_out"; then
    assert "T19e: diagnostic reports loadavg=" true
else
    assert "T19e: diagnostic reports loadavg= (got: $t19_out)" false
fi

# 19f: the diagnostic surfaces the fixture PSI value (proves PSI avg10
# was actually read, not just a static field name).
if grep -qE 'run_all\.sh pool:.*avg10=95\.00' <<<"$t19_out"; then
    assert "T19f: diagnostic surfaces the fixture PSI avg10 (95.00)" true
else
    assert "T19f: diagnostic surfaces the fixture PSI avg10 (95.00) (got: $t19_out)" false
fi

# 19g: ordering -- the guard marker prints AFTER the INFO line (root
# cause surfaced, not a silent death right after INFO).
t19_info_line="$(grep -nE 'INFO: run_all\.sh pool: N=' <<<"$t19_out" | head -1 | cut -d: -f1)" || true
t19_marker_line="$(grep -nE 'ERROR: run_all\.sh pool: discovery/partition' <<<"$t19_out" | head -1 | cut -d: -f1)" || true
if [ -n "$t19_info_line" ] && [ -n "$t19_marker_line" ] && [ "$t19_marker_line" -gt "$t19_info_line" ]; then
    assert "T19g: guard marker prints after the INFO line" true
else
    assert "T19g: guard marker prints after the INFO line (info: ${t19_info_line:-MISSING}, marker: ${t19_marker_line:-MISSING})" false
fi

# 19h: happy-path non-regression -- a GOOD TMPDIR over the SAME fixture
# emits NO discovery/partition marker and exits 0.
TMPDIR_T19_GOOD="$TMPDIR_T19/good-tmp"
mkdir -p "$TMPDIR_T19_GOOD"
t19h_rc=0
t19h_out="$(TMPDIR="$TMPDIR_T19_GOOD" \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T19" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T19/pool-good.lock" \
    REIFY_RUN_ALL_POOL_PSI_PROC_PATH="$PSI_HOT_T19" \
    REIFY_VERIFY_EVENT_LOG="$TMPDIR_T19/events-good.jsonl" \
    bash "$RUN_ALL" "$TMPDIR_T19" 2>&1)" || t19h_rc=$?

if ! grep -qE 'ERROR: run_all\.sh pool: discovery/partition' <<<"$t19h_out"; then
    assert "T19h: normal pool run emits NO discovery/partition marker" true
else
    assert "T19h: normal pool run emits NO discovery/partition marker (got: $t19h_out)" false
fi

assert "T19h: normal pool run exits 0" \
    test "$t19h_rc" -eq 0

# 19i-19k: the same two runs, read from the event channel each one wrote (a
# file per run). run_start is written right after the guarded span ends, so a
# run that dies inside the span leaves none; with 19g (the marker comes after
# the INFO line that opens the span) that bounds the death to the span.
# 19j anchors 19i against vacuity (the same env-passing shape does write
# records once a run starts); 19k shows the normal run really ran its member,
# which 19h's exit 0 alone would also report with no member run.
t19i_starts="$(events_count "$TMPDIR_T19/events-poisoned.jsonl" run_start)" || t19i_starts=reader-failed
assert "T19i: the poisoned run wrote no run_start record -- it died in its setup span, before the run began (got $t19i_starts)" \
    test "$t19i_starts" = 0

t19j_starts="$(events_count "$TMPDIR_T19/events-good.jsonl" run_start branch=pool)" || t19j_starts=reader-failed
assert "T19j: the normal pool run wrote exactly one run_start record, branch=pool (got $t19j_starts)" \
    test "$t19j_starts" = 1

t19k_passes="$(events_count "$TMPDIR_T19/events-good.jsonl" member_finish member=test_pool_1.sh verdict=PASS)" || t19k_passes=reader-failed
assert "T19k: the normal pool run wrote exactly one PASS member_finish record for test_pool_1.sh (got $t19k_passes)" \
    test "$t19k_passes" = 1

# -- Test 20: H2 Phase-1 bounded worker-pool throttle (wait -n) -----------------
# Task #5129 (PRD docs/prds/run-all-pool-contention-tiering-fix.md §9 L1):
# proves the Phase-1 pool spawn loop bounds its own fork footprint to the
# resolved pool concurrency N via a `wait -n` worker-SHELL throttle, instead
# of forking every pool member at once (the esc-5029/3848 fork-storm). The
# throttle caps PARENT-side live worker shells, which a post-slot_acquire
# body-level counter cannot observe (slot_acquire already caps test-body
# concurrency at N in both the throttled and un-throttled cases) -- so the
# peak is asserted via the new parent-side `_h2_active` high-water-mark INFO
# line, cross-checked against the Test-9-style real-overlap mock counter and
# a behavioral (not source-grep) proof that slot_acquire still fires.
echo ""
echo "--- Test 20: H2 Phase-1 bounded worker-pool throttle (wait -n) ---"

TMPDIR_T20="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T20")

# Fixture: 6 `pool` members, REIFY_RUN_ALL_POOL_CONCURRENCY=2 (N=2) --
# members > N so the throttle is actually exercised; a fork-storm
# regression (no throttle) would peak at 6 concurrent worker shells.
MANIFEST_T20="$TMPDIR_T20/classification.manifest"
cat > "$MANIFEST_T20" <<'EOF'
test_pool_1.sh pool
test_pool_2.sh pool
test_pool_3.sh pool
test_pool_4.sh pool
test_pool_5.sh pool
test_pool_6.sh pool
EOF

# Reuse Test 9's successor-rendezvous probe (all 6 members pass -- this
# test is about spawn-footprint/observability, not failure
# classification). At N=2 each member is released when its successor is
# admitted and the last meets at once, so the chain cannot deadlock.
PROBE_T20="$TMPDIR_T20/probe"
_h2t9_probe_group_reset "$PROBE_T20" 100
_h2t9_write_probe_mock "$TMPDIR_T20/test_pool_1.sh" 0 "$PROBE_T20" 6
_h2t9_write_probe_mock "$TMPDIR_T20/test_pool_2.sh" 0 "$PROBE_T20" 6
_h2t9_write_probe_mock "$TMPDIR_T20/test_pool_3.sh" 0 "$PROBE_T20" 6
_h2t9_write_probe_mock "$TMPDIR_T20/test_pool_4.sh" 0 "$PROBE_T20" 6
_h2t9_write_probe_mock "$TMPDIR_T20/test_pool_5.sh" 0 "$PROBE_T20" 6
_h2t9_write_probe_mock "$TMPDIR_T20/test_pool_6.sh" 0 "$PROBE_T20" 6

SLOT_LOG_T20="$TMPDIR_T20/slot-events.log"

t20_rc=0
t20_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T20" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T20/pool-semaphore.lock" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_SLOT_EVENT_LOG="$SLOT_LOG_T20" \
    bash "$RUN_ALL" "$TMPDIR_T20" 2>&1)" || t20_rc=$?

t20_peak="$(grep -oE 'shells=[0-9]+' <<<"$t20_out" | head -1 | cut -d= -f2)" || true

if [ -n "$t20_peak" ] && [ "$t20_peak" -le 2 ] 2>/dev/null; then
    assert "T20a: peak concurrent worker shells <= 2 (the throttle cap; got: $t20_peak)" true
else
    assert "T20a: peak concurrent worker shells <= 2 (the throttle cap) (got: $t20_out)" false
fi

if [ -n "$t20_peak" ] && [ "$t20_peak" -ge 2 ] 2>/dev/null; then
    assert "T20b: peak concurrent worker shells >= 2 (INV-3 at the worker-shell level; got: $t20_peak)" true
else
    assert "T20b: peak concurrent worker shells >= 2 (INV-3 at the worker-shell level) (got: $t20_out)" false
fi

t20_pool_max="$(cat "$PROBE_T20/max" 2>/dev/null || echo 0)"
t20_pool_met="$(_h2t9_probe_count "$PROBE_T20" met)"
t20_pool_exhausted="$(_h2t9_probe_count "$PROBE_T20" exhausted)"
assert "T20c: mock CUR/MAX real-overlap counter shows max-concurrency >= 2 (got: $t20_pool_max; successor rendezvous: $t20_pool_met met, $t20_pool_exhausted exhausted)" \
    test "$t20_pool_max" -ge 2

if [ -s "$SLOT_LOG_T20" ] && grep -q 'ACQUIRE' "$SLOT_LOG_T20"; then
    assert "T20d: REIFY_SLOT_EVENT_LOG contains an ACQUIRE entry (slot_acquire still the host-global gate, INV-1)" true
else
    assert "T20d: REIFY_SLOT_EVENT_LOG contains an ACQUIRE entry (slot_acquire still the host-global gate, INV-1) (got: $(cat "$SLOT_LOG_T20" 2>/dev/null))" false
fi

if [[ "$t20_out" == *"=== Summary: 6 discovered, 0 failed ==="* ]]; then
    assert "T20e: byte-exact Summary line (6 discovered, 0 failed)" true
else
    assert "T20e: byte-exact Summary line (6 discovered, 0 failed) (got: $t20_out)" false
fi

assert "T20f: run_all.sh exits 0 (all 6 pool members pass)" \
    test "$t20_rc" -eq 0

# -- Test 21: H2 Phase-1 fork-EAGAIN degrade-not-abort --------------------------
# Task #5129 (PRD docs/prds/run-all-pool-contention-tiering-fix.md §9 L1,
# esc-3848): a real async `( ) &` fork EAGAIN is uncatchable/fatal in bash
# (verified empirically -- exit 254 even under `set +e`), so it is exercised
# here via a deterministic fault-injection seam
# (REIFY_RUN_ALL_POOL_FORK_FAIL_MEMBER) rather than real resource exhaustion.
# Proves a single member's simulated fork failure degrades THAT member to a
# failure (through the existing .out/.rc per-member protocol) and lets the
# suite COMPLETE with the byte-identical Summary/FAILED contract, instead of
# aborting the whole run.
echo ""
echo "--- Test 21: H2 Phase-1 fork-EAGAIN degrade-not-abort ---"

TMPDIR_T21="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T21")

# Fixture: 3 `pool` members. test_pool_2.sh is an exit-1 mock -- Phase 1
# never actually runs it (the fault-injection seam intercepts it before
# spawn), but Phase 2.5 retries EVERY failed pool member serially
# (VERBATIM, INV-2), and that retry DOES run the real exit-1 mock body --
# so the degraded member lands deterministically in hard FAILED, not
# FLAKY. test_pool_1/3 are ordinary exit-0 mocks.
MANIFEST_T21="$TMPDIR_T21/classification.manifest"
cat > "$MANIFEST_T21" <<'EOF'
test_pool_1.sh pool
test_pool_2.sh pool
test_pool_3.sh pool
EOF
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T21/test_pool_1.sh"
printf '#!/usr/bin/env bash\nexit 1\n' > "$TMPDIR_T21/test_pool_2.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T21/test_pool_3.sh"
chmod +x "$TMPDIR_T21/test_pool_1.sh" "$TMPDIR_T21/test_pool_2.sh" "$TMPDIR_T21/test_pool_3.sh"

t21_rc=0
t21_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T21" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T21/pool.lock" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_POOL_FORK_FAIL_MEMBER=test_pool_2.sh \
    bash "$RUN_ALL" "$TMPDIR_T21" 2>&1)" || t21_rc=$?

# 21a: the suite COMPLETED (exit 1 -- one real failure), not aborted (no
# bare exit 254 / missing Summary).
assert "T21a: run_all.sh exits 1 (suite completed, did not abort)" \
    test "$t21_rc" -eq 1

if [[ "$t21_out" == *"ERROR: run_all.sh pool: fork() EAGAIN for test_pool_2.sh under load -- degrading this member to a failure"* ]]; then
    assert "T21b: fork-EAGAIN degrade diagnostic names test_pool_2.sh" true
else
    assert "T21b: fork-EAGAIN degrade diagnostic names test_pool_2.sh (got: $t21_out)" false
fi

if [[ "$t21_out" == *"=== Summary: 3 discovered, 1 failed ==="* ]]; then
    assert "T21c: byte-exact Summary line (3 discovered, 1 failed)" true
else
    assert "T21c: byte-exact Summary line (3 discovered, 1 failed) (got: $t21_out)" false
fi

if grep -qE '^FAILED .*test_pool_2\.sh' <<<"$t21_out"; then
    assert "T21d: ^FAILED classifier marker names test_pool_2.sh" true
else
    assert "T21d: ^FAILED classifier marker names test_pool_2.sh (got: $t21_out)" false
fi

if grep -qE '^=== FAILED:.*test_pool_2\.sh' <<<"$t21_out"; then
    assert "T21e: === FAILED: human line names test_pool_2.sh" true
else
    assert "T21e: === FAILED: human line names test_pool_2.sh (got: $t21_out)" false
fi

if [[ "$t21_out" == *"RESULT: PASS (test_pool_1.sh)"* ]] && [[ "$t21_out" == *"RESULT: PASS (test_pool_3.sh)"* ]]; then
    assert "T21f: the other pool members ran and passed (test_pool_1.sh, test_pool_3.sh)" true
else
    assert "T21f: the other pool members ran and passed (test_pool_1.sh, test_pool_3.sh) (got: $t21_out)" false
fi

t21_headers="$(grep -E '^--- Running: ' <<<"$t21_out" | sed -E 's/^--- Running: (.*) ---$/\1/')" || true
t21_expected=$'test_pool_1.sh\ntest_pool_2.sh\ntest_pool_3.sh'
if [ "$t21_headers" = "$t21_expected" ]; then
    assert "T21g: discovered-order headers match sorted order" true
else
    assert "T21g: discovered-order headers match sorted order (got: $t21_headers)" false
fi

# 21h: happy-path non-regression -- WITHOUT the seam, an all-exit-0
# variant of the same 3-member fixture emits no degrade marker and
# exits 0.
TMPDIR_T21H="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T21H")
MANIFEST_T21H="$TMPDIR_T21H/classification.manifest"
cat > "$MANIFEST_T21H" <<'EOF'
test_pool_1.sh pool
test_pool_2.sh pool
test_pool_3.sh pool
EOF
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T21H/test_pool_1.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T21H/test_pool_2.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T21H/test_pool_3.sh"
chmod +x "$TMPDIR_T21H/test_pool_1.sh" "$TMPDIR_T21H/test_pool_2.sh" "$TMPDIR_T21H/test_pool_3.sh"

t21h_rc=0
t21h_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA -u REIFY_RUN_ALL_POOL_FORK_FAIL_MEMBER \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T21H" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T21H/pool.lock" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    bash "$RUN_ALL" "$TMPDIR_T21H" 2>&1)" || t21h_rc=$?

if [[ "$t21h_out" != *"ERROR: run_all.sh pool: fork() EAGAIN"* ]]; then
    assert "T21h: seam-off all-pass fixture emits no fork-EAGAIN degrade marker" true
else
    assert "T21h: seam-off all-pass fixture emits no fork-EAGAIN degrade marker (got: $t21h_out)" false
fi

assert "T21h: seam-off all-pass fixture exits 0" \
    test "$t21h_rc" -eq 0

# -- Test 22: H2 Phase-1 single-writer progress heartbeat -----------------------
# Task 5130 (PRD docs/prds/run-all-pool-contention-tiering-fix.md §9 L2):
# proves a SINGLE-WRITER background printer emits an `INFO: run_all.sh pool
# progress: X/Y complete, elapsed Ns` heartbeat on STDERR at least every
# REIFY_RUN_ALL_PROGRESS_SECS seconds, so a contended/slow Phase-1 pool is
# attributable on the live verify stream instead of a silent black box
# (Phase-1 output is otherwise buffered until Phase 3). Also proves the line
# is marker-safe (INV-4: no @@REIFY_CLOCK_ token, never a forbidden
# line-anchored prefix) and additive/conditional (a fast pool with a high
# interval emits no line at all -- the printer sleeps-FIRST).
echo ""
echo "--- Test 22: H2 Phase-1 single-writer progress heartbeat ---"

# Marker-safety token, assembled at runtime (mirrors
# test_run_all_clock_marker_sanitize.sh's CP idiom) so THIS file's own
# stdout (this comment / the assert description strings below) is never
# itself a leak source when the real pool re-emits this file's output.
T22_CP='@@REIFY_CLOCK_'

# -- Slow-pool fixture: REIFY_RUN_ALL_PROGRESS_SECS=1, one `pool` member
# that sleeps 3s -- long enough for the 1s-cadence printer to fire at
# least once before the member completes. stdout/stderr captured into
# SEPARATE files so the INV-4 stream assertion (b) is meaningful.
TMPDIR_T22="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T22")
MANIFEST_T22="$TMPDIR_T22/classification.manifest"
cat > "$MANIFEST_T22" <<'EOF'
test_pool_1.sh pool
EOF
printf '#!/usr/bin/env bash\nsleep 3\nexit 0\n' > "$TMPDIR_T22/test_pool_1.sh"
chmod +x "$TMPDIR_T22/test_pool_1.sh"

T22_STDOUT="$TMPDIR_T22/stdout.txt"
T22_STDERR="$TMPDIR_T22/stderr.txt"
t22_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T22" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T22/pool.lock" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_PROGRESS_SECS=1 \
    bash "$RUN_ALL" "$TMPDIR_T22" >"$T22_STDOUT" 2>"$T22_STDERR" || t22_rc=$?

if grep -qE '^INFO: run_all\.sh pool progress: [0-9]+/[0-9]+ complete, elapsed [0-9]+s$' "$T22_STDERR"; then
    assert "T22a: stderr has >=1 pool-progress heartbeat line (slow pool, 1s cadence)" true
else
    assert "T22a: stderr has >=1 pool-progress heartbeat line (slow pool, 1s cadence) (got stderr: $(sed 's/^/  | /' "$T22_STDERR"))" false
fi

if grep -qE '^INFO: run_all\.sh pool progress: ' "$T22_STDOUT"; then
    assert "T22b: pool-progress line is on stderr, NOT stdout (INV-4 stream) (got stdout: $(sed 's/^/  | /' "$T22_STDOUT"))" false
else
    assert "T22b: pool-progress line is on stderr, NOT stdout (INV-4 stream)" true
fi

if grep -F "${T22_CP}" "$T22_STDERR" >/dev/null 2>&1 || grep -F "${T22_CP}" "$T22_STDOUT" >/dev/null 2>&1; then
    assert "T22c: pool-progress output contains no @@REIFY_CLOCK_ token (marker-safe, INV-4) (got stderr: $(sed 's/^/  | /' "$T22_STDERR"); stdout: $(sed 's/^/  | /' "$T22_STDOUT"))" false
else
    assert "T22c: pool-progress output contains no @@REIFY_CLOCK_ token (marker-safe, INV-4)" true
fi

t22_progress_lines="$(grep -E 'pool progress:' "$T22_STDERR" || true)"
if [ -n "$t22_progress_lines" ] && ! grep -qvE '^INFO: ' <<<"$t22_progress_lines"; then
    assert "T22d: every pool-progress line starts with 'INFO: ' (never --- Running: / FAILED / ===)" true
else
    assert "T22d: every pool-progress line starts with 'INFO: ' (never --- Running: / FAILED / ===) (got: $t22_progress_lines)" false
fi

if [[ "$(cat "$T22_STDOUT")" == *"=== Summary: 1 discovered, 0 failed ==="* ]]; then
    assert "T22e: byte-exact Summary line intact (1 discovered, 0 failed)" true
else
    assert "T22e: byte-exact Summary line intact (1 discovered, 0 failed) (got: $(sed 's/^/  | /' "$T22_STDOUT"))" false
fi

assert "T22f: run_all.sh exits 0 (slow pool member passes)" \
    test "$t22_rc" -eq 0

# -- Fast-pool fixture + a high interval: no progress line at all
# (conditional / non-vacuous -- proves the printer doesn't spam every run).
TMPDIR_T22F="$(mktemp -d)"
_TMPDIRS+=("$TMPDIR_T22F")
MANIFEST_T22F="$TMPDIR_T22F/classification.manifest"
cat > "$MANIFEST_T22F" <<'EOF'
test_pool_1.sh pool
EOF
printf '#!/usr/bin/env bash\nexit 0\n' > "$TMPDIR_T22F/test_pool_1.sh"
chmod +x "$TMPDIR_T22F/test_pool_1.sh"

T22F_STDERR="$TMPDIR_T22F/stderr.txt"
t22f_rc=0
env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
    RUN_ALL_CLASSIFICATION_MANIFEST="$MANIFEST_T22F" \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T22F/pool.lock" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    REIFY_RUN_ALL_PROGRESS_SECS=3600 \
    bash "$RUN_ALL" "$TMPDIR_T22F" >/dev/null 2>"$T22F_STDERR" || t22f_rc=$?

if grep -q 'pool progress:' "$T22F_STDERR"; then
    assert "T22g: fast pool + high interval emits NO pool-progress line (got: $(sed 's/^/  | /' "$T22F_STDERR"))" false
else
    assert "T22g: fast pool + high interval emits NO pool-progress line" true
fi

# -- Summary --------------------------------------------------------------------
test_summary
