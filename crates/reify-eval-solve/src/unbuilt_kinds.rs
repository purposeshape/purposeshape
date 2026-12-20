//! Which kinds of problem a group cannot be solved for yet
//! (docs/prds/solve-on-the-core.md 5.12): the kinds the planning step
//! answers from declarations alone: an unknown marked by the presence
//! relation (structure another unknown of the same solve controls) and
//! pose unknowns. "Pose and real" is judged on the group, as PRD 12.5
//! states, since only ε₂ splits a group into parts. Leaves ζ/μ₂ add several
//! tied unknowns, each in this one function. The kinds of a part, which the
//! solve answers once it has split its group (ε₂, #11840), are
//! [`unbuilt_part`]'s: a used objective, and a part with an unknown that no
//! candidates are listed for.

use reify_eval_instances::{UnbuiltSolve, UnknownSort};

/// The facts about one unknown of a group that decide its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GroupMember {
    /// The presence relation marks it: inside structure another unknown of
    /// its group controls.
    pub(crate) marked: bool,
    /// A pose, a sub's `at auto`.
    pub(crate) pose: bool,
}

/// The kind of problem a group with these unknowns is not solved for yet,
/// or none where nothing but the solve itself is missing. A mark wins: its
/// failure covers the whole group.
pub(crate) fn unbuilt(unknowns: &[GroupMember]) -> Option<UnbuiltSolve> {
    let any_pose = unknowns.iter().any(|u| u.pose);
    let any_real = unknowns.iter().any(|u| !u.pose);
    if unknowns.iter().any(|u| u.marked) {
        Some(UnbuiltSolve::StructureControlledBySameSolve)
    } else if any_pose && any_real {
        Some(UnbuiltSolve::PoseAndRealInOnePart)
    } else if any_pose {
        Some(UnbuiltSolve::PoseUnknowns)
    } else {
        None
    }
}

/// The facts about one unknown of a part that decide the part's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PartMember {
    pub(crate) sort: UnknownSort,
    /// Candidates are listed for it.
    pub(crate) listed: bool,
    /// A used objective's term can affect it.
    pub(crate) objective: bool,
}

/// The kind of problem a part with these unknowns is not solved for yet,
/// or none where the reference can solve it. An objective a part uses is
/// leaf ζ's whatever is listed (#11842). Otherwise, where any unknown has
/// no listed candidates, the search that would derive them: the real one
/// (λ, #11848) for a part all of whose unknowns are real, the discrete one
/// (κ₂, #11847) for a part none of whose are, and both in one part (ξ,
/// #11851) for a part holding both sorts.
pub(crate) fn unbuilt_part(unknowns: &[PartMember]) -> Option<UnbuiltSolve> {
    if unknowns.iter().any(|u| u.objective) {
        return Some(UnbuiltSolve::WrittenObjectiveOrDefault);
    }
    if unknowns.iter().all(|u| u.listed) {
        return None;
    }
    let any_real = unknowns.iter().any(|u| u.sort == UnknownSort::Real);
    let any_discrete = unknowns.iter().any(|u| u.sort != UnknownSort::Real);
    Some(match (any_real, any_discrete) {
        (true, true) => UnbuiltSolve::DiscreteAndRealInOnePart,
        (true, false) => UnbuiltSolve::RealSearch,
        (false, _) => UnbuiltSolve::DiscreteSearch,
    })
}

#[cfg(test)]
mod tests {
    use reify_eval_instances::{UnbuiltSolve, UnknownSort};

    use super::{GroupMember, PartMember, unbuilt, unbuilt_part};

    const MARKED: GroupMember = GroupMember {
        marked: true,
        pose: false,
    };
    const POSE: GroupMember = GroupMember {
        marked: false,
        pose: true,
    };
    const REAL: GroupMember = GroupMember {
        marked: false,
        pose: false,
    };
    const MARKED_POSE: GroupMember = GroupMember {
        marked: true,
        pose: true,
    };

    #[test]
    fn a_group_with_a_marked_unknown_is_structure_controlled_by_the_same_solve() {
        let kind = unbuilt(&[REAL, MARKED]);
        assert_eq!(kind, Some(UnbuiltSolve::StructureControlledBySameSolve));
        assert_eq!(kind.map(UnbuiltSolve::task), Some(11864));
    }

    #[test]
    fn pose_and_real_unknowns_none_marked_are_pose_and_real_in_one_part() {
        let kind = unbuilt(&[POSE, REAL]);
        assert_eq!(kind, Some(UnbuiltSolve::PoseAndRealInOnePart));
        assert_eq!(kind.map(UnbuiltSolve::task), Some(11864));
    }

    #[test]
    fn only_pose_unknowns_are_pose_unknowns() {
        let kind = unbuilt(&[POSE, POSE]);
        assert_eq!(kind, Some(UnbuiltSolve::PoseUnknowns));
        assert_eq!(kind.map(UnbuiltSolve::task), Some(11860));
        assert_eq!(unbuilt(&[POSE]), Some(UnbuiltSolve::PoseUnknowns));
    }

    #[test]
    fn real_unknowns_alone_answer_no_kind_of_their_own() {
        assert_eq!(unbuilt(&[REAL]), None);
        assert_eq!(unbuilt(&[REAL, REAL, REAL]), None);
    }

    #[test]
    fn a_mark_wins_over_pose() {
        assert_eq!(
            unbuilt(&[MARKED_POSE]),
            Some(UnbuiltSolve::StructureControlledBySameSolve)
        );
        assert_eq!(
            unbuilt(&[POSE, MARKED, REAL]),
            Some(UnbuiltSolve::StructureControlledBySameSolve)
        );
        assert_eq!(
            unbuilt(&[POSE, POSE, MARKED_POSE]),
            Some(UnbuiltSolve::StructureControlledBySameSolve)
        );
    }

    const LISTED_REAL: PartMember = PartMember {
        sort: UnknownSort::Real,
        listed: true,
        objective: false,
    };
    const UNLISTED_REAL: PartMember = PartMember {
        sort: UnknownSort::Real,
        listed: false,
        objective: false,
    };
    const LISTED_DISCRETE: PartMember = PartMember {
        sort: UnknownSort::Discrete,
        listed: true,
        objective: false,
    };
    const UNLISTED_DISCRETE: PartMember = PartMember {
        sort: UnknownSort::Discrete,
        listed: false,
        objective: false,
    };
    const UNLISTED_OTHER: PartMember = PartMember {
        sort: UnknownSort::Other,
        listed: false,
        objective: false,
    };
    const LISTED_REAL_WITH_OBJECTIVE: PartMember = PartMember {
        sort: UnknownSort::Real,
        listed: true,
        objective: true,
    };
    const UNLISTED_DISCRETE_WITH_OBJECTIVE: PartMember = PartMember {
        sort: UnknownSort::Discrete,
        listed: false,
        objective: true,
    };

    #[test]
    fn a_part_whose_unknowns_are_all_listed_answers_no_kind_of_its_own() {
        assert_eq!(unbuilt_part(&[LISTED_REAL, LISTED_DISCRETE]), None);
        assert_eq!(unbuilt_part(&[LISTED_REAL]), None);
    }

    /// A part some unknown of which no candidates are listed for is the
    /// kind of the search that would derive them, by the part's sorts.
    #[test]
    fn a_part_with_an_unlisted_unknown_names_the_search_that_would_derive_its_candidates() {
        for (part, kind, task) in [
            (&[UNLISTED_REAL][..], UnbuiltSolve::RealSearch, 11848),
            (
                &[LISTED_REAL, UNLISTED_REAL],
                UnbuiltSolve::RealSearch,
                11848,
            ),
            (&[UNLISTED_DISCRETE], UnbuiltSolve::DiscreteSearch, 11847),
            (&[UNLISTED_OTHER], UnbuiltSolve::DiscreteSearch, 11847),
            (
                &[LISTED_DISCRETE, UNLISTED_OTHER],
                UnbuiltSolve::DiscreteSearch,
                11847,
            ),
            (
                &[LISTED_REAL, UNLISTED_DISCRETE],
                UnbuiltSolve::DiscreteAndRealInOnePart,
                11851,
            ),
            (
                &[UNLISTED_REAL, LISTED_DISCRETE],
                UnbuiltSolve::DiscreteAndRealInOnePart,
                11851,
            ),
        ] {
            assert_eq!(unbuilt_part(part), Some(kind), "{part:?}");
            assert_eq!(kind.task(), task, "{kind:?}");
        }
    }

    /// A part one of whose unknowns a used objective's term can affect is
    /// the written objective's (#11842), listed or not.
    #[test]
    fn a_part_an_objective_reaches_is_a_written_objective_or_default() {
        for part in [
            &[LISTED_REAL_WITH_OBJECTIVE][..],
            &[LISTED_DISCRETE, LISTED_REAL_WITH_OBJECTIVE],
            &[UNLISTED_DISCRETE_WITH_OBJECTIVE, LISTED_REAL],
            &[UNLISTED_REAL, UNLISTED_DISCRETE_WITH_OBJECTIVE],
        ] {
            let kind = unbuilt_part(part);
            assert_eq!(
                kind,
                Some(UnbuiltSolve::WrittenObjectiveOrDefault),
                "{part:?}"
            );
            assert_eq!(kind.map(UnbuiltSolve::task), Some(11842));
        }
    }

    #[test]
    fn a_part_s_answer_does_not_depend_on_the_order_of_its_unknowns() {
        let parts: [&[PartMember]; 5] = [
            &[LISTED_REAL, UNLISTED_DISCRETE, LISTED_DISCRETE],
            &[UNLISTED_OTHER, LISTED_DISCRETE, UNLISTED_DISCRETE],
            &[UNLISTED_REAL, LISTED_REAL, UNLISTED_REAL],
            &[UNLISTED_REAL, LISTED_DISCRETE, LISTED_REAL_WITH_OBJECTIVE],
            &[LISTED_DISCRETE, LISTED_REAL],
        ];
        for part in parts {
            let forward = unbuilt_part(part);
            let mut reversed = part.to_vec();
            reversed.reverse();
            assert_eq!(unbuilt_part(&reversed), forward, "{part:?}");
            let mut rotated = part.to_vec();
            rotated.rotate_left(1);
            assert_eq!(unbuilt_part(&rotated), forward, "{part:?}");
        }
    }

    #[test]
    fn the_answer_does_not_depend_on_the_order_of_the_unknowns() {
        let groups: [&[GroupMember]; 5] = [
            &[REAL, MARKED, POSE],
            &[POSE, REAL, REAL],
            &[POSE, POSE, MARKED_POSE],
            &[REAL, REAL, REAL],
            &[POSE, POSE],
        ];
        for group in groups {
            let forward = unbuilt(group);
            let mut reversed = group.to_vec();
            reversed.reverse();
            assert_eq!(unbuilt(&reversed), forward, "{group:?}");
            let mut rotated = group.to_vec();
            rotated.rotate_left(1);
            assert_eq!(unbuilt(&rotated), forward, "{group:?}");
        }
    }
}
