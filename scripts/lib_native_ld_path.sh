#!/usr/bin/env bash
# The one place that decides which native-dep dirs a process puts on
# LD_LIBRARY_PATH, by consumer class. Designed to be sourced, not executed.
#
#   cargo-target   any binary cargo/nextest runs: the deps dir if it holds
#                  libTKernel.so*, then the snap OCCT lib dir if present and
#                  no system OCCT dir holds libTKernel.so.
#   workspace-bin  reify / reify-gui: the snap dir under that same condition,
#                  never the deps conda prefix.
#
# Pure bash and table-free, because .cargo/run-with-occt.sh sources it for
# every test process; so the system-dir default and the libTKernel.so sentinel
# are a copy of native-deps.toml's occt row. Sets NO shell options. Knobs:
# REIFY_NATIVE_LD_SNAP_DIR, REIFY_NATIVE_LD_DEPS_DIR,
# REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS (colon-separated; all read at call time).
#
# Why: docs/notes/native-dep-loader-path.md

# Source guard — prevent double-sourcing (mirrors scripts/lib_portable.sh).
if [ "${_REIFY_LIB_NATIVE_LD_PATH_SH_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_LIB_NATIVE_LD_PATH_SH_SOURCED=1

# _native_ld_path_system_occt_present
#
# True when a system OCCT lib dir holds the exact file libTKernel.so, the
# build-time discovery sentinel.
_native_ld_path_system_occt_present() {
    local IFS=:
    local -a system_dirs
    read -r -a system_dirs <<< "${REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS:-/usr/lib/x86_64-linux-gnu:/usr/lib:/usr/local/lib}"
    local dir
    for dir in ${system_dirs[@]+"${system_dirs[@]}"}; do
        if [ -n "$dir" ] && [ -e "$dir/libTKernel.so" ]; then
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
