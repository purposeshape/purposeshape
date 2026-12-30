#!/usr/bin/env bash
# run-all-bucket: pool
# pool: hermetic; every lane, base and stub is private to the run.
#
# The command-line surface of scripts/seed-warm-lane.sh (the CLI guard,
# --capabilities, --exit-codes), its RUSTFLAGS and invocation build-config
# guards, the bounded grandfather of a pre-stamp base, and how it tells an
# absent base from an unsupported reflink. It shares seed_warm_lane_harness_lib.sh
# with the other test_seed_warm_lane_*.sh suites.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

[ -f "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh" ] || {
    echo "ERROR: seed_warm_lane_harness_lib.sh not found at $SCRIPT_DIR/seed_warm_lane_harness_lib.sh"
    exit 1
}
# shellcheck source=tests/infra/seed_warm_lane_harness_lib.sh
source "$SCRIPT_DIR/seed_warm_lane_harness_lib.sh"

echo "=== scripts/seed-warm-lane.sh: command line and build-config guards ==="

seed_suite_init test-seed-guards

# ─────────────────────────────────────────────────────────────────────────────
# Block A — CLI guard
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block A: CLI guard ---"

# A1: --help exits 0 with usage on stderr
reset_calls
run_helper --help
assert "A1: --help exits 0" test "$RC" -eq 0
assert "A1: --help prints 'usage' or 'Usage' on stderr" \
    bash -c 'printf "%s\n" "$1" | grep -qi "usage"' _ "$ERR_OUT"

# A2: unknown flag exits non-zero
reset_calls
run_helper --unknown-flag-xyz
assert "A2: unknown flag exits non-zero" test "$RC" -ne 0

# A3: missing positional args (only mode flag, no base/lane dirs) exits non-zero
reset_calls
run_helper --fresh-checkout
assert "A3: missing positional args exits non-zero" test "$RC" -ne 0

# A4: neither --fresh-checkout nor --reset-in-place exits non-zero
reset_calls
A_BASE="$(mktemp -d /tmp/test-seed-A-base-XXXXXX)"
A_LANE="$(make_isolated_lane A-lane)"
_TMPDIRS+=("$A_BASE")
run_helper "$A_BASE" "$A_LANE"
assert "A4: neither mode flag exits non-zero" test "$RC" -ne 0

# A5: both --fresh-checkout and --reset-in-place exits non-zero
reset_calls
run_helper "$A_BASE" "$A_LANE" --fresh-checkout --reset-in-place
assert "A5: both mode flags exits non-zero" test "$RC" -ne 0

# A6 (task 8624): seed sources scripts/lib_lane_lock.sh from its own directory.
# A copy without it is a wiring error, exit 2, raised before argv parsing so
# even --help trips it (warm-lane-gc.sh's lib_live_refs.sh guard, mirrored).
A6_DIR="$(mktemp -d /tmp/test-seed-A6-XXXXXX)"
_TMPDIRS+=("$A6_DIR")
cp "$SCRIPT" "$A6_DIR/seed-warm-lane.sh"
A6_RC=0
A6_ERR="$(bash "$A6_DIR/seed-warm-lane.sh" --help 2>&1 >/dev/null)" || A6_RC=$?
assert "A6: a seed copied without lib_lane_lock.sh exits 2 (wiring error), even for --help" \
    test "$A6_RC" -eq 2
assert "A6: stderr names the missing lib (lib_lane_lock.sh not found)" \
    bash -c 'printf "%s\n" "$1" | grep -qF "lib_lane_lock.sh not found"' _ "$A6_ERR"

# ── CAP-B9 (task 8670, S20 L8 boundary B9; the CAP- prefix keeps it apart from
# Block B's RUSTFLAGS B1-B9, as LH-B2/LH-B3 do): `--capabilities` prints the
# CAPABILITY-GATED flags, one per line, exact spelling, and exits 0 ignoring
# every other argument. A capability-gated flag is an optional flag whose
# support varies by lane vintage, so a caller probes each lane's own copy of
# seed before passing it; the base flags every vintage accepts are never
# listed. B9 holds two directions, both by running seed: every listed flag is
# consumed by the parser (CAP-B9c), and a flag no list names is refused even
# when the parser has an arm for it (CAP-B9d).
# Rule: docs/prds/v0_6/warm-lane-scripts-one-lock-one-env-one-oracle.md D10
# and §5 B9. ────────────────────────────────────────────────────────────────
# CAP_EXPECTED is the public contract dark-factory consumes: pinned literally.
CAP_EXPECTED=$'--assume-lane-lock-held\n--distinct-lock-refusal-rc'

# _cap_not <cmd...>: succeeds iff <cmd...> fails (assert runs functions in the
# main shell, so a negating wrapper function works where `! cmd` would not
# carry a description).
_cap_not() {
    if "$@" >/dev/null 2>&1; then
        return 1
    fi
    return 0
}

# CAP-B9a: the probe itself.
reset_calls
run_helper --capabilities
CAP_OUT="$OUT"
assert "CAP-B9a: --capabilities exits 0" test "$RC" -eq 0
assert "CAP-B9a: --capabilities prints exactly the two capability-gated flags, one per line" \
    test "$CAP_OUT" = "$CAP_EXPECTED"
assert "CAP-B9a: --capabilities writes nothing to stderr" test -z "$ERR_OUT"
assert "CAP-B9a: --capabilities ran no stubbed cp/find/touch/git (CALLS_FILE empty)" \
    test ! -s "$CALLS_FILE"

# CAP-B9b: other arguments are ignored. An unknown flag BEFORE --capabilities
# and a valueless --touch AFTER it must not fail the probe. Uses the isolated
# A_LANE (never a bare /tmp path: the run_helper bare-/tmp lane finalizer
# records the second positional).
reset_calls
run_helper "$A_BASE" "$A_LANE" --unknown-flag-xyz --capabilities --touch
assert "CAP-B9b: --capabilities exits 0 despite an unknown flag before and a valueless --touch after" \
    test "$RC" -eq 0
assert "CAP-B9b: ... and still prints exactly the capability list" \
    test "$OUT" = "$CAP_EXPECTED"

# CAP-B9c: each listed flag is one the parser consumes. A bare flag runs the
# whole parser and stops at positional validation, so nothing is touched.
mapfile -t CAP_LISTED <<< "$CAP_OUT"
CAP_PROBED=0
for cap in "${CAP_LISTED[@]}"; do
    [ -n "$cap" ] || continue
    reset_calls
    run_helper "$cap"
    CAP_PROBED=$(( CAP_PROBED + 1 ))
    assert "CAP-B9c: listed flag $cap parses (stderr has no 'Unknown flag')" \
        _cap_not bash -c 'printf "%s\n" "$1" | grep -qF "Unknown flag"' _ "$ERR_OUT"
    assert "CAP-B9c: listed flag $cap is consumed and seed stops at positional validation" \
        bash -c 'printf "%s\n" "$1" | grep -qF "seed mode requires <base_target_dir> and <lane_dir>"' _ "$ERR_OUT"
done
assert "CAP-B9c: the probe loop actually ran (at least one listed flag)" \
    test "$CAP_PROBED" -ge 1
# Non-vacuity control: a flag the parser does not know DOES print `Unknown flag`.
reset_calls
run_helper --cap-b9-not-a-flag
assert "CAP-B9c: control: a bogus flag prints 'Unknown flag' (the probe above can fail)" \
    bash -c 'printf "%s\n" "$1" | grep -qF "Unknown flag"' _ "$ERR_OUT"

# CAP-B9d: a flag no list names is refused, even when the parser has an arm
# for it. A copy of seed (with its sibling lib, see A6) gets one extra arm,
# inserted before the `-h|--help)` arm; the arm shifts, so it would consume
# the flag if the parser reached it. The flag must still be refused as
# unknown: a capability arm added to the parser without a CAPABILITIES entry
# never ships.
CAP_MUT_DIR="$(mktemp -d /tmp/test-seed-CAPB9-XXXXXX)"
_TMPDIRS+=("$CAP_MUT_DIR")
cp "$REPO_ROOT/scripts/lib_lane_lock.sh" "$CAP_MUT_DIR/lib_lane_lock.sh"
CAP_MUT_ARM='        --cap-b9-unlisted) shift ;;'
# _cap_inject_arm <out> <line>...: copy $SCRIPT to <out> with the given lines
# inserted immediately before the parser's `-h|--help)` arm.
_cap_inject_arm() {
    local out="$1"; shift
    local lines
    lines="$(printf '%s\n' "$@")"
    awk -v lines="$lines" '/^while \[ \$# -gt 0 \]; do$/ {p=1}
         p && !done && /^[[:space:]]*-h\|--help\)[[:space:]]*$/ {
             print lines; done=1
         }
         {print}' "$SCRIPT" > "$out"
}
_cap_inject_arm "$CAP_MUT_DIR/seed-warm-lane.sh" "$CAP_MUT_ARM"
assert "CAP-B9d: control: the injected --cap-b9-unlisted arm landed in the copy" \
    grep -qxF -- "$CAP_MUT_ARM" "$CAP_MUT_DIR/seed-warm-lane.sh"
CAP_MUT_RC=0
CAP_MUT_ERR="$(bash "$CAP_MUT_DIR/seed-warm-lane.sh" --cap-b9-unlisted 2>&1 >/dev/null)" || CAP_MUT_RC=$?
assert "CAP-B9d: an unlisted flag with a parser arm exits 2" test "$CAP_MUT_RC" -eq 2
assert "CAP-B9d: ... refused as 'Unknown flag: --cap-b9-unlisted'" \
    bash -c 'printf "%s\n" "$1" | grep -qF "Unknown flag: --cap-b9-unlisted"' _ "$CAP_MUT_ERR"

# ── EXC (task 12423): `--exit-codes` prints seed's exit-code table, one row per
# code, `<code><TAB><NAME><TAB><meaning>`, and exits 0 ignoring every other
# argument. It is a query mode like --capabilities, not a capability-gated
# flag, so CAP_EXPECTED does not list it. The NAMES are the public vocabulary
# a caller reads the codes by: pinned here as a sorted literal list. Each
# EXC-c check runs seed into one outcome and asserts the observed exit equals
# the table's entry for that outcome's name; the checks that need Block O and
# Block Q fixtures sit beside those blocks' own literal-code asserts (Block Q is
# in test_seed_warm_lane_lock.sh). ───────────────────────────────────────────
EXC_EXPECTED_NAMES=$'BAD_KNOB\nBASE_ABSENT\nFAILED\nLANE_LOCK_CONTENDED\nLANE_LOCK_NOT_HELD\nLANE_LOCK_REFUSED\nOK\nUSAGE'

# EXC-a: the probe itself.
reset_calls
run_helper --exit-codes
EXC_TABLE="$OUT"
assert "EXC-a: --exit-codes exits 0" test "$RC" -eq 0
assert "EXC-a: --exit-codes writes nothing to stderr" test -z "$ERR_OUT"
assert "EXC-a: --exit-codes ran no stubbed cp/find/touch/git (CALLS_FILE empty)" \
    test ! -s "$CALLS_FILE"
assert "EXC-a: --exit-codes prints at least one row" test -n "$EXC_TABLE"
assert "EXC-a: every row is <code 0-255><TAB><NAME [A-Z][A-Z0-9_]*><TAB><non-empty meaning>" \
    bash -c 'printf "%s\n" "$1" | awk -F"\t" '"'"'NF != 3 || $1 !~ /^[0-9]+$/ || $1 + 0 > 255 || $2 !~ /^[A-Z][A-Z0-9_]*$/ || $3 == "" { bad = 1 } END { exit bad }'"'"'' _ "$EXC_TABLE"
assert "EXC-a: codes are unique" \
    bash -c '[ -z "$(printf "%s\n" "$1" | cut -f1 | sort | uniq -d)" ]' _ "$EXC_TABLE"
assert "EXC-a: names are unique" \
    bash -c '[ -z "$(printf "%s\n" "$1" | cut -f2 | sort | uniq -d)" ]' _ "$EXC_TABLE"
assert "EXC-a: the names are exactly the public vocabulary (sorted): ${EXC_EXPECTED_NAMES//$'\n'/ }" \
    bash -c '[ "$(printf "%s\n" "$1" | cut -f2 | LC_ALL=C sort)" = "$2" ]' _ "$EXC_TABLE" "$EXC_EXPECTED_NAMES"

# EXC-b: other arguments are ignored. An unknown flag BEFORE --exit-codes and a
# valueless --touch AFTER it must not fail the probe (as CAP-B9b).
reset_calls
run_helper "$A_BASE" "$A_LANE" --unknown-flag-xyz --exit-codes --touch
assert "EXC-b: --exit-codes exits 0 despite an unknown flag before and a valueless --touch after" \
    test "$RC" -eq 0
assert "EXC-b: ... and still prints the same table" test "$OUT" = "$EXC_TABLE"

# EXC-c (USAGE): an unknown flag exits the table's USAGE code.
reset_calls
run_helper --exc-not-a-flag
assert "EXC-c: an unknown flag exits USAGE ($(_exc_code USAGE))" test "$RC" -eq "$(_exc_code USAGE)"

# RB (task 9317): --record-base is gone. Its .warm-base-meta sidecar fed no
# production reader once the build-config stamp refresh-warm-base.sh writes
# replaced it, so the flag is now unknown like any other: USAGE, and nothing
# is written beside the dir it names.
RB_PARENT="$(_make_base RB --no-stamp)"
RB_BASE="$RB_PARENT/target"
mkdir -p "$RB_BASE"
reset_calls
RUSTFLAGS="rb-flags" REIFY_WARM_LANE_INVOCATION="rb-invocation" \
    run_helper --record-base "$RB_BASE"
assert "RB: --record-base exits USAGE ($(_exc_code USAGE))" test "$RC" -eq "$(_exc_code USAGE)"
assert "RB: stderr names --record-base as an unknown flag" \
    bash -c 'printf "%s\n" "$1" | grep -F "Unknown flag" | grep -qF -- "--record-base"' _ "$ERR_OUT"
assert "RB: no .warm-base-meta is written beside the named dir" \
    test ! -e "$RB_PARENT/.warm-base-meta"
assert "RB: STDOUT is empty" bash -c '[ -z "$1" ]' _ "$OUT"

# ─────────────────────────────────────────────────────────────────────────────
# Block B — RUSTFLAGS guard (B5 / D4) against the gen's build-config stamp
#
# The guard compares against the one build-config stamp refresh-warm-base.sh
# writes beside every gen it promotes, <base_target_dir>.buildconfig (task
# 9317), and fails closed when that stamp, or a key in it, is absent.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block B: RUSTFLAGS guard (B5) ---"

# Fixture: a base whose stamp $B_BASE.buildconfig records RUSTFLAGS=old-flags.
# Its .warm-base-meta is overwritten with a decoy: the stamp, not that legacy
# sidecar, is what the guards read.
B_BASE_PARENT="$(_make_base B RUSTFLAGS=old-flags INVOCATION=)"
B_BASE="$B_BASE_PARENT/target"
B_LANE="$(make_isolated_lane B-lane)"
mkdir -p "$B_BASE"
printf '%s\n' RUSTFLAGS=decoy-meta-flags INVOCATION=decoy-meta-invocation > "$B_BASE_PARENT/.warm-base-meta"

# B1: RUSTFLAGS mismatch → non-zero exit
reset_calls
RUSTFLAGS="new-flags" run_helper "$B_BASE" "$B_LANE" --fresh-checkout
assert "B1: RUSTFLAGS mismatch exits non-zero" test "$RC" -ne 0

# B2: stderr names the mismatch with BOTH values: the env's and the stamp's
assert "B2: stderr names RUSTFLAGS, the env value new-flags and the stamp's old-flags" \
    bash -c 'printf "%s\n" "$1" | grep -i "RUSTFLAGS" | grep -F "new-flags" | grep -qF "old-flags"' _ "$ERR_OUT"

# B3: STDOUT is EMPTY on mismatch (fail-closed: no path emitted)
assert "B3: STDOUT is EMPTY on RUSTFLAGS mismatch (fail-closed)" \
    bash -c '[ -z "$1" ]' _ "$OUT"

# B4: cp was NEVER invoked (guard fires before clone)
assert "B4: cp NEVER invoked on RUSTFLAGS mismatch" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

# B5: matching RUSTFLAGS (stamp "old-flags" == env "old-flags") → guard passes → cp IS called
B_LANE2="$(make_isolated_lane B-lane2)"
reset_calls
RUSTFLAGS="old-flags" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$B_BASE" "$B_LANE2" --fresh-checkout
assert "B5: RUSTFLAGS matching the stamp passes guard → cp invoked" \
    bash -c 'grep -q "^cp" "$1"' _ "$CALLS_FILE"

# B6: no build-config stamp → REFUSED (no '' default): fail-closed before any work
B_BASE2_PARENT="$(_make_base B2 --no-stamp)"
B_BASE2="$B_BASE2_PARENT/target"
B_LANE3="$(make_isolated_lane B-lane3)"
mkdir -p "$B_BASE2"
reset_calls
RUSTFLAGS="" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$B_BASE2" "$B_LANE3" --fresh-checkout
assert "B6: no build-config stamp exits non-zero (fail-closed)" test "$RC" -ne 0
assert "B6: STDOUT is EMPTY without a stamp" bash -c '[ -z "$1" ]' _ "$OUT"
assert "B6: cp NEVER invoked without a stamp" bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
assert "B6: stderr says 'no build-config stamp' and names $B_BASE2.buildconfig" \
    bash -c 'printf "%s\n" "$1" | grep -F "no build-config stamp" | grep -qF "$2"' _ "$ERR_OUT" "$B_BASE2.buildconfig"

# B7: a stamp without an INVOCATION= line → REFUSED, naming the key and the stamp
B_BASE3_PARENT="$(_make_base B3 --no-stamp)"
B_BASE3="$B_BASE3_PARENT/target"
B_LANE4="$(make_isolated_lane B-lane4)"
mkdir -p "$B_BASE3"
_write_build_config_stamp "$B_BASE3" "RUSTFLAGS="
reset_calls
RUSTFLAGS="" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$B_BASE3" "$B_LANE4" --fresh-checkout
assert "B7: a stamp with no INVOCATION= line exits non-zero" test "$RC" -ne 0
assert "B7: cp NEVER invoked on a key-less stamp" bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
assert "B7: stderr names the missing key INVOCATION and the stamp path" \
    bash -c 'printf "%s\n" "$1" | grep -F "INVOCATION" | grep -qF "$2"' _ "$ERR_OUT" "$B_BASE3.buildconfig"

# B8: the D8 resolve convention, fail-closed — a caller that passes the base
# SYMLINK instead of its concrete gen finds no stamp beside the link: refused.
# Folds in the former J5 (task 9317): the gen's .basecommit is just as
# unreachable through the link, and the refusal comes before any base-commit
# resolution, so no git diff runs at all.
B_BASE4_PARENT="$(_make_base B4 --no-stamp)"
B_BASE4="$B_BASE4_PARENT/target"
B_LANE5="$(make_isolated_lane B-lane5)"
mkdir -p "$B_BASE4_PARENT/target.gen.1"
ln -s target.gen.1 "$B_BASE4"
_write_build_config_stamp "$B_BASE4_PARENT/target.gen.1" "RUSTFLAGS=" "INVOCATION="
printf 'shaAUTH' > "$B_BASE4_PARENT/target.gen.1.basecommit"
reset_calls
RUSTFLAGS="" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$B_BASE4" "$B_LANE5" --fresh-checkout
assert "B8: an unresolved base symlink is refused (its stamp is on the gen)" test "$RC" -ne 0
assert "B8: cp NEVER invoked through an unresolved symlink" bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
assert "B8: stderr says 'no build-config stamp'" \
    bash -c 'printf "%s\n" "$1" | grep -qF "no build-config stamp"' _ "$ERR_OUT"
assert "B8: no git diff runs through an unresolved symlink (the gen's .basecommit is never reached)" \
    bash -c '! grep "^git" "$1" | grep -q "diff"' _ "$CALLS_FILE"

# ─────────────────────────────────────────────────────────────────────────────
# Block F — invocation fingerprint guard (S1) against the gen's build-config stamp
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block F: invocation fingerprint guard (S1) ---"

# Fixture: a base whose stamp records a specific invocation fingerprint; its
# .warm-base-meta is a decoy, as in Block B.
F_BASE_PARENT="$(_make_base F RUSTFLAGS= INVOCATION=my-invocation-fingerprint)"
F_BASE="$F_BASE_PARENT/target"
mkdir -p "$F_BASE"
printf '%s\n' RUSTFLAGS= INVOCATION=decoy-meta-invocation > "$F_BASE_PARENT/.warm-base-meta"

# F1: invocation mismatch → non-zero exit
F_LANE1="$(make_isolated_lane F-lane1)"
reset_calls
RUSTFLAGS="" REIFY_WARM_LANE_INVOCATION="wrong-invocation" \
    run_helper "$F_BASE" "$F_LANE1" --fresh-checkout
assert "F1: invocation mismatch exits non-zero" test "$RC" -ne 0

# F2: stderr names the mismatch with BOTH fingerprints: the env's and the stamp's
assert "F2: stderr names invocation, wrong-invocation and my-invocation-fingerprint" \
    bash -c 'printf "%s\n" "$1" | grep -i "invocation" | grep -F "wrong-invocation" | grep -qF "my-invocation-fingerprint"' _ "$ERR_OUT"

# F3: STDOUT is EMPTY on mismatch (fail-closed)
assert "F3: STDOUT is EMPTY on invocation mismatch" \
    bash -c '[ -z "$1" ]' _ "$OUT"

# F4: cp NEVER invoked (guard fires before clone)
assert "F4: cp NEVER invoked on invocation mismatch" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

# F5: invocation matching the stamp → guard passes → cp IS called
F_LANE2="$(make_isolated_lane F-lane2)"
reset_calls
RUSTFLAGS="" REIFY_WARM_LANE_INVOCATION="my-invocation-fingerprint" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$F_BASE" "$F_LANE2" --fresh-checkout
assert "F5: invocation matching the stamp passes guard → cp invoked" \
    bash -c 'grep -q "^cp" "$1"' _ "$CALLS_FILE"

# F6: no build-config stamp → REFUSED even under an empty invocation: the old
# '' default is gone
F_BASE2_PARENT="$(_make_base F2 --no-stamp)"
F_BASE2="$F_BASE2_PARENT/target"
F_LANE3="$(make_isolated_lane F-lane3)"
mkdir -p "$F_BASE2"
reset_calls
RUSTFLAGS="" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$F_BASE2" "$F_LANE3" --fresh-checkout
assert "F6: no stamp + empty invocation is refused (no '' default)" test "$RC" -ne 0
assert "F6: cp NEVER invoked without a stamp" bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
assert "F6: stderr says 'no build-config stamp'" \
    bash -c 'printf "%s\n" "$1" | grep -qF "no build-config stamp"' _ "$ERR_OUT"

# ─────────────────────────────────────────────────────────────────────────────
# Block GF — bounded grandfather of a pre-stamp base (task 9317 migration)
#
# A concrete <base>.gen.<digits> with no build-config stamp, beside BOTH legacy
# base-level files <base>.rustflags and <base>.invocation that a pre-stamp
# refresh-warm-base.sh wrote, takes its build config from them with a [warn].
# Nothing else is grandfathered: one legacy file alone, a non-gen base, or a gen
# that HAS a stamp all keep the fail-closed stamp rules of Blocks B/F. The
# bound closes itself once refresh removes the legacy files after its swap.
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block GF: bounded grandfather of a pre-stamp base ---"

# _gf_case <tag>: a fresh base parent with an unstamped gen dir. Sets GF_P and GF_GEN.
_gf_case() {
    GF_P="$(_make_base "$1" --no-stamp)"
    GF_GEN="$GF_P/target.gen.7"
    mkdir -p "$GF_GEN"
}

# GF1: both legacy files, matching RUSTFLAGS → proceeds, with a [warn] naming them
_gf_case GF1
printf '%s' "-C legacy" > "$GF_P/target.rustflags"
printf '%s' "" > "$GF_P/target.invocation"
GF_LANE1="$(make_isolated_lane GF-lane1)"
reset_calls
RUSTFLAGS="-C legacy" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$GF_GEN" "$GF_LANE1" --fresh-checkout
assert "GF1: an unstamped gen with both legacy files and matching RUSTFLAGS passes the guards → cp invoked" \
    bash -c 'grep -q "^cp" "$1"' _ "$CALLS_FILE"
assert "GF1: a [warn] line names $GF_P/target.rustflags and says the gen has no build-config stamp" \
    bash -c 'printf "%s\n" "$1" | grep -F "[warn]" | grep -F "no build-config stamp" | grep -qF "$2"' \
        _ "$ERR_OUT" "$GF_P/target.rustflags"

# GF2: the same fixture under other RUSTFLAGS → refused, naming both values
GF_LANE2="$(make_isolated_lane GF-lane2)"
reset_calls
RUSTFLAGS="-C other" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$GF_GEN" "$GF_LANE2" --fresh-checkout
assert "GF2: grandfathered RUSTFLAGS mismatch exits non-zero" test "$RC" -ne 0
assert "GF2: cp NEVER invoked on a grandfathered mismatch" bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
assert "GF2: stderr names both '-C legacy' and '-C other'" \
    bash -c 'printf "%s\n" "$1" | grep -F "RUSTFLAGS" | grep -F -- "-C legacy" | grep -qF -- "-C other"' _ "$ERR_OUT"

# GF3: only the legacy .rustflags (no .invocation) → no grandfather: refused
_gf_case GF3
printf '%s' "-C legacy" > "$GF_P/target.rustflags"
GF_LANE3="$(make_isolated_lane GF-lane3)"
reset_calls
RUSTFLAGS="-C legacy" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$GF_GEN" "$GF_LANE3" --fresh-checkout
assert "GF3: one legacy file alone is not grandfathered → exits non-zero" test "$RC" -ne 0
assert "GF3: cp NEVER invoked" bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
assert "GF3: stderr says 'no build-config stamp'" \
    bash -c 'printf "%s\n" "$1" | grep -qF "no build-config stamp"' _ "$ERR_OUT"

# GF4: legacy files beside a NON-gen base (a real <base> dir, not .gen.<digits>) → refused
_gf_case GF4
mkdir -p "$GF_P/target"
printf '%s' "-C legacy" > "$GF_P/target.rustflags"
printf '%s' "" > "$GF_P/target.invocation"
GF_LANE4="$(make_isolated_lane GF-lane4)"
reset_calls
RUSTFLAGS="-C legacy" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$GF_P/target" "$GF_LANE4" --fresh-checkout
assert "GF4: the grandfather applies only to a concrete .gen.<digits> → a real-dir base exits non-zero" \
    test "$RC" -ne 0
assert "GF4: cp NEVER invoked" bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
assert "GF4: stderr says 'no build-config stamp'" \
    bash -c 'printf "%s\n" "$1" | grep -qF "no build-config stamp"' _ "$ERR_OUT"

# GF5: a gen WITH a stamp ignores the legacy files
_gf_case GF5
_write_build_config_stamp "$GF_GEN" "RUSTFLAGS=stamped" "INVOCATION="
printf '%s' "-C legacy" > "$GF_P/target.rustflags"
printf '%s' "" > "$GF_P/target.invocation"
GF_LANE5="$(make_isolated_lane GF-lane5)"
reset_calls
RUSTFLAGS="stamped" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$GF_GEN" "$GF_LANE5" --fresh-checkout
assert "GF5: a stamped gen passes under the stamp's RUSTFLAGS → cp invoked" \
    bash -c 'grep -q "^cp" "$1"' _ "$CALLS_FILE"
GF_LANE6="$(make_isolated_lane GF-lane6)"
reset_calls
RUSTFLAGS="-C legacy" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
    run_helper "$GF_GEN" "$GF_LANE6" --fresh-checkout
assert "GF5: ... and refuses the legacy file's RUSTFLAGS" test "$RC" -ne 0
assert "GF5: cp NEVER invoked under the legacy RUSTFLAGS" bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

# GF6: both legacy files exist but .rustflags cannot be read → refused, never
# grandfathered against ''. The seed calls _legacy_build_config under `if !`,
# which turns errexit off inside it, so only the function's own `|| return 1`
# on each read stops a failed cat from accepting the empty value. The env
# RUSTFLAGS is '' here on purpose: that is the value a fail-open read would
# record, so a regression would MATCH and invoke cp. Mode 000 is no barrier for
# root, so the case is skipped there; the mode is restored before any assert so
# an aborting assert cannot leave the EXIT trap an unreadable file.
if [ "$(id -u)" -ne 0 ]; then
    _gf_case GF6
    printf '%s' "-C legacy" > "$GF_P/target.rustflags"
    printf '%s' "" > "$GF_P/target.invocation"
    chmod 000 "$GF_P/target.rustflags"
    GF6_WAS_UNREADABLE=""
    if [ -f "$GF_P/target.rustflags" ] && [ ! -r "$GF_P/target.rustflags" ]; then GF6_WAS_UNREADABLE=1; fi
    GF_LANE7="$(make_isolated_lane GF-lane7)"
    reset_calls
    RUSTFLAGS="" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=1 \
        run_helper "$GF_GEN" "$GF_LANE7" --fresh-checkout
    chmod 0644 "$GF_P/target.rustflags" || true
    assert "GF6: NON-VACUITY — the legacy .rustflags existed and was unreadable during the seed" \
        test -n "$GF6_WAS_UNREADABLE"
    assert "GF6: an unreadable legacy .rustflags is not grandfathered → exits non-zero" test "$RC" -ne 0
    assert "GF6: cp NEVER invoked when a legacy read fails" bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"
    # The refusal's own wording, not just "no build-config stamp": the
    # grandfather's [warn] also opens "no build-config stamp for <gen>", so the
    # bare phrase would pass on a fail-open regression too (measured).
    assert "GF6: stderr carries the refusal 'no build-config stamp: <gen>.buildconfig is absent'" \
        bash -c 'printf "%s\n" "$1" | grep -qF "no build-config stamp: $2.buildconfig is absent"' \
            _ "$ERR_OUT" "$GF_GEN"
    assert "GF6: no grandfather [warn] is printed for a failed read" \
        bash -c '! printf "%s\n" "$1" | grep -F "[warn]" | grep -qF "migration grandfather"' _ "$ERR_OUT"
else
    echo "  SKIP: GF6 (running as root — mode 000 does not make a file unreadable)"
fi

# ─────────────────────────────────────────────────────────────────────────────
# Block O — base-absent vs reflink-unsupported discrimination (task 4989,
# esc-triaged 2026-07-03)
#
# The 2026-07-03 outage's real failure was a MISSING CoW base (absent dir /
# removed-or-dangling base symlink) misdiagnosed as a reflink-capability fault
# because the clone block printed the same "does not support reflinks" message
# for ANY non-zero cp exit. A missing base must instead fail fast, before cp is
# ever invoked, with a distinct exit code (76) and an accurate message — while a
# base that IS present but whose cp genuinely fails a reflink check must still
# hit the original "does not support reflinks" message + exit 1 (Block C's
# C4, in test_seed_warm_lane_reseed.sh).
# ─────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block O: base-absent vs reflink-unsupported discrimination (task 4989) ---"

# ── O1-O5: base target dir ABSENT (never created) ────────────────────────────
O_BASE_PARENT="$(_make_base O)"
O_BASE="$O_BASE_PARENT/target"     # NEVER created — absent base
O_LANE="$(make_isolated_lane O-lane)"

reset_calls
RUSTFLAGS="" REIFY_WARM_LANE_INVOCATION="" \
    run_helper "$O_BASE" "$O_LANE" --fresh-checkout

assert "O1: base-absent exits 76 (distinct code)" test "$RC" -eq 76
assert "EXC-c: base-absent exits BASE_ABSENT ($(_exc_code BASE_ABSENT))" \
    test "$RC" -eq "$(_exc_code BASE_ABSENT)"
assert "O2a: base-absent: stderr says base is missing" \
    bash -c 'printf "%s\n" "$1" | grep -qi "base is missing"' _ "$ERR_OUT"
assert "O2b: base-absent: stderr says NOT a reflink-capability fault" \
    bash -c 'printf "%s\n" "$1" | grep -qi "NOT a reflink-capability fault"' _ "$ERR_OUT"
assert "O3: base-absent: stderr does NOT contain the reflink-unsupported message" \
    bash -c '! printf "%s\n" "$1" | grep -qi "does not support reflinks"' _ "$ERR_OUT"
assert "O4: base-absent: STDOUT is EMPTY (fail-closed)" \
    bash -c '[ -z "$1" ]' _ "$OUT"
assert "O5: base-absent: cp NEVER invoked (guard fires before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

# ── O6: base target dir is a BROKEN/DANGLING SYMLINK (removed-base scenario) ──
O_BASE2_PARENT="$(_make_base O2)"
O_BASE2="$O_BASE2_PARENT/target"
O_LANE2="$(make_isolated_lane O-lane2)"
ln -s /nonexistent/xyz "$O_BASE2"

reset_calls
RUSTFLAGS="" REIFY_WARM_LANE_INVOCATION="" \
    run_helper "$O_BASE2" "$O_LANE2" --fresh-checkout
assert "O6: broken-symlink base exits 76 (same discrimination as absent dir)" \
    test "$RC" -eq 76

# ── O7: discrimination lock — base PRESENT + genuine reflink failure → exit 1 (NOT 76) ──
# Mirrors Block C's C4 (test_seed_warm_lane_reseed.sh). Pins that a base which EXISTS but whose cp genuinely
# fails the reflink capability check still yields the ORIGINAL "does not
# support reflinks" message + exit 1 — the new guard must not shadow this path.
O_BASE3_PARENT="$(_make_base O3)"
O_BASE3="$O_BASE3_PARENT/target"
O_LANE3="$(make_isolated_lane O-lane3)"
mkdir -p "$O_BASE3"     # base PRESENT this time

reset_calls
RUSTFLAGS="" REIFY_WARM_LANE_INVOCATION="" REIFY_TEST_REFLINK_OK=0 \
    run_helper "$O_BASE3" "$O_LANE3" --fresh-checkout
assert "O7a: base-present + reflink-fail: exits 1 (not 76 — discrimination lock)" \
    test "$RC" -eq 1
assert "O7b: base-present + reflink-fail: RC is NOT 76" \
    test "$RC" -ne 76
assert "O7c: base-present + reflink-fail: stderr still names reflink failure (path unchanged)" \
    bash -c 'printf "%s\n" "$1" | grep -qiE "reflink|Operation not supported"' _ "$ERR_OUT"

# ── O8-O12: full-teardown ordering lock (base parent + sidecar BOTH absent,
# non-empty env RUSTFLAGS/invocation) ────────────────────────────────────────
# The base-absent guard MUST run before the sidecar read / RUSTFLAGS / invocation
# guards. If it ran after, a fully-torn-down base parent (sidecar gone too, not
# just the target dir) would make _sidecar_read default both recorded values to
# "" — and under a typical NON-EMPTY env RUSTFLAGS/invocation, the RUSTFLAGS (or
# invocation) guard would fire first with a misleading mismatch message instead
# of the true "base is missing" cause, exactly the wrong signal for DF's
# BASE_ABSENT discriminant.
O_GONE_ROOT="$(mktemp -d /tmp/test-seed-O-gone-XXXXXX)"
O_GONE_PARENT="$O_GONE_ROOT/base-parent-never-created"    # parent (+ sidecar) never created
O_GONE_BASE="$O_GONE_PARENT/target"                        # never created
O_GONE_LANE="$(make_isolated_lane O-gone-lane)"
_TMPDIRS+=("$O_GONE_ROOT")
# Deliberately no build-config stamp anywhere — simulates the base's entire
# parent directory having been torn down, not just the target dir.

reset_calls
RUSTFLAGS="-C target-cpu=native" REIFY_WARM_LANE_INVOCATION="some-fingerprint" \
    run_helper "$O_GONE_BASE" "$O_GONE_LANE" --fresh-checkout

assert "O8: full-teardown + non-empty env RUSTFLAGS/invocation still exits 76 (not 1)" \
    test "$RC" -eq 76
assert "O9: full-teardown: stderr says base is missing" \
    bash -c 'printf "%s\n" "$1" | grep -qi "base is missing"' _ "$ERR_OUT"
assert "O10: full-teardown: stderr does NOT contain the RUSTFLAGS-mismatch message" \
    bash -c '! printf "%s\n" "$1" | grep -qi "RUSTFLAGS mismatch"' _ "$ERR_OUT"
assert "O11: full-teardown: stderr does NOT contain the Invocation-mismatch message" \
    bash -c '! printf "%s\n" "$1" | grep -qi "Invocation mismatch"' _ "$ERR_OUT"
assert "O12: full-teardown: cp NEVER invoked (guard fires before clone)" \
    bash -c '! grep -q "^cp" "$1"' _ "$CALLS_FILE"

test_summary
