#!/usr/bin/env bash
# scripts/setup-worktree-debug-port.sh — Resolve a per-worktree reify-debug port
# and print it.
#
# Usage:
#   port=$(scripts/setup-worktree-debug-port.sh [worktree_dir])
#   export REIFY_DEBUG_PORT=$port
#
# Stdout: the resolved port integer, one line, nothing else.
# Stderr: all diagnostics and progress messages.
#
# If REIFY_DEBUG_PORT is already set to a valid port (leading-zero-free integer,
# 1..65535, no whitespace — regex ^[1-9][0-9]*$), it is used verbatim.  Otherwise
# a free ephemeral port is allocated via allocate_free_port() from lib_portable.sh.
#
# CONTRACT
#   - This script resolves a port and prints it.  It never writes .mcp.json.
#   - .mcp.json commits the reify-debug url as
#       http://127.0.0.1:${REIFY_DEBUG_PORT:-3939}/mcp
#     which Claude Code expands from the session's environment when the
#     session starts.
#   - reify-gui and its launchers (run-gui-dev.sh, `reify gui --debug`) bind
#     that same REIFY_DEBUG_PORT, default 3939.  So the session's MCP client and
#     the GUI agree by construction (esc-4202-61) when the caller exports the
#     printed port BEFORE starting the session and any launcher, or leaves the
#     variable unset.
#   - Claude Code applies the :-3939 default only when the variable is UNSET.
#     An empty or malformed value leaves the session with no usable URL, so
#     export only this script's output.

set -euo pipefail

# ── resolve worktree dir ──────────────────────────────────────────────────────

# Optional positional arg: target worktree directory.
# Default: the repo root (two levels up from this script's location).
_SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [ $# -gt 1 ]; then
    echo "Usage: $(basename "$0") [worktree_dir]" >&2
    echo "  worktree_dir  Optional path to the worktree root (default: repo root)" >&2
    exit 1
fi

if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
    echo "Usage: $(basename "$0") [worktree_dir]" >&2
    echo "" >&2
    echo "  Resolve a reify-debug port and print it to stdout, so the caller can" >&2
    echo "  export REIFY_DEBUG_PORT before starting the Claude session and any" >&2
    echo "  reify-gui launcher. .mcp.json is never written." >&2
    echo "" >&2
    echo "  Honors a pre-set REIFY_DEBUG_PORT when valid (digits, 1-65535)." >&2
    exit 0
fi

WORKTREE_DIR="${1:-"$(cd "$_SCRIPT_DIR/.." && pwd)"}"

if [ ! -d "$WORKTREE_DIR" ]; then
    echo "ERROR: worktree directory does not exist: $WORKTREE_DIR" >&2
    exit 1
fi

# ── source helpers ────────────────────────────────────────────────────────────

# Locate lib_portable.sh relative to this script so it works from any CWD.
_LIB_PORTABLE="$_SCRIPT_DIR/lib_portable.sh"
if [ ! -f "$_LIB_PORTABLE" ]; then
    echo "ERROR: lib_portable.sh not found at $_LIB_PORTABLE" >&2
    exit 1
fi
# shellcheck source=scripts/lib_portable.sh
source "$_LIB_PORTABLE"

# ── resolve port ──────────────────────────────────────────────────────────────
# Honor REIFY_DEBUG_PORT only when it is a leading-zero-free decimal integer in
# 1..65535 (no whitespace, no leading zeros — all rejected by ^[1-9][0-9]*$).
# Mirrors the contract of:
#   debug_protocol.rs parse_debug_port / DEFAULT_DEBUG_PORT
#   debugServerEndpoint.mjs  resolveDebugPort / debugUrlForPort (gui/test/visual/)

_resolve_port() {
    local env_val="${REIFY_DEBUG_PORT:-}"

    # Strict validation: leading-zero-free positive integer in 1..65535.
    # ^[1-9][0-9]*$ rejects empty, "0", whitespace-padded values, and
    # leading-zero inputs like "08" (which would otherwise produce URL :08/mcp
    # rather than the canonical :8/mcp).  Values > 65535 are rejected below.
    if [[ "$env_val" =~ ^[1-9][0-9]*$ ]] && \
       [ "$env_val" -le 65535 ]; then
        echo "$env_val"
        return 0
    fi

    if [ -n "$env_val" ]; then
        echo "INFO: REIFY_DEBUG_PORT='$env_val' is not a valid port; allocating a free one." >&2
    fi

    allocate_free_port
}

PORT=$(_resolve_port)
echo "INFO: resolved debug port: $PORT" >&2

# ── emit port to stdout ───────────────────────────────────────────────────────
# This is the ONLY line written to stdout.
# Callers consume it as: port=$(setup-worktree-debug-port.sh); export REIFY_DEBUG_PORT=$port
echo "$PORT"
