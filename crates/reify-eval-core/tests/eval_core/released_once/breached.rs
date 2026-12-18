//! A session of a walk of this check that broke a rule, printed in words:
//! the session's moves, when the record was read, each rule broken with
//! the box or the runs and what was expected, and the whole record.

use std::fmt;
use std::thread::ThreadId;

use crate::held_record::{Reading, Thing};

use super::held_as_named::{HeldOtherwise, held_as_named};
use super::held_by::Holder;
use super::rules::{self, Breach};
use super::run_rules::RunBreach;

/// A rule broken: one of the rules of a reading alone, Q7, or a rule of
/// runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Broken {
    Rule(Breach),
    HeldOtherwise(HeldOtherwise),
    Run(RunBreach),
}

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Broken::Rule(breach) => write!(f, "{breach}"),
            Broken::HeldOtherwise(held) => write!(f, "{held}"),
            Broken::Run(breach) => write!(f, "{breach}"),
        }
    }
}

/// When in a session the record was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    /// Once the session's setup is at rest, before any move.
    AfterSetUp,
    /// After the move at this place in the session's moves (from 1).
    AfterMove(usize),
    /// After the move at this place, which no drain followed.
    AfterMoveUndrained(usize),
    /// Once the record showed what a wait on it was for.
    WaitedFor(&'static str),
    /// At the session's close, after `what`.
    Closing(&'static str),
}

impl fmt::Display for When {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            When::AfterSetUp => write!(f, "after the setup"),
            When::AfterMove(at) => write!(f, "after move {at} and the drain that follows it"),
            When::AfterMoveUndrained(at) => write!(f, "after move {at}"),
            When::WaitedFor(what) => write!(f, "once the record showed {what}"),
            When::Closing(what) => write!(f, "at the close, {what}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Breached {
    pub walk: &'static str,
    pub moves: Vec<String>,
    pub when: When,
    pub broken: Vec<Broken>,
    pub record: Reading,
    /// The record of a second world, where the session has one: a breach
    /// may name an event there.
    pub other_world: Option<Reading>,
}

impl fmt::Display for Breached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}: a session's moves:", self.walk)?;
        for (at, step) in self.moves.iter().enumerate() {
            writeln!(f, "  {:>2}. {step}", at + 1)?;
        }
        writeln!(f, "{}, these rules break:", self.when)?;
        for broken in &self.broken {
            writeln!(f, "{broken}")?;
        }
        write!(f, "the record:\n{}", self.record)?;
        match &self.other_world {
            Some(other) => write!(f, "\nthe record of the other world:\n{other}"),
            None => Ok(()),
        }
    }
}

/// Where a session is, for a breach found there.
pub struct Place<'a> {
    pub walk: &'static str,
    pub moves: &'a [String],
    pub when: When,
}

impl Place<'_> {
    /// `broken` as a breach of this place, if any rule broke.
    pub fn judged(&self, broken: Vec<Broken>, record: &Reading) -> Result<(), Box<Breached>> {
        self.judged_in_two_worlds(broken, record, None)
    }

    /// As `judged`, in a session with a second world, whose record
    /// `other_world` is printed with the breach.
    pub fn judged_in_two_worlds(
        &self,
        broken: Vec<Broken>,
        record: &Reading,
        other_world: Option<&Reading>,
    ) -> Result<(), Box<Breached>> {
        if broken.is_empty() {
            return Ok(());
        }
        Err(Box::new(Breached {
            walk: self.walk,
            moves: self.moves.to_vec(),
            when: self.when.clone(),
            broken,
            record: record.clone(),
            other_world: other_world.cloned(),
        }))
    }
}

/// Q7's breaches: `the_box` held otherwise than by `holders`, or another
/// box of the core held at all.
pub fn held_otherwise(
    record: &Reading,
    core: &[ThreadId],
    the_box: Thing,
    holders: &[Holder],
) -> Vec<Broken> {
    let otherwise = held_as_named(record, core, the_box, holders);
    otherwise.into_iter().map(Broken::HeldOtherwise).collect()
}

/// `breaches` as `Broken`.
pub fn broken(breaches: Vec<Breach>) -> Vec<Broken> {
    breaches.into_iter().map(Broken::Rule).collect()
}

/// The breaches of the rules that hold after every step and, if `drained`,
/// after a drain, as `Broken`.
pub fn after_the_step(
    record: &Reading,
    core: &[ThreadId],
    host: ThreadId,
    drained: bool,
) -> Vec<Broken> {
    let breaches = if drained {
        rules::after_a_drain(record, core, host)
    } else {
        rules::after_any_step(record)
    };
    breaches.into_iter().map(Broken::Rule).collect()
}

/// The breaches of Q6, the host having let go of everything, trimmed and
/// drained, with every rule of a drain.
pub fn in_the_end(record: &Reading, core: &[ThreadId], host: ThreadId) -> Vec<Broken> {
    let mut breaches = rules::after_a_drain(record, core, host);
    breaches.extend(rules::in_the_end(record, core));
    breaches.into_iter().map(Broken::Rule).collect()
}

/// The breaches of Q11 once the core's drop returned, with every rule of
/// any step and Q6, which a session whose host dropped a request handle
/// without ending it meets only now.
pub fn when_the_drop_returned(record: &Reading, core: &[ThreadId]) -> Vec<Broken> {
    let mut breaches = rules::after_any_step(record);
    breaches.extend(rules::in_the_end(record, core));
    breaches.extend(rules::when_the_drop_returned(record, core));
    breaches.into_iter().map(Broken::Rule).collect()
}
