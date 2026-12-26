#!/usr/bin/env bash
# run-all-bucket: pool
# Infrastructure test for task 4502 (β of test-run-concurrency-semaphore PRD).
# Validates semaphore wiring in scripts/verify.sh, hooks/pre-merge-commit, and
# scripts/land.sh — using the hermetic --print-plan oracle and throwaway-repo stub
# patterns established in test_verify_failfast_order.sh / test_land_script.sh.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh"; exit 1; }
source "$SCRIPT_DIR/test_helpers.sh"
[ -f "$SCRIPT_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $SCRIPT_DIR/plan_capture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/plan_capture_lib.sh"
[ -f "$SCRIPT_DIR/land_fixture_lib.sh" ] || { echo "ERROR: land_fixture_lib.sh not found at $SCRIPT_DIR/land_fixture_lib.sh"; exit 1; }
source "$SCRIPT_DIR/land_fixture_lib.sh"

echo "=== verify.sh + merge-exemption semaphore wiring tests (task 4502) ==="

_TMPDIRS=()
cleanup() { for d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$d"; done; }
trap cleanup EXIT

# ===========================================================================
# Section 1: Semaphore plan-wiring (--print-plan oracle)
# ===========================================================================
echo ""
echo "--- Section 1: semaphore plan-wiring (--print-plan oracle) ---"

# Capture full plan outputs (including comment lines) and commands-only views.
# DF_VERIFY_ROLE unset (defaults to task), single debug pass.
TASK_FULL=""
capture_print_plan TASK_FULL "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
    bash "$REPO_ROOT/scripts/verify.sh" test --scope all --print-plan 2>/dev/null || true
assert "task plan: plan capture is complete" plan_capture_complete "$TASK_FULL"
TASK_CMDS="$(plan_strip_comments "$TASK_FULL")"

# --profile both: debug + release passes in a single plan.
BOTH_FULL=""
capture_print_plan BOTH_FULL "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
    bash "$REPO_ROOT/scripts/verify.sh" test --scope all --profile both --print-plan 2>/dev/null || true
assert "both plan: plan capture is complete" plan_capture_complete "$BOTH_FULL"
BOTH_CMDS="$(plan_strip_comments "$BOTH_FULL")"

# all --scope all: must have clippy/check OUTSIDE the gated region.
ALL_FULL=""
capture_print_plan ALL_FULL "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
    bash "$REPO_ROOT/scripts/verify.sh" all --scope all --print-plan 2>/dev/null || true
assert "all plan: plan capture is complete" plan_capture_complete "$ALL_FULL"
ALL_CMDS="$(plan_strip_comments "$ALL_FULL")"

# (1a) acquire marker present in full output, and is a COMMENT line (starts with #).
assert "task plan: acquire marker present as a comment line" \
    bash -c 'printf "%s\n" "$1" | grep -q "^#.*test-run semaphore.*ACQUIRE"' \
    _ "$TASK_FULL"

# (1b) acquire marker ABSENT from commands-only view (not an executable line).
assert "task plan: acquire marker absent from commands-only view (not executable)" \
    bash -c '! printf "%s\n" "$1" | grep -q "test-run semaphore.*ACQUIRE"' \
    _ "$TASK_CMDS"

# (1c) release marker present in full output as a comment line.
assert "task plan: release marker present as a comment line" \
    bash -c 'printf "%s\n" "$1" | grep -q "^#.*test-run semaphore.*RELEASE"' \
    _ "$TASK_FULL"

# (1d) release marker ABSENT from commands-only view.
assert "task plan: release marker absent from commands-only view (not executable)" \
    bash -c '! printf "%s\n" "$1" | grep -q "test-run semaphore.*RELEASE"' \
    _ "$TASK_CMDS"

# (1e) acquire marker index > psi-gate index (acquire AFTER psi-gate).
assert "task plan: acquire marker ordered AFTER psi-gate" \
    bash -c '
        PSI_IDX=$(printf "%s\n" "$1" | grep -n "\./scripts/verify\.sh psi-gate" | head -1 | cut -d: -f1)
        ACQ_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        [ -n "$PSI_IDX" ] && [ -n "$ACQ_IDX" ] && [ "$ACQ_IDX" -gt "$PSI_IDX" ]
    ' _ "$TASK_FULL"

# (1f) first test pass index > acquire marker index (build+exec pass AFTER acquire).
# Post-4862 revert: all test passes are inside the slot; no --no-run filter needed.
assert "task plan: first test pass ordered AFTER acquire marker" \
    bash -c '
        ACQ_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        NEXT_IDX=$(printf "%s\n" "$1" | grep -nE "cargo (test|nextest (run|list))|(build|name)-test-programs\.py" | head -1 | cut -d: -f1)
        [ -n "$ACQ_IDX" ] && [ -n "$NEXT_IDX" ] && [ "$NEXT_IDX" -gt "$ACQ_IDX" ]
    ' _ "$TASK_FULL"

# (1g) release marker index > last test pass index (test pass BEFORE release).
assert "task plan: release marker ordered AFTER last test pass" \
    bash -c '
        REL_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*RELEASE" | head -1 | cut -d: -f1)
        LAST_NEXT_IDX=$(printf "%s\n" "$1" | grep -nE "cargo (test|nextest (run|list))|(build|name)-test-programs\.py" | tail -1 | cut -d: -f1)
        [ -n "$REL_IDX" ] && [ -n "$LAST_NEXT_IDX" ] && [ "$REL_IDX" -gt "$LAST_NEXT_IDX" ]
    ' _ "$TASK_FULL"

# (1h) for --profile both: debug test pass BETWEEN acquire and release.
# Post-4862 revert: all test passes are inside the slot; no --no-run filter needed.
assert "both-profile plan: debug test pass BETWEEN acquire and release markers" \
    bash -c '
        ACQ_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        REL_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*RELEASE" | head -1 | cut -d: -f1)
        # debug pass: its --workspace build without --release (the selector lives on the build line, task 12926)
        DBG_IDX=$(printf "%s\n" "$1" | grep -nE "build-test-programs\.py .* -- --workspace" | grep -v -- "--release" | head -1 | cut -d: -f1)
        [ -n "$ACQ_IDX" ] && [ -n "$REL_IDX" ] && [ -n "$DBG_IDX" ]
        [ "$DBG_IDX" -gt "$ACQ_IDX" ] && [ "$DBG_IDX" -lt "$REL_IDX" ]
    ' _ "$BOTH_FULL"

# (1i) for --profile both: release test pass BETWEEN acquire and release.
# Post-4862 revert: all test passes are inside the slot; no --no-run filter needed.
assert "both-profile plan: release test pass BETWEEN acquire and release markers" \
    bash -c '
        ACQ_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        REL_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*RELEASE" | head -1 | cut -d: -f1)
        # release pass: its --release build (the selector lives on the build line, task 12926)
        RLS_IDX=$(printf "%s\n" "$1" | grep -nE "build-test-programs\.py .* -- .*--release" | head -1 | cut -d: -f1)
        [ -n "$ACQ_IDX" ] && [ -n "$REL_IDX" ] && [ -n "$RLS_IDX" ]
        [ "$RLS_IDX" -gt "$ACQ_IDX" ] && [ "$RLS_IDX" -lt "$REL_IDX" ]
    ' _ "$BOTH_FULL"

# (1j) for all --scope all: cargo clippy index < acquire marker index (lint OUTSIDE gated region).
assert "all plan: cargo clippy ordered BEFORE acquire marker (lint outside gated region)" \
    bash -c '
        ACQ_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        CLIP_IDX=$(printf "%s\n" "$1" | grep -n "cargo clippy" | head -1 | cut -d: -f1)
        [ -n "$ACQ_IDX" ] && [ -n "$CLIP_IDX" ] && [ "$CLIP_IDX" -lt "$ACQ_IDX" ]
    ' _ "$ALL_FULL"

# (1k) every cargo test/nextest run line, every nextest listing and every pass build
# (task 12926) in commands-only view carries trailing " 9<&-".
assert "task plan: every test pass carries trailing ' 9<&-' (FD-close for children)" \
    bash -c '! printf "%s\n" "$1" | grep -E "cargo (test|nextest (run|list))|build-test-programs\.py" | grep -vq " 9<&-"' \
    _ "$TASK_CMDS"

assert "both-profile plan: every test pass carries trailing ' 9<&-'" \
    bash -c '! printf "%s\n" "$1" | grep -E "cargo (test|nextest (run|list))|build-test-programs\.py" | grep -vq " 9<&-"' \
    _ "$BOTH_CMDS"

# (1l) The executed test region holding its slot through lib_test_semaphore.sh is
# TestStepEnvironment.test_the_test_region_holds_its_slot_through_the_semaphore_lib
# in tests/infra/test_verify_plan_structure.py.

# (1m) NO --no-run compile line outside the held slot (task 4862 revert: build+test
# are one unbroken block inside the held slot; no separate compile pass outside).
# Every pass's build step (task 12901, generalised by task 12926 to
# scripts/build-test-programs.py) and its listing run inside it.
assert "task plan: every build-test-programs.py and 'cargo nextest list' line falls BETWEEN acquire and release markers" \
    bash -c '
        ACQ_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        REL_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*RELEASE" | head -1 | cut -d: -f1)
        BUILDS=$(printf "%s\n" "$1" | grep -nE "build-test-programs\.py|cargo nextest list" | grep -v "^[0-9]*:#" | cut -d: -f1)
        [ -n "$ACQ_IDX" ] && [ -n "$REL_IDX" ] && [ -n "$BUILDS" ] || exit 1
        for ln in $BUILDS; do [ "$ln" -gt "$ACQ_IDX" ] && [ "$ln" -lt "$REL_IDX" ] || exit 1; done
    ' _ "$TASK_FULL"

# (1o) all build+exec test passes fall BETWEEN ACQUIRE and RELEASE (task 4862 revert).
# There is no separate compile pass outside the slot; every test pass is inside.
assert "task plan: all test passes fall BETWEEN acquire and release markers" \
    bash -c '
        ACQ_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*ACQUIRE" | head -1 | cut -d: -f1)
        REL_IDX=$(printf "%s\n" "$1" | grep -n "^#.*test-run semaphore.*RELEASE" | head -1 | cut -d: -f1)
        [ -n "$ACQ_IDX" ] && [ -n "$REL_IDX" ]
        FIRST_IDX=$(printf "%s\n" "$1" | grep -nE "cargo (test|nextest (run|list))|(build|name)-test-programs\.py" | head -1 | cut -d: -f1)
        LAST_IDX=$(printf "%s\n" "$1" | grep -nE "cargo (test|nextest (run|list))|(build|name)-test-programs\.py" | tail -1 | cut -d: -f1)
        [ -n "$FIRST_IDX" ] && [ -n "$LAST_IDX" ]
        [ "$FIRST_IDX" -gt "$ACQ_IDX" ] && [ "$LAST_IDX" -lt "$REL_IDX" ]
    ' _ "$TASK_FULL"

# ===========================================================================
# Section 2: pre-merge-commit merge-exemption
# ===========================================================================
echo ""
echo "--- Section 2: pre-merge-commit merge-exemption ---"

# (2a) Static wiring: pre-merge-commit's verify.sh call carries DF_VERIFY_ROLE=merge.
# Pattern mirrors test_hooks_call_verify.sh: the path is quoted so verify.sh" (with
# closing quote) precedes the subcommand — match "DF_VERIFY_ROLE=merge … verify.sh\" all".
assert "pre-merge-commit: verify.sh invocation prefixed with DF_VERIFY_ROLE=merge" \
    grep -qE 'DF_VERIFY_ROLE=merge[[:space:]].*scripts/verify\.sh" all' \
    "$REPO_ROOT/hooks/pre-merge-commit"

# (2b) Behavioral: throwaway repo confirms role=merge is recorded on `git merge`.
make_pmc_repo() {
    local _var="$1" dir
    dir="$(mktemp -d)"; _TMPDIRS+=("$dir")
    git -C "$dir" init -q -b main
    git -C "$dir" config user.email test@test.com
    git -C "$dir" config user.name Test

    mkdir -p "$dir/scripts" "$dir/hooks"

    # STUB verify.sh: record the role and succeed.
    # Use git rev-parse --absolute-git-dir for a reliable absolute git-dir path
    # (git does not always export $GIT_DIR for pre-merge-commit children).
    cat > "$dir/scripts/verify.sh" <<'VSTUB'
#!/usr/bin/env bash
_gitdir="$(git rev-parse --absolute-git-dir)"
echo "${DF_VERIFY_ROLE:-<unset>}" > "$_gitdir/recorded-role"
exit 0
VSTUB
    chmod +x "$dir/scripts/verify.sh"

    # STUB canon_run.py: the hook launches verify.sh through it; a real-path
    # build directory gets the command exec'd untouched, which is all this does.
    cat > "$dir/scripts/canon_run.py" <<'CSTUB'
#!/usr/bin/python3
import os
import sys
if sys.argv[1:3] != ["exec", "--"] or len(sys.argv) < 4:
    sys.exit(f"canon_run.py stub: expected 'exec -- <cmd>', got {sys.argv[1:]}")
os.execvp(sys.argv[3], sys.argv[3:])
CSTUB
    chmod +x "$dir/scripts/canon_run.py"

    # REAL pre-merge-commit (sourced from repo).
    cp "$REPO_ROOT/hooks/pre-merge-commit" "$dir/hooks/pre-merge-commit"
    chmod +x "$dir/hooks/pre-merge-commit"
    cp "$REPO_ROOT/hooks/main-gate-lib.sh" "$dir/hooks/"

    # No reference-transaction hook — let the ref update complete unhooked.

    git -C "$dir" config core.hooksPath "$dir/hooks"

    # Base commit on main.
    printf 'base\n' > "$dir/file.txt"
    git -C "$dir" add scripts hooks file.txt
    git -C "$dir" commit -q -m base

    # Branch with a change.
    git -C "$dir" checkout -q -b task/foo
    printf 'work\n' >> "$dir/file.txt"
    git -C "$dir" add file.txt
    git -C "$dir" commit -q -m "task work"

    git -C "$dir" checkout -q main
    printf -v "$_var" '%s' "$dir"
}

PMC_REPO=""
make_pmc_repo PMC_REPO

git -C "$PMC_REPO" merge --no-ff task/foo
_recorded_role="$(cat "$(git -C "$PMC_REPO" rev-parse --absolute-git-dir)/recorded-role" 2>/dev/null || echo "<missing>")"
assert "pre-merge-commit behavioral: DF_VERIFY_ROLE=merge recorded during git merge" \
    test "$_recorded_role" = "merge"

# ===========================================================================
# Section 3: land.sh merge-exemption
# ===========================================================================
echo ""
echo "--- Section 3: land.sh merge-exemption ---"

# (3a) Static wiring: land.sh exports DF_VERIFY_ROLE=merge before the merge.
assert "land.sh: exports DF_VERIFY_ROLE=merge (static check)" \
    grep -qE '^[[:space:]]*export DF_VERIFY_ROLE=merge' "$REPO_ROOT/scripts/land.sh"

# (3b) Behavioral: throwaway repo confirms inherited role=merge is recorded.
make_land_repo() {
    local _var="$1" dir
    dir="$(mktemp -d)"; _TMPDIRS+=("$dir")
    git -C "$dir" init -q -b main
    git -C "$dir" config user.email test@test.com
    git -C "$dir" config user.name Test

    # REAL land.sh and everything it runs before the merge gate.
    install_land_runtime "$dir"

    # STUB pre-merge-commit: record the INHERITED role, mark sentinel, succeed.
    # Use git rev-parse --absolute-git-dir for reliable absolute git-dir path.
    cat > "$dir/hooks/pre-merge-commit" <<'PMC'
#!/usr/bin/env bash
ROOT="$(git rev-parse --show-toplevel)"
. "$ROOT/hooks/main-gate-lib.sh"
_gitdir="$(git rev-parse --absolute-git-dir)"
echo "${DF_VERIFY_ROLE:-<unset>}" > "$_gitdir/recorded-role"
main_gate_mark
exit 0
PMC
    chmod +x "$dir/hooks/pre-merge-commit"

    git -C "$dir" config core.hooksPath "$dir/hooks"

    # Base commit on main.
    printf 'base\n' > "$dir/file.txt"
    git -C "$dir" add scripts hooks file.txt
    git -C "$dir" commit -q -m base

    # Branch with a change.
    git -C "$dir" checkout -q -b task/foo
    printf 'work\n' >> "$dir/file.txt"
    git -C "$dir" add file.txt
    git -C "$dir" commit -q -m "task work"

    git -C "$dir" checkout -q main
    printf -v "$_var" '%s' "$dir"
}

LAND_REPO=""
make_land_repo LAND_REPO

_land_rc=0
( cd "$LAND_REPO" && bash scripts/land.sh task/foo ) >/dev/null 2>&1 || _land_rc=$?
assert "land.sh behavioral: exits 0 (merge succeeded)" test "$_land_rc" -eq 0

_land_role="$(cat "$(git -C "$LAND_REPO" rev-parse --absolute-git-dir)/recorded-role" 2>/dev/null || echo "<missing>")"
assert "land.sh behavioral: DF_VERIFY_ROLE=merge inherited by pre-merge-commit" \
    test "$_land_role" = "merge"

# Land advances main.
_main_sha="$(git -C "$LAND_REPO" rev-parse main)"
_foo_sha="$(git -C "$LAND_REPO" rev-parse task/foo)"
assert "land.sh behavioral: main advanced beyond task/foo (merge commit exists)" \
    bash -c 'git -C "$1" merge-base --is-ancestor "$2" "$3"' \
    _ "$LAND_REPO" "$_foo_sha" "$_main_sha"

test_summary
