#!/usr/bin/env bash
# scripts/deploy-reify-audit-predone-hook.sh
#
# Deploy the P5 pre-done hook: rebuild reify-audit from main and point
# fused-memory.service's FUSED_MEMORY_PREDONE_HOOK_REIFY at the staleness-guard
# wrapper (scripts/reify-audit-predone-wrapper.sh) instead of the raw binary, by
# writing the unit's drop-in fused-memory.service.d/predone-hook-reify.conf.
#
# WHAT THIS FIXES
# ---------------
# systemd's FUSED_MEMORY_PREDONE_HOOK_REIFY invokes ~/.cargo/bin/reify-audit
# DIRECTLY, bypassing the wrapper's staleness guard altogether
# (scripts/reify-audit-freshness.sh :: reify_audit_guard ... warn-open ...).
# The installed binary is therefore free to drift arbitrarily far behind
# crates/reify-audit/ with NOTHING to say so — measured 2026-08-27 at ~11 weeks
# behind the crate tip.  This script rebuilds the binary and connects the guard
# that DETECTS a stale one.
#
# "Detects", not "refuses": since task #7139 the wrapper calls the guard in
# WARN-OPEN mode and a stale-but-runnable binary does NOT block the done-flip.
# It emits a self-describing E_AUDIT_BIN_STALE advisory (stderr, the systemd
# journal via `logger -t reify-audit-predone`, and a sentinel file) and runs the
# stale detector anyway — because on a SYNCHRONOUS pre-done hook a refusal
# wedges every done-flip in the project, which is an outage rather than a
# safeguard.  REFUSE mode has no live consumer.  Only an UNRUNNABLE binary
# (E_AUDIT_BIN_MISSING), or an operator who armed
# REIFY_AUDIT_FRESHNESS_STRICT=1, still exits 125.
#
# THIS script diverges from that policy deliberately.  It is an ATTENDED deploy
# that has just claimed to install a fresh binary, so step 6 treats the
# E_AUDIT_BIN_STALE advisory as FATAL regardless of rc — without that, a
# fail-open probe would report a green deploy over a stale fleet.
#
# HOW IT IS INVOKED
# -----------------
# This script is the `before_done.script` of reify deterministic task #6939
# (task_kind=deterministic, always_escalates=false, target_unit=
# fused-memory.service, kind=deploy).  The orchestrator's DeterministicRunner
# runs it to completion when #6939 becomes dispatchable — i.e. at the moment its
# dependency #6345 (the P5 vacuity fix) lands on main.
#
#   * exit 0    -> the runner re-inspects fused-memory.service, requires a
#                  FRESH MainPID + strictly-later ActiveEnterTimestampMonotonic,
#                  and drives #6939 to done with
#                  done_provenance.kind='deterministic-deploy'.
#   * exit != 0 -> the runner files a born-at-L2 `infra_issue` escalation and
#                  blocks the task.  It NEVER re-runs the script (I1) and never
#                  phantom-dones it.
#
# So: ANY non-zero exit from this script is the escalation trigger.  Every check
# below is deliberately fatal — this script must fail loudly rather than deploy
# half-way or deploy the wrong thing.  It is also idempotent: a second run over
# an already-deployed system finds the binary current (the installer is a
# no-op), finds the drop-in already holding exactly the wrapper assignment, and
# writes nothing.
#
# THE DISRUPTIVE STEP
# -------------------
# Step 5 runs `systemctl --user restart fused-memory.service`.  fused-memory is
# the MCP server every task, watcher and agent in the fleet talks to — the
# restart briefly severs all of them, INCLUDING the orchestrator's own
# connection.  That is expected and is why the runner's writeback is patiently
# retried.  Do not run this script by hand at a busy moment; use --dry-run to
# inspect what it would do.
#
# ORDER OF OPERATIONS (each step aborts non-zero on any problem)
# --------------------------------------------------------------
#   1. Preconditions, checked before anything is installed or written:
#      a. #6345's fix is actually present in the working tree (the vacuous
#         `done_provenance.as_ref()?` bail is GONE from
#         crates/reify-audit/src/p5_phantom_done.rs).  Deploying before that
#         lands would refresh the binary to still-vacuous P5 logic and burn the
#         action.  The dependency gate is not trusted — it is verified.
#      b. The unit itself no longer assigns the variable (dark_factory task
#         13022 moves that line into the drop-in).  Step 4 never writes the
#         drop-in beside it: two copies would hide which one is live.
#   2. Install: scripts/reify-audit-reinstall.sh --no-escalate (the installer
#      hooks/reference-transaction also launches on every main landing; this
#      attended run reports its own failure, so it files no escalation).
#   3. Verify the install took: reify_audit_is_stale, the predicate the
#      wrapper's guard applies (the build record the installer writes).
#   4. Write the predone-hook-reify.conf drop-in, idempotently, after backing
#      up a differing one to a timestamped copy.
#   5. daemon-reload + restart, then wait for `is-active` and confirm the unit's
#      effective Environment now names the wrapper.
#   6. Sanity-check the guard is live end-to-end by invoking the wrapper for a
#      real task id: it must NOT exit 125 with the stale/reinstall hint, and —
#      since task #7139 made the wrapper FAIL OPEN on a stale-but-runnable
#      binary — a rc-0 run whose stderr carries the E_AUDIT_BIN_STALE advisory
#      is EQUALLY fatal here.  Step 3 has already hard-asserted the installed
#      binary is fresh, so either signal means the deploy did not achieve its
#      purpose.  Fail-open is the right policy for the unattended done-flip hot
#      path; it is the wrong answer for an attended deploy that just claimed to
#      have installed a fresh binary.  The probe runs with each posture knob
#      (REIFY_AUDIT_FRESHNESS_STRICT, REIFY_AUDIT_PREDONE_WARN_ONLY) set exactly
#      as $SERVICE's effective Environment property (the unit plus its
#      drop-ins) sets it, and unset where it sets none, never with this
#      shell's value; an EnvironmentFile= or manager-level assignment is
#      outside that property.  So the line a passing probe quotes for each knob
#      from its stderr is the live hook's posture, or it says none was
#      printed.  A property that cannot be read or split is FATAL.
#
# USAGE
# -----
#   deploy-reify-audit-predone-hook.sh [<task-id>] [--dry-run] [--help]
#
#   <task-id>   Optional. A live task id used for step 6's end-to-end probe.
#               When omitted, step 6 is SKIPPED gracefully (never invented).
#   --dry-run   Run every non-mutating check, print the exact commands and the
#               exact drop-in content that a real run would write, and mutate
#               nothing: no install, no drop-in write, no daemon-reload, no
#               restart.  Steps whose meaning depends on a mutation having
#               happened (3, and 5's freshness verify) degrade to
#               informational.  Step 1's preconditions stay FATAL — they are
#               exactly the checks worth rehearsing.
#
# EXIT CODES
# ----------
#   0   deploy completed (or --dry-run validated cleanly)
#   1   any failure — this is the infra_issue escalation trigger
#
# ENVIRONMENT OVERRIDES (all default to the production values; they exist so the
# logic can be exercised against throwaway copies without touching the fleet)
#   REIFY_DEPLOY_MAIN_CHECKOUT      Expected repo root (default /home/leo/src/reify)
#   REIFY_PREDONE_UNIT_FILE         systemd unit path; the drop-in is
#                                   <it>.d/predone-hook-reify.conf
#                                   (default $HOME/.config/systemd/user/fused-memory.service)
#   REIFY_PREDONE_SERVICE           unit name (default fused-memory.service)
#   REIFY_AUDIT_BIN                 installed binary (default $HOME/.cargo/bin/reify-audit)
#   REIFY_AUDIT_REINSTALL_HOME,     passed through to scripts/reify-audit-reinstall.sh
#   REIFY_MAIN_CHECKOUT             (see its header)
#   REIFY_DEPLOY_ACTIVE_WAIT_SECS   seconds to wait for is-active (default 90)
#   REIFY_DEPLOY_PROBE_RETRIES      step-6 retries while the MCP is still
#                                   coming back up (default 12, 5s apart)
#
# RELATED
# -------
#   scripts/reify-audit-predone-wrapper.sh   the wrapper being wired in
#   scripts/reify-audit-freshness.sh         the WARN-OPEN guard it sources
#   scripts/reify-audit-reinstall.sh         the installer step 2 delegates to
#   docs/architecture-audit/f-infra-design.md §11.1.6   install design
#   dark-factory OPERATIONS.md §"A project's pre-done hook (fused-memory drop-in)"
#     and scripts/check_fused_memory_unit_parity.py::recognise_predone_hook_dropin
#                                            the drop-in contract step 4 writes
#   task #6939 (this deploy), #6345 (the P5 vacuity fix it waits for)
#   dark_factory tasks 13021 (the drop-in contract), 13022 (the host migration)
#   provenance: reify esc-6345-6, ruled by Leo 2026-08-28

set -euo pipefail

# ── PATH / session hardening ─────────────────────────────────────────────────
# The orchestrator spawns this as a plain subprocess and its environment is not
# guaranteed to carry ~/.cargo/bin or a user-bus address.  XDG_RUNTIME_DIR is
# required for every `systemctl --user` call.
export PATH="$HOME/.cargo/bin:$PATH"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"

# ── Self-locate ──────────────────────────────────────────────────────────────
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# portable_mtime() — the house helper; see scripts/lib_portable.sh.
# shellcheck source=scripts/lib_portable.sh
source "$REPO_ROOT/scripts/lib_portable.sh"
# reify_audit_is_stale() — the wrapper guard's own predicate (step 3) — and the
# guard's REIFY_AUDIT_E_* token and freshness-posture prefix variables (step 6).
# shellcheck source=scripts/reify-audit-freshness.sh
source "$REPO_ROOT/scripts/reify-audit-freshness.sh"

MAIN_CHECKOUT="${REIFY_DEPLOY_MAIN_CHECKOUT:-/home/leo/src/reify}"
UNIT_FILE="${REIFY_PREDONE_UNIT_FILE:-$HOME/.config/systemd/user/fused-memory.service}"
SERVICE="${REIFY_PREDONE_SERVICE:-fused-memory.service}"
AUDIT_BIN="${REIFY_AUDIT_BIN:-$HOME/.cargo/bin/reify-audit}"
ACTIVE_WAIT_SECS="${REIFY_DEPLOY_ACTIVE_WAIT_SECS:-90}"
PROBE_RETRIES="${REIFY_DEPLOY_PROBE_RETRIES:-12}"

PROJECT_ID="reify"
ENV_VAR="FUSED_MEMORY_PREDONE_HOOK_${PROJECT_ID^^}"
DROPIN_DIR="${UNIT_FILE}.d"
DROPIN="${DROPIN_DIR}/predone-hook-${PROJECT_ID}.conf"

DRY_RUN=0
PROBE_TASK_ID=""

# The prefix of the posture line every `reify-audit --pre-done` run prints
# (src/bin/reify-audit.rs pre_done()). A Rust literal bash cannot import.
PREDONE_POSTURE_PREFIX="reify-audit: pre-done posture: "
# The posture knobs the live hook reads. Step 6's probe takes each one from
# $SERVICE's Environment, never from this shell.
POSTURE_KNOBS=(REIFY_AUDIT_FRESHNESS_STRICT REIFY_AUDIT_PREDONE_WARN_ONLY)

# ── Output helpers ───────────────────────────────────────────────────────────
die()  { echo "deploy-reify-audit-predone-hook.sh: FATAL: $*" >&2; exit 1; }
step() { echo "==> $*"; }
note() { echo "    $*"; }
plan() { echo "    [dry-run] would run: $*"; }

# note_probe_posture <knob> <line-prefix> <probe-stderr-file>: quote verbatim
# the probe's first line carrying <line-prefix>, or report that there was none.
# The label names $SERVICE, the environment the probe took the knob from.
note_probe_posture() {
    local line
    if line=$(grep -m1 -F -- "$2" "$3"); then
        note "$1 ($SERVICE): $line"
    else
        note "$1 ($SERVICE): the probe printed no '$2' line"
    fi
}

# service_posture_assignments: print, NUL-terminated and in property order,
# every KNOB=value word of $SERVICE's effective Environment property (the unit
# plus its drop-ins) whose KNOB is in POSTURE_KNOBS.  The property is split by
# python3's shlex in POSIX mode, which inverts systemd's quoting except that a
# `\$` or `\`` escape inside double quotes keeps its backslash; only the
# literal `1` arms either knob, so no posture value depends on those two.
# Values are forwarded, never interpreted.  FATAL when the property cannot be
# read or split: falling back to this shell's values would report the wrong
# posture.
service_posture_assignments() {
    local raw
    raw="$(systemctl --user show "$SERVICE" -p Environment --value)" \
        || die "cannot read $SERVICE's Environment property (systemctl --user show failed).
     The probe never runs under a posture other than the live hook's."
    python3 -c '
import shlex, sys
knobs = set(sys.argv[2:])
try:
    words = shlex.split(sys.argv[1])
except ValueError as err:
    sys.exit(f"shlex: {err}")
sys.stdout.write("".join(word + "\0" for word in words if word.split("=", 1)[0] in knobs))
' "$raw" "${POSTURE_KNOBS[@]}" \
        || die "cannot split $SERVICE's Environment property into assignments:
       $raw
     The probe never runs under a posture other than the live hook's."
}

usage() {
    cat <<EOF
Usage: deploy-reify-audit-predone-hook.sh [<task-id>] [--dry-run] [--help]

Installs reify-audit and writes $SERVICE's drop-in
$DROPIN, pointing $ENV_VAR at
scripts/reify-audit-predone-wrapper.sh, then restarts the service.  Invoked as
reify task #6939's before_done action; any non-zero exit becomes an
infra_issue escalation.

  <task-id>   live task id for the end-to-end wrapper probe (step 6).
              Omitted => step 6 is skipped, not faked.
  --dry-run   validate and print the plan; mutate nothing.
  --help,-h   this text.

WARNING: a real run restarts $SERVICE — the MCP server the whole
fleet depends on.
EOF
}

# ── Argument parsing ─────────────────────────────────────────────────────────
while [ "$#" -gt 0 ]; do
    case "$1" in
        --dry-run)   DRY_RUN=1 ;;
        --help|-h)   usage; exit 0 ;;
        --)          shift; break ;;
        -*)          die "unknown flag '$1' (try --help)" ;;
        *)
            if [ -n "$PROBE_TASK_ID" ]; then
                die "unexpected extra argument '$1' (only one task id is accepted)"
            fi
            PROBE_TASK_ID="$1"
            ;;
    esac
    shift
done

if [ "$DRY_RUN" = "1" ]; then
    step "DRY RUN — nothing will be installed, written, reloaded or restarted."
fi

# ── Step 0: refuse to run from anywhere but the main checkout ────────────────
# The path this script writes into the drop-in must be a PERMANENT one.
# Reify has ~250 linked worktrees; deriving the wrapper path from a warm lane
# would wire the fleet's pre-done hook to a directory that gets reclaimed out
# from under it.  Fail loudly rather than guess.
step "Step 0: checkout identity"
if [ "$REPO_ROOT" != "$MAIN_CHECKOUT" ]; then
    die "this script must run from the main checkout ($MAIN_CHECKOUT), not '$REPO_ROOT'.
     The drop-in it writes references an absolute path in this repo; a
     worktree path would be reclaimed and would break the fleet's pre-done hook.
     (Override with REIFY_DEPLOY_MAIN_CHECKOUT only for testing.)"
fi
note "repo root: $REPO_ROOT"

WRAPPER="$REPO_ROOT/scripts/reify-audit-predone-wrapper.sh"
[ -f "$WRAPPER" ] || die "wrapper not found: $WRAPPER"
[ -x "$WRAPPER" ] || die "wrapper is not executable: $WRAPPER"
note "wrapper:   $WRAPPER"

# ── Step 1: precondition — did #6345 actually land? ──────────────────────────
# The dependency gate opening is NOT proof the fix landed; verify the artifact.
# The vacuous early bail this greps for is what made P5 phantom-done detection a
# no-op: `let prov = meta.done_provenance.as_ref()?;` returns None (= "no
# finding") for exactly the tasks that lack provenance, i.e. the ones the
# detector exists to catch.  The whole statement is matched: a bare
# `done_provenance.as_ref()?` also matches later, legitimate Option chains
# (h2_range's), which made this step refuse every tree.
step "Step 1: preconditions — #6345's P5 vacuity fix is present; the unit is migrated"
P5_SRC="$REPO_ROOT/crates/reify-audit/src/p5_phantom_done.rs"
P5_VACUOUS_BAIL='let prov = meta.done_provenance.as_ref()?;'
[ -f "$P5_SRC" ] || die "expected source file missing: $P5_SRC
     Either the crate was restructured or this is not a reify checkout.
     Refusing to deploy against an unrecognised tree."

if grep -qF "$P5_VACUOUS_BAIL" "$P5_SRC"; then
    die "the vacuous P5 bail is STILL PRESENT in $P5_SRC:
$(grep -nF "$P5_VACUOUS_BAIL" "$P5_SRC" | sed 's/^/       /')
     The dependency gate opened but #6345's fix did NOT land on main.
     Deploying now would refresh the binary to still-vacuous P5 logic and burn
     the action. Aborting — re-run this deploy once #6345 is genuinely on main."
fi
note "vacuous bail absent — #6345's fix is in the tree"

[ -f "$UNIT_FILE" ] || die "systemd unit file not found: $UNIT_FILE"
# Match ONLY assignment lines, never the surrounding prose comments.
HOOK_LINE_RE="^Environment=.*${ENV_VAR}"
if grep -q -- "$HOOK_LINE_RE" "$UNIT_FILE"; then
    die "the unit itself still assigns $ENV_VAR; run dark_factory task 13022 first:
$(grep -nH -- "$HOOK_LINE_RE" "$UNIT_FILE" | sed 's/^/       /')
     That migration moves the line out of the unit into $DROPIN.
     This script will not also write the drop-in: systemd applies drop-ins after
     the unit and the last assignment wins, so two copies would hide which one
     is live.  Nothing was installed or written."
fi
note "$UNIT_FILE assigns no $ENV_VAR — the drop-in is its only home"

if [ -e "$AUDIT_BIN" ]; then
    _before_mtime="$(portable_mtime "$AUDIT_BIN" 2>/dev/null || echo '?')"
    note "installed binary mtime (before): $_before_mtime ($(date -d "@$_before_mtime" '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo '?'))"
else
    note "installed binary absent (before): $AUDIT_BIN"
fi

# ── Step 2: install ──────────────────────────────────────────────────────────
# The installer builds committed main in its own shared clone and writes the
# binary's build record; it resolves the main checkout itself (step 0 has
# already asserted REPO_ROOT is it). --no-escalate: this attended deploy reports
# its own failure, and the runner escalates a non-zero exit.
step "Step 2: install reify-audit"
REINSTALL="$REPO_ROOT/scripts/reify-audit-reinstall.sh"
[ -x "$REINSTALL" ] || die "installer not found or not executable: $REINSTALL"

if [ "$DRY_RUN" = "1" ]; then
    plan "$REINSTALL --no-escalate"
else
    if ! "$REINSTALL" --no-escalate; then
        die "scripts/reify-audit-reinstall.sh failed — reify-audit was NOT installed. Nothing has been
     changed: no drop-in was written and the service was not restarted.
     The failed stage and its build log are named in the installer's output above."
    fi
    note "install completed"
fi

# ── Step 3: verify the install actually took ─────────────────────────────────
# The predicate is deliberately the SAME one the wrapper's guard applies, so a
# pass here is exactly the condition step 6's wrapper probe will re-evaluate.
step "Step 3: verify the installed binary is now fresh"
if [ "$DRY_RUN" = "1" ]; then
    note "[dry-run] skipped — nothing was installed, so this assertion is vacuous here."
else
    [ -f "$AUDIT_BIN" ] || die "the installer reported success but '$AUDIT_BIN' does not exist.
     Check REIFY_AUDIT_BIN/\$HOME resolution: HOME=$HOME"
    [ -x "$AUDIT_BIN" ] || die "'$AUDIT_BIN' exists but is not executable."
    if reify_audit_is_stale "$AUDIT_BIN" "$REPO_ROOT"; then
        die "the install did NOT take: '$AUDIT_BIN' is still stale at $REPO_ROOT HEAD:
       $(reify_audit_stale_evidence "$AUDIT_BIN" "$REPO_ROOT")
     Refusing to point the hook at a wrapper whose guard would immediately
     report the binary as stale."
    fi
    note "'$AUDIT_BIN' is fresh at $REPO_ROOT HEAD"
fi

# ── Step 4: write the drop-in, idempotently ──────────────────────────────────
step "Step 4: write $ENV_VAR into $DROPIN"

# The value contains spaces, so the whole assignment is quoted.  The drop-in
# holds this [Service] section and nothing else (the contract named in RELATED).
desired_line="Environment=\"${ENV_VAR}=${WRAPPER} --task {id} --pre-done\""
render_dropin() { printf '[Service]\n%s\n' "$desired_line"; }

if [ -f "$DROPIN" ] && render_dropin | cmp -s - "$DROPIN"; then
    note "already holds exactly the wrapper assignment — nothing to change (idempotent no-op)."
else
    backup=""
    if [ -e "$DROPIN" ]; then
        # Beside the drop-in, where an operator looks first; not ending in .conf,
        # so neither systemd nor dark-factory's parity check loads it.
        backup="${DROPIN}.bak.$(date -u +%Y%m%dT%H%M%SZ)"
    fi
    if [ "$DRY_RUN" = "1" ]; then
        [ -d "$DROPIN_DIR" ] || plan "mkdir -p '$DROPIN_DIR'"
        [ -z "$backup" ] || plan "cp -p '$DROPIN' '$backup'"
        note "[dry-run] would write '$DROPIN' with exactly:"
        render_dropin | sed 's/^/        /'
    else
        if [ -n "$backup" ]; then
            cp -p "$DROPIN" "$backup" || die "failed to back up $DROPIN to $backup — not writing."
            note "backup: $backup"
            restore="Restore from the backup: cp -p '$backup' '$DROPIN'"
        else
            restore="Remove it: rm '$DROPIN'"
        fi
        mkdir -p "$DROPIN_DIR" || die "failed to create the drop-in dir $DROPIN_DIR."

        # Temp file + mv, so a reload never sees a half-written drop-in.
        tmp="$(mktemp "${DROPIN}.new.XXXXXX")" || die "failed to create a temp file in $DROPIN_DIR."
        # shellcheck disable=SC2064
        trap "rm -f '$tmp'" EXIT
        render_dropin > "$tmp" || die "failed to write $tmp."
        chmod 644 "$tmp" || die "failed to chmod $tmp."
        mv "$tmp" "$DROPIN" || die "failed to move $tmp onto $DROPIN."
        trap - EXIT

        render_dropin | cmp -s - "$DROPIN" || die "readback mismatch after writing $DROPIN.
       wanted:
$(render_dropin | sed 's/^/         /')
       got:
$(sed 's/^/         /' "$DROPIN" 2>&1)
     $restore"
        note "written and read back OK"
    fi
fi

# ── Step 5: daemon-reload + restart (THE DISRUPTIVE STEP) ────────────────────
step "Step 5: daemon-reload and restart $SERVICE  [DISRUPTIVE]"
if [ "$DRY_RUN" = "1" ]; then
    plan "systemctl --user daemon-reload"
    plan "systemctl --user restart $SERVICE"
    note "current state: $(systemctl --user is-active "$SERVICE" 2>/dev/null || echo unknown)"
else
    systemctl --user daemon-reload || die "systemctl --user daemon-reload failed."
    systemctl --user restart "$SERVICE" || die "systemctl --user restart $SERVICE failed.
     Inspect: systemctl --user status $SERVICE ; journalctl --user -u $SERVICE -n 100"

    waited=0
    state=""
    while [ "$waited" -lt "$ACTIVE_WAIT_SECS" ]; do
        state="$(systemctl --user is-active "$SERVICE" 2>/dev/null || true)"
        [ "$state" = "active" ] && break
        sleep 2
        waited=$((waited + 2))
    done
    [ "$state" = "active" ] || die "$SERVICE did not reach 'active' within ${ACTIVE_WAIT_SECS}s (last state: '${state:-unknown}').
     The fleet's MCP server is DOWN — this needs a human now.
     Inspect: systemctl --user status $SERVICE ; journalctl --user -u $SERVICE -n 200"
    note "$SERVICE is active (after ${waited}s)"

    # Prove daemon-reload actually picked the new value up, rather than trusting
    # that writing the drop-in was enough.
    effective="$(systemctl --user show "$SERVICE" -p Environment 2>/dev/null || true)"
    case "$effective" in
        *"$WRAPPER"*) note "effective Environment now names the wrapper" ;;
        *) die "the running unit's Environment does NOT name the wrapper after reload+restart.
       effective: $effective
     $DROPIN was written but systemd is serving something else: another layer
     overrides it (a later-sorting *.conf under $DROPIN_DIR/, or a system-level
     drop-in). The hook is still bypassing the guard." ;;
    esac
fi

# ── Step 6: end-to-end sanity check of the now-live guard ────────────────────
step "Step 6: probe the wrapper end-to-end"
if [ -z "$PROBE_TASK_ID" ]; then
    note "no task id given — SKIPPED (a task id is never invented; pass one as \$1 to enable)."
else
    # The live hook is a child of $SERVICE and inherits its environment, so the
    # probe takes each posture knob from there: set as the service sets it,
    # unset where it sets none, whatever this shell holds.
    posture_words="$(mktemp /tmp/reify-predone-posture-XXXXXX)"
    # shellcheck disable=SC2064
    trap "rm -f '$posture_words'" EXIT
    service_posture_assignments > "$posture_words"
    mapfile -d '' -t service_postures < "$posture_words"
    rm -f "$posture_words"
    trap - EXIT
    probe_env=(env)
    for knob in "${POSTURE_KNOBS[@]}"; do
        probe_env+=(-u "$knob")
    done
    probe_env+=("${service_postures[@]}")

    probe_ok=0
    attempt=0
    while [ "$attempt" -lt "$PROBE_RETRIES" ]; do
        attempt=$((attempt + 1))
        probe_err="$(mktemp /tmp/reify-predone-probe-XXXXXX)"
        probe_rc=0
        "${probe_env[@]}" "$WRAPPER" --task "$PROBE_TASK_ID" --pre-done >/dev/null 2>"$probe_err" || probe_rc=$?

        # The wrapper FAILS OPEN on a stale-but-runnable binary (task #7139: rc 0
        # plus a stale advisory), so the stale token is checked regardless of rc.
        # The probe branches on the guard's token variables, never on message
        # prose: see the token block in scripts/reify-audit-freshness.sh.
        if grep -qF "$REIFY_AUDIT_E_BIN_STALE" "$probe_err"; then
            msg="$(head -8 "$probe_err")"
            rm -f "$probe_err"
            die "the wrapper judges '$AUDIT_BIN' STALE after the deploy (exit $probe_rc):
       $msg
     Step 3 already asserted the freshly-installed binary is fresh, so this
     contradicts it — the deploy did not achieve its purpose.  Note the wrapper
     FELL OPEN (or refused under REIFY_AUDIT_FRESHNESS_STRICT=1): done-flips are
     not blocked, but every one of them is now running a stale detector."
        fi

        if [ "$probe_rc" = "125" ] && grep -qF "$REIFY_AUDIT_E_BIN_MISSING" "$probe_err"; then
            msg="$(head -5 "$probe_err")"
            rm -f "$probe_err"
            die "the wrapper finds no runnable reify-audit at '$AUDIT_BIN' after the deploy (exit 125):
       $msg
     Step 3 saw it installed; something removed or replaced it since."
        fi

        if [ "$probe_rc" = "125" ]; then
            # Infrastructure error that is NOT the staleness refusal — almost
            # always the MCP still finishing its restart. Retry, then fail.
            msg="$(head -3 "$probe_err")"
            rm -f "$probe_err"
            note "probe attempt $attempt/$PROBE_RETRIES: exit 125 (not staleness): $msg"
            sleep 5
            continue
        fi

        # 0 = no High findings; 1..124 = High-finding COUNT (saturating).
        # Both mean the wrapper got past the freshness guard and actually ran
        # the detector, which is what this step asserts.
        note "probe exit $probe_rc — freshness guard passed, detector ran"
        note_probe_posture REIFY_AUDIT_FRESHNESS_STRICT "$REIFY_AUDIT_FRESHNESS_POSTURE_PREFIX" "$probe_err"
        note_probe_posture REIFY_AUDIT_PREDONE_WARN_ONLY "$PREDONE_POSTURE_PREFIX" "$probe_err"
        rm -f "$probe_err"
        probe_ok=1
        break
    done
    [ "$probe_ok" = "1" ] || die "the wrapper never got past exit 125 in $PROBE_RETRIES attempts.
     The pre-done hook is wired in but is failing for an infrastructure reason
     (fused-memory MCP unreachable?). Every done-flip on reify
     will now be blocked until this is fixed — this needs a human now.
     Reproduce: $(printf '%q ' "${probe_env[@]}")$WRAPPER --task $PROBE_TASK_ID --pre-done"
fi

if [ "$DRY_RUN" = "1" ]; then
    step "DRY RUN complete — validated, nothing changed."
else
    step "Deploy complete: reify-audit installed, $SERVICE now routes $ENV_VAR through the staleness guard ($DROPIN)."
fi
