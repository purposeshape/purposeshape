#!/usr/bin/env bash
# run-all-bucket: pool
# pool: hermetic; every lane, base and stub is private to the run.
#
# How scripts/seed-warm-lane.sh replaces a lane's target/: the reflink clone and
# its fail-closed exit, the rename to trash and where that trash lives, the
# stub-dir lifetime the detached trash rm depends on, and the lane's source tree
# left intact. It shares seed_warm_lane_harness_lib.sh with the other
# test_seed_warm_lane_*.sh suites.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh" ] || {
    echo "ERROR: seed_warm_lane_harness_lib.sh not found at $SCRIPT_DIR/seed_warm_lane_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/seed_warm_lane_harness_lib.sh
source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

echo "=== scripts/seed-warm-lane.sh: replacing a lane's target/ ==="

seed_suite_init test-seed-reseed

# ─────────────────────────────────────────────────────────────────────────────
# Block C — reflink clone + fail-closed (S2)
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block C: reflink clone + fail-closed (S2) ---"

# Shared fixture: a base dir (with empty sidecar → guards pass) + a fresh lane dir
C_BASE_PARENT="$(_make_base C)"
C_BASE="$C_BASE_PARENT/target"
mkdir -p "$C_BASE"

# C1: cp invoked with --reflink=always and destination <lane_dir>/target
C_LANE1="$(make_isolated_lane C-lane1)"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$C_BASE" "$C_LANE1" --fresh-checkout
C1_OUT="$OUT"  # save before subsequent run_helpers overwrite OUT
assert "C1: cp invoked with --reflink=always" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"

# C2: cp NEVER invoked with --reflink=auto (always=always, not auto)
assert "C2: cp NEVER invoked with --reflink=auto" \
    bash -c '! grep "^cp" "$1" | grep -q -- "--reflink=auto"' _ "$CALLS_FILE"

# C3: destination is <lane_dir>/target
assert "C3: cp destination is <lane_dir>/target" \
    bash -c 'grep "^cp" "$1" | grep -qF "'"$C_LANE1/target"'"' _ "$CALLS_FILE"

# C4: cp failure (non-reflink FS) → script exits non-zero with EMPTY stdout (fail-closed)
C_LANE2="$(make_isolated_lane C-lane2)"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=0 \
    run_helper "$C_BASE" "$C_LANE2" --fresh-checkout
assert "C4: cp failure exits non-zero" test "$RC" -ne 0
assert "C4: STDOUT is EMPTY on cp failure (S2 fail-closed)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "C4: stderr names reflink failure" \
    bash -c 'printf "%s\n" "$1" | grep -qiE "reflink|Operation not supported"' _ "$ERR_OUT"

# C5: --fresh-checkout + pre-existing NON-EMPTY <lane_dir>/target → replaced (task 4715)
# D10 replace semantics: non-empty target is replaced, NOT refused.
C_LANE3="$(make_isolated_lane C-lane3)"
mkdir -p "$C_LANE3/target"
echo "existing artifact" > "$C_LANE3/target/artifact.a"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$C_BASE" "$C_LANE3" --fresh-checkout
assert "C5: --fresh-checkout non-empty target exits 0 (replace semantics)" \
    test "$RC" -eq 0
assert "C5: --fresh-checkout replace: STDOUT is <lane_dir>/target" \
    bash -c '[ "$1" = "'"$C_LANE3/target"'" ]' _ "$OUT"
assert "C5: --fresh-checkout replace: cp IS invoked with --reflink=always" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"

# C6: on success STDOUT is exactly the resolved <lane_dir>/target path
assert "C6: STDOUT is exactly <lane_dir>/target on success" \
    bash -c '[ "$1" = "'"$C_LANE1/target"'" ]' _ "$C1_OUT"

# ─────────────────────────────────────────────────────────────────────────────
# Block I — replace-existing reset (--fresh-checkout, task 4715)
# I1-I3:  hermetic (run_helper, stub cp, RESEED_TRASH_SYNC=1 implied via I4-I7)
# I3b:    async-branch smoke (run_helper, stub cp, no RESEED_TRASH_SYNC)
# I4-I7:  real-fs (run_helper_real, REIFY_WARM_LANE_RESEED_TRASH_SYNC=1)
# I8-I13: misuse guards
# I14:    deterministic prune check (async, REIFY_TEST_PIN_RESEED_TRASH=1, no SYNC)
# I15:    async large-trash smoke (no SYNC, no rm stub, 200+ files)
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block I: replace-existing reset (--fresh-checkout) ---"

# Shared base fixture: base with empty sidecar so RUSTFLAGS+invocation guards pass.
I_BASE_PARENT="$(_make_base I)"
I_BASE="$I_BASE_PARENT/target"
mkdir -p "$I_BASE"

# ── I1-I3: hermetic replace assertions (stub cp, REIFY_TEST_REFLINK_OK=1) ────
# Lane has a pre-existing NON-EMPTY target (stale content from prior lane use).
I_LANE1="$(make_isolated_lane I-lane1)"
mkdir -p "$I_LANE1/target"
echo "stale artifact" > "$I_LANE1/target/stale.a"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$I_BASE" "$I_LANE1" --fresh-checkout
I1_OUT="$OUT"  # save before subsequent run_helpers overwrite OUT

# I1: --fresh-checkout with non-empty target must exit 0 (replace, not refuse)
assert "I1: --fresh-checkout non-empty target exits 0 (replace semantics)" \
    test "$RC" -eq 0

# I2: cp invoked with --reflink=always (thin CoW clone behavioral proxy)
assert "I2: cp invoked with --reflink=always" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"

# I3: STDOUT is exactly <lane_dir>/target (success contract)
assert "I3: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$I_LANE1/target"'" ]' _ "$I1_OUT"

# ── I3b: async-branch smoke ──────────────────────────────────────────────────
# Same hermetic harness as I1-I3 but WITHOUT REIFY_WARM_LANE_RESEED_TRASH_SYNC.
# Purpose: confirm the production async-rm path (rm -rf & with warning on
# failure) executes without a synchronous error; a regression that breaks the
# async branch (e.g. syntax error in the subshell after &) would be invisible
# to I4-I7 which always force SYNC=1.
# No trash-leak assertion (async cleanup is inherently race-conditional).
I_LANE_ASYNC="$(make_isolated_lane I-async)"
mkdir -p "$I_LANE_ASYNC/target"
echo "stale artifact" > "$I_LANE_ASYNC/target/stale.a"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$I_BASE" "$I_LANE_ASYNC" --fresh-checkout

assert "I3b: async-branch: exit 0 (async rm path executes without synchronous error)" \
    test "$RC" -eq 0
assert "I3b: async-branch: cp invoked with --reflink=always (async path reached cp)" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"

# ── I4-I7: real-fs replace + trash-cleanup assertions ────────────────────────
# run_helper_real: real find/touch + physically-copying cp stub.
# REIFY_WARM_LANE_RESEED_TRASH_SYNC=1: force synchronous trash removal so the
# no-trash-leak assertion is race-free (no background rm -rf &).
I_BASE_REAL_PARENT="$(_make_base I-real)"
I_BASE_REAL="$I_BASE_REAL_PARENT/target"
# I_LANE_REAL is created via make_isolated_lane (task 5590), NOT bare /tmp
# (task 5384 amendment; same rationale as I14 below): I7b's sibling-trash
# assertion resolves dirname(I_LANE_REAL)/.reseed-trash, so a bare-/tmp lane
# would put it at the machine-shared /tmp/.reseed-trash.
I_LANE_REAL="$(make_isolated_lane I-real-lane)"
# Seed base with a known artifact so we can verify it appears after the clone.
mkdir -p "$I_BASE_REAL/debug"
echo "base artifact" > "$I_BASE_REAL/debug/base_artifact.a"
# Seed the lane with a non-empty target containing divergent content.
mkdir -p "$I_LANE_REAL/target/debug"
echo "stale content" > "$I_LANE_REAL/target/OLD_DIVERGENT.txt"
echo "stale artifact" > "$I_LANE_REAL/target/debug/stale.a"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 \
    run_helper_real "$I_BASE_REAL" "$I_LANE_REAL" --fresh-checkout

# I4: exit 0 (replace succeeds with a real non-empty target)
assert "I4: real-fs --fresh-checkout with non-empty target exits 0" \
    test "$RC" -eq 0

# I5: divergent sentinel file GONE from the new target (old content was replaced)
assert "I5: OLD_DIVERGENT.txt GONE from <lane>/target after reseed" \
    bash -c '[ ! -e "'"$I_LANE_REAL/target/OLD_DIVERGENT.txt"'" ]'

# I6: base content IS present in the new target (clone from base succeeded)
assert "I6: base_artifact.a IS present in <lane>/target after reseed" \
    test -f "$I_LANE_REAL/target/debug/base_artifact.a"

# I7: NO target.reseed-trash.* left in lane (synchronous rm completed; no in-lane leak)
# Regression guard: a leaking trash dir re-introduces the unbounded-growth bug.
assert "I7: NO target.reseed-trash.* left in lane (trash fully reclaimed, no leak)" \
    bash -c '[ -z "$(find "'"$I_LANE_REAL"'" -maxdepth 1 -name "target.reseed-trash.*" -print -quit 2>/dev/null)" ]'

# I7b: sibling .reseed-trash/ has no leftover <lane>.* entry after SYNC rm.
# Intent-preservation (#4896): post-fix the trash lives in the sibling; the sync rm
# must also clean it up completely.  Pre-fix: sibling never created (trivially passes).
_I7_SIBLING_TRASH_DIR="$(dirname "$I_LANE_REAL")/.reseed-trash"
assert "I7b: sibling .reseed-trash/ has no leftover <lane>.* entry after SYNC rm" \
    bash -c '[ -z "$(find "'"$_I7_SIBLING_TRASH_DIR"'" -maxdepth 1 -name "'"$(basename "$I_LANE_REAL")"'.*" -print -quit 2>/dev/null)" ]'

# ── I8-I13: misuse guard (retained-refusal cases, task 4715 step-3) ───────────
# These cases must be refused BEFORE the rename-to-trash (cp never reached).
# Fixture: a shared mount root for the under-mount / outside-mount tests.
I_MOUNT="$(mktemp -d /tmp/test-seed-I-mount-XXXXXX)"
_TMPDIRS+=("$I_MOUNT")

# I8-I10b: OUTSIDE-MOUNT — REIFY_WARM_LANE_MOUNT set, LANE_DIR NOT under it.
# Empty target: no rename-to-trash fires, so only the mount check can refuse.
I_OUTSIDE_BASE_PARENT="$(_make_base I-out)"
I_OUTSIDE_BASE="$I_OUTSIDE_BASE_PARENT/target"
I_OUTSIDE_LANE="$(make_isolated_lane I-out-lane)"
mkdir -p "$I_OUTSIDE_BASE"
# I_OUTSIDE_LANE is a make_isolated_lane tmpdir, NOT under I_MOUNT (a
# different /tmp tmpdir) — that's the only property this fixture needs.
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_MOUNT="$I_MOUNT" \
    run_helper "$I_OUTSIDE_BASE" "$I_OUTSIDE_LANE" --fresh-checkout

assert "I8: outside-mount: exit 1 (misuse guard refuses)" \
    test "$RC" -ne 0
assert "I9: outside-mount: STDOUT is EMPTY (fail-closed, no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "I10: outside-mount: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
assert "I10b: outside-mount: stderr names mount/misuse" \
    bash -c 'printf "%s\n" "$1" | grep -qiE "mount|misuse"' _ "$ERR_OUT"

# I11-I12: SELF-CLOBBER — LANE_DIR = dirname(BASE_TARGET_DIR) so LANE_TARGET == BASE_TARGET_DIR.
# Catastrophic: would rename the base target to trash and clone it onto itself.
#
# I_SC_BASE_PARENT is created via make_isolated_lane (task 5609), NOT bare
# /tmp: this is a DIFFERENT hazard than the dirname()/.reseed-trash collision
# that motivated _LANE_ROOT for other lanes (this fixture's misuse guard
# refuses before ever reaching the rename-to-trash path, so R1, the
# shared-trash finalizer the harness registers, never sees
# it). The hazard here is a SIBLING lane-lock: seed's lane-lock block
# acquires lane_lock_path's `${LANE_DIR}.lock` (scripts/lib_lane_lock.sh) — a
# sibling of LANE_DIR, not a child — and lane_lock_acquire creates it BEFORE
# the self-clobber misuse guard refuses (I11), so the lock is created even
# though RC != 0. A bare-/tmp
# I_SC_BASE_PARENT would strand that sibling lock at top-level /tmp, outside
# every _TMPDIRS entry — the sibling is not INSIDE the registered directory,
# so the EXIT trap's `rm -rf` never sees it (the leak I12b/I12c above pin).
# Nesting under $_LANE_ROOT via make_isolated_lane makes the sibling lock a
# descendant of $_LANE_ROOT instead, which the trap DOES reclaim.
I_SC_BASE_PARENT="$(make_isolated_lane I-sc-parent)"
I_SC_BASE="$I_SC_BASE_PARENT/target"
mkdir -p "$I_SC_BASE"
_write_build_config_stamp "$I_SC_BASE"
# LANE_DIR = I_SC_BASE_PARENT → LANE_TARGET = I_SC_BASE_PARENT/target = I_SC_BASE = BASE_TARGET_DIR
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$I_SC_BASE" "$I_SC_BASE_PARENT" --fresh-checkout

assert "I11: self-clobber: exit 1 (misuse guard refuses)" \
    test "$RC" -ne 0
assert "I12: self-clobber: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

# I12b/I12c: pin the sibling lane-lock leak (task 5609). scripts/seed-warm-lane.sh
# unconditionally enters its lane-lock path for --fresh-checkout and acquires
# lane_lock_path's `${LANE_DIR}.lock` — a SIBLING of LANE_DIR, not a child —
# which lane_lock_acquire creates BEFORE the self-clobber misuse guard above
# refuses. So the lock exists even though RC != 0 (I12b), and it
# must be nested under $_LANE_ROOT so the existing EXIT trap's
# `rm -rf "$_LANE_ROOT"` reclaims it as a child of I_SC_BASE_PARENT's own
# private parent (i.e. a sibling of I_SC_BASE_PARENT itself) (I12c).
assert "I12b: self-clobber: sibling lane-lock \${I_SC_BASE_PARENT}.lock exists (lane_lock_acquire creates it before the misuse guard refuses)" \
    bash -c '[ -n "$1" ] && [ -e "$1.lock" ]' _ "$I_SC_BASE_PARENT"
assert "I12c: self-clobber: the sibling lane-lock is nested under \$_LANE_ROOT (so cleanup()'s rm -rf reclaims it)" \
    bash -c '[ -n "$1" ] || exit 1; case "$1" in "$2"/*) exit 0 ;; *) exit 1 ;; esac' _ "${I_SC_BASE_PARENT}.lock" "${_LANE_ROOT:-/nonexistent}"

# I13: POSITIVE CONTROL UNDER MOUNT — lane IS under REIFY_WARM_LANE_MOUNT, non-empty target.
# The replace path must still succeed when the mount check passes.
# NOT migrated to make_isolated_lane (task 5590): I_UNDER_LANE must stay nested
# under $I_MOUNT because REIFY_WARM_LANE_MOUNT="$I_MOUNT" is set below and the
# mount guard would refuse a lane outside it — a later sweep should not "fix" this.
I_UNDER_LANE="$(mktemp -d "$I_MOUNT/test-seed-I-under-XXXXXX")"
# I_UNDER_LANE is inside I_MOUNT, so the cleanup trap picks it up via I_MOUNT.
mkdir -p "$I_UNDER_LANE/target"
echo "stale artifact" > "$I_UNDER_LANE/target/stale.a"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_MOUNT="$I_MOUNT" \
    run_helper "$I_BASE" "$I_UNDER_LANE" --fresh-checkout

assert "I13: positive-control-under-mount: exit 0 (mount check passes, replace runs)" \
    test "$RC" -eq 0
assert "I13b: positive-control-under-mount: cp IS invoked" \
    bash -c 'grep -q "^cp" "$1"' _ "$CALLS_FILE"

# ── I14: deterministic structural relocation guard (REIFY_TEST_PIN_RESEED_TRASH=1, no SYNC) ──
# Proves that after --fresh-checkout the trash is at the pool-level sibling (.reseed-trash/),
# NOT under the lane dir. The selective rm stub (REIFY_TEST_PIN_RESEED_TRASH=1) pins the trash
# on disk so the location can be inspected after the seed completes.
# Before fix (in-lane trash, pre-#4896): I14d finds trash under lane → FAILS (RED);
#                                         I14g: sibling dir absent → FAILS (RED).
# After fix (#4896, pool-level sibling):  I14d: no in-lane trash → PASSES (GREEN);
#                                         I14g: trash in sibling → PASSES (GREEN).
#
# I14_LANE is created via make_isolated_lane (task 5590), NOT bare /tmp
# (task 5384; esc-5354-6): the script under test computes RESEED_TRASH_DIR as
# dirname(LANE_DIR)/.reseed-trash, so a bare-/tmp lane would put I14_SIBLING_TRASH_DIR
# at the machine-shared /tmp/.reseed-trash — vulnerable to a flaky I14g on hosts running
# many concurrent agents/test runs. Same pattern I13 already uses for I_MOUNT above.
I14_BASE_PARENT="$(_make_base I14)"
I14_BASE="$I14_BASE_PARENT/target"
I14_LANE="$(make_isolated_lane I14-lane)"
# Set I14_SIBLING_TRASH_DIR early so the I14g assertion below references the
# same computed path. Because make_isolated_lane's private parent is a fresh
# per-run mktemp'd dir, this sibling trash dir is private to this run and is
# guaranteed not to exist yet, so no pre-clean of stale entries is needed.
I14_SIBLING_TRASH_DIR="$(dirname "$I14_LANE")/.reseed-trash"
mkdir -p "$I14_BASE/debug"
echo "base artifact" > "$I14_BASE/debug/base_artifact.a"
# Source file so find has real work to stamp (confirms find actually ran)
mkdir -p "$I14_LANE/src"
echo "fn main() {}" > "$I14_LANE/src/main.rs"
# Lane target: non-empty so the rename path triggers (seed renames it to trash)
mkdir -p "$I14_LANE/target"
echo "stale" > "$I14_LANE/target/stale.a"
echo "sentinel content" > "$I14_LANE/target/TRASH_SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_PIN_RESEED_TRASH=1 \
    run_helper_real "$I14_BASE" "$I14_LANE" --fresh-checkout

# I14: seed did not abort
assert "I14: relocation: exit 0 (seed did not abort)" test "$RC" -eq 0
assert "I14b: relocation: STDOUT is <lane>/target" \
    bash -c '[ "$1" = "'"$I14_LANE/target"'" ]' _ "$OUT"

# I14c: base artifact present (clone succeeded)
assert "I14c: relocation: base_artifact.a present in <lane>/target" \
    test -f "$I14_LANE/target/debug/base_artifact.a"

# I14d: NO target.reseed-trash.* directly under the lane dir (trash was relocated).
# Pre-fix (in-lane): find returns the in-lane trash → I14_IN_LANE_TRASH is non-empty → FAILS (RED).
# Post-fix (#4896):  trash at pool-level sibling → find returns nothing → PASSES (GREEN).
I14_IN_LANE_TRASH="$(find "$I14_LANE" -maxdepth 1 -name 'target.reseed-trash.*' -print -quit 2>/dev/null)"
assert "I14d: relocation: NO target.reseed-trash.* directly under lane dir" \
    bash -c '[ -z "$1" ]' _ "$I14_IN_LANE_TRASH"

# I14e: src/main.rs stamped to 2020 (confirms the find walk actually ran)
I14_SRC_MTIME="$(stat -c '%Y' "$I14_LANE/src/main.rs")"
assert "I14e: relocation: src/main.rs stamped to 2020 (find walk ran)" \
    test "$I14_SRC_MTIME" -eq "$EPOCH_2020"

# Wait for the detached trash rm to have provably run (task #5633 code
# review) before checking presence below. The PIN stub outliving the
# invocation (Block T below) makes this resolve via the stub near-instantly
# today, but without this wait a FUTURE regression that reintroduced an
# eager stub-dir teardown would race this check exactly the way it raced
# pre-#5633 -- sometimes observing the trash before the real rm won,
# sometimes after. Waiting first means such a regression instead times out
# here (a real /bin/rm records nothing) with the trash already actually
# gone, so I14g fails for the right, deterministic reason every time instead
# of flaking on timing. `|| true`: a timeout must fall through to the
# assertion below, not abort the suite via set -e.
_wait_until 10 _calls_file_has_trash_rm "$CALLS_FILE" || true

# I14g: trash IS under the pool-level sibling .reseed-trash/ dir for THIS run's lane.
# Pre-fix (in-lane): sibling dir absent → find on non-existent dir → empty → FAILS (RED).
# Post-fix (#4896):  sibling dir has an entry matching THIS lane's name → PASSES (GREEN).
# Scoped to $(basename "$I14_LANE").* (not just -mindepth 1) so a stale entry from a
# *prior* run's different lane cannot produce a false GREEN on a non-pristine machine.
# Safe from the run_helper_real stub-dir race (task #5633, the assertion
# reported flaky) both structurally (the stub dir now outlives the
# invocation, Block T below -- do not "tidy up" that deferred teardown back
# into an eager `rm -rf "$real_stub_dir"`) and causally (the wait above
# orders this check after the detached rm, whichever binary it resolved to,
# has already run).
assert "I14g: relocation: trash IS under pool-level sibling .reseed-trash/ for this lane" \
    bash -c '[ -n "$(find "'"$I14_SIBLING_TRASH_DIR"'" -maxdepth 1 -name "'"$(basename "$I14_LANE")"'.*" -print -quit 2>/dev/null)" ]'

# ── I15: real async large-trash smoke (no SYNC, no rm stub, 200+ files) ─────────────────────
# Smoke test: with trash relocated outside the lane (#4896), no race between the seed's
# find walk and the background rm is possible (trash is structurally invisible to the lane-
# rooted walker).  Confirms exit 0 and correct cloning under real async conditions.
I15_BASE_PARENT="$(_make_base I15)"
I15_BASE="$I15_BASE_PARENT/target"
# I15_LANE is created via make_isolated_lane (task 5590), NOT bare /tmp (task
# 5384 amendment; same rationale as I14 above): the script under test
# mkdir -p's dirname(LANE_DIR)/.reseed-trash for trash relocation, so a bare-/tmp
# lane would write into the machine-shared /tmp/.reseed-trash.
I15_LANE="$(make_isolated_lane I15-lane)"
mkdir -p "$I15_BASE/debug"
echo "base artifact" > "$I15_BASE/debug/base_artifact.a"
# Source file so find has real work that overlaps with the background rm
mkdir -p "$I15_LANE/src"
echo "fn main() {}" > "$I15_LANE/src/main.rs"
# Large trash tree (210 dirs × 1 file = 210 files) so real rm can overlap find
mkdir -p "$I15_LANE/target"
for _i15 in $(seq 1 210); do
    mkdir -p "$I15_LANE/target/dir_${_i15}"
    echo "content ${_i15}" > "$I15_LANE/target/dir_${_i15}/file_${_i15}.txt"
done

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$I15_BASE" "$I15_LANE" --fresh-checkout

assert "I15: async-large-trash: exit 0 (seed does not abort under concurrent rm)" \
    test "$RC" -eq 0
assert "I15b: async-large-trash: STDOUT is <lane>/target" \
    bash -c '[ "$1" = "'"$I15_LANE/target"'" ]' _ "$OUT"
assert "I15c: async-large-trash: base_artifact.a present in new target" \
    test -f "$I15_LANE/target/debug/base_artifact.a"

# ── R6a: coverage signal in this suite for R6, the bare-/tmp finalizer the
# harness registers over the run_helper lane log — proves _note_helper_lane is
# actually wired in and recording, so that finalizer cannot pass vacuously
# forever against an empty log. Checks for I_SC_BASE_PARENT specifically: the
# I11-I12 fixture task 5609 migrated off bare /tmp, which is a plain run_helper
# call and so must have been recorded. The ${_HELPER_LANES_FILE:-/nonexistent}
# fallback is defensive only: it keeps this a plain assert FAILURE rather than a
# set -u abort if the variable were ever undefined.
# grep -Fxq matches the lane path literally and as a whole line. ───────────
assert "R6a: \$_HELPER_LANES_FILE exists, is non-empty, and recorded \$I_SC_BASE_PARENT" \
    bash -c '[ -s "$1" ] && grep -Fxq -- "$2" "$1"' _ "${_HELPER_LANES_FILE:-/nonexistent}" "$I_SC_BASE_PARENT"

# ─────────────────────────────────────────────────────────────────────────────
# Block M — git-clean TOCTOU acceptance (pool-level trash relocation, task #4896)
# ─────────────────────────────────────────────────────────────────────────────
# Acceptance for esc-4892-99: after --fresh-checkout the trash must be INVISIBLE to
# `git clean -xfd -e target` rooted at the lane.
#
# M1 uses a `git clean -n` (dry-run) to check structural visibility deterministically:
#   PRE-FIX (in-lane trash, target.reseed-trash.PID):
#     git clean -n output INCLUDES "Would remove target.reseed-trash.PID/" → non-empty
#     → assertion FAILS (RED) — the walker CAN see the trash (TOCTOU root cause).
#   POST-FIX (#4896, pool-level sibling .reseed-trash/lane.PID):
#     trash is outside the lane-rooted walk → git clean -n output is EMPTY → PASSES (GREEN).
#
# Note: git clean itself tolerates ENOENT (concurrent rm does not make it fail), so a
# pure exit-code check is not a reliable RED-first lever.  The dry-run visibility check
# is the deterministic RED-first guard; M1b confirms the actual clean exits 0 post-fix.
#
# Uses a REAL git repo lane (git init + commit) and REAL git clean.  The seed is
# run via run_helper_real with REIFY_TEST_PIN_RESEED_TRASH=1 (trash pinned on disk).
# No --base-commit is passed → seed makes zero git calls → git stub never invoked.
echo ""
echo "--- Block M: git-clean TOCTOU acceptance (relocation, task #4896) ---"

# M: Build a real git-repo lane in a pool dir so dirname(LANE) == pool dir.
M_POOL="$(mktemp -d /tmp/test-seed-M-pool-XXXXXX)"
M_LANE="$M_POOL/test_lane_M"
_TMPDIRS+=("$M_POOL")
mkdir -p "$M_LANE"
git -C "$M_LANE" init -q
git -C "$M_LANE" config user.email "test@reify.test"
git -C "$M_LANE" config user.name "Test"
printf 'target\n' > "$M_LANE/.gitignore"
git -C "$M_LANE" add .gitignore
git -C "$M_LANE" commit -q -m "init"

# Base: real artifact so the cp stub has something to clone.
M_BASE_PARENT="$(_make_base M)"
M_BASE="$M_BASE_PARENT/target"
mkdir -p "$M_BASE/debug"
echo "base artifact" > "$M_BASE/debug/base_artifact.a"

# Pre-create a large non-empty target (300+ files) to trigger the rename-to-trash path.
mkdir -p "$M_LANE/target"
for _im in $(seq 1 300); do
    mkdir -p "$M_LANE/target/dir_${_im}"
    echo "content ${_im}" > "$M_LANE/target/dir_${_im}/file_${_im}.txt"
done

# Run seed: REIFY_TEST_PIN_RESEED_TRASH=1 pins the trash on disk (rm stub no-op).
# No --base-commit → zero git calls → git stub never invoked.
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_PIN_RESEED_TRASH=1 \
    run_helper_real "$M_BASE" "$M_LANE" --fresh-checkout

assert "M0: seed exits 0 (fixture sanity)" test "$RC" -eq 0
assert "M0b: stdout is <lane>/target (fixture sanity)" \
    bash -c '[ "$1" = "'"$M_LANE/target"'" ]' _ "$OUT"

# Wait for the detached trash rm to have provably run (task #5633 code
# review), BEFORE resolving M_TRASH below. Unlike I14g, the assertion below
# only checks that M_TRASH is a non-empty STRING captured once by the finds
# that follow -- it does not re-check the path still exists at assert time --
# so here the ORDER is load-bearing: running the finds before the detached
# rm has resolved could still capture a path a real /bin/rm deletes moments
# later, with nothing downstream to catch it. See the I14g wait above for
# the full #5633 rationale. `|| true`: a timeout must fall through to the
# finds below, not abort the suite via set -e.
_wait_until 10 _calls_file_has_trash_rm "$CALLS_FILE" || true

# Locate the pinned trash dir T (in-lane pre-fix; sibling post-fix).
M_TRASH_IN_LANE="$(find "$M_LANE" -maxdepth 1 -name 'target.reseed-trash.*' -print -quit 2>/dev/null)"
M_TRASH_SIBLING="$(find "$M_POOL/.reseed-trash" -mindepth 1 -maxdepth 1 -print -quit 2>/dev/null || true)"
if [ -n "$M_TRASH_IN_LANE" ]; then
    M_TRASH="$M_TRASH_IN_LANE"
elif [ -n "$M_TRASH_SIBLING" ]; then
    M_TRASH="$M_TRASH_SIBLING"
else
    M_TRASH=""
fi
# Safe from the run_helper_real stub-dir race (task #5633) both structurally
# (the stub dir now outlives the invocation, Block T below -- do not "tidy
# up" that deferred teardown back into an eager `rm -rf "$real_stub_dir"`)
# and causally (the wait above orders the finds after the detached rm has
# already run).
assert "M-setup: trash dir was pinned on disk (rm stub worked)" \
    bash -c '[ -n "$1" ]' _ "$M_TRASH"

# M1: structural visibility — git clean -xfdn -e target must list no entries for removal.
# The -e target exclusion mirrors DF's _reset_warm_lane call (preserves the cloned target/).
# PRE-FIX: in-lane trash is visible → output includes "Would remove target.reseed-trash.PID/"
#           → non-empty → assertion FAILS (RED).
# POST-FIX (#4896): sibling trash outside lane → git clean sees nothing to remove → PASSES (GREEN).
M_GIT_CLEAN_DRY="$(git -C "$M_LANE" clean -xfdn -e target 2>&1)"
assert "M1: git clean -xfdn -e target output empty (trash invisible to lane-rooted walker)" \
    bash -c '[ -z "$1" ]' _ "$M_GIT_CLEAN_DRY"

# M1b: actual git clean exits 0 and the fresh target/ survived (-e target preserved it).
# (git clean now has nothing to remove post-fix; target/ is excluded by -e target.)
M_GIT_CLEAN_RC=0
git -C "$M_LANE" clean -xfd -e target >/dev/null 2>&1 || M_GIT_CLEAN_RC=$?
assert "M1b: git clean -xfd -e target exits 0 (nothing left to clean in lane)" \
    test "$M_GIT_CLEAN_RC" -eq 0
assert "M1c: target/debug/base_artifact.a survived git clean (-e target preserved it)" \
    test -f "$M_LANE/target/debug/base_artifact.a"

# ─────────────────────────────────────────────────────────────────────────────
# Block T: run_helper_real stub-dir lifetime guard (task #5633) — the
# per-invocation PATH stub dir run_helper_real mints (real_stub_dir, minted
# just above the REAL_STUB_DIR assignment in that function) must outlive the
# invocation, not just the DIRECT `bash "$SCRIPT"` child. scripts/seed-warm-lane.sh's
# trash rm is a DETACHED GRANDCHILD — `{ rm -rf "$RESEED_TRASH" ...; } 9<&- &`
# (and its twin in the orphaned-trash sweep) — forked
# before seed exits but resolving `rm` through PATH at an arbitrary LATER
# instant. If run_helper_real unlinks its stub dir the moment the direct
# child exits, that grandchild's PATH lookup can miss the no-op
# REIFY_TEST_PIN_RESEED_TRASH stub and find the real /bin/rm instead, which
# genuinely deletes the trash the PIN stub exists to pin on disk — the
# intermittent I14g / M-setup failure mode (see the causal waits added ahead
# of each, above, per the #5633 code review).
#
# T2 (code review amendment): an earlier revision of this block also carried
# a "T2" assertion that reused this fixture to re-prove the same trash-
# survives-the-detached-rm property, purely within Block T. Once I14g and
# M-setup each gained their own causal wait (above), T2 became a pure
# duplicate of what those two now already prove end-to-end on their own
# fixtures, so it was removed rather than kept as a third copy of the same
# check. T1/T1b (this block's own lifetime contract) and T3/T4 (below, which
# validate the wait helper and the failure mode themselves) are unaffected.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block T: run_helper_real stub-dir lifetime guard (task #5633) ---"

# Fixture: direct copy of I14's recipe — a base with a real
# artifact + its build-config stamp, and a lane with a NON-EMPTY target so seed
# takes the rename-to-trash path and REIFY_TEST_PIN_RESEED_TRASH has
# something to pin.
T_BASE_PARENT="$(_make_base T)"
T_BASE="$T_BASE_PARENT/target"
mkdir -p "$T_BASE/debug"
echo "base artifact" > "$T_BASE/debug/base_artifact.a"

T_LANE="$(make_isolated_lane T-lane)"
mkdir -p "$T_LANE/src"
echo "fn main() {}" > "$T_LANE/src/main.rs"
# Lane target: non-empty so the rename path triggers (seed renames it to trash).
mkdir -p "$T_LANE/target"
echo "stale" > "$T_LANE/target/stale.a"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_PIN_RESEED_TRASH=1 \
    run_helper_real "$T_BASE" "$T_LANE" --fresh-checkout

# T0/T0b: fixture sanity, mirroring I14/I14b.
assert "T0: seed exits 0 (fixture sanity, mirrors I14)" test "$RC" -eq 0
assert "T0b: STDOUT is <lane>/target (fixture sanity, mirrors I14b)" \
    bash -c '[ "$1" = "$2" ]' _ "$OUT" "$T_LANE/target"

# T1: AFTER run_helper_real has returned, the invocation's stub dir must
# still exist and still be usable — this is the exact contract the seed's
# DETACHED trash rm depends on (see the Block T header comment above).
# Pre-#5633, run_helper_real unlinked real_stub_dir eagerly, as soon as the
# direct child exited, so REAL_STUB_DIR would be unset and this would FAIL.
# "${REAL_STUB_DIR:-}" passed as a positional arg keeps this a plain assert
# FAILURE rather than a set -u abort while the global does not exist yet.
assert "T1: run_helper_real's stub dir survives the invocation and still holds executable cp/rm stubs" \
    bash -c '[ -n "$1" ] && [ -d "$1" ] && [ -x "$1/cp" ] && [ -x "$1/rm" ]' _ "${REAL_STUB_DIR:-}"

# T1b: the surviving stub dir is parented at the per-run root, and that root
# is itself registered in _TMPDIRS — i.e. teardown is DEFERRED to the
# EXIT trap, not simply skipped. Mirrors R4's ${_REAL_LANES_FILE:-/nonexistent}
# defensive idiom (test_seed_warm_lane_lock.sh) and the harness's own
# "${_TMPDIRS[@]+${_TMPDIRS[@]}}"
# expansion in _seed_suite_cleanup, so a not-yet-implemented $_REAL_STUB_ROOT
# is a plain assert FAILURE, not a set -u abort of the whole suite.
assert "T1b: the stub dir is parented at _REAL_STUB_ROOT, which is registered in _TMPDIRS for EXIT-trap reclaim" \
    bash -c '
        root="$1"; stub="$2"; shift 2
        [ -n "$stub" ] || exit 1
        [ "$(dirname "$stub")" = "$root" ] || exit 1
        for t in "$@"; do
            [ "$t" = "$root" ] && exit 0
        done
        exit 1
    ' _ "${_REAL_STUB_ROOT:-/nonexistent}" "${REAL_STUB_DIR:-/nonexistent-stub}" "${_TMPDIRS[@]+${_TMPDIRS[@]}}"

# T3: discrimination positive control (in the spirit of test_seed_warm_lane.sh's
# R6b) for _calls_file_has_trash_rm
# -- proves the predicate the I14g/M-setup causal waits above poll on cannot
# pass vacuously if the recorder or the trash glob is ever broken. Synthetic
# calls files under $_LANE_ROOT (no real seed run needed): one with only
# non-trash rm lines, one with a genuine trash line.
T3_NONTRASH_CALLS="$_LANE_ROOT/.t3-nontrash-calls"
T3_TRASH_CALLS="$_LANE_ROOT/.t3-trash-calls"
printf 'rm -rf /some/other/path\ncp -a /a /b\n' > "$T3_NONTRASH_CALLS"
printf 'rm -rf /some/other/path\nrm -rf /pool-sibling/.reseed-trash/T3-lane.12345\n' > "$T3_TRASH_CALLS"
_t3_discriminates() {
    local nontrash="$1" trash="$2"
    # Deadline kept short (1s) so this control stays fast -- it is EXPECTED
    # to time out against the non-trash log.
    _wait_until 1 _calls_file_has_trash_rm "$nontrash" && return 1
    _wait_until 1 _calls_file_has_trash_rm "$trash"
}
assert "T3: _calls_file_has_trash_rm discriminates -- times out on a calls file with no trash rm line, succeeds on one that has one" \
    _t3_discriminates "$T3_NONTRASH_CALLS" "$T3_TRASH_CALLS"

# T4/T4b: two-armed mechanism control (in the spirit of test_seed_warm_lane.sh's
# R2/R5; task #5633 code review amendment).
# Proves T1 guards a REAL failure mode, not a hypothetical, AND
# that the stub dir's LIFETIME specifically -- not some other incidental
# difference between the two runs -- is the causal variable. Both arms
# reproduce the pre-#5633 shape end-to-end with synthetic/throwaway state: a
# stub dir holding the SAME no-op-on-trash-paths rm stub the PIN mode
# installs (via the shared REIFY_TEST_TRASH_GLOB_* env vars, same source as
# run_helper_real's PIN/SLEEP stubs), then a detached grandchild --
# launched BEFORE either arm's teardown decision, exactly like seed's own
# trash rm -- whose PATH lookup is held back by a GO marker until AFTER that
# decision has taken effect (a causal ordering, not a sleep race), followed
# by a DONE marker written the instant the grandchild's rm attempt returns
# (whichever binary it resolved to), so both arms can be asserted
# deterministically instead of one of them racing a timeout. All state lives
# under $_LANE_ROOT (reclaimed by the EXIT trap); nothing here touches a
# real seed invocation or $CALLS_FILE.
#
#   _t4_control unlink: unlinks the stub dir EAGERLY (the pre-#5633
#     teardown) before releasing the grandchild -- its PATH lookup then
#     finds only the real /bin/rm, which genuinely deletes the trash.
#     Expected: trash GONE.
#   _t4_control retain: leaves the stub dir in place past the release -- the
#     grandchild's PATH lookup instead finds the no-op stub. Expected:
#     trash SURVIVES.
#
# Without the retain arm, the unlink arm alone cannot discriminate a working
# stub from a broken/empty/never-executed one: "the trash is gone" is also
# just what /bin/rm -rf does on its own, so only the pair proves the stub
# dir's lifetime is the variable actually being exercised, not incidental.
#
# Known, deliberately unexercised gap: seed's REAL grandchild is forked from
# WITHIN its own already-running bash process (a plain `{ ... } 9<&- &`),
# which can inherit a warm command-hash-table entry for `rm` from an earlier
# real invocation in that SAME process (e.g. the foreground build-dir
# rm in _invalidate_nonrelocatable_build_dirs) -- whereas this control's
# grandchild is a fresh `bash -c`, which always does a cold PATH search.
# Both are genuine PATH-resolution hazards this control's shape can trigger;
# the warm-hash variant is instead exercised incidentally by the real seed
# invocations (I14 and M above, Q4 in test_seed_warm_lane_lock.sh) rather than
# reproduced synthetically here.
_t4_control() {
    local mode="$1"
    local stub area trash go pid_file done_marker
    stub="$(mktemp -d "$_LANE_ROOT/t4-${mode}-stub-XXXXXX")"
    cat > "$stub/rm" << 'T4_RM_STUB_EOF'
#!/usr/bin/env bash
echo "rm $*" >> "${REIFY_TEST_CALLS_FILE:-/dev/null}"
for arg in "$@"; do
    case "$arg" in
        ${REIFY_TEST_TRASH_GLOB_LEGACY:-*target.reseed-trash.*}|${REIFY_TEST_TRASH_GLOB_SIBLING:-*/.reseed-trash/*}) exit 0 ;;
    esac
done
exec /bin/rm "$@"
T4_RM_STUB_EOF
    chmod +x "$stub/rm"

    area="$(mktemp -d "$_LANE_ROOT/t4-${mode}-area-XXXXXX")"
    trash="$area/.reseed-trash/T4-${mode}-lane.99999"
    mkdir -p "$trash"
    echo "sentinel" > "$trash/SENTINEL.txt"

    go="$_LANE_ROOT/.t4-${mode}-go-marker"
    pid_file="$_LANE_ROOT/.t4-${mode}-child-pid"
    done_marker="$_LANE_ROOT/.t4-${mode}-done-marker"

    # Detached grandchild, same shape as seed's `rm -rf "$RESEED_TRASH"` job:
    # forked NOW, inside this synchronous subshell (before the subshell
    # itself returns), but blocks on the GO marker so its PATH lookup
    # provably happens AFTER this function's teardown decision below.
    # `echo $! > "$pid_file"` runs inside the subshell, right after
    # backgrounding, so the grandchild's PID is visible to the caller via
    # the file even though $! itself does not survive the subshell exiting.
    ( PATH="$stub:$PATH" \
      REIFY_TEST_TRASH_GLOB_LEGACY="$_TRASH_GLOB_LEGACY" \
      REIFY_TEST_TRASH_GLOB_SIBLING="$_TRASH_GLOB_SIBLING" \
      bash -c 'while [ ! -f "$1" ]; do sleep 0.02; done; rm -rf "$2"; : > "$3"' \
          _ "$go" "$trash" "$done_marker" & echo $! > "$pid_file" )

    if [ "$mode" = "unlink" ]; then
        # The pre-#5633 teardown: unlink the stub dir the instant the
        # "direct child" (the subshell above, which has already returned)
        # has exited.
        /bin/rm -rf "$stub"
    fi
    # NOW let the grandchild proceed. mode=unlink: its PATH lookup happens
    # after the stub dir is already gone, so `rm` can only resolve to the
    # real /bin/rm. mode=retain: the stub dir is untouched (still reachable
    # via PATH, and not reclaimed until this file's EXIT trap), so `rm`
    # resolves to the no-op stub.
    : > "$go"

    if [ -s "$pid_file" ]; then
        _BGPIDS+=("$(cat "$pid_file")")
    fi

    # Deterministic completion signal for EITHER arm -- see the DONE-marker
    # rationale in the header comment above.
    _wait_until 10 test -f "$done_marker" || return 1

    case "$mode" in
        unlink) [ ! -e "$trash" ] ;;
        retain) [ -d "$trash" ] && [ -f "$trash/SENTINEL.txt" ] ;;
    esac
}

assert "T4: mechanism positive control — a detached grandchild whose stub dir is gone before its PATH lookup really does delete the trash (proves T1 guards a real failure mode)" \
    _t4_control unlink

assert "T4b: counterfactual control — the SAME detached grandchild whose stub dir is instead RETAINED past its PATH lookup does NOT delete the trash (proves the stub dir's lifetime, not incidental timing, is the causal variable T1 guards)" \
    _t4_control retain

# ─────────────────────────────────────────────────────────────────────────────
# Block X — --fresh-checkout is source-tree CONTENT-INERT and DELETION-INERT
#           (task 7227)
# ─────────────────────────────────────────────────────────────────────────────
# WHY THIS BLOCK EXISTS. warm-lane-gc.sh's Pass-1 reset delegates to this seed
# and its header claims the reset never harms the lane's source tree. Nothing
# pinned that claim, and esc-7106-5 — one tracked source file gone from a lane,
# unattributed — stood as a live counter-hypothesis to it for exactly that
# reason. The claim is TRUE (task 7227 re-measured the seed: no git
# clean/checkout/reset/restore/rm/stash is executed anywhere, and every rm/mv
# is scoped to $LANE_TARGET or the pool-level trash sibling), so this block is
# a CHARACTERIZATION PIN and is expected green on its first run. It is not
# hunting a bug; it is closing the hole that let the hypothesis survive.
#
# WHY IT LIVES HERE AND NOT IN tests/infra/test_warm_lane_gc.sh, where the
# reset under investigation actually is: that suite drives every Pass-1 reset
# through _seed_stub_body, a stub whose whole behaviour is removing a
# target/DIVERGENT_MARKER. A source-survival assertion there would characterize
# the stub and stay green no matter what the real primitive did. The pin has to
# sit where the REAL seed runs against a real lane.
#
# The lane is a real git repo (Block M's recipe) so X5/X6 can pin the ref too.
# No --base-commit is passed, so the seed makes zero git calls and the stub git
# is never invoked. The pre-existing non-empty target/ forces the most
# destructive path available — rename-to-trash, reflink-clone, rm trash.
echo ""
echo "--- Block X: fresh-checkout leaves the source tree intact (task 7227) ---"

# ── block-local snapshot helpers ──────────────────────────────────────────────
# Both prune target/ (legitimately replaced) and .git/ (git's own bookkeeping,
# and pruned by the seed's own bulk stamp). What is left is exactly the lane's
# source tree — the thing the gc header promises is never touched.
_x_paths() {
    ( cd "$1" && find . -mindepth 1 \( -path ./target -o -path ./.git \) -prune -o -print ) |
        LC_ALL=C sort
}
_x_hashes() {
    local lane="$1" p
    ( cd "$lane" && find . -mindepth 1 \( -path ./target -o -path ./.git \) -prune -o -type f -print ) |
        LC_ALL=C sort |
        while IFS= read -r p; do
            printf '%s  %s\n' "$(sha256sum < "$lane/$p" | cut -d' ' -f1)" "$p"
        done
}

X_LANE="$(make_isolated_lane X-inert)"

git -C "$X_LANE" init -q
git -C "$X_LANE" config user.email "test@reify.test"
git -C "$X_LANE" config user.name "Test"

# Path set spans the walk's edges: a nested subdirectory, a name containing a
# space, and a dotfile. A find/touch walk that mishandles any of those would
# show up here as a vanished or altered path rather than as a silent survivor.
mkdir -p "$X_LANE/src" "$X_LANE/nested/deep"
printf 'target\n'          > "$X_LANE/.gitignore"
printf 'fn main() {}\n'    > "$X_LANE/src/main.rs"
printf 'pub fn lib() {}\n' > "$X_LANE/src/lib.rs"
printf 'pub fn deep() {}\n' > "$X_LANE/nested/deep/buried.rs"
printf 'spaced content\n'  > "$X_LANE/with space.txt"
printf 'dotfile content\n' > "$X_LANE/.hidden-config"
git -C "$X_LANE" add -A
git -C "$X_LANE" commit -q -m "init"

# Base: real artifact + sidecar so the cp stub has something to clone.
X_BASE_PARENT="$(_make_base X)"
X_BASE="$X_BASE_PARENT/target"
mkdir -p "$X_BASE/debug"
echo "base artifact" > "$X_BASE/debug/base_artifact.a"

# Non-empty pre-existing target/ → the replace path, not the create path.
mkdir -p "$X_LANE/target/debug"
echo "stale artifact" > "$X_LANE/target/debug/stale.a"

X_PATHS_BEFORE="$(_x_paths "$X_LANE")"
X_HASHES_BEFORE="$(_x_hashes "$X_LANE")"
X_HEAD_BEFORE="$(git -C "$X_LANE" rev-parse HEAD)"
X_REF_BEFORE="$(git -C "$X_LANE" symbolic-ref HEAD)"

# X4's positive control is only meaningful if the sources do NOT already carry
# the 2020 stamp. They were written moments ago, but assert it rather than
# assume it: a fixture that started at the epoch would make X4 vacuous.
X_MTIME_BEFORE="$(stat -c '%Y' "$X_LANE/src/main.rs")"
assert "X0: FIXTURE — sources start ABOVE the 2020 epoch (else X4 is vacuous)" \
    test "$X_MTIME_BEFORE" -gt "$EPOCH_2020"
assert "X0: FIXTURE — the lane really is a git repo with a resolvable HEAD" \
    test -n "$X_HEAD_BEFORE"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$X_BASE" "$X_LANE" --fresh-checkout

assert "X1: the seed run succeeded (exit 0)" test "$RC" -eq 0

# X2 — DELETION-INERT. The assertion whose absence let "the reset may delete a
# source file" stand unfalsified: the path SET is identical, so nothing
# vanished and nothing appeared.
assert "X2: the source-tree path set is IDENTICAL across --fresh-checkout" \
    bash -c '[ "$1" = "$2" ]' _ "$X_PATHS_BEFORE" "$(_x_paths "$X_LANE")"

# X3 — CONTENT-INERT. Set identity alone would still permit a rewrite in place.
assert "X3: every source file is byte-identical across --fresh-checkout" \
    bash -c '[ "$1" = "$2" ]' _ "$X_HASHES_BEFORE" "$(_x_hashes "$X_LANE")"

# X4 — POSITIVE CONTROL. Without it, a fixture where the seed never ran at all
# would satisfy X2/X3 trivially. The 2020 stamp proves the seed's
# `find "$LANE_DIR" ... -exec touch` walk really did traverse the very files
# X3 just proved unchanged — which is also the precise, and only, effect the
# reset has on a lane's source tree.
assert "X4: src/main.rs was stamped to the 2020 epoch (the walk really ran)" \
    test "$(stat -c '%Y' "$X_LANE/src/main.rs")" -eq "$EPOCH_2020"
assert "X4: ...so was the nested file" \
    test "$(stat -c '%Y' "$X_LANE/nested/deep/buried.rs")" -eq "$EPOCH_2020"
assert "X4: ...so was the spaced filename" \
    test "$(stat -c '%Y' "$X_LANE/with space.txt")" -eq "$EPOCH_2020"
assert "X4: ...and so was the dotfile" \
    test "$(stat -c '%Y' "$X_LANE/.hidden-config")" -eq "$EPOCH_2020"

# X5/X6 — the branch half of the same header claim: committed work lives on the
# lane's ref and the reset never moves it.
assert "X5: HEAD still points at the same commit" \
    bash -c '[ "$1" = "$2" ]' _ "$X_HEAD_BEFORE" "$(git -C "$X_LANE" rev-parse HEAD)"
assert "X6: the lane is still on the same branch" \
    bash -c '[ "$1" = "$2" ]' _ "$X_REF_BEFORE" "$(git -C "$X_LANE" symbolic-ref HEAD)"

# X7 — git's own view agrees: no tracked file is modified or deleted. This is
# the same question scripts/warm-lane-source-integrity.sh asks a live lane, so
# a regression here would surface there as a `deleted=` sentinel.
assert "X7: git reports no tracked source change after the reset" \
    bash -c '[ -z "$(git -C "$1" status --porcelain)" ]' _ "$X_LANE"

test_summary
