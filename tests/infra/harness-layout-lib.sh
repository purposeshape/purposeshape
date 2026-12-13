#!/usr/bin/env bash
# tests/infra/harness-layout-lib.sh — shared harness-layout contract data + predicates.
#
# SINGLE SOURCE OF TRUTH for the consolidatable-crate set and the harness-unit
# walk. Readers: tests/infra/test_harness_kloc_cap.sh (task 5265), the
# whole-tree kLOC-cap and undeclared-member scans; and
# scripts/reify_verify/selection.py's KLOC_CRATES, the task-tier selector's
# crate set; and scripts/harness_layout.py's `check`, which reds a crate on
# which this set and `autotests = false` disagree. Which test files are cargo
# targets, and that the standalone set never grows, is scripts/harness_layout.py's,
# not this lib's.
#
# Designed to be sourced, not executed directly:
#   source "$(dirname "${BASH_SOURCE[0]}")/harness-layout-lib.sh"
#
# Provides:
#   harness_layout_consolidatable_crates   the 5 crates subject to the C1
#                                          layout contract, one per line.
#   harness_layout_roots <tests_dir>       print every harness root in
#                                          <tests_dir>, one per line, in both
#                                          shapes: `harness_*.rs`, then
#                                          `harness_*/main.rs`. THE one root
#                                          enumerator; `_harness_layout_root_is_main`
#                                          and `_harness_layout_root_moddir` are
#                                          the shape predicate and module dir.
#   harness_layout_unit_lines <root-harness-rs>
#                                          print "<total> <root_lines>
#                                          <module_lines> <module_files>
#                                          <external_lines> <external_files>"
#                                          for the COMPILE UNIT rooted at
#                                          <root-harness-rs>: <root_lines> is
#                                          the root file's own `wc -l` (0 if
#                                          absent); <module_lines>/<module_files>
#                                          sum `wc -l`/count over the files in
#                                          its own module directory, a main.rs
#                                          root excluded (0/0 if that dir does not
#                                          exist — the single-file-harness
#                                          case); <external_lines>/<external_files>
#                                          sum `wc -l`/count over the files the
#                                          unit includes from OUTSIDE that
#                                          module directory (the shared
#                                          tests/common/ helpers); <total> =
#                                          <root_lines> + <module_lines> +
#                                          <external_lines>. See the function's
#                                          own header for the resolution rules.
#   harness_layout_declared_members <root-harness-rs>
#                                          print, one per line, the
#                                          `_harness_layout_norm_path`-normalized
#                                          path of every file in the
#                                          TRANSITIVE `mod`-graph closure
#                                          reachable from <root-harness-rs>
#                                          (the same walk harness_layout_unit_lines
#                                          runs, via the shared private
#                                          `_harness_layout_walk_unit`) that
#                                          lands under <root-harness-rs>'s own
#                                          module dir (`_harness_layout_root_moddir`).
#                                          "member" means "a file under the
#                                          root's own module directory other
#                                          than the root". Consumed by rule (d) in
#                                          test_harness_kloc_cap.sh to detect a
#                                          module-dir file with no reachable
#                                          `mod` declaration.

# Source guard — prevent double-sourcing.
if [ "${_REIFY_HARNESS_LAYOUT_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_HARNESS_LAYOUT_LIB_SOURCED=1

# _HL_CRATES — THE single definition (G7) of the 5 crates whose top-level
# tests/*.rs are subject to the C1 layout contract. reify-solver-elastic /
# reify-eval-fea-tests are deliberately NOT here (they host only override +
# permanently-standalone binaries — out of the consolidation contract's
# scope). harness_layout_consolidatable_crates (below) prints it verbatim.
declare -ga _HL_CRATES=(reify-cli reify-syntax reify-kernel-occt reify-eval reify-compiler)

# harness_layout_consolidatable_crates — see _HL_CRATES above.
harness_layout_consolidatable_crates() {
    printf '%s\n' "${_HL_CRATES[@]}"
}

# _harness_layout_norm_path <path> — set the global `_HL_NORM_OUT` to <path>
# with `.`, `..` and repeated `/` segments collapsed lexically (NO disk access,
# NO symlink resolution — symlinked module files are out of contract, same
# posture as the plain `find -type f` walk below).
#
# Needed because the "is this include inside the module dir?" test below is a
# path-prefix test: a `#[path = "../shared/x.rs"]` written from inside
# `harness_<subsystem>/` produces `…/harness_<subsystem>/../shared/x.rs`, which
# a naive prefix test would misread as INSIDE the module dir and silently drop
# from the measure — precisely the undercount this attribution exists to close.
#
# RETURNS VIA A GLOBAL, NOT stdout, deliberately: it is called one-to-two times
# per module declaration, and `$(…)` would fork a subshell for each of those —
# pure overhead for a function that is already pure bash and touches no disk.
# Measured over the 14 harness units live AT THE TIME (task #5620), dropping
# that fork took ~12% off the transitive walk; batching the awk fork (see
# `_harness_layout_mod_decls`) took the rest (task #5620 review). The ~12% is a
# property of the per-declaration fork, so it is unaffected by the unit count
# having grown since (32 across the 5 consolidatable crates as of task #6121);
# only the sample the figure was measured over is pinned here. Callers read
# `$_HL_NORM_OUT` immediately after the call.
_harness_layout_norm_path() {
    local p="$1" leading="" out="" seg
    case "$p" in /*) leading="/"; p="${p#/}" ;; esac
    while [ -n "$p" ]; do
        seg="${p%%/*}"
        if [ "$seg" = "$p" ]; then p=""; else p="${p#*/}"; fi
        case "$seg" in
            ''|'.') ;;                       # empty (`//`) or `.`: no-op
            '..')
                case "$out" in
                    ''|'..'|*/'..')
                        # Nothing poppable. Keep the `..` only on a RELATIVE
                        # path; an absolute path's root has no parent.
                        [ -n "$leading" ] || out="${out:+$out/}.."
                        ;;
                    */*) out="${out%/*}" ;;
                    *)   out="" ;;
                esac
                ;;
            *) out="${out:+$out/}$seg" ;;
        esac
    done
    _HL_NORM_OUT="$leading$out"
}

# harness_layout_roots <tests_dir> — print every harness root in <tests_dir>,
# one per line: each `harness_*.rs`, then each `harness_*/main.rs` (glob order
# within a shape). Both shapes stay accepted here. β₁–β₅ (introduced by
# #9397–#9401) moved every unit to main.rs, and since #9403 a new old-shape root
# is a standalone [[test]] entry that `scripts/harness_layout.py
# check-registration` refuses.
# A no-match glob is dropped by `[ -f ]`, and the explicit `return 0` keeps a
# `set -e` caller alive when the last candidate is such a non-match.
harness_layout_roots() {
    local tests_dir="$1" f
    for f in "$tests_dir"/harness_*.rs "$tests_dir"/harness_*/main.rs; do
        [ -f "$f" ] && printf '%s\n' "$f"
    done
    return 0
}

# _harness_layout_root_is_main <root> — exit 0 iff <root> is a
# `harness_<x>/main.rs` root. THE one root-shape predicate.
_harness_layout_root_is_main() {
    [ "${1##*/}" = "main.rs" ]
}

# _harness_layout_root_moddir <root> — set the global `_HL_MODDIR_OUT` to the
# module dir of <root>: a main.rs root's own directory, or the sibling
# `${root%.rs}` directory of a `harness_<x>.rs` root. String operations only,
# so `find "$_HL_MODDIR_OUT"` yields `$_HL_MODDIR_OUT/main.rs` byte-equal to the
# root as passed; returns via a global for `_harness_layout_norm_path`'s reason.
_harness_layout_root_moddir() {
    if _harness_layout_root_is_main "$1"; then
        _HL_MODDIR_OUT="${1%/*}"
    else
        _HL_MODDIR_OUT="${1%.rs}"
    fi
}

# _harness_layout_mod_decls <file>... — print `<file>|<kind>|<lineno>|<value>`
# for every OUT-OF-LINE module declaration in each <file>:
#   <file>|path|<lineno>|<P>       for `#[path = "<P>"] mod <ident>;`
#   <file>|bare|<lineno>|<ident>   for a `mod <ident>;` carrying no `#[path]`
#
# <lineno> is always the line of the `mod` ITEM (not of a preceding attribute),
# which is the line a developer must edit to fix a violation. <file> is echoed
# back verbatim as passed, so a caller can resolve each decl against its own
# file without a second pass.
#
# TAKES MANY FILES IN ONE CALL, and the walk below feeds it a whole BFS wave at
# a time, because an awk fork per file was the dominant cost of the transitive
# measure: over the 32 module files of the largest live harness unit, one fork
# per file costs 0.372s against 0.012s batched (task #5620 review). Non-existent
# arguments are dropped; an empty argument list returns without invoking awk (it
# would otherwise read stdin and hang).
#
# Fields are `|`-separated, so a source path containing a literal `|` is out of
# contract — the same posture as the symlink exclusion below, and no path in
# this tree is affected. A caller must read the VALUE field last (`read -r f k
# ln val`), which gives it the rest of the line, so a `#[path]` value containing
# `|` still survives intact.
#
# THE SINGLE OUT-OF-LINE-`mod` PARSER for both harness-layout guards (G7). The
# C1 `#[path]`-mandate detector in test_harness_kloc_cap.sh consumes it through
# a `bare`-only filter (`_bare_mod_decls`), and the kLOC measure below consumes
# both kinds — so the attribute-binding rule that decides whether a `mod` is
# `#[path]`-covered exists in exactly ONE place. It has to: that rule is what
# makes the C1 mandate and the C2 quantity the mandate exists to bound agree,
# and a fix applied to one of two copies (block comments, `#[cfg_attr]`,
# `#[cfg(…)] mod x;`) would desynchronise them silently.
#
# Attribute binding: intervening blank lines and `//` comments preserve a
# pending `#[path]`; any other line clears it, INCLUDING a one-line
# `#[path = "…"] mod <ident>;` (which consumes its own attribute, so a bare
# `mod` on the next line is correctly reported as bare, not path-covered).
# Only the `mod <ident>;` FORM is considered — an inline `mod x { … }` block
# declares no out-of-line file and so pulls in no separate source file.
_harness_layout_mod_decls() {
    local _f
    local -a _files=()
    for _f in "$@"; do
        [ -f "$_f" ] && _files+=("$_f")
    done
    [ "${#_files[@]}" -gt 0 ] || return 0
    awk '
        # A pending `#[path]` never crosses a file boundary. Keyed on FILENAME
        # rather than on FNR==1 so that an EMPTY file in the batch (which fires
        # no rule at all) cannot let a pending attribute from the file before it
        # bind the first `mod` of the file after it.
        FILENAME != curfile { curfile = FILENAME; pathline = 0 }
        /^[[:space:]]*$/    { next }   # blank: a pending attribute still binds
        /^[[:space:]]*\/\// { next }   # comment: a pending attribute still binds
        /^[[:space:]]*#\[path[[:space:]]*=/ {
            p = $0
            sub(/^[^"]*"/, "", p)
            sub(/".*$/, "", p)
            if ($0 ~ /\][[:space:]]*(pub[[:space:]]+)?mod[[:space:]]+[A-Za-z_][A-Za-z0-9_]*[[:space:]]*;/) {
                # attribute and `mod` on one line: it consumes its own attribute
                printf "%s|path|%d|%s\n", FILENAME, FNR, p
                pathline = 0
            } else {
                pathval = p
                pathline = 1
            }
            next
        }
        /^[[:space:]]*(pub[[:space:]]+)?mod[[:space:]]+[A-Za-z_][A-Za-z0-9_]*[[:space:]]*;/ {
            if (pathline) {
                printf "%s|path|%d|%s\n", FILENAME, FNR, pathval
            } else {
                ident = $0
                sub(/^[[:space:]]*(pub[[:space:]]+)?mod[[:space:]]+/, "", ident)
                sub(/[[:space:]]*;.*$/, "", ident)
                printf "%s|bare|%d|%s\n", FILENAME, FNR, ident
            }
            pathline = 0
            next
        }
        { pathline = 0 }
    ' "${_files[@]}"
}

# harness_layout_unit_lines <root-harness-rs> — print "<total> <root_lines>
# <module_lines> <module_files> <external_lines> <external_files>"
# (space-separated) for the compile unit rooted at <root-harness-rs>.
#
# <root_lines>  = `wc -l` of the root file itself (0 if the root is absent).
# module dir    = `_harness_layout_root_moddir`: the sibling harness_<x>/ of a
#                 harness_<x>.rs root, or a harness_<x>/main.rs root's own
#                 directory. A main.rs root is counted in <root_lines> only,
#                 never as a module file.
# <module_lines>/<module_files> = sum of `wc -l` / count over every *.rs
#                 file at ANY DEPTH under the module dir (0/0 when the dir
#                 does not exist — the single-file-harness case — or when it
#                 has no *.rs entries; see the recursive-walk / .rs-only
#                 rationale below).
# <external_lines>/<external_files> = sum of `wc -l` / count over the files
#                 the unit includes from OUTSIDE the module dir (see the
#                 EXTERNAL ATTRIBUTION block below).
# <total>       = <root_lines> + <module_lines> + <external_lines>.
#
# EXTERNAL ATTRIBUTION. A harness root may pull in a file that does NOT live
# under its own module dir — in this tree, the shared `tests/common/` helpers,
# via `#[path = "common/x.rs"]` or the retained-sibling bare `mod common;`.
# Those lines ARE part of the compile unit and are attributed to it: rustc
# compiles a SEPARATE COPY of such a helper into every including binary, so
# charging the same file to two units is not double-counting — it is two real
# compilations, and per-unit compile cost is exactly what rule (a)'s cap
# governs. (Leaving them unattributed would also leave the C2 anti-re-accretion
# ratchet guarding a quantity it does not define, and be directionally
# exploitable: move code into `tests/common/`, `#[path]`-include it, cap evaded.)
#
# The measure is the TRANSITIVE `mod`-graph closure reachable from the root —
# transitive because `tests/common/mod.rs` itself declares `pub mod
# as_printed;`, so a one-hop walk would miss it.
# Targets are resolved the way rustc resolves them:
#
#   `#[path = "P"] mod X;`  in file F  ->  dirname(F)/P
#   bare `mod X;` where F is the crate ROOT or F's basename is `mod.rs`
#                                      ->  dirname(F)/X.rs, else dirname(F)/X/mod.rs
#   bare `mod X;` in any other module file F
#                                      ->  ${F%.rs}/X.rs,   else ${F%.rs}/X/mod.rs
#
# A visited set keyed by the lexically-normalized resolved path counts each
# file AT MOST ONCE, so a helper reached by two declarations is charged once.
# A resolved target UNDER the module dir is TRAVERSED (its own escaping
# includes still count) but is NOT added to external_lines/external_files —
# the `find` walk below already counted it. An unresolvable target contributes
# nothing: it would not compile, and Section 6 of test_harness_kloc_cap.sh is
# what flags that class of declaration.
#
# Per-file `wc -l` is summed rather than `cat`-ing every file through a
# single `wc -l` because per-file counting is what also yields
# <module_files>, and it matches the existing root-file counting call shape
# (`wc -l < "$root"`) exactly — NOT because the two approaches would ever
# disagree on the total: `wc -l` counts newline characters, and
# concatenation neither adds nor removes them, so summing per-file counts
# and counting the single `cat`-ed stream always agree exactly, even when an
# interior file's last line is unterminated (PRD
# docs/prds/merge-gate-compile-cost.md §5 C2 settles raw line count as the
# measure).
#
# Recursive walk over the module dir via `find <moddir> -type f -name
# '*.rs'` (plain `-type f`, no `-L`: symlinked module files are out of
# contract), counting every `.rs` file at any depth — NOT just the module
# dir's direct entries. `.rs`-only because rule (a) caps a COMPILE UNIT (PRD
# docs/prds/merge-gate-compile-cost.md §5 C2 wording) and only `.rs` is
# compiled into it: a colocated fixture (`.ri`/`.json`/golden output, etc.)
# must not be able to push a harness over a hard merge-gate cap. This is a
# live risk, not hypothetical — crates/reify-syntax/tests/ already colocates
# `fixtures/` and `common/` directories with its tests.
#
# `find ... -print0` feeds a `while IFS= read -r -d ''` loop via process
# substitution (not a pipe) that drains the stream to completion — never an
# early-closing consumer, which under the callers' `set -o pipefail` would
# reproduce the esc-5172-1 SIGPIPE-141 hazard (test_harness_kloc_cap.sh's
# Section-1 fixture generator hits the same class). `-print0` +
# `read -r -d ''` keeps the walk correct for any path a plain glob would mangle.
harness_layout_unit_lines() {
    local root="$1"
    local root_lines=0 module_lines=0 module_files=0 n f
    local external_lines=0 external_files=0
    _harness_layout_root_moddir "$root"
    local moddir="$_HL_MODDIR_OUT"

    if [ -f "$root" ]; then
        root_lines="$(wc -l < "$root")"
        root_lines="${root_lines//[[:space:]]/}"   # portable: strip any wc padding
    fi

    # Guard `[ -d "$moddir" ]` before invoking find: a missing module dir is
    # the single-file-harness case (0/0), and `find` on a non-existent path
    # exits non-zero, which would otherwise abort the sourcing script under
    # `set -e`.
    if [ -d "$moddir" ]; then
        while IFS= read -r -d '' f; do
            [ "$f" = "$root" ] && continue   # a main.rs root is the root, not a module file
            n="$(wc -l < "$f")"
            n="${n//[[:space:]]/}"   # portable: strip any wc padding
            module_lines=$((module_lines + n))
            module_files=$((module_files + 1))
        done < <(find "$moddir" -type f -name '*.rs' -print0)
    fi

    # Transitive `mod`-graph walk for the EXTERNAL attribution (see the header
    # block above) — hoisted (task #7042 step 4) into the shared
    # _harness_layout_walk_unit, which harness_layout_declared_members below
    # also drives, so the two can never disagree about which files a harness
    # unit declares. See that function's header for the walk itself (BFS wave
    # rationale, resolution rules, the esc-5172-1 SIGPIPE-safe drain) — only
    # the totals are read back here, into the SAME local names the unchanged
    # printf below already expects.
    _harness_layout_walk_unit "$root"
    external_lines="$_HL_WALK_EXT_LINES"
    external_files="$_HL_WALK_EXT_FILES"

    printf '%s %s %s %s %s %s\n' \
        "$((root_lines + module_lines + external_lines))" \
        "$root_lines" "$module_lines" "$module_files" \
        "$external_lines" "$external_files"
}

# _harness_layout_walk_unit <root-harness-rs> — the TRANSITIVE `mod`-graph BFS
# shared by harness_layout_unit_lines above (EXTERNAL attribution) and
# harness_layout_declared_members below (the declared-member set rule (d) in
# test_harness_kloc_cap.sh consumes) — hoisted out of harness_layout_unit_lines
# (task #7042 step 4) so the rustc resolution rules exist in exactly ONE place
# (G7 no-lockstep-duplication) and the two callers can never disagree about
# which files a harness unit declares.
#
# Sets, and at the top of every call RESETS (a second call must not inherit
# the first's visited set):
#   _HL_WALK_VISITED        assoc array, normalized resolved path -> 1, for
#                            every file reachable from <root>'s transitive
#                            mod-graph, INCLUDING <root> itself.
#   _HL_WALK_EXT_LINES       sum of `wc -l` / count over every visited file
#   _HL_WALK_EXT_FILES       that resolves OUTSIDE <root>'s own module dir
#                            (the EXTERNAL ATTRIBUTION harness_layout_unit_lines'
#                            header above documents).
#   _HL_WALK_MODDIR_PREFIX   the normalized module-dir prefix
#                            (`_harness_layout_root_moddir` + `/`), so a caller
#                            can classify a visited path as in-module-dir vs
#                            external without re-deriving it.
#
# Below is the walk exactly as it read inline in harness_layout_unit_lines
# before this hoist (see that function for the surrounding <total>/<root_lines>
# contract its own two return values feed).
#
# Transitive `mod`-graph walk for the EXTERNAL attribution (see
# harness_layout_unit_lines' header block above). BFS a WAVE at a time — every
# file discovered at depth N is parsed by ONE `_harness_layout_mod_decls` call
# — because an awk fork per file dominated this walk's cost (see that
# function's header). Each decl carries its own source file back, so batching
# costs no fidelity: a decl is still resolved relative to the file that
# declared it, not to the wave.
#
# KNOWN LIMITATION (task #7042 amendment; documented, not fixed — no live
# harness root uses the shape below today, so this is a latent gap, not a
# current miscount, and closing it would touch `_harness_layout_mod_decls`,
# which Section 6 and rule (a) in test_harness_kloc_cap.sh also depend on —
# out of this amendment's scope). Resolution below is purely FILE-based
# (dirname of the declaring file), with no awareness of inline `mod outer {
# ... }` block nesting WITHIN that file. A decl that textually appears INSIDE
# such a block — e.g. `mod outer { #[path = "harness_s/inner.rs"] mod inner;
# }` in harness_s.rs — is parsed by `_harness_layout_mod_decls` and resolved
# here exactly as if it were top-level (against dirname(harness_s.rs)), never
# against the dirname(harness_s.rs)/outer/ rustc would actually require. For
# `harness_layout_declared_members` (rule (d) in test_harness_kloc_cap.sh)
# this is a FAIL-OPEN: such a member can read as "declared" — and so pass
# rule (d) — while rustc never compiles it, which is the exact
# silent-coverage-loss class rule (d) exists to catch, just not for this one
# shape.
_harness_layout_walk_unit() {
    local root="$1"
    local n
    local -a _wave=() _next=()
    local _cur _dir _base _kind _ln _val _cand _target

    declare -gA _HL_WALK_VISITED=()
    _HL_WALK_EXT_LINES=0
    _HL_WALK_EXT_FILES=0
    _harness_layout_root_moddir "$root"
    _harness_layout_norm_path "$_HL_MODDIR_OUT"; _HL_WALK_MODDIR_PREFIX="$_HL_NORM_OUT/"

    if [ -f "$root" ]; then
        _harness_layout_norm_path "$root"
        _HL_WALK_VISITED["$_HL_NORM_OUT"]=1
        _wave=("$root")
    fi

    while [ "${#_wave[@]}" -gt 0 ]; do
        _next=()
        # Process substitution (not a pipe) feeding a loop that DRAINS to
        # completion — never an early-closing consumer, which under the
        # callers' `set -o pipefail` would reproduce the esc-5172-1 SIGPIPE-141
        # hazard.
        # `_ln` (the decl's line number) is unused by the measure.
        # Reading the VALUE last is required, not stylistic: `read` gives the
        # trailing field the rest of the line, so a `#[path]` value containing
        # a literal `|` lands whole in `_val` instead of being split across it.
        while IFS='|' read -r _cur _kind _ln _val; do
            [ -n "$_kind" ] || continue
            case "$_cur" in
                */*) _dir="${_cur%/*}" ;;
                *)   _dir="." ;;
            esac
            _target=""
            case "$_kind" in
                path)
                    _harness_layout_norm_path "$_dir/$_val"
                    _cand="$_HL_NORM_OUT"
                    [ -f "$_cand" ] && _target="$_cand"
                    ;;
                bare)
                    # rustc: a bare `mod X;` in the crate ROOT or in a `mod.rs`
                    # resolves against that file's OWN directory; in any other
                    # module file it resolves against the file's stem directory.
                    if [ "$_cur" = "$root" ] || [ "${_cur##*/}" = "mod.rs" ]; then
                        _base="$_dir"
                    else
                        _base="${_cur%.rs}"
                    fi
                    for _cand in "$_base/$_val.rs" "$_base/$_val/mod.rs"; do
                        _harness_layout_norm_path "$_cand"
                        _cand="$_HL_NORM_OUT"
                        if [ -f "$_cand" ]; then _target="$_cand"; break; fi
                    done
                    ;;
            esac
            # Unresolvable target: contributes 0, and never aborts a `set -e`
            # caller (it would not compile; Section 6 flags that class).
            [ -n "$_target" ] || continue
            [ -z "${_HL_WALK_VISITED[$_target]:-}" ] || continue
            _HL_WALK_VISITED["$_target"]=1
            _next+=("$_target")
            # Under the module dir => already counted by the find walk above.
            # Still queued, so its OWN escaping includes are attributed.
            case "$_target" in
                "$_HL_WALK_MODDIR_PREFIX"*) continue ;;
            esac
            n="$(wc -l < "$_target")"
            n="${n//[[:space:]]/}"   # portable: strip any wc padding
            _HL_WALK_EXT_LINES=$((_HL_WALK_EXT_LINES + n))
            _HL_WALK_EXT_FILES=$((_HL_WALK_EXT_FILES + 1))
        done < <(_harness_layout_mod_decls "${_wave[@]}")
        _wave=("${_next[@]}")
    done
}

# harness_layout_declared_members <root-harness-rs> — print, one per line, the
# `_harness_layout_norm_path`-normalized path of every file in the TRANSITIVE
# `mod`-graph closure reachable from <root-harness-rs> that lands under its
# own module dir (`_harness_layout_root_moddir`), the root itself excluded: a
# main.rs root lies inside that dir but is the root, never a member. See the
# header block above for the full contract.
#
# Driven by the shared _harness_layout_walk_unit BFS immediately above (task
# #7042 step 4 hoisted it out of harness_layout_unit_lines, this function's
# other consumer) — see that function's header for the resolution rules
# (rustc's `#[path]` / bare-`mod` semantics) and the SIGPIPE-safe walk itself.
# One walk, two consumers: harness_layout_unit_lines and this function can
# never disagree about which files a harness unit declares — in particular,
# this correctly sees a member declared TRANSITIVELY, e.g. from a nested
# `mod.rs` inside the module dir rather than from <root-harness-rs> itself.
#
# "member" means "a file under the root's own harness_<subsystem>/ module
# directory" — a bare `mod common;` resolving to a retained `tests/` sibling
# (Section 6's principled exception in test_harness_kloc_cap.sh) is correctly
# NOT a member, since it resolves OUTSIDE the module dir: the walk still
# visits it (for harness_layout_unit_lines' external attribution) but this
# function filters it out via `_HL_WALK_MODDIR_PREFIX`.
harness_layout_declared_members() {
    local root="$1"
    local _p _root_norm

    _harness_layout_norm_path "$root"; _root_norm="$_HL_NORM_OUT"
    _harness_layout_walk_unit "$root"
    for _p in "${!_HL_WALK_VISITED[@]}"; do
        [ "$_p" = "$_root_norm" ] && continue
        case "$_p" in
            "$_HL_WALK_MODDIR_PREFIX"*) printf '%s\n' "$_p" ;;
        esac
    done
}
