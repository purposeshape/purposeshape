//! A unit driven to its end on the core (PRD 5.5): each need of its rounds
//! is answered by one batched read of the cells it names, with the
//! declarations of the instances it makes, whose values are then read
//! below the unit's own place (`core_seam::read_and_make`). The cell kind,
//! the constraint kind and the forall-values kind share it, and each
//! decides what its result is.
//!
//! Once the rounds end, however they end, a node whose rounds made
//! anything declares the list of what it made, `/made`, each instance by
//! its step in the order made (design 15.1, rule B); one that made nothing
//! declares none.

use reify_eval_core::{Cx, Ref, Step};
use reify_eval_source::Unit;

use super::rounds::{Next, Rounds, UnitEnd};
use crate::core_seam::{self, Declared};
use crate::declarations::{self, MadeList};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::step_map;

/// How a unit's rounds ended.
pub(crate) enum Ended {
    Finished(Box<UnitEnd>),
    /// Blocked by what it read at the ref, which failed.
    Blocked(Ref),
    /// The unit asks something no kind evaluates yet.
    Unsupplied(Unbuilt),
    /// The unit asks something this crate refuses.
    Failed(InstanceFailure),
}

pub(crate) async fn run(cx: &Cx, unit: &Unit) -> Ended {
    let mut made = Vec::new();
    let ended = to_the_end(cx, unit, &mut made).await;
    if !made.is_empty() {
        let list = MadeList(made);
        core_seam::declare::<MadeList>(cx, step_map::made_list(), declarations::made_list(&list))
            .await;
    }
    ended
}

/// Drives the unit's rounds to their end, adding the step of each instance
/// they make to `made`, in the order made.
async fn to_the_end(cx: &Cx, unit: &Unit, made: &mut Vec<Step>) -> Ended {
    let mut rounds = Rounds::new(unit);
    loop {
        match rounds.next() {
            Next::Need(need) => {
                let children: Vec<Declared> = need
                    .makes
                    .iter()
                    .map(|make| Declared {
                        step: make.step(),
                        declaration: make.declaration(),
                        value_at: make.value_at(),
                    })
                    .collect();
                made.extend(children.iter().map(|child| child.step.clone()));
                let (read, values) = core_seam::read_and_make(cx, &need.reads, children).await;
                rounds.answer(read, values);
            }
            Next::Finished(end) => return Ended::Finished(end),
            Next::Blocked(at) => return Ended::Blocked(at),
            Next::Unsupplied(unbuilt) => return Ended::Unsupplied(unbuilt),
            Next::Failed(failure) => return Ended::Failed(failure),
        }
    }
}
