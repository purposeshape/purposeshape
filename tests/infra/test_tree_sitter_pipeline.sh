#!/usr/bin/env bash
#
# Tree-sitter Pipeline Infrastructure Tests
#
# Validates the tree-sitter parser pipeline:
#   1. build.rs generation into $OUT_DIR/src (#9896), on a hermetic fixture
#      crate, is test_tree_sitter_build_rs.sh's, the repair of a stale archive
#      included.
#   2. scripts/tree-sitter-freshness.sh — its verify.sh placement around the
#      cargo wave. Its check/ensure verdicts are test_tree_sitter_freshness.sh's.
#   3. scripts/tree-sitter-generate.sh is test_tree_sitter_generate_stamp.sh's,
#      .gitignore and git tracking of its outputs included.
#   4. Infrastructure checks — orchestrator config, hooks, routing, and install
#      guidance.
#   5. The suite's own fixture helpers — each fills the empty dir its caller
#      made and registered for cleanup, and allocates nothing of its own (#10044).
#
# Assert helpers capture full stdout/stderr on failure for diagnostics.
# File state is managed via backup/restore with trap-based cleanup.
#
set -euo pipefail

# Ensure Cargo-installed tools (e.g. tree-sitter-cli) are on PATH.
# Mirrors the '. ~/.cargo/env' prefix used in dark-factory-orchestrator.yaml verify commands.
[ -f "${HOME:-~}/.cargo/env" ] && . "${HOME:-~}/.cargo/env" || true

# --- Paths ---
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

# plan_capture_lib.sh — retrying, completeness-guarded --print-plan capture
# (capture_print_plan / plan_capture_complete). Same fork-free, retry-on-truncation
# pattern already used by test_verify_scope.sh, test_scope_boundary.sh,
# test_run_all_tiering.sh, test_verify_throughput.sh.
[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"

# ts_outputs_manifest_lib.sh — ts_sha256 and the ONE test-side verifier for
# .generated_outputs.stamp, shared with scripts/test_tree_sitter_generate.sh so
# the manifest's two writers (shell and Rust) are checked by one oracle.
# Safe to source here despite run_tests' `declare -F | awk '/test_/'` discovery:
# that file defines no function whose name contains `test_`, and says so.
[ -f "$SCRIPT_DIR/ts_outputs_manifest_lib.sh" ] || { echo "ERROR: ts_outputs_manifest_lib.sh not found at $SCRIPT_DIR/ts_outputs_manifest_lib.sh"; exit 1; }
source "$SCRIPT_DIR/ts_outputs_manifest_lib.sh"

# TS_INFRA_RC — "no verdict": a case returning it reached none, and run_tests ends
# the suite with it. EX_TEMPFAIL, neither PASS nor FAIL: tests/infra/README.md,
# "Cargo registry inputs: a verdict never depends on the cache".
TS_INFRA_RC=75

TS_DIR="$REPO_ROOT/tree-sitter-reify"

# --- Colors ---
if [[ -t 1 ]]; then
    GREEN='\033[0;32m'
    RED='\033[0;31m'
    YELLOW='\033[0;33m'
    BOLD='\033[1m'
    RESET='\033[0m'
else
    GREEN=''
    RED=''
    YELLOW=''
    BOLD=''
    RESET=''
fi

# --- Cleanup ---
CLEANUP_ACTIONS=()

cleanup() {
    for action in "${CLEANUP_ACTIONS[@]:-}"; do
        eval "$action" 2>/dev/null || true
    done
    CLEANUP_ACTIONS=()
}

trap cleanup EXIT

# --- Assert Helpers ---
# All helpers capture stdout+stderr to a temp file. On assertion failure the
# full captured output is printed for diagnostics. Nothing is sent to /dev/null.

assert_cmd_success() {
    # Usage: assert_cmd_success <description> <cmd> [args...]
    local desc="$1"; shift
    local tmpfile
    tmpfile=$(mktemp)
    CLEANUP_ACTIONS+=("rm -f '$tmpfile'")

    if "$@" >"$tmpfile" 2>&1; then
        return 0
    else
        local rc=$?
        echo ""
        echo "  ASSERTION FAILED: expected success for: $desc"
        echo "  Command: $*"
        echo "  Exit code: $rc"
        echo "  --- captured output ---"
        cat "$tmpfile"
        echo "  --- end output ---"
        return 1
    fi
}

assert_cmd_fails() {
    # Usage: assert_cmd_fails <description> <cmd> [args...]
    local desc="$1"; shift
    local tmpfile
    tmpfile=$(mktemp)
    CLEANUP_ACTIONS+=("rm -f '$tmpfile'")

    if "$@" >"$tmpfile" 2>&1; then
        echo ""
        echo "  ASSERTION FAILED: expected failure for: $desc"
        echo "  Command: $*"
        echo "  Exit code: 0 (success)"
        echo "  --- captured output ---"
        cat "$tmpfile"
        echo "  --- end output ---"
        return 1
    else
        return 0
    fi
}

assert_file_exists() {
    # Usage: assert_file_exists <path>
    if [[ ! -f "$1" ]]; then
        echo ""
        echo "  ASSERTION FAILED: file does not exist: $1"
        return 1
    fi
}

assert_file_nonempty() {
    # Usage: assert_file_nonempty <path>
    if [[ ! -s "$1" ]]; then
        echo ""
        echo "  ASSERTION FAILED: file is empty or missing: $1"
        return 1
    fi
}

ts_print_captured() {
    # Usage: ts_print_captured <label> <file>
    # A capture's lines, each behind "  | ", so a captured
    # @@REIFY_INFRA_UNAVAILABLE@@ marker is never re-emitted at column 0, where
    # a runner would take it for this suite's own verdict.
    echo "  --- $1 ---"
    sed 's/^/  | /' "$2"
    echo "  --- end $1 ---"
}

# --- Freshness-guard Fixture Helpers ---
# Deliberately NOT named test_* — run_tests discovers by matching 'test_' against
# the whole `declare -F` line, so any helper carrying that substring would be run
# as a test case.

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

# ts_build_input_mtimes <ts_dir>
#
# One `<mtime> <path>` line per ts_build_script_inputs path, or `absent <path>`
# for a missing file. The mtime is stat's exact nanosecond %y, not ts_mtime's epoch
# seconds: cargo compares at that precision, and a GNU mv round trip preserves it.
ts_build_input_mtimes() {
    local f
    while IFS= read -r f; do
        if [ -e "$f" ]; then
            printf '%s %s\n' "$(stat -c %y "$f")" "$f"
        else
            printf 'absent %s\n' "$f"
        fi
    done < <(ts_build_script_inputs "$1")
}

# mk_verify_fixture <dir>
#
# Fill the empty <dir>, which the caller created and registered for cleanup,
# with a throwaway git repo holding a copy of scripts/ and .config/, enough for
# `verify.sh ... --print-plan` to classify scope from a staged file list without
# touching the real worktree's index.
#
# Copies the WHOLE scripts/ dir (1.8 MB) rather than enumerating verify.sh's
# source closure the way test_verify_scope.sh's make_fixture does: that file
# needs the explicit list because it also asserts on it, whereas here a missing
# lib would only ever produce a confusing failure. Wholesale copy cannot drift.
mk_verify_fixture() {
    local dir="$1"
    cp -r "$REPO_ROOT/scripts" "$dir/scripts" || return 1
    if [ -d "$REPO_ROOT/.config" ]; then
        cp -r "$REPO_ROOT/.config" "$dir/.config" || return 1
    fi
    mkdir -p "$dir/docs"
    git -C "$dir" init -q || return 1
    git -C "$dir" config user.email "test@test.com"
    git -C "$dir" config user.name "Test"
}

# ts_run_with_tmpdir <tmpdir> <cmd> [args...]
#
# Run <cmd> in a subshell whose TMPDIR is <tmpdir>: whatever it mktemps lands
# there, and the caller's own TMPDIR and shell state stay untouched. <cmd> may be
# a shell function, which `env TMPDIR=... <cmd>` cannot run.
ts_run_with_tmpdir() {
    ( export TMPDIR="$1"; shift; "$@" )
}

# ts_assert_fills_only_given_dir <target> <cmd> [args...]
#
# Assert that <cmd> — a fixture helper handed the caller-created <target> —
# allocates no temp storage of its own: it runs with TMPDIR pointed at a private,
# empty directory, which must still be empty afterwards. What <target> must end
# up holding is the caller's to assert: it is what tells a helper that built
# nothing apart from one that built the right thing.
#
# Call it directly, never through `$(...)`: the cleanup it registers would die
# with the subshell. Deliberately NOT named test_* (see the block header above).
ts_assert_fills_only_given_dir() {
    local target="$1"; shift
    local private leaked
    private=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$private'")

    assert_cmd_success "$1 runs to completion under a private TMPDIR" \
        ts_run_with_tmpdir "$private" "$@" || return 1

    leaked=$(ls -A "$private")
    if [ -n "$leaked" ]; then
        echo ""
        echo "  ASSERTION FAILED: $* allocated temp storage of its own"
        echo "  instead of filling only $target. Left in its TMPDIR:"
        printf '%s\n' "$leaked" | sed 's/^/    /'
        return 1
    fi
}

# --- Runner ---
# A case has three outcomes: PASS (rc 0), INFRA (rc TS_INFRA_RC: it reached no
# verdict, which is neither PASS nor FAIL) and FAIL (any other rc).

ts_discover_cases() {
    # The cases run_tests runs when it is given none: every function whose
    # `declare -F` line contains test_, so a helper carrying that substring would
    # be run as a case.
    declare -F | awk '/test_/{print $3}'
}

# ts_run_case <case>
#
# Runs <case> under `||` (which turns errexit off inside it) with a fresh cleanup
# list, then its cleanup, and returns the case's status. Returns 1 instead when the
# case left the mtime of any of the lane's tree-sitter-reify build-script inputs
# changed (#10144): a moved mtime reruns that crate's build script and rebuilds its
# dependents in the lane's next build, so a FAIL outranks the case's own PASS or
# INFRA. The mtimes are read after the cleanup, so a case that moves a file aside
# and restores it passes. The guard only detects; it never restores an mtime.
ts_run_case() {
    local case_name="$1" rc=0 before after
    CLEANUP_ACTIONS=()
    before=$(ts_build_input_mtimes "$TS_DIR")
    "$case_name" || rc=$?
    cleanup
    after=$(ts_build_input_mtimes "$TS_DIR")
    if [ "$after" != "$before" ]; then
        echo ""
        echo "  ASSERTION FAILED: $case_name moved the mtime of this lane's tree-sitter-reify build inputs"
        echo "  before:"
        printf '%s\n' "$before" | sed 's/^/    /'
        echo "  after:"
        printf '%s\n' "$after" | sed 's/^/    /'
        echo "  A moved mtime reruns tree-sitter-reify's build script and rebuilds its dependents in the lane's next build (#10144)."
        return 1
    fi
    return "$rc"
}

# ts_run_verdict <passed> <failed> <infra-case> <not-run>
#
# Prints the run's summary and returns its verdict. A recorded FAIL wins (1), as in
# test_helpers.sh's test_summary_infra_unavailable. Otherwise <infra-case>, the case
# that ended the run by reaching no verdict (empty when none did), makes the run
# INFRASTRUCTURE: TS_INFRA_RC. Otherwise 0.
ts_run_verdict() {
    local passed="$1" failed="$2" infra_case="$3" not_run="$4"
    echo ""
    echo "========================================="
    printf "Results: ${GREEN}%d passed${RESET}, ${RED}%d failed${RESET}" "$passed" "$failed"
    if [ -n "$infra_case" ]; then
        printf ", ${YELLOW}1 infra${RESET}, %d not run" "$not_run"
    fi
    echo ""
    echo "========================================="
    if [ "$failed" -gt 0 ]; then
        return 1
    fi
    if [ -n "$infra_case" ]; then
        echo "INFRASTRUCTURE: $infra_case reached no verdict; $not_run later case(s) did not run (exit $TS_INFRA_RC, EX_TEMPFAIL: neither PASS nor FAIL)"
        return "$TS_INFRA_RC"
    fi
    return 0
}

# run_tests [case...]
#
# Runs the named cases, or every discovered one when none is named. Each case runs
# through ts_run_case: under `||`, followed by its cleanup and the build-input
# guard. The run stops at the first INFRA case: a host that just lost a build to its timeout
# would lose the next one the same way, and the wall around this suite in
# scripts/verify.sh would then kill it before it could report.
run_tests() {
    if [ "$#" -eq 0 ]; then
        set -- $(ts_discover_cases)
    fi
    local total=$# t rc ran=0 passed=0 failed=0 infra_case=""

    for t in "$@"; do
        ran=$((ran + 1))
        printf "${BOLD}RUN${RESET}  %s ... " "$t"
        rc=0
        ts_run_case "$t" || rc=$?
        case "$rc" in
            0)
                printf "${GREEN}PASS${RESET}\n"
                passed=$((passed + 1))
                ;;
            "$TS_INFRA_RC")
                printf "${YELLOW}INFRA${RESET}\n"
                infra_case="$t"
                ;;
            *)
                printf "${RED}FAIL${RESET}\n"
                failed=$((failed + 1))
                ;;
        esac
        if [ -n "$infra_case" ]; then
            break
        fi
    done

    ts_run_verdict "$passed" "$failed" "$infra_case" "$((total - ran))"
}

ts_unset_cases_except() {
    # Usage: ts_unset_cases_except [case]
    # Unsets every suite case but <case> (all of them when it is omitted). For the
    # subshell in which a test drives run_tests: a run_tests that ignored its
    # arguments would rediscover the suite there and rerun the driving test, which
    # drives run_tests in another subshell, and so on without bound. With only
    # <case> left it runs that one, and the tests of run_tests' own contract are
    # what fail.
    local keep="${1:-}" f
    for f in $(ts_discover_cases); do
        [ "$f" = "$keep" ] || unset -f "$f"
    done
}

ts_run_stub_cases() {
    # Usage: ts_run_stub_cases <dir> <case...>
    # run_tests over the named stub cases, output to <dir>/run.log, status
    # run_tests'. A subshell, so run_tests' counters and cleanup list stay out of
    # the suite's. It holds no suite case (ts_unset_cases_except), so a runner that
    # ignored <case...> finds nothing to run.
    # Stubs: ts_case_passes (0), ts_case_fails (1), ts_case_reaches_no_verdict
    # ($TS_INFRA_RC), ts_case_must_not_run (creates <dir>/must-not-run),
    # ts_case_moves_a_build_input (touches $TS_DIR/grammar.js, returns 0),
    # ts_case_restores_a_moved_build_input (moves $TS_DIR/grammar.js aside and
    # registers the move back as cleanup, returns 0). The last two act on
    # $TS_DIR, so a caller redirects TS_DIR to a temp copy.
    local stub_dir="$1"
    shift
    (
        ts_unset_cases_except
        ts_case_passes() { return 0; }
        ts_case_fails() { return 1; }
        ts_case_reaches_no_verdict() { return "$TS_INFRA_RC"; }
        ts_case_must_not_run() { : >"$stub_dir/must-not-run"; }
        ts_case_moves_a_build_input() { touch "$TS_DIR/grammar.js"; }
        ts_case_restores_a_moved_build_input() {
            mv "$TS_DIR/grammar.js" "$stub_dir/grammar.js.moved"
            CLEANUP_ACTIONS+=("mv -f '$stub_dir/grammar.js.moved' '$TS_DIR/grammar.js'")
        }
        run_tests "$@"
    ) >"$stub_dir/run.log" 2>&1
}

# --- Test Cases ---

test_orchestrator_includes_generation() {
    # Since task 3766 the orchestrator runs scripts/verify.sh, so each verify
    # action's plan (not dark-factory-orchestrator.yaml literals) must include tree-sitter
    # generation. --scope all forces the full plan; env lines are '# ' comments.
    local verify="$REPO_ROOT/scripts/verify.sh"
    assert_file_exists "$verify" || return 1

    local action plan
    for action in "test --profile both --scope all --include-infra" \
                  "lint --scope all --include-infra" \
                  "typecheck --scope all"; do
        # Retrying, completeness-guarded capture. A truncated/interrupted --print-plan
        # capture under concurrent load would silently flip the tree-sitter-generate
        # check below to a spurious FAIL; capture_print_plan retries to a structurally
        # complete capture. $action word-splits into flags inside the inner bash -c
        # (its unquoted $2), so no outer SC2086 exposure.
        capture_print_plan plan "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
            bash -c 'exec bash "$1" $2 --print-plan 2>/dev/null' _ "$verify" "$action" || true
        if ! plan_capture_complete "$plan"; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' --print-plan capture truncated after retries"
            return 1
        fi
        # Match the RAW completeness-guarded capture with fork-free bash-native
        # substring matching (no pipe-to-grep EINTR surface — esc-4574-42 / esc-4707-64).
        # tree-sitter-generate is emitted only as a command leaf (verify.sh:1283), never
        # in a preamble comment, so the raw match cannot false-positive on a marker/env line.
        if [[ "$plan" != *"tree-sitter-generate"* ]]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' plan does not include tree-sitter-generate"
            return 1
        fi
    done
}

test_hooks_include_generation() {
    # The main-branch git hook runs `verify.sh all`; that plan (not the hook
    # file's literals) must include tree-sitter generation.
    local verify="$REPO_ROOT/scripts/verify.sh"
    assert_file_exists "$verify" || return 1

    local plan
    # Retrying, completeness-guarded capture (same rationale/pattern as
    # test_orchestrator_includes_generation). The fixed action string word-splits
    # into flags inside the inner bash -c (its unquoted $2).
    capture_print_plan plan "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        bash -c 'exec bash "$1" $2 --print-plan 2>/dev/null' _ "$verify" "all --profile debug --scope all --include-infra" || true
    if ! plan_capture_complete "$plan"; then
        echo ""
        echo "  ASSERTION FAILED: verify.sh 'all' --print-plan capture truncated after retries"
        return 1
    fi
    # Fork-free bash-native match on the RAW completeness-guarded capture (esc-4574-42 /
    # esc-4707-64); tree-sitter-generate is emitted only as a command leaf (verify.sh:1283).
    if [[ "$plan" != *"tree-sitter-generate"* ]]; then
        echo ""
        echo "  ASSERTION FAILED: verify.sh 'all' plan (the hook's gate) does not include tree-sitter-generate"
        return 1
    fi
}

test_print_plan_capture_retries_on_truncation() {
    # ITEM 1 (task 5260): prove capture_print_plan retries a truncated/SIGPIPE-class
    # --print-plan capture to completion. A deterministic fake emitter, backed by an
    # mktemp counter file, returns a TRUNCATED dump (only the '# verify.sh plan'
    # header, missing the '# --- commands' marker) on invocation #1 and a COMPLETE
    # dump (both structural markers verify.sh unconditionally emits) on invocation
    # #2+, so capture_print_plan must retry past the truncated first attempt.
    #
    # RED before plan_capture_lib.sh is sourced at file-top (capture_print_plan is
    # undefined, so the capture call fails and this test FAILS); GREEN once step-2
    # sources the lib.
    local counter
    counter=$(mktemp)
    CLEANUP_ACTIONS+=("rm -f '$counter'")
    printf '0' > "$counter"

    # Deterministic fake plan emitter (global once defined; inherited by the
    # command-substitution subshell capture_print_plan runs it in). The counter
    # file path is passed as an explicit arg — no reliance on dynamic-scope leak.
    _fake_plan_emit() {
        local _cf="$1" _n
        _n=$(cat "$_cf")
        _n=$((_n + 1))
        printf '%s' "$_n" > "$_cf"
        echo "# verify.sh plan"
        if [ "$_n" -ge 2 ]; then
            # Marker BEFORE the command line, mirroring verify.sh:3636/:3661 —
            # plan_capture_complete requires a line after it, so do not reorder.
            echo "# --- commands"
            echo "./scripts/tree-sitter-generate.sh"
        fi
    }

    local out="" rc=0
    capture_print_plan out 3 _fake_plan_emit "$counter" || rc=$?

    if [ "$rc" -ne 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: capture_print_plan returned $rc (expected 0 — retry to a complete capture)"
        return 1
    fi
    if ! plan_capture_complete "$out"; then
        echo ""
        echo "  ASSERTION FAILED: capture is not complete after retries: <<<$out>>>"
        return 1
    fi
    if [[ "$out" != *"# verify.sh plan"* ]] || [[ "$out" != *"# --- commands"* ]]; then
        echo ""
        echo "  ASSERTION FAILED: capture missing a structural marker: <<<$out>>>"
        return 1
    fi
}

test_runner_stops_with_infrastructure_at_a_case_that_reaches_no_verdict() {
    # A case that returns TS_INFRA_RC reached no verdict, which is neither PASS nor
    # FAIL: the run ends there and exits 75 (EX_TEMPFAIL, the literal the
    # orchestrator reads) with the INFRASTRUCTURE line. The case after it never
    # runs, so its stub leaves no marker.
    local dir rc=0
    dir=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$dir'")
    ts_run_stub_cases "$dir" \
        ts_case_passes ts_case_reaches_no_verdict ts_case_must_not_run || rc=$?
    if [ "$rc" -ne 75 ]; then
        echo ""
        echo "  ASSERTION FAILED: run_tests must exit 75 at a case that reaches no verdict, got $rc"
        ts_print_captured "run_tests output" "$dir/run.log"
        return 1
    fi
    if [ -e "$dir/must-not-run" ]; then
        echo ""
        echo "  ASSERTION FAILED: run_tests ran a case after one that reached no verdict"
        ts_print_captured "run_tests output" "$dir/run.log"
        return 1
    fi
    if ! grep -q '^INFRASTRUCTURE: ' "$dir/run.log"; then
        echo ""
        echo "  ASSERTION FAILED: run_tests exited 75 without an INFRASTRUCTURE: verdict line"
        ts_print_captured "run_tests output" "$dir/run.log"
        return 1
    fi
}

test_runner_lets_a_recorded_fail_outrank_infrastructure() {
    # An assertion that already FAILed wins over a later case that reached no
    # verdict (test_helpers.sh test_summary_infra_unavailable's rule): exit 1, and
    # no INFRASTRUCTURE verdict. A run of passing cases still exits 0.
    local dir rc=0
    dir=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$dir'")
    ts_run_stub_cases "$dir" ts_case_fails ts_case_reaches_no_verdict || rc=$?
    if [ "$rc" -ne 1 ]; then
        echo ""
        echo "  ASSERTION FAILED: a recorded FAIL must win over a later case with no verdict (exit 1), got $rc"
        ts_print_captured "run_tests output" "$dir/run.log"
        return 1
    fi
    if grep -q '^INFRASTRUCTURE: ' "$dir/run.log"; then
        echo ""
        echo "  ASSERTION FAILED: a run that exited 1 for a recorded FAIL also printed an INFRASTRUCTURE: verdict"
        ts_print_captured "run_tests output" "$dir/run.log"
        return 1
    fi
    rc=0
    ts_run_stub_cases "$dir" ts_case_passes || rc=$?
    if [ "$rc" -ne 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: a run of passing cases must exit 0, got $rc"
        ts_print_captured "run_tests output" "$dir/run.log"
        return 1
    fi
}

test_runner_fails_a_case_that_moves_a_lane_build_input() {
    # A case that moves the mtime of a tree-sitter-reify build-script input reruns
    # that crate's build script, and rebuilds its dependents, in the lane's next
    # build (#10144): the runner FAILs it by name, whatever its own verdict was. The
    # guard reads after the case's cleanup, so a case that moves a file aside and
    # puts it back passes. Driven on stub cases against a temp copy: TS_DIR is
    # redirected inside the stub subshell, so the lane's own tree is never touched.
    local dir ts rc=0
    dir=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$dir'")
    ts="$dir/tree-sitter-reify"
    mkdir -p "$ts/src"
    local f
    for f in grammar.js src/scanner.c build.rs build_support.rs; do
        printf 'placeholder\n' > "$ts/$f"
        touch -d '2020-01-01 00:00:00' "$ts/$f"
    done
    TS_DIR="$ts" ts_run_stub_cases "$dir" \
        ts_case_moves_a_build_input ts_case_restores_a_moved_build_input \
        ts_case_passes || rc=$?
    if [ "$rc" -ne 1 ]; then
        echo ""
        echo "  ASSERTION FAILED: run_tests must exit 1 when a case moved a build input's mtime, got $rc"
        ts_print_captured "run_tests output" "$dir/run.log"
        return 1
    fi
    if ! grep -qE 'Results: .*2 passed.*1 failed' "$dir/run.log"; then
        echo ""
        echo "  ASSERTION FAILED: expected exactly the mover to FAIL (Results: 2 passed, 1 failed)"
        ts_print_captured "run_tests output" "$dir/run.log"
        return 1
    fi
    if ! grep 'ts_case_moves_a_build_input' "$dir/run.log" | grep -q 'moved the mtime'; then
        echo ""
        echo "  ASSERTION FAILED: the guard's diagnostic must name the case that moved a build input"
        ts_print_captured "run_tests output" "$dir/run.log"
        return 1
    fi
    if ! grep -qF "$ts/grammar.js" "$dir/run.log"; then
        echo ""
        echo "  ASSERTION FAILED: the guard's diagnostic must name the file whose mtime moved: $ts/grammar.js"
        ts_print_captured "run_tests output" "$dir/run.log"
        return 1
    fi
}

test_freshness_leaves_are_ld_scrubbed() {
    # Both freshness leaves must be emitted through verify.sh's SCRUBBED tool
    # emitter (add_tool), i.e. the plan line itself must literally begin with
    # `export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; `.
    #
    # WHY: /opt/reify-deps/lib is a whole conda prefix that shadows hundreds of
    # system sonames and outranks DT_RUNPATH, so any non-cargo tool inheriting
    # it gets conda libraries substituted underneath it. verify.sh states the
    # rule at its add_tool() definition: "If the line reaches cargo at all, use
    # `add` ... Everything else (shell scripts, npm, git, node) uses `add_tool`".
    # scripts/tree-sitter-freshness.sh is pure shell (sha256sum/shasum/stat/
    # find/touch via scripts/lib.sh) — no cargo, no reify binary — so it is a
    # TOOL line and genuinely wants the scrub, exactly like its neighbour
    # ./scripts/tree-sitter-generate.sh.
    #
    # WHY THIS EXISTS IN ADDITION TO tests/infra/test_verify_ld_library_path_scope.sh:
    # that guard ENUMERATES plain-`add` call sites in verify.sh SOURCE and accepts
    # EITHER add_tool() OR a trailing `# ld-ok: <reason>` marker. A future edit
    # could satisfy it by bolting on a marker while silently dropping the scrub.
    # This test pins the SCRUB ITSELF, on emitted plan text, and it is routed from
    # this task's own artifacts (scripts/tree-sitter-freshness.sh ->
    # test_tree_sitter_pipeline.sh, see the infra-test map), so it also fires on a
    # task-scope verify that touches only the freshness script.
    #
    # Asserted on captured plan TEXT, never on verify.sh source text.
    local verify="$REPO_ROOT/scripts/verify.sh"
    assert_file_exists "$verify" || return 1

    # The literal head every add_tool() line carries. Spelled out here rather
    # than sourced from verify.sh so this file is an INDEPENDENT oracle. Note
    # the `${VAR-}` form is matched LITERALLY: _LD_SCRUB is single-quoted in
    # verify.sh precisely so the variable NAME, not a host-specific value, lands
    # in the plan and --print-plan stays a hermetic, host-independent oracle.
    local scrub='export LD_LIBRARY_PATH="${REIFY_AMBIENT_LD_LIBRARY_PATH-}"; '

    local action plan cmds line stripped
    local n_ensure n_check n_control
    for action in "all --profile debug --scope all --include-infra" \
                  "test --profile both --scope all --include-infra" \
                  "lint --scope all --include-infra" \
                  "typecheck --scope all"; do
        # Retrying, completeness-guarded capture — same rationale/pattern as
        # test_verify_plan_brackets_the_cargo_wave_with_freshness. $action word-splits
        # inside the inner bash -c (its unquoted $2), so no outer SC2086 exposure.
        capture_print_plan plan "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
            bash -c 'exec bash "$1" $2 --print-plan 2>/dev/null' _ "$verify" "$action" || true
        if ! plan_capture_complete "$plan"; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' --print-plan capture truncated after retries"
            return 1
        fi
        # Reason over the COMMANDS BLOCK only — the environment preamble carries
        # commented-out lines that are not plan leaves.
        cmds="${plan#*# --- commands}"

        n_ensure=0
        n_check=0
        n_control=0
        # Here-string, not a pipe: the loop must run in THIS shell or the counters
        # below are lost to a subshell. Fork-free line walking for the same reason
        # plan_capture_lib.sh is (an EINTR surface can flip an assertion under load).
        while IFS= read -r line; do
            case "$line" in
                *"./scripts/tree-sitter-freshness.sh ensure"*) n_ensure=$(( n_ensure + 1 )) ;;
                *"./scripts/tree-sitter-freshness.sh check"*)  n_check=$(( n_check + 1 )) ;;
                # Control: an ESTABLISHED add_tool() site, one line above the first
                # freshness leaf. Asserting the scrub on IT proves `$scrub` still
                # matches what verify.sh actually emits, so a drift in _LD_SCRUB's
                # spelling reports as "the literal moved" rather than as a false
                # accusation against the freshness leaves.
                *"./scripts/tree-sitter-generate.sh"*)
                    n_control=$(( n_control + 1 ))
                    stripped="${line#"$scrub"}"
                    if [[ "$stripped" == "$line" ]]; then
                        echo ""
                        echo "  ASSERTION FAILED: the CONTROL line — an established add_tool() site —"
                        echo "  does not carry the scrub literal this test matches on:"
                        echo "  |$line"
                        echo "  |$scrub  <- expected prefix"
                        echo "  verify.sh's _LD_SCRUB has changed shape; update the literal in this"
                        echo "  test rather than reading the freshness assertions below as real."
                        return 1
                    fi
                    continue
                    ;;
                *) continue ;;
            esac
            stripped="${line#"$scrub"}"
            if [[ "$stripped" == "$line" ]]; then
                echo ""
                echo "  ASSERTION FAILED: verify.sh '$action' emits a tree-sitter-freshness leaf"
                echo "  that is NOT LD-scrubbed — it was added with plain add() instead of add_tool():"
                echo "  |$line"
                echo "  Expected the line to begin with the literal:"
                echo "  |$scrub"
                echo "  scripts/tree-sitter-freshness.sh is pure shell and never reaches cargo, so"
                echo "  /opt/reify-deps/lib (a conda prefix that outranks DT_RUNPATH) would be"
                echo "  substituted underneath sha256sum/stat/find/touch. A '# ld-ok:' marker does"
                echo "  NOT satisfy this test — the scrub itself is the property under assertion."
                return 1
            fi
        done <<< "$cmds"

        # NON-VACUITY: without this, a plan carrying zero freshness leaves — or a
        # renamed script — sails through the loop above having asserted nothing.
        if [ "$n_ensure" -eq 0 ] || [ "$n_check" -eq 0 ]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' plan has no freshness leaf to assert on"
            echo "  (matched 'ensure' lines: $n_ensure, 'check' lines: $n_check) — the scrub"
            echo "  assertion above would be vacuous. Both leaves are required on every"
            echo "  RUN_RUST plan; see test_verify_plan_brackets_the_cargo_wave_with_freshness."
            return 1
        fi
        if [ "$n_control" -eq 0 ]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' plan has no './scripts/tree-sitter-generate.sh'"
            echo "  leaf to use as the scrub-literal control, so a drift in verify.sh's _LD_SCRUB"
            echo "  spelling would be indistinguishable from a genuinely unscrubbed freshness leaf."
            return 1
        fi
    done
}

test_verify_plan_brackets_the_cargo_wave_with_freshness() {
    # The guard is only worth anything if the gate RUNS it, and runs it in the
    # right place: `ensure` BEFORE the first cargo leaf, since a force applied
    # after the compile repairs nothing (cargo has already linked the stale
    # archive), and `check` after the cargo wave. The generate leaf must still
    # be present for the `tree-sitter parse` CLI consumers, but its position
    # relative to freshness no longer matters: the fingerprint covers tracked
    # files only (#9896). Asserted on the emitted plan, not on verify.sh source
    # text.
    local verify="$REPO_ROOT/scripts/verify.sh"
    assert_file_exists "$verify" || return 1

    local action plan cmds i_gen i_fresh i_cargo
    for action in "all --profile debug --scope all --include-infra" \
                  "test --profile both --scope all --include-infra" \
                  "lint --scope all --include-infra" \
                  "typecheck --scope all"; do
        # Retrying, completeness-guarded capture — same rationale/pattern as
        # test_orchestrator_includes_generation. $action word-splits into flags
        # inside the inner bash -c (its unquoted $2), so no outer SC2086 exposure.
        capture_print_plan plan "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
            bash -c 'exec bash "$1" $2 --print-plan 2>/dev/null' _ "$verify" "$action" || true
        if ! plan_capture_complete "$plan"; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' --print-plan capture truncated after retries"
            return 1
        fi

        # Presence checks reason over the COMMANDS BLOCK only: the environment
        # preamble carries `# . $HOME/.cargo/env`, which is not a cargo leaf.
        # Ordering is read as plan_step_index step indices, which never count a
        # line above the commands marker or a comment line.
        cmds="${plan#*# --- commands}"

        if [[ "$cmds" != *"tree-sitter-freshness.sh"* ]]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' plan has no tree-sitter-freshness leaf"
            return 1
        fi
        # `ensure` (self-healing), not bare and not `check` (hard-fail): the merge
        # gate must repair a repairable condition rather than refuse to run.
        if [[ "$cmds" != *"./scripts/tree-sitter-freshness.sh ensure"* ]]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' freshness leaf is not invoked in 'ensure' mode"
            return 1
        fi

        i_gen=$(plan_step_index "$plan" 'tree-sitter-generate')
        i_fresh=$(plan_step_index "$plan" 'tree-sitter-freshness')
        i_cargo=$(plan_step_index "$plan" 'cargo ')
        if [ "$i_gen" -lt 0 ]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' plan has no tree-sitter-generate leaf"
            return 1
        fi
        if [ "$i_cargo" -lt 0 ]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' plan has no cargo leaf to order against"
            return 1
        fi
        if [ "$i_fresh" -ge "$i_cargo" ]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' runs freshness AFTER the first cargo leaf"
            echo "  (freshness step $i_fresh, first cargo step $i_cargo) —"
            echo "  a force applied after the compile repairs nothing."
            return 1
        fi

        # The POST-CONDITION leaf (#5629 review round 2). `ensure` only ATTEMPTS
        # the repair: it bumps mtimes and trusts cargo to act on them, and never
        # fails for a condition it believes it fixed. So a plan carrying `ensure`
        # alone has no evidence the rebuild actually happened — if the force
        # failed to trigger one, the gate goes green having linked an archive it
        # never compiled. `check` after the cargo wave is what turns the attempt
        # into an assertion.
        #
        # Required on EVERY RUN_RUST plan, action=test included (#5629 amendment
        # pass). The earlier carve-out excused action=test on the grounds that it
        # has no compile leaf before this pole — but the leaf is emitted AFTER
        # add_test_passes, and on an action=test plan add_test_passes emits
        # `cargo nextest run --workspace`, which compiles the parser. So the
        # test-only tier forced a rebuild via `ensure` and then asserted nothing,
        # carrying the whole one-level-up false GREEN this leaf exists to close.
        # The ORDERING arm is what makes the pre-build hard-fail concern moot:
        # wherever the leaf exists it must come after EVERY cargo leaf.
        local i_check i_after
        i_check=$(plan_step_index "$plan" 'tree-sitter-freshness\.sh check')
        if [ "$i_check" -lt 0 ]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' has no post-cargo"
            echo "  './scripts/tree-sitter-freshness.sh check' leaf — the plan only ATTEMPTS"
            echo "  the repair and never asserts the archive cargo linked is fresh."
            return 1
        fi
        # Against the LAST cargo leaf, not the first (#5629 review round 3).
        # The first-cargo form passes for a `check` emitted right after the
        # clippy wave — but clippy compiles into a different fingerprint dir
        # than the debug/release nextest builds that follow, so such a leaf
        # attests an archive no test binary ever links while the archives that
        # ARE linked go unexamined. That is the same false GREEN one level up.
        # "After every cargo leaf" is "no cargo step at or after the check".
        i_after=$(plan_step_index "$plan" 'cargo ' "$i_check")
        if [ "$i_after" -ne -1 ]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' runs the freshness CHECK leaf at"
            echo "  step $i_check, before cargo step $i_after (not the LAST cargo leaf)."
            echo "  A cargo leaf that compiles the parser runs after the assertion, so the"
            echo "  archive actually linked is never attested — and an assertion placed"
            echo "  before the build would also hard-fail the very staleness 'ensure' had"
            echo "  just queued a repair for."
            return 1
        fi
        if [ "$i_check" -le "$i_cargo" ]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' runs the freshness CHECK leaf at"
            echo "  step $i_check, before/at the first cargo leaf (step $i_cargo)."
            echo "  A post-condition asserted before the build proves nothing, and would"
            echo "  hard-fail the very staleness 'ensure' had just queued a repair for."
            return 1
        fi
        # ...and it must be a DIFFERENT leaf from the ensure one, not a rename.
        if [ "$i_check" -le "$i_fresh" ]; then
            echo ""
            echo "  ASSERTION FAILED: verify.sh '$action' emits 'check' at or before the"
            echo "  'ensure' leaf — the pre-build repair and the post-build assertion are"
            echo "  both required, in that order."
            return 1
        fi
    done

    # Negative: a docs-only scope classifies RUN_RUST=0 and must keep ZERO
    # command leaves — the freshness leaf has to be RUN_RUST-guarded exactly as
    # the generate leaf is, or every docs-only landing grows a command.
    #
    # NON-VACUITY IS ASSERTED FIRST (#5629 review round 4). This arm used to
    # stage with `git add ... || true` and then assert nothing about the index.
    # MEASURED with the same fixture and NOTHING staged, the scope decision's
    # RUN_RUST, RUN_GUI and RUN_OCCT_GATE fields all read 0 and the plan carries
    # `# (no commands — nothing to verify for this action/scope)` with ZERO
    # `tree-sitter-freshness` matches — so an EMPTY index satisfies BOTH
    # assertions below, and the RUN_RUST guarding of the two freshness leaves
    # could be completely broken while this arm stayed green. A fixture that
    # cannot stage is a broken fixture, not a passing test: the staging failure
    # is fatal now, and the index is inspected before the plan is reasoned about.
    local fix add_out staged
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_verify_fixture "$fix" || return 1
    add_out=$(mktemp)
    CLEANUP_ACTIONS+=("rm -f '$add_out'")
    printf 'docs\n' > "$fix/docs/note.md"
    if ! git -C "$fix" add docs/note.md >"$add_out" 2>&1; then
        echo ""
        echo "  ASSERTION FAILED: could not stage docs/note.md in the fixture ($fix)"
        echo "  --- git add output ---"; cat "$add_out"; echo "  --- end output ---"
        return 1
    fi
    staged=$(git -C "$fix" diff --cached --name-only)
    if [[ "$staged" != *"docs/note.md"* ]]; then
        echo ""
        echo "  ASSERTION FAILED: the fixture index does not contain docs/note.md, so this"
        echo "  arm would be asserting on a plan classified from an EMPTY staged set —"
        echo "  which yields RUN_RUST=0 and no commands whatever the guard does."
        echo "  --- staged ---"; printf '%s\n' "$staged"
        return 1
    fi
    capture_print_plan plan "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        bash -c 'cd "$1" && exec bash scripts/verify.sh all --profile debug --scope staged --include-infra --print-plan 2>/dev/null' \
        _ "$fix" || true
    if ! plan_capture_complete "$plan"; then
        echo ""
        echo "  ASSERTION FAILED: docs-only --print-plan capture truncated after retries"
        return 1
    fi
    if [ "$(plan_header_field "$plan" scope RUN_RUST)" != 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: docs-only fixture did not classify RUN_RUST=0 — negative arm is void"
        echo "$plan"
        return 1
    fi
    cmds="${plan#*# --- commands}"
    if [[ "$cmds" == *"tree-sitter-freshness"* ]]; then
        echo ""
        echo "  ASSERTION FAILED: docs-only (RUN_RUST=0) plan contains the freshness leaf"
        echo "  — it must be guarded on RUN_RUST like tree-sitter-generate is."
        return 1
    fi

    # POSITIVE CONTROL — the same fixture, one variable changed: a Rust file is
    # added to the index. Without it the negative arm above can still pass for
    # the trivial reason that nothing was classified at all; with it, this
    # fixture is PROVEN to emit both freshness leaves the moment RUN_RUST=1, so
    # the RUN_RUST=0 result is the guard working rather than the classifier
    # idling. Staged AFTER the docs-only arm has been asserted, so the two index
    # states cannot mask each other. mk_verify_fixture itself needs no change —
    # only the mkdir -p is new — and the capture reuses capture_print_plan /
    # plan_capture_complete exactly as the first one does, inheriting the same
    # retry-on-truncation guarantee.
    mkdir -p "$fix/crates/probe/src"
    printf 'pub fn probe() -> u8 {\n    0\n}\n' > "$fix/crates/probe/src/lib.rs"
    if ! git -C "$fix" add crates/probe/src/lib.rs >"$add_out" 2>&1; then
        echo ""
        echo "  ASSERTION FAILED: could not stage crates/probe/src/lib.rs in the fixture ($fix)"
        echo "  --- git add output ---"; cat "$add_out"; echo "  --- end output ---"
        return 1
    fi
    staged=$(git -C "$fix" diff --cached --name-only)
    if [[ "$staged" != *"crates/probe/src/lib.rs"* ]]; then
        echo ""
        echo "  ASSERTION FAILED: the fixture index does not contain crates/probe/src/lib.rs,"
        echo "  so the positive control cannot classify RUN_RUST=1 and proves nothing."
        echo "  --- staged ---"; printf '%s\n' "$staged"
        return 1
    fi
    capture_print_plan plan "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        bash -c 'cd "$1" && exec bash scripts/verify.sh all --profile debug --scope staged --include-infra --print-plan 2>/dev/null' \
        _ "$fix" || true
    if ! plan_capture_complete "$plan"; then
        echo ""
        echo "  ASSERTION FAILED: positive-control --print-plan capture truncated after retries"
        return 1
    fi
    if [ "$(plan_header_field "$plan" scope RUN_RUST)" != 1 ]; then
        echo ""
        echo "  ASSERTION FAILED: staging a Rust file did not classify RUN_RUST=1, so the"
        echo "  negative arm above is not evidence of anything — this fixture never"
        echo "  reaches the state the freshness leaves are emitted in."
        echo "$plan"
        return 1
    fi
    cmds="${plan#*# --- commands}"
    if [[ "$cmds" != *"./scripts/tree-sitter-freshness.sh ensure"* ]]; then
        echo ""
        echo "  ASSERTION FAILED: RUN_RUST=1 staged-scope plan has no"
        echo "  './scripts/tree-sitter-freshness.sh ensure' leaf — a Rust change would be"
        echo "  verified without the stale-archive repair the docs-only arm excuses."
        echo "$cmds"
        return 1
    fi
    if [[ "$cmds" != *"./scripts/tree-sitter-freshness.sh check"* ]]; then
        echo ""
        echo "  ASSERTION FAILED: RUN_RUST=1 staged-scope plan has no"
        echo "  './scripts/tree-sitter-freshness.sh check' leaf — the repair would be"
        echo "  attempted and never asserted."
        echo "$cmds"
        return 1
    fi
}

# ts_routing_map_has_row <map> <artifact> <member>
#
# <map> holds a row routing <artifact> to <member>, parsed with
# scripts/reify_verify/selection.py::select_infra's OWN shape — the same
# comment/blank filter and the same two-field split — so a row the selector would
# not parse (commented out, or with the fields transposed) does not count.
ts_routing_map_has_row() {
    local map="$1" artifact="$2" want="$3" _line _a _g
    while IFS= read -r _line; do
        read -r _a _g <<< "$_line"
        [ -n "$_a" ] || continue
        [ -n "$_g" ] || continue
        if [ "$_a" = "$artifact" ] && [ "$_g" = "$want" ]; then
            return 0
        fi
    done < <(grep -v '^\s*#' "$map" | grep -v '^\s*$')
    return 1
}

test_each_tree_sitter_artifact_routes_to_its_members() {
    # A guard nothing selects is dead on arrival.
    # scripts/reify_verify/selection.py::select_infra matches the changed-file
    # list against the LEFT column of scripts/verify-pipeline-infra-tests.txt by
    # EXACT path and selects the right column. Without a row per artifact and
    # member, a task-scope verify of an edit to that artifact never runs the
    # member that exercises it.
    local map="$REPO_ROOT/scripts/verify-pipeline-infra-tests.txt"
    assert_file_exists "$map" || return 1

    # <artifact> <member>: every member with a case that exercises the artifact.
    # build_support.rs holds the generation and attestation predicates that
    # build.rs include!s, so an edit to it alone must route too.
    local routes
    routes=$(cat <<'ROUTES'
tree-sitter-reify/build.rs tests/infra/test_tree_sitter_build_rs.sh
tree-sitter-reify/build_support.rs tests/infra/test_tree_sitter_build_rs.sh
tree-sitter-reify/src/scanner.c tests/infra/test_tree_sitter_freshness.sh
scripts/tree-sitter-generate.sh tests/infra/test_tree_sitter_generate_stamp.sh
scripts/tree-sitter-freshness.sh tests/infra/test_tree_sitter_pipeline.sh
scripts/tree-sitter-freshness.sh tests/infra/test_tree_sitter_freshness.sh
scripts/tree-sitter-freshness.sh tests/infra/test_tree_sitter_build_rs.sh
ROUTES
)
    # <artifact> <member> pairs that must NOT route: no case of the member
    # exercises the artifact, so the row would buy a task-scope verify a member
    # run that proves nothing about the edit.
    local unrouted
    unrouted=$(cat <<'ROUTES'
tree-sitter-reify/build.rs tests/infra/test_tree_sitter_pipeline.sh
tree-sitter-reify/build_support.rs tests/infra/test_tree_sitter_pipeline.sh
tree-sitter-reify/src/scanner.c tests/infra/test_tree_sitter_pipeline.sh
ROUTES
)
    local artifact want rc=0
    while read -r artifact want; do
        # A row that points at a path which no longer exists is a silently
        # disabled route: select_infra compares against real changed files, so a
        # rename orphans the row with no other signal.
        if [ ! -f "$REPO_ROOT/$artifact" ]; then
            echo ""
            echo "  ASSERTION FAILED: routed artifact does not exist on disk: $artifact"
            rc=1
            continue
        fi
        if ! ts_routing_map_has_row "$map" "$artifact" "$want"; then
            echo ""
            echo "  ASSERTION FAILED: no parseable row '$artifact -> $want' in"
            echo "  scripts/verify-pipeline-infra-tests.txt — a scoped edit to"
            echo "  $artifact would not run $want."
            rc=1
        fi
    done <<< "$routes"
    while read -r artifact want; do
        if ts_routing_map_has_row "$map" "$artifact" "$want"; then
            echo ""
            echo "  ASSERTION FAILED: scripts/verify-pipeline-infra-tests.txt routes"
            echo "  '$artifact -> $want', though no case of $want exercises $artifact."
            rc=1
        fi
    done <<< "$unrouted"
    return "$rc"
}


test_verify_fixture_helper_allocates_no_temp_of_its_own() {
    # The same contract as test_tree_sitter_generate_stamp.sh's
    # test_generate_fixture_helper_allocates_no_temp_of_its_own,
    # for the verify fixture. Its dir must also come out a git repo with docs/:
    # the cases that stage files into it need both.
    local target
    target=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$target'")

    ts_assert_fills_only_given_dir "$target" mk_verify_fixture "$target" || return 1
    assert_file_exists "$target/scripts/verify.sh" || return 1
    if [ ! -d "$target/docs" ]; then
        echo ""
        echo "  ASSERTION FAILED: the fixture has no docs/ directory: $target"
        return 1
    fi
    assert_cmd_success "the fixture is a git repo" \
        git -C "$target" rev-parse --git-dir || return 1
}

# --- Main ---
run_tests "$@"
