#!/usr/bin/env bash
# run-all-bucket: pool
# test_tree_sitter_build_rs.sh (task #11181): every case builds its own
# mk_ts_build_fixture crate in its own mktemp target. Its top `cargo fetch
# --locked` writes only the host-shared CARGO_HOME, under cargo's own
# package-cache lock, as the pool member test_run_gui_scripts.sh's fetch does.
# A long pool member, weighted in run-all-spawn-weights.manifest.
# ts_case (tree_sitter_test_lib.sh) FAILs any case that moves, rewrites or
# replaces a lane build input.
#
# tree-sitter-reify/build.rs and build_support.rs — generation into $OUT_DIR/src
# (#9896), on a hermetic fixture crate that runs the real build.rs and
# build_support.rs with the real tree-sitter CLI and cargo: what the build script
# writes, reads, watches and stamps, that damage to OUT_DIR or a grammar or CLI
# change regenerates, that nothing in tree-sitter-reify/src reruns or feeds the
# build, and that scripts/tree-sitter-freshness.sh detects and repairs an archive
# cargo declined to rebuild.
#
# Every case builds its own fixture crate in its own target dir, so this lane's
# tree-sitter-reify/ and target/ are never touched (#10144). Each fixture build
# runs under a 300 s bound; a build killed by it reaches no verdict, and the
# member ends INFRASTRUCTURE (exit 75). The case runner is
# tree_sitter_test_lib.sh's.
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -f "$SCRIPT_DIR/tree_sitter_test_lib.sh" ] || { echo "ERROR: tree_sitter_test_lib.sh not found at $SCRIPT_DIR/tree_sitter_test_lib.sh"; exit 1; }
source "$SCRIPT_DIR/tree_sitter_test_lib.sh"
# cargo_inputs_fetch. The mk_ts_build_fixture crates build --offline with
# `cc = "1"` and no Cargo.lock, so they resolve against CARGO_HOME, which the
# fetch below fills from the workspace's Cargo.lock. Rationale:
# tests/infra/README.md, "Cargo registry inputs: a verdict never depends on the
# cache".
[ -f "$SCRIPT_DIR/cargo_inputs_lib.sh" ] || { echo "ERROR: cargo_inputs_lib.sh not found at $SCRIPT_DIR/cargo_inputs_lib.sh"; exit 1; }
source "$SCRIPT_DIR/cargo_inputs_lib.sh"
trap cleanup EXIT

echo ""
echo "--- Cargo inputs ---"
TS_HOST=$(rustc -vV 2>/dev/null | sed -n 's/^host: //p') || TS_HOST=""
assert "the host triple reads from rustc -vV" test -n "$TS_HOST"
if [ -n "$TS_HOST" ]; then
    assert_infra_input "the registry holds the workspace's locked inputs for $TS_HOST (cargo fetch --locked)" \
        "$CARGO_INPUTS_UNAVAILABLE_RC" \
        cargo_inputs_fetch --target "$TS_HOST" --manifest-path "$REPO_ROOT/Cargo.toml"
fi
# Every case builds against those inputs: without them each would only restate
# this FAIL.
[ "$FAIL" -eq 0 ] || test_summary

# --- Fixture helpers ---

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
# --offline against the inputs the fetch at the top of this file put in
# CARGO_HOME (cc, and the libc reify-exec-lookup needs, are both in the
# workspace's Cargo.lock). The real build.rs calls reify-exec-lookup, so the
# fixture build-depends on this checkout's copy by path.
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
        echo "  tree-sitter generate failed on $1"
        return 1
    fi
}

# ts_fixture_build <fixture>
#
# The one command line of a fixture build: an offline `cargo build` of a
# mk_ts_build_fixture crate under a 300 s bound. CARGO_TARGET_DIR is pinned to
# <fixture>/target, where ts_fixture_out_dir looks, so an ambient one can neither
# hide the build nor make fixtures share a target dir. The build also runs with
# no compiler wrapper: the member tests build.rs, not caching, and an inherited
# sccache wrapper may name a server outside this checkout's mount namespace (a
# CANON verify under host cache policy `incremental`) that cannot compile the
# fixture's path dependency. The wrapper variables are set to the empty string,
# never unset: cargo reads an empty one as "no wrapper" and lets it override a
# `build.rustc-wrapper` from any cargo config it reads (the repo's
# .cargo/config.toml, CARGO_HOME's), which an unset variable would leave in force.
ts_fixture_build() {
    timeout 300 env RUSTC_WRAPPER= CARGO_BUILD_RUSTC_WRAPPER= \
        RUSTC_WORKSPACE_WRAPPER= CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER= \
        CARGO_TARGET_DIR="$1/target" \
        cargo build --offline --manifest-path "$1/Cargo.toml"
}

# ts_cargo_build_fixture <desc> <fixture> <out_file> || return $?
#
# ts_fixture_build as an asserted step: <desc> PASSes on a build, FAILs with the
# build's output otherwise, and a build killed by its bound returns TS_INFRA_RC
# unasserted, for the case to pass up.
ts_cargo_build_fixture() {
    ts_assert_cargo "$1" "$3" ts_fixture_build "$2"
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
        echo "  expected exactly one $1/target/debug/build/tree-sitter-reify-*/out/libtree_sitter_reify.a, found ${#found[@]}" >&2
        return 1
    fi
    printf '%s' "${found[0]}"
}

# ts_fixture_build_script <fixture>
#
# The fixture's compiled build script: the one
# target/debug/build/tree-sitter-reify-*/build-script-build, which sits beside
# the run dir holding `output`. Fails naming the glob unless there is exactly one.
ts_fixture_build_script() {
    local -a found=()
    local s
    for s in "$1"/target/debug/build/tree-sitter-reify-*/build-script-build; do
        [ -f "$s" ] && [ -x "$s" ] && found+=("$s")
    done
    if [ "${#found[@]}" -ne 1 ]; then
        echo "  expected exactly one executable $1/target/debug/build/tree-sitter-reify-*/build-script-build, found ${#found[@]}" >&2
        return 1
    fi
    printf '%s' "${found[0]}"
}

# ts_tree_listing <dir> — every path under <dir> with its size, sorted.
ts_tree_listing() {
    ( cd "$1" && find . -mindepth 1 -printf '%P %s\n' | LC_ALL=C sort )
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
# Stamp every entry under <dir> except target/ and <dir> itself to 2020-01-01,
# reproducing what scripts/seed-warm-lane.sh does to a lane (measured in
# _lane-26: every entry under tree-sitter-reify/src/ reads `Jan  1  2020`). A
# root dated 2020 makes a leaked fixture look years old to any mtime-based
# cleanup.
#
# LOAD-BEARING, not decoration. Without it the stale parser.c would carry a
# mtime of NOW — newer than .grammar_hash.stamp — and build.rs's OLD condition 4
# would have forced a regeneration, making the cases below pass for the wrong
# reason. Normalizing is what renders that heuristic inert and leaves content as
# the only signal.
ts_normalize_lane_mtimes() {
    find "$1" -mindepth 1 -path "$1/target" -prune -o -print0 \
        | xargs -0 -r touch -d '2020-01-01 00:00:00'
}

# --- Predicates (for assert; each prints what it saw when it fails) ---

# ts_watch_set_is <build-script output file> <expected path...>
#
# The script's `cargo:rerun-if-changed` set, read from cargo's verbatim capture of
# its stdout, is exactly <expected path...>.
ts_watch_set_is() {
    local output="$1" watched expected missing extra
    shift
    watched=$(sed -n -E 's/^cargo::?rerun-if-changed=//p' "$output" | LC_ALL=C sort -u)
    expected=$(printf '%s\n' "$@" | LC_ALL=C sort -u)
    missing=$(LC_ALL=C comm -23 <(printf '%s\n' "$expected") <(printf '%s\n' "$watched"))
    extra=$(LC_ALL=C comm -13 <(printf '%s\n' "$expected") <(printf '%s\n' "$watched"))
    [ -z "$missing" ] && [ -z "$extra" ] && return 0
    echo "from $output"
    [ -z "$missing" ] || { echo "--- missing ---"; printf '%s\n' "$missing"; }
    [ -z "$extra" ] || { echo "--- extra ---"; printf '%s\n' "$extra"; }
    return 1
}

# ts_watch_set_has <build-script output file> <path> — the script emits
# `cargo:rerun-if-changed=<path>`.
ts_watch_set_has() {
    grep -qxF "cargo:rerun-if-changed=$2" "$1" && return 0
    echo "expected: cargo:rerun-if-changed=$2"
    echo "--- rerun-if-changed lines of $1 ---"
    grep rerun-if-changed "$1" || true
    return 1
}

# ts_stamp_is_the_shell_fingerprint <stamp> <ts_dir>
#
# <stamp> is byte-identical to what scripts/tree-sitter-freshness.sh
# --print-fingerprint computes for <ts_dir>. If the two can drift, every `check`
# verdict is meaningless.
ts_stamp_is_the_shell_fingerprint() {
    cmp -s "$1" <(REIFY_TS_FRESHNESS_TS_DIR="$2" bash "$FRESHNESS_SCRIPT" --print-fingerprint) && return 0
    echo "--- stamp ($1) ---"; cat "$1"
    echo "--- shell fingerprint ---"
    REIFY_TS_FRESHNESS_TS_DIR="$2" bash "$FRESHNESS_SCRIPT" --print-fingerprint
    return 1
}

# ts_files_present <dir> <relpath...> — every <relpath> is a file under <dir>.
ts_files_present() {
    local dir="$1" f
    local -a missing=()
    shift
    for f in "$@"; do
        [ -f "$dir/$f" ] || missing+=("$f")
    done
    [ "${#missing[@]}" -eq 0 ] && return 0
    echo "$dir lacks: ${missing[*]}"
    return 1
}

# ts_stamp_lines_follow_the_inputs <stamp> <input...>
#
# One `<64 hex><two spaces><relpath>` line per <input>, in that order. A 40-hex
# digest means build.rs invoked bare `shasum` (SHA-1) instead of `shasum -a 256`.
ts_stamp_lines_follow_the_inputs() {
    local stamp="$1" line i=0
    shift
    local -a inputs=("$@") lines=()
    while IFS= read -r line; do
        lines+=("$line")
    done < "$stamp"
    if [ "${#lines[@]}" -ne "${#inputs[@]}" ]; then
        echo "the stamp has ${#lines[@]} lines, --list-inputs has ${#inputs[@]} paths"
        echo "--- stamp ($stamp) ---"; cat "$stamp"
        echo "--- --list-inputs ---"; printf '%s\n' "${inputs[@]}"
        return 1
    fi
    for i in "${!inputs[@]}"; do
        if [[ ! "${lines[$i]}" =~ ^([0-9a-f]{64})\ \ (.+)$ ]]; then
            echo "stamp line $((i + 1)) is not '<64 hex>  <relpath>':"
            echo "    ${lines[$i]}"
            return 1
        fi
        if [ "${BASH_REMATCH[2]}" != "${inputs[$i]}" ]; then
            echo "stamp line $((i + 1)) names '${BASH_REMATCH[2]}', --list-inputs line $((i + 1)) names '${inputs[$i]}'"
            return 1
        fi
    done
}

# ts_digest_is <expected-digest> <file> — <file> exists and hashes to <expected>.
ts_digest_is() {
    local actual
    actual=$(ts_sha256 "$2" 2>/dev/null) || actual=""
    [ "$actual" = "$1" ] && return 0
    echo "expected: $1"
    echo "actual:   ${actual:-(absent)}"
    return 1
}

# ts_text_differs <a> <b> — <a> and <b> differ; prints the value both hold
# otherwise.
ts_text_differs() {
    [ "$1" != "$2" ] && return 0
    echo "both are: $1"
    return 1
}

# --- Cases ---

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
    require_tree_sitter_cli || return 0

    local va fix cargo_out
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "watch set: the fixture builds" "$fix" "$cargo_out" || return $?

    local out
    out=$(ts_fixture_out_dir "$fix") || return 1
    assert "watch set: the build script's rerun-if-changed set is exactly {grammar.js, src/scanner.c, build_support.rs, the tree-sitter CLI}" \
        ts_watch_set_is "$(dirname "$out")/output" \
        grammar.js src/scanner.c build_support.rs "$(command -v tree-sitter)"

    # ATTESTATION: the stamp must sit beside the archive it describes, and must be
    # byte-identical to what the shell computes.
    local stamp="$out/tree_sitter_inputs.stamp"
    assert "watch set: libtree_sitter_reify.a is in OUT_DIR" test -f "$out/libtree_sitter_reify.a"
    ts_require "watch set: tree_sitter_inputs.stamp sits beside the archive" test -f "$stamp" || return 1
    assert "watch set: build.rs's stamp is byte-identical to tree-sitter-freshness.sh --print-fingerprint" \
        ts_stamp_is_the_shell_fingerprint "$stamp" "$fix"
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
    # The tree-sitter suites refuse a source-text assertion on exactly this
    # reasoning elsewhere too: test_tree_sitter_freshness.sh's
    # test_freshness_script_exists_and_executable extracts and RUNS a helper
    # rather than grep for `set -euo pipefail`, and its
    # test_freshness_target_dir_override_is_a_clean_noop observes an env var's
    # value in a grandchild process rather than grep for its name.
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
    # member's serial cargo builds into any task-scope verify touching that shared
    # lib. The merge gate runs --include-infra, so this arm is always evaluated
    # there; the exposure is one task-scope run, not a coverage hole.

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
    ts_require "shasum-only host: sha256sum does not resolve under the masked PATH" \
        ts_fails env PATH="$mask" bash -c 'command -v sha256sum' || return 1
    # shasum is on the host PATH, so its absence here is a broken fixture, not an
    # unsupported host.
    ts_require "shasum-only host: shasum still resolves under the masked PATH" \
        env PATH="$mask" bash -c 'command -v shasum' || return 1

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

    local va fix cargo_out
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    PATH="$mask" ts_cargo_build_fixture "shasum-only host: the fixture builds under the masked PATH" \
        "$fix" "$cargo_out" || return $?

    local stamp
    stamp="$(ts_fixture_out_dir "$fix")/tree_sitter_inputs.stamp" || return 1
    ts_require "shasum-only host: build.rs wrote a non-empty tree_sitter_inputs.stamp" test -s "$stamp" || return 1

    # (1) A REAL manifest, not the no-hasher sentinel. UNAVAILABLE here is the
    # whole defect: the shell side computes a real fingerprint from shasum, so
    # every archive on such a host becomes permanently unattestable, `check`
    # prints PARTIAL and exits 0, and the guard is a silent no-op for that whole
    # checkout — propagating through CoW lane seeding.
    assert "shasum-only host: the stamp is a manifest, not the literal UNAVAILABLE (build.rs must fall back to 'shasum -a 256' as tree-sitter-freshness.sh does)" \
        ts_text_differs "$(cat "$stamp" 2>/dev/null)" UNAVAILABLE

    # (2) Shape: one <64-hex><two spaces><relpath> line per --list-inputs path,
    # in that order. DERIVED from the script's own input enumeration, so the two
    # sides cannot drift. 40-hex digests (bare `shasum` is SHA-1) fail here.
    local -a inputs=()
    local rel
    while IFS= read -r rel; do
        [ -n "$rel" ] && inputs+=("$rel")
    done < <(bash "$FRESHNESS_SCRIPT" --list-inputs)
    # The expected manifest derives from that enumeration, so an empty one would
    # let the shape check pass on an empty stamp.
    ts_require "shasum-only host: tree-sitter-freshness.sh --list-inputs names at least one input" \
        test "${#inputs[@]}" -gt 0 || return 1
    assert "shasum-only host: the stamp holds one '<64 hex>  <relpath>' line per --list-inputs path, in its order" \
        ts_stamp_lines_follow_the_inputs "$stamp" "${inputs[@]}"

    # (3) The cross-hasher agreement contract in its strongest form: what shasum
    # wrote INSIDE the mask must be byte-identical to what sha256sum computes
    # OUTSIDE it. Anything else and every `check` verdict is meaningless.
    assert "shasum-only host: the shasum-written stamp is byte-identical to tree-sitter-freshness.sh --print-fingerprint (sha256sum)" \
        ts_stamp_is_the_shell_fingerprint "$stamp" "$fix"
}

test_fixture_build_fails_on_a_cold_registry() {
    # A fixture crate whose cc cannot resolve is a FAIL, never a SKIP (#10001): the
    # member fetched the workspace's locked inputs before any case ran, so an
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
    # A timeout's verdict is written to stderr and reaches the member's stream.
    CARGO_HOME="$home" run_guarded_cargo_check "$cargo_out" ts_fixture_build "$fix" || guard_rc=$?
    [ "$guard_rc" -ne "$TS_INFRA_RC" ] || return "$TS_INFRA_RC"
    assert "cold registry: a fixture build on an empty CARGO_HOME FAILs (1)" \
        ts_rc_is 1 "$guard_rc" "$(cat "$cargo_out")"
    assert "cold registry: the build fails on the unresolved dependency ('no matching package')" \
        ts_text_has "$(cat "$cargo_out")" 'no matching package'
}

test_a_fixture_build_timeout_ends_the_suite_with_infrastructure() {
    # The chain from a killed build to the member's verdict, every link real but
    # the clock: a `timeout` shim that exits 124 stands in for a build killed at
    # its bound, so ts_fixture_build's guard sees the kill, the case passes
    # TS_INFRA_RC up, and ts_case ends the member with it, the marker included.
    # test_fixture_build_fails_on_a_cold_registry is the one build case that needs
    # no tree-sitter CLI, so this runs on every host.
    local shim log rc=0
    shim=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$shim'")
    log=$(mktemp) || return 1
    CLEANUP_ACTIONS+=("rm -f '$log'")
    cat > "$shim/timeout" <<'SH'
#!/bin/sh
exit 124
SH
    chmod +x "$shim/timeout" || return 1
    # A subshell with its own counters: the ending it reaches is the one under
    # test, not this member's.
    (
        PASS=0; FAIL=0; PATH="$shim:$PATH"
        ts_case test_fixture_build_fails_on_a_cold_registry
    ) >"$log" 2>&1 || rc=$?
    assert "a fixture build killed by its bound ends the member with exit 75" \
        ts_rc_is 75 "$rc" "$(cat "$log")"
    assert "the member's output carries a column-0 '@@REIFY_INFRA_UNAVAILABLE@@ kind=cargo_timeout rc=124' line" \
        ts_text_has $'\n'"$(cat "$log")" $'\n@@REIFY_INFRA_UNAVAILABLE@@ kind=cargo_timeout rc=124 '
}

test_fixture_build_ignores_an_inherited_compiler_wrapper() {
    # A CANON verify under host cache policy `incremental` inherits
    # RUSTC_WRAPPER=sccache, whose host-global server cannot cd into
    # /opt/reify-canon/ws/crates/reify-exec-lookup (the fixture's path
    # dependency). A stub `sccache` that always fails stands in for that server;
    # it is named `sccache` so cc-rs's rustc_wrapper_fallback routes the fixture's
    # C compiles through it too, as the real wrapper does. This member tests
    # build.rs, not caching, so the fixture must build without any wrapper.
    require_tree_sitter_cli || return 0

    local stub va fix cargo_out
    stub=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$stub'")
    cat > "$stub/sccache" <<'SH'
#!/usr/bin/env bash
echo "$*" >> "$(dirname "$0")/calls.log"
echo "stub sccache: stands in for an sccache server that cannot see this checkout" >&2
exit 1
SH
    chmod +x "$stub/sccache" || return 1
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    RUSTC_WRAPPER="$stub/sccache" CARGO_BUILD_RUSTC_WRAPPER="$stub/sccache" \
        ts_cargo_build_fixture "inherited wrapper: the fixture builds" "$fix" "$cargo_out" || return $?
    assert "inherited wrapper: the stub wrapper ran no compile" test ! -s "$stub/calls.log"
}

test_build_rs_generates_into_out_dir_and_leaves_src_untouched() {
    # build.rs generates into $OUT_DIR/src and compiles from there (#9896), so
    # the package's src/ holds only tracked files and the acquire's git clean
    # has nothing of the build's to delete.
    require_tree_sitter_cli || return 0

    local va fix cargo_out
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "OUT_DIR generation: the fixture builds" "$fix" "$cargo_out" || return $?

    local out
    out=$(ts_fixture_out_dir "$fix") || return 1
    assert "OUT_DIR generation: \$OUT_DIR/src holds every generated file and the scanner copy" \
        ts_files_present "$out/src" parser.c grammar.json node-types.json \
        tree_sitter/alloc.h tree_sitter/array.h tree_sitter/parser.h scanner.c
    ts_assert_outputs_manifest_matches_disk \
        "OUT_DIR generation: \$OUT_DIR/src/.generated_outputs.stamp matches the files on disk" "$out/src"
    assert "OUT_DIR generation: the package's src/ holds exactly lib.rs and scanner.c after a build" \
        ts_text_is $'./lib.rs\n./scanner.c' "$(cd "$fix/src" && find . -mindepth 1 | LC_ALL=C sort)"

    # Without OUT_DIR the build script stops, naming it, and writes nothing to
    # its cwd: there is no source-tree fallback. Run on the build's own compiled
    # script, from a fresh copy of the fixture crate, so this adds no build.
    local script scratch before after rc=0 stderr_file
    if ! script=$(ts_fixture_build_script "$fix"); then
        echo "  OUT_DIR unset: the built fixture has no compiled build script to run"
        return "$TS_INFRA_RC"
    fi
    scratch=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$scratch'")
    cp -a "$fix/Cargo.toml" "$fix/build.rs" "$fix/build_support.rs" "$fix/grammar.js" "$fix/src" "$scratch/" || return 1
    stderr_file=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$stderr_file'")
    before=$(ts_tree_listing "$scratch")
    ( cd "$scratch" && env -u OUT_DIR "$script" ) >/dev/null 2>"$stderr_file" || rc=$?
    after=$(ts_tree_listing "$scratch")
    assert "OUT_DIR unset: the build script exits non-zero" test "$rc" -ne 0
    assert "OUT_DIR unset: its stderr names OUT_DIR" ts_text_has "$(cat "$stderr_file")" "OUT_DIR"
    assert "OUT_DIR unset: it writes nothing to its cwd (no source-tree fallback)" \
        ts_text_is "$before" "$after"
}

test_build_rs_never_reruns_for_or_compiles_src_generated_files() {
    # The cascade-free shape (#9896). The marker is the build-script run's
    # `output`, which cargo rewrites on every run, so an unchanged marker means
    # the script did not run. Nothing the CLI path leaves in src/, and nothing
    # the acquire's git clean removes, may rerun it; and when something else
    # does, src/ must not be what it compiles.
    require_tree_sitter_cli || return 0

    local va fix cargo_out
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "no cascade: the fixture builds" "$fix" "$cargo_out" || return $?

    local out marker archive_mtime
    out=$(ts_fixture_out_dir "$fix") || return 1
    marker=$(ts_fixture_marker "$fix") || return 1
    archive_mtime=$(stat -c %y "$out/libtree_sitter_reify.a") || return 1

    # 1. Nothing changed: a regeneration costs zero extra runs. A watched
    # build-script output is the 8-unit cascade #9896 removes.
    ts_cargo_build_fixture "no cascade (1): a rebuild with nothing changed builds" "$fix" "$cargo_out" || return $?
    assert "no cascade (1): the build after a regeneration does not rerun the build script" \
        ts_text_is "$marker" "$(ts_fixture_marker "$fix")"
    assert "no cascade (1): the build after a regeneration leaves the archive in place" \
        ts_text_is "$archive_mtime" "$(stat -c %y "$out/libtree_sitter_reify.a")"

    # 2. What tree-sitter-generate.sh's CLI path leaves in src/.
    ts_poison_src_cli_path_files "$fix/src" || return 1
    ts_cargo_build_fixture "no cascade (2): a build over src/'s CLI-path files builds" "$fix" "$cargo_out" || return $?
    assert "no cascade (2): files the CLI path wrote into src/ do not rerun the build script" \
        ts_text_is "$marker" "$(ts_fixture_marker "$fix")"

    # 3. The acquire's git clean removes them again.
    ts_remove_src_cli_path_files "$fix/src"
    ts_cargo_build_fixture "no cascade (3): a build after git clean builds" "$fix" "$cargo_out" || return $?
    assert "no cascade (3): deleting src/'s generated files does not rerun the build script" \
        ts_text_is "$marker" "$(ts_fixture_marker "$fix")"

    # 4. Re-poison, then rerun the script with grammar.js's content unchanged. A
    # successful build proves neither parser.c nor scanner.c's quote include
    # resolved into src/: a build that compiles anything from the poisoned src/
    # fails with #error.
    ts_poison_src_cli_path_files "$fix/src" || return 1
    local parser_mtime
    parser_mtime=$(stat -c %y "$out/src/parser.c") || return 1
    touch "$fix/grammar.js"
    ts_cargo_build_fixture "no cascade (4): a rerun over a poisoned src/ compiles nothing from it" "$fix" "$cargo_out" || return $?
    # Otherwise this step proved nothing about what a run compiles.
    assert "no cascade (4): touching grammar.js reruns the build script" \
        ts_text_differs "$marker" "$(ts_fixture_marker "$fix")"
    assert "no cascade (4): a rerun with an unchanged grammar and CLI does not regenerate \$OUT_DIR/src/parser.c" \
        ts_text_is "$parser_mtime" "$(stat -c %y "$out/src/parser.c")"
}

test_build_rs_reruns_cleanly_when_src_scanner_c_is_read_only() {
    # fs::copy carries src/scanner.c's mode onto build.rs's $OUT_DIR copy, so a
    # read-only checkout (0444) leaves a copy the next run cannot reopen for
    # writing. The script removes and rewrites the copy instead (#9896); a rerun
    # over a copy made from a 0444 scanner.c must still succeed.
    require_tree_sitter_cli || return 0

    local va fix cargo_out
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")

    # Read-only before the FIRST build: chmod moves only ctime and cargo's
    # rerun-if-changed compares mtimes, so a later chmod would rerun nothing.
    chmod 0444 "$fix/src/scanner.c" || return 1
    if [ -w "$fix/src/scanner.c" ]; then
        echo "  SKIP: mode 0444 does not deny this user a write (running as root?), so no copy can block a rerun"
        return 0
    fi

    ts_cargo_build_fixture "read-only scanner.c: the first build succeeds" "$fix" "$cargo_out" || return $?

    local out marker
    out=$(ts_fixture_out_dir "$fix") || return 1
    ts_require "read-only scanner.c: the first build copied it into \$OUT_DIR/src" test -f "$out/src/scanner.c" || return 1
    marker=$(ts_fixture_marker "$fix") || return 1

    touch "$fix/grammar.js" || return 1
    ts_cargo_build_fixture "read-only scanner.c: the rerun over the first run's copy succeeds" "$fix" "$cargo_out" || return $?
    # Otherwise no run replaced an existing copy of the read-only scanner.c and
    # this proved nothing.
    assert "read-only scanner.c: touching grammar.js reruns the build script" \
        ts_text_differs "$marker" "$(ts_fixture_marker "$fix")"
}

test_build_rs_regenerates_a_deleted_or_modified_out_dir_output() {
    # build.rs watches nothing in OUT_DIR (#9896), so damage there is repaired
    # whenever the script next runs. The `touch` of grammar.js, content
    # unchanged, is that rerun: what ensure's force or a scanner.c edit
    # supplies. Without it the script legitimately does not run. Covers the
    # #6992 foreign-grammar parser and the #9741 header deletions.
    require_tree_sitter_cli || return 0

    local va vb fix cargo_out
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    vb=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$vb'")
    ts_write_grammar_variant "$va" a
    ts_write_grammar_variant "$vb" b
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "OUT_DIR repair: the fixture builds" "$fix" "$cargo_out" || return $?

    local out hash_a hash_b parser_b
    out=$(ts_fixture_out_dir "$fix") || return 1
    ts_require "OUT_DIR repair: the build wrote \$OUT_DIR/src/parser.c" test -f "$out/src/parser.c" || return 1
    hash_a=$(ts_sha256 "$out/src/parser.c") || { echo "  SKIP: no hasher"; return 0; }
    parser_b=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$parser_b'")
    ts_reference_parser "$vb" "$parser_b" || return 1
    parser_b="$parser_b/src/parser.c"
    hash_b=$(ts_sha256 "$parser_b")
    # Otherwise no step below could tell a repaired parser from a foreign one.
    ts_require "OUT_DIR repair: the two grammar variants produce different parser.c" \
        ts_text_differs "$hash_a" "$hash_b" || return 1

    local -a headers=()
    local h
    for h in "$out"/src/tree_sitter/*.h; do
        [ -f "$h" ] && headers+=("tree_sitter/${h##*/}")
    done
    ts_require "OUT_DIR repair: a successful build leaves \$OUT_DIR/src/tree_sitter/*.h" \
        test "${#headers[@]}" -gt 0 || return 1

    local -a victims=("rm:parser.c" "foreign:parser.c" "rm:grammar.json")
    for h in "${headers[@]}"; do victims+=("rm:$h"); done
    victims+=("rm:tree_sitter")

    local victim marker
    for victim in "${victims[@]}"; do
        case "$victim" in
            rm:*)      rm -rf "$out/src/${victim#rm:}" ;;
            foreign:*) cp "$parser_b" "$out/src/${victim#foreign:}" || return 1 ;;
        esac
        ts_normalize_lane_mtimes "$fix"
        touch "$fix/grammar.js"
        marker=$(ts_fixture_marker "$fix") || return 1

        ts_cargo_build_fixture "OUT_DIR repair ($victim): the build after it succeeds" "$fix" "$cargo_out" || return $?
        assert "OUT_DIR repair ($victim): touching grammar.js reruns the build script" \
            ts_text_differs "$marker" "$(ts_fixture_marker "$fix")"
        assert "OUT_DIR repair ($victim): \$OUT_DIR/src/parser.c is grammar A's again" \
            ts_digest_is "$hash_a" "$out/src/parser.c"
        assert "OUT_DIR repair ($victim): every \$OUT_DIR/src/tree_sitter header is back" \
            ts_files_present "$out/src" "${headers[@]}"
        ts_assert_outputs_manifest_matches_disk \
            "OUT_DIR repair ($victim): \$OUT_DIR/src/.generated_outputs.stamp matches the files on disk" "$out/src"
    done

    # A grammar change reruns the script through cargo's own trigger.
    cp "$vb" "$fix/grammar.js" || return 1
    ts_cargo_build_fixture "OUT_DIR repair (grammar B): the build succeeds" "$fix" "$cargo_out" || return $?
    assert "OUT_DIR repair (grammar B): \$OUT_DIR/src/parser.c is grammar B's" \
        ts_digest_is "$hash_b" "$out/src/parser.c"
    assert "OUT_DIR repair (grammar B): tree_sitter_inputs.stamp attests grammar B" \
        ts_text_is "$(ts_sha256 "$vb")" \
        "$(awk '$2 == "grammar.js" {print $1}' "$out/tree_sitter_inputs.stamp" 2>/dev/null || true)"
}

test_build_rs_watches_the_cli_and_regenerates_on_a_version_change() {
    # The generation key holds the CLI's version line, and the resolved CLI is
    # watched, so a `cargo install` upgrade reruns the script and regenerates
    # (#9896). The shim reports another version and otherwise forwards every
    # argument, `--abi 14 -o ...` included, to the real CLI.
    require_tree_sitter_cli || return 0

    local va fix cargo_out
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "CLI watch: the fixture builds" "$fix" "$cargo_out" || return $?

    local out real shim parser_mtime marker
    out=$(ts_fixture_out_dir "$fix") || return 1
    ts_require "CLI watch: the build wrote \$OUT_DIR/src/parser.c" test -f "$out/src/parser.c" || return 1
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
    PATH="$shim:$PATH" ts_cargo_build_fixture "CLI watch: a build with another CLI version succeeds" "$fix" "$cargo_out" || return $?
    assert "CLI watch: a CLI reporting another version regenerates \$OUT_DIR/src/parser.c (the key names the CLI that generated it)" \
        ts_text_differs "$parser_mtime" "$(stat -c %y "$out/src/parser.c")"
    assert "CLI watch: the build script watches the CLI it resolved" \
        ts_watch_set_has "$(dirname "$out")/output" "$shim/tree-sitter"

    marker=$(ts_fixture_marker "$fix") || return 1
    touch "$shim/tree-sitter"
    PATH="$shim:$PATH" ts_cargo_build_fixture "CLI watch: a build after touching the CLI succeeds" "$fix" "$cargo_out" || return $?
    assert "CLI watch: touching the resolved CLI alone reruns the build script" \
        ts_text_differs "$marker" "$(ts_fixture_marker "$fix")"

    marker=$(ts_fixture_marker "$fix") || return 1
    PATH="$shim:$PATH" ts_cargo_build_fixture "CLI watch: a build with nothing changed succeeds" "$fix" "$cargo_out" || return $?
    assert "CLI watch: a build with nothing changed does not rerun the build script" \
        ts_text_is "$marker" "$(ts_fixture_marker "$fix")"
}

test_freshness_detects_and_repairs_a_stale_archive() {
    # End to end on the hermetic fixture: grammar.js's content changes while its
    # mtime is rewound, the warm-lane signature, so cargo links the stale
    # archive. `check` must see it and `ensure` must cure it. The fixture is
    # both TS_DIR and TARGET_DIR's parent, so the lane's tree and target/ are
    # never read or written.
    require_tree_sitter_cli || return 0

    local va vb fix cargo_out
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    vb=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$vb'")
    ts_write_grammar_variant "$va" a
    ts_write_grammar_variant "$vb" b
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    cargo_out=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$cargo_out'")
    ts_cargo_build_fixture "stale archive: the fixture builds" "$fix" "$cargo_out" || return $?

    local out dir_name parser_b
    out=$(ts_fixture_out_dir "$fix") || return 1
    dir_name=$(basename "$(dirname "$out")")
    parser_b=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$parser_b'")
    ts_reference_parser "$vb" "$parser_b" || return 1
    parser_b="$parser_b/src/parser.c"

    run_ts_freshness check "$fix/target" "$fix"
    ts_require "stale archive: check on a freshly built fixture exits 0" ts_freshness_rc_is 0 || return 1

    local witness marker
    witness=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$witness'")
    touch -r "$fix/grammar.js" "$witness" || return 1
    cp "$vb" "$fix/grammar.js" || return 1
    touch -r "$witness" "$fix/grammar.js" || return 1

    marker=$(ts_fixture_marker "$fix") || return 1
    ts_cargo_build_fixture "stale archive: a build over the rewound grammar.js succeeds" "$fix" "$cargo_out" || return $?
    # Otherwise no stale archive is linked and the rest of this case is vacuous.
    ts_require "stale archive: the rewound grammar.js does not rerun the build script" \
        ts_text_is "$marker" "$(ts_fixture_marker "$fix")" || return 1

    run_ts_freshness check "$fix/target" "$fix"
    assert "stale archive: check detects the stale archive (exit 1)" ts_freshness_rc_is 1
    assert "stale archive: the STALE verdict names the stale archive's build dir" ts_freshness_says "$dir_name"
    assert "stale archive: the STALE verdict names 'first differing input: grammar.js'" \
        ts_freshness_says "first differing input: grammar.js"

    run_ts_freshness ensure "$fix/target" "$fix"
    assert "stale archive: ensure exits 0" ts_freshness_rc_is 0
    assert "stale archive: ensure reports 'forcing rebuild'" ts_freshness_says "forcing rebuild"

    ts_cargo_build_fixture "stale archive: the build after ensure succeeds" "$fix" "$cargo_out" || return $?
    assert "stale archive: after ensure and a build, \$OUT_DIR/src/parser.c is grammar B's" \
        ts_digest_is "$(ts_sha256 "$parser_b")" "$out/src/parser.c"

    run_ts_freshness check "$fix/target" "$fix"
    assert "stale archive: check passes after ensure and a build (exit 0)" ts_freshness_rc_is 0
}

test_masked_path_dir_helper_allocates_no_temp_of_its_own() {
    # The same contract as test_tree_sitter_generate_stamp.sh's
    # test_generate_fixture_helper_allocates_no_temp_of_its_own, for the PATH
    # shim. Its dir must also be a faithful mask: the named binary gone, the rest
    # of the toolchain still resolving.
    local target
    target=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$target'")

    ts_assert_fills_only_given_dir "$target" ts_masked_path_dir "$target" sha256sum
    assert "ts_masked_path_dir filled its dir" test -n "$(ls -A "$target")"
    assert "sha256sum is masked out of the shim" \
        ts_fails env PATH="$target" bash -c 'command -v sha256sum'
    assert "ls still resolves through the shim" \
        env PATH="$target" bash -c 'command -v ls'
}

test_normalize_lane_mtimes_stamps_the_copies_not_the_fixture_root() {
    # The stamp belongs to what a lane holds, not to the temp dir itself: a
    # fixture root dated 2020 would look years old to any mtime-based cleanup.
    local va fix stamp
    va=$(mktemp); CLEANUP_ACTIONS+=("rm -f '$va'")
    ts_write_grammar_variant "$va" a
    fix=$(mktemp -d); CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_build_fixture "$fix" "$va" || return 1
    mkdir -p "$fix/target/debug" || return 1
    touch "$fix/target/debug/marker" || return 1

    ts_normalize_lane_mtimes "$fix" || return 1

    stamp=$(date -d '2020-01-01 00:00:00' +%s) || return 1
    local rel
    for rel in grammar.js src src/scanner.c; do
        assert "lane mtimes: $rel is stamped 2020-01-01" \
            ts_text_is "$stamp" "$(stat -c %Y "$fix/$rel")"
    done
    assert "lane mtimes: target/debug/marker keeps its own mtime" \
        ts_text_differs "$stamp" "$(stat -c %Y "$fix/target/debug/marker")"
    assert "lane mtimes: the fixture root keeps its own mtime" \
        ts_text_differs "$stamp" "$(stat -c %Y "$fix")"
}

# --- Main ---
ts_run_cases \
    test_build_rs_watches_all_compiled_inputs \
    test_build_rs_stamps_a_real_manifest_on_a_shasum_only_host \
    test_fixture_build_fails_on_a_cold_registry \
    test_a_fixture_build_timeout_ends_the_suite_with_infrastructure \
    test_fixture_build_ignores_an_inherited_compiler_wrapper \
    test_build_rs_generates_into_out_dir_and_leaves_src_untouched \
    test_build_rs_never_reruns_for_or_compiles_src_generated_files \
    test_build_rs_reruns_cleanly_when_src_scanner_c_is_read_only \
    test_build_rs_regenerates_a_deleted_or_modified_out_dir_output \
    test_build_rs_watches_the_cli_and_regenerates_on_a_version_change \
    test_freshness_detects_and_repairs_a_stale_archive \
    test_masked_path_dir_helper_allocates_no_temp_of_its_own \
    test_normalize_lane_mtimes_stamps_the_copies_not_the_fixture_root \
    -- "$@"
test_summary
