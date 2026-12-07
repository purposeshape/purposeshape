//! A unit driven to its end on the core (PRD 5.5): each need of its rounds
//! is answered by one batched read of the cells it names, with the
//! declarations of the instances it makes, whose values are then read
//! below the unit's own place (`core_seam::read_and_make`). The cell kind,
//! the constraint kind and the forall-values kind share it, and each
//! decides what its result is.

use reify_eval_core::{Cx, Ref};
use reify_eval_source::Unit;

use super::rounds::{Next, Rounds, UnitEnd};
use crate::core_seam::{self, Declared};
use crate::failure::{InstanceFailure, Unbuilt};

/// How a unit's rounds ended.
pub(crate) enum Ended {
    Finished(UnitEnd),
    /// Blocked by what it read at the ref, which failed.
    Blocked(Ref),
    /// The unit asks something no kind evaluates yet.
    Unsupplied(Unbuilt),
    /// The unit asks something this crate refuses.
    Failed(InstanceFailure),
}

pub(crate) async fn run(cx: &Cx, unit: &Unit) -> Ended {
    let mut rounds = Rounds::new(unit);
    loop {
        match rounds.next() {
            Next::Need(need) => {
                let children = need
                    .makes
                    .iter()
                    .map(|make| Declared {
                        step: make.step(),
                        declaration: make.declaration(),
                        value_at: make.value_at(),
                    })
                    .collect();
                let (read, made) = core_seam::read_and_make(cx, &need.reads, children).await;
                rounds.answer(read, made);
            }
            Next::Finished(end) => return Ended::Finished(end),
            Next::Blocked(at) => return Ended::Blocked(at),
            Next::Unsupplied(unbuilt) => return Ended::Unsupplied(unbuilt),
            Next::Failed(failure) => return Ended::Failed(failure),
        }
    }
}
