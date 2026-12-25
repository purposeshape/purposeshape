#!/usr/bin/env bash
# run-all-bucket: pool
# pool: temp fixtures with private pool locks and a per-test FLAKY ledger in the fixture's temp dir; no real CPU burn, no cgroups.
#
# Tests for tests/infra/run_all.sh's serial retry-once and FLAKY ledger (split
# out of test_run_all.sh by task 8696): a failed pool member and a failed
# intra-run-serial member get one serial retry, a pass on retry prints the
# `=== FLAKY` line, and the durable FLAKY ledger persists it (jq-gated). Most
# sub-cases set their own REIFY_RUN_ALL_FLAKY_LEDGER inline, which wins over
# the preamble lib's suite-wide isolation export; T27b and T27d inherit that
# export. Every sub-case drives run_all.sh on a temp fixture dir, never the
# real tests/infra/, which would recurse (this file is itself discovered
# there). It shares run_all_test_preamble_lib.sh with test_run_all.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# The shared preamble (see run_all_test_preamble_lib.sh's header for what it provides).
[ -f "$SCRIPT_DIR/run_all_test_preamble_lib.sh" ] || { echo "ERROR: run_all_test_preamble_lib.sh not found at $SCRIPT_DIR/run_all_test_preamble_lib.sh"; exit 1; }
source "$SCRIPT_DIR/run_all_test_preamble_lib.sh"
run_all_test_require_inputs

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== run_all.sh serial retry-once + FLAKY ledger tests ==="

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

# -- Summary --------------------------------------------------------------------
test_summary
