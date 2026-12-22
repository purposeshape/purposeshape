#!/usr/bin/env bash
# scripts/warm-lane-gc.sh — Task-side GC for the warm-lane CoW pool.
# Reclaims divergent FREE lanes (reset via the seed, scripts/seed-warm-lane.sh) and removes
# orphan cold worktrees; respects inv.preserve (dirty/unlanded/live-consumer).
#
# Part of PRD docs/prds/warm-lane-pool-space-safety.md §8.4, §10 (GC trigger backstop).
# Consumer: dark-factory's per-acquire reclaim (git_ops.py _run_warm_lane_gc_reclaim),
# which invokes reclaim on the disk-pressure path.
#
# Usage:
#   scripts/warm-lane-gc.sh reclaim \
#       --mount WORKTREE_BASE \
#       [--worktrees-dir DIR] \
#       [--base-target SYMLINK] \
#       [--main-ref REF] \
#       [--lane-glob GLOB] \
#       [--protect-glob GLOB] \
#       [--seed-script PATH] \
#       [--disk-pressure]
#
#   OR (legacy / explicit form):
#   scripts/warm-lane-gc.sh reclaim \
#       --worktrees-dir DIR \
#       --base-target SYMLINK \
#       [...]
#
# Subcommands:
#   reclaim   Scan worktrees-dir; reset reclaimable lanes via the seed (scripts/seed-warm-lane.sh);
#             remove reclaimable orphan worktrees; preserve dirty/unlanded/live lanes.
#
# Options:
#   --mount WORKTREE_BASE  Warm-lane WORKTREES base dir — the same value dark-factory
#                          passes as str(self.worktree_base) to BOTH warm-lane scripts
#                          (git_ops.py _run_warm_lane_gc_reclaim line 1401 and
#                          _run_warm_lane_disk_guard line 1364).  This is the WORKTREES
#                          DIR (/home/leo/src/warm-lanes/worktrees), NOT the XFS mount
#                          point (/home/leo/src/warm-lanes).
#                          Derives: WORKTREES_DIR=<--mount value> (lanes live
#                                   directly under it),
#                                   BASE_TARGET=$(dirname <--mount value>)/base/target
#                                   (the XFS-sibling base dir, one level up from
#                                   the worktrees-dir).
#                          The two scripts consume the shared value differently:
#                            warm-lane-disk-guard.sh: df's a path on the XFS volume
#                              (any path on the volume suffices for disk-space checks).
#                            warm-lane-gc.sh (this script): treats it as the
#                              worktrees-dir and derives BASE_TARGET from its PARENT.
#                          The worktrees-dir satisfies both because it is simultaneously
#                          on the XFS volume AND the directory that holds the lanes.
#                          Explicit --worktrees-dir / --base-target override the derived
#                          defaults, so all existing callers that pass both explicit
#                          flags are unchanged.
#                          Default: $REIFY_WARM_LANE_WORKTREES, else
#                          $REIFY_WARM_LANE_MOUNT/worktrees (task 8635).
#                          DESTRUCTIVE AMBIENT DEFAULT: with REIFY_WARM_LANE_WORKTREES
#                          or REIFY_WARM_LANE_MOUNT exported (provision instructs the
#                          latter), `reclaim` without --mount reclaims that live pool
#                          instead of exiting 2. The env default never fills HALF of
#                          the explicit pair: an explicit --worktrees-dir or
#                          --base-target flag switches it off, so naming one of
#                          them without the other (and without a --mount flag)
#                          still exits 2.
#   --worktrees-dir DIR    Directory holding lane/worktree entries.
#                          Required unless --mount (or its env default) is given.
#   --base-target SYMLINK  Symlink at <base>/target → <base>/target.gen.N.
#                          Required unless --mount (or its env default) is given.
#                          Resolved to its concrete .gen.N dir per lane,
#                          immediately before each reseed.
#   --main-ref REF         Git ref for "main" branch (default: main).
#   --lane-glob GLOB       Glob matching pool-lane entries (default: _lane-*,_spec-*).
#                          Matched entries are reset via the seed, not removed.
#   --protect-glob GLOB    Glob matching entries to never touch (default:
#                          _merge-*,_mainprobe-*,_mainsweep-*,_solo-*,
#                          _substrate-gate-*,_offline-deep,_iact-*). Matched
#                          entries are skipped entirely. This is the full set
#                          of orchestrator-managed non-pool worktree kinds
#                          dark-factory mints directly under the warm-lane
#                          mount (git_ops.py ephemeral_worktree /
#                          PROTECTED_PREFIXES); none of them may ever be
#                          orphan-removed by Pass 2 — e.g. _mainprobe-*/
#                          _mainsweep-* must survive while a background
#                          integrity sweep is live (task 5221).
#   --extra-protect-glob GLOB
#                          Additive protect glob (opt-in): ADDS to (never
#                          replaces) the --protect-glob set above, comma-joined,
#                          so a caller can protect extra entries WITHOUT
#                          restating the default list (avoids a G7
#                          lockstep-duplication hit). Matched entries are
#                          skipped entirely (Pass 1 reset AND Pass 2 remove) and
#                          counted as preserved, exactly like --protect-glob.
#                          An EXPLICIT-PIN escape hatch: the caller names the
#                          entries. It is NOT the liveness guard — a live
#                          process reference is detected by the script itself,
#                          per entry, in both passes (task 5572), so no caller
#                          needs to compute or pass one. Default:
#                          REIFY_WARM_LANE_GC_EXTRA_PROTECT_GLOB (any non-empty
#                          value = on). Off by default.
#   --seed-script PATH     Path to the seed primitive (default: sibling seed-warm-lane.sh).
#                          Overridable for hermetic testing.
#   --disk-pressure        Fast-path: reclaim a lane by `rm -rf <lane>/target`
#                          instead of the seed's reflink reseed from the base — no
#                          transient 2×-space requirement. Valid because
#                          acquire_lane always re-seeds from base (D10 §9.5).
#                          Applies to every flock-free lane in Pass 1
#                          (always-reclaim); counted as `reset` in the
#                          summary. Default: REIFY_WARM_LANE_GC_DISK_PRESSURE
#                          (any non-empty value = on). Off by default.
#   -h, --help             Print this message and exit.
#
# Exit codes:
#   0  — Completed sweep (best-effort; per-candidate failures warn + continue).
#   1  — Runtime error: could not resolve required argument (e.g. base-target symlink).
#   2  — Usage/WIRING error: unknown flag, missing subcommand, missing required
#        option, a retired worktrees env name set (REIFY_WARM_LANE_GC_MOUNT,
#        REIFY_WARM_LANE_GC_WORKTREES_DIR, REIFY_WARM_LANE_GC_SWEEP_MOUNT,
#        REIFY_LANE_LEAK_WORKTREES), or a missing sibling library
#        (scripts/lib_live_refs.sh, scripts/lib_lane_seed.sh,
#        scripts/lib_lane_lock.sh or scripts/lib_warm_lane_worktrees.sh). The
#        library case is a wiring error, not a runtime one: nothing about the
#        invocation could have avoided it and no retry will fix it — the
#        deployment is incomplete. Same class as an unknown flag, hence 2.
#
# Env knobs (all overridable by flags):
#   REIFY_WARM_LANE_WORKTREES           — default --mount (the worktrees dir;
#                                         else $REIFY_WARM_LANE_MOUNT/worktrees).
#                                         The retired REIFY_WARM_LANE_GC_MOUNT /
#                                         REIFY_WARM_LANE_GC_WORKTREES_DIR exit 2.
#   REIFY_WARM_LANE_GC_BASE_TARGET      — default --base-target
#   REIFY_WARM_LANE_GC_MAIN_REF         — default --main-ref (default: main)
#   REIFY_WARM_LANE_GC_LANE_GLOB        — default --lane-glob
#   REIFY_WARM_LANE_GC_PROTECT_GLOB     — default --protect-glob
#   REIFY_WARM_LANE_GC_EXTRA_PROTECT_GLOB — default --extra-protect-glob (any
#                                         non-empty value = on); off by default
#   REIFY_WARM_LANE_GC_SEED_SCRIPT      — default --seed-script
#   REIFY_WARM_LANE_GC_DISK_PRESSURE    — default --disk-pressure (any non-empty
#                                         value = on); off by default
#
# Design notes:
#   - --mount is the dark-factory consumer interface.  Dark-factory passes the same
#     value (str(self.worktree_base)) to both warm-lane scripts; this script and
#     warm-lane-disk-guard.sh consume it differently:
#       THIS script (gc.sh): --mount = the WORKTREES DIR.  The value is assigned to
#         WORKTREES_DIR directly, and BASE_TARGET is derived from its PARENT:
#           WORKTREES_DIR  = <--mount value>
#           BASE_TARGET    = $(dirname <--mount value>)/base/target
#         On the real host: --mount = /home/leo/src/warm-lanes/worktrees, so
#           WORKTREES_DIR = /home/leo/src/warm-lanes/worktrees
#           BASE_TARGET   = /home/leo/src/warm-lanes/base/target
#       warm-lane-disk-guard.sh: --mount = any path on the XFS volume; it is passed
#         to df for disk-space checks, so the worktrees-dir works equally well.
#     The worktrees-dir satisfies both contracts because it is simultaneously ON the
#     XFS volume (so disk-guard's df finds the right filesystem) AND the directory
#     that holds the lanes (so gc.sh's WORKTREES_DIR assignment is correct).
#     Explicit --worktrees-dir / --base-target override the derived values, so the
#     hermetic test harness continues to use arbitrary temp paths without change.
#   - Reclaimability is computed purely from filesystem + git + flock; dark-factory
#     FREE/ASSIGNED state is NOT consulted. "FREE/idle" ≈ no live consumer holding
#     the lane flock (mirroring refresh-warm-base.sh reader-refcount GC).
#   - inv.preserve shared predicate (_is_reclaimable): skip on dirty tracked changes
#     (git status --porcelain), unlanded ahead-of-main (merge-base --is-ancestor),
#     or live consumer (flock -n -x <dir>.lock fails).
#     A fourth preserve reason sits OUTSIDE that predicate, in the per-entry
#     gate both passes share (_with_entry_gate: lock → precheck → live-ref →
#     act): a live PROCESS REFERENCE at or under the entry (cwd / open fd /
#     mmap; live_ref_present, task 5572). It is checked per entry immediately
#     before the reset (Pass 1) or the remove (Pass 2), under the lane lock the
#     gate holds, and AFTER the precheck — _is_reclaimable in Pass 2 (cheapest
#     decisive predicate first — see the live-reference gate note below). Its
#     share of the preserved count is reported separately as preserved_live_ref=.
#   - Always-reclaim (Pass 1 only, task 5326): a FREE pool lane whose
#     live-consumer flock is free is reclaimed REGARDLESS of dirty tracked
#     changes, ahead-of-main tip, or backing-task status. acquire_lane ALWAYS
#     re-seeds from base (§9.5), so a FREE lane's divergent target/ is never
#     reused; committed work lives on the durable refs/heads/task/NNNN ref and
#     is never moved, and the reset REPLACES only target/ — its SOLE effect on
#     the lane's source tree is an mtime re-stamp, never a content change and
#     never a deletion (sizing-lifecycle T1; pinned by
#     tests/infra/test_seed_warm_lane.sh Block X).
#     The re-stamp is the seed's own. Its `mtime normalization (D5)` block
#     bulk-stamps $LANE_DIR with `find ... -exec touch -h -d 2020-01-01`, then
#     touches the delta to now (`_touch_explicit_delta`, `_touch_git_delta`).
#     `_relink_env_path_tests` also touches the env!()-baked tests/ and
#     benches/ *.rs files to now.
#     The `git clean -xfd -e target` that the seed's comments name (the header's
#     `--reset-in-place:` mtime line, `_usage`'s S2 trash-sidecar entry, and the
#     `WHY THE SIBLING PATH` rationale in its mode-split block) is
#     DARK-FACTORY's acquire-step operation acting on the lane from
#     outside; the seed runs none of git clean/checkout/reset/restore/rm/stash,
#     and every rm/mv it performs is scoped to $LANE_TARGET or the pool-level
#     trash sibling (measured, task 7227 / esc-7227-3).
#     Preserving a flock-free lane's target/ thus yields zero warm-cache value
#     and only accretes disk. Pass 1 has exactly TWO preserve gates, checked in
#     this order: (1) the live-consumer flock (inv.2), and (2) a live PROCESS
#     REFERENCE at or under the lane dir (cwd / open fd / mmap — task 5572).
#     This subsumes the former Tier-3 terminal-task reclaim
#     (task 5167): the rebase-orphan ahead-of-main lane it targeted is now
#     reclaimed by the general rule. Pass 2 keeps the clean+landed
#     _is_reclaimable rule.
#   - Live-reference gate (task 5572, both passes): the inv.2 flock is held only
#     across the ACQUIRE reseed, NOT across the consumer's long cargo verify
#     build, so during that build the flock is FREE and always-reclaim would wipe
#     <lane>/target out from under a live build (esc-5334-6; earlier instance
#     esc-5375-1). The check lives HERE, in the primitive, rather than in a
#     wrapper, because there are TWO entry points and only one of them ever
#     passed --extra-protect-glob: warm-lane-gc-sweep.sh (the periodic sweep, a systemd backstop)
#     did; dark-factory's per-acquire reclaim (git_ops.py _run_warm_lane_gc_reclaim) invokes
#     `warm-lane-gc.sh reclaim --mount <base>` and never has. Every caller now
#     inherits the guard with no dark-factory change. It runs PER ENTRY, in
#     _with_entry_gate, immediately before that entry's reset or remove and
#     under the lane lock the gate holds — not as an up-front snapshot, which
#     would leave an entry that goes live mid-traversal unprotected across a
#     25-40 minute pass. Over-preserving is safe and TEMPORARY: a lingering
#     reference costs one extra sweep.
#   - COST REVERSAL, stated explicitly (task 5572 review). Moving from ONE batch
#     /proc scan to a PER-ENTRY scan is O(entries × /proc), and the sweep comment
#     this replaced called a per-entry scan "too costly for the hot path". That
#     claim is hereby SUPERSEDED, not silently contradicted — with measurements:
#       * one live_ref_present call ......... ~1.9s  (find+awk over /proc ~1.5s
#                                                     + grep over /proc/*/maps
#                                                     ~0.38s), on 1159 live
#                                                     processes / 11527 fd+cwd
#                                                     symlinks
#       * a 93-entry pool, Pass 1 + Pass 2 ... ~2-3 min of added wall clock
#     measured 2026-07-28 on the live host. This lands on dark-factory's per-acquire reclaim
#     admission path (git_ops.py _run_warm_lane_gc_reclaim), which imposes NO
#     timeout, against a reclaim pass that already runs 25-40 minutes.
#     Accepted, because the alternatives are worse:
#       * a batch scan is what created the TOCTOU this gate exists to close;
#       * "only flock-FREE entries pay the walk" is TRUE but nearly vacuous — in
#         a pool at rest almost every lane is flock-free, so budget for the full
#         entries × 1.9s, not for a fraction of it;
#       * awk's early exit only fires once EVERY candidate is found, so the
#         common case (free entry, about to be reclaimed) always pays the full
#         walk — and that is exactly the verdict that must be fresh.
#     What IS bought back, cheaply: live_ref_present short-circuits after the
#     cwd/fd pass (~1.5s instead of ~1.9s for a live entry), and Pass 2 runs the
#     ~18ms _is_reclaimable git pair BEFORE the walk so only an orphan that would
#     actually be removed pays it. An up-front batch classification used only to
#     pre-mark live entries was CONSIDERED and rejected: it costs one extra full
#     scan and only breaks even once ≥2 entries are live at pass start, which a
#     pool at rest never is.
#   - Seed reuse: the base symlink is resolved to its concrete gen PER LANE, and
#     flock -s is held on that gen during that lane's seed call (D8 reader-refcount
#     seam; same contract as the acquire path). The gen's <gen>.lock is opened
#     without creating it: refresh-warm-base.sh creates it with the gen and
#     removes it last when it reaps the gen, so a missing lock means the gen is
#     not pinnable. If no gen can be pinned the seed is not invoked and the lane
#     is left cold (reset_cold). Rationale for the per-lane pin and the re-check
#     once locked: test_warm_lane_gc.sh Block T.
#   - Skip-unchanged gate (Pass 1, task 9611): a FREE lane whose seed stamp names
#     the gen the base resolves to now, and whose target/ is unwritten since that
#     seed exited, is skipped rather than reset (lib_lane_seed.sh); off under
#     --disk-pressure. Rationale: docs/prds/warm-lane-pool-space-safety.md §8.4.
#   - Per-entry gate (task 8668): every lane (Pass 1) and orphan (Pass 2) goes
#     through _with_entry_gate — lane lock → precheck → live-ref → act — and
#     yields exactly ONE outcome token, from the _OUTCOME_TOKENS array;
#     _print_reclaim_summary is the single tally that turns the tokens into the
#     summary line below. Pass 1's (precheck, act) pair is chosen once per run
#     from --disk-pressure (see _do_reclaim).
#   - Safety-ranked order: reset lanes first (cheap), then remove orphans (destructive).
#   - Stdout: machine-readable summary line only —
#     `reclaim: reset=N removed=N preserved=N preserved_live_ref=N reset_cold=N skipped_unchanged=N`.
#     New fields are APPENDED so prefix-matching consumers keep working.
#     Stderr: all diagnostics (info/ok/warn/err).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# Shared live-reference /proc scanner (live_ref_present). Fail LOUDLY if it is
# missing: a silently-absent liveness guard is precisely the failure mode task
# 5572 exists to remove. Exit 2 (usage/WIRING), not 1 (runtime) — an incomplete
# deployment, in the same class as an unknown flag; see the exit-code table.
if [ ! -f "$SCRIPT_DIR/lib_live_refs.sh" ]; then
    echo "warm-lane-gc.sh: ERROR — scripts/lib_live_refs.sh not found next to warm-lane-gc.sh" >&2
    exit 2
fi
# shellcheck source=scripts/lib_live_refs.sh
source "$SCRIPT_DIR/lib_live_refs.sh"

# Pass 1's skip-unchanged probe (lane_seed_unchanged); same fail-loud wiring rule.
if [ ! -f "$SCRIPT_DIR/lib_lane_seed.sh" ]; then
    echo "warm-lane-gc.sh: ERROR — scripts/lib_lane_seed.sh not found next to warm-lane-gc.sh" >&2
    exit 2
fi
# shellcheck source=scripts/lib_lane_seed.sh
source "$SCRIPT_DIR/lib_lane_seed.sh"

# Both passes' lane lock (lane_lock_path / lane_lock_acquire / lane_lock_release
# on LANE_LOCK_FD 8), shared with seed-warm-lane.sh and thin-warm-lane.sh; same
# fail-loud wiring rule, sited after the two guards above so a copy missing
# several libs still names lib_live_refs.sh first (A9; A9b pins this one).
if [ ! -f "$SCRIPT_DIR/lib_lane_lock.sh" ]; then
    echo "warm-lane-gc.sh: ERROR — scripts/lib_lane_lock.sh not found next to warm-lane-gc.sh" >&2
    exit 2
fi
# shellcheck source=scripts/lib_lane_lock.sh
source "$SCRIPT_DIR/lib_lane_lock.sh"

# The worktrees-dir input contract (env defaulting, the retired alias names);
# same fail-loud wiring rule, sited after the three guards above so A9/A9b/A10
# keep naming their own lib (A11 pins this one).
if [ ! -f "$SCRIPT_DIR/lib_warm_lane_worktrees.sh" ]; then
    echo "warm-lane-gc.sh: ERROR — scripts/lib_warm_lane_worktrees.sh not found next to warm-lane-gc.sh" >&2
    exit 2
fi
# shellcheck source=scripts/lib_warm_lane_worktrees.sh
source "$SCRIPT_DIR/lib_warm_lane_worktrees.sh"

# ── log helpers (all write to stderr) ─────────────────────────────────────────
info()  { printf '\033[1;34m[info]\033[0m  %s\n' "$*" >&2; }
ok()    { printf '\033[1;32m[ok]\033[0m    %s\n' "$*" >&2; }
warn()  { printf '\033[1;33m[warn]\033[0m  %s\n' "$*" >&2; }
err()   { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; }

# ── usage ──────────────────────────────────────────────────────────────────────
_usage() {
    cat >&2 <<EOF
Usage: $(basename "$0") reclaim --mount WORKTREE_BASE [OPTIONS]
   or: $(basename "$0") reclaim --worktrees-dir DIR --base-target SYMLINK [OPTIONS]

  Task-side GC for the warm-lane CoW pool.
  Reclaims divergent FREE lanes (re-seeds their target/ with seed-warm-lane.sh)
  and removes orphan cold worktrees; respects inv.preserve
  (dirty/unlanded/live-consumer).

  Subcommands:
    reclaim   Scan worktrees-dir; reset reclaimable lanes; remove orphan worktrees.

  Required options (one of):
    --mount WORKTREE_BASE  Worktrees base dir (DF consumer interface); derives
                           --worktrees-dir and --base-target automatically.
                           Default: \$REIFY_WARM_LANE_WORKTREES, else
                           \$REIFY_WARM_LANE_MOUNT/worktrees.
                           DESTRUCTIVE AMBIENT DEFAULT: with REIFY_WARM_LANE_WORKTREES
                           or REIFY_WARM_LANE_MOUNT exported (provision instructs
                           the latter), \`reclaim\` without --mount reclaims that
                           live pool instead of exiting 2.
    --worktrees-dir DIR    Directory holding lane/worktree entries (explicit).
    --base-target SYMLINK  Symlink <base>/target → <base>/target.gen.N (explicit).
    Validation: --mount OR (both --worktrees-dir AND --base-target). Either
    explicit flag switches the env default off, so one of them without the
    other and without --mount exits 2 even with the env exported.

  Optional options:
    --main-ref REF        Git ref for 'main' (default: main).
    --lane-glob GLOB      Glob for pool-lane entries (default: _lane-*,_spec-*).
    --protect-glob GLOB   Glob for protected entries (default:
                          _merge-*,_mainprobe-*,_mainsweep-*,_solo-*,
                          _substrate-gate-*,_offline-deep,_iact-*) — the full
                          set of orchestrator-managed non-pool worktree kinds,
                          which must never be orphan-removed (e.g. ephemeral
                          verify/sweep worktrees while a background integrity
                          sweep is live).
    --extra-protect-glob GLOB
                          Additive protect glob: ADDS to (never replaces) the
                          --protect-glob set, so a caller protects extra entries
                          without restating the default list (default:
                          REIFY_WARM_LANE_GC_EXTRA_PROTECT_GLOB). Off by default.
    --seed-script PATH    Path to the lane seed script (default: sibling seed-warm-lane.sh).
    --disk-pressure       Fast-path: reclaim via \`rm -rf <lane>/target\` instead
                          of re-seeding target/ as a reflink (copy-on-write)
                          clone of the base with seed-warm-lane.sh, which needs
                          free space while old and new coexist (default:
                          REIFY_WARM_LANE_GC_DISK_PRESSURE). Off by default.
    -h, --help            Print this message and exit.

  Exit codes:
    0  — Completed sweep (per-candidate failures warn + continue).
    1  — Runtime error (e.g. base-target symlink unresolvable).
    2  — Usage/wiring error (incl. a retired worktrees env name set:
         REIFY_WARM_LANE_GC_MOUNT, REIFY_WARM_LANE_GC_WORKTREES_DIR,
         REIFY_WARM_LANE_GC_SWEEP_MOUNT, REIFY_LANE_LEAK_WORKTREES; and a
         missing sibling scripts/lib_live_refs.sh, scripts/lib_lane_seed.sh,
         scripts/lib_lane_lock.sh or scripts/lib_warm_lane_worktrees.sh).

  Output:
    stdout: machine-readable summary:
            reclaim: reset=N removed=M preserved=K preserved_live_ref=L reset_cold=C skipped_unchanged=S
            (L is the share of K held back by a live process reference — the
             only preserve reason that can shield an entry indefinitely;
             C is the share of N left COLD because seed-warm-lane.sh REFUSED — its
             uncertified target/ discarded here, or nothing staged to discard —
             or because no base generation could be pinned to seed from;
             PRD docs/prds/warm-lane-pool-cow-seeding.md §9.5 inv.13;
             S counts lanes skipped as unchanged since their last seed on the
             current base generation, disjoint from N and K)
    stderr: all diagnostics.
EOF
}

# ── defaults ───────────────────────────────────────────────────────────────────
# The --mount default is the worktrees dir the env names (task 8635): the
# DESTRUCTIVE AMBIENT DEFAULT the header and --help state. It is held apart from
# a --mount flag (WORKTREES_FROM_MOUNT_FLAG) so that an explicit --worktrees-dir or
# --base-target flag can switch it off: the ambient value never fills HALF of
# the explicit pair (see "apply --mount derivation" below).
WORKTREES_FROM_ENV="$(warm_lane_worktrees_resolve "${REIFY_WARM_LANE_WORKTREES:-}" "${REIFY_WARM_LANE_MOUNT:-}")"
WORKTREES_FROM_MOUNT_FLAG=""
MOUNT_FLAG_GIVEN=""
PAIR_FLAG_GIVEN=""
WORKTREES_DIR=""
BASE_TARGET="${REIFY_WARM_LANE_GC_BASE_TARGET:-}"
MAIN_REF="${REIFY_WARM_LANE_GC_MAIN_REF:-main}"
LANE_GLOB="${REIFY_WARM_LANE_GC_LANE_GLOB:-}"
PROTECT_GLOB="${REIFY_WARM_LANE_GC_PROTECT_GLOB:-}"
# Extra additive protect glob (task 5378): any non-empty value adds to (never
# replaces) the effective protect set; empty/unset = off. Off by default.
EXTRA_PROTECT_GLOB="${REIFY_WARM_LANE_GC_EXTRA_PROTECT_GLOB:-}"
SEED_SCRIPT="${REIFY_WARM_LANE_GC_SEED_SCRIPT:-}"
# Disk-pressure fast-path (task 5167): any non-empty value = on; off by default.
DISK_PRESSURE="${REIFY_WARM_LANE_GC_DISK_PRESSURE:-}"
# Resolve→lock→verify rounds _reseed_lane_pinned makes before giving up on a lane.
# A constant, not a knob: it only has to stop a dangling base from looping.
readonly _BASE_GEN_PIN_ATTEMPTS=3

# ── arg parsing ────────────────────────────────────────────────────────────────
SUBCOMMAND=""

while [ $# -gt 0 ]; do
    case "$1" in
        -h|--help)
            _usage; exit 0 ;;
        --mount)
            [ $# -ge 2 ] || { err "--mount requires a value"; exit 2; }
            WORKTREES_FROM_MOUNT_FLAG="$2"; MOUNT_FLAG_GIVEN=1; shift 2 ;;
        --worktrees-dir)
            [ $# -ge 2 ] || { err "--worktrees-dir requires a value"; exit 2; }
            WORKTREES_DIR="$2"; PAIR_FLAG_GIVEN=1; shift 2 ;;
        --base-target)
            [ $# -ge 2 ] || { err "--base-target requires a value"; exit 2; }
            BASE_TARGET="$2"; PAIR_FLAG_GIVEN=1; shift 2 ;;
        --main-ref)
            [ $# -ge 2 ] || { err "--main-ref requires a value"; exit 2; }
            MAIN_REF="$2"; shift 2 ;;
        --lane-glob)
            [ $# -ge 2 ] || { err "--lane-glob requires a value"; exit 2; }
            LANE_GLOB="$2"; shift 2 ;;
        --protect-glob)
            [ $# -ge 2 ] || { err "--protect-glob requires a value"; exit 2; }
            PROTECT_GLOB="$2"; shift 2 ;;
        --extra-protect-glob)
            [ $# -ge 2 ] || { err "--extra-protect-glob requires a value"; exit 2; }
            EXTRA_PROTECT_GLOB="$2"; shift 2 ;;
        --seed-script)
            [ $# -ge 2 ] || { err "--seed-script requires a value"; exit 2; }
            SEED_SCRIPT="$2"; shift 2 ;;
        --disk-pressure)
            DISK_PRESSURE="1"; shift ;;
        reclaim)
            SUBCOMMAND="reclaim"; shift ;;
        -*)
            err "Unknown flag: $1"
            err "Run '$(basename "$0") --help' for usage."
            exit 2 ;;
        *)
            err "Unknown subcommand: $1"
            err "Run '$(basename "$0") --help' for usage."
            exit 2 ;;
    esac
done

# A retired alias name is refused before the subcommand is validated and before
# anything is reset or removed (--help has already exited 0 inside the loop).
warm_lane_worktrees_refuse_retired || exit 2

# ── validate subcommand ────────────────────────────────────────────────────────
if [ -z "$SUBCOMMAND" ]; then
    err "Missing subcommand. Expected: reclaim"
    err "Run '$(basename "$0") --help' for usage."
    exit 2
fi

# ── apply --mount derivation (before required-options validation) ──────────────
# --mount sets WORKTREES_DIR and BASE_TARGET when not already set by explicit flags.
# Explicit --worktrees-dir / --base-target always override the derived values.
# The AMBIENT default (WORKTREES_FROM_ENV) applies only when neither --worktrees-dir nor
# --base-target was given as a flag: a caller who names one half of the explicit
# pair must name both (exit 2 otherwise), exported env or not. Without this, an
# exported REIFY_WARM_LANE_MOUNT would turn a lone `--base-target X` into
# "reset the live pool's FREE lanes from base X", and a lone `--worktrees-dir D`
# into "seed D from the live pool's base" (task 8635 review).
if [ -n "$MOUNT_FLAG_GIVEN" ]; then
    WORKTREES="$WORKTREES_FROM_MOUNT_FLAG"
elif [ -z "$PAIR_FLAG_GIVEN" ]; then
    WORKTREES="$WORKTREES_FROM_ENV"
else
    WORKTREES=""
fi
if [ -n "$WORKTREES" ]; then
    [ -n "$WORKTREES_DIR" ] || WORKTREES_DIR="$WORKTREES"
    [ -n "$BASE_TARGET"   ] || BASE_TARGET="$(dirname "$WORKTREES")/base/target"
fi

# ── validate required options ──────────────────────────────────────────────────
# Valid: --mount (derives both) OR both --worktrees-dir AND --base-target explicit.
# Invalid: exactly one of --worktrees-dir / --base-target without --mount.
if [ -z "$WORKTREES_DIR" ]; then
    err "Missing required option: --mount WORKTREE_BASE (or REIFY_WARM_LANE_WORKTREES / REIFY_WARM_LANE_MOUNT) or --worktrees-dir DIR"
    err "Run '$(basename "$0") --help' for usage."
    exit 2
fi
if [ -z "$BASE_TARGET" ]; then
    err "Missing required option: --mount WORKTREE_BASE (or REIFY_WARM_LANE_WORKTREES / REIFY_WARM_LANE_MOUNT) or --base-target SYMLINK"
    err "Run '$(basename "$0") --help' for usage."
    exit 2
fi

# ── apply defaults for optional globs and seed-script ─────────────────────────
[ -n "$LANE_GLOB" ]    || LANE_GLOB="_lane-*,_spec-*"
# This list mirrors dark-factory's PROTECTED_PREFIXES worktree-kind inventory
# (git_ops.py) — every orchestrator-managed non-pool worktree kind minted
# directly under the warm-lane mount. Keeping the full set here means Pass 2
# (destructive orphan removal) can only ever target genuine pool lanes
# (_lane-*/_spec-*, handled by Pass 1's reset instead) and genuine cold
# non-underscore orphans (e.g. legacy task-*) — never a live managed worktree
# such as an ephemeral _mainsweep-*/_mainprobe-* verify sweep (task 5221).
# _merge-* MUST stay first/present: it is _merge-verify's ONLY gc protection
# (dark-factory's .merge_verify.lock is a different path gc never inspects),
# so this list only ever grows, never narrows an existing prefix.
[ -n "$PROTECT_GLOB" ] || PROTECT_GLOB="_merge-*,_mainprobe-*,_mainsweep-*,_solo-*,_substrate-gate-*,_offline-deep,_iact-*"
# Extra additive protect glob (task 5378): --extra-protect-glob /
# REIFY_WARM_LANE_GC_EXTRA_PROTECT_GLOB ADDS to (never replaces) the effective
# protect set — comma-joined onto whatever PROTECT_GLOB resolved to above
# (its default OR an explicit --protect-glob). This lets a caller EXPLICITLY PIN
# entries it names itself, WITHOUT restating the default list (avoiding a G7
# lockstep-duplication hit). It is not the liveness guard: a live process
# reference is detected per entry by this script, in both passes (task 5572).
# It flows through the SAME _matches_glob path in the enumeration loop, so a
# matched entry is skipped ENTIRELY in Pass 1 (reset) and Pass 2 (remove) and
# counted as preserved. PROTECT_GLOB is always non-empty here (defaulted just
# above), so the comma-join never yields a leading comma / empty pattern.
if [ -n "$EXTRA_PROTECT_GLOB" ]; then
    PROTECT_GLOB="${PROTECT_GLOB},${EXTRA_PROTECT_GLOB}"
fi
if [ -z "$SEED_SCRIPT" ]; then
    SEED_SCRIPT="$SCRIPT_DIR/seed-warm-lane.sh"
fi

# ── helper: name matches a glob pattern ───────────────────────────────────────
# _matches_glob <value> <comma-separated-globs>
_matches_glob() {
    local value="$1" g
    local -a globs=()
    # Split with read: an unquoted $globs would also pathname-expand each glob
    # against the caller's CWD (tests/infra/test_warm_lane_gc.sh Block U).
    IFS=, read -r -a globs <<< "$2"
    for g in "${globs[@]+"${globs[@]}"}"; do
        # shellcheck disable=SC2254
        case "$value" in
            $g) return 0 ;;
        esac
    done
    return 1
}

# ── helper: is this dir a git worktree? ───────────────────────────────────────
_is_git_worktree() {
    local dir="$1"
    [ -d "$dir" ] || return 1
    git -C "$dir" rev-parse --git-dir >/dev/null 2>&1 || return 1
}

# ── shared reclaimability predicate ───────────────────────────────────────────
# _is_reclaimable <dir>
# Returns 0 (reclaimable) or 1 (preserve) with diagnostic to stderr.
# Note: does NOT acquire the flock — that is the caller's responsibility.
_is_reclaimable() {
    local dir="$1"
    local name
    name="$(basename "$dir")"

    # (a) dirty tracked changes
    local dirty
    # --untracked-files=no excludes '??' lines (untracked artifacts like target/)
    # so only uncommitted changes to TRACKED files are flagged as dirty.
    dirty="$(git -C "$dir" status --porcelain --untracked-files=no 2>/dev/null)" || {
        warn "preserving $name: git status failed — treating as dirty"
        return 1
    }
    if [ -n "$dirty" ]; then
        warn "preserving $name: dirty WIP (uncommitted tracked changes)"
        return 1
    fi

    # (b) unlanded ahead-of-main commits
    if ! git -C "$dir" merge-base --is-ancestor HEAD "$MAIN_REF" 2>/dev/null; then
        warn "preserving $name: unlanded ahead-of-main commits"
        return 1
    fi

    return 0
}

# ── per-lane base-generation pin ───────────────────────────────────────────────
# Print the concrete target.gen.N BASE_TARGET points at right now. The single
# home of the D8 resolve rule: the seed needs the concrete path, because cp -a
# copies a symlink rather than its target.
_resolve_base_gen() { readlink -f "$BASE_TARGET" 2>/dev/null; }

# _reseed_lane_pinned <lane>: reseed <lane> from the gen BASE_TARGET resolves to
# now, under that gen's D8 reader lock (FD 9, scoped to this ( ) body), opened
# read-only so a missing lock is never created (refresh-warm-base.sh creates it
# with the gen). The gen is re-checked once locked; why, and why per lane:
# test_warm_lane_gc.sh Block T.
_reseed_lane_pinned() (
    local lane="$1" gen="" attempt
    for (( attempt = 1; attempt <= _BASE_GEN_PIN_ATTEMPTS; attempt++ )); do
        gen="$(_resolve_base_gen)" || break
        [ -d "$gen" ] || continue
        if { exec 9<"${gen}.lock"; } 2>/dev/null && flock -s 9 && [ -d "$gen" ]; then
            info "pinned base gen $gen for ${lane##*/}"
            "$SEED_SCRIPT" "$gen" "$lane" --fresh-checkout --assume-lane-lock-held
            return
        fi
        exec 9>&-
    done
    err "cannot pin a base generation for ${lane##*/}: $BASE_TARGET resolves to ${gen:-<unresolvable>}, which is missing, has no reader lock (${gen:-<unresolvable>}.lock), or could not be locked"
    return 1
)

# ── per-entry gate ─────────────────────────────────────────────────────────────
# _with_entry_gate <entry> <precheck_fn> <act_fn> — the ONE sequence every entry
# goes through, a Pass-1 lane or a Pass-2 orphan alike:
#   1. lane_lock_acquire <entry> 0. 75 is contention (a live consumer). Any other
#      failure (the lock cannot be opened, flock is broken) proves nothing about
#      the entry's consumer, so it too PRESERVES — this entry only; the sweep goes
#      on. The lib's own stderr line (LANE_LOCK_CONTENDED:, or the open/flock
#      fault) is left visible ahead of each warn.
#   2. <precheck_fn> <entry>: returns 0 to go on; otherwise it has already printed
#      the entry's stop token.
#   3. live_ref_present <entry>: the live-reference gate (below).
#   4. <act_fn> <entry>, which prints exactly one token.
# The lock is taken once, non-blocking, so the same file description (and
# advisory lock) spans the precheck, the live-reference check AND the act — no
# check→act race window. Mirror: refresh-warm-base.sh §GC (flock held across the
# rm). It is released once, at the end, on every path past the acquire, and never
# removed: a lane's lock file persists as its per-lane mutex.
#
# Prints exactly ONE outcome token on stdout: its own preserved or
# preserved_live_ref, or the one the precheck or the act printed. Every
# diagnostic therefore goes to stderr. Run it only inside the caller's per-entry
# `$(...)`. Bash clears errexit in a
# command substitution, so the `set -e` below re-arms it: an unexpected failure
# still aborts gc with no summary. The precheck and live_ref_present sit in `if`
# conditions, where errexit never applies. lane_lock_release keys on $BASHPID,
# which is this subshell's, and the lock FD dies with the subshell, so it cannot
# outlive its entry. A known consequence of the per-entry subshell:
# lib_live_refs.sh's once-per-process scan-environment probe starts unprobed in
# every entry, so on a degraded /proc (hidepid, or not mounted) its `live-ref
# scan DEGRADED` warning repeats once per entry that reaches the live-reference
# check, not once per run. That is log noise; no verdict changes.
#
# Live-reference gate (task 5572). The flock proves no consumer is mid-ACQUIRE;
# it does NOT prove no consumer is mid-BUILD, because the inv.2 flock is released
# once the acquire reseed completes while the verify build runs on for minutes
# (esc-5334-6; earlier instance esc-5375-1). So before acting, ask /proc
# directly: does any live process reference this entry or anything under it
# (cwd / open fd / mmap)?
#
# Placement is load-bearing on four axes:
#   - AFTER the flock acquire, so a flock-held entry keeps its own distinct
#     diagnostic — the two preserve reasons must stay distinguishable in
#     dark-factory's logs. This also spares flock-held entries the ~1.9s
#     O(processes × fds) walk, but do NOT read that as the cost being small: in a
#     pool at rest nearly every lane is flock-free, so the pass pays entries ×
#     ~1.9s. See the COST REVERSAL note in the header for the measured budget.
#   - AFTER the precheck, the cheaper decisive check: Pass 1's skip-unchanged
#     probe (a skip is non-destructive, so it needs no liveness proof) and
#     Pass 2's _is_reclaimable git pair (see _preserve_if_unreclaimable).
#   - PER ENTRY, immediately before the act. Hoisting it above the loops would
#     reintroduce the up-front-snapshot TOCTOU this gate removes: one verdict
#     computed once, then consumed across a 25-40 minute entry-by-entry
#     traversal, leaving any entry that goes live mid-pass unprotected.
#   - Before EVERY act: both Pass-1 acts (_rm_lane_target under --disk-pressure,
#     the reseed via _reseed_lane otherwise) and Pass 2's `git worktree remove --force`,
#     the last gate before it, so no path can bypass it.
#
# Bias toward OVER-preserving: a genuinely FREE entry has no referencing process,
# and a lingering reference is reclaimed on the next pass once it clears.
# Under-preserving corrupts a live build.
_with_entry_gate() {
    set -e
    local entry="$1" precheck="$2" act="$3" name="${1##*/}" rc=0

    lane_lock_acquire "$entry" 0 || rc=$?
    if [ "$rc" -eq 75 ]; then
        warn "preserving $name: live consumer (flock held)"
        echo preserved
        return 0
    elif [ "$rc" -ne 0 ]; then
        warn "preserving $name: lane lock unavailable (lane_lock_acquire rc $rc)"
        echo preserved
        return 0
    fi

    if "$precheck" "$entry"; then
        if live_ref_present "$entry"; then
            warn "preserving $name: live consumer (process reference)"
            echo preserved_live_ref
        else
            "$act" "$entry"
        fi
    fi
    lane_lock_release
    return 0
}

# ── per-entry prechecks: return 0 to go on, else print the stop token ─────────
# _skip_if_seed_unchanged <lane> — Pass 1's precheck, the skip-unchanged gate
# (task 9611): the cheapest decisive check, so it runs first after the lock. A
# skip is non-destructive, so it needs no liveness proof. Never used under
# --disk-pressure, where _do_reclaim passes `true` instead, so the emergency rm
# never waits on a heuristic.
# Rationale: docs/prds/warm-lane-pool-space-safety.md §8.4.
_skip_if_seed_unchanged() {
    local lane="$1" name="${1##*/}"
    if lane_seed_unchanged "$lane" "$(_resolve_base_gen)"; then
        info "  skipping unchanged lane: $name ($LANE_SEED_REASON)"
        echo skipped_unchanged
        return 1
    elif [ -n "$LANE_SEED_REASON" ]; then
        info "  $name: not skipped — $LANE_SEED_REASON"
    fi
    return 0
}

# _preserve_if_unreclaimable <orphan> — Pass 2's precheck: the clean+landed
# _is_reclaimable rule (which warns why it preserves). Ordered BEFORE the
# live-reference gate, cheapest-decisive-predicate first: measured on this host,
# `git status --porcelain --untracked-files=no` is ~16ms and
# `merge-base --is-ancestor` ~2ms, against ~1.9s for one live_ref_present /proc
# walk — two orders of magnitude apart. A dirty or ahead-of-main orphan is the
# COMMON Pass-2 preserve case, and it is already preserved by this check, so
# paying the walk first would burn ~1.9s per orphan to reach the identical
# decision. (An earlier revision ordered liveness first for diagnostic
# attribution; the attribution is preserved anyway — a live orphan that is ALSO
# clean+landed still reaches the gate and is still reported as a live-consumer
# preserve. The only thing given up is naming liveness on an orphan that git
# would have preserved regardless, which changes no outcome.)
_preserve_if_unreclaimable() {
    if _is_reclaimable "$1"; then
        return 0
    fi
    echo preserved
    return 1
}

# ── per-entry acts: print exactly one token ────────────────────────────────────
# Pass 1 has one act per mode, and _do_reclaim picks the (precheck, act) pair
# once per run from --disk-pressure: _rm_lane_target under pressure,
# _reseed_lane otherwise. Both run under the gate's lane lock once no live
# process references the lane.
#
# Always-reclaim (task 5326): once the live-consumer flock is held (acquired by
# the gate ⇒ no live consumer) and no live process references the lane, a FREE
# pool lane is reclaimed UNCONDITIONALLY — dirty tracked changes, an
# ahead-of-main tip, and backing-task status are NOT consulted. acquire_lane
# ALWAYS re-seeds a lane from base (cow-seeding §9.5), so a FREE lane's divergent
# target/ is never reused; committed work lives on the durable
# refs/heads/task/NNNN branch ref and is never moved, and the reset REPLACES only
# target/ — its sole effect on the lane's source tree is an mtime re-stamp, never
# a content change and never a deletion (sizing-lifecycle Invariant T1; task
# 7227 / esc-7227-3, pinned by tests/infra/test_seed_warm_lane.sh Block X).
# Preserving a flock-free lane's target/ therefore yields zero warm-cache value
# and only accretes disk. The flock (inv.2) and the live process reference are
# the two Pass-1 preserve gates; Pass 2 (destructive orphan removal) keeps the
# conservative clean+landed _is_reclaimable rule.

# _rm_lane_target <lane> — Pass 1's act under --disk-pressure: delete target/
# outright. Prints reset, or preserved when the rm fails.
#
# Disk-pressure fast-path (task 5167): no reflink reseed from the base, so no transient
# 2×-space requirement (the clone briefly needs old+new to coexist; a straight
# rm never does). Valid because acquire_lane ALWAYS re-seeds from base (D10
# §9.5), so an empty/missing target/ is a legal lane state. No gen-lock needed
# here: unlike the reseed, this path never reads the base/gen tree. Still under the gate's
# lane lock, mirroring the manual 2026-07-10 remediation.
_rm_lane_target() {
    local lane="$1" name="${1##*/}" rm_err
    info "  resetting lane (disk-pressure): $name"
    if rm_err="$(rm -rf "$lane/target" 2>&1)"; then
        ok "  reset lane (disk-pressure): $name"
        echo reset
    else
        warn "  disk-pressure reset failed for $name: ${rm_err:-<rm produced no output>}; continuing"
        echo preserved
    fi
}

# _reseed_lane <lane> — Pass 1's act outside --disk-pressure: re-seed target/
# warm from the base gen (the seed). Prints reset, reset_cold or preserved.
_reseed_lane() {
    local lane="$1" name="${1##*/}"
    # Invoke the seed while the gate holds the lane lock (LANE_LOCK_FD 8; the helper's
    # subshell inherits it, the gate still owns the lock) AND a shared gen lock is
    # held on FD 9 (flock -s; D8 reader-refcount seam) — both via
    # _reseed_lane_pinned, which passes --assume-lane-lock-held: seed-warm-lane.sh
    # acquires the lane lock BY DEFAULT under --fresh-checkout (esc-5214/task 5354
    # fail-safe), and its own acquire would re-open LANE_LOCK_FD 8 and self-refuse
    # against gc's held lane lock. The opt-out makes seed take none of its own;
    # gc's held locks provide the inv.2 one-consumer exclusivity + the gen
    # reader-refcount. Seed VERIFIES the lane-lock hold (lane_lock_assert_held,
    # task 8624): a missing hold reaches gc as seed exit 70, which takes the
    # reset_cold discard path below like any other non-zero seed exit, with seed's
    # LANE_LOCK_NOT_HELD: line forwarded through the [seed] warn loop.
    info "  resetting lane: $name"
    if _reseed_lane_pinned "$lane" 2>&1 | while IFS= read -r line; do warn "  [seed] $line"; done; then
        ok "  reset lane: $name"
        echo reset
    else
        # Also reached when no gen could be pinned, so no seed ran.
        #
        # A non-zero seed exit means the seed did NOT certify this lane, and its
        # three fail-closed post-conditions all fire AFTER target/ has been
        # replaced with the CoW clone — so the abort lands ONTO the hazardous
        # state it just refused to certify. The seed deliberately leaves that
        # clone in place (it refuses, it does not repair), which makes discarding
        # it the caller's obligation: docs/prds/warm-lane-pool-cow-seeding.md §9.5
        # inv.13, "Caller obligation on the fail-closed path", is the single
        # normative home for the ruling.
        #
        # Keyed on the EXIT STATUS, not on the seed's stdout, and that is the same
        # predicate: seed-warm-lane.sh runs under `set -euo pipefail` and writes
        # stdout exactly once, at its terminal echo, so `err …; return 1` yields
        # non-zero exit and empty stdout together. Observing that stdout is not
        # open to us anyway — the seed call's whole output is piped through the
        # [seed] warn loop above, to protect this function's one-token stdout and
        # this script's single-line stdout contract.
        warn "  reset did not certify $name; discarding any target/ it left behind"
        _discard_uncertified_target "$lane"
    fi
}

# _discard_uncertified_target <lane> — the §9.5 inv.13 caller obligation after an
# seed that did not certify <lane>. Prints reset_cold, or preserved when the
# discard itself fails.
_discard_uncertified_target() {
    local lane="$1" name="${1##*/}" had_target=0 rm_err
    # Probe BEFORE the rm: `rm -rf` exits 0 on a missing path, so its own status
    # cannot tell "removed the uncertified target/" from "there was nothing
    # there". A seed can refuse with the lane already empty — it moves the old
    # target/ into its reseed trash BEFORE staging the clone, so any guard firing
    # in that window (base absent, RUSTFLAGS mismatch, a usage error) leaves
    # nothing behind. Reporting a discard that never happened would be a plain
    # falsehood in the operator's log; the probe picks the wording. Note the
    # converse is NOT knowable here: a target/ that IS present may be the
    # fail-closed CoW clone or the lane's own pre-existing target/ (a refusal
    # before the trash-move), hence "uncertified target/" rather than "clone" —
    # either way the seed did not certify it and gc's job on this branch is to
    # reset.
    [ -e "$lane/target" ] && had_target=1
    if rm_err="$(rm -rf "$lane/target" 2>&1)"; then
        if [ "$had_target" = "1" ]; then
            warn "  discarded uncertified target/: $lane/target (§9.5 inv.13 caller obligation; lane left cold-but-safe)"
        else
            warn "  nothing to discard at $lane/target — the seed refused leaving none (§9.5 inv.13 caller obligation; lane left cold-but-safe)"
        fi
        # reset_cold on both wordings: the lane is left COLD by a REFUSING seed
        # either way, which is what reset_cold names (see _print_reclaim_summary).
        # A refusal that staged nothing is if anything MORE likely to be inv.12's
        # pool-wide degradation than a per-lane one, so excluding it would hide the
        # signal the sub-count exists for.
        echo reset_cold
    else
        # The discard we just took on as an obligation did not happen, so the
        # clone survives. `preserved`, and the sweep continues — the same
        # accounting _rm_lane_target's rm-failure branch uses, for the same
        # reason: the lane was left untouched, so calling it reset would be a lie.
        # Deliberately NOT reset/reset_cold, and deliberately not an abort
        # (per-candidate failures warn + continue).
        warn "  discard failed for $name: ${rm_err:-<rm produced no output>}; continuing"
        warn "  $lane/target RETAINS an uncertified clone — the next consumer must not build in it"
        echo preserved
    fi
}

# _remove_orphan <orphan> — Pass 2's act, run under the gate's lock once the
# orphan is clean, landed and unreferenced. Prints removed or preserved.
_remove_orphan() {
    local orphan="$1" name="${1##*/}" primary
    # Determine the primary worktree to run git worktree remove from.
    # Use awk (not grep|head|cut) to avoid SIGPIPE under set -o pipefail:
    # head -n1 closes the pipe early, which can deliver SIGPIPE (141) to
    # git/grep and propagate a spurious non-zero status via pipefail.
    primary="$(git -C "$orphan" worktree list --porcelain 2>/dev/null \
        | awk '/^worktree /{print substr($0,10); exit}')" || {
        warn "  cannot determine primary worktree for $name; skipping"
        echo preserved
        return 0
    }

    info "  removing orphan worktree: $name (primary=$primary)"
    # git's stdout goes to stderr: this function's stdout is the outcome token.
    if git -C "$primary" worktree remove --force "$orphan" >&2; then
        ok "  removed orphan: $name"
        echo removed
        # Orphan lock file is cleaned up on success: once the worktree slot no
        # longer exists, the lock file has no future coordination role. Lane lock
        # files (Pass 1) intentionally persist across sweeps as permanent
        # per-lane mutexes for consumer coordination (see inv.2).
        rm -f "$(lane_lock_path "$orphan")" 2>/dev/null || true
    else
        warn "  remove failed for $name; continuing"
        echo preserved
    fi
}

# ── the one tally ──────────────────────────────────────────────────────────────
# The outcome-token vocabulary, spelled here and nowhere else: every entry yields
# exactly one of these. _print_reclaim_summary's `case` has one arm per token,
# and its invariant message reads the list from this array, so a new token is
# this edit plus its arm.
readonly -a _OUTCOME_TOKENS=(reset reset_cold removed preserved preserved_live_ref skipped skipped_unchanged)

# _print_reclaim_summary [token...] — turns every entry's outcome token into the
# stdout summary line and the stderr `reclaim complete` echo. Each counter is
# DISJOINT and incremented at exactly one site (tests/infra/test_warm_lane_gc.sh
# Block W4), so a new outcome path can only add a token, never miscount. The
# line's reset= and preserved= fields are DERIVED: reset= is reset + reset_cold,
# preserved= is preserved + preserved_live_ref. `skipped` (not a git worktree) is
# counted nowhere. Any other token — empty, multi-line or unknown — is a code
# defect: it is named on stderr and NO summary is printed (return 1, so gc exits
# 1), the same shape as any other unexpected abort.
_print_reclaim_summary() {
    local reset_count=0 removed_count=0 preserved_count=0 skipped_unchanged_count=0
    # The live-reference gate's share of the preserved= field (BOTH passes).
    # Reported separately because preserved= lumps together protect-glob skips,
    # flock holds, dirty/unlanded orphans and live references, and only the
    # live-reference share can shield an entry INDEFINITELY: a single abandoned
    # shell whose cwd sits in a lane keeps that lane out of reclaim on every
    # subsequent pass, including under --disk-pressure where reclaim is the
    # ENOSPC response. Surfacing the count makes a permanently-shielded pool
    # visible in dark-factory's logs; the per-entry `preserving <name>: live
    # consumer (process reference)` warn on stderr names WHICH entries, so an
    # operator can find and clear the holder.
    local preserved_live_ref_count=0
    # The reset= field's share left COLD rather than warm: lanes a REFUSING seed
    # left with no usable target/ — whether it aborted fail-closed onto the
    # uncertified clone gc then discarded (§9.5 inv.13 caller obligation) or
    # refused before staging one at all, leaving nothing to discard — and lanes
    # for which no base generation could be pinned, so no seed ran at all. These
    # are not distinguishable here (see _discard_uncertified_target) and need not
    # be: what the count names is the lane's OUTCOME — reset to nothing — not
    # which guard produced it. Reported separately because a bare reset=N cannot
    # distinguish a lane reset WARM — the normal, valuable outcome — from one reset
    # to nothing, and a fail-closed seed abort is rarely per-lane: inv.12 predicts
    # that a bad base generation makes EVERY acquire against it abort
    # identically, degrading the whole pool to cold fallback. A rising reset_cold
    # in dark-factory's logs is that degradation becoming visible; the per-lane
    # warns on stderr name WHICH lanes and carry the seed's own [error] lines,
    # which name the offending paths.
    local reset_cold_count=0
    local token
    for token in "$@"; do
        case "$token" in
            reset)              reset_count=$((reset_count + 1)) ;;
            reset_cold)         reset_cold_count=$((reset_cold_count + 1)) ;;
            removed)            removed_count=$((removed_count + 1)) ;;
            preserved)          preserved_count=$((preserved_count + 1)) ;;
            preserved_live_ref) preserved_live_ref_count=$((preserved_live_ref_count + 1)) ;;
            # Lanes unchanged since their seed on the current gen: disjoint from
            # reset and preserved, because an unchanged lane has nothing to reclaim.
            skipped_unchanged)  skipped_unchanged_count=$((skipped_unchanged_count + 1)) ;;
            skipped)            ;;
            *)
                err "outcome-token invariant: got '$token'; each entry must yield exactly one of: ${_OUTCOME_TOKENS[*]}"
                return 1 ;;
        esac
    done

    local reset_total=$((reset_count + reset_cold_count))
    local preserved_total=$((preserved_count + preserved_live_ref_count))
    # preserved_live_ref, reset_cold and skipped_unchanged are APPENDED, never
    # interposed: existing consumers match the reset=/removed=/preserved=
    # prefix, so trailing fields extend the line without breaking them.
    printf 'reclaim: reset=%d removed=%d preserved=%d preserved_live_ref=%d reset_cold=%d skipped_unchanged=%d\n' \
        "$reset_total" "$removed_count" "$preserved_total" "$preserved_live_ref_count" "$reset_cold_count" \
        "$skipped_unchanged_count"
    ok "reclaim complete: reset=$reset_total removed=$removed_count preserved=$preserved_total preserved_live_ref=$preserved_live_ref_count reset_cold=$reset_cold_count skipped_unchanged=$skipped_unchanged_count"
}

# ── reclaim subcommand ─────────────────────────────────────────────────────────
_do_reclaim() {
    info "warm-lane-gc.sh reclaim: worktrees_dir=$WORKTREES_DIR  base_target=$BASE_TARGET  main_ref=$MAIN_REF"

    # Argument check only. readlink -f fails when a directory on the path is
    # missing but accepts a missing final component, so a dangling base passes
    # here and is handled per lane by _reseed_lane_pinned.
    if ! _resolve_base_gen >/dev/null; then
        err "Cannot resolve base-target symlink: $BASE_TARGET"
        return 1  # runtime error; exit 2 is reserved for usage/wiring errors
    fi

    # Enumerate all immediate subdirs in the worktrees-dir.
    # We collect entries first so we can do safety-ranked two-pass order:
    #   pass 1: reset reclaimable lanes (cheap, source-tree-preserving)
    #   pass 2: remove reclaimable orphans (destructive)
    # Every entry contributes exactly one outcome token to `outcomes`, which
    # _print_reclaim_summary tallies.

    local -a lane_candidates=()
    local -a orphan_candidates=()
    local -a outcomes=()

    local entry name outcome
    for entry in "$WORKTREES_DIR"/*/; do
        # Strip trailing slash
        entry="${entry%/}"
        [ -d "$entry" ] || continue
        name="$(basename "$entry")"

        # Skip protected entries entirely — tallied as preserved in the summary
        # (they are not reclaimed, which is the user-visible meaning of "preserved").
        if _matches_glob "$name" "$PROTECT_GLOB"; then
            info "  skipping protected: $name"
            outcomes+=(preserved)
            continue
        fi

        # Only process git worktrees; anything else is counted nowhere.
        if ! _is_git_worktree "$entry"; then
            info "  skipping non-git-worktree: $name"
            outcomes+=(skipped)
            continue
        fi

        if _matches_glob "$name" "$LANE_GLOB"; then
            lane_candidates+=("$entry")
        else
            orphan_candidates+=("$entry")
        fi
    done

    # `outcome=` stays a separate statement from any `local`, so a gate that
    # aborts still fails this assignment and stops gc with no summary.

    # ── Pass 1: reset reclaimable lanes ───────────────────────────────────────
    # --disk-pressure is decided ONCE, here, by choosing the (precheck, act)
    # pair: under pressure no skip-unchanged heuristic and an outright rm of
    # target/; otherwise the skip-unchanged gate and the reseed.
    local lane_precheck=_skip_if_seed_unchanged lane_act=_reseed_lane
    if [ -n "$DISK_PRESSURE" ]; then
        lane_precheck=true
        lane_act=_rm_lane_target
    fi
    local lane
    for lane in "${lane_candidates[@]+"${lane_candidates[@]}"}"; do
        outcome="$(_with_entry_gate "$lane" "$lane_precheck" "$lane_act")"
        outcomes+=("$outcome")
    done

    # ── Pass 2: remove reclaimable orphans ────────────────────────────────────
    local orphan
    for orphan in "${orphan_candidates[@]+"${orphan_candidates[@]}"}"; do
        outcome="$(_with_entry_gate "$orphan" _preserve_if_unreclaimable _remove_orphan)"
        outcomes+=("$outcome")
    done

    # ── Summary ───────────────────────────────────────────────────────────────
    _print_reclaim_summary "${outcomes[@]+"${outcomes[@]}"}"
}

# ── dispatch ───────────────────────────────────────────────────────────────────
case "$SUBCOMMAND" in
    reclaim)
        _do_reclaim
        ;;
esac
