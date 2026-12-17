//! What a run's plain reads were given, as a kind is shown them when the
//! debug mode asks it whether a result returned again is within its
//! tolerance of a cold one (`Kind::within_tolerance`, contract 5.6).

use crate::outcome::{Erased, Outcome, Value};
use crate::wanted::Wanted;

/// The answers a run's plain reads, in its own state, were given: each
/// read's items with the outcomes the core replied, in the order the run
/// made them. A read through a view is not among them.
pub struct ReadAnswers<'a> {
    reads: Vec<(&'a [Wanted], &'a [Outcome<Erased>])>,
}

impl<'a> ReadAnswers<'a> {
    /// The answers of `reads`, each a plain read's items and the outcomes
    /// replied to it, in order.
    pub(crate) fn new(reads: Vec<(&'a [Wanted], &'a [Outcome<Erased>])>) -> Self {
        Self { reads }
    }

    /// The outcome the run was given for `wanted`, typed as `Cx::read`
    /// types one: a value of another type is a failure naming both types.
    /// None where the run never read `wanted` in its own state.
    pub fn outcome<T: Value>(&self, wanted: &Wanted) -> Option<Outcome<T>> {
        self.reads.iter().find_map(|(asked, replied)| {
            let at = asked.iter().position(|item| item == wanted)?;
            replied.get(at).map(|outcome| outcome.clone().downcast())
        })
    }
}
