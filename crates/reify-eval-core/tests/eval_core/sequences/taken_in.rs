//! What a view-opener took in before its first view: "decided when it
//! opens its first view, by what it has taken in: its declaration and
//! every read before that view" (contract 6). Read off the reference's
//! trace of the reference the opener ran in, not off the reference's
//! levels, so it shares no rule with the core: a backward walk from the
//! opener over what declared each node and what each node's work reached,
//! collecting each view-opener it meets and walking no further past one.
//! An opener's reads through its views are filed in its trials, so what
//! its own work reached here is what it read before its view.

mod tests {
    use std::collections::BTreeSet;

    use super::super::design::{index, step};
    use super::super::reference::Reference;
    use super::super::under_probe::{group_inputs, group_members, p, s2, s3, three_views};
    use super::super::under_r::{at, probed, r};
    use super::taken_in;

    #[test]
    fn at_top_level_an_element_s_solve_took_in_the_outer_solve_and_the_others_nothing() {
        let mut reference = Reference::new(r(group_members(false), group_inputs(false)));
        let element = at(&["elems"]).child(index(0));
        for asked in [at(&["solve"]), element.child(step("m")), at(&["d", "k"])] {
            reference.answer(&asked).expect("the design is valid");
        }
        assert_eq!(
            taken_in(&reference, &element.child(step("inner"))),
            BTreeSet::from([at(&["solve"])]),
            "its collection's count reads the outer solve's solved part"
        );
        assert_eq!(taken_in(&reference, &at(&["d", "inner"])), BTreeSet::new());
        assert_eq!(taken_in(&reference, &at(&["solve"])), BTreeSet::new());
    }

    #[test]
    fn under_the_probe_s_trial_s3_took_in_s2_and_the_probe_took_in_nothing() {
        let reference = probed(&three_views(false), &p());
        let trials = reference.trials(&p());
        let first = trials.first().expect("the probe ran a trial");
        assert_eq!(
            taken_in(first.reference(), &s3()),
            BTreeSet::from([s2()])
        );
        assert_eq!(taken_in(&reference, &p()), BTreeSet::new());
    }
}
