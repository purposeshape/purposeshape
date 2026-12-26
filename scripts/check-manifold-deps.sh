#!/usr/bin/env bash
# Preflight guard for the workspace's native deps: its arms all run BEFORE
# any expensive compile, each converting a silent or cryptic downstream
# failure into a fast, actionable message.
#
# THE FAIL-CLOSED RULE — why the native-dep arms are the FIRST failure, not
# the only one. Stated ONCE here, and REFERENCED rather than restated by the
# kernel build.rs files and tests/infra/test_occt_deps_preflight.sh:
#
#   Every build script that detects a native dep calls
#   `reify_build_utils::require(NativeDep::X)` (kernel-interface β₁ #8935),
#   which panics naming the dep, its `<DEP>_INCLUDE_DIR` / `<DEP>_LIB_DIR`
#   overrides and `scripts/setup-dev.sh` when EITHER dir is unresolved. An
#   absent dep therefore fails the build; it can no longer compile a crate
#   with its `has_<dep>` surface silently removed and a suite that reports
#   ZERO tests rather than zero failures.
#
#   These arms stay as the FAST first failure: seconds before any multi-minute
#   compile, one actionable message per dep. They also check what the build
#   does not: OCCT's SONAME pin, the XDE toolkits, and the recorded gmsh /
#   openvdb SONAMEs.
#
#   1. manifold prebuilt. The `[target.x86_64-unknown-linux-gnu.manifold]`
#      override in .cargo/config.toml makes Cargo link prebuilt static libs
#      from /opt/reify-deps/manifold/lib instead of building manifold from
#      source. If those libs are missing or stale (a `manifold-csg-sys` pin
#      bump rebuilt the crate but no one re-ran the deps script), the failure
#      is otherwise a cryptic linker error deep in a multi-minute build. This
#      arm names `scripts/build-manifold-deps.sh` instead.
#
#   2. tbb pin dir (task #5192, mechanism A''). See that arm's own banner.
#
#   3. ONE ARM PER ROW of crates/reify-build-utils/native-deps.toml, the table
#      reify_build_utils decodes for the build's own has_<dep> verdict. The
#      rows are read through scripts/native_deps_table.py and dispatched
#      fail-closed through NATIVE_DEP_ARMS: an unreadable table, a row with no
#      arm, or an arm with no row reds the guard before arm 1 runs.
#
#      occt (tasks #6343, #8269). Presence, plus a version pin: no Cargo.toml
#      pins OCCT, so an env refresh or a fallback candidate that moves the
#      version relinks the kernel with nothing louder than a `cargo:warning`.
#      The row leads with /opt/reify-deps since #8269: reify links the conda
#      OCCT that gmsh loads, so these are the process's only OCCT toolkits.
#      The XDE toolkits build.rs links for the STEP assembly reader (the
#      row's xde_toolkits) are fatal when absent and recorded when present.
#
#      gmsh (task #6493). Presence again, one dep over. PRESENCE is fatal; the
#      resolved SONAME is RECORDED but deliberately NOT pinned to an accepted
#      set — see dep_presence_arm's recording half for why OCCT's pin does not
#      carry over.
#
#      openvdb (task #6493). The third instance of gmsh's shape. Presence
#      fatal, SONAME recorded and not pinned, same reasons.
#
#   4. OCCT closure (tasks #7440, #8269). The reify process maps exactly one
#      OCCT: the deps tree's, which reify-kernel-occt links and libgmsh loads.
#      This arm walks the resolved libgmsh's NEEDED closure with bare ldd
#      (scripts/occt_closure.py) and requires exactly one OCCT there, at the
#      walker's one exact pin (PROCESS_OCCT), so a conda refresh cannot change
#      the process's OCCT silently. It runs after the row arms because it walks
#      the libgmsh the gmsh arm resolved; no workspace binary exists yet, so
#      the binaries' closures (one OCCT, at the pin, linked at its major.minor)
#      are walked after the build by their rpath_smoke tests. Record and
#      guards: docs/notes/occt-dual-load.md.
#
# Arms run in order — manifold, tbb pin, the table rows in table order, then
# the OCCT closure —
# and the first failure exits, so an arm can only assume the arms ahead of it
# passed. tests/infra/test_occt_deps_preflight.sh drives each downstream arm
# with healthy fixtures for every arm ahead of it for exactly that reason.
#
# verify.sh runs this as the first plan entry when Rust work is in scope.
#
# Exit 0 when every arm passes; non-zero with a clear message otherwise. Fast:
# reads only Cargo.lock, the VERSION stamp, the native-deps table, and a
# handful of stat()s (no registry / no cargo / no compile).
set -euo pipefail

err() { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; }
warn() { printf '\033[1;33m[warn]\033[0m %s\n' "$*" >&2; }
# stdout, not stderr: this is the RECORDING half of EVERY presence arm (OCCT,
# Gmsh, OpenVDB) — it puts the resolved version and dirs in the verify log so a
# reviewer reading a green reify-kernel-<dep> result can see WHICH install
# produced it. add_tool() only executes plan entries, so nothing parses this
# script's stdout.
ok() { printf '\033[1;32m[ok]\033[0m %s\n' "$*"; }

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# ---------- native-deps table (task #8634) ----------
#
# Every per-dep datum the native-dep arms read — env names, cfg, ordered
# candidates, sentinels, the occt snap fallback and XDE toolkits — comes from
# this table, eval'd as the <ROW^^>_<COLUMN^^> declarations the reader prints.
# REIFY_NATIVE_DEPS_TABLE points the guard at another table (the test's
# fixture seam); the default IS the production table.
#
# Read and checked BEFORE the manifold arm: an unreadable table, or a row and
# an arm that do not pair up, is a defect in repo data, so it reds the same
# way whatever the host has installed.
NATIVE_DEPS_TABLE="${REIFY_NATIVE_DEPS_TABLE:-$REPO_ROOT/crates/reify-build-utils/native-deps.toml}"

# Only the reader's stdout is captured; its stderr, which names the defect,
# passes through. Exit 1 is the reader's table-defect code. Any other failure
# (127 for no python3 on PATH, the reader's 3 for no stdlib tomllib) means the
# reader never judged the table, so it must not be blamed.
NATIVE_DEPS_READER="$REPO_ROOT/scripts/native_deps_table.py"
reader_rc=0
native_dep_decls="$(python3 -I "$NATIVE_DEPS_READER" "$NATIVE_DEPS_TABLE")" || reader_rc=$?
case "$reader_rc" in
    0) ;;
    1)
        err "manifold-deps guard: native-deps table unreadable: $NATIVE_DEPS_TABLE"
        err "                     The reader's message above names the defect. This is a bug in"
        err "                     the table, NOT a missing install."
        exit 1
        ;;
    *)
        err "manifold-deps guard: cannot run the native-deps reader (exit $reader_rc):"
        err "                     python3 -I $NATIVE_DEPS_READER $NATIVE_DEPS_TABLE"
        err "                     It needs python3 >= 3.11 (stdlib tomllib) on PATH. The table"
        err "                     was never read, so nothing here says it is at fault."
        exit 1
        ;;
esac
eval "$native_dep_decls"

# Row -> arm. ONE map, checked in both directions here and read again by the
# dispatch at the end of this file.
declare -A NATIVE_DEP_ARMS=([occt]=occt_arm [gmsh]=gmsh_arm [openvdb]=openvdb_arm)

declare -A native_dep_row_set=()
dispatch_gaps=0
for row in "${NATIVE_DEP_ROWS[@]}"; do
    native_dep_row_set[$row]=1
    if [ -z "${NATIVE_DEP_ARMS[$row]+x}" ]; then
        err "manifold-deps guard: native-deps row '$row' has no gate arm, so it would ship"
        err "                     UNGATED (table: $NATIVE_DEPS_TABLE)."
        dispatch_gaps=1
    fi
done
for row in "${!NATIVE_DEP_ARMS[@]}"; do
    if [ -z "${native_dep_row_set[$row]+x}" ]; then
        err "manifold-deps guard: gate arm ${NATIVE_DEP_ARMS[$row]} has no '$row' row, so it"
        err "                     would never run (table: $NATIVE_DEPS_TABLE)."
        dispatch_gaps=1
    fi
done
if [ "$dispatch_gaps" -ne 0 ]; then
    err "Pair every table row with an arm in NATIVE_DEP_ARMS (scripts/check-manifold-deps.sh)."
    err "This is a bug in the table or in this script, NOT a missing install."
    exit 1
fi

LOCKFILE="$REPO_ROOT/Cargo.lock"
PREFIX="/opt/reify-deps/manifold"
LIBDIR="$PREFIX/lib"
STAMP="$PREFIX/VERSION"
REQUIRED_LIBS=(libmanifoldc.a libmanifold.a libClipper2.a libtbb.a)

hint() {
    err "Run:  ./scripts/build-manifold-deps.sh"
    err "(builds manifold's C++ libs once into $LIBDIR; see .cargo/config.toml's"
    err " [target.x86_64-unknown-linux-gnu.manifold] override and CLAUDE.md 'Local Dev Setup')."
}

# Crate version pinned in Cargo.lock.
CSG_SYS_VER="$(awk '
    /^name = "manifold-csg-sys"$/ { f=1; next }
    f && /^version = / { gsub(/[",]/,""); print $3; exit }
' "$LOCKFILE" 2>/dev/null || true)"
if [ -z "${CSG_SYS_VER:-}" ]; then
    err "manifold-deps guard: could not read manifold-csg-sys version from $LOCKFILE"
    exit 1
fi

if [ ! -f "$STAMP" ]; then
    err "manifold-deps guard: prebuilt missing — no $STAMP."
    hint
    exit 1
fi

for l in "${REQUIRED_LIBS[@]}"; do
    if [ ! -f "$LIBDIR/$l" ]; then
        err "manifold-deps guard: prebuilt incomplete — missing $LIBDIR/$l."
        hint
        exit 1
    fi
done

# Stamp format: "<crate-version> <upstream-tag>". Compare only the crate
# version — that is what determines the C ABI / link set the override targets.
STAMPED_VER="$(awk '{print $1}' "$STAMP")"
if [ "$STAMPED_VER" != "$CSG_SYS_VER" ]; then
    err "manifold-deps guard: version drift — prebuilt is for manifold-csg-sys $STAMPED_VER,"
    err "                     but Cargo.lock pins $CSG_SYS_VER. The prebuilt is stale."
    hint
    exit 1
fi

# ---------- TBB pin dir preflight (task #5192, mechanism A'') ----------
#
# Each workspace binary carries a direct NEEDED libtbb.so.12 resolved via this
# tbb-ONLY pin dir (prepended first in the binary's own RUNPATH), so the deps
# libtbb.so.12 (DEPS_LIBTBB below) is the copy every later libtbb.so.12 need
# binds. Written for system OCCT 7.8's transitive libTKernel->libtbb edge,
# which a non-transitive DT_RUNPATH could not redirect; since #8269 no OCCT
# toolkit NEEDs libtbb, and the pin's live reason is an inherited
# LD_LIBRARY_PATH, which outranks every RUNPATH. Measurement:
# docs/notes/occt-dual-load.md, "printer.ri and the tbb pin". Mechanism:
# crates/reify-build-utils/src/lib.rs's emit_tbb_pin_for_bins/_for_tests.
TBB_PIN_DIR="/opt/reify-deps/tbb-pin"
TBB_PIN_LIB="$TBB_PIN_DIR/libtbb.so.12"
DEPS_LIBTBB="/opt/reify-deps/lib/libtbb.so.12"

if [ ! -L "$TBB_PIN_LIB" ]; then
    # Self-heal: a host whose /opt/reify-deps/lib was already populated
    # before task #5192 added the pin dir is missing only the symlink, not
    # the lib itself — recreate it here (mirrors build-manifold-deps.sh's
    # idempotent ensure_tbb_pin()) so the FIRST verify after this change
    # lands self-heals instead of hard-failing until someone re-runs the
    # build script on the shared deps host.
    if [ -e "$DEPS_LIBTBB" ]; then
        mkdir -p "$TBB_PIN_DIR"
        # Multiple worktree verify pipelines can hit this self-heal
        # concurrently on this shared host. `mkdir -p` and a direct
        # `ln -sfn` are each individually idempotent (so the race is
        # benign), but publishing via a unique temp name + `mv -T` makes
        # the final rename a single atomic syscall, so a concurrent
        # reader's `readlink -f` below can never observe a symlink
        # mid-recreation (which would otherwise risk a transient spurious
        # hard-fail under heavy parallel verify load).
        tmp_link="$TBB_PIN_DIR/.libtbb.so.12.tmp.$$"
        ln -sfn "$DEPS_LIBTBB" "$tmp_link"
        mv -T "$tmp_link" "$TBB_PIN_LIB"
        warn "manifold-deps guard: tbb-pin was missing — self-healed $TBB_PIN_LIB -> $DEPS_LIBTBB."
        warn "                     Run ./scripts/build-manifold-deps.sh to make this permanent."
    else
        err "manifold-deps guard: tbb-pin missing — no symlink at $TBB_PIN_LIB,"
        err "                     and $DEPS_LIBTBB does not exist to self-heal from."
        hint
        exit 1
    fi
fi

TBB_PIN_TARGET="$(readlink -f "$TBB_PIN_LIB" 2>/dev/null || true)"
case "$TBB_PIN_TARGET" in
    */libtbb.so.12.*)
        ;;
    *)
        err "manifold-deps guard: tbb-pin at $TBB_PIN_LIB resolves to"
        err "                     '${TBB_PIN_TARGET:-<broken symlink>}', expected a libtbb.so.12.<N> file."
        hint
        exit 1
        ;;
esac

# ---------- native-dep presence arms (tasks #6343, #6493, #8634) ----------
#
# See THE FAIL-CLOSED RULE in the file header: the build fails closed on an
# absent dep anyway, so these arms are the fast first failure in front of it,
# plus the checks the build does not make.
#
# Every helper takes a table ROW key (occt, gmsh, openvdb) and reads that
# row's declarations through indirect expansion of its ${ROW^^}_<COLUMN>
# names, so a row adds data and no resolution logic.

# Accepted OCCT versions, compared at MAJOR.MINOR. The value under test is the
# suffix of the FIRST-level `libTKernel.so` symlink target — exactly what
# reify_build_utils::read_soname_version() extracts and what
# crates/reify-kernel-occt/build.rs splices into its
# `dylib:+verbatim=libTK*.so.<ver>` link directives.
#
# WHY MAJOR.MINOR RATHER THAN THE VERBATIM SEGMENT: the segment's SHAPE is a
# packaging detail, not a compatibility one. Debian points the dev symlink at
# `libTKernel.so.7.8` (two hops), conda-forge points it straight at
# `libTKernel.so.7.9.3` (one hop), and a repackaging that moves Debian's link
# one hop further (`-> libTKernel.so.7.8.1`) changes the segment without
# changing the OCCT. Exact-matching the segment would turn that non-event into
# a hard stop on EVERY RUN_RUST=1 verify — instructing the operator to
# re-validate the STEP/geometry pins — while build.rs would have spliced
# `libTKernel.so.7.8.1`, a file that exists and links. So both sides are
# projected through occt_majmin() before comparison. The VERBATIM segment
# still appears in the [ok] line and in every error, because that is the exact
# string build.rs links against. The projection also frees this array to hold
# either shape: widening it with a conda-shaped `7.9.3` yields `7.9`, which is
# what a resolved `7.9.3` projects to as well.
#
# WHY THIS IS A HARD PIN, not a warning: no Cargo.toml pins OCCT, so a
# re-solved deps env, or a host where the row's deps-tree candidate is absent
# and a system/snap fallback resolves instead, silently relinks the kernel
# against another OCCT. That is the exact event build.rs's read_soname_version
# fallback anticipates, and a suite that passes against the new OCCT says
# nothing about which version it ran on.
#
# ON A LEGITIMATE BUMP: moving this array is the sanctioned response — but
# only AFTER re-validating the OCCT-sensitive pins against the new version
# (task 6184's STEP plane-angle unit pin, and the reify-kernel-occt geometry
# suites). An array rather than a scalar so an operator can accept two
# versions during a migration; either way, moving it is a one-line diff a
# reviewer sees. The same OCCT is named by environment.yml's `occt=`, the
# environment.linux-64.lock package scripts/setup-dev.sh installs, and
# scripts/occt_closure.py's PROCESS_OCCT; tests/infra/test_occt_deps_preflight.sh
# holds all four to one version (this set at major.minor) — bump them together.
OCCT_ACCEPTED_SONAMES=(8.0)

# occt_majmin <version> — the MAJOR.MINOR projection acceptance compares on.
# BOTH the resolved SONAME and every OCCT_ACCEPTED_SONAMES entry go through it,
# so the two may be written in different shapes and still compare correctly. A
# version with fewer than two dot-separated segments projects to itself.
occt_majmin() {
    printf '%s' "$1" | cut -d. -f1,2
}

occt_install_hint() {
    err "Provision the conda-forge reify-deps env — scripts/setup-dev.sh creates /opt/reify-deps"
    err "from environment.linux-64.lock, which carries OCCT ${OCCT_ACCEPTED_SONAMES[0]} (the OCCT gmsh loads too):"
    err "    ./scripts/setup-dev.sh"
    err "Or point $OCCT_INCLUDE_ENV / $OCCT_LIB_ENV at an existing OCCT ${OCCT_ACCEPTED_SONAMES[0]} install."
}

occt_hint() {
    occt_install_hint
    err "WHY THIS IS FATAL rather than a warning: without OCCT, reify-kernel-occt's"
    err " build.rs never emits $OCCT_CFG, so its #[cfg(all(test, $OCCT_CFG))] module and"
    err " its ~25 #![cfg($OCCT_CFG)] integration binaries are not compiled AT ALL — the"
    err " suite reports zero tests REPORTED, not zero tests FAILED, and the gate goes"
    err " green over a kernel nothing exercised."
}

# dep_require_row <row> — every name the helpers below read for <row> is
# declared, and both sentinels are non-empty. Exits 1 naming the row
# otherwise.
#
# The reader declares every column of every row, so a miss here means the
# reader and this script disagree on the <ROW>_<COLUMN> naming contract.
# Under `set -u` that would otherwise abort the WHOLE preflight with a bare
# "unbound variable", precisely the cryptic-failure mode this file exists to
# convert into an actionable message. `declare -p` rather than a `${!ref:-}`
# read, because indirect expansion of an UNDECLARED `FOO[@]` under `:-`
# yields one EMPTY element rather than none. An empty sentinel would match any
# existing dir.
dep_require_row() {
    local row="$1" up="${1^^}" col name bad=""
    for col in INCLUDE_ENV LIB_ENV CFG INCLUDE_SENTINEL LIB_SENTINEL \
        INCLUDE_CANDIDATES LIB_CANDIDATES XDE_TOOLKITS \
        SNAP_ROOT SNAP_INCLUDE_SUBDIR SNAP_LIB_SUBDIR; do
        name="${up}_${col}"
        declare -p "$name" >/dev/null 2>&1 || bad="$bad $name"
    done
    for col in INCLUDE_SENTINEL LIB_SENTINEL; do
        name="${up}_${col}"
        [ -n "${!name:-}" ] || bad="$bad $name(empty)"
    done
    [ -z "$bad" ] && return 0
    err "manifold-deps guard: internal error — the '$row' arm cannot run; the native-deps"
    err "                     reader left these undeclared or empty:$bad"
    err "                     scripts/native_deps_table.py and this script disagree on the"
    err "                     row's <ROW>_<COLUMN> names. This is a bug in those two files,"
    err "                     NOT a missing install — do not try to fix it by installing"
    err "                     anything or setting an override."
    exit 1
}

# dep_override <row> <INCLUDE|LIB> — the value of that half's override env
# var (the row's include_env / lib_env), EMPTY when unset or exported empty.
dep_override() {
    local env_ref="${1^^}_${2}_ENV"
    local env_name="${!env_ref}"
    printf '%s' "${!env_name:-}"
}

# dep_find_dir <row> <INCLUDE|LIB> <override>
#
# SHARED by every native-dep arm, so the resolution rule exists ONCE.
#
# The build's resolution core in reify_build_utils applies the same rule to
# the same row, with ONE deliberate, one-directional divergence: an override
# must still CONTAIN the sentinel here, whereas the build takes an override
# on trust. A guard's job is to reject every configuration that yields a
# cryptic downstream failure or an unverified link, so being a strict superset
# of the build's failure modes is correct — and it is what makes these arms
# hermetically testable through the same env vars the build honours. The
# strictness never rejects a real install: anything shipping the headers also
# ships the unversioned dev symlink.
#
# EMPTY-OVERRIDE RULE (shared, NOT a divergence): an exported-but-EMPTY
# override counts as UNSET on both sides and falls through to the candidate
# list; `[ -n "$override" ]` below is this side of it. Before the build
# applied it too, it resolved such a var to the EMPTY PATH, still set
# has_occt, and linked against nothing — while this guard, reading the same
# environment, went green describing a resolution the build would not
# perform.
#
# After the candidates, a row WITH a snap table scans <root>/*/<subdir> (the
# numbered /snap/freecad/<rev>/ installs); a row without one never scans.
#
# Prints the resolved dir on stdout and returns 0; returns 1 with no output
# when nothing resolves.
dep_find_dir() {
    local up="${1^^}" half="$2" override="$3"
    local sentinel_ref="${up}_${half}_SENTINEL" candidates_ref="${up}_${half}_CANDIDATES[@]"
    local snap_root_ref="${up}_SNAP_ROOT" snap_subdir_ref="${up}_SNAP_${half}_SUBDIR"
    local sentinel="${!sentinel_ref}" snap_root="${!snap_root_ref}" snap_subdir="${!snap_subdir_ref}"
    if [ -n "$override" ]; then
        [ -e "$override/$sentinel" ] || return 1
        printf '%s' "$override"
        return 0
    fi
    local cand
    for cand in "${!candidates_ref}"; do
        if [ -e "$cand/$sentinel" ]; then
            printf '%s' "$cand"
            return 0
        fi
    done
    if [ -n "$snap_root" ]; then
        local rev
        for rev in "$snap_root"/*/; do
            [ -d "$rev" ] || continue
            if [ -e "$rev$snap_subdir/$sentinel" ]; then
                printf '%s' "$rev$snap_subdir"
                return 0
            fi
        done
    fi
    return 1
}

# dep_soname_ver <lib_dir> <sentinel>
#
# The version segment of the dev symlink's FIRST-LEVEL target — the same rule
# reify_build_utils::read_soname_version() applies, shared by every arm so it
# exists ONCE here:
#   - `readlink`, NEVER `readlink -f`. Multi-hop resolution gives the wrong
#     answer on both live shapes: OCCT's Debian chain would yield 7.8.1 where
#     the build sees 7.8, and openvdb's would yield 13.0.0 where it sees 13.0.
#   - everything after the `<sentinel>.` prefix taken VERBATIM, so conda's
#     one-hop `libgmsh.so -> libgmsh.so.4.15.2` yields `4.15.2` and OCCT's
#     `:libTKernel.so.7.9.3` link directive names a file that exists.
#
# Prints the version on stdout, or NOTHING when it is undeterminable (the
# sentinel is not a symlink, or its target does not carry the prefix). Always
# exits 0 — whether an empty result is fatal is the CALLER's decision, and the
# arms differ: OCCT hard-fails (build.rs splices the version into link
# directives behind a hard-coded fallback, so an unread SONAME links something
# nobody verified), while Gmsh and OpenVDB record `unknown` and continue
# (they link the unversioned `dylib=gmsh` / `dylib=openvdb` symlink and splice
# no version anywhere, so there is no unverified-link hazard to gate on).
dep_soname_ver() {
    local lib_dir="$1" sentinel="$2"
    # `|| true`: a non-symlink makes readlink exit non-zero, and under `set -e`
    # that would abort the caller with no message at all — reporting the
    # undeterminable case is the whole point.
    local target base ver
    target="$(readlink "$lib_dir/$sentinel" 2>/dev/null || true)"
    base="${target##*/}"
    [ -n "$base" ] || return 0
    ver="${base#"$sentinel."}"
    # Unchanged => the prefix was absent, so there is no version to read. An
    # empty remainder (a bare `<sentinel>.` target) is equally unusable.
    [ "$ver" = "$base" ] && return 0
    printf '%s' "$ver"
}

# dep_searched_desc <row> <INCLUDE|LIB> <override>
# Human-readable rendering of WHERE the guard actually looked, so a red gate
# names the searched paths rather than leaving the reader to infer them.
dep_searched_desc() {
    local up="${1^^}" half="$2" override="$3"
    local env_ref="${up}_${half}_ENV" candidates_ref="${up}_${half}_CANDIDATES[*]"
    if [ -n "$override" ]; then
        printf '%s (from %s)' "$override" "${!env_ref}"
    else
        printf '%s' "${!candidates_ref}"
    fi
}

# dep_presence_arm <row> <Label> <hint_fn>
#
# The ENTIRE body of a presence-only arm — override read, both resolutions,
# report-both-halves, hint+exit, SONAME recording — so that logic exists once
# rather than once per dep. Every per-dep value comes from <row>.
#
# OCCT IS DELIBERATELY EXCLUDED, and occt_arm stays written out on its own:
# OCCT's SONAME pin is FATAL and sits BETWEEN resolution and the `ok` line
# (accepted-set comparison, two distinct multi-line diagnostics, a different
# install hint per failure mode), so folding it in would need a parameter per
# difference.
#
# Exits 1 (terminating the whole script, which is the contract — arms run in
# order and the first failure exits) when either half is unresolved. Returns
# 0 having printed the arm's `[ok]` recording line otherwise.
dep_presence_arm() {
    local row="$1" label="$2" hint_fn="$3" up="${1^^}"
    dep_require_row "$row"

    local inc_sent_ref="${up}_INCLUDE_SENTINEL" lib_sent_ref="${up}_LIB_SENTINEL"
    local inc_sent="${!inc_sent_ref}" lib_sent="${!lib_sent_ref}"
    local inc_ov lib_ov
    inc_ov="$(dep_override "$row" INCLUDE)"
    lib_ov="$(dep_override "$row" LIB)"

    # `|| true` inside the substitution: a non-resolving arm must reach the
    # named error below, not abort under `set -e` with no message at all.
    local inc_resolved lib_resolved
    inc_resolved="$(dep_find_dir "$row" INCLUDE "$inc_ov" || true)"
    lib_resolved="$(dep_find_dir "$row" LIB "$lib_ov" || true)"

    # Report BOTH halves before exiting, same rule as occt_arm: require() fails
    # when EITHER is unresolved, so a reader whose host is missing both should
    # not have to fix one, re-run, and discover the other.
    local failed=0

    if [ -z "$inc_resolved" ]; then
        err "manifold-deps guard: $row headers not found — no $inc_sent in:"
        err "                     $(dep_searched_desc "$row" INCLUDE "$inc_ov")"
        failed=1
    fi

    if [ -z "$lib_resolved" ]; then
        err "manifold-deps guard: $row libraries not found — no $lib_sent in:"
        err "                     $(dep_searched_desc "$row" LIB "$lib_ov")"
        failed=1
    fi

    if [ "$failed" -ne 0 ]; then
        "$hint_fn"
        exit 1
    fi

    # RECORDING half of the arm — stdout, so a reviewer reading a green
    # reify-kernel-<dep> result in the verify log can see WHICH install produced
    # it. Read through the shared dep_soname_ver(), so the first-level-only rule
    # (`readlink`, never `readlink -f`) is stated once for every arm.
    #
    # `unknown` is NOT fatal here, unlike the OCCT arm: these crates' build.rs
    # files link the unversioned `dylib=<dep>` dev symlink and splice no version
    # into any link directive, so an unreadable SONAME cannot make the build link
    # something nobody verified — it only costs this log line its specificity.
    # Hard-failing on it would red every RUN_RUST=1 verify over a packaging
    # detail with no correctness consequence.
    local ver
    ver="$(dep_soname_ver "$lib_resolved" "$lib_sent")"
    ok "$label ${ver:-unknown} at $lib_resolved (headers: $inc_resolved)"
}

# dep_hint <row> <conda-ver> <apt-ver> <subject> <surfaces-line>... — the
# complete diagnostic block a presence-only arm prints just before it exits:
# how to install the dep, then why its absence is fatal, rendered for the
# operator staring at the red gate. The `<dep>_hint` wrappers
# below carry DATA ONLY. The dep and crate names are the row key, and the env
# and cfg names come from the row.
#
# NOT SHARED WITH OCCT, deliberately: occt_hint/occt_install_hint stay on
# their own. OCCT is reached from three failure paths (both halves
# unresolved, undeterminable SONAME, SONAME drift) with genuinely different
# prose per path, and its hint names the accepted SONAME rather than a
# conda/apt version pair.
#
# The surfaces clause is taken as TRAILING VARARGS, one per output line, so each
# dep keeps its own hand-wrapping instead of rendering as a single over-long
# line that a terminal re-wraps arbitrarily.
dep_hint() {
    local row="$1" conda_ver="$2" apt_ver="$3" subject="$4" up="${1^^}"
    shift 4
    local inc_env_ref="${up}_INCLUDE_ENV" lib_env_ref="${up}_LIB_ENV" cfg_ref="${up}_CFG"
    local cfg="${!cfg_ref}" line

    err "Provision the conda-forge reify-deps env — scripts/setup-dev.sh's"
    err "'conda-forge env: gmsh + openvdb + occt' block does exactly this, installing"
    err "$row $conda_ver into /opt/reify-deps (apt's $row is stale at $apt_ver):"
    err "    ./scripts/setup-dev.sh"
    err "Or point ${!inc_env_ref} / ${!lib_env_ref} at an existing install."
    err "WHY THIS IS FATAL rather than a warning: without $row,"
    err " reify-kernel-$row's build.rs never emits $cfg, so every"
    err " #[cfg($cfg)]-gated item in the workspace is not compiled AT ALL —"
    for line in "$@"; do
        err " $line"
    done
    err " The suite then reports zero tests REPORTED, not zero tests FAILED, and the"
    err " gate goes green over $subject nothing exercised."
}

# occt_arm — presence, then the SONAME pin, then the XDE toolkits.
occt_arm() {
    dep_require_row occt

    local inc_ov lib_ov
    inc_ov="$(dep_override occt INCLUDE)"
    lib_ov="$(dep_override occt LIB)"

    # `|| true` inside the substitution: a non-resolving arm must reach the
    # named error below, not abort under `set -e` with no message at all.
    local inc_resolved lib_resolved
    inc_resolved="$(dep_find_dir occt INCLUDE "$inc_ov" || true)"
    lib_resolved="$(dep_find_dir occt LIB "$lib_ov" || true)"

    # Report BOTH halves before exiting. require() fails when EITHER is
    # unresolved, so a reader whose host is missing both should not have to
    # fix one, re-run, and discover the other.
    local failed=0

    if [ -z "$inc_resolved" ]; then
        err "manifold-deps guard: OCCT headers not found — no $OCCT_INCLUDE_SENTINEL in:"
        err "                     $(dep_searched_desc occt INCLUDE "$inc_ov")"
        failed=1
    fi

    if [ -z "$lib_resolved" ]; then
        err "manifold-deps guard: OCCT libraries not found — no $OCCT_LIB_SENTINEL in:"
        err "                     $(dep_searched_desc occt LIB "$lib_ov")"
        failed=1
    fi

    if [ "$failed" -ne 0 ]; then
        occt_hint
        exit 1
    fi

    # Both halves resolved, so has_occt WILL be set. Now pin which OCCT it is.
    # The first-level read itself lives in dep_soname_ver() above, shared with
    # the other arms; soname_target is kept only for the error text, which
    # names the raw link target the operator will see on disk.
    local soname_path="$lib_resolved/$OCCT_LIB_SENTINEL"
    local soname_prefix="$OCCT_LIB_SENTINEL."
    local soname_target soname_ver
    soname_target="$(readlink "$soname_path" 2>/dev/null || true)"
    soname_ver="$(dep_soname_ver "$lib_resolved" "$OCCT_LIB_SENTINEL")"

    if [ -z "$soname_ver" ]; then
        err "manifold-deps guard: could not determine the OCCT SONAME from $soname_path"
        err "                     (first-level symlink target: '${soname_target:-<not a symlink>}';"
        err "                      expected $soname_prefix<version>)."
        err "This is NOT a cosmetic gap. require() reports the dir as resolved — it only tests"
        err " existence — so has_occt IS set, and crates/reify-kernel-occt/build.rs falls"
        err " back to a HARD-CODED version for its dylib:+verbatim=libTK*.so.<ver> link"
        err " directives behind nothing but a cargo:warning. The build would link a version"
        err " nobody verified."
        occt_install_hint
        exit 1
    fi

    local soname_majmin v soname_accepted=0
    soname_majmin="$(occt_majmin "$soname_ver")"
    for v in "${OCCT_ACCEPTED_SONAMES[@]}"; do
        if [ "$(occt_majmin "$v")" = "$soname_majmin" ]; then
            soname_accepted=1
            break
        fi
    done

    if [ "$soname_accepted" -ne 1 ]; then
        err "manifold-deps guard: OCCT SONAME drift — resolved $soname_ver (major.minor"
        err "                     $soname_majmin) at $lib_resolved, but the accepted"
        err "                     set is: ${OCCT_ACCEPTED_SONAMES[*]}"
        err "                     (read from $soname_path -> $soname_target)."
        err "If this move was NOT intended, install an accepted version:"
        occt_install_hint
        err "If it WAS intended: re-validate the OCCT-sensitive pins against $soname_ver"
        err " (the STEP plane-angle unit pin, the reify-kernel-occt geometry suites), then"
        err " move OCCT_ACCEPTED_SONAMES in scripts/check-manifold-deps.sh together with"
        err " environment.yml's occt=, environment.linux-64.lock and PROCESS_OCCT in"
        err " scripts/occt_closure.py — tests/infra/test_occt_deps_preflight.sh asserts"
        err " the four agree."
        exit 1
    fi

    # The row's xde_toolkits — what crates/reify-kernel-occt/build.rs links for
    # the STEP assembly reader beyond the libTKernel.so sentinel — each by the
    # exact filename its `dylib:+verbatim=lib<TK>.so.<ver>` directive links;
    # `-e` follows the symlink.
    local -a xde_resolved=() xde_missing=()
    local tk tk_file
    for tk in "${OCCT_XDE_TOOLKITS[@]}"; do
        tk_file="lib$tk.so.$soname_ver"
        if [ -e "$lib_resolved/$tk_file" ]; then
            xde_resolved+=("$tk_file")
        else
            xde_missing+=("$tk_file")
        fi
    done

    if [ "${#xde_missing[@]}" -ne 0 ]; then
        for tk_file in "${xde_missing[@]}"; do
            err "manifold-deps guard: OCCT XDE toolkit missing — no $tk_file in $lib_resolved."
        done
        err "WHY THIS IS FATAL: crates/reify-kernel-occt/build.rs links it verbatim, so its absence is a"
        err " cryptic link failure of every OCCT-touching crate deep in the build; it carries the XDE"
        err " document framework the STEP assembly reader uses."
        occt_install_hint
        exit 1
    fi

    ok "OCCT $soname_ver at $lib_resolved (headers: $inc_resolved; XDE toolkits: ${xde_resolved[*]})"
}

# Data only — the body is dep_hint() above, shared with openvdb_hint below.
gmsh_hint() {
    dep_hint gmsh 4.15.2 4.12.1 "a mesher" \
        "reify-kernel-gmsh's whole test surface, the occt_gmsh conformance suites," \
        "and the reify-eval FEA/mesh e2e binaries."
}

# The whole arm body lives in dep_presence_arm() above, driven by the gmsh row.
gmsh_arm() {
    dep_presence_arm gmsh Gmsh gmsh_hint
}

# Data only — same shared dep_hint() body as gmsh_hint above, so a change to the
# install instructions or the fatality rationale lands in both by construction.
openvdb_hint() {
    dep_hint openvdb 13.0.0 10.0.1 "a voxel kernel" \
        "the crate's whole sparse-SDF/voxel-grid test surface included."
}

# Same one-call arm as gmsh's, one dep over — the body is shared, so a future
# change to the error format or an added diagnostic lands in both.
openvdb_arm() {
    dep_presence_arm openvdb OpenVDB openvdb_hint
}

# ---------- 4. OCCT closure (tasks #7440, #8269) ----------
#
# Not a table row: the closure has no include/lib dirs of its own, it is a
# property of the libgmsh the gmsh row resolves. The gmsh arm has already
# proved that dir resolves, so it is re-resolved here statelessly with the
# same shared helpers, and the walked libgmsh is the one the build links.
OCCT_CLOSURE_WALKER="$REPO_ROOT/scripts/occt_closure.py"

occt_closure_arm() {
    dep_require_row gmsh
    local dir libgmsh record rc=0
    dir="$(dep_find_dir gmsh LIB "$(dep_override gmsh LIB)")" || {
        err "manifold-deps guard: cannot re-resolve the gmsh lib dir for the OCCT closure arm."
        exit 1
    }
    libgmsh="$dir/$GMSH_LIB_SENTINEL"
    # stdout only: the walker's stderr (its problems, each naming expected,
    # found and every copy's path) passes straight through.
    record="$(python3 -I "$OCCT_CLOSURE_WALKER" gmsh-lib "$libgmsh")" || rc=$?
    case "$rc" in
        0)
            ok "OCCT closure: $record"
            ;;
        1)
            err "manifold-deps guard: the OCCT closure is broken at $libgmsh."
            err "                     libgmsh must carry exactly the OCCT pinned as PROCESS_OCCT in"
            err "                     scripts/occt_closure.py: the one OCCT of the reify process, which"
            err "                     reify-kernel-occt links too, so a conda refresh that moves it is"
            err "                     a silent change of the OCCT running in-process."
            err "                     Restore the deps env (scripts/setup-dev.sh), or re-validate the"
            err "                     new OCCT and bump PROCESS_OCCT with environment.yml, the lock and"
            err "                     OCCT_ACCEPTED_SONAMES together (docs/notes/occt-dual-load.md)."
            exit 1
            ;;
        *)
            err "manifold-deps guard: cannot walk the OCCT closure of $libgmsh"
            err "                     (scripts/occt_closure.py exited $rc; its reason is above)."
            exit 1
            ;;
    esac
}

# ---------- dispatch: one arm per table row ----------
#
# Table order fixes the order of the [ok] lines and nothing else: coverage of
# NATIVE_DEP_ARMS was already checked in both directions, before arm 1.
for row in "${NATIVE_DEP_ROWS[@]}"; do
    "${NATIVE_DEP_ARMS[$row]}"
done

occt_closure_arm

exit 0
