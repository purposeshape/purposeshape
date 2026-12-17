#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Placed, SecondPlaceMismatch, fresh_evaluation, same_evaluation};

    /// Body runs per kind, as a caller might count them.
    type Runs = BTreeMap<&'static str, u64>;

    fn placed(
        first: &'static str,
        second: &'static str,
        answer: i64,
        counted: bool,
    ) -> Placed<&'static str, i64> {
        Placed {
            first,
            second,
            answer,
            counted,
        }
    }

    fn same(first: &i64, second: &i64) -> bool {
        first == second
    }

    fn ran_none(runs: &Runs) -> bool {
        runs.values().all(|&count| count == 0)
    }

    #[test]
    fn second_places_that_answer_alike_and_run_nothing_pass() {
        let pairs = [placed("A/x", "B/r/x", 1, true), placed("A/y", "B/r/y", 2, true)];
        let answers = BTreeMap::from([("B/r/x", 1_i64), ("B/r/y", 2)]);
        let found = same_evaluation(
            &pairs,
            same,
            |second: &&str| (answers[*second], Runs::new()),
            ran_none,
        );
        assert_eq!(found, Ok(2));
    }

    #[test]
    fn a_second_place_that_answers_otherwise_is_reported_with_both_places_and_both_answers() {
        let pairs = [placed("A/x", "B/r/x", 1, true), placed("A/y", "B/r/y", 2, true)];
        let answers = BTreeMap::from([("B/r/x", 1_i64), ("B/r/y", 7)]);
        let found = same_evaluation(
            &pairs,
            same,
            |second: &&str| (answers[*second], Runs::new()),
            ran_none,
        );
        assert_eq!(
            found,
            Err(vec![SecondPlaceMismatch::Differs {
                first: "A/y",
                second: "B/r/y",
                at_first: 2,
                at_second: 7,
            }])
        );
    }

    #[test]
    fn a_counted_second_place_that_runs_a_body_is_reported_with_its_runs() {
        let pairs = [placed("A/x", "B/r/x", 1, true), placed("A/y", "B/r/y", 2, true)];
        let found = same_evaluation(
            &pairs,
            same,
            |second: &&str| {
                let runs = if *second == "B/r/x" {
                    Runs::from([("cell", 1)])
                } else {
                    Runs::from([("cell", 0)])
                };
                (if *second == "B/r/x" { 1 } else { 2 }, runs)
            },
            ran_none,
        );
        assert_eq!(
            found,
            Err(vec![SecondPlaceMismatch::Ran {
                first: "A/x",
                second: "B/r/x",
                runs: Runs::from([("cell", 1)]),
            }])
        );
    }

    #[test]
    fn an_uncounted_second_place_may_run_but_must_still_answer_alike() {
        let ran = || Runs::from([("cell", 3)]);
        let pairs = [placed("A", "B/r", 1, false)];
        assert_eq!(
            same_evaluation(&pairs, same, |_: &&str| (1, ran()), ran_none),
            Ok(1)
        );
        assert_eq!(
            same_evaluation(&pairs, same, |_: &&str| (4, ran()), ran_none),
            Err(vec![SecondPlaceMismatch::Differs {
                first: "A",
                second: "B/r",
                at_first: 1,
                at_second: 4,
            }])
        );
    }

    #[test]
    fn a_fresh_evaluation_that_answers_a_second_place_otherwise_is_reported() {
        let pairs = [placed("A/x", "B/r/x", 1, true), placed("A/y", "B/r/y", 2, true)];
        let found = fresh_evaluation(&pairs, same, |second: &&str| {
            if *second == "B/r/x" { 5 } else { 2 }
        });
        assert_eq!(
            found,
            Err(vec![SecondPlaceMismatch::Differs {
                first: "A/x",
                second: "B/r/x",
                at_first: 1,
                at_second: 5,
            }])
        );
    }

    #[test]
    fn a_fresh_evaluation_that_answers_every_second_place_alike_passes() {
        let pairs = [placed("A/x", "B/r/x", 1, true), placed("A/y", "B/r/y", 2, false)];
        let answers = BTreeMap::from([("B/r/x", 1_i64), ("B/r/y", 2)]);
        let found = fresh_evaluation(&pairs, same, |second: &&str| answers[*second]);
        assert_eq!(found, Ok(2));
    }
}
