//! The kernel census: after a trim and a drain, the boxes alive in the
//! session's world are exactly those the store's toy-shape values hold
//! (contract 5.5). A failure or an absent outcome holds no box, and two
//! results that share one allocation hold one box.

use std::any::Any;
use std::collections::BTreeSet;

use reify_eval_core::{Core, Erased, Kind, Value};

use super::mismatch::Mismatch;
use crate::held_record::Thing;
use crate::toy;

/// The boxes the store's results of the toy shape kinds hold, in either
/// mode: one for each such result that is a value. A failure or an absent
/// outcome holds none. The handle is read on the host thread, where a held
/// thing's reach is not checked and the record notes no use.
pub fn boxes_stored(core: &Core) -> BTreeSet<Thing> {
    let mut boxes = BTreeSet::new();
    let _ = core.selected_store(|result| {
        let kind = result.kind();
        if [toy::Shape::ID, toy::NondetShape::ID].contains(&kind)
            && let Some(value) = result.value()
        {
            let shape = (value as &dyn Any)
                .downcast_ref::<toy::BoxShape>()
                .unwrap_or_else(|| {
                    panic!(
                        "a stored {kind:?} value is a box, not {}",
                        <Erased as Value>::type_name(value)
                    )
                });
            boxes.insert(Thing(shape.handle.0));
        }
        false
    });
    boxes
}

/// The boxes alive in `world`: made and not released, whichever of its
/// kernels made them.
pub fn boxes_live(world: &toy::World) -> BTreeSet<Thing> {
    world.record().unreleased().into_iter().collect()
}

/// Compares, after host event `event` and the trim and drain it ended
/// with, the boxes the store holds with those alive: `Ok` where they are
/// the same; otherwise the boxes alive that no stored result holds
/// (outlived) and those a stored result holds that were released
/// (predeceased), each in order.
pub fn census(
    event: usize,
    stored: &BTreeSet<Thing>,
    live: &BTreeSet<Thing>,
) -> Result<(), Mismatch> {
    if stored == live {
        return Ok(());
    }
    Err(Mismatch::Kernel {
        event,
        outlived: live.difference(stored).copied().collect(),
        predeceased: stored.difference(live).copied().collect(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use reify_eval_core::{Answer, Kind, Outcome};

    use super::super::mismatch::Mismatch;
    use super::{boxes_live, boxes_stored, census};
    use crate::held_record::Thing;
    use crate::toy;

    fn things(numbers: &[u32]) -> BTreeSet<Thing> {
        numbers.iter().copied().map(Thing).collect()
    }

    #[test]
    fn the_same_boxes_alive_and_stored_pass() {
        assert_eq!(census(3, &things(&[1, 2]), &things(&[1, 2])), Ok(()));
    }

    #[test]
    fn a_box_alive_that_no_stored_result_holds_outlived_its_results() {
        assert_eq!(
            census(3, &things(&[1]), &things(&[1, 2])),
            Err(Mismatch::Kernel {
                event: 3,
                outlived: vec![Thing(2)],
                predeceased: vec![],
            })
        );
    }

    #[test]
    fn a_box_a_stored_result_holds_that_was_released_predeceased_it() {
        assert_eq!(
            census(3, &things(&[1, 3]), &things(&[1])),
            Err(Mismatch::Kernel {
                event: 3,
                outlived: vec![],
                predeceased: vec![Thing(3)],
            })
        );
    }

    #[test]
    fn a_kernel_mismatch_names_its_boxes_in_both_directions() {
        let mismatch = census(3, &things(&[1, 3]), &things(&[1, 2])).unwrap_err();
        assert_eq!(
            mismatch.to_string(),
            "after event 3, trimmed and drained: the toy kernel holds thing 2, which no stored \
             result holds; the toy kernel released thing 3, which a stored result holds"
        );
    }

    #[test]
    fn a_kernel_mismatch_built_with_no_box_says_none_differs() {
        let mismatch = Mismatch::Kernel {
            event: 3,
            outlived: vec![],
            predeceased: vec![],
        };
        assert_eq!(
            mismatch.to_string(),
            "after event 3, trimmed and drained: no box differs, though a kernel mismatch \
             names at least one"
        );
    }

    #[test]
    fn a_stored_shape_holds_the_one_box_alive() {
        let world = toy::World::default();
        let mut core = toy::ungated_in(toy::with_toys(), &toy::Watch::default(), &world);
        let snapshot = core.snapshot([
            toy::named("side", 2_i64),
            toy::root("box", toy::shape("side")),
        ]);

        let at = toy::at("box");
        let (request, events) = toy::evaluate_to_rest(&mut core, &snapshot, &[&at]);
        let answer = toy::the_answer(&events, &request, &at);
        assert!(
            matches!(answer, Answer::Final(Outcome::Value(_))),
            "{answer:?}"
        );
        core.drain();

        let stored = boxes_stored(&core);
        assert_eq!(stored.len(), 1, "{stored:?}");
        assert_eq!(stored, boxes_live(&world));
    }

    #[test]
    fn a_stored_absent_shape_holds_no_box() {
        let world = toy::World::default();
        let mut core = toy::ungated_in(toy::with_toys(), &toy::Watch::default(), &world);
        let snapshot = core.snapshot([toy::root("box", toy::shape("side"))]);

        let at = toy::at("box");
        let (request, events) = toy::evaluate_to_rest(&mut core, &snapshot, &[&at]);
        let answer = toy::the_answer(&events, &request, &at);
        assert_eq!(
            answer.downcast::<toy::BoxShape>(),
            Answer::Final(Outcome::Absent)
        );
        core.drain();

        let mut shapes = 0;
        let _ = core.selected_store(|result| {
            if result.kind() == toy::Shape::ID {
                shapes += 1;
            }
            false
        });
        assert_eq!(shapes, 1, "the absent shape's result is stored");
        assert_eq!(boxes_stored(&core), BTreeSet::new());
        assert_eq!(boxes_stored(&core), boxes_live(&world));
    }
}
