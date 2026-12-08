//! The checks of design section 2 over the record of each step: P1, right
//! answers at every publication (P2 follows from it); P3, told what is
//! demanded, once, and owed nothing at rest; P4, no request ended but by
//! its own budget; P5, the debug mode agrees. The closing probe's steps are
//! judged alike (P6). P0, the same moves showing the same events when
//! replayed, compares two records of one move. A failure is a `Mismatch`,
//! which reads without the code.

use std::fmt;

use reify_eval_core::{Path, RequestError};

use super::driver::{Driver, Live, Played, Shown, Told};
use super::family::{Asks, Family, SnapshotNo, shown};
use super::meaning::Meaning;
use super::moves::{RequestNo, Step, in_words};
use crate::sequences::seen::Seen;

/// The property a fault breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// P0.
    SameEvents,
    /// P1.
    RightAnswers,
    /// P3.
    ToldOnce,
    /// P4.
    OwnBudget,
    /// P5.
    DebugModeAgrees,
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Check::SameEvents => "P0, the same moves, the same events: a replay showed otherwise",
            Check::RightAnswers => {
                "P1, right answers at every publication: an answer differs from the reference \
                 meaning"
            }
            Check::ToldOnce => "P3, told what is demanded, once: a request is told otherwise",
            Check::OwnBudget => "P4, no request ended but by its own budget: a request is not",
            Check::DebugModeAgrees => "P5, the debug mode agrees: it disagrees",
        })
    }
}

/// What a step showed against what the checks require.
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    Replayed {
        first: Shown,
        again: Shown,
    },
    Answer {
        request: RequestNo,
        on: SnapshotNo,
        path: String,
        told: Seen,
        meaning: Seen,
    },
    NotLive {
        request: RequestNo,
        path: String,
    },
    NotDemanded {
        request: RequestNo,
        path: String,
    },
    ToldAgain {
        request: RequestNo,
        path: String,
    },
    Owed {
        request: RequestNo,
        paths: Vec<String>,
    },
    AnsweredAfterItsEnd {
        request: RequestNo,
        path: String,
    },
    EndedNotLive {
        request: RequestNo,
    },
    EndedOtherwise {
        request: RequestNo,
        error: RequestError,
        budget: Option<u64>,
    },
    EndedWithinBudget {
        request: RequestNo,
        budget: u64,
        needed: u64,
    },
    NotEnded {
        request: RequestNo,
        budget: u64,
        needed: u64,
    },
    Disagreed {
        request: RequestNo,
        path: String,
        rederived: String,
    },
}

impl Fault {
    pub fn check(&self) -> Check {
        match self {
            Fault::Replayed { .. } => Check::SameEvents,
            Fault::Answer { .. } => Check::RightAnswers,
            Fault::NotLive { .. }
            | Fault::NotDemanded { .. }
            | Fault::ToldAgain { .. }
            | Fault::Owed { .. } => Check::ToldOnce,
            Fault::AnsweredAfterItsEnd { .. }
            | Fault::EndedNotLive { .. }
            | Fault::EndedOtherwise { .. }
            | Fault::EndedWithinBudget { .. }
            | Fault::NotEnded { .. } => Check::OwnBudget,
            Fault::Disagreed { .. } => Check::DebugModeAgrees,
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Replayed { first, again } => write!(
                f,
                "replayed as the start of a longer session, the step showed {again:?} where it \
                 first showed {first:?}"
            ),
            Fault::Answer {
                request,
                on,
                path,
                told,
                meaning,
            } => write!(
                f,
                "{request}, on {on}, is told {path} = {told:?} where the reference meaning of \
                 {on} there is {meaning:?}"
            ),
            Fault::NotLive { request, path } => {
                write!(f, "{request}, which is not live, is told an answer at {path}")
            }
            Fault::NotDemanded { request, path } => {
                write!(f, "{request} is told an answer at {path}, which it does not demand")
            }
            Fault::ToldAgain { request, path } => write!(
                f,
                "{request} is told {path} again, though the path has not left its demand since"
            ),
            Fault::Owed { request, paths } => write!(
                f,
                "the core is idle and {request} has not been told {}",
                paths.join(", ")
            ),
            Fault::AnsweredAfterItsEnd { request, path } => {
                write!(f, "{request} is told {path} after the core ended it")
            }
            Fault::EndedNotLive { request } => {
                write!(f, "the core ends {request}, which is not live")
            }
            Fault::EndedOtherwise {
                request,
                error,
                budget,
            } => write!(
                f,
                "the core ends {request} with {error:?}, where its budget is {budget:?}"
            ),
            Fault::EndedWithinBudget {
                request,
                budget,
                needed,
            } => write!(
                f,
                "the core ends {request} for its budget of {budget} paths, where a fresh \
                 reference resolves {needed} answering its demand"
            ),
            Fault::NotEnded {
                request,
                budget,
                needed,
            } => write!(
                f,
                "the core is idle and has not ended {request}, the session's first, whose budget \
                 of {budget} paths is below the {needed} a fresh reference resolves answering \
                 its demand"
            ),
            Fault::Disagreed {
                request,
                path,
                rederived,
            } => write!(
                f,
                "re-deriving the answer told to {request} at {path}, the debug mode finds \
                 {rederived}"
            ),
        }
    }
}

/// A check that failed in a session: the session in words, numbered, and
/// the fault at its last step.
#[derive(Debug)]
pub struct Mismatch {
    family: &'static str,
    snapshots: Vec<String>,
    steps: Vec<String>,
    /// How many steps are the session's moves; the rest are the closing
    /// probe's.
    moves: usize,
    fault: Fault,
}

impl Mismatch {
    /// `fault`, at the last of `steps`, the first `moves` of which are the
    /// session's moves.
    pub fn new(family: &Family, steps: &[Step], moves: usize, fault: Fault) -> Self {
        let words = in_words(family, steps);
        Self {
            family: family.name,
            snapshots: words.snapshots,
            steps: words.steps,
            moves,
            fault,
        }
    }

    pub fn check(&self) -> Check {
        self.fault.check()
    }

    pub fn fault(&self) -> &Fault {
        &self.fault
    }

    /// The step the check failed at, counted from 1.
    pub fn at(&self) -> usize {
        self.steps.len()
    }
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}", self.check())?;
        writeln!(f, "design family: {}", self.family)?;
        for snapshot in &self.snapshots {
            writeln!(f, "{snapshot}")?;
        }
        if self.moves == 0 {
            writeln!(f, "a host makes no move on a core")?;
        } else {
            writeln!(f, "a host makes these moves on one core:")?;
        }
        for (at, step) in self.steps.iter().enumerate() {
            if at == self.moves {
                writeln!(f, "then the closing probe:")?;
            }
            writeln!(f, "  {}. {step}", at + 1)?;
        }
        write!(f, "at step {}, {}", self.at(), self.fault)
    }
}

/// P0: a move replayed shows what it first showed.
pub fn replayed(first: &Shown, again: &Shown) -> Result<(), Fault> {
    match first == again {
        true => Ok(()),
        false => Err(Fault::Replayed {
            first: first.clone(),
            again: again.clone(),
        }),
    }
}

/// P1, P3, P4 and P5 over what `played` showed, on the snapshots of
/// `driver`.
pub fn judged(played: &Played, driver: &Driver, meaning: &mut Meaning) -> Result<(), Fault> {
    if let Some(disagreed) = played.disagreed.first() {
        return Err(Fault::Disagreed {
            request: disagreed.request,
            path: driver.family().path_in_words(&disagreed.path),
            rederived: disagreed.rederived.clone(),
        });
    }
    for (at, told) in played.told.iter().enumerate() {
        match told {
            Told::Answered {
                request,
                path,
                seen,
            } => answered(played, at, *request, path, seen, driver, meaning)?,
            Told::Ended { request, error } => ended(played, at, *request, error, driver, meaning)?,
        }
    }
    match played.leaves_idle() {
        true => at_rest(played, driver, meaning),
        false => Ok(()),
    }
}

/// The answer `seen`, told at `path` to `request` as the `at`th thing
/// `played` showed: to a live request (P3) its core has not ended (P4), at
/// a path it demands and was not told since the path entered its demand
/// (P3), the reference meaning there (P1).
fn answered(
    played: &Played,
    at: usize,
    request: RequestNo,
    path: &Path,
    seen: &Seen,
    driver: &Driver,
    meaning: &mut Meaning,
) -> Result<(), Fault> {
    let family = driver.family();
    let path_in_words = || family.path_in_words(path);
    let Some(live) = played.live(request) else {
        let path = path_in_words();
        return Err(Fault::NotLive { request, path });
    };
    if played.ended_before(at, request) {
        let path = path_in_words();
        return Err(Fault::AnsweredAfterItsEnd { request, path });
    }
    let Some(model) = family.demanded(live.asks, path) else {
        let path = path_in_words();
        return Err(Fault::NotDemanded { request, path });
    };
    if live.told.contains(model) || played.answered_before(at, request, path) {
        let path = path_in_words();
        return Err(Fault::ToldAgain { request, path });
    }
    let meant = meaning.answer(driver.inputs(live.on), model);
    match *seen == meant {
        true => Ok(()),
        false => Err(Fault::Answer {
            request,
            on: live.on,
            path: shown(model),
            told: seen.clone(),
            meaning: meant,
        }),
    }
}

/// The core's end of `request`, the `at`th thing `played` showed: of a
/// live request, once, for the paths budget it was given, which in a plain
/// family is below what its demand needs (P4).
fn ended(
    played: &Played,
    at: usize,
    request: RequestNo,
    error: &RequestError,
    driver: &Driver,
    meaning: &mut Meaning,
) -> Result<(), Fault> {
    let live = match played.live(request) {
        Some(live) if !played.ended_before(at, request) => live,
        _ => return Err(Fault::EndedNotLive { request }),
    };
    let budget = match error {
        RequestError::PathsBudgetExhausted { budget } if live.budget == Some(*budget) => *budget,
        _ => {
            return Err(Fault::EndedOtherwise {
                request,
                error: error.clone(),
                budget: live.budget,
            });
        }
    };
    match needed(live, driver, meaning) {
        Some(needed) if budget >= needed => Err(Fault::EndedWithinBudget {
            request,
            budget,
            needed,
        }),
        _ => Ok(()),
    }
}

/// With the core idle after `played`: the session's first request ended
/// where its budget is below what its demand needs (P4), and every live
/// request the core has not ended told each path it demands (P3).
fn at_rest(played: &Played, driver: &Driver, meaning: &mut Meaning) -> Result<(), Fault> {
    let family = driver.family();
    for live in &played.live {
        let request = live.request;
        if played.ended_before(played.told.len(), request) {
            continue;
        }
        if request == RequestNo(0)
            && let Some(budget) = live.budget
            && let Some(needed) = needed(live, driver, meaning)
            && budget < needed
        {
            return Err(Fault::NotEnded {
                request,
                budget,
                needed,
            });
        }
        let demanded = family.paths(live.asks).iter();
        let owed = demanded.filter(|path| {
            let told_in_step = played.answered_before(played.told.len(), request, &path.to_core());
            !live.told.contains(*path) && !told_in_step
        });
        let owed: Vec<String> = owed.map(shown).collect();
        if !owed.is_empty() {
            return Err(Fault::Owed {
                request,
                paths: owed,
            });
        }
    }
    Ok(())
}

/// How many paths a fresh reference resolves answering what `live`
/// demands, where P4 holds the core to that number: in a plain family, for
/// a request whose demand was never replaced.
fn needed(live: &Live, driver: &Driver, meaning: &mut Meaning) -> Option<u64> {
    let family = driver.family();
    let held_to_it = family.plain && !live.replaced && matches!(live.asks, Asks::Demand(_));
    let inputs = driver.inputs(live.on);
    held_to_it.then(|| meaning.resolved_answering(inputs, family.paths(live.asks)))
}
