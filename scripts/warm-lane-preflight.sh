#!/usr/bin/env bash
# scripts/warm-lane-preflight.sh — Fail-closed preflight guard for the warm-lane
# CoW pool. Mirrors scripts/check-manifold-deps.sh: fast, filesystem-only checks,
# exit 0 on all-pass / non-zero with an actionable hint() naming the remediation.
#
# Usage:
#   scripts/warm-lane-preflight.sh [--mount DIR] [--base-dir DIR] [--invocation FP]
#
# Options (env defaults shown):
#   --mount DIR         Warm-lane mount point  (env: REIFY_WARM_LANE_MOUNT)
#   --base-dir DIR      Base directory to check (env: REIFY_WARM_LANE_BASE;
#                       default: <mount>/base/target)
#   --invocation FP     Expected invocation fingerprint (env: REIFY_WARM_LANE_INVOCATION;
#                       default: '' — empty stamp is acceptable)
#   -h, --help          Print this message and exit.
#   env REIFY_WARM_LANE_WORKTREES  Worktrees dir Check 6 scans (default:
#                       <mount>/worktrees). The retired REIFY_LANE_LEAK_WORKTREES
#                       exits 2 (task 8635).
#
# Checks (in order):
#   1. Volume mounted   (mountpoint -q <mount>)
#   2. Reflink-capable  (cp --reflink=always probe inside the mount)
#   3. Base present     (<base_dir> exists and is non-empty)
#   4. Invocation match (INVOCATION= of the build-config stamp == expected)
#   5. RUSTFLAGS match  (RUSTFLAGS= of the build-config stamp == ${RUSTFLAGS:-})
#
# On any failure: non-zero exit + actionable stderr naming the remediation script.
# Sidecar stamp convention: Checks 4/5 read ONE build-config stamp,
# <resolved base>.buildconfig, where <resolved base> is `readlink -f <base_dir>`
# (the concrete <base>.gen.<N> a symlinked base points at). It is a sibling of
# that gen (NOT inside it), written by refresh-warm-base.sh before the swap. An
# absent stamp fails Check 4 ("no build-config stamp"); a legacy
# <base_dir>.rustflags/.invocation pair is never read.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# The worktrees-dir input contract (env defaulting, the retired alias names)
# shared with the other warm-lane scripts (task 8635). Here --mount and
# REIFY_WARM_LANE_MOUNT keep their XFS-mount meaning; only Check 6's scan dir
# is a worktrees dir.
# shellcheck source=scripts/lib_warm_lane_worktrees.sh
source "$SCRIPT_DIR/lib_warm_lane_worktrees.sh"

# The status-oracle consumer contract (raw read, terminal bucket, task/NNNN
# parse) that Check 6 reads its oracle through.
# shellcheck source=scripts/lib_task_status.sh
source "$SCRIPT_DIR/lib_task_status.sh"

# ── log helpers (all write to stderr) ─────────────────────────────────────────
info()  { printf '\033[1;34m[info]\033[0m  %s\n' "$*" >&2; }
ok()    { printf '\033[1;32m[ok]\033[0m    %s\n' "$*" >&2; }
err()   { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; }

hint()  { err "Run:  $*"; }

# ── usage ──────────────────────────────────────────────────────────────────────
_usage() {
    cat >&2 <<EOF
Usage: $(basename "$0") [--mount DIR] [--base-dir DIR] [--invocation FP]

  Fail-closed preflight guard for the warm-lane CoW pool.
  Runs 5 fast filesystem checks; exits 0 on all-pass, non-zero with an
  actionable message on any failure.

  Options:
    --mount DIR       Warm-lane mount point (default: \$REIFY_WARM_LANE_MOUNT)
    --base-dir DIR    Base directory (default: \$REIFY_WARM_LANE_BASE or <mount>/base/target)
    --invocation FP   Expected invocation fingerprint (default: \$REIFY_WARM_LANE_INVOCATION)
    -h, --help        Print this message and exit.
  Env:
    REIFY_WARM_LANE_WORKTREES  Worktrees dir Check 6 scans (default: <mount>/worktrees).
                               The retired REIFY_LANE_LEAK_WORKTREES exits 2.

  Checks:
    1. Volume mounted     (mountpoint -q <mount>)
    2. Reflink-capable    (cp --reflink=always probe)
    3. Base present       (<base_dir> exists and is non-empty)
    4. Invocation match   (INVOCATION= of the build-config stamp == expected)
    5. RUSTFLAGS match    (RUSTFLAGS= of the build-config stamp == \${RUSTFLAGS:-})
  The build-config stamp is <resolved base>.buildconfig (readlink -f <base_dir>),
  written by refresh-warm-base.sh before the swap; its absence fails Check 4.
EOF
}

# ── arg parsing ────────────────────────────────────────────────────────────────
MOUNT="${REIFY_WARM_LANE_MOUNT:-}"
BASE_DIR="${REIFY_WARM_LANE_BASE:-}"
INVOCATION="${REIFY_WARM_LANE_INVOCATION:-}"

while [ $# -gt 0 ]; do
    case "$1" in
        -h|--help)
            _usage; exit 0 ;;
        --mount)
            [ $# -ge 2 ] || { err "--mount requires a value"; exit 2; }
            MOUNT="$2"; shift 2 ;;
        --base-dir)
            [ $# -ge 2 ] || { err "--base-dir requires a value"; exit 2; }
            BASE_DIR="$2"; shift 2 ;;
        --invocation)
            [ $# -ge 2 ] || { err "--invocation requires a value"; exit 2; }
            INVOCATION="$2"; shift 2 ;;
        *)
            err "Unknown flag: $1"
            err "Run '$(basename "$0") --help' for usage."
            exit 2 ;;
    esac
done

# A retired alias name is refused before anything else — before the missing-mount
# check and before Check 1 — so nothing (not even Check 2's probe dir) is created.
warm_lane_worktrees_refuse_retired || exit 2

# Resolve defaults
if [ -z "$MOUNT" ]; then
    err "Warm-lane mount not specified. Set REIFY_WARM_LANE_MOUNT or pass --mount DIR."
    err "Run '$(basename "$0") --help' for usage."
    exit 2
fi
if [ -z "$BASE_DIR" ]; then
    BASE_DIR="$MOUNT/base/target"
fi

info "warm-lane-preflight.sh: mount=$MOUNT  base=$BASE_DIR"

# ── Check 1: volume mounted ────────────────────────────────────────────────────
info "Check 1: volume mounted at $MOUNT ..."
if ! mountpoint -q "$MOUNT"; then
    err "Warm-lane volume is not mounted at $MOUNT."
    err "The warm-lane CoW pool must be provisioned and mounted before use."
    hint "scripts/provision-warm-lane-fs.sh --mount $MOUNT"
    exit 1
fi
ok "Check 1: volume mounted."

# ── Check 2: reflink-capable ───────────────────────────────────────────────────
info "Check 2: reflink probe inside $MOUNT ..."
_probe_dir="$MOUNT/.preflight-probe-$$"
mkdir -p "$_probe_dir"
printf 'probe' > "$_probe_dir/src"
if ! cp --reflink=always "$_probe_dir/src" "$_probe_dir/dst" 2>/dev/null; then
    rm -rf "$_probe_dir" 2>/dev/null || true
    err "Reflink probe FAILED at $MOUNT — the filesystem does not support reflinks."
    err "Refusing to use a non-reflink mount (invariant P2 — no silent cold-copy fallback)."
    hint "scripts/provision-warm-lane-fs.sh --mount $MOUNT"
    exit 1
fi
rm -rf "$_probe_dir" 2>/dev/null || true
ok "Check 2: reflink-capable."

# ── Check 3: base present and non-empty ────────────────────────────────────────
info "Check 3: base present and non-empty at $BASE_DIR ..."
if [ ! -d "$BASE_DIR" ] || [ -z "$(ls -A "$BASE_DIR" 2>/dev/null)" ]; then
    err "Warm-lane base is missing or empty: $BASE_DIR"
    err "The base must be seeded before pooled verifies can use it."
    hint "scripts/refresh-warm-base.sh <advancing_target_dir> $BASE_DIR"
    exit 1
fi
ok "Check 3: base present."

# ── Checks 4/5 read the live gen's build-config stamp ──────────────────────────
# refresh-warm-base.sh writes ONE stamp per gen, <base>.gen.<N>.buildconfig,
# before the swap: a RUSTFLAGS= and an INVOCATION= line. Resolve <base_dir>
# first: a gen symlink resolves to its concrete .gen.N, a real dir to itself,
# so the stamp read is the one of the gen a seed would clone right now.
_base_gen="$(readlink -f "$BASE_DIR")"
_stamp="${_base_gen}.buildconfig"

# _stamp_value <KEY>: print the rest of the first `KEY=` line of $_stamp;
# return 1 when there is no such line. No pipeline, so pipefail cannot bite.
_stamp_value() {
    local line
    line="$(grep -m1 -- "^$1=" "$_stamp" 2>/dev/null)" || return 1
    printf '%s\n' "${line#"$1"=}"
}

_refresh_hint() {
    hint "scripts/refresh-warm-base.sh <advancing_target_dir> $BASE_DIR --landed-commit <sha>"
    err "  (refresh-warm-base.sh writes the build-config stamp for every gen it promotes.)"
}

# ── Check 4: invocation stamp match ───────────────────────────────────────────
info "Check 4: invocation match against the build-config stamp $_stamp ..."
if [ ! -f "$_stamp" ]; then
    err "no build-config stamp: $_stamp is absent."
    err "  Base gen: $_base_gen (resolved from $BASE_DIR)"
    err "  Expected invocation: '$INVOCATION'"
    err "The base predates the stamp, or was not promoted by refresh-warm-base.sh."
    _refresh_hint
    exit 1
fi
if ! _actual_inv="$(_stamp_value INVOCATION)"; then
    err "Build-config stamp has no INVOCATION= line: $_stamp"
    err "  Expected invocation: '$INVOCATION'"
    _refresh_hint
    exit 1
fi
if [ "$_actual_inv" != "$INVOCATION" ]; then
    err "Invocation mismatch: base was built with '$_actual_inv', expected '$INVOCATION'."
    err "  Build-config stamp: $_stamp"
    err "A mismatched invocation means the base may contain a different build configuration."
    _refresh_hint
    exit 1
fi
ok "Check 4: invocation match."

# ── Check 5: RUSTFLAGS stamp match ────────────────────────────────────────────
info "Check 5: RUSTFLAGS match against the build-config stamp $_stamp ..."
_expected_rf="${RUSTFLAGS:-}"
if ! _actual_rf="$(_stamp_value RUSTFLAGS)"; then
    err "Build-config stamp has no RUSTFLAGS= line: $_stamp"
    err "  Expected RUSTFLAGS: '$_expected_rf'"
    err "Using the base with a different RUSTFLAGS risks a cold rebuild of all crates."
    _refresh_hint
    exit 1
fi
if [ "$_actual_rf" != "$_expected_rf" ]; then
    err "RUSTFLAGS mismatch: base was built with RUSTFLAGS='$_actual_rf',"
    err "  but the current environment has RUSTFLAGS='$_expected_rf'."
    err "  Build-config stamp: $_stamp"
    err "Using the base with a different RUSTFLAGS risks a cold rebuild of all crates (D4)."
    _refresh_hint
    exit 1
fi
ok "Check 5: RUSTFLAGS match."

ok "warm-lane-preflight: all checks passed."

# ── Check 6 (advisory, opt-in): terminal-task lane-leak detector ───────────────
# Enable by setting REIFY_LANE_LEAK_STATUS_CMD to a command that accepts a task
# id ($1) and prints its status (e.g. "done", "cancelled", "pending") to stdout.
# How its answer is read, and which answers are terminal: the contract in
# scripts/lib_task_status.sh.
# REIFY_WARM_LANE_WORKTREES overrides the default scan directory
# (<mount>/worktrees, where MOUNT is this script's own resolved XFS mount); the
# retired REIFY_LANE_LEAK_WORKTREES was refused (exit 2) right after parsing.
# This check is ADVISORY ONLY — it never exits non-zero.
_leak_worktrees="$(warm_lane_worktrees_resolve "${REIFY_WARM_LANE_WORKTREES:-}" "$MOUNT")"
_leak_status_cmd="${REIFY_LANE_LEAK_STATUS_CMD:-}"

if [ -n "$_leak_status_cmd" ] && [ -d "$_leak_worktrees" ]; then
    info "Check 6 (advisory): scanning $_leak_worktrees for terminal-task lane leaks ..."
    _leak_count=0
    _leak_table=""
    for _lane in "$_leak_worktrees"/_lane-*; do
        [ -d "$_lane" ] || continue
        # Guard: non-zero exit from symbolic-ref (detached HEAD, non-git dir) → skip.
        _br="$(git -C "$_lane" symbolic-ref --short HEAD 2>/dev/null || true)"
        # Guard: only a task/NNNN branch with a purely numeric id is checked.
        _tid="$(task_branch_id "$_br")"
        [ -n "$_tid" ] || continue
        _st="$(task_status_raw "$_leak_status_cmd" "$_tid")"
        if [ "$(task_status_bucket "$_st")" = terminal ]; then
            _leak_count=$((_leak_count + 1))
            _leak_table="${_leak_table}$(printf '  %-12s -> task %-6s status=%s' \
                "$(basename "$_lane")" "$_tid" "$_st")"$'\n'
        fi
    done
    if [ "$_leak_count" -gt 0 ]; then
        err "Check 6 (advisory): LANE LEAK detected — $_leak_count lane(s) checked out on a terminal task branch."
        printf '%s' "$_leak_table" >&2
        err "Check 6 (advisory): Release these lanes in the orchestrator pool to reclaim them."
    else
        ok "Check 6 (advisory): no terminal-task lane leaks detected."
    fi
else
    info "Check 6 (advisory): skipped (set REIFY_LANE_LEAK_STATUS_CMD to enable lane-leak detection)."
fi
