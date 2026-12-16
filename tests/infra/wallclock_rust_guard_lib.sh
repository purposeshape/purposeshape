#!/usr/bin/env bash
# tests/infra/wallclock_rust_guard_lib.sh -- the ENGINE of the Rust wall-clock
# guard: the two rules, the fingerprint ratchet and the root-set checks.
#
# CONSUMERS. Two files source this lib, and nothing else does:
#   * tests/infra/test_no_new_wallclock_rust_deadlines.sh -- the LIVE GATE
#     (its Section 3): the ratchet over every Rust test root, the root-set
#     completeness check, the file-count floor and the escape allowlist.
#   * tests/infra/test_wallclock_rust_guard_lib.sh -- the HERMETIC member:
#     every function below, driven through mktemp fixtures only.
#
# FUNCTIONS (defined when sourced; "rc" is the return status):
#   _fixture <dir> <basename> <line>...
#       writes each <line> to <dir>/<basename>; for fixtures only; rc 0.
#   _wallclock_assert_roots <root>...
#       rc 0 iff every <root> is an existing directory and no two overlap;
#       otherwise names the offender on stderr and returns 2.
#   _wallclock_files_scanned <root>...
#       stdout: the number of *.rs files under <root>..., recursively;
#       rc 0, or 2 for a bad root.
#   _wallclock_fingerprints <root>...
#       stdout: one `<path> :: <trimmed line>` record per violating line,
#       escape-annotated lines excluded, sorted under LC_ALL=C, duplicates
#       kept; rc 0 with or without records, grep's rc >= 2 propagated.
#   _wallclock_remediation_hint
#       stderr: why an elapsed upper bound flakes, and the three fixes; rc 0.
#   _detect_rust_wallclock_deadline <root>...
#       rc 1 if any violation (records, then the hint, on stderr), rc 0 if
#       none, the engine's rc >= 2 propagated.
#   _emit_record_stream <blob>
#       stdout: <blob> as newline-terminated lines, or nothing when <blob>
#       is empty; rc 0.
#   _wallclock_baseline_rows <baseline-file>
#       stdout: every line that is neither blank nor a `#` comment;
#       rc 0, or grep's rc >= 2 for an unreadable file.
#   _wallclock_baseline_check <baseline-file> <root>...
#       rc 0 and silent when the live multiset equals the baseline's; rc 1
#       with `  + ` / `  - ` records and advice on stderr otherwise; an
#       engine or loader rc >= 2 propagated.
#   _count_rust_wallclock_escapes <root>...
#       stdout: the number of escape-annotated *.rs lines; stderr: each one
#       as `file:lineno: content`; rc 0, or 2 for a bad root.
#   _wallclock_uncovered_test_roots <root>...
#       stdin: candidate roots, one per line; stdout: each candidate neither
#       equal to nor under a <root>; rc 0.
#   _wallclock_candidate_test_roots
#       stdin: tracked .rs paths, one per line; stdout: the tests/, benches/
#       and examples/ directories they imply, once each, C-sorted; rc 0, or
#       the pipeline's rc >= 2.
#   _wallclock_declared_target_dirs <manifest>...
#       stdout: the directory of every [[test]], [[bench]] and [[example]]
#       target a Cargo.toml places with `path`; rc 0, or 2 if any manifest
#       could not be read (each one named on stderr).
#
# CONSTANT: _ESC_TOKEN, the escape token, defined once below. Not readonly, so
# sourcing the lib twice cannot error.
#
# Sourced, never executed. It sets no shell options, does no `cd`, installs no
# trap, makes no mktemp dir and prints nothing at load: any of those would be
# imposed on the sourcing file. It sources nothing, and no function calls
# `assert`.
#
# NO FUNCTION READS A NAME ITS CALLER DEFINES. Roots, the baseline file and
# Cargo manifests arrive as arguments, and candidate lists arrive on stdin; the
# one top-level name any function reads is this lib's own _ESC_TOKEN. The
# hermetic member runs under `set -u` and defines none of the gate's names, so
# a function that reached for one would abort it with "unbound variable".

# The escape token: its ONE spelling, read by the engine, the remediation hint
# and the escape counter alike. It is assembled from two adjacent single-quoted
# parts, so this file holds no contiguous copy of it: a contiguous copy would
# annotate its own line for the sibling guard and would pollute any in-tree
# "count the escapes" audit.
_ESC_TOKEN='wallcl''ock:allow'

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
    _kept="$(printf '%s' "$_hits" | grep -vE "$_ESC_TOKEN")" || _krc=$?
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
    echo "An upper bound on elapsed time INVERTS under load: a saturated host that deschedules" >&2
    echo "the test thread fails code that behaved perfectly. That is the flake class tasks" >&2
    echo "#5143, #5422, #5709 and #6438 each had to clean up. Apply the three sanctioned" >&2
    echo "fixes, in this order:" >&2
    echo "  1. Drive the budget through the WaitClock seam in watcher_tests.rs (clock.now()," >&2
    echo "     VirtualClock) so the assertion consumes no real time and the claim becomes exact." >&2
    echo "  2. Delete the upper bound outright and let nextest's slow-timeout / terminate-after" >&2
    echo "     catch a genuine hang -- that is what the two tombstones in watcher_tests.rs do." >&2
    echo "  3. Only if the site is genuinely legitimate, annotate it on the same line with" >&2
    echo "     '// ${_ESC_TOKEN} -- <reason>' AND raise _ESC_ALLOWLIST_SIZE in" >&2
    echo "     tests/infra/test_no_new_wallclock_rust_deadlines.sh." >&2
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

    # Same single-grep-over-all-roots shape as _wallclock_fingerprints, for
    # the same two reasons: it recurses, and it is one fork rather than one
    # per line. `-n` keeps the "file:lineno: <content>" listing the contract
    # below promises. rc 1 means zero escapes -- a legitimate answer, not a
    # failure -- so only rc >= 2 propagates.
    # `-a` for the same reason as the engine, in the more dangerous direction:
    # a skipped file lowers the COUNT, and Section 3 compares that count against
    # _ESC_ALLOWLIST_SIZE for equality (fixture 4e-9).
    local _hits _rc=0
    _hits="$(grep -arnE --include='*.rs' -e "$_ESC_TOKEN" -- "$@")" || _rc=$?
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
