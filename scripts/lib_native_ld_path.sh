#!/usr/bin/env bash
# The one place that decides which native-dep dirs a process puts on
# LD_LIBRARY_PATH, by consumer class. Designed to be sourced, not executed.
#
#   cargo-target   any binary cargo/nextest runs: the deps dir if it holds
#                  libTKernel.so*, then the snap OCCT lib dir if present and
#                  no non-snap OCCT lib dir holds libTKernel.so.
#   workspace-bin  reify / reify-gui: the snap dir under that same condition,
#                  never the deps conda prefix.
#
# Pure bash and table-free, because .cargo/run-with-occt.sh sources it for
# every test process; so the default OCCT dir list and the libTKernel.so
# sentinel are a copy of native-deps.toml's occt row: the default is the row's
# lib_candidates outside the snap root, in order (since #8269 led by the deps
# prefix /opt/reify-deps/lib), held equal to the row by
# tests/infra/test_verify_ld_library_path_scope.sh G14. So the snap is
# withheld whenever the deps dir holds libTKernel.so, exactly as build-time
# discovery links the deps OCCT ahead of any snap. Sets NO shell options.
# Knobs: REIFY_NATIVE_LD_SNAP_DIR, REIFY_NATIVE_LD_DEPS_DIR,
# REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS (colon-separated; every non-snap OCCT lib
# dir of the occt row — the "system" in its name is the contrast with the snap;
# an empty value means the default). All are read at call time.
# The knobs are independent. REIFY_NATIVE_LD_DEPS_DIR moves only the dir the
# cargo-target class adds; it does NOT reach the snap-withholding check, which
# reads REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS or, when that is unset, the default
# list, whose head is the literal /opt/reify-deps/lib (the row's copy, held by
# G14). So a caller that fakes the deps dir must also set
# REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS, or the snap verdict follows the host's real
# /opt/reify-deps/lib.
#
# Why: docs/notes/native-dep-loader-path.md

# Source guard — prevent double-sourcing (mirrors scripts/lib_portable.sh).
if [ "${_REIFY_LIB_NATIVE_LD_PATH_SH_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_LIB_NATIVE_LD_PATH_SH_SOURCED=1

# The occt row's lib_candidates outside the snap root, in order: the default
# when REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS is unset or empty.
_NATIVE_LD_PATH_DEFAULT_OCCT_DIRS=/opt/reify-deps/lib:/usr/lib/x86_64-linux-gnu:/usr/lib:/usr/local/lib

# _native_ld_path_occt_dirs_collect <out-array-name>
#
# Fills the named array with the effective non-snap OCCT lib dirs, in order:
# the knob's colon-separated list, or the default. Empty entries are dropped.
_native_ld_path_occt_dirs_collect() {
    local -n _nlp_occt_out="$1"
    _nlp_occt_out=()
    local IFS=:
    local -a listed
    read -r -a listed <<< "${REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS:-$_NATIVE_LD_PATH_DEFAULT_OCCT_DIRS}"
    local dir
    for dir in ${listed[@]+"${listed[@]}"}; do
        if [ -n "$dir" ]; then
            _nlp_occt_out+=("$dir")
        fi
    done
}

# native_ld_path_occt_dirs
#
# Prints the effective non-snap OCCT lib dirs one per line, in order.
native_ld_path_occt_dirs() {
    local -a dirs
    _native_ld_path_occt_dirs_collect dirs
    if [ "${#dirs[@]}" -gt 0 ]; then
        printf '%s\n' "${dirs[@]}"
    fi
}

# _native_ld_path_system_occt_present
#
# True when a non-snap OCCT lib dir (native_ld_path_occt_dirs) holds the exact
# file libTKernel.so, the build-time discovery sentinel.
_native_ld_path_system_occt_present() {
    local -a occt_dirs
    _native_ld_path_occt_dirs_collect occt_dirs
    local dir
    for dir in ${occt_dirs[@]+"${occt_dirs[@]}"}; do
        if [ -e "$dir/libTKernel.so" ]; then
            return 0
        fi
    done
    return 1
}

# _native_ld_path_collect <out-array-name> <class>
#
# Fills the named array with the class's dirs in LOADER SEARCH ORDER (first
# entry searched first). Returns 2 on an unknown class.
_native_ld_path_collect() {
    local -n _nlp_out="$1"
    local class="$2"
    _nlp_out=()
    case "$class" in
        cargo-target | workspace-bin) ;;
        *)
            echo "native_ld_path: unknown consumer class '$class' (expected cargo-target or workspace-bin)" >&2
            return 2
            ;;
    esac
    local snap="${REIFY_NATIVE_LD_SNAP_DIR:-/snap/freecad/current/usr/lib}"
    local deps="${REIFY_NATIVE_LD_DEPS_DIR:-/opt/reify-deps/lib}"
    if [ "$class" = cargo-target ]; then
        local -a tk=("$deps"/libTKernel.so*)
        if [ -e "${tk[0]-}" ]; then
            _nlp_out+=("$deps")
        fi
    fi
    if [ -d "$snap" ] && ! _native_ld_path_system_occt_present; then
        _nlp_out+=("$snap")
    fi
}

# native_ld_path_dirs <class>
#
# Prints the class's dirs one per line, in loader search order.
native_ld_path_dirs() {
    local -a dirs
    _native_ld_path_collect dirs "$1" || return
    if [ "${#dirs[@]}" -gt 0 ]; then
        printf '%s\n' "${dirs[@]}"
    fi
}

# native_ld_path_prepend <class>
#
# Exports LD_LIBRARY_PATH with the class's dirs ahead of its current value.
# When the class yields no dir, LD_LIBRARY_PATH is left untouched (unset stays
# unset).
native_ld_path_prepend() {
    local -a dirs
    _native_ld_path_collect dirs "$1" || return
    if [ "${#dirs[@]}" -eq 0 ]; then
        return 0
    fi
    local IFS=:
    export LD_LIBRARY_PATH="${dirs[*]}${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
}

# native_ld_path_leads <class> <value>
#
# True when <value> already begins with the class's dirs, in order, each as a
# whole colon-delimited component (so <dir>-old is not <dir>). A class with no
# dirs leads every value. Lets a caller make its own mutation a fixed point.
native_ld_path_leads() {
    local -a dirs
    _native_ld_path_collect dirs "$1" || return
    if [ "${#dirs[@]}" -eq 0 ]; then
        return 0
    fi
    local IFS=:
    case "$2:" in
        "${dirs[*]}:"*) return 0 ;;
        *) return 1 ;;
    esac
}
