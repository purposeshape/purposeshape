#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_run_all_content_skip.sh — gate test for the merge-tier
# content-addressed per-member SKIP engine (task 5273, merge-gate-riders PRD §4
# rider γ). The engine lives in tests/infra/run_all_content_skip_lib.sh since
# task 8689 (whose own unit test is test_run_all_content_skip_lib.py); this
# suite still drives it end to end through tests/infra/run_all.sh.
#
# The skip engine drops a drift-guard pool member from the merge-tier run
# when its tracked-file closure is byte-identical (git tree compare) to its
# green sha (the HEAD of its last passing execution, a merge candidate), so
# an unchanged member is not re-run every merge. A member is mapped by its run-all-skip-closures.manifest row; its
# closure is computed by tests/infra/skip_closures_guard.py (task 12224).
# Ships PRODUCTION-INERT:
# active ONLY when REIFY_RUN_ALL_CONTENT_SKIP=1 AND the inbound role is
# `merge` AND a state path resolves (an explicit REIFY_RUN_ALL_SKIP_STATE or
# REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1; run-all-ledger-paths-lib.sh). Every
# fixture here constructs its own hermetic git repo + closures manifest + state
# ledger and drives run_all.sh with those three keys set; no fixture ever
# touches real repo state.
#
# All ENGINE facets (SKIP/RUN decision lines, backstop, fail-open storm-escape,
# inert gating, state-ledger update) live in this one file — one `pool` row in
# run-all-classification.manifest, shared fixture builders, mirroring how
# test_run_all.sh houses many sub-cases. What a computed closure contains, and
# the closures manifest's lint, are a separate subject: they live in
# tests/infra/test_run_all_skip_closures.sh over skip_closures_guard.py.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
RUN_ALL="$SCRIPT_DIR/run_all.sh"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"
# classification_stamp_bucket: stamps each fixture member's bucket pragma.
# shellcheck source=tests/infra/run-all-classification-lib.sh
source "$SCRIPT_DIR/run-all-classification-lib.sh"

_TMPDIRS=()
cleanup() { for d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$d"; done; }
trap cleanup EXIT

echo "=== run_all.sh content-addressed skip engine tests (task 5273) ==="

# ---------------------------------------------------------------------------
# Shared fixture helpers.
# ---------------------------------------------------------------------------

# out_has HAYSTACK NEEDLE / out_lacks HAYSTACK NEEDLE — fork-free bash-native
# substring predicates (mirrors test_run_all.sh's `[[ == *substr* ]]` idiom;
# avoids the grep-under-load flakiness documented at test_run_all.sh:90-98).
out_has()   { [[ "$1" == *"$2"* ]]; }
out_lacks() { [[ "$1" != *"$2"* ]]; }

# git_init_fixture DIR — hermetic throwaway git repo (isolated identity, no
# GPG/hooks). The fixture dir is its own toplevel, so the skip engine's
# `git -C "$INFRA_DIR" rev-parse --show-toplevel` resolves to DIR and its
# repo-relative pathspecs match the files placed at DIR root.
git_init_fixture() {
    local dir="$1"
    git -C "$dir" init -q
    git -C "$dir" config user.email "test@test.com"
    git -C "$dir" config user.name "Test"
    git -C "$dir" config commit.gpgsign false
    git -C "$dir" config core.hooksPath /dev/null
}

# mk_member DIR NAME [RC] — write an executable mock member that exits RC
# (default 0), stamped host-exclusive: run_all.sh runs it in the serial phase
# and never retries it. The runners below unset REIFY_RUN_ALL_EXCLUDE_HOST_INFRA
# so an ambient verify_env value cannot drop it.
mk_member() {
    local dir="$1" name="$2" rc="${3:-0}"
    printf '#!/usr/bin/env bash\nexit %s\n' "$rc" > "$dir/$name"
    chmod +x "$dir/$name"
    classification_stamp_bucket host-exclusive "$dir/$name"
}

# run_skip STATE CLOSURES DIR [ROLE] — invoke run_all.sh on fixture DIR with
# the content-skip engine keyed active (ROLE default `merge`). Captures
# combined stdout+stderr into the global RUN_OUT and the exit code into
# RUN_RC. Extra `KEY=VALUE` env-prefix tokens may be passed via the global
# RUN_SKIP_ENV array (e.g. backstop-threshold overrides). STATE alone names the
# state path: an ambient REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT (verify_env ships
# it, task 11421) is cleared unless RUN_SKIP_ENV sets it again.
run_skip() {
    local state="$1" closures="$2" dir="$3" role="${4:-merge}"
    RUN_RC=0
    # Route through `env` so RUN_SKIP_ENV tokens (which arrive via array
    # expansion) are applied as assignments — a `KEY=VAL` word produced by
    # expansion is NOT re-recognized as a shell assignment and would otherwise
    # become the command word.
    RUN_OUT="$(
        env -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
            DF_VERIFY_ROLE="$role" \
            REIFY_RUN_ALL_CONTENT_SKIP=1 \
            REIFY_RUN_ALL_SKIP_STATE="$state" \
            RUN_ALL_SKIP_CLOSURES_MANIFEST="$closures" \
            REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT= \
            "${RUN_SKIP_ENV[@]+${RUN_SKIP_ENV[@]}}" \
            bash "$RUN_ALL" "$dir" 2>&1
    )" || RUN_RC=$?
}
RUN_OUT=""
RUN_RC=0
RUN_SKIP_ENV=()

# ===========================================================================
# Section 1 (step-1): SKIP (content-clean) happy path.
#   A mapped member whose closure is byte-identical between its green sha and
#   HEAD (green_sha == HEAD, clean worktree) must be SKIPPED: a
#   `SKIP (content-clean): <m> green=<sha>` line and NO `--- Running: <m> ---`.
#   RED until the skip engine (step-2) exists.
# ===========================================================================
echo ""
echo "--- Section 1 (step-1): SKIP (content-clean) happy path ---"

S1_DIR="$(mktemp -d)"; _TMPDIRS+=("$S1_DIR")
git_init_fixture "$S1_DIR"
mk_member "$S1_DIR" test_alpha.sh 0
printf 'alpha closure payload\n' > "$S1_DIR/alpha_dep.txt"
git -C "$S1_DIR" add -A
git -C "$S1_DIR" commit -q -m "base"
S1_GREEN="$(git -C "$S1_DIR" rev-parse HEAD)"

# Fixture closures manifest + state ledger live OUTSIDE any declared closure
# (underscore-prefixed, never test_*.sh, created post-commit) so they can
# never be mistaken for a member or a closure-path delta.
S1_CLOSURES="$S1_DIR/_meta_closures.manifest"
printf 'test_alpha.sh alpha_dep.txt\n' > "$S1_CLOSURES"
S1_STATE="$S1_DIR/_meta_state.ledger"
S1_NOW="$(date +%s)"
{
    printf '__MERGES__ 3\n'
    printf 'test_alpha.sh %s %s 3\n' "$S1_GREEN" "$S1_NOW"
} > "$S1_STATE"

run_skip "$S1_STATE" "$S1_CLOSURES" "$S1_DIR"

assert "S1: emits SKIP (content-clean) for the byte-identical mapped member" \
    out_has "$RUN_OUT" "SKIP (content-clean): test_alpha.sh green=$S1_GREEN"

assert "S1: skipped member is NOT executed (no '--- Running: test_alpha.sh ---')" \
    out_lacks "$RUN_OUT" "--- Running: test_alpha.sh ---"

assert "S1: suite still exits 0 when the only member is skipped" \
    test "$RUN_RC" -eq 0

# ===========================================================================
# Section 2 (step-3): RUN (delta) — content changed, member must run.
#   A mapped member whose closure changed between green and the run must RUN,
#   with a `RUN (delta): <m> touched=<path>` line and a `--- Running: <m> ---`.
#   RED until step-4: step-2 keeps a non-clean member in the list (so it is
#   already EXECUTED) but emits no RUN decision line yet.
# ===========================================================================

# -- 2a: committed delta (green sha < HEAD; a declared closure file changed) --
echo ""
echo "--- Section 2a (step-3): RUN (delta), committed change to a closure file ---"

S2A_DIR="$(mktemp -d)"; _TMPDIRS+=("$S2A_DIR")
git_init_fixture "$S2A_DIR"
mk_member "$S2A_DIR" test_alpha.sh 0
printf 'v1\n' > "$S2A_DIR/alpha_dep.txt"
git -C "$S2A_DIR" add -A
git -C "$S2A_DIR" commit -q -m "base"
S2A_GREEN="$(git -C "$S2A_DIR" rev-parse HEAD)"
printf 'v2 (changed)\n' > "$S2A_DIR/alpha_dep.txt"
git -C "$S2A_DIR" add -A
git -C "$S2A_DIR" commit -q -m "touch closure"
S2A_CLOSURES="$S2A_DIR/_meta_closures.manifest"
printf 'test_alpha.sh alpha_dep.txt\n' > "$S2A_CLOSURES"
S2A_STATE="$S2A_DIR/_meta_state.ledger"
{ printf '__MERGES__ 2\n'; printf 'test_alpha.sh %s %s 2\n' "$S2A_GREEN" "$(date +%s)"; } > "$S2A_STATE"

run_skip "$S2A_STATE" "$S2A_CLOSURES" "$S2A_DIR"

assert "S2a: emits RUN (delta) for the committed closure change" \
    out_has "$RUN_OUT" "RUN (delta): test_alpha.sh"
assert "S2a: RUN (delta) names the touched closure path" \
    out_has "$RUN_OUT" "touched=alpha_dep.txt"
assert "S2a: the delta member IS executed" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"

# -- 2b: worktree-dirty delta (green..HEAD clean, uncommitted closure edit) ---
echo ""
echo "--- Section 2b (step-3): RUN (delta), uncommitted (worktree) change to a closure file ---"

S2B_DIR="$(mktemp -d)"; _TMPDIRS+=("$S2B_DIR")
git_init_fixture "$S2B_DIR"
mk_member "$S2B_DIR" test_alpha.sh 0
printf 'v1\n' > "$S2B_DIR/alpha_dep.txt"
git -C "$S2B_DIR" add -A
git -C "$S2B_DIR" commit -q -m "base"
S2B_GREEN="$(git -C "$S2B_DIR" rev-parse HEAD)"   # green == HEAD (committed-clean)
printf 'dirty (uncommitted)\n' >> "$S2B_DIR/alpha_dep.txt"   # leave uncommitted
S2B_CLOSURES="$S2B_DIR/_meta_closures.manifest"
printf 'test_alpha.sh alpha_dep.txt\n' > "$S2B_CLOSURES"
S2B_STATE="$S2B_DIR/_meta_state.ledger"
{ printf '__MERGES__ 2\n'; printf 'test_alpha.sh %s %s 2\n' "$S2B_GREEN" "$(date +%s)"; } > "$S2B_STATE"

run_skip "$S2B_STATE" "$S2B_CLOSURES" "$S2B_DIR"

assert "S2b: emits RUN (delta) for the uncommitted (worktree) closure change" \
    out_has "$RUN_OUT" "RUN (delta): test_alpha.sh"
assert "S2b: the worktree-dirty member IS executed (not skipped)" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"

# -- 2c: own-file change (implicit closure member) always runs (contract K3) --
echo ""
echo "--- Section 2c (step-3): RUN (delta), the member's own file changed ---"

S2C_DIR="$(mktemp -d)"; _TMPDIRS+=("$S2C_DIR")
git_init_fixture "$S2C_DIR"
printf '#!/usr/bin/env bash\nexit 0\n' > "$S2C_DIR/test_alpha.sh"
chmod +x "$S2C_DIR/test_alpha.sh"
classification_stamp_bucket host-exclusive "$S2C_DIR/test_alpha.sh"
printf 'stable\n' > "$S2C_DIR/alpha_dep.txt"
git -C "$S2C_DIR" add -A
git -C "$S2C_DIR" commit -q -m "base"
S2C_GREEN="$(git -C "$S2C_DIR" rev-parse HEAD)"
# change ONLY the member's own file (declared closure alpha_dep.txt untouched);
# the own file is an IMPLICIT closure member, so this must still force a run.
printf '#!/usr/bin/env bash\n# revised body\nexit 0\n' > "$S2C_DIR/test_alpha.sh"
classification_stamp_bucket host-exclusive "$S2C_DIR/test_alpha.sh"
git -C "$S2C_DIR" add -A
git -C "$S2C_DIR" commit -q -m "touch own file"
S2C_CLOSURES="$S2C_DIR/_meta_closures.manifest"
printf 'test_alpha.sh alpha_dep.txt\n' > "$S2C_CLOSURES"
S2C_STATE="$S2C_DIR/_meta_state.ledger"
{ printf '__MERGES__ 2\n'; printf 'test_alpha.sh %s %s 2\n' "$S2C_GREEN" "$(date +%s)"; } > "$S2C_STATE"

run_skip "$S2C_STATE" "$S2C_CLOSURES" "$S2C_DIR"

assert "S2c: own-file change emits RUN (delta) (own file is an implicit closure member)" \
    out_has "$RUN_OUT" "RUN (delta): test_alpha.sh"
assert "S2c: RUN (delta) names the touched own file" \
    out_has "$RUN_OUT" "touched=test_alpha.sh"
assert "S2c: the own-file-changed member IS executed" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"

# ===========================================================================
# Section 3 (step-5): RUN (unmapped) and RUN (no-baseline).
#   Every discovered member gets a per-member decision line when the engine is
#   active (no silent caps): a member with no closure row ⇒ RUN (unmapped); a
#   mapped member with no state baseline ⇒ a RUN line (cannot prove
#   content-clean without a green). Both still execute. RED until step-6.
# ===========================================================================

# -- 3a: unmapped member (no closure row) always runs, even on a clean tree ---
echo ""
echo "--- Section 3a (step-5): RUN (unmapped), member has no closure row ---"

S3A_DIR="$(mktemp -d)"; _TMPDIRS+=("$S3A_DIR")
git_init_fixture "$S3A_DIR"
mk_member "$S3A_DIR" test_gamma.sh 0
git -C "$S3A_DIR" add -A
git -C "$S3A_DIR" commit -q -m "base"
# Closures manifest exists but declares only an unrelated member, so
# test_gamma.sh is UNMAPPED (fail-open ⇒ must run, never skip).
S3A_CLOSURES="$S3A_DIR/_meta_closures.manifest"
printf '# fixture closures\ntest_delta.sh some_dep.txt\n' > "$S3A_CLOSURES"
S3A_STATE="$S3A_DIR/_meta_state.ledger"
printf '__MERGES__ 4\n' > "$S3A_STATE"

run_skip "$S3A_STATE" "$S3A_CLOSURES" "$S3A_DIR"

assert "S3a: emits RUN (unmapped) for the member with no closure row" \
    out_has "$RUN_OUT" "RUN (unmapped): test_gamma.sh"
assert "S3a: the unmapped member IS executed" \
    out_has "$RUN_OUT" "--- Running: test_gamma.sh ---"

# -- 3b: mapped member with no state baseline runs (cannot prove clean) -------
echo ""
echo "--- Section 3b (step-5): RUN (no-baseline), mapped member absent from the ledger ---"

S3B_DIR="$(mktemp -d)"; _TMPDIRS+=("$S3B_DIR")
git_init_fixture "$S3B_DIR"
mk_member "$S3B_DIR" test_alpha.sh 0
printf 'stable\n' > "$S3B_DIR/alpha_dep.txt"
git -C "$S3B_DIR" add -A
git -C "$S3B_DIR" commit -q -m "base"
S3B_CLOSURES="$S3B_DIR/_meta_closures.manifest"
printf 'test_alpha.sh alpha_dep.txt\n' > "$S3B_CLOSURES"
# State has the global counter but NO entry for test_alpha ⇒ no green baseline.
S3B_STATE="$S3B_DIR/_meta_state.ledger"
printf '__MERGES__ 4\n' > "$S3B_STATE"

run_skip "$S3B_STATE" "$S3B_CLOSURES" "$S3B_DIR"

assert "S3b: emits RUN (no-baseline) for the mapped member absent from the ledger" \
    out_has "$RUN_OUT" "RUN (no-baseline): test_alpha.sh"
assert "S3b: the no-baseline member IS executed" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"

# ===========================================================================
# Section 4 (step-7): RUN (backstop-due) — an otherwise-clean member is forced
#   to run at least once per MAX_AGE_HOURS / MAX_MERGES. Fixtures are clean
#   (green == HEAD) so ONLY the backstop can trigger the run; premises are
#   deterministic (fixed old epoch / fixed counter delta / tiny knob) — no
#   wall-clock flakiness. RED until step-8 (clean tree currently ⇒ SKIP).
# ===========================================================================

# make_clean_backstop_fixture VARPREFIX — a clean mapped-member fixture
# (green == HEAD). Sets <VARPREFIX>_DIR / _GREEN / _CLOSURES / _STATE; the
# caller writes the state ledger to encode the specific staleness under test.
make_clean_backstop_fixture() {
    local _pfx="$1" _dir
    _dir="$(mktemp -d)"; _TMPDIRS+=("$_dir")
    git_init_fixture "$_dir"
    mk_member "$_dir" test_alpha.sh 0
    printf 'stable\n' > "$_dir/alpha_dep.txt"
    git -C "$_dir" add -A
    git -C "$_dir" commit -q -m "base"
    printf -v "${_pfx}_DIR" '%s' "$_dir"
    printf -v "${_pfx}_GREEN" '%s' "$(git -C "$_dir" rev-parse HEAD)"
    printf -v "${_pfx}_CLOSURES" '%s' "$_dir/_meta_closures.manifest"
    printf -v "${_pfx}_STATE" '%s' "$_dir/_meta_state.ledger"
    printf 'test_alpha.sh alpha_dep.txt\n' > "$_dir/_meta_closures.manifest"
}

# -- 4a: age backstop (last_executed_at far in the past) ----------------------
echo ""
echo "--- Section 4a (step-7): RUN (backstop-due), age exceeds MAX_AGE_HOURS ---"

make_clean_backstop_fixture S4A
# last_executed_at = 1000 (epoch ~1970) ⇒ age >> 24h; merges_since = 0.
{ printf '__MERGES__ 5\n'; printf 'test_alpha.sh %s 1000 5\n' "$S4A_GREEN"; } > "$S4A_STATE"

run_skip "$S4A_STATE" "$S4A_CLOSURES" "$S4A_DIR"

assert "S4a: emits RUN (backstop-due) when last exec is older than MAX_AGE_HOURS" \
    out_has "$RUN_OUT" "RUN (backstop-due): test_alpha.sh"
assert "S4a: the age-backstop member IS executed (not skipped)" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"

# -- 4b: merges backstop (merge-counter delta >= MAX_MERGES) ------------------
echo ""
echo "--- Section 4b (step-7): RUN (backstop-due), merges since last exec >= MAX_MERGES ---"

make_clean_backstop_fixture S4B
# Fresh timestamp (no age backstop) but merges_since = 30 - 2 = 28 >= 25.
{ printf '__MERGES__ 30\n'; printf 'test_alpha.sh %s %s 2\n' "$S4B_GREEN" "$(date +%s)"; } > "$S4B_STATE"

run_skip "$S4B_STATE" "$S4B_CLOSURES" "$S4B_DIR"

assert "S4b: emits RUN (backstop-due) when merges since last exec >= MAX_MERGES" \
    out_has "$RUN_OUT" "RUN (backstop-due): test_alpha.sh"
assert "S4b: the merges-backstop member IS executed (not skipped)" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"

# -- 4c: knob tunability (tiny MAX_AGE_HOURS forces backstop deterministically) --
echo ""
echo "--- Section 4c (step-7): RUN (backstop-due) forced via REIFY_RUN_ALL_SKIP_MAX_AGE_HOURS=0 ---"

make_clean_backstop_fixture S4C
# Fresh state that would SKIP under defaults; MAX_AGE_HOURS=0 ⇒ age(>=0)>=0.
{ printf '__MERGES__ 3\n'; printf 'test_alpha.sh %s %s 3\n' "$S4C_GREEN" "$(date +%s)"; } > "$S4C_STATE"

RUN_SKIP_ENV=(REIFY_RUN_ALL_SKIP_MAX_AGE_HOURS=0)
run_skip "$S4C_STATE" "$S4C_CLOSURES" "$S4C_DIR"
RUN_SKIP_ENV=()

assert "S4c: MAX_AGE_HOURS=0 forces RUN (backstop-due) on an otherwise-clean member" \
    out_has "$RUN_OUT" "RUN (backstop-due): test_alpha.sh"
assert "S4c: the knob-forced backstop member IS executed" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"

# ===========================================================================
# Section 5 (step-9): fail-open storm-escape + strict inert gating.
#   ACTIVE engine (all three keys set) + a missing OR corrupt state file ⇒
#   exactly ONE loud line + the FULL pool runs (no per-member decision lines,
#   no skips) — the flaky-ledger amnesia lesson: degrade LOUDLY, never silently
#   skip on unknown state. INERT engine (any one key missing) ⇒ strictly SILENT
#   full run (no decision lines, no loud line) even on a fixture that WOULD skip
#   under the active engine, proving each gate key is load-bearing (the two-key
#   + state-path guarantee). RED until step-10: _RA_SKIP_STATE_MISSING /
#   _RA_SKIP_STATE_BAD are computed by _ra_skip_read_state but not yet acted on,
#   so a missing state currently emits per-member RUN lines and a corrupt state
#   still SKIPs its valid entry.
# ===========================================================================

# count_substr HAYSTACK NEEDLE — number of lines of HAYSTACK containing the
# fixed string NEEDLE (fork-once; only used for the "exactly ONE loud line"
# cardinality check, which the bash-native substring predicates cannot count).
count_substr() {
    local _n
    _n="$(printf '%s\n' "$1" | grep -Fc -- "$2")" || _n=0
    printf '%s' "$_n"
}

# run_noflag STATE CLOSURES DIR — invoke run_all.sh with role=merge + a state
# path + a closures manifest but WITHOUT REIFY_RUN_ALL_CONTENT_SKIP (the
# feature flag unset). Proves the flag key is load-bearing: an otherwise
# would-skip fixture must run silently.
run_noflag() {
    local state="$1" closures="$2" dir="$3"
    RUN_RC=0
    RUN_OUT="$(
        env -u REIFY_RUN_ALL_CONTENT_SKIP -u REIFY_RUN_ALL_EXCLUDE_HOST_INFRA \
            DF_VERIFY_ROLE=merge \
            REIFY_RUN_ALL_SKIP_STATE="$state" \
            RUN_ALL_SKIP_CLOSURES_MANIFEST="$closures" \
            bash "$RUN_ALL" "$dir" 2>&1
    )" || RUN_RC=$?
}

# -- 5a: engine ACTIVE, state file ABSENT ⇒ one loud line + full pool ----------
echo ""
echo "--- Section 5a (step-9): storm-escape, state file absent ---"

S5A_DIR="$(mktemp -d)"; _TMPDIRS+=("$S5A_DIR")
git_init_fixture "$S5A_DIR"
mk_member "$S5A_DIR" test_alpha.sh 0        # mapped
printf 'stable\n' > "$S5A_DIR/alpha_dep.txt"
mk_member "$S5A_DIR" test_gamma.sh 0        # unmapped
git -C "$S5A_DIR" add -A
git -C "$S5A_DIR" commit -q -m "base"
S5A_CLOSURES="$S5A_DIR/_meta_closures.manifest"
printf 'test_alpha.sh alpha_dep.txt\n' > "$S5A_CLOSURES"
# State path is SET (⇒ engine active) but the file is never written ⇒ absent.
S5A_STATE="$S5A_DIR/_meta_state.ledger"

run_skip "$S5A_STATE" "$S5A_CLOSURES" "$S5A_DIR"

S5A_LOUD="$(count_substr "$RUN_OUT" "content-skip: state")"
assert "S5a: emits EXACTLY ONE loud storm-escape line for the absent state file" \
    test "$S5A_LOUD" -eq 1
assert "S5a: the loud line names the full-pool fallback" \
    out_has "$RUN_OUT" "running full pool"
assert "S5a: the mapped member still executes (full pool)" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"
assert "S5a: the unmapped member still executes (full pool)" \
    out_has "$RUN_OUT" "--- Running: test_gamma.sh ---"
assert "S5a: nothing is skipped under storm-escape (no SKIP line)" \
    out_lacks "$RUN_OUT" "SKIP (content-clean)"
assert "S5a: no per-member RUN (unmapped) decision line under storm-escape" \
    out_lacks "$RUN_OUT" "RUN (unmapped)"
assert "S5a: no per-member RUN (no-baseline) decision line under storm-escape" \
    out_lacks "$RUN_OUT" "RUN (no-baseline)"

# -- 5b: engine ACTIVE, state file CORRUPT ⇒ one loud line + full pool ---------
echo ""
echo "--- Section 5b (step-9): storm-escape, state file corrupt ---"

make_clean_backstop_fixture S5B   # clean mapped test_alpha (would skip)
# A VALID entry that WOULD skip (green==HEAD, fresh, in-window) FOLLOWED by a
# garbage line ⇒ the whole ledger is unparseable ⇒ the storm-escape must
# suppress the otherwise-certain SKIP. Non-vacuity: WITHOUT the escape this run
# skips the valid entry.
{
    printf '__MERGES__ 3\n'
    printf 'test_alpha.sh %s %s 3\n' "$S5B_GREEN" "$(date +%s)"
    printf '!!!this is not a valid ledger line!!!\n'
} > "$S5B_STATE"

run_skip "$S5B_STATE" "$S5B_CLOSURES" "$S5B_DIR"

S5B_LOUD="$(count_substr "$RUN_OUT" "content-skip: state")"
assert "S5b: emits EXACTLY ONE loud storm-escape line for the corrupt state file" \
    test "$S5B_LOUD" -eq 1
assert "S5b: the loud line names the full-pool fallback" \
    out_has "$RUN_OUT" "running full pool"
assert "S5b: the mapped member still executes (full pool)" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"
assert "S5b: the valid entry is NOT skipped despite the corrupt ledger (non-vacuity)" \
    out_lacks "$RUN_OUT" "SKIP (content-clean)"

# -- 5c: strict inert gating — each missing key ⇒ SILENT full run -------------
# Non-vacuity anchor: build ONE would-skip fixture, prove it SKIPs when fully
# active (role=merge), then prove each single missing key turns it silent.
echo ""
echo "--- Section 5c (step-9): strict inert gating (each gate key is load-bearing) ---"

make_clean_backstop_fixture S5C   # clean mapped test_alpha (would skip)
{ printf '__MERGES__ 3\n'; printf 'test_alpha.sh %s %s 3\n' "$S5C_GREEN" "$(date +%s)"; } > "$S5C_STATE"

# Anchor: fully active ⇒ this fixture SKIPs (proves the inert cases below are
# non-vacuous — the member genuinely would otherwise have been skipped).
run_skip "$S5C_STATE" "$S5C_CLOSURES" "$S5C_DIR"
assert "S5c(anchor): the fixture SKIPs when the engine is fully active" \
    out_has "$RUN_OUT" "SKIP (content-clean): test_alpha.sh"

# c1: flag unset ⇒ silent full run.
run_noflag "$S5C_STATE" "$S5C_CLOSURES" "$S5C_DIR"
assert "S5c1: flag unset ⇒ the would-skip member is executed" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"
assert "S5c1: flag unset ⇒ no SKIP line" \
    out_lacks "$RUN_OUT" "SKIP (content-clean)"
assert "S5c1: flag unset ⇒ no loud line" \
    out_lacks "$RUN_OUT" "content-skip: state"
assert "S5c1: flag unset ⇒ no per-member decision line" \
    out_lacks "$RUN_OUT" "RUN (no-baseline)"

# c2: role=task ⇒ silent full run (the role key is the merge-vs-task signal;
# _RA_INBOUND_ROLE=task at run_all.sh:230 ⇒ the engine must never skip).
run_skip "$S5C_STATE" "$S5C_CLOSURES" "$S5C_DIR" task
assert "S5c2: role=task ⇒ the would-skip member is executed" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"
assert "S5c2: role=task ⇒ no SKIP line (role gate is load-bearing)" \
    out_lacks "$RUN_OUT" "SKIP (content-clean)"
assert "S5c2: role=task ⇒ no loud line" \
    out_lacks "$RUN_OUT" "content-skip: state"

# c3: state path empty ⇒ silent full run (feature off, distinct from the
# storm-escape which requires an explicitly-set state path).
run_skip "" "$S5C_CLOSURES" "$S5C_DIR"
assert "S5c3: empty state path ⇒ the would-skip member is executed" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"
assert "S5c3: empty state path ⇒ no SKIP line" \
    out_lacks "$RUN_OUT" "SKIP (content-clean)"
assert "S5c3: empty state path ⇒ no loud line" \
    out_lacks "$RUN_OUT" "content-skip: state"

# ===========================================================================
# Section 6 (step-11; per member since task 12224): post-run state-ledger update.
#   After EVERY ACTIVE run, pass or fail, the ledger is written per member:
#   each EXECUTED mapped member that passed records green_sha=HEAD + a
#   refreshed timestamp + merges_at_last_exec=the bumped global counter; each
#   executed member that FAILED loses its row, so its next run is
#   RUN (no-baseline) and never a content-skip; SKIPPED members (and members
#   not discovered this run) keep their prior entries verbatim; the global
#   counter bumps by one per active run.
# ===========================================================================

# ledger_field FILE MEMBER N — field N (1=name,2=green,3=at,4=merges) of
# MEMBER's row in the state ledger (empty if the row is absent).
ledger_field() { awk -v m="$2" -v f="$3" '$1==m {print $f; exit}' "$1"; }
# ledger_merges FILE — the global __MERGES__ counter (empty if absent).
ledger_merges() { awk '$1=="__MERGES__" {print $2; exit}' "$1"; }

# -- 6a: all-pass mix (one SKIP + one RUN) advances only the executed member ---
echo ""
echo "--- Section 6a (step-11): all-pass run advances executed members, preserves skipped ---"

S6A_DIR="$(mktemp -d)"; _TMPDIRS+=("$S6A_DIR")
git_init_fixture "$S6A_DIR"
mk_member "$S6A_DIR" test_skip.sh 0
printf 'skip stable\n' > "$S6A_DIR/skip_dep.txt"
mk_member "$S6A_DIR" test_run.sh 0
printf 'run v1\n' > "$S6A_DIR/run_dep.txt"
git -C "$S6A_DIR" add -A
git -C "$S6A_DIR" commit -q -m "base"
S6A_RUN_GREEN="$(git -C "$S6A_DIR" rev-parse HEAD)"   # older baseline for test_run
# Second commit touches ONLY run_dep.txt ⇒ test_run has a delta, test_skip clean.
printf 'run v2 (changed)\n' > "$S6A_DIR/run_dep.txt"
git -C "$S6A_DIR" add -A
git -C "$S6A_DIR" commit -q -m "touch run closure"
S6A_HEAD="$(git -C "$S6A_DIR" rev-parse HEAD)"
S6A_CLOSURES="$S6A_DIR/_meta_closures.manifest"
{ printf 'test_skip.sh skip_dep.txt\n'; printf 'test_run.sh run_dep.txt\n'; } > "$S6A_CLOSURES"
S6A_STATE="$S6A_DIR/_meta_state.ledger"
# test_skip: green==HEAD, FRESH ts ⇒ SKIP. test_run: green==older baseline ⇒ RUN (delta).
{
    printf '__MERGES__ 5\n'
    printf 'test_skip.sh %s %s 5\n' "$S6A_HEAD" "$(date +%s)"
    printf 'test_run.sh %s 1000 4\n' "$S6A_RUN_GREEN"
} > "$S6A_STATE"

run_skip "$S6A_STATE" "$S6A_CLOSURES" "$S6A_DIR"

# Sanity: the fixture really is a SKIP+RUN mix, all-pass (stable across step-12).
assert "S6a: test_skip.sh is skipped (content-clean)" \
    out_has "$RUN_OUT" "SKIP (content-clean): test_skip.sh"
assert "S6a: test_run.sh runs (delta)" \
    out_has "$RUN_OUT" "RUN (delta): test_run.sh"
assert "S6a: the all-pass run exits 0" \
    test "$RUN_RC" -eq 0

# The executed mapped member advances to HEAD, refreshed ts, bumped counter.
assert "S6a: executed member green advances to HEAD" \
    test "$(ledger_field "$S6A_STATE" test_run.sh 2)" = "$S6A_HEAD"
assert "S6a: executed member timestamp is refreshed (not the old 1000)" \
    test "$(ledger_field "$S6A_STATE" test_run.sh 3)" -gt 1000000000
assert "S6a: executed member merges_at is the bumped global counter (6)" \
    test "$(ledger_field "$S6A_STATE" test_run.sh 4)" = "6"
assert "S6a: the global merge counter is bumped 5 -> 6" \
    test "$(ledger_merges "$S6A_STATE")" = "6"
# The skipped member keeps its prior entry verbatim.
assert "S6a: skipped member green is preserved (still the HEAD baseline)" \
    test "$(ledger_field "$S6A_STATE" test_skip.sh 2)" = "$S6A_HEAD"
assert "S6a: skipped member merges_at is preserved (still 5, not bumped)" \
    test "$(ledger_field "$S6A_STATE" test_skip.sh 4)" = "5"

# -- 6b1: a failing run still advances its passing members, drops its failures --
echo ""
echo "--- Section 6b1 (task 12224): a failed run advances passing members and drops failed ones ---"

S6B1_DIR="$(mktemp -d)"; _TMPDIRS+=("$S6B1_DIR")
git_init_fixture "$S6B1_DIR"
mk_member "$S6B1_DIR" test_ok.sh 0      # mapped, delta ⇒ runs, passes
mk_member "$S6B1_DIR" test_bad.sh 1     # mapped, delta ⇒ runs, FAILS
printf 'ok v1\n' > "$S6B1_DIR/ok_dep.txt"
printf 'bad v1\n' > "$S6B1_DIR/bad_dep.txt"
git -C "$S6B1_DIR" add -A
git -C "$S6B1_DIR" commit -q -m "base"
S6B1_GREEN="$(git -C "$S6B1_DIR" rev-parse HEAD)"
printf 'ok v2\n' > "$S6B1_DIR/ok_dep.txt"
printf 'bad v2\n' > "$S6B1_DIR/bad_dep.txt"
git -C "$S6B1_DIR" add -A
git -C "$S6B1_DIR" commit -q -m "touch both closures"
S6B1_HEAD="$(git -C "$S6B1_DIR" rev-parse HEAD)"
S6B1_CLOSURES="$S6B1_DIR/_meta_closures.manifest"
{ printf 'test_ok.sh ok_dep.txt\n'; printf 'test_bad.sh bad_dep.txt\n'; } > "$S6B1_CLOSURES"
S6B1_STATE="$S6B1_DIR/_meta_state.ledger"
{
    printf '__MERGES__ 7\n'
    printf 'test_ok.sh %s 1000 6\n' "$S6B1_GREEN"
    printf 'test_bad.sh %s 1000 6\n' "$S6B1_GREEN"
} > "$S6B1_STATE"

run_skip "$S6B1_STATE" "$S6B1_CLOSURES" "$S6B1_DIR"

assert "S6b1: the failing member executed (suite exits non-zero) — non-vacuity" \
    test "$RUN_RC" -ne 0
assert "S6b1: the passing member's green advances to HEAD" \
    test "$(ledger_field "$S6B1_STATE" test_ok.sh 2)" = "$S6B1_HEAD"
assert "S6b1: the passing member's timestamp is refreshed (not the old 1000)" \
    test "$(ledger_field "$S6B1_STATE" test_ok.sh 3)" -gt 1000000000
assert "S6b1: the passing member's merges_at is the bumped counter (8)" \
    test "$(ledger_field "$S6B1_STATE" test_ok.sh 4)" = "8"
assert "S6b1: the failed member has NO ledger row" \
    test -z "$(ledger_field "$S6B1_STATE" test_bad.sh 1)"
assert "S6b1: the global merge counter bumps on a failed active run (7 -> 8)" \
    test "$(ledger_merges "$S6B1_STATE")" = "8"

# -- 6b2: a member whose last execution failed is never content-skipped ------
echo ""
echo "--- Section 6b2 (task 12224): a member that just failed runs as no-baseline, never skips ---"

S6B2_DIR="$(mktemp -d)"; _TMPDIRS+=("$S6B2_DIR")
git_init_fixture "$S6B2_DIR"
mk_member "$S6B2_DIR" test_red.sh 1
printf 'stable\n' > "$S6B2_DIR/red_dep.txt"
git -C "$S6B2_DIR" add -A
git -C "$S6B2_DIR" commit -q -m "base"
S6B2_HEAD="$(git -C "$S6B2_DIR" rev-parse HEAD)"
S6B2_CLOSURES="$S6B2_DIR/_meta_closures.manifest"
printf 'test_red.sh red_dep.txt\n' > "$S6B2_CLOSURES"
S6B2_STATE="$S6B2_DIR/_meta_state.ledger"
{ printf '__MERGES__ 3\n'; printf 'test_red.sh %s %s 3\n' "$S6B2_HEAD" "$(date +%s)"; } > "$S6B2_STATE"

# Run 1: the backstop forces the content-clean member to execute; it fails.
RUN_SKIP_ENV=(REIFY_RUN_ALL_SKIP_MAX_AGE_HOURS=0)
run_skip "$S6B2_STATE" "$S6B2_CLOSURES" "$S6B2_DIR"
RUN_SKIP_ENV=()
assert "S6b2 run 1: the backstop executes the member" \
    out_has "$RUN_OUT" "RUN (backstop-due): test_red.sh"
assert "S6b2 run 1: the member fails (suite exits non-zero)" \
    test "$RUN_RC" -ne 0

# Run 2: no new commit, default backstop. The old green == HEAD and is fresh,
# so a kept row would content-skip the member that just failed.
run_skip "$S6B2_STATE" "$S6B2_CLOSURES" "$S6B2_DIR"
assert "S6b2 run 2: the just-failed member runs as RUN (no-baseline)" \
    out_has "$RUN_OUT" "RUN (no-baseline): test_red.sh"
assert "S6b2 run 2: the just-failed member is NOT content-skipped" \
    out_lacks "$RUN_OUT" "SKIP (content-clean): test_red.sh"

# -- 6b3: storm-escape self-heal on a failing run ----------------------------
echo ""
echo "--- Section 6b3 (task 12224): an absent ledger self-heals even when the run fails ---"

S6B3_DIR="$(mktemp -d)"; _TMPDIRS+=("$S6B3_DIR")
git_init_fixture "$S6B3_DIR"
mk_member "$S6B3_DIR" test_red.sh 1
printf 'stable\n' > "$S6B3_DIR/red_dep.txt"
git -C "$S6B3_DIR" add -A
git -C "$S6B3_DIR" commit -q -m "base"
S6B3_CLOSURES="$S6B3_DIR/_meta_closures.manifest"
printf 'test_red.sh red_dep.txt\n' > "$S6B3_CLOSURES"
S6B3_STATE="$S6B3_DIR/_meta_state.ledger"   # never written: absent

run_skip "$S6B3_STATE" "$S6B3_CLOSURES" "$S6B3_DIR"
assert "S6b3: the run takes the storm-escape path (absent-state WARNING)" \
    out_has "$RUN_OUT" "absent or unparseable"
assert "S6b3: the run fails (suite exits non-zero) — non-vacuity" \
    test "$RUN_RC" -ne 0
assert "S6b3: the failing run still leaves a ledger" \
    test -f "$S6B3_STATE"
assert "S6b3: the ledger holds a __MERGES__ line" \
    test -n "$(ledger_merges "$S6B3_STATE")"

run_skip "$S6B3_STATE" "$S6B3_CLOSURES" "$S6B3_DIR"
assert "S6b3: the next run parses the healed ledger (no storm-escape WARNING)" \
    out_lacks "$RUN_OUT" "absent or unparseable"

# ===========================================================================
# Section 8 (step-15): activation-surface contract — the ambient-vars ledger
#   declares the engine's plan-line activation flag.
#   tests/infra/run-all-ambient-vars.manifest is the acknowledged keys-only
#   ledger of every env var injected onto the run_all.sh pool line;
#   test_run_all_ambient_isolation.sh enforces SET-EQUALITY between it and the
#   LIVE injected set (verify.sh run_all plan line ∪ yaml verify_env). The
#   content-skip flag REIFY_RUN_ALL_CONTENT_SKIP is injected by verify.sh's
#   run_all plan line (step-16), so its ledger row co-lands there — the
#   set-equality guard forces that co-landing and needs no edit itself.
#   The state path's activation, REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT, is
#   live-sourced from the yaml verify_env block, so its row co-lands with that
#   line (task 11421).
# ===========================================================================
echo ""
echo "--- Section 8 (step-15): REIFY_RUN_ALL_CONTENT_SKIP declared in run-all-ambient-vars.manifest ---"

S8_MANIFEST="$SCRIPT_DIR/run-all-ambient-vars.manifest"
assert "S8: run-all-ambient-vars.manifest exists" \
    test -f "$S8_MANIFEST"

# The ledger is keys-only (one bare var name per line; `#`-comment/blank lines
# ignored). Match an exact key row (optional surrounding whitespace) via grep
# -x so REIFY_RUN_ALL_CONTENT_SKIP_* (e.g. a longer sibling) can never satisfy
# it. RED now (the row lands in step-16 alongside the verify.sh plan-line flag).
assert "S8: REIFY_RUN_ALL_CONTENT_SKIP is a declared ambient-vars key row (task 5273)" \
    bash -c 'grep -qxE "[[:space:]]*REIFY_RUN_ALL_CONTENT_SKIP[[:space:]]*" "$1"' _ "$S8_MANIFEST"

# Contract co-landing guard (task 11421): REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT's
# live source (dark-factory-orchestrator.yaml verify_env) AND this ledger row
# co-land in one diff, keeping test_run_all_ambient_isolation.sh's set-equality
# guard balanced.
assert "S8: REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT is a declared ambient-vars key row (task 11421)" \
    bash -c 'grep -qxE "[[:space:]]*REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT[[:space:]]*" "$1"' _ "$S8_MANIFEST"

# ===========================================================================
# Section 9 (task δ / 5276, task 11421): the skip state's verify_env activation.
#   The content-skip engine's state path is activated per host by
#   REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1, which keeps it in each verify
#   host's own main checkout (docs/prds/merge-gate-riders.md §4.3 amnesia
#   lesson: never the reseeded lane). verify_env must carry no explicit
#   ledger path: the merge spec ships verify_env to every remote verify host and
#   wins over the host's own, so one path would pin every host (task 11421).
# ===========================================================================
echo ""
echo "--- Section 9 (task 11421): ledger activation in verify_env, no explicit ledger path ---"

# verify_env_exports — parse KEY=VALUE from the yaml verify_env block: the awk
# form of the parse contract stated in the docstring of
# orchestrator_verify_env.py::verify_env_exports. Identical copies
# live in other members (`git grep -n '^verify_env_exports() {' -- tests/infra`);
# change every copy and that function together.
verify_env_exports() {
    local yaml_file="$1"
    awk '
        /^verify_env:[[:space:]]*$/ { in_block = 1; next }
        in_block && /^[^[:space:]#]/ { in_block = 0 }
        !in_block { next }
        /^[[:space:]]*#/ { next }
        /^[[:space:]]*$/ { next }
        /^[[:space:]]+[A-Za-z_][A-Za-z0-9_]*:/ {
            line = $0
            sub(/^[[:space:]]+/, "", line)
            colon = index(line, ":")
            key = substr(line, 1, colon - 1)
            rest = substr(line, colon + 1)
            sub(/^[[:space:]]+/, "", rest)
            if (substr(rest, 1, 1) == "\"") {
                tail = substr(rest, 2)
                q = index(tail, "\"")
                val = (q > 0) ? substr(tail, 1, q - 1) : tail
            } else {
                n = split(rest, toks, /[[:space:]]+/)
                val = (n >= 1) ? toks[1] : ""
            }
            print key "=" val
        }
    ' "$yaml_file"
}

S9_YAML="$REPO_ROOT/dark-factory-orchestrator.yaml"
assert "S9: dark-factory-orchestrator.yaml exists" \
    test -f "$S9_YAML"

S9_VERIFY_ENV_KV="$(verify_env_exports "$S9_YAML")"
assert "S9: verify_env block parse is non-empty" \
    test -n "$S9_VERIFY_ENV_KV"

# Parser sanity: a known-wired sibling must be visible to this parser, so a
# miss below is a real absence, not a parser-shape regression.
assert "S9: verify_env parse sees REIFY_RUN_ALL_EXCLUDE_HOST_INFRA (sibling sanity)" \
    bash -c 'grep -qE "^REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=" <<< "$1"' _ "$S9_VERIFY_ENV_KV"

assert "S9: REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT is wired with value exactly \"1\"" \
    bash -c '
        val="$(grep -E "^REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=" <<< "$1" | head -n1)"
        [ "$val" = "REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1" ]
    ' _ "$S9_VERIFY_ENV_KV"
assert "S9: verify_env carries no explicit REIFY_RUN_ALL_SKIP_STATE path" \
    bash -c '! grep -qE "^REIFY_RUN_ALL_SKIP_STATE=" <<< "$1"' _ "$S9_VERIFY_ENV_KV"
assert "S9: verify_env carries no explicit REIFY_RUN_ALL_FLAKY_LEDGER path" \
    bash -c '! grep -qE "^REIFY_RUN_ALL_FLAKY_LEDGER=" <<< "$1"' _ "$S9_VERIFY_ENV_KV"

# ===========================================================================
# Section 10 (task 11421): the skip state lives in the verify host's OWN main
#   checkout. With REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1 and no explicit
#   state path, a run on a linked _merge-verify worktree of a main checkout at
#   /home/verify/src/reify (a remote verify host's layout) keeps its state in
#   <that main checkout>/data/verify-logs/, so the second run finds it and the
#   third skips. With the knob off and no explicit path the engine stays inert.
#   With the knob on and no main checkout to resolve, a merge run says so in a
#   WARNING and runs the full pool; a task run stays silent.
#   The empty FLAKY_LEDGER / MAIN_CHECKOUT assignments defeat ambient values an
#   outer verify may ship.
# ===========================================================================

# make_main_and_lane_fixture VARPREFIX — a main checkout at
# <tmp>/home/verify/src/reify holding a mapped test_alpha.sh, and a linked
# worktree of it at <main>/.worktrees/_merge-verify. Sets <VARPREFIX>_DIR /
# _MAIN / _MAIN_REAL / _LANE / _LANE_HEAD / _CLOSURES.
make_main_and_lane_fixture() {
    local _pfx="$1" _dir _main _lane
    _dir="$(mktemp -d)"; _TMPDIRS+=("$_dir")
    _main="$_dir/home/verify/src/reify"
    mkdir -p "$_main"
    git_init_fixture "$_main"
    mk_member "$_main" test_alpha.sh 0
    printf 'stable\n' > "$_main/alpha_dep.txt"
    git -C "$_main" add -A
    git -C "$_main" commit -q -m "base"
    _lane="$_main/.worktrees/_merge-verify"
    git -C "$_main" worktree add -q --detach "$_lane"
    printf 'test_alpha.sh alpha_dep.txt\n' > "$_dir/_meta_closures.manifest"
    printf -v "${_pfx}_DIR" '%s' "$_dir"
    printf -v "${_pfx}_MAIN" '%s' "$_main"
    printf -v "${_pfx}_MAIN_REAL" '%s' "$(cd "$_main" && pwd -P)"
    printf -v "${_pfx}_LANE" '%s' "$_lane"
    printf -v "${_pfx}_LANE_HEAD" '%s' "$(git -C "$_lane" rev-parse HEAD)"
    printf -v "${_pfx}_CLOSURES" '%s' "$_dir/_meta_closures.manifest"
}

echo ""
echo "--- Section 10 (task 11421): knob on, state in the linked lane's MAIN checkout ---"

make_main_and_lane_fixture S10
S10_STATE_AT_MAIN="$S10_MAIN_REAL/data/verify-logs/run-all-skip-state.json"
RUN_SKIP_ENV=(REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1 REIFY_RUN_ALL_FLAKY_LEDGER= \
    REIFY_MAIN_CHECKOUT= HOME="$S10_DIR/home/verify")

run_skip "" "$S10_CLOSURES" "$S10_LANE"
assert "S10 run 1: run_all.sh exits 0" test "$RUN_RC" -eq 0
assert "S10 run 1: the knob alone activates the engine (absent-state WARNING)" \
    out_has "$RUN_OUT" "absent or unparseable"
assert "S10 run 1: the WARNING names the main checkout's state path" \
    out_has "$RUN_OUT" "'$S10_STATE_AT_MAIN'"
assert "S10 run 1: the state is written in the main checkout" \
    test -f "$S10_STATE_AT_MAIN"
assert "S10 run 1: no state is written in the linked lane" \
    test ! -e "$S10_LANE/data/verify-logs/run-all-skip-state.json"

run_skip "" "$S10_CLOSURES" "$S10_LANE"
assert "S10 run 2: the state written by run 1 is found (no WARNING)" \
    out_lacks "$RUN_OUT" "absent or unparseable"
assert "S10 run 2: the mapped member runs with no baseline yet" \
    out_has "$RUN_OUT" "RUN (no-baseline): test_alpha.sh"

run_skip "" "$S10_CLOSURES" "$S10_LANE"
assert "S10 run 3: the green recorded by run 2 skips the unchanged member" \
    out_has "$RUN_OUT" "SKIP (content-clean): test_alpha.sh green=$S10_LANE_HEAD"

echo ""
echo "--- Section 10 (task 11421): knob off, no explicit state path ⇒ inert ---"

make_main_and_lane_fixture S10OFF
RUN_SKIP_ENV=(REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT= REIFY_RUN_ALL_FLAKY_LEDGER= \
    REIFY_MAIN_CHECKOUT= HOME="$S10OFF_DIR/home/verify")

run_skip "" "$S10OFF_CLOSURES" "$S10OFF_LANE"
assert "S10 off: no WARNING" out_lacks "$RUN_OUT" "absent or unparseable"
assert "S10 off: no RUN decision line" out_lacks "$RUN_OUT" "RUN ("
assert "S10 off: no SKIP decision line" out_lacks "$RUN_OUT" "SKIP ("
assert "S10 off: no state is written in the main checkout" \
    test ! -e "$S10OFF_MAIN_REAL/data/verify-logs/run-all-skip-state.json"

echo ""
echo "--- Section 10 (task 11421): knob on, no main checkout resolves ⇒ WARNING, full run ---"

S10NOGIT_DIR="$(mktemp -d)"; _TMPDIRS+=("$S10NOGIT_DIR")
S10NOGIT_DIR="$(cd "$S10NOGIT_DIR" && pwd -P)"
S10NOGIT_INFRA="$S10NOGIT_DIR/plain"
mkdir -p "$S10NOGIT_INFRA"
mk_member "$S10NOGIT_INFRA" test_alpha.sh 0
S10NOGIT_CLOSURES="$S10NOGIT_DIR/_meta_closures.manifest"
printf 'test_alpha.sh alpha_dep.txt\n' > "$S10NOGIT_CLOSURES"
# The ceiling keeps git from finding a repo that encloses TMPDIR.
RUN_SKIP_ENV=(REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1 REIFY_RUN_ALL_FLAKY_LEDGER= \
    REIFY_MAIN_CHECKOUT= GIT_CEILING_DIRECTORIES="$S10NOGIT_DIR" HOME="$S10NOGIT_DIR")
S10NOGIT_WARNING="WARNING: run_all.sh content-skip: REIFY_RUN_ALL_LEDGERS_IN_MAIN_CHECKOUT=1 but no main checkout resolves from '$S10NOGIT_INFRA'"

run_skip "" "$S10NOGIT_CLOSURES" "$S10NOGIT_INFRA"
assert "S10 unresolved: run_all.sh exits 0" test "$RUN_RC" -eq 0
assert "S10 unresolved: a WARNING names the knob and INFRA_DIR" \
    out_has "$RUN_OUT" "$S10NOGIT_WARNING"
assert "S10 unresolved: the member is executed" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"
assert "S10 unresolved: no SKIP decision line" out_lacks "$RUN_OUT" "SKIP ("

run_skip "" "$S10NOGIT_CLOSURES" "$S10NOGIT_INFRA" task
assert "S10 unresolved, role=task: no WARNING" \
    out_lacks "$RUN_OUT" "no main checkout resolves"
RUN_SKIP_ENV=()

# ===========================================================================
# Section 11 (task 12224): the engine skips on the COMPUTED closure.
#   A member's closure is computed from its own source by
#   tests/infra/skip_closures_guard.py (`--print-closures`); its manifest row
#   is the opt-in plus extras. Every mapped member below has a row naming only
#   alpha_dep.txt, never the file under test, and a ledger green at the base
#   commit with a fresh timestamp, so only the closure decides SKIP vs RUN.
#   (c) and (d) are controls: the closure is not "everything", and a glob the
#   member names reaches git unexpanded. (e) proves a failing closure
#   computer fails open, loudly.
#   (f) and (g) cover deletions: a deleted file the member or walked code sources is a delta.
# ===========================================================================

# s11_fixture VARPREFIX — an empty hermetic repo plus its untracked
# closures/state paths. Sets <VARPREFIX>_DIR / _CLOSURES / _STATE.
s11_fixture() {
    local _pfx="$1" _dir
    _dir="$(mktemp -d)"; _TMPDIRS+=("$_dir")
    _dir="$(cd "$_dir" && pwd -P)"
    git_init_fixture "$_dir"
    printf 'stable\n' > "$_dir/alpha_dep.txt"
    printf -v "${_pfx}_DIR" '%s' "$_dir"
    printf -v "${_pfx}_CLOSURES" '%s' "$_dir/_meta_closures.manifest"
    printf -v "${_pfx}_STATE" '%s' "$_dir/_meta_state.ledger"
}

# s11_commit DIR MSG — commit every change in DIR; prints the new HEAD.
s11_commit() {
    git -C "$1" add -A
    git -C "$1" commit -q -m "$2"
    git -C "$1" rev-parse HEAD
}

# s11_ledger STATE GREEN MEMBER... — a ledger holding a fresh green for each MEMBER.
s11_ledger() {
    local _state="$1" _green="$2" _now _m
    shift 2
    _now="$(date +%s)"
    { printf '__MERGES__ 3\n'; for _m in "$@"; do printf '%s %s %s 3\n' "$_m" "$_green" "$_now"; done; } > "$_state"
}

# -- 11a: a lib the member sources via $SCRIPT_DIR changed ⇒ RUN (delta) -------
echo ""
echo "--- Section 11a (task 12224): a sourced lib the row omits is in the computed closure ---"

s11_fixture S11A
cat > "$S11A_DIR/test_alpha.sh" <<'EOF'
#!/usr/bin/env bash
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPT_DIR/alpha_lib.sh"
exit 0
EOF
chmod +x "$S11A_DIR/test_alpha.sh"
classification_stamp_bucket host-exclusive "$S11A_DIR/test_alpha.sh"
printf 'ALPHA=1\n' > "$S11A_DIR/alpha_lib.sh"
S11A_GREEN="$(s11_commit "$S11A_DIR" base)"
printf 'ALPHA=2\n' > "$S11A_DIR/alpha_lib.sh"
s11_commit "$S11A_DIR" "touch the sourced lib" >/dev/null
printf 'test_alpha.sh alpha_dep.txt\n' > "$S11A_CLOSURES"
s11_ledger "$S11A_STATE" "$S11A_GREEN" test_alpha.sh

run_skip "$S11A_STATE" "$S11A_CLOSURES" "$S11A_DIR"
assert "S11a: the sourced-lib change emits RUN (delta) naming it" \
    out_has "$RUN_OUT" "RUN (delta): test_alpha.sh touched=alpha_lib.sh"
assert "S11a: the member is not skipped" \
    out_lacks "$RUN_OUT" "SKIP (content-clean): test_alpha.sh"

# -- 11b: a dep of the runner's own test_helpers.sh changed ⇒ every member runs --
echo ""
echo "--- Section 11b (task 12224): the runner closure reaches test_helpers.sh's deps ---"

s11_fixture S11B
cat > "$S11B_DIR/test_helpers.sh" <<'EOF'
SCRIPT_DIR="${SCRIPT_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)}"
source "$SCRIPT_DIR/helper_dep.sh"
EOF
printf 'HELPER=1\n' > "$S11B_DIR/helper_dep.sh"
mk_member "$S11B_DIR" test_alpha.sh 0
mk_member "$S11B_DIR" test_beta.sh 0
S11B_GREEN="$(s11_commit "$S11B_DIR" base)"
printf 'HELPER=2\n' > "$S11B_DIR/helper_dep.sh"
s11_commit "$S11B_DIR" "touch the helper dep" >/dev/null
{ printf 'test_alpha.sh alpha_dep.txt\n'; printf 'test_beta.sh alpha_dep.txt\n'; } > "$S11B_CLOSURES"
s11_ledger "$S11B_STATE" "$S11B_GREEN" test_alpha.sh test_beta.sh

run_skip "$S11B_STATE" "$S11B_CLOSURES" "$S11B_DIR"
assert "S11b: test_alpha.sh runs on the runner-lib change" \
    out_has "$RUN_OUT" "RUN (delta): test_alpha.sh touched=helper_dep.sh"
assert "S11b: test_beta.sh runs on the runner-lib change" \
    out_has "$RUN_OUT" "RUN (delta): test_beta.sh touched=helper_dep.sh"
assert "S11b: no member is skipped" \
    out_lacks "$RUN_OUT" "SKIP (content-clean)"

# -- 11c (control): a change outside every closure ⇒ still SKIP ----------------
echo ""
echo "--- Section 11c (task 12224): a change no closure names leaves the member skipped ---"

s11_fixture S11C
mk_member "$S11C_DIR" test_alpha.sh 0
printf 'v1\n' > "$S11C_DIR/unrelated.txt"
S11C_GREEN="$(s11_commit "$S11C_DIR" base)"
printf 'v2\n' > "$S11C_DIR/unrelated.txt"
s11_commit "$S11C_DIR" "touch an unrelated file" >/dev/null
printf 'test_alpha.sh alpha_dep.txt\n' > "$S11C_CLOSURES"
s11_ledger "$S11C_STATE" "$S11C_GREEN" test_alpha.sh

run_skip "$S11C_STATE" "$S11C_CLOSURES" "$S11C_DIR"
assert "S11c: the member is SKIPPED (content-clean) over an unrelated change" \
    out_has "$RUN_OUT" "SKIP (content-clean): test_alpha.sh green=$S11C_GREEN"
assert "S11c: the skipped member is not executed" \
    out_lacks "$RUN_OUT" "--- Running: test_alpha.sh ---"

# -- 11d (control): a glob the member names reaches git unexpanded -------------
# run_all.sh runs from the fixture dir here, so a glob word-split unquoted by
# the engine would expand to data/y.txt alone and miss the deleted data/x.txt.
echo ""
echo "--- Section 11d (task 12224): a deleted file under the member's glob ⇒ RUN (delta) ---"

s11_fixture S11D
cat > "$S11D_DIR/test_alpha.sh" <<'EOF'
#!/usr/bin/env bash
for f in data/*.txt; do :; done
exit 0
EOF
chmod +x "$S11D_DIR/test_alpha.sh"
classification_stamp_bucket host-exclusive "$S11D_DIR/test_alpha.sh"
mkdir -p "$S11D_DIR/data"
printf 'x\n' > "$S11D_DIR/data/x.txt"
printf 'y\n' > "$S11D_DIR/data/y.txt"
S11D_GREEN="$(s11_commit "$S11D_DIR" base)"
git -C "$S11D_DIR" rm -q data/x.txt
s11_commit "$S11D_DIR" "delete data/x.txt" >/dev/null
printf 'test_alpha.sh alpha_dep.txt\n' > "$S11D_CLOSURES"
s11_ledger "$S11D_STATE" "$S11D_GREEN" test_alpha.sh

pushd "$S11D_DIR" >/dev/null
run_skip "$S11D_STATE" "$S11D_CLOSURES" "$S11D_DIR"
popd >/dev/null
assert "S11d: the deletion under the glob emits RUN (delta) naming it" \
    out_has "$RUN_OUT" "RUN (delta): test_alpha.sh touched=data/x.txt"
assert "S11d: the member is not skipped" \
    out_lacks "$RUN_OUT" "SKIP (content-clean): test_alpha.sh"

# -- 11e: the closure computer fails ⇒ one loud WARNING, full pool -------------
echo ""
echo "--- Section 11e (task 12224): a failing closure computer fails open, loudly ---"

s11_fixture S11E
mk_member "$S11E_DIR" test_alpha.sh 0
S11E_GREEN="$(s11_commit "$S11E_DIR" base)"
printf 'test_alpha.sh alpha_dep.txt\n' > "$S11E_CLOSURES"
s11_ledger "$S11E_STATE" "$S11E_GREEN" test_alpha.sh

# Non-vacuity: with a working computer this fixture SKIPs.
run_skip "$S11E_STATE" "$S11E_CLOSURES" "$S11E_DIR"
assert "S11e(anchor): the fixture SKIPs with a working closure computer" \
    out_has "$RUN_OUT" "SKIP (content-clean): test_alpha.sh"

S11E_REAL_PY="$(command -v python3)"
S11E_STUB="$(mktemp -d)"; _TMPDIRS+=("$S11E_STUB")
cat > "$S11E_STUB/python3" <<EOF
#!/usr/bin/env bash
for _a in "\$@"; do
    case "\$_a" in *skip_closures_guard.py) exit 3 ;; esac
done
exec "$S11E_REAL_PY" "\$@"
EOF
chmod +x "$S11E_STUB/python3"
s11_ledger "$S11E_STATE" "$S11E_GREEN" test_alpha.sh

RUN_SKIP_ENV=(PATH="$S11E_STUB:$PATH")
run_skip "$S11E_STATE" "$S11E_CLOSURES" "$S11E_DIR"
RUN_SKIP_ENV=()
S11E_LOUD="$(count_substr "$RUN_OUT" "WARNING: run_all.sh content-skip:")"
assert "S11e: exactly one content-skip WARNING line" \
    test "$S11E_LOUD" -eq 1
assert "S11e: the WARNING names the closure computer" \
    out_has "$RUN_OUT" "closure computer failed (rc=3)"
assert "S11e: no SKIP line when the computer failed" \
    out_lacks "$RUN_OUT" "SKIP (content-clean)"
assert "S11e: the member is executed" \
    out_has "$RUN_OUT" "--- Running: test_alpha.sh ---"

# -- 11f: the lib the member sources is DELETED ⇒ RUN (delta) -----------------
# review:12224:796ecd9bb7d7 — a deleted path is still in the closure, so its deletion is a delta.
echo ""
echo "--- Section 11f (task 12224): deleting the member's sourced lib ⇒ RUN (delta) ---"

s11_fixture S11F
cat > "$S11F_DIR/test_alpha.sh" <<'EOF'
#!/usr/bin/env bash
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
set -e
source "$SCRIPT_DIR/alpha_lib.sh"
exit 0
EOF
chmod +x "$S11F_DIR/test_alpha.sh"
classification_stamp_bucket host-exclusive "$S11F_DIR/test_alpha.sh"
printf 'ALPHA=1\n' > "$S11F_DIR/alpha_lib.sh"
S11F_GREEN="$(s11_commit "$S11F_DIR" base)"
git -C "$S11F_DIR" rm -q alpha_lib.sh
s11_commit "$S11F_DIR" "delete the sourced lib" >/dev/null
printf 'test_alpha.sh alpha_dep.txt\n' > "$S11F_CLOSURES"
s11_ledger "$S11F_STATE" "$S11F_GREEN" test_alpha.sh

run_skip "$S11F_STATE" "$S11F_CLOSURES" "$S11F_DIR"
assert "S11f: the deleted lib emits RUN (delta) naming it" \
    out_has "$RUN_OUT" "RUN (delta): test_alpha.sh touched=alpha_lib.sh"
assert "S11f: the member is not skipped" \
    out_lacks "$RUN_OUT" "SKIP (content-clean): test_alpha.sh"
assert "S11f(non-vacuity): the member's cold run fails without its lib" \
    test "$RUN_RC" -ne 0

# -- 11g: a lib a WALKED script sources is deleted ⇒ RUN (delta) ---------------
# review:12224:796ecd9bb7d7 — the walked variant: scripts/a.sh sources the deleted scripts/b.sh.
echo ""
echo "--- Section 11g (task 12224): deleting a walked script's sourced lib ⇒ RUN (delta) ---"

s11_fixture S11G
cat > "$S11G_DIR/test_alpha.sh" <<'EOF'
#!/usr/bin/env bash
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
bash "$SCRIPT_DIR/scripts/a.sh"
exit 0
EOF
chmod +x "$S11G_DIR/test_alpha.sh"
classification_stamp_bucket host-exclusive "$S11G_DIR/test_alpha.sh"
mkdir -p "$S11G_DIR/scripts"
cat > "$S11G_DIR/scripts/a.sh" <<'EOF'
#!/usr/bin/env bash
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPT_DIR/b.sh"
EOF
printf 'B=1\n' > "$S11G_DIR/scripts/b.sh"
S11G_GREEN="$(s11_commit "$S11G_DIR" base)"
git -C "$S11G_DIR" rm -q scripts/b.sh
s11_commit "$S11G_DIR" "delete the walked script's lib" >/dev/null
printf 'test_alpha.sh alpha_dep.txt\n' > "$S11G_CLOSURES"
s11_ledger "$S11G_STATE" "$S11G_GREEN" test_alpha.sh

run_skip "$S11G_STATE" "$S11G_CLOSURES" "$S11G_DIR"
assert "S11g: the deleted walked lib emits RUN (delta) naming it" \
    out_has "$RUN_OUT" "RUN (delta): test_alpha.sh touched=scripts/b.sh"
assert "S11g: the member is not skipped" \
    out_lacks "$RUN_OUT" "SKIP (content-clean): test_alpha.sh"

test_summary
