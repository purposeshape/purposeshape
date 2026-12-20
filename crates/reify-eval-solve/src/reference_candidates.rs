#[cfg(test)]
mod tests {
    use reify_core::{InstancePath, PathName, PathStep};
    use reify_eval_core::Step;
    use reify_eval_instances::planning_layout::unknown_step;
    use reify_ir::Value;

    use super::{ReferenceCandidates, Refused};

    fn path(text: &str) -> InstancePath {
        text.parse()
            .unwrap_or_else(|error| panic!("`{text}` is a path: {error}"))
    }

    fn ints(values: &[i64]) -> Vec<Value> {
        values.iter().copied().map(Value::Int).collect()
    }

    fn member(name: &str) -> Step {
        unknown_step(&PathStep::Member(
            PathName::new(name).expect("a test name is an identifier"),
        ))
        .expect("a member names an unknown")
    }

    fn taken(lists: &[(&str, &[i64])]) -> ReferenceCandidates {
        ReferenceCandidates::new(lists.iter().map(|(at, values)| (path(at), ints(values))))
            .unwrap_or_else(|refused| panic!("{lists:?} are taken: {refused:?}"))
    }

    #[test]
    fn a_step_s_values_are_those_listed_at_it_below_its_owner() {
        let candidates = taken(&[("A.s.p", &[1, 2]), ("A.s.q", &[10])]);
        assert_eq!(candidates.values_at(&member("p")), Some(ints(&[1, 2])));
        assert_eq!(candidates.values_at(&member("q")), Some(ints(&[10])));
        assert_eq!(candidates.values_at(&member("r")), None);
    }

    /// A solve cannot learn its own path, so every owner listing a step
    /// gives it values: first-listed first, a value listed again dropped.
    #[test]
    fn every_owner_listing_a_step_is_merged_in_first_listed_order_without_repeats() {
        let candidates = taken(&[
            ("A.s.p", &[3, 1]),
            ("A.t.p", &[1, 5]),
            ("B.p", &[5, 7, 3]),
        ]);
        assert_eq!(candidates.values_at(&member("p")), Some(ints(&[3, 1, 5, 7])));
    }

    /// Lists of unequal lengths are taken: the reference tries every
    /// combination, not tuples by position.
    #[test]
    fn lists_of_one_owner_may_differ_in_length() {
        let candidates = taken(&[("A.p", &[1, 2, 3]), ("A.q", &[10])]);
        assert_eq!(candidates.values_at(&member("p")), Some(ints(&[1, 2, 3])));
        assert_eq!(candidates.values_at(&member("q")), Some(ints(&[10])));
    }

    #[test]
    fn an_unknown_with_no_name_of_its_own_is_listed_at_its_auto_step() {
        let at = path("A/auto[s.len]");
        let last = at.steps().last().cloned().expect("a path with steps");
        let candidates =
            ReferenceCandidates::new([(at, ints(&[7]))]).expect("an auto step is taken");
        let step = unknown_step(&last).expect("an auto step names an unknown");
        assert_eq!(candidates.values_at(&step), Some(ints(&[7])));
    }

    #[test]
    fn a_path_whose_last_step_names_no_unknown_is_refused_naming_it() {
        for text in ["A/summary", "A.s/constraint[0]", "A"] {
            let refused = ReferenceCandidates::new([(path(text), ints(&[1]))]);
            assert_eq!(
                refused.err(),
                Some(Refused::NotAnUnknown(path(text))),
                "`{text}`"
            );
        }
    }

    #[test]
    fn a_path_listed_twice_is_refused_naming_it() {
        let refused = ReferenceCandidates::new([
            (path("A.s.p"), ints(&[1])),
            (path("A.t.p"), ints(&[1])),
            (path("A.s.p"), ints(&[2])),
        ]);
        assert_eq!(refused.err(), Some(Refused::ListedTwice(path("A.s.p"))));
    }

    #[test]
    fn the_input_s_content_changes_with_any_list() {
        let (key, one) = taken(&[("A.s.p", &[1, 2])]).input();
        let (same_key, same) = taken(&[("A.s.p", &[1, 2])]).input();
        assert_eq!(key, same_key);
        assert_eq!(one, same);
        for other in [
            taken(&[("A.s.p", &[2, 1])]),
            taken(&[("A.s.p", &[1, 2, 3])]),
            taken(&[("A.t.p", &[1, 2])]),
            taken(&[("A.s.q", &[1, 2])]),
            taken(&[("A.s.p", &[1, 2]), ("A.s.q", &[1])]),
        ] {
            assert_ne!(one, other.input().1, "{other:?}");
        }
    }
}
