//! The proposal interface (docs/prds/solve-on-the-core.md section 5.5 step
//! 3): what a search proposes for a part. Only a trial accepts, so a
//! search's claim is never an answer: the body tries each proposal once,
//! in the order given, and acceptance alone judges it (5.5 step 5). The
//! reference ([`crate::reference::Reference`]) is the one search built;
//! leaf λ (#11848) widens the interface for searches that are told what
//! each trial showed (PRD section 15, point 4).

use reify_ir::Value;

/// A search: the candidates it proposes for a part, each one value per
/// unknown of the part in the part's order, in a fixed order.
pub(crate) trait Search: 'static {
    /// The candidates proposed for a part whose unknowns have the listed
    /// values `lists`, one list per unknown in the part's order.
    fn proposals(lists: &[Vec<Value>]) -> Vec<Vec<Value>>;
}
