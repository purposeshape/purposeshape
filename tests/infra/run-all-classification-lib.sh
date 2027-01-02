#!/usr/bin/env bash
# tests/infra/run-all-classification-lib.sh — which tests/infra members
# run_all.sh runs, and in which bucket.
#
# It owns four things, each in one place:
#   - the discovery predicate, classification_discovered_set: every branch of
#     tests/infra/run_all.sh and its REIFY_RUN_ALL_SUBSET_COUNT_ONLY probe
#     consume it. Membership is by file name only, never by the pragma.
#   - the bucket enum, classification_all_buckets.
#   - the bucket pragma grammar: a member declares its bucket with exactly one
#     `# run-all-bucket: <bucket>` line in its first 20 lines, canonically
#     line 2 after the shebang (tests/infra/README.md "Member header").
#   - the accessors over that grammar, and its one writer,
#     classification_stamp_bucket.
#
# Every sort runs under a per-command LC_ALL=C, so run_all.sh's branches and
# the gate agree under any ambient locale; the lib never exports it.
#
# Designed to be sourced, not executed directly:
#   source "$(dirname "${BASH_SOURCE[0]}")/run-all-classification-lib.sh"
#
# Provides:
#   classification_all_buckets       the 3 valid bucket tokens, one per line:
#                                     pool, intra-run-serial, host-exclusive.
#   classification_infra_dir         this library's own directory.
#   classification_discovered_set [d]  run_all.sh's members in dir [d]
#                                     (default: classification_infra_dir):
#                                     regular files ([ -f ], symlinks
#                                     followed) matching test_*.sh, minus
#                                     test_helpers.sh, LC_ALL=C sorted.
#   classification_unclassified <d>  `<name>\t<reason>` for every member of
#                                     <d> without exactly one valid pragma
#                                     line, in discovered order (empty = all
#                                     classified).
#   classification_bucket <b> <d>    the members of <d> whose one valid
#                                     pragma names bucket <b>, in discovered
#                                     order.
#   classification_member_bucket <f>  the one valid bucket of file <f>, or
#                                     nothing when it has no pragma.
#   classification_stamp_bucket <b> <f>  inserts `# run-all-bucket: <b>` as
#                                     line 2 after a `#!` line, else line 1.
#   classification_pragma_remedy     one line telling an author how to
#                                     classify a member: the canonical pragma,
#                                     where it goes, and the bucket enum. The
#                                     runner's refusal and the validator print
#                                     it, so neither spells the grammar.
#
# The [d] of classification_discovered_set is optional; the <d> of every
# pragma accessor is REQUIRED, so no call classifies a fixture dir against the
# real tree's members. Fail closed: a missing or non-directory <d>, a
# classification_member_bucket <f> that is no regular file, or a bucket
# outside the enum, is rc 64 with nothing on stdout; an unclassified
# member is in no bucket, and classification_bucket names it on stderr and
# returns rc 1 after printing the classified members, so no caller can read a
# partial partition as a complete one. classification_member_bucket names a
# file whose pragma is unknown or repeated on stderr and returns rc 1, so no
# caller takes it for a file that declares none.

# Source guard — prevent double-sourcing.
if [ "${_REIFY_RUN_ALL_CLASSIFICATION_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_RUN_ALL_CLASSIFICATION_LIB_SOURCED=1

_RUN_ALL_CLASSIFICATION_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# classification_all_buckets — the single source of truth for the 3-valued
# bucket enum.
classification_all_buckets() {
    printf '%s\n' pool intra-run-serial host-exclusive
}

# classification_infra_dir — the default infra directory (this library's own
# directory, the same directory run_all.sh lives in).
classification_infra_dir() {
    printf '%s\n' "$_RUN_ALL_CLASSIFICATION_LIB_DIR"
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

# _classification_scan_files <operand>... — ONE awk pass over the first
# _CLASSIFICATION_PRAGMA_WINDOW lines of each operand. Prints
# `<name>\t<status>\t<value>` per operand, in order, <name> without its
# leading ./: status ok | missing | unknown | duplicate, value the trimmed
# pragma value (the first one for a duplicate, empty when missing). The caller
# gives each operand as /<path> or ./<path>, so awk never reads it as a
# var=value assignment.
_classification_scan_files() {
    local _buckets
    _buckets="$(classification_all_buckets | tr '\n' ' ')"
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
    ' "$@"
}

# _classification_scan <dir> — _classification_scan_files over every
# classification_discovered_set member of <dir>, in discovered order. The
# caller validates <dir>.
_classification_scan() {
    local _dir="$1" _names=()
    mapfile -t _names < <(classification_discovered_set "$_dir")
    [ "${#_names[@]}" -gt 0 ] || return 0
    # cd so each operand is ./<name>, whatever the directory is called.
    (
        cd "$_dir" || exit 1
        _classification_scan_files "${_names[@]/#/./}"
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

# classification_pragma_remedy — print, as one line, what an unclassified
# member's author must add: the canonical pragma, the window it must sit in,
# its canonical line (the one classification_stamp_bucket writes) and the
# bucket enum. tests/infra/run_all.sh's refusal and
# scripts/check-infra-classification-manifest.sh print it after the reason
# classification_unclassified gave, so the key and window are spelled only in
# this lib.
classification_pragma_remedy() {
    local _buckets
    _buckets="$(classification_all_buckets | tr '\n' ' ')"
    _buckets="${_buckets% }"
    printf 'declare the bucket with exactly one \047# %s <bucket>\047 line in the first %d lines, canonically line 2 after the shebang (bucket: %s; tests/infra/README.md "Member header")\n' \
        "$_CLASSIFICATION_PRAGMA_KEY" "$_CLASSIFICATION_PRAGMA_WINDOW" "${_buckets// / | }"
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

# classification_member_bucket <file> — print the bucket <file>'s one valid
# pragma names, and nothing, still rc 0, when it has no pragma. Any regular file
# will do, not only a discovered member. rc 1, naming the file on stderr, when
# its pragma is unknown or repeated; rc 64 for a path that is no regular file.
# Both print nothing on stdout.
classification_member_bucket() {
    local _operand="${1:-}" _scan _name _status _value
    if [ ! -f "$_operand" ]; then
        echo "classification_member_bucket: '$_operand' is not a regular file" >&2
        return 64
    fi
    case "$_operand" in
        /*) ;;
        *) _operand="./$_operand" ;;
    esac
    _scan="$(_classification_scan_files "$_operand")" || return 1
    IFS=$'\t' read -r _name _status _value <<< "$_scan"
    case "$_status" in
        ok) printf '%s\n' "$_value" ;;
        missing) ;;
        *)
            echo "classification_member_bucket: $_name has no valid bucket pragma ($_status)" >&2
            return 1
            ;;
    esac
}

# classification_stamp_bucket <bucket> <file> — the pragma line's one writer.
# Inserts `# run-all-bucket: <bucket>` as line 2 after a `#!` line, else as
# line 1, leaving every other byte as it was (mode and inode kept). rc 64 on
# a bad argument or a bucket outside classification_all_buckets; rc 1, naming
# the file, when it is not a regular file or already has a pragma line in its
# window. Writes nothing on refusal.
#
# The new text is built in a temp file first and copied over the member only
# when it was built whole; the temp file is removed on every path. The copy
# rewrites the member in place rather than renaming the temp over it, so a
# symlinked member (discovery follows symlinks) stays a symlink and the
# inode is kept; the cost is that a stamp killed mid-copy leaves the member
# truncated, which `git diff` shows.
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
    local _rc=0
    if [[ "$_first" == '#!'* ]]; then
        {
            head -n 1 -- "$_file" &&
                # A shebang-only file with no newline gets one before the pragma.
                { [ "$(head -n 1 -- "$_file" | wc -l)" -eq 1 ] || printf '\n'; } &&
                printf '%s\n' "$_line" &&
                tail -n +2 -- "$_file"
        } > "$_tmp" || _rc=$?
    else
        { printf '%s\n' "$_line" && cat -- "$_file"; } > "$_tmp" || _rc=$?
    fi
    if [ "$_rc" -eq 0 ]; then
        cat -- "$_tmp" > "$_file" || _rc=$?
    fi
    rm -f -- "$_tmp"
    if [ "$_rc" -ne 0 ]; then
        echo "classification_stamp_bucket: could not stamp $_file (rc $_rc)" >&2
        return 1
    fi
}
