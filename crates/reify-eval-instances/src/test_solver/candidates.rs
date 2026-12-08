//! The values the test solver tries (decision D8): an entry's candidate
//! lists, one per unknown, grouped by the instance that owns the unknown.

#[cfg(test)]
mod tests {
    use reify_core::{InstancePath, PathName};
    use reify_ir::Value;

    use super::{CandidatesRefusal, TestCandidates};
    use crate::step_map;

    fn path(text: &str) -> InstancePath {
        text.parse()
            .unwrap_or_else(|error| panic!("`{text}` is a path: {error}"))
    }

    fn ints(values: &[i64]) -> Vec<Value> {
        values.iter().copied().map(Value::Int).collect()
    }

    fn member(name: &str) -> reify_eval_core::Step {
        step_map::member(&PathName::new(name).expect("an identifier"))
    }

    fn taken(lists: &[(&str, &[i64])]) -> TestCandidates {
        TestCandidates::new(lists.iter().map(|(at, values)| (path(at), ints(values))))
            .unwrap_or_else(|refusal| panic!("{lists:?} are taken: {refusal:?}"))
    }

    fn tuples(rows: &[&[i64]]) -> Vec<Vec<Value>> {
        rows.iter().map(|row| ints(row)).collect()
    }

    #[test]
    fn lists_are_grouped_by_owner_path() {
        let candidates = taken(&[
            ("A.s.p", &[1, 2]),
            ("A.t.p", &[5]),
            ("A.s.q", &[10, 20]),
        ]);
        assert_eq!(
            candidates.matching(&[member("p"), member("q")]),
            tuples(&[&[1, 10], &[2, 20]])
        );
        assert_eq!(candidates.matching(&[member("p")]), tuples(&[&[5]]));
        assert_eq!(candidates.matching(&[member("q")]), tuples(&[]));
    }

    #[test]
    fn an_unknown_with_no_name_of_its_own_is_listed_at_its_auto_step() {
        let at = path("A/auto[s.len]");
        let Some(reify_core::PathStep::Auto(site)) = at.steps().last().cloned() else {
            panic!("`{at}` ends in an auto step");
        };
        let candidates = TestCandidates::new([(at, ints(&[7]))]).expect("an auto step is taken");
        assert_eq!(
            candidates.matching(&[step_map::auto(&site)]),
            tuples(&[&[7]])
        );
    }

    #[test]
    fn a_path_whose_last_step_is_no_member_or_auto_is_refused_naming_it() {
        for text in ["A/summary", "A.s/constraint[0]", "A"] {
            let refused = TestCandidates::new([(path(text), ints(&[1]))]);
            assert_eq!(
                refused.err(),
                Some(CandidatesRefusal::NotAnUnknown(path(text))),
                "`{text}`"
            );
        }
    }

    #[test]
    fn unequal_lengths_within_one_owner_are_refused() {
        let refused = TestCandidates::new([
            (path("A.s.p"), ints(&[1, 2])),
            (path("A.s.q"), ints(&[10])),
        ]);
        assert_eq!(
            refused.err(),
            Some(CandidatesRefusal::UnequalLengths {
                owner: path("A.s")
            })
        );
    }

    #[test]
    fn a_path_listed_twice_is_refused_naming_it() {
        let refused = TestCandidates::new([
            (path("A.s.p"), ints(&[1])),
            (path("A.s.p"), ints(&[2])),
        ]);
        assert_eq!(
            refused.err(),
            Some(CandidatesRefusal::ListedTwice(path("A.s.p")))
        );
    }

    #[test]
    fn matching_concatenates_every_group_of_the_asked_set_in_input_order_in_the_askers_order() {
        let candidates = taken(&[
            ("A.s.p", &[1, 2]),
            ("A.s.q", &[10, 20]),
            ("A.u.p", &[99]),
            ("A.t.q", &[30]),
            ("A.t.p", &[3]),
        ]);
        assert_eq!(
            candidates.matching(&[member("q"), member("p")]),
            tuples(&[&[10, 1], &[20, 2], &[30, 3]])
        );
        assert_eq!(
            candidates.matching(&[member("p"), member("q")]),
            tuples(&[&[1, 10], &[2, 20], &[3, 30]])
        );
    }

    #[test]
    fn candidates_content_covers_their_values() {
        let one = taken(&[("A.s.p", &[1, 2])]);
        assert_eq!(one.content(), taken(&[("A.s.p", &[1, 2])]).content());
        assert_ne!(one.content(), taken(&[("A.s.p", &[2, 1])]).content());
    }
}
