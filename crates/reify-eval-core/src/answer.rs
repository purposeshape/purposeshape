//! What the host is told about a demanded path, by freshness (contract 9):
//! a final outcome; an intermediate one, shown while a partial result is
//! being worked on; or that the answer is pending because of a failure
//! outside the inputs, with the last final result its path had.

use crate::failure::OutsideFailure;
use crate::outcome::{Erased, Outcome, Value};

#[derive(Debug, PartialEq)]
pub enum Answer<T: ?Sized> {
    /// The path's answer in its snapshot (contract 4.4).
    Final(Outcome<T>),
    /// An outcome computed from a partial result, shown until the final
    /// answer is told. It is stored nowhere.
    Intermediate(Outcome<T>),
    /// The core gave the path up for `failure`, which does not follow from
    /// the inputs. `last` is the last final result the path had, for
    /// display: the most recent final answer the core gave there in any
    /// snapshot of the session, outside any view; none where there is none
    /// or its result is gone. A request told this still demands the path,
    /// and is told its final answer when its snapshot comes to have one,
    /// but not the intermediate answers on the way; the core starts no
    /// work for it on that account (contract 9, as ruled, esc-10574-4).
    Pending {
        last: Option<Outcome<T>>,
        failure: OutsideFailure,
    },
}

impl<T: ?Sized> Clone for Answer<T> {
    fn clone(&self) -> Self {
        match self {
            Answer::Final(outcome) => Answer::Final(outcome.clone()),
            Answer::Intermediate(outcome) => Answer::Intermediate(outcome.clone()),
            Answer::Pending { last, failure } => Answer::Pending {
                last: last.clone(),
                failure: failure.clone(),
            },
        }
    }
}

impl Answer<Erased> {
    /// The same answer typed as `T`, by the same rule as a body's read.
    pub fn downcast<T: Value>(self) -> Answer<T> {
        match self {
            Answer::Final(outcome) => Answer::Final(outcome.downcast()),
            Answer::Intermediate(outcome) => Answer::Intermediate(outcome.downcast()),
            Answer::Pending { last, failure } => Answer::Pending {
                last: last.map(Outcome::downcast),
                failure,
            },
        }
    }
}
