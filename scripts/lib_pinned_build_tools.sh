#!/usr/bin/env bash
# scripts/lib_pinned_build_tools.sh — the ONE home of the sccache and
# tree-sitter-cli versions scripts/setup-dev.sh installs on every build host,
# and the functions that bring a host's copy to them.
#
# Designed to be sourced, not executed directly. Sourcing defines the two
# variables and the functions below and runs nothing.
#
# Usage:  source "$(dirname "${BASH_SOURCE[0]}")/lib_pinned_build_tools.sh"
#
# VARIABLES (defined when sourced):
#   PINNED_SCCACHE_VERSION, PINNED_TREE_SITTER_CLI_VERSION
#       The pins. Not knobs: no environment variable overrides them. A bump is
#       an edit to the two assignments below and nowhere else.
#
# FUNCTIONS (defined when sourced):
#   ensure_pinned_cargo_tool CRATE BINARY VERSION
#       Returns 0 at once when `BINARY --version` already reports VERSION.
#       Otherwise (BINARY absent, at another version, or its --version
#       failing) runs `cargo install --locked --version VERSION CRATE`, then
#       re-reads the version. Returns non-zero when cargo fails, or when
#       BINARY still does not report VERSION (another PATH entry shadowing
#       ~/.cargo/bin, say). Without --force, cargo installs nothing when its
#       install record already lists CRATE VERSION, so a damaged binary at
#       the pin is left in place: that case fails naming `cargo uninstall`.
#   ensure_pinned_sccache
#       ensure_pinned_cargo_tool for sccache, then, while sccache.service is
#       active, restarts it when this call changed the installed version or
#       when its running server does not report the pin (or its version
#       cannot be read). The long-lived server, not the client, computes
#       cache keys, and a later `systemctl --user enable --now` does not
#       restart a running unit. Asking the server, not only the install,
#       means a re-run also restarts a server an earlier failed restart or a
#       hand-run `cargo install` left behind. A failed restart is a warning,
#       not a failure. Blind spot: with no server at the address the client
#       asks (SCCACHE_SERVER_UDS / SCCACHE_SERVER_PORT, else the default
#       port), sccache answers with the client's own version.
#   ensure_pinned_tree_sitter_cli
#       ensure_pinned_cargo_tool for tree-sitter-cli, pointing bindgen at
#       gcc's stdbool.h directory when one exists.
#
# Progress lines go to stdout; warnings and errors to stderr. Every line
# carries the `pinned-build-tools:` prefix.
#
# WHY THIS EXISTS
#   The canonical build path shares one compile cache across hosts, which
#   only holds when every host keys its compiles with the same sccache. A
#   different tree-sitter CLI emits a different parser.c. So a host that
#   already carries another version is reinstalled to the pin, not left
#   alone (task 12401).

PINNED_SCCACHE_VERSION=0.21.0
PINNED_TREE_SITTER_CLI_VERSION=0.26.8

# _pinned_build_tools_say LEVEL MESSAGE... — LEVEL `info` goes to stdout,
# any other level (warning, error) to stderr.
_pinned_build_tools_say() {
    local level=$1
    shift
    if [ "$level" = info ]; then
        printf 'pinned-build-tools: %s\n' "$*"
    else
        printf 'pinned-build-tools: %s: %s\n' "$level" "$*" >&2
    fi
}

# _pinned_build_tools_version BINARY — prints the second field of
# `BINARY --version`'s first line, or nothing when BINARY is absent or its
# --version fails. Always returns 0.
_pinned_build_tools_version() {
    local out name version rest
    out=$("$1" --version 2>/dev/null) || return 0
    read -r name version rest <<<"$out" || true
    printf '%s\n' "${version:-}"
}

# _pinned_build_tools_server_version — prints the top-level `version` of
# `sccache --show-stats --stats-format json`, or nothing when the query fails,
# outlasts its hang guard or carries no such string. Always returns 0. A
# reachable server answers with its own version; with none, sccache answers
# with the client's.
_pinned_build_tools_server_version() {
    local out
    out=$(timeout 60 sccache --show-stats --stats-format json 2>/dev/null) || return 0
    python3 -c '
import json, sys
try:
    version = json.load(sys.stdin).get("version")
except Exception:
    version = None
print(version if isinstance(version, str) else "")
' <<<"$out" 2>/dev/null || true
}

ensure_pinned_cargo_tool() {
    local crate=$1 binary=$2 version=$3 found state unreadable=""
    found=$(_pinned_build_tools_version "$binary")
    if [ "$found" = "$version" ]; then
        _pinned_build_tools_say info "$binary $version already installed (pinned)"
        return 0
    fi

    if [ -n "$found" ]; then
        state="$found"
    elif command -v "$binary" >/dev/null 2>&1; then
        state="present, but \`$binary --version\` failed"
        unreadable=1
    else
        state="absent"
    fi
    _pinned_build_tools_say info "$binary: found $state; installing $crate $version (pinned)..."
    if ! cargo install --locked --version "$version" "$crate"; then
        _pinned_build_tools_say error "\`cargo install --locked --version $version $crate\` failed"
        return 1
    fi

    found=$(_pinned_build_tools_version "$binary")
    if [ "$found" = "$version" ]; then
        return 0
    fi
    if [ -z "$found" ] && [ -n "$unreadable" ]; then
        _pinned_build_tools_say error "\`$binary --version\` at $(command -v "$binary" || printf 'no PATH entry')" \
            "still fails after \`cargo install --locked --version $version $crate\`. Without --force, cargo" \
            "installs nothing when its install record already lists $crate $version, so a damaged binary at" \
            "that version stays in place: run \`cargo uninstall $crate\`, then re-run scripts/setup-dev.sh."
        return 1
    fi
    _pinned_build_tools_say error "after installing $crate $version, $binary at" \
        "$(command -v "$binary" || printf 'no PATH entry') reports version ${found:-<unreadable>}," \
        "not the pinned $version; does another PATH entry shadow ~/.cargo/bin?"
    return 1
}

ensure_pinned_sccache() {
    local before server reason
    before=$(_pinned_build_tools_version sccache)
    ensure_pinned_cargo_tool sccache sccache "$PINNED_SCCACHE_VERSION" || return
    if ! systemctl --user is-active --quiet sccache.service >/dev/null 2>&1; then
        return 0
    fi
    if [ "$before" != "$PINNED_SCCACHE_VERSION" ]; then
        reason="this run installed sccache $PINNED_SCCACHE_VERSION over ${before:-an unreadable or absent copy}"
    else
        server=$(_pinned_build_tools_server_version)
        if [ "$server" = "$PINNED_SCCACHE_VERSION" ]; then
            _pinned_build_tools_say info "sccache.service's server already runs sccache $PINNED_SCCACHE_VERSION"
            return 0
        fi
        if [ -n "$server" ]; then
            reason="its server reports sccache $server"
        else
            reason="its server's version could not be read"
        fi
    fi
    if systemctl --user restart sccache.service; then
        _pinned_build_tools_say info "restarted sccache.service ($reason): its server now runs sccache $PINNED_SCCACHE_VERSION"
    else
        _pinned_build_tools_say warning "sccache.service was not restarted ($reason), so its running server may" \
            "still key compiles with another sccache; run: systemctl --user restart sccache.service" \
            "(re-running scripts/setup-dev.sh also retries it)"
    fi
    return 0
}

ensure_pinned_tree_sitter_cli() {
    local gcc_include
    # bindgen needs gcc's include path for stdbool.h on some systems.
    gcc_include=$(find /usr/lib/gcc -name stdbool.h -printf '%h\n' 2>/dev/null | head -1) || gcc_include=""
    if [ -n "$gcc_include" ]; then
        BINDGEN_EXTRA_CLANG_ARGS="-I$gcc_include" \
            ensure_pinned_cargo_tool tree-sitter-cli tree-sitter "$PINNED_TREE_SITTER_CLI_VERSION"
    else
        ensure_pinned_cargo_tool tree-sitter-cli tree-sitter "$PINNED_TREE_SITTER_CLI_VERSION"
    fi
}
