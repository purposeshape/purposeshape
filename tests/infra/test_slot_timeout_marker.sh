#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_slot_timeout_marker.sh
#
# Guard for task 6024 (the esc-5848-2 / esc-5893-3 infra-hold class): a
# finite-WAIT slot_acquire deadline must be POSITIVELY identifiable in a verify
# log, so dark-factory classifies it as SEMAPHORE_TIMEOUT instead of guessing
# from a loose whole-output co-occurrence. DF's detector is already deployed and
# line-anchored (`^[ \t]*` + the sentinel, DF task 3679); this suite pins the
# reify-side emission contract that detector depends on.
#
# CONTRACT UNDER TEST (scripts/lib_slot_acquire.sh):
#   On the finite-WAIT rc=75 branch -- and ONLY there -- slot_acquire emits
#   exactly ONE line to stderr whose FIRST TOKEN is at COLUMN 0:
#     <SENTINEL> reason=<R> slots=<N> waited=<secs> disposition=<D> lock=<LOCK_BASE>
#   where <SENTINEL> is the '@@REIFY_SLOT_' prefix followed by 'TIMEOUT@@'
#   (assembled at runtime below -- see SELF-POLLUTION DISCIPLINE). It is never
#   emitted under WAIT=unlimited, never on an uncontended fast-path acquire, and
#   never folded into the existing human-readable deadline messages -- those are
#   dark-factory's OTHER grounded anchors and must stay verbatim.
#
#   Two field-level properties are pinned as their own cases because both are
#   invisible in the happy path:
#     - lock= is TERMINAL. It is the one operator-controlled field, so it is the
#       one that can carry whitespace; last position means a space-bearing path
#       extends the line instead of shifting reason=/slots=/waited=/disposition=
#       out from under a field-position parser (A9).
#     - disposition= distinguishes "the caller aborted with 75" (fatal -- the
#       three wrapper paths) from "the deadline passed and the work ran anyway"
#       (soft -- run_all.sh's pool worker, C). Without it the wire cannot tell a
#       degraded-but-fine pool from a genuine starvation abort, which would
#       recreate the misclassification this task exists to remove, inverted.
#
# SELF-POLLUTION DISCIPLINE (mandatory -- this test must not become the very
# incident it prevents):
#   This file's own stdout/stderr is captured into <n>.out and RE-EMITTED by the
#   outer run_all.sh into the merge-gate verify log -- exactly the stream
#   dark-factory classifies. A bare column-0 sentinel leaking from here would
#   make DF classify the ENTIRE merge verify as SEMAPHORE_TIMEOUT, recreating the
#   infra-hold class this task exists to fix, from inside the fix. DF's anchor
#   tolerates leading whitespace, so INDENTING IS NOT A DEFENCE. Therefore:
#     - the token is assembled at runtime from SP, so it is never contiguous in
#       this file's source nor in any assert description;
#     - every captured marker stays in a mktemp file and is never cat/echoed;
#     - all assert checkers are QUIET grep predicates, so assert's on-FAIL
#       captured-output dump (tests/infra/test_helpers.sh) stays empty.
#   Same idiom as tests/infra/test_run_all_clock_marker_sanitize.sh:38-42 (CP=)
#   for the @@REIFY_CLOCK_* family; the identical hazard there is a recorded
#   incident (tests/infra/test_test_run_semaphore.sh:61-69, esc-3940-81).
#
# Auto-discovered by tests/infra/run_all.sh via the test_*.sh glob; declared
# `pool` in tests/infra/run-all-classification.manifest (hermetic mktemp
# fixtures, private lock paths, no cargo and no CPU burn).
#
# THE TEXT CONTRACT AND THE CHANNEL. With dark-factory ε deployed, a verify
# whose channel dark-factory allocated (its `channel_open` header) takes
# SEMAPHORE_TIMEOUT only from `slot_timeout` records, never from this text
# (docs/prds/v0_6/run-all-runner-infra-harness.md §4 C3 rules 1/4). The text
# contract pinned here still serves channel-absent consumers (rule 2); A9 also
# pins the record twin of the sentinel line.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
SCRIPTS_DIR="$REPO_ROOT/scripts"
RUN_ALL="$SCRIPT_DIR/run_all.sh"
# The sanitizer rules' and their application sites' home (task 8689); A6
# reads its source, while Sections C and H keep running $RUN_ALL itself.
RUN_ALL_OUTPUT_LIB="$SCRIPT_DIR/run_all_output_lib.sh"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh" >&2
    exit 1
}
# shellcheck source=tests/infra/test_helpers.sh
source "$SCRIPT_DIR/test_helpers.sh"
# classification_stamp_bucket: stamps each fixture member's bucket pragma.
# shellcheck source=tests/infra/run-all-classification-lib.sh
source "$SCRIPT_DIR/run-all-classification-lib.sh"

# The sentinel under test, assembled at runtime (see SELF-POLLUTION DISCIPLINE).
# SP is the live prefix; SENTINEL is the whole token, which exists only as a
# runtime value and never as a literal in this file.
SP='@@REIFY_SLOT_'
SENTINEL="${SP}TIMEOUT@@"

# dark-factory's OTHER slot anchor, the per-wrapper deadline line, as a POSIX
# ERE. Transcribed ONCE, here, because two sections read it: A6d (synthetic,
# over the rules run_all.sh actually applies) and Section H2/H3 (behavioural,
# over real re-emitted output).
#
# TRANSCRIPTION of the live `_SLOT_ACQUIRE_DEADLINE_RE` in
# orchestrator/src/orchestrator/verify_classify.py, with THREE deliberate
# spelling differences -- enumerated in full, because a transcription that
# UNDERSTATES how far it diverges is worse than one that diverges. Each is
# verified to preserve match semantics over all four grounded shapes (bare,
# indented, `ERROR: `-prefixed, `within unlimiteds`):
#   1. `[[:blank:]]*` for `^[ \t]*` -- GNU grep -E does not honour `\t` inside
#      a bracket expression (the same trap the H_DF_SENTINEL_ANCHOR note
#      below records).
#   2. `([^[:alnum:]]|$)` for the trailing `\b` -- if anything LOOSER, which is
#      the safe direction for an assertion that a count is ZERO.
#   3. `.{1,40}` for DF's `.{1,40}?`. POSIX ERE HAS NO LAZY QUANTIFIER, so the
#      `?` cannot be carried across: GNU grep -E parses `{1,40}?` as an
#      OPTIONAL group, `(.{1,40})?`, which also matches ZERO characters -- a
#      silent and much larger looseness than the two above. Dropping it is the
#      FAITHFUL reading, not a shortcut: greedy vs. lazy changes only WHICH
#      span a backtracking engine settles on, never WHETHER a match exists, and
#      Python's `.{1,40}?` requires >= 1 character exactly as `.{1,40}` does.
#      All four grounded shapes carry 9-11 characters in that span.
#
# CROSS-REPO: a transcription, never the source of truth. If either side moves
# -- DF's allowlist growing past three basenames, or a wrapper's message
# changing -- this anchor AND run_all_output_lib.sh's $_RA_SLOT_BASENAME_SANITIZE must
# both be re-verified against verify_classify.py.
H_DF_ANCHOR='^[[:blank:]]*(ERROR: )?(lib_test_semaphore|cargo-test-occt-gated|lib_lane_x_flock)\.sh: failed to acquire .{1,40} within [^[:space:]]+s([^[:alnum:]]|$)'

# dark-factory's live SENTINEL anchor, the twin of H_DF_ANCHOR, semantics
# verbatim: `^[ \t]*` TOLERATES leading whitespace, so INDENTING IS NOT A
# DEFENCE (H1d pins that). POSIX [[:blank:]] is exactly space+tab -- GNU grep -E
# does not honour `\t` inside a bracket expression, so spelling it that way
# would silently match a literal `t`.
H_DF_SENTINEL_ANCHOR="^[[:blank:]]*${SP}TIMEOUT@@"

_TMPDIRS=()
_HOLDERS=()
cleanup() {
    for _p in "${_HOLDERS[@]+${_HOLDERS[@]}}"; do
        kill "$_p" 2>/dev/null || true
        wait "$_p" 2>/dev/null || true
    done
    for _d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$_d"; done
}
trap cleanup EXIT

# --- Quiet grep predicates, used via assert (functions, so assert's
# no-subshell direct-call path runs them in this shell -- esc-4959-57).
# QUIET IS LOAD-BEARING, not style: assert dumps a FAILING checker's captured
# output, and a live column-0 sentinel in that dump is precisely the leak this
# file must never cause. `-- "$2"` end-of-options guard for needles that could
# otherwise be parsed as options.
_has_line()   { grep -qE -- "$2" "$1"; }     # <file> <ERE>     -> 0 if a line matches
_has_text()   { grep -qF -- "$2" "$1"; }     # <file> <literal> -> 0 if present
_lacks_text() { ! grep -qF -- "$2" "$1"; }   # <file> <literal> -> 0 if ABSENT

# --- Background slot holder + race-free ready handshake.
# Preferred over a bare `sleep 0.2` (the T20 idiom) because the ready marker
# CAUSALLY guarantees the holder owns `flock -x` before the contended acquire
# starts -- without it the exactly-one-sentinel assertions can go green-on-a-lie
# under host load. Modelled on tests/infra/test_verify_semaphore_e2e.sh:1119-1123.
# The hold is tied to an EVENT, not to the clock: the holder `exec`s into a sleep
# that only _reap_slot / the EXIT trap ends, so it outlives every outer `timeout`
# below (Section C's nested run_all.sh runs under `timeout 300`) however slow the
# host is. A fixed `sleep 45` could release before a throttled worker tried to
# acquire, and C1/C5 would then see no contention (task 12844). The 1800s is only
# an anti-hang cap for a holder orphaned by a SIGKILLed suite, above run_all's
# 1200s member budget; no run reaches it.
_HOLDER_PID=""
_hold_slot() {  # <lock-base> <slot-n>
    local _lock="$1" _slot="$2" _ready="$1.ready-$2" _i=0
    rm -f "$_ready"
    ( flock -x 9; : > "$_ready"; exec sleep 1800 ) 9>>"${_lock}.slot-${_slot}" &
    _HOLDER_PID=$!
    _HOLDERS+=("$_HOLDER_PID")
    while [ ! -e "$_ready" ]; do
        _i=$((_i + 1))
        if [ "$_i" -ge 1200 ]; then
            echo "ERROR: slot holder never signalled ready for ${_lock}.slot-${_slot}" >&2
            return 1
        fi
        sleep 0.05
    done
    return 0
}

_reap_slot() {  # <lock-base> <slot-n>
    if [ -n "$_HOLDER_PID" ]; then
        kill "$_HOLDER_PID" 2>/dev/null || true
        wait "$_HOLDER_PID" 2>/dev/null || true
        _HOLDER_PID=""
    fi
    rm -f "${1}.slot-${2}" "${1}.ready-${2}" "$1"
}

TMPA="$(mktemp -d)"; _TMPDIRS+=("$TMPA")

echo "=== A: slot_acquire finite-WAIT deadline emits the slot-timeout sentinel ==="

# --- A1/A2/A3: the emission itself, driven directly against the shared lib.
# 5-arg call (the target signature): empty 4th REASON so clock-stop accounting
# is untouched, explicit 5th TIMEOUT_REASON. Extra positional args are ignored
# by a bash function, so this call shape is valid against BOTH the pre- and
# post-fix signature -- what makes it a true RED probe rather than a syntax error.
A_LOCK="$TMPA/a.lock"
A_ERR="$TMPA/a.err"

_hold_slot "$A_LOCK" 1

A_EXIT=0
timeout 30 bash -c '
    source "$1/lib_slot_acquire.sh"
    slot_acquire "$2" 1 2 "" "occt_slot_starvation"
' _ "$SCRIPTS_DIR" "$A_LOCK" 2>"$A_ERR" || A_EXIT=$?

_reap_slot "$A_LOCK" 1

# Counted, not just probed: a future double-emit is as much a contract break as
# no emit (DF would see the same category twice from one wait).
A_ANY_COUNT="$(grep -cF -- "$SENTINEL" "$A_ERR" || true)"
A_COL0_COUNT="$(grep -cE -- "^${SP}TIMEOUT@@" "$A_ERR" || true)"

assert "A1a: contended finite WAIT=2 returns 75 (EX_TEMPFAIL; got $A_EXIT)" \
    test "$A_EXIT" -eq 75
assert "A1b: stderr carries EXACTLY ONE slot-timeout sentinel line (got $A_ANY_COUNT)" \
    test "$A_ANY_COUNT" -eq 1
assert "A3: the sentinel sits at COLUMN 0 -- dark-factory's line anchor (got $A_COL0_COUNT)" \
    test "$A_COL0_COUNT" -eq 1
assert "A2a: sentinel carries reason=/slots=/waited=/disposition=/lock= in that order, waited= is digits" \
    _has_line "$A_ERR" "^${SP}TIMEOUT@@ reason=occt_slot_starvation slots=1 waited=[0-9]+ disposition=fatal lock=.+$"
# A2a's trailing `$` already pins lock= as the LAST field; this pins its VALUE,
# literally (grep -F), since a lock path is full of ERE metacharacters.
assert "A2b: the lock= field carries the LOCK_BASE actually passed" \
    _has_text "$A_ERR" "lock=${A_LOCK}"
assert "A2c: an un-specified disposition defaults to fatal (pre-existing callers unchanged)" \
    _has_line "$A_ERR" " disposition=fatal "

echo ""
echo "--- A7/A8: the TIMEOUT_REASON fallback chain, both branches ---"

# No in-repo caller takes either branch after task 6024 -- every call site passes
# an explicit 5th arg. That is exactly why they are pinned HERE: the fallback is
# still reachable by any future or out-of-tree caller, and whatever token it
# produces lands on a CROSS-REPO wire. Untested-but-observable is the gap.

# A7: 3-arg call -> the literal `slot_acquire` fallback token.
A7_LOCK="$TMPA/a7.lock"
A7_ERR="$TMPA/a7.err"
_hold_slot "$A7_LOCK" 1
A7_EXIT=0
timeout 30 bash -c '
    source "$1/lib_slot_acquire.sh"
    slot_acquire "$2" 1 1
' _ "$SCRIPTS_DIR" "$A7_LOCK" 2>"$A7_ERR" || A7_EXIT=$?
_reap_slot "$A7_LOCK" 1

assert "A7a: a bare 3-arg call still deadlines with 75 (got $A7_EXIT)" \
    test "$A7_EXIT" -eq 75
assert "A7b: with neither REASON nor TIMEOUT_REASON the wire carries reason=slot_acquire" \
    _has_line "$A7_ERR" "^${SP}TIMEOUT@@ reason=slot_acquire slots=1 waited=[0-9]+ disposition=fatal lock=.+$"

# A8: 4-arg call -> TIMEOUT_REASON inherits the clock REASON.
A8_LOCK="$TMPA/a8.lock"
A8_ERR="$TMPA/a8.err"
_hold_slot "$A8_LOCK" 1
A8_EXIT=0
REIFY_CLOCK_HEARTBEAT_SECS=3600 timeout 30 bash -c '
    source "$1/lib_slot_acquire.sh"
    slot_acquire "$2" 1 1 "a8_inherited_probe"
' _ "$SCRIPTS_DIR" "$A8_LOCK" 2>"$A8_ERR" || A8_EXIT=$?
_reap_slot "$A8_LOCK" 1

assert "A8a: a 4-arg call still deadlines with 75 (got $A8_EXIT)" \
    test "$A8_EXIT" -eq 75
assert "A8b: with no TIMEOUT_REASON the clock REASON is inherited onto the sentinel" \
    _has_line "$A8_ERR" "^${SP}TIMEOUT@@ reason=a8_inherited_probe slots=1 waited=[0-9]+ disposition=fatal lock=.+$"

echo ""
echo "--- A9: a whitespace-bearing LOCK_BASE cannot shift any other field ---"

# The guard on the terminal-lock= ordering choice stated in this file's header
# (rationale in full: slot_emit_timeout's header in scripts/lib_slot_acquire.sh).
# Move lock= back into the middle and the shape assertion below goes RED.
A9_DIR="$TMPA/a9 dir"
mkdir -p "$A9_DIR"
A9_LOCK="$A9_DIR/a9 lock.lock"
A9_ERR="$TMPA/a9.err"
A9_EVENTS="$TMPA/a9.events.jsonl"
_hold_slot "$A9_LOCK" 1
A9_EXIT=0
REIFY_VERIFY_EVENT_LOG="$A9_EVENTS" timeout 30 bash -c '
    source "$1/lib_slot_acquire.sh"
    slot_acquire "$2" 1 1 "" "occt_slot_starvation"
' _ "$SCRIPTS_DIR" "$A9_LOCK" 2>"$A9_ERR" || A9_EXIT=$?
_reap_slot "$A9_LOCK" 1

assert "A9a: a space-bearing lock base still deadlines with 75 (got $A9_EXIT)" \
    test "$A9_EXIT" -eq 75
assert "A9b: every fixed field is intact and unshifted despite the spaces" \
    _has_line "$A9_ERR" "^${SP}TIMEOUT@@ reason=occt_slot_starvation slots=1 waited=[0-9]+ disposition=fatal lock=.+$"
assert "A9c: the whole space-bearing path survives verbatim in the terminal lock= field" \
    _has_text "$A9_ERR" "lock=${A9_LOCK}"

# A9d-A9f: the same deadline's RECORD twin on the verify event channel, the one
# a dark-factory consumer with the channel classifies from (C3 rule 4). Read
# through the stdlib reader, never parsed here; its output carries the lock
# path, never the sentinel. emitter=unknown is the documented fallback for a
# `bash -c` caller (tests/infra/README.md "Writers"), and matching lock= against
# the whole space-bearing path proves the field is verbatim and unshifted.
A9_RECORDS="$TMPA/a9.records.jsonl"
A9_VERIFY_EVENTS="$SCRIPT_DIR/verify_events.py"
A9_REC_N="$(python3 -I "$A9_VERIFY_EVENTS" query "$A9_EVENTS" --event slot_timeout --count || true)"
A9_FIELDS_N="$(python3 -I "$A9_VERIFY_EVENTS" query "$A9_EVENTS" --event slot_timeout \
    --where reason=occt_slot_starvation --where slots=1 --where disposition=fatal \
    --where emitter=unknown --where "lock=$A9_LOCK" --count || true)"
python3 -I "$A9_VERIFY_EVENTS" query "$A9_EVENTS" --event slot_timeout > "$A9_RECORDS" || true

assert "A9d: the deadline wrote exactly ONE slot_timeout record (got ${A9_REC_N:-none})" \
    test "${A9_REC_N:-0}" -eq 1
assert "A9e: exactly one record carries reason, slots, disposition, emitter and the verbatim lock (got ${A9_FIELDS_N:-none})" \
    test "${A9_FIELDS_N:-0}" -eq 1
assert "A9f: the record's waited is a JSON integer" \
    _has_line "$A9_RECORDS" '"waited": ?[0-9]+[,}]'

echo ""
echo "--- A4: uncontended fast-path acquire is silent (negative control) ---"

A4_LOCK="$TMPA/a4.lock"
A4_ERR="$TMPA/a4.err"
A4_EXIT=0
timeout 30 bash -c '
    source "$1/lib_slot_acquire.sh"
    slot_acquire "$2" 1 2 "" "occt_slot_starvation"
' _ "$SCRIPTS_DIR" "$A4_LOCK" 2>"$A4_ERR" || A4_EXIT=$?
rm -f "$A4_LOCK" "${A4_LOCK}.slot-1"

assert "A4a: uncontended acquire returns 0 (got $A4_EXIT)" \
    test "$A4_EXIT" -eq 0
assert "A4b: uncontended fast path emits NO sentinel" \
    _lacks_text "$A4_ERR" "$SENTINEL"

echo ""
echo "--- A5: WAIT=unlimited can never emit the sentinel (structural, not conditional) ---"

A5_LOCK="$TMPA/a5.lock"
A5_ERR="$TMPA/a5.err"
_hold_slot "$A5_LOCK" 1
A5_EXIT=0
timeout 3 bash -c '
    source "$1/lib_slot_acquire.sh"
    slot_acquire "$2" 1 unlimited "" "occt_slot_starvation"
' _ "$SCRIPTS_DIR" "$A5_LOCK" 2>"$A5_ERR" || A5_EXIT=$?
_reap_slot "$A5_LOCK" 1

assert "A5a: WAIT=unlimited against a held slot never returns; the outer timeout fires (124; got $A5_EXIT)" \
    test "$A5_EXIT" -eq 124
assert "A5b: WAIT=unlimited emits NO sentinel (the deadline branch is unreachable)" \
    _lacks_text "$A5_ERR" "$SENTINEL"

echo ""
echo "--- A6: what run_all.sh's re-emission sanitizer does to this family (drift guard) ---"

# DERIVED from run_all_output_lib.sh (the sanitizer's home since task 8689;
# run_all.sh sources it), never hardcoded -- that is what makes this a guard
# rather than a restatement. For a given sanitizing FUNCTION it recovers the
# ORDERED list of rule VARIABLE NAMES that function actually applies, then
# resolves each name to its own `^<NAME>='...'` definition. Keying off the
# parsed chain (not a hardcoded name, and not a hardcoded count) is the whole
# point: a FOURTH sibling rule added tomorrow is picked up automatically and
# cannot bypass this guard.
#
# TWO SPELLINGS are resolved, so a refactor between them does not blind this:
# an INLINE `sed -e "$NAME" -e "$NAME"` chain in the function body, and a
# reference to the hoisted `"${_RA_SANITIZE_SED[@]}"` array (whose own
# definition is then parsed for the same names). run_all_output_lib.sh uses the
# hoisted form; the inline form is what it used when this guard was written.
#
# AND BOTH CAPTURED-OUTPUT SITES, not one. run_all sanitizes captured output
# in TWO places -- the per-member replay (_ra_emit_sanitized) and the Summary
# FAILED region (_ra_collect_fail_detail, which is what verify.sh / DF's
# merge-gate block reason quote verbatim). Reading only the first left exactly
# the false green this assertion is otherwise designed to catch: a fourth rule
# wired into _ra_emit_sanitized and forgotten at the collector would satisfy
# an emit-only arity check while the collector shipped a gap, and Section H
# asserts only the two SLOT rules' effects. A6e compares the two derived
# lists directly, which is what makes "the two paths cannot drift" a
# machine-checked property rather than a claim in a comment. The serial
# branches' live stream is held to every rule behaviourally, on real run_all
# output, by test_run_all.sh T33f/T33g.
#
# WHY THAT MATTERS, historically: this assertion used to extract exactly one
# name, _RA_CLOCK_SANITIZE, and assert the sentinel survived it. Its comment
# warned only about BROADENING that one rule to `s/@@REIFY_/.../`. Task 6389
# then added two SIBLING rules (_RA_SLOT_SANITIZE, _RA_SLOT_BASENAME_SANITIZE),
# which walked straight past the guard: A6 would have gone on asserting "the
# sentinel survives" while _ra_emit_sanitized no longer let it. A6 is the only
# thing in this repo that reads the sanitizer out of source, so a false green
# here is silent.
#
# THE POST-CHANGE TRUTH about the cross-repo seam, which A6 no longer states
# and must not be read as stating: survival of run_all's OWN pool-wait sentinel
# is guaranteed by FD-2 ROUTING -- the pool worker writes to the inherited
# parent fd 2, so it never enters this re-emission path at all -- and NOT by
# the sanitizer's prefix scope. That is pinned behaviourally, on real run_all
# output, by C1/C2/C5. A6 now pins something narrower and still worth pinning:
# exactly WHICH rules run, and what each of them does to this family.

# _a6_rules_of <function-name> -> one rule VARIABLE NAME per line, in the
# order that function applies them. Empty output means "derived nothing",
# which A6a/A6e surface as RED rather than as a silent pass.
_a6_rules_of() {
    local _a6_fn="$1" _a6_src
    _a6_src="$(sed -n "/^${_a6_fn}() {\$/,/^}\$/p" "$RUN_ALL_OUTPUT_LIB")"
    if [[ $_a6_src == *'_RA_SANITIZE_SED[@]'* ]]; then
        _a6_src="${_a6_src}
$(sed -n 's/^_RA_SANITIZE_SED=(\(.*\))$/\1/p' "$RUN_ALL_OUTPUT_LIB" | head -1)"
    fi
    printf '%s\n' "$_a6_src" \
        | grep -oE -- '-e "\$[A-Za-z_][A-Za-z0-9_]*"' \
        | sed 's/^-e "\$//; s/"$//' || true
}

# A6i: the A6 derivation must be a pure predicate on the captured source. A
# reader that quits early (grep -q) behind a printf, under this suite's
# pipefail, reports a PRESENT array reference as absent via SIGPIPE 141. Real
# sanitizing bodies are ~240 bytes, so they lose that race only under load; the
# ~1.1 MB tail here overflows the 64 KiB pipe buffer, which makes it certain
# (task 12844). Counts only in the description (SELF-POLLUTION DISCIPLINE).
A6I_FIXTURE="$TMPA/a6i-run_all_output_lib.sh"
{
    printf '%s\n' \
        "_A6I_A='s/x/X/'" \
        "_A6I_B='s/y/Y/'" \
        "_A6I_C='s/z/Z/'" \
        '_RA_SANITIZE_SED=(-e "$_A6I_A" -e "$_A6I_B" -e "$_A6I_C")' \
        '_a6i_sanitized() {' \
        '    sed "${_RA_SANITIZE_SED[@]}" "$1"'
    awk 'BEGIN{for(i=0;i<110000;i++) print "    : pad"}'
    printf '%s\n' '}'
} > "$A6I_FIXTURE"
A6I_NAMES="$(RUN_ALL_OUTPUT_LIB="$A6I_FIXTURE" _a6_rules_of _a6i_sanitized)"
A6I_N="$(grep -c . <<<"$A6I_NAMES" || true)"
_a6i_names_ok() {  # <derived-list>
    [ "$1" = "$(printf '%s\n%s\n%s' _A6I_A _A6I_B _A6I_C)" ]
}
assert "A6i: the derivation finds the hoisted chain behind a function body larger than a pipe buffer (derived $A6I_N)" \
    _a6i_names_ok "$A6I_NAMES"

A6_EMIT_NAMES="$(_a6_rules_of _ra_emit_sanitized)"
A6_DETAIL_NAMES="$(_a6_rules_of _ra_collect_fail_detail)"

A6_RULE_NAMES=()
while IFS= read -r _a6_n; do
    [ -n "$_a6_n" ] || continue
    A6_RULE_NAMES+=("$_a6_n")
done < <(printf '%s\n' "$A6_EMIT_NAMES")

# Resolve each parsed NAME to its definition. A name that resolves to nothing
# is dropped here and shows up as an arity mismatch in A6a -- which is exactly
# how an unwired or renamed rule is caught.
A6_EXPRS=()
for _a6_n in "${A6_RULE_NAMES[@]+"${A6_RULE_NAMES[@]}"}"; do
    _a6_e="$(sed -n "s/^${_a6_n}='\(.*\)'\$/\1/p" "$RUN_ALL_OUTPUT_LIB" | head -1)"
    [ -n "$_a6_e" ] || continue
    A6_EXPRS+=("$_a6_e")
done
A6_N_NAMES="${#A6_RULE_NAMES[@]}"
A6_N_EXPRS="${#A6_EXPRS[@]}"

A6_SED_ARGS=()
for _a6_e in "${A6_EXPRS[@]+"${A6_EXPRS[@]}"}"; do A6_SED_ARGS+=(-e "$_a6_e"); done
# Identity fallback so a derivation failure surfaces as A6a's RED rather than
# as a sed usage error that aborts the suite.
[ "$A6_N_EXPRS" -gt 0 ] || A6_SED_ARGS=(-e 's/^//')

_a6_arity_ok() {  # <resolved> <parsed> <minimum>
    [ "$1" -eq "$2" ] && [ "$1" -ge "$3" ]
}

assert "A6a: every rule _ra_emit_sanitized applies resolved to a definition, and at least the three expected are wired (parsed $A6_N_NAMES, resolved $A6_N_EXPRS)" \
    _a6_arity_ok "$A6_N_EXPRS" "$A6_N_NAMES" 3

# A6e: THE ANTI-DRIFT ASSERTION. Both sanitizing sites must apply the same
# rules in the same order. Non-vacuity is carried by A6a above (the emit list
# is non-empty and >= 3), so an equal-but-empty pair cannot pass this pair of
# assertions together; A6e additionally requires the collector's own list to
# be non-empty so an unparseable collector is RED here and not just equal-to-
# nothing. Counts only in the description, per the SELF-POLLUTION DISCIPLINE
# at the top of this file.
A6_N_DETAIL="$(printf '%s\n' "$A6_DETAIL_NAMES" | grep -c . || true)"
_a6_same_chain() {  # <emit-list> <detail-list>
    [ -n "$1" ] && [ "$1" = "$2" ]
}
assert "A6e: _ra_collect_fail_detail applies the SAME ordered rule chain as _ra_emit_sanitized (emit $A6_N_NAMES, collector $A6_N_DETAIL)" \
    _a6_same_chain "$A6_EMIT_NAMES" "$A6_DETAIL_NAMES"

# A6b, PRESERVED VERBATIM IN INTENT: the CLOCK rule alone, extracted by its
# exact name, still leaves this family untouched at column 0. It is what keeps
# _RA_CLOCK_SANITIZE prefix-scoped to `@@REIFY_CLOCK_`, and it still turns RED
# on the `s/@@REIFY_/.../` broadening its own rationale block warns about --
# a broadening that would collapse three separately-scoped, separately-
# documented rules into one and silently take the basename half with it.
RA_SANITIZE_EXPR="$(sed -n "s/^_RA_CLOCK_SANITIZE='\(.*\)'\$/\1/p" "$RUN_ALL_OUTPUT_LIB" | head -1)"
A6_OUT="$TMPA/a6.out"
printf '%sTIMEOUT@@ reason=run_all_pool_starvation slots=1 waited=3 disposition=soft lock=/tmp/x.lock\n' "$SP" \
    | sed "${RA_SANITIZE_EXPR:-s/^//}" > "$A6_OUT"

assert "A6b: the CLOCK rule alone leaves the sentinel unrewritten, still at column 0 (its prefix scope)" \
    _has_line "$A6_OUT" "^${SP}TIMEOUT@@ "

# A6c/A6d: the NEW contract, over the FULL derived chain -- both halves of
# dark-factory's slot classification are neutralized by the rules run_all
# actually applies. Synthetic and cheap; Section H proves the same properties
# behaviourally, on real re-emitted output, which is what makes these two a
# fast drift guard rather than the primary evidence.
A6_FULL_OUT="$TMPA/a6-full.out"
printf '%sTIMEOUT@@ reason=run_all_pool_starvation slots=1 waited=3 disposition=soft lock=/tmp/x.lock\n' "$SP" \
    | sed "${A6_SED_ARGS[@]}" > "$A6_FULL_OUT"

A6_DEADLINE_OUT="$TMPA/a6-deadline.out"
printf 'lib_test_semaphore.sh: failed to acquire test slot within 0s (LOCK=/tmp/l, N=1)\n' \
    | sed "${A6_SED_ARGS[@]}" > "$A6_DEADLINE_OUT"
A6D_N="$(grep -acE -- "$H_DF_ANCHOR" "$A6_DEADLINE_OUT" || true)"

assert "A6c: the sentinel piped through the FULL applied chain IS rewritten to the quoted form" \
    _has_text "$A6_FULL_OUT" "@@REIFY_QUOTED_SLOT_TIMEOUT@@"
assert "A6d: a basename deadline line through the same chain no longer matches DF's anchor (got $A6D_N)" \
    test "$A6D_N" -eq 0

echo ""
echo "--- A6f/A6g: run_all's basename allowlist vs. reify's ACTUAL deadline emitters ---"

# $_RA_SLOT_BASENAME_SANITIZE hardcodes dark-factory's THREE-BASENAME allowlist
# into reify. Two sets have to agree for that rule to keep working, and only
# one of them is checkable from here:
#   - DF's allowlist vs. this file's $H_DF_ANCHOR: a CROSS-REPO obligation, and
#     it stays a documented manual re-verification (see $H_DF_ANCHOR's note) --
#     nothing in this repo can read verify_classify.py.
#   - DF's allowlist vs. REIFY's own emitters: checkable, and left unchecked it
#     is the live half of the risk. If a fourth reify wrapper starts emitting
#     `<basename>.sh: failed to acquire ` and DF's allowlist grows to match it,
#     that new emitter walks straight past this rule and reintroduces exactly
#     the esc-5623 misclassification the rule exists to close -- silently,
#     because every existing assertion here is about the three names that DO
#     match. A6f/A6g turn "someone will remember to widen the alternation"
#     into a RED test on the day the fourth emitter lands.
#
# Both sides are DERIVED, never listed: the allowlist is parsed back out of the
# rule's own BRE alternation, and the emitter set out of scripts/*.sh. Scoped
# to scripts/ deliberately -- run_all.sh's own H9 Lane-X line uses basename
# `run_all.sh`, is outside DF's allowlist BY DESIGN, and must not be swept in.
A6F_EXPR="$(sed -n "s/^_RA_SLOT_BASENAME_SANITIZE='\(.*\)'\$/\1/p" "$RUN_ALL_OUTPUT_LIB" | head -1)"
_a6f_alt="${A6F_EXPR#*'\('}"
_a6f_alt="${_a6f_alt%%'\)'*}"
A6F_ALLOWLIST="$(printf '%s\n' "$_a6f_alt" | sed 's/\\|/\n/g' | sed '/^$/d' | sort -u)"

# The emitter side: a non-comment `echo "<basename>.sh: failed to acquire `,
# with or without the `ERROR: ` prefix cargo-test-occt-gated.sh uses.
A6F_EMITTERS="$(grep -rhoE -- '^[^#]*echo "(ERROR: )?[a-z][a-z0-9_.-]*\.sh: failed to acquire ' "$SCRIPTS_DIR"/*.sh 2>/dev/null \
    | grep -oE -- '[a-z][a-z0-9_.-]*\.sh: failed to acquire' \
    | sed 's/\.sh: failed to acquire$//' | sort -u || true)"

A6F_N_ALLOW="$(printf '%s\n' "$A6F_ALLOWLIST" | grep -c . || true)"
A6F_N_EMIT="$(printf '%s\n' "$A6F_EMITTERS" | grep -c . || true)"

# A6f is the non-vacuity precondition for A6g: two empty sets are equal, so a
# derivation that silently stopped matching would otherwise pass forever.
_a6f_both_derived() {  # <n-allow> <n-emit> <minimum>
    [ "$1" -ge "$3" ] && [ "$2" -ge "$3" ]
}
_a6f_sets_equal() { [ "$1" = "$2" ]; }

assert "A6f: both sides derived non-vacuously (allowlist $A6F_N_ALLOW, scripts/ emitters $A6F_N_EMIT, expected >= 3)" \
    _a6f_both_derived "$A6F_N_ALLOW" "$A6F_N_EMIT" 3
assert "A6g: run_all's basename allowlist is exactly reify's set of deadline-line emitters (allowlist $A6F_N_ALLOW, emitters $A6F_N_EMIT)" \
    _a6f_sets_equal "$A6F_ALLOWLIST" "$A6F_EMITTERS"

echo ""
echo "=== B: each wrapper declares its OWN timeout reason, additively ==="

# Driven BEHAVIOURALLY (a real contended acquire through each wrapper), never by
# a source grep: the reason token is a cross-repo wire value, so what matters is
# what actually reaches stderr.
#
# B3 is the load-bearing REGRESSION half. The two human-readable deadline
# messages below are dark-factory's OTHER grounded anchors -- its
# _SLOT_ACQUIRE_DEADLINE_RE pins the script basename, the optional `ERROR: `
# prefix and the `within <N>s` shape, each "grounded in a line reify emits
# TODAY". Rewording them, or folding the sentinel into them, would silently
# delete three working detectors while adding one. B3 pins them with ^-anchored
# patterns and B4 pins that the sentinel is a SEPARATE line, so a later refactor
# cannot quietly merge the two.

# --- B0: scripts/lib_test_semaphore.sh -> reason=test_slot_starvation
# The highest-traffic call site (every verify test phase goes through it), and
# the one whose 5th arg is a deliberate literal duplicate of its 4th -- so a
# future edit that drops it would fall silently through the A7/A8 fallback chain
# and still emit a plausible-looking token. Covered behaviourally like B1/B2 so
# that edit goes RED here instead of being discovered on the DF side.
B0_LOCK="$TMPA/b0.lock"
B0_ERR="$TMPA/b0.err"
B0_MSGS="$TMPA/b0.msgs"
B0_MSG_RE='^lib_test_semaphore\.sh: failed to acquire test slot within 1s \(LOCK='

_hold_slot "$B0_LOCK" 1

B0_EXIT=0
# DISABLE explicitly emptied: an ambient REIFY_TEST_SEMAPHORE_DISABLE=1 would
# short-circuit the acquire entirely and make every assertion below vacuous.
REIFY_TEST_SEMAPHORE_LOCK="$B0_LOCK" REIFY_TEST_SEMAPHORE_CONCURRENCY=1 \
    REIFY_TEST_SEMAPHORE_WAIT=1 REIFY_TEST_SEMAPHORE_DISABLE= \
    REIFY_CLOCK_HEARTBEAT_SECS=3600 \
    timeout 30 bash -c '
        source "$1/lib_test_semaphore.sh"
        test_semaphore_acquire
    ' _ "$SCRIPTS_DIR" 2>"$B0_ERR" || B0_EXIT=$?

_reap_slot "$B0_LOCK" 1

{ grep -E -- "$B0_MSG_RE" "$B0_ERR" || true; } > "$B0_MSGS"

assert "B0a: test_semaphore_acquire on a held slot returns 75 (got $B0_EXIT)" \
    test "$B0_EXIT" -eq 75
assert "B0b: test-semaphore deadline sentinel carries reason=test_slot_starvation, at column 0" \
    _has_line "$B0_ERR" "^${SP}TIMEOUT@@ reason=test_slot_starvation slots=1 waited=[0-9]+ disposition=fatal lock=.+$"
assert "B0c: test-semaphore human deadline message is unchanged (DF's grounded anchor)" \
    test -s "$B0_MSGS"
assert "B0d: the test-semaphore sentinel is a SEPARATE line, not appended to that message" \
    _lacks_text "$B0_MSGS" "$SENTINEL"

echo ""
echo "--- B1: scripts/lib_lane_x_flock.sh -> reason=lane_x_slot_starvation ---"

# --- B1: scripts/lib_lane_x_flock.sh -> reason=lane_x_slot_starvation
B1_LOCK="$TMPA/b1.lock"
B1_ERR="$TMPA/b1.err"
B1_MSGS="$TMPA/b1.msgs"
# ^-anchored, matching dark-factory's own anchor shape for this line.
B1_MSG_RE='^lib_lane_x_flock\.sh: failed to acquire Lane-X lock within 1s \(LOCK='

_hold_slot "$B1_LOCK" 1

B1_EXIT=0
REIFY_LANE_X_FLOCK_LOCK="$B1_LOCK" REIFY_LANE_X_FLOCK_WAIT=1 \
    timeout 30 bash -c '
        source "$1/lib_lane_x_flock.sh"
        lane_x_flock_acquire
    ' _ "$SCRIPTS_DIR" 2>"$B1_ERR" || B1_EXIT=$?

_reap_slot "$B1_LOCK" 1

# Extract the human-message line(s) to their own file so B4 can assert on them
# with a quiet predicate; B3's `test -s` is what makes B4 non-vacuous.
{ grep -E -- "$B1_MSG_RE" "$B1_ERR" || true; } > "$B1_MSGS"

assert "B1a: lane_x_flock_acquire on a held lock returns 75 (got $B1_EXIT)" \
    test "$B1_EXIT" -eq 75
assert "B1b: lane-x deadline sentinel carries reason=lane_x_slot_starvation, at column 0" \
    _has_line "$B1_ERR" "^${SP}TIMEOUT@@ reason=lane_x_slot_starvation slots=1 waited=[0-9]+ disposition=fatal lock=.+$"
assert "B3a: lane-x human deadline message is unchanged (DF's grounded anchor)" \
    test -s "$B1_MSGS"
assert "B4a: the lane-x sentinel is a SEPARATE line, not appended to that message" \
    _lacks_text "$B1_MSGS" "$SENTINEL"

echo ""
echo "--- B2: scripts/cargo-test-occt-gated.sh -> reason=occt_slot_starvation ---"

B2_LOCK="$TMPA/b2.lock"
B2_ERR="$TMPA/b2.err"
B2_MSGS="$TMPA/b2.msgs"
B2_MSG_RE='^ERROR: cargo-test-occt-gated\.sh: failed to acquire OCCT slot within 1s \(LOCK='

_hold_slot "$B2_LOCK" 1

B2_EXIT=0
REIFY_OCCT_LOCK="$B2_LOCK" REIFY_OCCT_CONCURRENCY=1 REIFY_OCCT_LOCK_WAIT=1 \
    timeout 30 bash "$SCRIPTS_DIR/cargo-test-occt-gated.sh" true 2>"$B2_ERR" || B2_EXIT=$?

_reap_slot "$B2_LOCK" 1

{ grep -E -- "$B2_MSG_RE" "$B2_ERR" || true; } > "$B2_MSGS"

assert "B2a: the OCCT wrapper on a held slot exits 75 (got $B2_EXIT)" \
    test "$B2_EXIT" -eq 75
assert "B2b: OCCT deadline sentinel carries reason=occt_slot_starvation, at column 0" \
    _has_line "$B2_ERR" "^${SP}TIMEOUT@@ reason=occt_slot_starvation slots=1 waited=[0-9]+ disposition=fatal lock=.+$"
assert "B3b: OCCT human deadline message is unchanged, ERROR: prefix intact (DF's grounded anchor)" \
    test -s "$B2_MSGS"
assert "B4b: the OCCT sentinel is a SEPARATE line, not appended to that message" \
    _lacks_text "$B2_MSGS" "$SENTINEL"

echo ""
echo "=== C: run_all.sh's pool wait reaches the PARENT's stderr, unsanitized ==="

# THE HIGHEST-VALUE CASE. run_all.sh's pool wait is the one finite-WAIT path
# absent from dark-factory's three-basename grounded allowlist
# (lib_test_semaphore | cargo-test-occt-gated | lib_lane_x_flock), so the
# sentinel is the ONLY route by which a starved pool wait can ever be
# classified. Everything else in this suite hardens a path DF could already
# see; this section covers the one it could not.
#
# ONE invisible fact makes it work, and it is pinned here behaviourally:
#   the pool worker's slot_acquire writes to the INHERITED parent fd 2 -- the
#   `> .out 2>&1` redirect is scoped to the member `bash` command only -- so
#   the marker never enters the sanitized re-emission path at all.
#
# That FD-2 ROUTING is now the SOLE guarantee. Until task #6389 there was a
# second one -- run_all's sanitizer was prefix-scoped to `@@REIFY_CLOCK_` and
# structurally could not rewrite this family -- and that half is GONE:
# $_RA_SLOT_SANITIZE rewrites exactly this prefix in member-captured output.
# So C1/C2/C5 are no longer belt-and-braces; they are the only thing standing
# between a routing change in run_all's pool worker and a silently
# unclassifiable starved pool wait. A6 no longer pins any part of this: it now
# pins WHICH rules run and what they do (including that they DO rewrite this
# family), which is the opposite claim.
#
# RECURSION NOTE: run_all.sh is driven against a TEMP fixture dir only, never
# the real tests/infra/ (this file is itself auto-discovered by the outer
# run_all).

if [ ! -f "$RUN_ALL" ]; then
    assert "run_all.sh present (skipped - pool substrate missing)" false
    test_summary
    exit 0
fi

TMPC="$(mktemp -d)"; _TMPDIRS+=("$TMPC")

# One trivial passing fixture stamped `pool` in a private dir, so discovery
# sees exactly this member and nothing from the real suite.
cat > "$TMPC/test_marker_member.sh" <<'MEMBEREOF'
#!/usr/bin/env bash
echo "marker member fixture ran"
exit 0
MEMBEREOF
chmod +x "$TMPC/test_marker_member.sh"

C_POOL_LOCK="$TMPC/pool.lock"
RA_OUT="$TMPC/ra_out.txt"

_hold_slot "$C_POOL_LOCK" 1

# POOL_WAIT=1 makes the worker's slot_acquire deadline in ~1s. The pool is a
# SOFT admission, so the member still runs unslotted and run_all still exits 0 --
# the sentinel is the ONLY observable, which is exactly the point. C4 pins that
# exit-0 half rather than leaving it as prose: C1/C3 are all emitted BEFORE the
# member runs, so every one of them would still pass if a pool-slot deadline
# became fatal (the regression run_all.sh's own soft-admission comment guards).
C_RC=0
classification_stamp_bucket pool "$TMPC/test_marker_member.sh"
REIFY_RUN_ALL_POOL_LOCK="$C_POOL_LOCK" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=1 \
    REIFY_RUN_ALL_POOL_WAIT=1 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    timeout 300 bash "$RUN_ALL" "$TMPC" > "$RA_OUT" 2>&1 || C_RC=$?

_reap_slot "$C_POOL_LOCK" 1

# $RA_OUT deliberately HOLDS a live column-0 sentinel -- it is the assertion
# target. It must stay in this temp file: never cat it, never let it reach this
# test's own stdout, or the outer run_all re-emits it into the merge-gate verify
# log and dark-factory misclassifies the whole verify. Quiet checkers only.

# C3 FIRST: without these, C1/C2 could pass vacuously via the legacy serial
# fallback (which has no pool wait at all, hence no sentinel to find or rewrite).
assert "C3a: the pool path was actually taken (INFO: run_all.sh pool: N= present)" \
    _has_text "$RA_OUT" "INFO: run_all.sh pool: N="
assert "C3b: the fixture member actually ran" \
    _has_text "$RA_OUT" "--- Running: test_marker_member.sh ---"

assert "C1: pool deadline sentinel reaches run_all's own output with reason=run_all_pool_starvation, at column 0" \
    _has_line "$RA_OUT" "^${SP}TIMEOUT@@ reason=run_all_pool_starvation slots=1 waited=[0-9]+ disposition=soft lock=.+$"
assert "C2: that sentinel is never rewritten to the QUOTED form (it rode the inherited parent fd 2)" \
    _lacks_text "$RA_OUT" "@@REIFY_QUOTED_SLOT_"
# C4/C5 are the two halves of "a soft deadline is not a starvation abort". C4 is
# the BEHAVIOUR (the run completed anyway); C5 is that the behaviour is legible
# ON THE WIRE, which is the only half a consumer in another repo can see. The
# three wrapper paths emit disposition=fatal (B0b/B1b/B2b) for the same reason.
assert "C4: soft admission -- run_all still exits 0 despite the pool deadline (got $C_RC)" \
    test "$C_RC" -eq 0
assert "C5: the pool sentinel says disposition=soft, so the wire distinguishes it from an abort" \
    _has_line "$RA_OUT" "^${SP}TIMEOUT@@ .* disposition=soft "

echo ""
echo "=== H: run_all.sh neutralises the SLOT family in re-emitted member output ==="

# THE TEXT BACKSTOP for channel-absent consumers. A verify whose channel
# dark-factory allocated never consults this text (C3 rule 4, header above),
# but a consumer without the channel still classifies the re-emitted log, and
# any member -- one that quotes a live sentinel in assertion prose, or leaks one
# from a nested subprocess -- can put a live anchor there. Section H pins the
# backstop: run_all.sh NEUTRALIZES the slot family in the member output it
# re-emits, so no member's captured bytes can reach such a classifier wearing a
# live anchor.
#
# This is the exact two-layer framing the @@REIFY_CLOCK_ family already uses
# (run_all_output_lib.sh's _RA_CLOCK_SANITIZE block, about the per-source stderr-isolation
# patches of tasks 4802/4887/4931 that could not close the assertion-text half).
#
# WHAT IS DELIBERATELY *NOT* NEUTRALIZED, and must not be: run_all's OWN pool
# wait sentinel. It rides the worker subshell's INHERITED parent fd 2 -- the
# `> .out 2>&1` redirect is scoped to the member `bash` command only -- so it
# never enters the re-emission path this section drives. Section C pins that
# behaviourally (C1/C2/C5), and it is load-bearing: run_all's pool wait is the
# one finite-WAIT path absent from DF's three-basename allowlist, so the
# sentinel is its ONLY classification route.
#
# Shape mirrors tests/infra/test_run_all_clock_marker_sanitize.sh (the same pin
# for the clock family): temp fixture dir of `pool`-stamped members +
# the pool env knobs, with pool-path/fixture-ran preconditions asserted FIRST,
# because H drives the deferred-replay site specifically.
#
# RECURSION NOTE: run_all.sh is driven against a TEMP fixture dir only, never
# the real tests/infra/ (this file is itself auto-discovered by the outer
# run_all).
#
# SELF-POLLUTION: $H_OUT deliberately HOLDS live tokens before the fix and is
# the assertion target after it. It stays in its temp dir -- never cat/echoed --
# and every assertion below reports a COUNT or a member BASENAME only, per the
# discipline at the top of this file.

# The neutralized prefix run_all must produce. Not a live token, so it is safe
# as a literal; assembled beside $SP so the two stay visibly paired.
QSP='@@REIFY_QUOTED_SLOT_'

TMPH="$(mktemp -d)"; _TMPDIRS+=("$TMPH")

# Fixture member emitting BOTH pollution shapes -- bare column-0 and
# quoted-in-prose -- on BOTH stdout and stderr (run_all merges them into one
# `.out`). Tokens come from $SP via an UNQUOTED heredoc, so no live token is
# ever contiguous in THIS file's source; `\$\$` stays literal and expands at
# fixture runtime.
#
# It also emits all FOUR GROUNDED SHAPES of dark-factory's OTHER slot anchor --
# the per-wrapper `<basename>.sh: failed to acquire ... within Ns` deadline
# lines. That anchor is a SEPARATE half of the same classification (H2): those
# lines carry no `@@` token at all, so no prefix rewrite can reach them, and
# the 5623 mislabel was driven by exactly this half with ZERO sentinels
# present. The four shapes are transcribed from their real emitters:
#   1. bare column-0, with the real HG-2 multi-line-continuation trailing `))`
#      (scripts/lib_test_semaphore.sh)
#   2. leading-whitespace         (scripts/lib_lane_x_flock.sh)
#   3. `ERROR: `-prefixed -- the sole grounded source of that prefix
#      (scripts/cargo-test-occt-gated.sh)
#   4. the `within unlimiteds` wart REIFY_TEST_SEMAPHORE_WAIT=unlimited
#      produces, which DF's `\S+s\b` deliberately covers
# Split across stdout and stderr, as the two real streams are.
#
# Finally it emits both live forms QUOTED INSIDE assert-shaped `  FAIL: ` lines
# -- the shape run_all's _ra_collect_fail_detail actually harvests (its branch-1
# `^[[:space:]]*FAIL:` anchor). That is what gives H3 a second, independent
# application site to assert on; it mirrors test_run_all_clock_marker_sanitize.sh's
# `test_marker_flaky.sh`, which exists for exactly the same reason. They are
# harmless on the PASSING fixture: the collector runs only for a failed member.
_write_slot_fixture() {  # <path> <exit_code>
    cat > "$1" <<SLOTFIXEOF
#!/usr/bin/env bash
echo "${SP}TIMEOUT@@ reason=fixture slots=1 waited=0 disposition=fatal lock=/tmp/x"
echo "  PASS: fixture: stdout quotes ${SP}TIMEOUT@@ reason=fixture in assertion prose"
echo "lib_test_semaphore.sh: failed to acquire test slot within 0s (LOCK=/tmp/l, N=1))"
echo "  lib_lane_x_flock.sh: failed to acquire Lane-X lock within 1s (LOCK=/tmp/m)"
echo "${SP}TIMEOUT@@ reason=fixture slots=1 waited=0 disposition=fatal lock=/tmp/x.\$\$" >&2
echo "  PASS: fixture: stderr quotes ${SP}TIMEOUT@@ reason=fixture in assertion prose" >&2
echo "ERROR: cargo-test-occt-gated.sh: failed to acquire OCCT slot within 1800s (LOCK=/o, N=1)" >&2
echo "lib_test_semaphore.sh: failed to acquire test slot within unlimiteds (LOCK=/x, N=8)" >&2
echo "  FAIL: fixture: stderr contains ${SP}TIMEOUT@@ reason=fixture (assertion prose)"
echo "  FAIL: fixture: stderr contains lib_test_semaphore.sh: failed to acquire test slot within 0s (LOCK=/tmp/l, N=1)"
SLOTFIXEOF
    echo "exit $2" >> "$1"
    chmod +x "$1"
}

_write_slot_fixture "$TMPH/test_slot_pass.sh" 0
# The FAILING twin drives the OTHER two re-emit shapes: the Phase-2.5 serial
# retry's dual-attempt emission, and _ra_collect_fail_detail -> the Summary
# FAILED-DETAIL region, which is the text verify.sh / DF's merge-gate block
# reason quotes verbatim. H3 below is scoped to that region.
_write_slot_fixture "$TMPH/test_slot_flaky.sh" 1

H_OUT="$TMPH/ra_out.txt"
classification_stamp_bucket pool "$TMPH/test_slot_pass.sh"
classification_stamp_bucket pool "$TMPH/test_slot_flaky.sh"
REIFY_RUN_ALL_POOL_LOCK="$TMPH/pool.lock" \
    REIFY_RUN_ALL_POOL_CONCURRENCY=2 \
    REIFY_RUN_ALL_POOL_PSI_DISABLE=1 \
    timeout 300 bash "$RUN_ALL" "$TMPH" > "$H_OUT" 2>&1 || true

# H0 FIRST: without both of these, H1 could pass on the legacy serial
# fallback's live stream and never touch the deferred-replay site H pins.
assert "H0a: the pool path was actually taken (INFO: run_all.sh pool: N= present)" \
    _has_text "$H_OUT" "INFO: run_all.sh pool: N="
assert "H0b: the fixture member actually ran (the normal re-emit site)" \
    _has_text "$H_OUT" "--- Running: test_slot_pass.sh ---"

# $H_DF_SENTINEL_ANCHOR is dark-factory's live sentinel anchor, transcribed
# once in the preamble (`^[[:blank:]]*` + the token) beside $H_DF_ANCHOR and
# reused here rather than retyped. `|| true` because grep -c exits 1 on a zero
# count, which `set -e` would otherwise turn into a suite abort.
#
# H1c/H1d FIRST: positive controls on that anchor. H1b, H3c and H4b1 assert an
# ABSENCE, and an absence-assert with a typo'd regex is green forever. These pin
# that the anchor does detect the real shape, at column 0 (H1c) and indented
# (H1d -- the anchor's whitespace tolerance is what makes indentation a
# non-defence). H2c plays the same role for $H_DF_ANCHOR.
H1_CTRL0="$TMPH/h1-positive-control-col0.out"
H1_CTRL1="$TMPH/h1-positive-control-indented.out"
printf '%sTIMEOUT@@ reason=lane_x_slot_starvation slots=1 waited=1 disposition=fatal lock=/tmp/x.lock\n' \
    "$SP" > "$H1_CTRL0"
printf '    %sTIMEOUT@@ reason=lane_x_slot_starvation slots=1 waited=1 disposition=fatal lock=/tmp/x.lock\n' \
    "$SP" > "$H1_CTRL1"
H1_CTRL0_N="$(grep -acE -- "$H_DF_SENTINEL_ANCHOR" "$H1_CTRL0" || true)"
H1_CTRL1_N="$(grep -acE -- "$H_DF_SENTINEL_ANCHOR" "$H1_CTRL1" || true)"

assert "H1c: positive control -- the sentinel anchor DOES detect a column-0 sentinel (got $H1_CTRL0_N)" \
    test "$H1_CTRL0_N" -eq 1
assert "H1d: positive control -- it detects an INDENTED one too (indentation is not a defence; got $H1_CTRL1_N)" \
    test "$H1_CTRL1_N" -eq 1

H1_LIVE_N="$(grep -acE -- "$H_DF_SENTINEL_ANCHOR" "$H_OUT" || true)"

assert "H1a: the member's sentinels were rewritten to the neutralized QUOTED form" \
    _has_text "$H_OUT" "${QSP}TIMEOUT@@"
assert "H1b: ZERO re-emitted lines still match DF's live sentinel anchor (got $H1_LIVE_N)" \
    test "$H1_LIVE_N" -eq 0

echo ""
echo "--- H2: the BASENAME deadline half, DF's other slot anchor ---"

# $H_DF_ANCHOR is dark-factory's live basename-deadline anchor, transcribed
# ONCE near the top of this file (beside $SP) because A6d needs it too --
# duplicating a cross-repo regex is precisely the drift this suite exists to
# catch.

H2_LIVE_N="$(grep -acE -- "$H_DF_ANCHOR" "$H_OUT" || true)"

assert "H2a: ZERO re-emitted lines still match DF's live basename-deadline anchor (got $H2_LIVE_N)" \
    test "$H2_LIVE_N" -eq 0

# H2b: the rewrite must NEUTRALIZE, not destroy. A human reading the verify log
# still needs the emitting script, the verb, and the operator-controlled lock
# path -- so each of the three basenames keeps all three. Literal checks only,
# so a rewrite that silently dropped a field turns this RED.
assert "H2b1: the lib_test_semaphore deadline line stays human-readable (basename kept)" \
    _has_text "$H_OUT" "lib_test_semaphore.sh"
assert "H2b2: ... its LOCK= field survives the rewrite" \
    _has_text "$H_OUT" "LOCK=/tmp/l"
assert "H2b3: the lib_lane_x_flock deadline line stays human-readable (basename kept)" \
    _has_text "$H_OUT" "lib_lane_x_flock.sh"
assert "H2b4: ... its LOCK= field survives the rewrite" \
    _has_text "$H_OUT" "LOCK=/tmp/m"
assert "H2b5: the cargo-test-occt-gated deadline line stays human-readable (basename kept)" \
    _has_text "$H_OUT" "cargo-test-occt-gated.sh"
assert "H2b6: ... its LOCK= field survives the rewrite" \
    _has_text "$H_OUT" "LOCK=/o"
assert "H2b7: the shared verb survives on all three" \
    _has_text "$H_OUT" "failed to acquire"

# H2c: THE INDENT-IS-NOT-ENOUGH CONTROL, and the reason the chosen transform
# inserts a token rather than shifting the line. DF's anchor tolerates leading
# horizontal whitespace (`^[ \t]*`), so the obvious cheap "just indent it"
# simplification neutralizes NOTHING -- this assertion is what makes that a
# machine-checked fact instead of a comment, and turns RED the day someone
# swaps the rewrite for an indent. Also doubles as H2a's positive control: an
# absence-assert with a typo'd anchor is green forever.
H2C_IN="$TMPH/h2c-indented.out"
printf '  lib_test_semaphore.sh: failed to acquire test slot within 0s (LOCK=/tmp/l, N=1)\n' > "$H2C_IN"
H2C_N="$(grep -acE -- "$H_DF_ANCHOR" "$H2C_IN" || true)"

assert "H2c: a merely INDENTED deadline line still matches DF's anchor, so indentation is not a defence (got $H2C_N)" \
    test "$H2C_N" -eq 1

echo ""
echo "--- H3: the SECOND application site, _ra_collect_fail_detail's Summary region ---"

# Sanitizing only the per-member re-emission is not enough. run_all harvests a
# failed pool member's `  FAIL: ` lines and REPRINTS them in the Summary's
# FAILED-DETAIL region -- and THAT region is the one verify.sh and dark-factory's
# merge-gate block reason quote verbatim, so a live anchor there is if anything
# more consequential than one in the bulk output. The clock rule is applied at
# BOTH sites for exactly this reason; H3 pins that the two slot rules are too.
#
# SCOPED EXTRACTION is mandatory, not tidiness: the same FAIL lines also appear
# in the per-member re-emission, where H1/H2 already prove they are sanitized.
# A whole-file count could therefore go green on the strength of the FIRST site
# alone and never see the second. Slicing to the FAILED-DETAIL region is what
# makes this assertion about the collector.
H3_REGION="$TMPH/h3-failed-detail.out"
sed -n '/^--- FAILED-DETAIL: /,/^--- END FAILED-DETAIL: /p' "$H_OUT" > "$H3_REGION"

# H3a/H3b FIRST: both are non-vacuity preconditions. Without the retry branch
# there is no dual-attempt emission, and without a FAILED-DETAIL block the
# extracted region is EMPTY -- in which case H3c/H3d would count zero and pass
# while proving nothing at all.
assert "H3a: the failing fixture took the retry/dual-attempt emit branch" \
    _has_text "$H_OUT" "--- attempt 2 (serial retry) ---"
assert "H3b: the Summary FAILED-DETAIL block was emitted for that member" \
    _has_text "$H_OUT" "--- FAILED-DETAIL: test_slot_flaky.sh ---"

H3_SENTINEL_N="$(grep -acE -- "$H_DF_SENTINEL_ANCHOR" "$H3_REGION" || true)"
H3_BASENAME_N="$(grep -acE -- "$H_DF_ANCHOR" "$H3_REGION" || true)"

# H3c/H3d are the ANCHORED arm, and they are honest about what they are: on
# TODAY's collector grammar both are structurally-guaranteed zeros, because
# _ra_collect_fail_detail harvests only lines that themselves begin (modulo
# leading blanks) with `FAIL:` or `<TOKEN> FAIL`, which no `^[ \t]*`-anchored
# slot line can. MEASURED, not assumed: with the collector unsanitized, this
# region carries both live forms MID-LINE and neither anchor matches. They are
# kept as a standing guard on that structural claim -- if the collector's own
# anchors are ever loosened (a `-A`/context flag, a whole-block harvest, a
# third branch), these are what turn RED. The arm that is actually load-bearing
# TODAY is H3e/H3f below.
assert "H3c: ZERO lines in the FAILED-DETAIL region match DF's live sentinel anchor (got $H3_SENTINEL_N)" \
    test "$H3_SENTINEL_N" -eq 0
assert "H3d: ZERO lines in the FAILED-DETAIL region match DF's live basename-deadline anchor (got $H3_BASENAME_N)" \
    test "$H3_BASENAME_N" -eq 0

# H3e/H3f: SUBSTRING absence, which is the strictly stronger property and the
# one that is RED until the collector applies the two new rules. This is not a
# gratuitous tightening -- it is the assertion shape the sibling pin for the
# clock family uses for its CORE cases
# (tests/infra/test_run_all_clock_marker_sanitize.sh, `_out_lacks`), for the
# reason run_all_output_lib.sh's _RA_CLOCK_SANITIZE block states: the rewrite exists to
# break BOTH substring and line-anchored matching, because DF's matcher was
# HISTORICALLY substring-based and was only line-anchored later (Layer 2). A
# quoted-in-prose live token in the one region DF's merge-gate block reason
# quotes verbatim is exactly the residue that regression would re-expose.
# H3g is their non-vacuity: without it an empty or unrelated region would
# satisfy both absences while proving nothing.
assert "H3e: no live SLOT sentinel token survives ANYWHERE in the FAILED-DETAIL region, mid-line included" \
    _lacks_text "$H3_REGION" "${SP}TIMEOUT@@"
assert "H3f: no live basename-deadline literal survives there either" \
    _lacks_text "$H3_REGION" "lib_test_semaphore.sh: failed to acquire "
assert "H3g: ... and the region really did carry those FAIL lines, in neutralized form (non-vacuity)" \
    _has_text "$H3_REGION" "${QSP}TIMEOUT@@"

echo ""
echo "--- H4: the fd-2 breadcrumb that keeps a neutralized line debuggable ---"

# The sentinel rewrite announces itself -- `@@REIFY_QUOTED_SLOT_TIMEOUT@@` is
# visibly not the live token. The BASENAME rewrite deliberately does not: a
# `[quoted]` line reads identically whether the member was QUOTING the message
# or had actually hit a real rc=75 deadline and continued. run_all's own fd-2
# sentinel covers the runner's own starvation and DF's failing-leg scoping
# covers the abort-loudly case; the case in between had no breadcrumb at all,
# so $_ra_note_slot_rewrite leaves one. H4 pins BOTH halves of what that line
# has to be: present and member-named (or it is useless to the human it exists
# for), and inert to DF's classifier (or the debuggability aid becomes a
# fourth pollution source of its own).
H4_LINES="$TMPH/h4-breadcrumbs.out"
grep -aF -- 'INFO: run_all.sh neutralized ' "$H_OUT" > "$H4_LINES" || true
H4_N="$(grep -c . "$H4_LINES" || true)"
H4_SENTINEL_N="$(grep -acE -- "$H_DF_SENTINEL_ANCHOR" "$H4_LINES" || true)"
H4_BASENAME_N="$(grep -acE -- "$H_DF_ANCHOR" "$H4_LINES" || true)"

assert "H4a: run_all announced the basename rewrite on its own fd 2, naming the member (got $H4_N breadcrumb line(s))" \
    _has_text "$H4_LINES" "from test_slot_pass.sh"
assert "H4b1: the breadcrumb matches NEITHER of DF's slot anchors -- not the sentinel one (got $H4_SENTINEL_N)" \
    test "$H4_SENTINEL_N" -eq 0
assert "H4b2: ... nor the basename-deadline one (got $H4_BASENAME_N)" \
    test "$H4_BASENAME_N" -eq 0
assert "H4c: it carries no live SLOT token of its own -- it is a diagnostic, not a re-emission" \
    _lacks_text "$H4_LINES" "${SP}TIMEOUT@@"

test_summary
