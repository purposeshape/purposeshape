//! The edited-snapshot comparison of a probe's trials and of the trials
//! nested in them (catalogue C14, and the fourth bullet of contract 6).
//! Every chain of trials under the probe's trials (`trial_tree`) is
//! compared, descending only below views that obey the requirement on
//! kinds (`requirement`). Each read of the chain's innermost trial that its
//! edited snapshot speaks for (`chain_reads`) must have seen what a fresh
//! core with no view answers at the read's place on that edited snapshot
//! (`EditedSnapshot::of_chain`), read as the probe reads a constraint.
//!
//! What a read saw is, in a probe's trial, the probe's log, which the core
//! under test told; in a trial nested in another, the reference
//! interpreter's trial, whose follow-or-defer choice is the core's rule and
//! is what this comparison witnesses; a read that trial halted on, passing
//! a ring to an opener outside it, saw that ring, a cycle. A compared read
//! flagged as not
//! depending on its own view must also have seen what a fresh core answers
//! on the enclosing chain's edited snapshot, the snapshot itself for a
//! probe's trial: the one direction of the flag contract 6 defines. Each
//! fresh core is `edited_snapshot::fresh_core`, on an empty store, so
//! nothing it answers comes from the core under test.
//!
//! One rule is added inside the comparison, the answer that stays. A
//! view-opener that an opener of the chain took in before its view
//! (`taken_in`), and that is not itself an opener of the chain, is held in
//! the chain's edited snapshot at what a fresh core answers there on the
//! edited snapshot of the links outside that opener's, the unedited
//! snapshot for the outermost; the outermost opener to take it in decides.
//! Worked out again under the inner supposition it could choose otherwise,
//! which the built rule does not do: nested_views'
//! `inner_solve_infeasible_under_all_but_one_outer_trial_is_found_by_the_outer_solve`
//! (len 48, k 2). A chain whose edit or hold declines, as a taken-in probe
//! does, is skipped.
//!
//! Two sights agree when equal or when both are failures, whatever the
//! failure's word. A read a fresh core answers `Failure::Cycle` where the
//! trial saw no failure rang in the edited snapshot and is not compared. A
//! read on a loop (`chain_reads::Read::on_loop`) is accepted where the
//! trial saw a failure; a value there must equal the edited snapshot's.
//!
//! The evidence that this is what a view means is weak; the reasons are in
//! the commit messages of task #11251.

use std::any::type_name;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::rc::Rc;

use reify_eval_core::{
    Answer, Declaration, Erased, Failure, Input, InputKey, Outcome, Path, Value,
};

use super::chain_reads::{self, Nesting, Read};
use super::dependence::depended;
use super::design::{Inputs, ModelPath, to_core};
use super::edited_snapshot::{EditedSnapshot, fresh_core, stayed};
use super::reach::Shape;
use super::reference::{Reference, Trial};
use super::requirement::obeys;
use super::taken_in::taken_in;
use super::trial_tree::{Chain, Link, chains};
use crate::probe::{Log, Saw, Sight};
use crate::toy;

/// Which snapshot a fresh core answered a read on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Against {
    /// The chain's edited snapshot.
    Edited,
    /// The enclosing chain's edited snapshot, the snapshot itself for a
    /// probe's trial, for a read flagged as not depending on its own view.
    Enclosing,
}

/// A read the innermost trial of a chain saw that differs from what a fresh
/// core answers.
#[derive(Debug, Clone, PartialEq)]
pub struct Contradiction {
    /// Each link's opener and the index of its trial, outermost first.
    pub chain: Vec<(ModelPath, usize)>,
    pub place: ModelPath,
    pub saw: Saw,
    pub against: Against,
    pub answer: Sight,
}

impl fmt::Display for Contradiction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let snapshot = match self.against {
            Against::Edited => "the chain's edited snapshot",
            Against::Enclosing => {
                "the enclosing chain's edited snapshot, the read being flagged not depended"
            }
        };
        let seer = if self.chain.len() == 1 {
            "the probe logged that it"
        } else {
            "the reference interpreter's trial"
        };
        let links: Vec<String> = self
            .chain
            .iter()
            .map(|(opener, trial)| format!("{opener:?} trial {trial}"))
            .collect();
        write!(
            f,
            "in the chain {}, {seer} read {:?} and saw {:?} (depended: {}); a fresh core with \
             no view answers {:?} there on {snapshot}",
            links.join(" > "),
            self.place,
            self.saw.sight,
            self.saw.depended,
            self.answer
        )
    }
}

/// Compares `log`, which the probe at `probe` answered on the snapshot of
/// `snapshot`, and the trials nested in the trials `reference` ran for it
/// there, with their chains' edited snapshots, and their reads flagged not
/// depended with the enclosing chains': the shapes the compared reads
/// reached, or the first read that differs.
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
    let mut edits = Edits {
        snapshot,
        edited: BTreeMap::new(),
        stays: BTreeMap::new(),
    };
    let mut shapes = BTreeSet::new();
    for chain in chains(reference, probe) {
        let (_, outer) = chain.links().split_last().expect("a chain has a link");
        if outer.iter().all(|link| obeys(link.trial, link.opener)) {
            shapes.extend(edits.compare(&chain, log)?);
        }
    }
    Ok(shapes)
}

/// How a read's sight and a fresh core's answer at its place compare.
enum Verdict {
    Agreed,
    /// On a loop, where the trial saw a failure.
    LoopAccepted,
    /// A ring in the snapshot the fresh core answered, where the trial saw
    /// no failure: not compared.
    Rang,
    Differs,
}

impl Verdict {
    fn of(saw: &Sight, answer: &Sight, on_loop: bool) -> Self {
        let failed = |sight: &Sight| matches!(sight, Sight::Failed(_));
        if on_loop && failed(saw) {
            Verdict::LoopAccepted
        } else if saw == answer || (failed(saw) && failed(answer)) {
            Verdict::Agreed
        } else if *answer == Sight::Failed(Failure::Cycle) && !failed(saw) {
            Verdict::Rang
        } else {
            Verdict::Differs
        }
    }
}

/// A chain's edited snapshot, and each opener it holds, with the index of
/// the link whose opener took it in.
struct Edited {
    snapshot: EditedSnapshot,
    held: BTreeMap<ModelPath, usize>,
}

/// Each link of a chain as its opener and the index of its trial,
/// outermost first: what names the chain.
type Named = Vec<(ModelPath, usize)>;

/// The edited snapshots of the chains under one probe, opened in
/// `snapshot`, and the answers that stay in them, each worked out once per
/// chain prefix.
struct Edits<'s> {
    snapshot: &'s Inputs,
    edited: BTreeMap<Named, Option<Rc<Edited>>>,
    stays: BTreeMap<(Named, ModelPath), Option<Declaration>>,
}

impl Edits<'_> {
    /// Compares the reads of `chain`'s innermost trial its edited snapshot
    /// speaks for, the probe's trials having logged `log`.
    fn compare(&mut self, chain: &Chain, log: &Log) -> Result<BTreeSet<Shape>, Box<Contradiction>> {
        let Some(edited) = self.of(chain) else {
            return Ok(BTreeSet::new());
        };
        let compared = chain_reads::compared(chain, &edited.snapshot, &edited.held);
        let mut shapes = compared.shapes;
        let seen = Seen::of(chain, log);
        let answers = sights_at(edited.snapshot.inputs().to_vec(), &compared.reads);
        let mut undepended = Vec::new();
        for (read, answer) in compared.reads.into_iter().zip(answers) {
            let saw = seen.at(&read);
            match Verdict::of(&saw.sight, &answer, read.on_loop) {
                Verdict::Rang => continue,
                Verdict::Differs => {
                    return Err(contradiction(chain, &read, saw, Against::Edited, answer));
                }
                Verdict::LoopAccepted => {
                    shapes.insert(Shape::EditedTrialLoopAccepted);
                }
                Verdict::Agreed => {}
            }
            shapes.extend(read.nesting.iter().copied().map(nesting_shape));
            if !saw.depended {
                undepended.push((read, saw));
            }
        }
        if !undepended.is_empty() {
            shapes.extend(self.enclosing(chain, undepended)?);
        }
        Ok(shapes)
    }

    /// Compares each of `undepended`, reads of `chain`'s innermost trial
    /// flagged as not depending on its own view, with the enclosing
    /// chain's edited snapshot.
    fn enclosing(
        &mut self,
        chain: &Chain,
        undepended: Vec<(Read, Saw)>,
    ) -> Result<Option<Shape>, Box<Contradiction>> {
        let inputs = match chain.enclosing() {
            None => to_core(self.snapshot),
            Some(enclosing) => match self.of(&enclosing) {
                Some(edited) => edited.snapshot.inputs().to_vec(),
                None => return Ok(None),
            },
        };
        let reads: Vec<Read> = undepended.iter().map(|(read, _)| read.clone()).collect();
        let mut compared = None;
        for ((read, saw), answer) in undepended.into_iter().zip(sights_at(inputs, &reads)) {
            match Verdict::of(&saw.sight, &answer, read.on_loop) {
                Verdict::Rang => {}
                Verdict::Differs => {
                    return Err(contradiction(chain, &read, saw, Against::Enclosing, answer));
                }
                Verdict::Agreed | Verdict::LoopAccepted => {
                    compared = Some(Shape::EditedTrialReadDidNotDepend);
                }
            }
        }
        Ok(compared)
    }

    /// The edited snapshot of `chain` and the openers it holds; none where
    /// the edit or a hold declines.
    fn of(&mut self, chain: &Chain) -> Option<Rc<Edited>> {
        let key = named(chain);
        if let Some(edited) = self.edited.get(&key) {
            return edited.clone();
        }
        let edited = self.edit(chain).map(Rc::new);
        self.edited.insert(key, edited.clone());
        edited
    }

    /// Works out the edited snapshot of `chain`: each view-opener an
    /// obeying link's opener took in, not itself an opener of the chain,
    /// held at the answer that stays, the outermost link taking it in
    /// deciding.
    fn edit(&mut self, chain: &Chain) -> Option<Edited> {
        let openers: BTreeSet<&ModelPath> = chain.links().iter().map(|link| link.opener).collect();
        let mut held = BTreeMap::new();
        let mut holding = Vec::new();
        for (at, link) in chain.links().iter().enumerate() {
            if !obeys(link.trial, link.opener) {
                continue;
            }
            for taken in taken_in(chain.ran_in(at), link.opener) {
                if openers.contains(&taken) || held.contains_key(&taken) {
                    continue;
                }
                holding.push((taken.clone(), self.stays(chain, at, &taken)?));
                held.insert(taken, at);
            }
        }
        let snapshot = EditedSnapshot::of_chain(self.snapshot, chain, &holding)?;
        Some(Edited { snapshot, held })
    }

    /// What `chain`'s edited snapshot holds of the view-opener at `opener`,
    /// which the opener of link `at` took in: what a fresh core answers
    /// there on the edited snapshot of the links outside it.
    fn stays(&mut self, chain: &Chain, at: usize, opener: &ModelPath) -> Option<Declaration> {
        let outside = outside(chain, at);
        let prefix = outside.as_ref().map(named).unwrap_or_default();
        let key = (prefix, opener.clone());
        if let Some(stays) = self.stays.get(&key) {
            return stays.clone();
        }
        let inputs = match &outside {
            None => to_core(self.snapshot),
            Some(outside) => self.of(outside)?.snapshot.inputs().to_vec(),
        };
        let mut core = fresh_core();
        let snapshot = core.snapshot(inputs);
        let stays = stayed(toy::answer_alone(&mut core, &snapshot, &opener.to_core()));
        self.stays.insert(key, stays.clone());
        stays
    }
}

/// The first `links` links of `chain`; none for no link.
fn outside<'r>(chain: &Chain<'r>, links: usize) -> Option<Chain<'r>> {
    let mut outside = chain.clone();
    while outside.depth() > links {
        outside = outside.enclosing()?;
    }
    Some(outside)
}

/// `chain`'s links, each as its opener and the index of its trial.
fn named(chain: &Chain) -> Named {
    let link_named = |link: &Link| (link.opener.clone(), link.index);
    chain.links().iter().map(link_named).collect()
}

/// The contradiction of `read`, which `chain`'s innermost trial saw as
/// `saw`, with `answer`, a fresh core's on the snapshot `against` names.
fn contradiction(
    chain: &Chain,
    read: &Read,
    saw: Saw,
    against: Against,
    answer: Sight,
) -> Box<Contradiction> {
    Box::new(Contradiction {
        chain: named(chain),
        place: read.place.clone(),
        saw,
        against,
        answer,
    })
}

/// The census shape of a compared read that met `nesting`.
fn nesting_shape(nesting: Nesting) -> Shape {
    match nesting {
        Nesting::ThreeViewsDeep => Shape::EditedTrialThreeViewsDeep,
        Nesting::ReachedFollower => Shape::EditedTrialReachedFollower,
        Nesting::ReachedDeferredFromTwoViews => Shape::EditedTrialReachedDeferredFromTwoViews,
        Nesting::ReachedHeldOpener => Shape::EditedTrialAnswerStayed,
    }
}

/// What the innermost trial of a chain saw at its reads: a probe's trial,
/// the reads its probe logged; a trial nested in another, the reference
/// interpreter's trial and the places that depended on its own
/// substitution.
enum Seen<'a> {
    Logged(&'a [Saw]),
    Nested {
        trial: &'a Trial,
        own: BTreeSet<ModelPath>,
    },
}

impl<'a> Seen<'a> {
    fn of(chain: &Chain<'a>, log: &'a Log) -> Self {
        let innermost = chain.innermost();
        if chain.depth() == 1 {
            return Seen::Logged(&log.0[innermost.index]);
        }
        let trial = innermost.trial;
        let own = depended(trial.reference(), &trial.own_seeds());
        Seen::Nested { trial, own }
    }

    /// What the trial saw at `read`. A nested trial with no answer there
    /// halted on the read, passing a ring to an opener outside it, which
    /// answers it as a cycle: that ring is what the read saw.
    fn at(&self, read: &Read) -> Saw {
        match self {
            Seen::Logged(reads) => {
                let saw = reads.get(read.constraint);
                saw.expect("a probe logs a read of each constraint").clone()
            }
            Seen::Nested { trial, own } => {
                let ring = || Sight::Failed(Failure::Cycle);
                let sight = trial.sight_at(&read.place).unwrap_or_else(ring);
                Saw::of(sight, own.contains(&read.place))
            }
        }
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

pub(super) mod tests;
