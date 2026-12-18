//! A kind wrapped so that its runs are logged, on the thread that polls
//! them: how many bodies of each kind were polled, completed (and, of
//! those, failed outside the inputs) and dropped, and each run's life,
//! numbered from its first poll, with how often it was polled and how it
//! ended. What it is for: .claude/skills/eval-core-no-extra-work/SKILL.md,
//! and the bookkeeping family of released_once.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::pin::Pin;
use std::task::{Context, Poll};

use reify_eval_core::{Cx, Declaration, Hash128, Kind, KindId, Produced, Step};

use crate::toy::Wrap;

/// `K` under its own id and version, its body run as `K`'s and noted in
/// the run log of the thread that polls it. It makes no call on the body's
/// context, so its keys are `K`'s.
pub struct Logged<K>(PhantomData<fn() -> K>);

impl<K: Kind> Kind for Logged<K> {
    type Out = K::Out;
    const ID: KindId = K::ID;
    const VERSION: u32 = K::VERSION;

    async fn run(cx: &Cx) -> Produced<K::Out> {
        Run::polled(K::ID).counting(K::run(cx)).await
    }

    fn content(out: &K::Out) -> Option<Hash128> {
        K::content(out)
    }

    fn declares(out: &K::Out, step: &Step) -> Option<Declaration> {
        K::declares(out, step)
    }

    fn steps(out: &K::Out) -> impl Iterator<Item = Step> {
        K::steps(out)
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Every kind wrapped as `Logged`.
pub struct Logging;

impl Wrap for Logging {
    type Of<K: Kind> = Logged<K>;
}

/// The runs of one kind the log noted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunCounts {
    /// Bodies polled at least once.
    pub polled: u64,
    pub completed: u64,
    /// Of the bodies completed, those that returned a failure outside the
    /// inputs, which file nothing (contract 9).
    pub failed_outside: u64,
    /// Bodies dropped after their first poll, before completing.
    pub dropped: u64,
}

impl RunCounts {
    /// Bodies polled and neither completed nor dropped.
    pub fn alive(&self) -> u64 {
        self.polled - self.completed - self.dropped
    }

    fn since(&self, before: &RunCounts) -> RunCounts {
        RunCounts {
            polled: self.polled - before.polled,
            completed: self.completed - before.completed,
            failed_outside: self.failed_outside - before.failed_outside,
            dropped: self.dropped - before.dropped,
        }
    }
}

/// A run's number in its thread's log: 1 for the first run polled since
/// the log was started, and so on in the order of first polls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ordinal(pub usize);

impl fmt::Display for Ordinal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "run {}", self.0)
    }
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Completed,
    /// Dropped after its first poll, before completing.
    Dropped,
}

/// One run as the log noted it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunLife {
    pub ordinal: Ordinal,
    pub kind: KindId,
    pub polls: u64,
    pub ended: Option<Ended>,
}

/// What the run log noted: per kind, and each run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Runs {
    by_kind: BTreeMap<KindId, RunCounts>,
    lives: Vec<RunLife>,
}

impl Runs {
    /// What this thread's run log has noted since it was last started.
    pub fn logged() -> Runs {
        LOG.with(|log| log.borrow().runs.clone())
    }

    /// The runs of `kind`; none where the log noted none.
    pub fn of(&self, kind: KindId) -> RunCounts {
        self.by_kind.get(&kind).copied().unwrap_or_default()
    }

    /// Each run, in the order of its first poll.
    pub fn lives(&self) -> &[RunLife] {
        &self.lives
    }

    /// The runs noted since `before`, an earlier reading of the same log:
    /// the counts since, and the lives of the runs first polled since.
    pub fn since(&self, before: &Runs) -> Runs {
        let by_kind = self.by_kind.iter();
        let by_kind = by_kind.map(|(kind, counts)| (*kind, counts.since(&before.of(*kind))));
        Runs {
            by_kind: by_kind.collect(),
            lives: self.lives[before.lives.len()..].to_vec(),
        }
    }
}

/// Empties this thread's run log, so that what it notes next is a new
/// session's. A run first polled before is no longer noted in its life.
pub fn start_log() {
    LOG.with(|log| {
        let mut log = log.borrow_mut();
        log.runs = Runs::default();
        log.started += 1;
    });
}

/// A thread's run log, and how many times it was started, which tells a
/// run of an earlier log from one of this.
#[derive(Default)]
struct Log {
    runs: Runs,
    started: u64,
}

thread_local! {
    static LOG: RefCell<Log> = RefCell::new(Log::default());
}

/// Notes `mark` against `run`'s kind, and `life` against its life if it was
/// first polled since the log was last started; nothing once the thread is
/// ending and its log is gone.
fn note(run: &Run, mark: fn(&mut RunCounts), life: fn(&mut RunLife)) {
    let _ = LOG.try_with(|log| {
        let mut log = log.borrow_mut();
        let started = log.started;
        mark(log.runs.by_kind.entry(run.kind).or_default());
        if run.log == started {
            life(&mut log.runs.lives[run.ordinal.0 - 1]);
        }
    });
}

/// A body of `kind` between its first poll and its end: completed where
/// told so, and whether it failed outside the inputs; dropped where it is
/// dropped first.
pub struct Run {
    ordinal: Ordinal,
    kind: KindId,
    /// How many times its thread's log had been started at its first poll.
    log: u64,
    completed: bool,
}

impl Run {
    /// A run of `kind` at its first poll, noted polled, with the next
    /// ordinal of its thread's log.
    pub fn polled(kind: KindId) -> Self {
        let (ordinal, log) = LOG
            .try_with(|log| {
                let mut log = log.borrow_mut();
                let ordinal = Ordinal(log.runs.lives.len() + 1);
                log.runs.lives.push(RunLife {
                    ordinal,
                    kind,
                    polls: 0,
                    ended: None,
                });
                (ordinal, log.started)
            })
            .unwrap_or((Ordinal(0), u64::MAX));
        let run = Run {
            ordinal,
            kind,
            log,
            completed: false,
        };
        note(&run, |counts| counts.polled += 1, |_| {});
        run
    }

    pub fn ordinal(&self) -> Ordinal {
        self.ordinal
    }

    /// `body`, this run's, with each of its polls noted, and its end.
    pub fn counting<T, F: Future<Output = Produced<T>>>(self, body: F) -> Counting<F> {
        Counting {
            run: self,
            body: Box::pin(body),
        }
    }

    /// Notes this run completed, its body having failed outside the inputs
    /// where `failed_outside`.
    fn completed(&mut self, failed_outside: bool) {
        self.completed = true;
        let mark: fn(&mut RunCounts) = if failed_outside {
            |counts| {
                counts.completed += 1;
                counts.failed_outside += 1;
            }
        } else {
            |counts| counts.completed += 1
        };
        note(self, mark, |life| life.ended = Some(Ended::Completed));
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if !self.completed {
            note(
                self,
                |counts| counts.dropped += 1,
                |life| life.ended = Some(Ended::Dropped),
            );
        }
    }
}

/// A run's body, each of its polls noted in the run's life, and the run
/// noted completed once the body is, failed outside the inputs where it
/// returned such a failure.
pub struct Counting<F> {
    run: Run,
    body: Pin<Box<F>>,
}

impl<T, F: Future<Output = Produced<T>>> Future for Counting<F> {
    type Output = Produced<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Produced<T>> {
        let this = self.get_mut();
        note(&this.run, |_| {}, |life| life.polls += 1);
        let polled = this.body.as_mut().poll(cx);
        if let Poll::Ready(produced) = &polled {
            this.run.completed(matches!(produced, Produced::Outside(_)));
        }
        polled
    }
}

mod tests {
    use reify_eval_core::{Budget, Input, InputKey, Kind, Turn};

    use super::{Logged, Logging, RunCounts, Runs, start_log};
    use crate::slow::{self, Slow};
    use crate::toy::{self, Cell, Measure, Scope, Shape, Watch};

    /// `top { s = shape(side), m = measure(s), x = cell[a] }`, side = 2,
    /// a = 1.
    fn design() -> Vec<(InputKey, Input)> {
        let mut inputs = vec![toy::named("side", 2_i64), toy::named("a", 1_i64)];
        inputs.extend(toy::root_scope(
            "top",
            toy::members([
                ("s", toy::shape("side")),
                ("m", toy::measure(toy::sibling(&["s"]))),
                ("x", toy::cell(&["a"])),
            ]),
        ));
        inputs
    }

    /// `top { f = slow(n) }`, n = 420.
    fn slow_design() -> Vec<(InputKey, Input)> {
        let mut inputs = vec![toy::named("n", 420_i64)];
        inputs.extend(toy::root_scope(
            "top",
            toy::members([("f", slow::slow(toy::input("n")))]),
        ));
        inputs
    }

    /// Every toy kind and slow, each logged.
    fn with_slow_logged() -> reify_eval_core::Builder {
        toy::with_every_kind_as::<Logging>()
            .kind::<Logged<Slow>>()
            .expect("slow's id is not a toy kind's")
    }

    fn counts(polled: u64, completed: u64, dropped: u64) -> RunCounts {
        counts_failing(polled, completed, 0, dropped)
    }

    /// As `counts`, `failed_outside` of the bodies completed having failed
    /// outside the inputs.
    fn counts_failing(polled: u64, completed: u64, failed_outside: u64, dropped: u64) -> RunCounts {
        RunCounts {
            polled,
            completed,
            failed_outside,
            dropped,
        }
    }

    #[test]
    fn a_run_that_completes_is_logged_polled_and_completed() {
        start_log();
        let watch = Watch::default();
        let mut core = toy::ungated(toy::with_every_kind_as::<Logging>(), &watch);
        let snapshot = core.snapshot(design());
        let x = toy::below("top", &["x"]);
        let request = core.evaluate(&snapshot, toy::demand([&x]), Budget::unlimited());
        core.run();
        core.end(request);
        let runs = Runs::logged();
        assert_eq!(runs.of(Scope::ID), counts(1, 1, 0));
        assert_eq!(runs.of(Cell::ID), counts(1, 1, 0));
        assert_eq!(runs.of(Shape::ID), RunCounts::default(), "nothing reads s");
    }

    #[test]
    fn a_run_dropped_while_it_waits_on_a_section_is_logged_dropped() {
        start_log();
        let watch = Watch::default();
        let (mut core, keeper) = toy::gated(toy::with_every_kind_as::<Logging>(), &watch);
        let snapshot = core.snapshot(design());
        let m = toy::below("top", &["m"]);
        let request = core.evaluate(&snapshot, toy::demand([&m]), Budget::unlimited());
        assert_eq!(core.turn(), Turn::SectionsRunning(1));
        let waiting = Runs::logged();
        assert_eq!(waiting.of(Shape::ID).alive(), 1);
        assert_eq!(waiting.of(Measure::ID).alive(), 1);
        keeper.entered();
        core.end(request);
        let ended = Runs::logged().since(&waiting);
        assert_eq!(ended.of(Shape::ID), counts(0, 0, 1));
        assert_eq!(ended.of(Measure::ID), counts(0, 0, 1));
        drop(keeper);
        core.drain();
        assert_eq!(Runs::logged().of(Shape::ID), counts(1, 0, 1));
    }

    #[test]
    fn a_body_that_fails_outside_the_inputs_is_logged_completed_and_failed_outside() {
        start_log();
        let (mut core, faults) = toy::ungated_with_faults(with_slow_logged(), &Watch::default());
        let snapshot = core.snapshot(slow_design());
        let f = toy::below("top", &["f"]);
        faults.arm(1);
        let request = core.evaluate(&snapshot, toy::demand([&f]), Budget::unlimited());
        core.run();
        core.end(request);
        assert_eq!(faults.left(), 0, "the slow section spent the fault");
        assert_eq!(Runs::logged().of(Slow::ID), counts_failing(1, 1, 1, 0));
    }

    /// The slow body's section spends the fault, but the body is dropped
    /// at the end of its request, before the section's result reaches it:
    /// no body failed outside the inputs.
    #[test]
    fn a_run_dropped_before_its_section_s_fault_is_delivered_is_logged_dropped_and_not_failed_outside()
     {
        start_log();
        let (mut core, keeper, faults) =
            toy::gated_with_faults(with_slow_logged(), &Watch::default());
        let snapshot = core.snapshot(slow_design());
        let f = toy::below("top", &["f"]);
        faults.arm(1);
        let request = core.evaluate(&snapshot, toy::demand([&f]), Budget::unlimited());
        assert_eq!(core.turn(), Turn::SectionsRunning(1));
        keeper.entered();
        core.end(request);
        drop(keeper);
        core.drain();
        assert_eq!(faults.left(), 0, "the abandoned section spent the fault");
        assert_eq!(Runs::logged().of(Slow::ID), counts_failing(1, 0, 0, 1));
    }

    #[test]
    fn the_runs_of_a_core_of_plain_kinds_on_the_same_thread_are_not_logged() {
        start_log();
        let x = toy::below("top", &["x"]);
        let answered = |builder| {
            let mut core = toy::ungated(builder, &Watch::default());
            let snapshot = core.snapshot(design());
            let request = core.evaluate(&snapshot, toy::demand([&x]), Budget::unlimited());
            core.run();
            core.end(request);
        };
        answered(toy::with_every_kind_as::<Logging>());
        let wrapped = Runs::logged();
        answered(toy::with_every_kind());
        assert_eq!(Runs::logged(), wrapped);
        assert_eq!(wrapped.of(Cell::ID), counts(1, 1, 0));
    }
}
