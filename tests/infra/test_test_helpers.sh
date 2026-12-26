#!/usr/bin/env bash
# run-all-bucket: pool
# Unit tests for tests/infra/test_helpers.sh shared test helper module.
# Uses bare bash conditionals (not the assert function being tested) to avoid
# circular dependency.
# The warm-lane isolation facility is tested in test_test_helpers_warm_lane.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
HELPER_FILE="$SCRIPT_DIR/test_helpers.sh"

T_PASS=0
T_FAIL=0

check() {
    local desc="$1"
    local ok="$2"
    if [ "$ok" = "true" ]; then
        echo "  PASS: $desc"
        T_PASS=$((T_PASS + 1))
    else
        echo "  FAIL: $desc"
        T_FAIL=$((T_FAIL + 1))
    fi
}

echo "=== test_helpers.sh unit tests ==="

# -- Test (a): test_helpers.sh exists ------------------------------------------
echo ""
echo "--- Test a: test_helpers.sh exists ---"

if [ -f "$HELPER_FILE" ]; then ok=true; else ok=false; fi
check "test_helpers.sh file exists" "$ok"

# -- Test (b): test_helpers.sh is sourceable -----------------------------------
echo ""
echo "--- Test b: test_helpers.sh is sourceable ---"

if bash -c "source '$HELPER_FILE'" >/dev/null 2>&1; then ok=true; else ok=false; fi
check "test_helpers.sh can be sourced without error" "$ok"

# -- Test (c): PASS and FAIL initialized to 0 after sourcing ------------------
echo ""
echo "--- Test c: PASS and FAIL initialized to 0 ---"

result=$(bash -c "source '$HELPER_FILE' && echo \"\$PASS:\$FAIL\"" 2>/dev/null || echo "ERROR")
if [ "$result" = "0:0" ]; then
    check "PASS=0 and FAIL=0 after sourcing" "true"
else
    check "PASS=0 and FAIL=0 after sourcing (got: $result)" "false"
fi

# -- Test (d): assert function is defined --------------------------------------
echo ""
echo "--- Test d: assert function defined ---"

if bash -c "source '$HELPER_FILE' && declare -f assert >/dev/null" 2>/dev/null; then ok=true; else ok=false; fi
check "assert function is defined after sourcing" "$ok"

# -- Test (e): test_summary function is defined --------------------------------
echo ""
echo "--- Test e: test_summary function defined ---"

if bash -c "source '$HELPER_FILE' && declare -f test_summary >/dev/null" 2>/dev/null; then ok=true; else ok=false; fi
check "test_summary function is defined after sourcing" "$ok"

# -- Test (f): source guard prevents double-sourcing side effects --------------
echo ""
echo "--- Test f: source guard prevents double-sourcing ---"

# Source twice: PASS counter should still be 0 (no re-init).
# Set PASS=42 between sourcing to detect re-initialization.
result=$(bash -c "
    source '$HELPER_FILE'
    PASS=42
    source '$HELPER_FILE'
    echo \"\$PASS\"
" 2>/dev/null || echo "ERROR")
if [ "$result" = "42" ]; then
    check "source guard preserves PASS on double-source" "true"
else
    check "source guard preserves PASS on double-source (got: $result)" "false"
fi

# -- Test (g): assert increments PASS on success -------------------------------
echo ""
echo "--- Test g: assert increments PASS on success ---"

result=$(bash -c "
    source '$HELPER_FILE'
    assert 'should pass' true >/dev/null
    echo \"\$PASS\"
" 2>/dev/null || echo "ERROR")
if [ "$result" = "1" ]; then
    check "assert increments PASS on success" "true"
else
    check "assert increments PASS on success (got: $result)" "false"
fi

# -- Test (h): assert increments FAIL on failure -------------------------------
echo ""
echo "--- Test h: assert increments FAIL on failure ---"

result=$(bash -c "
    source '$HELPER_FILE'
    assert 'should fail' false >/dev/null
    echo \"\$FAIL\"
" 2>/dev/null || echo "ERROR")
if [ "$result" = "1" ]; then
    check "assert increments FAIL on failure" "true"
else
    check "assert increments FAIL on failure (got: $result)" "false"
fi

# -- Test (i): assert prints PASS/FAIL prefix ----------------------------------
echo ""
echo "--- Test i: assert prints correct prefix ---"

pass_output=$(bash -c "source '$HELPER_FILE' && assert 'my test' true" 2>/dev/null || echo "")
if grep -q "PASS: my test" <<<"$pass_output"; then
    check "assert prints 'PASS: <desc>' on success" "true"
else
    check "assert prints 'PASS: <desc>' on success (got: $pass_output)" "false"
fi

fail_output=$(bash -c "source '$HELPER_FILE' && assert 'my test' false" 2>/dev/null || echo "")
if grep -q "FAIL: my test" <<<"$fail_output"; then
    check "assert prints 'FAIL: <desc>' on failure" "true"
else
    check "assert prints 'FAIL: <desc>' on failure (got: $fail_output)" "false"
fi

# -- Test (j): test_summary exits 0 when FAIL=0 -------------------------------
echo ""
echo "--- Test j: test_summary exits 0 when no failures ---"

rc=0
bash -c "source '$HELPER_FILE' && assert 'passing' true && test_summary" >/dev/null 2>&1 || rc=$?
if [ "$rc" -eq 0 ]; then
    check "test_summary exits 0 when FAIL=0" "true"
else
    check "test_summary exits 0 when FAIL=0 (got rc=$rc)" "false"
fi

# -- Test (k): test_summary exits 1 when FAIL>0 and prints results ------------
echo ""
echo "--- Test k: test_summary exits 1 when failures present ---"

rc=0
summary_output=$(bash -c "source '$HELPER_FILE' && assert 'failing' false && test_summary" 2>/dev/null || rc=$?)
# rc should be non-zero (exit 1 from test_summary)
# Note: bash -c exits with the exit code of test_summary
rc=0
summary_output=$(bash -c "source '$HELPER_FILE' && assert 'failing' false && test_summary" 2>&1) || rc=$?
if [ "$rc" -eq 1 ]; then
    check "test_summary exits 1 when FAIL>0" "true"
else
    check "test_summary exits 1 when FAIL>0 (got rc=$rc)" "false"
fi

if grep -q "Results:.*passed.*failed" <<<"$summary_output"; then
    check "test_summary prints results line" "true"
else
    check "test_summary prints results line (got: $summary_output)" "false"
fi

# -- Test (l): assert() survives a mktemp failure and reaches test_summary ----
# (task 6363). assert()'s fallback path (mktemp fails -> _f="" -> /dev/null
# redirect) exists so a suite doesn't spuriously die when TMPDIR is
# unwritable/full. But assert()'s last statement,
# `[ -n "$_f" ] && rm -f "$_f"`, returns the exit status of that `[ -n ]`
# test when _f is empty -- i.e. assert() itself returns 1 -- and every
# caller runs assert as a bare simple command under `set -euo pipefail`, so
# the shell exits at the very first assertion, before test_summary ever
# runs. This test forces a REAL mktemp failure and checks the suite reaches
# a sentinel between two asserts, calls test_summary, prints a "Results:"
# line, and exits 0.
#
# Forced via TMPDIR=/dev/null/nope (the same idiom test_portable_timeout.sh
# Test 10/11 uses), NOT a `mktemp() { return 1; }` shell-function stub: a
# stub only shadows mktemp for callers that invoke it as a bare `mktemp`, so
# it silently stops covering anything the moment assert() is hardened to
# `command mktemp`, `\mktemp`, or an absolute path -- at which point mktemp
# would quietly succeed, $_f would be non-empty, and every check below would
# still pass, but vacuously (exercising the mktemp-succeeds path instead of
# the fallback this test exists to cover). TMPDIR=/dev/null/nope breaks
# mktemp itself, so it cannot be bypassed that way.
#
# BROKEN_TMPDIR and mktemp_failure_observed are shared with Test (l2) below and
# the liveness control in Test (l4): ONE definition of each, so the forcing
# mechanism and the non-vacuity discriminator cannot silently drift out of
# step with each other across several hand-copied call sites (task 6363
# amendment).
BROKEN_TMPDIR=/dev/null/nope

# Takes the captured sub-shell output as its ONE argument and greps it through
# a here-string, never a pipe: grep -q exits at its first match, so under this
# suite's pipefail a still-writing producer's SIGPIPE turns a present needle
# into 141, i.e. "absent" (task 12357). Any other arity is refused with rc 2,
# so a reintroduced piped call fails loudly instead of reading stdin and
# flaking. Matches the forced template
# PATH ($BROKEN_TMPDIR), not the bare word "mktemp" and not mktemp's English
# message text ("failed to create file..."): Test (l4) below proved the bare
# word is inert -- it self-matches an assert *description* that merely
# mentions "mktemp", not just a genuine mktemp failure. The path beats the
# message text too: it is interpolated by mktemp and never translated, while
# the message is a translatable coreutils string that a locale probe
# (LC_ALL=C / en_US.UTF-8 / de_DE.UTF-8) showed varying in its surrounding
# quote glyphs. Tying the needle to $BROKEN_TMPDIR also keeps needle and
# forcing-mechanism in lockstep. Task 6363 amendment.
mktemp_failure_observed() {
    if [ "$#" -ne 1 ]; then
        echo "mktemp_failure_observed: takes the captured output as its one argument (got $# args)" >&2
        return 2
    fi
    grep -qF -- "$BROKEN_TMPDIR" <<<"$1"
}

echo ""
echo "--- Test l: assert() survives mktemp failure, reaches test_summary (task 6363) ---"

rc=0
mtf_out=$(TMPDIR="$BROKEN_TMPDIR" bash -c "
    set -euo pipefail
    source '$HELPER_FILE'
    assert 'first assert under tmpfile fallback' true
    echo 'REACHED-SECOND-STATEMENT'
    assert 'second assert' true
    test_summary
" 2>&1) || rc=$?

if [ "$rc" -eq 0 ]; then
    check "assert survives mktemp failure: test_summary exits 0 (got rc=$rc)" "true"
else
    check "assert survives mktemp failure: test_summary exits 0 (got rc=$rc, output: $mtf_out)" "false"
fi

if grep -q "REACHED-SECOND-STATEMENT" <<<"$mtf_out"; then
    check "assert survives mktemp failure: suite reaches the statement after the first assert" "true"
else
    check "assert survives mktemp failure: suite reaches the statement after the first assert (got: $mtf_out)" "false"
fi

if grep -q "Results: 2 passed, 0 failed" <<<"$mtf_out"; then
    check "assert survives mktemp failure: test_summary prints Results line" "true"
else
    check "assert survives mktemp failure: test_summary prints Results line (got: $mtf_out)" "false"
fi

# Non-vacuity control: proves the sub-shell's mktemp genuinely failed (mktemp
# prints its own "mktemp: failed to create file..." diagnostic to stderr,
# captured above by the outer `2>&1`), so the three checks just above are
# known to have exercised the fallback path and not a mktemp-succeeded path
# that happens to look the same.
if mktemp_failure_observed "$mtf_out"; then
    check "assert survives mktemp failure: sub-shell's mktemp genuinely failed (non-vacuity)" "true"
else
    check "assert survives mktemp failure: sub-shell's mktemp genuinely failed (non-vacuity) (got: $mtf_out)" "false"
fi

# -- Test (l2): assert() FAIL branch survives the same mktemp failure --------
# (task 6363 amendment). Test (l) only exercises the PASS branch under the
# mktemp-failure fallback. The FAIL branch has its own branch-specific logic
# -- the `[ -n "$_f" ] && [ -s "$_f" ]` evidence-dump guard, which must be
# skipped (not error) when $_f is empty, plus the FAIL counter and
# test_summary's `exit 1` -- none of which Test (l)'s all-PASS run touches.
# A regression that made the dump guard fire on an empty $_f would either
# abort before REACHED-AFTER-FAIL (already caught by the same shape of check
# as Test (l)) or wrongly print a dump marker with nothing to dump.
echo ""
echo "--- Test l2: assert() FAIL branch survives mktemp failure, dump guard skips cleanly (task 6363) ---"

rc=0
mtf_fail_out=$(TMPDIR="$BROKEN_TMPDIR" bash -c "
    set -euo pipefail
    source '$HELPER_FILE'
    assert 'passing assert under tmpfile fallback' true
    _l2_boom() { printf 'l2 stderr needle\n' >&2; return 1; }
    assert 'failing assert under tmpfile fallback' _l2_boom
    echo 'REACHED-AFTER-FAIL'
    test_summary
" 2>&1) || rc=$?

# test_summary exits 1 whenever FAIL>0 -- expected here, since the second
# assert above is deliberately failing. The regression this closes is dying
# at the assert call itself (before REACHED-AFTER-FAIL / test_summary), not
# this expected nonzero exit -- the next check distinguishes the two.
if [ "$rc" -eq 1 ]; then
    check "assert FAIL under mktemp failure: test_summary still runs and exits 1 (got rc=$rc)" "true"
else
    check "assert FAIL under mktemp failure: test_summary still runs and exits 1 (got rc=$rc, output: $mtf_fail_out)" "false"
fi

if grep -q "REACHED-AFTER-FAIL" <<<"$mtf_fail_out"; then
    check "assert FAIL under mktemp failure: suite reaches the statement after the failing assert" "true"
else
    check "assert FAIL under mktemp failure: suite reaches the statement after the failing assert (got: $mtf_fail_out)" "false"
fi

if grep -qF "  FAIL: failing assert under tmpfile fallback" <<<"$mtf_fail_out"; then
    check "assert FAIL under mktemp failure: byte-identical FAIL line still emitted" "true"
else
    check "assert FAIL under mktemp failure: byte-identical FAIL line still emitted (got: $mtf_fail_out)" "false"
fi

if grep -q "Results: 1 passed, 1 failed" <<<"$mtf_fail_out"; then
    check "assert FAIL under mktemp failure: test_summary prints the correct Results line" "true"
else
    check "assert FAIL under mktemp failure: test_summary prints the correct Results line (got: $mtf_fail_out)" "false"
fi

# The dump guard must be FALSE when $_f is empty, so no captured-output dump
# is attempted (mechanically, none is even possible: there is no tmpfile).
if grep -qF "assert: captured output" <<<"$mtf_fail_out"; then
    check "assert FAIL under mktemp failure: no captured-output dump is attempted (no tmpfile exists) (got: $mtf_fail_out)" "false"
else
    check "assert FAIL under mktemp failure: no captured-output dump is attempted (no tmpfile exists)" "true"
fi

if mktemp_failure_observed "$mtf_fail_out"; then
    check "assert FAIL under mktemp failure: sub-shell's mktemp genuinely failed (non-vacuity)" "true"
else
    check "assert FAIL under mktemp failure: sub-shell's mktemp genuinely failed (non-vacuity) (got: $mtf_fail_out)" "false"
fi

# -- Test (l3): assert() survives an rm failure on the mktemp-SUCCEEDED path -
# (task 6363 amendment). Test (l)/(l2) force mktemp itself to fail, so $_f is
# always empty and `[ -n "$_f" ] && rm -f "$_f"` short-circuits before ever
# calling rm. A separate failure mode reaches the rm call: mktemp succeeds
# ($_f is non-empty) but the subsequent `rm -f "$_f"` itself fails -- e.g. a
# read-only or immutable TMPDIR. `rm -f "$_f"` is the command following the
# final `&&` in that list, so under `set -e` ITS failure alone used to abort
# the caller right there, before assert()'s trailing `return 0` was ever
# reached -- the same class of bug as Test (l), on a different trigger.
# Stubs `rm` as a shell function (not TMPDIR=/dev/null/nope, which forces
# mktemp -- not rm -- to fail) to force exactly this path. The stub emits a
# unique sentinel to stderr before failing so a non-vacuity check below can
# prove assert() genuinely reached and invoked it -- the same class of
# defence Test (l)/(l2)'s mktemp_failure_observed control gives the
# TMPDIR=/dev/null/nope idiom, applied to this test's own stub-based trigger
# (task 6363 amendment).
echo ""
echo "--- Test l3: assert() survives an rm failure after a successful mktemp (task 6363) ---"

rc=0
rmf_out=$(bash -c "
    set -euo pipefail
    source '$HELPER_FILE'
    rm() { printf 'RM-STUB-INVOKED\n' >&2; return 1; }
    assert 'first assert with failing rm' true
    echo 'REACHED-AFTER-RM-FAILURE'
    test_summary
" 2>&1) || rc=$?

if [ "$rc" -eq 0 ]; then
    check "assert survives rm failure: test_summary exits 0 (got rc=$rc)" "true"
else
    check "assert survives rm failure: test_summary exits 0 (got rc=$rc, output: $rmf_out)" "false"
fi

if grep -q "REACHED-AFTER-RM-FAILURE" <<<"$rmf_out"; then
    check "assert survives rm failure: suite reaches the statement after the assert" "true"
else
    check "assert survives rm failure: suite reaches the statement after the assert (got: $rmf_out)" "false"
fi

if grep -q "Results: 1 passed, 0 failed" <<<"$rmf_out"; then
    check "assert survives rm failure: test_summary prints the correct Results line" "true"
else
    check "assert survives rm failure: test_summary prints the correct Results line (got: $rmf_out)" "false"
fi

# Non-vacuity control: proves the sub-shell's rm stub was genuinely invoked
# (not silently bypassed, e.g. by a future hardening of assert()'s rm call to
# `command rm`/`\rm`/an absolute path -- at which point rm would quietly
# succeed, and the three checks above would still pass, but vacuously). The
# sentinel cannot self-match: no assert description or other helper output
# contains it.
if grep -qF "RM-STUB-INVOKED" <<<"$rmf_out"; then
    check "assert survives rm failure: sub-shell's rm stub was genuinely invoked (non-vacuity)" "true"
else
    check "assert survives rm failure: sub-shell's rm stub was genuinely invoked (non-vacuity) (got: $rmf_out)" "false"
fi

# -- Test (l4): mktemp_failure_observed discriminator is live ----------------
# (task 6363 amendment). The non-vacuity controls in Test (l)/(l2) above can,
# by construction, only ever report "the fallback path was genuinely
# exercised" -- indistinguishable from a discriminator that has stopped
# discriminating anything (e.g. one that would match ANY assert output,
# broken or not). assert_shared_trash_litter_detector_live
# (test_helpers.sh:420-459) is the in-repo precedent for closing exactly this
# gap: prove the checker fires on a synthetic positive AND stays quiet on a
# clean input, so it cannot silently become a dead instrument. This runs Test
# (l)'s EXACT sub-shell body twice -- once forced broken via $BROKEN_TMPDIR,
# once under the ambient (working) TMPDIR where mktemp genuinely succeeds --
# and checks that mktemp_failure_observed fires on the first and not the
# second.
echo ""
echo "--- Test l4: mktemp_failure_observed discriminator is live, not a dead instrument (task 6363) ---"

_l4_broken_out=$(TMPDIR="$BROKEN_TMPDIR" bash -c "
    set -euo pipefail
    source '$HELPER_FILE'
    assert 'first assert under tmpfile fallback' true
    echo 'REACHED-SECOND-STATEMENT'
    assert 'second assert' true
    test_summary
" 2>&1) || true

_l4_ok_out=$(bash -c "
    set -euo pipefail
    source '$HELPER_FILE'
    assert 'first assert under tmpfile fallback' true
    echo 'REACHED-SECOND-STATEMENT'
    assert 'second assert' true
    test_summary
" 2>&1) || true

if mktemp_failure_observed "$_l4_broken_out"; then
    check "mktemp_failure_observed: fires on a genuinely mktemp-broken run" "true"
else
    check "mktemp_failure_observed: fires on a genuinely mktemp-broken run (got: $_l4_broken_out)" "false"
fi

if mktemp_failure_observed "$_l4_ok_out"; then
    check "mktemp_failure_observed: stays quiet on a genuinely mktemp-working run (got: $_l4_ok_out)" "false"
else
    check "mktemp_failure_observed: stays quiet on a genuinely mktemp-working run" "true"
fi

# The two checks below pin the argument-only interface (task 12357). Neither
# interpolates its subject into a description: a FAIL must not dump 1 MiB into
# the verify log, so the rc is the only diagnostic.
#
# (a) The needle sits on line 1 and is followed by far more output than a pipe
# holds. A reader that exits at its first match (grep -q) while the producer is
# still writing kills the producer with SIGPIPE, and pipefail turns that into
# 141 -- "absent" -- although the needle is present. This is the archived
# task-8819 failure made deterministic.
printf -v _l4_tail '%*s' 1048576 ''
_l4_big_out="$_l4_broken_out"$'\n'"$_l4_tail"
_l4_big_rc=0
mktemp_failure_observed "$_l4_big_out" || _l4_big_rc=$?
check "mktemp_failure_observed: fires when the needle on line 1 is followed by more output than a pipe holds (rc=$_l4_big_rc want 0)" "$([ "$_l4_big_rc" -eq 0 ] && echo true || echo false)"

# (b) A piped call with no argument is refused, not silently read from stdin.
# Under pipefail the pipeline status is the rightmost non-zero status, so this
# is the function's own refusal whatever happens to echo.
_l4_pipe_rc=0
echo "$_l4_broken_out" | mktemp_failure_observed 2>/dev/null || _l4_pipe_rc=$?
check "mktemp_failure_observed: a piped call with no argument is refused with rc 2, not read from stdin (rc=$_l4_pipe_rc want 2)" "$([ "$_l4_pipe_rc" -eq 2 ] && echo true || echo false)"

# ==============================================================================
# Test: assert dumps captured output on FAIL (evidence preservation)
# esc-4959-57: assert() historically discarded the asserted command's
# stdout/stderr entirely (`>/dev/null 2>&1`), so a failing infra-test left
# zero diagnostic evidence in the archived verify log (task 4965's quoting
# bug burned ~20h for exactly this reason). These checks pin the fix: on
# FAIL, the captured output must be dumped after the byte-identical
# "  FAIL: <desc>" line; on PASS, output stays byte-identical (no dump,
# proving captured output is swallowed rather than printed); and the
# no-subshell invariant (a checker's parent-shell global mutation survives
# assert) must hold throughout, since asserted checker functions run in the
# parent shell and some mutate parent-shell globals (e.g. the offline
# suite's _OFFLINE_PLAN_CACHE memoization).
# ==============================================================================

echo ""
echo "--- Test: assert dumps captured output on FAIL (evidence preservation) ---"

# Sub-checks 1-3: a failing assert must dump the asserted command's captured
# stdout+stderr instead of silently discarding it, while the "  FAIL: <desc>"
# line itself stays byte-identical (parsed by test_run_all.sh / dark-factory's
# cause_hint). RED on base -- assert currently redirects to /dev/null.
_eb_fail_out=$(bash -c "
    source '$HELPER_FILE'
    _eb_boom() { printf 'EVIDENCE_NEEDLE_%s\n' ABC >&2; return 1; }
    assert 'boom desc' _eb_boom
" 2>&1 || true)

if grep -qF '  FAIL: boom desc' <<<"$_eb_fail_out"; then
    check "FAIL line stays byte-identical when a dump follows" "true"
else
    check "FAIL line stays byte-identical when a dump follows (got: $_eb_fail_out)" "false"
fi

if grep -qF 'EVIDENCE_NEEDLE_ABC' <<<"$_eb_fail_out"; then
    check "assert dumps the failing command's captured stderr needle on FAIL" "true"
else
    check "assert dumps the failing command's captured stderr needle on FAIL (got: $_eb_fail_out)" "false"
fi

if grep -qF 'assert: captured output' <<<"$_eb_fail_out"; then
    check "assert FAIL dump has a stable dump marker (assert: captured output)" "true"
else
    check "assert FAIL dump has a stable dump marker (assert: captured output) (got: $_eb_fail_out)" "false"
fi

# Sub-check 4: byte-identical-green guard -- a PASSING assert's output must
# stay EXACTLY "  PASS: <desc>" with no dump, even though the passing command
# also wrote to stderr (proving the captured output is swallowed into the
# tmpfile, not printed, on the PASS branch).
_eb_pass_out=$(bash -c "
    source '$HELPER_FILE'
    _eb_ok() { printf X >&2; return 0; }
    assert 'ok desc' _eb_ok
" 2>&1 || true)

if [ "$_eb_pass_out" = "  PASS: ok desc" ]; then
    check "PASS output is byte-identical to '  PASS: <desc>' (no dump on PASS)" "true"
else
    check "PASS output is byte-identical to '  PASS: <desc>' (no dump on PASS) (got: $_eb_pass_out)" "false"
fi

# Sub-check 5: no-subshell invariant -- a checker fn that mutates a
# parent-shell global and returns 1 must leave that mutation visible after
# assert returns, proving assert executes "$@" in-shell (redirect only) and
# never wraps it in a command-substitution subshell (which would fork and
# discard the mutation).
_eb_subshell_result=$(bash -c "
    source '$HELPER_FILE'
    _eb_mut_global=0
    _eb_mutator() { _eb_mut_global=1; return 1; }
    assert 'mutator desc' _eb_mutator >/dev/null 2>&1
    echo \"\$_eb_mut_global\"
" 2>/dev/null || echo "ERROR")

if [ "$_eb_subshell_result" = "1" ]; then
    check "no-subshell invariant: checker's parent-shell global mutation survives assert" "true"
else
    check "no-subshell invariant: checker's parent-shell global mutation survives assert (got: $_eb_subshell_result)" "false"
fi

# ==============================================================================
# Test: assert sanitizes a MULTI-LINE description (task 6353)
# assert() historically echoed "  PASS: $desc" / "  FAIL: $desc" with no
# sanitizing, so lines 2+ of a multi-line description printed at COLUMN 0.
# dark-factory's slot-timeout/semaphore classifier is `^[ \t]*`-anchored, so a
# description that interpolates a nested deadline-capable child's COMBINED
# capture put that child's slot-timeout sentinel at column 0 and misclassified
# the whole merge verify as semaphore starvation (task 6353; two live sites --
# test_verify_env_ambient_isolation.sh and run_all_ambient_isolation_lib.sh).
# The fix is structural, in assert() itself: line 1 stays byte-identical and
# lines 2+ carry the same `  | ` prefix assert already applies to a failing
# checker's captured output. `  | ` is a NON-whitespace prefix, which is what
# actually defeats that anchor -- indentation alone does NOT.
#
# These checks use the LOCAL self-hosting check() helper (not assert(), which
# is the unit under test) and drive assert() through the nested
# `bash -c "source '$HELPER_FILE'; ..."` idiom used above, so the nested
# PASS/FAIL counters never pollute this suite's own.
# ==============================================================================

echo ""
echo "--- Test: assert prefixes lines 2+ of a multi-line description (6353) ---"

# Sub-check 1: MULTI-LINE FAIL. Every output line after line 1 that came from
# $desc must begin with the literal `  | `; none may start at column 0. The
# checker is quiet (no output), so assert's own FAIL dump stays absent and the
# only multi-line source is $desc itself.
_ad_fail_out=$(bash -c "
    source '$HELPER_FILE'
    _ad_boom() { return 1; }
    assert \"\$1\" _ad_boom
" _ "$(printf 'line1\nNEEDLE_L2\nNEEDLE_L3')" 2>&1 || true)

_ad_f_col0="$(printf '%s\n' "$_ad_fail_out" | grep -c '^NEEDLE_L' || true)"
_ad_f_pfx="$(printf '%s\n' "$_ad_fail_out" | grep -c '^  | NEEDLE_L' || true)"
_ad_f_l1="$(printf '%s\n' "$_ad_fail_out" | grep -c '^  FAIL: line1$' || true)"
if [ "${_ad_f_col0:-1}" -eq 0 ] && [ "${_ad_f_pfx:-0}" -eq 2 ] && [ "${_ad_f_l1:-0}" -eq 1 ]; then
    ok=true
else
    ok=false
fi
check "6353-a: multi-line FAIL desc keeps line 1 byte-identical and prefixes lines 2+ with '  | ' (col0=$_ad_f_col0 want 0; prefixed=$_ad_f_pfx want 2; line1=$_ad_f_l1 want 1)" "$ok"

# Sub-check 2: MULTI-LINE PASS. The leak fires on a PASSING assertion too:
# assert prints a passing description the same way, so lines 2+ of a
# multi-line one land at column 0 just as on FAIL. Fixing only the FAIL branch
# would leave the channel wide open.
_ad_pass_out=$(bash -c "
    source '$HELPER_FILE'
    assert \"\$1\" true
" _ "$(printf 'line1\nNEEDLE_L2\nNEEDLE_L3')" 2>&1 || true)

_ad_p_col0="$(printf '%s\n' "$_ad_pass_out" | grep -c '^NEEDLE_L' || true)"
_ad_p_pfx="$(printf '%s\n' "$_ad_pass_out" | grep -c '^  | NEEDLE_L' || true)"
_ad_p_l1="$(printf '%s\n' "$_ad_pass_out" | grep -c '^  PASS: line1$' || true)"
if [ "${_ad_p_col0:-1}" -eq 0 ] && [ "${_ad_p_pfx:-0}" -eq 2 ] && [ "${_ad_p_l1:-0}" -eq 1 ]; then
    ok=true
else
    ok=false
fi
check "6353-b: multi-line PASS desc keeps line 1 byte-identical and prefixes lines 2+ with '  | ' (col0=$_ad_p_col0 want 0; prefixed=$_ad_p_pfx want 2; line1=$_ad_p_l1 want 1)" "$ok"

# Sub-check 3: SENTINEL-SHAPED NEEDLE -- the property that actually matters to
# dark-factory. The token is assembled at runtime from a SPLIT literal so this
# file never carries the contiguous sentinel: this suite's own stdout is
# re-emitted into the merge-gate verify log, so a literal here would be
# self-inflicted pollution.
#
# NOTE: the captured output is NEVER interpolated into a check description --
# dumping it would BE the leak this sub-check guards. Counts only.
_ad_sp='@@REIFY_SLOT_'
_ad_tok="${_ad_sp}TIMEOUT@@"
_ad_sent_out=$(bash -c "
    source '$HELPER_FILE'
    assert \"\$1\" true
" _ "$(printf 'sentinel desc\n%sTIMEOUT@@ reason=x slots=1 waited=1800 disposition=soft lock=y' "$_ad_sp")" 2>&1 || true)

_ad_s_anchored="$(printf '%s\n' "$_ad_sent_out" | grep -cE "^[[:blank:]]*${_ad_tok}" || true)"
_ad_s_present="$(printf '%s\n' "$_ad_sent_out" | grep -cF -- "$_ad_tok" || true)"
# Non-vacuity first: the token really is in the output, so a zero anchored
# count means "unanchored", never "absent".
if [ "${_ad_s_present:-0}" -ge 1 ]; then ok=true; else ok=false; fi
check "6353-c1: non-vacuity control -- the sentinel token IS present in assert's output (present=$_ad_s_present want >=1)" "$ok"

if [ "${_ad_s_anchored:-1}" -eq 0 ]; then ok=true; else ok=false; fi
check "6353-c2: a sentinel-shaped line inside \$desc is NOT emitted \`^[[:blank:]]*\`-anchored (anchored=$_ad_s_anchored want 0)" "$ok"

# Sub-check 4: REGRESSION -- single-line byte identity, both branches. Line 1 of
# assert's output is parsed by test_run_all.sh / dark-factory's cause_hint
# (run_all.sh's `^[[:space:]]*FAIL:` grep), so the common path must stay
# byte-for-byte what it was.
_ad_sl_fail=$(bash -c "
    source '$HELPER_FILE'
    _ad_quiet_boom() { return 1; }
    assert 'boom desc' _ad_quiet_boom
" 2>&1 || true)
if [ "$_ad_sl_fail" = "  FAIL: boom desc" ]; then ok=true; else ok=false; fi
check "6353-d1: single-line FAIL output is byte-identical to '  FAIL: <desc>' (got: $_ad_sl_fail)" "$ok"

_ad_sl_pass=$(bash -c "
    source '$HELPER_FILE'
    assert 'ok desc' true
" 2>&1 || true)
if [ "$_ad_sl_pass" = "  PASS: ok desc" ]; then ok=true; else ok=false; fi
check "6353-d2: single-line PASS output is byte-identical to '  PASS: <desc>' (got: $_ad_sl_pass)" "$ok"

# Sub-check 5: REGRESSION -- literal-safety of the single-line path. A desc
# carrying backslashes and a percent sign must be emitted VERBATIM, proving the
# common path did not silently switch from `echo "$label$desc"` to a printf
# FORMAT string (where `%` and `\n` would be interpreted).
_ad_lit_desc='has \n backslash and 100% pct'
_ad_lit_out=$(bash -c "
    source '$HELPER_FILE'
    assert \"\$1\" true
" _ "$_ad_lit_desc" 2>&1 || true)
if [ "$_ad_lit_out" = "  PASS: $_ad_lit_desc" ]; then ok=true; else ok=false; fi
check "6353-e: single-line desc with backslashes and '%' is emitted verbatim, not as a printf format (got: $_ad_lit_out)" "$ok"

# -- Infrastructure verdict: test_summary_infra_unavailable (task 9993) --------
echo ""
echo "--- Infrastructure verdict: test_summary_infra_unavailable (task 9993) ---"

# (a) no assertion FAILed: the member ends with the infrastructure verdict.
rc=0
infra_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    assert ok true
    test_summary_infra_unavailable 'cargo inputs'" 2>/dev/null) || rc=$?
check "IV-a: test_summary_infra_unavailable exits 75 when no assertion FAILed (got rc=$rc)" \
    "$([ "$rc" -eq 75 ] && echo true || echo false)"
check "IV-a: it prints test_summary's 'Results: 1 passed, 0 failed' line" \
    "$(grep -q '^Results: 1 passed, 0 failed$' <<<"$infra_out" && echo true || echo false)"
check "IV-a: it prints a line starting 'INFRASTRUCTURE: cargo inputs'" \
    "$(grep -q '^INFRASTRUCTURE: cargo inputs' <<<"$infra_out" && echo true || echo false)"
check "IV-a: it prints no FAIL line" \
    "$(grep -q '^[[:space:]]*FAIL:' <<<"$infra_out" && echo false || echo true)"

# (b) an assertion already FAILed: that FAIL decides the verdict.
rc=0
infra_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    assert bad false
    test_summary_infra_unavailable 'cargo inputs'" 2>/dev/null) || rc=$?
check "IV-b: an earlier FAIL wins: test_summary_infra_unavailable exits 1 (got rc=$rc)" \
    "$([ "$rc" -eq 1 ] && echo true || echo false)"
check "IV-b: an earlier FAIL wins: no INFRASTRUCTURE line" \
    "$(grep -q 'INFRASTRUCTURE:' <<<"$infra_out" && echo false || echo true)"

# -- Infrastructure verdict: assert_infra_input (task 9993) --------------------
echo ""
echo "--- Infrastructure verdict: assert_infra_input (task 9993) ---"

# (c) the input command succeeds: a PASS, and the member carries on.
rc=0
infra_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    assert_infra_input 'inputs present' 75 true
    test_summary" 2>/dev/null) || rc=$?
check "IV-c: assert_infra_input prints '  PASS: <desc> (rc 0)' for a succeeding command" \
    "$(grep -qx '  PASS: inputs present (rc 0)' <<<"$infra_out" && echo true || echo false)"
check "IV-c: execution continues to test_summary, which exits 0 (got rc=$rc)" \
    "$([ "$rc" -eq 0 ] && grep -q '^Results: 1 passed, 0 failed$' <<<"$infra_out" && echo true || echo false)"

# (d) the input command reports the unavailable rc: the member ends right there.
rc=0
infra_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    assert_infra_input 'inputs present' 75 bash -c 'exit 75'
    echo AFTER" 2>/dev/null) || rc=$?
check "IV-d: assert_infra_input ends the member with exit 75 on the unavailable rc (got rc=$rc)" \
    "$([ "$rc" -eq 75 ] && echo true || echo false)"
check "IV-d: it prints the INFRASTRUCTURE line" \
    "$(grep -q '^INFRASTRUCTURE: inputs present' <<<"$infra_out" && echo true || echo false)"
check "IV-d: it prints no FAIL line" \
    "$(grep -q '^[[:space:]]*FAIL:' <<<"$infra_out" && echo false || echo true)"
check "IV-d: nothing after the call runs (no AFTER sentinel)" \
    "$(grep -q '^AFTER$' <<<"$infra_out" && echo false || echo true)"

# (e) any other non-zero rc is a defect: a FAIL, and the member carries on.
rc=0
infra_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    assert_infra_input 'inputs present' 75 bash -c 'exit 1'
    echo AFTER
    test_summary" 2>/dev/null) || rc=$?
check "IV-e: assert_infra_input prints '  FAIL: <desc> (rc 1)' for any other non-zero rc" \
    "$(grep -qx '  FAIL: inputs present (rc 1)' <<<"$infra_out" && echo true || echo false)"
check "IV-e: execution continues past the FAIL (AFTER sentinel present)" \
    "$(grep -q '^AFTER$' <<<"$infra_out" && echo true || echo false)"
check "IV-e: test_summary then exits 1 (got rc=$rc)" \
    "$([ "$rc" -eq 1 ] && echo true || echo false)"

# -- Test m: end-of-suite finalizers (D13) -------------------------------------
echo ""
echo "--- Test m: end-of-suite finalizers (D13) ---"

# Prints the 1-based line number of the first line matching ERE $1 in stdin, or 0.
line_of() {
    awk -v re="$1" '$0 ~ re { print NR; found = 1; exit } END { if (!found) print 0 }'
}

# (m1) nothing registered: test_summary's output is byte-identical to today's.
rc=0
fin_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    assert p true
    test_summary" 2>&1) || rc=$?
check "m1: with nothing registered, test_summary prints exactly the PASS line, a blank line and Results (got: $fin_out)" \
    "$([ "$fin_out" = $'  PASS: p\n\nResults: 1 passed, 0 failed' ] && echo true || echo false)"
check "m1: with nothing registered, test_summary exits 0 (got rc=$rc)" \
    "$([ "$rc" -eq 0 ] && echo true || echo false)"

# (m2) the registration verb exists.
if bash -c "source '$HELPER_FILE' && declare -F test_register_finalizer >/dev/null" 2>/dev/null; then ok=true; else ok=false; fi
check "m2: test_register_finalizer is defined after sourcing" "$ok"

# (m3) finalizers run in registration order, before Results, and are counted.
rc=0
fin_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    f_one() { true; }
    f_two() { true; }
    test_register_finalizer f_one
    test_register_finalizer f_two
    assert ordinary true
    test_summary" 2>&1) || rc=$?
one_at=$(line_of '^  PASS: .*f_one' <<<"$fin_out")
two_at=$(line_of '^  PASS: .*f_two' <<<"$fin_out")
results_at=$(line_of '^Results:' <<<"$fin_out")
check "m3: a PASS line names f_one, then one names f_two, both before Results (lines $one_at, $two_at, $results_at; got: $fin_out)" \
    "$([ "$one_at" -gt 0 ] && [ "$one_at" -lt "$two_at" ] && [ "$two_at" -lt "$results_at" ] && echo true || echo false)"
check "m3: Results counts the two finalizers: 3 passed, 0 failed" \
    "$(grep -qx 'Results: 3 passed, 0 failed' <<<"$fin_out" && echo true || echo false)"
check "m3: test_summary exits 0 (got rc=$rc)" \
    "$([ "$rc" -eq 0 ] && echo true || echo false)"

# (m4) a finalizer runs at summary time, not at registration.
rc=0
fin_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    f_late() { [ \"\${X:-}\" = late ]; }
    test_register_finalizer f_late
    X=late
    test_summary" 2>&1) || rc=$?
check "m4: a checker reading state set AFTER registration PASSes (got rc=$rc, output: $fin_out)" \
    "$([ "$rc" -eq 0 ] && grep -q '^  PASS: .*f_late' <<<"$fin_out" && echo true || echo false)"

# (m5) a failing finalizer is a counted FAIL with assert's evidence dump.
rc=0
fin_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    f_bad() { echo 'f_bad-evidence-line'; return 1; }
    test_register_finalizer f_bad
    test_summary" 2>&1) || rc=$?
check "m5: a failing finalizer prints a FAIL line naming it (got: $fin_out)" \
    "$(grep -q '^  FAIL: .*f_bad' <<<"$fin_out" && echo true || echo false)"
check "m5: the captured-output dump carries the checker's stdout" \
    "$(grep -qx '  | f_bad-evidence-line' <<<"$fin_out" && echo true || echo false)"
check "m5: Results counts it: 0 passed, 1 failed" \
    "$(grep -qx 'Results: 0 passed, 1 failed' <<<"$fin_out" && echo true || echo false)"
check "m5: test_summary exits 1 (got rc=$rc)" \
    "$([ "$rc" -eq 1 ] && echo true || echo false)"

# (m6) registration refuses an undefined name and an empty argument. The call
# runs in the probe's own shell, so a refused name that still reached the
# registry would be run by the following test_summary.
for _m6_arg in no_such_finalizer_m6 ''; do
    rc=0
    _m6_errf=$(mktemp)
    fin_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
        test_register_finalizer \"\$1\" 2>\"\$2\" || echo \"REG_RC=\$?\"
        echo \"REG_ERR=\$(cat \"\$2\")\"
        test_summary" _ "$_m6_arg" "$_m6_errf" 2>&1) || rc=$?
    rm -f "$_m6_errf"
    check "m6 ('$_m6_arg'): test_register_finalizer returns non-zero (got: $fin_out)" \
        "$(grep -q '^REG_RC=[1-9]' <<<"$fin_out" && echo true || echo false)"
    check "m6 ('$_m6_arg'): its stderr carries 'ERROR: test_register_finalizer'" \
        "$(grep -q '^REG_ERR=ERROR: test_register_finalizer' <<<"$fin_out" && echo true || echo false)"
    check "m6 ('$_m6_arg'): the following test_summary runs no finalizer (exits 0, no end-of-suite line; got rc=$rc)" \
        "$([ "$rc" -eq 0 ] && ! grep -q 'end-of-suite' <<<"$fin_out" && echo true || echo false)"
done

# (m7) a finalizer runs once, even across two test_summary calls.
rc=0
fin_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    _cnt=\$(mktemp)
    f_count() { echo hit >> \"\$_cnt\"; }
    test_register_finalizer f_count
    test_summary
    test_summary
    echo \"COUNT=\$(wc -l < \"\$_cnt\")\"
    rm -f \"\$_cnt\"" 2>&1) || rc=$?
check "m7: a finalizer runs exactly once across two test_summary calls (got rc=$rc, output: $fin_out)" \
    "$([ "$rc" -eq 0 ] && grep -qx 'COUNT=1' <<<"$fin_out" && echo true || echo false)"

# (m8) registering installs no EXIT trap (bash traps do not stack).
fin_out=$(bash -c "source '$HELPER_FILE'
    f_any() { true; }
    test_register_finalizer f_any 2>/dev/null || true
    trap -p EXIT" 2>&1 || true)
check "m8: after sourcing and registering, trap -p EXIT prints nothing (got: $fin_out)" \
    "$([ -z "$fin_out" ] && echo true || echo false)"

# (m9) the infrastructure verdict reaches the finalizers too.
rc=0
fin_out=$(bash -c "set -euo pipefail; source '$HELPER_FILE'
    f_infra() { true; }
    test_register_finalizer f_infra
    test_summary_infra_unavailable 'x'" 2>&1) || rc=$?
infra_at=$(line_of '^  PASS: .*f_infra' <<<"$fin_out")
results_at=$(line_of '^Results:' <<<"$fin_out")
check "m9: test_summary_infra_unavailable prints the finalizer's PASS line before Results (lines $infra_at, $results_at; got: $fin_out)" \
    "$([ "$infra_at" -gt 0 ] && [ "$infra_at" -lt "$results_at" ] && echo true || echo false)"
check "m9: test_summary_infra_unavailable still exits 75 (got rc=$rc)" \
    "$([ "$rc" -eq 75 ] && echo true || echo false)"

# -- Summary -------------------------------------------------------------------
echo ""
echo "Results: $T_PASS passed, $T_FAIL failed"
if [ "$T_FAIL" -gt 0 ]; then
    exit 1
fi
