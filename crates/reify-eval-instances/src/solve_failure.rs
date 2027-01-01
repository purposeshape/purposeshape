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
use reify_eval_core::{Failure, Hash128, Step};

use crate::constraint_name::{Located, PlaceName, typed};
use crate::content::content_of;
use crate::step_map::{self, WriterOf};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SolveFailure {
    /// Something the solve must read failed: `by` names what (decision
    /// D10). `constraints` names, by their typed steps below the solve's
    /// instance, the counting constraints whose failure blocked the solve
    /// there, in the order first read; where what failed is a read of the
    /// writer made before the first trial, the constraints of the braces
    /// that read it, in the relation's order (#13245). None where no
    /// constraint's did (a given argument, a value handed on by path or a
    /// guard read before the first trial, what only an objective reads of
    /// the writer, or a structure read). A reader of the unknown that the
    /// solve names here is blocked where the solve is, at `by`; every other
    /// reader is blocked by the unknown (leaf η #11843, esc-11843-1).
    Blocked {
        by: BlockedAt,
        constraints: Vec<Vec<PathStep>>,
    },
    /// A kind of problem not built yet.
    NotBuiltYet { kind: UnbuiltSolve },
}

/// What blocks a solve: the typed steps of what failed, and the instance
/// they are below.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BlockedAt {
    /// Below the solve's own instance.
    Below(Vec<PathStep>),
    /// Below the instance that wrote the solve's: what the solve's braces
    /// read through `self` (#13245).
    AtWriter(Vec<PathStep>),
}

impl BlockedAt {
    /// What blocks a solve whose failure, followed from its instance,
    /// starts at `place`: at the writer where the place is outside the
    /// instance; below it where it is, or where what the node at `place`
    /// read could not be located, which names that node.
    // G-allow: reify-eval-solve's acceptance names by it what blocks a solve under a trial
    pub fn of(place: &PlaceName) -> BlockedAt {
        match place.located() {
            Located::Below | Located::Unresolved => BlockedAt::Below(place.typed()),
            Located::Outside => BlockedAt::AtWriter(place.typed()),
        }
    }

    /// Its typed steps, below the instance its kind says.
    // G-allow: the solve crate's and the corpus runner's readers of a blocked answer
    pub fn steps(&self) -> &[PathStep] {
        match self {
            BlockedAt::Below(steps) | BlockedAt::AtWriter(steps) => steps,
        }
    }

    /// The same place as the solve of an instance above names it, where the
    /// solve it blocks is that of `instance`, by its steps below that outer
    /// instance, the owner. What is at the writer of `instance` is below the
    /// owner, where that writer is; at the owner's own writer where
    /// `instance` is the owner. An instance with no writer, made or opened,
    /// has no braces to read one, so none is known to be named so; it is
    /// named itself, never dropped, as a place that cannot be located is.
    fn below(self, instance: &[Step]) -> BlockedAt {
        let prefixed = |to: &[Step], steps| joined(&typed(to), steps);
        match self {
            BlockedAt::Below(steps) => BlockedAt::Below(prefixed(instance, steps)),
            BlockedAt::AtWriter(steps) => match step_map::writer_of(instance) {
                WriterOf::Below(writer) => BlockedAt::Below(prefixed(writer, steps)),
                WriterOf::Outside => BlockedAt::AtWriter(steps),
                WriterOf::NoOne => BlockedAt::Below(typed(instance)),
            },
        }
    }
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
    /// `instance` is the steps, below that outer instance, of the instance
    /// whose solve answered it: each constraint a `Blocked` names prefixed by
    /// `instance`, since it is below the solving instance, and `by` named
    /// from the outer instance whichever instance its steps are below
    /// ([`BlockedAt`]); every other failure unchanged. The one home of the
    /// rule, for the trial walk ([`crate::trial_walk`]), which alone knows
    /// the solving instance where it reads an inner solve's own failure
    /// (C4), the follower of a failure (`cause_follow`) and the host's
    /// `blocked_by`.
    pub(crate) fn below(self, instance: &[Step]) -> SolveFailure {
        match self {
            SolveFailure::Blocked { by, constraints } => {
                let solving = typed(instance);
                SolveFailure::Blocked {
                    by: by.below(instance),
                    constraints: constraints
                        .into_iter()
                        .map(|constraint| joined(&solving, constraint))
                        .collect(),
                }
            }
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

/// `steps` below the instance at `to`, both typed.
fn joined(to: &[PathStep], steps: Vec<PathStep>) -> Vec<PathStep> {
    to.iter().cloned().chain(steps).collect()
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
    use reify_core::{CallChain, PathElement, PathKey, PathName, PathStep};
    use reify_eval_core::{Description, Failure, Hash128, KindId, Ref};
    use reify_eval_source::MemberKind;

    use super::{BlockedAt, SolveFailure, UnbuiltSolve};
    use crate::constraint_name::{Located, PlaceName};
    use crate::failure::InstanceFailure;
    use crate::step_map;
    use crate::test_support::member_step;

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
            by: BlockedAt::Below(vec![name("load")]),
            constraints: Vec::new(),
        };
        assert_eq!(blocked.code(), "blocked");
        assert_eq!(blocked.task(), None);
    }

    #[test]
    fn a_failure_s_content_covers_its_kind_and_what_blocks_it() {
        let not_built = |kind| SolveFailure::NotBuiltYet { kind };
        let blocked = |k| SolveFailure::Blocked {
            by: BlockedAt::Below(vec![PathStep::Constraint(k)]),
            constraints: Vec::new(),
        };
        let at_writer = SolveFailure::Blocked {
            by: BlockedAt::AtWriter(vec![PathStep::Constraint(0)]),
            constraints: Vec::new(),
        };
        let named = |k| SolveFailure::Blocked {
            by: BlockedAt::Below(vec![PathStep::Constraint(0)]),
            constraints: vec![vec![PathStep::Constraint(k)]],
        };
        let failures = [
            not_built(UnbuiltSolve::RealSearch),
            not_built(UnbuiltSolve::SeveralTiedRealUnknowns),
            not_built(UnbuiltSolve::StructureControlledBySameSolve),
            not_built(UnbuiltSolve::PresenceAffectedInGroup),
            blocked(0),
            blocked(1),
            at_writer,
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
            by: BlockedAt::Below(vec![name("blank")]),
            constraints: vec![vec![PathStep::Constraint(2)], vec![PathStep::Constraint(0)]],
        };
        assert_eq!(
            blocked.below(&[member_step("a"), member_step("b")]),
            SolveFailure::Blocked {
                by: BlockedAt::Below(vec![name("a"), name("b"), name("blank")]),
                constraints: vec![
                    vec![name("a"), name("b"), PathStep::Constraint(2)],
                    vec![name("a"), name("b"), PathStep::Constraint(0)],
                ],
            }
        );
    }

    /// A failure that starts outside the solve's instance blocks it at its
    /// writer; one that starts below it, or at a node below it a read of
    /// which could not be located, blocks it there.
    #[test]
    fn what_blocks_a_solve_is_at_the_writer_where_the_failure_starts_outside_it() {
        let at = |located| {
            let steps = vec![member_step("bad"), member_step("w")];
            BlockedAt::of(&PlaceName::new(steps, located))
        };
        let typed = || vec![name("bad"), name("w")];
        assert_eq!(at(Located::Below), BlockedAt::Below(typed()));
        assert_eq!(at(Located::Unresolved), BlockedAt::Below(typed()));
        assert_eq!(at(Located::Outside), BlockedAt::AtWriter(typed()));
    }

    /// An inner solve blocked at what its braces read of their writer,
    /// re-answered by an outer solve, names that place below the instance
    /// that wrote the inner one: a sub's declarer, a keyed entry's
    /// collection's declarer. The owner's own writer is outside it, so the
    /// owner's own failure keeps naming it there. An instance a node made
    /// was written by none, and is named itself. The constraints, of the
    /// braces, are below the solving instance in each.
    #[test]
    fn a_failure_blocked_at_the_writer_is_named_below_the_instance_that_wrote_the_inner_one() {
        let braces = |k| vec![PathStep::Braces, PathStep::Constraint(k)];
        let bad = || vec![name("bad"), name("w")];
        let blocked = SolveFailure::Blocked {
            by: BlockedAt::AtWriter(bad()),
            constraints: vec![braces(1)],
        };
        let element = PathElement::Key(PathKey::new("a"));
        let chain = CallChain::new(vec![0]).expect("a chain of one site");
        for (instance, by, solving) in [
            (
                vec![member_step("m"), member_step("other")],
                BlockedAt::Below([vec![name("m")], bad()].concat()),
                vec![name("m"), name("other")],
            ),
            (
                vec![
                    member_step("m"),
                    member_step("xs"),
                    step_map::element(&element),
                ],
                BlockedAt::Below([vec![name("m")], bad()].concat()),
                vec![name("m"), name("xs"), PathStep::Element(element.clone())],
            ),
            (vec![], BlockedAt::AtWriter(bad()), vec![]),
            (
                vec![member_step("d"), step_map::made(&chain)],
                BlockedAt::Below(vec![name("d"), PathStep::Made(chain.clone())]),
                vec![name("d"), PathStep::Made(chain.clone())],
            ),
        ] {
            assert_eq!(
                blocked.clone().below(&instance),
                SolveFailure::Blocked {
                    by,
                    constraints: vec![[solving, braces(1)].concat()],
                },
                "{instance:?}"
            );
        }
    }

    /// The constraints a `Blocked` names are part of what it is: two that
    /// differ only in them, or in their order, are different failures.
    #[test]
    fn a_blocked_failure_s_content_covers_the_constraints_it_names() {
        let blocked = |constraints: Vec<Vec<PathStep>>| SolveFailure::Blocked {
            by: BlockedAt::Below(vec![name("blank")]),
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
        assert_eq!(not_built.clone().below(&[member_step("a")]), not_built);
    }

    /// Below no steps, the outer instance is the solving one: nothing
    /// changes.
    #[test]
    fn a_failure_below_no_steps_is_unchanged() {
        let blocked = SolveFailure::Blocked {
            by: BlockedAt::Below(vec![name("blank")]),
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
