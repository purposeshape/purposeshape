//! The census of a limit setting changed across an inheritance (contract
//! 7.6, leaf ξ₃), from the reference interpreter's answers in the snapshot
//! edited from and in the new one, with no code shared with the core. Once
//! a request that inherited is answered in full, it looks at each place
//! kept in the snapshot edited from and answered in the new one, where the
//! two snapshots' settings differ: a place the depth change made too deep,
//! one it made legal, and one the children change moved across the
//! children setting.

use std::collections::BTreeSet;

use reify_eval_core::{Failure, Limit};

use super::design::{Inputs, Key, ModelPath, Val};
use super::expected::{Expect, Expected};
use super::inherited_shapes::{Side, places_reached};
use super::reach::Shape;
use super::reference::Reference;

/// The shapes of a changed limit setting a request on `later`, which
/// inherited from `earlier`, reached.
pub fn shapes(earlier: Side<'_>, later: Side<'_>) -> BTreeSet<Shape> {
    let differs = |limit| setting(earlier.inputs, limit) != setting(later.inputs, limit);
    let (depth, children) = (differs(Limit::Depth), differs(Limit::ChildrenPerNode));
    let mut reached = BTreeSet::new();
    if !depth && !children {
        return reached;
    }
    let kept = places_reached(earlier.reference, earlier.demanded);
    let answered = places_reached(later.reference, later.demanded);
    for place in kept.intersection(&answered) {
        let before = failure_at(earlier.reference, place);
        let after = failure_at(later.reference, place);
        let too_deep = |failure: &Option<Failure>| matches!(failure, Some(Failure::TooDeep { .. }));
        if depth && !too_deep(&before) && too_deep(&after) {
            reached.insert(Shape::InheritedLimitMadePathTooDeep);
        }
        if depth && too_deep(&before) && !too_deep(&after) {
            reached.insert(Shape::InheritedLimitMadeTooDeepPathLegal);
        }
        let too_many =
            |failure: &Option<Failure>| matches!(failure, Some(Failure::TooManyChildren { .. }));
        if children && too_many(&before) != too_many(&after) {
            reached.insert(Shape::InheritedChildrenSettingMovedNode);
        }
    }
    reached
}

/// The setting of `limit` among `inputs`, if any.
fn setting(inputs: &Inputs, limit: Limit) -> Option<&Val> {
    inputs.get(&Key::Limit(limit))
}

/// The failure `reference` answers at `place`; none where it answers
/// otherwise.
fn failure_at(reference: &mut Reference, place: &ModelPath) -> Option<Failure> {
    match reference.answer(place) {
        Ok(Expected {
            outcome: Expect::Failure(failure),
            ..
        }) => Some(failure),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::case::{Case, HostEvent, Then};
    use super::super::design::*;
    use super::super::reach::{Reach, Shape};
    use super::super::session::{check, toy_core};

    /// The three shapes of a changed limit setting.
    const SHAPES: [Shape; 3] = [
        Shape::InheritedLimitMadePathTooDeep,
        Shape::InheritedLimitMadeTooDeepPathLegal,
        Shape::InheritedChildrenSettingMovedNode,
    ];

    /// Root scope "r": c, a collection of two cells over the input x, its
    /// elements at depth 2; and reader, a cell over c/[0]. The input u is
    /// read by nothing. `limit` is set to `setting`.
    fn design(limit: Key, setting: u64) -> Inputs {
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("c"), collection(input("two"), input("element"))),
                    (step("reader"), cell([declarer([step("c"), index(0)])])),
                ]),
            ),
            (named("element"), declaration(cell([input("x")]))),
            (named("two"), int(2)),
            (named("x"), int(5)),
            (named("u"), int(0)),
            (limit, bound(setting)),
        ])
    }

    /// The reader demanded on the design with `limit` at `first`, left
    /// `then`; then edited to `second` and demanded again, left `then`;
    /// then edited to `third` and demanded again, ended. Each edit sets
    /// what `edit` gives for its setting.
    fn three_settings(
        limit: Key,
        [first, second, third]: [u64; 3],
        then: Then,
        edit: impl Fn(u64) -> Vec<(Key, Option<Val>)>,
    ) -> Reach {
        let demand = || vec![path("r", [step("reader")])];
        let evaluate = |on, then| HostEvent::Evaluate {
            on,
            paths: demand(),
            budget: None,
            then,
        };
        let case = Case {
            inputs: design(limit, first),
            events: vec![
                evaluate(0, then),
                HostEvent::Edit {
                    from: 0,
                    changes: edit(second),
                },
                evaluate(1, then),
                HostEvent::Edit {
                    from: 1,
                    changes: edit(third),
                },
                evaluate(2, Then::End),
            ],
        };
        check(&case, &toy_core).unwrap_or_else(|mismatch| panic!("{mismatch}"))
    }

    /// An edit setting `limit` to the setting it is given.
    fn setting_to(limit: Key) -> impl Fn(u64) -> Vec<(Key, Option<Val>)> {
        move |setting| vec![(limit.clone(), Some(bound(setting)))]
    }

    #[test]
    fn a_depth_setting_lowered_then_raised_across_inheritances_reaches_both_depth_shapes() {
        let reach = three_settings(
            depth_limit(),
            [2, 1, 3],
            Then::Leave,
            setting_to(depth_limit()),
        );
        assert_eq!(
            reach.count(Shape::InheritedLimitMadePathTooDeep),
            1,
            "{reach:?}"
        );
        assert_eq!(
            reach.count(Shape::InheritedLimitMadeTooDeepPathLegal),
            1,
            "{reach:?}"
        );
    }

    #[test]
    fn a_children_setting_lowered_then_raised_across_inheritances_moves_a_node_twice() {
        let children = children_limit();
        let reach = three_settings(
            children.clone(),
            [2, 1, 3],
            Then::Leave,
            setting_to(children),
        );
        assert_eq!(
            reach.count(Shape::InheritedChildrenSettingMovedNode),
            2,
            "{reach:?}"
        );
    }

    #[test]
    fn settings_changed_with_no_live_request_reach_no_shape_of_a_changed_limit() {
        for limit in [depth_limit(), children_limit()] {
            let reach = three_settings(limit.clone(), [2, 1, 3], Then::End, setting_to(limit));
            for shape in SHAPES {
                assert_eq!(reach.count(shape), 0, "{shape:?}: {reach:?}");
            }
        }
    }

    #[test]
    fn an_unrelated_edit_under_equal_settings_reaches_no_shape_of_a_changed_limit() {
        let unrelated = |value| vec![(named("u"), Some(int(i64::try_from(value).expect("small"))))];
        let reach = three_settings(depth_limit(), [2, 1, 3], Then::Leave, unrelated);
        assert!(reach.count(Shape::Inherited) > 0, "{reach:?}");
        for shape in SHAPES {
            assert_eq!(reach.count(shape), 0, "{shape:?}: {reach:?}");
        }
    }
}
