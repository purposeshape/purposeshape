//! The census of a path dropped from a request's demand (contract 4.4,
//! sixth bullet, leaf ξ₂), from what the session knew when the first
//! request on a snapshot inherited: the paths each live request on the
//! snapshot edited from had been told and then had dropped from its
//! demand. A path that stops being demanded leaves what its request keeps,
//! so the new snapshot does not inherit it: where the edit changed an
//! input its answer read there and the new request demands it, it is
//! answered afresh.

use std::collections::BTreeSet;
use std::slice;

use super::design::{Key, ModelPath};
use super::inherited_shapes::inputs_read;
use super::reach::Shape;
use super::reference::Reference;

/// The shapes reached by the first request on a snapshot, demanding
/// `demanded`, which inherited from the snapshot `earlier` answers, where
/// the live requests had been told and then had dropped `dropped_there`,
/// the edit between the two having changed the inputs `changed`.
pub fn shapes<'a>(
    dropped_there: impl IntoIterator<Item = &'a ModelPath>,
    demanded: &[ModelPath],
    changed: &BTreeSet<Key>,
    earlier: &mut Reference,
) -> BTreeSet<Shape> {
    let demanded_again = dropped_there
        .into_iter()
        .filter(|path| demanded.contains(path));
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
        Inputs, Key, ModelPath, cell, declaration, input, inputs, int, members, named, path, root,
        scope, step,
    };
    use super::super::reach::Shape;
    use super::super::reference::Reference;
    use super::shapes;

    /// Root scope "r": a, a cell over the input g; b, a cell over the
    /// input h.
    fn design() -> Inputs {
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("a"), cell([input("g")])),
                    (step("b"), cell([input("h")])),
                ]),
            ),
            (named("g"), int(1)),
            (named("h"), int(2)),
        ])
    }

    fn r(name: &str) -> ModelPath {
        path("r", [step(name)])
    }

    /// The census, a dropped there, for `demanded` after an edit of
    /// `changed`.
    fn reached(dropped: &[ModelPath], demanded: &[ModelPath], changed: &str) -> BTreeSet<Shape> {
        let changed: BTreeSet<Key> = BTreeSet::from([named(changed)]);
        let mut earlier = Reference::new(design());
        shapes(dropped, demanded, &changed, &mut earlier)
    }

    #[test]
    fn a_dropped_path_whose_read_was_edited_demanded_again_reaches_the_shape() {
        let found = reached(&[r("a")], &[r("b"), r("a")], "g");
        assert_eq!(found, BTreeSet::from([Shape::DroppedEditedDemandedAgain]));
    }

    #[test]
    fn a_dropped_path_whose_reads_the_edit_left_does_not() {
        assert_eq!(reached(&[r("a")], &[r("a")], "h"), BTreeSet::new());
    }

    #[test]
    fn a_dropped_path_the_new_request_does_not_demand_does_not() {
        assert_eq!(reached(&[r("a")], &[r("b")], "g"), BTreeSet::new());
    }

    #[test]
    fn nothing_dropped_reaches_nothing() {
        assert_eq!(reached(&[], &[r("a"), r("b")], "g"), BTreeSet::new());
    }
}
