#!/usr/bin/env bash
#
# Tree-sitter Pipeline Infrastructure Tests
#
# Validates the tree-sitter parser pipeline:
#   1. build.rs generation into $OUT_DIR/src (#9896) — on a hermetic fixture
#      crate running the real build.rs/build_support.rs, CLI and cargo: what it
#      writes, reads and watches, that damage to OUT_DIR or a grammar/CLI
#      change regenerates, and that nothing in tree-sitter-reify/src reruns or
#      feeds the build.
#   2. scripts/tree-sitter-freshness.sh — the out-of-build attestation of
#      grammar.js and src/scanner.c, its check/ensure verdicts and its verify.sh
#      placement around the cargo wave.
#   3. scripts/tree-sitter-generate.sh — positive and negative tests for the
#      script that writes tree-sitter-reify/src for the `tree-sitter parse` CLI.
#   4. Infrastructure checks — .gitignore, git tracking, orchestrator config,
#      hooks, routing, and install guidance.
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

# cargo_inputs_lib.sh — cargo_inputs_fetch, for ts_require_cargo_inputs below. The
# mk_ts_build_fixture crates build --offline with `cc = "1"` and no Cargo.lock, so
# they resolve against CARGO_HOME. It defines no `test_` name, so run_tests'
# discovery is unaffected. Rationale: tests/infra/README.md, "Cargo registry
# inputs: a verdict never depends on the cache".
[ -f "$SCRIPT_DIR/cargo_inputs_lib.sh" ] || { echo "ERROR: cargo_inputs_lib.sh not found at $SCRIPT_DIR/cargo_inputs_lib.sh"; exit 1; }
source "$SCRIPT_DIR/cargo_inputs_lib.sh"

# TS_INFRA_RC — "no verdict" at every layer of this suite: run_guarded_cargo_check
# returns it, each case propagates it, run_tests and ts_require_cargo_inputs exit
# with it. EX_TEMPFAIL, neither PASS nor FAIL: tests/infra/README.md, "Cargo
# registry inputs: a verdict never depends on the cache".
TS_INFRA_RC=75

# ts_require_cargo_inputs — put the workspace's locked inputs for this host in
# CARGO_HOME before the first test. The workspace's Cargo.lock pins the cc the
# fixture crates then resolve offline. Ends the suite itself: exit TS_INFRA_RC with
# the INFRASTRUCTURE verdict when the registry cannot be reached, exit 1 when the
# fetch refuses for any other reason. The verdict line is test_helpers.sh's
# test_summary_infra_unavailable shape; this suite cannot source that file, because
# run_tests would discover its test_summary* functions as cases.
ts_require_cargo_inputs() {
    local host rc=0
    host=$(rustc -vV 2>/dev/null | sed -n 's/^host: //p') || host=""
    if [ -z "$host" ]; then
        echo "  ASSERTION FAILED: could not read the host triple from rustc -vV"
        exit 1
    fi
    cargo_inputs_fetch --target "$host" --manifest-path "$REPO_ROOT/Cargo.toml" || rc=$?
    case "$rc" in
        0) ;;
        "$CARGO_INPUTS_UNAVAILABLE_RC")
            echo "INFRASTRUCTURE: the registry holds the workspace's locked inputs for $host (cargo fetch --locked) — no test ran (exit $TS_INFRA_RC, EX_TEMPFAIL: neither PASS nor FAIL)"
            exit "$TS_INFRA_RC"
            ;;
        *)
            echo "  ASSERTION FAILED: cargo fetch --locked --target $host --manifest-path $REPO_ROOT/Cargo.toml refused (rc $rc): a defect in the tree"
            exit 1
            ;;
    esac
}
ts_require_cargo_inputs

TS_DIR="$REPO_ROOT/tree-sitter-reify"

# The out-of-build freshness guard (task #5629 / esc-5392-1).  A build script that
# cargo has DECLINED to re-run cannot repair itself, so the staleness check and the
# rebuild force must both live outside build.rs, in a plan leaf verify.sh runs
# before any cargo leaf.
FRESHNESS_SCRIPT="$REPO_ROOT/scripts/tree-sitter-freshness.sh"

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

require_tree_sitter_cli() {
    # Usage: require_tree_sitter_cli || return 0
    # SKIPs (not fails) when the tree-sitter CLI is not on PATH. The CLI is
    # an optional dev dependency (cargo install tree-sitter-cli); tests that
    # need to invoke it directly must degrade gracefully rather than report
    # a false FAIL for an environment gap. Shared by every test that runs the
    # CLI, directly or through a build script.
    if ! command -v tree-sitter >/dev/null 2>&1; then
        echo "  SKIP: tree-sitter CLI not on PATH (install via: cargo install tree-sitter-cli)"
        return 1
    fi
}

# --- Guard Helper ---
# run_guarded_cargo_check <out_file> <cmd...>
# Runs <cmd...>, capturing combined stdout+stderr to <out_file>.
# Returns a code safe under `set -euo pipefail`:
#   0            — success     (caller continues to parser.c existence checks)
#   1            — hard fail   (diagnostic already printed; caller returns 1)
#   TS_INFRA_RC  — <cmd...> was killed by its timeout (exit 124): no verdict.
#                  Callers propagate it (`return "$TS_INFRA_RC"`) and run_tests ends
#                  the suite with it; mapping it to a pass would claim a verdict
#                  nothing reached.
#
# A killed build proves nothing about the code under test, so it is neither a SKIP
# (a vacuous pass) nor a FAIL: a cold sccache or target dir, or a wait on the
# build-directory lock, can push it past its bound (tests/infra/README.md, "Cargo
# registry inputs: a verdict never depends on the cache"). The guard gives the
# verdict itself, whole on stderr, so a caller that discards only the stdout chatter
# of the FAIL it expects still shows it: the column-0 marker, a line naming the
# command, and the tail of its output behind "  | ", so a lock wait can be told from
# a hang.
#
# Uses `|| rc=$?` to capture cmd's GENUINE exit code, shielding it from
# `set -e` (the established codebase idiom; see test_portable_timeout.sh:212).
#
# Any other non-zero exit, a cargo resolver or registry diagnostic included, is a
# FAIL for every caller: the real-workspace checks have a committed Cargo.lock, and
# the mk_ts_build_fixture crates resolve against the inputs ts_require_cargo_inputs
# fetched before any test ran (#10001; tests/infra/README.md, "Cargo registry
# inputs: a verdict never depends on the cache").
run_guarded_cargo_check() {
    local out_file="$1"; shift
    local rc=0
    "$@" >"$out_file" 2>&1 || rc=$?
    if [ "$rc" -eq 0 ]; then
        return 0
    elif [ "$rc" -eq 124 ]; then
        {
            echo ""   # ends the case's still-open `RUN  name ... ` line: the marker is column 0
            echo "@@REIFY_INFRA_UNAVAILABLE@@ kind=cargo_timeout rc=124 cmd=$*"
            echo "  INFRA: $* timed out (exit 124): no verdict"
            tail -n 20 "$out_file" | sed 's/^/  | /'
        } >&2
        return "$TS_INFRA_RC"
    else
        echo ""
        echo "  ASSERTION FAILED: cargo check failed (exit $rc)"
        echo "  --- captured output ---"
        cat "$out_file"
        echo "  --- end output ---"
        return 1
    fi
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

# run_ts_freshness <mode> <target_dir> [ts_dir]
# Sets TS_FRESHNESS_OUT (combined stdout+stderr) and TS_FRESHNESS_RC.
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

# ts_masked_path_dir <dir> <name-to-mask>
#
# Fill the empty <dir>, which the caller created and registered for cleanup,
# with symlinks to every executable currently resolvable on PATH EXCEPT
# <name-to-mask>, so `PATH=<dir>` reproduces this host minus exactly one binary.
# PATH dirs are walked in order and the first occurrence of a basename wins
# (`[ -e "$shim/$b" ] && continue`), so resolution order is preserved exactly.
#
# MASKING BY OMISSION, NOT BY SHADOWING — load-bearing. The obvious shim
# (a `sha256sum` stub that exits 1, placed first on PATH) drives a DIFFERENT
# code path than the one under test: build.rs's `try_hasher` maps ENOENT to
# `Ok(None)` — "not on this host, fall through to the next binary" — but a
# present-but-failing binary to `Err(())` — "transient, retry". A stub
# therefore exercises the retry loop and never reaches the shasum fallback.
# Only genuine absence does.
#
# PRIOR ART: the symlink-farm recipe of the former nextest_absent_lib.sh
# (task 5602, lifted from task 5599; removed by #11182), whose header recorded
# the measured trap this helper must not re-step in — the naive
# `PATH="$STUB:/usr/bin:/bin"` recipe strips unrelated toolchain wholesale (the
# tree-sitter CLI lives in the cargo bin dir) and cost that task 5 spurious
# FAILs. The PATTERN is reused here: this helper masks an arbitrary named
# binary while the real cargo, rustup toolchain and cc keep functioning.
#
# Deliberately NOT named test_* (see the block header above).
ts_masked_path_dir() {
    local shim="${1:-}" mask="${2:-}"
    if [ -z "$shim" ] || [ -z "$mask" ]; then
        echo "  ts_masked_path_dir: usage: ts_masked_path_dir <dir> <name-to-mask>" >&2
        return 1
    fi

    local -a dirs=()
    IFS=':' read -r -a dirs <<< "$PATH"
    local d f b
    local had_nullglob=0
    shopt -q nullglob && had_nullglob=1
    shopt -s nullglob
    for d in "${dirs[@]}"; do
        # An empty PATH element means "the current directory" — deliberately not
        # mirrored: the shim must reproduce the TOOLCHAIN, not the cwd.
        [ -n "$d" ] || continue
        [ -d "$d" ] || continue
        for f in "$d"/*; do
            b="${f##*/}"
            [ "$b" = "$mask" ] && continue
            [ -d "$f" ] && continue
            [ -x "$f" ] || continue
            # First-wins: preserve the real PATH's resolution order.
            [ -e "$shim/$b" ] && continue
            ln -s "$f" "$shim/$b" 2>/dev/null || true
        done
    done
    [ "$had_nullglob" -eq 1 ] || shopt -u nullglob
    return 0
}

# mk_ts_generate_fixture <dir>
#
# Fill the empty <dir>, which the caller created and registered for cleanup,
# with a copy of scripts/ and a minimal tree-sitter-reify/, so the REAL
# scripts/tree-sitter-generate.sh can be driven end to end without ever mutating
# the lane's own tree. The script resolves its target as
# "$SCRIPT_DIR/../tree-sitter-reify", so the two must be copied together.
#
# Only grammar.js and package.json are copied in: `tree-sitter generate` needs
# nothing else, and everything under src/ is an OUTPUT this fixture exists to
# observe.
mk_ts_generate_fixture() {
    local dir="$1"
    cp -r "$REPO_ROOT/scripts" "$dir/scripts" || return 1
    mkdir -p "$dir/tree-sitter-reify/src" || return 1
    cp "$TS_DIR/grammar.js" "$dir/tree-sitter-reify/grammar.js" || return 1
    if [ -f "$TS_DIR/package.json" ]; then
        cp "$TS_DIR/package.json" "$dir/tree-sitter-reify/" || return 1
    fi
}

# ts_generate_outputs_stamp <fixture-root> — path to the new sibling stamp.
ts_generate_outputs_stamp() {
    printf '%s' "$1/tree-sitter-reify/src/.generated_outputs.stamp"
}

# ts_generate_grammar_stamp <fixture-root> — path to the grammar-hash stamp.
ts_generate_grammar_stamp() {
    printf '%s' "$1/tree-sitter-reify/src/.grammar_hash.stamp"
}

# ts_assert_outputs_manifest_matches_disk <src-dir>
#
# This suite's adapter onto `ts_outputs_manifest_check` — the ONE test-side
# verifier for `.generated_outputs.stamp`, which lives in
# tests/infra/ts_outputs_manifest_lib.sh so that scripts/test_tree_sitter_generate.sh
# checks the shell-written manifest with the very same code this suite checks the
# build.rs-written one with. (See that file's header for why one verifier over
# two writers is the point.)
#
# The adapter is the tri-state translation: a host with no hasher cannot verify
# anything, and must SKIP rather than report a defect in the pipeline.
#
# Deliberately NOT named test_* — run_tests discovers cases by matching 'test_'
# against the whole `declare -F` line, so any helper carrying that substring
# would be executed as a test case.
ts_assert_outputs_manifest_matches_disk() {
    local rc=0
    ts_outputs_manifest_check "$1" || rc=$?
    case "$rc" in
        0|2) return 0 ;;   # 2 = no hasher; the SKIP line is already printed
        *)   return 1 ;;
    esac
}

# mk_ts_build_fixture <dir> <grammar-variant-file>
#
# Write into the empty <dir> a STANDALONE cargo crate that runs the REAL
# build.rs and build_support.rs against a tiny throwaway grammar, so a genuine
# `cargo build` can be driven end to end without touching the lane's tree or
# paying 5.8 MB of parser.c compilation. The caller creates <dir> and registers
# its cleanup: a CLEANUP_ACTIONS entry added inside `$(...)` is lost with the
# subshell, which leaked every fixture and its target/.
#
# The grammar is deliberately NOT reify's. What is under test is build.rs's
# generation and staleness logic, which is grammar-agnostic, and a two-rule
# grammar compiles in about a second where reify's takes a minute per build.
# The real build.rs, the real build_support.rs, the real tree-sitter CLI, real
# cargo and real mtimes are all in play; only the grammar's SIZE changes.
#
# Detached from any parent workspace via an empty [workspace] table, and built
# --offline against the inputs ts_require_cargo_inputs fetched at the top of this
# file (cc, and the libc reify-exec-lookup needs, are both in the workspace's
# Cargo.lock). The real build.rs calls reify-exec-lookup, so the fixture
# build-depends on this checkout's copy by path.
mk_ts_build_fixture() {
    local dir="$1" variant="$2"
    mkdir -p "$dir/src" || return 1
    cp "$TS_DIR/build.rs" "$dir/build.rs" || return 1
    cp "$TS_DIR/build_support.rs" "$dir/build_support.rs" || return 1
    cp "$variant" "$dir/grammar.js" || return 1
    # The fixture grammar declares no externals, so parser.c references no
    # scanner symbols. The scanner carries the real one's include line, so where
    # that quote include resolves is part of what a build exercises.
    printf '#include "tree_sitter/parser.h"\n' > "$dir/src/scanner.c" || return 1
    printf '//! tree-sitter build-pipeline fixture crate.\n' > "$dir/src/lib.rs" || return 1
    cat > "$dir/Cargo.toml" <<TOML
[package]
name = "tree-sitter-reify"
version = "0.0.0"
edition = "2021"
build = "build.rs"

[build-dependencies]
cc = "1"
reify-exec-lookup = { path = "$REPO_ROOT/crates/reify-exec-lookup" }

[workspace]
TOML
}

# ts_reference_parser <grammar-file> <dir>
#
# Generate <grammar-file> into <dir>/src with the real CLI, invoked as build.rs
# invokes it, so <dir>/src/parser.c holds the bytes a build of that grammar
# compiles. Never runs inside a fixture, so it cannot repair anything under
# test.
ts_reference_parser() {
    cp "$1" "$2/grammar.js" || return 1
    if ! ( cd "$2" && tree-sitter generate grammar.js --abi 14 -o "$2/src" ) >/dev/null 2>&1; then
        echo ""
        echo "  ASSERTION FAILED: tree-sitter generate failed on $1"
        return 1
    fi
}

# ts_cargo_build_fixture <fixture> <out_file>
#
# One offline `cargo build` of a mk_ts_build_fixture crate, through
# run_guarded_cargo_check's codes: 0 built, 1 failed (diagnostic printed),
# TS_INFRA_RC timed out (verdict printed). Callers propagate TS_INFRA_RC.
# CARGO_TARGET_DIR is pinned to <fixture>/target, where ts_fixture_out_dir looks,
# so an ambient one can neither hide the build nor make fixtures share a target
# dir.
ts_cargo_build_fixture() {
    run_guarded_cargo_check "$2" timeout 300 \
        env CARGO_TARGET_DIR="$1/target" \
        cargo build --offline --manifest-path "$1/Cargo.toml"
}

# ts_fixture_out_dir <fixture>
#
# The fixture's build-script OUT_DIR: the one
# target/debug/build/tree-sitter-reify-*/out holding libtree_sitter_reify.a.
# Fails naming the glob unless there is exactly one.
ts_fixture_out_dir() {
    local -a found=()
    local a
    for a in "$1"/target/debug/build/tree-sitter-reify-*/out/libtree_sitter_reify.a; do
        [ -f "$a" ] && found+=("$(dirname "$a")")
    done
    if [ "${#found[@]}" -ne 1 ]; then
        echo "" >&2
        echo "  ASSERTION FAILED: expected exactly one $1/target/debug/build/tree-sitter-reify-*/out/libtree_sitter_reify.a, found ${#found[@]}" >&2
        return 1
    fi
    printf '%s' "${found[0]}"
}

# ts_fixture_marker <fixture>
#
# `stat -c %y` of the build-script run dir's `output`, which cargo rewrites each
# time it runs the script. Nanosecond precision, so two runs in one second
# still differ.
ts_fixture_marker() {
    local out
    out=$(ts_fixture_out_dir "$1") || return 1
    stat -c %y "$(dirname "$out")/output"
}

# The files scripts/tree-sitter-generate.sh's CLI path leaves in
# tree-sitter-reify/src, none of which the build may read or watch.
TS_SRC_CLI_PATH_FILES=(
    parser.c grammar.json node-types.json
    tree_sitter/alloc.h tree_sitter/array.h tree_sitter/parser.h
    .grammar_hash.stamp .generated_outputs.stamp
)

# ts_poison_src_cli_path_files <src_dir>
#
# Write every TS_SRC_CLI_PATH_FILES entry into <src_dir>, mtime now, as a line
# that fails any compile that includes it.
ts_poison_src_cli_path_files() {
    local f
    mkdir -p "$1/tree_sitter" || return 1
    for f in "${TS_SRC_CLI_PATH_FILES[@]}"; do
        printf '#error poisoned: the build read tree-sitter-reify/src\n' > "$1/$f" || return 1
    done
}

# ts_remove_src_cli_path_files <src_dir> — what the acquire's git clean does.
ts_remove_src_cli_path_files() {
    local f
    for f in "${TS_SRC_CLI_PATH_FILES[@]}"; do
        rm -f "$1/$f"
    done
    rmdir "$1/tree_sitter" 2>/dev/null || true
}

# ts_write_grammar_variant <dest> <variant: a|b>
#
# Variant B is variant A plus one additive rule, so parser.c(B) differs from
# parser.c(A) in content — which is the only way "the build restored A, not B"
# can be asserted at all. Written to a temp path, never over a tracked file.
ts_write_grammar_variant() {
    local dest="$1" which="$2"
    if [ "$which" = "a" ]; then
        cat > "$dest" <<'JS'
module.exports = grammar({
  name: 'fixture',
  rules: {
    source_file: $ => repeat($.thing),
    thing: $ => 'a',
  }
});
JS
    else
        cat > "$dest" <<'JS'
module.exports = grammar({
  name: 'fixture',
  rules: {
    source_file: $ => repeat(choice($.thing, $.other)),
    thing: $ => 'a',
    other: $ => 'b',
  }
});
JS
    fi
}

# ts_normalize_lane_mtimes <dir>
#
# Stamp every non-target/ file under <dir> to 2020-01-01, reproducing what
# scripts/seed-warm-lane.sh does to a lane (measured in _lane-26: every entry
# under tree-sitter-reify/src/ reads `Jan  1  2020`).
#
# LOAD-BEARING, not decoration. Without it the stale parser.c would carry a
# mtime of NOW — newer than .grammar_hash.stamp — and build.rs's OLD condition 4
# would have forced a regeneration, making the cases below pass for the wrong
# reason. Normalizing is what renders that heuristic inert and leaves content as
# the only signal.
ts_normalize_lane_mtimes() {
    find "$1" -path "$1/target" -prune -o -print0 \
        | xargs -0 -r touch -d '2020-01-01 00:00:00'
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

test_generate_script_exists_and_executable() {
    # Validates the generation script exists and has execute permission.
    assert_file_exists "$REPO_ROOT/scripts/tree-sitter-generate.sh" || return 1
    if [[ ! -x "$REPO_ROOT/scripts/tree-sitter-generate.sh" ]]; then
        echo ""
        echo "  ASSERTION FAILED: scripts/tree-sitter-generate.sh is not executable"
        return 1
    fi
}

test_generate_script_fails_without_grammar() {
    # Negative test: tree-sitter-generate.sh must exit non-zero when
    # grammar.js is missing, with a clear error message.
    local grammar="$TS_DIR/grammar.js"

    # The backup lives OUTSIDE the tracked source tree. grammar.js is TRACKED
    # (unlike the gitignored src/parser.c), so with an in-tree backup, while
    # this test ran `git status --short` reported BOTH ` D
    # tree-sitter-reify/grammar.js` — a tracked-file deletion — and an untracked
    # tree-sitter-reify/grammar.js.bak (`git check-ignore` exits 1 on it; the
    # .gitignore covers src/parser.c and *.o, not *.bak). The lane cleanliness
    # guards, the lane audit and scripts/land.sh all read that as a dirty worktree.
    local bakdir backup
    bakdir=$(mktemp -d) || return 1
    backup="$bakdir/grammar.js.orig"
    # Registered BEFORE the move, so an interrupt in the gap cannot leave the tree
    # with grammar.js gone and no registered restore — the previous order (move
    # first, register second) had exactly that window, and here the file at risk
    # is tracked. Restore is registered AHEAD of the `rm -rf` since cleanup
    # replays in insertion order. `mv -f` is atomic and self-consuming.
    CLEANUP_ACTIONS+=("mv -f '$backup' '$grammar'")
    CLEANUP_ACTIONS+=("rm -rf '$bakdir'")
    # `|| return 1`: set -e is disabled inside test bodies (the runner invokes them
    # as `if "$t"; then`), so an unchecked mv would fail silently and the assertion
    # below would then be checking the script against a grammar.js that is still
    # present — passing or failing for the wrong reason.
    mv "$grammar" "$backup" || return 1

    # The script should fail
    assert_cmd_fails "generate script fails without grammar.js" \
        "$REPO_ROOT/scripts/tree-sitter-generate.sh" || return 1
}

test_generate_script_succeeds_normally() {
    # Positive baseline: tree-sitter-generate.sh should succeed when
    # grammar.js is present, producing all expected output files.
    # Skip gracefully when tree-sitter CLI is not installed in this environment.
    require_tree_sitter_cli || return 0
    assert_cmd_success "generate script succeeds with grammar.js present" \
        "$REPO_ROOT/scripts/tree-sitter-generate.sh" || return 1

    # Verify expected output files exist
    assert_file_exists "$TS_DIR/src/parser.c" || return 1
    assert_file_exists "$TS_DIR/src/grammar.json" || return 1
    assert_file_exists "$TS_DIR/src/node-types.json" || return 1
}

test_gitignore_excludes_generated_files() {
    # .gitignore must list all tree-sitter generated files.
    local gitignore="$REPO_ROOT/.gitignore"
    assert_file_exists "$gitignore" || return 1

    for f in "tree-sitter-reify/src/parser.c" "tree-sitter-reify/src/grammar.json" "tree-sitter-reify/src/node-types.json"; do
        if ! grep -qF "$f" "$gitignore"; then
            echo ""
            echo "  ASSERTION FAILED: .gitignore does not contain $f"
            return 1
        fi
    done
}

test_generated_files_not_tracked() {
    # Generated files must NOT be tracked by git.
    for f in "tree-sitter-reify/src/parser.c" "tree-sitter-reify/src/grammar.json" "tree-sitter-reify/src/node-types.json"; do
        if [ -n "$(cd "$REPO_ROOT" && git ls-files "$f")" ]; then
            echo ""
            echo "  ASSERTION FAILED: $f is tracked by git (should be gitignored)"
            return 1
        fi
    done
}

test_generate_outputs_are_untracked_and_ignored() {
    # Every file the real script and CLI write under src/ must be untracked AND
    # ignored, or a generate dirties the checkout. The set is whatever a real
    # generate wrote into an empty src/, so a header a future CLI adds is covered.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1
    assert_cmd_success "generate" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1

    local src="$fix/tree-sitter-reify/src"
    local -a written=()
    local f
    while IFS= read -r f; do
        written+=("${f#"$src"/}")
    done < <(find "$src" -type f | LC_ALL=C sort)

    local saw_parser=0 saw_header=0
    for f in "${written[@]}"; do
        case "$f" in
            parser.c) saw_parser=1 ;;
            tree_sitter/*.h) saw_header=1 ;;
        esac
    done
    if [ "$saw_parser" -eq 0 ] || [ "$saw_header" -eq 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: generate wrote no parser.c or no tree_sitter/*.h, so this"
        echo "  test would be vacuous. Written: ${written[*]}"
        return 1
    fi

    local rel tracked=() unignored=()
    for f in "${written[@]}"; do
        rel="tree-sitter-reify/src/$f"
        if git -C "$REPO_ROOT" ls-files --error-unmatch -- "$rel" >/dev/null 2>&1; then
            tracked+=("$rel")
        fi
        if ! git -C "$REPO_ROOT" check-ignore -q -- "$rel"; then
            unignored+=("$rel")
        fi
    done
    if [ "${#tracked[@]}" -gt 0 ] || [ "${#unignored[@]}" -gt 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: tree-sitter generate writes files git owns, so it dirties"
        echo "  the checkout whenever the CLI's bytes differ from the committed ones."
        [ "${#tracked[@]}" -eq 0 ] || echo "  tracked:     ${tracked[*]}"
        [ "${#unignored[@]}" -eq 0 ] || echo "  not ignored: ${unignored[*]}"
        return 1
    fi
}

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

test_timeout_guard_reports_infrastructure_on_exit_124() {
    # A build killed by its timeout (exit 124) reached no verdict: the guard returns
    # TS_INFRA_RC, never a pass, and writes the cargo_timeout marker to stderr at
    # column 0. Both streams are captured, so the marker never reaches the suite's
    # own. Uses `timeout 0.1 sleep 5` as a deterministic stub for exit 124.
    local dir rc=0
    dir=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$dir'")
    run_guarded_cargo_check "$dir/build.out" timeout 0.1 sleep 5 \
        >"$dir/guard.stdout" 2>"$dir/guard.stderr" || rc=$?
    if [ "$rc" -ne "$TS_INFRA_RC" ]; then
        echo ""
        echo "  ASSERTION FAILED: expected run_guarded_cargo_check to return $TS_INFRA_RC (no verdict) on exit 124, got $rc"
        ts_print_captured "guard stdout" "$dir/guard.stdout"
        ts_print_captured "guard stderr" "$dir/guard.stderr"
        return 1
    fi
    if ! grep -q '^@@REIFY_INFRA_UNAVAILABLE@@ kind=cargo_timeout rc=124 ' "$dir/guard.stderr"; then
        echo ""
        echo "  ASSERTION FAILED: the guard returned $TS_INFRA_RC but wrote no cargo_timeout marker line to stderr"
        ts_print_captured "guard stdout" "$dir/guard.stdout"
        ts_print_captured "guard stderr" "$dir/guard.stderr"
        return 1
    fi
}

test_timeout_guard_shows_the_tail_of_a_killed_commands_output() {
    # What a killed build last said tells a wait on the build-directory lock from a
    # hang, so the guard shows it. Behind "  | ": a line of it that looks like a
    # marker must not be re-emitted at column 0, where it would pass for a verdict.
    # The guard's own marker is the only one.
    local dir
    dir=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$dir'")
    run_guarded_cargo_check "$dir/build.out" bash -c \
        'echo "Blocking waiting for file lock on build directory"; echo "@@REIFY_INFRA_UNAVAILABLE@@ kind=forged"; exit 124' \
        >"$dir/guard.stdout" 2>"$dir/guard.stderr" || true
    cat "$dir/guard.stdout" "$dir/guard.stderr" >"$dir/guard.both"
    if ! grep -qxF '  | Blocking waiting for file lock on build directory' "$dir/guard.both"; then
        echo ""
        echo "  ASSERTION FAILED: the guard did not show the killed command's output behind '  | '"
        ts_print_captured "guard output" "$dir/guard.both"
        return 1
    fi
    if [ "$(grep -c '^@@REIFY_INFRA_UNAVAILABLE@@' "$dir/guard.both")" -ne 1 ]; then
        echo ""
        echo "  ASSERTION FAILED: expected exactly one column-0 marker line (the guard's own)"
        ts_print_captured "guard output" "$dir/guard.both"
        return 1
    fi
}

test_timeout_guard_fails_on_other_exit() {
    # Regression guard: confirms run_guarded_cargo_check returns tri-state 1
    # (hard FAIL) when the command exits with a non-zero, non-124 code. Uses
    # `false` (exit 1) as stub; output suppressed so the helper's diagnostic
    # chatter does not pollute a passing run.
    local out rc
    out=$(mktemp)
    CLEANUP_ACTIONS+=("rm -f '$out'")
    rc=0
    run_guarded_cargo_check "$out" false >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 1 ]; then
        echo ""
        echo "  ASSERTION FAILED: expected run_guarded_cargo_check to return 1 (FAIL) on exit 1, got $rc"
        return 1
    fi
}

test_timeout_guard_passes_on_exit_0() {
    # Regression guard: confirms run_guarded_cargo_check returns tri-state 0
    # (SUCCESS) when the command exits 0, meaning the caller continues to the
    # parser.c assertions. Uses `true` (exit 0) as stub.
    local out rc
    out=$(mktemp)
    CLEANUP_ACTIONS+=("rm -f '$out'")
    rc=0
    run_guarded_cargo_check "$out" true || rc=$?
    if [ "$rc" -ne 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: expected run_guarded_cargo_check to return 0 (SUCCESS) on exit 0, got $rc"
        return 1
    fi
}

test_timeout_guard_fails_on_unresolved() {
    # A cargo resolver diagnostic is a hard FAIL from run_guarded_cargo_check,
    # whatever the caller.
    local out rc
    out=$(mktemp)
    CLEANUP_ACTIONS+=("rm -f '$out'")
    rc=0
    run_guarded_cargo_check "$out" \
        bash -c 'echo "error: no matching package named \`cc\` found" >&2; exit 101' \
        >/dev/null 2>&1 || rc=$?
    if [ "$rc" -ne 1 ]; then
        echo ""
        echo "  ASSERTION FAILED: expected 1 (FAIL) for an unresolved-dependency"
        echo "  diagnostic, got $rc"
        return 1
    fi
}

test_a_fixture_build_timeout_ends_the_suite_with_infrastructure() {
    # The chain from a killed build to the suite's verdict, every link real but the
    # clock: a `timeout` shim that exits 124 stands in for a build killed at 300 s,
    # so ts_cargo_build_fixture's guard sees the kill, the caller must pass
    # TS_INFRA_RC up, and run_tests must end the suite with it, the marker
    # included. test_fixture_build_fails_on_a_cold_registry is the one build caller
    # that needs no tree-sitter CLI, so this runs on every host.
    local target=test_fixture_build_fails_on_a_cold_registry shim log rc=0
    shim=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$shim'")
    log=$(mktemp) || return 1
    CLEANUP_ACTIONS+=("rm -f '$log'")
    cat > "$shim/timeout" <<'SH'
#!/bin/sh
exit 124
SH
    chmod +x "$shim/timeout" || return 1
    (
        PATH="$shim:$PATH"
        ts_unset_cases_except "$target"
        run_tests "$target"
    ) >"$log" 2>&1 || rc=$?
    if [ "$rc" -ne 75 ]; then
        echo ""
        echo "  ASSERTION FAILED: a fixture build killed by its timeout must end the suite with exit 75, got $rc"
        ts_print_captured "suite output" "$log"
        return 1
    fi
    if ! grep -q '^@@REIFY_INFRA_UNAVAILABLE@@ kind=cargo_timeout rc=124 ' "$log"; then
        echo ""
        echo "  ASSERTION FAILED: the suite ended with 75 but its output carries no cargo_timeout marker line"
        ts_print_captured "suite output" "$log"
        return 1
    fi
}

test_build_rs_watches_all_compiled_inputs() {
    # Asserts on cargo's VERBATIM capture of build-script stdout
    # (target/*/build/tree-sitter-reify-*/output), NOT on build.rs source text.
    # A source grep would pass on a directive that is written but never emitted;
    # this is the real runtime contract.
    #
    # The watch set is EXACTLY the tracked inputs, build_support.rs (include!d,
    # so cargo cannot infer it) and the resolved CLI, whose upgrade must rerun
    # the script (#9896). Nothing the script writes may be in it: cargo stamps
    # the script's `output` at invocation, so a watched output reruns the script
    # on the next build, which is the tree-sitter cascade #9896 removes.
    #
    # It runs on a fixture crate in its own target dir, so the lane's
    # tree-sitter-reify/ and target/ are never touched (#10144).
    require_tree_sitter_cli || return 0

    local va fix cargo_out guard_rc=0
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac

    local out run_dir
    out=$(ts_fixture_out_dir "$fix") || return 1
    run_dir=$(dirname "$out")

    local watched expected missing extra
    watched=$(sed -n -E 's/^cargo::?rerun-if-changed=//p' "$run_dir/output" | LC_ALL=C sort -u)
    expected=$(printf '%s\n' grammar.js src/scanner.c build_support.rs \
        "$(command -v tree-sitter)" | LC_ALL=C sort -u)
    missing=$(LC_ALL=C comm -23 <(printf '%s\n' "$expected") <(printf '%s\n' "$watched"))
    extra=$(LC_ALL=C comm -13 <(printf '%s\n' "$expected") <(printf '%s\n' "$watched"))
    if [ -n "$missing" ] || [ -n "$extra" ]; then
        echo ""
        echo "  ASSERTION FAILED: the build script's rerun-if-changed set is not exactly"
        echo "  {grammar.js, src/scanner.c, build_support.rs, the tree-sitter CLI}"
        echo "  (from $run_dir/output)"
        [ -z "$missing" ] || { echo "  --- missing ---"; printf '%s\n' "$missing"; }
        [ -z "$extra" ] || { echo "  --- extra ---"; printf '%s\n' "$extra"; }
        return 1
    fi

    # ATTESTATION: the stamp must sit beside the archive it describes, and must be
    # byte-identical to what the shell computes. If these two manifests can drift,
    # every `check` verdict is meaningless.
    local archive="$out/libtree_sitter_reify.a"
    local stamp="$out/tree_sitter_inputs.stamp"
    assert_file_exists "$archive" || return 1
    assert_file_exists "$stamp" || return 1

    local fp
    fp=$(REIFY_TS_FRESHNESS_TS_DIR="$fix" bash "$FRESHNESS_SCRIPT" --print-fingerprint)
    if [ "$(cat "$stamp")" != "$fp" ]; then
        echo ""
        echo "  ASSERTION FAILED: build.rs's stamp != scripts/tree-sitter-freshness.sh --print-fingerprint"
        echo "  --- stamp ($stamp) ---"; cat "$stamp"
        echo "  --- shell fingerprint ---"; echo "$fp"
        return 1
    fi
}

test_build_rs_stamps_a_real_manifest_on_a_shasum_only_host() {
    # The two halves of the attestation contract must agree on WHAT can hash —
    # asserted BEHAVIOURALLY, by running build.rs on a host where `sha256sum` is
    # unreachable and only `shasum` is, and reading what it actually stamped.
    #
    # WHY THIS SHAPE, and not the source-text guard it replaces (#5629 review
    # round 4). The outgoing `test_build_rs_hasher_matches_the_shell_fallbacks`
    # grepped build.rs and scripts/lib_portable.sh, and was MEASURED vacuous in
    # three independent ways:
    #   (a) `grep -A3 '"shasum"' build.rs | grep -q '256'` cannot catch a bare
    #       `shasum` — the matched line is the HASHERS declaration, and the
    #       literal `sha256sum` on that same line already supplies the `256`, so
    #       rewriting the entry to ("shasum", &[]) (SHA-1!) still PASSES;
    #   (b) the sed-extracted portable_sha256 body was substring-matched for both
    #       binary names, and that function's own error string "neither sha256sum
    #       nor shasum found on PATH." satisfies both iterations — so found=2
    #       survives deleting both `command -v` arms outright;
    #   (c) `grep -q` for a Rust string literal proves the literal appears
    #       somewhere in the file, never that `sha256_of` is reached.
    # It also violated this file's OWN established standard: this suite has twice
    # REFUSED a source-text assertion on exactly this reasoning and said so in
    # place — test_freshness_script_exists_and_executable declines to grep for
    # `set -euo pipefail` (and extracts and RUNS the helper instead), and
    # test_freshness_target_dir_override_is_a_clean_noop declines to grep for an
    # env-var name (and observes the value in a grandchild process instead). So
    # the guard is replaced by a behavioural one, not merely repaired.
    #
    # MASKING BY OMISSION, not by shadowing, is load-bearing: build.rs's
    # `try_hasher` maps ENOENT to Ok(None) (fall through to the next binary) but
    # a present-but-failing binary to Err(()) (retry). A failing sha256sum stub
    # would therefore exercise the RETRY path, not the FALLBACK path under test.
    #
    # NON-VACUITY IS MEASURED BY MUTATION: build.rs reduced to sha256sum-only
    # writes the literal UNAVAILABLE (caught by assertion 1), and ("shasum", &[])
    # — bare shasum, which is SHA-1 — leaves no stamp at all, which the stamp-
    # nonempty check catches (measured on this fixture crate, #10144). That second
    # mutation is precisely what the outgoing guard missed.
    #
    # scripts/lib_portable.sh stays deliberately OUT of
    # scripts/verify-pipeline-infra-tests.txt: routing it would pull this whole
    # suite's serial cargo checks into any task-scope verify touching that shared
    # lib. The merge gate runs --include-infra, so this arm is always evaluated
    # there; the exposure is one task-scope run, not a coverage hole.

    # It runs on a fixture crate in its own target dir, so the lane's
    # tree-sitter-reify/ and target/ are never touched (#10144).

    # SKIP only on a PROVEN environment defect. `shasum` absent from the host
    # means the fallback under test cannot exist here at all.
    if ! command -v shasum >/dev/null 2>&1; then
        echo "  SKIP: shasum not on PATH — the shasum-only fallback cannot be exercised on this host"
        return 0
    fi
    # The fixture's first build generates, so it needs the CLI (the mask links it).
    require_tree_sitter_cli || return 0

    local mask
    mask=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$mask'")
    ts_masked_path_dir "$mask" sha256sum || return 1

    # POSITIVELY assert the mask took effect before concluding anything from the
    # run. Without this the test degrades into exactly the vacuity it replaces:
    # a shim that quietly still resolves sha256sum would pass every assertion
    # below while proving nothing about the fallback.
    if env PATH="$mask" bash -c 'command -v sha256sum' >/dev/null 2>&1; then
        echo ""
        echo "  ASSERTION FAILED: sha256sum still resolves under the masked PATH ($mask)"
        echo "  — the fixture is not simulating a shasum-only host, so nothing below"
        echo "  would exercise build.rs's fallback."
        return 1
    fi
    if ! env PATH="$mask" bash -c 'command -v shasum' >/dev/null 2>&1; then
        echo ""
        echo "  ASSERTION FAILED: shasum is on the host PATH but NOT under the masked"
        echo "  PATH ($mask) — the shim dropped the very binary under test. That is a"
        echo "  broken fixture, not an unsupported host."
        return 1
    fi

    # Masked-toolchain preflight — the second PROVEN environment defect that may
    # skip. A bare cargo failure below is a HARD FAIL, never a skip.
    local pf
    pf=$(mktemp)
    CLEANUP_ACTIONS+=("rm -f '$pf'")
    if ! env PATH="$mask" cargo --version >"$pf" 2>&1 || ! env PATH="$mask" cc --version >>"$pf" 2>&1; then
        echo "  SKIP: masked toolchain preflight failed (cargo/cc unusable under the shim)"
        cat "$pf"
        return 0
    fi

    local va fix cargo_out guard_rc=0
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    PATH="$mask" ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac

    local stamp
    stamp="$(ts_fixture_out_dir "$fix")/tree_sitter_inputs.stamp" || return 1
    assert_file_nonempty "$stamp" || return 1

    local content
    content=$(cat "$stamp")

    # (1) A REAL manifest, not the no-hasher sentinel. UNAVAILABLE here is the
    # whole defect: the shell side computes a real fingerprint from shasum, so
    # every archive on such a host becomes permanently unattestable, `check`
    # prints PARTIAL and exits 0, and the guard is a silent no-op for that whole
    # checkout — propagating through CoW lane seeding.
    if [ "$content" = "UNAVAILABLE" ]; then
        echo ""
        echo "  ASSERTION FAILED: build.rs stamped the literal UNAVAILABLE on a"
        echo "  shasum-only host — it hashes with sha256sum only, while"
        echo "  scripts/tree-sitter-freshness.sh falls back to 'shasum -a 256'."
        echo "  Every archive here is then permanently unattestable."
        return 1
    fi

    # (2) Shape: one <64-hex><two spaces><relpath> line per --list-inputs path,
    # in that order. DERIVED from the script's own input enumeration, so the two
    # sides cannot drift. 40-hex digests (bare `shasum` is SHA-1) fail here.
    local -a inputs=()
    local rel
    while IFS= read -r rel; do
        [ -n "$rel" ] && inputs+=("$rel")
    done < <(bash "$FRESHNESS_SCRIPT" --list-inputs)
    if [ "${#inputs[@]}" -eq 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: --list-inputs produced no paths — this test derives its"
        echo "  expected manifest from that enumeration, so it cannot silently pass."
        return 1
    fi
    local -a lines=()
    local line
    while IFS= read -r line; do
        lines+=("$line")
    done <<< "$content"
    if [ "${#lines[@]}" -ne "${#inputs[@]}" ]; then
        echo ""
        echo "  ASSERTION FAILED: stamp has ${#lines[@]} lines, --list-inputs has ${#inputs[@]} paths"
        echo "  --- stamp ($stamp) ---"; cat "$stamp"
        echo "  --- --list-inputs ---"; printf '%s\n' "${inputs[@]}"
        return 1
    fi
    local i
    for i in "${!inputs[@]}"; do
        if [[ ! "${lines[$i]}" =~ ^([0-9a-f]{64})\ \ (.+)$ ]]; then
            echo ""
            echo "  ASSERTION FAILED: stamp line $((i + 1)) is not '<64 hex>  <relpath>':"
            echo "    ${lines[$i]}"
            echo "  A 40-hex digest here means build.rs invoked bare 'shasum' (SHA-1)"
            echo "  instead of 'shasum -a 256'."
            return 1
        fi
        if [ "${BASH_REMATCH[2]}" != "${inputs[$i]}" ]; then
            echo ""
            echo "  ASSERTION FAILED: stamp line $((i + 1)) names '${BASH_REMATCH[2]}',"
            echo "  --list-inputs line $((i + 1)) names '${inputs[$i]}' — the two halves of the"
            echo "  attestation enumerate different inputs."
            return 1
        fi
    done

    # (3) The cross-hasher agreement contract in its strongest form: what shasum
    # wrote INSIDE the mask must be byte-identical to what sha256sum computes
    # OUTSIDE it. Anything else and every `check` verdict is meaningless.
    if ! cmp -s "$stamp" <(REIFY_TS_FRESHNESS_TS_DIR="$fix" bash "$FRESHNESS_SCRIPT" --print-fingerprint); then
        echo ""
        echo "  ASSERTION FAILED: the shasum-written stamp is not byte-identical to"
        echo "  scripts/tree-sitter-freshness.sh --print-fingerprint (sha256sum)."
        echo "  --- stamp ($stamp) ---"; cat "$stamp"
        echo "  --- shell fingerprint ---"
        REIFY_TS_FRESHNESS_TS_DIR="$fix" bash "$FRESHNESS_SCRIPT" --print-fingerprint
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
tree-sitter-reify/build.rs tests/infra/test_tree_sitter_pipeline.sh
tree-sitter-reify/build_support.rs tests/infra/test_tree_sitter_pipeline.sh
tree-sitter-reify/src/scanner.c tests/infra/test_tree_sitter_pipeline.sh
tree-sitter-reify/src/scanner.c tests/infra/test_tree_sitter_freshness.sh
scripts/tree-sitter-generate.sh tests/infra/test_tree_sitter_pipeline.sh
scripts/tree-sitter-generate.sh tests/infra/test_tree_sitter_generate_stamp.sh
scripts/tree-sitter-freshness.sh tests/infra/test_tree_sitter_pipeline.sh
scripts/tree-sitter-freshness.sh tests/infra/test_tree_sitter_freshness.sh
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
        # Parse with select_infra's OWN shape — the same comment/blank filter and
        # the same two-field split — so this cannot pass on a row the selector
        # would not actually parse (e.g. one commented out, or with the fields
        # transposed).
        local _line _a _g found=0
        while IFS= read -r _line; do
            read -r _a _g <<< "$_line"
            [ -n "$_a" ] || continue
            [ -n "$_g" ] || continue
            if [ "$_a" = "$artifact" ] && [ "$_g" = "$want" ]; then
                found=1
                break
            fi
        done < <(grep -v '^\s*#' "$map" | grep -v '^\s*$')
        if [ "$found" -ne 1 ]; then
            echo ""
            echo "  ASSERTION FAILED: no parseable row '$artifact -> $want' in"
            echo "  scripts/verify-pipeline-infra-tests.txt — a scoped edit to"
            echo "  $artifact would not run $want."
            rc=1
        fi
    done <<< "$routes"
    return "$rc"
}


test_generate_writes_a_content_manifest_for_its_outputs() {
    # (a) `#6992`. Until now the script wrote ONE stamp — sha256(grammar.js) —
    # and then declared "up to date" on nothing more than the three outputs
    # EXISTING. Nothing attested their bytes, so a parser.c belonging to a
    # different grammar rode along on a stamp that was, in its own terms,
    # perfectly correct.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1
    assert_cmd_success "generate script succeeds in a throwaway fixture" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1

    # Exactly the three EXPECTED_OUTPUTS, sorted, every hash matching the file
    # actually on disk — checked by the SAME verifier that checks the manifest
    # build.rs writes (see ts_assert_outputs_manifest_matches_disk).
    ts_assert_outputs_manifest_matches_disk "$fix/tree-sitter-reify/src" || return 1
}

test_generate_keeps_the_grammar_stamp_format_intact() {
    # (b) FORMAT GUARD. `.generated_outputs.stamp` is a SIBLING, not a widening
    # of `.grammar_hash.stamp`, precisely because three live consumers assert
    # that file is exactly 64 hex characters equal to sha256(grammar.js):
    # scripts/test_tree_sitter_generate.sh, and tests/infra/test_verify_semaphore_e2e.sh
    # in two places. Pinned here so the new stamp cannot quietly annex the old one.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1
    assert_cmd_success "generate script succeeds in a throwaway fixture" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1

    local stamp content expected
    stamp=$(ts_generate_grammar_stamp "$fix")
    assert_file_nonempty "$stamp" || return 1
    content=$(cat "$stamp")
    if ! [[ "$content" =~ ^[0-9a-f]{64}$ ]]; then
        echo ""
        echo "  ASSERTION FAILED: .grammar_hash.stamp must stay exactly 64 hex chars"
        echo "  got: $content"
        return 1
    fi
    expected=$(ts_sha256 "$fix/tree-sitter-reify/grammar.js") || {
        echo ""; echo "  SKIP: no sha256sum/shasum on PATH"; return 0
    }
    if [ "$content" != "$expected" ]; then
        echo ""
        echo "  ASSERTION FAILED: .grammar_hash.stamp must equal sha256(grammar.js)"
        echo "  stamp:    $content"
        echo "  expected: $expected"
        return 1
    fi
}

test_generate_regenerates_when_parser_c_is_corrupt() {
    # (c) THE MEASURED STATE, driven through the real script.
    #
    # Corrupt src/parser.c while leaving .grammar_hash.stamp perfectly correct,
    # then re-run WITHOUT --force. Before #6992 the script printed "up to date
    # (grammar.js unchanged)" and exited 0, because its staleness check asked
    # only whether the outputs EXISTED. That is the false GREEN both measurements
    # hit: a stamp that is true about grammar.js and silent about the parser.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1
    assert_cmd_success "baseline generate" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1

    local parser="$fix/tree-sitter-reify/src/parser.c"
    local good
    good=$(ts_sha256 "$parser") || { echo "  SKIP: no sha256sum/shasum on PATH"; return 0; }

    printf '\n/* task 6992 probe — bytes from another grammar */\n' >> "$parser"

    local out
    out=$(bash "$fix/scripts/tree-sitter-generate.sh" 2>&1) || {
        echo ""
        echo "  ASSERTION FAILED: re-run exited non-zero"
        echo "$out"
        return 1
    }
    if grep -q "up to date" <<< "$out"; then
        echo ""
        echo "  ASSERTION FAILED: script claimed 'up to date' with a corrupt parser.c"
        echo "  The grammar hash still matches, so only a CONTENT check can see this."
        echo "$out"
        return 1
    fi
    if ! grep -q "generated parser files" <<< "$out"; then
        echo ""
        echo "  ASSERTION FAILED: script did not regenerate"
        echo "$out"
        return 1
    fi

    local after
    after=$(ts_sha256 "$parser")
    if [ "$after" != "$good" ]; then
        echo ""
        echo "  ASSERTION FAILED: parser.c was not restored to its correct bytes"
        echo "  before probe: $good"
        echo "  after re-run: $after"
        return 1
    fi
}

test_generate_regenerates_when_a_header_is_missing() {
    # The transition state #9741 creates: git deletes the formerly tracked
    # src/tree_sitter/*.h on update while parser.c and both stamps survive and
    # still attest. A run WITHOUT --force must regenerate, or scanner.c and
    # parser.c fail to compile against the missing headers.
    #
    # The header set comes from what the real CLI wrote, not from the script's
    # own list, so a CLI that adds a header the script does not know turns this red.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1
    assert_cmd_success "baseline generate" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1

    local hdr_dir="$fix/tree-sitter-reify/src/tree_sitter"
    local -a headers=()
    local h
    for h in "$hdr_dir"/*.h; do
        [ -f "$h" ] && headers+=("${h##*/}")
    done
    if [ "${#headers[@]}" -eq 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: the baseline generate wrote no src/tree_sitter/*.h"
        return 1
    fi

    local victim out
    for victim in "${headers[@]/#/$hdr_dir/}" "$hdr_dir"; do
        rm -rf "$victim"
        out=$(bash "$fix/scripts/tree-sitter-generate.sh" 2>&1) || {
            echo ""
            echo "  ASSERTION FAILED: re-run after removing ${victim#"$fix"/} exited non-zero"
            echo "$out"
            return 1
        }
        if grep -q "up to date" <<< "$out" || ! grep -q "generated parser files" <<< "$out"; then
            echo ""
            echo "  ASSERTION FAILED: script did not regenerate with ${victim#"$fix"/} missing"
            echo "  Both stamps still attest grammar.js and the grammar outputs, so only an"
            echo "  existence check on the generated headers can see this."
            echo "$out"
            return 1
        fi
        for h in "${headers[@]}"; do
            if [ ! -f "$hdr_dir/$h" ]; then
                echo ""
                echo "  ASSERTION FAILED: src/tree_sitter/$h absent after the regeneration that"
                echo "  followed removing ${victim#"$fix"/}"
                return 1
            fi
        done
    done
}

test_generate_refuses_to_stamp_when_the_cli_writes_no_header() {
    # The post-generate check's header arm. A real CLI always writes the
    # headers, so only a stub that exits 0 having written the three grammar
    # outputs alone reaches it — the shape a CLI that stops writing a header
    # would leave. Stamping that tree would report success and then regenerate
    # on every later run, since the headers stay missing.
    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1

    local stubdir
    stubdir=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$stubdir'")
    cat > "$stubdir/tree-sitter" <<'STUB'
#!/bin/sh
touch src/parser.c src/grammar.json src/node-types.json
exit 0
STUB
    chmod +x "$stubdir/tree-sitter"

    local err rc=0
    err=$( export PATH="$stubdir:$PATH"
           bash "$fix/scripts/tree-sitter-generate.sh" --force 2>&1 >/dev/null ) || rc=$?
    if [ "$rc" -eq 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: generate script exited 0 though the CLI wrote no header"
        return 1
    fi
    if ! grep -q "did not produce src/tree_sitter/" <<< "$err"; then
        echo ""
        echo "  ASSERTION FAILED: the failure does not name the missing src/tree_sitter/ header"
        echo "$err"
        return 1
    fi

    local st
    for st in "$(ts_generate_grammar_stamp "$fix")" "$(ts_generate_outputs_stamp "$fix")"; do
        if [ -f "$st" ]; then
            echo ""
            echo "  ASSERTION FAILED: $st written over a tree missing its headers"
            return 1
        fi
    done
}

test_generate_failure_leaves_no_stamp_vouching_for_deleted_outputs() {
    # (d) A generate that fails must leave NEITHER stamp. _cleanup_partial_outputs
    # already deletes the three outputs on both error branches; a stamp surviving
    # that deletion would vouch for files that no longer exist, and the next run
    # would have to be lucky rather than correct.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1
    assert_cmd_success "baseline generate" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1
    assert_file_exists "$(ts_generate_grammar_stamp "$fix")" || return 1
    assert_file_exists "$(ts_generate_outputs_stamp "$fix")" || return 1

    # A stub tree-sitter that writes partial outputs and then fails — the same
    # shape scripts/test_tree_sitter_generate.sh Test 17 uses.
    local stubdir
    stubdir=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$stubdir'")
    cat > "$stubdir/tree-sitter" <<'STUB'
#!/bin/sh
touch src/parser.c src/grammar.json src/node-types.json
exit 1
STUB
    chmod +x "$stubdir/tree-sitter"

    # Force, so the (now content-aware) staleness check cannot short-circuit the
    # run before the stub is ever reached.
    ( export PATH="$stubdir:$PATH"; bash "$fix/scripts/tree-sitter-generate.sh" --force ) \
        >/dev/null 2>&1 && {
        echo ""
        echo "  ASSERTION FAILED: generate script exited 0 despite a failing tree-sitter"
        return 1
    }

    local st
    for st in "$(ts_generate_grammar_stamp "$fix")" "$(ts_generate_outputs_stamp "$fix")"; do
        if [ -f "$st" ]; then
            echo ""
            echo "  ASSERTION FAILED: $st survived a failed generate"
            echo "  _cleanup_partial_outputs deleted the outputs; a stamp left behind now"
            echo "  vouches for files that do not exist."
            return 1
        fi
    done
}

test_generate_keeps_its_outputs_when_attestation_fails() {
    # (`#6992` amendment pass) A hasher that fails on ONE file must not cost the
    # run its outputs.
    #
    # _write_stamps used to be both FATAL and DESTRUCTIVE: one failed hash ran
    # _cleanup_partial_outputs — deleting parser.c, grammar.json, node-types.json
    # AND both stamps — then exited 1. So a multi-second `tree-sitter generate`
    # that had already SUCCEEDED was thrown away, and every caller (build.rs,
    # hooks/project-checks, verify) hard-failed, over a fault that is transient by
    # nature: a fork/EMFILE spike spawning the hasher under the parallel-cargo
    # load this host routinely builds at. _hash_one's retry ladder absorbs the
    # ordinary spike; this pins what happens when even the retries lose.
    #
    # UNPROVEN is already the safe state. Outputs with no manifest beside them
    # are read as STALE by tree-sitter-generate.sh's _stamp_is_current, so the
    # next run regenerates unprompted. Deleting a good parser.c buys nothing
    # that leaving it unstamped does not already buy. build_support.rs's
    # write_generation_stamps makes the same never-fatal choice for build.rs's
    # own copy in $OUT_DIR/src.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1

    # A sha256sum that fails for parser.c ONLY, delegating every other file to
    # the real binary. Scoping it to one file is load-bearing: a hasher that
    # fails for EVERY file aborts at the script's `GRAMMAR_HASH=$(compute_sha256
    # grammar.js | ...)` line under `set -euo pipefail`, long before anything is
    # generated, and so never reaches the path under test. portable_sha256
    # prefers sha256sum whenever it resolves, so shadowing that one name is
    # enough — shasum is never consulted.
    local real_sha shim
    real_sha=$(command -v sha256sum) || {
        echo "  SKIP: no sha256sum on PATH"; return 0
    }
    shim=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$shim'")
    cat > "$shim/sha256sum" <<STUB
#!/bin/sh
for a in "\$@"; do
    case "\$a" in *parser.c) exit 1 ;; esac
done
exec "$real_sha" "\$@"
STUB
    chmod +x "$shim/sha256sum"

    local out rc=0
    out=$( export PATH="$shim:$PATH"
           bash "$fix/scripts/tree-sitter-generate.sh" --force 2>&1 ) || rc=$?
    if [ "$rc" -ne 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: an unhashable output must not fail the run (exit $rc)"
        echo "  --- script output ---"; printf '%s\n' "$out"; echo "  --- end ---"
        return 1
    fi

    local f
    for f in parser.c grammar.json node-types.json; do
        if [ ! -s "$fix/tree-sitter-reify/src/$f" ]; then
            echo ""
            echo "  ASSERTION FAILED: src/$f was destroyed by a failed attestation"
            echo "  The generate SUCCEEDED; only the stamp write did not."
            echo "  --- script output ---"; printf '%s\n' "$out"; echo "  --- end ---"
            return 1
        fi
    done

    # Non-vacuity: the run must actually have taken the failure path, not
    # silently hashed parser.c after all. Both stamps gone is that evidence —
    # and it is also the contract, since a surviving stamp would vouch for bytes
    # nothing verified.
    local st
    for st in "$(ts_generate_grammar_stamp "$fix")" "$(ts_generate_outputs_stamp "$fix")"; do
        if [ -f "$st" ]; then
            echo ""
            echo "  ASSERTION FAILED: $st survived an attestation that could not hash"
            echo "  the outputs — it vouches for bytes nothing verified."
            return 1
        fi
    done

    if ! printf '%s\n' "$out" | grep -q 'could not be attested'; then
        echo ""
        echo "  ASSERTION FAILED: the run must say the outputs went unattested"
        echo "  --- script output ---"; printf '%s\n' "$out"; echo "  --- end ---"
        return 1
    fi
}

test_fixture_build_fails_on_a_cold_registry() {
    # A fixture crate whose cc cannot resolve is a FAIL, never a SKIP (#10001): the
    # suite fetched the workspace's locked inputs before any test ran, so an
    # unresolved fixture dependency means that fetch no longer covers what the
    # fixture reads. Resolution fails before build.rs runs, so this needs neither
    # network nor the tree-sitter CLI.
    local va fix home cargo_out guard_rc=0
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    home=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$home'")
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    # Only stdout is discarded, the guard's chatter for the FAIL expected here: a
    # timeout's verdict is written to stderr and must reach the suite's stream.
    CARGO_HOME="$home" ts_cargo_build_fixture "$fix" "$cargo_out" >/dev/null || guard_rc=$?
    if [ "$guard_rc" -eq "$TS_INFRA_RC" ]; then return "$TS_INFRA_RC"; fi
    if [ "$guard_rc" -ne 1 ]; then
        echo ""
        echo "  ASSERTION FAILED: a fixture build on an empty CARGO_HOME must FAIL (1), got $guard_rc"
        echo "  --- captured output ---"; cat "$cargo_out"; echo "  --- end output ---"
        return 1
    fi
    if ! grep -q 'no matching package' "$cargo_out"; then
        echo ""
        echo "  ASSERTION FAILED: the build failed for some reason other than an unresolved dependency"
        echo "  --- captured output ---"; cat "$cargo_out"; echo "  --- end output ---"
        return 1
    fi
}

test_build_rs_generates_into_out_dir_and_leaves_src_untouched() {
    # build.rs generates into $OUT_DIR/src and compiles from there (#9896), so
    # the package's src/ holds only tracked files and the acquire's git clean
    # has nothing of the build's to delete.
    require_tree_sitter_cli || return 0

    local va fix cargo_out guard_rc=0
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac

    local out f
    local -a missing=()
    out=$(ts_fixture_out_dir "$fix") || return 1
    for f in parser.c grammar.json node-types.json \
             tree_sitter/alloc.h tree_sitter/array.h tree_sitter/parser.h scanner.c; do
        [ -f "$out/src/$f" ] || missing+=("$f")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: \$OUT_DIR/src lacks: ${missing[*]}"
        echo "  OUT_DIR: $out"
        return 1
    fi
    ts_assert_outputs_manifest_matches_disk "$out/src" || return 1

    local listing
    listing=$(cd "$fix/src" && find . -mindepth 1 | LC_ALL=C sort)
    if [ "$listing" != $'./lib.rs\n./scanner.c' ]; then
        echo ""
        echo "  ASSERTION FAILED: the build wrote into the package's src/, which must hold"
        echo "  exactly lib.rs and scanner.c"
        echo "  --- find src ---"
        printf '%s\n' "$listing"
        return 1
    fi
}

test_build_rs_never_reruns_for_or_compiles_src_generated_files() {
    # The cascade-free shape (#9896). The marker is the build-script run's
    # `output`, which cargo rewrites on every run, so an unchanged marker means
    # the script did not run. Nothing the CLI path leaves in src/, and nothing
    # the acquire's git clean removes, may rerun it; and when something else
    # does, src/ must not be what it compiles.
    require_tree_sitter_cli || return 0

    local va fix cargo_out guard_rc=0
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac

    local out marker archive_mtime
    out=$(ts_fixture_out_dir "$fix") || return 1
    marker=$(ts_fixture_marker "$fix") || return 1
    archive_mtime=$(stat -c %y "$out/libtree_sitter_reify.a") || return 1

    # 1. Nothing changed: a regeneration costs zero extra runs.
    guard_rc=0
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac
    if [ "$(ts_fixture_marker "$fix")" != "$marker" ] \
        || [ "$(stat -c %y "$out/libtree_sitter_reify.a")" != "$archive_mtime" ]; then
        echo ""
        echo "  ASSERTION FAILED: the build after a regeneration reran the build script."
        echo "  A watched build-script output is the 8-unit cascade #9896 removes."
        echo "  marker before: $marker"
        echo "  marker after:  $(ts_fixture_marker "$fix")"
        return 1
    fi

    # 2. What tree-sitter-generate.sh's CLI path leaves in src/.
    ts_poison_src_cli_path_files "$fix/src" || return 1
    guard_rc=0
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac
    if [ "$(ts_fixture_marker "$fix")" != "$marker" ]; then
        echo ""
        echo "  ASSERTION FAILED: files the CLI path wrote into src/ reran the build script."
        return 1
    fi

    # 3. The acquire's git clean removes them again.
    ts_remove_src_cli_path_files "$fix/src"
    guard_rc=0
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac
    if [ "$(ts_fixture_marker "$fix")" != "$marker" ]; then
        echo ""
        echo "  ASSERTION FAILED: deleting src/'s generated files reran the build script."
        return 1
    fi

    # 4. Re-poison, then rerun the script with grammar.js's content unchanged. A
    # successful build proves neither parser.c nor scanner.c's quote include
    # resolved into src/.
    ts_poison_src_cli_path_files "$fix/src" || return 1
    local parser_mtime
    parser_mtime=$(stat -c %y "$out/src/parser.c") || return 1
    touch "$fix/grammar.js"
    guard_rc=0
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *)
        echo "  (a build that compiles anything from the poisoned src/ fails with #error)"
        return 1 ;;
    esac
    if [ "$(ts_fixture_marker "$fix")" = "$marker" ]; then
        echo ""
        echo "  ASSERTION FAILED: touching grammar.js did not rerun the build script, so"
        echo "  this step proved nothing about what a run compiles."
        return 1
    fi
    if [ "$(stat -c %y "$out/src/parser.c")" != "$parser_mtime" ]; then
        echo ""
        echo "  ASSERTION FAILED: a rerun with an unchanged grammar and CLI regenerated"
        echo "  \$OUT_DIR/src/parser.c; a current key must skip generation."
        return 1
    fi
}

test_build_rs_reruns_cleanly_when_src_scanner_c_is_read_only() {
    # fs::copy carries src/scanner.c's mode onto build.rs's $OUT_DIR copy, so a
    # read-only checkout (0444) leaves a copy the next run cannot reopen for
    # writing. The script removes and rewrites the copy instead (#9896); a rerun
    # over a copy made from a 0444 scanner.c must still succeed.
    require_tree_sitter_cli || return 0

    local va fix cargo_out guard_rc=0
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1

    # Read-only before the FIRST build: chmod moves only ctime and cargo's
    # rerun-if-changed compares mtimes, so a later chmod would rerun nothing.
    chmod 0444 "$fix/src/scanner.c" || return 1
    if [ -w "$fix/src/scanner.c" ]; then
        echo "  SKIP: mode 0444 does not deny this user a write (running as root?), so no copy can block a rerun"
        return 0
    fi

    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac

    local out marker
    out=$(ts_fixture_out_dir "$fix") || return 1
    assert_file_exists "$out/src/scanner.c" || return 1
    marker=$(ts_fixture_marker "$fix") || return 1

    touch "$fix/grammar.js" || return 1
    guard_rc=0
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *)
        echo "  (the rerun over the first run's copy of a 0444 src/scanner.c failed)"
        return 1 ;;
    esac
    if [ "$(ts_fixture_marker "$fix")" = "$marker" ]; then
        echo ""
        echo "  ASSERTION FAILED: touching grammar.js did not rerun the build script, so"
        echo "  no run replaced an existing copy of the read-only scanner.c and this"
        echo "  proved nothing."
        return 1
    fi
}

test_build_rs_regenerates_a_deleted_or_modified_out_dir_output() {
    # build.rs watches nothing in OUT_DIR (#9896), so damage there is repaired
    # whenever the script next runs. The `touch` of grammar.js, content
    # unchanged, is that rerun: what ensure's force or a scanner.c edit
    # supplies. Without it the script legitimately does not run. Covers the
    # #6992 foreign-grammar parser and the #9741 header deletions.
    require_tree_sitter_cli || return 0

    local va vb fix cargo_out guard_rc=0
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    vb=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$vb'")
    ts_write_grammar_variant "$va" a
    ts_write_grammar_variant "$vb" b
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac

    local out hash_a hash_b parser_b
    out=$(ts_fixture_out_dir "$fix") || return 1
    assert_file_exists "$out/src/parser.c" || return 1
    hash_a=$(ts_sha256 "$out/src/parser.c") || { echo "  SKIP: no hasher"; return 0; }
    parser_b=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$parser_b'")
    ts_reference_parser "$vb" "$parser_b" || return 1
    parser_b="$parser_b/src/parser.c"
    hash_b=$(ts_sha256 "$parser_b")
    if [ "$hash_a" = "$hash_b" ]; then
        echo ""
        echo "  ASSERTION FAILED: the two grammar variants produce identical parser.c,"
        echo "  so this test could not tell a repaired parser from a foreign one."
        return 1
    fi

    local -a headers=()
    local h
    for h in "$out"/src/tree_sitter/*.h; do
        [ -f "$h" ] && headers+=("tree_sitter/${h##*/}")
    done
    if [ "${#headers[@]}" -eq 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: a successful build left no \$OUT_DIR/src/tree_sitter/*.h"
        return 1
    fi

    local -a victims=("rm:parser.c" "foreign:parser.c" "rm:grammar.json")
    for h in "${headers[@]}"; do victims+=("rm:$h"); done
    victims+=("rm:tree_sitter")

    local victim marker after
    local -a gone
    for victim in "${victims[@]}"; do
        case "$victim" in
            rm:*)      rm -rf "$out/src/${victim#rm:}" ;;
            foreign:*) cp "$parser_b" "$out/src/${victim#foreign:}" || return 1 ;;
        esac
        ts_normalize_lane_mtimes "$fix"
        touch "$fix/grammar.js"
        marker=$(ts_fixture_marker "$fix") || return 1

        guard_rc=0
        ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
        case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *)
            echo "  (the build that failed followed the victim $victim)"
            return 1 ;;
        esac

        if [ "$(ts_fixture_marker "$fix")" = "$marker" ]; then
            echo ""
            echo "  ASSERTION FAILED: after $victim, touching grammar.js did not rerun the build script"
            return 1
        fi
        after=$(ts_sha256 "$out/src/parser.c" 2>/dev/null) || after=""
        if [ "$after" != "$hash_a" ]; then
            echo ""
            echo "  ASSERTION FAILED: after $victim, \$OUT_DIR/src/parser.c is not grammar A's"
            echo "  expected: $hash_a"
            echo "  actual:   ${after:-(absent)}"
            return 1
        fi
        gone=()
        for h in "${headers[@]}"; do
            [ -f "$out/src/$h" ] || gone+=("$h")
        done
        if [ "${#gone[@]}" -gt 0 ]; then
            echo ""
            echo "  ASSERTION FAILED: after $victim the build succeeded with headers missing: ${gone[*]}"
            return 1
        fi
        ts_assert_outputs_manifest_matches_disk "$out/src" || {
            echo "  (after the victim $victim)"
            return 1
        }
    done

    # A grammar change reruns the script through cargo's own trigger.
    cp "$vb" "$fix/grammar.js" || return 1
    guard_rc=0
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac
    after=$(ts_sha256 "$out/src/parser.c" 2>/dev/null) || after=""
    if [ "$after" != "$hash_b" ]; then
        echo ""
        echo "  ASSERTION FAILED: after grammar.js became variant B, \$OUT_DIR/src/parser.c is not B's"
        echo "  expected: $hash_b"
        echo "  actual:   ${after:-(absent)}"
        return 1
    fi
    local attested
    attested=$(awk '$2 == "grammar.js" {print $1}' "$out/tree_sitter_inputs.stamp" 2>/dev/null || true)
    if [ "$attested" != "$(ts_sha256 "$vb")" ]; then
        echo ""
        echo "  ASSERTION FAILED: tree_sitter_inputs.stamp does not attest grammar B"
        echo "  expected: $(ts_sha256 "$vb")"
        echo "  stamp:    ${attested:-(no grammar.js line)}"
        return 1
    fi
}

test_build_rs_watches_the_cli_and_regenerates_on_a_version_change() {
    # The generation key holds the CLI's version line, and the resolved CLI is
    # watched, so a `cargo install` upgrade reruns the script and regenerates
    # (#9896). The shim reports another version and otherwise forwards every
    # argument, `--abi 14 -o ...` included, to the real CLI.
    require_tree_sitter_cli || return 0

    local va fix cargo_out guard_rc=0
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac

    local out real shim parser_mtime marker
    out=$(ts_fixture_out_dir "$fix") || return 1
    assert_file_exists "$out/src/parser.c" || return 1
    real=$(command -v tree-sitter)
    shim=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$shim'")
    cat > "$shim/tree-sitter" <<SH
#!/usr/bin/env bash
if [ "\${1:-}" = "--version" ]; then
    echo 'tree-sitter 0.0.0-fixture'
    exit 0
fi
exec '$real' "\$@"
SH
    chmod +x "$shim/tree-sitter" || return 1

    parser_mtime=$(stat -c %y "$out/src/parser.c") || return 1
    touch "$fix/grammar.js"
    guard_rc=0
    PATH="$shim:$PATH" ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac
    if [ "$(stat -c %y "$out/src/parser.c")" = "$parser_mtime" ]; then
        echo ""
        echo "  ASSERTION FAILED: a CLI reporting another version did not regenerate"
        echo "  \$OUT_DIR/src/parser.c; the key must name the CLI that generated it."
        return 1
    fi
    if ! grep -qxF "cargo:rerun-if-changed=$shim/tree-sitter" "$(dirname "$out")/output"; then
        echo ""
        echo "  ASSERTION FAILED: the build script does not watch the CLI it resolved"
        echo "  expected: cargo:rerun-if-changed=$shim/tree-sitter"
        echo "  --- output ---"; grep rerun-if-changed "$(dirname "$out")/output" || true
        return 1
    fi

    marker=$(ts_fixture_marker "$fix") || return 1
    touch "$shim/tree-sitter"
    guard_rc=0
    PATH="$shim:$PATH" ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac
    if [ "$(ts_fixture_marker "$fix")" = "$marker" ]; then
        echo ""
        echo "  ASSERTION FAILED: touching the resolved CLI alone did not rerun the build script"
        return 1
    fi

    marker=$(ts_fixture_marker "$fix") || return 1
    guard_rc=0
    PATH="$shim:$PATH" ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac
    if [ "$(ts_fixture_marker "$fix")" != "$marker" ]; then
        echo ""
        echo "  ASSERTION FAILED: a build with nothing changed reran the build script"
        return 1
    fi
}

test_freshness_detects_and_repairs_a_stale_archive() {
    # End to end on the hermetic fixture: grammar.js's content changes while its
    # mtime is rewound, the warm-lane signature, so cargo links the stale
    # archive. `check` must see it and `ensure` must cure it. The fixture is
    # both TS_DIR and TARGET_DIR's parent, so the lane's tree and target/ are
    # never read or written.
    require_tree_sitter_cli || return 0

    local va vb fix cargo_out guard_rc=0
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    vb=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$vb'")
    ts_write_grammar_variant "$va" a
    ts_write_grammar_variant "$vb" b
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac

    local out dir_name parser_b
    out=$(ts_fixture_out_dir "$fix") || return 1
    dir_name=$(basename "$(dirname "$out")")
    parser_b=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$parser_b'")
    ts_reference_parser "$vb" "$parser_b" || return 1
    parser_b="$parser_b/src/parser.c"

    run_ts_freshness check "$fix/target" "$fix"
    if [ "$TS_FRESHNESS_RC" -ne 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: check on a freshly built fixture exited $TS_FRESHNESS_RC (expected 0)"
        echo "$TS_FRESHNESS_OUT"
        return 1
    fi

    local witness marker
    witness=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$witness'")
    touch -r "$fix/grammar.js" "$witness" || return 1
    cp "$vb" "$fix/grammar.js" || return 1
    touch -r "$witness" "$fix/grammar.js" || return 1

    marker=$(ts_fixture_marker "$fix") || return 1
    guard_rc=0
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac
    if [ "$(ts_fixture_marker "$fix")" != "$marker" ]; then
        echo ""
        echo "  ASSERTION FAILED: the rewound grammar.js reran the build script, so no"
        echo "  stale archive is linked and the rest of this test would be vacuous."
        return 1
    fi

    run_ts_freshness check "$fix/target" "$fix"
    if [ "$TS_FRESHNESS_RC" -ne 1 ]; then
        echo ""
        echo "  ASSERTION FAILED: check did not detect the stale archive (exit $TS_FRESHNESS_RC, expected 1)"
        echo "$TS_FRESHNESS_OUT"
        return 1
    fi
    if [[ "$TS_FRESHNESS_OUT" != *"$dir_name"* ]] \
        || [[ "$TS_FRESHNESS_OUT" != *"first differing input: grammar.js"* ]]; then
        echo ""
        echo "  ASSERTION FAILED: the stale verdict must name '$dir_name' and"
        echo "  'first differing input: grammar.js'"
        echo "$TS_FRESHNESS_OUT"
        return 1
    fi

    run_ts_freshness ensure "$fix/target" "$fix"
    if [ "$TS_FRESHNESS_RC" -ne 0 ] || [[ "$TS_FRESHNESS_OUT" != *"forcing rebuild"* ]]; then
        echo ""
        echo "  ASSERTION FAILED: ensure must exit 0 reporting 'forcing rebuild' (exit $TS_FRESHNESS_RC)"
        echo "$TS_FRESHNESS_OUT"
        return 1
    fi

    guard_rc=0
    ts_cargo_build_fixture "$fix" "$cargo_out" || guard_rc=$?
    case "$guard_rc" in 0) ;; "$TS_INFRA_RC") return "$TS_INFRA_RC" ;; *) return 1 ;; esac
    local after
    after=$(ts_sha256 "$out/src/parser.c" 2>/dev/null) || after=""
    if [ "$after" != "$(ts_sha256 "$parser_b")" ]; then
        echo ""
        echo "  ASSERTION FAILED: after ensure and a build, \$OUT_DIR/src/parser.c is not grammar B's"
        return 1
    fi

    run_ts_freshness check "$fix/target" "$fix"
    if [ "$TS_FRESHNESS_RC" -ne 0 ]; then
        echo ""
        echo "  ASSERTION FAILED: check still STALE after ensure and a build (exit $TS_FRESHNESS_RC)"
        echo "$TS_FRESHNESS_OUT"
        return 1
    fi
}

test_generate_fixture_helper_allocates_no_temp_of_its_own() {
    # A fixture helper fills the empty dir its caller made and registered for
    # cleanup, and allocates nothing else. The old shape mktemp'd inside the
    # helper and appended its `rm -rf` to CLEANUP_ACTIONS there; every caller ran
    # it as `fix=$(helper)`, so that append died with the command-substitution
    # subshell and each run leaked a full copy of scripts/ into /tmp (#10044).
    # What a helper allocates is observable: it is whatever lands under TMPDIR.
    local target
    target=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$target'")

    ts_assert_fills_only_given_dir "$target" mk_ts_generate_fixture "$target" || return 1
    assert_file_exists "$target/scripts/tree-sitter-generate.sh" || return 1
    assert_file_exists "$target/tree-sitter-reify/grammar.js" || return 1
}

test_verify_fixture_helper_allocates_no_temp_of_its_own() {
    # The same contract as test_generate_fixture_helper_allocates_no_temp_of_its_own,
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

test_masked_path_dir_helper_allocates_no_temp_of_its_own() {
    # The same contract as test_generate_fixture_helper_allocates_no_temp_of_its_own,
    # for the PATH shim. Its dir must also be a faithful mask: the named binary
    # gone, the rest of the toolchain still resolving.
    local target
    target=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$target'")

    ts_assert_fills_only_given_dir "$target" ts_masked_path_dir "$target" sha256sum || return 1
    if [ -z "$(ls -A "$target")" ]; then
        echo ""
        echo "  ASSERTION FAILED: the masked PATH dir is empty: $target"
        return 1
    fi
    assert_cmd_fails "sha256sum is masked out of the shim" \
        env PATH="$target" bash -c 'command -v sha256sum' || return 1
    assert_cmd_success "ls still resolves through the shim" \
        env PATH="$target" bash -c 'command -v ls' || return 1
}

# --- Main ---
run_tests "$@"
