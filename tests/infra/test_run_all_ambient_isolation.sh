#!/usr/bin/env bash
# run-all-bucket: pool
# Regression guard for task 4961 (esc-4906-45): test_run_all.sh's knob-UNSET
# sub-cases must behave identically whether an env var ambiently injected by
# the merge-tier verify pipeline is genuinely unset OR inherited as an
# ambient export.
#
# Root cause this guards against: scripts/verify.sh's run_all.sh plan line
# (verify.sh:1430) carries a prefix env (currently REIFY_AUDIT_NO_COLD_BUILD=1
# REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=1), and dark-factory-orchestrator.yaml's verify_env
# block (dark-factory-orchestrator.yaml:148-152) exports more vars (REIFY_GATE_EXCLUDE_HEAVY,
# CARGO_INCREMENTAL, REIFY_RUN_ALL_EXCLUDE_HOST_INFRA) into the
# whole verify.sh process tree by design. Both sets are inherited AMBIENTLY by
# every one of run_all.sh's ~103 pool tests. The knob-UNSET sub-cases now in
# test_run_all_pool.sh T9a/T9b/T13b/T14b and test_run_all_host_infra.sh T17c
# used to invoke run_all.sh via
# bare prefix-assignment (`RUN_ALL_CLASSIFICATION_MANIFEST=... bash
# "$RUN_ALL" ...`), which sets only the named vars and does NOT clear an
# inherited exported ambient var. Under the orchestrator those "unset"
# sub-cases silently inherited REIFY_RUN_ALL_EXCLUDE_HOST_INFRA=1, dropped
# their fixtures' host-exclusive members from discovery (run_all.sh's H3
# flip-seam, task 4925), and failed their discovered-count / hostx-header
# assertions -- blocking the verify gate for every --include-infra task.
#
# This file cannot live inside test_run_all.sh itself: self-invocation would
# recurse infinitely (test_run_all.sh IS the discovery runner's test
# subject). Instead it drives test_run_all.sh and its satellites
# (RUN_ALL_SUITES) once per allow-listed var, as subprocesses, under a hostile
# ambient export -- the same shape dark-factory-orchestrator.yaml's verify_env
# / the run_all.sh plan line's prefix env produce -- and asserts each nested
# suite still exits 0. None of them invokes run_all.sh against the real
# tests/infra/ directory (all of their sub-cases use temp-dir fixtures), so
# these direct invocations do not themselves recurse.
#
# Task 5152 (coverage-completeness follow-up): generalized the ledger-drift
# guard from a single hardcoded var (REIFY_RUN_ALL_EXCLUDE_HOST_INFRA) to
# every var declared in the checked-in ledger
# tests/infra/run-all-ambient-vars.manifest. The ledger is cross-checked
# below against the LIVE injected-var set derived from the real injection
# source(s), so a var newly added there without a matching ledger entry
# fails this guard by construction. This closes the LEDGER-DRIFT gap (no
# injected var can go unguarded-and-unnoticed again).
#
# Task 7234: the live set has a THIRD, behavioural source --
# run_all_injected_env_keys (run_all_ambient_isolation_lib.sh) spawns the real
# run_all.sh against a one-member fixture and reports what that member
# inherits beyond a direct spawn -- because a var exported by a lib run_all.sh
# sources, or by run_all.sh itself (DF_VERIFY_ROLE was the measured silent
# instance), appears in neither greppable source. It does not replace them:
# verify_env exists only in the orchestrator's process env, and the plan-line
# prefix sits upstream of run_all.sh.
#
# Task 10716: a FOURTH source -- the Environment= of the orchestrator's systemd
# unit, read from the reify-tracked drop-ins under
# deploy/systemd/orchestrator-reify.service.d/ by systemd_unit_env.py, because
# dark-factory hands its whole process environment to verify
# (REIFY_LANE_LEAK_STATUS_CMD reached the pool that way and redded
# test_warm_lane_audit.sh R12b). A ledger row may now read `<KEY> strip`: an
# upstream key run_all.sh removes before any member spawns. Every strip row is
# proved behaviourally by run_all_stripped_env_keys, and a live key's
# missing-row failure names the source that injected it.
#
# Task 12931: a FIFTH source -- what verify itself hands the run_all.sh step
# while dark-factory's test-unit cache has a session open, read from
# testunits.INFRA_HAND_OVER. Its rows are all `strip` rows.
#
# Coverage-shape note: closing the ledger-drift gap (full set-equality over
# every ledger var, above) is a DIFFERENT claim from broadening
# isolation-bug coverage. Of the ledger's entries, only
# REIFY_RUN_ALL_EXCLUDE_HOST_INFRA has a matching knob-UNSET sub-case
# (test_run_all_pool.sh T9a/T9b/T13b/T14b and test_run_all_host_infra.sh
# T17c); every other var is either a knob those suites never read at all
# (REIFY_GATE_EXCLUDE_HEAVY, CARGO_INCREMENTAL, the REIFY_TEST_SEMAPHORE_*/
# REIFY_PSI_GATE_MAX_WAIT vars) or one whose only effect is to make an
# unrelated guard SKIP rather than fail (REIFY_AUDIT_NO_COLD_BUILD,
# verify.sh:1410-1412) -- re-running the real ~103-test suite under any of
# those would pass near-vacuously regardless of whether an isolation bug
# exists for it, at real merge-gate wall-clock cost. So the hostile-ambient
# RE-RUN loop below (which spawns test_run_all.sh and its satellites
# (RUN_ALL_SUITES) once per iteration) is driven off an explicit allow-list,
# HOSTILE_LOOP_KEYS, NOT
# the full ledger (task 5152 reviewer follow-up: a full-ledger loop paid an
# ~8x wall-clock cost over the single real sub-case for no additional
# isolation-bug coverage). The ledger-drift / set-equality guard above is
# unaffected by the allow-list and still covers every var; extend
# HOSTILE_LOOP_KEYS only when a var gains a matching knob-UNSET sub-case in
# any RUN_ALL_SUITES member. (See run-all-ambient-vars.manifest's header for a
# matching per-entry note next to REIFY_AUDIT_NO_COLD_BUILD.)
#
# Task 5259 (PRD docs/prds/merge-gate-health.md W4c): the hostile-ambient
# RE-RUN no longer double-counts a PRE-EXISTING test_run_all.sh failure. The
# per-key decision is extracted into ambient_isolation_check_one()
# (tests/infra/run_all_ambient_isolation_lib.sh): on a hostile-RED run it
# disambiguates against a CLEAN-env baseline run of the SAME target. If the
# baseline is ALSO red, test_run_all.sh is broken independent of the ambient
# env, so the failure is DERIVATIVE — the function emits a distinct
# `SKIP: baseline test_run_all.sh already red (not an isolation bug)` marker
# and returns verdict 0, so run_all.sh's exit-code classifier names only
# test_run_all.sh (not this guard too — previously both went red, doubling the
# triage noise). If the baseline is GREEN, the hostile ambient env ALONE
# flipped it red — a genuine ambient-isolation bug — and the function FAILs.
# The extra baseline run is paid ONLY on the rare hostile-red path; the common
# all-green gate keeps its single-nested-run cost.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"

[ -f "$SCRIPT_DIR/run_all_ambient_isolation_lib.sh" ] || { echo "ERROR: run_all_ambient_isolation_lib.sh not found at $SCRIPT_DIR/run_all_ambient_isolation_lib.sh"; exit 1; }
source "$SCRIPT_DIR/run_all_ambient_isolation_lib.sh"

# test_run_all.sh and the satellites split out of it (task 8696), each sharing
# run_all_test_preamble_lib.sh. The set-equality assertion before the hostile
# loop pins this list to the files that source that lib.
RUN_ALL_SUITES=(test_run_all.sh test_run_all_pool.sh test_run_all_host_infra.sh test_run_all_flaky.sh test_run_all_markers.sh test_run_all_subset.sh)

MANIFEST="$SCRIPT_DIR/run-all-ambient-vars.manifest"
[ -f "$MANIFEST" ] || { echo "ERROR: run-all-ambient-vars.manifest not found at $MANIFEST (task 5152 ledger of every env var ambiently injected into the run_all.sh pool)"; exit 1; }

[ -f "$REPO_ROOT/dark-factory-orchestrator.yaml" ] || { echo "ERROR: dark-factory-orchestrator.yaml not found at $REPO_ROOT/dark-factory-orchestrator.yaml"; exit 1; }

echo "=== run_all.sh ambient-isolation regression guard (task 4961 / esc-4906-45; manifest-driven, task 5152) ==="

# ---------------------------------------------------------------------------
# kv_lookup <kv_multiline> <key>
#
# Looks up <key> in a newline-separated list of KEY=VALUE lines. Prints the
# value to stdout and returns 0 on the first match; returns 1 with no output
# if <key> is absent. Fork-free (bash read loop + case, no pipe/subshell).
# ---------------------------------------------------------------------------
kv_lookup() {
    local _kv="$1" _key="$2" _line
    while IFS= read -r _line; do
        case "$_line" in
            "$_key="*)
                printf '%s' "${_line#*=}"
                return 0
                ;;
        esac
    done <<< "$_kv"
    return 1
}

# ---------------------------------------------------------------------------
# kv_key_member <key> <keys_multiline>
#
# Returns 0 iff <key> appears as a whole line in <keys_multiline>. Fork-free.
# ---------------------------------------------------------------------------
kv_key_member() {
    local _key="$1" _keys="$2" _line
    while IFS= read -r _line; do
        [ "$_line" = "$_key" ] && return 0
    done <<< "$_keys"
    return 1
}

# ---------------------------------------------------------------------------
# note_origin <key> <origin>
#
# Records <origin> (a source's name) against <key> in LIVE_ORIGIN, joining
# several origins of one key with ", ". Fork-free.
# ---------------------------------------------------------------------------
declare -A LIVE_ORIGIN=()
note_origin() {
    LIVE_ORIGIN["$1"]="${LIVE_ORIGIN["$1"]:+${LIVE_ORIGIN["$1"]}, }$2"
}

# ---------------------------------------------------------------------------
# Derivation (source 1 of 5): the run_all.sh plan line's prefix env.
#
# Direct-REPO_ROOT `verify.sh ... --print-plan` capture (no git fixture) --
# mirrors tests/infra/test_verify_gate_exclude_heavy.sh:63-64. --print-plan is
# hermetic (never runs cargo/tests). DF_VERIFY_ROLE=merge selects the tier
# whose plan carries the run_all.sh line (scripts/verify.sh:1430);
# REIFY_NEXTEST_PROBE_RETRY_SLEEP=0 keeps the nextest-availability probe
# fast. run_all.sh does not itself export the REIFY_INFRA_SUITE_ACTIVE
# re-entrancy sentinel (only test_verify_semaphore_e2e.sh's Section B spawn
# site does), so this in-pool capture is not suppressed by it -- env -u'ing
# it here is belt-and-braces.
# ---------------------------------------------------------------------------
echo ""
echo "--- Derivation (1/5): run_all.sh plan-line prefix env (scripts/verify.sh --print-plan) ---"

PLAN_DUMP=""
capture_print_plan PLAN_DUMP 3 \
    env -u REIFY_INFRA_SUITE_ACTIVE DF_VERIFY_ROLE=merge REIFY_NEXTEST_PROBE_RETRY_SLEEP=0 \
    bash "$REPO_ROOT/scripts/verify.sh" test --scope all --print-plan || true

RUN_ALL_PLAN_LINE=""
while IFS= read -r _line; do
    case "$_line" in
        *"bash tests/infra/run_all.sh"*)
            RUN_ALL_PLAN_LINE="$_line"
            ;;
    esac
done <<< "$PLAN_DUMP"

assert "merge-role plan contains the run_all.sh command line (non-vacuity: a plan-format change must fail loudly here, not yield an empty extraction below)" \
    test -n "$RUN_ALL_PLAN_LINE"

# Extract the leading KEY=VALUE prefix-env tokens between "then" and whatever
# follows (timeout/bash/...). Fork-free: bash regex + BASH_REMATCH, no
# sed/awk/pipe/subshell. The repeated token group's own shape (identifier=
# value) is what bounds the match on the right -- it stops at the first word
# that isn't KEY=VALUE-shaped (e.g. "timeout"), so this is robust to
# reordering and does not need to name "timeout"/"bash" explicitly (and
# cannot be fooled by later `=`-bearing tokens like --kill-after=60, since
# those never appear directly after "then").
PLAN_LINE_KV=""
if [[ "$RUN_ALL_PLAN_LINE" =~ then[[:space:]]+(([A-Za-z_][A-Za-z0-9_]*=[^[:space:]]+[[:space:]]+)+) ]]; then
    _plan_prefix="${BASH_REMATCH[1]}"
    while [[ "$_plan_prefix" =~ ([A-Za-z_][A-Za-z0-9_]*)=([^[:space:]]+) ]]; do
        PLAN_LINE_KV+="${BASH_REMATCH[1]}=${BASH_REMATCH[2]}"$'\n'
        _plan_prefix="${_plan_prefix#*"${BASH_REMATCH[1]}=${BASH_REMATCH[2]}"}"
    done
fi

assert "run_all.sh plan-line prefix-env extraction is non-empty" \
    test -n "$PLAN_LINE_KV"

assert "run_all.sh plan-line prefix-env contains REIFY_AUDIT_NO_COLD_BUILD (previously-uncovered var, task 5152)" \
    plan_match "$PLAN_LINE_KV" '^REIFY_AUDIT_NO_COLD_BUILD='

PLAN_LINE_KEYS=""
while IFS= read -r _kv; do
    [ -z "$_kv" ] && continue
    PLAN_LINE_KEYS+="${_kv%%=*}"$'\n'
    note_origin "${_kv%%=*}" "scripts/verify.sh run_all.sh plan line"
done <<< "$PLAN_LINE_KV"

# ---------------------------------------------------------------------------
# Derivation (source 2 of 5): dark-factory-orchestrator.yaml's verify_env block.
#
# verify_env_exports is the awk form of the parse contract stated in the
# docstring of orchestrator_verify_env.py::verify_env_exports.
# Identical copies live in other members
# (`git grep -n '^verify_env_exports() {' -- tests/infra`); change every copy
# and that function together.
# ---------------------------------------------------------------------------
echo ""
echo "--- Derivation (2/5): dark-factory-orchestrator.yaml verify_env block (verify_env_exports) ---"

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

VERIFY_ENV_KV="$(verify_env_exports "$REPO_ROOT/dark-factory-orchestrator.yaml")"

assert "dark-factory-orchestrator.yaml verify_env block parse is non-empty" \
    test -n "$VERIFY_ENV_KV"

assert "verify_env block contains REIFY_RUN_ALL_EXCLUDE_HOST_INFRA (block-parse sanity)" \
    plan_match "$VERIFY_ENV_KV" '^REIFY_RUN_ALL_EXCLUDE_HOST_INFRA='

assert "verify_env block contains REIFY_GATE_EXCLUDE_HEAVY (block-parse sanity)" \
    plan_match "$VERIFY_ENV_KV" '^REIFY_GATE_EXCLUDE_HEAVY='

assert "verify_env block contains CARGO_INCREMENTAL (block-parse sanity)" \
    plan_match "$VERIFY_ENV_KV" '^CARGO_INCREMENTAL='

VERIFY_ENV_KEYS=""
while IFS= read -r _kv; do
    [ -z "$_kv" ] && continue
    VERIFY_ENV_KEYS+="${_kv%%=*}"$'\n'
    note_origin "${_kv%%=*}" "dark-factory-orchestrator.yaml verify_env"
done <<< "$VERIFY_ENV_KV"

# ---------------------------------------------------------------------------
# Derivation (source 3 of 5): what run_all.sh itself -- and every lib it
# sources, transitively -- injects into a pool member it spawns (task 7234).
# OBSERVED, not grepped: run_all_injected_env_keys (run_all_ambient_isolation_lib.sh)
# spawns the real run_all.sh against a one-member fixture and diffs that
# member's env keys against a direct spawn of the same member.
# ---------------------------------------------------------------------------
echo ""
echo "--- Derivation (3/5): what run_all.sh itself (and every lib it sources) injects into a spawned pool member ---"

PROBE_KEYS=""
_probe_rc=0
PROBE_KEYS="$(run_all_injected_env_keys "$SCRIPT_DIR/run_all.sh")" || _probe_rc=$?

assert "run_all.sh member-env probe ran (non-vacuity) [rc=$_probe_rc]" \
    test "$_probe_rc" -eq 0

assert "run_all.sh member-env probe contains DF_VERIFY_ROLE (probe sanity: run_all.sh's own pool role normalization)" \
    plan_match "$PROBE_KEYS" '^DF_VERIFY_ROLE$'

echo "run_all.sh injects: ${PROBE_KEYS//$'\n'/ }"

# $(...) strips the trailing newline: re-terminate a non-empty result so it
# concatenates line-wise like the other *_KEYS below.
[ -z "$PROBE_KEYS" ] || PROBE_KEYS+=$'\n'

while IFS= read -r _probe_key; do
    [ -z "$_probe_key" ] && continue
    note_origin "$_probe_key" "tests/infra/run_all.sh member-env probe"
done <<< "$PROBE_KEYS"

# ---------------------------------------------------------------------------
# Derivation (source 4 of 5): the orchestrator systemd unit's Environment=
# (task 10716). Every *.conf drop-in reify tracks under
# deploy/systemd/orchestrator-reify.service.d/ is merged into the unit the
# orchestrator runs as (scripts/install-warm-lane-units.sh copies it
# verbatim), and dark-factory hands that process environment to verify.
# Read from the tracked files, never `systemctl show`, so the verdict is the
# same on every host; systemd_unit_env.py fails closed on any directive whose
# keys the tracked text cannot answer. Each key's origin is the file:line of
# the assignment that left it in effect.
# ---------------------------------------------------------------------------
echo ""
echo "--- Derivation (4/5): orchestrator systemd unit Environment= (deploy/systemd/orchestrator-reify.service.d) ---"

UNIT_ENV_LINES=""
_unit_rc=0
UNIT_ENV_LINES="$(python3 "$SCRIPT_DIR/systemd_unit_env.py" "$REPO_ROOT/deploy/systemd/orchestrator-reify.service.d")" || _unit_rc=$?

assert "orchestrator unit Environment= parse succeeded (non-vacuity; systemd_unit_env.py's diagnostic is on stderr above) [rc=$_unit_rc]" \
    test "$_unit_rc" -eq 0

UNIT_ENV_KEYS=""
while IFS=$'\t' read -r _unit_key _unit_site; do
    [ -z "$_unit_key" ] && continue
    UNIT_ENV_KEYS+="$_unit_key"$'\n'
    note_origin "$_unit_key" "${_unit_site#"$REPO_ROOT/"}"
done <<< "$UNIT_ENV_LINES"

assert "orchestrator unit Environment= contains REIFY_LANE_LEAK_STATUS_CMD (parse sanity)" \
    kv_key_member REIFY_LANE_LEAK_STATUS_CMD "$UNIT_ENV_KEYS"

# ---------------------------------------------------------------------------
# Derivation (source 5 of 5): what verify hands the run_all.sh step while a
# test-unit cache session is open (task 12931). Read from the constant the
# planner package names those variables by; test_verify_test_units.py holds the
# step's env to it.
# ---------------------------------------------------------------------------
echo ""
echo "--- Derivation (5/5): what verify hands the run_all.sh step in a test-unit cache session (testunits.INFRA_HAND_OVER) ---"

HAND_OVER_KEYS=""
_hand_over_rc=0
HAND_OVER_KEYS="$(python3 -I -B -c '
import sys
sys.path.insert(0, sys.argv[1])
from reify_verify import testunits
print(*testunits.INFRA_HAND_OVER, sep="\n")
' "$REPO_ROOT/scripts")" || _hand_over_rc=$?

assert "testunits.INFRA_HAND_OVER was read (non-vacuity) [rc=$_hand_over_rc]" \
    test "$_hand_over_rc" -eq 0

assert "testunits.INFRA_HAND_OVER contains DF_VERIFY_UNITS (read sanity)" \
    kv_key_member DF_VERIFY_UNITS "$HAND_OVER_KEYS"

[ -z "$HAND_OVER_KEYS" ] || HAND_OVER_KEYS+=$'\n'

while IFS= read -r _hand_over_key; do
    [ -z "$_hand_over_key" ] && continue
    note_origin "$_hand_over_key" "scripts/reify_verify/testunits.py"
done <<< "$HAND_OVER_KEYS"

# ---------------------------------------------------------------------------
# LIVE_KEYS: sort-unique union of all five injection sources. LIVE_KV mirrors
# the union of the two greppable sources at the KEY=VALUE level so the
# hostile-ambient loop below can look up a live value for a verify_env-only
# ledger var, not just a plan-line one. The probe yields keys only, and no
# HOSTILE_LOOP_KEYS entry is probe-only, unit-only or handed over by verify
# alone, so LIVE_KV needs nothing from those three.
# ---------------------------------------------------------------------------
LIVE_KV="${PLAN_LINE_KV}${VERIFY_ENV_KV}"
LIVE_KEYS="$(sort -u <<< "${PLAN_LINE_KEYS}${VERIFY_ENV_KEYS}${PROBE_KEYS}${UNIT_ENV_KEYS}${HAND_OVER_KEYS}")"

# ---------------------------------------------------------------------------
# Ledger: tests/infra/run-all-ambient-vars.manifest. Each row is `<KEY>` or
# `<KEY> strip`; comment/blank lines are skipped, mirroring
# run-all-classification-lib.sh's manifest-reading convention. The
# disposition is parsed here, once: MANIFEST_KEYS holds every key (so
# set-equality and ambient_isolation_check_one's unset list see them all),
# MANIFEST_STRIP_KEYS the strip rows. Any other row shape fails closed.
# ---------------------------------------------------------------------------
echo ""
echo "--- Ledger: tests/infra/run-all-ambient-vars.manifest ---"

MANIFEST_KEYS=""
MANIFEST_STRIP_KEYS=""
while IFS= read -r _line; do
    case "$_line" in
        ''|'#'*) continue ;;
    esac
    read -r _row_key _row_disposition _row_extra <<< "$_line"
    case "${_row_disposition:-}:${_row_extra:-}" in
        ':') ;;
        'strip:') MANIFEST_STRIP_KEYS+="$_row_key"$'\n' ;;
        *)
            assert "run-all-ambient-vars.manifest row '$_line' is \`<KEY>\` or \`<KEY> strip\`" false
            continue
            ;;
    esac
    MANIFEST_KEYS+="$_row_key"$'\n'
done < "$MANIFEST"

assert "run-all-ambient-vars.manifest declares at least one var" \
    test -n "$MANIFEST_KEYS"

# Full set-equality guard (upgraded from the step-1 plan-line-only subset
# guard, task 5152): every LIVE var (the union of all five sources) must be
# declared in the ledger, AND every ledger var must still be part of the
# LIVE set -- together these two directions are full set equality, so a var
# newly injected by any source without a matching ledger entry, or a
# stale ledger entry for a var no longer injected by any source, fails
# this guard by construction (task 5152 design decision: equality, not mere
# subset).
while IFS= read -r _live_key; do
    [ -z "$_live_key" ] && continue
    assert "live var $_live_key [injected by: ${LIVE_ORIGIN["$_live_key"]}] is declared in run-all-ambient-vars.manifest (add it there)" \
        kv_key_member "$_live_key" "$MANIFEST_KEYS"
done <<< "$LIVE_KEYS"

while IFS= read -r _manifest_key; do
    [ -z "$_manifest_key" ] && continue
    assert "run-all-ambient-vars.manifest's $_manifest_key is still part of the live injected set (remove if stale)" \
        kv_key_member "$_manifest_key" "$LIVE_KEYS"
done <<< "$MANIFEST_KEYS"

# ---------------------------------------------------------------------------
# Strip rows, proved behaviourally (task 10716): run_all_stripped_env_keys
# spawns the real run_all.sh with every strip-row key set to a sentinel and
# reports which the member never saw.
# ---------------------------------------------------------------------------
if [ -n "$MANIFEST_STRIP_KEYS" ]; then
    echo ""
    echo "--- Strip rows: run_all.sh removes each before spawning a member ---"

    STRIPPED_KEYS=""
    _strip_rc=0
    STRIPPED_KEYS="$(run_all_stripped_env_keys "$SCRIPT_DIR/run_all.sh" "$MANIFEST_STRIP_KEYS")" || _strip_rc=$?

    assert "run_all.sh strip probe ran (non-vacuity) [rc=$_strip_rc]" \
        test "$_strip_rc" -eq 0

    while IFS= read -r _strip_key; do
        [ -z "$_strip_key" ] && continue
        assert "run_all.sh strips $_strip_key before spawning a member, as its 'strip' row in run-all-ambient-vars.manifest records" \
            kv_key_member "$_strip_key" "$STRIPPED_KEYS"
    done <<< "$MANIFEST_STRIP_KEYS"
fi

# ---------------------------------------------------------------------------
# Hostile-ambient RE-RUN allow-list (task 5152 reviewer follow-up): vars
# with a matching knob-UNSET sub-case in a RUN_ALL_SUITES member. Deliberate
# SUBSET of MANIFEST_KEYS, not the full ledger -- see the "Coverage-shape
# note" above for why re-running the real ~103-test suite for every ledger
# var would pay ~8x the wall-clock cost of this one real sub-case for no
# additional isolation-bug coverage. The full-ledger set-equality guard
# above is unaffected and still closes the drift gap for every var
# regardless of this allow-list.
#
# Extend this list only when a var gains a genuine knob-UNSET sub-case in
# any RUN_ALL_SUITES member (i.e. a sub-case whose assertions would actually differ
# between "unset" and "ambiently inherited").
# ---------------------------------------------------------------------------
HOSTILE_LOOP_KEYS=$'REIFY_RUN_ALL_EXCLUDE_HOST_INFRA\n'

while IFS= read -r _hkey; do
    [ -z "$_hkey" ] && continue
    assert "hostile-ambient allow-list var $_hkey is present in run-all-ambient-vars.manifest" \
        kv_key_member "$_hkey" "$MANIFEST_KEYS"
done <<< "$HOSTILE_LOOP_KEYS"

# ---------------------------------------------------------------------------
# RUN_ALL_SUITES is the set of suites the hostile loop drives (task 8696).
# ambient_isolation_check_one SKIP-passes a target that is red in both of its
# runs, and a missing file is red in both, so a bare list would hide a listed
# suite that does not exist, a satellite added later but not listed, and a
# suite that stopped sourcing the shared preamble (and so lost its flaky-ledger
# isolation). One set-equality assertion names all three: the sorted list must
# equal the sorted basenames of the test_*.sh files with a code line sourcing
# run_all_test_preamble_lib.sh.
# ---------------------------------------------------------------------------
RUN_ALL_SUITES_LISTED="$(printf '%s\n' "${RUN_ALL_SUITES[@]}" | LC_ALL=C sort)"
RUN_ALL_SUITES_SOURCING=""
while IFS= read -r _suite_path; do
    [ -z "$_suite_path" ] && continue
    RUN_ALL_SUITES_SOURCING+="${_suite_path##*/}"$'\n'
done <<< "$(grep -lE '^[[:space:]]*(source|\.)[[:space:]].*run_all_test_preamble_lib\.sh' "$SCRIPT_DIR"/test_*.sh || true)"
RUN_ALL_SUITES_SOURCING="$(LC_ALL=C sort <<< "${RUN_ALL_SUITES_SOURCING%$'\n'}")"

if [ "$RUN_ALL_SUITES_LISTED" = "$RUN_ALL_SUITES_SOURCING" ]; then
    assert "RUN_ALL_SUITES equals the test_*.sh files that source run_all_test_preamble_lib.sh" true
else
    assert "RUN_ALL_SUITES equals the test_*.sh files that source run_all_test_preamble_lib.sh (listed: ${RUN_ALL_SUITES_LISTED//$'\n'/ }; sourcing: ${RUN_ALL_SUITES_SOURCING//$'\n'/ })" false
fi

# ---------------------------------------------------------------------------
# Hostile-ambient RE-RUN loop: for each allow-listed var and each suite in
# RUN_ALL_SUITES, delegate to ambient_isolation_check_one
# (run_all_ambient_isolation_lib.sh). It runs the REAL suite with every ledger
# var unset and just that one var exported to its live value -- the same shape
# dark-factory-orchestrator.yaml's verify_env / the run_all.sh plan line's
# prefix env produce -- with `unset` + `export` + the nested `bash <suite>`
# all inside a `$( ... )` subshell, so none of it leaks back out. On a
# hostile-RED run it additionally runs a CLEAN-env baseline to separate a
# genuine ambient-isolation bug (baseline green -> FAIL) from a derivative
# pre-existing failure of the suite (baseline red -> distinct SKIP marker,
# verdict 0; task 5259 / W4c). The lib's green-check is an anchored line match
# (not a substring grep) so an inner mock's own "0 failed"-shaped output could
# never false-pass -- only the nested suite's OWN test_summary line qualifies.
# ---------------------------------------------------------------------------
echo ""
echo "--- Hostile-ambient re-run loop: each RUN_ALL_SUITES member under each allow-listed var, ambiently ---"

while IFS= read -r _key; do
    [ -z "$_key" ] && continue

    _val="$(kv_lookup "$LIVE_KV" "$_key")" || {
        echo "ERROR: no live value found for allow-listed var $_key (checked plan-line + verify_env KV)"
        exit 1
    }

    for _suite in "${RUN_ALL_SUITES[@]}"; do
        # The lib's SKIP/FAIL marker text names the family, not the suite, so
        # this header says which suite the verdict below belongs to.
        echo ""
        echo "--- hostile-ambient: $_suite under $_key=$_val ---"

        # Delegate the hostile+baseline decision to the sourceable lib (task 5259).
        # It prints the PASS/SKIP/FAIL verdict line (incl. the distinct baseline-red
        # SKIP marker) to stdout — landing in run_all's captured log — and returns
        # the verdict via exit code (0 = PASS/SKIP, 1 = genuine isolation bug). A
        # derivative failure of the suite therefore yields rc 0 here, so run_all's
        # exit-code classifier names only that suite, not this guard too (W4c).
        _check_rc=0
        ambient_isolation_check_one "$SCRIPT_DIR/$_suite" "$_key" "$_val" "$MANIFEST_KEYS" || _check_rc=$?

        assert "$_suite has no ambient-isolation bug for $_key (SKIPs distinctly if the baseline is independently red) [rc=$_check_rc]" \
            test "$_check_rc" -eq 0
    done
done <<< "$HOSTILE_LOOP_KEYS"

test_summary
