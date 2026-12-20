//! A part's trial (docs/prds/solve-on-the-core.md section 5.5 step 4, and
//! scenario K1 of section 9): the one place this crate opens a trial. A
//! trial supposes every present unknown of the solve's group once, each
//! part's own at the candidate's values and the others not assigned, so
//! that no unknown's cell reads the solve that is trying it. It supposes
//! nothing that is not one of the group's own unknowns: [`supposed`]
//! asserts it on names, and [`open`] again on the problem's own unknowns,
//! before `Trial::supposing`, which itself takes only an `OwnUnknown`.

use std::fmt::Debug;

use reify_eval_core::Cx;
use reify_eval_instances::before_trial::{OwnProblem, OwnUnknown};
use reify_eval_instances::{Decision, Supposed, Trial, UnknownName};
use reify_ir::Value;

/// What a trial of `part` at `candidate` supposes of each of
/// `group_present`, in its order: a part's unknown its value in
/// `candidate`, which holds one per unknown of `part` in its order; every
/// other not assigned.
///
/// # Panics
///
/// Naming K1, where `part` names an unknown not of `group_present`, or one
/// twice, or `candidate` does not give each unknown of `part` one value.
pub(crate) fn supposed<U: PartialEq + Clone + Debug>(
    group_present: &[U],
    part: &[U],
    candidate: &[Value],
) -> Vec<(U, Supposed)> {
    assert!(
        part.len() == candidate.len(),
        "K1: a candidate gives each unknown of its part one value, not {} for {part:?}",
        candidate.len()
    );
    for (at, unknown) in part.iter().enumerate() {
        assert!(
            group_present.contains(unknown),
            "K1: a trial supposes only the present unknowns of its solve's group, not {unknown:?}"
        );
        assert!(
            !part[..at].contains(unknown),
            "K1: a trial supposes each unknown once, not {unknown:?} twice"
        );
    }
    group_present
        .iter()
        .map(|unknown| {
            let supposed = part
                .iter()
                .position(|own| own == unknown)
                .map_or(Supposed::NotAssigned, |at| {
                    Supposed::Decision(Decision::decided(candidate[at].clone()))
                });
            (unknown.clone(), supposed)
        })
        .collect()
}

/// The trial of `part` at `candidate`, supposing [`supposed`]'s pairs.
pub(crate) fn trial<'a>(
    cx: &'a Cx,
    problem: &OwnProblem,
    group_present: &[UnknownName],
    part: &[UnknownName],
    candidate: &[Value],
) -> Trial<'a> {
    open(cx, problem, supposed(group_present, part, candidate))
}

/// The trial supposing `pairs`, each an unknown of `problem`'s own.
///
/// # Panics
///
/// Naming K1, where a pair names an unknown that is not one of the
/// problem's.
pub(crate) fn open<'a>(
    cx: &'a Cx,
    problem: &OwnProblem,
    pairs: Vec<(UnknownName, Supposed)>,
) -> Trial<'a> {
    let own: Vec<(OwnUnknown<'_>, Supposed)> = pairs
        .into_iter()
        .map(|(name, supposed)| (own_unknown(problem, &name), supposed))
        .collect();
    Trial::supposing(cx, own)
}

/// The problem's own unknown named `name`.
///
/// # Panics
///
/// Naming K1, where `name` is not one of the problem's unknowns.
pub(crate) fn own_unknown<'p>(problem: &'p OwnProblem, name: &UnknownName) -> OwnUnknown<'p> {
    problem
        .unknowns()
        .find(|own| own.name() == *name)
        .unwrap_or_else(|| {
            panic!("K1: a trial supposes only its solve's own unknowns, not {name:?}")
        })
}

#[cfg(test)]
mod tests {
    use reify_eval_instances::{Decision, Supposed};
    use reify_ir::Value;

    use super::supposed;

    fn decided(value: i64) -> Supposed {
        Supposed::Decision(Decision::decided(Value::Int(value)))
    }

    #[test]
    fn every_present_unknown_of_the_group_is_supposed_once_the_part_s_at_the_candidate() {
        assert_eq!(
            supposed(
                &["a", "b", "c"],
                &["c", "a"],
                &[Value::Int(3), Value::Int(1)]
            ),
            vec![
                ("a", decided(1)),
                ("b", Supposed::NotAssigned),
                ("c", decided(3)),
            ]
        );
    }

    #[test]
    fn a_part_of_the_whole_group_leaves_nothing_unassigned() {
        assert_eq!(
            supposed(&["a"], &["a"], &[Value::Int(5)]),
            vec![("a", decided(5))]
        );
    }

    #[test]
    #[should_panic(expected = "K1")]
    fn a_part_naming_an_unknown_not_of_the_group_panics_naming_k1() {
        supposed(&["a", "b"], &["a", "z"], &[Value::Int(1), Value::Int(2)]);
    }

    #[test]
    #[should_panic(expected = "\"z\"")]
    fn a_part_naming_an_unknown_not_of_the_group_panics_naming_it() {
        supposed(&["a", "b"], &["z"], &[Value::Int(1)]);
    }

    #[test]
    #[should_panic(expected = "K1")]
    fn a_part_naming_an_unknown_twice_panics_naming_k1() {
        supposed(&["a", "b"], &["a", "a"], &[Value::Int(1), Value::Int(2)]);
    }

    #[test]
    #[should_panic(expected = "K1")]
    fn a_candidate_of_other_than_one_value_per_unknown_of_its_part_panics_naming_k1() {
        supposed(&["a", "b"], &["a", "b"], &[Value::Int(1)]);
    }
}
