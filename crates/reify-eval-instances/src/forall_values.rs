//! The forall-values kind (PRD 5.4): a forall block over a range of `Int`,
//! a list or a set of values gives one verdict per value, each its own
//! constraint, about that value, at the value's position below the block,
//! or for a set's member at the step holding its element key, never at a
//! position taken from the order the evaluator keeps the set in, so the
//! summary, which reads the verdicts as constraints, lists a set's in key
//! order. A guarded block reads its
//! guards first ([`declaration_choice::choose`]). It then evaluates the unit of what it
//! ranges over in rounds, as the constraint kind evaluates its unit: an
//! undefined range leaves the block's presence undetermined, naming that
//! unit, and a failed read blocks it. A range is held by its two ends, never
//! as a list, and its steps are yielded without being built, so the core's
//! limit on children reads them only to one past the setting. In a purpose
//! instance it is passed the subjects, and passes them on to each
//! constraint ([`crate::subject_bindings`]).

use std::ops::RangeInclusive;
use std::slice;

use reify_core::{ElementKey, PathElement};
use reify_eval_core::{Cx, Declaration, Hash128, Kind, KindId, Produced, Ref, Step};
use reify_eval_source::Unit;
use reify_ir::{Value, members_by_element_key};

use crate::adapter::drive::{self, Ended};
use crate::cause::Undefined;
use crate::cell_result::CellResult;
use crate::content::content_of;
use crate::core_seam;
use crate::declaration_choice;
use crate::declarations::{self, SummaryReads, VALUES};
use crate::failure::InstanceFailure;
use crate::kind_ids;
use crate::presence::PresenceUndetermined;
use crate::step_map;
use crate::subject_bindings::{SUBJECT_NAMES, SubjectNames};

pub(crate) struct ForallValuesKind;

/// The values a forall block ranges over, and the subjects it passes on to
/// the constraint it declares about each.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BlockValues {
    values: Values,
    subjects: SubjectNames,
}

impl BlockValues {
    fn content(&self) -> Hash128 {
        content_of(&(self.values.content(), self.subjects.content()))
    }
}

/// The values a forall block ranges over, the value at position `p` being
/// the one its constraint at `element(p)` is about, and a set's member at
/// key `k` the one its constraint at `element(@k)` is about.
#[derive(Debug, Clone, PartialEq)]
enum Values {
    /// The integers from `first` to `last`, both included; never empty.
    Range { first: i64, last: i64 },
    /// A list's values, in order. A range with no values is held as an
    /// empty list.
    List(Vec<CellResult>),
    /// A set's members, each with its element key, in the order of the keys
    /// ([`members_by_element_key`]).
    Set(Vec<(ElementKey, CellResult)>),
}

impl Values {
    /// The values the range from `lower` to `upper`, each end included or
    /// not as written, holds.
    fn range(lower: i64, lower_inclusive: bool, upper: i64, upper_inclusive: bool) -> Self {
        let first = i128::from(lower) + i128::from(!lower_inclusive);
        let last = i128::from(upper) - i128::from(!upper_inclusive);
        if last < first {
            return Values::List(Vec::new());
        }
        let end = |at: i128| i64::try_from(at).expect("an end of a non-empty range lies within it");
        Values::Range {
            first: end(first),
            last: end(last),
        }
    }

    /// The values of `items`, each as [`item`] holds it.
    fn list(items: &[Value]) -> Self {
        Values::List(items.iter().map(item).collect())
    }

    /// The members of a set as [`members_by_element_key`] lists them, each
    /// at its element key, in the order of the keys, and each as [`item`]
    /// holds it.
    fn set(in_key_order: Vec<(ElementKey, &Value)>) -> Self {
        debug_assert!(
            in_key_order.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "a set's members are listed in the order of their keys"
        );
        Values::Set(
            in_key_order
                .into_iter()
                .map(|(key, member)| (key, item(member)))
                .collect(),
        )
    }

    /// The value at `element`: for a range or a list the one at its
    /// position, none past the last; for a set the member at its key, none
    /// for a key it does not hold; none for any other element.
    fn at(&self, element: &PathElement) -> Option<CellResult> {
        match (self, element) {
            (Values::Range { first, last }, PathElement::Index(position)) => {
                let value = first.checked_add_unsigned(*position)?;
                (value <= *last).then(|| CellResult::new(Value::Int(value), None, &[]))
            }
            (Values::List(values), PathElement::Index(position)) => usize::try_from(*position)
                .ok()
                .and_then(|position| values.get(position))
                .cloned(),
            (Values::Set(members), PathElement::SetMember(key)) => members
                .binary_search_by_key(key, |(member_key, _)| *member_key)
                .ok()
                .map(|at| members[at].1.clone()),
            _ => None,
        }
    }

    /// The step of each value, yielded in order without being built up
    /// front: a range's and a list's by position, a set's by key.
    fn steps(&self) -> Steps<'_> {
        match self {
            Values::Range { first, last } => Steps::Positions(Some(0..=last.abs_diff(*first))),
            Values::List(values) => {
                Steps::Positions((values.len() as u64).checked_sub(1).map(|last| 0..=last))
            }
            Values::Set(members) => Steps::Members(members.iter()),
        }
    }

    fn content(&self) -> Hash128 {
        match self {
            Values::Range { first, last } => content_of(&(0u8, first, last)),
            Values::List(values) => {
                let contents: Vec<Hash128> = values.iter().map(CellResult::content).collect();
                content_of(&(1u8, contents))
            }
            Values::Set(members) => {
                let contents: Vec<(ElementKey, Hash128)> = members
                    .iter()
                    .map(|(key, member)| (*key, member.content()))
                    .collect();
                content_of(&(2u8, contents))
            }
        }
    }
}

/// The steps of a block's values ([`Values::steps`]).
enum Steps<'a> {
    /// A range's or a list's, one per position from the first to the last;
    /// none where there is no value.
    Positions(Option<RangeInclusive<u64>>),
    /// A set's, one per member at its key, in the order of the keys.
    Members(slice::Iter<'a, (ElementKey, CellResult)>),
}

impl Iterator for Steps<'_> {
    type Item = Step;

    fn next(&mut self) -> Option<Step> {
        let element = match self {
            Steps::Positions(positions) => PathElement::Index(positions.as_mut()?.next()?),
            Steps::Members(members) => PathElement::SetMember(members.next()?.0),
        };
        Some(step_map::element(&element))
    }
}

/// An item of a list or a set: a defined item as it is, an undefined one
/// as an operation that had no value, since the collection gives no cause
/// of its own for one item.
fn item(value: &Value) -> CellResult {
    let undefined = value.is_undef().then(Undefined::operation);
    CellResult::new(value.clone(), undefined, &[])
}

impl Kind for ForallValuesKind {
    type Out = BlockValues;
    const ID: KindId = kind_ids::FORALL_VALUES;
    const VERSION: u32 = 7;

    async fn run(cx: &Cx) -> Produced<BlockValues> {
        if let Err(answered) = declaration_choice::choose(cx, Self::ID).await {
            return answered;
        }
        let subjects =
            match core_seam::optional::<SubjectNames, _>(cx, &Ref::binding(SUBJECT_NAMES)).await {
                Ok(subjects) => subjects.as_deref().cloned().unwrap_or_default(),
                Err(answered) => return answered,
            };
        let over = |values| BlockValues { values, subjects };
        let at = Ref::binding(VALUES);
        let unit = match core_seam::need::<Unit, _>(cx, &at).await {
            Ok(unit) => unit,
            Err(answered) => return answered,
        };
        match drive::run(cx, &unit, None).await {
            Ended::Finished(end) => match end.value {
                Value::Range {
                    lower: Some(lower),
                    upper: Some(upper),
                    lower_inclusive,
                    upper_inclusive,
                } => match (*lower, *upper) {
                    (Value::Int(lower), Value::Int(upper)) => core_seam::value(over(
                        Values::range(lower, lower_inclusive, upper, upper_inclusive),
                    )),
                    ends => panic!(
                        "a forall block's range unit is built only for two `Int` bounds, \
                         and gave the ends {ends:?}"
                    ),
                },
                Value::List(items) => core_seam::value(over(Values::list(&items))),
                Value::Set(members) => {
                    core_seam::value(over(Values::set(members_by_element_key(&members))))
                }
                Value::Undef => {
                    let undefined = end.undefined.expect("an undefined unit end has its cause");
                    let undetermined = PresenceUndetermined {
                        undefined_at: at,
                        class: undefined.class(),
                    };
                    core_seam::presence_undetermined(Self::ID, &undetermined)
                }
                other => panic!(
                    "a forall block's range unit is built only for a range of `Int`, a list \
                     or a set, and gave {other:?}"
                ),
            },
            Ended::Blocked(at) => core_seam::blocked_by(at),
            Ended::Unsupplied(unbuilt) => {
                core_seam::failed(Self::ID, &InstanceFailure::NotBuilt(unbuilt))
            }
        }
    }

    fn content(out: &BlockValues) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &BlockValues, step: &Step) -> Option<Declaration> {
        if *step == step_map::summary() {
            return Some(declarations::summary(&SummaryReads {
                constraints: out.values.steps().collect(),
                ..SummaryReads::default()
            }));
        }
        out.values
            .at(&step_map::element_of(step)?)
            .map(|value| declarations::value_constraint(&value, step, &out.subjects))
    }

    fn steps(out: &BlockValues) -> impl Iterator<Item = Step> {
        out.values.steps().chain([step_map::summary()])
    }

    fn size(out: &BlockValues) -> u64 {
        let listed = match &out.values {
            Values::Range { .. } => 0,
            Values::List(values) => std::mem::size_of_val(values.as_slice()),
            Values::Set(members) => std::mem::size_of_val(members.as_slice()),
        };
        u64::try_from(std::mem::size_of_val(out) + listed).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use reify_core::PathElement;
    use reify_eval_core::{Kind, Step};
    use reify_ir::{Value, members_by_element_key};

    use super::{BlockValues, ForallValuesKind, Steps, Values};
    use crate::cause::Undefined;
    use crate::cell_result::CellResult;
    use crate::declarations::{self, SummaryReads};
    use crate::step_map;
    use crate::subject_bindings::SubjectNames;
    use crate::test_support::declared_steps;

    fn at(position: u64) -> Step {
        step_map::element(&PathElement::Index(position))
    }

    fn int(value: i64) -> CellResult {
        CellResult::new(Value::Int(value), None, &[])
    }

    /// A block over `values`, outside any purpose instance.
    fn over(values: Values) -> BlockValues {
        BlockValues {
            values,
            subjects: SubjectNames::default(),
        }
    }

    #[test]
    fn a_range_declares_one_constraint_per_value_then_its_summary() {
        let block = over(Values::range(3, true, 5, true));
        assert_eq!(
            declared_steps::<ForallValuesKind>(&block),
            [at(0), at(1), at(2), step_map::summary()]
        );
        assert_eq!(
            ForallValuesKind::declares(&block, &at(2)),
            Some(declarations::value_constraint(
                &int(5),
                &at(2),
                SubjectNames::NONE
            ))
        );
        assert!(ForallValuesKind::declares(&block, &at(3)).is_none());
        assert_eq!(
            ForallValuesKind::declares(&block, &step_map::summary()),
            Some(declarations::summary(&SummaryReads {
                constraints: vec![at(0), at(1), at(2)],
                ..SummaryReads::default()
            }))
        );
    }

    #[test]
    fn an_exclusive_end_leaves_its_value_out_and_an_empty_range_holds_none() {
        let upper_excluded = over(Values::range(0, true, 2, false));
        assert_eq!(
            declared_steps::<ForallValuesKind>(&upper_excluded),
            [at(0), at(1), step_map::summary()]
        );
        assert_eq!(
            Values::range(0, false, 2, true).at(&PathElement::Index(0)),
            Some(int(1))
        );
        let empty = over(Values::range(2, true, 1, true));
        assert_eq!(empty.values, Values::List(Vec::new()));
        assert_eq!(
            declared_steps::<ForallValuesKind>(&empty),
            [step_map::summary()]
        );
    }

    #[test]
    fn the_widest_range_is_held_by_its_ends() {
        let widest = Values::range(i64::MIN, true, i64::MAX, true);
        let Steps::Positions(Some(positions)) = widest.steps() else {
            panic!("a range's steps are by position");
        };
        assert_eq!(positions, 0..=u64::MAX);
        assert_eq!(
            widest.at(&PathElement::Index(u64::MAX)),
            Some(int(i64::MAX))
        );
        assert_eq!(
            Values::range(i64::MAX, false, i64::MAX, true),
            Values::List(Vec::new())
        );
    }

    #[test]
    fn a_list_holds_each_value_and_an_undefined_one_as_an_operation_with_none() {
        let block = over(Values::list(&[Value::Int(7), Value::Undef]));
        assert_eq!(
            declared_steps::<ForallValuesKind>(&block),
            [at(0), at(1), step_map::summary()]
        );
        assert_eq!(block.values.at(&PathElement::Index(0)), Some(int(7)));
        assert_eq!(
            block.values.at(&PathElement::Index(1)),
            Some(CellResult::new(
                Value::Undef,
                Some(Undefined::operation()),
                &[]
            ))
        );
        assert_eq!(block.values.at(&PathElement::Index(2)), None);
    }

    /// Two `Int` values a set keeps in one order (`first < second`) whose
    /// element keys run the other way, so a block over them bites on the
    /// order it declares them in. Keys are the same in every run.
    fn kept_against_key_order() -> (i64, i64) {
        let key = |n: i64| Value::Int(n).element_key();
        (1..=20)
            .flat_map(|first| (first + 1..=20).map(move |second| (first, second)))
            .find(|&(first, second)| key(first) > key(second))
            .expect("two of 1..=20 whose keys run against their order")
    }

    /// The step of the constraint about the set's member `value`.
    fn member(value: i64) -> Step {
        step_map::element(&PathElement::SetMember(Value::Int(value).element_key()))
    }

    #[test]
    fn a_set_declares_one_constraint_per_member_at_its_key_in_key_order_then_its_summary() {
        let (first, second) = kept_against_key_order();
        let block = over(Values::set(members_by_element_key(&BTreeSet::from([
            Value::Int(first),
            Value::Int(second),
        ]))));
        assert_eq!(
            declared_steps::<ForallValuesKind>(&block),
            [member(second), member(first), step_map::summary()]
        );
        for value in [first, second] {
            assert_eq!(
                ForallValuesKind::declares(&block, &member(value)),
                Some(declarations::value_constraint(
                    &int(value),
                    &member(value),
                    SubjectNames::NONE
                )),
                "{value}"
            );
        }
        assert!(ForallValuesKind::declares(&block, &at(0)).is_none());
        let outside = (1..=20)
            .find(|n| ![first, second].contains(n))
            .expect("a value the set does not hold");
        assert!(ForallValuesKind::declares(&block, &member(outside)).is_none());
        assert_eq!(
            ForallValuesKind::declares(&block, &step_map::summary()),
            Some(declarations::summary(&SummaryReads {
                constraints: vec![member(second), member(first)],
                ..SummaryReads::default()
            }))
        );
    }

    /// A block over a set and one over a list of the same values, in the
    /// set's key order, have different contents, so the stored result of
    /// one is never taken for the other's.
    #[test]
    fn a_set_and_a_list_of_the_same_values_differ_in_content() {
        let (first, second) = kept_against_key_order();
        let set = over(Values::set(members_by_element_key(&BTreeSet::from([
            Value::Int(first),
            Value::Int(second),
        ]))));
        let list = over(Values::list(&[Value::Int(second), Value::Int(first)]));
        assert_ne!(set.content(), list.content());
    }

    #[test]
    fn two_value_constraints_whose_values_differ_are_different_declarations() {
        assert_ne!(
            declarations::value_constraint(&int(1), &at(0), SubjectNames::NONE),
            declarations::value_constraint(&int(2), &at(0), SubjectNames::NONE)
        );
    }
}
