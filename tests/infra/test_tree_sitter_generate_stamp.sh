#!/usr/bin/env bash
#
# scripts/tree-sitter-generate.sh — the script that writes tree-sitter-reify/src
# for the `tree-sitter parse` CLI: that it runs and refuses to run without a
# grammar, the stamps it writes (.grammar_hash.stamp and the
# .generated_outputs.stamp content manifest), when it regenerates, what a
# failed generate or a failed attestation leaves behind, and that every file it
# writes stays untracked and ignored.
#
# Most cases drive the real script in a mktemp fixture (mk_ts_generate_fixture).
# Two act on this lane's own tree: test_generate_script_fails_without_grammar
# moves the tracked grammar.js aside and test_generate_script_succeeds_normally
# regenerates src/, which is why this member runs intra-run-serial. The case
# runner is tree_sitter_test_lib.sh's.
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -f "$SCRIPT_DIR/tree_sitter_test_lib.sh" ] || { echo "ERROR: tree_sitter_test_lib.sh not found at $SCRIPT_DIR/tree_sitter_test_lib.sh"; exit 1; }
source "$SCRIPT_DIR/tree_sitter_test_lib.sh"
trap cleanup EXIT

GENERATE_SCRIPT="$REPO_ROOT/scripts/tree-sitter-generate.sh"

# The three grammar outputs .gitignore must list and git must not track.
TS_GRAMMAR_OUTPUTS=(
    tree-sitter-reify/src/parser.c
    tree-sitter-reify/src/grammar.json
    tree-sitter-reify/src/node-types.json
)

# --- Fixture helpers ---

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

# ts_generate_outputs_stamp <fixture-root> — path to the content-manifest stamp.
ts_generate_outputs_stamp() {
    printf '%s' "$1/tree-sitter-reify/src/.generated_outputs.stamp"
}

# ts_generate_grammar_stamp <fixture-root> — path to the grammar-hash stamp.
ts_generate_grammar_stamp() {
    printf '%s' "$1/tree-sitter-reify/src/.grammar_hash.stamp"
}

# ts_not_tracked <relpath> — git tracks nothing at <relpath>.
ts_not_tracked() {
    local tracked
    tracked=$(git -C "$REPO_ROOT" ls-files -- "$1")
    [ -z "$tracked" ] && return 0
    echo "tracked: $tracked"
    return 1
}

# ts_untracked_and_ignored <relpath...> — every path is untracked AND ignored;
# prints the offenders otherwise.
ts_untracked_and_ignored() {
    local rel
    local -a tracked=() unignored=()
    for rel in "$@"; do
        if git -C "$REPO_ROOT" ls-files --error-unmatch -- "$rel" >/dev/null 2>&1; then
            tracked+=("$rel")
        fi
        if ! git -C "$REPO_ROOT" check-ignore -q -- "$rel"; then
            unignored+=("$rel")
        fi
    done
    [ "${#tracked[@]}" -eq 0 ] && [ "${#unignored[@]}" -eq 0 ] && return 0
    [ "${#tracked[@]}" -eq 0 ] || echo "tracked:     ${tracked[*]}"
    [ "${#unignored[@]}" -eq 0 ] || echo "not ignored: ${unignored[*]}"
    return 1
}

# ts_matches_sha256_shape <text> — exactly 64 lowercase hex characters.
ts_matches_sha256_shape() {
    [[ "$1" =~ ^[0-9a-f]{64}$ ]] && return 0
    echo "got: $1"
    return 1
}

# ts_regenerated <output> — a run's output says it regenerated: "generated parser
# files", and never "up to date".
ts_regenerated() {
    [[ "$1" == *"generated parser files"* && "$1" != *"up to date"* ]] && return 0
    echo "expected 'generated parser files' and no 'up to date':"
    printf '%s\n' "$1"
    return 1
}

# --- Cases ---

test_generate_script_exists_and_executable() {
    assert "tree-sitter-generate.sh exists" test -f "$GENERATE_SCRIPT"
    assert "tree-sitter-generate.sh is executable" test -x "$GENERATE_SCRIPT"
}

test_generate_script_fails_without_grammar() {
    # Negative case: tree-sitter-generate.sh must exit non-zero when grammar.js
    # is missing.
    local grammar="$TS_DIR/grammar.js"

    # The backup lives OUTSIDE the tracked source tree. grammar.js is TRACKED
    # (unlike the gitignored src/parser.c), so with an in-tree backup, while
    # this case ran `git status --short` reported BOTH ` D
    # tree-sitter-reify/grammar.js` — a tracked-file deletion — and an untracked
    # tree-sitter-reify/grammar.js.bak (`git check-ignore` exits 1 on it; the
    # .gitignore covers src/parser.c and *.o, not *.bak). The lane cleanliness
    # guards, the lane audit and scripts/land.sh all read that as a dirty worktree.
    local bakdir backup
    bakdir=$(mktemp -d) || return 1
    backup="$bakdir/grammar.js.orig"
    # Registered BEFORE the move, so an interrupt in the gap cannot leave the tree
    # with grammar.js gone and no registered restore; the file at risk is
    # tracked. Restore is registered AHEAD of the `rm -rf` since cleanup replays
    # in insertion order. `mv -f` is atomic and self-consuming.
    CLEANUP_ACTIONS+=("mv -f '$backup' '$grammar'")
    CLEANUP_ACTIONS+=("rm -rf '$bakdir'")
    # `|| return 1`: errexit is off inside a case (ts_case runs it under `||`), so
    # an unchecked mv would fail silently and the assertion below would then be
    # checking the script against a grammar.js that is still present.
    mv "$grammar" "$backup" || return 1

    assert "the generate script fails without grammar.js" ts_fails "$GENERATE_SCRIPT"
}

test_generate_script_succeeds_normally() {
    # Positive baseline: tree-sitter-generate.sh succeeds on this lane's tree with
    # grammar.js present, producing every grammar output.
    require_tree_sitter_cli || return 0
    assert "the generate script succeeds with grammar.js present" "$GENERATE_SCRIPT"
    local rel
    for rel in "${TS_GRAMMAR_OUTPUTS[@]}"; do
        assert "the generate script wrote $rel" test -f "$REPO_ROOT/$rel"
    done
}

test_gitignore_excludes_generated_files() {
    # .gitignore must list every tree-sitter grammar output.
    local gitignore="$REPO_ROOT/.gitignore"
    assert ".gitignore exists" test -f "$gitignore"
    local rel
    for rel in "${TS_GRAMMAR_OUTPUTS[@]}"; do
        assert ".gitignore lists $rel" grep -qF "$rel" "$gitignore"
    done
}

test_generated_files_not_tracked() {
    # The grammar outputs must NOT be tracked by git.
    local rel
    for rel in "${TS_GRAMMAR_OUTPUTS[@]}"; do
        assert "$rel is not tracked by git" ts_not_tracked "$rel"
    done
}

test_generate_outputs_are_untracked_and_ignored() {
    # Every file the real script and CLI write under src/ must be untracked AND
    # ignored, or a generate dirties the checkout whenever the CLI's bytes differ
    # from committed ones. The set is whatever a real generate wrote into an empty
    # src/, so a header a future CLI adds is covered.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1
    ts_require "untracked outputs: a forced generate succeeds in the fixture" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1

    local src="$fix/tree-sitter-reify/src"
    local -a written=()
    local f
    while IFS= read -r f; do
        written+=("tree-sitter-reify/src/${f#"$src"/}")
    done < <(find "$src" -type f | LC_ALL=C sort)

    # Without both the case would be vacuous.
    assert "untracked outputs: the generate wrote parser.c" \
        ts_text_has "${written[*]:-}" "tree-sitter-reify/src/parser.c"
    assert "untracked outputs: the generate wrote a src/tree_sitter/*.h" \
        ts_text_has "${written[*]:-}" "tree-sitter-reify/src/tree_sitter/"
    assert "untracked outputs: every file the generate wrote is untracked and ignored" \
        ts_untracked_and_ignored "${written[@]}"
}

test_generate_writes_a_content_manifest_for_its_outputs() {
    # (a) `#6992`. The script used to write ONE stamp — sha256(grammar.js) — and
    # then declare "up to date" on nothing more than the three outputs EXISTING.
    # Nothing attested their bytes, so a parser.c belonging to a different grammar
    # rode along on a stamp that was, in its own terms, perfectly correct.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1
    ts_require "content manifest: a forced generate succeeds in the fixture" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1

    # Exactly the three EXPECTED_OUTPUTS, sorted, every hash matching the file
    # actually on disk — checked by the SAME verifier that checks the manifest
    # build.rs writes.
    ts_assert_outputs_manifest_matches_disk \
        "content manifest: .generated_outputs.stamp names exactly the outputs on disk, by hash" \
        "$fix/tree-sitter-reify/src"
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
    ts_require "grammar stamp: a forced generate succeeds in the fixture" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1

    local stamp content expected
    stamp=$(ts_generate_grammar_stamp "$fix")
    assert "grammar stamp: .grammar_hash.stamp is non-empty" test -s "$stamp"
    content=$(cat "$stamp" 2>/dev/null || true)
    assert "grammar stamp: .grammar_hash.stamp is exactly 64 hex chars" \
        ts_matches_sha256_shape "$content"
    expected=$(ts_sha256 "$fix/tree-sitter-reify/grammar.js") || {
        echo "  SKIP: no sha256sum/shasum on PATH"; return 0
    }
    assert "grammar stamp: .grammar_hash.stamp equals sha256(grammar.js)" \
        ts_text_is "$expected" "$content"
}

test_generate_regenerates_when_parser_c_is_corrupt() {
    # (c) THE MEASURED STATE, driven through the real script.
    #
    # Corrupt src/parser.c while leaving .grammar_hash.stamp perfectly correct,
    # then re-run WITHOUT --force. Before #6992 the script printed "up to date
    # (grammar.js unchanged)" and exited 0, because its staleness check asked
    # only whether the outputs EXISTED. That is the false GREEN both measurements
    # hit: a stamp that is true about grammar.js and silent about the parser. The
    # grammar hash still matches, so only a CONTENT check can see this.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1
    ts_require "corrupt parser.c: the baseline generate succeeds" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1

    local parser="$fix/tree-sitter-reify/src/parser.c"
    local good
    good=$(ts_sha256 "$parser") || { echo "  SKIP: no sha256sum/shasum on PATH"; return 0; }

    printf '\n/* task 6992 probe — bytes from another grammar */\n' >> "$parser"

    local out rc=0
    out=$(bash "$fix/scripts/tree-sitter-generate.sh" 2>&1) || rc=$?
    assert "corrupt parser.c: the re-run exits 0" ts_rc_is 0 "$rc" "$out"
    assert "corrupt parser.c: the re-run regenerates rather than claim 'up to date'" \
        ts_regenerated "$out"
    assert "corrupt parser.c: parser.c is restored to its correct bytes" \
        ts_text_is "$good" "$(ts_sha256 "$parser")"
}

test_generate_regenerates_when_a_header_is_missing() {
    # The transition state #9741 creates: git deletes the formerly tracked
    # src/tree_sitter/*.h on update while parser.c and both stamps survive and
    # still attest. A run WITHOUT --force must regenerate, or scanner.c and
    # parser.c fail to compile against the missing headers. Both stamps still
    # attest grammar.js and the grammar outputs, so only an existence check on the
    # generated headers can see this.
    #
    # The header set comes from what the real CLI wrote, not from the script's
    # own list, so a CLI that adds a header the script does not know turns this red.
    require_tree_sitter_cli || return 0

    local fix
    fix=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$fix'")
    mk_ts_generate_fixture "$fix" || return 1
    ts_require "missing header: the baseline generate succeeds" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1

    local hdr_dir="$fix/tree-sitter-reify/src/tree_sitter"
    local -a headers=()
    local h
    for h in "$hdr_dir"/*.h; do
        [ -f "$h" ] && headers+=("${h##*/}")
    done
    if [ "${#headers[@]}" -eq 0 ]; then
        echo "  the baseline generate wrote no src/tree_sitter/*.h"
        return 1
    fi

    local victim name out rc
    for victim in "${headers[@]/#/$hdr_dir/}" "$hdr_dir"; do
        name="${victim#"$fix"/}"
        rm -rf "$victim"
        rc=0
        out=$(bash "$fix/scripts/tree-sitter-generate.sh" 2>&1) || rc=$?
        assert "missing header: the re-run after removing $name exits 0" ts_rc_is 0 "$rc" "$out"
        assert "missing header: the re-run after removing $name regenerates" ts_regenerated "$out"
        for h in "${headers[@]}"; do
            assert "missing header: src/tree_sitter/$h is back after removing $name" \
                test -f "$hdr_dir/$h"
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
    assert "no header: the generate script fails when the CLI wrote no header" \
        test "$rc" -ne 0
    assert "no header: the failure names the missing src/tree_sitter/ header" \
        ts_text_has "$err" "did not produce src/tree_sitter/"
    local st
    for st in "$(ts_generate_grammar_stamp "$fix")" "$(ts_generate_outputs_stamp "$fix")"; do
        assert "no header: ${st##*/} is not written over a tree missing its headers" ts_no_file "$st"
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
    ts_require "failed generate: the baseline generate succeeds" \
        bash "$fix/scripts/tree-sitter-generate.sh" --force || return 1
    ts_require "failed generate: the baseline wrote .grammar_hash.stamp" \
        test -f "$(ts_generate_grammar_stamp "$fix")" || return 1
    ts_require "failed generate: the baseline wrote .generated_outputs.stamp" \
        test -f "$(ts_generate_outputs_stamp "$fix")" || return 1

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

    # Force, so the content-aware staleness check cannot short-circuit the run
    # before the stub is ever reached.
    assert "failed generate: the generate script fails when tree-sitter fails" \
        ts_fails env PATH="$stubdir:$PATH" bash "$fix/scripts/tree-sitter-generate.sh" --force
    local st
    for st in "$(ts_generate_grammar_stamp "$fix")" "$(ts_generate_outputs_stamp "$fix")"; do
        assert "failed generate: ${st##*/} does not survive to vouch for deleted outputs" \
            ts_no_file "$st"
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
    assert "failed attestation: an unhashable output does not fail the run" ts_rc_is 0 "$rc" "$out"
    # The generate SUCCEEDED; only the stamp write did not.
    local f
    for f in parser.c grammar.json node-types.json; do
        assert "failed attestation: src/$f survives a failed attestation" \
            test -s "$fix/tree-sitter-reify/src/$f"
    done
    # Non-vacuity: the run must actually have taken the failure path, not
    # silently hashed parser.c after all. Both stamps gone is that evidence —
    # and it is also the contract, since a surviving stamp would vouch for bytes
    # nothing verified.
    local st
    for st in "$(ts_generate_grammar_stamp "$fix")" "$(ts_generate_outputs_stamp "$fix")"; do
        assert "failed attestation: ${st##*/} does not vouch for bytes nothing verified" \
            ts_no_file "$st"
    done
    assert "failed attestation: the run says the outputs 'could not be attested'" \
        ts_text_has "$out" "could not be attested"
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
    assert "mk_ts_generate_fixture copied scripts/tree-sitter-generate.sh" \
        test -f "$target/scripts/tree-sitter-generate.sh"
    assert "mk_ts_generate_fixture copied tree-sitter-reify/grammar.js" \
        test -f "$target/tree-sitter-reify/grammar.js"
}

# --- Main ---
ts_run_cases \
    test_generate_script_exists_and_executable \
    test_generate_script_fails_without_grammar \
    test_generate_script_succeeds_normally \
    test_gitignore_excludes_generated_files \
    test_generated_files_not_tracked \
    test_generate_outputs_are_untracked_and_ignored \
    test_generate_writes_a_content_manifest_for_its_outputs \
    test_generate_keeps_the_grammar_stamp_format_intact \
    test_generate_regenerates_when_parser_c_is_corrupt \
    test_generate_regenerates_when_a_header_is_missing \
    test_generate_refuses_to_stamp_when_the_cli_writes_no_header \
    test_generate_failure_leaves_no_stamp_vouching_for_deleted_outputs \
    test_generate_keeps_its_outputs_when_attestation_fails \
    test_generate_fixture_helper_allocates_no_temp_of_its_own \
    -- "$@"
test_summary
