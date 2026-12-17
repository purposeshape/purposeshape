//! A solve's own failures (PRD 5.8): what its body answers in place of a
//! result. "Cycle" is not here: a body cannot answer it (contract 7.7), and
//! the core's own failure names it.
//!
//! "Not built yet" names the kind of problem, and the kind names the task
//! that builds it ([`UnbuiltSolve::task`]), so one home says who owns a
//! kind. The kinds are those PRD 5.4, 5.12 and 12.5 (as amended on
//! 2026-12-15) answer "not built yet" for; a kind the corpus pins carries
//! the corpus's own text.

use reify_core::PathStep;
use reify_eval_core::Hash128;

use crate::content::content_of;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SolveFailure {
    /// Something the solve must read failed: by its typed steps below the
    /// solve's instance (decision D10).
    Blocked { by: Vec<PathStep> },
    /// A kind of problem not built yet.
    NotBuiltYet { kind: UnbuiltSolve },
}

/// A kind of problem a solve answers "not built yet" for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnbuiltSolve {
    /// Every solve, before the reference is built (#11840).
    Solve,
    /// An unknown inside structure that another unknown of the same solve
    /// controls (#11864).
    StructureControlledBySameSolve,
    /// An unknown whose presence another unknown of its own group can
    /// affect (#11864).
    PresenceAffectedInGroup,
    /// Pose and real unknowns in one part (#11864).
    PoseAndRealInOnePart,
    /// Pose unknowns, `at auto` (#11860).
    PoseUnknowns,
    /// Several tied real unknowns that no objective reads (#12086).
    SeveralTiedRealUnknowns,
    /// A written objective, or the default, over real unknowns (#11842).
    WrittenObjectiveOrDefault,
    /// The default over real numbers (#11849).
    DefaultOverRealNumbers,
    /// Discrete and real unknowns in one part (#11851).
    DiscreteAndRealInOnePart,
}

impl SolveFailure {
    pub fn code(&self) -> &'static str {
        match self {
            SolveFailure::Blocked { .. } => "blocked",
            SolveFailure::NotBuiltYet { .. } => "not-built-yet",
        }
    }

    /// The task that builds what is not built yet; none for any other
    /// failure.
    pub fn task(&self) -> Option<u32> {
        match self {
            SolveFailure::Blocked { .. } => None,
            SolveFailure::NotBuiltYet { kind } => Some(kind.task()),
        }
    }

    pub fn content(&self) -> Hash128 {
        content_of(self)
    }
}

impl UnbuiltSolve {
    /// The kind's text. For the three kinds the corpus pins
    /// (`SeveralTiedRealUnknowns`, `StructureControlledBySameSolve`,
    /// `PresenceAffectedInGroup`) it is the corpus's own spelling, which a
    /// test here holds. Every other kind's text is provisional: no corpus
    /// row spells it yet, and the row that first pins the kind settles it,
    /// with the test extended to hold it.
    // G-allow: leaf δ's comparison of a failure's pinned `kind` reads it (#11839)
    pub fn text(self) -> &'static str {
        match self {
            UnbuiltSolve::Solve => "a solve before the reference",
            UnbuiltSolve::StructureControlledBySameSolve => {
                "an unknown inside structure that another unknown of the same solve controls"
            }
            UnbuiltSolve::PresenceAffectedInGroup => {
                "an unknown whose presence another unknown of its own group can affect"
            }
            UnbuiltSolve::PoseAndRealInOnePart => "pose and real unknowns in one part",
            UnbuiltSolve::PoseUnknowns => "pose unknowns",
            UnbuiltSolve::SeveralTiedRealUnknowns => {
                "several tied real unknowns that no objective reads"
            }
            UnbuiltSolve::WrittenObjectiveOrDefault => "a written objective or the default",
            UnbuiltSolve::DefaultOverRealNumbers => "the default over real numbers",
            UnbuiltSolve::DiscreteAndRealInOnePart => "discrete and real unknowns in one part",
        }
    }

    /// The task that builds the kind.
    pub fn task(self) -> u32 {
        match self {
            UnbuiltSolve::Solve => 11840,
            UnbuiltSolve::StructureControlledBySameSolve
            | UnbuiltSolve::PresenceAffectedInGroup
            | UnbuiltSolve::PoseAndRealInOnePart => 11864,
            UnbuiltSolve::PoseUnknowns => 11860,
            UnbuiltSolve::SeveralTiedRealUnknowns => 12086,
            UnbuiltSolve::WrittenObjectiveOrDefault => 11842,
            UnbuiltSolve::DefaultOverRealNumbers => 11849,
            UnbuiltSolve::DiscreteAndRealInOnePart => 11851,
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{PathName, PathStep};

    use super::{SolveFailure, UnbuiltSolve};

    #[test]
    fn a_solve_not_built_yet_names_the_task_of_its_kind() {
        let failure = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::Solve,
        };
        assert_eq!(failure.code(), "not-built-yet");
        assert_eq!(failure.task(), Some(11840));
    }

    /// The three kinds the corpus pins, each with its text exactly as the
    /// corpus spells it and its owning task.
    #[test]
    fn each_kind_the_corpus_pins_has_its_text_and_its_task() {
        let pinned = [
            (
                UnbuiltSolve::SeveralTiedRealUnknowns,
                "several tied real unknowns that no objective reads",
                12086,
            ),
            (
                UnbuiltSolve::StructureControlledBySameSolve,
                "an unknown inside structure that another unknown of the same solve controls",
                11864,
            ),
            (
                UnbuiltSolve::PresenceAffectedInGroup,
                "an unknown whose presence another unknown of its own group can affect",
                11864,
            ),
        ];
        for (kind, text, task) in pinned {
            assert_eq!(kind.text(), text);
            assert_eq!(kind.task(), task);
            assert_eq!(SolveFailure::NotBuiltYet { kind }.task(), Some(task));
        }
    }

    #[test]
    fn a_blocked_solve_has_its_code_and_no_task() {
        let blocked = SolveFailure::Blocked {
            by: vec![PathStep::Member(
                PathName::new("load").expect("a test name is a name"),
            )],
        };
        assert_eq!(blocked.code(), "blocked");
        assert_eq!(blocked.task(), None);
    }

    #[test]
    fn a_failure_s_content_covers_its_kind_and_what_blocks_it() {
        let not_built = |kind| SolveFailure::NotBuiltYet { kind };
        let blocked = |k| SolveFailure::Blocked {
            by: vec![PathStep::Constraint(k)],
        };
        let failures = [
            not_built(UnbuiltSolve::Solve),
            not_built(UnbuiltSolve::SeveralTiedRealUnknowns),
            not_built(UnbuiltSolve::StructureControlledBySameSolve),
            not_built(UnbuiltSolve::PresenceAffectedInGroup),
            blocked(0),
            blocked(1),
        ];
        for (i, failure) in failures.iter().enumerate() {
            assert_eq!(failure.content(), failure.clone().content());
            for other in &failures[i + 1..] {
                assert_ne!(
                    failure.content(),
                    other.content(),
                    "{failure:?} and {other:?}"
                );
            }
        }
    }
}
