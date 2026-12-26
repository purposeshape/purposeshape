#!/usr/bin/env bash
# run-all-bucket: pool
# tests/infra/test_wallclock_rust_guard_lib.sh
#
# Hermetic fixtures for the Rust wall-clock guard's ENGINE,
# tests/infra/wallclock_rust_guard_lib.sh. Every engine function is pinned
# here, through mktemp fixtures only -- never the real tree:
#   Section 1      the detector flags a planted Rule A deadline;
#   Section 2      precision: each case stays clean, or still fires (2a-2af);
#   Section 4a     fingerprint emission;
#   Section 4b     fingerprints are a multiset, not a set;
#   Section 4c     the baseline ratchet's NEW direction;
#   Section 4d     the ratchet's STALE direction, and the multiset either way;
#   Section 4e     the vacuity floor, bad roots, overlapping roots and an
#                  unreadable baseline;
#   Section 4f     root-set completeness and candidate-root derivation;
#   Section 4g     Cargo-declared target dirs.
# Section 3, the live scan of the real tree, is the live gate,
# tests/infra/test_no_new_wallclock_rust_deadlines.sh. The rules these
# fixtures pin are stated in the lib's header and at `_wallclock_fingerprints`.
#
# SELF-MATCH SAFETY, as it applies to this file:
#   * The Rust guard never scans .sh files, so the Rust fixture strings below
#     are written as plain literals -- readable, and impossible for this guard
#     to see. Do NOT "helpfully" apply the sibling guard's variable-assembly
#     convention to them; that convention exists because that guard scans its
#     own directory, and this one does not.
#   * The SIBLING guard, test_no_new_wallclock_upper_bounds.sh, DOES scan this
#     file (its live scan covers all of tests/infra except its own basename).
#     So no line here may carry `assert` + a `-le`/`-lt <int>` upper bound + a
#     time lexeme, and no assertion below uses either operator: rc checks use
#     `-eq`, and the few that are not equalities use `-ne` (a bad root is
#     non-zero).
#   * An escape-annotated fixture line spells the token through the lib's
#     `_ESC_TOKEN`, so this file holds no contiguous copy of it either.
#
# Auto-discovered by tests/infra/run_all.sh via the test_*.sh glob; declared
# `pool` by its `# run-all-bucket:` line (hermetic, load-independent).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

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

echo "=== Rust real-clock guard engine: hermetic fixtures ==="

# Collect all mktemp -d directories for cleanup at EXIT. Individual
# `trap ... EXIT` calls replace each other; a single handler over an array
# ensures every tmpdir is removed regardless of which section runs last.
# (Same idiom as the sibling guard.)
_TMPDIRS=()
trap '[ "${#_TMPDIRS[@]}" -gt 0 ] && rm -rf "${_TMPDIRS[@]}"' EXIT

# ===========================================================================
# Section 1: Hermetic positive-detection -- the detector must flag a planted
#             hand-rolled real-clock deadline (Rule A).
# ===========================================================================
echo ""
echo "--- Section 1: hermetic positive-detection fixture ---"

_s1_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s1_tmpdir")
_fixture "$_s1_tmpdir" "fixture_pos.rs" \
    'fn poll_until_pending() {' \
    '    let deadline = Instant::now() + Duration::from_secs(5);' \
    '}'

# The assertion is on rc 1 EXACTLY, so a lib that failed to define the
# detector -- bash's "command not found", rc 127 -- reds here rather than
# passing as "flagged".
_s1_rc=0
_detect_rust_wallclock_deadline "$_s1_tmpdir" 2>/dev/null || _s1_rc=$?
assert "Rule A: planted hand-rolled real-clock deadline is flagged (returns 1, not 127/cmd-not-found)" \
    test "$_s1_rc" -eq 1

# ===========================================================================
# Section 2: Hermetic precision fixtures -- each case must either stay CLEAN
#             (rc 0) or confirm a true positive still fires (rc 1).
#
# The negatives are the point. A rule that flagged every `Instant::now()` or
# every `Duration` comparison would be useless: watcher_tests.rs is FULL of
# legitimate synthetic-clock arithmetic, and a guard that cried wolf there
# would be escaped into irrelevance within a week.
# ===========================================================================
echo ""
echo "--- Section 2: hermetic precision fixtures ---"

# ---------------------------------------------------------------------------
# 2a: VirtualClock seed -- NOT flagged. `let t0 = Instant::now();` binds a
#     reference point for synthetic arithmetic; no deadline is constructed.
# ---------------------------------------------------------------------------
_s2a_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2a_tmpdir")
_fixture "$_s2a_tmpdir" "fixture.rs" \
    '    let t0 = Instant::now();'

_s2a_rc=0
_detect_rust_wallclock_deadline "$_s2a_tmpdir" 2>/dev/null || _s2a_rc=$?
assert "2a: bare Instant::now() binding (synthetic-clock seed) NOT flagged (returns 0)" \
    test "$_s2a_rc" -eq 0

# ---------------------------------------------------------------------------
# 2b: VirtualClock construction -- NOT flagged. Seeding a virtual clock from
#     the real one is the SANCTIONED way to get determinism, not a violation.
# ---------------------------------------------------------------------------
_s2b_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2b_tmpdir")
_fixture "$_s2b_tmpdir" "fixture.rs" \
    '    let mut clock = VirtualClock::new(Instant::now());'

_s2b_rc=0
_detect_rust_wallclock_deadline "$_s2b_tmpdir" 2>/dev/null || _s2b_rc=$?
assert "2b: VirtualClock::new(Instant::now()) seed NOT flagged (returns 0)" \
    test "$_s2b_rc" -eq 0

# ---------------------------------------------------------------------------
# 2c: The blessed WaitClock seam -- NOT flagged. This is the exact line inside
#     wait_until_on that every de-flaked test is supposed to route through.
#     If the guard flagged it, the guard would be forbidding its own remedy.
# ---------------------------------------------------------------------------
_s2c_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2c_tmpdir")
_fixture "$_s2c_tmpdir" "fixture.rs" \
    '    let deadline = clock.now() + timeout;'

_s2c_rc=0
_detect_rust_wallclock_deadline "$_s2c_tmpdir" 2>/dev/null || _s2c_rc=$?
assert "2c: clock.now() + timeout (the WaitClock seam) NOT flagged (returns 0)" \
    test "$_s2c_rc" -eq 0

# ---------------------------------------------------------------------------
# 2d: Synthetic offset off a bound variable -- NOT flagged. Every debouncer_*
#     test is built from these; they consume no real time.
# ---------------------------------------------------------------------------
_s2d_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2d_tmpdir")
_fixture "$_s2d_tmpdir" "fixture.rs" \
    '    assert_eq!(deb.drain_ready(t0 + Duration::from_millis(150)), vec![]);'

_s2d_rc=0
_detect_rust_wallclock_deadline "$_s2d_tmpdir" 2>/dev/null || _s2d_rc=$?
assert "2d: synthetic offset off a bound instant NOT flagged (returns 0)" \
    test "$_s2d_rc" -eq 0

# ---------------------------------------------------------------------------
# 2e: Rule B positive -- an upper bound on `.elapsed()`. This is the literal
#     shape deleted from wait_for_returns_true_promptly_when_condition_
#     already_satisfied by this task.
# ---------------------------------------------------------------------------
_s2e_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2e_tmpdir")
_fixture "$_s2e_tmpdir" "fixture.rs" \
    '    assert!(' \
    '        start.elapsed() < Duration::from_secs(1),' \
    '        "should return promptly when already satisfied"' \
    '    );'

_s2e_rc=0
_detect_rust_wallclock_deadline "$_s2e_tmpdir" 2>/dev/null || _s2e_rc=$?
assert "2e: upper bound on .elapsed() against a Duration is flagged (returns 1)" \
    test "$_s2e_rc" -eq 1

# ---------------------------------------------------------------------------
# 2f: Rule B positive, BOUND-VARIABLE form -- also flagged. This fixture is
#     why Rule B keys on the comparison against a `Duration` rather than on
#     `.elapsed()`: the deleted bound in watcher_drop_joins_worker_without_
#     hanging_even_with_a_pending_event compared a `let elapsed =
#     start.elapsed();` variable, and an `.elapsed()`-keyed rule would have
#     missed it entirely.
# ---------------------------------------------------------------------------
_s2f_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2f_tmpdir")
_fixture "$_s2f_tmpdir" "fixture.rs" \
    '    assert!(' \
    '        elapsed < Duration::from_secs(2),' \
    '        "Drop should join the worker thread promptly"' \
    '    );'

_s2f_rc=0
_detect_rust_wallclock_deadline "$_s2f_tmpdir" 2>/dev/null || _s2f_rc=$?
assert "2f: upper bound on a bound elapsed VARIABLE is flagged too (returns 1)" \
    test "$_s2f_rc" -eq 1

# ---------------------------------------------------------------------------
# 2g: Rule B negative -- LOWER bounds are monotone under descheduling and are
#     the SAFE form. watcher_tests.rs states this invariant itself and relies
#     on two such bounds to prove WallClock::sleep really blocks; flagging
#     them would push the file toward deleting its own load-bearing checks.
# ---------------------------------------------------------------------------
_s2g_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2g_tmpdir")
_fixture "$_s2g_tmpdir" "fixture.rs" \
    '    assert!(' \
    '        start.elapsed() >= Duration::from_millis(150),' \
    '        "should wait out the full timeout"' \
    '    );'

_s2g_rc=0
_detect_rust_wallclock_deadline "$_s2g_tmpdir" 2>/dev/null || _s2g_rc=$?
assert "2g: LOWER bound on .elapsed() NOT flagged (monotone-safe) (returns 0)" \
    test "$_s2g_rc" -eq 0

# ---------------------------------------------------------------------------
# 2h: Rule B negative -- a Duration used as a VALUE, not as a bound. The `<`
#     in Rule B must key on comparison; a method call that merely mentions
#     Duration (here wait_until_on's poll-interval clamp) is not an assertion.
# ---------------------------------------------------------------------------
_s2h_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2h_tmpdir")
_fixture "$_s2h_tmpdir" "fixture.rs" \
    '        clock.sleep(Duration::from_millis(20).min(remaining));'

_s2h_rc=0
_detect_rust_wallclock_deadline "$_s2h_tmpdir" 2>/dev/null || _s2h_rc=$?
assert "2h: Duration used as a value (not a bound) NOT flagged (returns 0)" \
    test "$_s2h_rc" -eq 0

# ---------------------------------------------------------------------------
# 2i: Escape on a Rule A positive -- NOT flagged.
# ---------------------------------------------------------------------------
_s2i_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2i_tmpdir")
_fixture "$_s2i_tmpdir" "fixture.rs" \
    "    let deadline = Instant::now() + Duration::from_secs(5); // $_ESC_TOKEN -- reason"

_s2i_rc=0
_detect_rust_wallclock_deadline "$_s2i_tmpdir" 2>/dev/null || _s2i_rc=$?
assert "2i: same-line escape comment opts a Rule A site out (returns 0)" \
    test "$_s2i_rc" -eq 0

# ---------------------------------------------------------------------------
# 2j: Escape on a Rule B positive -- NOT flagged. Asserted separately from 2i
#     because the escape is checked once per line but the rules are separate
#     alternatives; an implementation that wired the escape into only one of
#     them would pass 2i and fail here.
# ---------------------------------------------------------------------------
_s2j_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2j_tmpdir")
_fixture "$_s2j_tmpdir" "fixture.rs" \
    "        elapsed < Duration::from_secs(2), // $_ESC_TOKEN -- reason"

_s2j_rc=0
_detect_rust_wallclock_deadline "$_s2j_tmpdir" 2>/dev/null || _s2j_rc=$?
assert "2j: same-line escape comment opts a Rule B site out (returns 0)" \
    test "$_s2j_rc" -eq 0

# ---------------------------------------------------------------------------
# 2k: SCOPE -- only .rs files are scanned. A violation planted in a non-Rust
#     file in the same directory must not be reported.
# ---------------------------------------------------------------------------
_s2k_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2k_tmpdir")
_fixture "$_s2k_tmpdir" "fixture.rs.txt" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'

_s2k_rc=0
_detect_rust_wallclock_deadline "$_s2k_tmpdir" 2>/dev/null || _s2k_rc=$?
assert "2k: a violation in a non-.rs file is out of scope (returns 0)" \
    test "$_s2k_rc" -eq 0

# ---------------------------------------------------------------------------
# 2l: MIXED -- a clean file and a violating file in the same directory. Pins
#     that the scan is per-directory rather than first-file-wins.
# ---------------------------------------------------------------------------
_s2l_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2l_tmpdir")
_fixture "$_s2l_tmpdir" "aaa_clean.rs" \
    '    let t0 = Instant::now();'
_fixture "$_s2l_tmpdir" "zzz_dirty.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'

_s2l_rc=0
_detect_rust_wallclock_deadline "$_s2l_tmpdir" 2>/dev/null || _s2l_rc=$?
assert "2l: a violation in a later file is still found (returns 1)" \
    test "$_s2l_rc" -eq 1

# ---------------------------------------------------------------------------
# 2m: EMPTY directory -- no .rs files at all. Must be clean, not an error:
#     under `set -euo pipefail` an unmatched glob is a classic way for a
#     detector to abort instead of returning 0.
# ---------------------------------------------------------------------------
_s2m_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2m_tmpdir")

_s2m_rc=0
_detect_rust_wallclock_deadline "$_s2m_tmpdir" 2>/dev/null || _s2m_rc=$?
assert "2m: a directory with no .rs files is clean, not an error (returns 0)" \
    test "$_s2m_rc" -eq 0

# ---------------------------------------------------------------------------
# 2n: Rule A positive, CHECKED_ADD form -- also flagged. `checked_add` is an
#     equally natural spelling of "build a deadline off the raw clock". If
#     `Instant::now().checked_add(Duration::from_secs(5)).unwrap()` returned
#     rc 0, the guard's headline claim ("the fifth instance cannot land
#     silently") would be false for anyone who happened to write it this way.
# ---------------------------------------------------------------------------
_s2n_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2n_tmpdir")
_fixture "$_s2n_tmpdir" "fixture.rs" \
    '    let deadline = Instant::now().checked_add(Duration::from_secs(5)).unwrap();'

_s2n_rc=0
_detect_rust_wallclock_deadline "$_s2n_tmpdir" 2>/dev/null || _s2n_rc=$?
assert "2n: Instant::now().checked_add(..) deadline is flagged too (returns 1)" \
    test "$_s2n_rc" -eq 1

# ---------------------------------------------------------------------------
# 2o: Rule A escape on the CHECKED_ADD form -- NOT flagged. Asserted alongside
#     2i/2j for the same reason 2j exists: the escape must apply uniformly to
#     every alternative, not just the one it was first written against. This
#     is the shape the last in-tree escape (far_future_stamp, removed by #9285)
#     used.
# ---------------------------------------------------------------------------
_s2o_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2o_tmpdir")
_fixture "$_s2o_tmpdir" "fixture.rs" \
    "    let stamp = Instant::now().checked_add(Duration::from_secs(3600)); // $_ESC_TOKEN -- reason"

_s2o_rc=0
_detect_rust_wallclock_deadline "$_s2o_tmpdir" 2>/dev/null || _s2o_rc=$?
assert "2o: same-line escape opts a Rule A checked_add site out (returns 0)" \
    test "$_s2o_rc" -eq 0

# ---------------------------------------------------------------------------
# 2p: Rule B positive, `<=` form -- also flagged. Same false-negative story as
#     2n: `<=` is an equally natural spelling of an elapsed-time upper bound,
#     and a rule matching only a bare `<` passes exactly when it should fail.
# ---------------------------------------------------------------------------
_s2p_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2p_tmpdir")
_fixture "$_s2p_tmpdir" "fixture.rs" \
    '    assert!(elapsed <= Duration::from_secs(2), "should join promptly");'

_s2p_rc=0
_detect_rust_wallclock_deadline "$_s2p_tmpdir" 2>/dev/null || _s2p_rc=$?
assert "2p: <= upper bound against a Duration is flagged (returns 1)" \
    test "$_s2p_rc" -eq 1

# ---------------------------------------------------------------------------
# 2q: Rule B positive, REVERSED-OPERAND form -- also flagged. `Duration > x`
#     bounds x from ABOVE just as surely as `x < Duration` does; operand order
#     is a style choice, not a semantic one, so the guard must be symmetric or
#     it merely dictates which way to write the flake.
# ---------------------------------------------------------------------------
_s2q_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2q_tmpdir")
_fixture "$_s2q_tmpdir" "fixture.rs" \
    '    assert!(Duration::from_secs(2) > elapsed, "should join promptly");'

_s2q_rc=0
_detect_rust_wallclock_deadline "$_s2q_tmpdir" 2>/dev/null || _s2q_rc=$?
assert "2q: reversed-operand upper bound (Duration > elapsed) is flagged (returns 1)" \
    test "$_s2q_rc" -eq 1

# ---------------------------------------------------------------------------
# 2r: Rule B negative, the MIRROR of 2q -- a `Duration::` to the RIGHT of `>`
#     is a LOWER bound and must stay clean. This is the false positive the
#     reversed-operand alternative could most easily introduce, and the pair
#     2q/2r is what pins that the rule keys on operand ORDER rather than on
#     "a Duration appears near a comparison".
# ---------------------------------------------------------------------------
_s2r_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2r_tmpdir")
_fixture "$_s2r_tmpdir" "fixture.rs" \
    '    assert!(start.elapsed() > Duration::from_millis(150), "should block");' \
    '    fn next_wait(&self) -> Option<Duration> { self.remaining }'

_s2r_rc=0
_detect_rust_wallclock_deadline "$_s2r_tmpdir" 2>/dev/null || _s2r_rc=$?
assert "2r: lower bound with Duration on the right, and a -> return type, stay clean (returns 0)" \
    test "$_s2r_rc" -eq 0

# ---------------------------------------------------------------------------
# 2s: Rule A positive, SPLIT-DEADLINE form -- the construct #6438 deleted,
#     minimally rewritten so no line carries `Instant::now()` next to `+`.
#     The guard shipped by #6438 returned rc 0 for this whole fixture: the
#     seed line is a sanctioned synthetic-clock binding (2a), the offset line
#     never mentions `Instant::now()`, and neither line compares against a
#     `Duration`. The comparison line is the one that must fire -- a deadline
#     nobody checks does nothing, so checking it is where it resurfaces.
# ---------------------------------------------------------------------------
_s2s_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2s_tmpdir")
_fixture "$_s2s_tmpdir" "fixture.rs" \
    '    let start = Instant::now();' \
    '    let deadline = start + Duration::from_secs(5);' \
    '    while Instant::now() < deadline {' \
    '        std::thread::sleep(Duration::from_millis(2));' \
    '    }'

_s2s_rc=0
_detect_rust_wallclock_deadline "$_s2s_tmpdir" 2>/dev/null || _s2s_rc=$?
assert "2s: split-deadline poll loop is flagged at its comparison (returns 1)" \
    test "$_s2s_rc" -eq 1

# ---------------------------------------------------------------------------
# 2t: Rule A positive, REVERSED-OPERAND comparison -- `deadline <= Instant::
#     now()` is the same expiry check with the operands swapped, and operand
#     order is a style choice. Pairs with 2s exactly as 2q pairs with 2e.
# ---------------------------------------------------------------------------
_s2t_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2t_tmpdir")
_fixture "$_s2t_tmpdir" "fixture.rs" \
    '        if deadline <= Instant::now() {'

_s2t_rc=0
_detect_rust_wallclock_deadline "$_s2t_tmpdir" 2>/dev/null || _s2t_rc=$?
assert "2t: reversed-operand expiry check (deadline <= Instant::now()) is flagged (returns 1)" \
    test "$_s2t_rc" -eq 1

# ---------------------------------------------------------------------------
# 2u: Rule A negative, the MIRROR of 2s/2t -- the SAME poll loop taken through
#     the `WaitClock` seam stays clean. This is the remedy the detector's own
#     hint names first, so flagging it would leave an author with no legal
#     way to wait at all. Only the RAW clock is a violation.
# ---------------------------------------------------------------------------
_s2u_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2u_tmpdir")
_fixture "$_s2u_tmpdir" "fixture.rs" \
    '    let deadline = clock.now() + timeout;' \
    '    while clock.now() < deadline {' \
    '        clock.sleep(Duration::from_millis(20));' \
    '    }'

_s2u_rc=0
_detect_rust_wallclock_deadline "$_s2u_tmpdir" 2>/dev/null || _s2u_rc=$?
assert "2u: the same poll loop on the WaitClock seam stays clean (returns 0)" \
    test "$_s2u_rc" -eq 0

# ---------------------------------------------------------------------------
# 2v: Rule B positive, SCALAR-ACCESSOR form -- 2e's bound with the type
#     erased. No `Duration::` token appears on the line, so the Duration
#     alternatives cannot see it; it is nonetheless the identical
#     starvation-invertible claim, and the most natural way to write it once
#     someone reaches for a millisecond count.
# ---------------------------------------------------------------------------
_s2v_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2v_tmpdir")
_fixture "$_s2v_tmpdir" "fixture.rs" \
    '    assert!(start.elapsed().as_millis() < 500, "should return promptly");'

_s2v_rc=0
_detect_rust_wallclock_deadline "$_s2v_tmpdir" 2>/dev/null || _s2v_rc=$?
assert "2v: scalar upper bound (as_millis() < N) is flagged (returns 1)" \
    test "$_s2v_rc" -eq 1

# ---------------------------------------------------------------------------
# 2w: Rule B positive, FLOAT-SECONDS scalar with `<=` -- asserted separately
#     from 2v because the accessor list and the operator are independent
#     halves of the alternative, and an implementation that hard-coded
#     `as_millis` or a bare `<` would pass 2v and fail here.
# ---------------------------------------------------------------------------
_s2w_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2w_tmpdir")
_fixture "$_s2w_tmpdir" "fixture.rs" \
    '    assert!(elapsed.as_secs_f64() <= 2.0, "Drop should join promptly");'

_s2w_rc=0
_detect_rust_wallclock_deadline "$_s2w_tmpdir" 2>/dev/null || _s2w_rc=$?
assert "2w: scalar upper bound (as_secs_f64() <= 2.0) is flagged (returns 1)" \
    test "$_s2w_rc" -eq 1

# ---------------------------------------------------------------------------
# 2x: Rule B positive, REVERSED scalar form -- `500 > elapsed.as_millis()`
#     bounds elapsed from above just as `elapsed.as_millis() < 500` does.
#     Same symmetry argument as 2q, applied to the scalar family.
# ---------------------------------------------------------------------------
_s2x_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2x_tmpdir")
_fixture "$_s2x_tmpdir" "fixture.rs" \
    '    assert!(500 > elapsed.as_millis(), "should return promptly");'

_s2x_rc=0
_detect_rust_wallclock_deadline "$_s2x_tmpdir" 2>/dev/null || _s2x_rc=$?
assert "2x: reversed scalar upper bound (N > as_millis()) is flagged (returns 1)" \
    test "$_s2x_rc" -eq 1

# ---------------------------------------------------------------------------
# 2y: Rule B negative, the MIRROR of 2v/2x and the false positive the scalar
#     family could most easily introduce. LOWER bounds in BOTH operand orders
#     must stay clean -- they are the monotone-safe form this file relies on
#     to prove `WallClock::sleep` really blocks -- and so must an unrelated
#     `<` comparison on a non-time accessor, which is why the accessor list is
#     explicit rather than a blanket `as_*()`. The `-> Duration` line pins
#     that a return arrow cannot stand in for the reversed alternative's `>`.
# ---------------------------------------------------------------------------
_s2y_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2y_tmpdir")
_fixture "$_s2y_tmpdir" "fixture.rs" \
    '    assert!(start.elapsed().as_millis() >= 150, "should block");' \
    '    assert!(150 < elapsed.as_millis(), "should block");' \
    '    assert!(a.as_str() < b.as_str(), "ordering is unrelated to time");' \
    '    fn budget(&self) -> Duration { self.remaining }'

_s2y_rc=0
_detect_rust_wallclock_deadline "$_s2y_tmpdir" 2>/dev/null || _s2y_rc=$?
assert "2y: scalar LOWER bounds in both orders, and non-time accessors, stay clean (returns 0)" \
    test "$_s2y_rc" -eq 0

# ---------------------------------------------------------------------------
# 2z: THE ONE DELIBERATE FALSE POSITIVE, pinned rather than left as folklore.
#     Both rules scan every physical line, comments included, so a doc comment
#     that QUOTES a forbidden shape is reported like the real thing. See FALSE
#     POSITIVE in the lib's header for why `//` lines are not exempted: this
#     assertion is the checked half of that argument, and it also means a
#     future decision to exempt them turns THIS fixture red -- a deliberate
#     choice -- instead of silently widening the guard's blind spot.
#     The remedy for a legitimate case is the same same-line escape as
#     anywhere else, which 2i/2j/2o already pin.
# ---------------------------------------------------------------------------
_s2z_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2z_tmpdir")
_fixture "$_s2z_tmpdir" "fixture.rs" \
    '/// Never write this: assert!(elapsed < Duration::from_secs(2))'

_s2z_rc=0
_detect_rust_wallclock_deadline "$_s2z_tmpdir" 2>/dev/null || _s2z_rc=$?
assert "2z: a comment QUOTING a forbidden shape is flagged too (documented, returns 1)" \
    test "$_s2z_rc" -eq 1

# ---------------------------------------------------------------------------
# 2aa: escape COUNTER, zero case. A clean file (and a violating one that
#      carries no escape) must count zero -- the counter keys on the escape
#      token, not on whether a line would otherwise be flagged.
# ---------------------------------------------------------------------------
_s2aa_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2aa_tmpdir")
_fixture "$_s2aa_tmpdir" "fixture.rs" \
    '    let t0 = Instant::now();' \
    '    let deadline = Instant::now() + Duration::from_secs(5);'

_s2aa_count="$(_count_rust_wallclock_escapes "$_s2aa_tmpdir" 2>/dev/null)"
assert "2aa: a directory with no escape annotations counts 0" \
    test "$_s2aa_count" -eq 0

# ---------------------------------------------------------------------------
# 2ab: escape COUNTER, one case -- the shape of the single in-tree escape.
# ---------------------------------------------------------------------------
_s2ab_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2ab_tmpdir")
_fixture "$_s2ab_tmpdir" "fixture.rs" \
    "    let stamp = Instant::now().checked_add(Duration::from_secs(3600)); // $_ESC_TOKEN -- reason" \
    '    let t0 = Instant::now();'

_s2ab_count="$(_count_rust_wallclock_escapes "$_s2ab_tmpdir" 2>/dev/null)"
assert "2ab: a single escape annotation counts 1" \
    test "$_s2ab_count" -eq 1

# ---------------------------------------------------------------------------
# 2ac: escape COUNTER, MANY case, across two files. This is the assertion
#      that matters: a counter that saturated at one -- or that stopped at
#      the first file, as a `grep -l`-shaped implementation would -- would
#      pass 2ab and still let a second escape land silently, which is the
#      whole reason the counter exists.
# ---------------------------------------------------------------------------
_s2ac_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2ac_tmpdir")
_fixture "$_s2ac_tmpdir" "aaa.rs" \
    "    let a = Instant::now() + Duration::from_secs(1); // $_ESC_TOKEN -- reason" \
    "    let b = Instant::now() + Duration::from_secs(2); // $_ESC_TOKEN -- reason"
_fixture "$_s2ac_tmpdir" "zzz.rs" \
    "    let c = Instant::now() + Duration::from_secs(3); // $_ESC_TOKEN -- reason"

_s2ac_count="$(_count_rust_wallclock_escapes "$_s2ac_tmpdir" 2>/dev/null)"
assert "2ac: three escapes across two files count 3, not 1 and not 2" \
    test "$_s2ac_count" -eq 3

# ---------------------------------------------------------------------------
# 2ad: escape COUNTER, RECURSION. An escape buried in a subdirectory must be
#      counted. The counter globbed `"$dir"/*.rs`, which is non-recursive --
#      harmless while it only ever saw one flat directory, and a silent hole
#      the moment Section 3 points it at every root in the tree, which are
#      full of subdirectories. An
#      uncounted escape is strictly worse than an uncounted violation: the
#      detector cannot see an escaped line AT ALL, so the escape count is the
#      only thing that knows the line exists.
# ---------------------------------------------------------------------------
_s2ad_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2ad_tmpdir")
mkdir -p "$_s2ad_tmpdir/nested/deeper"
_fixture "$_s2ad_tmpdir" "top.rs" \
    "    let a = Instant::now() + Duration::from_secs(1); // $_ESC_TOKEN -- reason"
_fixture "$_s2ad_tmpdir/nested" "mid.rs" \
    "    let b = Instant::now() + Duration::from_secs(2); // $_ESC_TOKEN -- reason"
_fixture "$_s2ad_tmpdir/nested/deeper" "low.rs" \
    "    let c = Instant::now() + Duration::from_secs(3); // $_ESC_TOKEN -- reason"

_s2ad_count="$(_count_rust_wallclock_escapes "$_s2ad_tmpdir" 2>/dev/null)"
assert "2ad: escapes nested two levels deep are counted (3, not 1)" \
    test "$_s2ad_count" -eq 3

# ---------------------------------------------------------------------------
# 2ae: escape COUNTER, MULTIPLE ROOTS in one call -- the shape Section 3 now
#      uses. A single-root implementation would silently count only `$1`,
#      which for the live list is crates/reify-ast/tests: zero escapes, and a
#      guard that reports "0" while the tree holds one.
# ---------------------------------------------------------------------------
_s2ae_r1="$(mktemp -d)"; _TMPDIRS+=("$_s2ae_r1")
_s2ae_r2="$(mktemp -d)"; _TMPDIRS+=("$_s2ae_r2")
_s2ae_r3="$(mktemp -d)"; _TMPDIRS+=("$_s2ae_r3")
_fixture "$_s2ae_r1" "clean.rs" \
    '    let t0 = Instant::now();'
_fixture "$_s2ae_r2" "one.rs" \
    "    let a = Instant::now() + Duration::from_secs(1); // $_ESC_TOKEN -- reason"
mkdir -p "$_s2ae_r3/sub"
_fixture "$_s2ae_r3/sub" "two.rs" \
    "    let b = Instant::now() + Duration::from_secs(2); // $_ESC_TOKEN -- reason"

_s2ae_count="$(_count_rust_wallclock_escapes "$_s2ae_r1" "$_s2ae_r2" "$_s2ae_r3" 2>/dev/null)"
assert "2ae: escapes across three roots, one of them nested, count 2" \
    test "$_s2ae_count" -eq 2

# ---------------------------------------------------------------------------
# 2af: escape COUNTER, NON-.rs and BAD ROOT. The count feeds an equality
#      assertion, so both of its failure directions matter: an escape in a
#      .txt must not inflate it, and a root that does not exist must be a hard
#      error rather than a zero contribution that could make the total match
#      the allowlist by luck.
# ---------------------------------------------------------------------------
_s2af_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s2af_tmpdir")
_fixture "$_s2af_tmpdir" "notrust.txt" \
    "    let a = Instant::now() + Duration::from_secs(1); // $_ESC_TOKEN -- reason"

_s2af_count="$(_count_rust_wallclock_escapes "$_s2af_tmpdir" 2>/dev/null)"
assert "2af: an escape in a non-.rs file is not counted" \
    test "$_s2af_count" -eq 0

_s2af_rc=0
_count_rust_wallclock_escapes "$_s2af_tmpdir/no-such-root" >/dev/null 2>&1 || _s2af_rc=$?
assert "2af: a root that does not exist is a hard error, not a zero count" \
    test "$_s2af_rc" -ne 0


# ===========================================================================
# Section 4a: FINGERPRINT EMISSION -- hermetic fixtures for
#             `_wallclock_fingerprints <root>...`, the engine the detector
#             above and the baseline ratchet below are both built on.
#
# A fingerprint is `<path> :: <whitespace-trimmed-line-text>`, one record per
# violating LINE, sorted. Line numbers are deliberately erased: a record must
# survive an edit ABOVE its site, or the baseline would red on every unrelated
# insertion. Same rationale as ptodo.rs::fingerprint.
#
# Every fixture here is a mktemp dir, never the real tree.
# ===========================================================================
echo ""
echo "--- Section 4a: fingerprint emission ---"

# ---------------------------------------------------------------------------
# 4a-1: THE COLON TRAP, and the reason this section leads with it. Rust source
#       is full of `::`, so parsing grep's `file:line:text` with `awk -F:` or
#       `cut -d: -f3` MANGLES it -- a dry run of that design emitted
#       `Instant  now()` for this very fixture, i.e. a baseline row that could
#       never match its own source line again. The record must carry the line
#       BYTE-EXACT after trimming, `::` and all.
# ---------------------------------------------------------------------------
_s4a1_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4a1_tmpdir")
_fixture "$_s4a1_tmpdir" "fixture.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'

_s4a1_out="$(_wallclock_fingerprints "$_s4a1_tmpdir" 2>/dev/null || true)"
assert "4a-1: one violating line emits exactly its own record, path and text intact" \
    test "$_s4a1_out" = "$_s4a1_tmpdir/fixture.rs :: let deadline = Instant::now() + Duration::from_secs(5);"

_s4a1_keeps_colons=0
case "$_s4a1_out" in *'Instant::now()'*) _s4a1_keeps_colons=1 ;; esac
assert "4a-1: the emitted record preserves the literal Instant::now() (no colon field-split)" \
    test "$_s4a1_keeps_colons" -eq 1

# ---------------------------------------------------------------------------
# 4a-2: WHITESPACE IS TRIMMED, leading and trailing. Indentation is not part
#       of what a site IS, so a reindentation (an added `if` block, a rustfmt
#       width change) must not churn the baseline. Two fixtures indented
#       differently must produce the SAME text half.
# ---------------------------------------------------------------------------
_s4a2_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4a2_tmpdir")
_fixture "$_s4a2_tmpdir" "a.rs" \
    '            elapsed < Duration::from_secs(2),   '
_fixture "$_s4a2_tmpdir" "b.rs" \
    'elapsed < Duration::from_secs(2),'

_s4a2_out="$(_wallclock_fingerprints "$_s4a2_tmpdir" 2>/dev/null || true)"
assert "4a-2: leading and trailing whitespace are trimmed, so indentation does not churn the baseline" \
    test "$_s4a2_out" = "$(printf '%s\n%s' \
        "$_s4a2_tmpdir/a.rs :: elapsed < Duration::from_secs(2)," \
        "$_s4a2_tmpdir/b.rs :: elapsed < Duration::from_secs(2),")"

# ---------------------------------------------------------------------------
# 4a-3: AN ESCAPE-ANNOTATED LINE EMITS NO RECORD. The escape and the baseline
#       are different claims -- "legitimate, argued at the site" versus
#       "pre-existing debt that must not grow" -- and an escaped site belongs
#       to the FIRST. If escaped lines reached the fingerprint stream they
#       would need baseline rows too, which would blur exactly that
#       distinction and double-count the one argued site.
# ---------------------------------------------------------------------------
_s4a3_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4a3_tmpdir")
_fixture "$_s4a3_tmpdir" "fixture.rs" \
    "    let stamp = Instant::now().checked_add(Duration::from_secs(3600)); // $_ESC_TOKEN -- reason"

_s4a3_out="$(_wallclock_fingerprints "$_s4a3_tmpdir" 2>/dev/null || true)"
assert "4a-3: an escape-annotated violation emits no record" \
    test "$_s4a3_out" = ""

# ---------------------------------------------------------------------------
# 4a-4: NON-.rs FILES ARE OUT OF SCOPE, the fingerprint-stream twin of
#       fixture 2k. This also protects the baseline FILE itself, which holds
#       verbatim copies of every forbidden shape below and would otherwise
#       fingerprint itself into permanent self-reference.
# ---------------------------------------------------------------------------
_s4a4_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4a4_tmpdir")
_fixture "$_s4a4_tmpdir" "fixture.rs.txt" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'

_s4a4_out="$(_wallclock_fingerprints "$_s4a4_tmpdir" 2>/dev/null || true)"
assert "4a-4: a violation in a non-.rs file emits no record" \
    test "$_s4a4_out" = ""

# ---------------------------------------------------------------------------
# 4a-5: RECURSION INTO SUBDIRECTORIES -- the single most load-bearing fixture
#       in this section. The shipped detector globbed `"$dir"/*.rs`, which is
#       NON-recursive, and the real roots this guard now covers are full of
#       subdirectories: five baselined sites live in one
#       (harness_cli_surface/, harness_traits/, harness_stress_scenarios/).
#       A non-recursive engine would report those as clean AND turn their
#       baseline rows stale -- red for the wrong reason, then green the moment
#       someone "fixed" it by deleting the rows.
# ---------------------------------------------------------------------------
_s4a5_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4a5_tmpdir")
mkdir -p "$_s4a5_tmpdir/nested/deeper"
_fixture "$_s4a5_tmpdir/nested/deeper" "buried.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'

_s4a5_out="$(_wallclock_fingerprints "$_s4a5_tmpdir" 2>/dev/null || true)"
assert "4a-5: a violation in a SUBDIRECTORY of the root is emitted (the scan recurses)" \
    test "$_s4a5_out" = "$_s4a5_tmpdir/nested/deeper/buried.rs :: let deadline = Instant::now() + Duration::from_secs(5);"

# ---------------------------------------------------------------------------
# 4a-6: A CLEAN ROOT EMITS NOTHING AND SUCCEEDS. grep's rc 1 ("no matches")
#       must not be allowed to abort the engine under `set -euo pipefail`, nor
#       to be confused with its rc 2 ("error"), which 4e pins as fatal.
# ---------------------------------------------------------------------------
_s4a6_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4a6_tmpdir")
_fixture "$_s4a6_tmpdir" "clean.rs" \
    '    let t0 = Instant::now();' \
    '    assert!(start.elapsed() >= Duration::from_millis(150), "should block");'

_s4a6_rc=0
_s4a6_out="$(_wallclock_fingerprints "$_s4a6_tmpdir" 2>/dev/null)" || _s4a6_rc=$?
assert "4a-6: a clean root emits nothing and returns 0 (grep rc 1 is not an error)" \
    test "$_s4a6_rc" -eq 0
assert "4a-6: a clean root's output is empty" \
    test "$_s4a6_out" = ""

# ---------------------------------------------------------------------------
# 4a-7: MULTIPLE ROOTS in one call, and the output is SORTED across all of
#       them -- not concatenated per root. `comm` below compares two sorted
#       streams, so an engine that emitted root-major order would desynchronise
#       the comparison and report phantom `+`/`-` records.
# ---------------------------------------------------------------------------
_s4a7_r1="$(mktemp -d)"; _TMPDIRS+=("$_s4a7_r1")
_s4a7_r2="$(mktemp -d)"; _TMPDIRS+=("$_s4a7_r2")
_fixture "$_s4a7_r1" "z.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(9);'
_fixture "$_s4a7_r2" "a.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(1);'

_s4a7_out="$(_wallclock_fingerprints "$_s4a7_r1" "$_s4a7_r2" 2>/dev/null || true)"
assert "4a-7: two roots in one call emit both records, globally sorted" \
    test "$_s4a7_out" = "$(printf '%s\n%s' \
        "$_s4a7_r1/z.rs :: let deadline = Instant::now() + Duration::from_secs(9);" \
        "$_s4a7_r2/a.rs :: let deadline = Instant::now() + Duration::from_secs(1);" | LC_ALL=C sort)"

# ===========================================================================
# Section 4b: FINGERPRINTS ARE A MULTISET, NOT A SET.
#
# This is the section that stops a whole class of silent regression, and it is
# NOT hypothetical -- the live tree has duplicates today:
#   * `while Instant::now() < deadline {` appears 3x in
#     crates/reify-audit/tests/jcodemunch_session_live.rs
#   * `elapsed < Duration::from_secs(10),` appears 2x in
#     crates/reify-fdm/tests/slice.rs
# Line numbers are erased from a fingerprint, so those copies are BYTE-EQUAL
# records. Under a `sort -u` emission path, or any set-membership comparison,
# the baseline would carry one row for each and a FOURTH and THIRD copy could
# land fully green. The ratchet would then be counting distinct SPELLINGS
# rather than sites, which is not what it claims to guard.
#
# Note this is a deliberate divergence from ptodo.rs::fingerprint, which
# collapses identical markers on purpose; see the comment at the `sort`.
# ===========================================================================
echo ""
echo "--- Section 4b: fingerprints are a multiset ---"

# ---------------------------------------------------------------------------
# 4b-1: the live shape -- the SAME line twice in one file and a third time in
#       a sibling. Three occurrences, three records.
# ---------------------------------------------------------------------------
_s4b1_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4b1_tmpdir")
_fixture "$_s4b1_tmpdir" "a.rs" \
    '    while Instant::now() < deadline {' \
    '        std::thread::sleep(RUN_POLL_INTERVAL);' \
    '    while Instant::now() < deadline {'
_fixture "$_s4b1_tmpdir" "b.rs" \
    '    while Instant::now() < deadline {'

_s4b1_out="$(_wallclock_fingerprints "$_s4b1_tmpdir" 2>/dev/null || true)"
_s4b1_n="$(printf '%s\n' "$_s4b1_out" | grep -c . || true)"
assert "4b-1: three occurrences of one line across two files emit THREE records, not one" \
    test "$_s4b1_n" -eq 3

# ---------------------------------------------------------------------------
# 4b-2: two byte-identical lines inside a SINGLE file. Asserted separately
#       from 4b-1 because the two collapse differently: a per-file `sort -u`
#       would pass 4b-1 (the paths differ) and fail here, while a global one
#       fails both.
# ---------------------------------------------------------------------------
_s4b2_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4b2_tmpdir")
_fixture "$_s4b2_tmpdir" "slice.rs" \
    '        elapsed < Duration::from_secs(10),' \
    '        "first bound"' \
    '        elapsed < Duration::from_secs(10),'

_s4b2_out="$(_wallclock_fingerprints "$_s4b2_tmpdir" 2>/dev/null || true)"
_s4b2_n="$(printf '%s\n' "$_s4b2_out" | grep -c . || true)"
assert "4b-2: two identical lines within one file emit TWO records, not one" \
    test "$_s4b2_n" -eq 2

# ---------------------------------------------------------------------------
# 4b-3: duplicates that differ only by INDENTATION collapse to the same
#       record and are still counted twice. Trimming (4a-2) and multiset
#       counting interact here: trimming makes them byte-equal, so this is
#       exactly the pair a set would eat.
# ---------------------------------------------------------------------------
_s4b3_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4b3_tmpdir")
_fixture "$_s4b3_tmpdir" "c.rs" \
    '    elapsed < Duration::from_secs(10),' \
    '                elapsed < Duration::from_secs(10),'

_s4b3_out="$(_wallclock_fingerprints "$_s4b3_tmpdir" 2>/dev/null || true)"
_s4b3_n="$(printf '%s\n' "$_s4b3_out" | grep -c . || true)"
assert "4b-3: two occurrences equal only after trimming are still counted twice" \
    test "$_s4b3_n" -eq 2

# ===========================================================================
# Section 4c: BASELINE CHECK -- the NEW direction.
#
# `_wallclock_baseline_check <baseline-file> <root>...` compares the live
# fingerprint multiset against a committed one. A record present LIVE but
# absent from the baseline is a NEW violation: someone hand-rolled a deadline
# or an elapsed upper bound today, and the gate must red.
#
# SILENCE ON SUCCESS IS AN ASSERTION HERE, NOT A STYLE POINT. test_helpers.sh's
# assert dumps a checker's captured output only on FAIL, so a passing run of
# this suite is byte-stable -- and a function that chattered on success would
# put every baselined record into every green run's log, training every reader
# to ignore exactly the lines that matter when it eventually reds.
#
# The STALE direction (a baseline row matching nothing live) is Section 4d.
# ===========================================================================
echo ""
echo "--- Section 4c: baseline check, NEW direction ---"

# ---------------------------------------------------------------------------
# 4c-1: EXACT MATCH -- live multiset equals the baseline. rc 0, and not one
#       byte on stdout or stderr.
# ---------------------------------------------------------------------------
_s4c1_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4c1_tmpdir")
mkdir -p "$_s4c1_tmpdir/src"
_fixture "$_s4c1_tmpdir/src" "a.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'
_fixture "$_s4c1_tmpdir" "baseline.txt" \
    "$_s4c1_tmpdir/src/a.rs :: let deadline = Instant::now() + Duration::from_secs(5);"

_s4c1_rc=0
_wallclock_baseline_check "$_s4c1_tmpdir/baseline.txt" "$_s4c1_tmpdir/src" \
    > "$_s4c1_tmpdir/out.txt" 2>&1 || _s4c1_rc=$?
assert "4c-1: live multiset equal to the baseline returns 0" \
    test "$_s4c1_rc" -eq 0
assert "4c-1: an exact match is SILENT on stdout and stderr" \
    test "$(cat "$_s4c1_tmpdir/out.txt")" = ""

# ---------------------------------------------------------------------------
# 4c-2: A NEW VIOLATION -- live carries a record the baseline does not. rc 1,
#       and the offending record is named, prefixed `+`, so the reader is told
#       WHICH line to fix rather than being handed a bare red.
# ---------------------------------------------------------------------------
_s4c2_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4c2_tmpdir")
mkdir -p "$_s4c2_tmpdir/src"
_fixture "$_s4c2_tmpdir/src" "a.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(5);' \
    '    assert!(elapsed < Duration::from_secs(2), "brand new");'
_fixture "$_s4c2_tmpdir" "baseline.txt" \
    "$_s4c2_tmpdir/src/a.rs :: let deadline = Instant::now() + Duration::from_secs(5);"

_s4c2_rc=0
_wallclock_baseline_check "$_s4c2_tmpdir/baseline.txt" "$_s4c2_tmpdir/src" \
    > "$_s4c2_tmpdir/out.txt" 2>&1 || _s4c2_rc=$?
assert "4c-2: a live record absent from the baseline returns 1" \
    test "$_s4c2_rc" -eq 1

_s4c2_named=0
case "$(cat "$_s4c2_tmpdir/out.txt")" in
    *'+ '"$_s4c2_tmpdir"'/src/a.rs :: assert!(elapsed < Duration::from_secs(2), "brand new");'*)
        _s4c2_named=1 ;;
esac
assert "4c-2: the new record is reported by name, prefixed +" \
    test "$_s4c2_named" -eq 1

_s4c2_quiet=0
case "$(cat "$_s4c2_tmpdir/out.txt")" in
    *'+ '"$_s4c2_tmpdir"'/src/a.rs :: let deadline'*) ;;
    *) _s4c2_quiet=1 ;;
esac
assert "4c-2: the already-baselined record is NOT reported as new" \
    test "$_s4c2_quiet" -eq 1

# ---------------------------------------------------------------------------
# 4c-3: BASELINE COMMENTS AND BLANK LINES ARE IGNORED. The committed baseline
#       opens with a `#` header explaining what a row means; if the
#       loader counted those as rows, every one of them would be a permanent
#       stale record and the gate could never be green. Blank lines likewise.
#       Same stripping rule as tests/infra/adoption-ratchet.manifest
#       (and deliberately NOT ptodo-baseline.txt, which forbids comments).
# ---------------------------------------------------------------------------
_s4c3_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4c3_tmpdir")
mkdir -p "$_s4c3_tmpdir/src"
_fixture "$_s4c3_tmpdir/src" "a.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'
_fixture "$_s4c3_tmpdir" "baseline.txt" \
    '# a header comment' \
    '' \
    '    # an INDENTED comment' \
    '   ' \
    "$_s4c3_tmpdir/src/a.rs :: let deadline = Instant::now() + Duration::from_secs(5);" \
    ''

_s4c3_rc=0
_wallclock_baseline_check "$_s4c3_tmpdir/baseline.txt" "$_s4c3_tmpdir/src" \
    > "$_s4c3_tmpdir/out.txt" 2>&1 || _s4c3_rc=$?
assert "4c-3: comment and blank lines in the baseline are not rows (returns 0)" \
    test "$_s4c3_rc" -eq 0
assert "4c-3: a baseline with a comment header stays silent on an exact match" \
    test "$(cat "$_s4c3_tmpdir/out.txt")" = ""

# ---------------------------------------------------------------------------
# 4c-4: AN EMPTY BASELINE against a violating tree. The end state this ratchet
#       is aimed at is a DRAINED baseline, so the zero-row case must behave --
#       every live record is new, and none of them may be swallowed by an
#       "empty baseline means nothing to compare" short circuit.
# ---------------------------------------------------------------------------
_s4c4_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4c4_tmpdir")
mkdir -p "$_s4c4_tmpdir/src"
_fixture "$_s4c4_tmpdir/src" "a.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'
_fixture "$_s4c4_tmpdir" "baseline.txt" \
    '# nothing baselined'

_s4c4_rc=0
_wallclock_baseline_check "$_s4c4_tmpdir/baseline.txt" "$_s4c4_tmpdir/src" \
    > "$_s4c4_tmpdir/out.txt" 2>&1 || _s4c4_rc=$?
assert "4c-4: an empty baseline reports every live record as new (returns 1)" \
    test "$_s4c4_rc" -eq 1

# ===========================================================================
# Section 4d: BASELINE CHECK -- the STALE direction, and the multiset
#             property end to end.
#
# A baseline row matching nothing live is ALSO a red. That is what makes this
# ratchet SHRINK-ONLY rather than a pile that accretes dead rows: fix a site
# and you must delete its row in the same diff, so the file can only get
# smaller. It is the retired run_all classification manifest's precedent
# (whose stale rows redded), deliberately NOT ptodo-baseline.txt's subset-only rule -- that
# one has no forcing function to drain it, a limitation #6859 accepts openly
# and this guard need not inherit at a hand-auditable number of rows.
#
# The stale direction also happens to be what stops the SUBSET-ORACLE VACUITY
# hole today: a scan that silently matched nothing would turn every row
# stale and red. That cover EVAPORATES once the baseline is drained to zero,
# which is the goal state -- hence the explicit floor in Section 4e.
# ===========================================================================
echo ""
echo "--- Section 4d: baseline check, STALE direction ---"

# ---------------------------------------------------------------------------
# 4d-1: A FIXED SITE. The baseline names a record the live scan no longer
#       produces. rc 1, and the row is named prefixed `-`, so the reader is
#       told to delete it rather than left guessing why a clean tree is red.
# ---------------------------------------------------------------------------
_s4d1_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4d1_tmpdir")
mkdir -p "$_s4d1_tmpdir/src"
_fixture "$_s4d1_tmpdir/src" "a.rs" \
    '    let t0 = Instant::now();'
_fixture "$_s4d1_tmpdir" "baseline.txt" \
    "$_s4d1_tmpdir/src/a.rs :: let deadline = Instant::now() + Duration::from_secs(5);"

_s4d1_rc=0
_wallclock_baseline_check "$_s4d1_tmpdir/baseline.txt" "$_s4d1_tmpdir/src" \
    > "$_s4d1_tmpdir/out.txt" 2>&1 || _s4d1_rc=$?
assert "4d-1: a baseline row matching nothing live returns 1 (the ratchet shrinks)" \
    test "$_s4d1_rc" -eq 1

_s4d1_named=0
case "$(cat "$_s4d1_tmpdir/out.txt")" in
    *'- '"$_s4d1_tmpdir"'/src/a.rs :: let deadline = Instant::now() + Duration::from_secs(5);'*)
        _s4d1_named=1 ;;
esac
assert "4d-1: the stale row is reported by name, prefixed -" \
    test "$_s4d1_named" -eq 1

# ---------------------------------------------------------------------------
# 4d-2: A DELETED FILE is the same shape as a fixed site. Pinned separately
#       because a file that no longer exists is the likelier way a row goes
#       stale (a rename, a test moved between crates -- #7365 moved
#       cli_lsp_protocol.rs and four rows with it), and an
#       implementation keyed on per-file comparison rather than on the whole
#       multiset could pass 4d-1 and miss this.
# ---------------------------------------------------------------------------
_s4d2_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4d2_tmpdir")
mkdir -p "$_s4d2_tmpdir/src"
_fixture "$_s4d2_tmpdir/src" "still_here.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'
_fixture "$_s4d2_tmpdir" "baseline.txt" \
    "$_s4d2_tmpdir/src/still_here.rs :: let deadline = Instant::now() + Duration::from_secs(5);" \
    "$_s4d2_tmpdir/src/renamed_away.rs :: let deadline = Instant::now() + Duration::from_secs(9);"

_s4d2_rc=0
_wallclock_baseline_check "$_s4d2_tmpdir/baseline.txt" "$_s4d2_tmpdir/src" \
    > "$_s4d2_tmpdir/out.txt" 2>&1 || _s4d2_rc=$?
assert "4d-2: a row naming a file that no longer exists is stale (returns 1)" \
    test "$_s4d2_rc" -eq 1

# ---------------------------------------------------------------------------
# 4d-3: MULTISET, END TO END, NEW direction. The baseline carries a record
#       TWICE; two live copies are clean, and a THIRD is reported as new. This
#       is the whole reason Section 4b exists, asserted through the ratchet
#       rather than through the engine alone -- a set-based comparison here
#       would pass 4b (the engine emits three records) and still swallow the
#       third copy at the comparison.
# ---------------------------------------------------------------------------
_s4d3_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4d3_tmpdir")
mkdir -p "$_s4d3_tmpdir/src"
_fixture "$_s4d3_tmpdir/src" "a.rs" \
    '    while Instant::now() < deadline {' \
    '    while Instant::now() < deadline {'
_fixture "$_s4d3_tmpdir" "baseline.txt" \
    "$_s4d3_tmpdir/src/a.rs :: while Instant::now() < deadline {" \
    "$_s4d3_tmpdir/src/a.rs :: while Instant::now() < deadline {"

_s4d3_rc=0
_wallclock_baseline_check "$_s4d3_tmpdir/baseline.txt" "$_s4d3_tmpdir/src" \
    > "$_s4d3_tmpdir/out2.txt" 2>&1 || _s4d3_rc=$?
assert "4d-3: two baselined copies against two live copies is clean (returns 0)" \
    test "$_s4d3_rc" -eq 0

_fixture "$_s4d3_tmpdir/src" "a.rs" \
    '    while Instant::now() < deadline {' \
    '    while Instant::now() < deadline {' \
    '    while Instant::now() < deadline {'

_s4d3b_rc=0
_wallclock_baseline_check "$_s4d3_tmpdir/baseline.txt" "$_s4d3_tmpdir/src" \
    > "$_s4d3_tmpdir/out3.txt" 2>&1 || _s4d3b_rc=$?
assert "4d-3: a THIRD copy of a 2x-baselined record is reported as new (returns 1)" \
    test "$_s4d3b_rc" -eq 1

_s4d3_once=0
_s4d3_plus="$(grep -c '^  + ' "$_s4d3_tmpdir/out3.txt" || true)"
[ "$_s4d3_plus" = "1" ] && _s4d3_once=1
assert "4d-3: exactly ONE record is reported new, not all three copies" \
    test "$_s4d3_once" -eq 1

# ---------------------------------------------------------------------------
# 4d-4: MULTISET, END TO END, STALE direction -- the mirror of 4d-3. Two
#       baselined copies against ONE live copy leaves exactly one stale row.
#       Without this, draining a duplicate pair by deleting only one of its
#       two rows would go unnoticed.
# ---------------------------------------------------------------------------
_s4d4_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4d4_tmpdir")
mkdir -p "$_s4d4_tmpdir/src"
_fixture "$_s4d4_tmpdir/src" "a.rs" \
    '        elapsed < Duration::from_secs(10),'
_fixture "$_s4d4_tmpdir" "baseline.txt" \
    "$_s4d4_tmpdir/src/a.rs :: elapsed < Duration::from_secs(10)," \
    "$_s4d4_tmpdir/src/a.rs :: elapsed < Duration::from_secs(10),"

_s4d4_rc=0
_wallclock_baseline_check "$_s4d4_tmpdir/baseline.txt" "$_s4d4_tmpdir/src" \
    > "$_s4d4_tmpdir/out.txt" 2>&1 || _s4d4_rc=$?
assert "4d-4: two baselined copies against one live copy returns 1" \
    test "$_s4d4_rc" -eq 1

_s4d4_once=0
_s4d4_minus="$(grep -c '^  - ' "$_s4d4_tmpdir/out.txt" || true)"
[ "$_s4d4_minus" = "1" ] && _s4d4_once=1
assert "4d-4: exactly ONE row is reported stale, not both copies" \
    test "$_s4d4_once" -eq 1

# ---------------------------------------------------------------------------
# 4d-5: BOTH DIRECTIONS AT ONCE. A tree that fixed one site and added another
#       must report a `-` AND a `+` and red -- not net out to "one row in, one
#       row out, nothing to see". A count-based implementation would pass every
#       fixture above and fail exactly here.
# ---------------------------------------------------------------------------
_s4d5_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4d5_tmpdir")
mkdir -p "$_s4d5_tmpdir/src"
_fixture "$_s4d5_tmpdir/src" "a.rs" \
    '    assert!(elapsed < Duration::from_secs(2), "brand new");'
_fixture "$_s4d5_tmpdir" "baseline.txt" \
    "$_s4d5_tmpdir/src/a.rs :: let deadline = Instant::now() + Duration::from_secs(5);"

_s4d5_rc=0
_wallclock_baseline_check "$_s4d5_tmpdir/baseline.txt" "$_s4d5_tmpdir/src" \
    > "$_s4d5_tmpdir/out.txt" 2>&1 || _s4d5_rc=$?
assert "4d-5: one site fixed and one added returns 1 (the two do not net out)" \
    test "$_s4d5_rc" -eq 1

_s4d5_both=0
_s4d5_np="$(grep -c '^  + ' "$_s4d5_tmpdir/out.txt" || true)"
_s4d5_nm="$(grep -c '^  - ' "$_s4d5_tmpdir/out.txt" || true)"
[ "$_s4d5_np" = "1" ] && [ "$_s4d5_nm" = "1" ] && _s4d5_both=1
assert "4d-5: both directions are reported -- one + record and one - row" \
    test "$_s4d5_both" -eq 1

# ===========================================================================
# Section 4e: THE VACUITY FLOOR, and roots that do not exist.
#
# WHY THIS SECTION IS MANDATORY, not defensive padding. A subset oracle is
# TRIVIALLY SATISFIED BY THE EMPTY SET: a scan that silently visited no files
# at all reports "no new violations" and passes. Today the stale direction
# covers that by accident -- scanning nothing turns every baseline row stale
# and reds -- but that cover EVAPORATES the moment the baseline is drained to
# zero, which is precisely the state this ratchet exists to reach. At that
# point a typo in the root list would leave the guard permanently, silently
# green while guarding nothing.
#
# So the floor is explicit and independent of the baseline: COUNT the .rs
# files actually visited, and treat a root that does not exist as a HARD
# ERROR rather than as an empty contribution. grep's own exit codes already
# draw that line -- an empty directory is rc 1 (clean) and a missing one is
# rc 2 (error) -- and this section pins that the distinction survives all the
# way out to the caller.
# ===========================================================================
echo ""
echo "--- Section 4e: vacuity floor and root validation ---"

# ---------------------------------------------------------------------------
# 4e-1: a populated root counts the .rs files it holds.
# ---------------------------------------------------------------------------
_s4e1_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e1_tmpdir")
_fixture "$_s4e1_tmpdir" "a.rs" '    let t0 = Instant::now();'
_fixture "$_s4e1_tmpdir" "b.rs" '    fn main() {}'

_s4e1_n="$(_wallclock_files_scanned "$_s4e1_tmpdir" 2>/dev/null || echo "ERR")"
assert "4e-1: a root holding two .rs files counts 2" \
    test "$_s4e1_n" -eq 2

# ---------------------------------------------------------------------------
# 4e-2: an EMPTY root counts 0 and is NOT an error. An existing-but-empty
#       directory is a real state (a crate whose tests were all consolidated
#       away), and conflating it with a missing one would make the guard red
#       on a legitimate tree.
# ---------------------------------------------------------------------------
_s4e2_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e2_tmpdir")

_s4e2_rc=0
_s4e2_n="$(_wallclock_files_scanned "$_s4e2_tmpdir" 2>/dev/null)" || _s4e2_rc=$?
assert "4e-2: an empty root counts 0" \
    test "$_s4e2_n" -eq 0
assert "4e-2: an empty root is not an error (returns 0)" \
    test "$_s4e2_rc" -eq 0

# ---------------------------------------------------------------------------
# 4e-3: counts RECURSIVELY and ACROSS ROOTS, and counts only .rs. The live
#       floor is asserted over every root in the tree, all of them full of
#       subdirectories, so a
#       non-recursive or first-root-only count would report a number far
#       below the real one and could satisfy a floor it should not.
# ---------------------------------------------------------------------------
_s4e3_r1="$(mktemp -d)"; _TMPDIRS+=("$_s4e3_r1")
_s4e3_r2="$(mktemp -d)"; _TMPDIRS+=("$_s4e3_r2")
mkdir -p "$_s4e3_r1/nested/deeper"
_fixture "$_s4e3_r1" "top.rs" '    fn main() {}'
_fixture "$_s4e3_r1/nested" "mid.rs" '    fn main() {}'
_fixture "$_s4e3_r1/nested/deeper" "low.rs" '    fn main() {}'
_fixture "$_s4e3_r1" "notrust.txt" '    fn main() {}'
_fixture "$_s4e3_r2" "other.rs" '    fn main() {}'

_s4e3_n="$(_wallclock_files_scanned "$_s4e3_r1" "$_s4e3_r2" 2>/dev/null || echo "ERR")"
assert "4e-3: three nested .rs plus one in a second root count 4, ignoring the .txt" \
    test "$_s4e3_n" -eq 4

# ---------------------------------------------------------------------------
# 4e-4: A ROOT THAT DOES NOT EXIST IS A HARD ERROR. This is the assertion the
#       whole section is for. It must never be a silent zero contribution --
#       that is exactly how a typo'd root list plus a drained baseline goes
#       green while scanning nothing.
# ---------------------------------------------------------------------------
_s4e4_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e4_tmpdir")

_s4e4_rc=0
_wallclock_files_scanned "$_s4e4_tmpdir/no-such-root" \
    > "$_s4e4_tmpdir/out.txt" 2>&1 || _s4e4_rc=$?
assert "4e-4: a root that does not exist is a hard error (returns non-zero)" \
    test "$_s4e4_rc" -ne 0

_s4e4_named=0
case "$(cat "$_s4e4_tmpdir/out.txt")" in
    *"$_s4e4_tmpdir/no-such-root"*) _s4e4_named=1 ;;
esac
assert "4e-4: the error names the missing root" \
    test "$_s4e4_named" -eq 1

# ---------------------------------------------------------------------------
# 4e-5: THE SAME VALIDATION IN THE FINGERPRINT ENGINE. The floor is only half
#       the protection: if a bad root reached the comparison it would
#       contribute no records, and the NEW direction would report "clean" for
#       it. Asserted on the engine directly so the guarantee cannot be lost by
#       someone calling it without the counter.
# ---------------------------------------------------------------------------
_s4e5_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e5_tmpdir")

_s4e5_rc=0
_wallclock_fingerprints "$_s4e5_tmpdir/no-such-root" \
    > "$_s4e5_tmpdir/out.txt" 2>&1 || _s4e5_rc=$?
assert "4e-5: the fingerprint engine rejects a root that does not exist (non-zero)" \
    test "$_s4e5_rc" -ne 0

_s4e5_named=0
case "$(cat "$_s4e5_tmpdir/out.txt")" in
    *"$_s4e5_tmpdir/no-such-root"*) _s4e5_named=1 ;;
esac
assert "4e-5: the engine's error names the missing root" \
    test "$_s4e5_named" -eq 1

# ---------------------------------------------------------------------------
# 4e-6: AND OUT THROUGH THE RATCHET. The end-to-end statement: a bad root can
#       never reach `_wallclock_baseline_check`'s caller looking like "no new
#       violations". rc must be neither 0 (clean) nor 1 (a real difference),
#       so a caller can tell a broken scan from a failing one.
# ---------------------------------------------------------------------------
_s4e6_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e6_tmpdir")
_fixture "$_s4e6_tmpdir" "baseline.txt" '# empty'

_s4e6_rc=0
_wallclock_baseline_check "$_s4e6_tmpdir/baseline.txt" "$_s4e6_tmpdir/no-such-root" \
    > "$_s4e6_tmpdir/out.txt" 2>&1 || _s4e6_rc=$?
assert "4e-6: a bad root propagates out of the ratchet as rc 2, not 0 and not 1" \
    test "$_s4e6_rc" -eq 2

# ---------------------------------------------------------------------------
# 4e-7: A ROOT THAT IS A FILE, not a directory. The realistic way the glob in
#       Section 3 goes wrong is an UNMATCHED glob, which bash leaves as the
#       literal pattern string -- a path that does not exist, covered by 4e-4.
#       A plain file is the other near-miss (a root list that lost its `/tests`
#       suffix), and it must be rejected rather than quietly scanned as one
#       file, because scanning one file where a whole tree was intended is the
#       same vacuity hole wearing a different hat.
# ---------------------------------------------------------------------------
_s4e7_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e7_tmpdir")
_fixture "$_s4e7_tmpdir" "notadir.rs" '    let t0 = Instant::now();'

_s4e7_rc=0
_wallclock_files_scanned "$_s4e7_tmpdir/notadir.rs" \
    > "$_s4e7_tmpdir/out.txt" 2>&1 || _s4e7_rc=$?
assert "4e-7: a root that is a file, not a directory, is a hard error (non-zero)" \
    test "$_s4e7_rc" -ne 0

# ---------------------------------------------------------------------------
# 4e-8: A FILE GREP WOULD CLASSIFY AS BINARY IS STILL SCANNED. The floor above
#       counts a root's .rs files with `find`, so it counts a file whether or
#       not grep can read it -- which leaves room for a skip the floor cannot
#       see. GNU grep stops at the first NUL byte in a file and reports
#       "binary file matches" on STDERR, contributing NOTHING to the captured
#       record stream: the guard would then say "we looked, and there were
#       none" about a file it never read. That is the same vacuity hole this
#       section exists to close, one layer down -- and a SILENT one, which is
#       against the whole design. `-a` is what makes the scan total.
#
#       A NUL in a .rs file is not a realistic thing to write by hand. It is
#       a realistic thing to arrive by accident (a bad merge, a truncated
#       checkout, a generated file), and the failure direction is the bad one:
#       the violation disappears rather than announcing itself.
# ---------------------------------------------------------------------------
_s4e8_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e8_tmpdir")
printf 'fn stray() {}\n\0\nlet deadline = Instant::now() + Duration::from_secs(5);\n' \
    > "$_s4e8_tmpdir/nul.rs"

_s4e8_out="$(_wallclock_fingerprints "$_s4e8_tmpdir" 2>/dev/null || true)"
assert "4e-8: a violation after a NUL byte is still fingerprinted, not silently skipped" \
    test "$_s4e8_out" = "$_s4e8_tmpdir/nul.rs :: let deadline = Instant::now() + Duration::from_secs(5);"

# ---------------------------------------------------------------------------
# 4e-9: THE SAME FOR THE ESCAPE COUNTER, where the skip is worse. A missed
#       violation is a missed red; a missed ESCAPE moves the count AWAY from
#       _ESC_ALLOWLIST_SIZE, and two cancelling skips would move it back
#       toward the allowlist -- a number Section 3 trusts to be exact.
# ---------------------------------------------------------------------------
_s4e9_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e9_tmpdir")
printf 'fn stray() {}\n\0\nlet a = Instant::now() + Duration::from_secs(1); // %s -- reason\n' \
    "$_ESC_TOKEN" > "$_s4e9_tmpdir/nul.rs"

_s4e9_count="$(_count_rust_wallclock_escapes "$_s4e9_tmpdir" 2>/dev/null)"
assert "4e-9: an escape after a NUL byte is still counted" \
    test "$_s4e9_count" -eq 1

# ---------------------------------------------------------------------------
# 4e-10: A ROOT NESTED INSIDE ANOTHER IS A HARD ERROR. Every root is scanned
#        RECURSIVELY, so a nested entry is not merely redundant -- grep visits
#        its files once per root, and the engine emits each violating line
#        TWICE. The baseline comparison is a deliberate MULTISET, so those
#        second copies surface as `+` records indistinguishable from a real new
#        violation, and the reader is sent hunting for a line that was already
#        baselined.
#
#        Nothing else can catch this. `_wallclock_assert_roots` used to check
#        only that each root was a directory, and the completeness check in
#        Section 3 treats a descendant as COVERED by design (4f-2) -- so it
#        will never report a nested root and can never warn against adding one.
#        Meanwhile Section 3's own remediation text says "Add it to _LIVE_ROOTS
#        above", which is exactly the hand-edit that would introduce one.
# ---------------------------------------------------------------------------
_s4e10_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e10_tmpdir")
mkdir -p "$_s4e10_tmpdir/src/sub"
_fixture "$_s4e10_tmpdir/src/sub" "a.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'

_s4e10_rc=0
_wallclock_fingerprints "$_s4e10_tmpdir/src" "$_s4e10_tmpdir/src/sub" \
    > "$_s4e10_tmpdir/out.txt" 2>&1 || _s4e10_rc=$?
assert "4e-10: a root nested inside another is a hard error, not a double count" \
    test "$_s4e10_rc" -eq 2

_s4e10_named=0
case "$(cat "$_s4e10_tmpdir/out.txt")" in
    *"$_s4e10_tmpdir/src/sub"*) _s4e10_named=1 ;;
esac
assert "4e-10: the error names the nested root" \
    test "$_s4e10_named" -eq 1

# A REFUSED SCAN EMITS NO RECORDS. Without this the assertion above passes in
# the RED state by accident -- the doubled records themselves contain the
# nested path. ` :: ` is the fingerprint separator, so its absence says the
# scan was refused rather than performed and reported.
_s4e10_records=0
case "$(cat "$_s4e10_tmpdir/out.txt")" in
    *" :: "*) _s4e10_records=1 ;;
esac
assert "4e-10: the refused scan emits no records at all, doubled or otherwise" \
    test "$_s4e10_records" -eq 0

# ---------------------------------------------------------------------------
# 4e-11: THE SAME ROOT TWICE, which is the degenerate case of 4e-10 and the
#        likelier typo -- a copy-paste into the list, or a glob whose expansion
#        already contains an enumerated entry. It doubles every record in the
#        subtree, so it is rejected on the same terms.
#
#        THE PREFIX TRAP is pinned here too, in the safe direction: `src2` is
#        NOT nested in `src`, and rejecting it would red a list that is fine.
#        Same quoting as _wallclock_uncovered_test_roots -- a root is a path,
#        not a pattern, so only the trailing `/` is what makes one a parent.
# ---------------------------------------------------------------------------
_s4e11_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e11_tmpdir")
mkdir -p "$_s4e11_tmpdir/src" "$_s4e11_tmpdir/src2"
_fixture "$_s4e11_tmpdir/src" "a.rs" '    fn main() {}'
_fixture "$_s4e11_tmpdir/src2" "b.rs" '    fn main() {}'

_s4e11_rc=0
_wallclock_files_scanned "$_s4e11_tmpdir/src" "$_s4e11_tmpdir/src" \
    > /dev/null 2>&1 || _s4e11_rc=$?
assert "4e-11: the same root listed twice is a hard error" \
    test "$_s4e11_rc" -eq 2

_s4e11_sib="$(_wallclock_files_scanned "$_s4e11_tmpdir/src" "$_s4e11_tmpdir/src2" \
    2>/dev/null || echo "ERR")"
assert "4e-11: src2 is NOT nested in src -- a string prefix is not a parent" \
    test "$_s4e11_sib" -eq 2

# ---------------------------------------------------------------------------
# 4e-12: AN UNREADABLE BASELINE IS A HARD ERROR. The other input to the ratchet
#        is the baseline FILE, and it has the same vacuity failure as a bad
#        root: if it cannot be read, "no rows" and "no baseline" become the
#        same state.
#
#        `_wallclock_baseline_check` loads rows with a single `grep -v` for
#        exactly this reason -- one rc, so grep's error 2 ("cannot read the
#        baseline") stays distinguishable from its 1 ("the baseline has no
#        rows") -- and its doc comment argues at length that a blanket
#        `|| true` there would collapse the first into a clean pass. 4e-6
#        covers a bad ROOT through the ratchet; 4c-3/4c-4 only ever hand it a
#        readable file. So this fixture and 4e-13 are the pair that reds when
#        the loader's rc handling is replaced with a blanket `|| true`, and
#        they stand between that refactor and a guard that passes while
#        reading nothing.
# ---------------------------------------------------------------------------
_s4e12_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e12_tmpdir")
mkdir -p "$_s4e12_tmpdir/src"
_fixture "$_s4e12_tmpdir/src" "a.rs" \
    '    let deadline = Instant::now() + Duration::from_secs(5);'

_s4e12_rc=0
_wallclock_baseline_check "$_s4e12_tmpdir/no-such-baseline.txt" "$_s4e12_tmpdir/src" \
    > /dev/null 2>&1 || _s4e12_rc=$?
assert "4e-12: a baseline that cannot be read is rc 2 -- not 0, and not 1 either" \
    test "$_s4e12_rc" -eq 2

# ---------------------------------------------------------------------------
# 4e-13: THE SAME, OVER A CLEAN TREE -- which is where the vacuous green
#        actually lands, and so the sharper half of the pair. With a violating
#        tree above, a `|| true` loader still reports the live record as `+`
#        and reds for the wrong reason; with NOTHING to report, both sides are
#        empty and it returns a confident 0.
#
#        That is the goal state of this ratchet, which is what makes it worth
#        an assertion: once the baseline is drained, "the file is missing" and
#        "the file is empty" differ by nothing except this rc.
# ---------------------------------------------------------------------------
_s4e13_tmpdir="$(mktemp -d)"; _TMPDIRS+=("$_s4e13_tmpdir")
mkdir -p "$_s4e13_tmpdir/src"
_fixture "$_s4e13_tmpdir/src" "clean.rs" '    let t0 = Instant::now();'

_s4e13_rc=0
_wallclock_baseline_check "$_s4e13_tmpdir/no-such-baseline.txt" "$_s4e13_tmpdir/src" \
    > /dev/null 2>&1 || _s4e13_rc=$?
assert "4e-13: a missing baseline over a CLEAN tree is rc 2, never a vacuous 0" \
    test "$_s4e13_rc" -eq 2

# ===========================================================================
# Section 4f: ROOT-SET COMPLETENESS -- is the root LIST itself right?
#
# WHY THIS SECTION EXISTS. Every other check of the live scan takes the live
# gate's `_LIVE_ROOTS` as given and checks what happens INSIDE it. That leaves
# one failure none of them can see: a genuine Rust test root simply MISSING
# from the list -- for example a tests directory that is the CHILD of a
# production module under src/, which no root's recursion reaches. Adding one
# path by hand cannot close that, so the fix is the move this guard already
# makes for _ESC_ALLOWLIST_SIZE: the live gate's "EVERY Rust TEST root" claim
# is CHECKED against the tree (Section 3), and this section pins the
# primitive that checks it.
#
# `_wallclock_uncovered_test_roots <root>...` reads candidate roots on stdin and
# prints the UNCOVERED ones on stdout. COVERAGE IS BY PREFIX, not string
# equality, because the roots scan recursively: a nested `a/tests/b/tests` is
# genuinely reached from `a/tests` and reporting it would be a false red. The
# trap in prefix matching is `x/tests2`, which a naive `case $_cand in $_arg*)`
# swallows -- 4f-4 pins it, because that failure direction is the dangerous one
# (a root wrongly called covered is a root nobody scans).
#
# House contract, same as _count_rust_wallclock_escapes: the LIST is the result
# and the function always returns 0. The verdict belongs to the caller, which
# is why every fixture below asserts rc 0 alongside the output.
#
# 4f-6 onward pin `_wallclock_candidate_test_roots`, the derivation that FEEDS
# the primitive above: tracked .rs paths in, candidate root directories out.
#
# PURE STRING LOGIC -- synthetic stdin against synthetic args, no filesystem,
# no mktemp. These roots need not exist, and deliberately do not: the question
# is whether the LIST covers a name, which is independent of what is on disk
# (that is _wallclock_assert_roots's job, Section 4e).
# ===========================================================================
echo ""
echo "--- Section 4f: root-set completeness ---"

# ---------------------------------------------------------------------------
# 4f-1: an EXACTLY EQUAL root is covered.
# ---------------------------------------------------------------------------
_s4f1_rc=0
_s4f1_out="$(printf '%s\n' 'x/tests' \
    | _wallclock_uncovered_test_roots 'x/tests' 2>/dev/null)" || _s4f1_rc=$?
assert "4f-1: the primitive returns 0 -- the list is the result, not a verdict" \
    test "$_s4f1_rc" -eq 0
assert "4f-1: a root equal to an argument is covered (nothing printed)" \
    test -z "$_s4f1_out"

# ---------------------------------------------------------------------------
# 4f-2: a DESCENDANT is covered. The roots scan recursively, so `x/tests/sub`
#       is genuinely reached from `x/tests`; reporting it would be a false red
#       that invites someone to "fix" it by enumerating subdirectories.
# ---------------------------------------------------------------------------
_s4f2_rc=0
_s4f2_out="$(printf '%s\n' 'x/tests/sub' 'x/tests/sub/deeper/tests' \
    | _wallclock_uncovered_test_roots 'x/tests' 2>/dev/null)" || _s4f2_rc=$?
assert "4f-2: the primitive returns 0 for descendants" \
    test "$_s4f2_rc" -eq 0
assert "4f-2: a descendant of an argument is covered, at any depth (nothing printed)" \
    test -z "$_s4f2_out"

# ---------------------------------------------------------------------------
# 4f-3: a SIBLING is NOT covered, and is printed. This is the review's actual
#       failure shape: a real test root beside the ones in the list.
# ---------------------------------------------------------------------------
_s4f3_rc=0
_s4f3_out="$(printf '%s\n' 'y/tests' \
    | _wallclock_uncovered_test_roots 'x/tests' 2>/dev/null)" || _s4f3_rc=$?
assert "4f-3: an uncovered root still returns 0 -- it is a finding, not an error" \
    test "$_s4f3_rc" -eq 0
assert "4f-3: a sibling root is NOT covered and is printed by name" \
    test "$_s4f3_out" = "y/tests"

# ---------------------------------------------------------------------------
# 4f-4: THE PREFIX TRAP. `x/tests2` shares a string prefix with `x/tests` but
#       is a different directory, and `x/tests` does not scan it. A naive
#       `case $_cand in $_arg*)` calls it covered -- silently dropping a real
#       test root from the completeness report, which is precisely the failure
#       this whole section exists to catch. The quoted `"$_arg"/*` form is what
#       makes the difference, so it is pinned rather than trusted.
# ---------------------------------------------------------------------------
_s4f4_rc=0
_s4f4_out="$(printf '%s\n' 'x/tests2' \
    | _wallclock_uncovered_test_roots 'x/tests' 2>/dev/null)" || _s4f4_rc=$?
assert "4f-4: the prefix trap returns 0" \
    test "$_s4f4_rc" -eq 0
assert "4f-4: x/tests2 is NOT covered by x/tests (a string prefix is not a parent)" \
    test "$_s4f4_out" = "x/tests2"

# ---------------------------------------------------------------------------
# 4f-5: EVERY uncovered root is printed, not just the first, and coverage is
#       tested against ALL the arguments rather than only `$1`. Section 3
#       reports the list to a human who then edits _LIVE_ROOTS; stopping at
#       the first would turn one edit into as many red runs as there are gaps.
# ---------------------------------------------------------------------------
_s4f5_rc=0
_s4f5_out="$(printf '%s\n' 'a/tests' 'b/tests' 'c/tests' \
    | _wallclock_uncovered_test_roots 'b/tests' 'd/tests' 2>/dev/null)" || _s4f5_rc=$?
_s4f5_n="$(_emit_record_stream "$_s4f5_out" | grep -c . || true)"
assert "4f-5: multiple uncovered roots return 0" \
    test "$_s4f5_rc" -eq 0
assert "4f-5: BOTH uncovered roots are printed, not just the first" \
    test "$_s4f5_n" -eq 2
assert "4f-5: coverage is tested against every argument, not only the first" \
    test "$_s4f5_out" = "a/tests
c/tests"

# ---------------------------------------------------------------------------
# 4f-6: A tests/ directory is derived ONCE however many files or levels sit
#       under it, and a TOP-LEVEL `tests/` is derived too: its path has no
#       leading `/`, so a derivation keyed on `/tests/` alone would drop it.
# ---------------------------------------------------------------------------
_s4f6_rc=0
_s4f6_out="$(printf '%s\n' 'a/tests/x.rs' 'a/tests/sub/y.rs' 'tests/z.rs' \
    | _wallclock_candidate_test_roots 2>/dev/null)" || _s4f6_rc=$?
assert "4f-6: the derivation returns 0 -- the list is the result" \
    test "$_s4f6_rc" -eq 0
assert "4f-6: each tests/ root is derived once, the top-level one included" \
    test "$_s4f6_out" = "a/tests
tests"

# ---------------------------------------------------------------------------
# 4f-7: BENCHES AND EXAMPLES. benches/ and examples/ are candidate roots
#       exactly as tests/ is -- nested or top-level, one entry per directory.
#       The lib header's SCOPE IS CARGO'S TARGET MODEL paragraph argues why;
#       this pins that the
#       derivation follows it. C order, like every other list in this file.
# ---------------------------------------------------------------------------
_s4f7_rc=0
_s4f7_out="$(printf '%s\n' 'a/benches/b.rs' 'a/benches/sub/c.rs' 'benches/top.rs' \
    'a/examples/e.rs' 'examples/top.rs' \
    | _wallclock_candidate_test_roots 2>/dev/null)" || _s4f7_rc=$?
assert "4f-7: the widened derivation returns 0" \
    test "$_s4f7_rc" -eq 0
assert "4f-7: benches/ and examples/ roots are derived, nested and top-level, in C order" \
    test "$_s4f7_out" = "a/benches
a/examples
benches
examples"

# ---------------------------------------------------------------------------
# 4f-8: SHIPPED CODE AND NEAR-MISS NAMES stay out. lib, bin and build-script
#       sources are not test, bench or example targets, and `benches2`,
#       `mybenches` and `examples_util.rs` each CONTAIN a candidate name
#       without being one: the match is on a whole path component. Finding
#       nothing is also rc 0 -- grep's "no match" rc 1 must not leak out of a
#       function whose contract is that the list is the result.
# ---------------------------------------------------------------------------
_s4f8_rc=0
_s4f8_out="$(printf '%s\n' 'a/src/lib.rs' 'a/src/bin/tool.rs' 'a/build.rs' \
    'a/benches2/x.rs' 'a/mybenches/x.rs' 'a/src/examples_util.rs' \
    | _wallclock_candidate_test_roots 2>/dev/null)" || _s4f8_rc=$?
assert "4f-8: a stream with no candidate is rc 0 -- an empty list is an answer" \
    test "$_s4f8_rc" -eq 0
assert "4f-8: production code and near-miss names yield no candidate" \
    test -z "$_s4f8_out"

# ---------------------------------------------------------------------------
# 4f-9: THE COMPOSITION THE SCOPE DECISION RESTS ON. A bench directory beside a
#       covered tests/ root is reported uncovered, by name -- so the day one
#       lands, the completeness check reds on it. That is the whole mechanism
#       by which a benches/ or examples/ root joins the scan: it cannot be
#       pre-listed in _LIVE_ROOTS (an unmatched glob is a hard error), so the
#       check names it when it appears.
# ---------------------------------------------------------------------------
_s4f9_rc=0
_s4f9_out="$(printf '%s\n' 'a/benches/b.rs' \
    | _wallclock_candidate_test_roots 2>/dev/null \
    | _wallclock_uncovered_test_roots 'a/tests' 2>/dev/null)" || _s4f9_rc=$?
assert "4f-9: the composed derivation and completeness check returns 0" \
    test "$_s4f9_rc" -eq 0
assert "4f-9: a new bench directory is reported uncovered, by name" \
    test "$_s4f9_out" = "a/benches"

# ===========================================================================
# Section 4g: CARGO-DECLARED TARGET DIRS -- the second ground-truth input.
#
# 4f pins what a directory NAME can say about a test root. A name cannot say
# where Cargo was TOLD to look: a `[[test]]`, `[[bench]]` or `[[example]]` table
# with a `path` key puts its target anywhere. `_wallclock_declared_target_dirs
# <manifest>...` reads those tables from Cargo.toml files and prints the
# directory of each such target, so Section 3 can add them to the candidates
# that `_wallclock_candidate_test_roots` derives from names.
#
# UNLIKE 4f this needs REAL FILES, because the subject is a TOML reader: the
# synthetic manifests are written with _fixture into one mktemp directory
# (registered in _TMPDIRS), never into the real tree. Every fixture captures
# rc, for the reason given at 4f.
#
# The weight sits on 4g-3 and 4g-7. 4g-3: a target under a root the list already
# covers must come out COVERED, or the explicit `[[test]] path = ...` entries
# of docs/prds/v0_6/cargo-native-harness-layout.md would red a correct tree.
# 4g-7: an unreadable manifest is rc 2 and never skipped, because a skipped
# manifest is a silent blind spot.
# ===========================================================================
echo ""
echo "--- Section 4g: Cargo-declared target dirs ---"

_s4g_tmp="$(mktemp -d)"; _TMPDIRS+=("$_s4g_tmp")
mkdir -p "$_s4g_tmp/pkg" "$_s4g_tmp/bad"

# ---------------------------------------------------------------------------
# 4g-1: a `[[test]]` with a `path` is derived to the DIRECTORY holding that
#       file -- roots are directories, and the path is echoed as it was named.
# ---------------------------------------------------------------------------
_fixture "$_s4g_tmp/pkg" "Cargo.toml" \
    '[[test]]' \
    'name = "it"' \
    'path = "it/main.rs"'
_s4g1_rc=0
_s4g1_out="$(_wallclock_declared_target_dirs "$_s4g_tmp/pkg/Cargo.toml" 2>/dev/null)" || _s4g1_rc=$?
assert "4g-1: the derivation returns 0" \
    test "$_s4g1_rc" -eq 0
assert "4g-1: a relocated [[test]] target names its directory" \
    test "$_s4g1_out" = "$_s4g_tmp/pkg/it"

# ---------------------------------------------------------------------------
# 4g-2: [[bench]] and [[example]] are read exactly as [[test]] is. Compared
#       sorted: the order of the derivation's output is not part of its contract.
# ---------------------------------------------------------------------------
_fixture "$_s4g_tmp/pkg" "Cargo.toml" \
    '[[bench]]' \
    'name = "perf"' \
    'path = "perf/main.rs"' \
    '[[example]]' \
    'name = "show"' \
    'path = "demos/show.rs"'
_s4g2_rc=0
_s4g2_out="$(_wallclock_declared_target_dirs "$_s4g_tmp/pkg/Cargo.toml" 2>/dev/null)" || _s4g2_rc=$?
_s4g2_sorted="$(_emit_record_stream "$_s4g2_out" | LC_ALL=C sort)"
assert "4g-2: the derivation returns 0 for bench and example targets" \
    test "$_s4g2_rc" -eq 0
assert "4g-2: [[bench]] and [[example]] targets name their directories" \
    test "$_s4g2_sorted" = "$_s4g_tmp/pkg/demos
$_s4g_tmp/pkg/perf"

# ---------------------------------------------------------------------------
# 4g-3: A TARGET UNDER A COVERED ROOT IS COVERED. An explicit entry for a
#       harness under tests/ is the shape a harness-layout migration writes
#       for every harness; the derivation names its directory, and that
#       directory must come out of the completeness check as covered by the
#       tests/ root already in the list, not as a false red.
# ---------------------------------------------------------------------------
_fixture "$_s4g_tmp/pkg" "Cargo.toml" \
    '[[test]]' \
    'name = "harness_x"' \
    'path = "tests/harness_x/main.rs"'
_s4g3_rc=0
_s4g3_out="$(_wallclock_declared_target_dirs "$_s4g_tmp/pkg/Cargo.toml" 2>/dev/null)" || _s4g3_rc=$?
_s4g3_cov_rc=0
_s4g3_cov="$(_wallclock_declared_target_dirs "$_s4g_tmp/pkg/Cargo.toml" 2>/dev/null \
    | _wallclock_uncovered_test_roots "$_s4g_tmp/pkg/tests")" || _s4g3_cov_rc=$?
assert "4g-3: the derivation returns 0" \
    test "$_s4g3_rc" -eq 0
assert "4g-3: the harness entry names its directory under tests/" \
    test "$_s4g3_out" = "$_s4g_tmp/pkg/tests/harness_x"
assert "4g-3: the derivation composed with the completeness check returns 0" \
    test "$_s4g3_cov_rc" -eq 0
assert "4g-3: a target under an existing tests/ root is covered (nothing printed)" \
    test -z "$_s4g3_cov"

# ---------------------------------------------------------------------------
# 4g-4: only a RELOCATED test, bench or example target is a candidate. A
#       [[test]] with no `path` defaults to the auto-discovered tests/ (which
#       the name derivation already covers), and lib, bin and build-script
#       sources are shipped code, excluded by the lib header's SCOPE IS
#       CARGO'S TARGET MODEL paragraph.
# ---------------------------------------------------------------------------
_fixture "$_s4g_tmp/pkg" "Cargo.toml" \
    '[package]' \
    'name = "pkg"' \
    'build = "gen.rs"' \
    '[lib]' \
    'path = "core/lib.rs"' \
    '[[bin]]' \
    'name = "x"' \
    'path = "tools/x.rs"' \
    '[[test]]' \
    'name = "t"' \
    'harness = false'
_s4g4_rc=0
_s4g4_out="$(_wallclock_declared_target_dirs "$_s4g_tmp/pkg/Cargo.toml" 2>/dev/null)" || _s4g4_rc=$?
assert "4g-4: a manifest with no relocated target returns 0" \
    test "$_s4g4_rc" -eq 0
assert "4g-4: path-less [[test]], [lib], [[bin]] and build script yield nothing" \
    test -z "$_s4g4_out"

# ---------------------------------------------------------------------------
# 4g-5: the path is NORMALIZED. Coverage compares path strings, so a spelling
#       with `.` or `..` components must come out as the clean path a root
#       list would hold.
# ---------------------------------------------------------------------------
_fixture "$_s4g_tmp/pkg" "Cargo.toml" \
    '[[test]]' \
    'name = "it"' \
    'path = "./it/../it/main.rs"'
_s4g5_rc=0
_s4g5_out="$(_wallclock_declared_target_dirs "$_s4g_tmp/pkg/Cargo.toml" 2>/dev/null)" || _s4g5_rc=$?
assert "4g-5: the derivation returns 0 for a non-canonical path" \
    test "$_s4g5_rc" -eq 0
assert "4g-5: dot and dot-dot components are normalized away" \
    test "$_s4g5_out" = "$_s4g_tmp/pkg/it"

# ---------------------------------------------------------------------------
# 4g-6: a RELATIVE manifest argument gives a RELATIVE directory. That is the
#       form Section 3 feeds the completeness check -- repo-relative, exactly
#       as `git ls-files` names the manifests -- so it must not be made
#       absolute on the way through.
# ---------------------------------------------------------------------------
_fixture "$_s4g_tmp/pkg" "Cargo.toml" \
    '[[test]]' \
    'name = "it"' \
    'path = "it/main.rs"'
_s4g6_rc=0
_s4g6_out="$(cd "$_s4g_tmp/pkg" && _wallclock_declared_target_dirs Cargo.toml 2>/dev/null)" || _s4g6_rc=$?
assert "4g-6: the derivation returns 0 for a relative manifest" \
    test "$_s4g6_rc" -eq 0
assert "4g-6: a relative manifest yields a relative directory" \
    test "$_s4g6_out" = "it"

# ---------------------------------------------------------------------------
# 4g-7: FAIL CLOSED. A manifest that cannot be read or parsed is rc 2 (grep's
#       "an input was unusable" code, as everywhere in this file), is named on
#       stderr, and is NEVER skipped. The status is also STICKY: a good
#       manifest before or after the bad one cannot turn it into a green.
# ---------------------------------------------------------------------------
_fixture "$_s4g_tmp/bad" "Cargo.toml" '[[test]'
_s4g7a_rc=0
_wallclock_declared_target_dirs "$_s4g_tmp/bad/Cargo.toml" \
    >/dev/null 2>"$_s4g_tmp/bad.err" || _s4g7a_rc=$?
assert "4g-7: a malformed manifest is rc 2 -- not skipped, not 0, not 1" \
    test "$_s4g7a_rc" -eq 2
assert "4g-7: the error names the malformed manifest" \
    grep -qF -- "$_s4g_tmp/bad/Cargo.toml" "$_s4g_tmp/bad.err"

_s4g7b_rc=0
_wallclock_declared_target_dirs "$_s4g_tmp/absent/Cargo.toml" \
    >/dev/null 2>"$_s4g_tmp/absent.err" || _s4g7b_rc=$?
assert "4g-7: a manifest that does not exist is rc 2" \
    test "$_s4g7b_rc" -eq 2
assert "4g-7: the error names the missing manifest" \
    grep -qF -- "$_s4g_tmp/absent/Cargo.toml" "$_s4g_tmp/absent.err"

_s4g7c_rc=0
_wallclock_declared_target_dirs "$_s4g_tmp/pkg/Cargo.toml" "$_s4g_tmp/bad/Cargo.toml" \
    >/dev/null 2>&1 || _s4g7c_rc=$?
assert "4g-7: a bad manifest AFTER a good one is still rc 2" \
    test "$_s4g7c_rc" -eq 2
_s4g7d_rc=0
_wallclock_declared_target_dirs "$_s4g_tmp/bad/Cargo.toml" "$_s4g_tmp/pkg/Cargo.toml" \
    >/dev/null 2>&1 || _s4g7d_rc=$?
assert "4g-7: a bad manifest BEFORE a good one is still rc 2 -- never a partial green" \
    test "$_s4g7d_rc" -eq 2

# ---------------------------------------------------------------------------
# 4g-8: a workspace-only manifest declares no target of its own: empty, rc 0.
# ---------------------------------------------------------------------------
_fixture "$_s4g_tmp/pkg" "Cargo.toml" \
    '[workspace]' \
    'members = ["a"]'
_s4g8_rc=0
_s4g8_out="$(_wallclock_declared_target_dirs "$_s4g_tmp/pkg/Cargo.toml" 2>/dev/null)" || _s4g8_rc=$?
assert "4g-8: a workspace-only manifest returns 0" \
    test "$_s4g8_rc" -eq 0
assert "4g-8: a workspace-only manifest declares no target directory" \
    test -z "$_s4g8_out"

# ---------------------------------------------------------------------------
# 4g-9: a target FILE sitting directly in the package directory names that
#       directory. It is reported, not skipped for having no directory part of
#       its own: the package directory is where its source lives, and a skip
#       would leave exactly that blind spot.
# ---------------------------------------------------------------------------
_fixture "$_s4g_tmp/pkg" "Cargo.toml" \
    '[[test]]' \
    'name = "flat"' \
    'path = "flat.rs"'
_s4g9_rc=0
_s4g9_out="$(_wallclock_declared_target_dirs "$_s4g_tmp/pkg/Cargo.toml" 2>/dev/null)" || _s4g9_rc=$?
assert "4g-9: the derivation returns 0 for a target in the package directory" \
    test "$_s4g9_rc" -eq 0
assert "4g-9: a target file beside the manifest names the package directory" \
    test "$_s4g9_out" = "$_s4g_tmp/pkg"

test_summary
