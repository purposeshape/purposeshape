#!/usr/bin/env bash
# scripts/redeploy-jobserver-unit.sh — re-render reify-jobserver.service from
# this checkout, restart it, and corroborate the LIVE unit (task 7335).
#
# Consumer: task 7336's deterministic deploy runs this as its before_done.
# The unit text has ONE rendering site, setup-dev.sh's render_jobserver_unit
# (INV-5), which this script sources, along with resolve_jobserver_dir's
# main-checkout ExecStart pin (task 5888).
#
# The checks restate their expected values on purpose: they are an oracle on
# what systemd and the balancer report, never on the file this script wrote,
# so a stale renderer cannot vouch for itself. A balancer that fell back to the
# host's /proc/pressure/cpu fails the deploy rather than reading green.
#
# Never touches reify-jobserver-canary.{service,timer}; never enables or
# disables a unit. Exit 0: the live unit matches. Exit 1: one
# `MISMATCH <what>: expected <x>, got <y>` line per failed check on stderr.
#
# Knobs:
#   REIFY_REDEPLOY_PUBLISH_WAIT_SECS   whole seconds to wait for the balancer's
#                                       published PSI path (default 10)
#   REIFY_REDEPLOY_PUBLISHED_PSI_PATH  where the LIVE balancer publishes its PSI
#                                       path (default the rendered unit's
#                                       /tmp/reify-jobserver-held-back.psi-path).
#                                       The caller's REIFY_JOBSERVER_HELD_BACK_FILE
#                                       is deliberately ignored: the daemon's
#                                       held-back file comes from the unit, not
#                                       from this shell.
set -euo pipefail

repo_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck source=scripts/setup-dev.sh
source "$repo_dir/scripts/setup-dev.sh"

unit="reify-jobserver.service"
unit_dir="$HOME/.config/systemd/user"
published_file="${REIFY_REDEPLOY_PUBLISHED_PSI_PATH:-/tmp/reify-jobserver-held-back.psi-path}"
wait_secs="${REIFY_REDEPLOY_PUBLISH_WAIT_SECS:-10}"
case "$wait_secs" in
    ''|*[!0-9]*)
        echo "redeploy-jobserver-unit.sh: REIFY_REDEPLOY_PUBLISH_WAIT_SECS must be whole seconds, got '$wait_secs'" >&2
        exit 2
        ;;
esac

mkdir -p "$unit_dir"
jobserver_dir="$(resolve_jobserver_dir "$repo_dir")"
rendered="$(mktemp "$unit_dir/.$unit.XXXXXX")"
trap 'rm -f "$rendered"' EXIT
render_jobserver_unit "$jobserver_dir" > "$rendered"
chmod 644 "$rendered"
mv -f "$rendered" "$unit_dir/$unit"

systemctl --user daemon-reload
systemctl --user restart "$unit"

status=0
mismatch() {
    echo "redeploy-jobserver-unit.sh: MISMATCH $1: expected $2, got ${3:-<empty>}" >&2
    status=1
}
# A failed query reads as empty, so it reports as a MISMATCH rather than a bare set -e exit.
live() { systemctl --user show "$unit" -p "$1" --value || true; }

slice="$(live Slice)"
[ "$slice" = "df-reify.slice" ] || mismatch Slice "df-reify.slice" "$slice"

environment="$(live Environment)"
read -r -a assignments <<< "$environment"
found=0
for assignment in "${assignments[@]}"; do
    if [ "$assignment" = "REIFY_JOBSERVER_PSI_PROC_PATH=@own-slice" ]; then found=1; fi
done
[ "$found" -eq 1 ] || mismatch Environment "a REIFY_JOBSERVER_PSI_PROC_PATH=@own-slice assignment" "$environment"

polls=$(( wait_secs * 5 ))
while [ ! -s "$published_file" ] && [ "$polls" -gt 0 ]; do
    sleep 0.2
    polls=$(( polls - 1 ))
done
published="$(cat "$published_file" 2>/dev/null || true)"
case "$published" in
    */df-reify.slice/cpu.pressure) ;;
    *) mismatch "PSI path published to $published_file" "a path ending in /df-reify.slice/cpu.pressure" "${published:-<absent>}" ;;
esac

active="$(live ActiveState)"
[ "$active" = active ] || mismatch ActiveState active "$active"

[ "$status" -eq 0 ] || exit 1
echo "redeploy-jobserver-unit.sh: $unit active in df-reify.slice, reading $published"
