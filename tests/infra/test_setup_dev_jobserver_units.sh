#!/usr/bin/env bash
# Grep-the-source checks that scripts/setup-dev.sh's reify-jobserver units and
# scripts/verify.sh's owner probe agree with scripts/jobserver-balancer.py.
# Hermetic: no systemctl, no daemon. Block numbers follow
# test_jobserver_balancer.sh's sequence.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

SETUP_DEV="$REPO_ROOT/scripts/setup-dev.sh"
BALANCER="$REPO_ROOT/scripts/jobserver-balancer.py"
VERIFY_SH="$REPO_ROOT/scripts/verify.sh"

echo "=== setup-dev.sh / verify.sh jobserver source checks ==="

# ──────────────────────────────────────────────────────────────────────────────
# Block 5: setup-dev.sh reify-jobserver.service unit rewrite (test-5)
#   Grep-the-source validation — no systemctl, no live service restart.
#   Mirrors the test_setup_dev_no_ldconfig.sh pattern.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 5: setup-dev.sh jobserver unit rewrite (grep-the-source) ---"

# 5a: ExecStart runs the daemon via ${repo_dir}/scripts/jobserver-balancer.py
assert "ExecStart references scripts/jobserver-balancer.py (new daemon)" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'scripts/jobserver-balancer.py'"

# 5b: old single-pool seeder is GONE — no 'sleep infinity' in an uncommented line
#     inside the jobserver unit context
assert "old 'sleep infinity' seeder line is absent (uncommented)" \
    bash -c "! grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'sleep infinity'"

# 5c: old printf seeder is GONE
assert "old 'printf %%032s' seeder is absent (uncommented)" \
    bash -c "! grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF '%%032s'"

# 5d: ExecStopPost removes the MERGE FIFO path
assert "ExecStopPost references reify-jobserver-merge in setup-dev.sh" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'reify-jobserver-merge'"

# 5e: ExecStopPost removes the TASK FIFO path
assert "ExecStopPost references reify-jobserver-task in setup-dev.sh" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'reify-jobserver-task'"

# 5f: PartOf=orchestrator-reify.service is retained
assert "PartOf=orchestrator-reify.service is retained" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'PartOf=orchestrator-reify.service'"

# 5g: Restart=on-failure is retained
assert "Restart=on-failure is retained" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'Restart=on-failure'"

# 5h: chmod +x includes jobserver-balancer.py
assert "chmod +x line includes jobserver-balancer.py" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'jobserver-balancer.py'"

# ──────────────────────────────────────────────────────────────────────────────
# Block 6: canary timer re-enabled in setup-dev.sh (test-6, η/4521 lockstep)
#   Grep-the-source, hermetic — no systemctl.  Mirrors the test-5 pattern.
#
#   γ/4517 rewrote the canary for the dual-FIFO pools (jobserver-canary.sh
#   now tracks both /tmp/reify-jobserver-{merge,task}); η/4521 proved the
#   end-to-end acceptance criteria (a)–(d) before landing.  The timer is now
#   safe to re-enable: it is added to the `enable --now` line and the
#   previous `disable --now reify-jobserver-canary.timer` line is removed.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 6: canary timer re-enabled in setup-dev.sh (grep-the-source) ---"

# 6a: An uncommented 'enable --now' line lists reify-jobserver-canary.timer
assert "reify-jobserver-canary.timer in 'enable --now' (γ dual-pool canary live)" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -F 'enable --now' | grep -qF 'reify-jobserver-canary.timer'"

# 6b: NO uncommented 'disable --now reify-jobserver-canary.timer' line remains
assert "no uncommented 'disable --now reify-jobserver-canary.timer' line (stale neutralizer removed)" \
    bash -c "! ( grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'disable --now reify-jobserver-canary.timer' )"

# 6c: GUARD — the dual-pool daemon is still auto-enabled (timer re-enable
#     must not have accidentally removed the daemon from 'enable --now')
assert "reify-jobserver.service still in 'enable --now' (daemon remains enabled)" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -F 'enable --now' | grep -qF 'reify-jobserver.service'"

# ──────────────────────────────────────────────────────────────────────────────
# Block 17: setup-dev.sh reify-jobserver.service held-back state file cleanup
#   Grep-the-source assertions (Block 5/6 pattern — hermetic, no systemctl).
#
#   (a) An uncommented ExecStartPre line in the reify-jobserver unit rm's
#       /tmp/reify-jobserver-held-back (cleans stale reservoir on restart).
#   (b) An uncommented ExecStopPost line rm's /tmp/reify-jobserver-held-back
#       (clean shutdown; stale count must not mask a real leak on next start).
#   (c) The reify-jobserver.service Description (or an adjacent comment) mentions
#       "pressure-reactive" or "load-aware" admission.
#
#   GUARD: the addition must not have clobbered the existing lines:
#     (d) ExecStart=jobserver-balancer.py still present
#     (e) ExecStopPost still references reify-jobserver-merge (orig FIFO)
#     (f) ExecStopPost still references reify-jobserver-task (orig FIFO)
#
#   RED: setup-dev.sh not yet updated → (a)/(b)/(c) fail.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 17: setup-dev.sh: ExecStartPre/StopPost rm held-back + Description ---"

# 17a: an uncommented ExecStartPre line rm's reify-jobserver-held-back
assert "17a: ExecStartPre rm's reify-jobserver-held-back (stale cleanup on restart)" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -F 'ExecStartPre' | grep -qF 'reify-jobserver-held-back'"

# 17b: an uncommented ExecStopPost line rm's reify-jobserver-held-back
assert "17b: ExecStopPost rm's reify-jobserver-held-back (clean shutdown)" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -F 'ExecStopPost' | grep -qF 'reify-jobserver-held-back'"

# 17c: Description (or comment near the unit) mentions pressure-reactive or load-aware
assert "17c: unit Description mentions pressure-reactive or load-aware admission" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -iE 'pressure.reactive|load.aware'"

# 17d: GUARD — ExecStart=jobserver-balancer.py not clobbered
assert "17d: GUARD — ExecStart still references scripts/jobserver-balancer.py" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'scripts/jobserver-balancer.py'"

# 17e: GUARD — ExecStopPost reify-jobserver-merge line still present
assert "17e: GUARD — ExecStopPost still references reify-jobserver-merge (orig FIFO)" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -F 'ExecStopPost' | grep -qF 'reify-jobserver-merge'"

# 17f: GUARD — ExecStopPost reify-jobserver-task line still present
assert "17f: GUARD — ExecStopPost still references reify-jobserver-task (orig FIFO)" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -F 'ExecStopPost' | grep -qF 'reify-jobserver-task'"

# ──────────────────────────────────────────────────────────────────────────────
# Block 19 (setup-dev): .owner/.owner.tmp sidecar cleanup
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 19 (setup-dev): .owner/.owner.tmp sidecar cleanup ---"

# setup-dev.sh: ExecStartPre/ExecStopPost reference the new .owner sidecars
# (grep-the-source, mirrors Block 5's pattern).
assert "setup-dev.sh ExecStartPre/ExecStopPost reference the .owner sidecar cleanup" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'reify-jobserver-merge.owner'"

# Amendment (task 5146 review comment 2): write_owner_stamp()'s tmp+rename
# sidecar ("${fifo}.owner.tmp") must also be covered by setup-dev.sh's
# ExecStartPre/ExecStopPost rm lines, so a tmp file orphaned by a mid-flight
# write/rename failure can never survive a clean service restart either.
assert "setup-dev.sh ExecStartPre/ExecStopPost reference the .owner.tmp sidecar cleanup" \
    bash -c "grep -Ev '^[[:space:]]*#' '$SETUP_DEV' | grep -qF 'reify-jobserver-merge.owner.tmp'"

# ──────────────────────────────────────────────────────────────────────────────
# Block 23: boot_id proc-path coherence guard (test-23, task 5146 review
#   comment 4, round 3)
#
#   verify.sh's _jobserver_owner_live() reads /proc/sys/kernel/random/boot_id
#   as an inline literal, while jobserver-balancer.py names the same path via
#   the BOOT_ID_PROC_PATH constant. Both MUST read the same file for the "-"
#   fail-open sentinel and the boot-id comparison to stay coherent across
#   this cross-language contract — there is no compiler/typechecker to
#   enforce it, so a plain grep-the-source guard (Block 5 pattern) is the
#   only thing that would catch one side silently drifting from the other.
# ──────────────────────────────────────────────────────────────────────────────
echo ""
echo "--- Block 23: boot_id proc-path coherence guard (grep-the-source) ---"

assert "jobserver-balancer.py BOOT_ID_PROC_PATH literal is /proc/sys/kernel/random/boot_id" \
    bash -c "grep -Ev '^[[:space:]]*#' '$BALANCER' | grep -qF '/proc/sys/kernel/random/boot_id'"

assert "verify.sh _jobserver_owner_live() reads the same /proc/sys/kernel/random/boot_id path" \
    bash -c "grep -Ev '^[[:space:]]*#' '$VERIFY_SH' | grep -qF '/proc/sys/kernel/random/boot_id'"

test_summary
