#!/usr/bin/env bash
# tests/infra/tree_sitter_test_lib.sh — the case runner and shared helpers of the
# tree-sitter infra members (test_tree_sitter_freshness.sh,
# test_tree_sitter_generate_stamp.sh, test_tree_sitter_build_rs.sh,
# test_tree_sitter_pipeline.sh). Sourced, never executed.
#
# RUNNER CONTRACT. A member lists its cases explicitly and ends with
# `ts_run_cases <case...> -- "$@"` then test_summary. Every verdict inside a case
# is a test_helpers.sh `assert`, so a failing step prints `  FAIL: <desc>` (the
# line run_all.sh carries into FAILED-DETAIL) and the case's later steps still
# run. ts_case gives each case a fresh CLEANUP_ACTIONS list and runs it
# afterwards, asserts the case ran to its last step, and asserts it left this
# lane's tree-sitter-reify build-script inputs untouched: not moved, rewritten
# or replaced, even with the mtime put back (#10144, #11181). A case returning
# TS_INFRA_RC reached no verdict: the member ends there through
# test_summary_infra_unavailable, where a FAIL already recorded wins (exit 1)
# and otherwise the verdict is INFRASTRUCTURE (exit 75).
#
# Inert at source time: no mktemp, no cargo, no trap. Each member installs
# `trap cleanup EXIT` itself (test_helpers.sh: bash EXIT traps do not stack).
# Contract tests: tests/infra/test_tree_sitter_test_lib.py.

if [ "${_TREE_SITTER_TEST_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_TREE_SITTER_TEST_LIB_SOURCED=1

_TS_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$_TS_LIB_DIR/test_helpers.sh"
# ts_sha256 and ts_outputs_manifest_check, the one test-side verifier of
# .generated_outputs.stamp, shared with scripts/test_tree_sitter_generate.sh.
source "$_TS_LIB_DIR/ts_outputs_manifest_lib.sh"

# Cargo-installed tools (tree-sitter-cli) on PATH, as the '. ~/.cargo/env' prefix
# of dark-factory-orchestrator.yaml's verify commands puts them.
[ -f "${HOME:-~}/.cargo/env" ] && . "${HOME:-~}/.cargo/env" || true

REPO_ROOT="$(cd "$_TS_LIB_DIR/../.." && pwd)"
TS_DIR="$REPO_ROOT/tree-sitter-reify"

# The out-of-build freshness guard (task #5629 / esc-5392-1). A build script that
# cargo has DECLINED to re-run cannot repair itself, so the staleness check and the
# rebuild force both live outside build.rs, in a plan leaf verify.sh runs before
# any cargo leaf.
FRESHNESS_SCRIPT="$REPO_ROOT/scripts/tree-sitter-freshness.sh"

# "No verdict" at every layer: run_guarded_cargo_check returns it, a case
# propagates it, ts_case ends the member with it. EX_TEMPFAIL, neither PASS nor
# FAIL: tests/infra/README.md, "Cargo registry inputs: a verdict never depends on
# the cache".
TS_INFRA_RC=75

CLEANUP_ACTIONS=()

cleanup() {
    local action
    for action in "${CLEANUP_ACTIONS[@]:-}"; do
        eval "$action" 2>/dev/null || true
    done
    CLEANUP_ACTIONS=()
}

# ts_print_captured <label> <file>
#
# A capture's lines, each behind "  | ", so a captured @@REIFY_INFRA_UNAVAILABLE@@
# marker is never re-emitted at column 0, where a runner would take it for this
# member's own verdict.
ts_print_captured() {
    echo "  --- $1 ---"
    sed 's/^/  | /' "$2"
    echo "  --- end $1 ---"
}

# Predicates for `assert`: each returns 0 when its property holds, and otherwise
# prints what it saw, for assert's FAIL dump.
#
# ts_rc_is <expected> <rc> [output] — <rc> is <expected>.
ts_rc_is() {
    [ "$2" -eq "$1" ] && return 0
    echo "exited $2, expected $1"
    [ "$#" -lt 3 ] || printf '%s\n' "$3"
    return 1
}

# ts_text_is <expected> <actual>
ts_text_is() {
    [ "$1" = "$2" ] && return 0
    echo "--- expected ---"
    printf '%s\n' "$1"
    echo "--- actual ---"
    printf '%s\n' "$2"
    return 1
}

# ts_text_has <text> <substring>
ts_text_has() {
    [[ "$1" == *"$2"* ]] && return 0
    echo "does not contain: $2"
    printf '%s\n' "$1"
    return 1
}

# ts_text_lacks <text> <substring>
ts_text_lacks() {
    [[ "$1" != *"$2"* ]] && return 0
    echo "contains: $2"
    printf '%s\n' "$1"
    return 1
}

# ts_fails <cmd...> — <cmd> exits non-zero (its output lands in assert's dump).
ts_fails() {
    if "$@"; then
        echo "exited 0, expected a failure: $*"
        return 1
    fi
}

# ts_no_file <path> — <path> does not exist; prints it (cat -A) if it does.
ts_no_file() {
    [ -e "$1" ] || return 0
    echo "$1 exists:"
    cat -A "$1"
    return 1
}

# require_tree_sitter_cli || return 0
#
# SKIPs (not fails) when the tree-sitter CLI is not on PATH. The CLI is an
# optional dev dependency (cargo install tree-sitter-cli); a case that runs it,
# directly or through a build script, degrades to a SKIP rather than report a
# false FAIL for an environment gap.
require_tree_sitter_cli() {
    if ! command -v tree-sitter >/dev/null 2>&1; then
        echo "  SKIP: tree-sitter CLI not on PATH (install via: cargo install tree-sitter-cli)"
        return 1
    fi
}

# ts_watched_files <ts_dir>
#
# The EXACT set `ensure` is allowed to touch: grammar.js + src/scanner.c. Since
# #9896 the force set equals the fingerprint's input set, and both are the
# tracked files build.rs watches; nothing under src/ that tree-sitter-generate.sh
# writes is in either.
ts_watched_files() {
    printf '%s\n' "$1/grammar.js" "$1/src/scanner.c"
}

# ts_build_script_inputs <ts_dir>
#
# The tracked files whose mtime cargo compares to decide whether tree-sitter-reify's
# build script is rebuilt or re-run: ts_watched_files plus build.rs and
# build_support.rs (the script's own sources). Derived from ts_watched_files, so
# the freshness input set keeps one home.
ts_build_script_inputs() {
    ts_watched_files "$1"
    printf '%s\n' "$1/build.rs" "$1/build_support.rs"
}

# ts_build_input_state <ts_dir>
#
# One `<inode> <ctime> <mtime> <path>` line per ts_build_script_inputs path, or
# `absent <path>` for a missing file. The ctime moves on a rename, a rewrite and
# a touch, so it catches a move-and-restore and a rewrite whose mtime was put
# back, both of which a GNU mv or `touch -d` leaves invisible to the mtime; the
# inode catches a round trip through another filesystem; a read changes none of
# the three. The mtime is stat's exact nanosecond %y, the precision cargo
# compares at.
ts_build_input_state() {
    local f
    while IFS= read -r f; do
        if [ -e "$f" ]; then
            printf '%s %s\n' "$(stat -c '%i %z %y' "$f")" "$f"
        else
            printf 'absent %s\n' "$f"
        fi
    done < <(ts_build_script_inputs "$1")
}

# run_ts_freshness <mode> <target_dir> [ts_dir]
#
# Runs scripts/tree-sitter-freshness.sh <mode> against <target_dir> (and <ts_dir>
# when given). Sets TS_FRESHNESS_OUT (combined stdout+stderr) and TS_FRESHNESS_RC,
# which the ts_freshness_* predicates below read.
run_ts_freshness() {
    local mode="$1" target="$2" ts="${3:-}"
    TS_FRESHNESS_RC=0
    if [ -n "$ts" ]; then
        TS_FRESHNESS_OUT=$(REIFY_TS_FRESHNESS_TARGET_DIR="$target" \
            REIFY_TS_FRESHNESS_TS_DIR="$ts" \
            bash "$FRESHNESS_SCRIPT" "$mode" 2>&1) || TS_FRESHNESS_RC=$?
    else
        TS_FRESHNESS_OUT=$(REIFY_TS_FRESHNESS_TARGET_DIR="$target" \
            bash "$FRESHNESS_SCRIPT" "$mode" 2>&1) || TS_FRESHNESS_RC=$?
    fi
}

_ts_print_freshness_out() {
    echo "  --- freshness output (exit $TS_FRESHNESS_RC) ---"
    printf '%s\n' "$TS_FRESHNESS_OUT"
    echo "  --- end freshness output ---"
}

# ts_freshness_rc_is <n> — the last run_ts_freshness exited <n>.
ts_freshness_rc_is() {
    [ "$TS_FRESHNESS_RC" -eq "$1" ] && return 0
    echo "exited $TS_FRESHNESS_RC, expected $1"
    _ts_print_freshness_out
    return 1
}

# ts_freshness_says <substring> — the last run_ts_freshness printed <substring>.
ts_freshness_says() {
    [[ "$TS_FRESHNESS_OUT" == *"$1"* ]] && return 0
    echo "the output does not contain: $1"
    _ts_print_freshness_out
    return 1
}

# ts_freshness_never_says <substring> — the last run_ts_freshness did not print it.
ts_freshness_never_says() {
    [[ "$TS_FRESHNESS_OUT" != *"$1"* ]] && return 0
    echo "the output contains: $1"
    _ts_print_freshness_out
    return 1
}

# ts_run_with_tmpdir <tmpdir> <cmd> [args...]
#
# Run <cmd> in a subshell whose TMPDIR is <tmpdir>: whatever it mktemps lands
# there, and the caller's own TMPDIR and shell state stay untouched. <cmd> may be
# a shell function, which `env TMPDIR=... <cmd>` cannot run.
ts_run_with_tmpdir() {
    ( export TMPDIR="$1"; shift; "$@" )
}

_ts_dir_is_empty() {
    local leaked
    leaked=$(ls -A "$1") || return 1
    [ -z "$leaked" ] && return 0
    echo "left in $1:"
    printf '%s\n' "$leaked"
    return 1
}

# ts_assert_fills_only_given_dir <target> <cmd> [args...]
#
# Assert that <cmd>, a fixture helper handed the caller-created <target>,
# allocates no temp storage of its own: it runs with TMPDIR pointed at a private,
# empty directory, which must still be empty afterwards (#10044). What <target>
# must end up holding is the caller's to assert: it is what tells a helper that
# built nothing apart from one that built the right thing.
#
# Call it directly, never through `$(...)`: the cleanup it registers would die
# with the subshell.
ts_assert_fills_only_given_dir() {
    local target="$1"; shift
    local private
    private=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$private'")
    assert "$1 runs to completion under a private TMPDIR" \
        ts_run_with_tmpdir "$private" "$@"
    assert "$1 allocates no temp storage of its own, filling only $target" \
        _ts_dir_is_empty "$private"
}

# ts_assert_outputs_manifest_matches_disk <desc> <src-dir>
#
# Asserts <desc> on ts_outputs_manifest_check <src-dir>: PASS when the manifest
# matches the bytes on disk, FAIL with the check's diagnostic when it does not.
# A host with no hasher can verify nothing, so <desc> is SKIPped and records no
# verdict: neither a defect in the pipeline nor a PASS for a check never made.
# The check runs outside assert, whose capture would swallow that SKIP.
ts_assert_outputs_manifest_matches_disk() {
    local desc="$1" src="$2" out rc=0
    out=$(ts_outputs_manifest_check "$src") || rc=$?
    if [ "$rc" -eq 2 ]; then
        echo "  SKIP: $desc (no sha256sum/shasum on PATH)"
        return 0
    fi
    assert "$desc" ts_rc_is 0 "$rc" "$out"
}

# run_guarded_cargo_check <out_file> <cmd...>
#
# Runs <cmd...>, capturing combined stdout+stderr to <out_file>, and returns:
#   0            — success;
#   1            — any other failure, a cargo resolver or registry diagnostic
#                  included; silent, the caller shows <out_file>;
#   TS_INFRA_RC  — <cmd...> was killed by its timeout (exit 124): no verdict.
#
# A killed build proves nothing about the code under test, so it is neither a SKIP
# (a vacuous pass) nor a FAIL: a cold sccache or target dir, or a wait on the
# build-directory lock, can push it past its bound (tests/infra/README.md, "Cargo
# registry inputs: a verdict never depends on the cache"). The guard gives that
# verdict itself, whole on stderr: the column-0 marker, a line naming the command,
# and the tail of its output behind "  | ", so a lock wait can be told from a hang.
run_guarded_cargo_check() {
    local out_file="$1"; shift
    local rc=0
    "$@" >"$out_file" 2>&1 || rc=$?
    case "$rc" in
        0)   return 0 ;;
        124)
            {
                echo "@@REIFY_INFRA_UNAVAILABLE@@ kind=cargo_timeout rc=124 cmd=$*"
                echo "  INFRA: $* timed out (exit 124): no verdict"
                tail -n 20 "$out_file" | sed 's/^/  | /'
            } >&2
            return "$TS_INFRA_RC"
            ;;
        *)   return 1 ;;
    esac
}

_ts_cargo_rc_is_zero() {
    [ "$1" -eq 0 ] && return 0
    echo "exit $1"
    ts_print_captured "cargo output" "$2"
    return 1
}

# ts_assert_cargo <desc> <out_file> <cmd...> || return $?
#
# run_guarded_cargo_check as an assert: rc 0 PASSes <desc>, rc 1 FAILs it with the
# command's output. TS_INFRA_RC is returned unasserted, for the case to pass up to
# ts_case. Returns the guard's code.
ts_assert_cargo() {
    local desc="$1" out_file="$2" rc=0
    shift 2
    run_guarded_cargo_check "$out_file" "$@" || rc=$?
    [ "$rc" -ne "$TS_INFRA_RC" ] || return "$TS_INFRA_RC"
    assert "$desc" _ts_cargo_rc_is_zero "$rc" "$out_file"
    return "$rc"
}

# ts_require <desc> <predicate...> || return 1
#
# assert, returning non-zero when <desc> FAILed: for a precondition whose failure
# leaves the case's later steps nothing to prove.
ts_require() {
    local fails_before="$FAIL"
    assert "$@"
    [ "$FAIL" -eq "$fails_before" ]
}

_ts_build_inputs_unchanged() {
    [ "$2" = "$3" ] && return 0
    echo "before:"
    printf '%s\n' "$2" | sed 's/^/    /'
    echo "after:"
    printf '%s\n' "$3" | sed 's/^/    /'
    echo "$1 moved, rewrote or replaced a lane build input. A moved mtime reruns tree-sitter-reify's build script and rebuilds its dependents in the lane's next build (#10144). A move or rewrite, even one put back, races the pool members that read the file (#11181)."
    return 1
}

# ts_case <case>
#
# Runs <case> under `||` (which turns errexit off inside it) with a fresh cleanup
# list, then its cleanup. The build-input state is read after the cleanup, and a
# case that moved a file aside and restored it still fails, since the rename
# moved its ctime; the guard only detects, it never restores anything. A case
# returning TS_INFRA_RC ends the member here.
ts_case() {
    local case_name="$1" rc=0 before after
    echo ""
    echo "--- $case_name"
    CLEANUP_ACTIONS=()
    before=$(ts_build_input_state "$TS_DIR")
    "$case_name" || rc=$?
    cleanup
    after=$(ts_build_input_state "$TS_DIR")
    if [ "$rc" -ne "$TS_INFRA_RC" ]; then
        assert "$case_name: ran to its last step (rc $rc)" test "$rc" -eq 0
    fi
    assert "$case_name: left this lane's tree-sitter-reify build inputs untouched (#10144, #11181)" \
        _ts_build_inputs_unchanged "$case_name" "$before" "$after"
    if [ "$rc" -eq "$TS_INFRA_RC" ]; then
        test_summary_infra_unavailable "$case_name reached no verdict; the cases after it did not run"
    fi
}

# ts_run_cases <case...> [-- <requested...>]
#
# Runs each listed case through ts_case, in list order. Names after `--` narrow
# the run to those cases, in the order given (the member's "$@", for debugging
# one case); a requested name the list does not hold is a FAIL. The member then
# calls test_summary.
ts_run_cases() {
    local -a listed=() requested=()
    while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
        listed+=("$1")
        shift
    done
    [ "$#" -eq 0 ] || shift
    requested=("$@")
    if [ "${#requested[@]}" -eq 0 ]; then
        requested=("${listed[@]}")
    fi
    local name known
    for name in "${requested[@]}"; do
        known=0
        _ts_is_listed "$name" "${listed[@]}" && known=1
        if [ "$known" -eq 1 ]; then
            ts_case "$name"
        else
            assert "$name is a case of this member" false
        fi
    done
}

_ts_is_listed() {
    local name="$1" listed
    shift
    for listed in "$@"; do
        [ "$listed" = "$name" ] && return 0
    done
    return 1
}
