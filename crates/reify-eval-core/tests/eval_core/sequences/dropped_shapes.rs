//! The census of a path dropped from a request's demand (contract 4.4,
//! sixth bullet, leaf ξ₂), from what the session knew when the first
//! request on a snapshot inherited: the paths each live request on the
//! snapshot edited from had been told and then had dropped from its
//! demand. A path that stops being demanded leaves what its request keeps,
//! so the new snapshot does not inherit it unless a live request there
//! still keeps it, told it or told a path whose answer read it: where the
//! edit changed an input its answer read there and the new request
//! demands it, it is answered afresh.

use std::collections::BTreeSet;
use std::slice;

use super::design::{Key, ModelPath};
use super::inherited_shapes::{inputs_read, places_reached};
use super::reach::Shape;
use super::reference::Reference;

/// The shapes reached by the first request on a snapshot, demanding
/// `demanded`, which inherited from the snapshot `earlier` answers, where
/// the live requests had been told and then had dropped `dropped_there`,
/// and had been told `kept_there`, the edit between the two having changed
/// the inputs `changed`.
pub fn shapes<'a>(
    dropped_there: impl IntoIterator<Item = &'a ModelPath>,
    kept_there: &[ModelPath],
    demanded: &[ModelPath],
    changed: &BTreeSet<Key>,
    earlier: &mut Reference,
) -> BTreeSet<Shape> {
    let still_kept = places_reached(earlier, kept_there);
    let demanded_again = dropped_there
        .into_iter()
        .filter(|path| demanded.contains(path) && !still_kept.contains(*path));
    let mut reached = BTreeSet::new();
    for path in demanded_again {
        let read = inputs_read(earlier, slice::from_ref(path));
        if !read.is_disjoint(changed) {
            reached.insert(Shape::DroppedEditedDemandedAgain);
        }
    }
    reached
}

mod tests {
    use std::collections::BTreeSet;

    use super::super::design::{
        Inputs, Key, ModelPath, cell, declaration, declarer, input, inputs, int, members, named,
        path, root, scope, step,
    };
    use super::super::reach::Shape;
    use super::super::reference::Reference;
    use super::shapes;

    /// Root scope "r": a, a cell over the input g; b, a cell over the
    /// input h; c, a cell over a.
    fn design() -> Inputs {
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("a"), cell([input("g")])),
                    (step("b"), cell([input("h")])),
                    (step("c"), cell([declarer([step("a")])])),
                ]),
            ),
            (named("g"), int(1)),
            (named("h"), int(2)),
        ])
    }

    fn r(name: &str) -> ModelPath {
        path("r", [step(name)])
    }

    /// The census, `dropped` and `kept` there, for `demanded` after an
    /// edit of `changed`.
    fn reached(
        dropped: &[ModelPath],
        kept: &[ModelPath],
        demanded: &[ModelPath],
        changed: &str,
    ) -> BTreeSet<Shape> {
        let changed: BTreeSet<Key> = BTreeSet::from([named(changed)]);
        let mut earlier = Reference::new(design());
        shapes(dropped, kept, demanded, &changed, &mut earlier)
    }

    #[test]
    fn a_dropped_path_whose_read_was_edited_demanded_again_reaches_the_shape() {
        let found = reached(&[r("a")], &[r("b")], &[r("b"), r("a")], "g");
        assert_eq!(found, BTreeSet::from([Shape::DroppedEditedDemandedAgain]));
    }

    #[test]
    fn a_dropped_path_whose_reads_the_edit_left_does_not() {
        assert_eq!(reached(&[r("a")], &[], &[r("a")], "h"), BTreeSet::new());
    }

    #[test]
    fn a_dropped_path_the_new_request_does_not_demand_does_not() {
        assert_eq!(reached(&[r("a")], &[], &[r("b")], "g"), BTreeSet::new());
    }

    #[test]
    fn nothing_dropped_reaches_nothing() {
        assert_eq!(reached(&[], &[], &[r("a"), r("b")], "g"), BTreeSet::new());
    }

    #[test]
    fn a_dropped_path_another_live_request_was_told_is_still_kept_and_does_not() {
        assert_eq!(
            reached(&[r("a")], &[r("a")], &[r("a")], "g"),
            BTreeSet::new()
        );
    }

    #[test]
    fn a_dropped_path_a_kept_answer_read_is_still_kept_and_does_not() {
        assert_eq!(
            reached(&[r("a")], &[r("c")], &[r("a")], "g"),
            BTreeSet::new()
        );
    }
}
