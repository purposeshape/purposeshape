#!/usr/bin/env bash
# tests/infra/run-all-classification-lib.sh — shared run_all.sh test-classification logic.
#
# This library is the SINGLE implementation of "which bucket (pool /
# intra-run-serial / host-exclusive) does each tests/infra/test_*.sh belong
# to", and its classification_discovered_set is THE discovery predicate:
# every branch of tests/infra/run_all.sh and its REIFY_RUN_ALL_SUBSET_COUNT_ONLY
# probe consume it, as do the classification drift guards. Every sort and comm
# below runs under a per-command LC_ALL=C, so run_all.sh's branches and the
# gate accessors agree under any ambient locale; the lib never exports it.
#
# Designed to be sourced, not executed directly:
#   source "$(dirname "${BASH_SOURCE[0]}")/run-all-classification-lib.sh"
#
# Provides:
#   classification_all_buckets       echoes the 3 valid bucket tokens, one
#                                     per line: pool, intra-run-serial,
#                                     host-exclusive. Single source for the
#                                     bucket enum.
#   classification_manifest_path     prints the default manifest path
#                                     (RUN_ALL_CLASSIFICATION_MANIFEST).
#   classification_infra_dir         prints the default infra dir (the
#                                     directory containing this library).
#   classification_bucket <b> <d>    prints the discovered members of dir
#                                     <d> (required) whose one valid pragma
#                                     names bucket <b>; rc 1, naming them on
#                                     stderr, when any member is
#                                     unclassified; rc 64 for a missing dir
#                                     or an unknown bucket.
#   classification_declared_union [m]  prints the sorted-unique union of
#                                     test basenames across the three VALID
#                                     buckets only, from manifest [m]
#                                     (default: the real manifest). A row
#                                     whose bucket token is not valid is
#                                     thereby excluded from the union and
#                                     surfaces as coverage drift instead of
#                                     being silently accepted.
#   classification_discovered_set [d]  prints run_all.sh's discovered
#                                     members in dir [d] (default: this
#                                     library's own directory): regular files
#                                     ([ -f ], symlinks followed) matching
#                                     test_*.sh, minus test_helpers.sh,
#                                     LC_ALL=C sorted.
#   classification_unclassified <d>  prints `<name>\t<reason>` for every
#                                     discovered member of dir <d> (required)
#                                     without exactly one valid
#                                     `# run-all-bucket:` line in its first 20
#                                     lines (empty = all classified); rc 64
#                                     when <d> is missing or not a directory.
#   classification_stamp_bucket <b> <f>  the pragma line's one writer: inserts
#                                     `# run-all-bucket: <b>` as line 2 after
#                                     a `#!` line, else line 1; rc 64 for an
#                                     unknown bucket, rc 1 for a file that
#                                     already has a pragma line.
#   classification_coverage_diff [m] [d]  prints the diff between the
#                                     declared union (from manifest [m]) and
#                                     the discovered set (from dir [d])
#                                     (empty = no drift).
#   classification_undeclared [m] [d]  prints discovered test_*.sh basenames
#                                     (from dir [d]) with NO row in manifest
#                                     [m] — the "missing manifest row" set
#                                     (empty = every discovered file is
#                                     declared).
#   classification_orphaned [m] [d]  prints declared basenames (from manifest
#                                     [m]) with NO discovered file (in dir
#                                     [d]) — the "stale row" set (empty = no
#                                     orphaned rows).
#   classification_overlap [m]       prints any test basename declared in
#                                     more than one bucket in manifest [m]
#                                     (default: the real manifest) (empty =
#                                     no overlap).
#   classification_malformed_rows [m]  prints each malformed ROW (the raw
#                                     line, verbatim) of manifest [m]
#                                     (default: the real manifest): a row is
#                                     malformed when it does not have exactly
#                                     2 fields, OR its bucket field (2nd) is
#                                     not one of classification_all_buckets.
#                                     Empty output = every row is
#                                     well-formed. A SINGLE-awk pass over the
#                                     whole manifest (comment/blank lines
#                                     skipped in-awk, valid-bucket set built
#                                     from classification_all_buckets) — no
#                                     per-row forking, unlike a
#                                     read-loop-plus-per-row-assert idiom.
#   classification_stable_empty BASE ACCESSOR [args...]  retry-until-clean
#                                     wrapper: runs ACCESSOR [args...] up to
#                                     load_tolerant_attempts(BASE) times
#                                     (falls back to BASE when
#                                     load_tolerant_attempts is not in scope),
#                                     tolerating a non-zero exit each attempt.
#                                     Returns the CLEAN (empty output, rc 0)
#                                     verdict the first time any attempt is
#                                     clean (prints "", rc 0); otherwise
#                                     prints the LAST (stable) non-empty
#                                     output and returns rc 1. Because the
#                                     wrapped accessors are deterministic
#                                     reads of static files, a
#                                     non-reproducing non-empty result is a
#                                     transient shell hiccup (masked by
#                                     retry), while a STABLE non-empty result
#                                     is genuine (never masked — guard
#                                     integrity is preserved).
#
# All [m]/[d] arguments are OPTIONAL — every accessor defaults to the real
# manifest/dir when omitted, via classification_manifest_path /
# classification_infra_dir. Passing an explicit path (e.g. a synthetic
# fixture manifest) overrides the default for that call only — this is what
# lets test_run_all_classification.sh's non-vacuity self-check exercise the
# parse/diff/overlap logic against injected-drift and injected-overlap
# fixtures without mutating the real manifest.
#
# Environment:
#   RUN_ALL_CLASSIFICATION_MANIFEST  Override the manifest path. Defaults to
#                                     run-all-classification.manifest next to
#                                     this library.
#
# Manifest format: `<test_basename> <bucket>` rows, comment lines (^\s*#) and
# blank lines ignored.
#
# Graceful degradation: every accessor below degrades to empty output (exit
# 0) when its manifest is absent, mirroring scripts/verify.sh's
# `[ -f ] || return 0` idiom. This lets the drift-guard reach its own
# existence/coverage assertions instead of aborting under `set -euo pipefail`.

# Source guard — prevent double-sourcing.
if [ "${_REIFY_RUN_ALL_CLASSIFICATION_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_RUN_ALL_CLASSIFICATION_LIB_SOURCED=1

_RUN_ALL_CLASSIFICATION_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUN_ALL_CLASSIFICATION_MANIFEST="${RUN_ALL_CLASSIFICATION_MANIFEST:-$_RUN_ALL_CLASSIFICATION_LIB_DIR/run-all-classification.manifest}"

# classification_all_buckets — the single source of truth for the 3-valued
# bucket enum.
classification_all_buckets() {
    printf '%s\n' pool intra-run-serial host-exclusive
}

# classification_manifest_path — the default manifest path.
classification_manifest_path() {
    printf '%s\n' "$RUN_ALL_CLASSIFICATION_MANIFEST"
}

# classification_infra_dir — the default infra directory (this library's own
# directory, the same directory run_all.sh lives in).
classification_infra_dir() {
    printf '%s\n' "$_RUN_ALL_CLASSIFICATION_LIB_DIR"
}

# _classification_manifest_bucket <bucket> <manifest> — the test basenames a
# manifest declares in <bucket>; read only by the manifest drift accessors.
_classification_manifest_bucket() {
    local _bucket="$1" _manifest="$2"
    [ -f "$_manifest" ] || return 0
    grep -v '^[[:space:]]*#' "$_manifest" \
        | grep -v '^[[:space:]]*$' \
        | awk -v b="$_bucket" '$2 == b { print $1 }'
}

# classification_declared_union [manifest] — sorted-unique union of test
# basenames across the three VALID buckets only, from [manifest] (default:
# the real manifest). A row whose bucket token is not one of
# classification_all_buckets is thereby excluded from the union, so a
# typo'd bucket surfaces as coverage drift rather than being silently
# accepted.
classification_declared_union() {
    local _manifest="${1:-$(classification_manifest_path)}"
    [ -f "$_manifest" ] || return 0
    local _b
    while IFS= read -r _b; do
        _classification_manifest_bucket "$_b" "$_manifest"
    done < <(classification_all_buckets) | LC_ALL=C sort -u
}

# classification_discovered_set [dir] — the discovery predicate: the
# test_*.sh basenames in [dir] (default: this library's own directory) that
# are regular files ([ -f ] follows symlinks; it also skips a literal
# no-match glob), minus test_helpers.sh (a shared library, not a member).
# LC_ALL=C sorted, so the order is the same under any ambient locale.
classification_discovered_set() {
    local _dir="${1:-$(classification_infra_dir)}"
    local _f _base
    for _f in "$_dir"/test_*.sh; do
        [ -f "$_f" ] || continue
        _base="${_f##*/}"
        [ "$_base" = "test_helpers.sh" ] && continue
        printf '%s\n' "$_base"
    done | LC_ALL=C sort
}

# The bucket pragma grammar's one home. A pragma line is a line in a member's
# first _CLASSIFICATION_PRAGMA_WINDOW lines matching
# `^#[[:space:]]*run-all-bucket:`; its value is the rest of the line, trimmed.
# A member is classified iff it has exactly one pragma line and its value is
# one of classification_all_buckets. Canonical form, written only by
# classification_stamp_bucket: `# run-all-bucket: <bucket>` on line 2, after
# the `#!` line.
_CLASSIFICATION_PRAGMA_KEY='run-all-bucket:'
_CLASSIFICATION_PRAGMA_WINDOW=20

# _classification_scan <dir> — ONE awk pass over the first
# _CLASSIFICATION_PRAGMA_WINDOW lines of every classification_discovered_set
# member of <dir>. Prints `<name>\t<status>\t<value>` per member, in
# discovered order: status ok | missing | unknown | duplicate, value the
# trimmed pragma value (the first one for a duplicate, empty when missing).
# The caller validates <dir>.
_classification_scan() {
    local _dir="$1" _buckets _names=()
    mapfile -t _names < <(classification_discovered_set "$_dir")
    [ "${#_names[@]}" -gt 0 ] || return 0
    _buckets="$(classification_all_buckets | tr '\n' ' ')"
    # cd so each operand is ./<name>: awk never reads it as a var=value
    # assignment, whatever the directory is called.
    (
        cd "$_dir" || exit 1
        awk -v key="$_CLASSIFICATION_PRAGMA_KEY" \
            -v window="$_CLASSIFICATION_PRAGMA_WINDOW" \
            -v buckets="$_buckets" '
            BEGIN {
                n = split(buckets, arr, " ")
                for (i = 1; i <= n; i++) valid[arr[i]] = 1
                re = "^#[[:space:]]*" key
            }
            FNR > window { nextfile }
            $0 ~ re {
                count[FILENAME]++
                if (count[FILENAME] == 1) {
                    v = $0
                    sub(re, "", v)
                    gsub(/^[[:space:]]+|[[:space:]]+$/, "", v)
                    value[FILENAME] = v
                }
            }
            END {
                for (i = 1; i < ARGC; i++) {
                    f = ARGV[i]
                    name = f
                    sub(/^\.\//, "", name)
                    c = (f in count) ? count[f] : 0
                    v = (f in value) ? value[f] : ""
                    if (c == 0) status = "missing"
                    else if (c > 1) status = "duplicate"
                    else if (!(v in valid)) status = "unknown"
                    else status = "ok"
                    printf "%s\t%s\t%s\n", name, status, v
                }
            }
        ' "${_names[@]/#/./}"
    )
}

# _classification_require_dir <fn> <dir> — rc 64 with a usage message unless
# <dir> is given and is a directory.
_classification_require_dir() {
    if [ -z "${2:-}" ]; then
        echo "$1: missing <dir> argument (no default: name the infra dir to classify)" >&2
        return 64
    fi
    if [ ! -d "$2" ]; then
        echo "$1: '$2' is not a directory" >&2
        return 64
    fi
}

# classification_unclassified <dir> — print `<name>\t<reason>` for every
# discovered member of <dir> without exactly one valid pragma line, in
# discovered order. Empty output = every member is classified. rc 64 when
# <dir> is missing or not a directory.
classification_unclassified() {
    _classification_require_dir classification_unclassified "${1:-}" || return
    local _scan _buckets
    _scan="$(_classification_scan "$1")" || return 1
    [ -n "$_scan" ] || return 0
    _buckets="$(classification_all_buckets | tr '\n' ' ')"
    awk -F '\t' -v key="$_CLASSIFICATION_PRAGMA_KEY" \
        -v window="$_CLASSIFICATION_PRAGMA_WINDOW" \
        -v buckets="${_buckets% }" '
        $2 == "missing" {
            printf "%s\tno \047# %s\047 line in its first %d lines\n", $1, key, window
        }
        $2 == "unknown" {
            printf "%s\tunknown bucket \047%s\047 on its \047# %s\047 line (valid: %s)\n", $1, $3, key, buckets
        }
        $2 == "duplicate" {
            printf "%s\tmore than one \047# %s\047 line in its first %d lines; exactly one is allowed\n", $1, key, window
        }
    ' <<< "$_scan"
}

# classification_bucket <bucket> <dir> — print the discovered members of
# <dir> whose one valid pragma names <bucket>, in discovered order. The dir is
# required: no call classifies against a tree it did not name. A member with
# a missing, unknown or duplicate pragma is in no bucket; the call then names
# each such member on stderr and returns rc 1, after printing the classified
# members. rc 64, printing nothing, for a missing or non-directory <dir> or a
# bucket outside classification_all_buckets.
classification_bucket() {
    local _bucket="${1:-}" _valid _scan _bad
    _valid="$(classification_all_buckets)"
    if ! grep -qxF -- "$_bucket" <<< "$_valid"; then
        echo "classification_bucket: unknown bucket '$_bucket' (valid: $(tr '\n' ' ' <<< "$_valid"))" >&2
        return 64
    fi
    _classification_require_dir classification_bucket "${2:-}" || return
    _scan="$(_classification_scan "$2")" || return 1
    [ -n "$_scan" ] || return 0
    awk -F '\t' -v b="$_bucket" '$2 == "ok" && $3 == b { print $1 }' <<< "$_scan"
    _bad="$(awk -F '\t' '$2 != "ok" {
        printf "classification_bucket: %s has no valid bucket pragma (%s)\n", $1, $2
    }' <<< "$_scan")"
    if [ -n "$_bad" ]; then
        printf '%s\n' "$_bad" >&2
        return 1
    fi
}

# classification_stamp_bucket <bucket> <file> — the pragma line's one writer.
# Inserts `# run-all-bucket: <bucket>` as line 2 after a `#!` line, else as
# line 1, leaving every other byte as it was (mode and inode kept). rc 64 on
# a bad argument or a bucket outside classification_all_buckets; rc 1, naming
# the file, when it is not a regular file or already has a pragma line in its
# window. Writes nothing on refusal.
classification_stamp_bucket() {
    if [ "$#" -ne 2 ]; then
        echo "usage: classification_stamp_bucket <bucket> <file>" >&2
        return 64
    fi
    local _bucket="$1" _file="$2" _valid _operand _line _first="" _tmp
    _valid="$(classification_all_buckets)"
    if ! grep -qxF -- "$_bucket" <<< "$_valid"; then
        echo "classification_stamp_bucket: unknown bucket '$_bucket' (valid: $(tr '\n' ' ' <<< "$_valid"))" >&2
        return 64
    fi
    if [ ! -f "$_file" ]; then
        echo "classification_stamp_bucket: $_file is not a regular file" >&2
        return 1
    fi
    # A relative operand gets ./ so awk never reads it as an assignment.
    case "$_file" in
        /*) _operand="$_file" ;;
        *) _operand="./$_file" ;;
    esac
    if awk -v re="^#[[:space:]]*$_CLASSIFICATION_PRAGMA_KEY" \
        -v window="$_CLASSIFICATION_PRAGMA_WINDOW" '
            FNR > window { exit }
            $0 ~ re { found = 1; exit }
            END { exit !found }
        ' "$_operand"; then
        echo "classification_stamp_bucket: $_file already has a '# $_CLASSIFICATION_PRAGMA_KEY' line in its first $_CLASSIFICATION_PRAGMA_WINDOW lines" >&2
        return 1
    fi
    _line="# $_CLASSIFICATION_PRAGMA_KEY $_bucket"
    IFS= read -r _first < "$_file" || true
    _tmp="$(mktemp)" || return 1
    if [[ "$_first" == '#!'* ]]; then
        {
            head -n 1 -- "$_file"
            # A shebang-only file with no newline gets one before the pragma.
            [ "$(head -n 1 -- "$_file" | wc -l)" -eq 1 ] || printf '\n'
            printf '%s\n' "$_line"
            tail -n +2 -- "$_file"
        } > "$_tmp"
    else
        { printf '%s\n' "$_line"; cat -- "$_file"; } > "$_tmp"
    fi
    cat -- "$_tmp" > "$_file" && rm -f -- "$_tmp"
}

# classification_coverage_diff [manifest] [dir] — diff of the declared union
# (from [manifest]) vs the discovered set (from [dir]) (both sorted; each
# defaults to the real manifest/dir when omitted). Empty output = no drift
# (full coverage, no orphans).
classification_coverage_diff() {
    local _manifest="${1:-$(classification_manifest_path)}"
    local _dir="${2:-$(classification_infra_dir)}"
    local _declared_tmp _discovered_tmp _diff_out
    _declared_tmp="$(mktemp)"
    _discovered_tmp="$(mktemp)"
    classification_declared_union "$_manifest" > "$_declared_tmp"
    classification_discovered_set "$_dir" > "$_discovered_tmp"
    _diff_out="$(diff "$_declared_tmp" "$_discovered_tmp" 2>&1 || true)"
    rm -f "$_declared_tmp" "$_discovered_tmp"
    printf '%s' "$_diff_out"
}

# classification_undeclared [manifest] [dir] — the "missing manifest row" set:
# discovered test_*.sh basenames (from [dir]) that are NOT in the declared
# union (from [manifest]) — i.e. a test file exists on disk with no manifest
# row. Derives SOLELY from the two set accessors, so a file flagged here is
# exactly a `>` line in classification_coverage_diff (the shared derivation).
# Both accessors emit sorted output (declared_union: `sort -u`; discovered_set:
# `sort`), so a plain `comm -13` (lines only in the discovered file) yields the
# set difference. Empty output = every discovered file is declared.
classification_undeclared() {
    local _manifest="${1:-$(classification_manifest_path)}"
    local _dir="${2:-$(classification_infra_dir)}"
    [ -f "$_manifest" ] || return 0
    LC_ALL=C comm -13 <(classification_declared_union "$_manifest") \
             <(classification_discovered_set "$_dir")
}

# classification_orphaned [manifest] [dir] — the "stale row" set: declared
# basenames (from [manifest]) that have NO discovered file (in [dir]) — i.e. a
# manifest row whose test_*.sh no longer exists. `comm -23` (lines only in the
# declared file) yields the set difference; same shared derivation as above.
# Empty output = no orphaned rows.
classification_orphaned() {
    local _manifest="${1:-$(classification_manifest_path)}"
    local _dir="${2:-$(classification_infra_dir)}"
    [ -f "$_manifest" ] || return 0
    LC_ALL=C comm -23 <(classification_declared_union "$_manifest") \
             <(classification_discovered_set "$_dir")
}

# classification_overlap [manifest] — any test basename declared in MORE
# THAN ONE bucket in [manifest] (default: the real manifest). Empty output =
# no overlap.
classification_overlap() {
    local _manifest="${1:-$(classification_manifest_path)}"
    [ -f "$_manifest" ] || return 0
    grep -v '^[[:space:]]*#' "$_manifest" \
        | grep -v '^[[:space:]]*$' \
        | awk '{print $1}' \
        | LC_ALL=C sort | LC_ALL=C uniq -d
}

# classification_malformed_rows [manifest] — print each malformed row (the
# raw line, verbatim) of [manifest] (default: the real manifest). A row is
# malformed when it does not have exactly 2 fields, or its bucket field (2nd
# field) is not one of classification_all_buckets. Empty output = every row
# is well-formed.
#
# SINGLE-awk validator (comment/blank lines skipped IN-awk, not via a
# separate grep -v | grep -v pre-filter): this replaces a per-row
# read-loop-plus-per-row-assert idiom (which forks 2-3 subprocesses PER ROW)
# with one awk invocation over the whole file, collapsing the dominant
# fork/pipe surface for a manifest with many rows.
classification_malformed_rows() {
    local _manifest="${1:-$(classification_manifest_path)}"
    [ -f "$_manifest" ] || return 0
    local _buckets
    _buckets="$(classification_all_buckets | tr '\n' ' ')"
    awk -v buckets="$_buckets" '
        BEGIN {
            n = split(buckets, arr, " ")
            for (i = 1; i <= n; i++) valid[arr[i]] = 1
        }
        /^[[:space:]]*#/ { next }
        /^[[:space:]]*$/ { next }
        { if (NF != 2 || !($2 in valid)) print }
    ' "$_manifest"
}

# classification_stable_empty BASE ACCESSOR [args...] — retry-until-clean
# wrapper. Runs `ACCESSOR [args...]` up to load_tolerant_attempts(BASE)
# attempts (BASE itself when load_tolerant_attempts is not in scope),
# tolerating a non-zero exit each attempt (never aborts the caller under
# `set -e`). Returns the CLEAN (empty output, rc 0) verdict the first time
# any attempt is clean; otherwise returns the LAST (stable) non-empty output
# with rc 1. A fixed (not load-scaled) short yield separates attempts on the
# non-clean path only.
classification_stable_empty() {
    local _base="$1"
    shift

    local _attempts
    if declare -F load_tolerant_attempts >/dev/null 2>&1; then
        _attempts="$(load_tolerant_attempts "$_base")"
    else
        _attempts="$_base"
    fi
    # Validate to a positive integer: empty/non-numeric -> fall back to
    # BASE; if BASE is ALSO empty/non-numeric -> floor to 1. Mirrors the
    # load_tolerance_lib BASE-validation idiom, but (unlike
    # load_tolerant_attempts, which may just echo a raw BASE back) this loop
    # bound must end up a real positive integer.
    case "$_attempts" in
        ''|*[!0-9]*) _attempts="$_base" ;;
    esac
    case "$_attempts" in
        ''|*[!0-9]*) _attempts=1 ;;
    esac
    [ "$_attempts" -gt 0 ] 2>/dev/null || _attempts=1

    local _out="" _rc _attempt
    for ((_attempt = 1; _attempt <= _attempts; _attempt++)); do
        _rc=0
        _out="$("$@" 2>/dev/null)" || _rc=$?
        if [ "$_rc" -eq 0 ] && [ -z "$_out" ]; then
            printf ''
            return 0
        fi
        if [ "$_attempt" -lt "$_attempts" ]; then
            sleep 0.1 2>/dev/null || true
        fi
    done
    printf '%s' "$_out"
    return 1
}
