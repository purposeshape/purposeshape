#!/usr/bin/env bash
# run-all-bucket: pool
# pool: hermetic; every lane, base and stub is private to the run.
#
# The mtimes scripts/seed-warm-lane.sh leaves in a lane: the bulk stamp and the
# delta touch, how the delta's base commit resolves, the fail-closed git diff,
# the stale-stamp post-condition, the env!() relink, the build-script freshness
# references, and the refusal when no base resolves. It shares
# seed_warm_lane_harness_lib.sh with the other test_seed_warm_lane_*.sh suites.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh" ] || {
    echo "ERROR: seed_warm_lane_harness_lib.sh not found at $SCRIPT_DIR/seed_warm_lane_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/seed_warm_lane_harness_lib.sh
source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

echo "=== scripts/seed-warm-lane.sh: mtimes and the delta touch ==="

seed_suite_init test-seed-mtime

# ─────────────────────────────────────────────────────────────────────────────
# Block D — fresh-checkout mtime normalization (D5)
# Uses run_helper_real (real find + touch; stub cp + git).
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block D: fresh-checkout mtime (D5) ---"

# Fixture: a base_target_dir + a lane_dir with real source files and target/ + .git/
# Sidecar: no RUSTFLAGS/INVOCATION recorded (defaults "")
D_BASE_PARENT="$(_make_base D)"
D_BASE="$D_BASE_PARENT/target"
D_LANE="$(make_isolated_lane D-lane)"
mkdir -p "$D_BASE"
# Seed a build artifact so run_helper_real's /bin/cp -a propagates it to
# $D_LANE/target; allows D4 to assert that target/ files keep their mtime.
mkdir -p "$D_BASE/debug"
echo "artifact" > "$D_BASE/debug/artifact.a"
# Source files in lane_dir (these should be stamped to 2020-01-01)
mkdir -p "$D_LANE/src"
echo 'fn main() {}' > "$D_LANE/src/main.rs"
echo 'pub fn lib() {}' > "$D_LANE/src/lib.rs"
# .git/ files in lane_dir (pruned — must NOT be stamped)
mkdir -p "$D_LANE/.git"
echo '[core]' > "$D_LANE/.git/config"
# delta source file (will be passed via --touch; must be stamped to now)
D_DELTA="$D_LANE/src/changed.rs"
echo 'pub fn changed() {}' > "$D_DELTA"

# Record mtime of .git/config BEFORE the run (should be ~now; definitely > 2020)
D_GIT_MTIME_BEFORE="$(stat -c '%Y' "$D_LANE/.git/config")"

# A small sleep so "before" and "after" mtimes are distinguishable
sleep 1

# Run --fresh-checkout with real find/touch; pass D_DELTA via --touch
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$D_BASE" "$D_LANE" --fresh-checkout --touch "$D_DELTA"
assert "D0: script exits 0 (fresh-checkout succeeds)" test "$RC" -eq 0

# D1: source files are stamped to 2020-01-01 epoch
D1_MTIME_SRC="$(stat -c '%Y' "$D_LANE/src/main.rs")"
assert "D1: src/main.rs mtime == 2020-01-01 epoch ($EPOCH_2020)" \
    test "$D1_MTIME_SRC" -eq "$EPOCH_2020"

D1_MTIME_LIB="$(stat -c '%Y' "$D_LANE/src/lib.rs")"
assert "D1: src/lib.rs mtime == 2020-01-01 epoch ($EPOCH_2020)" \
    test "$D1_MTIME_LIB" -eq "$EPOCH_2020"

# D2: files under .git/ keep their original mtime (pruned — NOT stamped)
D2_GIT_MTIME_AFTER="$(stat -c '%Y' "$D_LANE/.git/config")"
assert "D2: .git/config mtime unchanged (pruned from bulk stamp)" \
    test "$D2_GIT_MTIME_AFTER" -eq "$D_GIT_MTIME_BEFORE"

# D3: delta file (--touch) is stamped to ~now (mtime > 2020-01-01 epoch)
D3_DELTA_MTIME="$(stat -c '%Y' "$D_DELTA")"
assert "D3: --touch delta file mtime > 2020-01-01 (stamped to now)" \
    test "$D3_DELTA_MTIME" -gt "$EPOCH_2020"

# D4: files under target/ keep their pre-clone mtime — find prunes target/ entirely.
# $D_BASE/debug/artifact.a was seeded above; run_helper_real's /bin/cp -a
# propagates it to $D_LANE/target/debug/artifact.a.
D4_TARGET_MTIME="$(stat -c '%Y' "$D_LANE/target/debug/artifact.a")"
assert "D4: target/debug/artifact.a mtime > 2020-01-01 (pruned from bulk stamp)" \
    test "$D4_TARGET_MTIME" -gt "$EPOCH_2020"

# DM1-DM5 — a --touch path that does not exist is warned and skipped, never
# created (task #7231). ONE invocation carries every shape a stale or mistyped
# --touch can take: a missing file under an existing dir, a missing parent, and a
# DANGLING symlink (a plain `touch` follows the link and creates its target).
# D_BASE is reused read-only as the clone source, exactly as D0 does.
DM_LANE="$(make_isolated_lane D-touchmiss)"
mkdir -p "$DM_LANE/src" "$DM_LANE/.git"
echo '[core]' > "$DM_LANE/.git/config"
DM_EXISTING="$DM_LANE/src/real.rs"
echo 'pub fn real() {}' > "$DM_EXISTING"
DM_MISSING="$DM_LANE/src/typo_missing.rs"           # parent exists, file absent
DM_MISSING_PARENT="$DM_LANE/no_such_dir/stale.rs"   # parent absent
DM_LINK="$DM_LANE/src/dangling.rs"
ln -s ghost_target.rs "$DM_LINK"
DM_LINK_TARGET="$DM_LANE/src/ghost_target.rs"       # what a following touch would create

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$D_BASE" "$DM_LANE" --fresh-checkout \
        --touch "$DM_EXISTING" --touch "$DM_MISSING" \
        --touch "$DM_MISSING_PARENT" --touch "$DM_LINK"

assert "DM1: a missing --touch path degrades the seed, never aborts it (exit 0, STDOUT is <lane>/target)" \
    bash -c '[ "$1" -eq 0 ] && [ "$2" = "$3" ]' _ "$RC" "$OUT" "$DM_LANE/target"
assert "DM2: a --touch path that does not exist is not created" \
    bash -c '[ ! -e "$1" ]' _ "$DM_MISSING"
assert "DM3: a dangling-symlink --touch path does not create the link's target" \
    bash -c '[ ! -e "$1" ] && [ -L "$2" ]' _ "$DM_LINK_TARGET" "$DM_LINK"
# Attributability, not wording: each skipped path is named on a [warn] line.
for _dm_skipped in "$DM_MISSING" "$DM_MISSING_PARENT" "$DM_LINK"; do
    assert "DM4: a [warn] line names the skipped --touch path ${_dm_skipped#"$DM_LANE"/}" \
        bash -c 'printf "%s\n" "$1" | grep -F "[warn]" | grep -qF -- "$2"' _ "$ERR_OUT" "$_dm_skipped"
done
DM_EXISTING_MTIME="$(stat -c '%Y' "$DM_EXISTING")"
assert "DM5: the existing --touch path listed beside the misses is still touched to now" \
    test "$DM_EXISTING_MTIME" -gt "$EPOCH_2020"

# DM6-DM7 — the counterpart of DM1-DM5: a `touch` that FAILS on a path that DOES
# exist must still abort the seed (empty STDOUT, so the caller rebuilds cold); it
# is never swallowed as a skip. Both delta sources (--touch and git diff) stamp
# through one helper, and a helper called from an `if` runs with errexit
# suspended, so that abort cannot be left to `set -e`. DM6 is the discriminating
# case: a --touch path has no second net. On the git-diff route the inv.9
# post-condition (_assert_no_stale_delta_stamp) would also refuse the unstamped
# path, so DM7 pins the OUTCOME there, not which of the two caught it.
# A PATH shim fails ONLY the plain single-operand `touch <path>` naming
# REIFY_TEST_TOUCH_FAIL_PATH (the delta touch); the multi-operand `-h -d` bulk
# stamp and every other touch reach the real /bin/touch.
DM_SHIM_DIR="$(mktemp -d "$_REAL_STUB_ROOT/touch-shim-XXXXXX")"
cat > "$DM_SHIM_DIR/touch" << 'DM_TOUCH_SHIM_EOF'
#!/usr/bin/env bash
if [ "$#" -eq 1 ] && [ "$1" = "${REIFY_TEST_TOUCH_FAIL_PATH:-}" ]; then
    echo "touch: cannot touch '$1': Permission denied" >&2
    exit 1
fi
exec /bin/touch "$@"
DM_TOUCH_SHIM_EOF
chmod +x "$DM_SHIM_DIR/touch"

DM6_LANE="$(make_isolated_lane D-touchfail)"
mkdir -p "$DM6_LANE/src"
DM6_PATH="$DM6_LANE/src/unstampable.rs"
echo 'pub fn unstampable() {}' > "$DM6_PATH"
reset_calls
PATH="$DM_SHIM_DIR:$PATH" REIFY_TEST_TOUCH_FAIL_PATH="$DM6_PATH" \
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$D_BASE" "$DM6_LANE" --fresh-checkout --touch "$DM6_PATH"
assert "DM6: a failing touch on an existing --touch path aborts the seed (exit non-zero, STDOUT empty)" \
    bash -c '[ "$1" -ne 0 ] && [ -z "$2" ]' _ "$RC" "$OUT"
assert "DM6: it is the delta touch of that very path that failed" \
    bash -c 'printf "%s\n" "$1" | grep -F "cannot touch" | grep -qF -- "$2"' _ "$ERR_OUT" "$DM6_PATH"

DM7_LANE="$(make_isolated_lane D-gitdeltafail)"
mkdir -p "$DM7_LANE/src"
DM7_PATH="$DM7_LANE/src/unstampable.rs"
echo 'pub fn unstampable() {}' > "$DM7_PATH"
reset_calls
PATH="$DM_SHIM_DIR:$PATH" REIFY_TEST_TOUCH_FAIL_PATH="$DM7_PATH" \
REIFY_TEST_GIT_DIFF_FILES="src/unstampable.rs" \
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$D_BASE" "$DM7_LANE" --fresh-checkout --base-commit shaX
assert "DM7: a failing touch on an existing git-delta path aborts the seed (exit non-zero, STDOUT empty)" \
    bash -c '[ "$1" -ne 0 ] && [ -z "$2" ]' _ "$RC" "$OUT"
assert "DM7: it is the delta touch of that very path that failed" \
    bash -c 'printf "%s\n" "$1" | grep -F "cannot touch" | grep -qF -- "$2"' _ "$ERR_OUT" "$DM7_PATH"

# ─────────────────────────────────────────────────────────────────────────────
# Block E — reset-in-place: NO bulk 2020-01-01 stamp (stub find+touch)
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block E: reset-in-place (no bulk stamp) ---"

# Fixture: a fresh base (sidecar with no RUSTFLAGS/INVOCATION) + a lane dir
E_BASE_PARENT="$(_make_base E)"
E_BASE="$E_BASE_PARENT/target"
E_LANE="$(make_isolated_lane E-lane)"
mkdir -p "$E_BASE"
mkdir -p "$E_LANE/src"
echo 'fn main() {}' > "$E_LANE/src/main.rs"

# E1: --reset-in-place exits 0
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$E_BASE" "$E_LANE" --reset-in-place
assert "E1: --reset-in-place exits 0" test "$RC" -eq 0

# E2: find was NOT invoked with a 2020-01-01 bulk stamp
# (the stub records every find call; if reset-in-place skips the bulk stamp,
# no find call with "2020-01-01" should appear)
assert "E2: find NOT called with 2020-01-01 bulk stamp (reset-in-place skips it)" \
    bash -c '! grep "^find" "$1" | grep -q "2020"' _ "$CALLS_FILE"

# E3: STDOUT is exactly <lane_dir>/target (success contract preserved)
assert "E3: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$E_LANE/target"'" ]' _ "$OUT"

# ─────────────────────────────────────────────────────────────────────────────
# Block J — authoritative base-commit resolution (esc-3468-75)
# Priority: CLI --base-commit > <base_target_dir>.basecommit (authoritative,
#   refresh-written, gen-bound). There are exactly these two tiers: the former
#   third, .warm-base-meta BASE_COMMIT, is deleted (task 9317), and J2/J4 pin
#   that a leftover .warm-base-meta resolves nothing.
# Uses run_helper (stubbed git so CALLS_FILE records the SHA passed to diff);
# J4 uses run_helper_real, because inv.13's refusal needs a real find.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block J: authoritative base-commit resolution ---"

# Shared: a lane dir for all J fixtures (git diff is stubbed, so we only need
# the directory to exist; no real git repo needed)
J_LANE="$(make_isolated_lane J-lane)"
# Create a file that the stubbed git diff "reports as changed" so we can assert
# the touch stub was called for it (REIFY_TEST_GIT_DIFF_FILES).
mkdir -p "$J_LANE/src"
echo 'fn main() {}' > "$J_LANE/src/diag.rs"

# ── J1: .basecommit present, no CLI --base-commit ──
# seed must use .basecommit (shaAUTH) for the git diff call.
J1_BASE_PARENT="$(_make_base J1)"
J1_BASE="$J1_BASE_PARENT/target"
mkdir -p "$J1_BASE"
# Authoritative .basecommit sibling of the resolved gen dir (BASE_TARGET_DIR)
printf 'shaAUTH' > "${J1_BASE}.basecommit"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_GIT_DIFF_FILES="src/diag.rs" \
    run_helper "$J1_BASE" "$J_LANE" --fresh-checkout
assert "J1: seed with .basecommit exits 0" test "$RC" -eq 0
assert "J1: git diff called with shaAUTH (authoritative .basecommit used)" \
    bash -c 'grep "^git" "$1" | grep -q "diff" | true; grep "^git" "$1" | grep "diff" | grep -q "shaAUTH"' _ "$CALLS_FILE"
assert "J1: touch stub called for diff file (delta-touch ran)" \
    bash -c 'grep "^touch" "$1" | grep -q "src/diag.rs"' _ "$CALLS_FILE"

# ── J2: .basecommit=shaAUTH is used; a leftover .warm-base-meta BASE_COMMIT=shaMETA is not ──
# A DIVERGENT legacy sidecar, written by hand as the deleted --record-base wrote
# it, sits beside the base. It is no tier at all now (task 9317).
J2_BASE_PARENT="$(_make_base J2)"
J2_BASE="$J2_BASE_PARENT/target"
J2_LANE="$(make_isolated_lane J2-lane)"
mkdir -p "$J2_BASE"
printf '%s\n' RUSTFLAGS= INVOCATION= BASE_COMMIT=shaMETA > "$J2_BASE_PARENT/.warm-base-meta"
# Authoritative stamp: shaAUTH (must win)
printf 'shaAUTH' > "${J2_BASE}.basecommit"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$J2_BASE" "$J2_LANE" --fresh-checkout
assert "J2: seed exits 0" test "$RC" -eq 0
assert "J2: git diff used shaAUTH (.basecommit)" \
    bash -c 'grep "^git" "$1" | grep "diff" | grep -q "shaAUTH"' _ "$CALLS_FILE"
assert "J2: git diff did NOT use shaMETA (the legacy sidecar is not read)" \
    bash -c '! grep "^git" "$1" | grep "diff" | grep -q "shaMETA"' _ "$CALLS_FILE"

# ── J3: CLI --base-commit shaCLI beats .basecommit (highest priority) ──
J3_BASE_PARENT="$(_make_base J3)"
J3_BASE="$J3_BASE_PARENT/target"
J3_LANE="$(make_isolated_lane J3-lane)"
mkdir -p "$J3_BASE"
# .basecommit present but CLI wins
printf 'shaAUTH' > "${J3_BASE}.basecommit"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$J3_BASE" "$J3_LANE" --fresh-checkout --base-commit shaCLI
assert "J3: seed with --base-commit exits 0" test "$RC" -eq 0
assert "J3: git diff used shaCLI (CLI --base-commit highest priority)" \
    bash -c 'grep "^git" "$1" | grep "diff" | grep -q "shaCLI"' _ "$CALLS_FILE"
assert "J3: git diff did NOT use shaAUTH (CLI beats .basecommit)" \
    bash -c '! grep "^git" "$1" | grep "diff" | grep -q "shaAUTH"' _ "$CALLS_FILE"

# ── J4: no .basecommit and a leftover .warm-base-meta BASE_COMMIT=shaLEGACY ⇒ NO base ──
# The legacy sidecar was tier 3 until task 9317 deleted it. With .basecommit
# absent and no --base-commit, seed now resolves no base at all, and the clone
# below records a prior compilation (.fingerprint), so inv.13 refuses. The
# attribution names exactly the two tiers and never the legacy sha.
J4_BASE_PARENT="$(_make_base J4)"
J4_BASE="$J4_BASE_PARENT/target"
J4_LANE="$(make_isolated_lane J4-lane)"
mkdir -p "$J4_BASE/debug/.fingerprint/somepkg-1111"
echo "artifact" > "$J4_BASE/debug/artifact.a"
echo "fp" > "$J4_BASE/debug/.fingerprint/somepkg-1111/lib-somepkg"
mkdir -p "$J4_LANE/src"
echo 'pub fn tracked() {}' > "$J4_LANE/src/tracked.rs"
printf '%s\n' RUSTFLAGS= INVOCATION= BASE_COMMIT=shaLEGACY > "$J4_BASE_PARENT/.warm-base-meta"
# No .basecommit file.

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$J4_BASE" "$J4_LANE" --fresh-checkout
assert "J4: a leftover .warm-base-meta BASE_COMMIT resolves no base ⇒ seed refuses (inv.13)" \
    test "$RC" -ne 0
assert "J4: STDOUT is EMPTY on the refusal" bash -c '[ -z "$1" ]' _ "$OUT"
assert "J4: inv.13's [error] attributes exactly the two tiers: (--base-commit absent, ${J4_BASE}.basecommit absent)" \
    bash -c 'printf "%s\n" "$1" | grep "\[error\]" | grep -qF "$2"' \
        _ "$ERR_OUT" "(--base-commit absent, ${J4_BASE}.basecommit absent)"
assert "J4: stderr never mentions shaLEGACY" \
    bash -c '! printf "%s\n" "$1" | grep -qF shaLEGACY' _ "$ERR_OUT"
assert "J4: git diff never received shaLEGACY" \
    bash -c '! grep "^git" "$1" | grep "diff" | grep -qF shaLEGACY' _ "$CALLS_FILE"

# (The former J5, an unresolved base symlink whose gen's .basecommit is
# unreachable through the link, is folded into Block B's B8
# (test_seed_warm_lane_guards.sh): the build-config
# guard now refuses that symlink before any base-commit resolution, task 9317.)

# ─────────────────────────────────────────────────────────────────────────────
# Block K — fail-closed delta-touch (esc-3468-75)
# A git diff non-zero exit must abort the seed (exit NON-ZERO, STDOUT EMPTY).
# An empty diff output (zero changed files) is a legitimate zero-change result
# and must succeed (exit 0).
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block K: fail-closed delta-touch ---"

# Shared fixture: a base dir + lane for all K cases
K_BASE_PARENT="$(_make_base K)"
K_BASE="$K_BASE_PARENT/target"
mkdir -p "$K_BASE"

# ── K1: git diff fails → seed exits NON-ZERO, STDOUT EMPTY (fail-closed) ──
K1_LANE="$(make_isolated_lane K1-lane)"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_GIT_DIFF_FAIL=1 \
    run_helper "$K_BASE" "$K1_LANE" --fresh-checkout --base-commit shaX
assert "K1: git-diff failure causes seed to exit non-zero (fail-closed)" \
    test "$RC" -ne 0
assert "K1: STDOUT is EMPTY on git-diff failure (no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "K1: stderr names the git-diff failure" \
    bash -c 'printf "%s\n" "$1" | grep -qiE "git.?diff|diff.*fail"' _ "$ERR_OUT"

# ── K2: empty diff output (zero changed files) exits 0 (not an error) ──
# REIFY_TEST_GIT_DIFF_FILES="" + REIFY_TEST_GIT_DIFF_FAIL unset → diff returns ""
K2_LANE="$(make_isolated_lane K2-lane)"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_GIT_DIFF_FILES="" \
    run_helper "$K_BASE" "$K2_LANE" --fresh-checkout --base-commit shaX
assert "K2: empty diff output exits 0 (zero-change seed is not a failure)" \
    test "$RC" -eq 0
assert "K2: STDOUT is <lane>/target on empty-diff success" \
    bash -c '[ "$1" = "'"$K2_LANE/target"'" ]' _ "$OUT"

# ─────────────────────────────────────────────────────────────────────────────
# Block L — seed-time stale-stamp post-condition (_assert_no_stale_delta_stamp)
# After the delta-touch, no file listed by git diff --name-only that exists in
# the lane may still carry the 2020-01-01 bulk-stamp epoch.
#
# L1: RED via run_helper (stubbed touch no-ops) — a lane file pre-stamped to
#     2020 stays at 2020 after the no-op touch → post-condition fires → exit
#     NON-ZERO, STDOUT EMPTY.
# L2: GREEN control via run_helper_real (real touch) — same setup but real
#     touch re-stamps the file to now → post-condition passes → exit 0.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block L: seed-time stale-stamp post-condition ---"

# Shared base fixture
L_BASE_PARENT="$(_make_base L)"
L_BASE="$L_BASE_PARENT/target"
mkdir -p "$L_BASE"

# ── L1: stubbed run_helper — touch no-ops → file stays at 2020 → RED ──────
L1_LANE="$(make_isolated_lane L1-lane)"
mkdir -p "$L1_LANE/src"
# Pre-stamp diagnostics.rs to 2020-01-01T00:00:00 (the bulk-stamp epoch)
touch -d "2020-01-01T00:00:00" "$L1_LANE/src/diagnostics.rs"
L1_MTIME="$(stat -c '%Y' "$L1_LANE/src/diagnostics.rs")"
# Confirm the pre-stamp matches the expected epoch
assert "L1: pre-stamp: diagnostics.rs mtime == stale epoch (test fixture check)" \
    test "$L1_MTIME" -eq "$STALE_EPOCH"

# git diff reports diagnostics.rs as changed; stubbed touch no-ops so it stays at 2020
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    REIFY_TEST_GIT_DIFF_FILES="src/diagnostics.rs" \
    run_helper "$L_BASE" "$L1_LANE" --fresh-checkout --base-commit shaX
assert "L1: stubbed-touch seed exits NON-ZERO (stale-stamp post-condition fired)" \
    test "$RC" -ne 0
assert "L1: STDOUT is EMPTY (fail-closed, no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "L1: stderr names the violating stale path" \
    bash -c 'printf "%s\n" "$1" | grep -q "diagnostics.rs"' _ "$ERR_OUT"

# ── L2: run_helper_real — real touch re-stamps → post-condition passes → GREEN ──
L2_LANE="$(make_isolated_lane L2-lane)"
# Seed base with a real file so run_helper_real's /bin/cp -a propagates something
mkdir -p "$L_BASE/debug"
echo "artifact" > "$L_BASE/debug/artifact.a"
mkdir -p "$L2_LANE/src"
# Pre-stamp to 2020 (real touch will bring it to now during delta-touch)
touch -d "2020-01-01T00:00:00" "$L2_LANE/src/diagnostics.rs"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    REIFY_TEST_GIT_DIFF_FILES="src/diagnostics.rs" \
    run_helper_real "$L_BASE" "$L2_LANE" --fresh-checkout --base-commit shaX
assert "L2: real-touch seed exits 0 (post-condition passes after real touch)" \
    test "$RC" -eq 0
assert "L2: STDOUT is <lane>/target (success contract)" \
    bash -c '[ "$1" = "'"$L2_LANE/target"'" ]' _ "$OUT"
# Verify diagnostics.rs was actually re-stamped to now (> stale epoch)
L2_MTIME="$(stat -c '%Y' "$L2_LANE/src/diagnostics.rs")"
assert "L2: diagnostics.rs mtime > stale epoch after real touch (not 2020 anymore)" \
    test "$L2_MTIME" -gt "$STALE_EPOCH"

# ─────────────────────────────────────────────────────────────────────────────
# Block N — env!()-baked-path test relink on buildroot mismatch (task 4983)
# Uses run_helper_real (real find/touch; stub cp/git) + the Block-D EPOCH_2020
# fixture pattern.  Detects env!() path-baking macros (CARGO_MANIFEST_DIR et al)
# in seeded tests/ and benches/ sources and relinks (touches to now) ONLY those
# when the recorded build-worktree (<base>.buildroot) differs from (or is absent
# for) the consuming lane — so cargo recompiles+relinks just the affected test/
# bench binaries, re-baking the lane's own CARGO_MANIFEST_DIR (esc-4906-57).
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block N: env!()-baked-path test relink on buildroot mismatch ---"

# N: DIFFER fixture — recorded .buildroot points at a DIFFERENT worktree than
# the consuming lane, so the relink must fire.
N_BASE_PARENT="$(_make_base N)"
N_BASE="$N_BASE_PARENT/target"
N_LANE="$(make_isolated_lane N-lane)"
mkdir -p "$N_BASE"
# Recorded build-worktree is a DIFFERENT (nonexistent) path — the differ branch.
printf '%s' "/nonexistent/other-build-worktree" > "${N_BASE}.buildroot"

# Fixture sources: an env!()-bearing tests/ file (must relink), a plain tests/
# file with no macro (must stay untouched — macro-only scope), and a src/ file
# WITH the macro (must stay untouched — no lib rlib cascade).
mkdir -p "$N_LANE/crates/foo/tests" "$N_LANE/crates/foo/src"
cat > "$N_LANE/crates/foo/tests/env_probe.rs" <<'RS_EOF'
#[test]
fn probe() {
    let _ = env!("CARGO_MANIFEST_DIR");
}
RS_EOF
# bin_probe_*: each holds ONLY its own CARGO_BIN_EXE_<name> macro (no
# CARGO_MANIFEST_DIR), so no other regex alternative can relink it and let
# N2b/N2c pass vacuously.
cat > "$N_LANE/crates/foo/tests/bin_probe_hyphen.rs" <<'RS_EOF'
#[test]
fn bin_probe_hyphen() {
    let _ = env!("CARGO_BIN_EXE_my-tool");
}
RS_EOF
cat > "$N_LANE/crates/foo/tests/bin_probe_underscore.rs" <<'RS_EOF'
#[test]
fn bin_probe_underscore() {
    let _ = env!("CARGO_BIN_EXE_my_tool");
}
RS_EOF
cat > "$N_LANE/crates/foo/tests/plain.rs" <<'RS_EOF'
#[test]
fn plain() {
    assert_eq!(1 + 1, 2);
}
RS_EOF
# comment_only / concat_continuation / trailing_comment pin which lines the
# relink ERE skips: only a line whose first non-blank characters are `//`
# (`//`, `///`, `//!`, any indent), which can never bake a path.  A code line
# is never skipped, even when its macro sits in a trailing comment (fail-safe).
cat > "$N_LANE/crates/foo/tests/comment_only.rs" <<'RS_EOF'
//! env!("OUT_DIR")
// env!("CARGO_MANIFEST_DIR")
#[test]
fn comment_only() {
    /// env!("CARGO_BIN_EXE_my-tool")
	// env!("CARGO_TARGET_TMPDIR")
    assert_eq!(1 + 1, 2);
}
RS_EOF
cat > "$N_LANE/crates/foo/tests/concat_continuation.rs" <<'RS_EOF'
const P: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/x"
);
RS_EOF
cat > "$N_LANE/crates/foo/tests/trailing_comment.rs" <<'RS_EOF'
#[test]
fn trailing_comment() {
    let _ = 1; // env!("CARGO_MANIFEST_DIR")
}
RS_EOF
cat > "$N_LANE/crates/foo/src/lib.rs" <<'RS_EOF'
pub const MANIFEST_DIR: &str = env!("CARGO_MANIFEST_DIR");
RS_EOF
mkdir -p "$N_LANE/target" "$N_LANE/.git"

# Snapshot byte content of env_probe.rs BEFORE the seed (N5 asserts mtime-only
# touch — no content diff, so git stays clean).
N_SNAPSHOT="$(mktemp /tmp/test-seed-N-snapshot-XXXXXX)"
_TMPDIRS+=("$N_SNAPSHOT")
cp "$N_LANE/crates/foo/tests/env_probe.rs" "$N_SNAPSHOT"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$N_BASE" "$N_LANE" --fresh-checkout

# N1: exit 0
assert "N1: differ-buildroot seed exits 0" test "$RC" -eq 0

# N2: env!()-bearing tests/ file was RELINKED (mtime > 2020 epoch)
N2_MTIME="$(stat -c '%Y' "$N_LANE/crates/foo/tests/env_probe.rs")"
assert "N2: tests/env_probe.rs mtime > 2020 epoch (relinked on buildroot differ)" \
    test "$N2_MTIME" -gt "$EPOCH_2020"

# N2b/N2c: CARGO_BIN_EXE_<name> is relinked whether <name> carries a hyphen
# (cargo bin names may: reify-audit, reify-gui) or only underscores.
N2B_MTIME="$(stat -c '%Y' "$N_LANE/crates/foo/tests/bin_probe_hyphen.rs")"
assert "N2b: tests/bin_probe_hyphen.rs mtime > 2020 epoch (hyphenated CARGO_BIN_EXE_<name> relinked on buildroot differ)" \
    test "$N2B_MTIME" -gt "$EPOCH_2020"
N2C_MTIME="$(stat -c '%Y' "$N_LANE/crates/foo/tests/bin_probe_underscore.rs")"
assert "N2c: tests/bin_probe_underscore.rs mtime > 2020 epoch (underscore CARGO_BIN_EXE_<name> still relinked on buildroot differ)" \
    test "$N2C_MTIME" -gt "$EPOCH_2020"

# N3: plain tests/ file (no macro) stays at the bulk-stamp epoch (scope: macro-only)
N3_MTIME="$(stat -c '%Y' "$N_LANE/crates/foo/tests/plain.rs")"
assert "N3: tests/plain.rs mtime == 2020 epoch (no macro -> untouched)" \
    test "$N3_MTIME" -eq "$EPOCH_2020"

# N4: src/ file WITH the macro stays at the bulk-stamp epoch (scope: tests/+benches/ only)
N4_MTIME="$(stat -c '%Y' "$N_LANE/crates/foo/src/lib.rs")"
assert "N4: src/lib.rs mtime == 2020 epoch (src/ pruned -> no lib rlib cascade)" \
    test "$N4_MTIME" -eq "$EPOCH_2020"

# N5: byte content of the relinked file is IDENTICAL (mtime-only touch, git stays clean)
assert "N5: tests/env_probe.rs byte content unchanged (mtime-only touch)" \
    cmp -s "$N_SNAPSHOT" "$N_LANE/crates/foo/tests/env_probe.rs"

# N10: macros named only on `//`-led lines (any indent, incl. a tab) -> untouched
N10_MTIME="$(stat -c '%Y' "$N_LANE/crates/foo/tests/comment_only.rs")"
assert "N10: tests/comment_only.rs mtime == 2020 epoch (\`//\`-led mentions only -> untouched)" \
    test "$N10_MTIME" -eq "$EPOCH_2020"

# N11: a concat! continuation line that opens with env!( is relinked
N11_MTIME="$(stat -c '%Y' "$N_LANE/crates/foo/tests/concat_continuation.rs")"
assert "N11: tests/concat_continuation.rs mtime > 2020 epoch (line-start env!( continuation relinked)" \
    test "$N11_MTIME" -gt "$EPOCH_2020"

# N12: a code line is never skipped, even when the macro is in its trailing comment
N12_MTIME="$(stat -c '%Y' "$N_LANE/crates/foo/tests/trailing_comment.rs")"
assert "N12: tests/trailing_comment.rs mtime > 2020 epoch (code line with trailing comment relinked; fail-safe)" \
    test "$N12_MTIME" -gt "$EPOCH_2020"

# N: EQUAL fixture — recorded .buildroot content == realpath(consuming lane),
# so the relink must be SKIPPED (base was already built under this lane's own
# worktree path — re-baking would be a no-op).
N_EQ_BASE_PARENT="$(_make_base N-eq)"
N_EQ_BASE="$N_EQ_BASE_PARENT/target"
N_EQ_LANE="$(make_isolated_lane N-eq-lane)"
mkdir -p "$N_EQ_BASE"
# Recorded build-worktree EQUALS the consuming lane's own realpath.
printf '%s' "$(realpath -m "$N_EQ_LANE")" > "${N_EQ_BASE}.buildroot"

mkdir -p "$N_EQ_LANE/crates/foo/tests"
cat > "$N_EQ_LANE/crates/foo/tests/env_probe.rs" <<'RS_EOF'
#[test]
fn probe() {
    let _ = env!("CARGO_MANIFEST_DIR");
}
RS_EOF
mkdir -p "$N_EQ_LANE/target" "$N_EQ_LANE/.git"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$N_EQ_BASE" "$N_EQ_LANE" --fresh-checkout

# N6: exit 0
assert "N6: equal-buildroot seed exits 0" test "$RC" -eq 0

# N7: env!()-bearing tests/ file stays at 2020 epoch (skip branch — recorded
# buildroot equals the consuming lane, so relink is skipped).
N7_MTIME="$(stat -c '%Y' "$N_EQ_LANE/crates/foo/tests/env_probe.rs")"
assert "N7: tests/env_probe.rs mtime == 2020 epoch (buildroot equal -> skip)" \
    test "$N7_MTIME" -eq "$EPOCH_2020"

# N: ABSENT fixture — NO .buildroot sidecar present at all (pre-stamp / initial
# base). Fail-safe: relink still fires — uncertain provenance is treated the
# same as a confirmed mismatch.
N_ABS_BASE_PARENT="$(_make_base N-abs)"
N_ABS_BASE="$N_ABS_BASE_PARENT/target"
N_ABS_LANE="$(make_isolated_lane N-abs-lane)"
mkdir -p "$N_ABS_BASE"
# No ${N_ABS_BASE}.buildroot written.

mkdir -p "$N_ABS_LANE/crates/foo/tests"
cat > "$N_ABS_LANE/crates/foo/tests/env_probe.rs" <<'RS_EOF'
#[test]
fn probe() {
    let _ = env!("CARGO_MANIFEST_DIR");
}
RS_EOF
mkdir -p "$N_ABS_LANE/target" "$N_ABS_LANE/.git"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$N_ABS_BASE" "$N_ABS_LANE" --fresh-checkout

# N8: exit 0
assert "N8: absent-buildroot seed exits 0" test "$RC" -eq 0

# N9: env!()-bearing tests/ file IS relinked (mtime > 2020 epoch) even though no
# .buildroot sidecar exists — absent-stamp fail-safe still relinks.
N9_MTIME="$(stat -c '%Y' "$N_ABS_LANE/crates/foo/tests/env_probe.rs")"
assert "N9: tests/env_probe.rs mtime > 2020 epoch (buildroot absent -> fail-safe relink)" \
    test "$N9_MTIME" -gt "$EPOCH_2020"

# N13: the test-path-baked-at-compile-time* rows of
# tests/infra/adoption-ratchet.manifest count what this relink touches, so each
# row's ERE must be the seed's _ENV_PATH_MACRO_RE in the ratchet engine's
# portable dialect, which has no [:class:]: [[:space:]] alone is ' ', and
# [:space:] inside a bracket is ' '. A macro added to the seed alone would let
# new bakes of it regrow the relink list with no ratchet red. The rows are read
# through the engine's own parser.
N13_SEED_ERE="$(sed -n "s/^ *_ENV_PATH_MACRO_RE='\(.*\)'$/\1/p" "$SCRIPT")"
N13_WANT="${N13_SEED_ERE//'[[:space:]]'/ }"
N13_WANT="${N13_WANT//'[:space:]'/ }"
N13_ROWS_RC=0
N13_ROWS="$(python3 -B - "$SCRIPT_DIR" <<'PY'
import sys
sys.path.insert(0, sys.argv[1])
from adoption_ratchet import DEFAULT_MANIFEST, load_manifest
for row in load_manifest(DEFAULT_MANIFEST):
    if row.pattern_id.startswith("test-path-baked-at-compile-time"):
        print(f"{row.pattern_id}\t{row.pattern.pattern}")
PY
)" || N13_ROWS_RC=$?
assert "N13a: seed's _ENV_PATH_MACRO_RE extracted" test -n "$N13_SEED_ERE"
assert "N13b: adoption-ratchet manifest parsed (rc=$N13_ROWS_RC)" test "$N13_ROWS_RC" -eq 0
assert "N13c: adoption-ratchet manifest holds a test-path-baked-at-compile-time row" \
    test -n "$N13_ROWS"
while IFS=$'\t' read -r N13_ID N13_ERE; do
    if [ "$N13_ERE" != "$N13_WANT" ]; then
        echo "  N13d: row '$N13_ID' ERE:        $N13_ERE"
        echo "  N13d: seed ERE, portable form: $N13_WANT"
    fi
    assert "N13d: adoption-ratchet row '$N13_ID' restates the seed's relink ERE" \
        test "$N13_ERE" = "$N13_WANT"
done <<< "$N13_ROWS"

# ─────────────────────────────────────────────────────────────────────────────
# Block S — relocation sweep must not advance build-script freshness references
# (task 5630). Uses run_helper_real (real cp/find/touch + stub git), mirroring
# Block P's fixture recipe (test_seed_warm_lane_build_dir.sh) and Block L's
# "pre-stamp to an explicit timestamp,
# assert the exact mtime after the run" technique.
#
# Contract under test: no seed step may leave a build-script replay file
# (target/**/build/<pkg>-<hash>/output) at or after a delta-touched source's
# mtime. The normative statement, the measured cargo repro behind it, and the
# operator remedy live in ONE place — docs/prds/warm-lane-pool-cow-seeding.md
# §9.5 inv.12 — deliberately NOT restated here (G7 no-lockstep-duplication).
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block S: relocation sweep preserves build-script freshness refs (task 5630) ---"

S_FOREIGN="/tmp/foreign-buildroot-S5630"

S_BASE_PARENT="$(_make_base S)"
S_BASE="$S_BASE_PARENT/target"
S_LANE="$(make_isolated_lane S-lane)"
printf '%s' "$S_FOREIGN" > "${S_BASE}.buildroot"

# A `cc`/`cxx_build`-shaped build dir: `output` carries an OUT_DIR-absolute
# rustc-link-search (which is why occt/openvdb/eval are rewritten in a real
# lane, while gmsh/conformance — emitting only /opt/reify-deps paths — are not)
# alongside the rerun-if-changed line whose staleness `output`'s mtime gates.
mkdir -p "$S_BASE/debug/build/fakecc-1111"
cat > "$S_BASE/debug/build/fakecc-1111/output" <<EOF
cargo:rerun-if-changed=crates/k/cpp/wrapper.cpp
cargo:rustc-link-search=native=$S_FOREIGN/target/debug/build/fakecc-1111/out
EOF
printf '%s' "$S_FOREIGN/target/debug/build/fakecc-1111/out" \
    > "$S_BASE/debug/build/fakecc-1111/root-output"

# Pre-stamp both replay files to a fixed PAST timestamp and capture it at FULL
# precision. This makes every assertion below an exact comparison — no sleep, no
# dependence on wall-clock granularity (Block L's technique). /bin/cp -a in the
# run_helper_real cp stub preserves sub-second mtimes, so the lane copy inherits
# this stamp exactly and only the sed can move it.
#
# The .123456789 fraction is LOAD-BEARING, not decoration: cargo compares mtimes
# at nanosecond resolution, so a restore that truncates to whole seconds
# (stat '%Y' + touch -d @epoch) must FAIL S1c. On a zero-nanosecond fixture such
# a restore would pass unnoticed, leaving half the contract unpinned.
touch -d "2024-06-01 00:00:00.123456789" "$S_BASE/debug/build/fakecc-1111/output" \
                                         "$S_BASE/debug/build/fakecc-1111/root-output"
S_OUTPUT_MTIME="$(stat -c '%y' "$S_BASE/debug/build/fakecc-1111/output")"
S_ROOT_OUTPUT_MTIME="$(stat -c '%y' "$S_BASE/debug/build/fakecc-1111/root-output")"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$S_BASE" "$S_LANE" --fresh-checkout

S_LANE_RP="$(realpath -m "$S_LANE")"
S_LANE_OUTPUT="$S_LANE/target/debug/build/fakecc-1111/output"
S_LANE_ROOT_OUTPUT="$S_LANE/target/debug/build/fakecc-1111/root-output"

# S1a: success contract
assert "S1a: --fresh-checkout exits 0 (relocation sweep ran)" test "$RC" -eq 0

# S1b: REGRESSION PIN — the task-5126 relocation itself must still work. Without
# this, "preserve the mtime" could be trivially satisfied by not rewriting at all.
assert "S1b: build/fakecc-1111/output contains the LANE root prefix (relocation still works)" \
    bash -c 'grep -qF "$1" "$2"' _ "$S_LANE_RP" "$S_LANE_OUTPUT"
assert "S1b: build/fakecc-1111/output no longer contains the FOREIGN root" \
    bash -c '! grep -qF "$1" "$2"' _ "$S_FOREIGN" "$S_LANE_OUTPUT"
assert "S1b: build/fakecc-1111/root-output reads the lane's OUT_DIR (no FOREIGN substring)" \
    bash -c '[ "$(cat "$1")" = "'"$S_LANE_RP"'/target/debug/build/fakecc-1111/out" ]' \
    _ "$S_LANE_ROOT_OUTPUT"

# S1c: THE NEW CONTRACT — the rewrite must NOT advance the freshness reference.
# Compared at FULL precision (stat '%y', nanoseconds included), never '%Y': a
# whole-second-truncated restore still leaves cargo mis-gating inside that second.
S1C_OUTPUT_MTIME="$(stat -c '%y' "$S_LANE_OUTPUT")"
assert "S1c: rewritten output KEEPS its pre-sed mtime to the NANOSECOND ($S_OUTPUT_MTIME) — sed must not advance cargo's freshness reference" \
    bash -c '[ "$1" = "$2" ]' _ "$S1C_OUTPUT_MTIME" "$S_OUTPUT_MTIME"

S1C_ROOT_OUTPUT_MTIME="$(stat -c '%y' "$S_LANE_ROOT_OUTPUT")"
assert "S1c: rewritten root-output KEEPS its pre-sed mtime to the NANOSECOND ($S_ROOT_OUTPUT_MTIME)" \
    bash -c '[ "$1" = "$2" ]' _ "$S1C_ROOT_OUTPUT_MTIME" "$S_ROOT_OUTPUT_MTIME"

# ── S2: fail-closed post-condition — a build-script `output` that is NEWER than
# a delta-touched tracked source must ABORT the seed, not ship a lane cargo will
# mis-gate. This deliberately SYNTHESISES the inversion (base `output` stamped
# into the future) so the guard itself is tested rather than the happy path;
# mtime preservation alone cannot catch an inversion that was already baked into
# the base. Same precedent as _assert_no_stale_delta_stamp, which shipped
# alongside the _touch_git_delta fix in esc-3468-75: a silently-wrong mtime is a
# FALSE GREEN, the failure class no downstream test can catch by construction.
# ─────────────────────────────────────────────────────────────────────────────
_s_make_fixture() {
    # <prefix> <output_touch_stamp> — echoes "<base>|<lane>|<delta_path>".
    #
    # The base parent (_make_base) and the lane (make_isolated_lane) are both
    # minted under $_LANE_ROOT, NOT bare /tmp: every call site reads this
    # function's stdout via command substitution
    # (IFS='|' read ... <<< "$(_s_make_fixture ...)"), so a `_TMPDIRS+=(...)`
    # here would be silently discarded when the subshell exits. Both
    # constructors register nothing; the root, one _TMPDIRS entry reclaimed by
    # the EXIT trap, reclaims them.
    local prefix="$1" stamp="$2" parent base lane delta
    parent="$(_make_base "$prefix")"
    base="$parent/target"
    lane="$(make_isolated_lane "$prefix-lane")"
    printf '%s' "$S_FOREIGN" > "${base}.buildroot"
    mkdir -p "$base/debug/build/fakecc-1111"
    cat > "$base/debug/build/fakecc-1111/output" <<EOF
cargo:rerun-if-changed=crates/k/cpp/wrapper.cpp
cargo:rustc-link-search=native=$S_FOREIGN/target/debug/build/fakecc-1111/out
EOF
    touch -d "$stamp" "$base/debug/build/fakecc-1111/output"
    # The delta: a tracked source the caller passes via --touch, i.e. exactly
    # the `cargo:rerun-if-changed` path baked into `output` above.
    delta="$lane/crates/k/cpp/wrapper.cpp"
    mkdir -p "$(dirname "$delta")"
    echo '// wrapper' > "$delta"
    printf '%s|%s|%s' "$base" "$lane" "$delta"
}

# S2 RED arm: base `output` pre-stamped one hour into the FUTURE.
IFS='|' read -r S2_BASE S2_LANE S2_DELTA \
    <<< "$(_s_make_fixture S2 "$(date -d 'now + 1 hour' '+%Y-%m-%d %H:%M:%S')")"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$S2_BASE" "$S2_LANE" --fresh-checkout --touch "$S2_DELTA"

assert "S2a: seed exits NON-zero when a build-script output is newer than a delta-touched source" \
    test "$RC" -ne 0
assert "S2b: STDOUT is EMPTY on the freshness-inversion abort (caller falls back to a cold rebuild)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
# Both path assertions are scoped to [error]-level lines. The guard's SUCCESS
# info line names the very same two paths, so an unscoped grep over all of stderr
# passes even when the guard did not fire at all (measured against a mutant).
assert "S2c: an [error] line names the offending build-script output path" \
    bash -c 'printf "%s\n" "$1" | grep "\[error\]" | grep -qF "$2"' _ "$ERR_OUT" \
    "$S2_LANE/target/debug/build/fakecc-1111/output"
assert "S2c: an [error] line names the delta path that is not newer than it" \
    bash -c 'printf "%s\n" "$1" | grep "\[error\]" | grep -qF "$2"' _ "$ERR_OUT" "$S2_DELTA"

# S2 POSITIVE CONTROL: identical fixture except `output` carries the ordinary
# past (base-build) stamp. Proves the guard does not fire on the normal path —
# without this, S2a-c would also pass if the seed simply always aborted.
IFS='|' read -r S2P_BASE S2P_LANE S2P_DELTA \
    <<< "$(_s_make_fixture S2p "2024-06-01T00:00:00")"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$S2P_BASE" "$S2P_LANE" --fresh-checkout --touch "$S2P_DELTA"

assert "S2d: positive control: past-stamped output + same delta exits 0 (guard does not over-fire)" \
    test "$RC" -eq 0
assert "S2d: positive control: STDOUT is exactly <lane>/target" \
    bash -c '[ "$1" = "$2" ]' _ "$OUT" "$S2P_LANE/target"

# ── S2e/S2f: the TIE and SUB-SECOND boundaries — the one behavioural difference
# that motivates comparing with bash's `-nt` instead of `stat -c '%Y'` integers.
# S2a-d above sit an hour / two years away from the boundary, so an integer-%Y
# refactor would keep them all green while re-opening exactly the same-second and
# sub-second inversion holes cargo still mis-gates on (§9.5 inv.12).
#
# WHY the delta path here is itself a replay file: the seed stamps every delta
# path to NOW (`_touch_explicit_delta`'s plain `touch`, no -d), so a fixture
# CANNOT pre-arrange a tie against a base-stamped `output` — the pre-stamp is
# overwritten during the run. Passing the lane's own `output` via --touch makes
# the oldest delta and the newest `output` the SAME inode, which is a tie by
# construction and needs no wall-clock luck. Artificial as a delta path, exact as
# an operator pin.
IFS='|' read -r S2T_BASE S2T_LANE S2T_DELTA \
    <<< "$(_s_make_fixture S2t "2024-06-01 00:00:00.123456789")"
S2T_OUTPUT="$S2T_LANE/target/debug/build/fakecc-1111/output"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$S2T_BASE" "$S2T_LANE" --fresh-checkout --touch "$S2T_OUTPUT"

assert "S2e: EXACT TIE (oldest delta IS the newest output) aborts — cargo's comparison is strict >, so equal is NOT newer" \
    test "$RC" -ne 0
assert "S2e: tie abort leaves STDOUT empty (cold-rebuild fallback)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "S2e: tie abort names the offending build-script output path on an [error] line" \
    bash -c 'printf "%s\n" "$1" | grep "\[error\]" | grep -qF "$2"' _ "$ERR_OUT" "$S2T_OUTPUT"

# S2f: STRICT SUB-SECOND inversion between two DISTINCT files — output newer
# than the delta by MILLISECONDS, not seconds. Built from the seed's own two
# separate touch phases rather than one multi-file `touch`: coreutils resolves
# UTIME_NOW once per `touch` invocation, so `touch a b` stamps BOTH paths with
# the identical nanosecond value (measured) — a tie, i.e. S2e again. Instead the
# source goes through the earlier explicit --touch phase and the replay file
# through the LATER git-delta phase (a `git diff` subprocess apart), so
# output > delta strictly, inside the same second.
# This is the arm an integer-%Y comparison would wave through (equal seconds)
# while `-nt` aborts. The phase ORDER makes the abort unconditional: if the two
# phases straddle a second boundary the arm merely degenerates into S2a's
# whole-second inversion and still aborts, so it can never flake.
IFS='|' read -r S2S_BASE S2S_LANE S2S_DELTA \
    <<< "$(_s_make_fixture S2s "2024-06-01 00:00:00.123456789")"
S2S_OUTPUT="$S2S_LANE/target/debug/build/fakecc-1111/output"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    REIFY_TEST_GIT_DIFF_FILES="target/debug/build/fakecc-1111/output" \
    run_helper_real "$S2S_BASE" "$S2S_LANE" --fresh-checkout \
        --touch "$S2S_DELTA" --base-commit shaS2s

# Log the measured pair so a reader can see WHICH regime the arm exercised on
# this run: same second + strictly later output ns = the discriminating case;
# identical ns = the S2e tie; different seconds = the degenerate S2a case. All
# three must abort. Diagnostic only — never gating.
echo "    S2f measured: delta=$(stat -c '%y' "$S2S_DELTA" 2>/dev/null || echo '<gone>') output=$(stat -c '%y' "$S2S_OUTPUT" 2>/dev/null || echo '<gone>')"

assert "S2f: SUB-SECOND inversion (delta touched MILLISECONDS before the output) aborts" \
    test "$RC" -ne 0
assert "S2f: sub-second abort leaves STDOUT empty (cold-rebuild fallback)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "S2f: sub-second abort names BOTH the output and the delta path on [error] lines" \
    bash -c 'e="$(printf "%s\n" "$1" | grep "\[error\]")"
             printf "%s\n" "$e" | grep -qF "$2" && printf "%s\n" "$e" | grep -qF "$3"' \
    _ "$ERR_OUT" "$S2S_OUTPUT" "$S2S_DELTA"

# ── S3: a --fresh-checkout that resolves NO delta-touch base must SAY SO. Both
# tiers of the resolution (--base-commit / <base>.basecommit; task 9317 deleted
# the third, .warm-base-meta BASE_COMMIT) coming back empty means nothing is delta-touched,
# so every tracked source keeps the 2020-01-01 bulk stamp and cannot out-date
# any cloned build artifact — the same freshness inversion S1/S2 target, reached
# by a different route. Today that condition is COMPLETELY SILENT: the
# `if [ -n "$EFFECTIVE_BASE_COMMIT" ]` block simply has no else.
#
# Scope note: this asserts a warn ONLY, and S3b pins that the warn stays purely
# additive. The ruling that question was awaiting landed as §9.5 inv.13 (task
# 5632): a no-base seed now REFUSES — but only when the clone carries recorded
# prior compilations for the bulk stamp to wrongly re-Freshen. S3's fixture
# deliberately carries NO .fingerprint dir, so it stays BELOW inv.13's hazard
# gate and keeps asserting the accept path unchanged. That makes S3a/S3b the
# below-threshold CONTROL for Block U's U1; see Block U for the refusal arms.
# ─────────────────────────────────────────────────────────────────────────────
# No ${S3_BASE}.basecommit stamp is written and no --base-commit flag is
# passed below. Both tiers resolve empty.
S3_BASE_PARENT="$(_make_base S3)"
S3_BASE="$S3_BASE_PARENT/target"
S3_LANE="$(make_isolated_lane S3-lane)"
mkdir -p "$S3_BASE/debug"
echo "artifact" > "$S3_BASE/debug/artifact.a"
mkdir -p "$S3_LANE/src"
echo 'pub fn tracked() {}' > "$S3_LANE/src/tracked.rs"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$S3_BASE" "$S3_LANE" --fresh-checkout

# S3a: the condition is diagnosable from stderr. Deliberately ONE assertion on
# the behavioural contract ("this condition is no longer silent") — the earlier
# revision also pinned the tier names, the literal 2020-01-01 and a
# case-insensitive "fresh" in the message body, which locked cosmetic wording:
# any reword of the remediation sentence broke the suite with no behaviour change
# and caught no failure mode this line misses.
assert "S3a: STDERR carries a [warn] line about the unresolved delta-touch base" \
    bash -c 'printf "%s\n" "$1" | grep -q "\[warn\].*delta-touch base"' _ "$ERR_OUT"

# S3b: REGRESSION PIN — the warn is purely ADDITIVE. Exit code, stdout and the
# bulk stamp itself are all unchanged (the D5 contract Block D's D1 and
# the B6 in-flight-independence arm of test_warm_lane_pool.sh both depend on).
assert "S3b: no-base seed still exits 0 (warn is additive, not a new failure)" \
    test "$RC" -eq 0
assert "S3b: STDOUT is still exactly <lane>/target" \
    bash -c '[ "$1" = "$2" ]' _ "$OUT" "$S3_LANE/target"
S3B_SRC_MTIME="$(stat -c '%Y' "$S3_LANE/src/tracked.rs")"
assert "S3b: tracked source still carries the 2020-01-01 bulk stamp ($EPOCH_2020) — D5 unchanged" \
    test "$S3B_SRC_MTIME" -eq "$EPOCH_2020"

# ─────────────────────────────────────────────────────────────────────────────
# Block U — a --fresh-checkout that resolves NO delta-touch base must REFUSE,
# not return a lane whose freshness claim it cannot substantiate (task 5632).
#
# Contract under test, its reasoning, the causal `.fingerprint` gate below and
# the opt-out knob all live in ONE place — docs/prds/warm-lane-pool-cow-seeding.md
# §9.5 inv.13 — deliberately NOT restated here or in the arm comments below
# (G7 no-lockstep-duplication).
# Block S's S3a/S3b are the BELOW-THRESHOLD control for U1: S3's fixture carries
# no .fingerprint dir, so it stays under inv.13's hazard gate and keeps asserting
# the accept path unchanged.
#
# The arms are built as two-sided pairs, so that no single-sided edit to the
# guard can stay green: U1/U1b straddle the causal .fingerprint gate AND the
# guard's call position relative to the invalidation sweep; U1b/U1e straddle
# the probe's find-traversal outcome itself (succeeds vs FAILS with EACCES on
# an unreadable subdirectory); U1c/U1d straddle the -maxdepth 3 probe bound;
# U2/U2b straddle what the guard keys on (base resolution — NOT an empty delta
# set, and NOT an explicit --touch list); U3/U3b/U3c straddle the opt-out
# knob's exact-"1" contract; U4/U4b straddle `absent` vs `present but
# empty` in the refusal's per-tier attribution, with U4b/U4d straddling the
# .basecommit trailing-whitespace trim that the same distinction rests on.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block U: no delta-touch base ⇒ seed refuses (task 5632) ---"

_u_make_fixture() {
    # <prefix> <with_fingerprint:0|1> [fingerprint_parent_relpath] —
    # echoes "<base>|<lane>".
    #
    # Base parent and lane are BOTH minted under $_LANE_ROOT (by _make_base and
    # make_isolated_lane), NOT bare /tmp, for the SUBSHELL reason documented
    # above _s_make_fixture: every call site reads this function's
    # stdout via command substitution, so a `_TMPDIRS+=(...)` here would be
    # silently discarded when the subshell exits and every base parent would
    # leak into bare /tmp.
    #
    # The optional 3rd arg is the .fingerprint dir's PARENT, relative to
    # <base>, and defaults to the depth-2 `debug` shape. U1c/U1d override it to
    # drive the guard's -maxdepth 3 bound from both sides; nothing else should
    # need it.
    local prefix="$1" with_fingerprint="$2" fp_parent="${3:-debug}" parent base lane
    # Both base-resolution tiers deliberately empty: no ${base}.basecommit
    # stamp is written, and no --base-commit flag is passed (except by U2,
    # which is the discriminator).
    parent="$(_make_base "$prefix")"
    base="$parent/target"
    lane="$(make_isolated_lane "$prefix-lane")"
    mkdir -p "$base/debug"
    echo "artifact" > "$base/debug/artifact.a"
    # ORDERING WITNESS for the guard's documented call position (before the
    # non-relocatable build-dir invalidation sweep). debug/build/tauri-TTTT
    # matches the sweep's `tauri-*` allow-list glob, so it survives IFF the
    # guard aborted first and is GONE on every path where the seed proceeded —
    # a two-sided pin (U1 asserts survival, U1b asserts deletion) of a property
    # that is otherwise only stated in a comment. The marker file is
    # deliberately NOT named `output`: that is the inv.12 guard's freshness
    # reference, and this fixture must exercise inv.13 alone.
    mkdir -p "$base/debug/build/tauri-TTTT"
    echo "marker" > "$base/debug/build/tauri-TTTT/marker"
    if [ "$with_fingerprint" = "1" ]; then
        # Default fp_parent=debug ⇒ target/debug/.fingerprint = depth 2 from
        # LANE_TARGET, inside the guard's probe bound. Reaches the lane via
        # run_helper_real's cp stub (/bin/cp -a), the same propagation mechanism
        # Block D's D4 relies on for debug/artifact.a. Named lib-somepkg, NOT
        # `output`, so this fixture stays clear of the inv.12 guard and only
        # inv.13 is under test here.
        mkdir -p "$base/$fp_parent/.fingerprint/somepkg-1111"
        echo "fp" > "$base/$fp_parent/.fingerprint/somepkg-1111/lib-somepkg"
    fi
    mkdir -p "$lane/src"
    echo 'pub fn tracked() {}' > "$lane/src/tracked.rs"
    printf '%s|%s' "$base" "$lane"
}

# ── U1: THE RED ARM — no base resolves AND the clone carries recorded prior
# compilations for the bulk stamp to wrongly re-Freshen ⇒ refuse.
IFS='|' read -r U1_BASE U1_LANE <<< "$(_u_make_fixture U1 1)"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U1_BASE" "$U1_LANE" --fresh-checkout

assert "U1: seed exits NON-zero when no delta-touch base resolves and the clone carries recorded compilations" \
    test "$RC" -ne 0
assert "U1: STDOUT is EMPTY on the unsubstantiated-base abort (caller falls back to a cold rebuild)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
# Both message assertions are scoped to [error]-level lines. The RETAINED no-base
# [warn] names the very same condition, so an unscoped grep over all of stderr
# passes even when the guard never fired at all — the same measured hazard S2c
# documents for the inv.12 guard.
assert "U1: an [error] line names the unresolved delta-touch base condition" \
    bash -c 'printf "%s\n" "$1" | grep "\[error\]" | grep -q "delta-touch base"' _ "$ERR_OUT"
assert "U1: an [error] line names the .fingerprint evidence found under the lane target" \
    bash -c 'printf "%s\n" "$1" | grep "\[error\]" | grep -qF "$2"' _ "$ERR_OUT" \
    "$U1_LANE/target/debug/.fingerprint"
# ORDERING PIN (positive half; U1b holds the negative half). The guard is
# documented as running BEFORE the non-relocatable build-dir invalidation sweep,
# the inv.8 relocation sweep and the env!() relink, so a doomed seed pays none
# of those walks. debug/build/tauri-TTTT matches the sweep's allow-list glob, so
# its SURVIVAL is direct evidence the abort preceded the sweep. Without this,
# moving the call after the sweep keeps every other U-arm green.
assert "U1: the tauri-* build dir SURVIVES the abort ⇒ the guard ran before the invalidation sweep" \
    test -d "$U1_LANE/target/debug/build/tauri-TTTT"

# ── U1b: POSITIVE CONTROL (green before AND after) — byte-identical fixture
# MINUS the .fingerprint dir. Without this arm U1 would also pass against an
# implementation that simply always aborts on a missing base; this is the arm
# that pins the CAUSAL .fingerprint gate, and it is what keeps Block D and Block
# S's S3 below the threshold by construction rather than by exemption.
IFS='|' read -r U1B_BASE U1B_LANE <<< "$(_u_make_fixture U1b 0)"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U1B_BASE" "$U1B_LANE" --fresh-checkout

assert "U1b: no .fingerprint under the clone ⇒ nothing to mis-gate ⇒ seed still exits 0" \
    test "$RC" -eq 0
assert "U1b: STDOUT is exactly <lane>/target" \
    bash -c '[ "$1" = "$2" ]' _ "$OUT" "$U1B_LANE/target"
U1B_SRC_MTIME="$(stat -c '%Y' "$U1B_LANE/src/tracked.rs")"
assert "U1b: tracked source still carries the 2020-01-01 bulk stamp ($EPOCH_2020) — accept path unchanged" \
    test "$U1B_SRC_MTIME" -eq "$EPOCH_2020"
# ORDERING PIN (negative half — the control that gives U1's survival assertion
# its meaning). On a path where the guard does NOT abort, the sweep runs and the
# allow-listed dir is gone; so U1's surviving dir cannot be explained by the
# sweep simply never touching this fixture.
assert "U1b: the tauri-* build dir is GONE when the seed proceeds ⇒ the sweep does run on this fixture" \
    bash -c '[ ! -e "$1" ]' _ "$U1B_LANE/target/debug/build/tauri-TTTT"

# ── U1c/U1d: the guard's -maxdepth 3 probe bound, driven from BOTH sides.
# Why the bound is load-bearing and why both edges are pinned: §9.5 inv.13.
# Local: every other .fingerprint arm in this block (U1/U1b/U2/U3) uses the
# depth-2 `debug/.fingerprint` shape and would stay green under a narrowed
# -maxdepth 2 — without this pair, nothing here fails on a narrowed bound.

# U1c: depth 3 — the cross-compile <triple>/<profile>/.fingerprint shape, which
# is INSIDE the bound and must still be refused.
IFS='|' read -r U1C_BASE U1C_LANE <<< "$(_u_make_fixture U1c 1 x86_64-unknown-linux-gnu/debug)"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U1C_BASE" "$U1C_LANE" --fresh-checkout

assert "U1c: a depth-3 cross-compile <triple>/debug/.fingerprint is INSIDE the probe bound ⇒ still refuses" \
    test "$RC" -ne 0
assert "U1c: depth-3 abort still leaves STDOUT empty" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "U1c: the [error] line names the depth-3 .fingerprint path it found" \
    bash -c 'printf "%s\n" "$1" | grep "\[error\]" | grep -qF "$2"' _ "$ERR_OUT" \
    "$U1C_LANE/target/x86_64-unknown-linux-gnu/debug/.fingerprint"

# U1d: depth 4 — a .fingerprint nested inside a build-script output dir, OUTSIDE
# the bound. It is not a cargo profile fingerprint dir, so it is deliberately
# not probed and the seed must still proceed. This is the arm a WIDENED bound
# would fail.
IFS='|' read -r U1D_BASE U1D_LANE <<< "$(_u_make_fixture U1d 1 debug/build/somepkg-2222)"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U1D_BASE" "$U1D_LANE" --fresh-checkout

assert "U1d: a depth-4 .fingerprint nested in a build-script out dir is OUTSIDE the bound ⇒ seed proceeds" \
    test "$RC" -eq 0
assert "U1d: STDOUT is exactly <lane>/target" \
    bash -c '[ "$1" = "$2" ]' _ "$OUT" "$U1D_LANE/target"

# ── U1e: the probe's FIND-TRAVERSAL-FAILURE branch (outcome 1 of
# _assert_delta_touch_base_substantiated's `if ! fingerprint_dir="$(find ...)"`
# wrapper) — an EACCES on a subdirectory under LANE_TARGET is a DIFFERENT
# outcome from "no .fingerprint anywhere" (U1b, outcome 2) and from "base
# unsubstantiated" (U1/U1c/U1d, outcome 3): only a TRAVERSAL failure exits the
# probe non-zero WITHOUT ever assigning fingerprint_dir, which is exactly the
# distinction the guard's own `if !` wrapper (rather than a bare assignment
# under set -e) exists to attribute. None of U1/U1b/U1c/U1d/U2 reach it. U1b is
# this arm's byte-identical POSITIVE CONTROL: same fixture, minus the one
# unreadable subdirectory, exits 0 with stdout "<lane>/target" — so exit status
# alone discriminates outcome (1) from outcome (2), with no .fingerprint
# anywhere to make the arm readdir-order-dependent.
#
# Mode 000 is not a barrier for root, so the whole arm is skipped there — idiom
# copied from tests/infra/test_warm_lane_audit.sh's L9 arm and
# tests/infra/test_warm_lane_lock_guard.sh's D4 arm, including the "restore
# before any assert" ordering both of those document: an aborting assertion
# must never leave the EXIT trap's rm -rf stuck on an untraversable dir.
if [ "$(id -u)" -ne 0 ]; then
    IFS='|' read -r U1E_BASE U1E_LANE <<< "$(_u_make_fixture U1e 0)"
    # DEPTH IS LOAD-BEARING: target/debug/<name> is depth 2 from LANE_TARGET,
    # INSIDE the probe's `-maxdepth 3` bound, so find descends into it and gets
    # EACCES. At depth 3 (like U1c/U1d's .fingerprint placements) find would
    # stat the entry but never READ it, and the probe would succeed — silently
    # degrading this arm into a duplicate of U1b. Deliberately named
    # "untraversable", not "output" or "locked", to stay clear of the inv.12
    # guard's own freshness-reference name.
    mkdir -p "$U1E_BASE/debug/untraversable"
    chmod 000 "$U1E_BASE/debug/untraversable"

    reset_calls
    RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
        run_helper_real "$U1E_BASE" "$U1E_LANE" --fresh-checkout

    # Capture the non-vacuity precondition BEFORE restoring the mode, with an
    # explicit `if ...; then VAR=1; fi` — NOT `[ -r x ] && VAR=1`, whose
    # errexit exemption is positional (only inside an if/while condition; as a
    # bare statement a false `[ -r x ]` would itself trip this file's set -e).
    # The condition requires existence AND unreadability, not bare `! -r`:
    # `[ -r path ]` is ALSO false when path does not exist at all, so a bare
    # `[ ! -r "$U1E_CLONE_DIR" ]` capture would satisfy this precondition for
    # the WRONG reason if a future GNU cp stopped creating the destination
    # dir when it can't read the source — silently degrading this arm into a
    # U1b duplicate while the non-vacuity check meant to catch exactly that
    # degrade kept printing PASS.
    U1E_CLONE_DIR="$U1E_LANE/target/debug/untraversable"
    U1E_CLONE_WAS_UNTRAVERSABLE=""
    if [ -d "$U1E_CLONE_DIR" ] && [ ! -r "$U1E_CLONE_DIR" ]; then U1E_CLONE_WAS_UNTRAVERSABLE=1; fi
    # Restore BOTH copies — the base fixture's dir AND the clone's — before any
    # assert runs, so an aborting assertion can never leave the EXIT trap's rm
    # -rf stuck on an untraversable path.
    chmod 0755 "$U1E_BASE/debug/untraversable" || true
    chmod 0755 "$U1E_CLONE_DIR" || true

    # WHY the mode-000 dir reaches the lane at all, MEASURED (not assumed):
    # run_helper_real's cp stub exit-0s regardless of `/bin/cp -a`'s own status
    # (see the stub, above), and GNU cp still CREATES the destination directory
    # carrying the source's mode even though it could not read the source's
    # entries to populate it — `/bin/cp: cannot access '<src>/debug/untraversable':
    # Permission denied`, dest created as `d---------`. The next assertion is the
    # guard that turns a future change in either of those two behaviours into an
    # attributable red instead of a silent degrade into a U1b duplicate.
    assert "U1e: NON-VACUITY — the clone's copy of the mode-000 dir existed AND was untraversable before the restore (else this arm silently degrades into a duplicate of U1b)" \
        test -n "$U1E_CLONE_WAS_UNTRAVERSABLE"
    assert "U1e: seed exits NON-zero — the traversal-failure probe is an abort, not a return-0 fall-through" \
        test "$RC" -ne 0
    assert "U1e: STDOUT is EMPTY on the traversal-failure abort (caller falls back to a cold rebuild)" \
        bash -c '[ -z "$1" ]' _ "$OUT"
    assert "U1e: an [error] line names the probe traversal failure AND the lane target path" \
        bash -c 'printf "%s\n" "$1" | grep "\[error\]" | grep -qF "probe FAILED to walk $2"' _ "$ERR_OUT" \
        "$U1E_LANE/target"
    # DISCRIMINATOR: outcome (3)'s refusal wording is structurally impossible on
    # a fixture with no .fingerprint anywhere — so a future change that routed a
    # traversal failure into the refusal path (rather than its own attributed
    # abort) goes red here.
    assert "U1e: no [error] line carries the outcome-(3) unsubstantiated-base refusal wording" \
        bash -c '! printf "%s\n" "$1" | grep "\[error\]" | grep -q "Unsubstantiated delta-touch base"' _ "$ERR_OUT"
else
    echo "  SKIP: U1e (running as root — mode 000 does not make a directory untraversable)"
fi

# ── U2: DISCRIMINATOR (green before AND after) — .fingerprint present, but a
# base RESOLVES via --base-commit while the stub git returns an EMPTY
# `diff --name-only` (REIFY_TEST_GIT_DIFF_FILES deliberately left unset, the
# Block J3/K1 shape). Pins that the guard keys on BASE RESOLUTION, not on the
# delta set being empty: a lane legitimately sitting AT the base commit has an
# empty delta and must still seed. This is the arm that fails against the
# plausible-but-wrong implementation keyed on an empty _DELTA_PATHS.
IFS='|' read -r U2_BASE U2_LANE <<< "$(_u_make_fixture U2 1)"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U2_BASE" "$U2_LANE" --fresh-checkout --base-commit shaU2

assert "U2: base RESOLVES (empty delta) ⇒ seed exits 0 even with .fingerprint present" \
    test "$RC" -eq 0
assert "U2: STDOUT is exactly <lane>/target" \
    bash -c '[ "$1" = "$2" ]' _ "$OUT" "$U2_LANE/target"

# ── U2b: the OTHER half of the same discriminator — an explicit --touch list is
# NOT substantiation. Together with U2 this pins the guard's key exactly: BASE
# RESOLUTION, neither more nor less. Why --touch does not substantiate, and why
# the `non-empty _DELTA_PATHS ⇒ substantiated` refactor is the wrong one:
# §9.5 inv.13.
IFS='|' read -r U2B_BASE U2B_LANE <<< "$(_u_make_fixture U2b 1)"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U2B_BASE" "$U2B_LANE" --fresh-checkout \
        --touch "$U2B_LANE/src/tracked.rs"

assert "U2b: a non-empty --touch list does NOT substantiate a missing base ⇒ still refuses" \
    test "$RC" -ne 0
assert "U2b: --touch abort still leaves STDOUT empty" \
    bash -c '[ -z "$1" ]' _ "$OUT"

# ── U3: the narrow opt-out knob, honoured. REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT=1
# downgrades the refusal to a warn and reaches the accept path VERBATIM (same
# exit 0, same stdout, same 2020-01-01 bulk stamp U1b asserts) — not a new third
# behaviour. The warn is level-scoped so an honoured downgrade is visible in a
# production log.
#
# Polarity rationale (default-ON; the INVERSE of esc-5214): §9.5 inv.13.
IFS='|' read -r U3_BASE U3_LANE <<< "$(_u_make_fixture U3 1)"

reset_calls
REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT=1 \
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U3_BASE" "$U3_LANE" --fresh-checkout

assert "U3: REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT=1 downgrades the refusal ⇒ exits 0" \
    test "$RC" -eq 0
assert "U3: knob-honoured seed returns exactly <lane>/target on STDOUT" \
    bash -c '[ "$1" = "$2" ]' _ "$OUT" "$U3_LANE/target"
U3_SRC_MTIME="$(stat -c '%Y' "$U3_LANE/src/tracked.rs")"
assert "U3: tracked source still carries the 2020-01-01 bulk stamp ($EPOCH_2020) — accept path reached verbatim" \
    test "$U3_SRC_MTIME" -eq "$EPOCH_2020"
assert "U3: a [warn] line names the knob, so an honoured downgrade is visible in a production log" \
    bash -c 'printf "%s\n" "$1" | grep "\[warn\]" | grep -qF "REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT"' \
    _ "$ERR_OUT"

# ── U3b/U3c: the EXACT-"1" contract. Without these, a truthy-ish comparison
# (-n) would silently let =0, a stray empty-string export, or any unrecognised
# value bypass a default-ON safety guard. Mirrors the REIFY_WARM_LANE_RESEED_TRASH_SYNC
# = "1" idiom already used in scripts/seed-warm-lane.sh.
#
# Deliberately NO usage/exit-64 validation arm for the knob: unlike
# REIFY_WARM_LANE_LANE_LOCK_WAIT (whose bad value could reach a destructive
# flock/mv), an unrecognised value here fails SAFE — it simply leaves the
# default fail-closed abort in force, which is exactly what these two arms pin.
IFS='|' read -r U3B_BASE U3B_LANE <<< "$(_u_make_fixture U3b 1)"

reset_calls
REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT=0 \
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U3B_BASE" "$U3B_LANE" --fresh-checkout

assert "U3b: REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT=0 does NOT downgrade the guard (exact-1 match) ⇒ still exits non-zero" \
    test "$RC" -ne 0
assert "U3b: =0 abort still leaves STDOUT empty" \
    bash -c '[ -z "$1" ]' _ "$OUT"

IFS='|' read -r U3C_BASE U3C_LANE <<< "$(_u_make_fixture U3c 1)"

reset_calls
REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT=yes \
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U3C_BASE" "$U3C_LANE" --fresh-checkout

assert "U3c: REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT=yes does NOT downgrade the guard (exact-1, not truthiness) ⇒ still exits non-zero" \
    test "$RC" -ne 0
assert "U3c: =yes abort still leaves STDOUT empty" \
    bash -c '[ -z "$1" ]' _ "$OUT"

# ── U4/U4b/U4d: the no-base diagnostic's PER-TIER ATTRIBUTION and the
# .basecommit trailing-whitespace trim. Both are what an operator READS and ACTS
# ON when a lane refuses to seed, so "absent" (go hunt for a missing file) vs
# "present but empty" (go inspect the file's content) is the difference between
# the right next action and the wrong one. All three reuse _u_make_fixture WITH
# .fingerprint so inv.13's guard is live, and vary ONLY the .basecommit state.
# The attribution names exactly the two resolution tiers; U4c, which pinned a
# third (.warm-base-meta BASE_COMMIT), went with that tier (task 9317).
#
# The attribution is built ONCE at the resolve site and consumed by BOTH the
# retained no-base [warn] and inv.13's [error]. Each arm asserts the SAME
# substring on BOTH levels (via _u4_assert_attribution), so a future edit that
# splits the one string into two independently-maintained literals goes red on
# the first divergence rather than drifting silently.
#
# These pin RUNTIME behaviour — a running script's stderr, exit status, and the
# sha its git diff actually received — not comment prose.

# _u4_assert_attribution <arm> <substring> — the substring must appear on a
# [warn] line AND on an [error] line. Both greps are LEVEL-SCOPED for the reason
# U1 documents: the retained no-base warn names the same condition as the err,
# so an unscoped grep over all of stderr cannot tell the two consumers apart and
# would pass with either one missing.
_u4_assert_attribution() {
    local arm="$1" frag="$2"
    assert "$arm: the no-base [warn] attributes — $frag" \
        bash -c 'printf "%s\n" "$1" | grep "\[warn\]" | grep -qF "$2"' _ "$ERR_OUT" "$frag"
    assert "$arm: inv.13's [error] carries the SAME attribution — $frag" \
        bash -c 'printf "%s\n" "$1" | grep "\[error\]" | grep -qF "$2"' _ "$ERR_OUT" "$frag"
}

# U4: the BASELINE attribution — no --base-commit and no .basecommit file. The
# whole two-tier string is asserted, parentheses included, so a third tier
# reappearing in it goes red. Tier 2 reads `absent`, which is what makes U4b's
# `present but empty` a distinction rather than the only thing it ever says.
IFS='|' read -r U4_BASE U4_LANE <<< "$(_u_make_fixture U4 1)"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U4_BASE" "$U4_LANE" --fresh-checkout

assert "U4: no --base-commit and no .basecommit file ⇒ seed refuses" \
    test "$RC" -ne 0
_u4_assert_attribution "U4" "(--base-commit absent, ${U4_BASE}.basecommit absent)"

# U4b: tier 2 PRESENT BUT EMPTY — the shape a refresh-warm-base.sh Step-4b write
# truncated mid-`printf` leaves behind. Two things are pinned at once: the stamp
# does NOT resolve a base (the trim's NEGATIVE direction — without it `cat`
# yields "   ", which is non-empty and would sail past the caller's [ -n ] check
# as a falsely-resolved base and seed the lane), and the diagnostic says the
# file is there rather than sending an operator hunting for it.
IFS='|' read -r U4B_BASE U4B_LANE <<< "$(_u_make_fixture U4b 1)"
printf '   \n' > "${U4B_BASE}.basecommit"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$U4B_BASE" "$U4B_LANE" --fresh-checkout

assert "U4b: a whitespace-only .basecommit resolves NO base ⇒ seed still refuses" \
    test "$RC" -ne 0
assert "U4b: whitespace-only-stamp abort still leaves STDOUT empty" \
    bash -c '[ -z "$1" ]' _ "$OUT"
_u4_assert_attribution "U4b" "(--base-commit absent, ${U4B_BASE}.basecommit present but empty)"
assert "U4b: the file EXISTS, so the diagnostic must NOT call tier 2 'absent'" \
    bash -c '! printf "%s\n" "$1" | grep -qF "$2"' _ "$ERR_OUT" "${U4B_BASE}.basecommit absent"

# U4d: the trim's POSITIVE direction — a real sha must survive it intact and
# still resolve. The trailing character is a SPACE, not a newline: `$(cat)`
# already strips trailing newlines, so a newline-only fixture would be green
# with the trim deleted and pin nothing. With a trailing space, an untrimmed
# value reaches `git diff --name-only` as `shaTRIM ` — hence the `shaTRIM$`
# anchor on the recorded call (the sha is _touch_git_delta's LAST argument, so
# the stub's `echo "git $*"` line ends exactly where the sha does).
IFS='|' read -r U4D_BASE U4D_LANE <<< "$(_u_make_fixture U4d 1)"
printf 'shaTRIM \n' > "${U4D_BASE}.basecommit"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_GIT_DIFF_FILES="src/tracked.rs" \
    run_helper_real "$U4D_BASE" "$U4D_LANE" --fresh-checkout

assert "U4d: a sha padded with trailing whitespace still RESOLVES ⇒ seed exits 0" \
    test "$RC" -eq 0
assert "U4d: STDOUT is exactly <lane>/target" \
    bash -c '[ "$1" = "$2" ]' _ "$OUT" "$U4D_LANE/target"
assert "U4d: git diff received the TRIMMED sha (line ends at shaTRIM, no trailing pad)" \
    bash -c 'grep "^git" "$1" | grep "diff" | grep -q "shaTRIM$"' _ "$CALLS_FILE"
U4D_SRC_MTIME="$(stat -c '%Y' "$U4D_LANE/src/tracked.rs")"
assert "U4d: the resolved base really delta-touched the changed source off the 2020-01-01 stamp" \
    test "$U4D_SRC_MTIME" -ne "$EPOCH_2020"

test_summary
