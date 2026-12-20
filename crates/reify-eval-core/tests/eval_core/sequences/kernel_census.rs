//! The kernel census: after a trim and a drain, the boxes alive in the
//! session's world are exactly those the store's toy-shape values hold
//! (contract 5.5). A failure or an absent outcome holds no box, and two
//! results that share one allocation hold one box.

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
    fn a_stored_shape_holds_the_one_box_alive() {
        let world = toy::World::default();
        let mut core = toy::ungated_in(toy::with_toys(), &toy::Watch::default(), &world);
        let snapshot = core.snapshot([
            toy::named("side", 2_i64),
            toy::root("box", toy::shape("side")),
        ]);

        let answer = toy::answer_alone(&mut core, &snapshot, &toy::at("box"));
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

        let answer = toy::answer_alone(&mut core, &snapshot, &toy::at("box"));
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
