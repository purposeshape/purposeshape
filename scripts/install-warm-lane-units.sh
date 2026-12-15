#!/usr/bin/env bash
# scripts/install-warm-lane-units.sh — Install warm-lane systemd user units.
#
# Copies the tracked reify-warm-lane.service unit and the
# orchestrator-reify.service.d/warm-lane.conf drop-in into the user systemd
# directory, then daemon-reloads and enables the unit for boot-persistence.
#
# Called by scripts/setup-dev.sh when REIFY_PROVISION_WARM_LANES=1.
# Standalone installer, hermetically testable (mirror of setup-main-gate-worktree-config.sh).
#
# Fail-open: if no systemd --user bus is available, prints a warning and exits 0
# (no daemon-reload or enable attempted — safe to call in non-systemd environments).
# Idempotent: each run re-renders from the tracked sources, mkdir -p is safe,
# systemctl enable is idempotent.
#
# Stage, then install: every file is rendered into a staging dir inside the
# unit dir, and its ExecStart pin checked there. Only when every pin passes are
# the staged files moved over the installed names (a same-filesystem rename
# each). A refused install therefore replaces no installed file, so no later
# daemon-reload or reboot can put a half-installed or unpinned unit live.
#
# ExecStart hardening (task #4720): after copying the tracked unit, the installer
# rewrites the staged unit's ExecStart line to pin the three explicit flags:
#   --img  /media/leo/data_lv_1/leo/reify-warm-lanes.img
#   --size-gib  4096
#   --mount  /home/leo/src/warm-lanes
# The tracked unit keeps its bare "ExecStart=.../provision-warm-lane-fs.sh" line
# (no flags) — this is intentional.  The rewrite happens on the staged copy
# only, and is idempotent: each run stages the bare tracked unit afresh, and the
# sed pattern's trailing .* strips any pre-existing flags before re-appending.
# This decouples the deployed boot unit from future script-default drift — the
# footgun this task closes.
#
# Usage:
#   scripts/install-warm-lane-units.sh
#
# Environment:
#   XDG_CONFIG_HOME   Override user config dir (default: $HOME/.config)
#
# Exits 0 on success or when the bus is absent (fail-open).
# Exits non-zero if a file copy fails or daemon-reload/enable fails (real errors).

set -euo pipefail

# ── helpers ───────────────────────────────────────────────────────────────────
_info()  { echo "[install-warm-lane-units] INFO:  $*" >&2; }
_ok()    { echo "[install-warm-lane-units] OK:    $*" >&2; }
_warn()  { echo "[install-warm-lane-units] WARN:  $*" >&2; }

# ── CLI guard ─────────────────────────────────────────────────────────────────
if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
    echo "Usage: $(basename "$0")" >&2
    echo "" >&2
    echo "  Install warm-lane systemd user units (fail-open, idempotent)." >&2
    echo "  Copies deploy/systemd/reify-warm-lane.service and" >&2
    echo "  deploy/systemd/orchestrator-reify.service.d/warm-lane.conf" >&2
    echo "  into \${XDG_CONFIG_HOME:-\$HOME/.config}/systemd/user/, then" >&2
    echo "  runs systemctl --user daemon-reload and enable." >&2
    exit 0
fi

if [ $# -gt 0 ]; then
    echo "$(basename "$0"): unexpected argument: $1" >&2
    echo "Usage: $(basename "$0")" >&2
    exit 2
fi

# ── resolve paths ─────────────────────────────────────────────────────────────
_SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# REIFY_TEST_REPO_ROOT allows hermetic tests to point the installer at a temp tree
# (e.g. to exercise the pre-flight failure path) without touching the real repo.
REPO_ROOT="${REIFY_TEST_REPO_ROOT:-$(cd "$_SCRIPT_DIR/.." && pwd)}"

UNIT_SRC="$REPO_ROOT/deploy/systemd/reify-warm-lane.service"
DROPIN_SRC="$REPO_ROOT/deploy/systemd/orchestrator-reify.service.d/warm-lane.conf"
GC_SERVICE_SRC="$REPO_ROOT/deploy/systemd/reify-warm-lane-gc.service"
GC_TIMER_SRC="$REPO_ROOT/deploy/systemd/reify-warm-lane-gc.timer"
HEALTH_SERVICE_SRC="$REPO_ROOT/deploy/systemd/reify-warm-base-health.service"

UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DROPIN_DIR="$UNIT_DIR/orchestrator-reify.service.d"

# ── pinned ExecStart flags (task #4720 hardening) ─────────────────────────────
# Hardcoded here by design: the deployed boot unit must be immune to future drift
# in provision-warm-lane-fs.sh's defaults — re-installing must NOT silently derive
# whatever the script default happens to be.  These values coincide with the script
# defaults today but are intentionally independent going forward.
WARM_LANE_IMG="/media/leo/data_lv_1/leo/reify-warm-lanes.img"
WARM_LANE_SIZE_GIB=4096
WARM_LANE_MOUNT="/home/leo/src/warm-lanes"

# Pinned --mount flag for the GC sweep service (task #4863).
# The tracked GC service has a bare ExecStart; the installer pins the exact
# worktrees base path so the timer is immune to future default drift.
GC_SWEEP_MOUNT="/home/leo/src/warm-lanes/worktrees"
# Which script the GC pin applies to (task 5613): dark-factory's relocated sweep,
# named by its repo-relative suffix only. The tracked unit owns the absolute DF
# path; the installer refuses a tracked unit whose ExecStart names anything else.
GC_SWEEP_SCRIPT_SUFFIX="orchestrator/scripts/warm-lane/warm-lane-gc-sweep.sh"
# ERE-escaped once, for both the sed pin and its post-condition.
GC_SWEEP_SCRIPT_SUFFIX_RE="$(printf '%s' "$GC_SWEEP_SCRIPT_SUFFIX" | sed 's/[][\.*^$+?(){}|]/\\&/g')"

# Pinned --mount flag for the warm-base-health unit (task #4988). The tracked
# unit has a bare ExecStart; the installer pins the same mount-point value
# used by reify-warm-lane.service so ensure-warm-base.sh's default-mount
# resolution is never relied upon in the deployed boot unit.
HEALTH_MOUNT="/home/leo/src/warm-lanes"

# ── pre-flight: source files must exist ──────────────────────────────────────
if [ ! -f "$UNIT_SRC" ]; then
    echo "ERROR: unit source not found: $UNIT_SRC" >&2
    exit 1
fi
if [ ! -f "$DROPIN_SRC" ]; then
    echo "ERROR: drop-in source not found: $DROPIN_SRC" >&2
    exit 1
fi
if [ ! -f "$GC_SERVICE_SRC" ]; then
    echo "ERROR: GC service source not found: $GC_SERVICE_SRC" >&2
    exit 1
fi
if [ ! -f "$GC_TIMER_SRC" ]; then
    echo "ERROR: GC timer source not found: $GC_TIMER_SRC" >&2
    exit 1
fi
if [ ! -f "$HEALTH_SERVICE_SRC" ]; then
    echo "ERROR: warm-base-health service source not found: $HEALTH_SERVICE_SRC" >&2
    exit 1
fi

# ── fail-open: no systemd --user bus → warn and skip ─────────────────────────
if ! systemctl --user show-environment &>/dev/null; then
    _warn "no systemd --user bus available — skipping warm-lane unit install (fail-open)"
    exit 0
fi

# ── linger advisory: boot-persistence requires user lingering ─────────────────
# Without `loginctl enable-linger <user>`, an enabled user unit starts only at
# first login — NOT at boot.  If the orchestrator host hasn't enabled lingering
# the boot-persistence goal is silently not achieved.  Warn; do not fail.
if command -v loginctl &>/dev/null; then
    _linger="$(loginctl show-user "$(id -un)" -p Linger --value 2>/dev/null || true)"
    if [ "$_linger" != "yes" ]; then
        _warn "user lingering is NOT enabled — reify-warm-lane.service will start"
        _warn "  at first login only, not at boot.  Enable once with:"
        _warn "    sudo loginctl enable-linger $(id -un)"
    fi
fi

# ── stage every file, pin and check it there ─────────────────────────────────
# The staging dir lives inside the unit dir so the moves below are renames on
# one filesystem. systemd loads no unit from it: a dot-named dir is no unit
# name. The EXIT trap removes it on refusal and after the moves alike.
mkdir -p "$UNIT_DIR"
STAGE_DIR="$(mktemp -d "$UNIT_DIR/.install-warm-lane-units.XXXXXX")"
trap 'rm -rf "$STAGE_DIR"' EXIT

_info "staging $UNIT_SRC"
cp "$UNIT_SRC" "$STAGE_DIR/"

# Pin explicit flags onto the STAGED unit's ExecStart (task #4720 hardening).
# The tracked unit keeps its bare "ExecStart=.../provision-warm-lane-fs.sh" line.
# The trailing '.*' strips any flags already on the line, so the sed is
# idempotent on its own.  Uses '|' delimiter to avoid escaping '/'.
sed -i -E "s|^(ExecStart=.*/provision-warm-lane-fs\.sh).*|\1 --img ${WARM_LANE_IMG} --size-gib ${WARM_LANE_SIZE_GIB} --mount ${WARM_LANE_MOUNT}|" \
    "$STAGE_DIR/reify-warm-lane.service"
# Post-condition: verify the pin was applied.  sed exits 0 even when the pattern
# matched nothing (e.g. the tracked unit's ExecStart path changed).  A silent
# no-op would re-introduce the very footgun this hardening closes, so fail loudly.
grep -q -- '--img ' "$STAGE_DIR/reify-warm-lane.service" \
    || { echo "ERROR: ExecStart pin did not apply — tracked unit ExecStart format may have drifted (provision-warm-lane-fs.sh path changed?); no installed unit was replaced" >&2; exit 1; }

_info "staging $DROPIN_SRC"
cp "$DROPIN_SRC" "$STAGE_DIR/"

# ── GC service and timer (task #4863 periodic backstop) ───────────────────────
_info "staging $GC_SERVICE_SRC"
cp "$GC_SERVICE_SRC" "$STAGE_DIR/"

# Pin explicit --mount flag onto the STAGED GC service ExecStart (task #4863).
# The tracked unit has a bare ExecStart naming dark-factory's relocated sweep at
# its absolute path (task 5613); we match only DF's script suffix and pin the
# host-specific worktrees path. Same sed-with-grep-postcondition idiom as the
# provision unit #4720 hardening. The trailing '.*' strips any pre-existing flag
# set, making this idempotent.
sed -i -E "s|^(ExecStart=.*/${GC_SWEEP_SCRIPT_SUFFIX_RE}).*|\1 --mount ${GC_SWEEP_MOUNT}|" \
    "$STAGE_DIR/reify-warm-lane-gc.service"
# Post-condition, anchored on the ExecStart directive line (task 5613): a
# whole-file grep for the flag also matches a comment, so it passed even when the
# sed matched nothing (e.g. a tracked unit reverted to reify's own sweep).
if ! grep -qE "^ExecStart=/.*/${GC_SWEEP_SCRIPT_SUFFIX_RE} --mount ${GC_SWEEP_MOUNT}\$" \
        "$STAGE_DIR/reify-warm-lane-gc.service"; then
    {
        echo "ERROR: GC service ExecStart pin did not apply — invariant: the installed GC ExecStart must run dark-factory's ${GC_SWEEP_SCRIPT_SUFFIX} with --mount ${GC_SWEEP_MOUNT}"
        echo "  source unit: $GC_SERVICE_SRC"
        echo "  rendered ExecStart line(s):"
        grep '^ExecStart=' "$STAGE_DIR/reify-warm-lane-gc.service" | sed 's/^/    /' \
            || echo "    (none)"
        echo "  no installed unit was replaced"
    } >&2
    exit 1
fi

_info "staging $GC_TIMER_SRC"
cp "$GC_TIMER_SRC" "$STAGE_DIR/"

# ── warm-base-health unit (task #4988 boot self-heal ladder) ─────────────────
_info "staging $HEALTH_SERVICE_SRC"
cp "$HEALTH_SERVICE_SRC" "$STAGE_DIR/"

# Pin explicit --mount flag onto the STAGED warm-base-health unit ExecStart
# (task #4988). The tracked unit has a bare ExecStart; we pin the same
# mount-point value used by reify-warm-lane.service. Same sed-with-grep-
# postcondition idiom as the provision (#4720) and GC (#4863) pins; the
# trailing '.*' strips any pre-existing flag set, making this idempotent.
sed -i -E "s|^(ExecStart=.*/ensure-warm-base\.sh).*|\1 --mount ${HEALTH_MOUNT}|" \
    "$STAGE_DIR/reify-warm-base-health.service"
# Post-condition: verify the pin was applied.
grep -q -- '--mount ' "$STAGE_DIR/reify-warm-base-health.service" \
    || { echo "ERROR: warm-base-health ExecStart --mount pin did not apply — tracked unit ExecStart format may have drifted (ensure-warm-base.sh path changed?); no installed unit was replaced" >&2; exit 1; }

# ── install: every pin passed, move the staged files into place ──────────────
mkdir -p "$DROPIN_DIR"
for _unit in reify-warm-lane.service reify-warm-lane-gc.service \
             reify-warm-lane-gc.timer reify-warm-base-health.service; do
    _info "installing $_unit → $UNIT_DIR/"
    mv -f "$STAGE_DIR/$_unit" "$UNIT_DIR/$_unit"
done
_info "installing warm-lane.conf → $DROPIN_DIR/"
mv -f "$STAGE_DIR/warm-lane.conf" "$DROPIN_DIR/warm-lane.conf"

# ── reload and enable ─────────────────────────────────────────────────────────
_info "systemctl --user daemon-reload"
systemctl --user daemon-reload

_info "systemctl --user enable reify-warm-lane.service (boot-persistence)"
systemctl --user enable reify-warm-lane.service

_info "systemctl --user enable --now reify-warm-lane-gc.timer (periodic GC backstop)"
systemctl --user enable --now reify-warm-lane-gc.timer

_info "systemctl --user enable reify-warm-base-health.service (boot self-heal ladder)"
systemctl --user enable reify-warm-base-health.service

_ok "warm-lane systemd units installed and enabled for boot-persistence"
