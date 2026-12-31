#!/usr/bin/env bash
# run-all-bucket: pool
# test_tree_sitter_freshness.sh (tasks #8725, #11181): every case works on mktemp
# fixtures through REIFY_TS_FRESHNESS_TARGET_DIR/TS_DIR and only READS the lane's
# tracked inputs; the one case that runs `ensure` on the lane's own TS_DIR
# (test_freshness_target_dir_override_is_a_clean_noop) points it at an empty
# mktemp target and asserts the lane's input mtimes and target/ epoch unmoved.
#
# scripts/tree-sitter-freshness.sh — the out-of-build attestation of grammar.js
# and src/scanner.c (task #5629 / esc-5392-1): its input list and fingerprint,
# its check and ensure verdicts, its test-only overrides, and the seam through
# which verify_semaphore_e2e_lib.sh's apply_hermetic_env keeps the semaphore e2e
# members off the lane's real target/.
#
# Every case works on mktemp fixtures through REIFY_TS_FRESHNESS_TARGET_DIR /
# REIFY_TS_FRESHNESS_TS_DIR and only READS this lane's tracked inputs. Its
# placement in verify.sh's plan is test_tree_sitter_pipeline.sh's subject; the
# case runner is tree_sitter_test_lib.sh's.
#
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ -f "$SCRIPT_DIR/tree_sitter_test_lib.sh" ] || { echo "ERROR: tree_sitter_test_lib.sh not found at $SCRIPT_DIR/tree_sitter_test_lib.sh"; exit 1; }
source "$SCRIPT_DIR/tree_sitter_test_lib.sh"
trap cleanup EXIT

# The semaphore e2e members stub cargo and then RUN verify.sh, so they drive the
# freshness guard's ensure/check leaves against a tree nothing ever compiles into.
# Their harness lib's apply_hermetic_env isolates them with
# REIFY_TS_FRESHNESS_TARGET_DIR; the last two cases below own that seam from this
# side.
SEMAPHORE_E2E_LIB="$SCRIPT_DIR/verify_semaphore_e2e_lib.sh"

# The warm-lane bulk stamp: seed-warm-lane.sh sets every non-target/, non-.git
# file to this time (measured by task #5630), which is what makes mtime useless
# as a freshness signal in a lane.
TS_WARM_LANE_STAMP='2020-01-01T00:00:00'

# --- Fixture helpers ---

# mk_ts_fixture <target_dir> <fingerprint_dir_name> <stamp_content|__none__> [marker_mtime]
#
# Builds a fake cargo build tree — <target_dir>/debug/build/<name>/out/ holding a
# dummy libtree_sitter_reify.a and, unless __none__, the sibling
# tree_sitter_inputs.stamp build.rs would have written next to it. Entirely
# hermetic: the real target/ is never read or written.
#
# marker_mtime (optional) writes the `output` file cargo drops in the RUN dir
# when it executes the build script, stamped to that `touch -d` time spec. That
# file's mtime is how the script picks the LIVE fingerprint dir, so a fixture
# supplies it whenever the test needs a specific dir to win. Omit it and the dir
# carries no marker at all, which the script reads as "liveness undeterminable,
# assert on everything".
mk_ts_fixture() {
    local target="$1" name="$2" stamp="$3" marker="${4:-}"
    local run="$target/debug/build/$name"
    local out="$run/out"
    mkdir -p "$out"
    printf 'not a real archive\n' > "$out/libtree_sitter_reify.a"
    if [ "$stamp" != "__none__" ]; then
        printf '%s\n' "$stamp" > "$out/tree_sitter_inputs.stamp"
    fi
    if [ -n "$marker" ]; then
        printf 'cargo:rerun-if-changed=grammar.js\n' > "$run/output"
        touch -d "$marker" "$run/output"
    fi
}

# ts_mtime <path> — modification time in epoch seconds (GNU stat, BSD fallback).
ts_mtime() {
    stat -c %Y "$1" 2>/dev/null || stat -f %m "$1"
}

# ts_witness_value <ts_dir>
#
# The value a real `ensure` writes to the ledger's mtime WITNESS file
# (.tree-sitter-freshness.ledger.mtime): the highest mtime across the watched
# inputs at ledger-write time.
#
# A hand-seeded ledger must carry this too, or it is not the state a previous
# force leaves behind. The script bypasses a ledger whose witness is missing or
# whose value is ABOVE the current max — the warm-lane rewind signature, where
# seed-warm-lane.sh stamps sources back to 2020 while CoW-cloning target/ (and
# so the ledger) intact. A fixture seeding only the fingerprint would therefore
# exercise the bypass rather than whatever rule it meant to test.
ts_witness_value() {
    local d="$1" f m best=0
    while IFS= read -r f; do
        m=$(ts_mtime "$f")
        if [ "$m" -gt "$best" ]; then best="$m"; fi
    done < <(ts_watched_files "$d")
    printf '%s' "$best"
}

# ts_stamp_watched <ts_dir> <when> — stamp every watched input to `touch -d <when>`.
ts_stamp_watched() {
    local x
    while IFS= read -r x; do touch -d "$2" "$x"; done < <(ts_watched_files "$1")
}

# ts_watched_mtimes <ts_dir> — one epoch-seconds mtime per watched input.
ts_watched_mtimes() {
    local f
    while IFS= read -r f; do ts_mtime "$f"; done < <(ts_watched_files "$1")
}

# ts_watched_mtimes_recent <ts_dir> — every watched input was touched in the
# last 300 s, i.e. by the run_ts_freshness just before; prints the mtimes if not.
ts_watched_mtimes_recent() {
    local now m
    now=$(date +%s)
    while IFS= read -r m; do
        if [ $(( now - m )) -gt 300 ]; then
            echo "watched mtimes (now $now):"
            ts_watched_mtimes "$1"
            return 1
        fi
    done <<< "$(ts_watched_mtimes "$1")"
}

# ts_flip_first_hex <fingerprint> — the fingerprint with its first hex digit
# changed: a deterministic single-digit flip, never a no-op.
ts_flip_first_hex() {
    if [ "${1:0:1}" = "0" ]; then printf '1%s' "${1:1}"; else printf '0%s' "${1:1}"; fi
}

# ts_have_hasher — sha256sum or shasum is on PATH; without one the guard
# degrades to UNAVAILABLE and the verdict cases SKIP.
ts_have_hasher() {
    command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1
}

# ts_fingerprint_lines_well_formed <fingerprint> — every line is
# '<64-hex-sha256><2 spaces><relpath>', the exact shape sha256sum/shasum emit, so
# build.rs can reproduce it byte-for-byte. Matched with a bash-native regex, not
# `grep -q` in a pipe: `grep -q` exits early and SIGPIPEs its writer, which under
# `set -o pipefail` yields 141 and silently inverts the verdict.
ts_fingerprint_lines_well_formed() {
    local line bad=""
    while IFS= read -r line; do
        [[ "$line" =~ ^[0-9a-f]{64}\ \ [^[:space:]]+$ ]] || bad="$line"
    done <<< "$1"
    [ -z "$bad" ] && return 0
    echo "not '<64-hex>  <relpath>': <<<$bad>>>"
    return 1
}

# ts_lines_none_blank <text> — no blank or whitespace-only line (a blank line
# would hash as a missing file downstream).
ts_lines_none_blank() {
    local line
    while IFS= read -r line; do
        if [[ "$line" =~ ^[[:space:]]*$ ]]; then
            echo "a blank line in:"
            printf '%s\n' "$1"
            return 1
        fi
    done <<< "$1"
}

# ts_lines_unique <text> — no line repeats.
ts_lines_unique() {
    local total uniq
    total=$(printf '%s\n' "$1" | wc -l)
    uniq=$(printf '%s\n' "$1" | LC_ALL=C sort -u | wc -l)
    [ "$total" -eq "$uniq" ] && return 0
    echo "$total lines, $uniq unique:"
    printf '%s\n' "$1"
    return 1
}

# ts_file_touched_recently <file> — <file>'s mtime is within the last 300 s.
ts_file_touched_recently() {
    local now m
    now=$(date +%s)
    m=$(ts_mtime "$1")
    if [ $(( now - m )) -gt 300 ]; then
        echo "$1 has mtime $m (now $now)"
        return 1
    fi
}

# ts_files_untouched_since <epoch> <root> <file...> — every <file> still has
# mtime <epoch>; prints the others relative to <root>.
ts_files_untouched_since() {
    local epoch="$1" root="$2" f
    shift 2
    local -a touched=()
    for f in "$@"; do
        [ "$(ts_mtime "$f")" = "$epoch" ] || touched+=("${f#"$root"/}")
    done
    [ "${#touched[@]}" -eq 0 ] && return 0
    echo "touched: ${touched[*]}"
    return 1
}

# ts_watched_mtimes_with_paths <ts_dir> — one `<epoch-mtime> <path>` per watched input.
ts_watched_mtimes_with_paths() {
    local f
    while IFS= read -r f; do
        printf '%s %s\n' "$(ts_mtime "$f")" "$f"
    done < <(ts_watched_files "$1")
}

# ts_mtime_or_absent <path> — ts_mtime, or `absent` for a missing file.
ts_mtime_or_absent() {
    if [ -f "$1" ]; then ts_mtime "$1"; else printf 'absent'; fi
}

# ts_rc_nonzero <rc> <output>
ts_rc_nonzero() {
    [ "$1" -ne 0 ] && return 0
    echo "exited 0, expected non-zero"
    printf '%s\n' "$2"
    return 1
}

# ts_no_empty_hash_line <fingerprint-output> — manifest lines are
# '<64-hex><2 spaces><relpath>'; a line that ends in a known relpath but lacks
# the hash is the corruption. Diagnostics are prose and never match.
ts_no_empty_hash_line() {
    local line
    while IFS= read -r line; do
        if [[ "$line" =~ ^[[:space:]]*(src/[^[:space:]]+)$ ]]; then
            echo "a manifest line with an EMPTY hash field:"
            printf '  %q\n' "$line"
            return 1
        fi
    done <<< "$1"
}

# ts_path_under <path> <root> / ts_path_not_under <path> <root>
ts_path_under() {
    [[ "$1" == "$2"* ]] && return 0
    echo "$1 is not under $2"
    return 1
}

ts_path_not_under() {
    [[ "$1" != "$2"* ]] && return 0
    echo "$1 is under $2"
    return 1
}

provision_fixture_parser_c() {
    # Usage: provision_fixture_parser_c <dest-path> || return 1
    #
    # src/parser.c is a GITIGNORED generated artifact: in a freshly-seeded warm
    # lane (tracked-files-only + `git clean -xfd`) it does not exist until
    # something generates it. Under scripts/verify.sh it always does — the
    # tree-sitter-generate.sh plan leaf runs before any infra pole — but a
    # STANDALONE run of this file has no such guarantee, and a bare `cp` of it
    # then dies with `cp: cannot stat`. That is the same standalone-crash class
    # task #6361 fixed for a real-tree regeneration test; this is its
    # hermetic-fixture counterpart.
    #
    # The callers build a fixture tree that is only ever FINGERPRINTED — hashed
    # and mtime-stamped, never compiled — so parser.c's CONTENT is irrelevant to
    # what they assert. A placeholder is therefore strictly better than
    # self-provisioning via the tree-sitter CLI: it is instant, it adds no CLI
    # dependency, and it cannot turn into a vacuous SKIP that hides a real
    # regression.
    local dest="$1"
    if [ -f "$TS_DIR/src/parser.c" ]; then
        cp "$TS_DIR/src/parser.c" "$dest" || return 1
    else
        printf '/* placeholder parser.c — fixture is fingerprinted, never compiled */\n' \
            > "$dest" || return 1
    fi
}

provision_fixture_headers() {
    # Usage: provision_fixture_headers <dest-dir> || return 1
    #
    # provision_fixture_parser_c's sibling, for the same reason: since #9741
    # src/tree_sitter/*.h are untracked generate outputs, absent in a fresh lane
    # until something generates them, and these fixtures are fingerprinted,
    # never compiled.
    local dest="$1" h copied=0
    mkdir -p "$dest" || return 1
    for h in "$TS_DIR"/src/tree_sitter/*.h; do
        [ -f "$h" ] || continue
        cp "$h" "$dest/" || return 1
        copied=1
    done
    [ "$copied" -eq 0 ] || return 0
    for h in alloc.h array.h parser.h; do
        printf '/* placeholder %s — fixture is fingerprinted, never compiled */\n' "$h" \
            > "$dest/$h" || return 1
    done
}

# mk_ts_dir_with_cli_outputs <dir>
#
# A tree-sitter-reify-shaped dir for the freshness script: the real grammar.js
# and src/scanner.c, plus the files tree-sitter-generate.sh's CLI path writes
# into src/ (parser.c, grammar.json and four headers, one of them non-standard).
# Only the first two are inputs; the rest are there to be ignored.
mk_ts_dir_with_cli_outputs() {
    local d="$1" f
    mkdir -p "$d/src/tree_sitter" || return 1
    cp "$TS_DIR/grammar.js" "$d/grammar.js" || return 1
    cp "$TS_DIR/src/scanner.c" "$d/src/scanner.c" || return 1
    for f in parser.c grammar.json tree_sitter/alloc.h tree_sitter/array.h \
             tree_sitter/parser.h tree_sitter/zz_extra.h; do
        printf '/* fixture: CLI-path output */\n' > "$d/src/$f" || return 1
    done
}

# --- Cases ---

test_freshness_script_exists_and_executable() {
    # scripts/tree-sitter-freshness.sh proves the compiled libtree_sitter_reify.a
    # was built from the bytes currently on disk. It must be a directly-runnable
    # bash script because verify.sh emits it as a plan leaf
    # (`./scripts/tree-sitter-freshness.sh ensure`).
    #
    # Deliberately NO source-text assertions here (no shebang pin, no
    # `grep 'set -euo pipefail'`). Both were tried and removed: they pin cosmetic
    # detail without exercising behaviour. A grep passes on the string appearing in
    # a comment — the script's own header discusses exactly that text — and fails
    # on a semantically identical `set -e; set -u; set -o pipefail`; a shebang pin
    # fails on `#!/bin/bash` even though the script works identically as a plan
    # leaf. Strict-mode BEHAVIOUR is covered by the modes exercised below, which
    # assert exit codes rather than text.
    assert "tree-sitter-freshness.sh exists" test -f "$FRESHNESS_SCRIPT"
    assert "tree-sitter-freshness.sh is executable: verify.sh emits it as a bare command leaf" \
        test -x "$FRESHNESS_SCRIPT"
    assert "tree-sitter-freshness.sh parses under bash -n" bash -n "$FRESHNESS_SCRIPT"
}

test_freshness_script_lists_all_compiled_inputs() {
    # `--list-inputs` is the single source of truth for the fingerprint's input
    # set: the tracked files whose bytes determine the archive, which build.rs
    # watches (build_support.rs's ATTESTED_INPUTS). Since #9896 the generated
    # sources live in $OUT_DIR/src, so the CLI-path files this TS dir also holds
    # under src/ are not compiled inputs and must not be listed.
    assert "--list-inputs: tree-sitter-freshness.sh exists" test -f "$FRESHNESS_SCRIPT"
    local ts
    ts=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$ts'")
    mk_ts_dir_with_cli_outputs "$ts" || return 1

    # Run from a directory that is NOT the repo root: the script must resolve its
    # own paths from ${BASH_SOURCE[0]}, never from $PWD. verify.sh invokes plan
    # leaves from the repo root, but the infra tests and a human debugging a merge
    # lane do not.
    local out rc=0
    out=$(cd /tmp && REIFY_TS_FRESHNESS_TS_DIR="$ts" \
        bash "$FRESHNESS_SCRIPT" --list-inputs 2>&1) || rc=$?
    assert "--list-inputs exits 0 when run from /tmp" ts_rc_is 0 "$rc" "$out"
    assert "--list-inputs lists exactly the attested inputs: grammar.js, src/scanner.c" \
        ts_text_is "$(printf '%s\n' grammar.js src/scanner.c)" "$out"
    # Sorted, so the manifest ordering is reproducible byte-for-byte between the
    # shell script and build.rs.
    assert "--list-inputs is in LC_ALL=C sorted order" \
        ts_text_is "$(printf '%s\n' "$out" | LC_ALL=C sort)" "$out"
    assert "--list-inputs emits no blank line" ts_lines_none_blank "$out"
    # A duplicated path would double-count in the fingerprint and make the
    # build.rs and shell manifests disagree.
    assert "--list-inputs emits no duplicate path" ts_lines_unique "$out"
}

test_freshness_ignores_src_generated_files() {
    # The CLI path rewrites src/parser.c and the headers whenever
    # tree-sitter-generate.sh runs. The build never reads them (#9896), so a
    # fingerprint over them would call a correctly built archive STALE.
    assert "src outputs: tree-sitter-freshness.sh exists" test -f "$FRESHNESS_SCRIPT"
    if ! ts_have_hasher; then
        echo "  SKIP: no sha256sum/shasum on PATH — the guard degrades to UNAVAILABLE here"
        return 0
    fi

    local tmp
    tmp=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$tmp'")
    local ts="$tmp/ts"
    mk_ts_dir_with_cli_outputs "$ts" || return 1
    local fp
    fp=$(REIFY_TS_FRESHNESS_TS_DIR="$ts" bash "$FRESHNESS_SCRIPT" --print-fingerprint) || {
        echo "  --print-fingerprint failed on the fixture"; return 1
    }
    mk_ts_fixture "$tmp/target" "tree-sitter-reify-deadbeef0a" "$fp"

    printf '/* regenerated by the CLI path */\n' > "$ts/src/parser.c" || return 1
    printf '/* regenerated by the CLI path */\n' > "$ts/src/tree_sitter/parser.h" || return 1
    run_ts_freshness check "$tmp/target" "$ts"
    assert "rewriting src/parser.c and a header leaves check FRESH (exit 0): they are not compiled inputs" \
        ts_freshness_rc_is 0

    printf 'x' >> "$ts/grammar.js" || return 1
    run_ts_freshness check "$tmp/target" "$ts"
    assert "a one-byte grammar.js change reads STALE (exit 1)" ts_freshness_rc_is 1
    assert "the STALE verdict names 'first differing input: grammar.js'" \
        ts_freshness_says "first differing input: grammar.js"
}

test_freshness_check_verdicts() {
    # Fully hermetic: fake cargo build trees under mktemp -d, driven via
    # REIFY_TS_FRESHNESS_TARGET_DIR. The real target/ is never touched, so this
    # case is safe to run concurrently inside a warm lane. Sub-cases share $fp and
    # run in order; (13a)-(13c) share the t_window tree.
    assert "check: tree-sitter-freshness.sh exists" test -f "$FRESHNESS_SCRIPT"

    local tmp
    tmp=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$tmp'")

    # ---- (1) --print-fingerprint shape (read-only against the real tree) ----
    local fp rc=0
    fp=$(bash "$FRESHNESS_SCRIPT" --print-fingerprint 2>&1) || rc=$?
    assert "check (1): --print-fingerprint exits 0" ts_rc_is 0 "$rc" "$fp"
    # The relpath column must equal --list-inputs EXACTLY — same paths, same
    # order, same count. Anything else means the fingerprint does not cover the
    # declared input set.
    local inputs
    inputs=$(bash "$FRESHNESS_SCRIPT" --list-inputs)
    assert "check (1): the fingerprint's path column equals --list-inputs" \
        ts_text_is "$inputs" "$(printf '%s\n' "$fp" | awk '{print $2}')"
    assert "check (1): every fingerprint line is '<64-hex>  <relpath>'" \
        ts_fingerprint_lines_well_formed "$fp"

    # ---- (2) stamp byte-identical to the fingerprint -> FRESH, exit 0 ----
    mk_ts_fixture "$tmp/t_fresh" "tree-sitter-reify-deadbeef01" "$fp"
    run_ts_freshness check "$tmp/t_fresh"
    assert "check (2): a stamp matching the fingerprint reads FRESH (exit 0)" ts_freshness_rc_is 0

    # ---- (3) altered stamp -> STALE, exit 1, NAMES the fingerprint dir ----
    # A verdict that does not say WHICH archive is stale is not actionable.
    local altered
    altered=$(ts_flip_first_hex "$fp")
    mk_ts_fixture "$tmp/t_altered" "tree-sitter-reify-deadbeef01" "$altered"
    run_ts_freshness check "$tmp/t_altered"
    assert "check (3): an altered stamp reads STALE (exit 1)" ts_freshness_rc_is 1
    assert "check (3): the STALE verdict names tree-sitter-reify-deadbeef01" \
        ts_freshness_says "tree-sitter-reify-deadbeef01"

    # ---- (4) stamp ABSENT next to an existing .a -> STALE, exit 1 ----
    # An unattested archive is UNPROVEN, never assumed fresh — the same
    # missing-sidecar-means-stale policy as scripts/reify-bin-freshness.sh.
    mk_ts_fixture "$tmp/t_nostamp" "tree-sitter-reify-deadbeef01" "__none__"
    run_ts_freshness check "$tmp/t_nostamp"
    assert "check (4): an archive with no stamp beside it reads STALE (exit 1)" ts_freshness_rc_is 1

    # ---- (5) stamp == 'UNAVAILABLE' -> SKIP, exit 0 ----
    # A host with neither sha256sum nor shasum cannot attest anything. Failing
    # there would be a permanent spurious RED; force-looping there would recompile
    # parser.c on every single run. Both are worse than a labelled skip.
    mk_ts_fixture "$tmp/t_unavail" "tree-sitter-reify-deadbeef01" "UNAVAILABLE"
    run_ts_freshness check "$tmp/t_unavail"
    assert "check (5): an UNAVAILABLE stamp exits 0" ts_freshness_rc_is 0
    assert "check (5): the UNAVAILABLE degradation is labelled SKIP" ts_freshness_says "SKIP"

    # ---- (6) target dir with NO archive at all -> exit 0 ----
    # Nothing built means nothing can be stale.
    mkdir -p "$tmp/t_empty"
    run_ts_freshness check "$tmp/t_empty"
    assert "check (6): an empty target dir exits 0" ts_freshness_rc_is 0

    # ---- (7) two fingerprint dirs, one fresh one stale -> exit 1, only the stale named ----
    # A real checkout carries many fingerprint dirs (7 in this lane, 9 in the main
    # checkout). check must scan them all and report precisely.
    mk_ts_fixture "$tmp/t_mixed" "tree-sitter-reify-aaaaaaaaaaaaaaaa" "$fp"
    mk_ts_fixture "$tmp/t_mixed" "tree-sitter-reify-bbbbbbbbbbbbbbbb" "$altered"
    run_ts_freshness check "$tmp/t_mixed"
    assert "check (7): one stale dir of two reads STALE (exit 1)" ts_freshness_rc_is 1
    assert "check (7): the stale dir bbbb… is named" \
        ts_freshness_says "tree-sitter-reify-bbbbbbbbbbbbbbbb"
    assert "check (7): the fresh dir aaaa… is not named as stale" \
        ts_freshness_never_says "tree-sitter-reify-aaaaaaaaaaaaaaaa"

    # ---- (8) an UNAVAILABLE dir sorting FIRST must not suppress a stale sibling ----
    # An UNAVAILABLE stamp is a caveat about ONE archive, never a verdict about the
    # run. Degrading the whole scan on it re-creates, inside the guard, exactly the
    # false GREEN this task exists to close: a genuinely stale sibling goes
    # unexamined and the gate passes against an archive nothing vouches for. It is
    # also silent and permanent — dead fingerprint dirs are never rebuilt, so the
    # stamp is never rewritten, and target/ is CoW-cloned into every lane seeded
    # from that base. build.rs's sha256_of returns None on ANY subprocess failure
    # (fork pressure, EMFILE), not just a missing binary, so the sentinel is
    # reachable on the ordinary Linux build host.
    #
    # ts_archives sorts with `LC_ALL=C sort -u`, so the fingerprint-dir names pick
    # the traversal order. cccc... < dddd..., so the unattestable dir is met FIRST:
    # this pins that the scan does not ABORT before reaching the stale one.
    mk_ts_fixture "$tmp/t_unavail_first" "tree-sitter-reify-cccccccccccccccc" "UNAVAILABLE"
    mk_ts_fixture "$tmp/t_unavail_first" "tree-sitter-reify-dddddddddddddddd" "$altered"
    run_ts_freshness check "$tmp/t_unavail_first"
    assert "check (8): an UNAVAILABLE dir sorting before a stale one does not make the run a skip (exit 1)" \
        ts_freshness_rc_is 1
    assert "check (8): the scan continues past the unattestable cccc… and names the stale dddd…" \
        ts_freshness_says "tree-sitter-reify-dddddddddddddddd"
    # The unattestable dir must still be REPORTED, as a labelled per-dir SKIP: it is
    # unproven, not proven-fresh, and a reader has to be able to act on it.
    local line skip_line=""
    while IFS= read -r line; do
        [[ "$line" == *"tree-sitter-reify-cccccccccccccccc"* ]] && skip_line="$line"
    done <<< "$TS_FRESHNESS_OUT"
    assert "check (8): the unattestable dir cccc… is reported" \
        ts_freshness_says "tree-sitter-reify-cccccccccccccccc"
    assert "check (8): the unattestable dir's line is labelled SKIP" \
        ts_text_has "$skip_line" "SKIP"

    # ---- (9) an UNAVAILABLE dir sorting LAST must not discard an accumulated stale ----
    # aaaa... < eeee..., so the stale dir is met FIRST and is already in the stale
    # set when the unattestable one is reached. This pins the OTHER half of the
    # defect: a whole-scan bail-out also THROWS AWAY everything accumulated so far.
    # Both orderings are required — either alone leaves half the bug untested.
    mk_ts_fixture "$tmp/t_unavail_last" "tree-sitter-reify-aaaaaaaaaaaaaaaa" "$altered"
    mk_ts_fixture "$tmp/t_unavail_last" "tree-sitter-reify-eeeeeeeeeeeeeeee" "UNAVAILABLE"
    run_ts_freshness check "$tmp/t_unavail_last"
    assert "check (9): an UNAVAILABLE dir sorting after a stale one does not discard it (exit 1)" \
        ts_freshness_rc_is 1
    assert "check (9): the already-accumulated stale dir aaaa… is still named" \
        ts_freshness_says "tree-sitter-reify-aaaaaaaaaaaaaaaa"

    # ---- (10) a stale DORMANT dir must NOT fail check when the LIVE dir is fresh ----
    # This is what makes `check` usable at all. Every checkout accumulates
    # fingerprint dirs for build configs it no longer uses — 7 in this lane, 9 in
    # the main checkout. Cargo never rebuilds them, so once the sources move on
    # they are stale FOREVER, with no action available to anyone. A check that
    # failed on them would be permanently RED in any long-lived checkout: not an
    # assertion, just a red herring that trains readers to ignore the gate.
    #
    # LIVE is decided by the mtime of cargo's own `output` marker in the run dir,
    # NOT by name order. Here the stale dormant dir sorts LAST (ffff... > 1111...)
    # yet the fresh dir is newer, so a name-ordered or last-wins implementation
    # fails this case.
    mk_ts_fixture "$tmp/t_dormant" "tree-sitter-reify-1111111111111111" "$fp"      "2024-01-02 00:00:00"
    mk_ts_fixture "$tmp/t_dormant" "tree-sitter-reify-ffffffffffffffff" "$altered" "2024-01-01 00:00:00"
    run_ts_freshness check "$tmp/t_dormant"
    assert "check (10): a stale DORMANT dir beside a fresh live one exits 0" ts_freshness_rc_is 0
    # Not asserted on is not the same as hidden: a green check must still disclose
    # exactly which archives it declined to vouch for.
    assert "check (10): the dormant stale dir ffff… is still reported" \
        ts_freshness_says "tree-sitter-reify-ffffffffffffffff"
    assert "check (10): the LIVE dir 1111… it asserted on is named" \
        ts_freshness_says "tree-sitter-reify-1111111111111111"

    # ---- (11) a stale LIVE dir MUST fail check, even beside a fresh dormant one ----
    # The other half of the narrowing: demoting dormant dirs must not also demote
    # the one archive cargo is actually about to link. Here the stale dir sorts
    # FIRST (1111... < ffff...) and is the NEWER one, so it is live.
    mk_ts_fixture "$tmp/t_live_stale" "tree-sitter-reify-1111111111111111" "$altered" "2024-01-02 00:00:00"
    mk_ts_fixture "$tmp/t_live_stale" "tree-sitter-reify-ffffffffffffffff" "$fp"      "2024-01-01 00:00:00"
    run_ts_freshness check "$tmp/t_live_stale"
    assert "check (11): a stale LIVE dir reads STALE (exit 1) beside a fresh dormant one" \
        ts_freshness_rc_is 1
    assert "check (11): the stale LIVE dir 1111… is named" \
        ts_freshness_says "tree-sitter-reify-1111111111111111"

    # ---- (12) invoked.timestamp alone is enough to establish liveness ----
    # Cargo writes `output` and `invoked.timestamp` together, but only `output`
    # carries the build-script stdout, and a build that failed part-way can leave
    # one without the other. The fallback keeps liveness determinable there rather
    # than silently reverting to assert-on-everything.
    mk_ts_fixture "$tmp/t_invoked" "tree-sitter-reify-1111111111111111" "$fp"
    mk_ts_fixture "$tmp/t_invoked" "tree-sitter-reify-ffffffffffffffff" "$altered"
    : > "$tmp/t_invoked/debug/build/tree-sitter-reify-1111111111111111/invoked.timestamp"
    touch -d "2024-01-02 00:00:00" "$tmp/t_invoked/debug/build/tree-sitter-reify-1111111111111111/invoked.timestamp"
    : > "$tmp/t_invoked/debug/build/tree-sitter-reify-ffffffffffffffff/invoked.timestamp"
    touch -d "2024-01-01 00:00:00" "$tmp/t_invoked/debug/build/tree-sitter-reify-ffffffffffffffff/invoked.timestamp"
    run_ts_freshness check "$tmp/t_invoked"
    assert "check (12): liveness carried by invoked.timestamp alone (no 'output') exits 0" \
        ts_freshness_rc_is 0

    # ---- (13) the RUN WINDOW: every dir rebuilt this run is asserted on ----
    # Scoping the failing verdict to the single NEWEST-marker dir is not enough
    # under `--profile both`: the parser compiles into clippy's fingerprint dir,
    # the debug nextest dir AND the release nextest dir, so exactly one of them is
    # newest and the others go unexamined — the same false GREEN one level up
    # (#5629 review round 3). `ensure` stamps TARGET_DIR/.tree-sitter-freshness.epoch
    # before the cargo wave; every dir whose build-script run marker lands at or
    # after that epoch is in the window and is hard-asserted on.
    #
    # The stale dir here is deliberately the OLDER of the two, i.e. NOT the newest —
    # under the pre-fix newest-marker scope it was invisible.
    mk_ts_fixture "$tmp/t_window" "tree-sitter-reify-1111111111111111" "$altered" "2024-01-01 00:00:00"
    mk_ts_fixture "$tmp/t_window" "tree-sitter-reify-ffffffffffffffff" "$fp"      "2024-01-02 00:00:00"

    # (13a) epoch BEFORE both markers -> both in the window -> the stale NON-newest
    # dir must fail. This is the assertion that the widening exists for.
    touch -d "2023-12-31 00:00:00" "$tmp/t_window/.tree-sitter-freshness.epoch"
    run_ts_freshness check "$tmp/t_window"
    assert "check (13a): a stale non-newest dir inside this run's window reads STALE (exit 1)" \
        ts_freshness_rc_is 1
    assert "check (13a): the stale in-window dir 1111… is named" \
        ts_freshness_says "tree-sitter-reify-1111111111111111"

    # (13a2) the window lasts exactly ONE ensure/check pair: check CONSUMES the
    # epoch it just read, and a repeat check — with no intervening `ensure` — falls
    # back to newest-marker scope on the very same tree.
    #
    # Pins the epoch LIFECYCLE. If nothing removed the epoch, "no epoch on disk"
    # would be a state a real checkout left behind after its first verify run and
    # never revisited: every later standalone check would silently replay the last
    # run's window — hours or days stale — hard-asserting on dirs that run rebuilt
    # but which have since gone dormant. Note that (13b) below reaches the same
    # scope by explicitly `rm -f`-ing the epoch, i.e. it tests a synthetic tree;
    # this case is the REAL standalone path.
    assert "check (13a2): check consumed the run-window epoch it read" \
        test ! -f "$tmp/t_window/.tree-sitter-freshness.epoch"
    run_ts_freshness check "$tmp/t_window"
    assert "check (13a2): a repeat check with no new ensure judges at newest-marker scope (exit 0)" \
        ts_freshness_rc_is 0

    # (13b) CONTROL — no epoch on disk degrades to the old newest-marker scope, so
    # the very same tree goes green. Without this the case above could pass for a
    # reason unrelated to the window (e.g. a whole-tree assertion). Narrower is the
    # documented degradation for a missing/unwritable epoch: never wider, never
    # skipped.
    rm -f "$tmp/t_window/.tree-sitter-freshness.epoch"
    run_ts_freshness check "$tmp/t_window"
    assert "check (13b): with no epoch on disk check falls back to newest-marker scope (exit 0)" \
        ts_freshness_rc_is 0

    # (13c) epoch AFTER both markers -> nothing was rebuilt this run -> dormant,
    # not RED. This is what stops the 7-9 forever-stale dirs a real checkout
    # carries from making the gate permanently red.
    touch -d "2024-01-03 00:00:00" "$tmp/t_window/.tree-sitter-freshness.epoch"
    run_ts_freshness check "$tmp/t_window"
    assert "check (13c): an epoch postdating every marker leaves every dir dormant (exit 0)" \
        ts_freshness_rc_is 0
}

test_freshness_ensure_forces_and_is_idempotent() {
    # Hermetic: a COPY of the tree-sitter sources under mktemp -d, driven via both
    # REIFY_TS_FRESHNESS_TS_DIR and REIFY_TS_FRESHNESS_TARGET_DIR. The real
    # worktree's mtimes are never touched, so this cannot perturb a concurrent
    # cargo build in the lane. Sub-cases run in order on shared state: (1)-(5)
    # share one target and its ledger.
    assert "ensure: tree-sitter-freshness.sh exists" test -f "$FRESHNESS_SCRIPT"
    if ! ts_have_hasher; then
        echo "  SKIP: no sha256sum/shasum on PATH — the guard degrades to UNAVAILABLE here"
        return 0
    fi

    local tmp
    tmp=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$tmp'")

    local ts="$tmp/ts"
    mkdir -p "$ts/src" || return 1
    cp "$TS_DIR/grammar.js"    "$ts/grammar.js" || return 1
    cp "$TS_DIR/src/scanner.c" "$ts/src/scanner.c" || return 1

    ts_stamp_watched "$ts" "$TS_WARM_LANE_STAMP"
    local baseline
    baseline=$(ts_watched_mtimes "$ts")

    local hash_before
    hash_before=$(sha256sum "$ts/grammar.js" "$ts/src/scanner.c")

    local fp altered
    fp=$(REIFY_TS_FRESHNESS_TS_DIR="$ts" bash "$FRESHNESS_SCRIPT" --print-fingerprint)
    altered=$(ts_flip_first_hex "$fp")

    # ---- (1) STALE fixture -> exit 0, watched inputs touched, loud "forcing" line ----
    # ensure REPAIRS; failing the gate on a repairable condition would just turn a
    # false GREEN into a spurious RED that every later run reproduces. Bumping a
    # watched input's mtime is the ONLY lever available: a build script cargo has
    # declined to run cannot repair itself.
    mk_ts_fixture "$tmp/target" "tree-sitter-reify-deadbeef01" "$altered"
    run_ts_freshness ensure "$tmp/target" "$ts"
    assert "ensure (1): a STALE fixture exits 0" ts_freshness_rc_is 0
    assert "ensure (1): the watched inputs' mtimes are bumped" ts_watched_mtimes_recent "$ts"
    assert "ensure (1): a greppable 'forcing rebuild' line is printed" \
        ts_freshness_says "forcing rebuild"

    # ---- (2) ensure must NEVER rewrite content ----
    # This is what keeps `git status` clean in the shared merge lane; a content
    # rewrite would trip the cleanliness guards mid-gate.
    assert "ensure (2): the force is an mtime-only touch, the content is unchanged" \
        ts_text_is "$hash_before" "$(sha256sum "$ts/grammar.js" "$ts/src/scanner.c")"

    # ---- (3) ledger records the fingerprint the force was applied for ----
    local ledger="$tmp/target/.tree-sitter-freshness.ledger"
    assert "ensure (3): the ledger exists" test -f "$ledger"
    assert "ensure (3): the ledger records the fingerprint the force was applied for" \
        ts_text_is "$fp" "$(cat "$ledger" 2>&1)"

    # ---- (4) idempotence: a permanently-dead fingerprint dir must not force-loop ----
    # The fixture stays STALE (dead fingerprint dirs are never rebuilt, so they are
    # stale forever — 7 such dirs exist in this lane). Without the ledger, ensure
    # would touch grammar.js on EVERY verify run, forcing a full ~5 MB parser.c
    # recompile each time.
    #
    # The mtimes are deliberately NOT rewound to 2020 here. Case (1) just forced,
    # and the ledger's mtime witness records that bump; stamping the sources back
    # would BE the warm-lane reseed signature, and ensure would then correctly
    # re-force (case (11) below). What this case models is two consecutive verify
    # runs in ONE checkout, where run 1's bump is still on disk. Parking them a day
    # in the future keeps the comparison exact at stat's 1-second resolution — a
    # re-force would move them back to now, which is unambiguously different.
    local post_force
    ts_stamp_watched "$ts" "@$(( $(date +%s) + 86400 ))"
    post_force=$(ts_watched_mtimes "$ts")
    run_ts_freshness ensure "$tmp/target" "$ts"
    assert "ensure (4): a second ensure exits 0" ts_freshness_rc_is 0
    assert "ensure (4): no re-force for a ledgered fingerprint whose force is still on disk" \
        ts_text_is "$post_force" "$(ts_watched_mtimes "$ts")"
    assert "ensure (4): the force is reported as already applied" ts_freshness_says "already"

    # ---- (5) a CONTENT change invalidates the ledger -> force again ----
    # A stale ledger that outlives its inputs would suppress the force forever —
    # strictly worse than having no ledger at all.
    printf '\n/* task 5629 ledger-invalidation probe */\n' >> "$ts/src/scanner.c"
    ts_stamp_watched "$ts" "$TS_WARM_LANE_STAMP"
    run_ts_freshness ensure "$tmp/target" "$ts"
    assert "ensure (5): ensure after a content change exits 0" ts_freshness_rc_is 0
    assert "ensure (5): a scanner.c content change invalidates the ledger and forces again" \
        ts_watched_mtimes_recent "$ts"

    # ---- (6) FRESH fixture -> no bump, no 'forcing' line ----
    local fp2
    fp2=$(REIFY_TS_FRESHNESS_TS_DIR="$ts" bash "$FRESHNESS_SCRIPT" --print-fingerprint)
    mk_ts_fixture "$tmp/target_fresh" "tree-sitter-reify-deadbeef01" "$fp2"
    ts_stamp_watched "$ts" "$TS_WARM_LANE_STAMP"
    run_ts_freshness ensure "$tmp/target_fresh" "$ts"
    assert "ensure (6): a FRESH fixture exits 0" ts_freshness_rc_is 0
    assert "ensure (6): no force when every archive is FRESH" \
        ts_text_is "$baseline" "$(ts_watched_mtimes "$ts")"
    assert "ensure (6): no 'forcing rebuild' line for a FRESH tree" \
        ts_freshness_never_says "forcing rebuild"

    # ---- (7) nothing built at all -> exit 0, no bump ----
    mkdir -p "$tmp/target_empty"
    ts_stamp_watched "$ts" "$TS_WARM_LANE_STAMP"
    run_ts_freshness ensure "$tmp/target_empty" "$ts"
    assert "ensure (7): an empty target dir exits 0" ts_freshness_rc_is 0
    assert "ensure (7): no force with nothing built (nothing built = nothing stale)" \
        ts_text_is "$baseline" "$(ts_watched_mtimes "$ts")"

    # ---- (8) an UNAVAILABLE dir must not suppress the REPAIR of a stale sibling ----
    # The operationally load-bearing half of the scoped-degradation fix: check
    # merely reports, but ensure is what actually cures the stale archive before
    # the cargo leaves run. If one unattestable dir degrades the whole scan, ensure
    # returns a global SKIP and repairs NOTHING — the stale archive survives into
    # the gate. cccc... sorts before dddd..., so the unattestable dir is met first.
    #
    # Fresh target dir => no ledger => the force is genuinely due here. The
    # fingerprint is recomputed rather than reusing $fp, which case (5) invalidated
    # by appending to scanner.c.
    local fp3 altered3
    fp3=$(REIFY_TS_FRESHNESS_TS_DIR="$ts" bash "$FRESHNESS_SCRIPT" --print-fingerprint)
    altered3=$(ts_flip_first_hex "$fp3")
    mk_ts_fixture "$tmp/target_unavail" "tree-sitter-reify-cccccccccccccccc" "UNAVAILABLE"
    mk_ts_fixture "$tmp/target_unavail" "tree-sitter-reify-dddddddddddddddd" "$altered3"
    ts_stamp_watched "$ts" "$TS_WARM_LANE_STAMP"
    run_ts_freshness ensure "$tmp/target_unavail" "$ts"
    assert "ensure (8): ensure past an UNAVAILABLE dir exits 0" ts_freshness_rc_is 0
    assert "ensure (8): a stale sibling of an unattestable dir is still forced ('forcing rebuild')" \
        ts_freshness_says "forcing rebuild"
    assert "ensure (8): the watched inputs' mtimes are bumped past an unattestable sibling" \
        ts_watched_mtimes_recent "$ts"

    # ---- (9) the ledger must NOT silence a stale LIVE archive ----
    # A force that was applied but did NOT take is precisely the failure mode the
    # post-cargo `check` leaf exists to surface, and the ledger is what could hide
    # it: run 1 forces and records the fingerprint, cargo somehow does not rebuild,
    # and every later run sees "already forced for these exact bytes" and goes
    # quiet — leaving the gate to link an archive it never compiled.
    #
    # So the ledger short-circuit is scoped to DORMANT staleness (dirs cargo will
    # never rebuild, where re-forcing buys a recompile per run for nothing). The
    # live archive is re-forced every run until it comes back fresh.
    local fp4 altered4
    fp4=$(REIFY_TS_FRESHNESS_TS_DIR="$ts" bash "$FRESHNESS_SCRIPT" --print-fingerprint)
    altered4=$(ts_flip_first_hex "$fp4")
    # Live (newer marker) and STALE; the dormant sibling is fresh, so the only
    # thing driving a force is the live archive.
    mk_ts_fixture "$tmp/target_ledger" "tree-sitter-reify-1111111111111111" "$altered4" "2024-01-02 00:00:00"
    mk_ts_fixture "$tmp/target_ledger" "tree-sitter-reify-ffffffffffffffff" "$fp4"      "2024-01-01 00:00:00"
    # Pre-seed the ledger exactly as a previous run's force would have left it —
    # BOTH halves: the fingerprint AND the mtime witness attesting that force is
    # still on disk. Seeding only the fingerprint would make ensure bypass on the
    # missing witness instead, and this case would go green without ever
    # exercising the live-archive rule it exists for.
    printf '%s\n' "$fp4" > "$tmp/target_ledger/.tree-sitter-freshness.ledger"
    ts_stamp_watched "$ts" "$TS_WARM_LANE_STAMP"
    printf '%s\n' "$(ts_witness_value "$ts")" \
        > "$tmp/target_ledger/.tree-sitter-freshness.ledger.mtime"
    run_ts_freshness ensure "$tmp/target_ledger" "$ts"
    assert "ensure (9): ensure with a matching ledger exits 0" ts_freshness_rc_is 0
    assert "ensure (9): a matching ledger does not silence a still-stale LIVE archive (forced)" \
        ts_watched_mtimes_recent "$ts"

    # ---- (10) ...but a matching ledger DOES still silence purely DORMANT staleness ----
    # The other side of the same rule: without it, the 7-9 permanently-stale
    # fingerprint dirs a real checkout carries would force a full ~5 MB parser.c
    # recompile on every single verify run.
    mk_ts_fixture "$tmp/target_ledger2" "tree-sitter-reify-1111111111111111" "$fp4"      "2024-01-02 00:00:00"
    mk_ts_fixture "$tmp/target_ledger2" "tree-sitter-reify-ffffffffffffffff" "$altered4" "2024-01-01 00:00:00"
    printf '%s\n' "$fp4" > "$tmp/target_ledger2/.tree-sitter-freshness.ledger"
    ts_stamp_watched "$ts" "$TS_WARM_LANE_STAMP"
    # Witness sampled AFTER the stamp, so it says "the mtimes on disk right now are
    # the ones the force left" — the honest previous-run state. See case (11) for
    # what happens when that is no longer true.
    printf '%s\n' "$(ts_witness_value "$ts")" \
        > "$tmp/target_ledger2/.tree-sitter-freshness.ledger.mtime"
    baseline=$(ts_watched_mtimes "$ts")
    run_ts_freshness ensure "$tmp/target_ledger2" "$ts"
    assert "ensure (10): ensure on dormant-only staleness exits 0" ts_freshness_rc_is 0
    assert "ensure (10): a matching ledger silences staleness confined to dormant dirs (no force)" \
        ts_text_is "$baseline" "$(ts_watched_mtimes "$ts")"

    # ---- (11) ...unless the force the ledger stands for has been UNDONE ----
    # The warm-lane rewind. scripts/seed-warm-lane.sh bulk-stamps every non-target/
    # file back to 2020-01-01 while target/ — ledger included — is CoW-cloned
    # intact, so a seeded lane inherits ledger==CURRENT_FP beside 2020 source
    # mtimes and a stale dormant fingerprint dir. On the fingerprint alone the
    # short-circuit above fires and no force happens; when that lane's build config
    # then resolves to the dormant dir, cargo compares the 2020 mtimes against the
    # dir's later recorded reference, calls it unchanged, and links the stale
    # archive. That is a residual instance of the exact false GREEN this guard
    # exists to close, so the ledger carries an mtime WITNESS and a current max
    # BELOW it re-forces.
    #
    # Identical to case (10) in every respect except the witness, which is stamped
    # from a PRE-reseed clock (now) while the sources sit at 2020.
    mk_ts_fixture "$tmp/target_rewind" "tree-sitter-reify-1111111111111111" "$fp4"      "2024-01-02 00:00:00"
    mk_ts_fixture "$tmp/target_rewind" "tree-sitter-reify-ffffffffffffffff" "$altered4" "2024-01-01 00:00:00"
    printf '%s\n' "$fp4" > "$tmp/target_rewind/.tree-sitter-freshness.ledger"
    ts_stamp_watched "$ts" "$TS_WARM_LANE_STAMP"
    printf '%s\n' "$(date +%s)" > "$tmp/target_rewind/.tree-sitter-freshness.ledger.mtime"
    run_ts_freshness ensure "$tmp/target_rewind" "$ts"
    assert "ensure (11): ensure after an mtime rewind exits 0" ts_freshness_rc_is 0
    assert "ensure (11): a ledger whose force was rewound away re-forces" \
        ts_watched_mtimes_recent "$ts"
    # 'the ledger matched, yet we forced anyway' is otherwise indistinguishable
    # from a bug in the short-circuit.
    assert "ensure (11): the re-force past a matching ledger says the force is 'no longer on disk'" \
        ts_freshness_says "no longer on disk"

    # ---- (12) DETECTED BUT UNREPAIRABLE must be LOUD, never silently green ----
    # ensure's only failing exit path, and the single way this leaf can fail the
    # merge gate. Everything above asserts exit 0, so a regression that swallowed
    # the touch failure — dropping `failed=1`, or an `ts_force_touch || true` —
    # would turn a detected-but-unrepairable stale archive into a silent GREEN
    # with nothing to catch it: the same defect class as the original bug.
    #
    # Driven against a THROWAWAY copy of the source tree, so breaking the watched
    # set cannot perturb the cases above or leak into the real worktree.
    local broken="$tmp/ts_broken"
    cp -a "$ts" "$broken" || return 1
    local fp5 altered5
    fp5=$(REIFY_TS_FRESHNESS_TS_DIR="$broken" bash "$FRESHNESS_SCRIPT" --print-fingerprint)
    altered5=$(ts_flip_first_hex "$fp5")
    # No marker => liveness undeterminable => the archive is treated as live; no
    # ledger in this fresh target dir => the force is unconditionally due.
    mk_ts_fixture "$tmp/target_unrepairable" "tree-sitter-reify-2222222222222222" "$altered5"

    # (12a) a watched input that is GONE. Since #9896 the force set IS the
    # fingerprint's input set, so the fingerprint fails first, and must fail
    # closed naming the file rather than reach a verdict over what is left. A bare
    # non-zero exit from a mid-plan leaf leaves the operator no way to tell this
    # apart from a crash.
    rm -f "$broken/grammar.js"
    run_ts_freshness ensure "$tmp/target_unrepairable" "$broken"
    assert "ensure (12a): a missing watched input fails ensure (exit 1)" ts_freshness_rc_is 1
    assert "ensure (12a): the failure names the missing grammar.js" \
        ts_freshness_says "freshness input is missing: $broken/grammar.js"

    # (12b) the other arm: the input EXISTS but `touch` on it fails. Reached via a
    # symlink to a root-owned file, since `touch` succeeds for the OWNER of a
    # mode-0444 file (verified on this host) — chmod alone cannot deny it.
    # The probe is the guard AND is non-mutating: if the touch unexpectedly
    # succeeds (running as root, an exotic mount), the arm is skipped rather than
    # asserted, so this can never become a flaky or destructive case.
    local unwritable='/proc/version'
    if [ "$(id -u)" != "0" ] && [ -f "$unwritable" ] && ! touch "$unwritable" 2>/dev/null; then
        ln -s "$unwritable" "$broken/grammar.js" || return 1
        run_ts_freshness ensure "$tmp/target_unrepairable" "$broken"
        rm -f "$broken/grammar.js"
        assert "ensure (12b): a failing 'touch' on a watched input fails ensure (exit 1)" \
            ts_freshness_rc_is 1
        assert "ensure (12b): the touch-failure arm prints \"'touch' failed\"" \
            ts_freshness_says "'touch' failed"
        assert "ensure (12b): the touch-failure arm prints 'DETECTED BUT UNREPAIRABLE'" \
            ts_freshness_says "DETECTED BUT UNREPAIRABLE"
    else
        echo "  SKIP: ensure (12b): no unwritable regular file available here — running as root?"
    fi
}

test_freshness_ensure_never_touches_generate_outputs() {
    # ensure may force-touch only the tracked inputs. src/parser.c and
    # src/tree_sitter/*.h are tree-sitter-generate.sh's CLI-path outputs, which
    # the build never reads (#9896); touching them would move the ledger's mtime
    # witness for nothing.
    assert "generate outputs: tree-sitter-freshness.sh exists" test -f "$FRESHNESS_SCRIPT"
    if ! ts_have_hasher; then
        echo "  SKIP: no sha256sum/shasum on PATH — the guard degrades to UNAVAILABLE here"
        return 0
    fi

    local tmp
    tmp=$(mktemp -d) || return 1
    CLEANUP_ACTIONS+=("rm -rf '$tmp'")

    local ts="$tmp/ts"
    mkdir -p "$ts/src" || return 1
    cp "$TS_DIR/grammar.js"    "$ts/grammar.js" || return 1
    cp "$TS_DIR/src/scanner.c" "$ts/src/scanner.c" || return 1
    provision_fixture_parser_c "$ts/src/parser.c" || return 1
    provision_fixture_headers "$ts/src/tree_sitter" || return 1

    find "$ts" -type f -exec touch -d "$TS_WARM_LANE_STAMP" {} + || return 1
    local old_epoch
    old_epoch=$(ts_mtime "$ts/grammar.js")

    local fp
    fp=$(REIFY_TS_FRESHNESS_TS_DIR="$ts" bash "$FRESHNESS_SCRIPT" --print-fingerprint)
    mk_ts_fixture "$tmp/target" "tree-sitter-reify-deadbeef09" "$(ts_flip_first_hex "$fp")"

    run_ts_freshness ensure "$tmp/target" "$ts"
    assert "generate outputs: ensure on a STALE fixture exits 0" ts_freshness_rc_is 0
    assert "generate outputs: ensure on a STALE fixture forces ('forcing rebuild')" \
        ts_freshness_says "forcing rebuild"
    # Without the force the check below would be vacuous.
    assert "generate outputs: the force touched grammar.js" ts_file_touched_recently "$ts/grammar.js"
    assert "generate outputs: ensure touched no src/parser.c or src/tree_sitter/*.h" \
        ts_files_untouched_since "$old_epoch" "$ts" "$ts"/src/parser.c "$ts"/src/tree_sitter/*.h
}

test_freshness_target_dir_override_is_a_clean_noop() {
    # REIFY_TS_FRESHNESS_TARGET_DIR pointed at an EMPTY tree must make BOTH modes
    # clean no-ops (exit 0) that leave the real worktree untouched.
    #
    # This is not a curiosity of the knob — it is the contract
    # tests/infra/verify_semaphore_e2e_lib.sh's apply_hermetic_env depends on.
    # That harness stubs cargo and then runs verify.sh for real, so it executes
    # both freshness leaves while nothing is ever compiled:
    #   - `check`'s post-condition ("every archive rebuilt in this run's window
    #     matches the sources on disk") would be asserted against archives that
    #     run never built — an unconditional RED in any lane whose real archive is
    #     stale or unattested, with no relation to the semaphore behaviour tested.
    #   - `ensure`'s repair path would bump mtimes on the lane's TRACKED
    #     tree-sitter sources, which in a CoW-seeded warm lane is exactly the
    #     signal this task's whole mechanism reads.
    # Both are closed by pointing the knob at an empty per-run dir. If either mode
    # ever stopped being a no-op there, that suite breaks for a reason nobody
    # would look for in this file — so the contract is pinned here, next to the
    # guard that owns it.
    #
    # Deliberately does NOT set REIFY_TS_FRESHNESS_TS_DIR: the point is that the
    # target-dir knob ALONE suffices, which is precisely how the e2e harness uses
    # it. TS_DIR therefore resolves to the real tree-sitter-reify/ throughout.
    local tmp target
    tmp="$(mktemp -d)" || return 1
    CLEANUP_ACTIONS+=("rm -rf '$tmp'")
    target="$tmp/empty-target"
    mkdir -p "$target"

    # Snapshot the REAL worktree state `ensure` would perturb if it ran its repair:
    # the watched inputs' mtimes, plus the real target/'s run-window epoch (whose
    # removal would silently narrow an enclosing verify run's `check` scope — the
    # regression a prior review round caught in this very case).
    local real_epoch="$REPO_ROOT/target/.tree-sitter-freshness.epoch"
    local snap_before epoch_before
    snap_before=$(ts_watched_mtimes_with_paths "$TS_DIR")
    epoch_before=$(ts_mtime_or_absent "$real_epoch")

    # ---- (1) ensure: no built archive => nothing to force ----
    # The semaphore e2e harness runs this leaf on every hermetic section; a
    # non-zero here fails that suite wholesale.
    run_ts_freshness ensure "$target"
    assert "override (1): ensure against an empty target dir exits 0" ts_freshness_rc_is 0
    assert "override (1): ensure reports the no-archive no-op ('nothing to force')" \
        ts_freshness_says "nothing to force"
    # Positive proof the writes were REDIRECTED rather than merely skipped: the
    # run-window epoch ensure stamps unconditionally must land under the override.
    # Otherwise either the knob was ignored (and the real target/ was written), or
    # the epoch is no longer unconditional, which would narrow every later 'check'
    # back to newest-dir-only scope.
    assert "override (1): ensure stamps its run-window epoch under the override dir" \
        test -f "$target/.tree-sitter-freshness.epoch"

    # ---- (2) check: no built archive => nothing to check ----
    run_ts_freshness check "$target"
    assert "override (2): check against an empty target dir exits 0" ts_freshness_rc_is 0
    assert "override (2): check reports the no-archive no-op ('nothing to check')" \
        ts_freshness_says "nothing to check"

    # ---- (3) ...and the real worktree was never touched ----
    # In a CoW-seeded warm lane those mtimes ARE the rebuild signal. Writing the
    # real epoch re-opens a window that is not this run's; consuming it narrows an
    # enclosing verify run's later 'check' to newest-dir-only scope.
    assert "override (3): the real tree-sitter sources' mtimes did not move" \
        ts_text_is "$snap_before" "$(ts_watched_mtimes_with_paths "$TS_DIR")"
    assert "override (3): the real target/'s run-window epoch did not change" \
        ts_text_is "$epoch_before" "$(ts_mtime_or_absent "$real_epoch")"
}

test_semaphore_e2e_harness_isolates_the_freshness_guard() {
    # The other half of the seam pinned above: prove that
    # tests/infra/verify_semaphore_e2e_lib.sh's apply_hermetic_env actually
    # EXPORTS REIFY_TS_FRESHNESS_TARGET_DIR, at a per-run path.
    #
    # Mirrors test_verify_semaphore_e2e.sh's Section E S-technique, which proves
    # the same helper exports REIFY_COMPILE_GATE_DISABLE. Section E can observe its
    # knob through a fixed marker verify.sh prints to stderr; this knob emits no
    # marker, so the lib is SOURCED and the helper RUN instead, and its effect
    # observed directly.
    #
    # Deliberately NOT a grep of the lib's source text. A bare
    # `grep REIFY_TS_FRESHNESS_TARGET_DIR` is satisfied by the knob appearing in a
    # comment — and that helper is heavily commented about exactly this knob, so
    # the grep would pass with the export deleted. Observing the value in a
    # GRANDCHILD process is what "exported" actually means, and no comment can
    # fake it.
    assert "the semaphore e2e harness lib exists" test -f "$SEMAPHORE_E2E_LIB"

    local tmp probe stub observed rc=0
    tmp="$(mktemp -d)" || return 1
    CLEANUP_ACTIONS+=("rm -rf '$tmp'")
    probe="$tmp/probe.sh"
    # Stands in for the per-run stub dir every call site builds under its own
    # `mktemp -d`; the helper is exports-only, so it need not exist.
    stub="$tmp/run-root/stubs"

    cat > "$probe" <<'PROBE'
# `set -u` is deliberately OFF. The helper derives the path from its argument
# today, but a future edit that derives it from a caller suite's global would
# abort here under -u and produce a FAIL about an unbound variable rather than
# about the property under test. Without -u such a global expands empty, the
# derived path stops matching the per-run root, and the per-run assertion below
# says so.
set -o pipefail
lib="$1"; stub="$2"
# A failed source must fail the probe: without -e it would fall through to the
# sentinel branch below and exit 0.
source "$lib" || { echo "probe: sourcing $lib failed" >&2; exit 1; }
if ! declare -F apply_hermetic_env >/dev/null; then printf '%s' '__NO_FUNCTION__'; exit 0; fi
apply_hermetic_env "$stub" "$stub.lock" 1
# Grandchild process: only a genuinely EXPORTED variable survives this hop.
bash -c 'printf "%s" "${REIFY_TS_FRESHNESS_TARGET_DIR:-__UNSET__}"'
PROBE

    observed=$(bash "$probe" "$SEMAPHORE_E2E_LIB" "$stub" 2>&1) || rc=$?
    # The lib is sourced whole, so the helper runs with every helper it calls.
    assert "apply_hermetic_env runs from the sourced lib" ts_rc_is 0 "$rc" "$observed"
    # If the helper was renamed or moved, this pin must follow it — silently
    # passing would leave the freshness isolation unproven.
    assert "sourcing the semaphore e2e harness lib defines apply_hermetic_env" \
        test "$observed" != "__NO_FUNCTION__"
    # Without the export the semaphore e2e members run verify.sh's freshness
    # leaves against the lane's REAL target/ with cargo stubbed: 'check' asserts a
    # post-condition over archives the run never built, and 'ensure' bumps mtimes
    # on the worktree's tracked tree-sitter sources
    # (test_freshness_target_dir_override_is_a_clean_noop).
    assert "apply_hermetic_env exports REIFY_TS_FRESHNESS_TARGET_DIR" \
        test "$observed" != "__UNSET__"
    # Per-run: the value must live inside the caller's own throwaway root, so two
    # concurrent sections (and two concurrent lanes) cannot collide, and cleanup
    # of that root reclaims it. Asserted at the ROOT, not as an exact path, so a
    # future re-derivation inside the same tmp tree stays green.
    assert "REIFY_TS_FRESHNESS_TARGET_DIR is derived from the caller's per-run stub dir" \
        ts_path_under "$observed" "$tmp/"
    assert "REIFY_TS_FRESHNESS_TARGET_DIR does not point into the real build tree" \
        ts_path_not_under "$observed" "$REPO_ROOT/target"
}

test_freshness_refuses_partial_fingerprint_on_unhashable_input() {
    # A file that EXISTS but cannot be hashed must never yield a manifest line
    # with an empty hash field.
    #
    # The original defect: `hash=$(compute_sha256 "$abs" | awk '{print $1}')`
    # tested nothing. Command substitution reports only awk's status, awk
    # succeeds on empty input, and `set -e` is disabled inside ts_fingerprint
    # because BOTH call sites invoke it in a `||` list. So an unreadable mode —
    # or a transient fork/EMFILE failure spawning the hasher, the same trigger
    # build.rs's sha256_of already retries against — produced the line
    # "  src/scanner.c" and STILL exited 0. Downstream that is not a cosmetic
    # blemish: `check` renders it as a STALE verdict naming a file that has not
    # changed (a spurious merge-gate RED asserting a defect that does not exist),
    # and `ensure` writes the corrupt fingerprint into the ledger, so every later
    # run mismatches it and pays another full ~5 MB parser.c force.
    #
    # The contract asserted here is the one this whole script exists to hold:
    # "changed" and "could not tell" must stay distinguishable. Failing closed
    # with a named diagnostic is correct; a silent empty field is not.
    assert "unhashable input: tree-sitter-freshness.sh exists" test -f "$FRESHNESS_SCRIPT"
    if ! ts_have_hasher; then
        echo "  SKIP: no sha256sum/shasum on PATH — the guard degrades to UNAVAILABLE here"
        return 0
    fi

    local tmp
    tmp=$(mktemp -d) || return 1
    # chmod back first: a mode-0 file in the tree is fine for rm -rf (the DIR is
    # writable) but restoring keeps the cleanup robust under any umask/FS.
    CLEANUP_ACTIONS+=("chmod -R u+rw '$tmp' 2>/dev/null; rm -rf '$tmp'")

    local ts="$tmp/ts" target="$tmp/target"
    mkdir -p "$ts/src" "$target" || return 1
    cp "$TS_DIR/grammar.js"    "$ts/grammar.js" || return 1
    cp "$TS_DIR/src/scanner.c" "$ts/src/scanner.c" || return 1

    # scanner.c is the sharpest choice: it is the hand-written input whose
    # staleness this task exists to close, so a false verdict about it is the
    # exact failure mode under test.
    chmod a-r "$ts/src/scanner.c"

    # root (and some FS/capability configurations) ignore the mode bit entirely,
    # which would make every assertion below vacuously pass. Detect and skip.
    if head -c 1 "$ts/src/scanner.c" >/dev/null 2>&1; then
        echo "  SKIP: cannot make a file unreadable here (running as root, or FS ignores the mode bit)"
        return 0
    fi

    local rc=0 out
    out=$(REIFY_TS_FRESHNESS_TS_DIR="$ts" REIFY_TS_FRESHNESS_TARGET_DIR="$target" \
        bash "$FRESHNESS_SCRIPT" --print-fingerprint 2>&1) || rc=$?
    # An input that cannot be hashed is NOT a successfully-computed fingerprint.
    assert "unhashable input: --print-fingerprint exits non-zero" ts_rc_nonzero "$rc" "$out"
    # The load-bearing assertion. An empty hash is indistinguishable from a real
    # content change; it reds the gate for an unchanged file and poisons the ledger.
    assert "unhashable input: no manifest line carries an empty hash field" \
        ts_no_empty_hash_line "$out"
    # Matching the missing-input branch's behaviour: an operator has to know which
    # file to chmod.
    assert "unhashable input: the diagnostic names scanner.c" ts_text_has "$out" "scanner.c"

    # `ensure` must not record a fingerprint it could not compute. A poisoned
    # ledger is the persistent half of this defect: it survives the run and makes
    # every subsequent invocation re-force.
    local ensure_rc=0 ensure_out
    ensure_out=$(REIFY_TS_FRESHNESS_TS_DIR="$ts" REIFY_TS_FRESHNESS_TARGET_DIR="$target" \
        bash "$FRESHNESS_SCRIPT" ensure 2>&1) || ensure_rc=$?
    assert "unhashable input: ensure exits non-zero" ts_rc_nonzero "$ensure_rc" "$ensure_out"
    assert "unhashable input: ensure writes no ledger from an uncomputable fingerprint" \
        ts_no_file "$target/.tree-sitter-freshness.ledger"
}

# --- Main ---
ts_run_cases \
    test_freshness_script_exists_and_executable \
    test_freshness_script_lists_all_compiled_inputs \
    test_freshness_ignores_src_generated_files \
    test_freshness_check_verdicts \
    test_freshness_ensure_forces_and_is_idempotent \
    test_freshness_ensure_never_touches_generate_outputs \
    test_freshness_target_dir_override_is_a_clean_noop \
    test_freshness_refuses_partial_fingerprint_on_unhashable_input \
    test_semaphore_e2e_harness_isolates_the_freshness_guard \
    -- "$@"
test_summary
