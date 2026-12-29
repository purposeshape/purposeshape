use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use notify::event::{AccessKind, CreateKind, DataChange, ModifyKind, RemoveKind, RenameMode};
use notify::{Event, EventKind};

use crate::tests::test_helpers::{entry_only, is_watch_resource_exhaustion};
use crate::watcher::{
    ChangeKind, Clock, Debouncer, EventSink, EventSource, FileEvent, FileWatcher, WatchedFiles,
    repoint_watcher, reported_path,
};

/// Clock seam for the `wait_*` helpers below, so their retry/poll contract
/// can be pinned deterministically instead of against the host scheduler.
/// Mirrors `Debouncer`'s existing convention in `watcher.rs` (all methods
/// take an explicit `now: Instant` rather than reading the clock
/// themselves) -- see #5709.
trait WaitClock {
    fn now(&self) -> Instant;
    fn sleep(&mut self, d: Duration);
}

/// Real clock: reads [`Instant::now`] and actually blocks the thread.
struct WallClock;
impl WaitClock for WallClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn sleep(&mut self, d: Duration) {
        std::thread::sleep(d)
    }
}

/// Virtual clock: `sleep` advances `now` by exactly `d` and never blocks,
/// so a whole retry budget elapses in microseconds and the attempt count
/// is a function of the loop's arithmetic, not of host scheduling.
struct VirtualClock {
    now: Instant,
}
impl VirtualClock {
    fn new(now: Instant) -> Self {
        Self { now }
    }
}
impl WaitClock for VirtualClock {
    fn now(&self) -> Instant {
        self.now
    }
    fn sleep(&mut self, d: Duration) {
        self.now += d;
    }
}

/// Poll `condition` every 20ms until it holds or `timeout` elapses.
/// Returns immediately, before any sleep, if `condition` already holds.
///
/// The 20ms poll interval is clamped to whatever time remains before
/// `deadline`, so the final sleep of a call never overshoots `timeout` by
/// a full interval -- without this, a caller chaining many short windows
/// (e.g. `wait_until_with_retry`'s per-attempt windows) would accumulate
/// up to ~20ms of drift per window.
fn wait_until_on(
    clock: &mut dyn WaitClock,
    timeout: Duration,
    condition: impl Fn() -> bool,
) -> bool {
    let deadline = clock.now() + timeout;
    loop {
        if condition() {
            return true;
        }
        let remaining = deadline.saturating_duration_since(clock.now());
        if remaining.is_zero() {
            return false;
        }
        clock.sleep(Duration::from_millis(20).min(remaining));
    }
}

/// See [`wait_until_on`] -- this wrapper runs against the real wall clock.
fn wait_until(timeout: Duration, condition: impl Fn() -> bool) -> bool {
    wait_until_on(&mut WallClock, timeout, condition)
}

/// Poll `recorded` until `predicate` holds or `timeout` elapses.
///
/// The lock is dropped before each sleep so a concurrent producer (e.g. the
/// watcher's callback thread) can still push into `recorded` while we wait: the
/// `MutexGuard` created inside the closure below is a temporary, scoped to
/// the single `predicate(&recorded.lock().unwrap())` call, so it's released
/// before `wait_until` ever reaches its deadline check or sleep.
fn wait_for<T>(
    recorded: &Arc<Mutex<Vec<T>>>,
    timeout: Duration,
    predicate: impl Fn(&[T]) -> bool,
) -> bool {
    wait_until(timeout, || predicate(&recorded.lock().unwrap()))
}

/// Like [`wait_until_on`], but also invokes `attempt` before each poll window,
/// up to `retry_every` apart, until `condition` holds or the OVERALL
/// `timeout` budget elapses (`retry_every` bounds a single attempt's poll
/// window, not the whole call).
///
/// This is necessary -- rather than just polling harder -- whenever
/// `condition` can only become true as a side effect of re-issuing the
/// stimulus `attempt` performs. For example, a filesystem write issued
/// before an inotify watch is live produces no event at all, not a late
/// one: no amount of polling can recover it, only re-issuing the write
/// after the watch goes live can. Every attempt gets its own `retry_every`
/// window to succeed before the next one is issued.
///
/// When `attempt` is a filesystem write feeding a debounced watcher (as
/// above), `retry_every` MUST be strictly greater than the watcher's
/// debounce window (`DEBOUNCE_DURATION` in `watcher.rs`) -- `Debouncer`'s
/// `record` is insert-or-update and resets a path's quiet window on every
/// call, so a retry cadence faster than the debounce window would
/// perpetually reset the pending entry and the worker would never drain
/// it. That failure mode spins for the full `timeout` and then fails with
/// a message blaming the watcher for never delivering anything, rather
/// than the retry cadence being too fast -- so pick `retry_every` with
/// this in mind rather than by feel.
fn wait_until_with_retry_on(
    clock: &mut dyn WaitClock,
    mut attempt: impl FnMut(),
    retry_every: Duration,
    timeout: Duration,
    condition: impl Fn() -> bool,
) -> bool {
    // A zero-length window never advances a `VirtualClock` (`sleep` adds
    // `d` to `now`, and `0` is a no-op), so a caller passing `retry_every
    // == Duration::ZERO` with a false condition would spin forever on the
    // virtual clock instead of failing -- a silent hang rather than a
    // panic. `WallClock` doesn't have this failure mode (real time
    // advances regardless), so nothing in this file hits it today; this
    // guards the shared seam for future callers. This is `assert!`, not
    // `debug_assert!`, because the verify pipeline's release-profile test
    // pass builds with `-C debug-assertions=off`: a `debug_assert!` here
    // would be compiled out in exactly that pass, so the failure mode this
    // guards against would degrade from a loud panic to a silent hang
    // burning the whole release-test budget instead of failing fast. See
    // #5709.
    assert!(
        !retry_every.is_zero(),
        "retry_every must be non-zero: a zero window never advances a VirtualClock"
    );
    let deadline = clock.now() + timeout;
    loop {
        attempt();
        let remaining = deadline.saturating_duration_since(clock.now());
        if wait_until_on(clock, remaining.min(retry_every), &condition) {
            return true;
        }
        if clock.now() >= deadline {
            return false;
        }
    }
}

/// See [`wait_until_with_retry_on`] -- this wrapper runs against the real wall clock.
fn wait_until_with_retry(
    attempt: impl FnMut(),
    retry_every: Duration,
    timeout: Duration,
    condition: impl Fn() -> bool,
) -> bool {
    wait_until_with_retry_on(&mut WallClock, attempt, retry_every, timeout, condition)
}

/// `entry` and `imports` as the files of one design.
fn design_files(entry: &str, imports: &[&str]) -> WatchedFiles {
    WatchedFiles {
        entry: PathBuf::from(entry),
        imports: imports.iter().map(PathBuf::from).collect(),
    }
}

/// Try to create a FileWatcher, returning None if OS resources (e.g. inotify
/// instances) are exhausted. Tests should skip rather than fail in that case.
///
/// A caller that silently `return`s on `None` passes vacuously in an
/// environment where that exhaustion is genuine and sustained.
/// `watcher_construct_and_drop_in_a_loop_never_hangs` guards against that as a
/// suite-wide canary: it fails loudly, rather than skipping, if EVERY one of
/// 20 quick attempts fails.
fn try_watcher<F>(files: &WatchedFiles, callback: F) -> Option<FileWatcher>
where
    F: Fn(FileEvent) + Send + 'static,
{
    match FileWatcher::new(files, callback) {
        Ok(w) => Some(w),
        Err(e) if is_watch_resource_exhaustion(&e) => {
            eprintln!("SKIP: inotify resources exhausted: {e}");
            None
        }
        Err(e) => panic!("unexpected watcher error: {e}"),
    }
}

/// Registration barrier for a directory watch: repeatedly (re)writes a
/// sibling `probe.ri` file inside `dir` until `probe_seen` reports true,
/// positively confirming the directory watch is live before the caller
/// issues a write it can't afford to lose. See `wait_until_with_retry`'s doc
/// comment for why re-issuing -- not just polling harder -- is required: a
/// write issued before the watch is live produces no inotify event at all,
/// not a late one.
///
/// The caller must construct its `FileWatcher` BEFORE calling this, with
/// `probe.ri` among the files it follows (the watcher drops the `Changed`
/// events of any other) and with a callback that sets `probe_seen` on a `Changed` event whose path ends with
/// `"probe.ri"`, returning early so probe content never reaches the caller's
/// own checks.
///
/// `retry_every` is fixed at 150ms, which exceeds the production debounce
/// window (`DEBOUNCE_DURATION` in `watcher.rs`, 100ms) so each retry gets its
/// own trailing-edge quiet window instead of perpetually resetting one pending
/// entry -- see `wait_until_with_retry`'s doc comment.
fn wait_for_watch_registration(dir: &std::path::Path, probe_seen: &Arc<AtomicBool>) -> bool {
    let probe_file = dir.join("probe.ri");
    let mut probe_attempt = 0u32;
    wait_until_with_retry(
        || {
            probe_attempt += 1;
            std::fs::write(
                &probe_file,
                format!("structure Probe {{ param n = {probe_attempt} }}"),
            )
            .unwrap();
        },
        Duration::from_millis(150),
        Duration::from_secs(10),
        || probe_seen.load(Ordering::SeqCst),
    )
}

// --- Debouncer unit tests (deterministic, clock-injected, no filesystem/threads) ---
//
// These pin the trailing-edge + per-path coalescing contract that
// `Debouncer` implements, using synthetic `Instant`s so the assertions are
// exact and never depend on wall-clock scheduling.

#[test]
fn debouncer_lone_record_becomes_ready_only_after_the_window_elapses() {
    let t0 = Instant::now();
    let path = PathBuf::from("a.ri");
    let mut deb = Debouncer::new(Duration::from_millis(100));

    deb.record(path.clone(), ChangeKind::Changed, t0);

    // Not yet ready: only 50ms of quiet has elapsed.
    assert_eq!(deb.drain_ready(t0 + Duration::from_millis(50)), vec![]);

    // Ready: 150ms of quiet has elapsed (>= the 100ms window).
    assert_eq!(
        deb.drain_ready(t0 + Duration::from_millis(150)),
        vec![(path.clone(), ChangeKind::Changed)]
    );

    // Draining removes the entry -- a second drain finds nothing pending.
    assert_eq!(deb.drain_ready(t0 + Duration::from_millis(500)), vec![]);
}

#[test]
fn debouncer_second_record_resets_the_quiet_window() {
    let t0 = Instant::now();
    let path = PathBuf::from("a.ri");
    let mut deb = Debouncer::new(Duration::from_millis(100));

    deb.record(path.clone(), ChangeKind::Changed, t0);
    deb.record(
        path.clone(),
        ChangeKind::Changed,
        t0 + Duration::from_millis(50),
    );

    // Only 70ms since the LATEST event (120 - 50) -- still not ready, even
    // though 120ms have elapsed since the FIRST event.
    assert_eq!(deb.drain_ready(t0 + Duration::from_millis(120)), vec![]);

    // 110ms since the latest event (160 - 50) -- now ready.
    assert_eq!(
        deb.drain_ready(t0 + Duration::from_millis(160)),
        vec![(path.clone(), ChangeKind::Changed)]
    );
}

#[test]
fn debouncer_coalesces_rapid_records_to_one_emission_with_the_latest_kind() {
    let t0 = Instant::now();
    let path = PathBuf::from("a.ri");
    let mut deb = Debouncer::new(Duration::from_millis(100));

    deb.record(path.clone(), ChangeKind::Changed, t0);
    deb.record(
        path.clone(),
        ChangeKind::Changed,
        t0 + Duration::from_millis(10),
    );
    deb.record(
        path.clone(),
        ChangeKind::Changed,
        t0 + Duration::from_millis(20),
    );
    deb.record(
        path.clone(),
        ChangeKind::Removed,
        t0 + Duration::from_millis(30),
    );

    let ready = deb.drain_ready(t0 + Duration::from_millis(200));
    assert_eq!(
        ready,
        vec![(path, ChangeKind::Removed)],
        "rapid same-path records should coalesce into a single emission carrying the latest kind"
    );
}

#[test]
fn debouncer_next_wait_reports_remaining_time_or_none_when_empty() {
    let t0 = Instant::now();
    let path = PathBuf::from("a.ri");
    let mut deb = Debouncer::new(Duration::from_millis(100));

    assert_eq!(
        deb.next_wait(t0),
        None,
        "empty debouncer has nothing to wait for"
    );

    deb.record(path.clone(), ChangeKind::Changed, t0);
    assert_eq!(deb.next_wait(t0), Some(Duration::from_millis(100)));
    assert_eq!(
        deb.next_wait(t0 + Duration::from_millis(40)),
        Some(Duration::from_millis(60))
    );

    // Draining clears pending state, so next_wait goes back to None.
    deb.drain_ready(t0 + Duration::from_millis(150));
    assert_eq!(deb.next_wait(t0 + Duration::from_millis(150)), None);
}

#[test]
fn debouncer_paths_are_coalesced_and_drained_independently() {
    let t0 = Instant::now();
    let a = PathBuf::from("a.ri");
    let b = PathBuf::from("b.ri");
    let mut deb = Debouncer::new(Duration::from_millis(100));

    // `a`'s quiet window starts at t0. `b`'s starts later and is reset
    // again at t0+60ms, so it stays pending well after `a` is due alone.
    deb.record(a.clone(), ChangeKind::Changed, t0);
    deb.record(
        b.clone(),
        ChangeKind::Changed,
        t0 + Duration::from_millis(30),
    );
    deb.record(
        b.clone(),
        ChangeKind::Removed,
        t0 + Duration::from_millis(60),
    );

    // At t0+110ms, `a`'s window (started at t0) has elapsed (110 >= 100),
    // but `b`'s window (last reset at t0+60ms) has only seen 50ms of quiet
    // -- so only `a` drains, and `b`'s pending entry is untouched.
    assert_eq!(
        deb.drain_ready(t0 + Duration::from_millis(110)),
        vec![(a.clone(), ChangeKind::Changed)],
        "only the path whose OWN window has elapsed should drain; a \
         different pending path's window is tracked independently"
    );
    assert_eq!(
        deb.next_wait(t0 + Duration::from_millis(110)),
        Some(Duration::from_millis(50)),
        "b is due at t0+160ms (last_seen 60ms + 100ms window); 50ms remain at t0+110ms"
    );

    // At t0+160ms, `b`'s window has elapsed too and it drains independently
    // of `a` (already drained 50ms earlier), carrying its LATEST kind
    // (Removed) from the second record at t0+60ms.
    assert_eq!(
        deb.drain_ready(t0 + Duration::from_millis(160)),
        vec![(b.clone(), ChangeKind::Removed)]
    );
    assert_eq!(deb.next_wait(t0 + Duration::from_millis(160)), None);
}

/// Pins how `Debouncer` treats a record stamped after `now`: never ready, and
/// `next_wait` reports the whole window rather than zero, because
/// `Instant::duration_since` saturates to zero for a later argument. A change
/// that broke the saturation (`checked_duration_since`, reordered comparison
/// operands, signed deltas) goes red here.
#[test]
fn debouncer_a_record_stamped_after_now_is_never_ready_and_reports_a_full_window() {
    let t0 = Instant::now();
    let path = PathBuf::from("frozen.ri");
    let mut deb = Debouncer::new(Duration::from_millis(100));

    // Stamped an hour into the future relative to every `now` queried below.
    deb.record(
        path.clone(),
        ChangeKind::Changed,
        t0 + Duration::from_secs(3600),
    );

    // Never ready -- not at the stamp's own reference point, not once a full
    // window has elapsed, not once 600x the window has elapsed.
    assert_eq!(
        deb.drain_ready(t0),
        vec![],
        "an entry stamped in the future is not ready at t0"
    );
    assert_eq!(
        deb.drain_ready(t0 + Duration::from_millis(100)),
        vec![],
        "a full debounce window of real time does not make a future-stamped entry ready"
    );
    assert_eq!(
        deb.drain_ready(t0 + Duration::from_secs(600)),
        vec![],
        "no amount of elapsed time makes a future-stamped entry ready: \
         `duration_since` saturates to zero, so `>= window` is unreachable"
    );

    // And the worker's park budget stays a FULL window rather than
    // collapsing to zero, so such an entry costs the worker no spin.
    assert_eq!(
        deb.next_wait(t0),
        Some(Duration::from_millis(100)),
        "next_wait saturates the same way and reports the whole window"
    );
}

// Assertions over these helpers must be MONOTONE UNDER DESCHEDULING.
// A saturated host can deschedule this thread for an entire timeout
// budget, so: lower bounds on `start.elapsed()` and `>=`-style
// "at least once" counts are safe (they only grow under load), while
// upper bounds on elapsed and "more than N attempts" claims invert
// and become flakes. Sharp count/promptness claims belong on the
// `VirtualClock` tests below, which have no wall-clock dependency
// at all. See #5709.
//
// ---------------------------------------------------------------------
// REAL-CLOCK LEDGER for this file. EXTENDS the invariant above; does not
// restate it.
//
// The watcher behaviour tests run on an injected clock and event source
// (`ManualClock`, `scripted_watcher`) since #9285; earlier rounds #5143,
// #5422, #5709, #6438 and #6462 fixed real-clock flakes in this file, each
// one only after it had blocked a merge. This ledger enumerates the
// real-clock sites that remain, including -- especially -- the ones judged
// safe, with the reason, and names them by test function so it survives
// line drift. Every cited name is kept on ONE physical line for that reason:
// a name wrapped across a comment break is invisible to `grep <test_name>`,
// which is the only mechanism by which a rename or deletion can surface a
// stale row here at all. If a name no longer fits the prose, reflow the PROSE.
//
// READ THIS AS A SNAPSHOT, NOT AS A CHECKED INVARIANT. It was accurate
// when written (#9285) and nothing verifies it since; the enforced half
// is the guard named at the bottom of this block. Where the two ever
// disagree, the guard is right. Deliberately count-free: a ledger that
// says "the six barriered polls" is wrong the first time a test is added
// or renamed, and a stale ledger that sounds precise is worse than none,
// because the next maintainer trusts it instead of re-deriving. If you
// add a real-clock site, add its row -- and if a row here no longer
// matches the code, fix the row rather than trusting it.
//
// JUDGED SAFE, and why:
//   * The positive `wait_for` / `wait_until` budgets over scripted
//     deliveries, in every test built on `scripted_watcher` and in
//     `drop_once_delivered`. The worker parks with a real `wait_timeout` of
//     at most one debounce window, so it sees a `ManualClock::advance` within
//     about one window of real time; a generous budget over a hard POSITIVE
//     assert is slack, not a claim, and descheduling only delays a delivery
//     the budget then still waits for.
//   * The `wait_until` budgets of the clock-reading barriers, in
//     `wait_until_parked` and in
//     watcher_does_not_deliver_a_change_before_its_quiet_window_elapses.
//     Also a generous budget over a hard POSITIVE assert: the worker reads
//     its clock at the top of every pass, at once after a delivery and
//     within about one window while anything is pending, so every reading
//     waited for is already due. They wait for an event, not for time to
//     pass, so what those tests catch does not depend on how long the host
//     takes to schedule the worker.
//   * The registration barrier `wait_for_watch_registration` (its retry
//     cadence and budget, reached through `live_watcher`) and the positive
//     polls behind it in watcher_detects_ri_file_modification,
//     watcher_detects_ri_file_removal and
//     watcher_detects_ri_file_moved_away, the tests on the real notify
//     backend. This IS the shape #5143 blessed: a condition-poll standing
//     behind a positively confirmed live watch, so the budget is slack
//     rather than a claim. The cadence exceeding DEBOUNCE_DURATION is
//     deliberate -- see that helper's doc.
//   * `wait_until_on`'s poll interval (clamped to `remaining`), driven
//     through the `WaitClock` seam.
//   * The LOWER bounds on `start.elapsed()` in
//     wait_for_returns_false_after_timeout_when_never_satisfied and
//     wait_until_with_retry_returns_false_after_the_timeout_when_never_satisfied.
//     Monotone under descheduling, i.e. the safe direction, by the invariant
//     above -- and load-bearing in the other: they are what proves
//     `WallClock::sleep` really blocks.
//   * The budget over an in-process producer thread in
//     wait_for_detects_value_set_by_another_thread: two orders of
//     magnitude of margin, no filesystem and no inotify involved.
//   * The debouncer_* / VirtualClock tests and `ManualClock::new`.
//     `Instant::now()` there is only a seed for synthetic arithmetic; no
//     real time is consumed and none is asserted on.
//   * watcher_construct_and_drop_in_a_loop_never_hangs and the repoint
//     tests -- no timing construct of any kind.
//
// MACHINE-CHECKED HALF -- the part that does NOT rot, and the reason
// this prose can stay a snapshot. Two mechanical rules are enforced over
// every .rs file in this directory by
// tests/infra/test_no_new_wallclock_rust_deadlines.sh: a real-clock
// deadline built by hand off `Instant::now()`, and an UPPER bound
// compared against a `Duration` (lower bounds are monotone-safe and are
// not matched). The canonical statement of the rules, of the same-line
// escape comment, of the shapes a lexical guard cannot see (an upper
// bound against a named constant, and a construct hand-wrapped across
// lines), and of the three sanctioned fixes to try before reaching for
// an escape is tests/infra/wallclock_rust_guard_lib.sh, the engine that
// script sources. Do not restate them here -- read them there, so there
// is one copy to keep true.
//
// This file carries NO escape: the last one in tree, `far_future_stamp()`,
// was removed by #9285. Adding one is a deliberate, reviewable act rather
// than pre-existing noise.
// ---------------------------------------------------------------------

// The upper-bound half of the test below -- `start.elapsed()` compared
// against a one-second `Duration`, asserted under the name
// `..._returns_true_promptly_...` -- was removed here (#6438).
// It was the last live contradiction of the invariant stated directly above:
// an upper bound on elapsed time is starvation-invertible, so a host that
// deschedules this thread for a second fails a `wait_for` that did exactly
// the right thing. Same shape as the
// `wait_until_with_retry_returns_true_without_waiting_when_already_satisfied`
// tombstone further down.
//
// The PROMPTNESS claim is not lost, and is not even weakened: it is already
// pinned exactly, and deterministically, by
// `wait_until_on_does_not_advance_the_clock_when_the_condition_already_holds`
// below, which asserts `clock.now() == t0` on a `VirtualClock`. "The clock
// did not advance AT ALL" is strictly stronger than "under a second of real
// time elapsed", and it has no wall-clock dependency whatsoever. `wait_for`
// reaches that same already-holds fast path via `wait_until` -> `wait_until_on`,
// so the behaviour under test here is the behaviour pinned there.
//
// What remains below is this test's real content: that the ARRIVAL claim
// holds -- a predicate already satisfied is observed on the first check --
// which is monotone under descheduling and therefore safe. The name lost
// "promptly" to match.
#[test]
fn wait_for_returns_true_when_the_condition_is_already_satisfied() {
    let recorded: Arc<Mutex<Vec<u32>>> = Arc::new(Mutex::new(vec![42]));
    let found = wait_for(&recorded, Duration::from_secs(10), |v: &[u32]| {
        v.contains(&42)
    });
    assert!(found, "predicate should be satisfied on the first check");
}

#[test]
fn wait_for_detects_value_set_by_another_thread() {
    // Dedicated inotify-free coverage of wait_for's cross-thread poll path:
    // this must keep passing even on hosts where every watcher test below
    // skips (e.g. "OS file watch limit reached"), since that skip would
    // otherwise remove all exercise of a producer thread pushing into the
    // same kind of recorder wait_for polls.
    let recorded: Arc<Mutex<Vec<u32>>> = Arc::new(Mutex::new(vec![]));
    let producer_recorded = recorded.clone();

    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        producer_recorded.lock().unwrap().push(7);
    });

    let found = wait_for(&recorded, Duration::from_secs(5), |v: &[u32]| {
        v.contains(&7)
    });

    assert!(
        found,
        "should observe the value pushed by the producer thread"
    );
}

#[test]
fn wait_for_returns_false_after_timeout_when_never_satisfied() {
    let recorded: Arc<Mutex<Vec<u32>>> = Arc::new(Mutex::new(vec![]));
    let start = Instant::now();
    let found = wait_for(&recorded, Duration::from_millis(150), |v: &[u32]| {
        v.contains(&99)
    });
    assert!(!found, "predicate is never satisfied, should time out");
    assert!(
        start.elapsed() >= Duration::from_millis(150),
        "should wait out the full timeout, took {:?}",
        start.elapsed()
    );
}

// `wait_until_with_retry_returns_true_without_waiting_when_already_satisfied`
// (a real-clock "found + elapsed < 200ms" test) was removed here: its
// upper-bound-on-elapsed claim was starvation-invertible like the count
// assertion above, and once widened to a non-discriminating 5s bound its
// two remaining claims were each already covered elsewhere -- `found` is
// proven deterministically by
// `wait_until_with_retry_does_not_sleep_when_the_condition_already_holds_on_a_virtual_clock`
// below (which also proves the sharp "never sleeps" form no wall-clock
// bound can), and that the real wrapper is actually wired to `WallClock`
// is proven by `..._returns_false_after_the_timeout_when_never_satisfied`
// just below (`elapsed >= 200ms` only holds if `WallClock::sleep` really
// blocks). See #5709.

#[test]
fn wait_until_with_retry_returns_false_after_the_timeout_when_never_satisfied() {
    let counter = Rc::new(Cell::new(0u32));
    let attempt_counter = counter.clone();

    let start = Instant::now();
    let found = wait_until_with_retry(
        move || attempt_counter.set(attempt_counter.get() + 1),
        Duration::from_millis(20),
        Duration::from_millis(200),
        || false,
    );

    assert!(!found, "condition is never satisfied, should time out");
    assert!(
        start.elapsed() >= Duration::from_millis(200),
        "should wait out the full timeout, took {:?}",
        start.elapsed()
    );
    // `>= 1`, not `> 1`: a thread descheduled for the whole 200ms budget
    // between the first `attempt()` and the deadline check legitimately
    // issues exactly one attempt, so a "more than once" claim here is
    // starvation-invertible (this was the reported flake). The exact
    // "reissued more than once" claim -- deterministically 10 attempts --
    // now lives on the virtual clock in
    // `wait_until_with_retry_reissues_the_attempt_for_every_window_until_the_deadline_on_a_virtual_clock`
    // below. `>= 1` is starvation-proof by construction: `attempt()` is
    // called unconditionally before the loop ever computes `remaining` or
    // checks the deadline. See #5709.
    assert!(
        counter.get() >= 1,
        "attempt should be issued unconditionally at least once, even when \
         the condition never holds, got {}",
        counter.get()
    );
}

#[test]
fn wait_until_with_retry_reissues_the_attempt_for_every_window_until_the_deadline_on_a_virtual_clock()
 {
    // Deterministic replacement for the flaky assertion above: on a virtual
    // clock the attempt count is a pure function of the loop's arithmetic
    // (200ms budget / 20ms windows = 10), not of host scheduling, so this
    // makes the same ">1" claim without ever being at the mercy of the
    // scheduler. See #5709.
    let t0 = Instant::now();
    let mut clock = VirtualClock::new(t0);
    let counter = Rc::new(Cell::new(0u32));
    let attempt_counter = counter.clone();

    let found = wait_until_with_retry_on(
        &mut clock,
        move || attempt_counter.set(attempt_counter.get() + 1),
        Duration::from_millis(20),
        Duration::from_millis(200),
        || false,
    );

    assert!(!found, "condition is never satisfied, should time out");
    assert_eq!(
        counter.get(),
        10,
        "attempt should have been reissued for every window until the \
         deadline (200ms budget / 20ms windows = 10 attempts), got {}",
        counter.get()
    );
    assert_eq!(
        clock.now() - t0,
        Duration::from_millis(200),
        "the virtual clock should advance by exactly the timeout budget, \
         neither short nor overshot, got {:?}",
        clock.now() - t0
    );
}

#[test]
fn wait_until_with_retry_on_clamps_its_final_window_to_remaining_on_a_non_multiple_timeout() {
    // The 200ms/20ms case above (and the 2s/20ms case below) can't
    // distinguish the retry loop's OWN `remaining.min(retry_every)` clamp
    // from a regression that used a bare `retry_every`, because both land
    // on the same total either way when the timeout is an exact multiple
    // of retry_every -- this is the retry loop's own clamp, one layer
    // above the (separately covered) clamp inside `wait_until_on` itself.
    // A non-multiple budget can distinguish them: unclamped, a third 20ms
    // window would overshoot 50ms to 60ms; clamped, it's cut to 10ms and
    // the call lands on exactly 50ms (windows of 20 + 20 + 10). See #5709.
    let t0 = Instant::now();
    let mut clock = VirtualClock::new(t0);
    let counter = Rc::new(Cell::new(0u32));
    let attempt_counter = counter.clone();

    let found = wait_until_with_retry_on(
        &mut clock,
        move || attempt_counter.set(attempt_counter.get() + 1),
        Duration::from_millis(20),
        Duration::from_millis(50),
        || false,
    );

    assert!(!found, "condition is never satisfied, should time out");
    assert_eq!(
        counter.get(),
        3,
        "three windows (20 + 20 + 10ms) should fit in a 50ms budget, got {} attempts",
        counter.get()
    );
    assert_eq!(
        clock.now() - t0,
        Duration::from_millis(50),
        "the final window should be clamped to the remaining budget rather \
         than overshooting to 60ms, got {:?}",
        clock.now() - t0
    );
}

#[test]
fn wait_until_with_retry_stops_reissuing_once_the_condition_holds_on_a_virtual_clock() {
    // Deterministic replacement for the former (now-deleted) wall-clock test
    // `wait_until_with_retry_reissues_the_attempt_until_the_condition_holds`.
    // Preserved rationale: `attempt` only flips the shared counter;
    // `condition` reads the SAME counter and is satisfied once it reaches 3.
    // If `wait_until_with_retry` only invoked `attempt` once (like a plain
    // poll), the condition would never hold and this would time out.
    // Reissuing it is exactly the property the de-flake depends on: a
    // stimulus (e.g. a write) lost to a not-yet-live watcher must be
    // re-issued, not just waited on.
    //
    // On the virtual clock, the condition is re-checked at the head of each
    // poll window, so the 3rd attempt short-circuits before any further
    // sleep -- the count is deterministically exactly 3 rather than merely
    // "eventually >= 3" within a wall-clock budget. See #5709.
    let t0 = Instant::now();
    let mut clock = VirtualClock::new(t0);
    let counter = Rc::new(Cell::new(0u32));
    let attempt_counter = counter.clone();
    let condition_counter = counter.clone();

    let found = wait_until_with_retry_on(
        &mut clock,
        move || attempt_counter.set(attempt_counter.get() + 1),
        Duration::from_millis(20),
        Duration::from_secs(2),
        move || condition_counter.get() >= 3,
    );

    assert!(
        found,
        "condition should be satisfied once attempt has been reissued enough times"
    );
    assert_eq!(
        counter.get(),
        3,
        "attempt should be reissued exactly until the condition first holds, got {} invocations",
        counter.get()
    );
}

#[test]
fn wait_until_with_retry_attempts_exactly_once_when_the_condition_already_holds_on_a_virtual_clock()
 {
    // This test's subject is the attempt count, not the clock: "the clock
    // never advances when the condition already holds" is pinned once, at
    // the layer that actually implements it, by
    // `wait_until_on_does_not_advance_the_clock_when_the_condition_already_holds`
    // below -- duplicating that assertion here added scaffolding without a
    // distinct failure mode. What IS unique to the retry wrapper is that it
    // calls `attempt` exactly once (not zero, not more) before the first,
    // immediately-successful poll window. See #5709.
    let t0 = Instant::now();
    let mut clock = VirtualClock::new(t0);
    let counter = Rc::new(Cell::new(0u32));
    let attempt_counter = counter.clone();

    let found = wait_until_with_retry_on(
        &mut clock,
        move || attempt_counter.set(attempt_counter.get() + 1),
        Duration::from_millis(150),
        Duration::from_secs(10),
        || true,
    );

    assert!(found, "already-satisfied condition should return true");
    assert_eq!(
        counter.get(),
        1,
        "already-satisfied condition should still attempt exactly once, got {}",
        counter.get()
    );
}

#[test]
#[should_panic(expected = "retry_every must be non-zero")]
fn wait_until_with_retry_on_panics_when_retry_every_is_zero() {
    // The guard in `wait_until_with_retry_on` is an `assert!`, not a
    // `debug_assert!`, precisely so this stays a loud, profile-independent
    // panic instead of degrading to a hang that only reproduces in debug
    // builds -- see the comment on the guard itself. See #5709.
    wait_until_with_retry_on(
        &mut VirtualClock::new(Instant::now()),
        || {},
        Duration::ZERO,
        Duration::from_millis(200),
        || false,
    );
}

#[test]
fn wait_until_on_clamps_the_final_sleep_to_remaining_on_a_virtual_clock() {
    // The doc comment above `wait_until_on` claims the 20ms poll interval
    // is clamped to whatever time remains before `deadline`, so the final
    // sleep of a call never overshoots `timeout` by a full interval. A
    // budget that's an exact multiple of the poll interval -- like the
    // 200ms/20ms cases above -- can't distinguish clamped from unclamped
    // behaviour, since both land on exactly 200ms. A non-multiple budget
    // can: unclamped, the third 20ms window would overshoot 50ms to 60ms;
    // clamped, that window is cut short and it lands on exactly 50ms. See
    // #5709.
    let t0 = Instant::now();
    let mut clock = VirtualClock::new(t0);

    let found = wait_until_on(&mut clock, Duration::from_millis(50), || false);

    assert!(!found, "condition is never satisfied, should time out");
    assert_eq!(
        clock.now() - t0,
        Duration::from_millis(50),
        "the final poll window should be clamped to the remaining budget \
         rather than the full 20ms interval, got {:?}",
        clock.now() - t0
    );
}

#[test]
fn wait_until_on_does_not_advance_the_clock_when_the_condition_already_holds() {
    // Companion to the clamping test above, pinned at the same layer:
    // proves `wait_until_on` itself checks `condition` before ever
    // sleeping, directly rather than through the `wait_until_with_retry_on`
    // wrapper. This is the ONLY place that claim is pinned -- the
    // retry-layer test
    // (`wait_until_with_retry_attempts_exactly_once_when_the_condition_already_holds_on_a_virtual_clock`)
    // asserts only its own attempt count now, since duplicating this clock
    // assertion there added no distinct failure mode. See #5709.
    let t0 = Instant::now();
    let mut clock = VirtualClock::new(t0);

    let found = wait_until_on(&mut clock, Duration::from_secs(10), || true);

    assert!(found, "already-satisfied condition should return true");
    assert_eq!(
        clock.now(),
        t0,
        "already-satisfied condition should not advance the clock at all, i.e. never sleep"
    );
}

// --- Scripted-source harness: FileWatcher driven with no filesystem and no real clock ---
//
// `FileWatcher::with_source` takes the event producer and the clock as
// arguments. These tests hand it a starter that simply passes the
// `EventSink` back, and a `ManualClock` that moves only when the test
// advances it, so every delivery below is caused by an event and an advance
// the test itself chose.

/// The debounce window `watcher.rs` measures quiet time against.
const DEBOUNCE: Duration = Duration::from_millis(100);

/// A `Clock` that stands still until the test advances it. Seeded once from
/// the real clock; every later reading is that seed plus what `advance` added.
///
/// It also counts its readings, so a test can wait for the watcher to read it.
/// The worker reads the clock at the top of every pass while holding the
/// debouncer lock, which `EventSink::observe` and `Drop` also take, so a
/// reading marks a point in the worker's loop.
#[derive(Clone)]
struct ManualClock(Arc<Mutex<ManualClockState>>);

struct ManualClockState {
    now: Instant,
    reads: usize,
}

impl ManualClock {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(ManualClockState {
            now: Instant::now(),
            reads: 0,
        })))
    }

    fn advance(&self, by: Duration) {
        self.0.lock().unwrap().now += by;
    }

    /// How many times the clock has been read so far.
    fn reads(&self) -> usize {
        self.0.lock().unwrap().reads
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Instant {
        let mut state = self.0.lock().unwrap();
        state.reads += 1;
        state.now
    }
}

/// An event source that reports nothing by itself and keeps the directories it
/// watches as the notify backend does: watching one a second time changes
/// nothing, and unwatching one it does not watch is an error.
#[derive(Clone, Default)]
struct ScriptedSource(Arc<Mutex<BTreeSet<PathBuf>>>);

impl ScriptedSource {
    /// The directories watched now, sorted.
    fn watched(&self) -> Vec<PathBuf> {
        self.0.lock().unwrap().iter().cloned().collect()
    }

    /// Remove the empty directory `dir` from disk. The kernel drops its watch
    /// with it, and nobody is told.
    fn remove_dir(&self, dir: &Path) {
        std::fs::remove_dir(dir).expect("remove a watched directory");
        self.0.lock().unwrap().remove(dir);
    }
}

impl EventSource for ScriptedSource {
    fn watch(&mut self, dir: &Path) -> Result<(), String> {
        self.0.lock().unwrap().insert(dir.to_path_buf());
        Ok(())
    }

    fn unwatch(&mut self, dir: &Path) -> Result<(), String> {
        let was_watched = self.0.lock().unwrap().remove(dir);
        was_watched
            .then_some(())
            .ok_or_else(|| format!("{} is not watched", dir.display()))
    }
}

/// A watcher whose only event source is the returned `EventSink`, timed by
/// `clock`. It follows `files`, or reports every `.ri` file when they are `None`.
fn scripted_watcher(
    files: Option<&WatchedFiles>,
    clock: &ManualClock,
    callback: impl Fn(FileEvent) + Send + 'static,
) -> (FileWatcher, EventSink) {
    let mut handed = None;
    let mut watcher = FileWatcher::with_source(
        |sink| {
            handed = Some(sink);
            Ok(ScriptedSource::default())
        },
        clock.clone(),
        callback,
    )
    .expect("a scripted source cannot fail to start");
    if let Some(files) = files {
        watcher
            .follow(files)
            .expect("a scripted source watches any directory");
    }
    let sink = handed.expect("with_source hands the sink to the source starter");
    (watcher, sink)
}

/// A content write to `path`, as the notify backend reports one.
fn modified(path: &str) -> Event {
    Event::new(EventKind::Modify(ModifyKind::Data(DataChange::Content))).add_path(path.into())
}

/// A file creation, as the notify backend reports one.
fn created(path: &str) -> Event {
    Event::new(EventKind::Create(CreateKind::File)).add_path(path.into())
}

/// A file removal, as the notify backend reports one.
fn removed(path: &str) -> Event {
    Event::new(EventKind::Remove(RemoveKind::File)).add_path(path.into())
}

/// One of the events the notify backend reports a rename with, naming `paths`.
fn renamed(mode: RenameMode, paths: &[&str]) -> Event {
    paths.iter().fold(
        Event::new(EventKind::Modify(ModifyKind::Name(mode))),
        |event, path| event.add_path(path.into()),
    )
}

/// A read, which the notify backend reports but the watcher ignores.
fn accessed(path: &str) -> Event {
    Event::new(EventKind::Access(AccessKind::Read)).add_path(path.into())
}

/// A recorder of every `Changed` path the watcher delivers.
fn changed_paths_recorder() -> (
    Arc<Mutex<Vec<PathBuf>>>,
    impl Fn(FileEvent) + Send + 'static,
) {
    let received: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(vec![]));
    let pushed = received.clone();
    let callback = move |event| {
        if let FileEvent::Changed(path) = event {
            pushed.lock().unwrap().push(path);
        }
    };
    (received, callback)
}

/// A recorder of every event the watcher delivers, in delivery order.
fn events_recorder() -> (
    Arc<Mutex<Vec<FileEvent>>>,
    impl Fn(FileEvent) + Send + 'static,
) {
    let received: Arc<Mutex<Vec<FileEvent>>> = Arc::new(Mutex::new(vec![]));
    let pushed = received.clone();
    let callback = move |event: FileEvent| pushed.lock().unwrap().push(event);
    (received, callback)
}

/// The path `event` reports a change to.
fn path_of(event: &FileEvent) -> &Path {
    match event {
        FileEvent::Changed(path) | FileEvent::Removed(path) => path,
    }
}

/// Whether `events` holds a delivery of `path`, of either kind.
fn has_delivery_of(events: &[FileEvent], path: &str) -> bool {
    events.iter().any(|event| path_of(event) == Path::new(path))
}

/// Wait until `events` holds a delivery of the control `path`, then drop
/// `watcher`, so `events` can be checked for what is ABSENT.
///
/// After this returns, every change observed before the control has been
/// delivered or discarded for good: `Drop` joins the worker only once it has
/// finished the batch holding the control, and a change observed earlier was
/// stamped no later, so it was ready no later and fell in that batch or an
/// earlier one.
fn drop_once_delivered(watcher: FileWatcher, events: &Arc<Mutex<Vec<FileEvent>>>, path: &str) {
    let arrived = wait_for(events, Duration::from_secs(10), |events| {
        has_delivery_of(events, path)
    });
    assert!(
        arrived,
        "the control change to {path} was never delivered, so nothing can be \
         concluded about the changes observed before it; got: {:?}",
        *events.lock().unwrap()
    );
    drop(watcher);
}

/// Wrap `callback` so each delivery first notes how many times `clock` had
/// been read by then, for [`wait_until_parked`].
fn noting_reads_at_delivery(
    clock: &ManualClock,
    callback: impl Fn(FileEvent) + Send + 'static,
) -> (Arc<AtomicUsize>, impl Fn(FileEvent) + Send + 'static) {
    let reads_at_delivery = Arc::new(AtomicUsize::new(0));
    let noted = reads_at_delivery.clone();
    let clock = clock.clone();
    let callback = move |event: FileEvent| {
        noted.store(clock.reads(), Ordering::SeqCst);
        callback(event);
    };
    (reads_at_delivery, callback)
}

/// Wait until the worker, after a delivery that left nothing pending, has read
/// the clock again at the top of its loop.
///
/// It holds the debouncer lock from that reading until it waits on its condvar
/// with no timeout, which releases the lock. So an `observe` or a `drop` that
/// follows takes the lock only once the worker is in that wait, and only its
/// notify can wake it.
fn wait_until_parked(clock: &ManualClock, reads_at_delivery: &AtomicUsize) {
    let seen = reads_at_delivery.load(Ordering::SeqCst);
    let returned = wait_until(Duration::from_secs(10), || clock.reads() > seen);
    assert!(
        returned,
        "the worker never read its clock again after its latest delivery, so \
         it never came back to wait for the next change"
    );
}

/// A change is delivered once its quiet window has elapsed on the watcher's
/// clock, and a second one is delivered after the worker has gone back to
/// sleep with nothing pending.
///
/// Phase 2 is what fails if `EventSink::observe` stops waking the worker: with
/// an empty debouncer the worker waits on its condvar with no timeout, so only
/// that wake can bring it back. `wait_until_parked` puts the worker in that
/// wait before the second change is observed.
#[test]
fn watcher_delivers_a_change_once_its_quiet_window_elapses_and_again_after_the_worker_parks() {
    let clock = ManualClock::new();
    let (received, callback) = changed_paths_recorder();
    let (reads_at_delivery, callback) = noting_reads_at_delivery(&clock, callback);
    let (_watcher, sink) = scripted_watcher(None, &clock, callback);

    sink.observe(modified("/scripted/first.ri"));
    clock.advance(DEBOUNCE);
    let first_delivered = wait_for(&received, Duration::from_secs(10), |paths| {
        paths.iter().any(|p| p.ends_with("first.ri"))
    });
    assert!(
        first_delivered,
        "a change whose quiet window has elapsed on the watcher's clock should \
         be delivered; got: {:?}",
        *received.lock().unwrap()
    );

    wait_until_parked(&clock, &reads_at_delivery);
    sink.observe(modified("/scripted/second.ri"));
    clock.advance(DEBOUNCE);
    let second_delivered = wait_for(&received, Duration::from_secs(10), |paths| {
        paths.iter().any(|p| p.ends_with("second.ri"))
    });
    assert!(
        second_delivered,
        "a change observed after the worker went idle was never delivered -- \
         observing an event must wake the worker; got: {:?}",
        *received.lock().unwrap()
    );
}

/// A watcher on the real notify backend over `dir`, recording every event it
/// delivers except the probe's, returned once a probe write has confirmed its
/// watch is live. It follows `test.ri` and the probe. `None` when the host's
/// inotify resources are exhausted.
fn live_watcher(dir: &Path) -> Option<(FileWatcher, Arc<Mutex<Vec<FileEvent>>>)> {
    let (events, record) = events_recorder();
    let probe_seen = Arc::new(AtomicBool::new(false));
    let probe_seen_clone = probe_seen.clone();
    let files = WatchedFiles {
        entry: dir.join("test.ri"),
        imports: vec![dir.join("probe.ri")],
    };
    let watcher = try_watcher(&files, move |event| {
        if matches!(&event, FileEvent::Changed(path) if path.ends_with("probe.ri")) {
            probe_seen_clone.store(true, Ordering::SeqCst);
            return;
        }
        record(event);
    })?;

    let registered = wait_for_watch_registration(dir, &probe_seen);
    assert!(
        registered,
        "the watcher never delivered a probe event, so the directory watch \
         was never confirmed live -- a change made next could have been \
         lost outright and this run could not exercise its detection"
    );
    Some((watcher, events))
}

/// End to end through `FileWatcher::new`'s notify wiring: a real write in a
/// real directory is delivered as `Changed`.
#[test]
fn watcher_detects_ri_file_modification() {
    let dir = tempfile::tempdir().unwrap();
    let ri_file = dir.path().join("test.ri");
    std::fs::write(&ri_file, "structure Bracket {}").unwrap();
    let Some((_watcher, events)) = live_watcher(dir.path()) else {
        return;
    };

    std::fs::write(&ri_file, "structure Bracket { param width = 80mm }").unwrap();

    let found = wait_for(&events, Duration::from_secs(10), |events| {
        events
            .iter()
            .any(|event| matches!(event, FileEvent::Changed(path) if path.ends_with("test.ri")))
    });
    assert!(
        found,
        "the write to test.ri should be delivered as Changed, got: {:?}",
        *events.lock().unwrap()
    );
}

/// End to end through `FileWatcher::new`'s notify wiring: a real deletion in a
/// real directory is delivered as `Removed`. The scripted tests take for
/// granted that the notify backend reports a deletion as a Remove event; this
/// is the test that checks it.
#[test]
fn watcher_detects_ri_file_removal() {
    assert_delivered_as_removed(|ri_file| std::fs::remove_file(ri_file).unwrap());
}

/// As [`watcher_detects_ri_file_removal`], for a file renamed within its
/// directory and for one moved out of every watched directory: the scripted
/// tests take for granted which events the notify backend reports those with.
#[test]
fn watcher_detects_ri_file_moved_away() {
    assert_delivered_as_removed(|ri_file| {
        std::fs::rename(ri_file, ri_file.with_file_name("renamed.ri")).unwrap();
    });

    let elsewhere = tempfile::tempdir().unwrap();
    assert_delivered_as_removed(|ri_file| {
        std::fs::rename(ri_file, elsewhere.path().join("test.ri")).unwrap();
    });
}

/// Assert that a live watcher delivers `Removed` for its `test.ri` once
/// `take_away` has taken that file away.
#[track_caller]
fn assert_delivered_as_removed(take_away: impl FnOnce(&Path)) {
    let dir = tempfile::tempdir().unwrap();
    let ri_file = dir.path().join("test.ri");
    std::fs::write(&ri_file, "structure Bracket {}").unwrap();
    let Some((_watcher, events)) = live_watcher(dir.path()) else {
        return;
    };

    take_away(&ri_file);

    let found = wait_for(&events, Duration::from_secs(10), |events| {
        events
            .iter()
            .any(|event| matches!(event, FileEvent::Removed(path) if path.ends_with("test.ri")))
    });
    assert!(
        found,
        "test.ri is gone, which should be delivered as Removed, got: {:?}",
        *events.lock().unwrap()
    );
}

#[test]
fn watcher_ignores_non_ri_file_changes() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let (watcher, sink) = scripted_watcher(None, &clock, callback);

    sink.observe(modified("/scripted/notes.txt"));
    sink.observe(modified("/scripted/control.ri"));
    clock.advance(DEBOUNCE);
    drop_once_delivered(watcher, &events, "/scripted/control.ri");

    assert_eq!(
        *events.lock().unwrap(),
        vec![FileEvent::Changed(PathBuf::from("/scripted/control.ri"))],
        "a change to a file that is not .ri should never be delivered"
    );
}

#[test]
fn a_change_to_a_ri_file_that_is_not_followed_is_never_delivered() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let files = entry_only(Path::new("/scripted/project.ri"));
    let (watcher, sink) = scripted_watcher(Some(&files), &clock, callback);

    sink.observe(modified("/scripted/other.ri"));
    sink.observe(modified("/scripted/project.ri"));
    clock.advance(DEBOUNCE);
    drop_once_delivered(watcher, &events, "/scripted/project.ri");

    assert_eq!(
        *events.lock().unwrap(),
        vec![FileEvent::Changed(PathBuf::from("/scripted/project.ri"))],
    );
}

#[test]
fn a_followed_import_is_reported_and_a_file_of_the_same_name_elsewhere_is_not() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let files = design_files("/scripted/main.ri", &["/scripted/parts/bolt.ri"]);
    let (watcher, sink) = scripted_watcher(Some(&files), &clock, callback);

    sink.observe(modified("/scripted/bolt.ri"));
    sink.observe(modified("/scripted/parts/bolt.ri"));
    clock.advance(DEBOUNCE);
    drop_once_delivered(watcher, &events, "/scripted/parts/bolt.ri");

    assert_eq!(
        *events.lock().unwrap(),
        vec![FileEvent::Changed(PathBuf::from("/scripted/parts/bolt.ri"))],
    );
}

/// Two files saved together: the reload the first one causes follows the
/// design's files anew while the second one is still in its quiet window.
#[test]
fn following_a_new_set_keeps_a_change_still_pending() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let files = design_files("/scripted/main.ri", &["/scripted/helper.ri"]);
    let (mut watcher, sink) = scripted_watcher(Some(&files), &clock, callback);

    sink.observe(modified("/scripted/helper.ri"));
    watcher
        .follow(&design_files(
            "/scripted/main.ri",
            &["/scripted/helper.ri", "/scripted/bolt.ri"],
        ))
        .expect("follow one more import");
    clock.advance(DEBOUNCE);
    drop_once_delivered(watcher, &events, "/scripted/helper.ri");
}

/// What is followed restricts `Changed` only: an editor tab may show any `.ri`
/// file of a watched directory, and its removal must reach that tab.
#[test]
fn a_removal_is_delivered_for_a_ri_file_that_is_not_followed() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let files = entry_only(Path::new("/scripted/target.ri"));
    let (_watcher, sink) = scripted_watcher(Some(&files), &clock, callback);

    sink.observe(removed("/scripted/scratch.ri"));
    clock.advance(DEBOUNCE);
    let expected = FileEvent::Removed(PathBuf::from("/scripted/scratch.ri"));
    let found = wait_for(&events, Duration::from_secs(10), |events| {
        events.contains(&expected)
    });

    assert!(
        found,
        "the removal of scratch.ri should be delivered even though only \
         target.ri is followed; got: {:?}",
        *events.lock().unwrap()
    );
}

/// The new name is delivered only when it is followed, as any change is, and
/// the old one always, as any removal is.
#[test]
fn a_renamed_file_is_removed_under_its_old_name_and_changed_under_its_new_one() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let files = design_files("/scripted/main.ri", &["/scripted/helper.ri"]);
    let (watcher, sink) = scripted_watcher(Some(&files), &clock, callback);

    for (from, to) in [
        ("/scripted/helper.ri", "/scripted/old.ri"),
        ("/scripted/draft.ri", "/scripted/main.ri"),
    ] {
        sink.observe(renamed(RenameMode::From, &[from]));
        sink.observe(renamed(RenameMode::To, &[to]));
        sink.observe(renamed(RenameMode::Both, &[from, to]));
    }
    clock.advance(DEBOUNCE);
    drop_once_delivered(watcher, &events, "/scripted/main.ri");

    let mut delivered = events.lock().unwrap().clone();
    delivered.sort_by(|x, y| path_of(x).cmp(path_of(y)));
    assert_eq!(
        delivered,
        vec![
            FileEvent::Removed(PathBuf::from("/scripted/draft.ri")),
            FileEvent::Removed(PathBuf::from("/scripted/helper.ri")),
            FileEvent::Changed(PathBuf::from("/scripted/main.ri")),
        ],
    );
}

/// Moved to a directory that is not watched, a file is only ever reported gone.
#[test]
fn a_file_moved_out_of_the_watched_directories_is_removed() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let files = design_files("/scripted/main.ri", &["/scripted/helper.ri"]);
    let (watcher, sink) = scripted_watcher(Some(&files), &clock, callback);

    sink.observe(renamed(RenameMode::From, &["/scripted/helper.ri"]));
    clock.advance(DEBOUNCE);
    drop_once_delivered(watcher, &events, "/scripted/helper.ri");

    assert_eq!(
        *events.lock().unwrap(),
        vec![FileEvent::Removed(PathBuf::from("/scripted/helper.ri"))],
    );
}

/// Some editors save by renaming the file to a backup and writing it anew.
#[test]
fn a_file_renamed_aside_and_written_anew_is_changed() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let files = design_files("/scripted/main.ri", &["/scripted/helper.ri"]);
    let (watcher, sink) = scripted_watcher(Some(&files), &clock, callback);

    let (file, backup) = ("/scripted/helper.ri", "/scripted/helper.ri~");
    sink.observe(renamed(RenameMode::From, &[file]));
    sink.observe(renamed(RenameMode::To, &[backup]));
    sink.observe(renamed(RenameMode::Both, &[file, backup]));
    sink.observe(created(file));
    clock.advance(DEBOUNCE);
    drop_once_delivered(watcher, &events, file);

    assert_eq!(
        *events.lock().unwrap(),
        vec![FileEvent::Changed(PathBuf::from(file))],
    );
}

// ── Task 13162: which directories a followed design's files are watched in ──

/// A watcher over a [`ScriptedSource`] that delivers nothing, and that source.
fn directory_watcher() -> (FileWatcher, ScriptedSource) {
    let source = ScriptedSource::default();
    let watcher =
        FileWatcher::with_source(|_sink| Ok(source.clone()), ManualClock::new(), |_event| {})
            .expect("a scripted source cannot fail to start");
    (watcher, source)
}

#[test]
fn following_watches_each_files_directory_and_lets_go_of_the_ones_no_longer_needed() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let parts = root.join("parts");
    std::fs::create_dir(&parts).unwrap();
    let beside_the_entry = [root.join("helper.ri"), root.join("bracket.ri")];
    let (mut watcher, source) = directory_watcher();

    let mut files = WatchedFiles {
        entry: root.join("main.ri"),
        imports: beside_the_entry.to_vec(),
    };
    files.imports.push(parts.join("bolt.ri"));
    watcher.follow(&files).expect("follow the design");
    assert_eq!(source.watched(), [root.clone(), parts]);

    files.imports.pop();
    watcher.follow(&files).expect("follow without parts/");
    assert_eq!(source.watched(), [root]);
}

#[test]
fn an_import_in_a_directory_that_does_not_exist_is_followed_once_the_directory_appears() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let parts = root.join("parts");
    let files = WatchedFiles {
        entry: root.join("main.ri"),
        imports: vec![parts.join("bolt.ri")],
    };
    let (mut watcher, source) = directory_watcher();

    watcher.follow(&files).expect("the entry can be watched");
    assert_eq!(source.watched(), std::slice::from_ref(&root));

    std::fs::create_dir(&parts).unwrap();
    watcher.follow(&files).expect("follow the same files again");
    assert_eq!(source.watched(), [root, parts]);
}

/// A removed directory takes its watch with it, whether or not the design's
/// files are followed again before it is back.
#[test]
fn a_directory_removed_and_created_again_is_watched_anew() {
    for followed_while_missing in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let parts = root.join("parts");
        std::fs::create_dir(&parts).unwrap();
        let files = WatchedFiles {
            entry: root.join("main.ri"),
            imports: vec![parts.join("bolt.ri")],
        };
        let (mut watcher, source) = directory_watcher();

        watcher.follow(&files).expect("follow the design");
        source.remove_dir(&parts);
        if followed_while_missing {
            watcher.follow(&files).expect("follow without parts/");
        }
        std::fs::create_dir(&parts).unwrap();
        watcher.follow(&files).expect("follow with parts/ back");

        assert_eq!(
            source.watched(),
            [root, parts],
            "followed while parts/ was missing: {followed_while_missing}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_file_is_reported_under_its_real_directory_whether_or_not_it_exists() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let real = root.join("real");
    let linked = root.join("linked");
    std::fs::create_dir(&real).unwrap();
    std::os::unix::fs::symlink(&real, &linked).unwrap();
    std::fs::write(real.join("there.ri"), "").unwrap();

    assert_eq!(
        reported_path(&linked.join("there.ri")),
        real.join("there.ri")
    );
    assert_eq!(
        reported_path(&linked.join("not_yet.ri")),
        real.join("not_yet.ri")
    );
}

#[test]
fn watcher_maps_create_and_modify_to_changed_and_remove_to_removed_and_ignores_other_kinds() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let (watcher, sink) = scripted_watcher(None, &clock, callback);

    sink.observe(accessed("/scripted/d.ri"));
    sink.observe(created("/scripted/a.ri"));
    sink.observe(modified("/scripted/b.ri"));
    sink.observe(removed("/scripted/c.ri"));
    clock.advance(DEBOUNCE);
    drop_once_delivered(watcher, &events, "/scripted/c.ri");

    let mut delivered = events.lock().unwrap().clone();
    delivered.sort_by(|x, y| path_of(x).cmp(path_of(y)));
    assert_eq!(
        delivered,
        vec![
            FileEvent::Changed(PathBuf::from("/scripted/a.ri")),
            FileEvent::Changed(PathBuf::from("/scripted/b.ri")),
            FileEvent::Removed(PathBuf::from("/scripted/c.ri")),
        ],
        "create and modify should be delivered as Changed, remove as Removed, \
         and a read not at all"
    );
}

/// The watcher fires on the trailing edge: a change is held until its quiet
/// window has elapsed. `late.ri` is observed half a window before the clock
/// stops, so it must still be pending when the watcher is dropped, and
/// `watcher_drop_discards_a_pending_event_rather_than_delivering_it` pins that
/// a pending change is then discarded.
///
/// Before the clock moves on, the test waits for the worker to read it once
/// after `late.ri` was observed. The worker drains the debouncer on that
/// reading, with `late.ri` pending and inside its window, so a watcher that
/// delivered early would deliver it then, and `Drop` waits for a delivery in
/// progress to finish. Such a watcher may instead have delivered `late.ri`
/// and gone to sleep before the count was taken, so a delivery of `late.ri`
/// also ends the wait, and the assertion at the end reports it.
#[test]
fn watcher_does_not_deliver_a_change_before_its_quiet_window_elapses() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let (watcher, sink) = scripted_watcher(None, &clock, callback);

    sink.observe(modified("/scripted/control.ri"));
    clock.advance(DEBOUNCE / 2);
    sink.observe(modified("/scripted/late.ri"));
    let reads_after_late = clock.reads();
    let drained_with_late_pending = wait_until(Duration::from_secs(10), || {
        clock.reads() > reads_after_late
            || has_delivery_of(&events.lock().unwrap(), "/scripted/late.ri")
    });
    assert!(
        drained_with_late_pending,
        "the worker never read its clock after late.ri was observed, so this \
         run never gave it the chance to deliver late.ri early"
    );
    clock.advance(DEBOUNCE / 2);
    drop_once_delivered(watcher, &events, "/scripted/control.ri");

    assert_eq!(
        *events.lock().unwrap(),
        vec![FileEvent::Changed(PathBuf::from("/scripted/control.ri"))],
        "late.ri's quiet window had not elapsed, so it should not have been delivered"
    );
}

/// Papercut #11: a non-atomic write (e.g. a truncate, then an append in a
/// separate syscall) reaches the watcher as several events on one path. They
/// coalesce into ONE delivery, fired after the path goes quiet and carrying
/// the latest kind, so the callback reads the file once, in its final state.
#[test]
fn watcher_coalesces_a_burst_on_one_path_into_one_delivery_of_the_latest_kind() {
    let clock = ManualClock::new();
    let (events, callback) = events_recorder();
    let (watcher, sink) = scripted_watcher(None, &clock, callback);

    sink.observe(modified("/scripted/deck.ri"));
    clock.advance(Duration::from_millis(40));
    sink.observe(removed("/scripted/deck.ri"));
    clock.advance(DEBOUNCE);
    drop_once_delivered(watcher, &events, "/scripted/deck.ri");

    assert_eq!(
        *events.lock().unwrap(),
        vec![FileEvent::Removed(PathBuf::from("/scripted/deck.ri"))],
        "a burst of events on one path should be delivered once, as its latest kind"
    );
}

/// A callback that panics must not stop delivery: the worker catches the
/// unwind and keeps draining the debouncer.
#[test]
fn watcher_survives_a_panicking_callback_and_keeps_delivering_later_events() {
    let clock = ManualClock::new();
    let received: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(vec![]));
    let received_clone = received.clone();
    let panicked = Arc::new(AtomicBool::new(false));
    let panicked_clone = panicked.clone();
    let (_watcher, sink) = scripted_watcher(None, &clock, move |event| {
        if let FileEvent::Changed(path) = event {
            if path.ends_with("first.ri") {
                panicked_clone.store(true, Ordering::SeqCst);
                panic!("simulated callback panic on first.ri");
            }
            received_clone.lock().unwrap().push(path);
        }
    });

    sink.observe(modified("/scripted/first.ri"));
    clock.advance(DEBOUNCE);
    assert!(
        wait_until(Duration::from_secs(10), || panicked.load(Ordering::SeqCst)),
        "the callback never received first.ri, so this run did not exercise a panicking callback"
    );

    sink.observe(modified("/scripted/second.ri"));
    clock.advance(DEBOUNCE);
    let found = wait_for(&received, Duration::from_secs(10), |paths| {
        paths.iter().any(|p| p.ends_with("second.ri"))
    });
    assert!(
        found,
        "the watcher should keep delivering after a callback panic; got: {:?}",
        *received.lock().unwrap()
    );
}

/// `Drop` must wake and join a worker that is waiting with nothing pending --
/// the one wait with no timeout, so the only one in which `Drop`'s
/// `notify_all` is load-bearing. Returning at all is the assertion.
///
/// The delivery empties the debouncer, which sends the worker into that
/// untimed wait, and `wait_until_parked` puts it there before the drop.
#[test]
fn watcher_drop_wakes_and_joins_a_worker_parked_indefinitely() {
    let clock = ManualClock::new();
    let (delivered, callback) = changed_paths_recorder();
    let (reads_at_delivery, callback) = noting_reads_at_delivery(&clock, callback);
    let (watcher, sink) = scripted_watcher(None, &clock, callback);

    sink.observe(modified("/scripted/parked.ri"));
    clock.advance(DEBOUNCE);
    let drained = wait_for(&delivered, Duration::from_secs(10), |paths| {
        paths.iter().any(|p| p.ends_with("parked.ri"))
    });
    assert!(
        drained,
        "the change should be delivered, leaving the debouncer empty and the \
         worker heading for an untimed wait; got: {:?}",
        *delivered.lock().unwrap()
    );

    wait_until_parked(&clock, &reads_at_delivery);
    drop(watcher);

    // No upper bound on the time `drop` takes is asserted here: one would
    // invert under load and fail a correct `Drop` (#6438 removed it). A `drop`
    // that never returns is reported and then terminated by nextest's
    // `slow-timeout` / `terminate-after` in .config/nextest.toml. Please do
    // not "restore" the bound.
}

/// A change still inside its quiet window when the watcher is dropped is
/// discarded, not delivered: `Drop` stops the worker without flushing.
///
/// The clock never advances, so the change cannot become ready however long
/// the test runs, and `observe` records it before returning, so it is pending
/// when `drop` runs. Its partner
/// `watcher_delivers_a_change_once_its_quiet_window_elapses_and_again_after_the_worker_parks`
/// shows the same change IS delivered once the clock moves past its window.
///
/// Not caught here: a `Drop` that flushed through `drain_ready(now)` would
/// find nothing ready and pass. That a drain inside the window returns
/// nothing is pinned by
/// `debouncer_lone_record_becomes_ready_only_after_the_window_elapses`.
#[test]
fn watcher_drop_discards_a_pending_event_rather_than_delivering_it() {
    let clock = ManualClock::new();
    let (received, callback) = changed_paths_recorder();
    let (watcher, sink) = scripted_watcher(None, &clock, callback);

    sink.observe(modified("/scripted/abandoned.ri"));
    // `Drop` joins the worker before returning, so a snapshot after it is final.
    drop(watcher);

    let paths = received.lock().unwrap();
    assert!(
        paths.is_empty(),
        "a change still pending when Drop runs should be discarded, not \
         delivered -- got: {:?}",
        *paths
    );
}

/// Constructing and immediately dropping a `FileWatcher` in a loop must
/// always return -- a smoke test that `Drop` never hangs or leaks its
/// worker thread across repeated rapid create/destroy cycles, as happens
/// in the GUI when the user switches files and `repoint_watcher` runs again
/// for another entry.
///
/// `try_watcher` returning `None` mid-loop (OS inotify resources exhausted)
/// is a legitimate environment skip, same as every other test in this
/// file. But if it returns `None` on the very FIRST iteration, bailing out
/// silently would make this test report green while never having run a
/// single create/destroy cycle -- exercising nothing and masking exactly
/// the kind of Drop-hang regression it exists to catch. So completion is
/// tracked explicitly and asserted, rather than trusting a silent early
/// return to mean success.
#[test]
fn watcher_construct_and_drop_in_a_loop_never_hangs() {
    let dir = tempfile::tempdir().unwrap();
    let files = entry_only(&dir.path().join("main.ri"));

    let mut constructed = 0;
    for _ in 0..20 {
        let Some(watcher) = try_watcher(&files, |_event| {}) else {
            break;
        };
        drop(watcher);
        constructed += 1;
    }

    assert!(
        constructed > 0,
        "inotify resources were exhausted before a single create/destroy \
         cycle could run -- this test would otherwise pass vacuously \
         without exercising Drop at all (see the SKIP message above for \
         the underlying try_watcher error)"
    );
}

// ── Task 10940: repoint_watcher swaps which file the slot's watcher reports ──

/// Write an empty `.ri` file named `name` into `dir` and return its canonical path.
fn written_and_canonical(dir: &std::path::Path, name: &str) -> PathBuf {
    let file = dir.join(name);
    std::fs::write(&file, "").unwrap();
    std::fs::canonicalize(&file).unwrap()
}

/// Re-point `slot` at `files`, reporting to `on_event`. Returns false, after a
/// SKIP line, when the host's inotify resources are exhausted.
fn repoint_or_skip(
    slot: &Mutex<Option<FileWatcher>>,
    files: &WatchedFiles,
    on_event: impl Fn(FileEvent) + Send + 'static,
) -> bool {
    match repoint_watcher(slot, files, on_event) {
        Ok(()) => true,
        Err(e) if is_watch_resource_exhaustion(&e) => {
            eprintln!("SKIP: inotify resources exhausted: {e}");
            false
        }
        Err(e) => panic!("re-pointing the watcher at {files:?} failed: {e}"),
    }
}

fn slot_followed_files(slot: &Mutex<Option<FileWatcher>>) -> Option<WatchedFiles> {
    slot.lock()
        .unwrap()
        .as_ref()
        .and_then(FileWatcher::followed_files)
}

#[test]
fn repoint_watcher_points_the_slot_at_the_new_file_and_off_the_old_one() {
    let dir_a = tempfile::tempdir().unwrap();
    let dir_b = tempfile::tempdir().unwrap();
    let a = written_and_canonical(dir_a.path(), "a.ri");
    let b = written_and_canonical(dir_b.path(), "b.ri");
    let slot = Mutex::new(None::<FileWatcher>);

    if !repoint_or_skip(&slot, &entry_only(&a), |_| {}) {
        return;
    }
    assert_eq!(slot_followed_files(&slot), Some(entry_only(&a)));

    if !repoint_or_skip(&slot, &entry_only(&b), |_| {}) {
        return;
    }
    assert_eq!(slot_followed_files(&slot), Some(entry_only(&b)));
}

/// Replacing a watcher discards the changes still in its quiet window, so only
/// another entry does.
#[test]
fn repointing_at_the_same_entry_keeps_the_watcher_and_changes_what_it_follows() {
    let dir = tempfile::tempdir().unwrap();
    let main = written_and_canonical(dir.path(), "main.ri");
    let helper = written_and_canonical(dir.path(), "helper.ri");
    let other = written_and_canonical(dir.path(), "other.ri");
    let slot = Mutex::new(None::<FileWatcher>);
    // The slot's watcher holds a clone of `kept` until it is dropped.
    let kept = Arc::new(());
    let on_event = {
        let held = Arc::clone(&kept);
        move |_event| {
            let _held = &held;
        }
    };
    if !repoint_or_skip(&slot, &entry_only(&main), on_event) {
        return;
    }

    let with_helper = WatchedFiles {
        entry: main,
        imports: vec![helper],
    };
    repoint_watcher(&slot, &with_helper, |_| {}).expect("follow the helper too");
    assert_eq!(slot_followed_files(&slot), Some(with_helper));
    assert_eq!(Arc::strong_count(&kept), 2, "still the first watcher");

    if !repoint_or_skip(&slot, &entry_only(&other), |_| {}) {
        return;
    }
    assert_eq!(slot_followed_files(&slot), Some(entry_only(&other)));
    assert_eq!(Arc::strong_count(&kept), 1, "another entry replaces it");
}

#[test]
fn a_failed_repoint_leaves_the_slot_empty() {
    let dir = tempfile::tempdir().unwrap();
    let a = written_and_canonical(dir.path(), "a.ri");
    let slot = Mutex::new(None::<FileWatcher>);

    if !repoint_or_skip(&slot, &entry_only(&a), |_| {}) {
        return;
    }
    let missing = dir.path().join("missing_dir").join("c.ri");
    let result = repoint_watcher(&slot, &entry_only(&missing), |_| {});

    assert!(
        result.is_err(),
        "watching a file in a directory that does not exist must fail"
    );
    assert!(
        slot.lock().unwrap().is_none(),
        "a failed re-point must leave the slot empty, so the previous file is no longer watched"
    );
}

#[test]
fn a_repoint_at_a_path_naming_no_file_leaves_the_slot_empty() {
    let dir = tempfile::tempdir().unwrap();
    let a = written_and_canonical(dir.path(), "a.ri");
    let slot = Mutex::new(None::<FileWatcher>);

    if !repoint_or_skip(&slot, &entry_only(&a), |_| {}) {
        return;
    }
    let result = repoint_watcher(&slot, &entry_only(Path::new("/")), |_| {});

    assert!(
        result.is_err(),
        "a path with no parent directory and no file name names nothing to watch"
    );
    assert!(
        slot.lock().unwrap().is_none(),
        "a re-point at a path naming no file must leave the slot empty, so the previous file is no longer watched"
    );
}

// ── Task 12415: stop_watcher empties the slot ──

#[test]
fn stopping_a_repointed_watcher_empties_its_slot() {
    let dir = tempfile::tempdir().unwrap();
    let a = written_and_canonical(dir.path(), "a.ri");
    let slot = Mutex::new(None::<FileWatcher>);

    if !repoint_or_skip(&slot, &entry_only(&a), |_| {}) {
        return;
    }
    assert!(
        slot.lock().unwrap().is_some(),
        "the re-point fills the slot"
    );

    crate::watcher::stop_watcher(&slot);

    assert!(
        slot.lock().unwrap().is_none(),
        "a stopped watcher leaves the slot empty, so no file is watched"
    );
}
