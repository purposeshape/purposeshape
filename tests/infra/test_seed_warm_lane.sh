#!/usr/bin/env bash
# run-all-bucket: pool
# pool: hermetic; every lane, base and stub is private to the run.
#
# Controls for the lane-isolation detectors that every test_seed_warm_lane_*.sh
# suite gets from seed_warm_lane_harness_lib.sh: that they fire, and that their
# evidence survives. The behaviour of scripts/seed-warm-lane.sh itself is tested
# in those suites, one subject per file.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh" ] || {
    echo "ERROR: seed_warm_lane_harness_lib.sh not found at $SCRIPT_DIR/seed_warm_lane_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/seed_warm_lane_harness_lib.sh
source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

echo "=== scripts/seed-warm-lane.sh: controls for the lane-isolation detectors ==="

seed_suite_init test-seed-isolation

# ─────────────────────────────────────────────────────────────────────────────
# Block R: lane isolation guards (task 5590) — every lane of every seed suite
# must be nested under a private per-run parent, never bare /tmp, because
# scripts/seed-warm-lane.sh computes RESEED_TRASH_DIR as
# dirname(LANE_DIR)/.reseed-trash: a bare-/tmp lane makes that the
# machine-shared /tmp/.reseed-trash, shared across every concurrent agent/test
# run on the host. R0 pins the contract of the `make_isolated_lane <prefix>`
# helper introduced to fix this; later sub-blocks verify the fix itself.
#
# The suite-wide detectors R1, R3 and R6 are end-of-suite finalizers that
# seed_harness_init registers in each suite, so block placement cannot matter.
# Two coverage signals sit beside the fixtures they read: R4 in
# test_seed_warm_lane_lock.sh and R6a in test_seed_warm_lane_reseed.sh. The
# positive controls R2, R5 and R8 record into private hit logs, and R9 proves
# this suite's own evidence survives them.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block R: lane isolation guards ---"

# ── R0: make_isolated_lane <prefix> contract ─────────────────────────────────
# Guarded with `2>/dev/null || true`: make_isolated_lane does not exist yet, so
# without the guard the command substitution would still just yield rc=127
# captured by `|| true` (set -e does not abort on a substitution used in an
# assignment) — but the guard keeps a "command not found" line off the console
# and lets the not-yet-implemented state read as ordinary assert FAILures below.
R0_LANE_A="$(make_isolated_lane R0-a 2>/dev/null || true)"
R0_LANE_B="$(make_isolated_lane R0-a 2>/dev/null || true)"

assert "R0a: make_isolated_lane returns a path that exists and is a directory" \
    bash -c '[ -n "$1" ] && [ -d "$1" ]' _ "$R0_LANE_A"
assert "R0b: dirname of the returned lane is NOT bare /tmp (private parent)" \
    bash -c '[ -n "$1" ] || exit 1; [ "$(dirname "$1")" != "/tmp" ]' _ "$R0_LANE_A"
assert "R0c: the parent contains the lane and nothing else (private, freshly minted)" \
    bash -c '[ -n "$1" ] || exit 1; [ "$(ls -A "$(dirname "$1")")" = "$(basename "$1")" ]' _ "$R0_LANE_A"
assert "R0d: two calls with the same prefix return different parents" \
    bash -c '[ -n "$1" ] && [ -n "$2" ] || exit 1; [ "$(dirname "$1")" != "$(dirname "$2")" ]' _ "$R0_LANE_A" "$R0_LANE_B"
assert "R0e: dirname(<lane>)/.reseed-trash does not already exist (run-private)" \
    bash -c '[ -n "$1" ] || exit 1; [ ! -e "$(dirname "$1")/.reseed-trash" ]' _ "$R0_LANE_A"
assert "R0f: returned path is nested under the per-run lane root (_LANE_ROOT), which the EXIT trap reclaims" \
    bash -c '[ -n "$1" ] && [ -n "$2" ] || exit 1; case "$1" in "$2"/*) exit 0 ;; *) exit 1 ;; esac' _ "$R0_LANE_A" "${_LANE_ROOT:-}"

# ── R6b: positive control for the shared _assert_no_bare_tmp_lanes checker —
# proves it actually flags a bare-/tmp entry (even amid a good entry in the
# same log) and passes a clean log, so R6/R3 cannot silently stop firing if
# the checker is ever refactored. Mirrors R2/R5's positive-control role for
# the other detector. Synthetic log files only (no real seed run needed):
# the checker only inspects path STRINGS line by line, never touches disk
# itself.
#
# The mixed-log branch also inspects the OFFENDER MESSAGE content, not just
# the exit status: <label> is the one new surface the task 5609 amendment
# added to _assert_no_bare_tmp_lanes (parameterizing it for R6's benefit), so
# an exit-status-only check would stay green through a refactor that broke
# the message (dropped the offenders expansion, or swapped the label/offender
# argument order between R3 and R6) — the exact regression this positive
# control exists to catch. ──────────────────────────────────────────────────
R6B_NESTED_LANE="$_LANE_ROOT/synthetic-nested-lane"
R6B_MIXED_LOG="$_LANE_ROOT/.r6b-mixed-log"
R6B_CLEAN_LOG="$_LANE_ROOT/.r6b-clean-log"
printf '%s\n%s\n' "/tmp/synthetic-bare-lane" "$R6B_NESTED_LANE" > "$R6B_MIXED_LOG"
printf '%s\n' "$R6B_NESTED_LANE" > "$R6B_CLEAN_LOG"
_r6b_positive_control() {
    local mixed_log="$1" clean_log="$2" label="$3"
    local out
    out="$(_assert_no_bare_tmp_lanes "$mixed_log" "$label" 2>&1)" && return 1
    case "$out" in
        *"$label"*"/tmp/synthetic-bare-lane"*) ;;
        *) return 1 ;;
    esac
    _assert_no_bare_tmp_lanes "$clean_log" "$label" >/dev/null 2>&1
}
assert "R6b: _assert_no_bare_tmp_lanes flags a bare-/tmp entry in a mixed log as an offender (message names both the label and the offending path) AND passes a clean nested-only log" \
    _r6b_positive_control "$R6B_MIXED_LOG" "$R6B_CLEAN_LOG" "R6b-synthetic"

# ── R7: duplicate-definition guard (task 5612) — make_isolated_lane and the
# shared-trash detector now live in tests/infra/test_helpers.sh, which this
# file sources through the harness. The hazard the promotion creates is that a future
# edit reintroduces a LOCAL copy here: bash silently keeps the last definition,
# so the local copy would shadow the library's and this suite would drift back
# to its own private implementation with every assert still green. The
# seed-harness-copy row of adoption-ratchet.manifest holds the same rule for the
# test_seed_warm_lane_*.sh suites.
#
# Pinned BEHAVIOURALLY rather than by grepping this file's source text: with
# `shopt -s extdebug`, `declare -F <fn>` prints "<name> <lineno> <file>", so
# this reads the ACTIVE definition's provenance straight out of the shell.
# A source-grep would go stale the moment the helper is mentioned in a comment
# or a heredoc; this cannot. The prior extdebug setting is restored so no later
# assert's behaviour changes. ──────────────────────────────────────────────
_assert_defined_in_test_helpers() {
    local fn="$1" src extdebug_was=off
    if shopt -q extdebug; then extdebug_was=on; fi
    shopt -s extdebug
    src="$(declare -F "$fn")"
    if [ "$extdebug_was" = off ]; then shopt -u extdebug; fi
    src="${src#* }"   # drop "<name> "
    src="${src#* }"   # drop "<lineno> ", leaving the defining file
    case "$src" in
        */tests/infra/test_helpers.sh) return 0 ;;
    esac
    printf '%s is defined in %s, not tests/infra/test_helpers.sh — a local duplicate shadows the promoted helper\n' \
        "$fn" "${src:-<undefined>}"
    return 1
}
for _r7_fn in make_isolated_lane _make_base _note_shared_trash_use _assert_no_shared_trash_use; do
    assert "R7: the active $_r7_fn definition comes from tests/infra/test_helpers.sh (no local duplicate shadows the promoted helper)" \
        _assert_defined_in_test_helpers "$_r7_fn"
done

# ── The positive controls R2, R5 and R8 record into a control-private hits log.
# _redirect_trash_hits <file> empties <file> and points the shared-trash
# recorder at it; _restore_trash_hits points the recorder back at the suite's
# own log FROM THE SAVED COPY. The suite's log is never truncated, so the
# end-of-suite detector still sees every block's evidence. Redirects do not
# nest: a second redirect before the restore would lose the saved copy. ──────
_redirect_trash_hits() {
    if [ -n "${_TRASH_HITS_FILE_SAVED:-}" ]; then
        echo "ERROR: _redirect_trash_hits: already redirected to $_TRASH_HITS_FILE" >&2
        return 1
    fi
    : > "$1"
    _TRASH_HITS_FILE_SAVED="$_TRASH_HITS_FILE"
    _TRASH_HITS_FILE="$1"
}
_restore_trash_hits() {
    _TRASH_HITS_FILE="${_TRASH_HITS_FILE_SAVED:?_restore_trash_hits: no redirect to restore}"
    _TRASH_HITS_FILE_SAVED=""
}

# ── R9 setup: a record appended to the suite's own hits log BEFORE the R2/R5/R8
# positive controls must survive them, or the shared-trash detector would see
# nothing recorded before them. Asserted after R8. ───────────────────────────
printf '%s\n' "R9-preservation-probe" >> "$_TRASH_HITS_FILE"
R9_HITS_FILE="$_TRASH_HITS_FILE"

# ── R2: positive control for R1, the shared-trash finalizer — proves the
# detector actually fires on a real rename, so R1 cannot silently pass forever
# if seed's rename message is
# ever reworded or moved. Redirects _SHARED_TRASH_DIR to an isolated lane's
# OWN private sibling .reseed-trash for one real seed run (rather than
# deliberately littering the real shared path once per suite run). ─────────
R2_BASE_PARENT="$(_make_base R2)"
R2_BASE="$R2_BASE_PARENT/target"
mkdir -p "$R2_BASE/debug"
echo "base artifact" > "$R2_BASE/debug/base_artifact.a"

R2_LANE="$(make_isolated_lane R2-poscontrol)"
mkdir -p "$R2_LANE/target"
echo "stale artifact" > "$R2_LANE/target/stale.a"

# Redirect the detector at this lane's own sibling trash dir — exactly what
# seed's RESEED_TRASH_DIR assignment will independently compute as dirname(LANE_DIR)/.reseed-trash.
# Save the pre-redirect value rather than re-typing the literal default at
# restore time below (task 5590 amend): if the canonical default in
# test_helpers.sh is ever changed, restoring a hardcoded literal here would
# silently revert that change instead of tracking it, and every detector
# check after this point (R5 today, plus any block appended later) would
# match against a path seed never actually produces.
_SHARED_TRASH_DIR_SAVED="$_SHARED_TRASH_DIR"
_SHARED_TRASH_DIR="$(dirname "$R2_LANE")/.reseed-trash"
R2_HITS="$_LANE_ROOT/.r2-hits"
_redirect_trash_hits "$R2_HITS"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$R2_BASE" "$R2_LANE" --fresh-checkout

assert "R2: positive control: redirected-trash seed run exits 0" \
    test "$RC" -eq 0
assert "R2: positive control: detector recorded exactly one hit against the redirected trash dir" \
    test "$(wc -l < "$R2_HITS")" -eq 1

# Restore the real shared-path target and the suite's own hits log FROM THE
# SAVED COPIES, not re-typed literals — see the save above.
_SHARED_TRASH_DIR="$_SHARED_TRASH_DIR_SAVED"
_restore_trash_hits

# ── R5: mechanism guard — a recorder append made from inside a backgrounded
# ( ... ) & subshell must be visible to the parent shell. Drives the REAL
# _note_shared_trash_use recorder through the exact shape of Q5d/Q9 in
# test_seed_warm_lane_lock.sh (a subshell that sets ERR_OUT and calls the
# recorder, backgrounded, then waited on) with
# a synthetic ERR_OUT rather than a second real seed run: R2 above already
# covers "real seed → detector fires" end-to-end, so R5 only needs to prove
# storage survives a subshell. This is the durable companion to that suite's
# R4 — R4 could go vacuous if Q5d/Q9 were ever un-backgrounded (it would then
# silently test nothing while still passing), but R5 constructs its own subshell, so it
# always exercises the subshell-visibility property directly. It records into
# its own hits log. ─────────────────────────────────────────────────────────
R5_HITS="$_LANE_ROOT/.r5-hits"
_redirect_trash_hits "$R5_HITS"
(
    ERR_OUT="Renaming non-empty /x/target → $_SHARED_TRASH_DIR before re-seed"
    _note_shared_trash_use R5-subshell-probe
) &
R5_PID=$!
wait "$R5_PID" 2>/dev/null || true

assert "R5: a shared-trash-use append made inside a backgrounded subshell is visible to the parent shell" \
    test "$(wc -l < "$R5_HITS")" -eq 1

_restore_trash_hits

# ── R8: real-seed end-to-end proof for the LITTER guard (task 5612) — the
# filesystem-based companion to R2's ERR_OUT-based positive control.
#
# R2 proves the RECORDER fires on seed's stderr. It says nothing about whether
# _assert_no_shared_trash_litter — the guard the non-seed warm-lane suites actually
# rely on, since none of them has a run_helper wrapper that sets $ERR_OUT —
# observes what seed WRITES. A synthetic entry (as the hermetic liveness control
# uses) proves the checker's logic but not that its matcher agrees with reality.
# R8 closes that gap: it drives the REAL seed and asserts the guard fires on the
# entry seed itself produced, whose basename is "<lane-basename>.<pid>".
#
# THE LANE IS MINTED BY make_isolated_lane AND CHECKED AGAINST THIS SUITE'S OWN
# $_LANE_LITTER_PREFIX — not a bespoke hand-named fixture. That is the whole
# point: it closes the attribution loop end-to-end, proving the name the library
# actually gives its lanes is the name the guard actually matches. A hand-minted
# lane would prove only that the matcher works on a name the fixture chose, and
# would still pass if make_isolated_lane were changed to a stemless
# "lane-XXXXXX" — the exact regression that would silently demote every lane in
# every wired suite to "unattributed" and leave the guard unable to fail.
# The whole fixture stays inside $_LANE_ROOT, so the real /tmp/.reseed-trash is
# never touched.
#
# REIFY_TEST_PIN_RESEED_TRASH=1 pins the trash on disk: seed's trash rm is a
# DETACHED GRANDCHILD (see Block T in test_seed_warm_lane_reseed.sh), so without
# the pin this assert would race it and flake. Same technique that suite's I14
# already uses to inspect the trash location.
# ─────────────────────────────────────────────────────────────────────────────
R8_STEM="$_LANE_LITTER_PREFIX"
R8_BASE_PARENT="$(_make_base R8)"
R8_BASE="$R8_BASE_PARENT/target"
mkdir -p "$R8_BASE/debug"
echo "base artifact" > "$R8_BASE/debug/base_artifact.a"

R8_LANE="$(make_isolated_lane R8)"
R8_PARENT="$(dirname "$R8_LANE")"
R8_LANE_BASE="$(basename "$R8_LANE")"
# Non-empty target/ so seed reaches the rename-into-trash path at all.
mkdir -p "$R8_LANE/target"
echo "stale" > "$R8_LANE/target/stale.a"

# Redirect the shared-path variable at the trash dir seed will independently
# compute as dirname(LANE_DIR)/.reseed-trash. Save the prior value and restore
# FROM THE SAVED COPY below, never a re-typed literal — see R2's note above for
# why re-typing would silently revert a future change to the canonical default.
_SHARED_TRASH_DIR_SAVED_R8="$_SHARED_TRASH_DIR"
_SHARED_TRASH_DIR="$R8_PARENT/.reseed-trash"
R8_HITS="$_LANE_ROOT/.r8-hits"
_redirect_trash_hits "$R8_HITS"

# Snapshot BEFORE the run, exactly as init_isolated_lane_root does for a suite.
R8_SNAP="$_LANE_ROOT/.r8-snapshot"
_list_trash_entries "$_SHARED_TRASH_DIR" > "$R8_SNAP"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_PIN_RESEED_TRASH=1 \
    run_helper_real "$R8_BASE" "$R8_LANE" --fresh-checkout

R8_ENTRIES="$(_list_trash_entries "$_SHARED_TRASH_DIR" | tr '\n' ' ')"
R8_RC=0
R8_OUT="$(_assert_no_shared_trash_litter "$_SHARED_TRASH_DIR" "$R8_SNAP" "$R8_STEM" 2>&1)" || R8_RC=$?

assert "R8a: real-seed litter fixture: the seed run exits 0" \
    test "$RC" -eq 0
assert "R8a2: ATTRIBUTION LOOP — the lane make_isolated_lane minted carries this suite's own stem ($R8_STEM), so the guard is checking the name the library really produces" \
    bash -c 'case "$2" in "$1"*) exit 0 ;; esac; exit 1' _ "$R8_STEM" "$R8_LANE_BASE"
assert "R8b: NON-VACUITY — seed really did rename into dirname(LANE)/.reseed-trash, producing a <lane-basename>.<pid> entry (without this, R8c would be asserting against an empty dir)" \
    bash -c 'case "$1" in *"$2".*) exit 0 ;; esac; exit 1' _ "$R8_ENTRIES" "$R8_LANE_BASE"
assert "R8c: the litter guard FAILS against the entry a REAL seed run produced, and names it (proves the stem matcher agrees with seed's actual <lane>.<pid> naming, not just a hand-built string)" \
    bash -c '[ "$1" -ne 0 ] || exit 1; case "$2" in *"$3"*) exit 0 ;; esac; exit 1' \
        _ "$R8_RC" "$R8_OUT" "$R8_LANE_BASE"

# ... and PASSES once the entry is gone, so it is a detector and not a constant
# failure. Removed from the run-private trash dir only.
rm -rf "${_SHARED_TRASH_DIR:?}"
assert "R8d: ... and PASSES once that entry is gone (a detector, not a constant failure)" \
    _assert_no_shared_trash_litter "$_SHARED_TRASH_DIR" "$R8_SNAP" "$R8_STEM"

# Restore the real shared-path target and the suite's own hits log FROM THE
# SAVED COPIES, matching R2's discipline.
_SHARED_TRASH_DIR="$_SHARED_TRASH_DIR_SAVED_R8"
_restore_trash_hits

# ── R9: the probe recorded before R2 survived R2, R5 and R8, and the recorder
# points at the suite's own log again, so a dropped restore is named as one
# rather than surfacing as a positive control's hit at end of suite. Then only
# the probe line is removed, so the real evidence stays untouched and the probe
# cannot trip the shared-trash detector. ─────────────────────────────────────
assert "R9: shared-trash evidence recorded before the R2/R5/R8 positive controls survives them (so the end-of-suite detector sees the whole suite)" \
    grep -Fxq -- R9-preservation-probe "$R9_HITS_FILE"
assert "R9: after R2/R5/R8, \$_TRASH_HITS_FILE points back at the suite's own log (got: $_TRASH_HITS_FILE)" \
    test "$_TRASH_HITS_FILE" = "$R9_HITS_FILE"
R9_KEEP="$_LANE_ROOT/.r9-hits-keep"
{ grep -vFx -- R9-preservation-probe "$R9_HITS_FILE" || true; } > "$R9_KEEP"
mv "$R9_KEEP" "$R9_HITS_FILE"

test_summary
