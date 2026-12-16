//! A kind wrapped so that its runs are logged: how many bodies of each
//! kind were polled, completed and dropped, on the thread that polls them.
//! What it is for: .claude/skills/eval-core-no-extra-work/SKILL.md.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::marker::PhantomData;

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
        let running = Running::polled(K::ID);
        let produced = K::run(cx).await;
        running.completed();
        produced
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
            dropped: self.dropped - before.dropped,
        }
    }
}

/// What the run log noted, per kind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Runs {
    by_kind: BTreeMap<KindId, RunCounts>,
}

impl Runs {
    /// What this thread's run log has noted since it was last started.
    pub fn logged() -> Runs {
        LOG.with(|log| log.borrow().clone())
    }

    /// The runs of `kind`; none where the log noted none.
    pub fn of(&self, kind: KindId) -> RunCounts {
        self.by_kind.get(&kind).copied().unwrap_or_default()
    }

    /// The runs noted since `before`, an earlier reading of the same log.
    pub fn since(&self, before: &Runs) -> Runs {
        let by_kind = self.by_kind.iter();
        let by_kind = by_kind.map(|(kind, counts)| (*kind, counts.since(&before.of(*kind))));
        Runs {
            by_kind: by_kind.collect(),
        }
    }
}

/// Empties this thread's run log, so that what it notes next is a new
/// session's.
pub fn start_log() {
    LOG.with(|log| *log.borrow_mut() = Runs::default());
}

thread_local! {
    static LOG: RefCell<Runs> = RefCell::new(Runs::default());
}

/// Notes `mark` against `kind`; nothing once the thread is ending and its
/// log is gone.
fn note(kind: KindId, mark: fn(&mut RunCounts)) {
    let _ = LOG.try_with(|log| mark(log.borrow_mut().by_kind.entry(kind).or_default()));
}

/// A body of `kind` between its first poll and its end: completed where
/// told so, dropped where it is dropped first.
struct Running {
    kind: KindId,
    completed: bool,
}

impl Running {
    fn polled(kind: KindId) -> Self {
        note(kind, |counts| counts.polled += 1);
        Running {
            kind,
            completed: false,
        }
    }

    fn completed(mut self) {
        self.completed = true;
        note(self.kind, |counts| counts.completed += 1);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if !self.completed {
            note(self.kind, |counts| counts.dropped += 1);
        }
    }
}

mod tests {
    use reify_eval_core::{Budget, Input, InputKey, Kind, Turn};

    use super::{Logging, RunCounts, Runs, start_log};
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

    fn counts(polled: u64, completed: u64, dropped: u64) -> RunCounts {
        RunCounts {
            polled,
            completed,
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
