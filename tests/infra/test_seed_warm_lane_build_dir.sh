#!/usr/bin/env bash
# run-all-bucket: pool
# pool: hermetic; every lane, base and stub is private to the run.
#
# What scripts/seed-warm-lane.sh does to cloned build-script output directories:
# it invalidates the non-relocatable ones and rewrites the links-metadata and
# OUT_DIR paths baked into the rest. It shares seed_warm_lane_harness_lib.sh
# with the other test_seed_warm_lane_*.sh suites.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh" ] || {
    echo "ERROR: seed_warm_lane_harness_lib.sh not found at $SCRIPT_DIR/seed_warm_lane_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/seed_warm_lane_harness_lib.sh
source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

echo "=== scripts/seed-warm-lane.sh: build-script output directories ==="

seed_suite_init test-seed-build-dir

# ─────────────────────────────────────────────────────────────────────────────
# Block H — build-script output-dir invalidation (non-relocatable absolute paths)
# Uses run_helper_real (real cp/find/touch + stub git).
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block H: build-script output-dir invalidation (tauri-* + reify-gui-*) ---"

# Fixture: a base target/ with build dirs under debug/build and release/build.
# The sidecar has empty RUSTFLAGS/INVOCATION so guards pass.
H_BASE_PARENT="$(_make_base H)"
H_BASE="$H_BASE_PARENT/target"
H_LANE="$(make_isolated_lane H-lane)"

# Build dirs under two profiles:
#   debug/build:   tauri-AAAA, tauri-plugin-fs-BBBB, reify-gui-CCCC, serde-DDDD
#   release/build: tauri-EEEE, serde-FFFF
# Each dir contains an 'output' file (non-empty, as cargo would produce).
mkdir -p "$H_BASE/debug/build/tauri-AAAA"
mkdir -p "$H_BASE/debug/build/tauri-plugin-fs-BBBB"
mkdir -p "$H_BASE/debug/build/reify-gui-CCCC"
mkdir -p "$H_BASE/debug/build/serde-DDDD"
mkdir -p "$H_BASE/release/build/tauri-EEEE"
mkdir -p "$H_BASE/release/build/serde-FFFF"
echo "out" > "$H_BASE/debug/build/tauri-AAAA/output"
echo "out" > "$H_BASE/debug/build/tauri-plugin-fs-BBBB/output"
echo "out" > "$H_BASE/debug/build/reify-gui-CCCC/output"
echo "out" > "$H_BASE/debug/build/serde-DDDD/output"
echo "out" > "$H_BASE/release/build/tauri-EEEE/output"
echo "out" > "$H_BASE/release/build/serde-FFFF/output"

# H1: seed with --fresh-checkout; real cp physically copies dirs to the lane.
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$H_BASE" "$H_LANE" --fresh-checkout

# H1c: success contract — exit 0, stdout == <lane>/target
assert "H1c: --fresh-checkout exits 0 (build-dir invalidation)" test "$RC" -eq 0
assert "H1c: STDOUT is exactly <lane>/target" \
    bash -c '[ "$1" = "'"$H_LANE/target"'" ]' _ "$OUT"

# H1a: allow-listed dirs REMOVED across both profiles
assert "H1a: debug/build/tauri-AAAA GONE (allow-listed tauri-*)" \
    bash -c '[ ! -e "'"$H_LANE/target/debug/build/tauri-AAAA"'" ]'
assert "H1a: debug/build/tauri-plugin-fs-BBBB GONE (allow-listed tauri-*)" \
    bash -c '[ ! -e "'"$H_LANE/target/debug/build/tauri-plugin-fs-BBBB"'" ]'
assert "H1a: debug/build/reify-gui-CCCC GONE (allow-listed reify-gui-*)" \
    bash -c '[ ! -e "'"$H_LANE/target/debug/build/reify-gui-CCCC"'" ]'
assert "H1a: release/build/tauri-EEEE GONE (allow-listed tauri-*)" \
    bash -c '[ ! -e "'"$H_LANE/target/release/build/tauri-EEEE"'" ]'

# H1b: unlisted dirs PRESERVED (warmth retained for non-offending crates)
assert "H1b: debug/build/serde-DDDD PRESERVED (not allow-listed)" \
    test -d "$H_LANE/target/debug/build/serde-DDDD"
assert "H1b: release/build/serde-FFFF PRESERVED (not allow-listed)" \
    test -d "$H_LANE/target/release/build/serde-FFFF"

# H1d: info line reports the correct non-zero invalidated count.
# This locks in that the matcher FIRED (dirs absent could also mean cp failed),
# and would catch a silent 0-count regression caused by the assignment-time-glob
# bug (unquoted 'tauri-*' in array assignment expanding against the CWD and
# replacing the intended literal patterns with CWD matches → 0 dirs found).
# Expected count: 4 dirs removed (debug/build: tauri-AAAA + tauri-plugin-fs-BBBB
# + reify-gui-CCCC; release/build: tauri-EEEE).
assert "H1d: info line reports Invalidated 4 non-relocatable dirs (matcher fired)" \
    bash -c 'printf "%s\n" "$1" | grep -q "Invalidated 4 "' _ "$ERR_OUT"

# ── H3a: --reset-in-place does NOT invalidate (scope guard) ──────────────────
# The invalidation block must live entirely inside `if [ -n "$FRESH_CHECKOUT" ]`.
H3a_BASE_PARENT="$(_make_base H3a)"
H3a_BASE="$H3a_BASE_PARENT/target"
H3a_LANE="$(make_isolated_lane H3a-lane)"
mkdir -p "$H3a_BASE/debug/build/tauri-XXXX"
echo "out" > "$H3a_BASE/debug/build/tauri-XXXX/output"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$H3a_BASE" "$H3a_LANE" --reset-in-place
assert "H3a: --reset-in-place exits 0" test "$RC" -eq 0
assert "H3a: debug/build/tauri-XXXX PRESERVED under --reset-in-place (scope guard)" \
    test -d "$H3a_LANE/target/debug/build/tauri-XXXX"

# ── H3b: clean no-op when nothing matches (set -euo pipefail safe) ───────────
# Case 1: build/ exists but contains only unlisted dirs (serde-YYYY)
H3b1_BASE_PARENT="$(_make_base H3b1)"
H3b1_BASE="$H3b1_BASE_PARENT/target"
H3b1_LANE="$(make_isolated_lane H3b1-lane)"
mkdir -p "$H3b1_BASE/debug/build/serde-YYYY"
echo "out" > "$H3b1_BASE/debug/build/serde-YYYY/output"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$H3b1_BASE" "$H3b1_LANE" --fresh-checkout
assert "H3b: no-match (only unlisted dirs) exits 0" test "$RC" -eq 0
assert "H3b: no-match: STDOUT is exactly <lane>/target" \
    bash -c '[ "$1" = "'"$H3b1_LANE/target"'" ]' _ "$OUT"

# Case 2: target/ has NO build/ dir at all
H3b2_BASE_PARENT="$(_make_base H3b2)"
H3b2_BASE="$H3b2_BASE_PARENT/target"
H3b2_LANE="$(make_isolated_lane H3b2-lane)"
# Only a deps/ dir — no build/ dir at all
mkdir -p "$H3b2_BASE/debug/deps"
echo "libserde.rlib" > "$H3b2_BASE/debug/deps/libserde.rlib"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$H3b2_BASE" "$H3b2_LANE" --fresh-checkout
assert "H3b: no-build-dir exits 0" test "$RC" -eq 0
assert "H3b: no-build-dir: STDOUT is exactly <lane>/target" \
    bash -c '[ "$1" = "'"$H3b2_LANE/target"'" ]' _ "$OUT"

# ── H3c: sibling non-build dirs untouched (deps/, .fingerprint/ preserved) ───
H3c_BASE_PARENT="$(_make_base H3c)"
H3c_BASE="$H3c_BASE_PARENT/target"
H3c_LANE="$(make_isolated_lane H3c-lane)"
mkdir -p "$H3c_BASE/debug/build/tauri-ZZZZ"
mkdir -p "$H3c_BASE/debug/deps"
mkdir -p "$H3c_BASE/debug/.fingerprint"
echo "out" > "$H3c_BASE/debug/build/tauri-ZZZZ/output"
echo "libserde.rlib" > "$H3c_BASE/debug/deps/libserde.rlib"
echo "fp" > "$H3c_BASE/debug/.fingerprint/serde-abc123"

# REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT=1 (task 5632): this fixture resolves no
# delta-touch base (no BASE_COMMIT in the sidecar, no ${H3c_BASE}.basecommit, no
# --base-commit) AND the debug/.fingerprint dir it deliberately creates is
# exactly the evidence §9.5 inv.13 refuses on, so the seed would otherwise abort
# before reaching the build-dir invalidation sweep this arm exists to measure.
# The knob is the semantically correct annotation rather than a workaround: the
# .fingerprint dir is LOAD-BEARING for what H3c asserts (that the sweep
# preserves non-build siblings), so it cannot be dropped; and passing
# --base-commit instead would divert H3c onto the _touch_git_delta stub-git path
# it does not otherwise exercise. Block U's U1 (test_seed_warm_lane_mtime.sh)
# covers the refusal itself.
reset_calls
REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT=1 \
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$H3c_BASE" "$H3c_LANE" --fresh-checkout
assert "H3c: --fresh-checkout exits 0 (sibling dirs preserved)" test "$RC" -eq 0
assert "H3c: debug/deps PRESERVED (non-build sibling untouched)" \
    test -d "$H3c_LANE/target/debug/deps"
assert "H3c: debug/.fingerprint PRESERVED (non-build sibling untouched)" \
    test -d "$H3c_LANE/target/debug/.fingerprint"
assert "H3c: debug/build/tauri-ZZZZ GONE (allow-listed)" \
    bash -c '[ ! -e "'"$H3c_LANE/target/debug/build/tauri-ZZZZ"'" ]'

# ── H3d: -maxdepth 3 — nested build/ dirs inside output dirs are NOT walked ──
# Protects the -maxdepth 3 boundary in the find command.  Build dirs at depth 4+
# from LANE_TARGET are nested inside build-script out/ subdirs, not cargo profile
# build dirs; they must NOT be invalidated (false-invalidation risk).
H3d_BASE_PARENT="$(_make_base H3d)"
H3d_BASE="$H3d_BASE_PARENT/target"
H3d_LANE="$(make_isolated_lane H3d-lane)"
# Depth-2 profile build dir: target/debug/build/tauri-OUTER — should be invalidated
mkdir -p "$H3d_BASE/debug/build/tauri-OUTER"
echo "out" > "$H3d_BASE/debug/build/tauri-OUTER/output"
# Depth-5 build dir nested inside a build-script output dir:
#   target/debug/build/some-crate-hash/out/build/tauri-NESTED
# This is NOT a cargo profile build dir.  With -maxdepth 3 the find does not
# descend to it, so tauri-NESTED should be PRESERVED.
mkdir -p "$H3d_BASE/debug/build/some-crate-hash/out/build/tauri-NESTED"
echo "nested" > "$H3d_BASE/debug/build/some-crate-hash/out/build/tauri-NESTED/output"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$H3d_BASE" "$H3d_LANE" --fresh-checkout
assert "H3d: --fresh-checkout exits 0 (maxdepth boundary)" test "$RC" -eq 0
# Depth-2 tauri-OUTER is invalidated (expected, within maxdepth)
assert "H3d: depth-2 tauri-OUTER GONE (in allow-list, within maxdepth)" \
    bash -c '[ ! -e "'"$H3d_LANE/target/debug/build/tauri-OUTER"'" ]'
# Depth-5 tauri-NESTED is preserved (not found by -maxdepth 3)
assert "H3d: depth-5 tauri-NESTED PRESERVED (nested in out/build/, outside maxdepth)" \
    test -d "$H3d_LANE/target/debug/build/some-crate-hash/out/build/tauri-NESTED"

# ─────────────────────────────────────────────────────────────────────────────
# Block P — non-relocatable links-metadata/OUT_DIR path relocation (esc-5052)
# Uses run_helper_real (real cp/find/touch + stub git), mirroring Block H.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block P: non-relocatable links-metadata path relocation (esc-5052) ---"

# P: DIFFER fixture — recorded .buildroot points at a FOREIGN worktree root that
# is baked into build-script `output` files (links-metadata absolute paths
# consumed as file paths by DEPENDENT build scripts, e.g. cxx's CXXBRIDGE_DIR0
# and a sys-crate's lib_dir). Both cxx-* and reify-kernel-occt-* are OUTSIDE the
# tauri-*/reify-gui-* allow-list (Block H), so the existing deletion sweep never
# touches them — relocation must rewrite the baked prefix in place instead.
P_FOREIGN="/tmp/foreign-wt"

P_BASE_PARENT="$(_make_base P)"
P_BASE="$P_BASE_PARENT/target"
P_LANE="$(make_isolated_lane P-lane)"
printf '%s' "$P_FOREIGN" > "${P_BASE}.buildroot"

mkdir -p "$P_BASE/debug/build/cxx-AAAA" "$P_BASE/debug/build/reify-kernel-occt-BBBB"
cat > "$P_BASE/debug/build/cxx-AAAA/output" <<EOF
cargo:CXXBRIDGE_DIR0=$P_FOREIGN/target/debug/build/reify-kernel-occt-BBBB/out/cxxbridge/include
EOF
cat > "$P_BASE/debug/build/reify-kernel-occt-BBBB/output" <<EOF
cargo:lib_dir=$P_FOREIGN/target/debug/build/reify-kernel-occt-BBBB/out/lib
EOF

# root-output records the build script's OUT_DIR (replayed to set OUT_DIR for
# the crate compile) — a distinct ENOENT class from `output`'s links-metadata:
# include!(concat!(env!("OUT_DIR"), ...)) opens the FOREIGN out dir baked here.
mkdir -p "$P_BASE/debug/build/ahash-CCCC"
printf '%s' "$P_FOREIGN/target/debug/build/ahash-CCCC/out" > "$P_BASE/debug/build/ahash-CCCC/root-output"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$P_BASE" "$P_LANE" --fresh-checkout

P_LANE_RP="$(realpath -m "$P_LANE")"

# P1: success contract — exit 0, stdout == <lane>/target
assert "P1: --fresh-checkout exits 0 (links-metadata relocation)" test "$RC" -eq 0
assert "P1: STDOUT is exactly <lane>/target" \
    bash -c '[ "$1" = "'"$P_LANE/target"'" ]' _ "$OUT"

# P1a/b: cxx-AAAA/output rewritten to the lane root; no FOREIGN substring left
assert "P1a: build/cxx-AAAA/output contains the LANE root prefix" \
    bash -c 'grep -qF "$1" "$2"' _ "$P_LANE_RP" "$P_LANE/target/debug/build/cxx-AAAA/output"
assert "P1b: build/cxx-AAAA/output no longer contains the FOREIGN root" \
    bash -c '! grep -qF "$1" "$2"' _ "$P_FOREIGN" "$P_LANE/target/debug/build/cxx-AAAA/output"

# P1c/d: reify-kernel-occt-BBBB/output rewritten to the lane root; no FOREIGN left
assert "P1c: build/reify-kernel-occt-BBBB/output contains the LANE root prefix" \
    bash -c 'grep -qF "$1" "$2"' _ "$P_LANE_RP" "$P_LANE/target/debug/build/reify-kernel-occt-BBBB/output"
assert "P1d: build/reify-kernel-occt-BBBB/output no longer contains the FOREIGN root" \
    bash -c '! grep -qF "$1" "$2"' _ "$P_FOREIGN" "$P_LANE/target/debug/build/reify-kernel-occt-BBBB/output"

# P2: build/ahash-CCCC/root-output (OUT_DIR class) rewritten to the exact lane
# path, byte-for-byte — this file's ENTIRE content is the OUT_DIR value cargo
# replays verbatim, so the assertion pins the full expected string, not just
# a substring.
assert "P2: build/ahash-CCCC/root-output reads the lane's OUT_DIR (no FOREIGN substring)" \
    bash -c '[ "$(cat "$1")" = "'"$P_LANE_RP"'/target/debug/build/ahash-CCCC/out" ]' \
    _ "$P_LANE/target/debug/build/ahash-CCCC/root-output"

# P-abs: buildroot stamp ABSENT. Unlike the env!()-relink (which fails safe by
# relinking even when the stamp is absent — a cheap, idempotent mtime touch),
# relocation is a content rewrite: an unguarded/empty search prefix would match
# every byte and corrupt the file, so the fail-safe direction is inverted here
# — skip, and say so on stderr, rather than guess.
P_ABS_BASE_PARENT="$(_make_base P-abs)"
P_ABS_BASE="$P_ABS_BASE_PARENT/target"
P_ABS_LANE="$(make_isolated_lane P-abs-lane)"
# Deliberately no ${P_ABS_BASE}.buildroot written.

mkdir -p "$P_ABS_BASE/debug/build/cxx-AAAA"
cat > "$P_ABS_BASE/debug/build/cxx-AAAA/output" <<EOF
cargo:CXXBRIDGE_DIR0=$P_FOREIGN/target/debug/build/cxx-AAAA/out/cxxbridge/include
EOF

P_ABS_SNAPSHOT="$(mktemp /tmp/test-seed-P-abs-snapshot-XXXXXX)"
_TMPDIRS+=("$P_ABS_SNAPSHOT")
cp "$P_ABS_BASE/debug/build/cxx-AAAA/output" "$P_ABS_SNAPSHOT"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$P_ABS_BASE" "$P_ABS_LANE" --fresh-checkout

assert "P-abs: absent-buildroot seed exits 0" test "$RC" -eq 0
assert "P-abs: output file BYTE-UNCHANGED (no corruption from an empty-prefix match)" \
    cmp -s "$P_ABS_SNAPSHOT" "$P_ABS_LANE/target/debug/build/cxx-AAAA/output"
assert "P-abs: stderr names the absent buildroot stamp (actionable warn)" \
    bash -c 'printf "%s\n" "$1" | grep -qi "buildroot stamp absent"' _ "$ERR_OUT"

# P-eq: buildroot EQUALS the lane (genuine in-place build) — the baked path
# already reflects the lane's own root, so relocation must be a pure no-op.
P_EQ_BASE_PARENT="$(_make_base P-eq)"
P_EQ_BASE="$P_EQ_BASE_PARENT/target"
P_EQ_LANE="$(make_isolated_lane P-eq-lane)"
P_EQ_LANE_RP="$(realpath -m "$P_EQ_LANE")"
printf '%s' "$P_EQ_LANE_RP" > "${P_EQ_BASE}.buildroot"

mkdir -p "$P_EQ_BASE/debug/build/cxx-AAAA"
cat > "$P_EQ_BASE/debug/build/cxx-AAAA/output" <<EOF
cargo:CXXBRIDGE_DIR0=$P_EQ_LANE_RP/target/debug/build/cxx-AAAA/out/cxxbridge/include
EOF

P_EQ_SNAPSHOT="$(mktemp /tmp/test-seed-P-eq-snapshot-XXXXXX)"
_TMPDIRS+=("$P_EQ_SNAPSHOT")
cp "$P_EQ_BASE/debug/build/cxx-AAAA/output" "$P_EQ_SNAPSHOT"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$P_EQ_BASE" "$P_EQ_LANE" --fresh-checkout

assert "P-eq: equal-buildroot seed exits 0" test "$RC" -eq 0
assert "P-eq: output file unchanged (no-op; buildroot equals lane)" \
    cmp -s "$P_EQ_SNAPSHOT" "$P_EQ_LANE/target/debug/build/cxx-AAAA/output"
assert "P-eq: no relocation count > 0 reported on stderr" \
    bash -c '! printf "%s\n" "$1" | grep -qE "Relocated [1-9][0-9]* "' _ "$ERR_OUT"

# P-mismatch: buildroot DIFFERS from the lane (relocation is applicable per the
# gate) but the baked `output` file's actual bytes do NOT carry the recorded
# buildroot's prefix — simulating a canonicalization drift between the
# .buildroot stamp and what actually got baked (e.g. a symlinked vs. realpath
# worktree root at build time). grep -qF then matches nothing on the only
# candidate; the fix must warn instead of silently reporting a bare
# "Relocated 0" so the drift is visible rather than reading as success.
P_MISMATCH_BASE_PARENT="$(_make_base P-mismatch)"
P_MISMATCH_BASE="$P_MISMATCH_BASE_PARENT/target"
P_MISMATCH_LANE="$(make_isolated_lane P-mismatch-lane)"
printf '%s' "$P_FOREIGN" > "${P_MISMATCH_BASE}.buildroot"

mkdir -p "$P_MISMATCH_BASE/debug/build/cxx-AAAA"
cat > "$P_MISMATCH_BASE/debug/build/cxx-AAAA/output" <<EOF
cargo:CXXBRIDGE_DIR0=/tmp/some-other-uncanonicalized-wt/target/debug/build/cxx-AAAA/out/cxxbridge/include
EOF

P_MISMATCH_SNAPSHOT="$(mktemp /tmp/test-seed-P-mismatch-snapshot-XXXXXX)"
_TMPDIRS+=("$P_MISMATCH_SNAPSHOT")
cp "$P_MISMATCH_BASE/debug/build/cxx-AAAA/output" "$P_MISMATCH_SNAPSHOT"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$P_MISMATCH_BASE" "$P_MISMATCH_LANE" --fresh-checkout

assert "P-mismatch: differing-buildroot-but-no-candidate-match seed exits 0" test "$RC" -eq 0
assert "P-mismatch: output file BYTE-UNCHANGED (no candidate matched the recorded prefix)" \
    cmp -s "$P_MISMATCH_SNAPSHOT" "$P_MISMATCH_LANE/target/debug/build/cxx-AAAA/output"
assert "P-mismatch: stderr warns of the canonicalization-drift possibility (not a bare Relocated-0)" \
    bash -c 'printf "%s\n" "$1" | grep -qi "canonicali"' _ "$ERR_OUT"

# P3a: --reset-in-place does NOT relocate (scope guard, mirrors Block H's H3a).
# The relocation sweep must live entirely inside `if [ -n "$FRESH_CHECKOUT" ]`.
P3A_BASE_PARENT="$(_make_base P3a)"
P3A_BASE="$P3A_BASE_PARENT/target"
P3A_LANE="$(make_isolated_lane P3a-lane)"
printf '%s' "$P_FOREIGN" > "${P3A_BASE}.buildroot"

mkdir -p "$P3A_BASE/debug/build/cxx-AAAA"
cat > "$P3A_BASE/debug/build/cxx-AAAA/output" <<EOF
cargo:CXXBRIDGE_DIR0=$P_FOREIGN/target/debug/build/cxx-AAAA/out/cxxbridge/include
EOF

P3A_SNAPSHOT="$(mktemp /tmp/test-seed-P3a-snapshot-XXXXXX)"
_TMPDIRS+=("$P3A_SNAPSHOT")
cp "$P3A_BASE/debug/build/cxx-AAAA/output" "$P3A_SNAPSHOT"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$P3A_BASE" "$P3A_LANE" --reset-in-place

assert "P3a: --reset-in-place exits 0" test "$RC" -eq 0
assert "P3a: build/cxx-AAAA/output UNCHANGED under --reset-in-place (scope guard)" \
    cmp -s "$P3A_SNAPSHOT" "$P3A_LANE/target/debug/build/cxx-AAAA/output"

# P3b/c: warmth + safety guards, same --fresh-checkout fixture.
#   P3b — a sibling compiled artifact (out/libfoo.a) and the build dir itself
#         are NOT deleted by relocation (relocation only rewrites file content).
#   P3c — only files NAMED output/root-output are rewritten: a `.d` depfile and
#         a binary stub that ALSO contain the FOREIGN byte-string are left
#         BYTE-UNCHANGED (filename-scoped match, not a content scan).
P3BC_BASE_PARENT="$(_make_base P3bc)"
P3BC_BASE="$P3BC_BASE_PARENT/target"
P3BC_LANE="$(make_isolated_lane P3bc-lane)"
P3BC_D_SNAPSHOT="$(mktemp /tmp/test-seed-P3bc-d-snapshot-XXXXXX)"
P3BC_A_SNAPSHOT="$(mktemp /tmp/test-seed-P3bc-a-snapshot-XXXXXX)"
_TMPDIRS+=("$P3BC_D_SNAPSHOT" "$P3BC_A_SNAPSHOT")
printf '%s' "$P_FOREIGN" > "${P3BC_BASE}.buildroot"

mkdir -p "$P3BC_BASE/debug/build/cxx-AAAA/out"
cat > "$P3BC_BASE/debug/build/cxx-AAAA/output" <<EOF
cargo:CXXBRIDGE_DIR0=$P_FOREIGN/target/debug/build/cxx-AAAA/out/cxxbridge/include
EOF
cat > "$P3BC_BASE/debug/build/cxx-AAAA/build_script_build.d" <<EOF
$P_FOREIGN/target/debug/build/cxx-AAAA/build_script_build: $P_FOREIGN/crates/cxx/build.rs
EOF
printf 'ELF-stub-bytes %s\n' "$P_FOREIGN/target/debug/build/cxx-AAAA/out" \
    > "$P3BC_BASE/debug/build/cxx-AAAA/out/libfoo.a"

cp "$P3BC_BASE/debug/build/cxx-AAAA/build_script_build.d" "$P3BC_D_SNAPSHOT"
cp "$P3BC_BASE/debug/build/cxx-AAAA/out/libfoo.a" "$P3BC_A_SNAPSHOT"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$P3BC_BASE" "$P3BC_LANE" --fresh-checkout

assert "P3b/c: --fresh-checkout exits 0 (warmth/safety guards)" test "$RC" -eq 0

assert "P3b: build/cxx-AAAA/out/libfoo.a PRESERVED (warmth; not deleted)" \
    test -e "$P3BC_LANE/target/debug/build/cxx-AAAA/out/libfoo.a"
assert "P3b: build/cxx-AAAA build dir PRESERVED (not deleted, only rewritten)" \
    test -d "$P3BC_LANE/target/debug/build/cxx-AAAA"

assert "P3c: build_script_build.d BYTE-UNCHANGED (.d not in scope; filename-only match)" \
    cmp -s "$P3BC_D_SNAPSHOT" "$P3BC_LANE/target/debug/build/cxx-AAAA/build_script_build.d"
assert "P3c: out/libfoo.a BYTE-UNCHANGED (binary; never rewritten regardless of content)" \
    cmp -s "$P3BC_A_SNAPSHOT" "$P3BC_LANE/target/debug/build/cxx-AAAA/out/libfoo.a"

# Sanity: confirm relocation actually ran in this same fixture, so the guards
# above aren't vacuously true because relocation never fired at all.
P3BC_LANE_RP="$(realpath -m "$P3BC_LANE")"
assert "P3c: build/cxx-AAAA/output WAS relocated in this same run (guards non-vacuous)" \
    bash -c 'grep -qF "$1" "$2"' _ "$P3BC_LANE_RP" "$P3BC_LANE/target/debug/build/cxx-AAAA/output"

test_summary
