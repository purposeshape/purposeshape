#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 5154.
#
# Hermetic unit test for the transitive source-closure walk
# (derive_source_closure) in tests/infra/copy_list_preflight_lib.sh. The
# sandbox builder that copies the closure, and the proof that every sandbox
# builder goes through it, live in test_verify_sandbox_inventory.py.
#
# Two halves:
#   1. SYNTHETIC closure grammar coverage — a throwaway "srepo/scripts"
#      tree exercises every source-line idiom the real scripts/ tree uses
#      (direct $SCRIPT_DIR/, nested-quote $(dirname BASH_SOURCE)/, a bare
#      $VAR_DIR/ idiom), the false-match decoys task 4525 already guards
#      against (comment lines, `# shellcheck source=`, a string literal that
#      merely mentions the token), the documented pure-variable-indirection
#      limitation (skipped, not resolved), and a back-edge cycle.
#   2. REAL-CLOSURE non-vacuity check against the live $REPO_ROOT/scripts
#      tree: the derived closure of verify.sh must contain lib_slot_acquire.sh
#      even though verify.sh never sources it directly (only transitively,
#      via lib_test_semaphore.sh) — proving the recursive helper protects a
#      lib the OLD direct-only grep (test_verify_throughput.sh's inline
#      preflight, pre-task-5154) would miss.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$SCRIPT_DIR/copy_list_preflight_lib.sh" ] || { echo "ERROR: copy_list_preflight_lib.sh not found at $SCRIPT_DIR/copy_list_preflight_lib.sh"; exit 1; }
source "$SCRIPT_DIR/copy_list_preflight_lib.sh"

_TMPDIRS=()
cleanup() { for d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$d"; done; }
trap cleanup EXIT

echo "=== copy_list_preflight_lib.sh: transitive source closure ==="

# ---------------------------------------------------------------------------
# Checker helpers (predicates run directly by assert(); exit code is the
# PASS/FAIL signal, stdout/stderr is captured and dumped by assert() on FAIL).
# ---------------------------------------------------------------------------

# closure_equals DIR ENTRY EXPECTED_NEWLINE_LIST — exact-match check.
closure_equals() {
    local dir="$1" entry="$2" expected="$3" got
    got="$(derive_source_closure "$dir" "$entry")"
    if [ "$got" != "$expected" ]; then
        echo "expected:"
        printf '%s\n' "$expected"
        echo "got:"
        printf '%s\n' "$got"
        return 1
    fi
}

# closure_has DIR ENTRY NEEDLE — true iff NEEDLE is an exact line of the closure.
closure_has() {
    local dir="$1" entry="$2" needle="$3"
    derive_source_closure "$dir" "$entry" | grep -qxF "$needle"
}

# closure_lacks DIR ENTRY NEEDLE — true iff NEEDLE is NOT a line of the closure.
closure_lacks() {
    local dir="$1" entry="$2" needle="$3"
    ! derive_source_closure "$dir" "$entry" | grep -qxF "$needle"
}

# closure_terminates DIR ENTRY — proves the walk halts despite a back-edge.
closure_terminates() {
    local dir="$1" entry="$2"
    timeout 10 bash -c 'source "$1"; derive_source_closure "$2" "$3" >/dev/null' \
        _ "$SCRIPT_DIR/copy_list_preflight_lib.sh" "$dir" "$entry"
}

# ---------------------------------------------------------------------------
# Build a synthetic authoritative "scripts/" tree covering every grammar case.
#
#   verify.sh --(direct $SCRIPT_DIR/)--> liba.sh, libb.sh
#   verify.sh --($ROOT/scripts/, a root idiom naming the walked dir)--> libf.sh
#   liba.sh   --(nested-quote $(dirname BASH_SOURCE) idiom)--> libc.sh
#   libc.sh   --(bare $VAR_DIR/ idiom, depth-3)--> libd.sh
#   libc.sh   --(pure-variable indirection; documented limitation)--> libe.sh   [NOT resolved]
#   libd.sh   --(back-edge, cycle-safety)--> liba.sh
#   libb.sh   is a leaf (no sources)
#   libf.sh   is a leaf (no sources)
#
# Plus decoys inside verify.sh that a naive "mentions the token" grep would
# false-match on (task 4525 class): a comment-only source line, a
# `# shellcheck source=` directive, and an echoed string literal. And two
# source lines reaching another directory (`$SCRIPT_DIR/../`, `$ROOT/sub/`),
# which name no lib of the walked directory (task 9112).
# ---------------------------------------------------------------------------
SREPO="$(mktemp -d)"
_TMPDIRS+=("$SREPO")
mkdir -p "$SREPO/scripts"

cat > "$SREPO/scripts/verify.sh" <<'VERIFY_EOF'
#!/usr/bin/env bash
# synthetic verify.sh for copy-list-preflight closure tests (task 5154)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
#   source "$SCRIPT_DIR/comment_only.sh"
# shellcheck source=scripts/sc_only.sh
echo 'source "$X/echo_decoy.sh"'
source "$SCRIPT_DIR/../tests/infra/up_dir.sh"
source "$ROOT/tests/infra/sub_dir.sh"
source "$SCRIPT_DIR/liba.sh"
source "$SCRIPT_DIR/libb.sh"
source "$ROOT/scripts/libf.sh"
VERIFY_EOF

cat > "$SREPO/scripts/libf.sh" <<'LIBF_EOF'
#!/usr/bin/env bash
# synthetic libf.sh — leaf, sourced through a repo-root idiom naming scripts/.
LIBF_EOF

cat > "$SREPO/scripts/liba.sh" <<'LIBA_EOF'
#!/usr/bin/env bash
# synthetic liba.sh — sources libc.sh via the nested-quote BASH_SOURCE idiom.
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/libc.sh"
LIBA_EOF

cat > "$SREPO/scripts/libb.sh" <<'LIBB_EOF'
#!/usr/bin/env bash
# synthetic libb.sh — leaf, no further sources.
LIBB_EOF

cat > "$SREPO/scripts/libc.sh" <<'LIBC_EOF'
#!/usr/bin/env bash
# synthetic libc.sh — sources libd.sh via a bare $VAR_DIR idiom (depth-3),
# plus a pure-variable indirection to libe.sh that must NOT be resolved
# (documented limitation: pure-variable `source "$var"` lines are not
# statically parsed — the filename lives on a separate assignment line/
# statement that does not itself start with source/.).
LIBC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$LIBC_DIR/libd.sh"
_p="$LIBC_DIR/libe.sh"; source "$_p"
LIBC_EOF

cat > "$SREPO/scripts/libd.sh" <<'LIBD_EOF'
#!/usr/bin/env bash
# synthetic libd.sh — back-edge to liba.sh (cycle-safety guard).
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPT_DIR/liba.sh"
LIBD_EOF

cat > "$SREPO/scripts/libe.sh" <<'LIBE_EOF'
#!/usr/bin/env bash
# synthetic libe.sh — reachable only via a pure-variable indirection from
# libc.sh; must NOT appear in the derived closure (documented limitation).
LIBE_EOF

echo ""
echo "--- derive_source_closure: synthetic grammar coverage ---"
assert "closure(verify.sh) == exactly {liba,libb,libc,libd,libf}.sh" \
    closure_equals "$SREPO/scripts" verify.sh "$(printf 'liba.sh\nlibb.sh\nlibc.sh\nlibd.sh\nlibf.sh')"
assert "closure includes a \$ROOT/scripts/ source from a scripts/ file (the walked directory)" \
    closure_has "$SREPO/scripts" verify.sh libf.sh
assert "closure excludes comment-only decoy line" \
    closure_lacks "$SREPO/scripts" verify.sh comment_only.sh
assert "closure excludes shellcheck-directive decoy line" \
    closure_lacks "$SREPO/scripts" verify.sh sc_only.sh
assert "closure excludes echoed-string decoy line" \
    closure_lacks "$SREPO/scripts" verify.sh echo_decoy.sh
assert "closure excludes a \$DIR/../ source into another directory" \
    closure_lacks "$SREPO/scripts" verify.sh up_dir.sh
assert "closure excludes a \$ROOT/sub/ source into another directory" \
    closure_lacks "$SREPO/scripts" verify.sh sub_dir.sh
assert "closure excludes libe.sh (pure-variable indirection, documented limitation)" \
    closure_lacks "$SREPO/scripts" verify.sh libe.sh
assert "closure walk terminates despite libd->liba back-edge (cycle-safety)" \
    closure_terminates "$SREPO/scripts" verify.sh

echo ""
echo "--- derive_source_closure: REAL closure non-vacuity (live \$REPO_ROOT/scripts) ---"
# verify_sandbox_inventory walks the closure of each *.sh `verify.py
# --print-gates` lists; scripts/verify.sh is the exec shim and sources
# nothing since the cutover (S18 ζ, task 9112), so the live entries here are two
# listed libs with a real chain. Non-vacuity discriminator: lib_event_log.sh is
# reached ONLY transitively (lib_test_semaphore.sh -> lib_slot_acquire.sh ->
# lib_event_log.sh), and occt-scope-lib.sh likewise (release-scope-lib.sh ->
# affected-crates-lib.sh -> occt-scope-lib.sh); a direct-only grep would miss both.
assert "real closure(lib_test_semaphore.sh) contains TRANSITIVE lib_event_log.sh (non-vacuity)" \
    closure_has "$REPO_ROOT/scripts" lib_test_semaphore.sh lib_event_log.sh
assert "real closure(lib_test_semaphore.sh) contains direct lib_slot_acquire.sh" \
    closure_has "$REPO_ROOT/scripts" lib_test_semaphore.sh lib_slot_acquire.sh
assert "real closure(release-scope-lib.sh) contains TRANSITIVE occt-scope-lib.sh (non-vacuity)" \
    closure_has "$REPO_ROOT/scripts" release-scope-lib.sh occt-scope-lib.sh
assert "real closure(release-scope-lib.sh) contains direct affected-crates-lib.sh" \
    closure_has "$REPO_ROOT/scripts" release-scope-lib.sh affected-crates-lib.sh

test_summary
