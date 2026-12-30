#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_seed_warm_lane.sh
# Hermetic tests for scripts/seed-warm-lane.sh. seed_warm_lane_harness_lib.sh,
# which runs the seed for them, documents its PATH stubs and captures.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh" ] || {
    echo "ERROR: seed_warm_lane_harness_lib.sh not found at $SCRIPT_DIR/seed_warm_lane_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/seed_warm_lane_harness_lib.sh
source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

# slot_holder_handshake_lib.sh — holder_wait_until_waiter_queued, the causal barrier Q5d/Q9 use.
[ -f "$SCRIPT_DIR/slot_holder_handshake_lib.sh" ] || { echo "ERROR: slot_holder_handshake_lib.sh not found at $SCRIPT_DIR/slot_holder_handshake_lib.sh"; exit 1; }
source "$SCRIPT_DIR/slot_holder_handshake_lib.sh"

echo "=== scripts/seed-warm-lane.sh hermetic tests (task 4660) ==="

seed_suite_init test-seed-isolation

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
# it does not otherwise exercise. Block U's U1 covers the refusal itself.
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

# ─────────────────────────────────────────────────────────────────────────────
# Block Q — acquisition-time lane-lock exclusivity (task #5223, PRD
# docs/prds/warm-lane-pool-cow-seeding.md §9.5 inv.11)
#
# The lane lock is an exclusive flock on the sibling-path ${LANE_DIR}.lock (the
# SAME convention thin-warm-lane.sh T3 / warm-lane-gc.sh's live-consumer probe
# already use) held across the destructive replace+clone, so a reseed never
# clobbers a lane a live consumer still holds (inv.2). Acquired by DEFAULT under
# --fresh-checkout (esc-5214/task 5354 fail-safe flip: the #5223 --lane-lock
# guard was opt-in and thus bypassable by a caller that simply omitted it — the
# exact esc-5214 acquire-path clobber). --lane-lock stays accepted (implied under
# --fresh-checkout; still the explicit opt-in for --reset-in-place, the B13
# control arm — no production pool acquire passes --reset-in-place since
# dark_factory:5380).
#
# Uses run_helper_real (real fixture: a non-empty <lane_dir>/target containing
# a sentinel file) so the mv/clobber actually executes or is actually refused.
# The held-lock scenarios start a BACKGROUNDED subshell lock-holder through
# _q_hold_lane_lock (below), not an fd inherited in this test shell, so
# contention is against a genuinely separate process -- deterministic
# RED/GREEN, no fixed-sleep race.
#
# Q1/Q2/Q3 (step-1/step-2). Q4 (step-3/step-4). Q5 (step-5/step-6).
# Q5d, Q6a/Q6b (task #5223 amend, reviewer_comprehensive test-coverage
# findings): Q5d exercises the previously-untested WAIT="unlimited"
# block-until-acquired branch (mixed-case, via a backgrounded seed run +
# done-marker file); Q6a/Q6b confirm the lock block genuinely spans
# --reset-in-place too, not just the --fresh-checkout path every case above
# exercises.
# Q3 (task 5354, REWRITTEN) + Q9 (task 5354, NEW) pin the fail-safe DEFAULT:
# with the lock HELD and --fresh-checkout but NO --lane-lock, seed REFUSES
# (Q3, WAIT=0 → exit 75) or QUEUEs (Q9, WAIT=unlimited → blocks then reseeds)
# rather than clobbering the live consumer (the esc-5214 acquire-path regression).
# Q7/Q8 (task 5354, NEW) pin the --assume-lane-lock-held opt-out that a caller
# already holding ${LANE_DIR}.lock (thin --reseed FD 9, gc reclaim FD 8) uses to
# skip the default acquire without self-refusing: Q7 = the opt-out is honored
# (seed reseeds instead of refusing), Q8 = --assume-lane-lock-held + --lane-lock
# is a contradiction (usage error, exit 2).
# Q10 (task 5354, NEW) pins the complementary SCOPING property: the fail-safe
# default acquire is gated on --fresh-checkout || --lane-lock and does NOT extend
# to bare --reset-in-place (B13 control arm; no production pool caller) — a held
# lock is ignored there (exit 0, not 75), the property Q6a/Q6b (reset-in-place
# WITH --lane-lock) and E1/H3a (reset-in-place, no held lock) leave unpinned.
# Q11/Q12/Q13 (task 5568, NEW) pin the lane-lock refusal's own discriminant.
# The normative statement — why 75 is the wrong code, why the flag is opt-in
# rather than an unconditional flip, and the dark-factory arm — lives in ONE
# place: docs/prds/warm-lane-pool-cow-seeding.md §9.5 inv.11, deliberately NOT
# restated here (G7 no-lockstep-duplication; same discipline as Block S/inv.12).
# What each case pins:
#   Q11 — --distinct-lock-refusal-rc on the flock -n arm: 77 with the flag
#         (a), 75 without it (b, the COMPAT PIN and (a)'s differential
#         partner: same fixture, same held lock, the flag the only
#         difference), plus the paths where the flag must be inert — success
#         (c), --assume-lane-lock-held (d), WAIT=unlimited (f). (e), the
#         --record-base mode, went with that mode (task 9317).
#   Q12 — the SAME rc contract on the flock -w N queue-timeout arm, with its
#         own compat pin: both arms share ONE rc (one cause, one remediation).
#   Q13 — the LANE_LOCK_CONTENDED stderr token on both arms, UNCONDITIONAL
#         (a/b with the flag absent, c with it present). Its non-vacuity
#         control is Q11c's token-absent assertion on the success path.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block Q: acquisition-time lane-lock exclusivity (--lane-lock) ---"

# Shared base fixture: base with empty sidecar so RUSTFLAGS+invocation guards pass.
Q_BASE_PARENT="$(_make_base Q)"
Q_BASE="$Q_BASE_PARENT/target"
mkdir -p "$Q_BASE/debug"
echo "base artifact" > "$Q_BASE/debug/base_artifact.a"

# _q_sentinel_lane <tag> — mint an isolated lane whose target/ holds a
# sentinel file, and echo it. Subshell-safe: it registers nothing.
_q_sentinel_lane() {
    local lane
    lane="$(make_isolated_lane "Q-lane-$1")" || return 1
    mkdir -p "$lane/target"
    echo "sentinel content" > "$lane/target/SENTINEL.txt"
    printf '%s\n' "$lane"
}

# _q_hold_lane_lock <lane> — start a BACKGROUNDED flock -x holder on
# ${lane}.lock and wait for its ready marker, which the holder touches only
# after acquiring, so the lock is provably held by a separate process when this
# returns (a fixed sleep would race the holder under load). Every Block Q holder
# starts here, so none can drop that wait. Sets Q_HELD_LOCK (the held lock
# file) and Q_HELD_LOCK_PID; release with _q_release_lane_lock.
_q_hold_lane_lock() {
    local lane="$1"
    Q_HELD_LOCK="${lane}.lock"
    local ready="${Q_HELD_LOCK}.ready-marker"
    _TMPDIRS+=("$Q_HELD_LOCK" "$ready")
    touch "$Q_HELD_LOCK"
    ( flock -x 9 && touch "$ready" && sleep 300 ) 9>"$Q_HELD_LOCK" &
    Q_HELD_LOCK_PID=$!
    _BGPIDS+=("$Q_HELD_LOCK_PID")
    holder_wait_for_marker "$ready" 150
}
_q_release_lane_lock() {
    kill "$Q_HELD_LOCK_PID" 2>/dev/null || true
    wait "$Q_HELD_LOCK_PID" 2>/dev/null || true
}

# ── Q1: lock HELD by a live consumer → --lane-lock refuses (EX_TEMPFAIL 75),
# does NOT clobber the lane (sentinel survives), cp never invoked. ───────────
Q_LANE1="$(_q_sentinel_lane 1)"
_q_hold_lane_lock "$Q_LANE1"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE1" --fresh-checkout --lane-lock

assert "Q1: lock held by live consumer → exit 75 (EX_TEMPFAIL)" test "$RC" -eq 75
assert "Q1: stderr mentions the lock/live-consumer refusal" \
    bash -c 'printf "%s\n" "$1" | grep -qiE "lock|consumer"' _ "$ERR_OUT"
assert "Q1: STDOUT is EMPTY (fail-closed, no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "Q1: sentinel file in <lane>/target still present (lane NOT clobbered)" \
    test -f "$Q_LANE1/target/SENTINEL.txt"
assert "Q1: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

_q_release_lane_lock

# ── Q2: lock FREE → --lane-lock succeeds (RC 0, stdout resolved <lane>/target,
# target replaced from base). ─────────────────────────────────────────────────
Q_LANE2="$(make_isolated_lane Q-lane2)"
mkdir -p "$Q_LANE2/target"
echo "sentinel content" > "$Q_LANE2/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE2" --fresh-checkout --lane-lock

assert "Q2: lock free → exit 0" test "$RC" -eq 0
assert "Q2: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE2/target"'" ]' _ "$OUT"
assert "Q2: sentinel file GONE (target was replaced from base)" \
    bash -c '[ ! -e "'"$Q_LANE2/target/SENTINEL.txt"'" ]'
assert "Q2: base_artifact.a IS present in <lane>/target (clone from base succeeded)" \
    test -f "$Q_LANE2/target/debug/base_artifact.a"
assert "Q2: cp invoked with --reflink=always" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"

# ── Q3: fail-safe DEFAULT — lock HELD, --fresh-checkout but NO --lane-lock →
# seed acquires the lane lock BY DEFAULT (esc-5214/task 5354) and REFUSES
# (EX_TEMPFAIL 75) rather than clobbering a live consumer's lane. This is the
# task-required regression: the #5223 guard is no longer bypassable by a caller
# that simply forgets --lane-lock (the exact esc-5214 acquire-path clobber).
# Pairs with Q9 (queue instead of refuse under WAIT=unlimited). ───────────────
Q_LANE3="$(_q_sentinel_lane 3)"
_q_hold_lane_lock "$Q_LANE3"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE3" --fresh-checkout
# NOTE: no --lane-lock above -- the lock is acquired by DEFAULT under --fresh-checkout.

assert "Q3: fail-safe default: lock held, no --lane-lock → exit 75 (EX_TEMPFAIL)" \
    test "$RC" -eq 75
assert "Q3: fail-safe default: stderr mentions the lock/live-consumer refusal" \
    bash -c 'printf "%s\n" "$1" | grep -qiE "lock|consumer"' _ "$ERR_OUT"
assert "Q3: fail-safe default: STDOUT is EMPTY (fail-closed, no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "Q3: fail-safe default: sentinel survives (lane NOT clobbered)" \
    test -f "$Q_LANE3/target/SENTINEL.txt"
assert "Q3: fail-safe default: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

_q_release_lane_lock

# ── Q4: FD-hygiene — a detached background trash-rm must NOT inherit the held
# lane-lock FD 9, so the lock is fully released the instant seed itself exits
# (not only once the orphaned background rm eventually finishes). ───────────
# REIFY_WARM_LANE_RESEED_TRASH_SYNC left UNSET (default async path) and a
# real non-empty target so a background trash rm is actually spawned; the
# sleeping rm stub (REIFY_TEST_SLEEP_RESEED_TRASH_RM=1) keeps that background
# process alive for ~2s so the immediate lock re-probe below is deterministic.
Q_LANE4="$(make_isolated_lane Q-lane4)"
mkdir -p "$Q_LANE4/target"
echo "stale artifact" > "$Q_LANE4/target/stale.a"
Q_LOCK4="${Q_LANE4}.lock"
_TMPDIRS+=("$Q_LOCK4")

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_SLEEP_RESEED_TRASH_RM=1 \
    run_helper_real "$Q_BASE" "$Q_LANE4" --fresh-checkout --lane-lock

assert "Q4: seed exits 0 (async trash rm spawned)" test "$RC" -eq 0
assert "Q4: lane lock is re-acquirable immediately after seed exits (no FD-9 leak to background rm)" \
    bash -c 'exec 8>"$1"; flock -n 8' _ "$Q_LOCK4"

# ── Q4b (task #5705): the DETERMINISTIC, load-independent companion to Q4.
#
# Q4 above probes an OBSERVABLE TIMING PROPERTY: it asks whether the lock reads
# back free the instant seed exits. That is the right property, but it can only
# ever fail PROBABILISTICALLY — pre-#5705 it went RED in roughly 2-8% of runs
# under host load and passed the rest of the time, because the window it catches
# is the scheduling gap between a background job's fork() and that child's
# close(9). Q4b instead asserts the STRUCTURAL fact that makes the timing
# property true (technique S, docs/prds/infra-test-wallclock-deflake.md §2):
# seed must have executed its explicit `flock -u 9` release path, which it
# announces on stderr. That marker is emitted or it is not — no load, no
# scheduling, no flake. Keeping BOTH is deliberate: Q4 is the end-to-end
# observation, Q4b is the regression guard that cannot silently degrade into a
# coin flip.
#
# Reuses the $ERR_OUT captured by the Q4 run above — no second seed invocation.
assert "Q4b: seed emits the explicit lane-lock release marker on stderr (the LOCK_UN path actually ran)" \
    bash -c 'printf "%s\n" "$1" | grep -q "explicit flock -u before exit"' _ "$ERR_OUT"

# ── Q4c (task #5705 code review): the BEHAVIOURAL guard. Q4/Q4b/Q4e between
# them prove the release path RAN; none of them proves it had the intended
# EFFECT. ─────────────────────────────────────────────────────────────────────
#
# THE COVERAGE HOLE THIS CLOSES, established by mutation: delete
# `trap _release_lane_lock EXIT` from scripts/seed-warm-lane.sh and exactly two
# asserts go red — Q4b's marker grep and Q4e's marker grep. BOTH of the
# "lock is re-acquirable immediately after seed exits" asserts still PASS,
# because the defect they target is a scheduling race that seed's own detached
# child almost always loses. So the only permanent guards were structural
# greps: they would still pass for a release that ran but did nothing — a
# typo'd `flock -u 9`, or a `flock -u` reordered after a close of FD 8 (which
# leaves the OFD locked while the marker still prints). The one behavioural
# check of the real semantics lived in test_seed_lane_lock_release_soak.sh,
# which is default-SKIPPING and therefore never runs in the gate.
#
# WHY Q4's EXISTING KNOB CANNOT FILL IT: REIFY_TEST_SLEEP_RESEED_TRASH_RM=1
# keeps a background rm alive past the probe, but that child runs
# _close_inherited_fds BEFORE it execs the sleeping rm stub, so the sleeper
# holds NO lane-lock FD and squats on nothing.
#
# THE FIXTURE: REIFY_TEST_LOCKFD_SQUATTER=1 makes run_helper_real's cp stub
# fork a plain `sleep` that inherits FD 8 (LANE_LOCK_FD) and never closes it. It outlives seed by
# construction, so at probe time a live process provably holds a dup of the OFD
# carrying seed's exclusive flock. The lock can then only read back FREE if
# seed's LOCK_UN really dropped it for the WHOLE open file description rather
# than merely for seed's own descriptor — which is the central claim of #5705,
# and is exactly what closing a descriptor cannot do.
#
# NON-VACUITY is structural, not a second timing observation: the three
# Q4c-fixture asserts pin that the squatter exists, is still alive at probe
# time, and that /proc/<pid>/fd/8 really resolves to THIS lane's lock file. If
# the fixture ever stops reproducing that shape it fails loudly instead of
# quietly degrading into "the lock was free because nothing held it".
Q_LANE4C="$(make_isolated_lane Q-lane4c)"
mkdir -p "$Q_LANE4C/target"
echo "stale artifact" > "$Q_LANE4C/target/stale.a"
Q_LOCK4C="${Q_LANE4C}.lock"
_TMPDIRS+=("$Q_LOCK4C")
Q_SQPID_FILE4C="$(mktemp /tmp/test-seed-warm-lane-lockfd-squatter-XXXXXX)"
_TMPDIRS+=("$Q_SQPID_FILE4C")

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    REIFY_TEST_LOCKFD_SQUATTER=1 REIFY_TEST_LOCKFD_SQUATTER_PIDFILE="$Q_SQPID_FILE4C" \
    run_helper_real "$Q_BASE" "$Q_LANE4C" --fresh-checkout --lane-lock

Q_SQPID4C="$(cat "$Q_SQPID_FILE4C" 2>/dev/null || true)"

assert "Q4c: seed exits 0 (the squatter fixture does not disturb the reseed itself)" \
    test "$RC" -eq 0
assert "Q4c-fixture: the cp stub recorded a squatter PID (the lane-lock-FD dup-holder was really forked)" \
    bash -c '[ -n "$1" ]' _ "$Q_SQPID4C"
assert "Q4c-fixture: that squatter is STILL ALIVE now that seed has exited (it outlives seed by construction)" \
    kill -0 "$Q_SQPID4C"
assert "Q4c-fixture: ... and it really holds a dup of seed's lane-lock FD 8 (/proc/<pid>/fd/8 resolves to THIS lane's lock)" \
    bash -c '[ "$(readlink "/proc/$1/fd/8" 2>/dev/null)" = "$(realpath "$2")" ]' _ "$Q_SQPID4C" "$Q_LOCK4C"
assert "Q4c: the lane lock is FREE anyway — LOCK_UN dropped it for the whole OFD, not just for seed's own descriptor" \
    bash -c 'exec 8>"$1"; flock -n 8' _ "$Q_LOCK4C"

kill "$Q_SQPID4C" 2>/dev/null || true

# ── Q4e (task #5705): the release must cover seed's FAILURE paths, not just its
# success tail. A release written as a trailing statement is UNREACHABLE the
# moment seed aborts after acquiring the lock — and seed has plenty of such
# aborts downstream of acquisition: the hard reflink error, the same-FS check,
# and every `set -euo pipefail` abort in the mid-run find walks and the
# _assert_delta_newer_than_build_outputs post-condition. All of those happen
# AFTER the orphan sweep has already forked its detached `{ rm -rf ...; } 9<&- &`
# child, so the identical fork-window race applies on every one of them.
#
# The fixture drives the reflink hard-error path — REIFY_TEST_REFLINK_OK is
# deliberately left UNSET, so run_helper_real's cp stub prints
# "cp: failed to clone: Operation not supported" and exits 1, and seed aborts
# with exit 1 having already acquired the lane lock.
#
# A pre-seeded ORPHANED trash entry (<lane-basename>.<pid> under the lane's own
# private dirname(LANE)/.reseed-trash) makes the orphan sweep fire, so a real
# detached child is forked before the abort; REIFY_TEST_SLEEP_RESEED_TRASH_RM=1
# keeps that child alive past the probe below. A Q4e-fixture assert pins that
# the sweep really ran, so the shape being tested cannot silently stop
# reproducing if the sweep's entry naming ever changes.
#
# HONEST SCOPE, as with Q4/Q4b: the MARKER assert is the deterministic RED here
# — it fails outright while the release is a tail statement. The lock-reacquire
# assert is the end-to-end companion and can only ever fail probabilistically
# (the detached child usually wins the race to its own close(9) during the
# mv+rmdir+cp work that precedes the abort). Both are kept for the same reason
# Q4 and Q4b both are.
Q_LANE4E="$(make_isolated_lane Q-lane4e)"
mkdir -p "$Q_LANE4E/target"
echo "stale artifact" > "$Q_LANE4E/target/stale.a"
Q_LOCK4E="${Q_LANE4E}.lock"
_TMPDIRS+=("$Q_LOCK4E")

Q_TRASH4E="$(dirname "$Q_LANE4E")/.reseed-trash"
mkdir -p "$Q_TRASH4E/$(basename "$Q_LANE4E").999999"
echo "orphan artifact" > "$Q_TRASH4E/$(basename "$Q_LANE4E").999999/orphan.a"

reset_calls
RUSTFLAGS="" REIFY_TEST_SLEEP_RESEED_TRASH_RM=1 \
    run_helper_real "$Q_BASE" "$Q_LANE4E" --fresh-checkout --lane-lock

assert "Q4e: seed ABORTS with exit 1 on the hard reflink error (downstream of a successful lane-lock acquire)" \
    test "$RC" -eq 1
assert "Q4e: ... and it really was the reflink hard-error path (stderr names the aborted clone)" \
    bash -c 'printf "%s\n" "$1" | grep -q "Reflink clone FAILED"' _ "$ERR_OUT"
assert "Q4e-fixture: the orphan sweep really forked a detached child before that abort (non-vacuity)" \
    bash -c 'printf "%s\n" "$1" | grep -q "Sweeping orphaned trash entry"' _ "$ERR_OUT"
assert "Q4e: seed emits the lane-lock release marker on the FAILURE path too (release is not tail-only)" \
    bash -c 'printf "%s\n" "$1" | grep -q "explicit flock -u before exit"' _ "$ERR_OUT"
assert "Q4e: lane lock is re-acquirable immediately after the ABORTED seed exits" \
    bash -c 'exec 8>"$1"; flock -n 8' _ "$Q_LOCK4E"

# ── Q5: bounded-wait "queue" via REIFY_WARM_LANE_LANE_LOCK_WAIT ─────────────
# The WAIT knob lets seed's own lane-lock acquire QUEUE (bounded flock -w N)
# instead of refusing instantly (flock -n, the WAIT-unset default from Q1-Q4
# above). It binds only a caller that lets seed self-acquire -- tests/infra
# (these blocks) and dark-factory's ephemeral warm-seed path
# (take_lane_lock=False). It is INERT on both production pool acquires, which
# pass --assume-lane-lock-held; there DF's outer flock carries the wait (30s)
# and the timeout code (124). See the --lane-lock note in
# scripts/seed-warm-lane.sh's header.
#
# Q5a: lock HELD (the _q_hold_lane_lock holder, as in Q1) + WAIT=1 -> still
# refuses (75), but only AFTER the bounded wait elapses -- i.e. it queued, it
# did not refuse at 0s like Q1.
# SECONDS is a plain lower-bound check (-ge, not -le/-lt) so it cannot be a
# flaky wall-clock UPPER bound (tests/infra/test_no_new_wallclock_upper_bounds.sh
# only flags -le/-lt time comparisons; a slower CI host only ever makes an
# elapsed-queued wait LONGER, never shorter, so -ge 1 cannot flake high).
Q_LANE5="$(_q_sentinel_lane 5)"
_q_hold_lane_lock "$Q_LANE5"

reset_calls
SECONDS=0
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_LANE5" --fresh-checkout --lane-lock
Q5A_WAITED_S=$SECONDS

assert "Q5a: lock held + WAIT=1 -> exit 75 (EX_TEMPFAIL) after the bounded wait" \
    test "$RC" -eq 75
assert "Q5a: bounded wait actually elapsed (queued, not an instant refuse like Q1)" \
    test "$Q5A_WAITED_S" -ge 1
assert "Q5a: sentinel file in <lane>/target still present (lane NOT clobbered)" \
    test -f "$Q_LANE5/target/SENTINEL.txt"
assert "Q5a: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

_q_release_lane_lock

# Q5b: lock FREE + WAIT=1 -> succeeds exactly as Q2 (the knob only changes
# behavior when the lock is contended; an uncontended flock -w N acquires on
# the very first try, same as flock -n or a bare blocking flock).
Q_LANE6="$(make_isolated_lane Q-lane6)"
mkdir -p "$Q_LANE6/target"
echo "sentinel content" > "$Q_LANE6/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_LANE6" --fresh-checkout --lane-lock

assert "Q5b: lock free + WAIT=1 -> exit 0" test "$RC" -eq 0
assert "Q5b: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE6/target"'" ]' _ "$OUT"
assert "Q5b: sentinel file GONE (target was replaced from base)" \
    bash -c '[ ! -e "'"$Q_LANE6/target/SENTINEL.txt"'" ]'

# Q5c: invalid WAIT knob value ("abc") -> usage error (exit 64), no target
# mutation -- rejected before the flock is even attempted.
Q_LANE7="$(make_isolated_lane Q-lane7)"
mkdir -p "$Q_LANE7/target"
echo "sentinel content" > "$Q_LANE7/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=abc \
    run_helper_real "$Q_BASE" "$Q_LANE7" --fresh-checkout --lane-lock

assert "Q5c: invalid WAIT knob ('abc') -> exit 64 (usage error)" test "$RC" -eq 64
assert "EXC-c: an invalid REIFY_WARM_LANE_LANE_LOCK_WAIT under --fresh-checkout exits BAD_KNOB ($(_exc_code BAD_KNOB))" \
    test "$RC" -eq "$(_exc_code BAD_KNOB)"
assert "Q5c: stderr names the invalid knob (REIFY_WARM_LANE_LANE_LOCK_WAIT)" \
    bash -c 'printf "%s\n" "$1" | grep -q "REIFY_WARM_LANE_LANE_LOCK_WAIT"' _ "$ERR_OUT"
assert "Q5c: sentinel file in <lane>/target still present (no target mutation)" \
    test -f "$Q_LANE7/target/SENTINEL.txt"
assert "Q5c: cp NEVER invoked (rejected before any mutation)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

# ── Q5d: bounded-wait "unlimited" (mixed-case) -> blocks until acquired,
# never refuses. Exercises the bare blocking `flock 9` branch
# (seed-warm-lane.sh's _llw_unlimited=1 path); same binding scope as Q5
# above. Mixed-case "UnLiMiTeD" also covers the case-insensitive glob match. ──
Q_LANE8="$(_q_sentinel_lane 8)"
_q_hold_lane_lock "$Q_LANE8"
Q_LOCK8="$Q_HELD_LOCK"

# Run seed itself in the BACKGROUND -- with WAIT=unlimited it must block for
# as long as the holder above lives. Completion signal is a done-marker file
# (touched only after run_helper_real returns), NOT the subshell PID's
# liveness: a finished-but-unreaped background job is a zombie, and `kill -0`
# on a zombie PID still succeeds, so PID liveness alone cannot distinguish
# "still blocked" from "done but not yet wait(1)-ed".
Q_DONE8="${Q_LANE8}.done-marker"
_TMPDIRS+=("$Q_DONE8" "${Q_DONE8}.rc" "${Q_DONE8}.out")

# REAL_STUB_DIR staleness guard (task #5633 code review): run_helper_real
# below runs inside the backgrounded subshell that follows, so any write it
# makes to REAL_STUB_DIR is confined to the subshell's own copy and is
# discarded when the subshell exits -- the same fork-local-write hazard
# the harness documents for _REAL_STUB_ROOT (and it is why
# RC/OUT are instead round-tripped through the .rc/.out files below). A
# reset placed inside run_helper_real itself cannot fix this: an unset made
# by the subshell is just as invisible to the main shell as a set would be.
# Clearing it HERE, in the MAIN shell, before backgrounding, is the only
# place a reset can actually take effect -- it makes staleness loud (a plain
# assert failure on an empty value) instead of plausible (a stale-but-still-
# valid directory left over from whichever run_helper_real call last ran in
# the main shell).
REAL_STUB_DIR=""

reset_calls
(
    RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=UnLiMiTeD \
        run_helper_real "$Q_BASE" "$Q_LANE8" --fresh-checkout --lane-lock
    printf '%s' "$RC" > "${Q_DONE8}.rc"
    printf '%s' "$OUT" > "${Q_DONE8}.out"
    touch "$Q_DONE8"
) &
Q_SEED8_PID=$!
_BGPIDS+=("$Q_SEED8_PID")

# OBSERVE seed blocked in its own `flock 9` on the lane lock: the holder lives
# until killed below, so once seed is queued the two not-done assertions that
# follow cannot be outrun.
assert "Q5d-setup: the backgrounded 'unlimited' seed is QUEUED on the lane lock (a blocked flock waiter on ${Q_LOCK8} is listed in /proc/locks)" \
    holder_wait_until_waiter_queued "$Q_LOCK8" 150
assert "Q5d: 'unlimited' (mixed-case) is still blocked while the lock is held (no done-marker yet)" \
    bash -c '[ ! -e "$1" ]' _ "$Q_DONE8"
assert "Q5d: sentinel file in <lane>/target still present while blocked (no clobber yet)" \
    test -f "$Q_LANE8/target/SENTINEL.txt"

# Release the holder; the queued seed should now acquire the lock and run.
_q_release_lane_lock

holder_wait_for_marker "$Q_DONE8" 150
wait "$Q_SEED8_PID" 2>/dev/null || true

Q5D_RC="$(cat "${Q_DONE8}.rc" 2>/dev/null || echo "unset")"
Q5D_OUT="$(cat "${Q_DONE8}.out" 2>/dev/null || echo "")"

assert "Q5d: after the holder releases, 'unlimited' seed completes with exit 0 (got '${Q5D_RC}')" \
    test "$Q5D_RC" -eq 0
assert "Q5d: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE8/target"'" ]' _ "$Q5D_OUT"
assert "Q5d: sentinel file GONE (target was replaced from base after unblocking)" \
    bash -c '[ ! -e "'"$Q_LANE8/target/SENTINEL.txt"'" ]'
assert "Q5d: base_artifact.a IS present in <lane>/target (clone from base succeeded)" \
    test -f "$Q_LANE8/target/debug/base_artifact.a"

# ── Q6: --lane-lock also guards --reset-in-place, not just --fresh-checkout ──
# The lock block runs BEFORE the mode-split (seed-warm-lane.sh comment: "so it
# guards BOTH --fresh-checkout and --reset-in-place"), but Q1-Q5 above only
# ever exercise --fresh-checkout. A future refactor that moved the lock block
# below the mode-split would silently drop reset-in-place protection with no
# failing test above -- Q6 pins the ordering directly against real fixtures.

# Q6a: lock HELD + --reset-in-place + --lane-lock, on a NON-EMPTY lane target
# (which --reset-in-place's OWN clobber guard would otherwise refuse with
# exit 1) -> exit 75, not 1: proves the lock check runs and refuses BEFORE
# the clobber guard gets a chance to run its own (different) refusal.
Q_LANE9="$(_q_sentinel_lane 9)"
_q_hold_lane_lock "$Q_LANE9"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE9" --reset-in-place --lane-lock

assert "Q6a: reset-in-place + lock held -> exit 75 (lock check precedes the clobber guard, not exit 1)" \
    test "$RC" -eq 75
assert "Q6a: stderr mentions the lock/live-consumer refusal (not the clobber-guard message)" \
    bash -c 'printf "%s\n" "$1" | grep -qiE "lock|consumer"' _ "$ERR_OUT"
assert "Q6a: sentinel file in <lane>/target still present (lane NOT touched)" \
    test -f "$Q_LANE9/target/SENTINEL.txt"
assert "Q6a: cp NEVER invoked" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

_q_release_lane_lock

# Q6b: lock FREE + --reset-in-place + --lane-lock, on an EMPTY lane (no
# pre-existing target/ at all, mirroring Block E's E1 fixture) -> exit 0:
# confirms the lock genuinely spans --reset-in-place's uncontended success
# path too, not just its held-lock refusal path in Q6a.
Q_LANE10="$(make_isolated_lane Q-lane10)"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE10" --reset-in-place --lane-lock

assert "Q6b: reset-in-place + lock free + empty lane -> exit 0" test "$RC" -eq 0
assert "Q6b: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE10/target"'" ]' _ "$OUT"
assert "Q6b: base_artifact.a IS present in <lane>/target (clone from base succeeded)" \
    test -f "$Q_LANE10/target/debug/base_artifact.a"
assert "Q6b: cp invoked with --reflink=always" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"

# ── Q7: --assume-lane-lock-held opt-out is HONORED — a caller that already holds
# ${LANE_DIR}.lock passes --assume-lane-lock-held so seed SKIPS its own default
# acquisition and does NOT self-refuse; since task 8624 it VERIFIES the hold
# instead (lane_lock_assert_held). The held-lock fixture (_q_hold_lane_lock's
# backgrounded flock -x holder) simulates the caller's own hold; with the opt-out seed reseeds
# normally (RC 0, target replaced) instead of refusing (75). This is the
# mechanism thin --reseed and gc reclaim (both on FD 8, LANE_LOCK_FD) rely on to
# avoid the flock-non-reentrancy self-refuse under the fail-safe default. ─────
Q_LANE12="$(_q_sentinel_lane 12)"
_q_hold_lane_lock "$Q_LANE12"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE12" --fresh-checkout --assume-lane-lock-held

assert "Q7: --assume-lane-lock-held + lock held → exit 0 (seed skipped its own acquire, no self-refuse)" \
    test "$RC" -eq 0
assert "Q7: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE12/target"'" ]' _ "$OUT"
assert "Q7: sentinel GONE (target replaced from base — the reseed actually ran)" \
    bash -c '[ ! -e "'"$Q_LANE12/target/SENTINEL.txt"'" ]'
assert "Q7: base_artifact.a present in <lane>/target (clone from base succeeded)" \
    test -f "$Q_LANE12/target/debug/base_artifact.a"
assert "Q7: cp invoked with --reflink=always" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"
# LH-B1 (task 8624; PRD L1 boundary B1): a hold by a separate process passes
# the verification.
assert "LH-B1 (Q7): a held lock passes the --assume-lane-lock-held verification (no LANE_LOCK_NOT_HELD on stderr)" \
    bash -c '! printf "%s\n" "$1" | grep -q "LANE_LOCK_NOT_HELD"' _ "$ERR_OUT"

_q_release_lane_lock

# ── Q7b (task #5705; FD 8 since task 8624): --assume-lane-lock-held must leave
# the CALLER's lock ALONE. seed drops a lane lock it acquired with
# lane_lock_release (an explicit `flock -u 8`) from an EXIT trap installed ONLY
# on its acquire path, and lane_lock_release keys only on the lib's owner
# record (scripts/lib_lane_lock.sh, LANE-LOCK RELEASE CONTRACT). Without those
# guards an `--assume-lane-lock-held` run would unlock a descriptor it
# INHERITED — releasing the caller's lock and re-opening the very inv.2
# clobber window --lane-lock exists to close. That is strictly worse than the
# bug being fixed, so it gets its own pinned test.
#
# MUTATION NOTE (R7): Q7b reds when release is unconditional, i.e. when
# lane_lock_release ignores the owner record AND seed's trap runs on every
# path. Per-guard measured rows: the message of the task 8624 commit "seed
# acquires, releases and asserts the lane lock through lib_lane_lock.sh".
#
# WHY Q7 ABOVE DOES NOT COVER THIS: Q7 holds the lock in a BACKGROUNDED
# SUBSHELL (`( flock -x 9 ... ) 9>"$LOCK" &`), so its descriptor belongs to
# that subshell and seed never inherits it — an unguarded `flock -u 8` inside
# seed would find FD 8 unopened and change nothing observable. The REAL shape
# of thin --reseed / gc reclaim is the caller holding the lock on FD 8 in the
# very process that execs seed, so Q7b holds it HERE, in the test shell, and
# lets run_helper_real's plain `bash "$SCRIPT"` child inherit it exactly as
# thin's would.
#
# The setup's `flock -n 8` stays the CONTINUATION line of its assert:
# tests/infra/test_flock_detached_fork_guard.sh's real-tree scan reads this
# file, and a standalone flock on an FD this file opens, upstream of its
# detached jobs, would be an acquire site there.
#
# The probe MUST be a separate process: flock is per-open-file-description, so
# a probe run inside this shell would see our own lock and succeed regardless.
#
# REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 (foreground trash rm) is load-bearing for
# DETERMINISM here, and is not the property under test: with the default async
# rm, seed forks a detached rm whose child transiently holds a dup of THIS
# SHELL's OFD 8 until its _close_inherited_fds runs — so the final "probe now
# succeeds" control
# below would race it exactly the way #5705's production bug races acquire_lane.
# Forcing the rm foreground leaves zero detached children, so the control is a
# clean two-way detector rather than a second copy of the race.
Q_LANE12B="$(make_isolated_lane Q-lane12b)"
mkdir -p "$Q_LANE12B/target"
echo "sentinel content" > "$Q_LANE12B/target/SENTINEL.txt"

Q_LOCK12B="${Q_LANE12B}.lock"
_TMPDIRS+=("$Q_LOCK12B")
touch "$Q_LOCK12B"

# _q7b_probe_refused / _q7b_probe_acquired: the Q4 probe form, wrapped so the
# assert lines stay readable. Both spawn a SEPARATE process (see above).
_q7b_probe_acquired() { bash -c 'exec 8>"$1"; flock -n 8' _ "$1"; }
_q7b_probe_refused()  { ! _q7b_probe_acquired "$1"; }

exec 8>"$Q_LOCK12B"
assert "Q7b-setup: the TEST SHELL itself holds the lane lock on FD 8 (thin --reseed's and gc reclaim's real shape, unlike Q7's backgrounded subshell)" \
    flock -n 8

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 \
    run_helper_real "$Q_BASE" "$Q_LANE12B" --fresh-checkout --assume-lane-lock-held

assert "Q7b: --assume-lane-lock-held with the caller's lock INHERITED on FD 8 → exit 0 (seed skipped its own acquire)" \
    test "$RC" -eq 0
assert "Q7b: seed does NOT announce a lane-lock release it does not own (marker absent from stderr)" \
    bash -c '! printf "%s\n" "$1" | grep -q "explicit flock -u before exit"' _ "$ERR_OUT"
assert "Q7b: the CALLER'S LOCK SURVIVED seed — a separate-process probe still cannot acquire it" \
    _q7b_probe_refused "$Q_LOCK12B"

exec 8>&-
assert "Q7b: ... and that same probe SUCCEEDS once the test shell drops FD 8 (a detector, not a constant refusal)" \
    _q7b_probe_acquired "$Q_LOCK12B"

# ── LH-B2/LH-B3 (task 8624, S20 L1 boundaries B2/B3; the LH- prefix keeps
# them apart from Block B's RUSTFLAGS B1-B3): --assume-lane-lock-held is
# VERIFIED, not trusted. A caller that claims a hold it does not have must not
# get a reseed: seed checks with lane_lock_assert_held BEFORE any target
# mutation and refuses with exit 70 and a `LANE_LOCK_NOT_HELD:` line
# (dark-factory maps 70 to FAULT). LH-B2: the lock file exists but nobody
# holds it. LH-B3: there is no lock file at all, and the check must not create
# one (A1). ─────────────────────────────────────────────────────────────────
Q_LANE_B2="$(make_isolated_lane Q-laneB2)"
mkdir -p "$Q_LANE_B2/target"
echo "sentinel content" > "$Q_LANE_B2/target/SENTINEL.txt"
Q_LOCK_B2="${Q_LANE_B2}.lock"
_TMPDIRS+=("$Q_LOCK_B2")
touch "$Q_LOCK_B2"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE_B2" --fresh-checkout --assume-lane-lock-held

assert "LH-B2: --assume-lane-lock-held with an UNHELD lock → exit 70" \
    test "$RC" -eq 70
assert "EXC-c: --assume-lane-lock-held with no holder exits LANE_LOCK_NOT_HELD ($(_exc_code LANE_LOCK_NOT_HELD))" \
    test "$RC" -eq "$(_exc_code LANE_LOCK_NOT_HELD)"
assert "LH-B2: stderr carries LANE_LOCK_NOT_HELD:" \
    bash -c 'printf "%s\n" "$1" | grep -qF "LANE_LOCK_NOT_HELD:"' _ "$ERR_OUT"
assert "LH-B2: STDOUT is EMPTY (fail-closed, no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "LH-B2: sentinel file in <lane>/target still present (lane NOT touched)" \
    test -f "$Q_LANE_B2/target/SENTINEL.txt"
assert "LH-B2: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

Q_LANE_B3="$(make_isolated_lane Q-laneB3)"
mkdir -p "$Q_LANE_B3/target"
echo "sentinel content" > "$Q_LANE_B3/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE_B3" --fresh-checkout --assume-lane-lock-held

assert "LH-B3: --assume-lane-lock-held with NO lock file → exit 70" \
    test "$RC" -eq 70
assert "LH-B3: stderr carries LANE_LOCK_NOT_HELD:" \
    bash -c 'printf "%s\n" "$1" | grep -qF "LANE_LOCK_NOT_HELD:"' _ "$ERR_OUT"
assert "LH-B3: STDOUT is EMPTY (fail-closed, no path emitted)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "LH-B3: the check did NOT create the lock file" \
    bash -c '[ ! -e "$1.lock" ]' _ "$Q_LANE_B3"
assert "LH-B3: sentinel file in <lane>/target still present (lane NOT touched)" \
    test -f "$Q_LANE_B3/target/SENTINEL.txt"

# ── Q8: --assume-lane-lock-held + --lane-lock is a CONTRADICTION → usage error
# (exit 2). --lane-lock says "acquire the lane lock yourself"; --assume-lane-lock-held
# says "the caller already holds it, do NOT acquire" — passing both is caller
# confusion, rejected loudly (naming BOTH flags) rather than silently picking a
# precedence. No held lock needed; rejected before any target mutation. ───────
Q_LANE13="$(make_isolated_lane Q-lane13)"
mkdir -p "$Q_LANE13/target"
echo "sentinel content" > "$Q_LANE13/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE13" --fresh-checkout --lane-lock --assume-lane-lock-held

assert "Q8: --lane-lock + --assume-lane-lock-held → exit 2 (usage error)" \
    test "$RC" -eq 2
assert "Q8: stderr names --lane-lock (the contradiction names both flags)" \
    bash -c 'printf "%s\n" "$1" | grep -q -- "--lane-lock"' _ "$ERR_OUT"
assert "Q8: stderr names --assume-lane-lock-held (the contradiction names both flags)" \
    bash -c 'printf "%s\n" "$1" | grep -q -- "--assume-lane-lock-held"' _ "$ERR_OUT"
assert "Q8: sentinel file in <lane>/target still present (no target mutation)" \
    test -f "$Q_LANE13/target/SENTINEL.txt"
assert "Q8: cp NEVER invoked (rejected before any mutation)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

# ── Q9: fail-safe DEFAULT queues under WAIT=unlimited — lock HELD,
# --fresh-checkout but NO --lane-lock + REIFY_WARM_LANE_LANE_LOCK_WAIT=unlimited
# → the default-acquired lane lock BLOCKS until the live consumer releases
# (never refuses), then reseeds. Pairs with Q3 (refuse at WAIT=0): together they
# pin "refuse OR queue rather than clobber" for the no-`--lane-lock` acquire path
# (the esc-5214 regression). Mirrors Q5d's backgrounded-seed + done-marker
# pattern, but WITHOUT --lane-lock (the lock is now default-on). ──────────────
Q_LANE11="$(_q_sentinel_lane 11)"
_q_hold_lane_lock "$Q_LANE11"
Q_LOCK11="$Q_HELD_LOCK"

# Run seed in the BACKGROUND -- with WAIT=unlimited and the lock held it must
# block until the holder below is killed. Completion signal is a done-marker
# file (touched only after run_helper_real returns), NOT PID liveness (a
# finished-but-unreaped bg job is a zombie whose PID `kill -0` still succeeds).
Q_DONE11="${Q_LANE11}.done-marker"
_TMPDIRS+=("$Q_DONE11" "${Q_DONE11}.rc" "${Q_DONE11}.out")

# REAL_STUB_DIR staleness guard (task #5633 code review) -- see the
# identical comment at Q5d/Q_LANE8 above: a reset made inside
# run_helper_real cannot reach the main shell from inside this backgrounded
# subshell, so it has to happen here instead.
REAL_STUB_DIR=""

reset_calls
(
    RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=unlimited \
        run_helper_real "$Q_BASE" "$Q_LANE11" --fresh-checkout
    printf '%s' "$RC" > "${Q_DONE11}.rc"
    printf '%s' "$OUT" > "${Q_DONE11}.out"
    touch "$Q_DONE11"
) &
Q_SEED11_PID=$!
_BGPIDS+=("$Q_SEED11_PID")

# Same causal barrier as Q5d: observe seed queued on the lane lock first.
assert "Q9-setup: the backgrounded 'unlimited' seed is QUEUED on the lane lock (a blocked flock waiter on ${Q_LOCK11} is listed in /proc/locks)" \
    holder_wait_until_waiter_queued "$Q_LOCK11" 150
assert "Q9: WAIT=unlimited + no --lane-lock is still BLOCKED while the lock is held (no done-marker yet)" \
    bash -c '[ ! -e "$1" ]' _ "$Q_DONE11"
assert "Q9: sentinel survives while blocked (no clobber yet)" \
    test -f "$Q_LANE11/target/SENTINEL.txt"

# Release the holder; the queued seed should now acquire the lock and reseed.
_q_release_lane_lock

holder_wait_for_marker "$Q_DONE11" 150
wait "$Q_SEED11_PID" 2>/dev/null || true

Q9_RC="$(cat "${Q_DONE11}.rc" 2>/dev/null || echo "unset")"
Q9_OUT="$(cat "${Q_DONE11}.out" 2>/dev/null || echo "")"

assert "Q9: after the holder releases, the queued seed completes with exit 0 (got '${Q9_RC}')" \
    test "$Q9_RC" -eq 0
assert "Q9: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE11/target"'" ]' _ "$Q9_OUT"
assert "Q9: sentinel GONE (target replaced from base after unblocking, queued-then-clobbered)" \
    bash -c '[ ! -e "'"$Q_LANE11/target/SENTINEL.txt"'" ]'
assert "Q9: base_artifact.a present in <lane>/target (clone from base succeeded)" \
    test -f "$Q_LANE11/target/debug/base_artifact.a"

# ── Q10: scoping guard — the fail-safe default acquire is SCOPED to
# --fresh-checkout (|| explicit --lane-lock) and DOES NOT extend to bare
# --reset-in-place — the B13 control arm, with no production pool caller since
# dark_factory:5380 (seed-warm-lane.sh gates its default acquire on
# `[ -n "$FRESH_CHECKOUT" ] || [ -n "$LANE_LOCK_OPT" ]`, deliberately NOT
# $RESET_IN_PLACE; the PRD keeps --lane-lock the explicit opt-in for the
# reset-in-place arm).
# Production inv.11 exclusivity does not rest on this default for either pool
# acquire (DF's outer flock holds it): PRD §9.5 inv.11, 2026-09-11 amendment.
# Q6a/Q6b exercise reset-in-place WITH --lane-lock, and
# E1/H3a exercise reset-in-place with NO held lock — so a leak of the default-on
# acquire into reset-in-place would silently pass every case above. Q10 pins it
# directly: a live consumer HOLDS ${LANE}.lock (_q_hold_lane_lock's backgrounded
# flock -x holder) and seed runs --reset-in-place WITHOUT --lane-lock/--assume-lane-lock-held
# on an EMPTY lane (Q6b's success-path fixture — reset-in-place refuses a
# non-empty target). Because reset-in-place does NOT default-acquire, the held
# lock is simply ignored and seed proceeds (RC 0, cp ran); if the default acquire
# leaked into reset-in-place this would instead refuse with exit 75. ───────────
Q_LANE14="$(make_isolated_lane Q-lane14)"

_q_hold_lane_lock "$Q_LANE14"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE14" --reset-in-place
# NOTE: no --lane-lock and no --assume-lane-lock-held -- bare --reset-in-place
# must NOT default-acquire, so the held lock above is ignored.

assert "Q10: reset-in-place + lock HELD + no --lane-lock → exit 0 (default acquire is NOT scoped to reset-in-place; not 75)" \
    test "$RC" -eq 0
assert "Q10: STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE14/target"'" ]' _ "$OUT"
assert "Q10: base_artifact.a present in <lane>/target (reset-in-place clone from base ran despite the held lock)" \
    test -f "$Q_LANE14/target/debug/base_artifact.a"
assert "Q10: cp invoked with --reflink=always (reset-in-place proceeded, not refused)" \
    bash -c 'grep "^cp" "$1" | grep -q -- "--reflink=always"' _ "$CALLS_FILE"

_q_release_lane_lock

# ── Q11: --distinct-lock-refusal-rc — the lane-lock refusal gets its OWN exit
# code, distinct from EX_TEMPFAIL 75 (task 5568). ───────────────────────────
#
# The contract and its rationale live in ONE place —
# docs/prds/warm-lane-pool-cow-seeding.md §9.5 inv.11 ("Refusal signal") — and
# are deliberately not restated here (G7). These cases pin the runtime
# BEHAVIOUR: the exit code with and without the flag, on both refusal arms,
# and the paths where the flag must be inert.
#
# The flag string is spelled once here and reused by every case below.
Q11_FLAG="--distinct-lock-refusal-rc"
# The stderr marker Q13 pins, hoisted here because Q11c doubles as Q13's
# non-vacuity control (the token must be ABSENT on a success run).
Q_CONTENDED_TOKEN="LANE_LOCK_CONTENDED"

# Q11a: lock HELD + the flag → 77, and the refusal is otherwise IDENTICAL to
# Q1 (fail-closed stdout, lane not clobbered, no clone attempted). The flag
# selects a code; it must not weaken the guard the code reports.
Q_HELD_LANE="$(_q_sentinel_lane q11a)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock "$Q11_FLAG"

assert "Q11a: lock held + --distinct-lock-refusal-rc → exit 77 (lock contention), NOT 75 (disk pressure)" \
    test "$RC" -eq 77
assert "EXC-c: a contended lock under --distinct-lock-refusal-rc exits LANE_LOCK_CONTENDED ($(_exc_code LANE_LOCK_CONTENDED))" \
    test "$RC" -eq "$(_exc_code LANE_LOCK_CONTENDED)"
assert "Q11a: STDOUT is EMPTY (fail-closed, no path emitted — the flag does not weaken the guard)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "Q11a: sentinel file in <lane>/target still present (lane NOT clobbered)" \
    test -f "$Q_HELD_LANE/target/SENTINEL.txt"
assert "Q11a: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
_q_release_lane_lock

# Q11b: COMPAT PIN — the SAME fixture and the SAME held lock as Q11a, with the
# flag ABSENT → 75, unchanged. This assertion must stay green FOREVER: it is
# what keeps an unpatched dark-factory on today's exact behaviour, and hence
# what makes either landing order safe. Read as a differential against Q11a,
# it also proves the flag is the SOLE cause of the rc change (nothing else in
# this invocation differs).
Q_HELD_LANE="$(_q_sentinel_lane q11b)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock
# NOTE: no --distinct-lock-refusal-rc above -- that omission IS the test.

assert "Q11b: COMPAT PIN — lock held, flag ABSENT → exit 75 unchanged (an unpatched dark-factory sees today's behaviour)" \
    test "$RC" -eq 75
assert "EXC-c: a contended lock by default exits LANE_LOCK_REFUSED ($(_exc_code LANE_LOCK_REFUSED))" \
    test "$RC" -eq "$(_exc_code LANE_LOCK_REFUSED)"
assert "Q11b: COMPAT PIN — sentinel survives (default refusal path otherwise unchanged)" \
    test -f "$Q_HELD_LANE/target/SENTINEL.txt"
_q_release_lane_lock

# Q11c: the flag NEVER perturbs the success path — lock FREE + the flag → 0
# and the ordinary resolved-path stdout, exactly as Q2. A code that only names
# a refusal must be invisible when there is no refusal.
#
# This case also carries Q13's NON-VACUITY control: the LANE_LOCK_CONTENDED
# token must be ABSENT here. Without it, every token assertion in Q13 would
# still pass if the token were printed unconditionally at startup, which would
# make `grep LANE_LOCK_CONTENDED` a constant rather than a detector. Same
# fixture, same invocation — one extra assertion rather than a second lane.
Q_LANE17="$(make_isolated_lane Q-lane17)"
mkdir -p "$Q_LANE17/target"
echo "sentinel content" > "$Q_LANE17/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_LANE17" --fresh-checkout --lane-lock "$Q11_FLAG"

assert "Q11c: flag + lock FREE → exit 0 (the flag never perturbs the success path)" \
    test "$RC" -eq 0
assert "Q11c: flag + lock FREE → STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE17/target"'" ]' _ "$OUT"
assert "Q11c: flag + lock FREE → clone from base actually ran" \
    test -f "$Q_LANE17/target/debug/base_artifact.a"
assert "Q11c: NON-VACUITY for Q13 — the $Q_CONTENDED_TOKEN token is ABSENT on the success path (a detector, not a constant)" \
    bash -c '! printf "%s\n" "$2" | grep -q "$1"' _ "$Q_CONTENDED_TOKEN" "$ERR_OUT"

# Q11d/Q11f: the flag is ACCEPTED-BUT-INERT — never a usage error —
# wherever seed acquires no lock and no refusal arm is reachable. The usage
# text and §9.5 inv.11 both invite dark-factory to pass it UNCONDITIONALLY
# rather than replicating seed's internal mode logic; these two cases pin
# each path that promise covers, so a future tightening cannot silently turn a
# DF invocation into a hard exit-2 fault.
#
# (Contrast Q8: --assume-lane-lock-held + --lane-lock IS a usage error, because
# those two make CONTRADICTORY assertions about who holds the lock; this flag
# only selects a code for an outcome that may not occur.)

# Q11d: under --assume-lane-lock-held, with another process holding the lock.
# NOT a usage error (exit 2) and NOT a refusal (75/77): exit 0. The holder is
# BACKGROUNDED (Q7's shape), so seed does not inherit FD 9 — and
# --assume-lane-lock-held makes seed skip its own acquire anyway.
Q_HELD_LANE="$(_q_sentinel_lane q11d)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --assume-lane-lock-held "$Q11_FLAG"

assert "Q11d: flag + --assume-lane-lock-held (lock held elsewhere) → exit 0 — accepted-but-inert, NOT a usage error (2) and NOT a refusal (75/77)" \
    test "$RC" -eq 0
assert "Q11d: flag + --assume-lane-lock-held → STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_HELD_LANE/target"'" ]' _ "$OUT"
assert "Q11d: flag + --assume-lane-lock-held → stderr carries NO unknown-argument complaint" \
    bash -c '! printf "%s\n" "$1" | grep -qiE "unknown|unrecognized"' _ "$ERR_OUT"
_q_release_lane_lock

# Q11f: under REIFY_WARM_LANE_LANE_LOCK_WAIT=unlimited, where seed blocks until
# acquired and neither refusal arm exists — so $LANE_LOCK_REFUSAL_RC is
# computed but never reachable.
Q_LANE_Q11F="$(make_isolated_lane Q-lane-q11f)"
mkdir -p "$Q_LANE_Q11F/target"
echo "sentinel content" > "$Q_LANE_Q11F/target/SENTINEL.txt"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=unlimited \
    run_helper_real "$Q_BASE" "$Q_LANE_Q11F" --fresh-checkout --lane-lock "$Q11_FLAG"

assert "Q11f: WAIT=unlimited + the flag, lock FREE → exit 0 (inert; no refusal arm is reachable)" \
    test "$RC" -eq 0
assert "Q11f: WAIT=unlimited + the flag → STDOUT is exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$Q_LANE_Q11F/target"'" ]' _ "$OUT"

# ── Q12: the SAME rc contract on the BOUNDED-QUEUE timeout arm (task 5568).
# Q11 covers the flock -n immediate refusal; this covers flock -w N timing
# out. Both arms share ONE rc — identical cause, identical remediation; see
# §9.5 inv.11 for why splitting them would be wrong. ───────────────────────

# Q12a: lock HELD + WAIT=1 + the flag → 77 after the bounded wait elapsed.
# The SECONDS check is a plain LOWER bound (-ge, never -le/-lt): it proves the
# run queued rather than refusing instantly like Q11a, and it cannot flake,
# because a slower host only ever makes an elapsed queued wait LONGER.
# (tests/infra/test_no_new_wallclock_upper_bounds.sh flags -le/-lt time
# comparisons for exactly this reason — same idiom and rationale as Q5a.)
Q_HELD_LANE="$(_q_sentinel_lane q12a)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
SECONDS=0
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock "$Q11_FLAG"
Q12A_WAITED_S=$SECONDS

assert "Q12a: queue timeout + --distinct-lock-refusal-rc → exit 77 (same rc as the flock -n arm; one cause, one code)" \
    test "$RC" -eq 77
assert "Q12a: bounded wait actually elapsed (queued, not an instant refuse like Q11a)" \
    test "$Q12A_WAITED_S" -ge 1
assert "Q12a: sentinel file in <lane>/target still present (lane NOT clobbered)" \
    test -f "$Q_HELD_LANE/target/SENTINEL.txt"
assert "Q12a: cp NEVER invoked (refused before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
_q_release_lane_lock

# Q12b: COMPAT PIN for the queue arm — same fixture, same WAIT=1, flag ABSENT
# → 75 unchanged. Q11b's guarantee, extended to the second refusal arm: both
# arms must keep today's default so an unpatched dark-factory is unaffected.
Q_HELD_LANE="$(_q_sentinel_lane q12b)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock
# NOTE: no --distinct-lock-refusal-rc above -- that omission IS the test.

assert "Q12b: COMPAT PIN — queue timeout, flag ABSENT → exit 75 unchanged" \
    test "$RC" -eq 75
assert "Q12b: COMPAT PIN — sentinel survives (default queue-refusal path otherwise unchanged)" \
    test -f "$Q_HELD_LANE/target/SENTINEL.txt"
_q_release_lane_lock

# ── Q13: the OPERATOR-facing half of the discriminant — the stable, machine-
# greppable LANE_LOCK_CONTENDED marker on stderr, emitted by BOTH refusal arms
# UNCONDITIONALLY (task 5568). Why the token exists and why it is ungated:
# §9.5 inv.11, not restated here (G7). ─────────────────────────────────────
#
# NOT redundant with Q11/Q12, which own the rc contract: these cases assert
# only the token, on the two arms x flag-absent/flag-present. The token also
# UNIFIES the arms, whose prose otherwise diverges ("held by a live consumer"
# vs "still held ... after waiting Ns") with no shared grep. Non-vacuity — the
# token must be ABSENT on a success run — is pinned by Q11c.

# Q13a: flock -n refusal, flag ABSENT → the token is present. This is the case
# that matters most: it is the UNPATCHED-FLEET configuration, where the rc is
# still the ambiguous 75 and the token is the ONLY discriminant.
Q_HELD_LANE="$(_q_sentinel_lane q13a)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock

assert "Q13a: flock -n refusal, flag ABSENT → stderr carries the $Q_CONTENDED_TOKEN marker (the ONLY discriminant on an unpatched fleet)" \
    bash -c 'printf "%s\n" "$2" | grep -q "$1"' _ "$Q_CONTENDED_TOKEN" "$ERR_OUT"
_q_release_lane_lock

# Q13b: flock -w timeout refusal, flag ABSENT → the SAME token, so one grep
# catches both arms despite their divergent prose.
Q_HELD_LANE="$(_q_sentinel_lane q13b)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock

assert "Q13b: queue-timeout refusal emits the SAME $Q_CONTENDED_TOKEN token (one grep catches BOTH arms)" \
    bash -c 'printf "%s\n" "$2" | grep -q "$1"' _ "$Q_CONTENDED_TOKEN" "$ERR_OUT"
_q_release_lane_lock

# Q13c: both arms WITH the flag → the token is STILL present, i.e. it is
# unconditional rather than an artifact of the new code path. (The rc under
# the flag is Q11a's/Q12a's contract, not re-asserted here.)
Q_HELD_LANE="$(_q_sentinel_lane q13c1)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock "$Q11_FLAG"

assert "Q13c: flock -n refusal WITH the flag → the $Q_CONTENDED_TOKEN token is STILL present (unconditional, not gated on the flag)" \
    bash -c 'printf "%s\n" "$2" | grep -q "$1"' _ "$Q_CONTENDED_TOKEN" "$ERR_OUT"
_q_release_lane_lock

Q_HELD_LANE="$(_q_sentinel_lane q13c2)"
_q_hold_lane_lock "$Q_HELD_LANE"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_LANE_LOCK_WAIT=1 \
    run_helper_real "$Q_BASE" "$Q_HELD_LANE" --fresh-checkout --lane-lock "$Q11_FLAG"

assert "Q13c: queue-timeout refusal WITH the flag → the $Q_CONTENDED_TOKEN token is STILL present on the queue arm too" \
    bash -c 'printf "%s\n" "$2" | grep -q "$1"' _ "$Q_CONTENDED_TOKEN" "$ERR_OUT"
_q_release_lane_lock

# ─────────────────────────────────────────────────────────────────────────────
# Block V: detached trash-rm holds no caller FD (task #6219) — originally,
# the two backgrounded trash-rm jobs in scripts/seed-warm-lane.sh (the orphan
# sweep, the reseed-trash rm) closed only the lane-lock FD they knew about
# (`9<&-`) and did NOT redirect fd 1/fd 2 at all. Both are now fixed: fd 1/fd
# 2 are redirected to /dev/null, and every OTHER inherited descriptor -- not
# just a hardcoded FD 9 or FD 8 -- is closed generically via
# `_close_inherited_fds` (task #6219 amendment; see its doc-comment in
# scripts/seed-warm-lane.sh, next to the log helpers). A caller that captures
# the script's stdout through a PIPE rather than a file — _reseed_lane in
# scripts/warm-lane-gc.sh, whose `2>&1 | while IFS= read -r line; do warn "  [seed] $line"; done` is the live
# example — therefore blocks until that detached rm ALSO exits, defeating the
# whole point of detaching a possibly-large-tree rm from the acquire path.
#
# Method: a PATH-shimmed `rm` records its OWN fd 1/fd 2 targets for any
# `*/.reseed-trash/*` argument, then no-ops (exit 0) IMMEDIATELY — no sleep,
# no hang, no timing dependence (tests/infra/test_no_new_wallclock_upper_bounds.sh
# is a live static guard against new wall-clock upper-bound asserts, and this
# pool-bucket suite's C-P3 discipline requires load-independent verdicts). The
# shim opens its own log file so the probe cannot perturb what it measures.
#
# fd-PROBING MECHANIC: the shim captures its own PID (`$BASHPID`) into a
# plain variable FIRST, outside any command substitution, and reads each
# descriptor through that saved PID's /proc fd directory. A self-referential
# probe spelled inside `$(...)` reads the capture pipe instead; mechanism and
# guard: tests/infra/README.md "Self-referential fd-probe guard".
#
# The whole invocation deliberately mirrors the real blocking caller,
# _reseed_lane in scripts/warm-lane-gc.sh — `bash "$SCRIPT" ... 2>&1 | consumer` — so
# BOTH fd 1 and fd 2 are the SAME pipe in one run, covering both descriptors.
# Neither run_helper nor run_helper_real fits: both capture stdout via a real
# FILE precisely to dodge this hang (see the NOTE in
# run_helper_real), so this block invokes the script directly through its own
# bespoke pipe-connected stub dir instead.
#
# TIMING: pre-fix, the detached child still inherits the pipe, so THIS
# invocation blocks on it too — but only for the instant the shim needs to
# printf+exit (no sleep in the shim), so the test does not hang; the
# pipeline's own completion is then a valid, already-settled read of the log.
# Post-fix, the pipeline no longer waits on the grandchild at all, so the
# shim's log write can race the main shell's very next statement (confirmed
# empirically: an unconditional read immediately after the pipeline is
# sometimes empty post-fix). Every log read below therefore goes through
# `_wait_until` rather than a bare read, so the block is deterministic in
# BOTH the RED and the GREEN state, with no upper-bound timing assertion.
#
# Non-vacuity is the load-bearing part of the design — independent guards are
# required throughout, because a "does not hold a descriptor onto X" assert
# would otherwise pass trivially if the fixture never connected the resource
# or the site never fired:
#   V3/V7 (site-fired):  the shim log really carries an entry for the path.
#   V4    (pipe-wired):  REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 forces the
#         reseed-trash rm (only, its SYNC branch) into the FOREGROUND, where
#         inheriting the pipe is CORRECT — asserting THAT invocation's fd 1
#         IS `pipe:*` proves, in the same harness, that a pipe was genuinely
#         connected.
#   V12   (FD-8-wired): the same SYNC knob, wrapped in the gc-mirroring
#         exec-8/exec-9 lock harness (see V9-V13 below), proves the harness
#         genuinely holds FD 8 open across the (now-foreground) reseed-trash
#         rm — the FD-8 analogue of V4's role for the pipe.
#
# V9-V13 EXTEND this block with a SECOND caller descriptor: warm-lane-gc.sh's
# own EXCLUSIVE lane-lock FD (8, ${lane}.lock — in scripts/warm-lane-gc.sh,
# _with_entry_gate's lane_lock_acquire and later lane_lock_release, with
# _reseed_lane's seed subshell + pipe run between them). See
# scripts/seed-warm-lane.sh's `_close_inherited_fds` doc-comment (next to the log helpers) and its LANE-LOCK RELEASE CONTRACT
# block for the full flock-is-attached-to-the-OPEN-FILE-DESCRIPTION argument
# for why a detached child inheriting a dup of FD 8 keeps gc's exclusive
# lane lock held for its entire orphaned rm -rf, even after gc's own
# `exec 8>&-` — making the lane read as locked to every later consumer
# against a process that is not a consumer at all (not restated here, G7).
# The rm shim below now records a FOURTH tab-separated field: the child's
# full /proc/$BASHPID/fd inventory (TAB-joined `<n>=><target>` items — see
# the shim comment below for why tab rather than space), so V9-V13 can
# target a SPECIFIC lock path rather than fd 1/fd 2 alone — a "no fd >= 3"
# assert would be flaky, a healthy inventory legitimately carries a
# transient pipe: entry from the probe's own $(readlink ...) plus
# 255=><shim path> and 0/1/2=>/dev/null. The V8 structural detector gains a
# matching second criterion (a DETACH line must call `_close_inherited_fds`,
# not just carry a stdout redirect), asserted
# separately as V13 so V8's own original, narrower assertion is unaffected
# and stays green throughout.
#
# V14-V18 (task #6219 amendment 2) close the block's remaining asymmetry: fd
# 1, fd 2 and the fd>=3 inventory were all measured, fd 0 never was -- and fd
# 0 was exactly the half of the header's PIPE-SAFE claim that was untrue,
# because it rested on bash's async-list /dev/null stdin default, which
# applies only "in the absence of any explicit redirections" and so never
# reached the orphan-sweep detach nested inside `while ... done < <(find
# ...)`. V14/V15 assert fd 0 for both sites off the same field-4 inventory
# the FD-8 arm already records (V15 was RED); V16 is their non-vacuity
# control, in the SYNC/foreground harness where inheriting the caller's stdin
# is CORRECT -- which is also why every invocation in the V0-V7 arms is now
# wired to a REAL stdin FILE rather than the runner's ambient stdin. V17 adds
# the matching structural criterion (a DETACH line must carry an explicit
# `</dev/null`), and V18 pins the shipped `_close_inherited_fds` body itself:
# its close-error suppression must scope to the eval builtin rather than
# permanently redirecting the shell's own stderr.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block V: detached trash-rm holds no caller FD (task #6219) ---"

# Fixture: direct copy of the I14/Block T recipe — a base with a
# real artifact + its build-config stamp (RUSTFLAGS="" to match it), and a
# lane with a NON-EMPTY target so seed takes the rename-to-trash path. No
# .fingerprint/ dir anywhere in the base, so inv.13's delta-touch-base guard
# (_assert_delta_touch_base_substantiated) takes its vacuous skip and neither
# --base-commit nor REIFY_WARM_LANE_ALLOW_NO_BASE_COMMIT is needed — same
# discipline as Block T's own fixture. One lane fixture serves both
# invocations below (the async default and the SYNC control arm): after the
# first invocation, target/ holds the freshly cloned base content, which is
# itself non-empty, so the second invocation takes the same rename-to-trash
# path again.
V_BASE_PARENT="$(_make_base V)"
V_BASE="$V_BASE_PARENT/target"
mkdir -p "$V_BASE/debug"
echo "base artifact" > "$V_BASE/debug/base_artifact.a"

V_LANE="$(make_isolated_lane V-lane)"
mkdir -p "$V_LANE/target"
echo "stale" > "$V_LANE/target/stale.a"

# Bespoke PATH stub dir (mirrors Block T's t4-*-stub pattern in _t4_control):
# minted under $_LANE_ROOT so the suite's single EXIT trap reclaims it, with
# no new _TMPDIRS registration.
V_STUB="$(mktemp -d "$_LANE_ROOT/V-stub-XXXXXX")"

# cp: the reflink-OK body from run_helper_real's cp stub, trimmed to just
# the physical copy -- this block does not need the FD9-squatter arm.
cat > "$V_STUB/cp" << 'V_CP_STUB_EOF'
#!/usr/bin/env bash
src=""
dest=""
for arg in "$@"; do
    case "$arg" in
        -a|--reflink=always) ;;
        -*) ;;
        *) [ -z "$src" ] && src="$arg" || dest="$arg" ;;
    esac
done
if [ -n "$src" ] && [ -n "$dest" ]; then
    /bin/cp -a "$src" "$dest"
fi
exit 0
V_CP_STUB_EOF
chmod +x "$V_STUB/cp"

# git: copied verbatim from the suite's shared stub -- the .fingerprint-
# vacuous-skip fixture never consults REIFY_TEST_GIT_DIFF_FILES/HEAD.
cp "$STUB_DIR/git" "$V_STUB/git"

# rm: the fd-probing shim. Built on run_helper_real's PIN rm-stub shape --
# same */.reseed-trash/* glob, same exec /bin/rm passthrough for every other
# rm call (build-dir invalidation etc.) -- with the no-op arm extended to
# record its own fd 1/fd 2 targets before exiting. See the block header above
# for why $BASHPID (captured into a plain variable before the command
# substitution) stands in for /proc/self here. Written as a quoted heredoc
# into a mktemp'd dir, matching every other stub in this file.
#
# Fourth field (task #6219 FD-8 arm): the child's full fd inventory, built
# into a plain variable BEFORE the printf so the log write itself is never
# what gets measured -- TAB-joined "<n>=><target>" items read via
# /proc/$_v_mypid/fd (BASHPID, never /proc/self, same reason as fd 1/fd 2
# above). TAB rather than space (amendment, robustness): the outer record is
# itself tab-separated (`IFS=$'\t' read -r path fd1 fd2 fdset`, below), and
# `read` assigns any surplus fields AND their intervening delimiters
# verbatim to the LAST named variable, so joining inner items on the SAME
# delimiter the outer read already special-cases is free -- no escaping
# needed. A space-joined inventory, by contrast, breaks on any target path
# containing a space (word-splits one logical item into two) and is subject
# to pathname expansion wherever a target contains glob metacharacters (a
# healthy inventory legitimately contains one, "pipe:[12345]") when a
# consumer later does `for item in $fdset`; tab avoids the first hazard
# outright and _v_fdset_has_target below additionally disables globbing for
# the second. MEASURED while building this: each $(readlink ...) below --
# including the fd1/fd2 reads themselves -- transiently occupies a
# descriptor in THIS shim's own table, so a HEALTHY inventory legitimately
# contains a pipe: entry (observed at fd 3) plus 255=><this shim's path> and
# 0/1/2=>/dev/null (bash's own async-list stdin default) even post-fix.
# Callers must therefore target a SPECIFIC path, never assert "no fd >= 3" --
# that would be flaky by construction.
cat > "$V_STUB/rm" << 'V_RM_STUB_EOF'
#!/usr/bin/env bash
for arg in "$@"; do
    case "$arg" in
        */.reseed-trash/*)
            _v_mypid="$BASHPID"
            _v_fdset=""
            for _v_fdpath in "/proc/$_v_mypid/fd/"*; do
                _v_fdset="$_v_fdset"$'\t'"${_v_fdpath##*/}=>$(readlink "$_v_fdpath" 2>/dev/null || true)"
            done
            printf '%s\t%s\t%s\t%s\n' "$arg" \
                "$(readlink "/proc/$_v_mypid/fd/1")" \
                "$(readlink "/proc/$_v_mypid/fd/2")" \
                "${_v_fdset#$'\t'}" \
                >> "$REIFY_TEST_FDLOG"
            exit 0
            ;;
    esac
done
exec /bin/rm "$@"
V_RM_STUB_EOF
chmod +x "$V_STUB/rm"

V_TRASH_GLOB="*/.reseed-trash/$(basename "$V_LANE").*"

# _v_fdlog_has_entry <fdlog> <path-glob> [exclude-exact-path] -- _wait_until
# predicate: true once <fdlog> carries a line whose path (tab-separated
# field 1) matches <glob>, other than a line whose path is EXACTLY
# [exclude-exact-path] if given. Mirrors _calls_file_has_trash_rm's
# line-match shape. The optional exclusion exists only for the
# V9-V13 arm below (task #6219 FD-8 arm): one seed invocation there fires
# BOTH detach sites into a SHARED fdlog, and the reseed-trash rename entry's
# PID suffix is unknown ahead of time and not safely distinguishable from
# the orphan-sweep entry's suffix by a glob (both are plain digit strings),
# so it is identified by eliminating the orphan's exact, test-planted path
# rather than by pattern or by log-write order (log-write order is never
# assumed in this file -- see the V4 comment above on the ambiguity that
# once flaked because of it).
_v_fdlog_has_entry() {
    local fdlog="$1" glob="$2" exclude="${3:-}" path
    [ -f "$fdlog" ] || return 1
    while IFS=$'\t' read -r path _ _ _; do
        [ -n "$exclude" ] && [ "$path" = "$exclude" ] && continue
        case "$path" in
            $glob) return 0 ;;
        esac
    done < "$fdlog"
    return 1
}

# _v_fdlog_field <fdlog> <path-glob> <1|2|4> [exclude-exact-path] -- prints
# the fd1 (field 2), fd2 (field 3) or fd-inventory (field 4, task #6219 FD-8
# arm -- the TAB-joined "<n>=><target>" list) recorded for the FIRST line
# whose path matches <glob>, honouring the same optional exact-path
# exclusion as _v_fdlog_has_entry. Callers only invoke this after
# _v_fdlog_has_entry has already proven a matching line exists.
_v_fdlog_field() {
    local fdlog="$1" glob="$2" field="$3" exclude="${4:-}" path fd1 fd2 fdset
    while IFS=$'\t' read -r path fd1 fd2 fdset; do
        [ -n "$exclude" ] && [ "$path" = "$exclude" ] && continue
        case "$path" in
            $glob)
                case "$field" in
                    1) printf '%s' "$fd1" ;;
                    2) printf '%s' "$fd2" ;;
                    4) printf '%s' "$fdset" ;;
                esac
                return 0
                ;;
        esac
    done < "$fdlog"
    return 1
}

# _v_field_not_pipe / _v_field_is_pipe <fdlog> <glob> <1|2> -- wait for the
# entry (bounded, deterministic -- see TIMING above), then compare its fd
# field against the pipe:* shape. A missing entry is a FAILURE for both --
# neither can pass vacuously off an absent line.
_v_field_not_pipe() {
    local fdlog="$1" glob="$2" field="$3" val
    _wait_until 10 _v_fdlog_has_entry "$fdlog" "$glob" || return 1
    val="$(_v_fdlog_field "$fdlog" "$glob" "$field")"
    [ -n "$val" ] || return 1
    case "$val" in
        pipe:*) return 1 ;;
        *) return 0 ;;
    esac
}
_v_field_is_pipe() {
    local fdlog="$1" glob="$2" field="$3" val
    _wait_until 10 _v_fdlog_has_entry "$fdlog" "$glob" || return 1
    val="$(_v_fdlog_field "$fdlog" "$glob" "$field")"
    case "$val" in
        pipe:*) return 0 ;;
        *) return 1 ;;
    esac
}

# _v_fdset_has_target <fdlog> <path-glob> <target-path> [exclude-exact-path]
# (task #6219 FD-8 arm) -- wait for the entry (bounded, deterministic -- see
# TIMING above), then return 0 iff its fd inventory (field 4) contains an
# "<n>=><target-path>" item whose target is EXACTLY <target-path>. A missing
# log entry is a FAILURE (return 1) -- same no-vacuous-pass discipline as
# _v_field_not_pipe/_v_field_is_pipe. Deliberately targeted at one specific
# path rather than "does the child hold any fd >= 3": see the fourth-field
# comment on the rm shim above for why a fd-count-based assertion would be
# flaky by construction.
# Robustness (amendment): the inventory is scanned with IFS locally narrowed
# to a bare TAB and globbing disabled, rather than a bare `for item in
# $fdset` under the caller's ambient IFS/glob settings. Two hazards
# otherwise: (a) the default IFS also splits on space, so a target path
# containing a space would split one logical item into two and never
# string-match whole, silently passing the "missing" polarity for the wrong
# reason; (b) an unquoted expansion is subject to pathname expansion, and a
# healthy inventory legitimately contains an item with glob metacharacters
# ("pipe:[12345]"). `local IFS` auto-restores the caller's value on return
# (including the early return below); `set -f`/`set +f` are NOT scoped by
# `local`, so every path out of the loop explicitly restores it before
# returning.
_v_fdset_has_target() {
    local fdlog="$1" glob="$2" target="$3" exclude="${4:-}" fdset item
    local IFS
    _wait_until 10 _v_fdlog_has_entry "$fdlog" "$glob" "$exclude" || return 1
    fdset="$(_v_fdlog_field "$fdlog" "$glob" 4 "$exclude")"
    IFS=$'\t'
    set -f
    for item in $fdset; do
        case "$item" in
            *"=>$target") set +f; return 0 ;;
        esac
    done
    set +f
    return 1
}

# _v_fdset_missing_target <fdlog> <path-glob> <target-path> [exclude-exact-path]
# -- the "does NOT contain" polarity. Deliberately NOT a bare
# `! _v_fdset_has_target ...`: negating would turn a missing log entry (site
# never fired) into a spurious PASS, defeating the non-vacuity discipline
# this whole block is built around. Both polarities independently gate on
# _v_fdlog_has_entry first, exactly like _v_field_not_pipe/_v_field_is_pipe
# do for fields 2/3.
_v_fdset_missing_target() {
    local fdlog="$1" glob="$2" target="$3" exclude="${4:-}"
    _wait_until 10 _v_fdlog_has_entry "$fdlog" "$glob" "$exclude" || return 1
    _v_fdset_has_target "$fdlog" "$glob" "$target" "$exclude" && return 1
    return 0
}

# _v_fdset_fd_target <fdlog> <path-glob> <fdnum> [exclude-exact-path]
# (task #6219 amendment 2) -- print the target of ONE specific descriptor
# <fdnum> out of the fd inventory (field 4), or return 1 if the entry is
# missing or carries no item for that descriptor. _v_fdset_has_target above
# deliberately matches a target on ANY descriptor, which cannot express "fd 0
# specifically": fds 1 and 2 legitimately point at /dev/null too, so
# `_v_fdset_has_target ... /dev/null` is green whether or not fd 0 is. Same
# IFS/glob hardening and the same no-vacuous-pass gate on _v_fdlog_has_entry
# as _v_fdset_has_target (see its comment; not restated, G7).
_v_fdset_fd_target() {
    local fdlog="$1" glob="$2" fdnum="$3" exclude="${4:-}" fdset item
    local IFS
    _wait_until 10 _v_fdlog_has_entry "$fdlog" "$glob" "$exclude" || return 1
    fdset="$(_v_fdlog_field "$fdlog" "$glob" 4 "$exclude")"
    IFS=$'\t'
    set -f
    for item in $fdset; do
        case "$item" in
            "$fdnum=>"*) set +f; printf '%s' "${item#"$fdnum=>"}"; return 0 ;;
        esac
    done
    set +f
    return 1
}

# _v_fd_target_is <fdlog> <path-glob> <fdnum> <expected> [exclude-exact-path]
# -- true iff descriptor <fdnum> of the recorded child points EXACTLY at
# <expected>. A missing entry or a missing descriptor is a FAILURE, never a
# vacuous pass -- same discipline as every other predicate in this block.
# Both polarities of the fd-0 assertions below go through this one predicate
# (detached: "/dev/null"; foreground control: the caller's own stdin file), so
# neither can be satisfied by the descriptor simply being absent.
_v_fd_target_is() {
    local fdlog="$1" glob="$2" fdnum="$3" expected="$4" exclude="${5:-}" val
    val="$(_v_fdset_fd_target "$fdlog" "$glob" "$fdnum" "$exclude")" || return 1
    [ "$val" = "$expected" ]
}

# The caller's stdin (task #6219 amendment 2 -- V14-V16). Every invocation in
# the V0-V7 arms below is wired to this REAL FILE rather than left to inherit
# whatever stdin the test runner happens to have (a tty interactively,
# /dev/null under some CI shapes) -- otherwise V16's control could not
# distinguish "the detached child's fd 0 was redirected to /dev/null by seed"
# from "the whole invocation's stdin was already /dev/null", and the fd-0
# assertions would be vacuous exactly where they matter. Resolved through
# readlink -f because /proc/PID/fd/0 reports the RESOLVED path, which would
# not string-compare equal if any component of $_LANE_ROOT were a symlink.
V_STDIN_FILE="$_LANE_ROOT/.v-caller-stdin"
printf 'caller stdin\n' > "$V_STDIN_FILE"
V_STDIN_REAL="$(readlink -f "$V_STDIN_FILE")"

# ── V0-V3: the async DEFAULT path (both trash-rm sites backgrounded) ────────
V_FDLOG="$_LANE_ROOT/.v-fdlog"
: > "$V_FDLOG"
V_SINK1="$_LANE_ROOT/.v-sink1"

set +e
( PATH="$V_STUB:$PATH" RUSTFLAGS="" REIFY_TEST_FDLOG="$V_FDLOG" \
    bash "$SCRIPT" "$V_BASE" "$V_LANE" --fresh-checkout ) \
    < "$V_STDIN_FILE" 2>&1 | cat > "$V_SINK1"
V0_RC="${PIPESTATUS[0]}"
set -e

assert "V0: seed exits 0 (fixture sanity, mirrors T0)" test "$V0_RC" -eq 0

assert "V3 (non-vacuity, site fired): the reseed-trash rm really ran and the shim recorded it" \
    _wait_until 10 _v_fdlog_has_entry "$V_FDLOG" "$V_TRASH_GLOB"

assert "V1 (RED, the defect): the detached reseed-trash rm's fd 1 is NOT the caller's pipe" \
    _v_field_not_pipe "$V_FDLOG" "$V_TRASH_GLOB" 1
assert "V2 (RED, the defect): the detached reseed-trash rm's fd 2 is NOT the caller's pipe" \
    _v_field_not_pipe "$V_FDLOG" "$V_TRASH_GLOB" 2

# V14 (task #6219 amendment 2): the THIRD standard descriptor. Block V
# measured fd 1, fd 2 and the fd>=3 inventory but never fd 0, which is
# precisely the half of the header's PIPE-SAFE claim that was untrue -- the
# claim leaned on bash's async-list /dev/null stdin default, which applies
# only "in the absence of any explicit redirections" and therefore does NOT
# reach the orphan-sweep detach nested inside `while ... done < <(find ...)`
# (V15 below is the arm that was RED). Both sites now redirect stdin
# EXPLICITLY; see `_close_inherited_fds`'s doc-comment in
# scripts/seed-warm-lane.sh for the argument and the measurement (G7, not
# restated). V16 is this assertion's non-vacuity control.
assert "V14: the detached RESEED-TRASH rm's fd 0 is /dev/null, not the caller's stdin" \
    _v_fd_target_is "$V_FDLOG" "$V_TRASH_GLOB" 0 "/dev/null"

# ── V4: the SYNC control arm — proves a pipe was genuinely connected ───────
# A FRESH, never-before-seeded lane (V_LANE_SYNC), NOT a second run on V_LANE:
# reusing V_LANE would leave run1's own leftover trash entry on disk (the fd
# shim no-ops rather than really deleting it) as a live orphan for THIS run to
# sweep, so once the orphan-sweep site is ALSO fixed (step-4) that entry's fd
# 1 is NOT pipe while the SYNC entry's IS -- and V_TRASH_GLOB's trailing `.*`
# matches either one, so which line _v_fdlog_field finds first becomes a race
# between the backgrounded orphan-sweep child and the foreground SYNC rm
# (caught empirically: this exact ambiguity made V4 flake red once step-4
# landed). A never-seeded lane has no pre-existing trash dir, so no orphan
# sweep can fire and only the SYNC entry ever reaches the log.
V_LANE_SYNC="$(make_isolated_lane V-lane-sync)"
mkdir -p "$V_LANE_SYNC/target"
echo "stale" > "$V_LANE_SYNC/target/stale.a"
V_TRASH_GLOB_SYNC="*/.reseed-trash/$(basename "$V_LANE_SYNC").*"

V_FDLOG_SYNC="$_LANE_ROOT/.v-fdlog-sync"
: > "$V_FDLOG_SYNC"
V_SINK2="$_LANE_ROOT/.v-sink2"

set +e
( PATH="$V_STUB:$PATH" RUSTFLAGS="" REIFY_TEST_FDLOG="$V_FDLOG_SYNC" \
    REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 \
    bash "$SCRIPT" "$V_BASE" "$V_LANE_SYNC" --fresh-checkout ) \
    < "$V_STDIN_FILE" 2>&1 | cat > "$V_SINK2"
V4_RC="${PIPESTATUS[0]}"
set -e

assert "V4-fixture: the SYNC control run exits 0" \
    test "$V4_RC" -eq 0
assert "V4 (non-vacuity, pipe really wired): under REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 the (now-foreground) reseed-trash rm's fd 1 IS the caller's pipe, proving this harness genuinely connects one" \
    _v_field_is_pipe "$V_FDLOG_SYNC" "$V_TRASH_GLOB_SYNC" 1

# V16 (task #6219 amendment 2) -- the fd-0 analogue of V4's role, in the same
# SYNC harness: with the rm forced into the FOREGROUND it legitimately
# inherits seed's own stdin, so its fd 0 is the caller's stdin FILE. That is
# what makes V14/V15's "/dev/null" verdict load-bearing rather than an
# artefact of the runner's stdin already being /dev/null.
assert "V16 (non-vacuity, caller stdin really wired): under REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 the (now-foreground) reseed-trash rm's fd 0 IS the caller's stdin file, proving this harness genuinely wires a non-/dev/null stdin" \
    _v_fd_target_is "$V_FDLOG_SYNC" "$V_TRASH_GLOB_SYNC" 0 "$V_STDIN_REAL"

# ── V5-V7: the orphan-sweep arm ─────────────────────────────────────────────
# Reuses Q4e's orphan-trash plant recipe — a FRESH lane with a
# non-empty target/ (a precondition: the orphan sweep lives inside the same
# `if [ -d "$LANE_TARGET" ] && [ -n "$(ls -A ...)" ]` block as the
# rename-to-trash it accompanies) plus a pre-planted `<lane>.999999` orphan
# entry under the lane's own private dirname(LANE)/.reseed-trash, naming a
# dead PID so seed's crash-recovery sweep treats it as reclaimable. Same pipe
# shape and fd-probing rm stub as V0-V4 above (V_STUB is reused verbatim).
V_LANE2="$(make_isolated_lane V-lane2)"
mkdir -p "$V_LANE2/target"
echo "stale" > "$V_LANE2/target/stale.a"

V_TRASH2="$(dirname "$V_LANE2")/.reseed-trash"
mkdir -p "$V_TRASH2/$(basename "$V_LANE2").999999"
echo "orphan artifact" > "$V_TRASH2/$(basename "$V_LANE2").999999/orphan.a"

V_ORPHAN_GLOB="*/.reseed-trash/$(basename "$V_LANE2").999999"

V_FDLOG2="$_LANE_ROOT/.v-fdlog2"
: > "$V_FDLOG2"
V_SINK3="$_LANE_ROOT/.v-sink3"

set +e
( PATH="$V_STUB:$PATH" RUSTFLAGS="" REIFY_TEST_FDLOG="$V_FDLOG2" \
    bash "$SCRIPT" "$V_BASE" "$V_LANE2" --fresh-checkout ) \
    < "$V_STDIN_FILE" 2>&1 | cat > "$V_SINK3"
V5_RC="${PIPESTATUS[0]}"
set -e

assert "V5-fixture: seed exits 0 (orphan-sweep fixture sanity)" test "$V5_RC" -eq 0

assert "V7 (non-vacuity, sweep really fired): captured output names the swept orphan entry (mirrors Q4e's fixture assert)" \
    grep -q "Sweeping orphaned trash entry" "$V_SINK3"

assert "V5 (RED, the defect): the detached orphan-sweep rm's fd 1 is NOT the caller's pipe" \
    _v_field_not_pipe "$V_FDLOG2" "$V_ORPHAN_GLOB" 1
assert "V6 (RED, the defect): the detached orphan-sweep rm's fd 2 is NOT the caller's pipe" \
    _v_field_not_pipe "$V_FDLOG2" "$V_ORPHAN_GLOB" 2

# V15 (RED, task #6219 amendment 2): the loop-nested site. Measured on the
# pre-amendment script, this entry's fd 0 read back `pipe:[...]` -- the
# `< <(find ...)` process substitution feeding the sweep loop -- while V14's
# non-loop site read /dev/null, which is exactly why the async-list default
# could not carry the invariant. Benign in itself (seed's own exhausted find
# pipe, not the caller's) but false as a general claim, and a future detach
# placed inside a construct whose stdin IS the caller's would have inherited
# it silently.
assert "V15 (RED, the defect): the detached ORPHAN-SWEEP rm's fd 0 is /dev/null, not the stdin of the loop it is nested in" \
    _v_fd_target_is "$V_FDLOG2" "$V_ORPHAN_GLOB" 0 "/dev/null"

# ── V8: structural regression guard — a behavioural test only pins the two
# sites that exist TODAY; a future third detached job in this script would
# silently reintroduce the identical defect. Borrows the DETACH definition
# already used by tests/infra/test_flock_detached_fork_guard.sh (a
# non-comment line whose final effective token is a bare `&`, i.e. not `&&`)
# rather than inventing a competing one. ─────────────────────────────────────

# _v8_detach_offenders <file> [required-substring]... -- prints
# "<lineno>:<reasons>: <line>" for every DETACH line in <file> that does NOT
# also carry a stdout-TARGET redirect (a `>` -- optionally `1>` -- whose
# very next character is not `&`, once a trailing `# comment` is stripped)
# OR is missing any of the given [required-substring] tokens (task #6219
# FD-8 arm's V13: pass `_close_inherited_fds` to additionally require the
# caller-lock close). <reasons> names which criterion/criteria fired
# (no-stdout-redirect, missing-<token>), so an operator can tell a missing
# redirect from a missing close. With no extra args this is exactly the
# original V8 check. Exits 1 if any offender was printed, 0 if none --
# mirrors _flock_fork_offenders' print+return-code shape
# (tests/infra/test_flock_detached_fork_guard.sh).
#
# Stdout-TARGET, not bare `>` (amendment, tightening): a bare search for any
# `>` character wrongly treats a stderr-only dup (`2>&1`) or an fd-1-via-
# fd-2 dup (`>&2`) as "stdout redirected" -- neither ever points fd 1 at a
# real target, so a detached child spelled with only one of those still
# holds fd 1 on the caller's pipe, exactly the failure this whole block
# exists to catch. `[^&]` immediately after the `>` excludes both: the
# character right after `>` in `2>&1` and in `>&2` is literally `&`.
_v8_detach_offenders() {
    local f="$1"
    shift
    local reqs="$*"
    awk -v reqs="$reqs" '
        function is_detach(s) {
            sub(/[[:space:]]+#.*$/, "", s)
            return (s ~ /[^&>|]&[[:space:]]*$/)
        }
        BEGIN { nreq = split(reqs, req, " ") }
        {
            t = $0
            sub(/^[[:space:]]+/, "", t)
            if (t == "" || t ~ /^#/) next
            body = t
            sub(/[[:space:]]+#.*$/, "", body)
            if (!is_detach(t)) next
            reasons = ""
            if (body !~ /(^|[[:space:]])1?>[^&]/) reasons = reasons " no-stdout-redirect"
            for (i = 1; i <= nreq; i++) {
                if (index(body, req[i]) == 0) reasons = reasons " missing-" req[i]
            }
            if (reasons != "") {
                printf "%d:%s: %s\n", NR, reasons, t
                bad = 1
            }
        }
        END { exit (bad ? 1 : 0) }
    ' "$f"
}

# _v8_assert_no_offenders <file> [required-substring]... -- the assert-shaped
# wrapper: prints any offenders (captured by assert's own on-FAIL dump, per
# its tmpfile mechanism) and returns non-zero iff at least one was found.
# Extra args forward to _v8_detach_offenders verbatim.
_v8_assert_no_offenders() {
    local f="$1"
    shift
    local out rc=0
    out="$(_v8_detach_offenders "$f" "$@")" || rc=$?
    if [ "$rc" -ne 0 ]; then
        printf '%s\n' "$out"
        return 1
    fi
    return 0
}

# Sensitivity pin (self-match-safety convention shared with
# test_flock_detached_fork_guard.sh / test_no_new_wallclock_upper_bounds.sh /
# test_reify_audit_ptodo.sh): the offending shape is assembled from shell
# variables into a mktemp'd file, NEVER written as a literal line in this
# file — the repo-wide scan in test_flock_detached_fork_guard.sh (its
# Cycle 8) asserts this very file scans clean under its own
# detached-fork/FD-9 scanner, and a literal offending line here would put that at risk.
V8_FIXTURE_DIR="$(mktemp -d "$_LANE_ROOT/V8-fixture-XXXXXX")"
V8_OFFENDER="$V8_FIXTURE_DIR/offender.sh"
V8_CLEAN="$V8_FIXTURE_DIR/redirected-twin.sh"
_v8_amp='&'
_v8_close='9<&-'
printf '{ rm -rf "$X"; } %s %s\n' "$_v8_close" "$_v8_amp" > "$V8_OFFENDER"
printf '{ rm -rf "$X"; } %s >/dev/null 2>&1 %s\n' "$_v8_close" "$_v8_amp" > "$V8_CLEAN"

V8_OFF_RC=0
_v8_detach_offenders "$V8_OFFENDER" >/dev/null || V8_OFF_RC=$?
assert "V8-sensitivity: the detector FLAGS a synthetic offender (9<&- & with no stdout redirect) -- proves it is not vacuously green" \
    test "$V8_OFF_RC" -ne 0

V8_CLEAN_RC=0
_v8_detach_offenders "$V8_CLEAN" >/dev/null || V8_CLEAN_RC=$?
assert "V8-sensitivity: the detector does NOT flag the redirected twin (>/dev/null 2>&1 added)" \
    test "$V8_CLEAN_RC" -eq 0

# Tightening pins (amendment): the no-stdout-redirect criterion used to
# search for ANY `>` character in the line body, so a stderr-only dup
# (`2>&1`) or an fd-1-via-fd-2 dup (`>&2`) satisfied it despite leaving fd 1
# pointed at whatever it was inherited as -- the caller's pipe, in the real
# failure this block exists to prevent -- since neither shape ever redirects
# fd 1 to a real target. Verified empirically against the shipped awk body
# BEFORE tightening it (see _v8_detach_offenders's doc-comment above): both
# synthetic lines below returned rc=0 (wrongly clean). Reuses $_v8_close
# ('9<&-') as inert filler, same convention as $V8_OFFENDER/$V8_CLEAN above
# -- these two pins are purely about the stdout criterion, so no extra args
# are passed to _v8_detach_offenders.
V8_STDERR_ONLY="$V8_FIXTURE_DIR/stderr-only-twin.sh"
V8_DUP_ONLY="$V8_FIXTURE_DIR/dup-only-twin.sh"
printf '{ rm -rf "$X"; } %s 2>&1 %s\n' "$_v8_close" "$_v8_amp" > "$V8_STDERR_ONLY"
printf '{ rm -rf "$X"; } %s >&2 %s\n' "$_v8_close" "$_v8_amp" > "$V8_DUP_ONLY"

V8_STDERR_ONLY_RC=0
_v8_detach_offenders "$V8_STDERR_ONLY" >/dev/null || V8_STDERR_ONLY_RC=$?
assert "V8-sensitivity (tightening): the detector FLAGS a synthetic near-miss that dups fd2 onto fd1 (2>&1) without ever redirecting fd1 off the caller's pipe" \
    test "$V8_STDERR_ONLY_RC" -ne 0

V8_DUP_ONLY_RC=0
_v8_detach_offenders "$V8_DUP_ONLY" >/dev/null || V8_DUP_ONLY_RC=$?
assert "V8-sensitivity (tightening): the detector FLAGS a synthetic near-miss that dups fd1 onto fd2 (>&2) without ever redirecting fd1 off the caller's pipe" \
    test "$V8_DUP_ONLY_RC" -ne 0

assert "V8: scripts/seed-warm-lane.sh has ZERO detached (bare-&) jobs lacking a stdout redirect (structural regression guard)" \
    _v8_assert_no_offenders "$SCRIPT"

# ── V9-V13: the FD-8 lane-lock arm — replicates warm-lane-gc.sh's production
# invocation EXACTLY: an EXCLUSIVE flock on the per-lane mutex (FD 8,
# LANE_LOCK_FD, ${lane}.lock) held in the PARENT, a SHARED flock on the gen
# lock (FD 9) held in an inner subshell, and seed invoked with
# --assume-lane-lock-held so it never opens the lane-lock FD itself and only
# verifies the hold (warm-lane-gc.sh's Pass-1 lane_lock_acquire and its
# _reseed_lane_pinned seed subshell + pipe; since task 8624 thin --reseed and
# gc reclaim both hold the lane lock on LANE_LOCK_FD, scripts/lib_lane_lock.sh).
# One lane with a NON-EMPTY target/ AND a pre-planted `<lane>.999999`
# orphan (Q4e recipe) fires BOTH detach sites in ONE run,
# mirroring the real caller shape rather than two synthetic ones.
#
# Disambiguating the two entries in the SHARED fdlog: the orphan's suffix is
# the known literal `.999999`, but the reseed-trash rename entry's suffix is
# seed's own $$ at runtime — unknown ahead of time and not safely
# distinguishable from `.999999` by a numeric-range glob (both are plain
# digit strings). It is identified instead by eliminating the orphan's
# exact, test-planted path (the `exclude` parameter threaded through
# _v_fdlog_has_entry/_v_fdlog_field above), never by log-write order: this
# file already caught one flake from assuming order (see the V4 comment).
V_LANE3="$(make_isolated_lane V-lane3)"
mkdir -p "$V_LANE3/target"
echo "stale" > "$V_LANE3/target/stale.a"

V_ORPHAN_PATH3="$(dirname "$V_LANE3")/.reseed-trash/$(basename "$V_LANE3").999999"
mkdir -p "$V_ORPHAN_PATH3"
echo "orphan artifact" > "$V_ORPHAN_PATH3/orphan.a"

V_ORPHAN_GLOB3="*/.reseed-trash/$(basename "$V_LANE3").999999"
V_TRASH_GLOB3="*/.reseed-trash/$(basename "$V_LANE3").*"

# gc's lane lock == seed's own ${LANE_DIR}.lock (both derive it with
# lane_lock_path, scripts/lib_lane_lock.sh) --
# the SAME file, minted fresh here exactly as make_isolated_lane's own
# docstring anticipates ("its sibling
# ${lane}.lock ... files"), reclaimed by the suite's one EXIT trap with no
# new _TMPDIRS registration.
V_LOCK3="${V_LANE3}.lock"
: > "$V_LOCK3"
V_GENLOCK3="$_LANE_ROOT/.v-genlock3"
: > "$V_GENLOCK3"

V_FDLOG3="$_LANE_ROOT/.v-fdlog3"
: > "$V_FDLOG3"
V_SINK4="$_LANE_ROOT/.v-sink4"

# The harness below spells the lane-lock FD as a literal 8; tie it to the lib.
assert "V9-setup: scripts/lib_lane_lock.sh's LANE_LOCK_FD is 8, the FD this harness holds the lane lock on" \
    bash -c 'source "$1"; [ "$LANE_LOCK_FD" = 8 ]' _ "$REPO_ROOT/scripts/lib_lane_lock.sh"

set +e
( exec 8>"$V_LOCK3"
  flock -n 8 || exit 90
  exec 9>"$V_GENLOCK3"
  flock -s 9
  PATH="$V_STUB:$PATH" RUSTFLAGS="" REIFY_TEST_FDLOG="$V_FDLOG3" \
      bash "$SCRIPT" "$V_BASE" "$V_LANE3" --fresh-checkout --assume-lane-lock-held
) 2>&1 | cat > "$V_SINK4"
V9_RC="${PIPESTATUS[0]}"
set -e

assert "V9-fixture: seed exits 0 under the gc-mirroring FD-8/FD-9 lock harness" \
    test "$V9_RC" -eq 0
assert "V9-fixture (site fired): the reseed-trash rename entry was logged" \
    _wait_until 10 _v_fdlog_has_entry "$V_FDLOG3" "$V_TRASH_GLOB3" "$V_ORPHAN_PATH3"
assert "V9-fixture (site fired): the orphan-sweep entry was logged" \
    _wait_until 10 _v_fdlog_has_entry "$V_FDLOG3" "$V_ORPHAN_GLOB3"
assert "V9-fixture (non-vacuity, sweep really fired): captured output names the swept orphan entry (mirrors Q4e's fixture assert)" \
    grep -q "Sweeping orphaned trash entry" "$V_SINK4"

assert "V9 (RED, the defect): the detached RESEED-TRASH rm's fd inventory holds no descriptor onto the caller's lane-lock file" \
    _v_fdset_missing_target "$V_FDLOG3" "$V_TRASH_GLOB3" "$V_LOCK3" "$V_ORPHAN_PATH3"
assert "V10 (RED, the defect): the detached ORPHAN-SWEEP rm's fd inventory holds no descriptor onto the caller's lane-lock file" \
    _v_fdset_missing_target "$V_FDLOG3" "$V_ORPHAN_GLOB3" "$V_LOCK3"

assert "V11 (regression pin): the detached RESEED-TRASH rm's fd inventory holds no descriptor onto the gen-lock file" \
    _v_fdset_missing_target "$V_FDLOG3" "$V_TRASH_GLOB3" "$V_GENLOCK3" "$V_ORPHAN_PATH3"
assert "V11 (regression pin): the detached ORPHAN-SWEEP rm's fd inventory holds no descriptor onto the gen-lock file" \
    _v_fdset_missing_target "$V_FDLOG3" "$V_ORPHAN_GLOB3" "$V_GENLOCK3"

# ── V12: the SYNC control arm — proves FD 8 was genuinely wired ────────────
# Same reasoning as V4: a FRESH, never-before-seeded lane (no orphan
# planted), wrapped in the SAME gc-mirroring exec-8/exec-9 harness, with
# REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 so the reseed-trash rm runs in the
# FOREGROUND and therefore legitimately inherits FD 8. Without this arm,
# every "does not contain" assert above (V9, V10, V11) would pass trivially
# if the harness never opened FD 8 at all.
V_LANE3_SYNC="$(make_isolated_lane V-lane3-sync)"
mkdir -p "$V_LANE3_SYNC/target"
echo "stale" > "$V_LANE3_SYNC/target/stale.a"
V_TRASH_GLOB3_SYNC="*/.reseed-trash/$(basename "$V_LANE3_SYNC").*"

V_LOCK3_SYNC="${V_LANE3_SYNC}.lock"
: > "$V_LOCK3_SYNC"
V_GENLOCK3_SYNC="$_LANE_ROOT/.v-genlock3-sync"
: > "$V_GENLOCK3_SYNC"

V_FDLOG3_SYNC="$_LANE_ROOT/.v-fdlog3-sync"
: > "$V_FDLOG3_SYNC"
V_SINK5="$_LANE_ROOT/.v-sink5"

set +e
( exec 8>"$V_LOCK3_SYNC"
  flock -n 8 || exit 90
  exec 9>"$V_GENLOCK3_SYNC"
  flock -s 9
  PATH="$V_STUB:$PATH" RUSTFLAGS="" REIFY_TEST_FDLOG="$V_FDLOG3_SYNC" \
      REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 \
      bash "$SCRIPT" "$V_BASE" "$V_LANE3_SYNC" --fresh-checkout --assume-lane-lock-held
) 2>&1 | cat > "$V_SINK5"
V12_RC="${PIPESTATUS[0]}"
set -e

assert "V12-fixture: the SYNC control run exits 0 under the gc-mirroring lock harness" \
    test "$V12_RC" -eq 0
assert "V12 (non-vacuity, FD 8 really wired): under REIFY_WARM_LANE_RESEED_TRASH_SYNC=1 the (now-foreground) reseed-trash rm's fd inventory DOES hold a descriptor onto the caller's lane-lock file, proving this harness genuinely wires FD 8" \
    _v_fdset_has_target "$V_FDLOG3_SYNC" "$V_TRASH_GLOB3_SYNC" "$V_LOCK3_SYNC"

# ── V13: structural regression guard, generic-close criterion ───────────────
# Extends the V8 detector (above) with a second criterion via
# _v8_detach_offenders's optional [required-substring] args: a DETACH line
# must ALSO call `_close_inherited_fds` (task #6219 amendment), not just
# carry a stdout redirect. Kept as a SEPARATE assertion (not a rewrite of
# V8's own call) so V8's original, narrower check is untouched and stays
# green throughout this task.
#
# Mechanism note: scripts/seed-warm-lane.sh originally closed the caller's
# lock FD(s) by number (`8<&-`, `9<&-`) at each detach site -- an inverted
# dependency where the callee had to track every caller's private
# FD-locking convention, which had already produced the identical class of
# leak twice (FD 9 in #5705, FD 8 in #6219). It now calls a single shared
# `_close_inherited_fds` helper (its own doc-comment, next to the log
# helpers, is the single source of truth for the argument -- not restated
# here, G7) that closes every inherited descriptor generically, so V13's
# structural criterion checks for a CALL to that helper rather than a
# token-match on specific FD numbers.
#
# Sensitivity pins reuse $V8_FIXTURE_DIR (same self-match-safety convention
# noted above): a fresh twin has the stdout redirect V8 already requires but
# omits the `_close_inherited_fds` call, isolating this criterion from V8's.
V13_MISSING_CLOSE="$V8_FIXTURE_DIR/missing-close-twin.sh"
printf '{ rm -rf "$X"; } >/dev/null 2>&1 %s\n' "$_v8_amp" > "$V13_MISSING_CLOSE"
V13_CLEAN="$V8_FIXTURE_DIR/generic-close-twin.sh"
printf '{ _close_inherited_fds; rm -rf "$X"; } >/dev/null 2>&1 %s\n' "$_v8_amp" > "$V13_CLEAN"

V13_OFF_RC=0
_v8_detach_offenders "$V13_MISSING_CLOSE" '_close_inherited_fds' >/dev/null || V13_OFF_RC=$?
assert "V13-sensitivity: the extended detector FLAGS a synthetic offender that redirects stdout but never calls _close_inherited_fds -- proves the new criterion is not vacuously green" \
    test "$V13_OFF_RC" -ne 0

V13_CLEAN_RC=0
_v8_detach_offenders "$V13_CLEAN" '_close_inherited_fds' >/dev/null || V13_CLEAN_RC=$?
assert "V13-sensitivity: the extended detector does NOT flag the { _close_inherited_fds; rm ...; } >/dev/null 2>&1 & twin" \
    test "$V13_CLEAN_RC" -eq 0

assert "V13: scripts/seed-warm-lane.sh has ZERO detached (bare-&) jobs failing EITHER criterion (stdout redirect, _close_inherited_fds call) -- structural regression guard for the caller-lock-FD leak" \
    _v8_assert_no_offenders "$SCRIPT" '_close_inherited_fds'

# ── V17: structural regression guard, explicit-stdin criterion ─────────────
# (task #6219 amendment 2) Extends the detector with a THIRD criterion --
# a DETACH line must ALSO carry an explicit `</dev/null` -- reusing
# _v8_detach_offenders's existing [required-substring] mechanism verbatim, so
# no awk change is needed. Kept as a SEPARATE assertion for the same reason
# V13 was: V8's and V13's own narrower checks stay untouched and green.
#
# Why a structural criterion and not just V14/V15's behavioural pair: the
# behavioural asserts pin the two sites that exist TODAY, and the property
# being pinned is one bash grants CONDITIONALLY -- an async list gets
# /dev/null on stdin only "in the absence of any explicit redirections", so a
# future third detach placed inside any construct that redirects stdin (a
# `while ... done < <(...)` loop, a `... < file` block) silently loses it. The
# `_close_inherited_fds` sweep cannot cover the gap either: it deliberately
# starts at fd 3. See `_close_inherited_fds`'s doc-comment in
# scripts/seed-warm-lane.sh for the measurement (G7, not restated).
#
# Offender fixture: $V13_CLEAN is reused as-is -- it is the exact
# `{ _close_inherited_fds; rm -rf "$X"; } >/dev/null 2>&1 &` shape that is
# CLEAN under V8's and V13's criteria and must now be FLAGGED under this one,
# which isolates the new criterion from both of the older ones with no new
# fixture file. Same self-match-safety convention throughout (the shapes are
# assembled from $_v8_amp, never written as literal detach lines here).
V17_STDIN='</dev/null'
V17_CLEAN="$V8_FIXTURE_DIR/explicit-stdin-twin.sh"
printf '{ _close_inherited_fds; rm -rf "$X"; } %s >/dev/null 2>&1 %s\n' \
    "$V17_STDIN" "$_v8_amp" > "$V17_CLEAN"

V17_OFF_RC=0
_v8_detach_offenders "$V13_CLEAN" '_close_inherited_fds' "$V17_STDIN" >/dev/null || V17_OFF_RC=$?
assert "V17-sensitivity: the extended detector FLAGS a detach that closes inherited fds and redirects stdout but leaves stdin to bash's conditional async-list default -- proves the new criterion is not vacuously green" \
    test "$V17_OFF_RC" -ne 0

V17_CLEAN_RC=0
_v8_detach_offenders "$V17_CLEAN" '_close_inherited_fds' "$V17_STDIN" >/dev/null || V17_CLEAN_RC=$?
assert "V17-sensitivity: the extended detector does NOT flag the twin that adds the explicit </dev/null" \
    test "$V17_CLEAN_RC" -eq 0

assert "V17: scripts/seed-warm-lane.sh has ZERO detached (bare-&) jobs failing ANY of the three criteria (stdout redirect, _close_inherited_fds call, explicit </dev/null) -- structural regression guard for the inherited-stdin leak" \
    _v8_assert_no_offenders "$SCRIPT" '_close_inherited_fds' "$V17_STDIN"

# ── V18: _close_inherited_fds must not clobber the caller's stderr ──────────
# (task #6219 amendment 2) The helper suppressed close errors with
# `eval "exec ${_n}<&- 2>/dev/null"` -- the redirect INSIDE the eval'd string,
# where it is a redirection on an `exec` with NO command, which bash applies
# PERMANENTLY to the shell running it rather than to the close. The whole
# diagnostic channel scripts/seed-warm-lane.sh's header contract declares
# ("Stderr: all diagnostics, progress messages, and errors") therefore went to
# /dev/null for the rest of the process, err() before a fail-closed abort
# included. It was masked at both shipped call sites only because each wraps
# the helper in a group that is already `>/dev/null 2>&1`, so the effect was
# invisible until some future caller invoked the helper -- which its own
# doc-comment invites -- from a path that had not pre-redirected fd 2.
#
# Tested against the SHIPPED function body, extracted from the real script
# rather than retyped, so a reword of the helper cannot leave this pin
# silently testing a stale copy. The MUTATION CONTROL below re-inserts the
# defect literally (assembled by literal awk substring replacement, never a
# regex, so no shell/regex metacharacter in the fd spelling can misfire) and
# asserts the probe flips RED -- without it, "stderr survived" would pass for
# any reason at all, including the probe never exercising the helper.
V18_DIR="$(mktemp -d "$_LANE_ROOT/V18-XXXXXX")"
V18_FN="$V18_DIR/fn.sh"
sed -n '/^_close_inherited_fds() {$/,/^}$/p' "$SCRIPT" > "$V18_FN"

assert "V18-fixture: the shipped _close_inherited_fds body was extracted from scripts/seed-warm-lane.sh" \
    grep -q 'exec \${_n}<&-' "$V18_FN"

# Probe: source the extracted body, open one descriptor >= 3 so the loop has
# something real to close, call the helper, then write a sentinel to BOTH
# stdout and stderr. The caller captures the two streams into separate files,
# so "did the helper survive with fd 2 intact" is a plain grep, with no
# timing, no background job and no /proc self-reference subtleties.
V18_PROBE="$V18_DIR/probe.sh"
cat > "$V18_PROBE" << 'V18_PROBE_EOF'
#!/usr/bin/env bash
set -uo pipefail
. "$1"
exec 7>"$2"
_close_inherited_fds
echo "STDERR-ALIVE" >&2
if [ -e /proc/self/fd/7 ]; then echo "FD7-OPEN"; else echo "FD7-CLOSED"; fi
V18_PROBE_EOF
chmod +x "$V18_PROBE"

V18_OUT="$V18_DIR/out"
V18_ERR="$V18_DIR/err"
set +e
bash "$V18_PROBE" "$V18_FN" "$V18_DIR/squat" > "$V18_OUT" 2> "$V18_ERR"
V18_RC=$?
set -e

assert "V18-fixture: the probe exits 0" test "$V18_RC" -eq 0
assert "V18-fixture (helper really ran): the shipped body closed the fd 7 the probe opened for it" \
    grep -q '^FD7-CLOSED$' "$V18_OUT"
assert "V18: the shipped _close_inherited_fds leaves the caller's stderr intact -- the close-error suppression is scoped to the eval builtin, not applied to the shell" \
    grep -q '^STDERR-ALIVE$' "$V18_ERR"

# Mutation control: put the redirect back INSIDE the eval'd string.
_v18_close_ok='eval "exec ${_n}<&-" 2>/dev/null'
_v18_close_bad='eval "exec ${_n}<&- 2>/dev/null"'
V18_MUT="$V18_DIR/fn-mut.sh"
awk -v ok="$_v18_close_ok" -v bad="$_v18_close_bad" '{
        i = index($0, ok)
        if (i > 0) { $0 = substr($0, 1, i - 1) bad substr($0, i + length(ok)) }
        print
     }' "$V18_FN" > "$V18_MUT"

V18_MUT_DIFFERS=0
cmp -s "$V18_FN" "$V18_MUT" || V18_MUT_DIFFERS=1
assert "V18-sensitivity fixture: the mutation actually rewrote the shipped eval line (so the control below is not testing an unchanged copy)" \
    test "$V18_MUT_DIFFERS" -eq 1

V18_MUT_OUT="$V18_DIR/mut-out"
V18_MUT_ERR="$V18_DIR/mut-err"
set +e
bash "$V18_PROBE" "$V18_MUT" "$V18_DIR/squat-mut" > "$V18_MUT_OUT" 2> "$V18_MUT_ERR"
set -e

V18_MUT_STDERR_RC=0
grep -q '^STDERR-ALIVE$' "$V18_MUT_ERR" || V18_MUT_STDERR_RC=$?
assert "V18-sensitivity: the pre-amendment spelling SWALLOWS the caller's stderr -- proves V18 is not vacuously green" \
    test "$V18_MUT_STDERR_RC" -ne 0
assert "V18-sensitivity: the pre-amendment spelling still closed fd 7, so the two spellings differ ONLY in the stderr clobber" \
    grep -q '^FD7-CLOSED$' "$V18_MUT_OUT"

# ─────────────────────────────────────────────────────────────────────────────
# Block R: lane isolation guards (task 5590) — every lane created in this file
# must be nested under a private per-run parent, never bare /tmp, because
# scripts/seed-warm-lane.sh computes RESEED_TRASH_DIR as
# dirname(LANE_DIR)/.reseed-trash: a bare-/tmp lane makes that the
# machine-shared /tmp/.reseed-trash, shared across every concurrent agent/test
# run on the host. R0 pins the contract of the `make_isolated_lane <prefix>`
# helper introduced to fix this; later sub-blocks verify the fix itself.
#
# The suite-wide detectors R1, R3 and R6 are end-of-suite finalizers,
# registered by seed_harness_init, so block
# placement cannot matter. The positive controls R2, R5 and R8 record into
# private hit logs, and R9 proves the suite's own evidence survives them.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block R: lane isolation guards ---"

# ── R0: make_isolated_lane <prefix> contract ─────────────────────────────────
# Guarded with `2>/dev/null || true`: make_isolated_lane does not exist yet, so
# without the guard the command substitution would still just yield rc=127
# captured by `|| true` (set -e does not abort on a substitution used in an
# assignment) — but the guard keeps a "command not found" line off the console
# and lets the not-yet-implemented state read as ordinary assert FAILures below.
R0_LANE_A="$(make_isolated_lane R0-a 2>/dev/null || true)"
R0_LANE_B="$(make_isolated_lane R0-a 2>/dev/null || true)"

assert "R0a: make_isolated_lane returns a path that exists and is a directory" \
    bash -c '[ -n "$1" ] && [ -d "$1" ]' _ "$R0_LANE_A"
assert "R0b: dirname of the returned lane is NOT bare /tmp (private parent)" \
    bash -c '[ -n "$1" ] || exit 1; [ "$(dirname "$1")" != "/tmp" ]' _ "$R0_LANE_A"
assert "R0c: the parent contains the lane and nothing else (private, freshly minted)" \
    bash -c '[ -n "$1" ] || exit 1; [ "$(ls -A "$(dirname "$1")")" = "$(basename "$1")" ]' _ "$R0_LANE_A"
assert "R0d: two calls with the same prefix return different parents" \
    bash -c '[ -n "$1" ] && [ -n "$2" ] || exit 1; [ "$(dirname "$1")" != "$(dirname "$2")" ]' _ "$R0_LANE_A" "$R0_LANE_B"
assert "R0e: dirname(<lane>)/.reseed-trash does not already exist (run-private)" \
    bash -c '[ -n "$1" ] || exit 1; [ ! -e "$(dirname "$1")/.reseed-trash" ]' _ "$R0_LANE_A"
assert "R0f: returned path is nested under the per-run lane root (_LANE_ROOT), which the EXIT trap reclaims" \
    bash -c '[ -n "$1" ] && [ -n "$2" ] || exit 1; case "$1" in "$2"/*) exit 0 ;; *) exit 1 ;; esac' _ "$R0_LANE_A" "${_LANE_ROOT:-}"

# ── R4: end-to-end coverage — the structural detector must have observed the
# two run_helper_real invocations made from inside a backgrounded ( ... ) &
# subshell: Q5d's Q_LANE8 and Q9's Q_LANE11. These are the ONLY two such
# sites in the file — every other `( ... ) &` in Block Q is a
# `( flock -x 9 && touch ... && sleep 300 ) 9>"$LOCK" &` lock-holder, not a
# seed run. $Q_LANE8/$Q_LANE11 are assigned in the MAIN shell (Block Q, in
# the Q5d/Q9 fixture setup, before their respective backgrounded subshells)
# via make_isolated_lane, so both are in scope here. Asserted against
# _REAL_LANES_FILE, the observation log every run_helper_real invocation
# appends to via _note_real_lane (including from inside Q5d/Q9's backgrounded
# subshells, now that the log is file-backed rather than an array). The
# ${_REAL_LANES_FILE:-/nonexistent} fallback is defensive only — it keeps this
# a plain assert FAILURE rather than an unbound-variable abort under set -u if
# the variable were ever undefined. grep -Fxq matches the lane path literally
# and as a whole line. ───────────────────────────────────────────────────────
assert "R4: the structural detector observed the run_helper_real invocations made from inside a backgrounded subshell (Q5d/Q9)" \
    bash -c 'grep -Fxq -- "$2" "$1" && grep -Fxq -- "$3" "$1"' _ "${_REAL_LANES_FILE:-/nonexistent}" "$Q_LANE8" "$Q_LANE11"

# ── R6b: positive control for the shared _assert_no_bare_tmp_lanes checker —
# proves it actually flags a bare-/tmp entry (even amid a good entry in the
# same log) and passes a clean log, so R6/R3 cannot silently stop firing if
# the checker is ever refactored. Mirrors R2/R5's positive-control role for
# the other detector. Synthetic log files only (no real seed run needed):
# the checker only inspects path STRINGS line by line, never touches disk
# itself.
#
# The mixed-log branch also inspects the OFFENDER MESSAGE content, not just
# the exit status: <label> is the one new surface the task 5609 amendment
# added to _assert_no_bare_tmp_lanes (parameterizing it for R6's benefit), so
# an exit-status-only check would stay green through a refactor that broke
# the message (dropped the offenders expansion, or swapped the label/offender
# argument order between R3 and R6) — the exact regression this positive
# control exists to catch. ──────────────────────────────────────────────────
R6B_NESTED_LANE="$_LANE_ROOT/synthetic-nested-lane"
R6B_MIXED_LOG="$_LANE_ROOT/.r6b-mixed-log"
R6B_CLEAN_LOG="$_LANE_ROOT/.r6b-clean-log"
printf '%s\n%s\n' "/tmp/synthetic-bare-lane" "$R6B_NESTED_LANE" > "$R6B_MIXED_LOG"
printf '%s\n' "$R6B_NESTED_LANE" > "$R6B_CLEAN_LOG"
_r6b_positive_control() {
    local mixed_log="$1" clean_log="$2" label="$3"
    local out
    out="$(_assert_no_bare_tmp_lanes "$mixed_log" "$label" 2>&1)" && return 1
    case "$out" in
        *"$label"*"/tmp/synthetic-bare-lane"*) ;;
        *) return 1 ;;
    esac
    _assert_no_bare_tmp_lanes "$clean_log" "$label" >/dev/null 2>&1
}
assert "R6b: _assert_no_bare_tmp_lanes flags a bare-/tmp entry in a mixed log as an offender (message names both the label and the offending path) AND passes a clean nested-only log" \
    _r6b_positive_control "$R6B_MIXED_LOG" "$R6B_CLEAN_LOG" "R6b-synthetic"

# ── R7: duplicate-definition guard (task 5612) — make_isolated_lane and the
# shared-trash detector now live in tests/infra/test_helpers.sh, which this
# file sources through the harness. The hazard the promotion creates is that a future
# edit reintroduces a LOCAL copy here: bash silently keeps the last definition,
# so the local copy would shadow the library's and this suite would drift back
# to its own private implementation with every assert still green.
#
# Pinned BEHAVIOURALLY rather than by grepping this file's source text: with
# `shopt -s extdebug`, `declare -F <fn>` prints "<name> <lineno> <file>", so
# this reads the ACTIVE definition's provenance straight out of the shell.
# A source-grep would go stale the moment the helper is mentioned in a comment
# or a heredoc; this cannot. The prior extdebug setting is restored so no later
# assert's behaviour changes. ──────────────────────────────────────────────
_assert_defined_in_test_helpers() {
    local fn="$1" src extdebug_was=off
    if shopt -q extdebug; then extdebug_was=on; fi
    shopt -s extdebug
    src="$(declare -F "$fn")"
    if [ "$extdebug_was" = off ]; then shopt -u extdebug; fi
    src="${src#* }"   # drop "<name> "
    src="${src#* }"   # drop "<lineno> ", leaving the defining file
    case "$src" in
        */tests/infra/test_helpers.sh) return 0 ;;
    esac
    printf '%s is defined in %s, not tests/infra/test_helpers.sh — a local duplicate shadows the promoted helper\n' \
        "$fn" "${src:-<undefined>}"
    return 1
}
for _r7_fn in make_isolated_lane _make_base _note_shared_trash_use _assert_no_shared_trash_use; do
    assert "R7: the active $_r7_fn definition comes from tests/infra/test_helpers.sh (no local duplicate shadows the promoted helper)" \
        _assert_defined_in_test_helpers "$_r7_fn"
done

# ── The positive controls R2, R5 and R8 record into a control-private hits log.
# _redirect_trash_hits <file> empties <file> and points the shared-trash
# recorder at it; _restore_trash_hits points the recorder back at the suite's
# own log FROM THE SAVED COPY. The suite's log is never truncated, so the
# end-of-suite detector still sees every block's evidence. Redirects do not
# nest: a second redirect before the restore would lose the saved copy. ──────
_redirect_trash_hits() {
    if [ -n "${_TRASH_HITS_FILE_SAVED:-}" ]; then
        echo "ERROR: _redirect_trash_hits: already redirected to $_TRASH_HITS_FILE" >&2
        return 1
    fi
    : > "$1"
    _TRASH_HITS_FILE_SAVED="$_TRASH_HITS_FILE"
    _TRASH_HITS_FILE="$1"
}
_restore_trash_hits() {
    _TRASH_HITS_FILE="${_TRASH_HITS_FILE_SAVED:?_restore_trash_hits: no redirect to restore}"
    _TRASH_HITS_FILE_SAVED=""
}

# ── R9 setup: a record appended to the suite's own hits log BEFORE the R2/R5/R8
# positive controls must survive them, or the shared-trash detector would see
# nothing recorded by the blocks before Block R. Asserted after R8. ──────────
printf '%s\n' "R9-preservation-probe" >> "$_TRASH_HITS_FILE"
R9_HITS_FILE="$_TRASH_HITS_FILE"

# ── R2: positive control for R1, the shared-trash finalizer — proves the
# detector actually fires on a real rename, so R1 cannot silently pass forever
# if seed's rename message is
# ever reworded or moved. Redirects _SHARED_TRASH_DIR to an isolated lane's
# OWN private sibling .reseed-trash for one real seed run (rather than
# deliberately littering the real shared path once per suite run). ─────────
R2_BASE_PARENT="$(_make_base R2)"
R2_BASE="$R2_BASE_PARENT/target"
mkdir -p "$R2_BASE/debug"
echo "base artifact" > "$R2_BASE/debug/base_artifact.a"

R2_LANE="$(make_isolated_lane R2-poscontrol)"
mkdir -p "$R2_LANE/target"
echo "stale artifact" > "$R2_LANE/target/stale.a"

# Redirect the detector at this lane's own sibling trash dir — exactly what
# seed's RESEED_TRASH_DIR assignment will independently compute as dirname(LANE_DIR)/.reseed-trash.
# Save the pre-redirect value rather than re-typing the literal default at
# restore time below (task 5590 amend): if the canonical default in
# test_helpers.sh is ever changed, restoring a hardcoded literal here would
# silently revert that change instead of tracking it, and every detector
# check after this point (R5 today, plus any block appended later) would
# match against a path seed never actually produces.
_SHARED_TRASH_DIR_SAVED="$_SHARED_TRASH_DIR"
_SHARED_TRASH_DIR="$(dirname "$R2_LANE")/.reseed-trash"
R2_HITS="$_LANE_ROOT/.r2-hits"
_redirect_trash_hits "$R2_HITS"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper_real "$R2_BASE" "$R2_LANE" --fresh-checkout

assert "R2: positive control: redirected-trash seed run exits 0" \
    test "$RC" -eq 0
assert "R2: positive control: detector recorded exactly one hit against the redirected trash dir" \
    test "$(wc -l < "$R2_HITS")" -eq 1

# Restore the real shared-path target and the suite's own hits log FROM THE
# SAVED COPIES, not re-typed literals — see the save above.
_SHARED_TRASH_DIR="$_SHARED_TRASH_DIR_SAVED"
_restore_trash_hits

# ── R5: mechanism guard — a recorder append made from inside a backgrounded
# ( ... ) & subshell must be visible to the parent shell. Drives the REAL
# _note_shared_trash_use recorder through the exact Q5d/Q9 shape (a subshell
# that sets ERR_OUT and calls the recorder, backgrounded, then waited on) with
# a synthetic ERR_OUT rather than a second real seed run: R2 above already
# covers "real seed → detector fires" end-to-end, so R5 only needs to prove
# storage survives a subshell. This is the durable companion to R4 — R4 could
# go vacuous if Q5d/Q9 were ever un-backgrounded (it would then silently test
# nothing while still passing), but R5 constructs its own subshell, so it
# always exercises the subshell-visibility property directly. It records into
# its own hits log. ─────────────────────────────────────────────────────────
R5_HITS="$_LANE_ROOT/.r5-hits"
_redirect_trash_hits "$R5_HITS"
(
    ERR_OUT="Renaming non-empty /x/target → $_SHARED_TRASH_DIR before re-seed"
    _note_shared_trash_use R5-subshell-probe
) &
R5_PID=$!
wait "$R5_PID" 2>/dev/null || true

assert "R5: a shared-trash-use append made inside a backgrounded subshell is visible to the parent shell" \
    test "$(wc -l < "$R5_HITS")" -eq 1

_restore_trash_hits

# ── R8: real-seed end-to-end proof for the LITTER guard (task 5612) — the
# filesystem-based companion to R2's ERR_OUT-based positive control.
#
# R2 proves the RECORDER fires on seed's stderr. It says nothing about whether
# _assert_no_shared_trash_litter — the guard the six sibling suites actually
# rely on, since none of them has a run_helper wrapper that sets $ERR_OUT —
# observes what seed WRITES. A synthetic entry (as the hermetic liveness control
# uses) proves the checker's logic but not that its matcher agrees with reality.
# R8 closes that gap: it drives the REAL seed and asserts the guard fires on the
# entry seed itself produced, whose basename is "<lane-basename>.<pid>".
#
# THE LANE IS MINTED BY make_isolated_lane AND CHECKED AGAINST THIS SUITE'S OWN
# $_LANE_LITTER_PREFIX — not a bespoke hand-named fixture. That is the whole
# point: it closes the attribution loop end-to-end, proving the name the library
# actually gives its lanes is the name the guard actually matches. A hand-minted
# lane would prove only that the matcher works on a name the fixture chose, and
# would still pass if make_isolated_lane were changed to a stemless
# "lane-XXXXXX" — the exact regression that would silently demote every lane in
# every wired suite to "unattributed" and leave the guard unable to fail.
# The whole fixture stays inside $_LANE_ROOT, so the real /tmp/.reseed-trash is
# never touched.
#
# REIFY_TEST_PIN_RESEED_TRASH=1 pins the trash on disk: seed's trash rm is a
# DETACHED GRANDCHILD (see Block T), so without the pin this assert would race
# it and flake. Same technique I14 already uses to inspect the trash location.
# ─────────────────────────────────────────────────────────────────────────────
R8_STEM="$_LANE_LITTER_PREFIX"
R8_BASE_PARENT="$(_make_base R8)"
R8_BASE="$R8_BASE_PARENT/target"
mkdir -p "$R8_BASE/debug"
echo "base artifact" > "$R8_BASE/debug/base_artifact.a"

R8_LANE="$(make_isolated_lane R8)"
R8_PARENT="$(dirname "$R8_LANE")"
R8_LANE_BASE="$(basename "$R8_LANE")"
# Non-empty target/ so seed reaches the rename-into-trash path at all.
mkdir -p "$R8_LANE/target"
echo "stale" > "$R8_LANE/target/stale.a"

# Redirect the shared-path variable at the trash dir seed will independently
# compute as dirname(LANE_DIR)/.reseed-trash. Save the prior value and restore
# FROM THE SAVED COPY below, never a re-typed literal — see R2's note above for
# why re-typing would silently revert a future change to the canonical default.
_SHARED_TRASH_DIR_SAVED_R8="$_SHARED_TRASH_DIR"
_SHARED_TRASH_DIR="$R8_PARENT/.reseed-trash"
R8_HITS="$_LANE_ROOT/.r8-hits"
_redirect_trash_hits "$R8_HITS"

# Snapshot BEFORE the run, exactly as init_isolated_lane_root does for a suite.
R8_SNAP="$_LANE_ROOT/.r8-snapshot"
_list_trash_entries "$_SHARED_TRASH_DIR" > "$R8_SNAP"

reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_TEST_PIN_RESEED_TRASH=1 \
    run_helper_real "$R8_BASE" "$R8_LANE" --fresh-checkout

R8_ENTRIES="$(_list_trash_entries "$_SHARED_TRASH_DIR" | tr '\n' ' ')"
R8_RC=0
R8_OUT="$(_assert_no_shared_trash_litter "$_SHARED_TRASH_DIR" "$R8_SNAP" "$R8_STEM" 2>&1)" || R8_RC=$?

assert "R8a: real-seed litter fixture: the seed run exits 0" \
    test "$RC" -eq 0
assert "R8a2: ATTRIBUTION LOOP — the lane make_isolated_lane minted carries this suite's own stem ($R8_STEM), so the guard is checking the name the library really produces" \
    bash -c 'case "$2" in "$1"*) exit 0 ;; esac; exit 1' _ "$R8_STEM" "$R8_LANE_BASE"
assert "R8b: NON-VACUITY — seed really did rename into dirname(LANE)/.reseed-trash, producing a <lane-basename>.<pid> entry (without this, R8c would be asserting against an empty dir)" \
    bash -c 'case "$1" in *"$2".*) exit 0 ;; esac; exit 1' _ "$R8_ENTRIES" "$R8_LANE_BASE"
assert "R8c: the litter guard FAILS against the entry a REAL seed run produced, and names it (proves the stem matcher agrees with seed's actual <lane>.<pid> naming, not just a hand-built string)" \
    bash -c '[ "$1" -ne 0 ] || exit 1; case "$2" in *"$3"*) exit 0 ;; esac; exit 1' \
        _ "$R8_RC" "$R8_OUT" "$R8_LANE_BASE"

# ... and PASSES once the entry is gone, so it is a detector and not a constant
# failure. Removed from the run-private trash dir only.
rm -rf "${_SHARED_TRASH_DIR:?}"
assert "R8d: ... and PASSES once that entry is gone (a detector, not a constant failure)" \
    _assert_no_shared_trash_litter "$_SHARED_TRASH_DIR" "$R8_SNAP" "$R8_STEM"

# Restore the real shared-path target and the suite's own hits log FROM THE
# SAVED COPIES, matching R2's discipline.
_SHARED_TRASH_DIR="$_SHARED_TRASH_DIR_SAVED_R8"
_restore_trash_hits

# ── R9: the probe recorded before R2 survived R2, R5 and R8, and the recorder
# points at the suite's own log again, so a dropped restore is named as one
# rather than surfacing as a positive control's hit at end of suite. Then only
# the probe line is removed, so the real evidence stays untouched and the probe
# cannot trip the shared-trash detector. ─────────────────────────────────────
assert "R9: shared-trash evidence recorded before the R2/R5/R8 positive controls survives them (so the end-of-suite detector sees Blocks A–V)" \
    grep -Fxq -- R9-preservation-probe "$R9_HITS_FILE"
assert "R9: after R2/R5/R8, \$_TRASH_HITS_FILE points back at the suite's own log (got: $_TRASH_HITS_FILE)" \
    test "$_TRASH_HITS_FILE" = "$R9_HITS_FILE"
R9_KEEP="$_LANE_ROOT/.r9-hits-keep"
{ grep -vFx -- R9-preservation-probe "$R9_HITS_FILE" || true; } > "$R9_KEEP"
mv "$R9_KEEP" "$R9_HITS_FILE"

# ─────────────────────────────────────────────────────────────────────────────
# Block W — rerere disarm at lane cadence (task 6889, open item (c))
#
# scripts/seed-warm-lane.sh delegates to scripts/git-rerere-guard.sh arm at the
# tail of every --fresh-checkout seed, so the shared .git/config is re-pinned at
# ACQUIRE cadence rather than only at developer-setup cadence. This block pins
# WHEN that call happens, and that it can never break an acquire.
#
# THE DISCRIMINATOR, established by experiment rather than assumed: the guard's
# first two git calls are `rev-parse --is-inside-work-tree` and `rev-parse
# --git-common-dir`, while seed's OWN git use is only `diff --name-only` and
# `rev-parse HEAD`. So `--is-inside-work-tree` in CALLS_FILE is a precise "the
# guard ran" probe that no existing seed call can forge. Deliberately NOT
# `git config`: under this suite's stub `git` the guard bails at
# git-rerere-guard.sh's COMMON_DIR resolution (`cd: abc1234`) and never reaches a config call.
#
# BUT THE PROBE IS DISPATCH-INDEPENDENT — do NOT re-derive it as an `arm` probe.
# That misreading is what left W1-W8 coarser than they read, and it is worth
# spelling out: `--is-inside-work-tree` is emitted by git-rerere-guard.sh's
# work-tree check, BEFORE its subcommand dispatch, so it fires identically for `arm`
# and for `check`, and identically whatever target was passed. On its own it
# proves only "some guard-shaped call happened somewhere". Two asserts close the
# two halves it cannot reach:
#   * W9 — the ARGUMENT half: was the guard pointed at THIS lane?
#   * W10 — the SUBCOMMAND half: was it `arm` and not `check`? CALLS_FILE
#     structurally cannot reach this, since the guard's only observable git
#     calls precede its dispatch; W10 uses a guard SHIM instead.
#
# THE GUARD IS DELIBERATELY NOT STUBBED OUT. It runs for real against the stub
# `git`, where it exits 1 (measured: empty stdout, one stderr line, exactly the
# two rev-parse calls above). That is what makes W3 a genuine hostile-environment
# test of the fail-open path rather than a vacuous one.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block W: rerere disarm at lane cadence (task 6889) ---"

W_BASE_PARENT="$(_make_base W)"
W_BASE="$W_BASE_PARENT/target"
mkdir -p "$W_BASE"

# W1 (a): INVOKED on the --fresh-checkout path — the production ACQUIRE mode.
W_LANE1="$(make_isolated_lane W-fresh)"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$W_BASE" "$W_LANE1" --fresh-checkout
W1_RC="$RC"
W1_OUT="$OUT"

assert "W1: --fresh-checkout invokes git-rerere-guard.sh (--is-inside-work-tree seen)" \
    bash -c 'grep "^git" "$1" | grep -q -- "--is-inside-work-tree"' _ "$CALLS_FILE"

# W9: ...AND IT WAS POINTED AT THIS LANE. W1 above is the cheap presence check;
# W9 refines it from "some guard-shaped call happened somewhere" to "the guard
# was pointed at THIS lane". Without it, dropping or mis-deriving the
# `"$LANE_DIR"` argument leaves every one of W1-W8 green.
#
# MEASURED shape: the guard resolves TARGET from its first positional
# (its `TARGET=` default) and its first call is `git -C "$TARGET" rev-parse
# --is-inside-work-tree`, so the recorded line is literally
#     git -C <LANE_DIR> rev-parse --is-inside-work-tree
# Match the FIELD after `-C`, not a substring of the line: a substring grep for
# the lane path would also be satisfied by a call that passed a CHILD of the
# lane, and a grep for a parent would be satisfied by the lane itself.
#
# Reuses W1's already-captured CALLS_FILE rather than adding a fixture, so this
# adds no runtime.
_guard_target_from_calls() {
    awk '/--is-inside-work-tree/ {
             for (i = 1; i <= NF; i++)
                 if ($i == "-C") { print $(i + 1); exit }
         }' "$1"
}

# Asserted as a FUNCTION, not `bash -c`: assert runs "$@" directly in THIS shell
# (test_helpers.sh's no-subshell idiom), whereas a `bash -c` child would not
# inherit _guard_target_from_calls and the check would fail for the wrong reason.
_guard_targeted_lane() {   # <expected_lane> <calls_file>
    [ "$(_guard_target_from_calls "$2")" = "$1" ]
}

assert "W9: ...and the guard was pointed at THIS lane (the -C field is \$W_LANE1)" \
    _guard_targeted_lane "$W_LANE1" "$CALLS_FILE"

# W2 (b): NOT invoked on --reset-in-place, which pins the mode gate. That gate
# covers every production pool acquire, task and merge-spec alike (dark-factory
# drives both through _seed_warm_lane(lane, '--fresh-checkout') since
# dark_factory:5380); W2 pins that the remaining --reset-in-place mode stays
# outside it. See the mode-gate comment in scripts/seed-warm-lane.sh.
# Same fixture shape as Block E's --reset-in-place run.
W_LANE2="$(make_isolated_lane W-reset)"
mkdir -p "$W_LANE2/src"
echo 'fn main() {}' > "$W_LANE2/src/main.rs"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$W_BASE" "$W_LANE2" --reset-in-place

assert "W2: --reset-in-place exits 0 (fixture sanity)" \
    test "$RC" -eq 0
assert "W2: --reset-in-place does NOT invoke git-rerere-guard.sh (mode gate)" \
    bash -c '! grep "^git" "$1" | grep -q -- "--is-inside-work-tree"' _ "$CALLS_FILE"

# W3 (c): FAIL-OPEN. Under the stub `git` the guard exits 1 (measured above), so
# this assert has teeth: without the `|| _rc=$?` shielding, seed would inherit
# that status under `set -euo pipefail` and the acquire would fail.
assert "W3: seed still exits 0 even though the guard exits 1 under the stub git" \
    test "$W1_RC" -eq 0

# W4 (d): STDOUT UNPOLLUTED. seed's stdout is a single-use machine-readable
# channel; the guard's diagnostics must never reach it. Same shape as C6/E3.
assert "W4: STDOUT is exactly <lane_dir>/target with the guard call in place" \
    bash -c '[ "$1" = "'"$W_LANE1/target"'" ]' _ "$W1_OUT"

# ── W5-W8: the REIFY_WARM_LANE_RERERE_ARM operator escape hatch ──────────────
#
# This call now runs on EVERY acquire across 254 linked worktrees that share ONE
# .git/config, so an off-switch that needs no code change and no merge is prudent
# for that blast radius. The control must be strictly opt-IN-to-skip: the failure
# direction has to be "still protected", never "silently off". Same
# truncate-then-run_helper shape and the same --is-inside-work-tree discriminator
# as W1/W2.

# W5 (e): the exact value 0 suppresses ONLY the rerere call — the seed still
# succeeds and its stdout contract is untouched.
W_LANE3="$(make_isolated_lane W-optout)"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_RERERE_ARM=0 \
    run_helper "$W_BASE" "$W_LANE3" --fresh-checkout

assert "W5: REIFY_WARM_LANE_RERERE_ARM=0 suppresses the guard call" \
    bash -c '! grep "^git" "$1" | grep -q -- "--is-inside-work-tree"' _ "$CALLS_FILE"
assert "W5: ...and the seed still exits 0" \
    test "$RC" -eq 0
assert "W5: ...and STDOUT is still exactly <lane_dir>/target" \
    bash -c '[ "$1" = "'"$W_LANE3/target"'" ]' _ "$OUT"

# W6 (f): UNSET keeps the defence armed — the default must be protected.
W_LANE4="$(make_isolated_lane W-unset)"
reset_calls
unset REIFY_WARM_LANE_RERERE_ARM
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$W_BASE" "$W_LANE4" --fresh-checkout

assert "W6: REIFY_WARM_LANE_RERERE_ARM unset still invokes the guard (default armed)" \
    bash -c 'grep "^git" "$1" | grep -q -- "--is-inside-work-tree"' _ "$CALLS_FILE"

# W7 (g): an explicit 1 keeps it armed too, so no stray value can silently
# disable the fleet-wide defence — only a literal 0 does.
W_LANE5="$(make_isolated_lane W-explicit-1)"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 REIFY_WARM_LANE_RERERE_ARM=1 \
    run_helper "$W_BASE" "$W_LANE5" --fresh-checkout

assert "W7: REIFY_WARM_LANE_RERERE_ARM=1 invokes the guard (only a literal 0 skips)" \
    bash -c 'grep "^git" "$1" | grep -q -- "--is-inside-work-tree"' _ "$CALLS_FILE"

# W8 (h): the control surface is DISCOVERABLE — --help still exits 0 and names
# the variable, alongside the existing REIFY_WARM_LANE_RESEED_TRASH_SYNC /
# REIFY_WARM_LANE_MOUNT entries. An existence check on the documented control
# surface, not a prose pin. Usage goes to stderr (see A1).
reset_calls
run_helper --help
assert "W8: --help still exits 0" test "$RC" -eq 0
assert "W8: --help documents REIFY_WARM_LANE_RERERE_ARM" \
    bash -c 'printf "%s\n" "$1" | grep -q "REIFY_WARM_LANE_RERERE_ARM"' _ "$ERR_OUT"

# Do not let the knob leak into any later block of this long-lived suite.
unset REIFY_WARM_LANE_RERERE_ARM

# ── W10: the SUBCOMMAND is `arm`, not `check` ────────────────────────────────
#
# The half of the coverage gap CALLS_FILE structurally CANNOT reach: the guard's
# only observable git calls (`--is-inside-work-tree`, `--git-common-dir`) both
# precede its subcommand dispatch, so no CALLS_FILE assert can tell
# `arm` from `check`. That distinction is the whole point of the block — a
# `check` would REPORT the drift while leaving all ~253 lanes ARMED.
#
# MECHANISM — a guard SHIM beside a fixture copy of the script. Sound here
# because seed reaches every sibling through `_SCRIPT_DIR`, derived once from
# BASH_SOURCE[0]. The one sibling lib it sources, lib_lane_lock.sh (task 8624),
# and the sibling it runs on every clone, drop-canon-invocation-files.py, with
# the canon_cache.py and canon_store.py it imports (tasks 10442, 10441), are
# staged beside the copy, so a copy into a temp dir is faithful in every
# respect EXCEPT which guard it finds — precisely the substitution wanted. run_helper is UNCHANGED: it
# invokes `bash "$SCRIPT" "$@"`, so BASH_SOURCE[0] — and therefore _SCRIPT_DIR —
# resolves to the temp dir.
#
# DELIBERATELY ADDITIVE, not a replacement for W1-W9. The real guard running
# against the stub `git` and exiting 1 is what gives W3's fail-open assert its
# teeth; a shim that exits 0 would make W3 vacuous, reintroducing exactly the
# defect under remediation. So W1-W9 stay on the real guard and W10 stands
# alongside. Because the shim exits 0, W10 also exercises the previously
# UNTESTED `_rerere_arm_rc -eq 0` success branch — no other assert covers it,
# since the real guard never returns 0 under the stub git.
W10_DIR="$(mktemp -d /tmp/test-seed-W10-XXXXXX)"
_TMPDIRS+=("$W10_DIR")
cp "$SCRIPT" "$W10_DIR/seed-warm-lane.sh"
cp "$REPO_ROOT/scripts/lib_lane_lock.sh" \
    "$REPO_ROOT/scripts/drop-canon-invocation-files.py" "$REPO_ROOT/scripts/canon_cache.py" \
    "$REPO_ROOT/scripts/canon_store.py" "$W10_DIR/"
W10_ARGV="$W10_DIR/guard-argv"

# Self-contained shim: it writes BESIDE ITSELF, so the heredoc needs no
# expansion and cannot pick up a stale path from the enclosing shell.
cat > "$W10_DIR/git-rerere-guard.sh" <<'W10_SHIM'
#!/usr/bin/env bash
echo "$*" >> "$(dirname "${BASH_SOURCE[0]}")/guard-argv"
exit 0
W10_SHIM
# EXECUTABLE matters: seed's rerere arm gates on `-x`, so a non-executable shim silently
# takes the warn branch and every assert below would pass vacuously against a
# never-created file. Asserted, not merely chmod-ed.
chmod +x "$W10_DIR/git-rerere-guard.sh"

assert "W10: fixture — the shim is executable (a non-exec shim takes the warn branch)" \
    test -x "$W10_DIR/git-rerere-guard.sh"

W_LANE6="$(make_isolated_lane W-shim)"
W10_SCRIPT_SAVED="$SCRIPT"
SCRIPT="$W10_DIR/seed-warm-lane.sh"
reset_calls
RUSTFLAGS="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$W_BASE" "$W_LANE6" --fresh-checkout
W10_RC="$RC"
W10_OUT="$OUT"
# RESTORED IMMEDIATELY, in the same sub-block: this suite is long-lived and every
# later block reads $SCRIPT, so a leaked override would silently retarget the
# remainder of a 440-assert run at a stale copy.
SCRIPT="$W10_SCRIPT_SAVED"

assert "W10: the SCRIPT global was restored (later blocks must not run the copy)" \
    bash -c '[ "$1" = "$2" ]' _ "$SCRIPT" "$REPO_ROOT/scripts/seed-warm-lane.sh"

# Exactly one line, so a future call that ALSO ran `check` cannot satisfy the
# `arm` assert by accident.
assert "W10: the guard was invoked exactly once" \
    bash -c '[ "$(wc -l < "$1")" -eq 1 ]' _ "$W10_ARGV"

assert "W10: the argv is EXACTLY 'arm <lane_dir>'" \
    bash -c '[ "$(cat "$1")" = "arm $2" ]' _ "$W10_ARGV" "$W_LANE6"

assert "W10: ...argv[1] is 'arm'" \
    bash -c '[ "$(cut -d" " -f1 "$1")" = arm ]' _ "$W10_ARGV"

assert "W10: ...and is explicitly NOT 'check' (which would leave the fleet armed)" \
    bash -c '[ "$(cut -d" " -f1 "$1")" != check ]' _ "$W10_ARGV"

# The exit-0 branch, reachable only under the shim: seed must still honour its
# C5/C6/E3/H1c/I3 single-use-stdout contract on the SUCCESS path too.
assert "W10: seed still exits 0 on the guard-success branch" \
    test "$W10_RC" -eq 0

assert "W10: ...and STDOUT is still exactly <lane_dir>/target on that branch" \
    bash -c '[ "$1" = "$2" ]' _ "$W10_OUT" "$W_LANE6/target"

test_summary
