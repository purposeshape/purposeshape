#!/usr/bin/env bash
# tests/infra/copy_list_preflight_lib.sh — the verify sandbox builder for
# the `--print-plan` meta-tests, and the transitive source-closure walk that
# decides which bash libs it copies (tasks #5154, #9108, #9112).
#
# A sandbox is a throwaway tree holding the planner's declared inputs (what
# scripts/verify.py --print-gates prints: scripts/verify.sh, verify.py, the
# reify_verify package, the gate scripts it emits and the bash libs and data
# files it reads), every lib those bash scripts source transitively, the data
# files those libs read, and the workspace's Cargo.tomls, so a sandbox plans
# exactly as the checkout does, with one difference: it holds no crate
# sources, so `cargo metadata` still fails there and affected_crates answers
# ALL. A hand-maintained copy list silently drifts the moment the planner's
# inputs change (copy-list-drift class: tasks 4525/4626/4625), and a sandbox
# missing one fails opaquely, not with a clear message. copy_verify_sandbox
# copies the DECLARED set instead, so a new planner input or a newly sourced
# lib arrives with no list edit. The closure is transitive: a lib sourced
# only by another lib (lib_slot_acquire.sh via lib_test_semaphore.sh) is
# reached even though the planner does not declare it.
#
# FUNCTIONS (defined when sourced):
#   verify_sandbox_inventory
#       Prints (sorted, unique, one per line) the repo-relative paths a
#       sandbox holds: every path the checkout's `verify.py --print-gates`
#       prints, <dir>/<lib> for every lib derive_source_closure finds from
#       each listed *.sh, each residual data file, and every manifest
#       `reify_path_attribution.py scope-manifests` lists: the plan reads each
#       crate's scope classes from its Cargo.toml. The printer runs
#       from the checkout this lib lives in, with every REIFY_* and DF_*
#       variable unset (verify-pipeline-guard.sh::derive_print_gates's scrub)
#       and stdin from /dev/null. Fails closed: when the printer exits
#       non-zero or prints nothing, prints "copy_verify_sandbox: --print-gates
#       failed (<reason>)" and the printer's stderr to stderr, and returns 1.
#       A root Cargo.toml it cannot read returns 1 too, naming that file.
#
#   copy_verify_sandbox <dest>
#       Copies every inventory path from this lib's checkout to <dest> and
#       makes <dest>/scripts/verify.sh executable. A failed inventory
#       returns 1 before copying anything. Every path is then checked: if
#       any is missing from the checkout, prints one
#       "copy_verify_sandbox: missing inventory file <path> ..." line per
#       path to stderr and returns 1 before copying anything. An empty or
#       absent <dest> prints a usage line and returns 2. Does no git work:
#       callers own `git init` and any commit, since staged, unborn-HEAD and
#       branch fixtures differ. Does NOT call `exit` — callers wrap
#       `|| exit 1` / `|| return 1`.
#
#   derive_source_closure <scripts_dir> <entry_basename>
#       Prints (sorted, one per line) the basenames of every .sh lib reached
#       by walking `source`/`.` statements transitively, starting from
#       <scripts_dir>/<entry_basename>. <entry_basename> itself is excluded.
#       Recursion always reads <scripts_dir> (the caller must pass the
#       AUTHORITATIVE, always-complete tree — e.g. $REPO_ROOT/scripts — not
#       a possibly-incomplete fixture copy, or a lib missing from the fixture
#       would wrongly appear to have no children). Cycle-safe (visited-set).
#
# PARSER GRAMMAR: a line is a source statement only if it starts (after
# optional leading whitespace) with `source` or `.` followed by whitespace —
# this excludes `#`-comment lines (incl. `# shellcheck source=` directives)
# and lines that merely mention the token in a string (task 4525 false-match
# class). Of those, the path after the LAST directory idiom is captured, up
# to a `.sh` followed by `"`: the idiom is a `$VAR` or `${VAR}`, or the `)`
# closing a command substitution — this covers every real dir-idiom in
# scripts/ ($SCRIPT_DIR/, the nested-quote $(cd "$(dirname
# "${BASH_SOURCE[0]}")" && pwd)/ idiom, and a bare $VAR_DIR/ idiom). A bare
# `<name>.sh` after the idiom is a lib of the walked directory. So is a
# `<rel>/<name>.sh` whose <rel> is a trailing part of the walked directory's
# path: `$REPO_ROOT/scripts/x.sh` from a scripts/ file, or
# `$REPO_ROOT/tests/infra/x.sh` from a tests/infra/ file. Any other <rel>
# reaches into another directory (`$SCRIPT_DIR/../tests/infra/x.sh`, or
# `$REPO_ROOT/tests/infra/x.sh` from scripts/, as emitted gate scripts such
# as test_pm_standardization.sh and tests/sync_comments_test.sh do) and
# names no lib of the walked directory, so the same-directory walk skips it
# rather than invent a path that does not exist. The rule reads the idiom's
# value from the path alone, so `$SCRIPT_DIR/scripts/x.sh` from scripts/
# also counts as scripts/x.sh: copy_verify_sandbox then names it missing,
# loudly. The capture requires a literal `"` immediately after `.sh`, so
# ONLY double-quoted source paths are recognized, by design: every real
# source statement in scripts/ today double-quotes its path, so this is
# latent, not live. An unquoted (`source $DIR/foo.sh`) or single-quoted
# (`source '$DIR/foo.sh'`) source line has no capturable `/name.sh"`
# substring and would be silently dropped from the derived closure — if
# scripts/ ever grows one, its target needs adding to the sandbox's declared
# data files by hand, because the walk will never reach it. A line whose
# sourced path is a bare variable (e.g. `source "$v"`, used by
# lib_slot_acquire.sh and cpu-admit.sh to reach lib_clock_stop.sh)
# has no capturable `/name.sh"` substring and is silently skipped — static
# variable-assignment tracing is fragile, and both real call sites already
# carry their own guarded existence check with a directed error message;
# lib_clock_stop.sh reaches the sandbox inventory because --print-gates
# declares it.
#
# TEST-ONLY FAULT-INJECTION SEAM: when REIFY_COPY_LIST_PREFLIGHT_INJECT_PHANTOM
# is set (whitespace-separated basenames absent from scripts/),
# copy_verify_sandbox checks each as one more inventory path scripts/<name>,
# so it prints its own "copy_verify_sandbox: missing inventory file
# scripts/<name>" line and returns 1. No other code prints that line, so a
# meta-test that reds with it builds its sandbox through copy_verify_sandbox,
# not through a hand copy list that merely sits beside a mention of it.
# Unset by default: inert, so pool/merge (`--scope all`) runs are byte-for-
# byte unaffected. Mirrors run_all.sh's existing fault-injection-seam
# convention; this is a test-support lib so a test seam carries no
# production-code smell.
#
# Usage:
#   [ -f "$SCRIPT_DIR/copy_list_preflight_lib.sh" ] || { echo "ERROR: copy_list_preflight_lib.sh not found"; exit 1; }
#   source "$SCRIPT_DIR/copy_list_preflight_lib.sh"
#   copy_verify_sandbox "$dir" || exit 1

# Source guard — prevent double-sourcing.
if [ "${_REIFY_COPY_LIST_PREFLIGHT_LIB_SH_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_COPY_LIST_PREFLIGHT_LIB_SH_SOURCED=1

_REIFY_VERIFY_SANDBOX_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

# The residual data files: read by a bash lib or generator the planner runs
# (occt-scope-lib.sh, release-scope-lib.sh, gen-nextest-config.sh), so
# neither --print-gates, which declares only the planner's direct inputs, nor
# a source closure reaches them.
_REIFY_VERIFY_SANDBOX_DATA_FILES=(
    scripts/occt-touching-crates.txt
    scripts/release-sensitive-crates.txt
    .config/nextest.toml
)

derive_source_closure() {
    local scripts_dir="$1" entry="$2"
    local -A visited=()
    local -a queue=("$entry")
    local -a closure=()
    local i=0 cur f sourced child rel

    visited["$entry"]=1

    while [ "$i" -lt "${#queue[@]}" ]; do
        cur="${queue[$i]}"
        i=$((i + 1))
        f="$scripts_dir/$cur"
        [ -f "$f" ] || continue

        while IFS= read -r sourced; do
            [ -n "$sourced" ] || continue
            child="${sourced##*/}"
            if [ "$child" != "$sourced" ]; then
                rel="${sourced%/*}"
                case "/$rel/" in */../*|*/./*) continue ;; esac
                [[ "$scripts_dir" == */"$rel" ]] || continue
            fi
            if [ -z "${visited[$child]:-}" ]; then
                visited["$child"]=1
                closure+=("$child")
                queue+=("$child")
            fi
        done < <(grep -E '^[[:space:]]*(source|\.)[[:space:]]' "$f" \
                     | sed -nE 's#.*(\$[A-Za-z_][A-Za-z0-9_]*|\$\{[A-Za-z_][A-Za-z0-9_]*\}|\))/([^"$]*\.sh)".*#\2#p' \
                     || true)
    done

    if [ "${#closure[@]}" -gt 0 ]; then
        printf '%s\n' "${closure[@]}" | sort
    fi
}

# _sandbox_declared_inputs — print the checkout's --print-gates paths, or
# name the failure and return 1.
_sandbox_declared_inputs() {
    local root="$_REIFY_VERIFY_SANDBOX_ROOT" var err declared rc=0 reason
    local -a scrub=()
    while IFS= read -r var; do
        scrub+=( -u "$var" )
    done < <(compgen -e | grep -E '^(REIFY|DF)_' || true)
    err="$(mktemp)" || {
        echo "copy_verify_sandbox: --print-gates failed (could not create a capture file)" >&2
        return 1
    }
    declared="$(env "${scrub[@]+"${scrub[@]}"}" \
        /usr/bin/python3 -I -B "$root/scripts/verify.py" --print-gates \
        2>"$err" </dev/null)" || rc=$?
    declared="$(printf '%s\n' "$declared" | sed '/^[[:space:]]*$/d')"
    if [ "$rc" -ne 0 ]; then
        reason="exit $rc"
    elif [ -z "$declared" ]; then
        reason="printed no paths"
    else
        rm -f "$err"
        printf '%s\n' "$declared"
        return 0
    fi
    echo "copy_verify_sandbox: --print-gates failed ($reason)" >&2
    cat "$err" >&2
    rm -f "$err"
    return 1
}

verify_sandbox_inventory() {
    local declared manifests path dir lib
    declared="$(_sandbox_declared_inputs)" || return 1
    manifests="$(python3 -S "$_REIFY_VERIFY_SANDBOX_ROOT/scripts/reify_path_attribution.py" scope-manifests)" || return 1
    {
        printf '%s\n' "$declared"
        while IFS= read -r path; do
            case "$path" in
                */*.sh) dir="${path%/*}" ;;
                *) continue ;;
            esac
            while IFS= read -r lib; do
                [ -n "$lib" ] && printf '%s/%s\n' "$dir" "$lib"
            done < <(derive_source_closure "$_REIFY_VERIFY_SANDBOX_ROOT/$dir" "${path##*/}")
        done <<< "$declared"
        printf '%s\n' "${_REIFY_VERIFY_SANDBOX_DATA_FILES[@]}" "$manifests"
    } | sort -u
}

copy_verify_sandbox() {
    local dest="${1:-}" root="$_REIFY_VERIFY_SANDBOX_ROOT"
    [ -n "$dest" ] || { echo "copy_verify_sandbox: usage: copy_verify_sandbox <dest>" >&2; return 2; }
    local -a inventory=() phantoms=()
    local -A parent_dirs=()
    local listed path target missing=0

    listed="$(verify_sandbox_inventory)" || return 1
    while IFS= read -r path; do
        inventory+=("$path")
    done <<< "$listed"
    read -r -a phantoms <<< "${REIFY_COPY_LIST_PREFLIGHT_INJECT_PHANTOM:-}"

    for path in "${inventory[@]}" "${phantoms[@]/#/scripts/}"; do
        [ -f "$root/$path" ] && continue
        echo "copy_verify_sandbox: missing inventory file $path (expected under $root)" >&2
        missing=1
    done
    [ "$missing" -eq 0 ] || return 1

    for path in "${inventory[@]}"; do
        target="$dest/$path"
        parent_dirs["${target%/*}"]=1
    done
    mkdir -p -- "${!parent_dirs[@]}" || return 1
    for path in "${inventory[@]}"; do
        cp "$root/$path" "$dest/$path" || return 1
    done
    chmod +x "$dest/scripts/verify.sh"
}
