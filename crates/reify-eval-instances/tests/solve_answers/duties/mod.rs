//! The duties the solver under test owes on one level in one context,
//! each judged on what one run said, or on several runs together:
//!
//! 1. true of the problem (`answers`): each unknown's answer is the
//!    definition's for its part;
//! 2. the harm, directly (`harm`): a part decided whole fits at exactly
//!    the decided values, no listed candidate that fits is better, and
//!    each of its constraints is, in the solver's own final state, in the
//!    state the literal form at those values shows;
//! 3. tried whole, 4. one decider, 7. parts, 8. quiet (`agreement`);
//! 5. nesting and 6. order (`same`).
//!
//! A broken duty is one message that lets a reader replay the case by
//! hand: the case, its level and context, the orders, the unknown, what
//! the solver said and what the judge expected, and the source written
//! with `auto` with every list.

pub mod agreement;
pub mod answers;
pub mod harm;
pub mod same;
pub mod shown;

use reify_ir::Value;

use crate::case::{Case, Context};
use crate::definition::PartAnswer;
use crate::design::{Design, Literal};
use crate::evidence::PartEvidence;
use crate::program::path;
use crate::solver::{Said, UnknownSaid};

/// The level in its context that the duties judge.
pub struct Scene<'s> {
    pub case: &'s Case,
    pub context: &'s Context,
    pub design: &'s Design,
}

/// One part with the definition's answer for it.
pub struct ExpectedPart {
    /// The part's unknowns, by position among the present unknowns.
    pub positions: Vec<usize>,
    pub evidence: PartEvidence,
    pub answer: PartAnswer,
    /// The unknowns of the groups that hold the part, by index into the
    /// design's list.
    pub group: Vec<usize>,
}

impl Scene<'_> {
    /// The broken `duty`, in the run `order`, for the unknown `slot`.
    pub fn broke(&self, duty: &str, order: &str, slot: &str, said: &str, expected: &str) -> String {
        format!(
            "{duty}: {}, orders: {order}; `{slot}`: the solver said {said}; the judge expected {expected}\n{}",
            self.case.describe(self.context),
            self.case.replay(self.context)
        )
    }

    /// What `said` recorded for the design's unknown `u`.
    pub fn of<'r>(&self, said: &'r Said, u: usize) -> &'r UnknownSaid {
        let at = path(self.design.unknowns[u].at);
        said.unknowns
            .iter()
            .find(|unknown| unknown.unknown.at == at)
            .unwrap_or_else(|| panic!("every unknown of the level is asked, `{at}` too"))
    }

    pub fn slot(&self, u: usize) -> &'static str {
        self.design.unknowns[u].slot
    }

    pub fn literal(&self, u: usize, position: usize) -> Literal {
        self.design.unknowns[u].values[position]
    }
}

/// Whether `value` is `literal`, a real within `tolerance` of it.
pub fn is_literal(value: &Value, literal: Literal, tolerance: f64) -> bool {
    within(value, &literal.value(), tolerance)
}

/// Whether two values are one: two reals within `tolerance`, anything
/// else equal.
pub fn within(left: &Value, right: &Value, tolerance: f64) -> bool {
    match (left, right) {
        (
            Value::Scalar {
                si_value: a,
                dimension: da,
            },
            Value::Scalar {
                si_value: b,
                dimension: db,
            },
        ) => da == db && (a - b).abs() <= tolerance,
        (Value::Real(a), Value::Real(b)) => (a - b).abs() <= tolerance,
        _ => left == right,
    }
}

/// The SI number of a real value.
pub fn real(value: &Value) -> Option<f64> {
    match value {
        Value::Scalar { si_value, .. } => Some(*si_value),
        Value::Real(real) => Some(*real),
        _ => None,
    }
}
