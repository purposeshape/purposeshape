#!/usr/bin/env bash
# scripts/lib_pinned_build_tools.sh — the ONE home of the sccache and
# tree-sitter-cli versions every build host installs, and the functions that
# bring a host's copy to them.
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
#       ~/.cargo/bin, say).
#   ensure_pinned_sccache
#       ensure_pinned_cargo_tool for sccache. When that changed the installed
#       version and sccache.service is active, restarts it: the long-lived
#       server, not the client, computes cache keys, and a later
#       `systemctl --user enable --now` does not restart a running unit. A
#       failed restart is a warning, not a failure.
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

ensure_pinned_cargo_tool() {
    local crate=$1 binary=$2 version=$3 found state
    found=$(_pinned_build_tools_version "$binary")
    if [ "$found" = "$version" ]; then
        _pinned_build_tools_say info "$binary $version already installed (pinned)"
        return 0
    fi

    if [ -n "$found" ]; then
        state="$found"
    elif command -v "$binary" >/dev/null 2>&1; then
        state="present, but \`$binary --version\` failed"
    else
        state="absent"
    fi
    _pinned_build_tools_say info "$binary: found $state; installing $crate $version (pinned)..."
    if ! cargo install --locked --version "$version" "$crate"; then
        _pinned_build_tools_say error "\`cargo install --locked --version $version $crate\` failed"
        return 1
    fi

    found=$(_pinned_build_tools_version "$binary")
    if [ "$found" != "$version" ]; then
        _pinned_build_tools_say error "after installing $crate $version, $binary at" \
            "$(command -v "$binary" || printf 'no PATH entry') reports version ${found:-<unreadable>}," \
            "not the pinned $version; does another PATH entry shadow ~/.cargo/bin?"
        return 1
    fi
    return 0
}

ensure_pinned_sccache() {
    local before
    before=$(_pinned_build_tools_version sccache)
    ensure_pinned_cargo_tool sccache sccache "$PINNED_SCCACHE_VERSION" || return
    if [ "$before" = "$PINNED_SCCACHE_VERSION" ]; then
        return 0
    fi
    if ! systemctl --user is-active --quiet sccache.service >/dev/null 2>&1; then
        return 0
    fi
    if systemctl --user restart sccache.service; then
        _pinned_build_tools_say info "restarted sccache.service: its server now runs sccache $PINNED_SCCACHE_VERSION"
    else
        _pinned_build_tools_say warning "sccache.service was not restarted, so the running server is still" \
            "sccache ${before:-of the old version}; run: systemctl --user restart sccache.service"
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
