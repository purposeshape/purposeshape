#!/usr/bin/env bash
# tests/infra/cpu_gov_cycle_lib.sh — the per-run substrate the cpu-load-
# governance ROW cycles of tests/infra/test_cpu_load_governance.sh share: the
# run lifecycle (cpu_gov_cycle_begin and its EXIT-trap teardown _cleanup_all)
# and the confined-quota derivation (_row4_confine_*).
#
# Sourced, never run.  It sources govtest_slice_reaper_lib.sh beside it and
# resolves scripts/lib_cgroup.sh from its own location, so it reads no global
# of the suite that sources it.  Unit-tested alone by
# tests/infra/test_cpu_gov_cycle_lib.py.

# Source guard — prevent double-sourcing (mirrors govtest_slice_reaper_lib.sh).
if [ "${_REIFY_CPU_GOV_CYCLE_LIB_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_CPU_GOV_CYCLE_LIB_SOURCED=1

_CPU_GOV_CYCLE_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
_CPU_GOV_CYCLE_LIB_CGROUP="$(cd "$_CPU_GOV_CYCLE_LIB_DIR/../.." && pwd)/scripts/lib_cgroup.sh"

# MANDATORY: _cleanup_all's slice teardown lives there.
[ -f "$_CPU_GOV_CYCLE_LIB_DIR/govtest_slice_reaper_lib.sh" ] || {
    echo "ERROR: govtest_slice_reaper_lib.sh not found at $_CPU_GOV_CYCLE_LIB_DIR/govtest_slice_reaper_lib.sh" >&2
    return 1 2>/dev/null || exit 1
}
# shellcheck source=tests/infra/govtest_slice_reaper_lib.sh
source "$_CPU_GOV_CYCLE_LIB_DIR/govtest_slice_reaper_lib.sh"

# cpu_gov_cycle_begin — start this run: a fresh WORK dir, empty pid
# registries (_ALL_MIX_PIDS for ROW2_3's mix, _ROW4_BURN_PIDS for ROW4 burns
# not yet stopped), and `trap _cleanup_all EXIT` in the calling shell.  Call
# it before anything that creates a unit or a process, so teardown covers it.
cpu_gov_cycle_begin() {
    WORK="$(mktemp -d)"
    _ALL_MIX_PIDS=""
    _ROW4_BURN_PIDS=""
    trap '_cleanup_all' EXIT
}

# _cleanup_all — the EXIT teardown: kill every registered mix and burn pid,
# stop this run's private govtest slices (children first, then the
# confined-quota parent, the order govtest_slice_units lists them in), remove
# WORK.  Slice teardown is
# UNCONDITIONAL: the unit names derive from $$ alone, and stopping a slice
# that never started is a harmless no-op, so there is nothing to track.  The
# ROW4 burns run outside the govtest slices, so the slice stop cannot reach
# them; they are killed by pid.
_cleanup_all() {
    # Acts only in the shell that installed the EXIT trap: a launch clone TERMed before exec runs it too (task 10124).
    # Keep this a [[ ]] or-list: [ ] and if-forms run the body anyway in some clones; see Cycle CLEANUP-CLONE.
    [[ "${BASHPID:-$$}" == "$$" ]] || return 0
    if [ -n "${_ALL_MIX_PIDS:-}" ]; then
        for _cpid in ${_ALL_MIX_PIDS}; do
            kill "$_cpid" 2>/dev/null || true
        done
    fi
    if [ -n "${_ROW4_BURN_PIDS:-}" ]; then
        for _cpid in ${_ROW4_BURN_PIDS}; do
            kill "$_cpid" 2>/dev/null || true
        done
    fi
    govtest_slice_teardown "$$"
    rm -rf "$WORK"
}

# Confined-quota derivation (H5, task 4926): the shared parent slice's
# CPUQuota, the per-role confined worker count, and the pin list, all sized by
# the fixed REIFY_CPU_GOV_TEST_CONFINE_CORES knob, never nproc (anti-#4901).
# The quota bounds the subtree's aggregate footprint while each child scope
# keeps cpu.max=max (C-G1); per-worker pinning (cpu_load_fixture.sh
# --pin-cpus) is what makes the two roles co-resident on every listed CPU, so
# cpu.weight arbitrates between them.
#
# _row4_confine_cores/_row4_confine_quota/_row4_confine_workers are pure (no
# I/O beyond the fixed knob read, never nproc) so CONFINE-2's
# nproc-independence check can invoke them directly under a faked nproc.
# _row4_confine_cpus additionally reads ONLY this process's own
# Cpus_allowed_list (never nproc), so the same faked-nproc idiom applies.
_row4_confine_cores() {
    # Fixed scale-invariant knob — NEVER derived from nproc (anti-#4901: a
    # measurement-footprint bound, not an admission count).
    echo "${REIFY_CPU_GOV_TEST_CONFINE_CORES:-2}"
}
_row4_confine_quota() {
    local cores
    cores="$(_row4_confine_cores)"
    echo "$(( cores * 100 ))%"
}
_row4_confine_workers() {
    # Bounded per-role confined worker count derives from confine-cores, NOT
    # nproc — so 2×workers ≈ 2×confine-cores oversubscribes the confined cap
    # regardless of host size (mirrors ROW4-1's full-box "_ROW4_W=nproc"
    # oversubscription idiom, scaled down to the confined budget).
    _row4_confine_cores
}
# _row4_expand_cpu_list <list>
#   Expands a CPU list of ids and N-M ranges ("0-3,7,9-10") into one decimal id
#   per line.  Returns 1 for anything else — an empty or non-numeric entry, a
#   descending range, a stride — with whatever it had expanded so far on stdout,
#   so a caller must discard the output when it fails.
_row4_expand_cpu_list() {
    awk -v list="$1" 'BEGIN {
        n = split(list, entry, ",")
        for (i = 1; i <= n; i++) {
            if (entry[i] ~ /^[0-9]+$/) { print entry[i] + 0; continue }
            if (split(entry[i], bound, "-") == 2 &&
                    bound[1] ~ /^[0-9]+$/ && bound[2] ~ /^[0-9]+$/ &&
                    bound[1] + 0 <= bound[2] + 0) {
                for (cpu = bound[1] + 0; cpu <= bound[2] + 0; cpu++) print cpu
                continue
            }
            malformed = 1
        }
        exit malformed
    }'
}
_row4_confine_cpus() {
    # Confined burn pin list (esc-4926-3 ruling): the LAST confine-cores CPUs
    # of this process's OWN allowed set, comma-joined as SINGLE ids — every
    # worker is pinned to one of them (cpu_load_fixture.sh --pin-cpus takes ids
    # and commas only), and the same list serves `taskset -c` for the launcher.
    # SHARED, not per-run: concurrent pool runs deliberately derive the SAME
    # list — cross-run contention on the pair deepens per-CPU co-residency
    # and empirically improves ratio convergence (0.74 shared vs 0.69
    # disjoint), while bounding the whole pool's aggregate ROW4 footprint to
    # ~confine-cores CPUs.  Derived at runtime from the affinity mask — never
    # a frozen CPU-id list, never nproc (anti-#4901).  Empty output = mask
    # unreadable (caller must SKIP, not fall back to unpinned: unpinned is a
    # guaranteed ~50/50 false-RED).  The LAST CPUs (not the first) avoid
    # cpu0-adjacent housekeeping/IRQ bias.
    if [ -n "${REIFY_CPU_GOV_TEST_CONFINE_CPUS:-}" ]; then
        # The override is an operator's value, so it is expanded to single ids
        # here and refused if it is not a CPU list at all: handed on as it
        # stands, a range or a typo only surfaces as a fixture that never
        # reports ready.  Exit 64 aborts the suite (set -e) at the hoisted
        # _ROW4_CONFINE_CPUS assignment, before any guard that uses the list.
        local override_ids
        if ! override_ids="$(_row4_expand_cpu_list "$REIFY_CPU_GOV_TEST_CONFINE_CPUS")"; then
            echo "ERROR: REIFY_CPU_GOV_TEST_CONFINE_CPUS must list CPU ids and ascending N-M ranges, e.g. 30,31 or 30-31 (got '${REIFY_CPU_GOV_TEST_CONFINE_CPUS}')" >&2
            return 64
        fi
        echo "${override_ids//$'\n'/,}"
        return 0
    fi
    local want mask
    want="$(_row4_confine_cores)"
    mask="$(awk '/^Cpus_allowed_list/{print $2}' /proc/self/status 2>/dev/null)"
    [ -z "$mask" ] && return 0
    # Keep the last $want ids of the expanded mask; comma-join.
    _row4_expand_cpu_list "$mask" | tail -n "$want" | paste -sd, -
}
# _row4_confine_apply_quota <parent_slice> <quota>
#   Best-effort: vivify the parent slice, then set its CPUQuota as a runtime
#   property, through lib_cgroup.sh's shared setter
#   cgroup_set_slice_runtime_property.  NEVER applied to the child
#   scope/slice (that stays cpu.max=max, C-G1) — only ever to the shared
#   parent, confining the whole subtree's footprint.
_row4_confine_apply_quota() {
    (
        # shellcheck source=scripts/lib_cgroup.sh
        source "$_CPU_GOV_CYCLE_LIB_CGROUP" 2>/dev/null
        cgroup_set_slice_runtime_property "$1" "CPUQuota=$2"
    ) || true
}
