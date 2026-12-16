#!/usr/bin/env bash
# tests/infra/test_no_new_wallclock_rust_deadlines.sh
#
# Regression guard (tasks #6438, #6597):
#   Flags NEW hand-rolled real-clock deadlines and elapsed-time UPPER bounds
#   across EVERY Rust TEST root, so the flake class de-flaked by tasks #5143,
#   #5422, #5709 and #6438 cannot silently return a FIFTH time -- anywhere in
#   the Rust tests, not merely where the first four happened.
#   #6438 shipped this scoped to the one directory gui/src-tauri/src/tests.
#   #6597 widened it to every crates/*/tests, all three gui/src-tauri test
#   roots and tree-sitter-reify/tests, scanned recursively, with the sites
#   that already existed held in a two-directional baseline ratchet rather
#   than blessed.
#   See SCOPE under KNOWN LIMITS for what that does and does not cover.
#
# The guard itself is a LOAD-INDEPENDENT static grep -- it is NOT a wall-clock
# test, it runs no cargo, no npm and no watcher, and it stays instant at the
# widened scope.
#
# NO COUNT IS RECITED IN THIS FILE'S PROSE -- a rule, not an omission. The
# floors guarding the scan's size are deliberately loose, so a figure written
# into a comment goes stale in silence while the gate stays green. Section 3
# PRINTS every live count instead; the one timing measurement sits at the
# engine's perf note, dated to the change that made it.
#
# ---------------------------------------------------------------------------
# WHY THIS IS A SIBLING OF test_no_new_wallclock_upper_bounds.sh AND NOT AN
# EXTENSION OF IT.
#
# The obvious question a reviewer should ask is why the existing wall-clock
# guard was not simply pointed at the Rust tests. It cannot be. That guard
# STRUCTURALLY cannot reach gui/src-tauri/src/tests/*.rs, for three
# independent reasons, any ONE of which is disqualifying:
#
#   (1) SCOPE. Its detector iterates `"$dir"/*.sh`, and its Section-3 live
#       scan is hard-scoped to SCRIPT_DIR, i.e. tests/infra. It never sees a
#       .rs file, and never looks outside this directory.
#
#   (2) GRAMMAR. Its match conditions are pure SHELL: the `assert` shell-helper
#       keyword, and the `test`/`[` integer operators -le / -lt against an
#       integer literal. Rust has neither. A Rust upper bound on elapsed time
#       is `<` against a `Duration` value -- a construct that guard's grammar
#       cannot express at all, not merely one it happens not to look for.
#
#   (3) LINE JOINER. Its logical-line reconstruction is a bash quote-state
#       machine (single/double-quote tracking, #-comment handling, backslash
#       continuation). Rust's lexical grammar -- `//`, `/* */`, raw strings,
#       paren-balanced macro invocations -- is a different language. Reusing
#       that awk against Rust would be WRONG, not merely imprecise.
#
# Hence: a sibling with its own two rules, not a widened scope on the old one.
# The two guards share a spelling for their escape comment, and nothing else.
# ---------------------------------------------------------------------------
#
# THE TWO RULES, one line each. The canonical statement is the comment block
# on `_wallclock_fingerprints` below -- the ENGINE, which is where the regexes
# actually live and the only place they appear: it carries every spelling
# matched and every spelling deliberately not matched, and the reason for each.
# It sits with the code it describes, so it is the copy to read and the copy to
# keep true -- this summary is deliberately not a second one. (#6597 moved it
# there from `_detect_rust_wallclock_deadline`, which is now a reporting
# wrapper and states no rules of its own.)
#   Rule A -- the raw clock used as a deadline: `Instant::now()` offset by hand
#             (`+` or `.checked_add`) rather than taken through the WaitClock
#             seam watcher_tests.rs provides, or compared against a deadline,
#             in either operand order.
#   Rule B -- an UPPER bound on elapsed time: against a `Duration`, or against
#             a plain number after a scalar accessor (`.as_millis()` and
#             friends), in either operand order. Upper bounds invert under
#             descheduling; LOWER bounds are monotone-safe and are NOT matched.
# Both rules are single-physical-line by construction.
#
# Escape: a same-line comment carrying the token `wallclock` immediately
# followed by `:allow`. It is written apart HERE on purpose -- see SELF-MATCH
# SAFETY below -- and appears contiguously only on the line it actually
# annotates, so `grep -rn` for it counts real escapes and nothing else. (The
# shipped header spelled it out twice in this paragraph, which quietly
# falsified the no-contiguous-copy claim four lines down and put two
# non-escapes into every such audit; fixed in the #6438 review pass.) The form
# mirrors the sibling guard's `#`-comment escape and the PTODO detector's
# `// ptodo:allow`.
#
# ALLOWLIST: NO escape exists in tree. The last one, `far_future_stamp()` in
# watcher_tests.rs, was removed by #9285 when FileWatcher gained an injectable
# clock. That count is CHECKED, not merely asserted here: Section 3 counts escape-annotated lines
# across ALL of `_LIVE_ROOTS`, recursively, and compares them against
# `_ESC_ALLOWLIST_SIZE`, because the detector skips an escaped line without
# counting it and so returns 0 for one escape and for twenty alike. Since #6597
# that claim covers the whole Rust test tree rather than one directory, and it
# survived the widening unchanged: scanning ~44x more files admitted no second
# escape, and the pre-existing sites went to the baseline, NOT to escapes.
# (An earlier draft of
# this guard spelled that site with `checked_add` specifically BECAUSE Rule A
# did not match it. That was a documented bypass masquerading as house style:
# it made the one site invisible AND blessed an undetectable spelling for
# every future one. Rule A now matches both spellings and the site took the
# escape instead.) A new escape should be argued for on its own merits, in
# a review, not added quietly.
#
# KNOWN LIMITS, stated rather than hidden -- this is a lexical guard, not a
# type-aware one, and it covers every Rust TEST root but no production code.
#
# SCOPE, stated first because it bounds every other claim here. `_LIVE_ROOTS`
# is the glob expansion of crates/*/tests plus gui/src-tauri/src/tests,
# gui/src-tauri/tests and tree-sitter-reify/tests, scanned RECURSIVELY. #6438 shipped this guard scoped to the single
# non-recursive directory gui/src-tauri/src/tests, where all four flakes
# happened, and said plainly that the rest of the Rust tree was unguarded;
# #6597 closed that. The glob is deliberate: a new crate's tests are ratcheted
# the day they land, so the guard does not need editing to stay honest, and an
# unmatched glob is rejected loudly rather than skipped.
#
# "EVERY TEST ROOT" IS CHECKED, NOT PROMISED. The three enumerated roots are the
# part no glob covers, and an enumeration is exactly where a root goes missing:
# the #6597 review found gui/src-tauri/src/debug_server/tests unscanned -- 31
# test fns, a CHILD of debug_server::tests, so recursing gui/src-tauri/src/tests
# never reaches it -- in the very crate that produced all four flakes. (Those
# tests have since moved under gui/src-tauri/src/tests, task #6964.) So the
# claim is derived rather than trusted. Section 3 builds ground truth from the
# tree (see SCOPE IS CARGO'S TARGET MODEL below) and reds on any root this list
# does not cover, naming it. A test directory split out tomorrow therefore reds
# the gate instead of quietly becoming a second blind spot.
#
# SCOPE IS CARGO'S TARGET MODEL. A root is in scope when its CONTENTS are tests,
# and Cargo's target kinds decide that without parsing Rust: test, bench and
# example targets are harness code no artifact ships; lib, bin and build targets
# are shipped code and stay out (PRODUCTION CODE IS EXCLUDED, below). Cargo finds
# the three harness kinds in tests/, benches/ and examples/ by name, and a `path`
# key on `[[test]]`, `[[bench]]` or `[[example]]` can put any of them elsewhere,
# so ground truth is both. Benches are in because the production argument rests
# on code that asserts nothing, and an elapsed upper bound is the assert most
# natural in a benchmark: it inverts under load wherever it runs, the gate
# compiles benches, and `test = true` runs one under nextest. Examples share
# that door and are in so each kind gets one rule. A genuinely real-time
# measurement window takes the argued escape. A bench or example root cannot be
# pre-listed in `_LIVE_ROOTS` (a glob matching nothing is a hard error), so the
# check names it the day it lands.
#
# THE BASELINE, AND THE DISTINCTION A READER MUST NOT BLUR. Widening the scan
# could not be a one-line change: violating lines already existed across
# several crates and would have redded the gate on day one. They are listed in
# tests/infra/wallclock-rust-deadline-baseline.txt. A baseline row and an
# escape comment are DIFFERENT CLAIMS, and conflating them is the one way this
# design fails quietly:
#   * an ESCAPE says "this site is LEGITIMATE, and here is the argument, at the
#     site". There is none today (#9285 removed the last, far_future_stamp() in
#     watcher_tests.rs), and adding one also takes a diff to _ESC_ALLOWLIST_SIZE.
#   * a ROW says "PRE-EXISTING DEBT that MUST NOT GROW". Nothing in that file is
#     blessed. Annotating those sites with escapes instead was considered and
#     rejected: it would have edited six files across five crates plus
#     tree-sitter-reify, and it would have blessed every one of them as
#     legitimate.
# The ratchet runs in TWO DIRECTIONS, which is what makes it shrink-only. A live
# record absent from the baseline is `+` and reds; a baseline row matching
# nothing live is `-` and ALSO reds, so a fixed site must be drained in the same
# diff. That follows tests/infra/run-all-classification.manifest, whose stale
# rows red (run-all-classification-lib.sh's classification_orphaned) --
# deliberately not ptodo-baseline.txt's subset-only rule, which
# has no forcing function to drain it (a limitation #6859 accepts openly, and
# one this guard need not inherit at a row count small enough to audit by
# hand -- the run prints it).
#
# PRODUCTION CODE IS EXCLUDED, and this is an argument rather than an
# oversight. A "root" here is a directory whose CONTENTS are tests -- which is
# why gui/src-tauri/src/tests is IN (a test root that happens to live under
# src/) while crates/*/src is OUT. Re-running the two rules over the whole tree
# also matches these production sites, which this guard deliberately drops:
#   * crates/reify-fdm/src/slice.rs:333,340 -- `fn wait_within` polls a real
#     child process for exit within a grace window, then escalates to SIGKILL.
#     (Verified: that file contains no #[cfg(test)] module at all.)
#   * tree-sitter-reify/build_support.rs, fn run_with_timeout -- the identical
#     shape in build-script code.
# Both rules exist for TEST flake: an upper bound on elapsed time INVERTS under
# load. A subprocess grace period asserts nothing, cannot invert into a failure,
# and has no WaitClock seam to be routed through -- it IS a real-time wait, by
# definition. Scanning it would force escape comments onto correctness code and
# would blur what Rule A means.
#
# THE REMAINING BLIND SPOT, named exactly as #6438 named its own. Exactly ONE
# KIND of uncovered location exists on this tree -- a measured claim rather
# than a hopeful one. An inline `#[cfg(test)]` module inside a production
# src/ file is NOT scanned, even though its contents genuinely are tests.
# Finding one lexically needs brace nesting -- i.e. the Rust grammar this guard
# deliberately refuses to grow (see NO LINE JOINER at the engine). One instance
# is known and measured: crates/reify-eval/src/compute_targets/fdm_slice.rs:821
# (`elapsed < Duration::from_secs(10)`), inside the #[cfg(test)] mod that starts
# at line 480. It is uncovered. A reader should not assume otherwise, and the
# honest fix is to move such tests to a tests/ root rather than to teach this
# grep to parse Rust.
#
# WHAT MAKES "ONE" TRUE is the completeness check above -- an earlier draft of
# this widening left a test root out, and with it there were TWO uncovered
# locations, not one, with nothing here able to see the second.
#
# FALSE NEGATIVES, i.e. shapes that get past it by construction:
#   * A named constant: `assert!(elapsed < TIMEOUT_BUDGET)` carries neither a
#     `Duration::` token nor a scalar accessor on the line, so Rule B cannot
#     see it. Chasing it would need type resolution (or a const-name index),
#     which is out of proportion to a grep.
#   * The raw clock bound to a variable BEFORE the comparison:
#     `let now = Instant::now();` ... `if now >= deadline`. Rule A's
#     comparison half sees `Instant::now()` next to an operator, not a
#     variable that once held it -- one hop of dataflow, the same blind spot
#     as the named constant above. Note the hop has to be taken deliberately:
#     the natural spellings of both halves ARE matched, so this is a shape you
#     write around the guard, not one you fall into.
#   * A construct split across physical lines, since neither rule joins lines
#     (see the detector for why that is deliberate). rustfmt keeps every shape
#     above on one line at any realistic width, so this bites a hand-wrapped
#     site.
#
# FALSE POSITIVE -- exactly one, and it is deliberate:
#   * PROSE IS NOT EXEMPT. Both rules scan every physical line, comments
#     included, so a doc comment that QUOTES a forbidden shape (e.g.
#     `/// e.g. assert!(elapsed < Duration::from_secs(2))`) is reported as a
#     violation. Fixture 2z pins that, rather than leaving it as folklore for
#     the next author to discover from a red run. Exempting `//` lines was
#     considered and rejected: it is the first step toward the Rust-grammar
#     joiner this guard deliberately does not have (`/* */`, raw strings, a
#     `//` inside a string literal), and the remedy is already cheap --
#     annotate that one line with the escape, or describe the shape without
#     writing it out, as this header's own rule descriptions do.
#
# Neither gap is silent: the REAL-CLOCK LEDGER in watcher_tests.rs is the prose
# half that covers what a grep cannot, and review is the backstop for both.
#
# SELF-MATCH SAFETY (two directions, do not conflate them):
#   * This guard never scans .sh files, so the Rust fixture strings below can
#     be written as plain literals -- readable, and impossible for this guard
#     to see. Do NOT "helpfully" apply the sibling guard's variable-assembly
#     convention to them; that convention exists because that guard scans its
#     own directory, and this one does not.
#   * The SIBLING guard DOES scan this file (its live scan covers all of
#     tests/infra except its own basename). So no line here may carry
#     `assert` + a `-le`/`-lt <int>` upper bound + a time lexeme. No assertion
#     below uses either operator: rc checks use `-eq`, and the few that are not
#     equalities use `-ne` (a root list is non-empty, a bad root is non-zero) or
#     `-ge` (the file-count floor). `-ge` in particular is not a slip -- a floor
#     is a LOWER bound, and a lower bound is both the only direction that means
#     anything there and the direction that guard is deliberately blind to.
#     Verified: the sibling guard is green on this file.
#   * THE BASELINE FILE, tests/infra/wallclock-rust-deadline-baseline.txt, holds
#     verbatim copies of forbidden shapes -- and is invisible to BOTH guards
#     by file type: this one scans *.rs (fixture 4a-4 pins that), the sibling
#     scans *.sh. So it needs no escapes, no assembly convention, and it cannot
#     fingerprint itself into permanent self-reference. Keep it a .txt.
#
# The escape token itself IS assembled from two adjacent single-quoted parts,
# so this file contains no contiguous copy of it -- writing one would silently
# annotate this line for the sibling guard and would pollute any in-tree
# "count the escapes" audit.
#
# Auto-discovered by tests/infra/run_all.sh via the test_*.sh glob; declared
# `pool` in run-all-classification.manifest (hermetic, load-independent).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

[ -f "$SCRIPT_DIR/test_helpers.sh" ] || {
    echo "ERROR: test_helpers.sh not found at $SCRIPT_DIR/test_helpers.sh" >&2
    exit 1
}
source "$SCRIPT_DIR/test_helpers.sh"

[ -f "$SCRIPT_DIR/wallclock_rust_guard_lib.sh" ] || {
    echo "ERROR: wallclock_rust_guard_lib.sh not found at $SCRIPT_DIR/wallclock_rust_guard_lib.sh" >&2
    exit 1
}
source "$SCRIPT_DIR/wallclock_rust_guard_lib.sh"

echo "=== Rust real-clock deadline / upper-bound regression guard ==="

# EVERY PATH BELOW IS RESOLVED FROM THE REPO ROOT, pinned once here.
#
# The scan roots in Section 3 are written repo-relative, and that is not
# cosmetic: grep echoes each match's path under the root exactly as it was
# named, so a repo-relative root is what makes a fingerprint repo-relative --
# which is what the committed baseline holds, and what keeps it portable
# across machines and worktrees. Absolute roots would bake this checkout's
# path into every row.
#
# Sections 1, 2 and 4 are unaffected: their roots are absolute mktemp dirs.
cd "$REPO_ROOT" || {
    echo "ERROR: cannot cd to REPO_ROOT ($REPO_ROOT)" >&2
    exit 1
}

# Collect all mktemp -d directories for cleanup at EXIT. Individual
# `trap ... EXIT` calls replace each other; a single handler over an array
# ensures every tmpdir is removed regardless of which section runs last.
# (Same idiom as the sibling guard.)
_TMPDIRS=()
trap '[ "${#_TMPDIRS[@]}" -gt 0 ] && rm -rf "${_TMPDIRS[@]}"' EXIT

# ===========================================================================
# Section 3: LIVE GUARD -- the ratchet, over EVERY Rust test root.
#
# The roots this covers and why the pre-existing sites are BASELINED rather
# than escaped are argued once, in the header (SCOPE, THE BASELINE). What the
# scan came to on THIS run is printed below. Neither is restated here.
#
# FOUR ASSERTIONS, and each one covers a way the other three can lie:
#   (1) THE ROOT LIST IS REAL, AND COMPLETE. Every entry exists; the list names
#       the roots known to hold baselined sites; and it is diffed against ground
#       truth derived from the tree, so a test root NOBODY thought of cannot sit
#       unscanned -- the failure the #6597 review found. A glob that expanded to
#       nothing would otherwise leave a shorter list that still passes
#       everything else.
#   (2) THE RATCHET HOLDS, in both directions -- no new violation, and no
#       stale row.
#   (3) THE FLOOR. Files were actually scanned. A subset oracle is trivially
#       satisfied by the empty set, and once the baseline is drained to zero
#       -- the goal -- nothing else here would notice a scan of nothing.
#   (4) THE ESCAPE COUNT still matches the allowlist. The ratchet cannot see
#       an escaped line at all, so widening the scan must not quietly admit an
#       unargued escape from some other crate.
# ===========================================================================
echo ""
echo "--- Section 3: live scan of every Rust test root ---"

# Every Rust TEST ROOT, repo-relative (see the cd at the top of this file).
# `crates/*/tests` rather than an enumerated list so a new crate's tests are
# ratcheted the day they land -- the guard must not need editing to stay
# honest. An unmatched glob leaves the literal pattern string as an array
# element, which _wallclock_assert_roots rejects loudly rather than skipping.
#
# PRODUCTION CODE IS DELIBERATELY EXCLUDED, and roots are directories whose
# CONTENTS are tests -- which is why gui/src-tauri/src/tests is in (a test root
# that happens to live under src/) while crates/*/src is out. See KNOWN LIMITS
# in the header for the argument and the sites it drops.
_LIVE_ROOTS=(
    crates/*/tests
    gui/src-tauri/src/tests
    gui/src-tauri/tests
    tree-sitter-reify/tests
)

_BASELINE_FILE="$SCRIPT_DIR/wallclock-rust-deadline-baseline.txt"

# --- (1) the root list is real ---------------------------------------------
assert "live scan: _LIVE_ROOTS is non-empty" \
    test "${#_LIVE_ROOTS[@]}" -ne 0

_s3_missing=0
for _s3_root in "${_LIVE_ROOTS[@]}"; do
    [ -d "$_s3_root" ] && continue
    echo "_LIVE_ROOTS entry is not a directory: $_s3_root" >&2
    _s3_missing=$((_s3_missing + 1))
done
assert "live scan: every _LIVE_ROOTS entry exists on disk" \
    test "$_s3_missing" -eq 0

# The named members are the ones that would make a collapsed glob obvious: a
# `crates/*/tests` that matched nothing still leaves the enumerated roots
# behind, and the list would look plausible. Naming two crates known to hold
# baselined sites means the list cannot shrink silently.
# The root the #6597 review found MISSING, gui/src-tauri/src/debug_server/tests,
# is gone: its tests moved under gui/src-tauri/src/tests (task #6964), which
# recursion reaches. A root like it reappearing is the general completeness
# check's job below.
for _s3_want in gui/src-tauri/src/tests \
                gui/src-tauri/tests \
                crates/reify-audit/tests crates/reify-fdm/tests \
                tree-sitter-reify/tests; do
    _s3_found=0
    for _s3_root in "${_LIVE_ROOTS[@]}"; do
        [ "$_s3_root" = "$_s3_want" ] && { _s3_found=1; break; }
    done
    assert "live scan: _LIVE_ROOTS contains $_s3_want" \
        test "$_s3_found" -eq 1
done

# THE LIST IS COMPLETE -- checked against the tree, not asserted in the header.
# Naming members one at a time can only pin the roots someone thought of; the
# failure the #6597 review actually found was a root NOBODY thought of
# (gui/src-tauri/src/debug_server/tests). So ground truth is DERIVED, from the
# two sources the header's SCOPE IS CARGO'S TARGET MODEL paragraph names:
# directory names first, then Cargo-declared target paths. `git ls-files` is the
# right source for both precisely because it is TRACKED-only -- an untracked
# scratch directory must not red the gate.
#
# Coverage is by PREFIX, not equality: the roots scan recursively, so a nested
# `a/tests/b/tests` is genuinely reached from `a/tests`. A TOP-LEVEL tests/ is
# derived too. Both are pinned in Section 4f.
_s3_gt_rc=0
_s3_gt="$(git ls-files '*.rs' | _wallclock_candidate_test_roots)" || _s3_gt_rc=$?
assert "live scan: the ground-truth test-root derivation succeeds" \
    test "$_s3_gt_rc" -eq 0

# The derivation itself must not be vacuous: a `sed` or `git` that silently
# stopped producing roots would make the completeness check below trivially
# true, which is the same empty-set hole Section 4e exists to close one layer
# down. The floor is deliberately loose, and it is a LOWER bound because that
# is the only direction that means anything for a tree that grows.
_s3_gt_n="$(_emit_record_stream "$_s3_gt" | grep -c . || true)"
assert "live scan: the ground-truth derivation found a plausible number of test roots" \
    test "$_s3_gt_n" -ge 20

# THE OTHER HALF of ground truth: targets a Cargo.toml PLACES, which no
# directory name gives away. The manifests come from `git ls-files` for the same
# reason the sources do -- tracked-only -- through a glob pathspec, so the
# top-level manifest is listed with the nested ones.
_s3_man_rc=0
_s3_manifests="$(git ls-files -- ':(glob)**/Cargo.toml')" || _s3_man_rc=$?
assert "live scan: the Cargo manifest listing succeeds" \
    test "$_s3_man_rc" -eq 0

# A floor for the reason given above it: a pathspec that stopped matching would
# leave the declared-target derivation reading nothing, the completeness check
# passing on that, and nothing else here noticing.
_s3_man_n="$(_emit_record_stream "$_s3_manifests" | grep -c . || true)"
assert "live scan: the manifest listing found a plausible number of Cargo.toml files" \
    test "$_s3_man_n" -ge 10

# stderr is NOT diverted: a manifest the derivation cannot read is named in the log.
mapfile -t _s3_manifest_list < <(_emit_record_stream "$_s3_manifests")
_s3_decl_rc=0
_s3_decl="$(_wallclock_declared_target_dirs "${_s3_manifest_list[@]}")" || _s3_decl_rc=$?
assert "live scan: the Cargo-declared target derivation succeeds" \
    test "$_s3_decl_rc" -eq 0
_s3_decl_n="$(_emit_record_stream "$_s3_decl" | grep -c . || true)"

_s3_unc_rc=0
_s3_uncovered="$({ _emit_record_stream "$_s3_gt"; _emit_record_stream "$_s3_decl"; } \
    | LC_ALL=C sort -u \
    | _wallclock_uncovered_test_roots "${_LIVE_ROOTS[@]}")" || _s3_unc_rc=$?
assert "live scan: the completeness check runs (returns 0 -- the LIST is the result)" \
    test "$_s3_unc_rc" -eq 0

if [ -n "$_s3_uncovered" ]; then
    echo "" >&2
    echo "Tracked Rust TEST ROOTS that _LIVE_ROOTS does not cover:" >&2
    printf '%s\n' "$_s3_uncovered" | sed 's/^/  /' >&2
    echo "" >&2
    echo "Each directory above is a tests/, benches/ or examples/ directory, or the" >&2
    echo "directory of a Cargo [[test]]/[[bench]]/[[example]] 'path =' target. It holds" >&2
    echo "tracked Rust code that this guard is NOT scanning, so a hand-rolled deadline or" >&2
    echo "an elapsed upper bound can land there unseen. Add it to _LIVE_ROOTS above." >&2
    echo "A target whose path sits in production code (src/) is the exception: move it to" >&2
    echo "a tests/, benches/ or examples/ root rather than widening the scan into shipped" >&2
    echo "code. If a root is genuinely not a test root, say why in the header's SCOPE IS" >&2
    echo "CARGO'S TARGET MODEL paragraph rather than quietly narrowing the derivation --" >&2
    echo "an unexplained exclusion is how the gap this check exists to catch got here." >&2
fi

assert "live scan: _LIVE_ROOTS covers EVERY tracked Rust test root" \
    test -z "$_s3_uncovered"

# --- (2) the ratchet holds, in both directions -----------------------------
assert "live scan: the baseline file exists" test -f "$_BASELINE_FILE"

_s3_rc=0
_wallclock_baseline_check "$_BASELINE_FILE" "${_LIVE_ROOTS[@]}" || _s3_rc=$?
assert "live scan: no NEW hand-rolled deadlines or elapsed upper bounds, and no STALE baseline rows (returns 0)" \
    test "$_s3_rc" -eq 0

# --- (3) the non-vacuity floor ---------------------------------------------
# The floor is deliberately loose: it must catch a root list that collapsed,
# without churning every time a test file is added or deleted. It is a LOWER
# bound, which is the only direction that means anything here -- an upper
# bound would red on a growing tree. The actual count is printed, not written
# down; a loose floor and an exact number in a comment are what let the two
# drift apart unnoticed.
#
# RC IS CAPTURED, NOT INHERITED. A bad root returns the validator's 2, and an
# unguarded command substitution under `set -euo pipefail` would abort the
# whole script on it -- taking Sections 4a-4f and the "Results:" summary with
# it, so the run that found the problem could not report anything, including
# the problem. Verified before this was fixed: breaking the glob to
# `crates/*/testsXX` exited 2 here and printed no summary line at all. The two
# live calls above already capture rc this way; these two did not.
_s3_files_rc=0
_s3_files="$(_wallclock_files_scanned "${_LIVE_ROOTS[@]}")" || _s3_files_rc=$?
assert "live scan: the floor runs -- every root was scannable (returns 0)" \
    test "$_s3_files_rc" -eq 0
# The default keeps a broken scan reporting a second named FAIL rather than a
# bare "integer expression expected" from an empty capture.
assert "live scan: the floor -- at least 1000 .rs files were actually scanned" \
    test "${_s3_files:-0}" -ge 1000

# WHAT THIS RUN ACTUALLY SCANNED, printed rather than recited -- the four
# figures the prose above deliberately does not carry. It also makes the
# ratchet's PROGRESS visible: the baseline is meant to shrink, and a row count
# in a passing run's log is how anyone sees whether it is. Rows are counted
# through the ratchet's own loader, so "what counts as a row" is not spelled
# twice.
_s3_rows="$(_wallclock_baseline_rows "$_BASELINE_FILE" 2>/dev/null | grep -c . || true)"
echo "  scanned: ${#_LIVE_ROOTS[@]} roots (${_s3_gt_n} named tests/benches/examples in tree, ${_s3_decl_n} Cargo-declared target dirs), ${_s3_files:-0} .rs files, ${_s3_rows} baselined rows"

# --- (4) the escape allowlist ----------------------------------------------
# The allowlist as a NUMBER rather than as prose. No escape: the last one,
# `far_future_stamp()` in watcher_tests.rs, was removed by #9285 when
# FileWatcher gained an injectable clock, and this was lowered to match.
# Changing this line is the reviewable act; see the header's ALLOWLIST
# paragraph before you do. Widening the scan did NOT raise it: the
# pre-existing sites went into the baseline, not into escapes.
_ESC_ALLOWLIST_SIZE=0

_s3_esc_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s3_esc_tmpdir")

# Same rc capture as the floor, and for the same reason.
_s3_esc_rc=0
_s3_esc_count="$(_count_rust_wallclock_escapes "${_LIVE_ROOTS[@]}" \
    2>"$_s3_esc_tmpdir/escapes.txt")" || _s3_esc_rc=$?
assert "live scan: the escape counter runs -- every root was scannable (returns 0)" \
    test "$_s3_esc_rc" -eq 0
# -1 rather than 0 as the broken-scan default: 0 is a legitimate answer, and
# the one this assertion accepts today, and a sentinel that could never
# be right is the honest stand-in for "there is no answer".
_s3_esc_count="${_s3_esc_count:--1}"

if [ "$_s3_esc_count" != "$_ESC_ALLOWLIST_SIZE" ]; then
    echo "" >&2
    echo "Escape-annotated lines across all Rust test roots: $_s3_esc_count; the allowlist says $_ESC_ALLOWLIST_SIZE." >&2
    echo "The annotated lines are:" >&2
    cat "$_s3_esc_tmpdir/escapes.txt" >&2
    echo "" >&2
    echo "An escape suppresses BOTH rules on its line, so each one is a hole in this guard." >&2
    echo "If the new site is genuinely legitimate, argue it where the next reader will find" >&2
    echo "it -- in a doc comment at the site -- and raise" >&2
    echo "_ESC_ALLOWLIST_SIZE in this file so the change is visible in review. If a site was" >&2
    echo "REMOVED, lower it. Do not delete this assertion: it is the only thing standing" >&2
    echo "between one argued escape and an allowlist nobody reads." >&2
    echo "NOTE an escape is NOT the remedy for a baselined site -- a baseline row says" >&2
    echo "'debt, must not grow', an escape says 'legitimate'. Do not convert one to the" >&2
    echo "other to quiet a red." >&2
fi

assert "live scan: escape-annotated line count matches the allowlist size" \
    test "$_s3_esc_count" -eq "$_ESC_ALLOWLIST_SIZE"

test_summary
