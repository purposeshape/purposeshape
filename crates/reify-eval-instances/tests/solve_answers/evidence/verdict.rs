//! A trial's typed readings turned into the contract's data for one part:
//! each start of a gap or failure becomes a cause, which the part can
//! affect where the relation says what its unknowns reach can affect the
//! place.

use reify_core::InstancePath;

use crate::definition::{Cause, TermShown, Verdict};
use crate::evidence::read::{Start, State, TermRead};

/// `state` as a verdict, each start judged by `can_affect`.
pub fn verdict(state: &State, can_affect: &mut dyn FnMut(&InstancePath) -> bool) -> Verdict {
    match state {
        State::Satisfied => Verdict::Satisfied,
        State::Violated => Verdict::Violated,
        State::Absent => Verdict::Absent,
        State::Undetermined(starts) => Verdict::Undetermined(causes(starts, can_affect)),
        State::Failed(starts) => Verdict::Failed(causes(starts, can_affect)),
    }
}

fn causes(starts: &[Start], can_affect: &mut dyn FnMut(&InstancePath) -> bool) -> Vec<Cause> {
    starts
        .iter()
        .map(|start| Cause {
            at: start.at,
            part_can_affect: can_affect(&start.place),
        })
        .collect()
}

/// A term's readings over the part's candidates, in their order, as the
/// contract shows them. Whether the part can affect a term with no value is
/// read from the trials, not from the relation: with no value under every
/// candidate it cannot, with no value under some only it can.
pub fn terms_shown(reads: &[&TermRead]) -> Vec<TermShown> {
    let without = reads
        .iter()
        .filter(|read| matches!(read, TermRead::NoValue))
        .count();
    let part_can_affect = without < reads.len();
    reads
        .iter()
        .map(|read| match read {
            TermRead::Value { number, .. } => TermShown::Value(*number),
            TermRead::Absent => TermShown::Absent,
            TermRead::NoValue => TermShown::Undetermined { part_can_affect },
        })
        .collect()
}
