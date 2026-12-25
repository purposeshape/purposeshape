#!/usr/bin/env bash
# run-all-bucket: pool
# pool: temp fixtures run serially (subset branch, host-exclusive members) or under private pool locks; no real CPU burn, no cgroups.
#
# Tests for tests/infra/run_all.sh's member-subset knob and FAIL-detail
# re-emission (split out of test_run_all.sh by task 8696): the
# REIFY_RUN_ALL_MEMBER_SUBSET knob, clock-marker sanitization on the subset
# branch, structured FAIL-detail re-emission on every branch (the dedicated
# serial subset branch included) and the REIFY_RUN_ALL_SUBSET_COUNT_ONLY
# count-only probe. Every sub-case drives run_all.sh on a temp fixture dir,
# never the real tests/infra/, which would recurse (this file is itself
# discovered there). T29/T30 keep their self-pollution rule: live clock
# tokens are assembled at runtime, never written literally. It shares
# run_all_test_preamble_lib.sh with test_run_all.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# The shared preamble (see run_all_test_preamble_lib.sh's header for what it provides).
[ -f "$SCRIPT_DIR/run_all_test_preamble_lib.sh" ] || { echo "ERROR: run_all_test_preamble_lib.sh not found at $SCRIPT_DIR/run_all_test_preamble_lib.sh"; exit 1; }
source "$SCRIPT_DIR/run_all_test_preamble_lib.sh"
run_all_test_require_inputs

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

echo "=== run_all.sh member-subset + FAIL-detail tests ==="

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
classification_stamp_bucket host-exclusive "$TMPDIR_T28A/test_alpha.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T28A/test_beta.sh"
t26a_out="$(REIFY_RUN_ALL_MEMBER_SUBSET="test_alpha.sh" env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T28A" 2>&1)" || t26a_rc=$?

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
classification_stamp_bucket host-exclusive "$TMPDIR_T28B/test_alpha.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T28B/test_beta.sh"
REIFY_RUN_ALL_MEMBER_SUBSET="test_alpha.sh test_ghost.sh" \
    env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T28B" >/dev/null 2>"$T28B_STDERR" || t26b_rc=$?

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
classification_stamp_bucket host-exclusive "$TMPDIR_T28C/test_alpha.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T28C/test_beta.sh"
t26c_out="$(env -u REIFY_RUN_ALL_MEMBER_SUBSET \
    REIFY_RUN_ALL_POOL_LOCK="$TMPDIR_T28C/pool.lock" \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T28C" 2>&1)" || t26c_rc=$?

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
# the real outer run_all.sh re-emits this file's own captured output.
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
classification_stamp_bucket host-exclusive "$TMPDIR_T29/test_marker.sh"
t27_out="$(REIFY_RUN_ALL_MEMBER_SUBSET="test_marker.sh" env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T29" 2>&1)" || t27_rc=$?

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

# -- 30a: non-retried `.out` site -- a host-exclusive (serial, never retried) member,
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
classification_stamp_bucket host-exclusive "$TMPDIR_T30A/test_kloc.sh"
t30a_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T30A" 2>&1)" || t30a_rc=$?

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


cat > "$TMPDIR_T30F/test_pool_kloc.sh" <<'MOCKEOF'
#!/usr/bin/env bash
echo "HARNESS_KLOC_CAP FAIL crate=synth file=crates/foo/src/harness_big.rs reason=exceeds-cap lines=21000 cap=20000"
exit 1
MOCKEOF
chmod +x "$TMPDIR_T30F/test_pool_kloc.sh"

t30f_rc=0
classification_stamp_bucket pool "$TMPDIR_T30F/test_pool_kloc.sh"
t30f_out="$(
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
classification_stamp_bucket host-exclusive "$TMPDIR_T30B/test_many_fails.sh"
t30b_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T30B" 2>&1)" || t30b_rc=$?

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

classification_stamp_bucket host-exclusive "$TMPDIR_T30C/test_ok1.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T30C/test_ok2.sh"
t30c_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T30C" 2>&1)" || true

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
classification_stamp_bucket host-exclusive "$TMPDIR_T30D/test_silent_fail.sh"
t30d_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T30D" 2>&1)" || t30d_rc=$?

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
# source when the real outer run_all.sh re-emits this file's own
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
classification_stamp_bucket host-exclusive "$TMPDIR_T30E/test_clockmark.sh"
t30e_out="$(env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T30E" 2>&1)" || t30e_rc=$?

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
classification_stamp_bucket host-exclusive "$TMPDIR_T30H/test_subset_kloc.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T30H/test_other.sh"
t30h_out="$(REIFY_RUN_ALL_MEMBER_SUBSET="test_subset_kloc.sh" env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T30H" 2>&1)" || t30h_rc=$?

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
classification_stamp_bucket host-exclusive "$TMPDIR_T31A/test_ra_co_present.sh"
classification_stamp_bucket host-exclusive "$TMPDIR_T31A/test_ra_co_other.sh"
t31a_out="$(REIFY_RUN_ALL_SUBSET_COUNT_ONLY=1 \
    REIFY_RUN_ALL_MEMBER_SUBSET="test_ra_co_present.sh test_ra_co_bogus.sh" \
    env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T31A" 2>&1)" || t31a_rc=$?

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
classification_stamp_bucket host-exclusive "$TMPDIR_T31B/test_ra_co_present.sh"
t31b_out="$(env -u REIFY_RUN_ALL_MEMBER_SUBSET \
    REIFY_RUN_ALL_SUBSET_COUNT_ONLY=1 \
    env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA bash "$RUN_ALL" "$TMPDIR_T31B" 2>&1)" || t31b_rc=$?

if [[ "$t31b_out" == *"@@REIFY_RUN_ALL_SUBSET_MATCHED=0@@"* ]]; then
    assert "T31b: empty subset under count-only reports matched=0" true
else
    assert "T31b: empty subset under count-only reports matched=0 (got: $t31b_out)" false
fi

assert "T31b: empty-subset count-only probe exits 0" \
    test "$t31b_rc" -eq 0

assert "T31b: present member NOT executed under empty-subset count-only (sentinel absent)" \
    test ! -f "$TMPDIR_T31B/ran_present"

# -- Summary --------------------------------------------------------------------
test_summary
