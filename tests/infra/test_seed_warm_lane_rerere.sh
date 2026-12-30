#!/usr/bin/env bash
# run-all-bucket: pool
# pool: hermetic; every lane, base and stub is private to the run.
#
# The rerere disarm scripts/seed-warm-lane.sh delegates to git-rerere-guard.sh at
# the end of every --fresh-checkout. It shares seed_warm_lane_harness_lib.sh with
# the other test_seed_warm_lane_*.sh suites.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh" ] || {
    echo "ERROR: seed_warm_lane_harness_lib.sh not found at $SCRIPT_DIR/seed_warm_lane_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/seed_warm_lane_harness_lib.sh
source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

echo "=== scripts/seed-warm-lane.sh: the rerere disarm at lane cadence ==="

seed_suite_init test-seed-rerere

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
# Same fixture shape as the --reset-in-place run of Block E in
# test_seed_warm_lane_mtime.sh.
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
# channel; the guard's diagnostics must never reach it. Same shape as C6
# (test_seed_warm_lane_reseed.sh) and E3 (test_seed_warm_lane_mtime.sh).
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
# surface, not a prose pin. Usage goes to stderr (see A1 in
# test_seed_warm_lane_guards.sh).
reset_calls
run_helper --help
assert "W8: --help still exits 0" test "$RC" -eq 0
assert "W8: --help documents REIFY_WARM_LANE_RERERE_ARM" \
    bash -c 'printf "%s\n" "$1" | grep -q "REIFY_WARM_LANE_RERERE_ARM"' _ "$ERR_OUT"

# Do not let the knob leak into W10.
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
# RESTORED IMMEDIATELY, in the same sub-block: the harness reads $SCRIPT on every
# run, so a leaked override would silently retarget any case added after this one
# at a stale copy.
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
# single-use-stdout contract on the SUCCESS path too (C5/C6 and I3 in
# test_seed_warm_lane_reseed.sh, E3 in test_seed_warm_lane_mtime.sh, H1c in
# test_seed_warm_lane_build_dir.sh).
assert "W10: seed still exits 0 on the guard-success branch" \
    test "$W10_RC" -eq 0

assert "W10: ...and STDOUT is still exactly <lane_dir>/target on that branch" \
    bash -c '[ "$1" = "$2" ]' _ "$W10_OUT" "$W_LANE6/target"

test_summary
