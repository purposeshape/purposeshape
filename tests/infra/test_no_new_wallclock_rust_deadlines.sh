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

# Escape token, assembled from parts (see SELF-MATCH SAFETY above).
_ESC_TOKEN='wallcl''ock:allow'

# Collect all mktemp -d directories for cleanup at EXIT. Individual
# `trap ... EXIT` calls replace each other; a single handler over an array
# ensures every tmpdir is removed regardless of which section runs last.
# (Same idiom as the sibling guard.)
_TMPDIRS=()
trap '[ "${#_TMPDIRS[@]}" -gt 0 ] && rm -rf "${_TMPDIRS[@]}"' EXIT

# _fixture <dir> <basename> <line>...
# Write a fixture source file into a mktemp dir -- NEVER into the real tree.
_fixture() {
    local dir="$1" base="$2"
    shift 2
    : > "$dir/$base"
    local line
    for line in "$@"; do
        printf '%s\n' "$line" >> "$dir/$base"
    done
}

# ---------------------------------------------------------------------------
# _wallclock_assert_roots <root>...
#
# THE ROOT VALIDATOR, shared by every scanning function below so a bad root
# cannot enter through one door after being refused at another. Returns 0 if
# every <root> is an existing directory; otherwise names the offender on
# stderr and returns 2.
#
# 2 SPECIFICALLY, because that is grep's "an input was unusable" code, and
# every caller here already distinguishes rc 0 (clean) / rc 1 (a real finding)
# / rc >= 2 (the scan itself is broken). Collapsing a bad root into rc 0 is the
# vacuity hole Section 4e exists to close; collapsing it into rc 1 would be
# only marginally better, since it would be read as "there are violations".
#
# THE FAILURE THIS IS REALLY FOR is an UNMATCHED GLOB. `$REPO_ROOT/crates/*/tests`
# expanding to nothing leaves bash's default behaviour: the LITERAL pattern
# string, `.../crates/*/tests`, as a single array element. grep would report
# that as one missing path and, with the baseline drained to zero, everything
# downstream would be consistent and empty. So the check is on the root list,
# before any scanning, and it is loud.
#
# IT ALSO REJECTS AN OVERLAPPING PAIR -- one root equal to, or nested inside,
# another. That is a DIFFERENT failure with the same remedy. Every root is
# scanned RECURSIVELY, so grep visits a nested root's files once per root and
# the engine emits each violating line twice; because the baseline comparison
# is a deliberate MULTISET, those second copies arrive as `+` records that
# read exactly like new violations. Nothing downstream can tell them apart,
# and the completeness check cannot warn about them either -- it treats a
# descendant as COVERED by design (4f-2), which is correct for its own
# question and blind to this one. So the list is checked for overlap here,
# once, before any scanning (fixtures 4e-10, 4e-11).
# ---------------------------------------------------------------------------
_wallclock_assert_roots() {
    local _r
    for _r in "$@"; do
        [ -d "$_r" ] && continue
        echo "ERROR: wallclock scan root is not a directory: $_r" >&2
        if [ -e "$_r" ]; then
            echo "  It exists but is not a directory. A root names a TREE to scan; scanning" >&2
            echo "  a single file where a tree was intended is the same vacuity hole." >&2
        else
            echo "  It does not exist. If it looks like a glob pattern rather than a path," >&2
            echo "  that glob matched nothing and bash left the pattern string behind." >&2
        fi
        return 2
    done

    # OVERLAP, by POSITION rather than by value: the duplicate case is `$i` and
    # `$j` holding the SAME string, so a `[ "$_a" = "$_b" ] && continue` guard
    # over a value pair would skip the very case it most needs to catch.
    #
    # The pattern is quoted except for the trailing `/*`, exactly as in
    # _wallclock_uncovered_test_roots: a root is a PATH, not a pattern, and the
    # separator is what makes one root a parent of another. An unquoted
    # `${_roots[_i]}*` would call `src2` a child of `src` and reject a list that
    # is fine (fixture 4e-11).
    #
    # Lexical, deliberately: it compares the strings as written, so `a/tests`
    # and `./a/tests` read as distinct. The lists this guards are written by
    # hand in one style, and resolving paths here would trade a cheap exact
    # check for a symlink-following one with its own surprises.
    local -a _roots=("$@")
    local _i _j _n="${#_roots[@]}"
    for (( _i = 0; _i < _n; _i++ )); do
        for (( _j = 0; _j < _n; _j++ )); do
            [ "$_i" -eq "$_j" ] && continue
            case "${_roots[_j]}" in
                "${_roots[_i]}")
                    echo "ERROR: wallclock scan root listed twice: ${_roots[_i]}" >&2
                    ;;
                "${_roots[_i]}"/*)
                    echo "ERROR: wallclock scan root ${_roots[_j]} is nested inside ${_roots[_i]}" >&2
                    ;;
                *) continue ;;
            esac
            echo "  Roots are scanned RECURSIVELY, so the inner one is already covered and" >&2
            echo "  every violating line beneath it would be fingerprinted TWICE. The ratchet" >&2
            echo "  compares MULTISETS, so those second copies would be reported as new" >&2
            echo "  violations that no edit can fix. Drop the redundant entry." >&2
            return 2
        done
    done
    return 0
}

# ---------------------------------------------------------------------------
# _wallclock_files_scanned <root>...
#
# THE NON-VACUITY FLOOR. Prints (stdout) the number of *.rs files under
# <root>..., recursively. Returns 0, or the validator's 2 for a bad root.
#
# WHAT IT IS FOR: the ratchet is a subset oracle, and a subset oracle is
# trivially satisfied by the empty set. Asserting the count is what makes
# "no new violations" mean "we looked, and there were none" rather than
# "we looked at nothing". The stale direction covers this only while the
# baseline is non-empty -- i.e. only until this ratchet succeeds.
#
# `find` rather than `grep -rl -e ''`: an EMPTY .rs file matches no line, so
# grep would not list it, and the count would silently disagree with the
# number of files a reader would count by hand. The floor's whole job is to be
# a number you can trust without re-deriving it.
# ---------------------------------------------------------------------------
_wallclock_files_scanned() {
    _wallclock_assert_roots "$@" || return $?

    local _n _rc=0
    _n="$(find "$@" -type f -name '*.rs' -print | wc -l)" || _rc=$?
    [ "$_rc" -eq 0 ] || return "$_rc"

    echo "$_n"
    return 0
}

# ---------------------------------------------------------------------------
# _wallclock_fingerprints <root>...
#
# THE ENGINE. Every rule-matching path in this file goes through here: the
# detector below is a reporting wrapper over it, and the baseline ratchet
# compares its output against a committed file. Rule A and Rule B therefore
# exist in exactly ONE place (SPOT) -- a second copy for the baseline path
# would be a straight duplication of the one thing this guard actually knows.
#
# Prints, to stdout, one FINGERPRINT per violating line across all <root>s,
# recursively, `*.rs` only, escape-annotated lines excluded:
#
#     <path> :: <whitespace-trimmed-line-text>
#
# LINE NUMBERS ARE ERASED on purpose. A fingerprint names a SITE, and an edit
# above a site does not move the site -- baselining `file:216:` instead would
# red the gate on every unrelated insertion in the same file. Same rationale
# as ptodo.rs::fingerprint.
#
# PATHS ARE ECHOED AS THE ROOT WAS NAMED -- grep resolves each <root> against
# the CURRENT DIRECTORY and prints paths under it verbatim. So a repo-relative
# root yields repo-relative records (what the baseline file holds) and an
# absolute mktemp root yields absolute ones (what the fixtures assert). The
# function itself knows nothing about the repo; fixing the cwd is the caller's
# job, and Section 3 does it once for the whole script.
#
# OUTPUT IS SORTED, GLOBALLY and under LC_ALL=C. Both halves matter. The
# ratchet compares two streams with `comm`, which is only correct if they were
# sorted the SAME way, so the collation is pinned rather than inherited: the
# live records sort DIFFERENTLY under en_US.UTF-8 than under C (measured --
# the `Ok(None) if ...` row moves), and a baseline generated on one machine
# would otherwise report phantom +/- records on another.
#
# OUTPUT IS A MULTISET, NOT A SET -- see Section 4b and the `sort` below.
#
# EXIT CODES, following grep's: 0 with records, 0 with none (grep's rc 1 means
# "clean", not "broken"), and grep's rc >= 2 PROPAGATED, because an unreadable
# or non-existent root must never reach the comparison looking clean.
#
# THE TWO RULES, canonically -- this is the ONE copy. Both are single-physical-line
# by construction, and both scan every line including comments.
#
#   Rule A  (Instant::now\(\)[[:space:]]*(\+|\.checked_add|[<>]=?))
#           |([<>]=?[[:space:]]*Instant::now\(\))
#           A real-clock deadline built by hand: reading the raw clock and
#           offsetting from it, instead of going through the WaitClock seam --
#           or, in the trailing alternatives, CHECKING such a deadline by
#           comparing the raw clock against it. Those comparison alternatives
#           were added in the #6438 review pass, and they close the one gap
#           that mattered: the offset half is defeated by a line break alone.
#           `let start = Instant::now();` on one line and
#           `let deadline = start + Duration::from_secs(5);` on the next puts
#           `Instant::now()` adjacent to nothing, and no Rule B token appears
#           anywhere either -- so the entire construct #6438 deleted could
#           have been rewritten straight past the guard without one
#           deliberate evasion. A deadline is inert until it is compared
#           against the clock, so the comparison line is where an otherwise
#           invisible one resurfaces. BOTH operand orders are matched
#           (`Instant::now() < deadline` and `deadline > Instant::now()`), and
#           BOTH directions: unlike Rule B, direction carries no safety
#           meaning here -- comparing the raw clock against a deadline is the
#           hand-rolled poll loop whichever way round it is written.
#           BOTH offset spellings are matched too. `checked_add` was originally left out
#           on the theory that it signals deliberate intent -- but intent is
#           not the property being guarded, and leaving it out meant
#           `Instant::now().checked_add(Duration::from_secs(5)).unwrap()` was
#           a completely invisible way to write the very deadline this rule
#           exists to catch. It is now matched, and the one legitimate site it
#           then found (far_future_stamp in watcher_tests.rs, since removed by
#           #9285) carried an escape that argued its case at the site -- the
#           reviewable outcome, and
#           strictly better than a spelling nobody can see.
#           The rule deliberately spares:
#             * `let t0 = Instant::now();`          -- a synthetic-clock seed
#             * `VirtualClock::new(Instant::now())` -- likewise
#             * `clock.now() + timeout`             -- the blessed seam itself
#             * `t0 + Duration::from_millis(150)`   -- synthetic arithmetic
#
#   Rule B  (<=?[[:space:]]*Duration::)|(Duration::[a-z_]*\([^)]*\)[[:space:]]*>)
#           |(\.as_<scalar>\(\)[[:space:]]*<=?)
#           |(>=?[[:space:]]*<expr>\.as_<scalar>\(\))
#           An UPPER bound against a Duration -- what a Rust upper bound on
#           elapsed time looks like, whether the left operand is `x.elapsed()`
#           or a bound variable holding it. That is exactly why the rule does
#           not key on `.elapsed()`: the bound deleted from what is now
#           watcher_drop_wakes_and_joins_a_worker_parked_indefinitely
#           compared a bound variable, and an .elapsed()-keyed rule would have
#           missed it.
#           THREE spellings, because an upper bound has three natural ones and
#           a guard that caught only the first would pass while the flake
#           landed: `elapsed < Duration::..`, `elapsed <= Duration::..`, and the
#           reversed `Duration::.. > elapsed` / `Duration::.. >= elapsed`.
#           `elapsed >= Duration::..` / `elapsed > Duration::..` are NOT matched:
#           per watcher_tests.rs's own invariant note, LOWER bounds are monotone
#           under descheduling and are the safe form. Note the two halves of the
#           rule are mirror images on purpose -- the operand order decides which
#           direction a comparison bounds, so `Duration::` on the left with `>`
#           means the same thing as `Duration::` on the right with `<`.
#           THE SCALAR FAMILY (the two trailing alternatives, added in the
#           #6438 review pass) is that same bound with the TYPE ERASED:
#           `assert!(start.elapsed().as_millis() < 500)` and
#           `assert!(elapsed.as_secs_f64() <= 2.0)` state exactly the
#           starvation-invertible claim the Duration alternatives exist to
#           catch, while carrying no `Duration::` token anywhere on the line
#           -- so those alternatives could not see them at all. The accessor
#           list is explicit (as_millis, as_micros, as_nanos, as_secs_f32,
#           as_secs_f64, as_secs) rather than a blanket `as_[a-z_]*`, which
#           would flag ordinary comparisons like `a.as_str() < b`. Direction
#           is preserved exactly as above: the forward alternative takes only
#           `<` / `<=` AFTER the accessor and the reversed one only `>` / `>=`
#           BEFORE it, so `elapsed.as_millis() >= 150` and
#           `150 < elapsed.as_millis()` -- both LOWER bounds -- stay clean.
#
# NO LINE JOINER, deliberately -- and this is the sharpest difference from the
# sibling guard, which needs a bash quote-state machine. Both rules here are
# single-physical-line constructs: `Instant::now() +` is one token pair, and a
# comparison operator sits on the same line as the `Duration::` it compares
# against in every formatting rustfmt produces. So a physical-line escape
# comment is EXACT, and a Rust-grammar joiner (`//`, `/* */`, raw strings,
# paren-balanced macros) would be substantial complexity for zero detection
# gain -- and would be a fresh source of bugs in a guard whose whole value is
# being trivially auditable.
# ---------------------------------------------------------------------------
_wallclock_fingerprints() {
    # SAME validation as the floor, so a bad root cannot slip in through the
    # engine and contribute zero records to a comparison that then reports
    # "clean" for it (fixture 4e-5).
    _wallclock_assert_roots "$@" || return $?

    # The escape token is split across two adjacent single-quoted strings so
    # this source file holds no contiguous copy of it (see SELF-MATCH SAFETY
    # in the header).
    local _esc_re; _esc_re='wallcl''ock:allow'
    local _rule_a
    _rule_a='(Instant::now\(\)[[:space:]]*(\+|\.checked_add|[<>]=?))'
    _rule_a="${_rule_a}"'|([<>]=?[[:space:]]*Instant::now\(\))'
    local _rule_b
    _rule_b='(<=?[[:space:]]*Duration::)|(Duration::[a-z_]*\([^)]*\)[[:space:]]*>)'
    # Scalar-accessor family, composed in rather than spelled inline so the
    # accessor list appears once instead of twice (the same composition idiom
    # the sibling guard uses for its `_wc_var_sfx`). The `<expr>` before the
    # accessor in the reversed alternative is deliberately narrow -- an
    # identifier with dots -- because a blanket `.*` there would let any `>`
    # earlier on the line (a `->` return arrow, a generic close) drag an
    # innocent line in.
    local _scal; _scal='(millis|micros|nanos|secs_f32|secs_f64|secs)'
    _rule_b="${_rule_b}"'|(\.as_'"${_scal}"'\(\)[[:space:]]*<=?)'
    _rule_b="${_rule_b}"'|(>=?[[:space:]]*[A-Za-z_][A-Za-z0-9_.]*\.as_'"${_scal}"'\(\))'

    # ONE grep for the whole scan, not one [[ =~ ]] per line. The detector
    # this replaced justified its per-line bash loop against `echo | grep` per
    # line -- true, but it never weighed one grep for the ENTIRE scan.
    # THE ONE MEASUREMENT IN THIS FILE, deliberately DATED rather than live:
    # it justifies a design choice, so it need not track the tree and cannot
    # go stale into a lie the way a recited count can. Measured when the
    # engine replaced the loop (#6597): the bash
    # loop over ONE ~30-file directory took 0.518s, while this whole function
    # over the entire live root set -- 36 roots, 1331 files, 679k lines at the
    # time -- took ~0.13s end to end, about 0.10s of it the grep itself, over a
    # 0.10-0.44s spread across eight runs on a busy host. The loop at that
    # scale would cost ~30s in a gate that is supposed to be instant. For what
    # the scan covers TODAY, read the line Section 3 prints.
    # `-a` IS NOT OPTIONAL. Without it GNU grep stops at the first NUL byte in
    # a file, prints "binary file matches" to STDERR and contributes NOTHING to
    # the captured stdout -- so a violating line in such a file would vanish
    # from the record stream while rc stayed 0, and the guard would report "we
    # looked, and there were none" about a file it never read. The floor cannot
    # notice, because it counts with `find` and still counts the skipped file.
    # A silent skip is the one failure mode this guard is built not to have
    # (fixture 4e-8).
    local _hits _rc=0
    _hits="$(grep -arnE --include='*.rs' -e "$_rule_a" -e "$_rule_b" -- "$@")" || _rc=$?
    [ "$_rc" -le 1 ] || return "$_rc"

    # Escape filtering is its own pass for the same reason: it is one fork,
    # not one per line. rc 1 here means "every hit was escaped", which is a
    # clean result, so only rc >= 2 propagates.
    local _kept _krc=0
    _kept="$(printf '%s' "$_hits" | grep -vE "$_esc_re")" || _krc=$?
    [ "$_krc" -le 1 ] || return "$_krc"
    [ -n "$_kept" ] || return 0

    local _m _p _rest _text
    while IFS= read -r _m; do
        # NEVER a colon field-split. `awk -F:`/`cut -d: -f3` would cut inside
        # Rust's `::` and emit `Instant  now()` for a line containing
        # `Instant::now()` -- a fingerprint that can never match its own
        # source line again (fixture 4a-1; found by dry-running the generator).
        # Two anchored prefix strips take exactly the path and the line
        # number, leaving every later colon untouched by construction.
        _p="${_m%%:*}"       # path: up to the FIRST colon
        _rest="${_m#*:}"     # drop the path
        _text="${_rest#*:}"  # drop the line number; all later colons survive

        # Trim in bash rather than forking sed per line. A single stream `sed`
        # is not an option: it would have to tell the ` :: ` separator apart
        # from a `::` in the source text, and the separator does not exist yet
        # at that point.
        _text="${_text#"${_text%%[![:space:]]*}"}"
        _text="${_text%"${_text##*[![:space:]]}"}"

        printf '%s :: %s\n' "$_p" "$_text"

    # PLAIN `sort`, NEVER `sort -u`, HERE OR ANYWHERE DOWNSTREAM -- and this is
    # a deliberate divergence from the closest precedent, crates/reify-audit's
    # ptodo.rs::fingerprint, which collapses identical markers by design.
    # The two baselines are different KINDS of oracle:
    #   * ptodo's is a SUBSET oracle over deduped fingerprints (the #6859
    #     ruling), so a second copy of an already-baselined marker is
    #     intentionally not news.
    #   * this one is a MULTISET oracle, so a second copy IS news. Erasing line
    #     numbers makes the 3 copies of `while Instant::now() < deadline {` in
    #     jcodemunch_session_live.rs byte-equal records; deduping here would let
    #     a 4th land unseen, which is precisely a new hand-rolled deadline
    #     arriving under cover of an old one. Section 4b pins all three cases.
    done <<< "$_kept" | LC_ALL=C sort
}

# ---------------------------------------------------------------------------
# _wallclock_remediation_hint
#
# THE ONLY ADVICE THIS GUARD GIVES, in one copy, on stderr. Both reporting
# paths -- the detector below and the ratchet's `+` branch -- print it, and
# neither restates it.
#
# It used to be written out twice, near-verbatim, which is the same drift
# shape the engine's SPOT note is about: the regexes were deduplicated and the
# PROSE about them was not. The two copies had already diverged, and in the
# direction that matters. One said "annotate it on the same line with the
# escape"; the other said to take the escape AND raise _ESC_ALLOWLIST_SIZE.
# Only the second is true -- Section 3 compares the live escape count against
# that number for equality, so an escape taken on the first copy's advice reds
# the gate a second time, with a message about an allowlist the reader was
# never told to touch. The surviving text is the stricter one.
#
# NO LINE HERE MAY BEGIN WITH THE RECORD PREFIXES `  + ` OR `  - `. A reported
# record and the prose about it must stay tellable apart, by a reader skimming
# and by fixtures 4d-3/4d-4/4d-5, which count those prefixes. The numbered
# fixes open with `  1.` for exactly that reason.
# ---------------------------------------------------------------------------
_wallclock_remediation_hint() {
    # Split across two adjacent single-quoted strings, as everywhere else in
    # this file: a contiguous copy would annotate this very line for the
    # sibling guard. Used only to SPELL the escape below.
    local _esc_re; _esc_re='wallcl''ock:allow'

    echo "An upper bound on elapsed time INVERTS under load: a saturated host that deschedules" >&2
    echo "the test thread fails code that behaved perfectly. That is the flake class tasks" >&2
    echo "#5143, #5422, #5709 and #6438 each had to clean up. Apply the three sanctioned" >&2
    echo "fixes, in this order:" >&2
    echo "  1. Drive the budget through the WaitClock seam in watcher_tests.rs (clock.now()," >&2
    echo "     VirtualClock) so the assertion consumes no real time and the claim becomes exact." >&2
    echo "  2. Delete the upper bound outright and let nextest's slow-timeout / terminate-after" >&2
    echo "     catch a genuine hang -- that is what the two tombstones in watcher_tests.rs do." >&2
    echo "  3. Only if the site is genuinely legitimate, annotate it on the same line with" >&2
    echo "     '// ${_esc_re} -- <reason>' AND raise _ESC_ALLOWLIST_SIZE in this file." >&2
    echo "     Both halves are required: Section 3 checks that count for EQUALITY, so an" >&2
    echo "     escape without the bump reds this gate again. No escape exists in tree today" >&2
    echo "     (the last, far_future_stamp in watcher_tests.rs, was removed by #9285 when" >&2
    echo "     FileWatcher gained an injectable clock), so state the argument for yours where" >&2
    echo "     the next reader will find it." >&2
}

# ---------------------------------------------------------------------------
# _detect_rust_wallclock_deadline <root>...
#
# THE RULE ORACLE, as a boolean: rc 1 if any violation was found under
# <root>..., rc 0 if none. Prints each violating record to stderr followed by
# _wallclock_remediation_hint, and restates nothing -- neither the rules (they
# live with the engine above) nor the advice (it lives in the helper above).
# An engine error propagates as its own rc >= 2 rather than being flattened
# into "clean".
#
# IT IS NOT ON THE LIVE GATE PATH, and that is worth saying plainly rather
# than leaving a reader to discover it: Section 3 goes through
# _wallclock_baseline_check, which needs the RECORDS, not a boolean. What this
# wrapper is actually for is Sections 1 and 2 -- the ~30 hermetic fixtures that
# ask whether a planted line matches Rule A or Rule B, a yes/no question that
# reads far better as an rc than as a string comparison against an expected
# record -- plus a human pointing it at a directory by hand.
#
# This function USED to be the whole guard, carrying its own copy of both
# regexes and a per-line bash read loop over `"$dir"/*.rs`. Both are gone. The
# regex copy went because two statements of the only thing this file knows is
# exactly how the ratchet and the detector drift apart without either looking
# wrong; the loop went because it was NON-RECURSIVE -- which silently misses
# the 5 baselined sites that live in a subdirectory -- and ~400x slower than
# one grep at the widened scope.
# ---------------------------------------------------------------------------
_detect_rust_wallclock_deadline() {
    local _records _rc=0
    _records="$(_wallclock_fingerprints "$@")" || _rc=$?
    [ "$_rc" -eq 0 ] || return "$_rc"
    [ -n "$_records" ] || return 0

    printf '%s\n' "$_records" >&2
    echo "" >&2
    echo "Each line above builds a real-clock deadline by hand, or bounds elapsed time from ABOVE." >&2
    _wallclock_remediation_hint
    return 1
}

# ---------------------------------------------------------------------------
# _emit_record_stream <blob>
#
# Print <blob> as newline-terminated lines, or NOTHING AT ALL when it is empty.
# `printf '%s\n' ""` would emit a single blank line, which `comm` would then
# treat as a record that is present on one side and absent on the other -- a
# phantom +/- on every drained-baseline or clean-tree comparison. Small, but it
# is the difference between the empty case working and the empty case lying.
# ---------------------------------------------------------------------------
_emit_record_stream() {
    [ -n "$1" ] || return 0
    printf '%s\n' "$1"
}

# ---------------------------------------------------------------------------
# _wallclock_baseline_rows <baseline-file>
#
# Prints the baseline's ROWS -- every line that is neither blank nor a `#`
# comment, indented or not -- so the committed file can carry the header that
# explains what a row MEANS. That follows
# tests/infra/run-all-classification.manifest, not ptodo-baseline.txt, which
# forbids comments.
#
# ONE `grep -v` with two anchored alternatives, borrowed verbatim from the
# loader of the retired harness-layout baseline, for its exit-status
# property: a single rc, so grep's error rc 2 ("cannot read the baseline")
# stays distinguishable from its rc 1 ("the baseline has no rows"). Two piped
# `grep -v`s would hide that behind PIPESTATUS, and a blanket `|| true` would
# collapse an unreadable baseline into a clean pass -- the vacuous green
# fixtures 4e-12 and 4e-13 exist to pin, and which that loader's comment
# recorded as a real bug elsewhere.
#
# A FUNCTION rather than two lines inside the ratchet because Section 3 counts
# the rows too, and "what counts as a row" belongs in one place.
# ---------------------------------------------------------------------------
_wallclock_baseline_rows() {
    local _rows _brc=0
    _rows="$(grep -vE '^[[:space:]]*#|^[[:space:]]*$' -- "$1")" || _brc=$?
    [ "$_brc" -le 1 ] || return "$_brc"
    _emit_record_stream "$_rows"
    return 0
}

# ---------------------------------------------------------------------------
# _wallclock_baseline_check <baseline-file> <root>...
#
# THE RATCHET. Compares the live fingerprint multiset under <root>... against
# the multiset committed in <baseline-file>, and reds on any difference.
#
# Returns 0 and prints NOTHING when the two are equal -- silence on success is
# load-bearing (see Section 4c). Returns 1 on any difference, naming every
# offending record on stderr. Propagates the engine's rc >= 2 unchanged: a
# missing or unreadable root must never be reported as "no new violations".
#
# BASELINE ROWS come from _wallclock_baseline_rows above, whose rc contract is
# what keeps an unreadable baseline from reading as an empty one.
#
# COLLATION IS PINNED ON BOTH SIDES AND ON `comm` ITSELF. comm is only correct
# when its two inputs are sorted the way comm compares them; the engine sorts
# under LC_ALL=C, so this must too, rather than inheriting whatever locale the
# runner happens to have.
# ---------------------------------------------------------------------------
_wallclock_baseline_check() {
    local _baseline="$1"; shift

    local _live _lrc=0
    _live="$(_wallclock_fingerprints "$@")" || _lrc=$?
    [ "$_lrc" -eq 0 ] || return "$_lrc"

    local _rows _brc=0
    _rows="$(_wallclock_baseline_rows "$_baseline")" || _brc=$?
    [ "$_brc" -eq 0 ] || return "$_brc"
    _rows="$(_emit_record_stream "$_rows" | LC_ALL=C sort)"

    # TWO DIRECTIONS over the SAME pair of sorted multisets.
    #   comm -23: present LIVE, absent from the BASELINE -- a violation written
    #             today.
    #   comm -13: present in the BASELINE, absent LIVE -- a site that was fixed
    #             or moved, whose row is now dead weight.
    # Multiset semantics come free either way: comm pairs equal lines one for
    # one, so a 4th copy of a 3x-baselined record surfaces as exactly one
    # unmatched line, and deleting one row of a duplicate pair leaves exactly
    # one stale row.
    local _new _stale
    _new="$(LC_ALL=C comm -23 \
        <(_emit_record_stream "$_live") \
        <(_emit_record_stream "$_rows"))"
    _stale="$(LC_ALL=C comm -13 \
        <(_emit_record_stream "$_live") \
        <(_emit_record_stream "$_rows"))"

    [ -n "$_new" ] || [ -n "$_stale" ] || return 0

    # BOTH directions are reported, always. They never net out against each
    # other: a run that fixed one site and added another has one of each, and
    # the reader needs to see both (fixture 4d-5).
    [ -z "$_new" ] || printf '%s\n' "$_new" | sed 's/^/  + /' >&2
    [ -z "$_stale" ] || printf '%s\n' "$_stale" | sed 's/^/  - /' >&2

    echo "" >&2
    echo "The live scan and $_baseline disagree." >&2
    echo "The two directions mean OPPOSITE things and take opposite fixes:" >&2
    # The legend deliberately does NOT begin a line with the record prefixes it
    # describes. A reported record and the prose about it must be tellable
    # apart, by a reader skimming and by anything counting them -- fixtures
    # 4d-3/4d-4/4d-5 count `^  + ` and `^  - ` lines, and an earlier draft that
    # opened these paragraphs with `  + <record>` was scored as three extra
    # records by its own report.
    if [ -n "$_new" ]; then
        echo "" >&2
        # ONLY the part that is specific to being a baseline row lives here;
        # the why and the three fixes are the shared hint.
        echo "A '+' line is a NEW hand-rolled real-clock deadline, or a NEW upper bound on" >&2
        echo "elapsed time. DO NOT simply append a baseline row for it -- a row means" >&2
        echo "'pre-existing debt that must not grow', NOT 'blessed'." >&2
        _wallclock_remediation_hint
    fi
    if [ -n "$_stale" ]; then
        echo "" >&2
        echo "A '-' line is a baselined site that was FIXED, MOVED or DELETED -- good news." >&2
        echo "Delete that row from $_baseline in this same diff." >&2
        echo "This direction is what makes the ratchet shrink instead of accreting dead" >&2
        echo "rows, which is why it is a red rather than a shrug." >&2
    fi
    echo "" >&2
    echo "Regenerate-and-DIFF if you need to; never regenerate-and-replace, which would" >&2
    echo "launder every + record above into the baseline unread." >&2
    return 1
}

# ---------------------------------------------------------------------------
# _count_rust_wallclock_escapes <root>...
#
# Prints (stdout) the number of PHYSICAL lines carrying the escape token
# across all *.rs files under <root>..., RECURSIVELY, and lists each one
# (stderr) as "file:lineno: <content>". Returns 0 -- the COUNT is the result,
# and what to do with it is the caller's assertion, not this function's. The
# one exception is a bad root, which returns the validator's 2: it is not an
# answer of any kind, and a zero there could match the allowlist by luck.
#
# WHY THIS EXISTS AT ALL (#6438 review). The detector above `continue`s on an
# escaped line without counting it, so its rc is 0 whether the tree holds one
# escape or twenty. The header's ALLOWLIST paragraph and Section 3's prose
# both claimed exactly ONE escape exists; nothing checked it, so a second
# could be added silently -- precisely the failure mode the allowlist says a
# second escape must not have ("a deliberate, reviewable act rather than
# pre-existing noise"). Counting turns that prose into an assertion: adding an
# escape now also requires editing _ESC_ALLOWLIST_SIZE below, which is a
# one-line diff a reviewer cannot miss.
#
# It counts LINES, not sites, which is the same unit the detector skips on --
# so the two can never disagree about what an escape is.
# ---------------------------------------------------------------------------
_count_rust_wallclock_escapes() {
    # SAME validator as the engine and the floor: a root that does not exist
    # must be a hard error, never a zero contribution that could make the
    # total match the allowlist by luck (fixture 2af).
    _wallclock_assert_roots "$@" || return $?

    # Split across two adjacent single-quoted strings, as everywhere else in
    # this file: a contiguous copy here would annotate this very line and
    # would make the counter count itself if it were ever pointed at a .rs
    # copy of its own logic.
    local _esc_re; _esc_re='wallcl''ock:allow'

    # Same single-grep-over-all-roots shape as _wallclock_fingerprints, for
    # the same two reasons: it recurses, and it is one fork rather than one
    # per line. `-n` keeps the "file:lineno: <content>" listing the contract
    # below promises. rc 1 means zero escapes -- a legitimate answer, not a
    # failure -- so only rc >= 2 propagates.
    # `-a` for the same reason as the engine, in the more dangerous direction:
    # a skipped file lowers the COUNT, and Section 3 compares that count against
    # _ESC_ALLOWLIST_SIZE for equality (fixture 4e-9).
    local _hits _rc=0
    _hits="$(grep -arnE --include='*.rs' -e "$_esc_re" -- "$@")" || _rc=$?
    [ "$_rc" -le 1 ] || return "$_rc"

    if [ -z "$_hits" ]; then
        echo "0"
        return 0
    fi

    printf '%s\n' "$_hits" >&2
    printf '%s\n' "$_hits" | grep -c .
    return 0
}

# ---------------------------------------------------------------------------
# _wallclock_uncovered_test_roots <root>...
#
# Reads candidate test roots on STDIN, one per line, and prints (stdout) those
# NOT COVERED by <root>.... Always returns 0.
#
# SAME CONTRACT AS _count_rust_wallclock_escapes, and for the same reason: the
# LIST is the result, and the verdict is the caller's. Section 3 turns an empty
# list into a green and a non-empty one into a named red; this function has no
# opinion about either.
#
# WHAT IT IS FOR: `_LIVE_ROOTS` is the one input every other assertion in this
# file trusts. Naming members one at a time can only pin the roots someone
# thought of, and the root the #6597 review found missing was one nobody had
# (gui/src-tauri/src/debug_server/tests). Deriving ground truth from the tree
# and diffing it against the list is what makes the header's "EVERY Rust TEST
# root" a checked claim rather than a promise.
#
# COVERED means EQUAL TO an argument, or a DESCENDANT of one. Prefix coverage
# rather than equality, because every root is scanned RECURSIVELY: a nested
# `a/tests/b/tests` is genuinely reached from `a/tests`, and reporting it would
# be a false red that invites someone to enumerate subdirectories.
#
# THE QUOTING IS THE WHOLE IMPLEMENTATION. `"$_arg"` is quoted, so an argument
# matches LITERALLY -- a root is a path, not a pattern -- and only the trailing
# `/*` is a wildcard. That is exactly what makes `x/tests2` NOT covered by
# `x/tests`. An unquoted `$_arg*` would call it covered and silently drop a real
# test root from the report this function exists to produce; fixture 4f-4 pins
# the difference, because that failure direction is the dangerous one.
#
# NO ROOT VALIDATION HERE, deliberately. The candidates come from `git
# ls-files` and the question is whether a NAME is covered by the list, which is
# independent of what exists on disk. Whether the list's OWN entries exist is
# _wallclock_assert_roots's job (Section 4e), asserted separately in Section 3.
# ---------------------------------------------------------------------------
_wallclock_uncovered_test_roots() {
    local _cand _arg _covered
    while IFS= read -r _cand; do
        # A blank line is not a candidate. Skipped rather than reported, so an
        # empty input cannot manufacture a phantom uncovered root.
        [ -n "$_cand" ] || continue
        _covered=0
        for _arg in "$@"; do
            case "$_cand" in
                "$_arg"|"$_arg"/*) _covered=1; break ;;
            esac
        done
        [ "$_covered" -eq 1 ] || printf '%s\n' "$_cand"
    done
    return 0
}

# ---------------------------------------------------------------------------
# _wallclock_candidate_test_roots
#
# Reads tracked .rs paths on STDIN, one per line, and prints (stdout) the
# candidate test roots they imply -- each directory named `tests`, `benches` or
# `examples` that holds one -- once each, sorted under LC_ALL=C. Returns 0 with
# or without candidates, because the LIST is the result (same contract as
# _wallclock_uncovered_test_roots); an rc >= 2 from the pipeline propagates.
# WHY those three names: the header's SCOPE IS CARGO'S TARGET MODEL paragraph.
#
# Both halves match a WHOLE path component, and the `(^|` arm is what lets a
# TOP-LEVEL directory through: its path has no leading `/` (fixtures 4f-6, 4f-8).
# ---------------------------------------------------------------------------
_wallclock_candidate_test_roots() {
    local _roots _rc=0
    _roots="$(sed -E 's#(^|.*/)(tests|benches|examples)/.*#\1\2#' \
        | grep -E '(^|/)(tests|benches|examples)$')" || _rc=$?
    # grep's rc 1 is "no candidate": an answer, not a failure.
    [ "$_rc" -le 1 ] || return "$_rc"
    _emit_record_stream "$_roots" | LC_ALL=C sort -u
}

# ---------------------------------------------------------------------------
# _wallclock_declared_target_dirs <manifest>...
#
# Prints (stdout) the directory of every `[[test]]`, `[[bench]]` and
# `[[example]]` target that a Cargo.toml relocates with a `path` key, one per
# target, as the path was named: a relative manifest gives a relative directory,
# the same convention as the engine. It is the half of the completeness check's
# ground truth that no directory NAME can give. A TOML reader and not a grep for
# table headers, because a header cannot say where the target was put.
#
# Not printed: a target with no `path` (Cargo puts it in the auto-discovered
# tests/, benches/ or examples/, which _wallclock_candidate_test_roots already
# derives) and any lib, bin or build-script entry (shipped code; the header's
# SCOPE IS CARGO'S TARGET MODEL paragraph).
#
# Returns 0, or 2 if ANY manifest could not be read or parsed. That manifest is
# named on stderr and the rest are still read, so one run reports every bad
# one, and the status is sticky. 2 and never a skip: a skipped manifest is a
# silent blind spot. For the same reason there is no tomllib-missing SKIP -- an
# interpreter without it fails here, loudly, rather than passing vacuously.
#
# The Python holds no single-quote character, comments included:
# test_no_new_wallclock_upper_bounds.sh scans this file with a shell quote-state
# line joiner that knows nothing of heredocs.
# ---------------------------------------------------------------------------
_wallclock_declared_target_dirs() {
    python3 - "$@" <<'PY'
import os
import sys
import tomllib

status = 0
for manifest in sys.argv[1:]:
    try:
        with open(manifest, "rb") as handle:
            doc = tomllib.load(handle)
    except (OSError, tomllib.TOMLDecodeError) as err:
        print(f"ERROR: cannot read Cargo manifest {manifest}: {err}", file=sys.stderr)
        status = 2
        continue
    for kind in ("test", "bench", "example"):
        for target in doc.get(kind, []):
            if "path" in target:
                print(os.path.normpath(os.path.join(
                    os.path.dirname(manifest), os.path.dirname(target["path"]))))
sys.exit(status)
PY
}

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
