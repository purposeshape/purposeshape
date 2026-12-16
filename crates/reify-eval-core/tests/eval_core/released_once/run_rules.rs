//! The rules of the executor's own bookkeeping (design section 3, B1 to
//! B4), each a pure function of the books a walk keeps of its session's
//! runs (`Books`: the run log, what the runs noted, and the host calls
//! during which each was alive) and of what one host call told the host.
//! A rule returns the breaches it finds; none is a pass.

use std::collections::BTreeMap;
use std::fmt;

use reify_eval_core::{Answer, Event, Kind, Outcome, OutsideFailure, Path};

use crate::logged::{Ended, Ordinal, RunLife};

use super::stamped::{Noted, Stamp, Stamped, Stamping, Which};

/// The rules of runs, the one list their judgements name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunRule {
    ReachesOnlyItsRun,
    PolledWhenOwed,
    NothingPanics,
    OneRunWhileItsDemandStands,
}

impl RunRule {
    pub fn says(self) -> &'static str {
        match self {
            RunRule::ReachesOnlyItsRun => {
                "B1: a section's product, progress notes and partial results reach only the \
                 run that started it, while it is alive, and a run that completes was given \
                 the product of each of its sections"
            }
            RunRule::PolledWhenOwed => {
                "B2: a run that completed after n requests was polled n + 1 times, one dropped \
                 after n requests at most n + 1 times, and no node is told it waited outside \
                 the core"
            }
            RunRule::NothingPanics => {
                "B3: no host call panics the core, and no node ends with its body panicked"
            }
            RunRule::OneRunWhileItsDemandStands => {
                "B4: while no request was ended or replaced since a node's run started, a \
                 second request for the node starts no second run and drops none, and at rest \
                 one run started and one completed"
            }
        }
    }
}

/// What the host was told that carries a run's ordinal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    Note(Ordinal),
    Partial(Ordinal),
}

impl Told {
    fn run(self) -> Ordinal {
        match self {
            Told::Note(run) | Told::Partial(run) => run,
        }
    }
}

impl fmt::Display for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Told::Note(run) => write!(f, "a progress note stamped {run}"),
            Told::Partial(run) => write!(f, "an intermediate answer stamped {run}"),
        }
    }
}

/// What breaks a rule of runs, with the runs by ordinal and what was
/// expected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunFault {
    GivenForeign {
        run: Ordinal,
        which: Which,
        stamp: Ordinal,
    },
    ToldOfARunNotAlive {
        told: Told,
        call: usize,
    },
    CompletedWithout {
        run: Ordinal,
        which: Which,
    },
    Polled {
        run: Ordinal,
        polls: u64,
        asks: u64,
        ended: Option<Ended>,
    },
    WaitedOutsideCore {
        path: Path,
    },
    BodyPanicked {
        path: Path,
        message: String,
    },
    CorePanicked {
        message: String,
    },
    SecondRun {
        started: Vec<Ordinal>,
        dropped: Vec<Ordinal>,
    },
    NotOneAtRest {
        started: Vec<Ordinal>,
        completed: Vec<Ordinal>,
    },
}

impl fmt::Display for RunFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunFault::GivenForeign { run, which, stamp } => write!(
                f,
                "{run} was given the product of its {which} stamped {stamp}, not {run}"
            ),
            RunFault::ToldOfARunNotAlive { told, call } => write!(
                f,
                "host call {call} told {told}, and {} was not alive during it",
                told.run()
            ),
            RunFault::CompletedWithout { run, which } => {
                write!(f, "{run} completed, never given the product of its {which}")
            }
            RunFault::Polled {
                run,
                polls,
                asks,
                ended,
            } => {
                let owed = asks + 1;
                let ended = match ended {
                    Some(Ended::Completed) => "completed",
                    Some(Ended::Dropped) => "was dropped",
                    None => "is alive",
                };
                write!(
                    f,
                    "{run} {ended} after {asks} requests, polled {polls} times, owed {owed}"
                )
            }
            RunFault::WaitedOutsideCore { path } => {
                write!(f, "{path:?} was told it waited outside the core")
            }
            RunFault::BodyPanicked { path, message } => {
                write!(f, "{path:?} was told its body panicked: {message}")
            }
            RunFault::CorePanicked { message } => write!(f, "the core panicked: {message}"),
            RunFault::SecondRun { started, dropped } => write!(
                f,
                "runs started {started:?} and dropped {dropped:?} while the demand stood"
            ),
            RunFault::NotOneAtRest { started, completed } => write!(
                f,
                "at rest, runs started {started:?} and completed {completed:?}, not one each"
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunBreach {
    pub rule: RunRule,
    pub fault: RunFault,
}

impl fmt::Display for RunBreach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}\n  broken: {}", self.rule.says(), self.fault)
    }
}

fn breach(rule: RunRule, fault: RunFault) -> RunBreach {
    RunBreach { rule, fault }
}

/// The host calls during which a run was alive: from the call in which it
/// was first polled to the one in which it ended, if it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    from: usize,
    to: Option<usize>,
}

impl Span {
    fn covers(self, call: usize) -> bool {
        self.from <= call && self.to.is_none_or(|to| to >= call)
    }
}

/// What a walk knows of its session's runs after a host call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Books {
    lives: Vec<RunLife>,
    asks: BTreeMap<Ordinal, u64>,
    given: Vec<(Ordinal, Which)>,
    spans: BTreeMap<Ordinal, Span>,
}

impl Books {
    /// The books after host call `call`, in which the runs noted `notes`
    /// and after which the run log reads `lives`.
    pub fn after(&self, call: usize, notes: &[Noted], lives: &[RunLife]) -> Books {
        let mut next = self.clone();
        for noted in notes {
            match *noted {
                Noted::Asked { run, .. } => *next.asks.entry(run).or_default() += 1,
                Noted::Given { run, which, .. } => next.given.push((run, which)),
            }
        }
        for life in lives {
            let span = next.spans.entry(life.ordinal).or_insert(Span {
                from: call,
                to: None,
            });
            if life.ended.is_some() && span.to.is_none() {
                span.to = Some(call);
            }
        }
        next.lives = lives.to_vec();
        next
    }

    pub fn lives(&self) -> &[RunLife] {
        &self.lives
    }

    fn asks(&self, run: Ordinal) -> u64 {
        self.asks.get(&run).copied().unwrap_or(0)
    }

    /// The runs of `Stamped`.
    pub fn stamped(&self) -> impl Iterator<Item = &RunLife> {
        self.lives.iter().filter(|life| life.kind == Stamped::ID)
    }
}

/// B1's first clause alone: no run given a product stamped with another
/// run's ordinal.
pub fn given_only_their_own(notes: &[Noted]) -> Vec<RunBreach> {
    notes
        .iter()
        .filter_map(|noted| match *noted {
            Noted::Given { run, which, stamp } if stamp != run => {
                Some(RunFault::GivenForeign { run, which, stamp })
            }
            _ => None,
        })
        .map(|fault| breach(RunRule::ReachesOnlyItsRun, fault))
        .collect()
}

/// B1, B2 and B3 after host call `call`, in which the runs noted `notes`,
/// the host was told `events`, and after which the books read `books`.
pub fn after_a_call(
    books: &Books,
    call: usize,
    notes: &[Noted],
    events: &[Event],
) -> Vec<RunBreach> {
    let mut breaches = given_only_their_own(notes);
    breaches.extend(told_of_live_runs(books, call, events));
    breaches.extend(completed_given_each(books));
    breaches.extend(polled_when_owed(books));
    breaches.extend(told_no_outside_failure(events));
    breaches
}

/// B3 for a host call that panicked with `message`.
pub fn core_panicked(message: String) -> RunBreach {
    breach(RunRule::NothingPanics, RunFault::CorePanicked { message })
}

/// B4, while no request was ended or replaced since the node's first run
/// started: no second run of `Stamped` and none dropped; and, `at_rest`,
/// as many completed as started, one if any.
pub fn one_run(books: &Books, at_rest: bool) -> Vec<RunBreach> {
    let ordinals = |keep: fn(&RunLife) -> bool| -> Vec<Ordinal> {
        books
            .stamped()
            .filter(|life| keep(life))
            .map(|life| life.ordinal)
            .collect()
    };
    let started = ordinals(|_| true);
    let dropped = ordinals(|life| life.ended == Some(Ended::Dropped));
    let completed = ordinals(|life| life.ended == Some(Ended::Completed));
    let mut faults = Vec::new();
    if started.len() > 1 || !dropped.is_empty() {
        faults.push(RunFault::SecondRun {
            started: started.clone(),
            dropped,
        });
    }
    if at_rest && completed.len() != started.len().min(1) {
        faults.push(RunFault::NotOneAtRest { started, completed });
    }
    faults
        .into_iter()
        .map(|fault| breach(RunRule::OneRunWhileItsDemandStands, fault))
        .collect()
}

/// What `events` told the host that carries a run's ordinal.
pub fn told(events: &[Event]) -> Vec<Told> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Progress { note, .. } => note.downcast_ref::<Stamp>().map(|s| Told::Note(s.0)),
            Event::Answered {
                answer: Answer::Intermediate(outcome),
                ..
            } => match outcome.clone().downcast::<Stamping>() {
                Outcome::Value(stamping) => Some(Told::Partial(stamping.run)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn told_of_live_runs(books: &Books, call: usize, events: &[Event]) -> Vec<RunBreach> {
    told(events)
        .into_iter()
        .filter(|told| {
            !books
                .spans
                .get(&told.run())
                .is_some_and(|span| span.covers(call))
        })
        .map(|told| {
            breach(
                RunRule::ReachesOnlyItsRun,
                RunFault::ToldOfARunNotAlive { told, call },
            )
        })
        .collect()
}

fn completed_given_each(books: &Books) -> Vec<RunBreach> {
    let completed = books
        .stamped()
        .filter(|life| life.ended == Some(Ended::Completed));
    completed
        .flat_map(|life| {
            [Which::First, Which::Second]
                .into_iter()
                .filter(|which| !books.given.contains(&(life.ordinal, *which)))
                .map(|which| RunFault::CompletedWithout {
                    run: life.ordinal,
                    which,
                })
        })
        .map(|fault| breach(RunRule::ReachesOnlyItsRun, fault))
        .collect()
}

fn polled_when_owed(books: &Books) -> Vec<RunBreach> {
    books
        .lives
        .iter()
        .filter_map(|life| {
            let asks = books.asks(life.ordinal);
            let owed = match life.ended {
                Some(Ended::Completed) => life.polls == asks + 1,
                Some(Ended::Dropped) | None => life.polls <= asks + 1,
            };
            (!owed).then_some(RunFault::Polled {
                run: life.ordinal,
                polls: life.polls,
                asks,
                ended: life.ended,
            })
        })
        .map(|fault| breach(RunRule::PolledWhenOwed, fault))
        .collect()
}

fn told_no_outside_failure(events: &[Event]) -> Vec<RunBreach> {
    events
        .iter()
        .filter_map(|event| {
            let Event::Answered {
                answer: Answer::Pending { failure, .. },
                path,
                ..
            } = event
            else {
                return None;
            };
            match failure {
                OutsideFailure::WaitedOutsideCore => Some(breach(
                    RunRule::PolledWhenOwed,
                    RunFault::WaitedOutsideCore { path: path.clone() },
                )),
                OutsideFailure::BodyPanicked { message } => Some(breach(
                    RunRule::NothingPanics,
                    RunFault::BodyPanicked {
                        path: path.clone(),
                        message: message.clone(),
                    },
                )),
                _ => None,
            }
        })
        .collect()
}
