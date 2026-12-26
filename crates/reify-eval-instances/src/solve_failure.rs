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
use reify_eval_core::{Failure, Hash128};

use crate::content::content_of;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SolveFailure {
    /// Something the solve must read failed: by its typed steps below the
    /// solve's instance (decision D10). `constraints` names, by their typed
    /// steps below the same instance, the counting constraints whose failure
    /// blocked the solve there, in the order first read; none where no
    /// constraint's did (a given argument or a guard read before the
    /// first trial, or a structure read). A reader of the unknown that the
    /// solve names here is blocked where the solve is, at `by`; every other
    /// reader is blocked by the unknown (leaf η #11843, esc-11843-1).
    Blocked {
        by: Vec<PathStep>,
        constraints: Vec<Vec<PathStep>>,
    },
    /// A kind of problem not built yet.
    NotBuiltYet { kind: UnbuiltSolve },
}

/// A kind of problem a solve answers "not built yet" for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnbuiltSolve {
    /// Every solve, before the reference was built. Retired: no body
    /// answers it since the reference (introduced by #11840). It stays only
    /// because a unit test of `host/core_calls.rs`, a file another task
    /// holds, names it.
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
    /// The default over real numbers (#11849).
    DefaultOverRealNumbers,
    /// Discrete and real unknowns in one part (#11851).
    DiscreteAndRealInOnePart,
    /// A part of discrete unknowns for which no candidates are listed: the
    /// discrete search would derive them (#11847).
    DiscreteSearch,
    /// A part of real unknowns for which no candidates are listed: the real
    /// search would derive them (#11848).
    RealSearch,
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

    /// The failure as the solve of an instance above would name it, where
    /// `instance` is the typed steps, below that outer instance, of the
    /// instance whose solve answered it: a `Blocked`'s steps, `by` and each
    /// constraint's, prefixed by `instance`, since they are below the
    /// solving instance; every other failure unchanged. The one home of the
    /// rule, for the trial walk ([`crate::trial_walk`]), which alone knows
    /// the solving instance where it reads an inner solve's own failure
    /// (C4), and the host's `blocked_by`.
    pub(crate) fn below(self, instance: &[PathStep]) -> SolveFailure {
        let prefixed = |steps: Vec<PathStep>| instance.iter().cloned().chain(steps).collect();
        match self {
            SolveFailure::Blocked { by, constraints } => SolveFailure::Blocked {
                by: prefixed(by),
                constraints: constraints.into_iter().map(prefixed).collect(),
            },
            not_built @ SolveFailure::NotBuiltYet { .. } => not_built,
        }
    }

    /// `failure` as a solve's own, which a node reading the solve answers
    /// as its own rather than blocked by it: the core's cycle, or a failure
    /// a solve described as a `SolveFailure`; none for every other failure.
    /// The one home of the rule, for this crate's unknown cell and trial
    /// walk ([`crate::trial_walk`]) and the solve crate's nodes.
    pub(crate) fn own_of(failure: &Failure) -> Option<SolvesOwn> {
        match failure {
            Failure::Cycle => Some(SolvesOwn::Cycle),
            Failure::Described { description, .. } => description
                .read::<SolveFailure>()
                .map(|failure| SolvesOwn::Solve(failure.clone())),
            _ => None,
        }
    }

    /// Whether `failure` is a solve's own ([`SolveFailure::own_of`]).
    pub fn is_solves_own(failure: &Failure) -> bool {
        Self::own_of(failure).is_some()
    }
}

/// A solve's own failure ([`SolveFailure::own_of`]): the core's cycle,
/// kept apart, or one a solve described.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SolvesOwn {
    Cycle,
    Solve(SolveFailure),
}

impl UnbuiltSolve {
    /// The kind's text. For the three kinds the corpus pins
    /// (`SeveralTiedRealUnknowns`, `StructureControlledBySameSolve`,
    /// `PresenceAffectedInGroup`) it is the corpus's own spelling, which a
    /// test here holds. Every other kind's text is provisional: no corpus
    /// row spells it yet, and the row that first pins the kind settles it,
    /// with the test extended to hold it.
    // G-allow: the corpus runner's answer_check compares a failure's pinned `kind` by it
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
            UnbuiltSolve::DefaultOverRealNumbers => "the default over real numbers",
            UnbuiltSolve::DiscreteAndRealInOnePart => "discrete and real unknowns in one part",
            UnbuiltSolve::DiscreteSearch => "the search over discrete unknowns",
            UnbuiltSolve::RealSearch => "the search over real unknowns",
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
            UnbuiltSolve::DefaultOverRealNumbers => 11849,
            UnbuiltSolve::DiscreteAndRealInOnePart => 11851,
            UnbuiltSolve::DiscreteSearch => 11847,
            UnbuiltSolve::RealSearch => 11848,
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{PathName, PathStep};
    use reify_eval_core::{Description, Failure, Hash128, KindId, Ref};
    use reify_eval_source::MemberKind;

    use super::{SolveFailure, UnbuiltSolve};
    use crate::failure::InstanceFailure;

    #[test]
    fn a_solve_not_built_yet_names_the_task_of_its_kind() {
        let failure = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        };
        assert_eq!(failure.code(), "not-built-yet");
        assert_eq!(failure.task(), Some(11848));
    }

    /// A part for which no candidates are listed waits for the search that
    /// would derive them: a discrete search (κ₂) or a real search (λ); a
    /// part holding both sorts waits for ξ.
    #[test]
    fn a_part_with_no_candidates_listed_names_the_search_that_would_derive_them() {
        for (kind, task) in [
            (UnbuiltSolve::DiscreteSearch, 11847),
            (UnbuiltSolve::RealSearch, 11848),
            (UnbuiltSolve::DiscreteAndRealInOnePart, 11851),
        ] {
            assert_eq!(kind.task(), task, "{kind:?}");
            assert!(!kind.text().is_empty(), "{kind:?} has a text");
        }
        assert_ne!(
            UnbuiltSolve::DiscreteSearch.text(),
            UnbuiltSolve::RealSearch.text()
        );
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
            constraints: Vec::new(),
        };
        assert_eq!(blocked.code(), "blocked");
        assert_eq!(blocked.task(), None);
    }

    #[test]
    fn a_failure_s_content_covers_its_kind_and_what_blocks_it() {
        let not_built = |kind| SolveFailure::NotBuiltYet { kind };
        let blocked = |k| SolveFailure::Blocked {
            by: vec![PathStep::Constraint(k)],
            constraints: Vec::new(),
        };
        let named = |k| SolveFailure::Blocked {
            by: vec![PathStep::Constraint(0)],
            constraints: vec![vec![PathStep::Constraint(k)]],
        };
        let failures = [
            not_built(UnbuiltSolve::RealSearch),
            not_built(UnbuiltSolve::SeveralTiedRealUnknowns),
            not_built(UnbuiltSolve::StructureControlledBySameSolve),
            not_built(UnbuiltSolve::PresenceAffectedInGroup),
            blocked(0),
            blocked(1),
            named(1),
            named(2),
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

    fn name(text: &str) -> PathStep {
        PathStep::Member(PathName::new(text).expect("a test name is a name"))
    }

    /// An inner solve's `Blocked` re-answered by an outer solve names its
    /// steps below the outer instance: the solving instance's steps first,
    /// for what blocks it and for each constraint it names, in order.
    #[test]
    fn a_blocked_failure_below_an_instance_is_prefixed_by_its_steps() {
        let blocked = SolveFailure::Blocked {
            by: vec![name("blank")],
            constraints: vec![vec![PathStep::Constraint(2)], vec![PathStep::Constraint(0)]],
        };
        assert_eq!(
            blocked.below(&[name("a"), name("b")]),
            SolveFailure::Blocked {
                by: vec![name("a"), name("b"), name("blank")],
                constraints: vec![
                    vec![name("a"), name("b"), PathStep::Constraint(2)],
                    vec![name("a"), name("b"), PathStep::Constraint(0)],
                ],
            }
        );
    }

    /// The constraints a `Blocked` names are part of what it is: two that
    /// differ only in them, or in their order, are different failures.
    #[test]
    fn a_blocked_failure_s_content_covers_the_constraints_it_names() {
        let blocked = |constraints: Vec<Vec<PathStep>>| SolveFailure::Blocked {
            by: vec![name("blank")],
            constraints,
        };
        let c = |k| vec![PathStep::Constraint(k)];
        let none = blocked(Vec::new());
        let two = blocked(vec![c(2)]);
        let two_then_zero = blocked(vec![c(2), c(0)]);
        let zero_then_two = blocked(vec![c(0), c(2)]);
        assert_eq!(two.content(), blocked(vec![c(2)]).content());
        for (a, b) in [
            (&none, &two),
            (&two, &two_then_zero),
            (&two_then_zero, &zero_then_two),
        ] {
            assert_ne!(a, b);
            assert_ne!(a.content(), b.content(), "{a:?} and {b:?}");
        }
    }

    /// "Not built yet" names a kind, not a place: below any instance it is
    /// the same failure.
    #[test]
    fn a_not_built_yet_below_an_instance_is_unchanged() {
        let not_built = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        };
        assert_eq!(not_built.clone().below(&[name("a")]), not_built);
    }

    /// Below no steps, the outer instance is the solving one: nothing
    /// changes.
    #[test]
    fn a_failure_below_no_steps_is_unchanged() {
        let blocked = SolveFailure::Blocked {
            by: vec![name("blank")],
            constraints: vec![vec![PathStep::Constraint(2)]],
        };
        assert_eq!(blocked.clone().below(&[]), blocked);
    }

    fn described(description: Description) -> Failure {
        Failure::Described {
            kind: KindId("test.kind"),
            code: "test-code",
            description,
        }
    }

    /// A solve's own failure is the core's cycle or one a solve described;
    /// a blocked-by and another crate's described failure are not.
    #[test]
    fn a_solve_s_own_failure_is_a_cycle_or_a_described_solve_failure() {
        let solve_s = SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        };
        assert!(SolveFailure::is_solves_own(&Failure::Cycle));
        assert!(SolveFailure::is_solves_own(&described(Description::of(
            solve_s.clone(),
            solve_s.content(),
        ))));
        assert!(!SolveFailure::is_solves_own(&Failure::BlockedBy {
            at: Ref::binding("instance"),
        }));
        let instance_s = InstanceFailure::NoKindSupplied {
            member: MemberKind::Cell,
            under_guard: false,
        };
        assert!(!SolveFailure::is_solves_own(&described(Description::of(
            instance_s,
            Hash128::from_u128(0),
        ))));
    }
}
