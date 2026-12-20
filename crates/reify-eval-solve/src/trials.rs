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
            supposed(&["a", "b", "c"], &["c", "a"], &[Value::Int(3), Value::Int(1)]),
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
