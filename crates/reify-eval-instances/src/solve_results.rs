//! What the nodes of a solve answer besides a decision (PRD 5.4, 5.11): the
//! planning node's groups, a solve's decision for each unknown, and a
//! report node's report. A group and a solve name an unknown below the
//! solve's instance ([`UnknownName`]), so how an instance is laid out stays
//! this crate's; the loop report names its places below the instance that
//! wrote the arguments, a root of its own, by typed steps, as the rule in
//! `constraint_name.rs` says.
//!
//! Leaf δ builds the planning node, ε₂ the solve and η the report; leaf ζ
//! (#11842) added each part's ranks to the solve's result (5.8).

use reify_core::PathStep;
use reify_eval_core::{Hash128, InputKey};
use reify_eval_source::WriterRead;

use crate::constraint_name::UnknownName;
use crate::content::content_of;
use crate::decision::Decision;
use crate::rank_record::PartRanks;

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

/// A solve's result: each unknown of its group with its decision, and
/// each part of the group with its ranks, in the order the solve split it.
#[derive(Debug, Clone, PartialEq)]
pub struct SolveResult {
    pub decisions: Vec<(UnknownName, Decision)>,
    pub parts: Vec<PartRanks>,
}

/// A report node's result: where its solve answered "cycle", the report
/// for the loop (5.8).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SolveReport {
    pub for_loop: Option<LoopReport>,
}

/// The report for a loop. Each place is the typed steps below the
/// instance that wrote the arguments through which the loop closes, not
/// below the solve's own instance: the instance of each solve on the ring,
/// the source of each read that closes it, and the unknowns at which
/// `auto`s written there would decide it in one place.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LoopReport {
    /// The instance of each solve on the ring, below the writer.
    pub solves: Vec<Vec<PathStep>>,
    /// The source of each read that closes it, each once; none for an
    /// argument no child of the writer's problem declares
    /// (`loop_side::ClosingRead`).
    pub closing_reads: Vec<Option<ReadSource>>,
    /// Each unknown at which an `auto` would decide the loop, below the
    /// writer.
    pub auto_at: Vec<Vec<PathStep>>,
}

/// What a stored report names a read that closes a loop by: what is written
/// there, never its source text, which the host attaches when it shows the
/// report (docs/evaluation-core-contract.md 5.4). So an edit of how an
/// argument is spelled changes no report.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReadSource {
    /// An argument as written: the input key of the unit its expression is.
    Argument(InputKey),
    /// What the instance's braces read, through `self`, of the instance that
    /// wrote them, by its path (#13156).
    Writer(WriterRead),
}

impl Planning {
    pub fn content(&self) -> Hash128 {
        content_of(self)
    }
}

impl Group {
    // G-allow: the planning node of reify-eval-solve binds a solve's group as a constant with it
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
        content_of(&(decisions, &self.parts))
    }
}

impl SolveReport {
    pub fn content(&self) -> Hash128 {
        content_of(self)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use reify_core::{PathName, PathStep};
    use reify_eval_source::Sense;
    use reify_ir::Value;

    use super::SolveResult;
    use crate::constraint_name::UnknownName;
    use crate::decision::{Decision, SettledBy};
    use crate::objective_line::{ObjectiveLine, Writer};
    use crate::rank_record::{PartRanks, RankDid, RankRecord};
    use crate::step_map;

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("a test name is a name")
    }

    fn unknown(names: &[&str]) -> UnknownName {
        UnknownName::below_owner(names.iter().map(|n| step_map::member(&name(n))).collect())
    }

    fn line(writer: &[&str], line: &str, sense: Sense) -> ObjectiveLine {
        ObjectiveLine {
            writer: Writer::Below(writer.iter().map(|n| PathStep::Member(name(n))).collect()),
            line: Arc::from(line),
            sense,
            in_braces_of: None,
        }
    }

    /// Scenario R1's `AsmBP`: rank 0 its own `maximize self.p.h`, rank 1
    /// `BeamL`'s and `Peg`'s lines, each rank doing `did`.
    fn asm_bp(did: [RankDid; 2]) -> PartRanks {
        let [first, second] = did;
        PartRanks {
            unknowns: vec![unknown(&["a", "len"]), unknown(&["p", "h"])],
            ranks: vec![
                RankRecord {
                    terms: vec![line(&[], "maximize self.p.h", Sense::Maximize)],
                    did: first,
                },
                RankRecord {
                    terms: vec![
                        line(&["a"], "minimize len", Sense::Minimize),
                        line(&["p"], "maximize h", Sense::Maximize),
                    ],
                    did: second,
                },
            ],
        }
    }

    fn result(parts: Vec<PartRanks>) -> SolveResult {
        SolveResult {
            decisions: vec![(
                unknown(&["p", "h"]),
                Decision::decided(
                    Value::length(0.05),
                    SettledBy::Objective {
                        rank: 0,
                        lines: vec![line(&[], "maximize self.p.h", Sense::Maximize)],
                    },
                ),
            )],
            parts,
        }
    }

    /// A solve's result carries each part's ranks (leaf ζ #11842; PRD 5.8),
    /// and its content covers them: the lines of each rank and what each
    /// rank did.
    #[test]
    fn a_solve_s_result_carries_each_part_s_ranks_in_its_content() {
        let narrowed = [RankDid::Narrowed, RankDid::Narrowed];
        let results = [
            result(vec![asm_bp(narrowed)]),
            result(Vec::new()),
            result(vec![asm_bp([RankDid::Narrowed, RankDid::Flat])]),
            result(vec![asm_bp([RankDid::Narrowed, RankDid::NotReached])]),
            result(vec![asm_bp([RankDid::Conflict, RankDid::NotReached])]),
            result(vec![asm_bp([RankDid::Undetermined, RankDid::NotReached])]),
            result(vec![PartRanks {
                unknowns: vec![unknown(&["p", "h"])],
                ..asm_bp(narrowed)
            }]),
            result(vec![PartRanks {
                ranks: asm_bp(narrowed).ranks[..1].to_vec(),
                ..asm_bp(narrowed)
            }]),
        ];
        for (i, result) in results.iter().enumerate() {
            assert_eq!(result.content(), result.clone().content());
            for other in &results[i + 1..] {
                assert_ne!(
                    result.content(),
                    other.content(),
                    "{result:?} and {other:?}"
                );
            }
        }
    }
}
