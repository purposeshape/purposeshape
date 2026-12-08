//! What a body returns: an outcome with what the body claims of it, or a
//! failure of its own work outside the inputs, which is not an outcome
//! (contract 9).

use crate::failure::OutsideFailure;
use crate::outcome::{Erased, Outcome, Value};

/// A body's outcome with its claim of determinism (contract 5.6, O8), or
/// a failure outside the inputs.
pub enum Produced<T: ?Sized> {
    /// The body claims that running it again on the same reads gives the
    /// same bits.
    Deterministic(Outcome<T>),
    /// The body makes no such claim: what it gives may differ from run to
    /// run, as a tolerant or warm-started computation's may.
    NotDeterministic(Outcome<T>),
    Outside(OutsideFailure),
}

/// Whether a result was claimed deterministic (contract 5.6). An outcome
/// with no claim, as an ending the core imposes on a run, is not
/// deterministic: that is the contract's default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Claim {
    Deterministic,
    #[default]
    NotDeterministic,
}

impl<T: Value> Produced<T> {
    pub(crate) fn erase(self) -> Produced<Erased> {
        match self {
            Produced::Deterministic(outcome) => Produced::Deterministic(outcome.erase()),
            Produced::NotDeterministic(outcome) => Produced::NotDeterministic(outcome.erase()),
            Produced::Outside(failure) => Produced::Outside(failure),
        }
    }
}

impl Produced<Erased> {
    /// The outcome with its claim, or the failure outside the inputs.
    pub(crate) fn claimed(self) -> Result<(Outcome<Erased>, Claim), OutsideFailure> {
        match self {
            Produced::Deterministic(outcome) => Ok((outcome, Claim::Deterministic)),
            Produced::NotDeterministic(outcome) => Ok((outcome, Claim::NotDeterministic)),
            Produced::Outside(failure) => Err(failure),
        }
    }
}
