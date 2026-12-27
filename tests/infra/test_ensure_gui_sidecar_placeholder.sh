#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 4378.
# Tests scripts/ensure-gui-sidecar-placeholder.sh behaviour:
#   (a) creates an executable reify-sidecar-<triple> stub under
#       <root>/gui/src-tauri/sidecar/ when it does not exist;
#   (b) is idempotent — never clobbers an already-existing file;
#   (c) `--check` reports the stub's presence (exit 0/1) and writes nothing,
#       and a mistyped mode is refused without creating anything.
#
# The test drives the script against an isolated tmpdir root so it never
# mutates the real worktree, mirroring the hermetic pattern used by
# test_setup_worktree_debug_port.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

# Cleanup helper.
_TMPDIRS=()
cleanup() { for d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$d"; done; }
trap cleanup EXIT

echo "=== ensure-gui-sidecar-placeholder.sh behaviour tests ==="

# ---------------------------------------------------------------------------
# Scenario 1: stub is created when absent
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 1: creates executable stub when absent ---"

TMP1="$(mktemp -d)"
_TMPDIRS+=("$TMP1")

_exit_code=0
bash "$REPO_ROOT/scripts/ensure-gui-sidecar-placeholder.sh" "$TMP1" || _exit_code=$?

assert "exits 0" test "$_exit_code" -eq 0

# Exactly one file matching the glob — nullglob ensures zero matches ⇒ empty
# array rather than a 1-element array containing the literal pattern string.
shopt -s nullglob
_matches=("$TMP1"/gui/src-tauri/sidecar/reify-sidecar-*)
shopt -u nullglob
assert "exactly one sidecar stub created" test "${#_matches[@]}" -eq 1

# The created file exists (glob didn't expand to the literal pattern string).
assert "stub file exists on disk" test -f "${_matches[0]}"

# The created file is executable.
assert "stub file is executable" test -x "${_matches[0]}"

# ---------------------------------------------------------------------------
# Scenario 2: idempotency — existing file is NOT clobbered
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 2: idempotent — does not clobber existing file ---"

TMP2="$(mktemp -d)"
_TMPDIRS+=("$TMP2")

# Run the script once to let it create the canonical stub — the test does NOT
# re-derive the triple, avoiding any logic duplication with the script itself.
bash "$REPO_ROOT/scripts/ensure-gui-sidecar-placeholder.sh" "$TMP2"

# Find the created stub via glob (nullglob so zero matches ⇒ empty array).
shopt -s nullglob
_stubs2=("$TMP2"/gui/src-tauri/sidecar/reify-sidecar-*)
shopt -u nullglob
assert "first run: exactly one stub created" test "${#_stubs2[@]}" -eq 1

# Overwrite the created stub with a sentinel to detect any clobber on re-run.
_sidecar_path="${_stubs2[0]}"
_sentinel="SENTINEL_DO_NOT_CLOBBER_4378"
printf '%s\n' "$_sentinel" > "$_sidecar_path"
chmod +x "$_sidecar_path"

# Run the script again — it should detect the file already exists and leave it alone.
_exit_code2=0
bash "$REPO_ROOT/scripts/ensure-gui-sidecar-placeholder.sh" "$TMP2" || _exit_code2=$?

assert "idempotent: exits 0" test "$_exit_code2" -eq 0

_got_content="$(cat "$_sidecar_path")"
assert "idempotent: sentinel content unchanged" test "$_got_content" = "$_sentinel"

# Confirm no second stub was created alongside the existing one.
shopt -s nullglob
_stubs2_after=("$TMP2"/gui/src-tauri/sidecar/reify-sidecar-*)
shopt -u nullglob
assert "idempotent: still exactly one stub after second run" test "${#_stubs2_after[@]}" -eq 1

# ---------------------------------------------------------------------------
# Scenario 3: --check on an absent stub exits exactly 1 and creates nothing
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 3: --check reports an absent stub and creates nothing ---"

TMP3="$(mktemp -d)"
_TMPDIRS+=("$TMP3")

_exit_code3=0
_stderr3="$(bash "$REPO_ROOT/scripts/ensure-gui-sidecar-placeholder.sh" --check "$TMP3" 2>&1 >/dev/null)" || _exit_code3=$?

assert "--check absent: exits exactly 1" test "$_exit_code3" -eq 1
assert "--check absent: gui/ was not created" test ! -e "$TMP3/gui"
# Exit 1 is also what a usage refusal could return, so the diagnostic is what
# shows the check itself ran: it names the missing stub's path.
_names_missing_path3() { grep -qF -- "$TMP3/gui/src-tauri/sidecar/reify-sidecar-" <<<"$_stderr3"; }
assert "--check absent: stderr names the missing stub path" _names_missing_path3

# ---------------------------------------------------------------------------
# Scenario 4: --check on a present stub exits 0 and leaves it untouched
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 4: --check reports a present stub and leaves it untouched ---"

TMP4="$(mktemp -d)"
_TMPDIRS+=("$TMP4")

# The default mode makes the stub, so the test never re-derives the triple.
bash "$REPO_ROOT/scripts/ensure-gui-sidecar-placeholder.sh" "$TMP4" 2>/dev/null

shopt -s nullglob
_stubs4=("$TMP4"/gui/src-tauri/sidecar/reify-sidecar-*)
shopt -u nullglob
assert "--check present: setup made exactly one stub" test "${#_stubs4[@]}" -eq 1

_sentinel4="SENTINEL_CHECK_IS_READ_ONLY_12900"
printf '%s\n' "$_sentinel4" > "${_stubs4[0]}"

_exit_code4=0
bash "$REPO_ROOT/scripts/ensure-gui-sidecar-placeholder.sh" --check "$TMP4" 2>/dev/null || _exit_code4=$?

assert "--check present: exits 0" test "$_exit_code4" -eq 0
_got_content4="$(cat "${_stubs4[0]}")"
assert "--check present: sentinel content unchanged" test "$_got_content4" = "$_sentinel4"
shopt -s nullglob
_stubs4_after=("$TMP4"/gui/src-tauri/sidecar/reify-sidecar-*)
shopt -u nullglob
assert "--check present: still exactly one stub" test "${#_stubs4_after[@]}" -eq 1

# ---------------------------------------------------------------------------
# Scenario 5: a mistyped mode is refused and creates nothing
# ---------------------------------------------------------------------------
echo ""
echo "--- Scenario 5: a mistyped mode is refused and creates nothing ---"

TMP5="$(mktemp -d)"
_TMPDIRS+=("$TMP5")

_exit_code5=0
bash "$REPO_ROOT/scripts/ensure-gui-sidecar-placeholder.sh" --chek "$TMP5" 2>/dev/null || _exit_code5=$?

assert "mistyped mode: exits non-zero" test "$_exit_code5" -ne 0
assert "mistyped mode: gui/ was not created" test ! -e "$TMP5/gui"

test_summary
