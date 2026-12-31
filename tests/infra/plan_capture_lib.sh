#!/usr/bin/env bash
# tests/infra/plan_capture_lib.sh — fork-free plan capture/match helpers
#
# Sourceable library for the test_verify_scope*.sh members and sibling infra tests.
# Provides robust, concurrency-safe helpers for capturing and asserting
# on verify.sh --print-plan output.
#
# Rationale for fork-free matching: pipe-to-grep forks a subshell and a grep
# that read from a pipe; under heavy concurrent test load that grep can
# transiently fail (broken pipe / EINTR) and return non-zero EVEN WHEN the
# content matches — silently flipping assertions to spurious FAILs.
# (Root cause documented as esc-4574-42 in tests/infra/test_sync_ref_helpers.sh.)
# bash [[ ]] does no fork and no pipe, so predicates become pure functions
# of the captured string, eliminating this failure surface entirely.
#
# Header fields and step order have one parser each: plan_header_field reads a
# header field by line kind and exact name, and plan_step_index locates a step in
# the commands block. plan_header_fields_are asserts several fields of one header
# line, each read through plan_header_field. Read the plan through them rather
# than through ordered substrings or byte offsets, which a reordered or extended
# plan silently breaks.
#
# Usage:
#   [ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found"; exit 1; }
#   source "$SCRIPT_DIR/plan_capture_lib.sh"

# Source guard — prevent double-sourcing.
if [ "${_REIFY_PLAN_CAPTURE_LIB_SH_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_PLAN_CAPTURE_LIB_SH_SOURCED=1

# plan_match <dump> <ere>
#
# Fork-free ERE matcher. Returns 0 if <ere> matches any line in <dump>;
# non-zero otherwise. Matches per-line (REG_NEWLINE semantics): . does NOT
# match newlines, and patterns must match within a single line — exactly
# equivalent to `printf '%s\n' "$dump" | grep -qE "$ere"`.
#
# Iterates <dump> line-by-line via `read` and applies [[ =~ ]] on each line,
# keeping the fork-free property (no pipe, no subshell) while restoring
# grep -qE per-line semantics. Covers all ERE patterns used by the
# test_verify_scope*.sh members: alternation (a|b), .* (same-line only),
# \. (literal dot), \* (literal star), empty pattern (matches any line).
#
# Rationale: fork-free — no pipe, no subshell. Eliminates the EINTR class
# of spurious failures documented as esc-4574-42.
plan_match() {
    local dump="$1" ere="$2" _line
    while IFS= read -r _line; do
        [[ "$_line" =~ $ere ]] && return 0
    done <<< "$dump"
    return 1
}
# Exported because plan_grep_or_dump below — itself exported so a `bash -c` child
# runs the REAL helper — calls this one. A child that inherited the caller but
# not the callee would fail with command-not-found, which a `! ...` negation
# reads as a correct non-zero return, making every such rejection vacuous.
export -f plan_match

# plan_grep_or_dump <ere> <dump> <errfile>
#
# plan_match with a self-attributing failure: the predicate to hand to assert()
# (task 5258, PRD docs/prds/merge-gate-health.md W4d tail).
#
#   <ere>      matched per line, exactly as plan_match does.
#   <dump>     the captured plan string.
#   <errfile>  path of the captured child stderr; the file may be empty.
#
# rc 0: a line matches. Emits NOTHING, so an all-green run stays byte-for-byte
# unchanged.
# rc 1: no line matches. Echoes the pattern, the plan and the child stderr to
# STDOUT between delimiters, so test_helpers.sh's `assert` on-FAIL capture dump
# surfaces them in the archived verify log.
#
# FORK-FREE MATCHING, via plan_match rather than `printf | grep -qE`. A
# pipe-to-grep match is not a pure predicate on the plan string: grep -q exits on
# its FIRST match and closes the pipe, so once the plan outgrows the 64 KiB pipe
# buffer the printf still writing on the other end takes SIGPIPE, and under a
# caller's `set -o pipefail` the pipeline reports 141 for a pattern that is
# PRESENT.
#
# WHY THE PATTERN AND THE PLAN ARE DUMPED, not just the stderr: a healthy
# --print-plan writes EMPTY stderr, so stderr alone archives the literal "(child
# stderr was empty)" and nothing about what was searched or what was there. The
# plan dump is bounded so an oversize capture cannot swamp the archived verify
# log, and it says so when it truncates.
plan_grep_or_dump() {
    local pattern="$1"
    local plan="$2"
    local errfile="$3"
    # The dump bound is read HERE rather than from a source-time global because
    # this function is `export -f`'d: a `bash -c` child inherits the FUNCTION
    # but not a plain shell variable, so a global bound would be UNSET there.
    # Unset, `[ "$_n" -gt ... ]` emits "integer expression expected" once per
    # plan line and the bound goes inert (measured: 208 dump lines + 201 stderr
    # errors in the child against 128 bounded in-shell, same 200-line plan).
    # An exported override is still honoured, and the default lives in one place.
    local _max="${_PLAN_DUMP_MAX_LINES:-120}"
    if plan_match "$plan" "$pattern"; then
        return 0
    fi
    echo "---- plan pattern that did NOT match ----"
    echo "$pattern"
    echo "---- verify.sh --print-plan plan (searched) ----"
    local _n=0 _line
    while IFS= read -r _line; do
        _n=$((_n + 1))
        if [ "$_n" -gt "$_max" ]; then
            echo "(plan dump truncated at $_max lines)"
            break
        fi
        echo "$_line"
    done <<< "$plan"
    echo "---- end verify.sh --print-plan plan ----"
    echo "---- verify.sh --print-plan stderr (child plan capture) ----"
    if [ -s "$errfile" ]; then
        cat "$errfile"
    else
        echo "(child stderr was empty)"
    fi
    echo "---- end verify.sh --print-plan stderr ----"
    return 1
}
export -f plan_grep_or_dump

# plan_capture_complete <dump>
#
# Returns 0 iff <dump> is structurally whole, which takes THREE conditions —
# both of the markers verify.sh's --print-plan printer (the
# `if [ "$PRINT_PLAN" -eq 1 ]` block after `build_plan`) unconditionally emits,
# AND at least one non-empty line after the second one:
#   "# verify.sh plan"   — header
#   "# --- commands"     — commands-block marker
#   <a non-empty line after the commands marker>
#
# WHY THE MARKER PAIR ALONE IS INSUFFICIENT: both markers sit in the plan
# HEADER, and every line a caller actually asserts on lies in the command body
# below them. A marker-pair oracle therefore certifies every truncation that
# happens after the header — i.e. all of the region the assertions depend on —
# so capture_print_plan returns without retrying and the missing line surfaces
# as a spurious assertion FAIL rather than as the incomplete capture it is.
#
# The rule is deliberately "a non-empty line", not "a command line": the printer
# emits either real command lines or the comment
# "# (no commands — nothing to verify for this action/scope)",
# so a docs-only scope has a legitimately command-free but complete plan.
# Demanding a non-comment line would make every such plan retry to exhaustion.
#
# Fork-free: [[ == *glob* ]] plus the `while read` + `<<<` idiom used by
# plan_match/plan_strip_comments — no pipe, no subshell, no EINTR surface.
plan_capture_complete() {
    local dump="$1" _line _after_marker=0
    [[ "$dump" == *"# verify.sh plan"* ]] || return 1
    [[ "$dump" == *"# --- commands"* ]] || return 1
    while IFS= read -r _line; do
        if (( _after_marker )); then
            [ -n "$_line" ] && return 0
        elif [[ "$_line" == "# --- commands"* ]]; then
            _after_marker=1
        fi
    done <<< "$dump"
    return 1
}

# plan_narrow_active <dump>
#
# Extracts the NARROW_ACTIVE value from the narrowing header emitted by
# verify.sh's --print-plan printer:
#   # narrowing — NARROW_ACTIVE=N affected=...
#
# Prints the numeric value (0 or 1) to stdout; prints nothing if the line
# is absent. Fork-free via bash regex engine and BASH_REMATCH (no sed, no
# awk, no pipe, no subshell).
plan_narrow_active() {
    local dump="$1"
    if [[ "$dump" =~ NARROW_ACTIVE=([0-9]+) ]]; then
        printf '%s' "${BASH_REMATCH[1]}"
    fi
}

# plan_header_field <dump> <line-kind> <NAME>
#
# Reads field NAME of one --print-plan header line, found by its label, never by
# position. <line-kind> is a closed set: plan, scope, narrowing, heavy (labels in
# the case below, exactly as verify.sh's --print-plan printer emits them). The
# first line starting with the label is the header, and no line after it is.
#
# A field is one `NAME=VALUE` token: the printer comma-joins the narrowing
# header's crate lists, so no value holds whitespace. NAME matches exactly and
# its first occurrence wins, so a reordered or extended header reads the same:
# this replaces ordered `RUN_RUST=… RUN_GUI=…` substring greps over the whole
# dump (PRD fk-d47473e4d8d8).
#
# rc 0: prints the value, possibly empty (`closure=`), with no trailing newline.
# rc 1: the header line or NAME is absent; prints nothing.
# rc 2: unknown line-kind; prints nothing on stdout, the accepted set on stderr.

# _plan_header_label <line-kind>
#
# Sets _PLAN_HEADER_LABEL to the label that starts <line-kind>'s header line.
# rc 2 for an unknown kind, naming it and the accepted set on stderr. Callers
# declare `local _PLAN_HEADER_LABEL` first, so the label stays theirs.
_plan_header_label() {
    case "$1" in
        plan)      _PLAN_HEADER_LABEL='# verify.sh plan — ' ;;
        scope)     _PLAN_HEADER_LABEL='# scope decision — ' ;;
        narrowing) _PLAN_HEADER_LABEL='# narrowing — ' ;;
        heavy)     _PLAN_HEADER_LABEL='# heavy partition — ' ;;
        *)
            printf "plan_header_field: unknown line-kind '%s' (expected plan, scope, narrowing or heavy)\n" "$1" >&2
            return 2 ;;
    esac
}

plan_header_field() {
    local dump="$1" kind="$2" name="$3" label _PLAN_HEADER_LABEL
    _plan_header_label "$kind" || return 2
    label="$_PLAN_HEADER_LABEL"
    local _line _tok
    local -a _tokens=()
    while IFS= read -r _line; do
        [[ "$_line" == "$label"* ]] || continue
        IFS=$' \t' read -r -a _tokens <<< "${_line#"$label"}"
        for _tok in ${_tokens[@]+"${_tokens[@]}"}; do
            if [[ "$_tok" == "$name="* ]]; then
                printf '%s' "${_tok#"$name="}"
                return 0
            fi
        done
        return 1
    done <<< "$dump"
    return 1
}

# plan_header_fields_are <dump> <line-kind> <NAME> <value> [<NAME> <value> …]
#
# rc 0 iff every NAME, read from <line-kind>'s header line by plan_header_field,
# reads exactly its value. rc 1 otherwise: one stderr line per field that differs
# (`want '<v>', got '<x>'`) or is absent, then the header line it read, or
# `(no <kind> header line)`. rc 2 for an unknown line-kind, and for a usage error
# (no pair, or a NAME without a value). It replaces ordered `RUN_RUST=… RUN_GUI=…`
# substring greps: docs/prds/v0_6/verify-structured-plan-and-role-table.md §10 ξ.
plan_header_fields_are() {
    if [ "$#" -lt 4 ] || [ $(( ($# - 2) % 2 )) -ne 0 ]; then
        printf 'usage: plan_header_fields_are <dump> <line-kind> <NAME> <value> [<NAME> <value> ...]\n' >&2
        return 2
    fi
    local dump="$1" kind="$2" _name _want _got _rc _bad=0 _line _PLAN_HEADER_LABEL
    shift 2
    while [ "$#" -gt 0 ]; do
        _name="$1"
        _want="$2"
        shift 2
        _rc=0
        _got="$(plan_header_field "$dump" "$kind" "$_name")" || _rc=$?
        case "$_rc" in
            0)
                [ "$_got" = "$_want" ] && continue
                printf "plan_header_fields_are: %s %s: want '%s', got '%s'\n" "$kind" "$_name" "$_want" "$_got" >&2 ;;
            1)
                printf "plan_header_fields_are: %s %s: want '%s', absent\n" "$kind" "$_name" "$_want" >&2 ;;
            *)
                return 2 ;;
        esac
        _bad=1
    done
    [ "$_bad" -eq 0 ] && return 0
    _plan_header_label "$kind" || return 2
    while IFS= read -r _line; do
        if [[ "$_line" == "$_PLAN_HEADER_LABEL"* ]]; then
            printf '%s\n' "$_line" >&2
            return 1
        fi
    done <<< "$dump"
    printf '(no %s header line)\n' "$kind" >&2
    return 1
}

# plan_step_index <dump> <ERE> [<from>]
#
# The plan's steps are the non-empty, non-'#' lines after the first
# `# --- commands` line (the marker plan_capture_complete certifies), numbered
# from 0. Lines above the marker (a preamble, the retry marker, the environment
# block) are never steps, and comment lines inside the block do not advance the
# index.
#
# Prints the index of the first step at index >= <from> (default 0) that <ERE>
# matches, per line as in plan_match, and returns 0. Prints -1, rc 0, when there
# is no such step, so `[ -lt ]` comparisons stay well-formed. A <from> that is not
# a non-negative integer, or an <ERE> that does not compile, prints nothing on
# stdout, names it on stderr, rc 2.
#
# "X after every Y" is `plan_step_index "$dump" Y "$i_X"` == -1: no Y at or after X.
# -1 is that idiom's passing answer, so <ERE> is compiled before any step is read:
# a malformed Y must refuse, not read as "no such step".
plan_step_index() {
    local dump="$1" ere="$2" from="${3-0}" _from_re='^[0-9]+$' _line _step=0 _in_commands=0 _ere_rc=0
    if ! [[ "$from" =~ $_from_re ]]; then
        printf "plan_step_index: <from> must be a non-negative integer, got '%s'\n" "$from" >&2
        return 2
    fi
    [[ '' =~ $ere ]] || _ere_rc=$?
    if (( _ere_rc == 2 )); then
        printf "plan_step_index: <ERE> does not compile, got '%s'\n" "$ere" >&2
        return 2
    fi
    while IFS= read -r _line; do
        if (( ! _in_commands )); then
            [[ "$_line" == "# --- commands"* ]] && _in_commands=1
            continue
        fi
        case "$_line" in '#'* | '') continue ;; esac
        if (( _step >= 10#$from )) && [[ "$_line" =~ $ere ]]; then
            printf '%s' "$_step"
            return 0
        fi
        (( ++_step ))
    done <<< "$dump"
    printf '%s' -1
}

# plan_is_narrowing_axis_line <line>
#
# Returns 0 iff <line> sits on the NARROWING AXIS — the set of plan lines whose
# crate selector is substituted from verify.sh's $AFFECTED_ALL_FLAGS, i.e. the
# only lines that branch-diff narrowing (or REIFY_AFFECTED_CRATES_OVERRIDE) can
# move. Returns non-zero for every other line.
#
# THE NARROWING AXIS IS EXACTLY THREE verify.sh CONSTRUCTION SITES (#6391):
#   add_test_passes's debug arm — the DEBUG nextest pass
#     (`emit_nextest_pass "$AFFECTED_ALL_FLAGS" …`, rel="")
#   build_plan's typecheck add — `cargo check $AFFECTED_ALL_FLAGS --tests`
#   build_plan's lint add — `cargo clippy $AFFECTED_ALL_FLAGS --all-targets`
# Each emits `--workspace` when NARROW_ACTIVE=0 and ` -p <crate>...` when it is 1,
# so BOTH shapes are on-axis; "no ` -p ` on the axis" is what proves no narrowing.
#
# EVERY OTHER ` -p `-bearing plan line is a fixed-crate or independently-scoped
# axis that this function must classify as OFF-axis:
#   - the release-sensitivity nextest pass (add_test_passes's release arm,
#     `emit_nextest_pass "$_RELEASE_ALL_FLAGS" " --release" …`) — scoped by
#     the crates that declare release_sensitive, and deliberately NOT narrowed
#     ("NARROW_ACTIVE is intentionally not applied to the release pass");
#   - the fixed `-p reify-gui --features gui` compile-check and nextest pass;
#   - the fixed `cargo build --release -p reify-audit` / `-p reify-cli` pre-builds.
# Conflating those with a narrowing leak is exactly the defect this function
# retires: a blanket whole-plan `grep -qE " -p <crate>"` could not tell
# "appeared via narrowing" from "appeared at all" (it stalled task 5166 in
# infra-hold 2026-07-20 -> 2026-08-20).
#
# Classification is therefore two flag exclusions over a cargo-subcommand
# allowlist: ` --release` excludes the release pass AND both release pre-builds;
# `--features gui` excludes both fixed gui-feature lines. `cargo build` is
# deliberately absent from the allowlist, so the pre-builds are excluded twice
# over.
#
# ORDER MATTERS, and is a KNOWN LIMITATION: the flag exclusions are applied
# BEFORE the allowlist, so a narrowable subcommand that also carried ` --release`
# would classify OFF-axis. Sound today (AFFECTED_ALL_FLAGS reaches nextest only in
# add_test_passes's debug arm, and the check/clippy sites never take --release),
# but it is an assumption about verify.sh. Pinned as unit case (p) in
# test_plan_capture_lib.sh; the behavioural backstop is the drift guard named in
# the next paragraph.
#
# This function encodes a MODEL of verify.sh, so it can go stale. The BEHAVIOURAL
# drift guard is tests/infra/test_verify_scope_narrowing.sh Scenario MG-B5-control, which
# captures a real narrowing-ACTIVE plan and fails if the override's crates ever
# reach a line this classifier does not recognise as on-axis. Do not rely on this
# comment alone to keep the model true.
#
# Fork-free — pure bash `case` on a single argument (no pipe, no subshell, no
# external grep), preserving the esc-4574-42 rationale documented above.
plan_is_narrowing_axis_line() {
    local _line="$1"
    # 1. Comment and blank lines are never commands.
    case "$_line" in
        '#'* | '') return 1 ;;
    esac
    # 2/3. Off-axis flag exclusions (release-sensitivity + fixed gui-feature axes).
    case "$_line" in
        *' --release'*)    return 1 ;;
        *'--features gui'*) return 1 ;;
    esac
    # 4. Narrowable cargo subcommands (the three AFFECTED_ALL_FLAGS sites, plus
    #    `cargo test `, the former NEXTEST=0 fallback twin, removed by #11182).
    #    Since task 12926 a test pass's selector sits on its naming and build
    #    lines (scripts/name-test-programs.py / build-test-programs.py
    #    ... -- <selector>), and its run carries package() terms, not ` -p `.
    #    Since task 12928 its describe-begin line carries it too
    #    (describe-test-programs.py begin ... -- <selector>); its describe-open
    #    line names files only, so it stays off the axis.
    case "$_line" in
        *'cargo clippy '* | *'cargo check '* | *'cargo test '* | *'cargo nextest run '*)
            return 0 ;;
        *'name-test-programs.py '* | *'build-test-programs.py '* | *'describe-test-programs.py begin '*)
            return 0 ;;
    esac
    # 5. Everything else (non-cargo tool lines, cargo build, npm blocks, ...).
    return 1
}

# plan_narrowing_axis_match <dump> <ere>
#
# Returns 0 iff <ere> matches a line of <dump> that plan_is_narrowing_axis_line
# classifies as ON the narrowing axis; non-zero otherwise. See that function for
# what the axis IS and why the distinction matters (#6391).
#
# Same per-line REG_NEWLINE semantics as plan_match (documented there), applied
# to the axis subset only. Fork-free — no pipe, no subshell, no external grep.
plan_narrowing_axis_match() {
    local dump="$1" ere="$2" _line
    while IFS= read -r _line; do
        plan_is_narrowing_axis_line "$_line" || continue
        [[ "$_line" =~ $ere ]] && return 0
    done <<< "$dump"
    return 1
}

# plan_offaxis_match <dump> <ere>
#
# The exact complement of plan_narrowing_axis_match: returns 0 iff <ere> matches
# a line that is NOT on the narrowing axis. See plan_is_narrowing_axis_line for
# the axis definition (#6391).
#
# "Off-axis" deliberately includes comment lines and non-cargo command lines, not
# just the fixed-crate cargo axes — that total-complement property is what makes
# this usable as test_verify_scope_narrowing.sh Scenario MG-B5-control's classifier drift
# guard: a crate that reaches ANY line the classifier does not recognise as
# on-axis shows up here.
#
# Note the two matchers are NOT mutually exclusive over a dump: a pattern present
# on both an axis line and an off-axis line (e.g. ` -p reify-ir`, on the narrowed
# clippy AND on the release-sensitivity pass) makes BOTH return 0. That is the
# point — it is the case a blanket whole-plan grep could not express.
#
# Same per-line REG_NEWLINE semantics as plan_match. Fork-free.
plan_offaxis_match() {
    local dump="$1" ere="$2" _line
    while IFS= read -r _line; do
        plan_is_narrowing_axis_line "$_line" && continue
        [[ "$_line" =~ $ere ]] && return 0
    done <<< "$dump"
    return 1
}

# plan_narrowing_axis_count <dump>
#
# Prints the number of lines in <dump> that sit on the narrowing axis (see
# plan_is_narrowing_axis_line for the definition, #6391). Fork-free.
#
# Used to prove a narrowing-axis ABSENCE assertion is not vacuous: if the axis
# filter matched nothing, "no ` -p ` on the axis" would pass trivially.
plan_narrowing_axis_count() {
    local dump="$1" _n=0 _line
    while IFS= read -r _line; do
        if plan_is_narrowing_axis_line "$_line"; then
            _n=$((_n + 1))
        fi
    done <<< "$dump"
    printf '%s' "$_n"
}

# capture_print_plan <out_var> <max_attempts> <cmd...>
#
# Runs <cmd...> up to <max_attempts> times until the capture is certified
# whole. On success: assigns the complete dump to <out_var> via printf -v and
# returns 0. On exhaustion: assigns the last (possibly incomplete) capture to
# <out_var> and returns 1.
#
# A capture is whole when BOTH oracles agree: the child EXITED 0, and
# plan_capture_complete certifies the text.
#
# CHILD EXIT STATUS IS THE PRIMARY ORACLE, because it is the only one that
# reports the thing truncation actually is. Command substitution reads the
# child's stdout to EOF, so a producer that reached normal exit necessarily
# wrote its whole plan; a truncated capture requires the producer to DIE, and
# that is precisely what a non-zero status says. A text oracle can only prove
# the producer reached some point in its own output, never that it finished.
#
# plan_capture_complete is retained as the cheap structural cross-check for
# the case rc alone would miss: verify.sh exits non-zero with no plan at all
# when its top-level nextest availability probe (`cargo nextest --version`,
# retried under REIFY_NEXTEST_PROBE_RETRY_SLEEP) refuses, either with
# "cargo-nextest is not installed" or with "cargo-nextest is installed but the
# availability probe … failed persistently", and a caller's assertion
# reads far better against a capture certified empty than against a silent one.
#
# Always assigns <out_var> even on exhaustion so the caller's assertions
# remain the visible failure surface rather than a set -e abort on rc=1.
# Call sites should use `|| true` to prevent set -euo pipefail from aborting
# the suite on exhaustion:
#   capture_print_plan PLAN_OUT 3 bash scripts/verify.sh ... || true
#
# Defense-in-depth against genuine PLAN_OUT truncation when verify.sh is
# killed or interrupted under load (the fork-free matching in plan_match
# eliminates the EINTR-in-grep class; this wrapper covers the truncation
# class).
capture_print_plan() {
    local _out_var="$1" _max="$2"
    shift 2
    local _cap="" _rc=0 _i
    for (( _i = 0; _i < _max; _i++ )); do
        _cap="$("$@")" && _rc=0 || _rc=$?
        if [ "$_rc" -eq 0 ] && plan_capture_complete "$_cap"; then
            printf -v "$_out_var" '%s' "$_cap"
            return 0
        fi
    done
    # Exhausted — assign best-effort last capture and signal failure.
    printf -v "$_out_var" '%s' "$_cap"
    return 1
}

# plan_count_noncomment_lines <dump>
#
# Counts lines in <dump> that do NOT start with '#' and are not empty
# (i.e. command lines in --print-plan output). Prints the count to stdout.
# Fork-free — no pipe, no subshell, no grep.
#
# Equivalent to `printf '%s\n' "$dump" | grep -cE '^[^#]'` but without the
# pipe-to-grep EINTR surface (esc-4574-42).
plan_count_noncomment_lines() {
    local dump="$1" _n=0 _line
    while IFS= read -r _line; do
        case "$_line" in
            '#'* | '') ;;          # skip comment lines and empty lines
            *) _n=$((_n + 1)) ;;  # count non-empty, non-comment lines
        esac
    done <<< "$dump"
    printf '%s' "$_n"
}

# plan_strip_comments <dump>
#
# Prints <dump> with comment lines (leading '#') and empty lines removed,
# preserving order. The fork-free equivalent of
# `printf '%s\n' "$dump" | grep -v '^#'` — no pipe, no subshell, no grep, so it
# carries none of the EINTR surface documented at the top of this file
# (esc-4574-42). Fork-free sibling of plan_count_noncomment_lines above, which
# counts exactly the lines this one keeps.
#
# WHY A CALLER WANTS THIS RATHER THAN THE grep POST-FILTER: the structural
# markers plan_capture_complete certifies on (`# verify.sh plan`,
# `# --- commands`) are themselves comment lines, so stripping comments destroys
# the evidence of completeness. A capture that was truncated mid-plan then reads
# as "pattern absent" and fires a misleading assertion failure instead of a
# retry. The two operations compose in one direction only: certify completeness
# on the RAW dump via capture_print_plan / plan_capture_complete, and only then
# reduce it to command lines with this helper.
#
# Only a '#' in COLUMN 1 starts a comment, matching `grep -v '^#'`: real plan
# command lines carry inline '#' (shell comments inside a quoted `bash -c`,
# fragment identifiers in paths) and must survive intact.
plan_strip_comments() {
    local dump="$1" _out="" _line
    while IFS= read -r _line; do
        case "$_line" in
            '#'* | '') ;;                       # drop comment and empty lines
            *) _out+="${_out:+$'\n'}$_line" ;;  # keep, newline-joined in order
        esac
    done <<< "$dump"
    printf '%s' "$_out"
}
