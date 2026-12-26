#!/usr/bin/env bash
# tests/infra/verify_scope_fixture_lib.sh — verify-scope fixtures and plan captures
#
# Builds the throwaway verify sandboxes the test_verify_scope*.sh members drive
# (copy_verify_sandbox in a fresh git repo) and captures their
# `verify.sh … --print-plan` output. A capture lands in PLAN_OUT; the narrowed
# helpers also capture the typecheck plan into PLAN_OUT_NARROW_TC.
#
# Source contract: sourcing defines every helper and does nothing else. It builds
# no fixture, installs no trap and sets no shell option, so a member runs
# `set -euo pipefail` before sourcing and `trap cleanup EXIT` before its first
# fixture. Constructors (make_fixture, make_branch_fixture,
# make_rename_diff_fail_shim) take the NAME of the variable that receives the
# new directory. Every other helper takes a directory as its FIRST argument and
# refuses one no constructor of this shell built. Pinned by
# tests/infra/test_verify_scope_source_mode.py.
#
# Usage:
#   [ -f "$SCRIPT_DIR/verify_scope_fixture_lib.sh" ] || { echo "ERROR: verify_scope_fixture_lib.sh not found"; exit 1; }
#   source "$SCRIPT_DIR/verify_scope_fixture_lib.sh"

# Source guard — prevent double-sourcing.
if [ "${_REIFY_VERIFY_SCOPE_FIXTURE_LIB_SH_SOURCED:-}" = "1" ]; then
    return 0 2>/dev/null || true
fi
_REIFY_VERIFY_SCOPE_FIXTURE_LIB_SH_SOURCED=1

# The lib's own location, so no helper reads a caller's SCRIPT_DIR or REPO_ROOT.
_VSF_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
_VSF_REPO_ROOT="$(cd "$_VSF_LIB_DIR/../.." && pwd)"

[ -f "$_VSF_LIB_DIR/test_helpers.sh" ] || { echo "ERROR: test_helpers.sh not found at $_VSF_LIB_DIR/test_helpers.sh" >&2; return 1; }
source "$_VSF_LIB_DIR/test_helpers.sh"

[ -f "$_VSF_LIB_DIR/plan_capture_lib.sh" ] || { echo "ERROR: plan_capture_lib.sh not found at $_VSF_LIB_DIR/plan_capture_lib.sh" >&2; return 1; }
source "$_VSF_LIB_DIR/plan_capture_lib.sh"

[ -f "$_VSF_LIB_DIR/copy_list_preflight_lib.sh" ] || { echo "ERROR: copy_list_preflight_lib.sh not found at $_VSF_LIB_DIR/copy_list_preflight_lib.sh" >&2; return 1; }
source "$_VSF_LIB_DIR/copy_list_preflight_lib.sh"

_TMPDIRS=()
cleanup() { for d in "${_TMPDIRS[@]+${_TMPDIRS[@]}}"; do rm -rf "$d"; done; }

# Hermetic against the ambient REIFY_RELEASE_DELTA_SKIP knob (task #5280 zeta;
# dark-factory-orchestrator.yaml exports it into the whole merge-gate verify.sh
# process tree once armed). The knob is consulted ONLY under DF_VERIFY_ROLE=merge
# (scripts/reify_verify/releasescope.py::decide_release_delta) and, when 1 on a
# delta-clean tree, swaps a captured release nextest pass for the frozen
# 'RELEASE-PASS: skipped (delta-clean)' marker. The test_verify_scope*.sh members
# re-assert DF_VERIFY_ROLE=merge inline for several --print-plan fixtures (e.g.
# B-LAYOUT-merge, MG-B5, MG-B6a/B6b), so neutralize the knob for every member
# exactly once here -- mirroring tests/infra/run_all.sh's pool-wide
# `export REIFY_RELEASE_DELTA_SKIP=0` -- rather than per-capture, so a future
# merge-role capture can't reintroduce the same masking gap (task 5460). A
# test that legitimately exercises the knob would set it inline per-command,
# which overrides this export.
export REIFY_RELEASE_DELTA_SKIP=0

# _require_fixture <dir> <constructor> — succeed only if <dir> is a directory a
# constructor of THIS shell registered in _TMPDIRS. Otherwise name the calling
# helper, the value and the constructor that builds one, and return 1.
_require_fixture() {
    local _value="${1:-}" _d
    if [ -n "$_value" ]; then
        for _d in "${_TMPDIRS[@]+"${_TMPDIRS[@]}"}"; do
            if [ "$_d" = "$_value" ]; then return 0; fi
        done
    fi
    printf "%s: '%s' is not a fixture this shell built; build one with %s and pass its path\n" \
        "${FUNCNAME[1]:-_require_fixture}" "$_value" "$2" >&2
    return 1
}

# make_fixture VARNAME — create an isolated git repo holding a verify sandbox
# built by copy_verify_sandbox and committed as one base commit, writing its
# path to the named variable. The commit is what the planner's index reads
# (`git grep --cached` over *.rs, `git cat-file blob :<pins JSON>`) find under
# --scope staged; nothing is staged, so a scenario's diff is its own files only.
make_fixture() {
    local _var="$1" dir
    dir="$(mktemp -d)" || return 1
    _TMPDIRS+=("$dir")
    copy_verify_sandbox "$dir" || return 1
    git -C "$dir" init -q
    git -C "$dir" config user.email "test@test.com"
    git -C "$dir" config user.name "Test"
    git -C "$dir" add -A || return 1
    git -C "$dir" commit -q -m "base" || return 1
    printf -v "$_var" '%s' "$dir"
}

# plan_for <fix> <scope> <file...> — stage the given (new) files in <fix>, emit
# the verify.sh plan for `all --scope <scope> --include-infra`, then unstage and
# delete them. Output is captured into the global PLAN_OUT.
#
# Uses capture_print_plan for retry-on-incomplete-capture defense-in-depth
# (task #4708): up to REIFY_PLAN_CAPTURE_RETRIES attempts (default 3) until
# plan_capture_complete certifies both structural markers are present.
# Calls with `|| true` so exhaustion surfaces as a failed assertion rather
# than aborting the suite via set -euo pipefail.
PLAN_OUT=""
plan_for() {
    _require_fixture "${1:-}" make_fixture || return 1
    local fix="$1" scope="$2"; shift 2
    local f
    for f in "$@"; do
        mkdir -p "$fix/$(dirname "$f")"
        printf 'x\n' > "$fix/$f"
        git -C "$fix" add "$f"
    done
    capture_print_plan PLAN_OUT "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        bash -c 'cd "$1" && exec bash scripts/verify.sh all --profile debug --scope "$2" --include-infra --print-plan' \
        _ "$fix" "$scope" || true
    git -C "$fix" reset -q -- . 2>/dev/null || true
    for f in "$@"; do rm -f "$fix/$f"; done
}

# plan_for_staged_role <fix> <role> <file...> — plan_for staged with
# DF_VERIFY_ROLE set to <role> for that one call. It delegates, so plan_for
# stays the only copy of the stage/capture/unstage steps; the fixture check is
# repeated because _require_fixture names the helper it was called from.
plan_for_staged_role() {
    _require_fixture "${1:-}" make_fixture || return 1
    local fix="$1" role="$2"; shift 2
    DF_VERIFY_ROLE="$role" plan_for "$fix" staged "$@"
}

# fixture_plan <fix> <label> <out_var> <argv...> — capture <argv...>'s
# --print-plan output, run inside <fix>, into <out_var> and assert the capture
# is complete. Env assignments lead <argv...>; env(1) applies them.
fixture_plan() {
    _require_fixture "${1:-}" 'make_fixture or make_branch_fixture' || return 1
    local _fp_dir="$1" _fp_label="$2" _fp_var="$3"
    shift 3
    capture_print_plan "$_fp_var" "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        env -C "$_fp_dir" "$@" 2>/dev/null || true
    assert "$_fp_label: plan capture is complete" plan_capture_complete "${!_fp_var}"
}

# Convenience predicates over PLAN_OUT.
# Fork-free: delegate to plan_match ([[ =~ ]]) — eliminates the pipe-to-grep
# EINTR surface that caused B9-default spurious failures under load (task #4708,
# esc-4574-42).
plan_has()    { plan_match "$PLAN_OUT" "$1"; }
plan_lacks()  { ! plan_match "$PLAN_OUT" "$1"; }
plan_cmdcount() { plan_count_noncomment_lines "$PLAN_OUT"; }

# Negative assertion helper (assert() only checks for success rc, and a
# `bash -c '! ...'` subshell cannot see sourced shell functions). Mirrors the
# one in tests/infra/test_plan_capture_lib.sh. Used by the axis-aware
# narrowing assertions (#6391).
refute() { ! "$@"; }

# plan_for_staged_rename <fix> <src> <dst> — stage a rename in <fix>, capture
# the plan for --scope staged, then restore the index and worktree.
plan_for_staged_rename() {
    _require_fixture "${1:-}" make_fixture || return 1
    local fix="$1"
    git -C "$fix" mv "$2" "$3"
    capture_print_plan PLAN_OUT "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        bash -c 'cd "$1" && exec bash scripts/verify.sh all --profile debug --scope staged --include-infra --print-plan' \
        _ "$fix" || true
    git -C "$fix" reset -q --hard HEAD
}

# The fixture-LEAF pattern, named like its sibling _PG_DIR_PAT in
# test_verify_scope.sh's PG-DRIFT-DIR so the two halves read as one convention.
_PG_FIX_PAT='tests/prd-gate/fixtures/[A-Za-z0-9_.-]+\.ri'

# make_branch_fixture VARNAME — like make_fixture but also commits the whole
# sandbox on a branch named exactly `main` so `git merge-base main HEAD`
# can resolve inside the fixture.
make_branch_fixture() {
    local _var="$1" dir
    dir="$(mktemp -d)" || return 1
    _TMPDIRS+=("$dir")
    copy_verify_sandbox "$dir" || return 1
    git -C "$dir" init -q
    git -C "$dir" config user.email "test@test.com"
    git -C "$dir" config user.name "Test"
    git -C "$dir" add -A
    git -C "$dir" commit -q -m "base"
    git -C "$dir" branch -M main
    printf -v "$_var" '%s' "$dir"
}

# plan_for_branch <fix> <file...> — checkout a task-branch off main, commit the
# given (new) files, capture verify.sh --scope branch --print-plan output
# into PLAN_OUT, then restore main and delete the branch.
plan_for_branch() {
    _require_fixture "${1:-}" make_branch_fixture || return 1
    local fix="$1"; shift
    local f
    git -C "$fix" checkout -q -b task-branch
    for f in "$@"; do
        mkdir -p "$fix/$(dirname "$f")"
        printf 'x\n' > "$fix/$f"
        git -C "$fix" add "$f"
    done
    git -C "$fix" commit -q -m "task changes"
    fixture_plan "$fix" "plan_for_branch" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
    git -C "$fix" checkout -q main
    git -C "$fix" branch -q -D task-branch
    for f in "$@"; do rm -f "$fix/$f"; done
}

# plan_for_branch_env <fix> <env-assignment> <file...> — plan_for_branch with
# ONE extra environment variable exported into the --print-plan child.
#
# WHY it exists: the throwaway fixture repo has no cargo workspace, so
# `cargo metadata` always fails there and affected_crates() always returns the
# ALL sentinel. Any scenario whose assertion depends on the SHAPE of
# AFFECTED_CLOSURE (a real crate list that does or does not contain reify-gui)
# must therefore drive it hermetically via REIFY_AFFECTED_CRATES_OVERRIDE —
# the same knob, for the same reason, as tests/infra/test_scope_boundary.sh's
# B4P2 captures.
#
# <env-assignment> is a single `NAME=value` word handed VERBATIM to env(1) as
# one argv element, so a value containing spaces (a crate list) needs no
# quoting dance and no parsing here. Exactly one assignment: passing two would
# require word-splitting the argument, which a space-bearing value defeats.
# Pass "" for none (env with no assignment is a plain exec).
#
# Capture uses capture_print_plan rather than plan_for_branch's plain $( ),
# picking up the retry-on-incomplete-capture defense (task #4708) that the
# cited B4P2 idiom already uses.
plan_for_branch_env() {
    _require_fixture "${1:-}" make_branch_fixture || return 1
    local fix="$1" env_assignment="$2"; shift 2
    local f
    git -C "$fix" checkout -q -b task-branch
    for f in "$@"; do
        mkdir -p "$fix/$(dirname "$f")"
        printf 'x\n' > "$fix/$f"
        git -C "$fix" add "$f"
    done
    git -C "$fix" commit -q -m "task changes"
    capture_print_plan PLAN_OUT "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        bash -c 'cd "$1" && exec env ${2:+"$2"} bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan 2>/dev/null' \
        _ "$fix" "$env_assignment" || true
    git -C "$fix" checkout -q main
    git -C "$fix" branch -q -D task-branch
    for f in "$@"; do rm -f "$fix/$f"; done
}

# plan_for_branch_modify <fix> <file...> — checkout a fresh task-branch off
# <fix>'s main, grow (append to) the given already-seeded file(s) so each
# shows up as an `M`, not an `A`, in `git diff "$_MERGE_BASE"`, capture
# verify.sh --print-plan output into PLAN_OUT, then restore main and delete
# the branch (mirrors plan_for_branch's own teardown, above).
plan_for_branch_modify() {
    _require_fixture "${1:-}" make_branch_fixture || return 1
    local fix="$1"; shift
    local f
    git -C "$fix" checkout -q -b task-branch
    for f in "$@"; do printf 'grown\n' >> "$fix/$f"; done
    git -C "$fix" commit -q -am "grow"          # M, not A, in `git diff <merge-base>`
    fixture_plan "$fix" "plan_for_branch_modify" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
    git -C "$fix" checkout -q main
    git -C "$fix" branch -q -D task-branch
}

# plan_for_branch_delete <fix> <file...> — like plan_for_branch_modify, but each already-seeded file shows up as a D.
plan_for_branch_delete() {
    _require_fixture "${1:-}" make_branch_fixture || return 1
    local fix="$1"; shift
    local f
    git -C "$fix" checkout -q -b task-branch
    for f in "$@"; do git -C "$fix" rm -q "$f"; done
    git -C "$fix" commit -q -m "delete"
    fixture_plan "$fix" "plan_for_branch_delete" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
    git -C "$fix" checkout -q main
    git -C "$fix" branch -q -D task-branch
}

# plan_for_branch_rename <fix> <src> <dst> <root> <mod-line> — the actual
# rename-based consolidation absorb the A+M broadening exists for: checkout a
# fresh task-branch off <fix>'s main, `git mv` <src> to <dst> (git's
# default rename detection tags this R100 — verified empirically to be
# excluded by --diff-filter=AM, so the mv itself leaves no A/M trace), then
# append <mod-line> to <root> (the C1-required `#[path] mod` declaration) so
# the root shows up as an `M`. Capture PLAN_OUT, restore main, delete branch.
plan_for_branch_rename() {
    _require_fixture "${1:-}" make_branch_fixture || return 1
    local fix="$1" src="$2" dst="$3" root="$4" mod_line="$5"
    git -C "$fix" checkout -q -b task-branch
    mkdir -p "$fix/$(dirname "$dst")"
    git -C "$fix" mv "$src" "$dst"
    printf '%s\n' "$mod_line" >> "$fix/$root"
    git -C "$fix" commit -q -am "rename absorb"
    fixture_plan "$fix" "plan_for_branch_rename" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
    git -C "$fix" checkout -q main
    git -C "$fix" branch -q -D task-branch
}

# plan_for_branch_narrowed <fix> <override> <file...>
# Like plan_for_branch but exports REIFY_AFFECTED_CRATES_OVERRIDE, and also
# captures the typecheck-action plan into PLAN_OUT_NARROW_TC.
PLAN_OUT_NARROW_TC=""
plan_for_branch_narrowed() {
    _require_fixture "${1:-}" make_branch_fixture || return 1
    local fix="$1" _override="$2"; shift 2
    local f
    git -C "$fix" checkout -q -b task-branch
    for f in "$@"; do
        mkdir -p "$fix/$(dirname "$f")"
        printf 'x\n' > "$fix/$f"
        git -C "$fix" add "$f"
    done
    git -C "$fix" commit -q -m "task changes"
    fixture_plan "$fix" "plan_for_branch_narrowed" PLAN_OUT REIFY_AFFECTED_CRATES_OVERRIDE="$_override" bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
    fixture_plan "$fix" "plan_for_branch_narrowed PLAN_OUT_NARROW_TC" PLAN_OUT_NARROW_TC REIFY_AFFECTED_CRATES_OVERRIDE="$_override" bash scripts/verify.sh typecheck --profile debug --scope branch --print-plan
    git -C "$fix" checkout -q main
    git -C "$fix" branch -q -D task-branch
    for f in "$@"; do rm -f "$fix/$f"; done
}

# plan_for_staged_narrowed <fix> <override> <file...>
# Like plan_for but exports REIFY_AFFECTED_CRATES_OVERRIDE and passes --narrow.
# Captures PLAN_OUT (all action) and PLAN_OUT_NARROW_TC (typecheck action).
plan_for_staged_narrowed() {
    _require_fixture "${1:-}" make_fixture || return 1
    local fix="$1" _override="$2"; shift 2
    local f
    for f in "$@"; do
        mkdir -p "$fix/$(dirname "$f")"
        printf 'x\n' > "$fix/$f"
        git -C "$fix" add "$f"
    done
    fixture_plan "$fix" "plan_for_staged_narrowed" PLAN_OUT REIFY_AFFECTED_CRATES_OVERRIDE="$_override" bash scripts/verify.sh all --profile debug --scope staged --narrow --include-infra --print-plan
    fixture_plan "$fix" "plan_for_staged_narrowed PLAN_OUT_NARROW_TC" PLAN_OUT_NARROW_TC REIFY_AFFECTED_CRATES_OVERRIDE="$_override" bash scripts/verify.sh typecheck --profile debug --scope staged --narrow --print-plan
    git -C "$fix" reset -q -- . 2>/dev/null || true
    for f in "$@"; do rm -f "$fix/$f"; done
}

# plan_for_vs_change <fix> — on a fresh task-branch, APPEND a harmless comment
# line to the fixture's scripts/reify_verify/plan.py (a planner module the map
# rows to tests/infra/test_verify_*.sh; NEVER overwrite — it is the SUT),
# commit, then capture the plan WITHOUT --include-infra (the real task-verify
# path). Restores main and deletes the branch when done.
plan_for_vs_change() {
    _require_fixture "${1:-}" make_branch_fixture || return 1
    local fix="$1"
    git -C "$fix" checkout -q -b task-branch
    echo "# task-4523 planner-change simulation sentinel" >> "$fix/scripts/reify_verify/plan.py"
    git -C "$fix" add scripts/reify_verify/plan.py
    git -C "$fix" commit -q -m "task changes"
    fixture_plan "$fix" "plan_for_vs_change" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --print-plan
    git -C "$fix" checkout -q main
    git -C "$fix" branch -q -D task-branch
}

# plan_for_vs_change_incl <fix> — like plan_for_vs_change but passes
# --include-infra. Reuses a fixture plan_for_vs_change restored to main.
plan_for_vs_change_incl() {
    _require_fixture "${1:-}" make_branch_fixture || return 1
    local fix="$1"
    git -C "$fix" checkout -q -b task-branch
    echo "# task-4523 planner-change simulation sentinel (incl)" >> "$fix/scripts/reify_verify/plan.py"
    git -C "$fix" add scripts/reify_verify/plan.py
    git -C "$fix" commit -q -m "task changes"
    fixture_plan "$fix" "plan_for_vs_change_incl" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --include-infra --print-plan
    git -C "$fix" checkout -q main
    git -C "$fix" branch -q -D task-branch
}

# plan_for_vs_map_append <fix> <fixture-relpath> — on a fresh task-branch off
# <fix>, append a sentinel comment to an EXISTING fixture file (already
# copied in by make_branch_fixture), commit, and capture the selective
# (no --include-infra) plan into PLAN_OUT. Mirrors plan_for_vs_change.
plan_for_vs_map_append() {
    _require_fixture "${1:-}" make_branch_fixture || return 1
    local fix="$1" _f="$2"
    git -C "$fix" checkout -q -b task-branch
    echo "# task-5125 map-coverage sentinel" >> "$fix/$_f"
    git -C "$fix" add "$_f"
    git -C "$fix" commit -q -m "task changes"
    fixture_plan "$fix" "plan_for_vs_map_append" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --print-plan
    git -C "$fix" checkout -q main
    git -C "$fix" branch -q -D task-branch
}

# plan_for_vs_map_new <fix> <fixture-relpath> — on a fresh task-branch off
# <fix>, CREATE a new file at a mapped path (not present in the fixture),
# commit, and capture the selective (no --include-infra) plan into PLAN_OUT.
plan_for_vs_map_new() {
    _require_fixture "${1:-}" make_branch_fixture || return 1
    local fix="$1" _f="$2"
    git -C "$fix" checkout -q -b task-branch
    mkdir -p "$fix/$(dirname "$_f")"
    printf 'x\n' > "$fix/$_f"
    git -C "$fix" add "$_f"
    git -C "$fix" commit -q -m "task changes"
    fixture_plan "$fix" "plan_for_vs_map_new" PLAN_OUT bash scripts/verify.sh all --profile debug --scope branch --print-plan
    git -C "$fix" checkout -q main
    git -C "$fix" branch -q -D task-branch
}

# verify_pipeline_map_globs_resolve — print each scripts/verify-pipeline-infra-tests.txt
# glob that expands to zero tests/infra files; return 1 if there is any.
verify_pipeline_map_globs_resolve() {
    local _map="$_VSF_REPO_ROOT/scripts/verify-pipeline-infra-tests.txt"
    local _line _artifact _glob _f _match _bad=""
    while IFS= read -r _line || [ -n "$_line" ]; do
        case "$_line" in
            ''|'#'*) continue ;;
        esac
        read -r _artifact _glob <<< "$_line"
        [ -n "$_glob" ] || continue
        _match=0
        for _f in "$_VSF_REPO_ROOT"/$_glob; do
            [ -f "$_f" ] || continue
            _match=1
        done
        [ "$_match" -eq 1 ] || _bad="${_bad}${_artifact} -> ${_glob}"$'\n'
    done < "$_map"
    if [ -n "$_bad" ]; then
        printf 'glob(s) with zero matching tests/infra files:\n%s' "$_bad"
        return 1
    fi
    return 0
}

# plan_for_noinfra <fix> <scope> <file...> — like plan_for but invokes the
# `test` action WITHOUT --include-infra, so the selective infra leaves
# (scripts/reify_verify/build.py::_selective_infra, held by
# _runs_selective_infra: a SELECTIVE tier, the test family, selected leaves and
# no running infra suite) are NOT suppressed by the wholesale --include-infra
# path.
plan_for_noinfra() {
    _require_fixture "${1:-}" make_fixture || return 1
    local fix="$1" scope="$2"; shift 2
    local f
    for f in "$@"; do
        mkdir -p "$fix/$(dirname "$f")"
        printf 'x\n' > "$fix/$f"
        git -C "$fix" add "$f"
    done
    capture_print_plan PLAN_OUT "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        bash -c 'cd "$1" && exec bash scripts/verify.sh test --profile debug --scope "$2" --print-plan' \
        _ "$fix" "$scope" || true
    git -C "$fix" reset -q -- . 2>/dev/null || true
    for f in "$@"; do rm -f "$fix/$f"; done
}

# _check_scope_header <pattern> — plan_has <pattern>, but first echoes the
# header line so a FAIL reports the classification it actually saw rather than
# just "no match".
_check_scope_header() {
    printf '%s\n' "$PLAN_OUT" | grep -E '^# scope decision' || echo "(no scope-decision line in PLAN_OUT)"
    plan_has "$1"
}

# make_rename_diff_fail_shim VARNAME — build the GV-FAILWIDE-* PATH shim
# directory, writing its path to the named variable: a git that fails ONLY the
# exact --diff-filter=R argument and execs the real git otherwise. Each firing
# is appended to <shim>/fired; plan_for_staged_shimmed diverts verify.sh's
# stderr to <shim>/stderr.log.
make_rename_diff_fail_shim() {
    local _var="$1" dir
    dir="$(mktemp -d)" || return 1
    _TMPDIRS+=("$dir")
    cat > "$dir/git" << STUB_EOF
#!/usr/bin/env bash
for arg in "\$@"; do
    if [ "\$arg" = "--diff-filter=R" ]; then
        echo "\$*" >> "$dir/fired"
        echo "git: simulated rename-source diff failure" >&2
        exit 3
    fi
done
exec $(command -v git) "\$@"
STUB_EOF
    chmod +x "$dir/git"
    printf -v "$_var" '%s' "$dir"
}

# plan_for_staged_shimmed <fix> <shim> <file...> — plan_for's
# stage/capture/unstage body with <shim> first on PATH and stderr diverted to
# <shim>/stderr.log. It cannot just BE plan_for: the C5 WARNING the GV-FAILWIDE
# family asserts on is written to fd 2, which plan_for leaves on the suite's own
# stderr. PATH is PREPENDED, never replaced, so grep/cut/sort stay resolvable
# inside verify.sh.
plan_for_staged_shimmed() {
    _require_fixture "${1:-}" make_fixture || return 1
    _require_fixture "${2:-}" make_rename_diff_fail_shim || return 1
    local fix="$1" shim="$2"; shift 2
    local f
    for f in "$@"; do
        mkdir -p "$fix/$(dirname "$f")"
        printf 'x\n' > "$fix/$f"
        git -C "$fix" add "$f"
    done
    capture_print_plan PLAN_OUT "${REIFY_PLAN_CAPTURE_RETRIES:-3}" \
        bash -c 'cd "$1" && exec env PATH="$2:$PATH" bash scripts/verify.sh all --profile debug --scope staged --include-infra --print-plan 2>"$3"' \
        _ "$fix" "$shim" "$shim/stderr.log" || true
    git -C "$fix" reset -q -- . 2>/dev/null || true
    for f in "$@"; do rm -f "$fix/$f"; done
}
