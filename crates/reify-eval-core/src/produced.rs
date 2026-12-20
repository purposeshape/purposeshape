//! What a body returns: an outcome with what the body claims of it, or a
//! failure of its own work outside the inputs, which is not an outcome
//! (contract 9).

use crate::failure::OutsideFailure;
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::outcome::{Erased, Outcome, Value};

/// A body's outcome with its claim of determinism (contract 5.6, O8), or
/// a failure outside the inputs. A view-opener whose trials took a result
/// that is not deterministic, or one whose run asked for last time, given
/// something or not, is not deterministic, whatever its body claims (as
/// ruled, esc-10573-3): the core files its result as not claimed
/// deterministic. A run that asked and was given nothing ran cold and
/// keeps its own body's claim; one that used what it was given does not.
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
/// deterministic: that is the contract's default. Neither is a
/// view-opener's result where its trials took a result that is not, or
/// one whose run asked for last time, whatever its body claims.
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

impl Fingerprinted for Claim {
    fn describe(&self, canon: &mut Canon) -> Described {
        canon.tag(match self {
            Claim::Deterministic => "deterministic",
            Claim::NotDeterministic => "not deterministic",
        });
        Ok(())
    }
}
