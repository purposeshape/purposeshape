//! Which kinds of problem a group cannot be solved for yet
//! (docs/prds/solve-on-the-core.md 5.12): the kinds the planning step
//! answers from declarations alone: an unknown marked by the presence
//! relation (structure another unknown of the same solve controls) and
//! pose unknowns. "Pose and real" is judged on the group, as PRD 12.5
//! states, since only ε₂ splits a group into parts. Leaves ζ/μ₂ add several
//! tied unknowns and ε₂ the part-level kinds, each in this one function.

use reify_eval_instances::UnbuiltSolve;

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

#[cfg(test)]
mod tests {
    use reify_eval_instances::UnbuiltSolve;

    use super::{GroupMember, unbuilt};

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
