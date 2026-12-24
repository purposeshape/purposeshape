#!/usr/bin/env bash
# tests/infra/run_all_output_lib.sh — everything run_all.sh prints inside one
# member's block, the Summary's FAILED-DETAIL block, and the result tallies
# the verdicts record (task 8689, run-all-runner δ; PRD
# docs/prds/v0_6/run-all-runner-infra-harness.md §8 δ).
#
# Provides:
#   the sanitizer chain      _RA_CLOCK_SANITIZE, _RA_SLOT_SANITIZE,
#                            _RA_SLOT_BASENAME_SANITIZE and _RA_SANITIZE_SED,
#                            with its three application sites:
#                            _ra_emit_sanitized (the deferred replay),
#                            _ra_sanitize_stream (the live stream) and
#                            _ra_collect_fail_detail (FAILED-DETAIL), plus the
#                            _ra_note_slot_rewrite breadcrumb;
#   the out file's sidecars  _ra_write_fail_detail / _ra_fail_detail_file,
#                            _ra_write_times / _ra_times_file / _ra_read_times,
#                            and _ra_duration_ms, the one duration derivation;
#                            each sidecar's path and line format live here
#                            only, for the writer (run_all.sh's _ra_run_member)
#                            and the reader (_ra_record_result) alike;
#   the member-block framing _ra_emit_member_header, _ra_replay_member,
#                            _ra_record_result (the one RESULT: PASS/FAIL
#                            verdict and member_finish record),
#                            _ra_record_subset_skip, and the Summary's
#                            _ra_emit_fail_detail.
#
# State it owns: failures, failed_names, flaky_names, member_subset_skipped
# and _ra_fail_detail, declared here at source time and written only by
# _ra_record_result and _ra_record_subset_skip. run_all.sh reads them (the
# Summary tail, the TERM and worktree-gone handlers, run_finish) and never
# writes them.
#
# Knob: REIFY_RUN_ALL_FAIL_DETAIL_MAX (default 10, at least 1; fail-open),
# resolved once at source time into _RA_FAIL_DETAIL_MAX.
#
# Depends on scripts/lib_event_log.sh (the member_finish records), which it
# sources itself; that lib's source guard makes a second source a no-op.
#
# Source at top level. It imposes no shell option, sets no trap, exports
# nothing and never exits: a missing dependency returns 1 from the source.
# Its test is tests/infra/test_run_all_output_lib.py, which sources it alone.

if [ "${_REIFY_RUN_ALL_OUTPUT_LIB_SOURCED:-}" = "1" ]; then
    return 0
fi

_RA_OUTPUT_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
_RA_OUTPUT_LIB_EVENT_LOG="$_RA_OUTPUT_LIB_DIR/../../scripts/lib_event_log.sh"
if [ ! -f "$_RA_OUTPUT_LIB_EVENT_LOG" ]; then
    echo "run_all_output_lib.sh: ERROR — scripts/lib_event_log.sh not found at $_RA_OUTPUT_LIB_EVENT_LOG" >&2
    return 1
fi
# shellcheck source=scripts/lib_event_log.sh
source "$_RA_OUTPUT_LIB_EVENT_LOG" || return 1
_REIFY_RUN_ALL_OUTPUT_LIB_SOURCED=1

# ---------------------------------------------------------------------------
# Clock-marker sanitizer for re-emitted infra-test output (task 4998, esc-4791-52).
#
# dark-factory's clock-stop verify-timeout parser (verify.py _match_clock_marker,
# dark_factory:1916) scans the STREAMED verify output for the
# @@REIFY_CLOCK_{STOP,HEARTBEAT,START}@@ markers to pause/resume its wall-clock
# budget and to run its 180s heartbeat-idle backstop. run_all.sh is a TEST RUNNER:
# it performs NO real admission wait, so it must never surface a LIVE clock marker.
# But the infra tests it drives (test_cpu_admit.sh, test_psi_gate.sh,
# test_clock_stop.sh, test_verify_semaphore_e2e.sh, ...) legitimately QUOTE these
# tokens in PASS/FAIL assertion text ("... stderr contains @@REIFY_CLOCK_STOP@@ ...")
# and emit a few as fixtures. Because run_all captures each test's output and
# re-emits it verbatim, those tokens reached DF's stream, where its (historically
# substring-based) matcher misread them as REAL STOP/START transitions — leaving
# DF's state machine wrongly STOPPED going into the heavy `cargo nextest run
# --workspace` compile. A >180s silent native-kernel (OCCT/gmsh/manifold/openvdb)
# link gap then tripped the heartbeat-idle backstop and false-killed a healthy,
# code-complete compile (esc-4791-52 / 4655 / 4994, all AFFECTED=ALL; run_all
# ~181s + 180s idle == the reported 361s kill).
#
# This is the SYSTEMIC fix for a class the per-source stderr-isolation patches
# (tasks 4802/4887/4931) could not close — those caught bare nested-subprocess
# leaks but never the assertion-text quotes (the test's own legitimate stdout).
# Rewriting the shared `@@REIFY_CLOCK_` prefix to `@@REIFY_QUOTED_CLOCK_` keeps the
# text human-readable while breaking BOTH substring and line-anchored matching.
# (Layer 2, dark_factory:1916, additionally anchors _match_clock_marker to
# line-start so quoted-in-prose tokens never match from any project — belt-and-
# braces; either layer alone closes the hole.)
#
# Scope: every member's captured or streamed output, on every branch (pool
# replay, member subset, --scope host-infra, legacy), plus the Summary
# FAILED-DETAIL region -- all through the one $_RA_SANITIZE_SED chain below.
_RA_CLOCK_SANITIZE='s/@@REIFY_CLOCK_/@@REIFY_QUOTED_CLOCK_/g'

# Rule 2 (task #6389) -- the SLOT-TIMEOUT sentinel family, a SEPARATE variable
# rather than a widening of the clock rule above.
#
# Different consumer, different failure: this one is read by dark-factory's
# verify FAILURE CLASSIFIER (orchestrator/src/orchestrator/verify_classify.py,
# `_SLOT_TIMEOUT_SENTINEL_RE`, consumed by classify_failure), not by the
# clock-stop timeout parser. A live `@@REIFY_SLOT_TIMEOUT@@` anywhere in the
# aggregated verify-leg output makes DF classify the ENTIRE leg as
# SEMAPHORE_TIMEOUT -- an infra hold, not a branch fault -- so the merge gate
# blocks on a phantom starvation instead of reporting the real test failure.
# run_all is a TEST RUNNER: a sentinel that arrived inside a MEMBER's captured
# output is that member quoting or fixture-emitting the token, never a real
# starved acquire by run_all itself, so neutralizing it here loses no signal.
#
# Same two pollution shapes as the clock family, and the same reason the
# per-source stderr-diversion patches (tasks 6255/6278/6291/6353) cannot close
# the class on their own: they keep an AUDITED member's own capture clean, but
# a new or unaudited member that quotes the token in assertion prose walks
# straight past them. Prefix rewrite keeps the text human-readable while
# breaking DF's `^[ \t]*` line-anchored matcher.
#
# SEAM CARVE-OUT -- deliberately NOT covered, and it must stay that way:
# run_all's OWN pool-wait sentinel. It rides the pool worker subshell's
# INHERITED parent fd 2 (see the note at the _H2_POOL_TIMEOUT_REASON site
# in run_all.sh); _ra_run_member's capture redirect is scoped to the member spawn
# only, so that sentinel never enters this re-emission path at all.
# It must keep reaching DF verbatim: run_all's pool wait is the one
# finite-WAIT path absent from DF's three-basename allowlist, which makes the
# sentinel its ONLY classification route. Pinned behaviourally by
# tests/infra/test_slot_timeout_marker.sh Section C (C1/C2/C5).
#
# Scope: identical to the clock rule -- every member's output on every
# branch. That includes the `REIFY_RUN_ALL_MEMBER_SUBSET` run, which IS
# dark-factory's OWN retry and so runs ON the DF-parsed stream: the path that
# most NEEDS this rule.
_RA_SLOT_SANITIZE='s/@@REIFY_SLOT_/@@REIFY_QUOTED_SLOT_/g'

# Rule 3 (task #6389) -- dark-factory's OTHER slot anchor: the per-wrapper
# `<basename>.sh: failed to acquire <what> within <N>s` deadline lines
# (verify_classify.py `_SLOT_ACQUIRE_DEADLINE_RE`, three-basename allowlist:
# lib_test_semaphore | cargo-test-occt-gated | lib_lane_x_flock).
#
# WHY A THIRD RULE AND NOT A WIDER RULE 2: these lines carry no `@@` token at
# all, so a prefix rewrite is STRUCTURALLY INAPPLICABLE to them. They are a
# second, independent route to the same SEMAPHORE_TIMEOUT verdict, and closing
# only the sentinel half would leave the classification fully reachable.
#
# The three-name allowlist is DF's, transcribed here, so two sets must agree.
# That it still equals reify's ACTUAL set of deadline-line emitters is
# MACHINE-CHECKED (test_slot_timeout_marker.sh A6f/A6g derive both sides -- the
# allowlist back out of this very expression, the emitters out of scripts/*.sh
# -- so a fourth reify wrapper landing without a widened alternation turns RED
# rather than silently escaping the rule). The DF half -- that DF's own
# allowlist has not grown past these three -- is cross-repo and stays a
# documented manual re-verification against verify_classify.py.
#
# MEASURED GROUNDING (esc-5623): the archived verify log that DF mislabelled as
# a semaphore starvation contained ZERO anchored sentinels and exactly THREE of
# these basename lines -- quoted by infra tests, not emitted by a real starved
# acquire. Removing precisely those three lines flipped `classify_failure` from
# `semaphore_timeout` to `test_failure`. The basename half was the whole cause.
#
# WHY `[quoted]` AND NOT AN INDENT: DF's matcher tolerates LEADING HORIZONTAL
# WHITESPACE ONLY (`^[ \t]*`), so shifting the line right neutralizes nothing.
# VERIFIED against the live regex, not assumed -- an indent still matches all
# four grounded shapes (bare, indented, `ERROR: `-prefixed, and the
# `within unlimiteds` wart) -- and pinned by test_slot_timeout_marker.sh H2c so
# a future "just indent it" simplification turns RED. Inserting `[quoted]`
# breaks the required `\.sh: failed to acquire` literal while keeping the
# basename, the message, `LOCK=` and `N=` intact, so the diagnostic stays
# readable and greppable for a human. Unanchored/global for the same reason the
# clock rule is: the real HG-2 shape is a multi-line capture whose continuation
# can land at any column.
#
# ACCEPTED TRADE-OFF: a GENUINE starved acquire inside a MEMBER now loses
# both anchors from the re-emitted stream. That is the deliberate cost of a
# systemic layer, and two things carry the load instead -- run_all's own fd-2
# pool sentinel (in run_all.sh, never sanitized) stays the classifiable signal for the
# runner's own starvation, and DF's failing-leg scoping means a member that
# actually aborts on rc=75 still fails loudly with its own FAIL detail.
#
# Scope: the same as rules 1 and 2 -- every member's output on every branch.
# run_all's OWN H9 Lane-X acquire failure line uses basename `run_all.sh`,
# which is outside DF's three-name allowlist, and is deliberately untouched.
_RA_SLOT_BASENAME_SANITIZE='s/\(lib_test_semaphore\|cargo-test-occt-gated\|lib_lane_x_flock\)\.sh: failed to acquire /\1.sh[quoted]: failed to acquire /g'

# THE APPLIED CHAIN, hoisted to exactly one definition (task #6389).
#
# Three application sites below sanitize, and they MUST sanitize identically:
# _ra_emit_sanitized feeds the deferred per-member replay, _ra_sanitize_stream
# the live member stream, and _ra_collect_fail_detail the Summary FAILED
# region that verify.sh / dark-factory's merge-gate block reason quote
# verbatim. Written out as independent `sed -e ... -e ... -e ...` chains they
# would agree only by inspection -- a fourth rule wired into one site and
# forgotten at another would leave that one quietly unsanitized, and nothing
# would notice. One shared array makes that drift STRUCTURALLY impossible
# rather than merely tested-for. tests/infra/test_slot_timeout_marker.sh A6
# resolves the replay's and the collector's chains through THIS definition
# (A6a) and asserts their derived, ordered rule lists are identical (A6e); the
# live stream is held to every rule on real run_all output by
# test_run_all.sh T33f/T33g.
#
# Still separate `-e` expressions rather than one combined script: each rule
# stays independently readable, independently commented, and independently
# extractable BY NAME, which is what lets A6 report exactly which rules run.
_RA_SANITIZE_SED=(-e "$_RA_CLOCK_SANITIZE" -e "$_RA_SLOT_SANITIZE" -e "$_RA_SLOT_BASENAME_SANITIZE")

# _ra_note_slot_rewrite <captured-output-file> [member-name]
#   Debuggability breadcrumb for $_RA_SLOT_BASENAME_SANITIZE (task #6389).
#
#   The sentinel rewrite announces itself -- `@@REIFY_QUOTED_SLOT_TIMEOUT@@`
#   is visibly not the live token. The BASENAME rewrite deliberately does not:
#   `lib_test_semaphore.sh[quoted]: failed to acquire ...` reads the same
#   whether it came from a member quoting the line in assertion prose or from
#   a member that hit a REAL rc=75 deadline and continued. run_all's own fd-2
#   pool sentinel covers the runner's own starvation and DF's failing-leg
#   scoping covers the abort-loudly case, but neither leaves a breadcrumb for
#   that middle case -- so leave one here: one line, on run_all's OWN fd 2,
#   naming the member and the count, so a human grepping a slow merge-verify
#   log can tell a neutralized line from an untouched one.
#
#   Deliberately NOT anchored and deliberately not on stdout: it carries no
#   `@@` token and no `<basename>.sh: failed to acquire ` literal, so it
#   matches neither of DF's two slot patterns (pinned by H4b), and routing it
#   to stderr keeps it out of the stdout block structure that run_all's own
#   header/RESULT contracts are parsed from. Fail-open like every other
#   diagnostic on this path (INV-4): an unreadable file or a failed write is a
#   silent no-op and never changes an exit code.
_ra_note_slot_rewrite() {
    local _n
    _n="$(grep -acE -- '(lib_test_semaphore|cargo-test-occt-gated|lib_lane_x_flock)\.sh: failed to acquire ' "$1" 2>/dev/null || true)"
    [ "${_n:-0}" -gt 0 ] 2>/dev/null || return 0
    echo "INFO: run_all.sh neutralized ${_n} captured slot-deadline line(s) from ${2:-$(basename "$1")} (see _RA_SLOT_BASENAME_SANITIZE)" >&2 || return 0
}

# _ra_emit_sanitized <captured-output-file> [member-name]
#   cat a captured per-test output file to stdout with the marker families
#   above neutralized, via the single shared $_RA_SANITIZE_SED chain. A
#   missing file is a silent no-op, preserving the prior
#   `cat "$f" 2>/dev/null || true` re-emit semantics exactly. The optional
#   member name is diagnostics-only -- it labels the fd-2 breadcrumb above
#   and never affects what is emitted to stdout.
_ra_emit_sanitized() {
    [ -f "$1" ] || return 0
    _ra_note_slot_rewrite "$1" "${2:-}"
    sed "${_RA_SANITIZE_SED[@]}" "$1" 2>/dev/null || true
}

# _ra_sanitize_stream -- stdin to stdout through the one $_RA_SANITIZE_SED
# chain, line-buffered so a live member's output is never held back.
_ra_sanitize_stream() {
    sed -u "${_RA_SANITIZE_SED[@]}"
}

# ---------------------------------------------------------------------------
# _ra_collect_fail_detail <captured-file>  (task #5329, esc-5056-11 /
# esc-5053-13)
#
# Prints a failed member's structured/assertion FAIL lines, extracted from its
# captured output file, for the Summary block's FAILED region to re-emit
# (_ra_write_fail_detail, which run_all.sh's _ra_run_member calls, stores them
# in the out file's fail-detail sidecar), letting
# verify.sh/dark-factory's merge-gate block reason name the offending
# file/reason verbatim instead of falling back to commit-overlap heuristics.
#
# Matches two line-anchored shapes:
#   branch 1: test_helpers.sh assert() failure lines, `  FAIL: <desc>`
#   branch 2: machine-parseable structured verdicts, `<TOKEN> FAIL <fields>`,
#             e.g. `HARNESS_KLOC_CAP FAIL crate=... reason=...`
# Branch 2 is anchored at the absolute start of the line (no leading
# whitespace permitted), so it never matches this script's own indented
# "  RESULT: FAIL (name)" lines.
#
# Sanitized with the SAME rule chain as _ra_emit_sanitized, and for a sharper
# reason: this region is what verify.sh and dark-factory's merge-gate block
# reason quote VERBATIM, so a marker token surviving here is quoted straight
# into a block reason. It applies the SAME $_RA_SANITIZE_SED array as
# _ra_emit_sanitized and _ra_sanitize_stream -- one definition, shared by every
# application site -- so they cannot drift by construction rather than by
# inspection; that this collector and _ra_emit_sanitized share it is pinned by
# test_slot_timeout_marker.sh A6e, and the resulting
# behaviour by H3 (slot family) and test_run_all_subset.sh's T30e (clock family). The
# collector's own grep anchors are a SEPARATE contract from the sanitizer and
# are deliberately untouched.
#
# Fail-open: a missing/unreadable captured file, or zero matches, is a
# silent no-op -- this is pure observability layered on the failure path and
# must never itself become a new failure source or change any exit code
# (INV-4). Prints EVERY match: the _RA_FAIL_DETAIL_MAX bound is applied once,
# by _ra_record_result, which projects the same kept lines into both the text
# block (with its loud truncation-indicator line -- the repo's no-silent-caps
# convention) and the member_finish record (task 8685).
# ---------------------------------------------------------------------------
_ra_collect_fail_detail() {
    local _file="$1"
    [ -f "$_file" ] || return 0
    grep -aE '(^[[:space:]]*FAIL:|^[A-Za-z][A-Za-z0-9_]*[[:space:]]+FAIL([[:space:]]|$))' "$_file" 2>/dev/null \
        | sed "${_RA_SANITIZE_SED[@]}" || true
}

# _ra_emit_fail_detail <name>
#   Emits the collected FAIL-detail block for a failed member into the
#   Summary FAILED region, delimited so it structurally cannot collide with
#   any existing output-contract anchor (^--- Running: , ^=== Summary:,
#   ^=== FAILED:, ^FAILED ). No-op when nothing was collected for $name (no
#   bare/empty block for a signal-less failing test).
_ra_emit_fail_detail() {
    local _name="$1"
    [ -n "${_ra_fail_detail[$_name]:-}" ] || return 0
    echo "--- FAILED-DETAIL: $_name ---"
    printf '%s\n' "${_ra_fail_detail[$_name]}"
    echo "--- END FAILED-DETAIL: $_name ---"
}

# ---------------------------------------------------------------------------
# The out file's sidecars (task #8681). A run's outcome crosses back from a
# pool worker subshell through files beside its out file; each sidecar's path
# and line format has its one home here, used by its writer and its reader.
# ---------------------------------------------------------------------------

# _ra_fail_detail_file <out-file> -- the path of an out file's fail-detail sidecar.
_ra_fail_detail_file() {
    printf '%s\n' "$1.detail"
}

# _ra_write_fail_detail <out-file> <rc> -- the fail-detail sidecar's writer:
# on a non-zero rc, the out file's collected FAIL lines (_ra_collect_fail_detail);
# on rc 0, no sidecar. Fail-open on the collect, like the collector itself.
_ra_write_fail_detail() {
    local _detail
    _detail="$(_ra_fail_detail_file "$1")"
    if [ "$2" -ne 0 ]; then
        _ra_collect_fail_detail "$1" > "$_detail" || true
    else
        rm -f "$_detail"
    fi
}

# _ra_times_file <out-file> -- the path of an out file's times sidecar: the
# run's queued, started and ended event-clock instants (epoch ns, `-` when
# unknown). Never ends in .rc, so no `*.rc` glob sees it.
_ra_times_file() {
    printf '%s\n' "$1.times"
}

# _ra_write_times <out-file> <queued-ns> <started-ns> <ended-ns> -- the times
# sidecar's writer: one line of the three instants, `-` for an empty one.
_ra_write_times() {
    printf '%s %s %s\n' "${2:--}" "${3:--}" "${4:--}" > "$(_ra_times_file "$1")" || true
}

# _ra_read_times <out-file> <queued-var> <started-var> <ended-var> -- loads the
# times sidecar's three instants; a `-`, a missing token or a missing sidecar
# loads empty (the record encodes that as null).
_ra_read_times() {
    local _rrt_q="" _rrt_s="" _rrt_e=""
    { read -r _rrt_q _rrt_s _rrt_e < "$(_ra_times_file "$1")"; } 2>/dev/null || true
    [ "$_rrt_q" != - ] || _rrt_q=""
    [ "$_rrt_s" != - ] || _rrt_s=""
    [ "$_rrt_e" != - ] || _rrt_e=""
    printf -v "$2" '%s' "$_rrt_q"
    printf -v "$3" '%s' "$_rrt_s"
    printf -v "$4" '%s' "$_rrt_e"
}

# _ra_duration_ms <out-var> <started-ns> <ended-ns> -- the one duration
# derivation: whole ms between two instants, else empty.
_ra_duration_ms() {
    local _rdm_ms=""
    if [[ "$2" =~ ^[0-9]+$ ]] && [[ "$3" =~ ^[0-9]+$ ]]; then
        _rdm_ms=$(( ($3 - $2) / 1000000 ))
    fi
    printf -v "$1" '%s' "$_rdm_ms"
}

# Bound on how many extracted FAIL-detail lines _ra_collect_fail_detail keeps
# per failed member (task #5329). Pure observability / strictly additive
# (INV-4): a malformed value fails OPEN to 10 rather than exiting, mirroring
# the REIFY_RUN_ALL_FLAKY_CHRONIC_N/M idiom. Resolved once, at source time;
# read only by _ra_record_result.
_RA_FAIL_DETAIL_MAX="${REIFY_RUN_ALL_FAIL_DETAIL_MAX:-10}"
case "$_RA_FAIL_DETAIL_MAX" in
    ''|*[!0-9]*) _RA_FAIL_DETAIL_MAX=10 ;;
esac
[ "$_RA_FAIL_DETAIL_MAX" -ge 1 ] || _RA_FAIL_DETAIL_MAX=10

# The result state (see the header): one tally per verdict kind, written only
# by _ra_record_result and _ra_record_subset_skip below. declare -g keeps it
# global even if this lib is ever sourced from inside a function.
declare -g failures=0
declare -ga failed_names=() flaky_names=() member_subset_skipped=()
declare -gA _ra_fail_detail=()   # failed member name -> bounded FAIL-detail lines (task #5329)

# ---------------------------------------------------------------------------
# Member-block framing and the result recorder (task #8681). Every branch of
# run_all.sh frames each member as header -> body -> verdict:
# _ra_emit_member_header, then a live body (_ra_sanitize_stream) or a captured
# one _ra_replay_member re-emits, then _ra_record_result's one verdict.
# ---------------------------------------------------------------------------

# _ra_emit_member_header <name>
_ra_emit_member_header() {
    echo ""
    echo "--- Running: $1 ---"
}

# _ra_replay_member <name> <out-file> [--retried <attempt-1-out-file> <attempt-1-label>]
#   Re-emits a captured run, sanitized. A retried member archives BOTH
#   attempts under its one header, between `--- attempt N` delimiters that do
#   not match `^--- Running: `, so the one-header-per-member contract holds.
#   The attempt-1 label says where that attempt ran: 'concurrent pool', or
#   'serial' for an intra-run-serial member's Phase-2 run.
_ra_replay_member() {
    local _name="${1:-}" _out_file="${2:-}"
    if [ "$#" -eq 5 ] && [ "$3" = "--retried" ]; then
        case "$5" in
            'concurrent pool'|serial) ;;
            *)
                echo "ERROR: run_all.sh: _ra_replay_member: attempt-1 label must be 'concurrent pool' or 'serial' (got '$5')" >&2
                return 64
                ;;
        esac
        echo "--- attempt 1 ($5) ---"
        _ra_emit_sanitized "$4" "$_name"
        echo "--- attempt 2 (serial retry) ---"
    elif [ "$#" -ne 2 ]; then
        echo "ERROR: run_all.sh: _ra_replay_member: usage: <name> <out-file> [--retried <attempt-1-out-file> <attempt-1-label>] (got $# args)" >&2
        return 64
    fi
    _ra_emit_sanitized "$_out_file" "$_name"
}

# _ra_record_result <name> <rc> <out-file> [--retried]
#   Prints the member's verdict and records it: a PASS after a serial retry is
#   flaky, a FAIL counts and takes the out file's fail detail (if any) into the
#   Summary FAILED region. Writes the member's ONE member_finish record (the
#   attempt is 2 when --retried).
#   The fail detail keeps the LAST _RA_FAIL_DETAIL_MAX collected lines; the
#   text block prefixes them with the omitted-count indicator line and the
#   record carries the same lines plus that count, so both projections come
#   from one bound and no reader parses the indicator.
_ra_record_result() {
    local _name="${1:-}" _rc="${2:-}" _out_file="${3:-}" _retried="${4:-}"
    if [ "$#" -lt 3 ] || [ "$#" -gt 4 ] || { [ -n "$_retried" ] && [ "$_retried" != "--retried" ]; }; then
        echo "ERROR: run_all.sh: _ra_record_result: usage: <name> <rc> <out-file> [--retried] (got: $*)" >&2
        return 64
    fi
    if ! [[ "$_rc" =~ ^[0-9]+$ ]]; then
        echo "ERROR: run_all.sh: _ra_record_result: rc for $_name must be an integer (got '$_rc')" >&2
        return 64
    fi
    local _attempt=1 _queued _started _ended _duration_ms
    [ -z "$_retried" ] || _attempt=2
    _ra_read_times "$_out_file" _queued _started _ended
    _ra_duration_ms _duration_ms "$_started" "$_ended"
    if [ "$_rc" -eq 0 ]; then
        if [ -n "$_retried" ]; then
            echo "  RESULT: PASS ($_name) [flaky: passed on serial retry]"
            flaky_names+=("$_name")
            event_log_emit_member_finish "$_name" "$_attempt" "$_rc" FLAKY_PASS "$_duration_ms" \
                "$_queued" "$_started" "$_ended" 0
        else
            echo "  RESULT: PASS ($_name)"
            event_log_emit_member_finish "$_name" "$_attempt" "$_rc" PASS "$_duration_ms" \
                "$_queued" "$_started" "$_ended" 0
        fi
        return 0
    fi
    echo "  RESULT: FAIL ($_name)"
    failures=$((failures + 1))
    failed_names+=("$_name")
    local _detail _omitted _text
    local -a _lines=() _kept=()
    _detail="$(_ra_fail_detail_file "$_out_file")"
    if [ -f "$_detail" ]; then
        mapfile -t _lines < "$_detail" || _lines=()
    fi
    _omitted=$(( ${#_lines[@]} - _RA_FAIL_DETAIL_MAX ))
    [ "$_omitted" -gt 0 ] || _omitted=0
    _kept=("${_lines[@]:_omitted}")
    if [ "${#_kept[@]}" -gt 0 ]; then
        printf -v _text '%s\n' "${_kept[@]}"
        _text="${_text%$'\n'}"
        if [ "$_omitted" -gt 0 ]; then
            _text="... ($_omitted earlier FAIL line(s) omitted; see per-test output above) ..."$'\n'"$_text"
        fi
        _ra_fail_detail["$_name"]="$_text"
    fi
    event_log_emit_member_finish "$_name" "$_attempt" "$_rc" FAIL "$_duration_ms" \
        "$_queued" "$_started" "$_ended" "$_omitted" "${_kept[@]+"${_kept[@]}"}"
    return 0
}

# _ra_record_subset_skip <name> -- the member-subset framing for a discovered
# member it was not asked to run: acknowledged, never invoked, never a failure.
# Its member_finish is the SKIP record: attempt 0, no rc, no duration, no times.
_ra_record_subset_skip() {
    echo ""
    echo "--- Skipped (member-subset): $1 ---"
    echo "  RESULT: SKIP ($1)"
    member_subset_skipped+=("$1")
    event_log_emit_member_finish "$1" 0 "" SKIP "" "" "" "" 0
}
