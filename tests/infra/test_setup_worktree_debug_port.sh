#!/usr/bin/env bash
# run-all-bucket: pool
# Meta-tests for scripts/setup-worktree-debug-port.sh and the allocate_free_port()
# helper in scripts/lib_portable.sh.
#
# Contract: the script resolves a reify-debug port and prints it; it never
# writes .mcp.json and never sets skip-worktree. The committed .mcp.json
# carries the templated url http://127.0.0.1:${REIFY_DEBUG_PORT:-3939}/mcp.
#
# Parts:
#   1: allocate_free_port() unit tests
#   2: script contract (existence, shebang, strict mode, no .mcp.json needed)
#   3: the script prints a port and leaves .mcp.json byte-identical
#   4: REIFY_DEBUG_PORT resolution semantics
#   5: git hygiene (no skip-worktree bit, clean status, committed content kept)
#   6: committed .mcp.json: the session URL and the provisioned port agree
#   7: a skip-worktree bit left by an older run is lifted, the committed file restored

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
LIB_PORTABLE="$REPO_ROOT/scripts/lib_portable.sh"
SETUP_SCRIPT="$REPO_ROOT/scripts/setup-worktree-debug-port.sh"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

# Every mktemp -d below appends to _TMPDIRS; this one trap removes them all.
# (A per-test `trap ... EXIT` replaces the previous one, leaking all but the
# last tmpdir.)
_TMPDIRS=()
trap 'rm -rf "${_TMPDIRS[@]}"' EXIT

echo "=== setup-worktree-debug-port / allocate_free_port tests ==="

# ============================================================
# Part 1: allocate_free_port() unit tests
# ============================================================

echo ""
echo "--- Test 1: allocate_free_port is defined after sourcing lib_portable.sh ---"

assert "lib_portable.sh is sourceable" \
    bash -c "source '$LIB_PORTABLE'"

assert "allocate_free_port function is defined after sourcing" \
    bash -c "source '$LIB_PORTABLE' && declare -F allocate_free_port >/dev/null"

echo ""
echo "--- Test 2: allocate_free_port prints a single line matching ^[0-9]+$ ---"

assert "allocate_free_port output is exactly one line" \
    bash -c "
        source '$LIB_PORTABLE'
        out=\$(allocate_free_port)
        lines=\$(printf '%s\n' \"\$out\" | wc -l | tr -d ' ')
        [ \"\$lines\" -eq 1 ]
    "

assert "allocate_free_port output matches ^[0-9]+\$" \
    bash -c "
        source '$LIB_PORTABLE'
        out=\$(allocate_free_port)
        [[ \"\$out\" =~ ^[0-9]+$ ]]
    "

echo ""
echo "--- Test 3: allocate_free_port returns a value in 1..65535 ---"

assert "allocate_free_port returns a port in 1..65535" \
    bash -c "
        source '$LIB_PORTABLE'
        port=\$(allocate_free_port)
        [ \"\$port\" -ge 1 ] && [ \"\$port\" -le 65535 ]
    "

echo ""
echo "--- Test 4: allocate_free_port returns a bindable port ---"

assert "port returned by allocate_free_port is actually bindable" \
    bash -c "
        source '$LIB_PORTABLE'
        port=\$(allocate_free_port)
        python3 -c \"
import socket
s = socket.socket()
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(('', \$port))
s.close()
\"
    "

# ============================================================
# Part 2: script-contract tests
# ============================================================

echo ""
echo "--- Test 5: setup-worktree-debug-port.sh exists and is executable ---"

assert "setup-worktree-debug-port.sh file exists" \
    test -f "$SETUP_SCRIPT"

assert "setup-worktree-debug-port.sh is executable" \
    test -x "$SETUP_SCRIPT"

echo ""
echo "--- Test 6: script has correct shebang and strict mode ---"

assert "line 1 is #!/usr/bin/env bash" \
    bash -c "head -1 '$SETUP_SCRIPT' | grep -qF '#!/usr/bin/env bash'"

assert "script contains set -euo pipefail" \
    bash -c "grep -q 'set -euo pipefail' '$SETUP_SCRIPT'"

echo ""
echo "--- Test 7: script needs no .mcp.json ---"

_t7_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t7_tmpdir")

# No .mcp.json in the tmpdir: the script only resolves and prints a port.
_t7_rc=0
_t7_stdout=$("$SETUP_SCRIPT" "$_t7_tmpdir" 2>/dev/null) || _t7_rc=$?

assert "script exits 0 when .mcp.json is missing (rc=$_t7_rc)" \
    bash -c '[ "$1" -eq 0 ]' _ "$_t7_rc"

assert "stdout is exactly one line matching ^[1-9][0-9]*\$ (got: $_t7_stdout)" \
    bash -c '[ "$(printf "%s\n" "$1" | wc -l | tr -d " ")" -eq 1 ] && [[ "$1" =~ ^[1-9][0-9]*$ ]]' \
    _ "$_t7_stdout"

# ============================================================
# Part 3: the script prints a port and leaves .mcp.json byte-identical
# ============================================================

echo ""
echo "--- Test 8: script prints a bare integer to stdout only ---"

_t8_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t8_tmpdir")

# Run WITHOUT a valid REIFY_DEBUG_PORT so free allocation fires.
unset REIFY_DEBUG_PORT 2>/dev/null || true
_t8_rc=0
_t8_stdout=$(REIFY_DEBUG_PORT= "$SETUP_SCRIPT" "$_t8_tmpdir" 2>/dev/null) || _t8_rc=$?

assert "script exits 0" \
    bash -c '[ "$1" -eq 0 ]' _ "$_t8_rc"

assert "stdout is exactly one line" \
    bash -c '[ "$(printf "%s\n" "$1" | wc -l | tr -d " ")" -eq 1 ]' _ "$_t8_stdout"

assert "stdout matches ^[0-9]+\$" \
    bash -c '[[ "$1" =~ ^[0-9]+$ ]]' _ "$_t8_stdout"

echo ""
echo "--- Test 9: the script leaves .mcp.json byte-identical ---"

_t9_root=$(mktemp -d)
_TMPDIRS+=("$_t9_root")
_t9_dir="$_t9_root/worktree"
mkdir "$_t9_dir"
cp "$REPO_ROOT/.mcp.json" "$_t9_dir/.mcp.json"
# The pristine copy sits beside the worktree dir, outside it.
cp "$REPO_ROOT/.mcp.json" "$_t9_root/pristine.mcp.json"

_t9_rc=0
REIFY_DEBUG_PORT=4500 "$SETUP_SCRIPT" "$_t9_dir" >/dev/null 2>&1 || _t9_rc=$?

assert "REIFY_DEBUG_PORT=4500: script exits 0 (rc=$_t9_rc)" \
    bash -c '[ "$1" -eq 0 ]' _ "$_t9_rc"

assert "REIFY_DEBUG_PORT=4500: .mcp.json is byte-identical after the run" \
    cmp "$_t9_root/pristine.mcp.json" "$_t9_dir/.mcp.json"

_t9_rc=0
env -u REIFY_DEBUG_PORT "$SETUP_SCRIPT" "$_t9_dir" >/dev/null 2>&1 || _t9_rc=$?

assert "REIFY_DEBUG_PORT unset: script exits 0 (rc=$_t9_rc)" \
    bash -c '[ "$1" -eq 0 ]' _ "$_t9_rc"

assert "REIFY_DEBUG_PORT unset: .mcp.json is byte-identical after the run" \
    cmp "$_t9_root/pristine.mcp.json" "$_t9_dir/.mcp.json"

echo ""
echo "--- Test 10: no .mcp.json temp file is left behind ---"

assert "no .mcp.json.* temp file is left in the worktree dir" \
    bash -c 'shopt -s nullglob; f=("$1"/.mcp.json.*); [ "${#f[@]}" -eq 0 ] || { printf "%s\n" "${f[@]}"; false; }' \
    _ "$_t9_dir"

# ============================================================
# Part 4: REIFY_DEBUG_PORT resolution semantics
# ============================================================

echo ""
echo "--- Test 11: valid REIFY_DEBUG_PORT is honored ---"

_t11_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t11_tmpdir")

_t11_stdout=$(REIFY_DEBUG_PORT=4500 "$SETUP_SCRIPT" "$_t11_tmpdir" 2>/dev/null) || true

assert "valid REIFY_DEBUG_PORT=4500 echoed on stdout" \
    bash -c '[ "$1" = "4500" ]' _ "$_t11_stdout"

echo ""
echo "--- Test 12: empty REIFY_DEBUG_PORT falls back to allocation ---"

_t12_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t12_tmpdir")

_t12_stdout=$(REIFY_DEBUG_PORT="" "$SETUP_SCRIPT" "$_t12_tmpdir" 2>/dev/null) || true

assert "empty REIFY_DEBUG_PORT falls back: stdout is digits" \
    bash -c '[[ "$1" =~ ^[0-9]+$ ]]' _ "$_t12_stdout"

assert "empty REIFY_DEBUG_PORT falls back: result != empty string" \
    bash -c '[ -n "$1" ]' _ "$_t12_stdout"

echo ""
echo "--- Test 13: non-digit REIFY_DEBUG_PORT falls back to allocation ---"

_t13_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t13_tmpdir")

_t13_stdout=$(REIFY_DEBUG_PORT="abc" "$SETUP_SCRIPT" "$_t13_tmpdir" 2>/dev/null) || true

assert "non-digit REIFY_DEBUG_PORT falls back: stdout is digits" \
    bash -c '[[ "$1" =~ ^[0-9]+$ ]]' _ "$_t13_stdout"

assert "non-digit REIFY_DEBUG_PORT falls back: not abc" \
    bash -c '[ "$1" != "abc" ]' _ "$_t13_stdout"

echo ""
echo "--- Test 14: whitespace-padded REIFY_DEBUG_PORT falls back (strict, no strip) ---"

_t14_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t14_tmpdir")

_t14_stdout=$(REIFY_DEBUG_PORT=" 4500 " "$SETUP_SCRIPT" "$_t14_tmpdir" 2>/dev/null) || true

assert "whitespace-padded REIFY_DEBUG_PORT falls back: stdout is digits" \
    bash -c '[[ "$1" =~ ^[0-9]+$ ]]' _ "$_t14_stdout"

assert "whitespace-padded REIFY_DEBUG_PORT falls back: not ' 4500 '" \
    bash -c '[ "$1" != " 4500 " ]' _ "$_t14_stdout"

echo ""
echo "--- Test 15: REIFY_DEBUG_PORT=0 (out-of-range) falls back ---"

_t15_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t15_tmpdir")

_t15_stdout=$(REIFY_DEBUG_PORT="0" "$SETUP_SCRIPT" "$_t15_tmpdir" 2>/dev/null) || true

assert "REIFY_DEBUG_PORT=0 falls back: stdout is digits" \
    bash -c '[[ "$1" =~ ^[0-9]+$ ]]' _ "$_t15_stdout"

assert "REIFY_DEBUG_PORT=0 falls back: not 0" \
    bash -c '[ "$1" != "0" ]' _ "$_t15_stdout"

echo ""
echo "--- Test 16: REIFY_DEBUG_PORT=70000 (out-of-range) falls back ---"

_t16_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t16_tmpdir")

_t16_stdout=$(REIFY_DEBUG_PORT="70000" "$SETUP_SCRIPT" "$_t16_tmpdir" 2>/dev/null) || true

assert "REIFY_DEBUG_PORT=70000 falls back: stdout is in 1..65535" \
    bash -c '[ "$1" -ge 1 ] && [ "$1" -le 65535 ]' _ "$_t16_stdout"

# ============================================================
# Part 5: git hygiene: no skip-worktree bit, clean status
# ============================================================

# _git <repo> <args...>: git in a throwaway repo, with an identity of its own.
_git() {
    local repo="$1"
    shift
    git -C "$repo" -c user.name=test -c user.email=test@example.invalid "$@"
}

echo ""
echo "--- Test 17: the script sets no skip-worktree bit and leaves the tree clean ---"

_t17_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t17_tmpdir")

# Set up a throwaway git repo with .mcp.json committed.
_git "$_t17_tmpdir" init -q
cp "$REPO_ROOT/.mcp.json" "$_t17_tmpdir/.mcp.json"
_git "$_t17_tmpdir" add .mcp.json
_git "$_t17_tmpdir" commit -q -m "add .mcp.json"

_t17_rc=0
"$SETUP_SCRIPT" "$_t17_tmpdir" >/dev/null 2>&1 || _t17_rc=$?

assert "script exits 0 in a git work tree (rc=$_t17_rc)" \
    bash -c '[ "$1" -eq 0 ]' _ "$_t17_rc"

assert "skip-worktree bit is NOT set on .mcp.json (ls-files -v tag is H)" \
    bash -c 'tag=$(git -C "$1" ls-files -v -- .mcp.json); echo "tag line: $tag"; [ "${tag%% *}" = "H" ]' \
    _ "$_t17_tmpdir"

assert "git status --porcelain is empty" \
    bash -c 'status=$(git -C "$1" status --porcelain); echo "$status"; [ -z "$status" ]' \
    _ "$_t17_tmpdir"

assert ".mcp.json equals git show HEAD:.mcp.json" \
    bash -c 'cmp <(git -C "$1" show HEAD:.mcp.json) "$1/.mcp.json"' \
    _ "$_t17_tmpdir"

echo ""
echo "--- Test 18: script succeeds outside a git work tree (no-op) ---"

_t18_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t18_tmpdir")
cp "$REPO_ROOT/.mcp.json" "$_t18_tmpdir/.mcp.json"

# _t18_tmpdir is not a git repo: any git step must be a guarded no-op.
_t18_rc=0
"$SETUP_SCRIPT" "$_t18_tmpdir" >/dev/null 2>&1 || _t18_rc=$?

assert "script succeeds (rc=0) outside a git work tree" \
    bash -c '[ "$1" -eq 0 ]' _ "$_t18_rc"

# ============================================================
# Part 6: committed .mcp.json: the session URL and the provisioned port agree
# ============================================================
#
# _session_reify_debug_url <mcp.json>
#   Models how Claude Code builds the reify-debug URL from .mcp.json and the
#   CURRENT environment (measured on CLI 2.1.347): each ${NAME} / ${NAME:-DEFAULT}
#   becomes os.environ[NAME] when NAME is SET, even when it is empty; otherwise
#   DEFAULT. With no default and NAME unset it exits non-zero. Prints the URL.
_session_reify_debug_url() {
    python3 -I - "$1" <<'PY'
import json
import os
import re
import sys

with open(sys.argv[1], encoding="utf-8") as fh:
    url = json.load(fh)["mcpServers"]["reify-debug"]["url"]

missing = []


def _expand(m):
    name, default = m.group(1), m.group(2)
    if name in os.environ:
        return os.environ[name]
    if default is not None:
        return default
    missing.append(name)
    return ""


out = re.sub(r"\$\{([A-Za-z_][A-Za-z0-9_]*)(?::-([^}]*))?\}", _expand, url)
if missing:
    sys.stderr.write("unset, no default: %s\n" % ", ".join(missing))
    sys.exit(1)
print(out)
PY
}

# The working-tree file: it is what the CLI reads.
_P6_MCP="$REPO_ROOT/.mcp.json"

echo ""
echo "--- Test 19: REIFY_DEBUG_PORT=4500 → the session URL names :4500 ---"

_t19_url=$(REIFY_DEBUG_PORT=4500 _session_reify_debug_url "$_P6_MCP" 2>&1) || true

assert "REIFY_DEBUG_PORT=4500 expands the url to http://127.0.0.1:4500/mcp (got: $_t19_url)" \
    bash -c '[ "$1" = "http://127.0.0.1:4500/mcp" ]' _ "$_t19_url"

echo ""
echo "--- Test 20: REIFY_DEBUG_PORT unset → the session URL names :3939 ---"

# 3939 is what reify-gui binds when the variable is unset
# (debug_protocol.rs DEFAULT_DEBUG_PORT; run-gui-dev.sh's default).
_t20_url=$(unset REIFY_DEBUG_PORT; _session_reify_debug_url "$_P6_MCP" 2>&1) || true

assert "unset REIFY_DEBUG_PORT expands the url to http://127.0.0.1:3939/mcp (got: $_t20_url)" \
    bash -c '[ "$1" = "http://127.0.0.1:3939/mcp" ]' _ "$_t20_url"

echo ""
echo "--- Test 21: round trip: the script's port, exported, is the session URL's port ---"

_t21_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t21_tmpdir")

_t21_port=$(env -u REIFY_DEBUG_PORT "$SETUP_SCRIPT" "$_t21_tmpdir" 2>/dev/null) || true

assert "script prints a port (got: $_t21_port)" \
    bash -c '[[ "$1" =~ ^[1-9][0-9]*$ ]]' _ "$_t21_port"

_t21_url=$(REIFY_DEBUG_PORT="$_t21_port" _session_reify_debug_url "$_P6_MCP" 2>&1) || true

assert "REIFY_DEBUG_PORT=<script port> expands the url to http://127.0.0.1:$_t21_port/mcp (got: $_t21_url)" \
    bash -c '[ "$1" = "http://127.0.0.1:$2/mcp" ]' _ "$_t21_url" "$_t21_port"

echo ""
echo "--- Test 22: committed .mcp.json keeps its sibling entries ---"

assert "fused-memory and escalation entries are present in .mcp.json" \
    python3 -I -c '
import json, sys
servers = json.load(open(sys.argv[1], encoding="utf-8"))["mcpServers"]
sys.exit(0 if {"fused-memory", "escalation"} <= set(servers) else 1)
' "$_P6_MCP"

# ============================================================
# Part 7: a skip-worktree bit left by an older run is lifted
# ============================================================
#
# Older versions of the script patched .mcp.json to a literal per-lane port and
# hid it with skip-worktree. The script now lifts that bit and restores the
# committed file, and only when the bit is set.

# _mk_mcp_repo <dir>: a throwaway git repo with the working-tree .mcp.json
# (templated) committed.
_mk_mcp_repo() {
    _git "$1" init -q
    cp "$REPO_ROOT/.mcp.json" "$1/.mcp.json"
    _git "$1" add .mcp.json
    _git "$1" commit -q -m "add .mcp.json"
}

# _leave_legacy_bit <dir>: what an older run left: a literal port, hidden.
_leave_legacy_bit() {
    sed 's/\${REIFY_DEBUG_PORT:-3939}/50513/' "$REPO_ROOT/.mcp.json" > "$1/.mcp.json"
    _git "$1" update-index --skip-worktree -- .mcp.json
}

echo ""
echo "--- Test 23: a legacy skip-worktree bit is lifted and the committed file restored ---"

_t23_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t23_tmpdir")
_mk_mcp_repo "$_t23_tmpdir"
_leave_legacy_bit "$_t23_tmpdir"

assert "fixture: the bit is set (ls-files -v tag is S) and the file holds :50513" \
    bash -c 'tag=$(git -C "$1" ls-files -v -- .mcp.json); echo "tag line: $tag"; [ "${tag%% *}" = "S" ] && grep -qF "127.0.0.1:50513/mcp" "$1/.mcp.json"' \
    _ "$_t23_tmpdir"

_t23_rc=0
_t23_stdout=$(env -u REIFY_DEBUG_PORT "$SETUP_SCRIPT" "$_t23_tmpdir" 2>/dev/null) || _t23_rc=$?

assert "(a) script exits 0 (rc=$_t23_rc) and prints one port line (got: $_t23_stdout)" \
    bash -c '[ "$1" -eq 0 ] && [ "$(printf "%s\n" "$2" | wc -l | tr -d " ")" -eq 1 ] && [[ "$2" =~ ^[1-9][0-9]*$ ]]' \
    _ "$_t23_rc" "$_t23_stdout"

assert "(b) the bit is lifted (ls-files -v tag is H)" \
    bash -c 'tag=$(git -C "$1" ls-files -v -- .mcp.json); echo "tag line: $tag"; [ "${tag%% *}" = "H" ]' \
    _ "$_t23_tmpdir"

assert "(c) .mcp.json equals git show HEAD:.mcp.json (the literal port is gone)" \
    bash -c 'cmp <(git -C "$1" show HEAD:.mcp.json) "$1/.mcp.json"' \
    _ "$_t23_tmpdir"

assert "(d) git status --porcelain is empty" \
    bash -c 'status=$(git -C "$1" status --porcelain); echo "$status"; [ -z "$status" ]' \
    _ "$_t23_tmpdir"

echo ""
echo "--- Test 24: with no bit set, a visible local edit to .mcp.json is left alone ---"

_t24_root=$(mktemp -d)
_TMPDIRS+=("$_t24_root")
_t24_tmpdir="$_t24_root/repo"
mkdir "$_t24_tmpdir"
_mk_mcp_repo "$_t24_tmpdir"
sed 's/\${REIFY_DEBUG_PORT:-3939}/50513/' "$REPO_ROOT/.mcp.json" > "$_t24_tmpdir/.mcp.json"
# A copy of the edit, outside the repo, to compare against after the run.
_t24_edited="$_t24_root/edited.mcp.json"
cp "$_t24_tmpdir/.mcp.json" "$_t24_edited"

_t24_rc=0
env -u REIFY_DEBUG_PORT "$SETUP_SCRIPT" "$_t24_tmpdir" >/dev/null 2>&1 || _t24_rc=$?

assert "(e) script exits 0 (rc=$_t24_rc)" \
    bash -c '[ "$1" -eq 0 ]' _ "$_t24_rc"

assert "(e) the local edit is still in the file" \
    cmp "$_t24_edited" "$_t24_tmpdir/.mcp.json"

assert "(e) git status still shows ' M .mcp.json'" \
    bash -c 'status=$(git -C "$1" status --porcelain); echo "$status"; [ "$status" = " M .mcp.json" ]' \
    _ "$_t24_tmpdir"

echo ""
echo "--- Test 25: the bit cannot be lifted (index.lock held) → non-zero, stderr names .mcp.json ---"

_t25_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t25_tmpdir")
_mk_mcp_repo "$_t25_tmpdir"
_leave_legacy_bit "$_t25_tmpdir"
: > "$_t25_tmpdir/.git/index.lock"

_t25_rc=0
_t25_stderr=$(env -u REIFY_DEBUG_PORT "$SETUP_SCRIPT" "$_t25_tmpdir" 2>&1 >/dev/null) || _t25_rc=$?
rm -f "$_t25_tmpdir/.git/index.lock"

assert "(f) script exits non-zero (rc=$_t25_rc)" \
    bash -c '[ "$1" -ne 0 ]' _ "$_t25_rc"

assert "(f) stderr names .mcp.json" \
    bash -c 'printf "%s\n" "$1"; printf "%s\n" "$1" | grep -qF ".mcp.json"' \
    _ "$_t25_stderr"

echo ""
echo "--- Test 26: git writing to stderr (inherited GIT_TRACE=1) does not hide the bit ---"

# GIT_TRACE=1 makes every git command write trace lines to stderr before its
# own output. The tag that decides whether to lift the bit must be read from
# git's stdout only, or the bit stays set while the script exits 0.
_t26_tmpdir=$(mktemp -d)
_TMPDIRS+=("$_t26_tmpdir")
_mk_mcp_repo "$_t26_tmpdir"
_leave_legacy_bit "$_t26_tmpdir"

_t26_rc=0
env -u REIFY_DEBUG_PORT GIT_TRACE=1 "$SETUP_SCRIPT" "$_t26_tmpdir" >/dev/null 2>&1 || _t26_rc=$?

assert "(g) script exits 0 (rc=$_t26_rc)" \
    bash -c '[ "$1" -eq 0 ]' _ "$_t26_rc"

assert "(g) the bit is lifted (ls-files -v tag is H)" \
    bash -c 'tag=$(git -C "$1" ls-files -v -- .mcp.json); echo "tag line: $tag"; [ "${tag%% *}" = "H" ]' \
    _ "$_t26_tmpdir"

assert "(g) .mcp.json equals git show HEAD:.mcp.json (the literal port is gone)" \
    bash -c 'cmp <(git -C "$1" show HEAD:.mcp.json) "$1/.mcp.json"' \
    _ "$_t26_tmpdir"

echo ""
echo "--- Test 27: the checkout fails after the bit is lifted → non-zero, bit set again, a rerun lifts it ---"

# A git shim first on PATH fails `checkout` and passes every other command to
# the real git, so `update-index --no-skip-worktree` succeeds and the checkout
# that follows it fails. The bit must be set again, or the stale literal port
# becomes a visible edit (tag H) that a rerun takes for a developer's own edit
# and leaves in place.
_t27_root=$(mktemp -d)
_TMPDIRS+=("$_t27_root")
_t27_tmpdir="$_t27_root/repo"
_t27_bin="$_t27_root/bin"
mkdir "$_t27_tmpdir" "$_t27_bin"
_mk_mcp_repo "$_t27_tmpdir"
_leave_legacy_bit "$_t27_tmpdir"

_t27_real_git=$(type -P git)
cat > "$_t27_bin/git" <<EOF
#!/usr/bin/env bash
for _arg in "\$@"; do
    if [ "\$_arg" = checkout ]; then
        echo "fatal: injected checkout failure (test 27)" >&2
        exit 128
    fi
done
exec "$_t27_real_git" "\$@"
EOF
chmod +x "$_t27_bin/git"

_t27_rc=0
_t27_stderr=$(env -u REIFY_DEBUG_PORT PATH="$_t27_bin:$PATH" "$SETUP_SCRIPT" "$_t27_tmpdir" 2>&1 >/dev/null) || _t27_rc=$?

assert "(h) script exits non-zero (rc=$_t27_rc)" \
    bash -c '[ "$1" -ne 0 ]' _ "$_t27_rc"

assert "(h) stderr names .mcp.json and the failed checkout" \
    bash -c 'printf "%s\n" "$1"; printf "%s\n" "$1" | grep -qF ".mcp.json" && printf "%s\n" "$1" | grep -qF "injected checkout failure"' \
    _ "$_t27_stderr"

assert "(h) the bit is set again (ls-files -v tag is S), so a rerun acts on it" \
    bash -c 'tag=$(git -C "$1" ls-files -v -- .mcp.json); echo "tag line: $tag"; [ "${tag%% *}" = "S" ]' \
    _ "$_t27_tmpdir"

_t27_rerun_rc=0
env -u REIFY_DEBUG_PORT "$SETUP_SCRIPT" "$_t27_tmpdir" >/dev/null 2>&1 || _t27_rerun_rc=$?

assert "(h) a rerun with a working git exits 0 (rc=$_t27_rerun_rc)" \
    bash -c '[ "$1" -eq 0 ]' _ "$_t27_rerun_rc"

assert "(h) after the rerun the bit is lifted (tag H) and .mcp.json equals HEAD" \
    bash -c 'tag=$(git -C "$1" ls-files -v -- .mcp.json); echo "tag line: $tag"; [ "${tag%% *}" = "H" ] && cmp <(git -C "$1" show HEAD:.mcp.json) "$1/.mcp.json"' \
    _ "$_t27_tmpdir"

# ============================================================
# Summary
# ============================================================

test_summary
