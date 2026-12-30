#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_seed_warm_lane.sh
# Hermetic tests for scripts/seed-warm-lane.sh. seed_warm_lane_harness_lib.sh,
# which runs the seed for them, documents its PATH stubs and captures.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh" ] || {
    echo "ERROR: seed_warm_lane_harness_lib.sh not found at $SCRIPT_DIR/seed_warm_lane_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/seed_warm_lane_harness_lib.sh
source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

echo "=== scripts/seed-warm-lane.sh hermetic tests (task 4660) ==="

seed_suite_init test-seed-isolation

# ─────────────────────────────────────────────────────────────────────────────
# Block R: lane isolation guards (task 5590) — every lane created in this file
# must be nested under a private per-run parent, never bare /tmp, because
# scripts/seed-warm-lane.sh computes RESEED_TRASH_DIR as
# dirname(LANE_DIR)/.reseed-trash: a bare-/tmp lane makes that the
# machine-shared /tmp/.reseed-trash, shared across every concurrent agent/test
# run on the host. R0 pins the contract of the `make_isolated_lane <prefix>`
# helper introduced to fix this; later sub-blocks verify the fix itself.
#
# The suite-wide detectors R1, R3 and R6 are end-of-suite finalizers,
# registered by seed_harness_init, so block
# placement cannot matter. The positive controls R2, R5 and R8 record into
# private hit logs, and R9 proves the suite's own evidence survives them.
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
# to its own private implementation with every assert still green.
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
# nothing recorded by the blocks before Block R. Asserted after R8. ──────────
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
# _note_shared_trash_use recorder through the exact Q5d/Q9 shape (a subshell
# that sets ERR_OUT and calls the recorder, backgrounded, then waited on) with
# a synthetic ERR_OUT rather than a second real seed run: R2 above already
# covers "real seed → detector fires" end-to-end, so R5 only needs to prove
# storage survives a subshell. This is the durable companion to R4 — R4 could
# go vacuous if Q5d/Q9 were ever un-backgrounded (it would then silently test
# nothing while still passing), but R5 constructs its own subshell, so it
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
# _assert_no_shared_trash_litter — the guard the six sibling suites actually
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
# DETACHED GRANDCHILD (see Block T), so without the pin this assert would race
# it and flake. Same technique I14 already uses to inspect the trash location.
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
assert "R9: shared-trash evidence recorded before the R2/R5/R8 positive controls survives them (so the end-of-suite detector sees Blocks A–V)" \
    grep -Fxq -- R9-preservation-probe "$R9_HITS_FILE"
assert "R9: after R2/R5/R8, \$_TRASH_HITS_FILE points back at the suite's own log (got: $_TRASH_HITS_FILE)" \
    test "$_TRASH_HITS_FILE" = "$R9_HITS_FILE"
R9_KEEP="$_LANE_ROOT/.r9-hits-keep"
{ grep -vFx -- R9-preservation-probe "$R9_HITS_FILE" || true; } > "$R9_KEEP"
mv "$R9_KEEP" "$R9_HITS_FILE"

# ─────────────────────────────────────────────────────────────────────────────
# Block W — rerere disarm at lane cadence (task 6889, open item (c))
#
# scripts/seed-warm-lane.sh delegates to scripts/git-rerere-guard.sh arm at the
# tail of every --fresh-checkout seed, so the shared .git/config is re-pinned at
# ACQUIRE cadence rather than only at developer-setup cadence. This block pins
# WHEN that call happens, and that it can never break an acquire.
#
# THE DISCRIMINATOR, established by experiment rather than assumed: the guard's
# first two git calls are `rev-parse --is-inside-work-tree` and `rev-parse
# --git-common-dir`, while seed's OWN git use is only `diff --name-only` and
# `rev-parse HEAD`. So `--is-inside-work-tree` in CALLS_FILE is a precise "the
# guard ran" probe that no existing seed call can forge. Deliberately NOT
# `git config`: under this suite's stub `git` the guard bails at
# git-rerere-guard.sh's COMMON_DIR resolution (`cd: abc1234`) and never reaches a config call.
#
# BUT THE PROBE IS DISPATCH-INDEPENDENT — do NOT re-derive it as an `arm` probe.
# That misreading is what left W1-W8 coarser than they read, and it is worth
# spelling out: `--is-inside-work-tree` is emitted by git-rerere-guard.sh's
# work-tree check, BEFORE its subcommand dispatch, so it fires identically for `arm`
# and for `check`, and identically whatever target was passed. On its own it
# proves only "some guard-shaped call happened somewhere". Two asserts close the
# two halves it cannot reach:
#   * W9 — the ARGUMENT half: was the guard pointed at THIS lane?
#   * W10 — the SUBCOMMAND half: was it `arm` and not `check`? CALLS_FILE
#     structurally cannot reach this, since the guard's only observable git
#     calls precede its dispatch; W10 uses a guard SHIM instead.
#
# THE GUARD IS DELIBERATELY NOT STUBBED OUT. It runs for real against the stub
# `git`, where it exits 1 (measured: empty stdout, one stderr line, exactly the
# two rev-parse calls above). That is what makes W3 a genuine hostile-environment
# test of the fail-open path rather than a vacuous one.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block W: rerere disarm at lane cadence (task 6889) ---"

W_BASE_PARENT="$(_make_base W)"
W_BASE="$W_BASE_PARENT/target"
mkdir -p "$W_BASE"

# W1 (a): INVOKED on the --fresh-checkout path — the production ACQUIRE mode.
W_LANE1="$(make_isolated_lane W-fresh)"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$W_BASE" "$W_LANE1" --fresh-checkout
W1_RC="$RC"
W1_OUT="$OUT"

assert "W1: --fresh-checkout invokes git-rerere-guard.sh (--is-inside-work-tree seen)" \
    bash -c 'grep "^git" "$1" | grep -q -- "--is-inside-work-tree"' _ "$CALLS_FILE"

# W9: ...AND IT WAS POINTED AT THIS LANE. W1 above is the cheap presence check;
# W9 refines it from "some guard-shaped call happened somewhere" to "the guard
# was pointed at THIS lane". Without it, dropping or mis-deriving the
# `"$LANE_DIR"` argument leaves every one of W1-W8 green.
#
# MEASURED shape: the guard resolves TARGET from its first positional
# (its `TARGET=` default) and its first call is `git -C "$TARGET" rev-parse
# --is-inside-work-tree`, so the recorded line is literally
#     git -C <LANE_DIR> rev-parse --is-inside-work-tree
# Match the FIELD after `-C`, not a substring of the line: a substring grep for
# the lane path would also be satisfied by a call that passed a CHILD of the
# lane, and a grep for a parent would be satisfied by the lane itself.
#
# Reuses W1's already-captured CALLS_FILE rather than adding a fixture, so this
# adds no runtime.
_guard_target_from_calls() {
    awk '/--is-inside-work-tree/ {
             for (i = 1; i <= NF; i++)
                 if ($i == "-C") { print $(i + 1); exit }
         }' "$1"
}

# Asserted as a FUNCTION, not `bash -c`: assert runs "$@" directly in THIS shell
# (test_helpers.sh's no-subshell idiom), whereas a `bash -c` child would not
# inherit _guard_target_from_calls and the check would fail for the wrong reason.
_guard_targeted_lane() {   # <expected_lane> <calls_file>
    [ "$(_guard_target_from_calls "$2")" = "$1" ]
}

assert "W9: ...and the guard was pointed at THIS lane (the -C field is \$W_LANE1)" \
    _guard_targeted_lane "$W_LANE1" "$CALLS_FILE"

# W2 (b): NOT invoked on --reset-in-place, which pins the mode gate. That gate
# covers every production pool acquire, task and merge-spec alike (dark-factory
# drives both through _seed_warm_lane(lane, '--fresh-checkout') since
# dark_factory:5380); W2 pins that the remaining --reset-in-place mode stays
# outside it. See the mode-gate comment in scripts/seed-warm-lane.sh.
# Same fixture shape as Block E's --reset-in-place run.
W_LANE2="$(make_isolated_lane W-reset)"
mkdir -p "$W_LANE2/src"
echo 'fn main() {}' > "$W_LANE2/src/main.rs"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$W_BASE" "$W_LANE2" --reset-in-place

assert "W2: --reset-in-place exits 0 (fixture sanity)" \
    test "$RC" -eq 0
assert "W2: --reset-in-place does NOT invoke git-rerere-guard.sh (mode gate)" \
    bash -c '! grep "^git" "$1" | grep -q -- "--is-inside-work-tree"' _ "$CALLS_FILE"

# W3 (c): FAIL-OPEN. Under the stub `git` the guard exits 1 (measured above), so
# this assert has teeth: without the `|| _rc=$?` shielding, seed would inherit
# that status under `set -euo pipefail` and the acquire would fail.
assert "W3: seed still exits 0 even though the guard exits 1 under the stub git" \
    test "$W1_RC" -eq 0

# W4 (d): STDOUT UNPOLLUTED. seed's stdout is a single-use machine-readable
# channel; the guard's diagnostics must never reach it. Same shape as C6/E3.
assert "W4: STDOUT is exactly <lane_dir>/target with the guard call in place" \
    bash -c '[ "$1" = "'"$W_LANE1/target"'" ]' _ "$W1_OUT"

# ── W5-W8: the REIFY_WARM_LANE_RERERE_ARM operator escape hatch ──────────────
#
# This call now runs on EVERY acquire across 254 linked worktrees that share ONE
# .git/config, so an off-switch that needs no code change and no merge is prudent
# for that blast radius. The control must be strictly opt-IN-to-skip: the failure
# direction has to be "still protected", never "silently off". Same
# truncate-then-run_helper shape and the same --is-inside-work-tree discriminator
# as W1/W2.

# W5 (e): the exact value 0 suppresses ONLY the rerere call — the seed still
# succeeds and its stdout contract is untouched.
W_LANE3="$(make_isolated_lane W-optout)"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_RERERE_ARM=0 \
    run_helper "$W_BASE" "$W_LANE3" --fresh-checkout

assert "W5: REIFY_WARM_LANE_RERERE_ARM=0 suppresses the guard call" \
    bash -c '! grep "^git" "$1" | grep -q -- "--is-inside-work-tree"' _ "$CALLS_FILE"
assert "W5: ...and the seed still exits 0" \
    test "$RC" -eq 0
assert "W5: ...and STDOUT is still exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$W_LANE3/target"'" ]' _ "$OUT"

# W6 (f): UNSET keeps the defence armed — the default must be protected.
W_LANE4="$(make_isolated_lane W-unset)"
reset_calls
unset REIFY_WARM_LANE_RERERE_ARM
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$W_BASE" "$W_LANE4" --fresh-checkout

assert "W6: REIFY_WARM_LANE_RERERE_ARM unset still invokes the guard (default armed)" \
    bash -c 'grep "^git" "$1" | grep -q -- "--is-inside-work-tree"' _ "$CALLS_FILE"

# W7 (g): an explicit 1 keeps it armed too, so no stray value can silently
# disable the fleet-wide defence — only a literal 0 does.
W_LANE5="$(make_isolated_lane W-explicit-1)"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_RERERE_ARM=1 \
    run_helper "$W_BASE" "$W_LANE5" --fresh-checkout

assert "W7: REIFY_WARM_LANE_RERERE_ARM=1 invokes the guard (only a literal 0 skips)" \
    bash -c 'grep "^git" "$1" | grep -q -- "--is-inside-work-tree"' _ "$CALLS_FILE"

# W8 (h): the control surface is DISCOVERABLE — --help still exits 0 and names
# the variable, alongside the existing REIFY_WARM_LANE_RESEED_TRASH_SYNC /
# REIFY_WARM_LANE_MOUNT entries. An existence check on the documented control
# surface, not a prose pin. Usage goes to stderr (see A1).
reset_calls
run_helper --help
assert "W8: --help still exits 0" test "$RC" -eq 0
assert "W8: --help documents REIFY_WARM_LANE_RERERE_ARM" \
    bash -c 'printf "%s\n" "$1" | grep -q "REIFY_WARM_LANE_RERERE_ARM"' _ "$ERR_OUT"

# Do not let the knob leak into any later block of this long-lived suite.
unset REIFY_WARM_LANE_RERERE_ARM

# ── W10: the SUBCOMMAND is `arm`, not `check` ────────────────────────────────
#
# The half of the coverage gap CALLS_FILE structurally CANNOT reach: the guard's
# only observable git calls (`--is-inside-work-tree`, `--git-common-dir`) both
# precede its subcommand dispatch, so no CALLS_FILE assert can tell
# `arm` from `check`. That distinction is the whole point of the block — a
# `check` would REPORT the drift while leaving all ~253 lanes ARMED.
#
# MECHANISM — a guard SHIM beside a fixture copy of the script. Sound here
# because seed reaches every sibling through `_SCRIPT_DIR`, derived once from
# BASH_SOURCE[0]. The one sibling lib it sources, lib_lane_lock.sh (task 8624),
# and the sibling it runs on every clone, drop-canon-invocation-files.py, with
# the canon_cache.py and canon_store.py it imports (tasks 10442, 10441), are
# staged beside the copy, so a copy into a temp dir is faithful in every
# respect EXCEPT which guard it finds — precisely the substitution wanted. run_helper is UNCHANGED: it
# invokes `bash "$SCRIPT" "$@"`, so BASH_SOURCE[0] — and therefore _SCRIPT_DIR —
# resolves to the temp dir.
#
# DELIBERATELY ADDITIVE, not a replacement for W1-W9. The real guard running
# against the stub `git` and exiting 1 is what gives W3's fail-open assert its
# teeth; a shim that exits 0 would make W3 vacuous, reintroducing exactly the
# defect under remediation. So W1-W9 stay on the real guard and W10 stands
# alongside. Because the shim exits 0, W10 also exercises the previously
# UNTESTED `_rerere_arm_rc -eq 0` success branch — no other assert covers it,
# since the real guard never returns 0 under the stub git.
W10_DIR="$(mktemp -d /tmp/test-seed-W10-XXXXXX)"
_TMPDIRS+=("$W10_DIR")
cp "$SCRIPT" "$W10_DIR/seed-warm-lane.sh"
cp "$REPO_ROOT/scripts/lib_lane_lock.sh" \
    "$REPO_ROOT/scripts/drop-canon-invocation-files.py" "$REPO_ROOT/scripts/canon_cache.py" \
    "$REPO_ROOT/scripts/canon_store.py" "$W10_DIR/"
W10_ARGV="$W10_DIR/guard-argv"

# Self-contained shim: it writes BESIDE ITSELF, so the heredoc needs no
# expansion and cannot pick up a stale path from the enclosing shell.
cat > "$W10_DIR/git-rerere-guard.sh" <<'W10_SHIM'
#!/usr/bin/env bash
echo "$*" >> "$(dirname "${BASH_SOURCE[0]}")/guard-argv"
exit 0
W10_SHIM
# EXECUTABLE matters: seed's rerere arm gates on `-x`, so a non-executable shim silently
# takes the warn branch and every assert below would pass vacuously against a
# never-created file. Asserted, not merely chmod-ed.
chmod +x "$W10_DIR/git-rerere-guard.sh"

assert "W10: fixture — the shim is executable (a non-exec shim takes the warn branch)" \
    test -x "$W10_DIR/git-rerere-guard.sh"

W_LANE6="$(make_isolated_lane W-shim)"
W10_SCRIPT_SAVED="$SCRIPT"
SCRIPT="$W10_DIR/seed-warm-lane.sh"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$W_BASE" "$W_LANE6" --fresh-checkout
W10_RC="$RC"
W10_OUT="$OUT"
# RESTORED IMMEDIATELY, in the same sub-block: this suite is long-lived and every
# later block reads $SCRIPT, so a leaked override would silently retarget the
# remainder of a 440-assert run at a stale copy.
SCRIPT="$W10_SCRIPT_SAVED"

assert "W10: the SCRIPT global was restored (later blocks must not run the copy)" \
    bash -c '[ "$1" = "$2" ]' _ "$SCRIPT" "$REPO_ROOT/scripts/seed-warm-lane.sh"

# Exactly one line, so a future call that ALSO ran `check` cannot satisfy the
# `arm` assert by accident.
assert "W10: the guard was invoked exactly once" \
    bash -c '[ "$(wc -l < "$1")" -eq 1 ]' _ "$W10_ARGV"

assert "W10: the argv is EXACTLY 'arm <lane_dir>'" \
    bash -c '[ "$(cat "$1")" = "arm $2" ]' _ "$W10_ARGV" "$W_LANE6"

assert "W10: ...argv[1] is 'arm'" \
    bash -c '[ "$(cut -d" " -f1 "$1")" = arm ]' _ "$W10_ARGV"

assert "W10: ...and is explicitly NOT 'check' (which would leave the fleet armed)" \
    bash -c '[ "$(cut -d" " -f1 "$1")" != check ]' _ "$W10_ARGV"

# The exit-0 branch, reachable only under the shim: seed must still honour its
# C5/C6/E3/H1c/I3 single-use-stdout contract on the SUCCESS path too.
assert "W10: seed still exits 0 on the guard-success branch" \
    test "$W10_RC" -eq 0

assert "W10: ...and STDOUT is still exactly <lane_dir>/target on that branch" \
    bash -c '[ "$1" = "$2" ]' _ "$W10_OUT" "$W_LANE6/target"

test_summary
