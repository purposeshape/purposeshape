//! The edited-snapshot comparison of a probe's trials (catalogue C14, and
//! the fourth bullet of contract 6). For each trial a probe ran in a
//! snapshot, each read its edited snapshot speaks for
//! (`single_view_reads`) must have seen what a fresh core with no view
//! answers at the read's place on that edited snapshot
//! (`edited_snapshot`), read as the probe reads a constraint. A compared
//! read the probe flagged as not depending on its view must also have
//! seen what a fresh core answers there on the unedited snapshot: that is
//! the one direction of the flag contract 6 defines. Each fresh core is
//! `edited_snapshot::fresh_core`, on an empty store, so nothing it answers
//! comes from the core under test.

use std::any::type_name;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use reify_eval_core::{Answer, Erased, Failure, Input, InputKey, Outcome, Path, Value};

use super::design::{Inputs, ModelPath, to_core};
use super::edited_snapshot::{EditedSnapshot, fresh_core};
use super::reach::Shape;
use super::reference::Reference;
use super::single_view_reads::{Read, compared};
use crate::probe::{Log, Saw, Sight};
use crate::toy;

/// Which snapshot a fresh core answered a read on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Against {
    /// The trial's edited snapshot.
    Edited,
    /// The snapshot itself, for a read flagged as not depending.
    Unedited,
}

/// A read a probe logged that differs from what a fresh core answers.
#[derive(Debug, Clone, PartialEq)]
pub struct Contradiction {
    pub probe: ModelPath,
    pub trial: usize,
    pub place: ModelPath,
    pub saw: Saw,
    pub against: Against,
    pub answer: Sight,
}

impl fmt::Display for Contradiction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let snapshot = match self.against {
            Against::Edited => "the trial's edited snapshot",
            Against::Unedited => "the unedited snapshot, the read being flagged not depended",
        };
        write!(
            f,
            "the probe at {:?}, in trial {}, read {:?} and saw {:?} (depended: {}); a fresh core \
             with no view answers {:?} there on {snapshot}",
            self.probe, self.trial, self.place, self.saw.sight, self.saw.depended, self.answer
        )
    }
}

/// Compares `log`, which the probe at `probe` answered on the snapshot of
/// `snapshot`, with the edited snapshots of the trials `reference` ran for
/// it there, and its reads flagged not depended with the snapshot itself:
/// the shapes the compared reads reached, or the first read that differs.
///
/// # Panics
///
/// Where `log` holds another number of trials than `reference` ran for the
/// probe: each trial is compared with the one the reference ran beside it.
pub fn compare(
    snapshot: &Inputs,
    reference: &Reference,
    probe: &ModelPath,
    log: &Log,
) -> Result<BTreeSet<Shape>, Box<Contradiction>> {
    let trials = reference.trials(probe);
    assert_eq!(
        log.0.len(),
        trials.len(),
        "the probe at {probe:?} logged {} trials where the reference ran {}",
        log.0.len(),
        trials.len()
    );
    let mut shapes = BTreeSet::new();
    let mut undepended = Vec::new();
    for (trial_at, (trial, sights)) in trials.iter().zip(&log.0).enumerate() {
        let Some(edited) = EditedSnapshot::of(snapshot, trial) else {
            continue;
        };
        let compared = compared(trial, probe, &edited);
        let answers = sights_at(edited.inputs().to_vec(), &compared.reads);
        for (read, answer) in compared.reads.into_iter().zip(answers) {
            let saw = sights
                .get(read.constraint)
                .expect("a probe logs a read of each constraint")
                .clone();
            let read = Logged {
                trial: trial_at,
                read,
                saw,
            };
            read.against(probe, Against::Edited, answer)?;
            if !read.saw.depended {
                undepended.push(read);
            }
        }
        shapes.extend(compared.shapes);
    }
    if !undepended.is_empty() {
        shapes.insert(Shape::EditedTrialReadDidNotDepend);
        let reads: Vec<Read> = undepended
            .iter()
            .map(|logged| logged.read.clone())
            .collect();
        for (read, answer) in undepended.iter().zip(sights_at(to_core(snapshot), &reads)) {
            read.against(probe, Against::Unedited, answer)?;
        }
    }
    Ok(shapes)
}

/// A compared read of one trial, with what the probe logged for it.
struct Logged {
    trial: usize,
    read: Read,
    saw: Saw,
}

impl Logged {
    /// Nothing where the probe saw `answer`, which a fresh core answered on
    /// the snapshot `against` names; the contradiction otherwise.
    fn against(
        &self,
        probe: &ModelPath,
        against: Against,
        answer: Sight,
    ) -> Result<(), Box<Contradiction>> {
        if self.saw.sight == answer {
            return Ok(());
        }
        Err(Box::new(Contradiction {
            probe: probe.clone(),
            trial: self.trial,
            place: self.read.place.clone(),
            saw: self.saw.clone(),
            against,
            answer,
        }))
    }
}

/// What a fresh core answers at the place of each of `reads` on the
/// snapshot of `inputs`, asked in one request, each as the probe sees a
/// constraint.
fn sights_at(inputs: Vec<(InputKey, Input)>, reads: &[Read]) -> Vec<Sight> {
    let places: Vec<Path> = reads.iter().map(|read| read.place.to_core()).collect();
    let asked: BTreeSet<&Path> = places.iter().collect();
    if asked.is_empty() {
        return Vec::new();
    }
    let mut core = fresh_core();
    let snapshot = core.snapshot(inputs);
    let asked: Vec<&Path> = asked.into_iter().collect();
    let answers = toy::answers_to(&mut core, &snapshot, &asked);
    let seen: BTreeMap<&Path, Sight> = asked
        .iter()
        .copied()
        .zip(answers.into_iter().map(sight))
        .collect();
    places.iter().map(|place| seen[place].clone()).collect()
}

/// `answer` as a probe's read of an i64 sees it: where the value is
/// another probe's log, that log, and a value of any other type a wrong
/// type naming both (contract 2.3).
///
/// # Panics
///
/// On a pending answer: no toy kind fails outside the inputs on an
/// ungated kernel; and on an intermediate one, which is never compared.
pub(crate) fn sight(answer: Answer<Erased>) -> Sight {
    let value = match answer {
        Answer::Final(Outcome::Value(value)) => value,
        Answer::Final(Outcome::Absent) => return Sight::Absent,
        Answer::Final(Outcome::Failure(failure)) => return Sight::Failed(failure),
        Answer::Pending { failure, .. } => {
            panic!("a fresh core left a compared read pending: {failure:?}")
        }
        Answer::Intermediate(outcome) => {
            panic!("an intermediate answer is never compared: {outcome:?}")
        }
    };
    let found = <Erased as Value>::type_name(&*value);
    let value = Outcome::Value(value);
    if let Outcome::Value(int) = value.clone().downcast::<i64>() {
        return Sight::Int(*int);
    }
    match value.downcast::<Log>() {
        Outcome::Value(log) => Sight::Log(Log::clone(&log)),
        _ => Sight::Failed(Failure::WrongType {
            expected: type_name::<i64>(),
            found,
        }),
    }
}

mod tests;
