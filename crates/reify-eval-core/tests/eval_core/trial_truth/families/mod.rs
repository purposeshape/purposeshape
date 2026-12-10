//! The families of the check, one template each. Three rules for writing a
//! template:
//!
//! - a cell's terms are a list, read in order, and a cell stops at its
//!   first absent or failed term: where a hole says "a and the other
//!   cell", both orders are fillings;
//! - a member of a guard, or a collection's element, that reads r's a or i
//!   reads it through a binding its declarer passes, since a binding
//!   relative to the declarer there names the guard's own members;
//! - supposed ints, the constants and the input values of a filling are
//!   distinct, so that a node computed under the trial is found in the
//!   store from the snapshot's own answers only where the family means it.

pub(crate) mod call;
pub(crate) mod cells;
pub(crate) mod count;
pub(crate) mod failure;
pub(crate) mod guard;
pub(crate) mod instance;
pub(crate) mod opener_inside_an_instance;
pub(crate) mod opener_met;
pub(crate) mod shape;
pub(crate) mod shared;

mod tests {
    use super::call::a_call_declaring_a_child;
    use super::cells::cells_over_the_unknowns;
    use super::count::a_count_on_trial;
    use super::failure::a_failure_by_value;
    use super::guard::a_guard_on_trial;
    use super::instance::an_instance_given_an_argument;
    use super::opener_inside_an_instance::an_opener_inside_an_instance;
    use super::opener_met::an_opener_met_under_the_trial;
    use super::shape::a_shape_under_the_trial;
    use crate::trial_truth::template::{Family, Fillings};

    fn every_family() -> Vec<Family> {
        vec![
            cells_over_the_unknowns(),
            a_guard_on_trial(),
            a_count_on_trial(),
            a_failure_by_value(),
            a_call_declaring_a_child(),
            an_instance_given_an_argument(),
            a_shape_under_the_trial(),
            an_opener_met_under_the_trial(),
            an_opener_inside_an_instance(),
        ]
    }

    #[test]
    fn the_gate_plays_one_of_the_fillings_of_a_failure_by_value_dividing_by_a_and_by_b() {
        let family = a_failure_by_value();
        let gates = family.fillings(Fillings::TheGates);
        let described: Vec<_> = gates
            .iter()
            .map(|filling| family.template.described(filling))
            .collect();
        assert_eq!(described, ["D = a", "D = i"]);
    }

    #[test]
    fn each_hole_of_each_family_names_a_choice_the_gate_plays_for_each_choice() {
        for family in every_family() {
            for hole in &family.template.holes {
                let choices = hole.choices.len();
                assert_eq!(hole.in_the_gate_as.len(), choices, "{}", hole.name);
                let played = hole.in_the_gate_as.iter();
                assert!(played.into_iter().all(|at| *at < choices), "{}", hole.name);
            }
        }
    }

    #[test]
    fn each_deciding_list_of_each_family_names_reads_of_the_family() {
        for family in every_family() {
            let deciding = family.deciding.iter().flatten();
            let unread: Vec<_> = deciding
                .filter(|read| !family.reads.contains(read))
                .collect();
            assert!(unread.is_empty(), "{}: {unread:?}", family.name);
        }
    }
}
