//! What the nodes of a solve answer besides a decision (PRD 5.4, 5.11): the
//! planning node's groups, a solve's decision for each unknown, and a
//! report node's report. Each names an unknown below the solve's instance
//! ([`UnknownName`]), so how an instance is laid out stays this crate's.
//!
//! Leaf δ builds the planning node, ε₂ the solve and η the report; leaf ζ
//! adds each part's ranks to the solve's result (5.8).

use reify_core::PathStep;
use reify_eval_core::Hash128;

use crate::constraint_name::UnknownName;
use crate::content::content_of;
use crate::decision::Decision;

/// The planning node's result: the groups its instance's unknowns fall
/// into.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Planning {
    pub groups: Vec<Group>,
}

/// One group, the unknowns of which one solve decides; it is named by its
/// first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Group {
    pub unknowns: Vec<UnknownName>,
}

/// A solve's result: each unknown of its group with its decision.
#[derive(Debug, Clone, PartialEq)]
pub struct SolveResult {
    pub decisions: Vec<(UnknownName, Decision)>,
}

/// A report node's result: where its solve answered "cycle", the report
/// for the loop (5.8).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SolveReport {
    pub for_loop: Option<LoopReport>,
}

/// The report for a loop, each place named below the instance that wrote
/// the arguments through which the loop closes: the instance of each solve
/// on the ring, the source text of each read that closes it, and the
/// unknowns at which `auto`s written there would decide it in one place.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LoopReport {
    pub solves: Vec<Vec<PathStep>>,
    pub closing_reads: Vec<String>,
    pub auto_at: Vec<UnknownName>,
}

impl Planning {
    pub fn content(&self) -> Hash128 {
        content_of(self)
    }
}

impl SolveResult {
    pub fn content(&self) -> Hash128 {
        let decisions: Vec<(&UnknownName, Hash128)> = self
            .decisions
            .iter()
            .map(|(unknown, decision)| (unknown, decision.content()))
            .collect();
        content_of(&decisions)
    }
}

impl SolveReport {
    pub fn content(&self) -> Hash128 {
        content_of(self)
    }
}
