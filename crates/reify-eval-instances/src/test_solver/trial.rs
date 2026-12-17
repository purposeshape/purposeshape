//! The test solver's trials (PRD 5.6's starting form): one view per tuple
//! of candidate values, each supposing the owner's present unknowns to hold
//! the tuple's values. Through it the walk reads the verdict of each
//! constraint the owner's problem lists, a forall block's per element; the
//! same for each instance below the owner that is present, a sub or an
//! element of a collection, found through its own problem read through the
//! view; the same for each instance made by a constraint read or by a
//! cell of the instance a verdict is about; and the same for each instance
//! made by a call holding one of the constructor `auto`s a visited
//! instance's problem lists, which takes that unknown in as its argument
//! as a sub given `auto` does (PRD 5.6 item 1), once the cell holding the
//! call is read. A cell read from outside the owner, through the writer,
//! is not walked, nor is an instance a cell opens, and the owner's summary
//! is never read.
//!
//! A tuple is taken when no read that depended on what the view supposes
//! is violated, undetermined (its presence included) or failed; a read
//! that answers absent is skipped. Each instance is visited once, however
//! many reads find it. The walk ends through the guards and counts the
//! view answers. Each view is dropped before the next opens.

use std::collections::HashSet;
use std::sync::Arc;

use reify_eval_core::{Cx, Kind, Ref, Step};
use reify_ir::Value;

use crate::cell_result::CellResult;
use crate::core_seam::{Read, Trial};
use crate::declarations::{INSTANCE, MadeList};
use crate::elements::Elements;
use crate::forall_block::{BlockElements, ForallBlockKind};
use crate::forall_values::{BlockValues, ForallValuesKind};
use crate::problem::{ChildInstances, ConstraintShape, Problem, UnknownAt};
use crate::step_map;
use crate::verdict::{Verdict, VerdictState};

/// The ref of the node at `steps` below the solve's instance.
pub(super) fn below_instance<'a>(steps: impl IntoIterator<Item = &'a Step>) -> Ref {
    steps
        .into_iter()
        .fold(Ref::binding(INSTANCE), |at, step| at.step(step.clone()))
}

/// The first of `tuples` under which every read of the walk lets it be
/// taken, each tuple supposing the unknown at each of `unknowns` to hold
/// its value at that position; none where none does.
pub(super) async fn first_holding(
    cx: &Cx,
    owner: &Problem,
    unknowns: &[Step],
    tuples: Vec<Vec<Value>>,
) -> Option<Vec<Value>> {
    for tuple in tuples {
        let trial = Trial::of_cells(
            cx,
            unknowns
                .iter()
                .zip(&tuple)
                .map(|(step, value)| {
                    (
                        below_instance([step]),
                        CellResult::new(value.clone(), None, &[]),
                    )
                })
                .collect(),
        );
        if Walk::new(&trial).holds(owner).await {
            return Some(tuple);
        }
    }
    None
}

/// What one read through a trial says to the walk.
enum Seen<T> {
    /// A value, and whether it depended on the trial.
    Value(Arc<T>, bool),
    /// Nothing to read further: absent, or failed or of undetermined
    /// presence on a read that did not depend on the trial.
    Nothing,
    /// Failed, or of undetermined presence, on a read that depended on
    /// the trial: the tuple is not taken.
    Rejects,
}

/// One trial's walk: the instances still to visit, and every instance
/// found so far, each by its steps below the owner.
struct Walk<'t, 'cx> {
    trial: &'t Trial<'cx>,
    pending: Vec<Vec<Step>>,
    found: HashSet<Vec<Step>>,
}

impl<'t, 'cx> Walk<'t, 'cx> {
    fn new(trial: &'t Trial<'cx>) -> Self {
        Self {
            trial,
            pending: Vec::new(),
            found: HashSet::new(),
        }
    }

    /// Leaves each of `instances` to visit that no read found before.
    fn found(&mut self, instances: impl IntoIterator<Item = Vec<Step>>) {
        for at in instances {
            if self.found.insert(at.clone()) {
                self.pending.push(at);
            }
        }
    }

    /// Whether every read lets the trial's tuple be taken: the owner's,
    /// whose problem is `owner`, and those of every instance found below.
    async fn holds(mut self, owner: &Problem) -> bool {
        if !self.instance_holds(&[], owner).await {
            return false;
        }
        while let Some(at) = self.pending.pop() {
            let problem = match self
                .read::<Problem>(&joined(&at, [&step_map::problem()]))
                .await
            {
                Seen::Value(problem, _) => problem,
                Seen::Nothing => continue,
                Seen::Rejects => return false,
            };
            if !self.instance_holds(&at, &problem).await {
                return false;
            }
        }
        true
    }

    /// Whether the constraints of the instance at `at`, whose problem is
    /// `problem`, let the tuple be taken; the instances below it, and those
    /// its constraints and the cells they read made, are left to visit.
    async fn instance_holds(&mut self, at: &[Step], problem: &Problem) -> bool {
        for constraint in &problem.constraints {
            let constraint_at = joined(at, [&constraint.at]);
            let verdicts = match constraint.shape {
                ConstraintShape::Verdict => vec![constraint_at],
                ConstraintShape::OverCollection => {
                    match self.read::<BlockElements>(&constraint_at).await {
                        Seen::Value(block, _) => {
                            block_verdicts(&constraint_at, ForallBlockKind::steps(&block))
                        }
                        Seen::Nothing => continue,
                        Seen::Rejects => return false,
                    }
                }
                ConstraintShape::OverValues => {
                    match self.read::<BlockValues>(&constraint_at).await {
                        Seen::Value(block, _) => {
                            block_verdicts(&constraint_at, ForallValuesKind::steps(&block))
                        }
                        Seen::Nothing => continue,
                        Seen::Rejects => return false,
                    }
                }
            };
            for verdict in verdicts {
                if !self.verdict_holds(at, verdict).await {
                    return false;
                }
            }
        }
        if !self.made_by_autos_found(at, problem).await {
            return false;
        }
        self.children_found(at, problem).await
    }

    /// Leaves to visit each instance made by a call holding one of the
    /// constructor `auto`s the problem of the instance at `at` lists, once
    /// the cell whose unit holds that call is read, as a verdict about it
    /// reads it; `false` where that cell rejects the tuple. A trial that
    /// reached the cell only through what it made left it to run again at
    /// a second place (scenario H6).
    async fn made_by_autos_found(&mut self, at: &[Step], problem: &Problem) -> bool {
        let made: Vec<Vec<Step>> = problem
            .unknowns
            .iter()
            .filter_map(|unknown| match &unknown.at {
                UnknownAt::Argument(site) => step_map::made_by(site),
                UnknownAt::Member(_) => None,
            })
            .collect();
        for steps in made {
            let (_, maker) = steps
                .split_last()
                .expect("an instance made is a step below its maker");
            match self.read::<CellResult>(&joined(at, maker)).await {
                Seen::Value(..) => self.found([joined(at, &steps)]),
                Seen::Nothing => {}
                Seen::Rejects => return false,
            }
        }
        true
    }

    /// Whether the verdict at `verdict`, of the instance at `at`, lets the
    /// tuple be taken; what it, and the cells of that instance it is
    /// about, made are left to visit.
    async fn verdict_holds(&mut self, at: &[Step], verdict: Vec<Step>) -> bool {
        let read = match self.read::<Verdict>(&verdict).await {
            Seen::Value(read, depended) => {
                if depended && read.state != VerdictState::Satisfied {
                    return false;
                }
                read
            }
            Seen::Nothing => return true,
            Seen::Rejects => return false,
        };
        let about = read
            .about
            .iter()
            .filter(|about| about.binding_name() == INSTANCE)
            .map(|about| joined(at, about.steps()));
        for maker in [verdict].into_iter().chain(about) {
            let list = joined(&maker, [&step_map::made_list()]);
            match self.read::<MadeList>(&list).await {
                Seen::Value(made, _) => {
                    self.found(made.0.iter().map(|step| joined(&maker, [step])))
                }
                Seen::Nothing => {}
                Seen::Rejects => return false,
            }
        }
        true
    }

    /// Leaves each instance the problem of the instance at `at` declares
    /// as a child to visit, a sub, a connector or each element of a
    /// collection, each through its own step; `false` where a collection's
    /// elements reject the tuple.
    async fn children_found(&mut self, at: &[Step], problem: &Problem) -> bool {
        for child in &problem.children {
            let child_at = joined(at, [&child.at]);
            if let ChildInstances::One { .. } = child.instances {
                self.found([child_at]);
                continue;
            }
            match self.read::<Elements>(&child_at).await {
                Seen::Value(elements, _) => self.found(
                    elements
                        .steps()
                        .map(|element| joined(&child_at, [&element])),
                ),
                Seen::Nothing => {}
                Seen::Rejects => return false,
            }
        }
        true
    }

    async fn read<T: reify_eval_core::Value>(&self, at: &[Step]) -> Seen<T> {
        match self.trial.read::<T>(&below_instance(at)).await {
            (Read::Value(value), depended) => Seen::Value(value, depended),
            (Read::Absent, _) => Seen::Nothing,
            (Read::PresenceUndetermined(_) | Read::Failed, true) => Seen::Rejects,
            (Read::PresenceUndetermined(_) | Read::Failed, false) => Seen::Nothing,
        }
    }
}

fn joined<'a>(at: &'a [Step], then: impl IntoIterator<Item = &'a Step>) -> Vec<Step> {
    at.iter().chain(then).cloned().collect()
}

/// The verdict of each element of the block at `block`, which declares
/// children at `steps`: every one but its summary.
fn block_verdicts(block: &[Step], steps: impl Iterator<Item = Step>) -> Vec<Vec<Step>> {
    steps
        .filter(|step| *step != step_map::summary())
        .map(|step| joined(block, [&step]))
        .collect()
}
