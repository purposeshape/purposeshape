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
