//! The two halves of the two-places test of contract 5.4, over places and
//! answers rather than a core: in the evaluation that answered the first
//! places, each second place answers alike and, where its runs count, runs
//! no body; and a fresh evaluation, after the caller's unrelated work,
//! answers each second place as its first was answered.

use std::convert::Infallible;

/// A node asked at its first place, answered `answer` there, and the
/// second place it is to be asked at. `counted`: whether body runs at the
/// second place count against it.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed<P, A> {
    pub first: P,
    pub second: P,
    pub answer: A,
    pub counted: bool,
}

/// Where a second place broke the two-places test. A fresh-evaluation
/// mismatch is never `Ran`, which its `R` of `Infallible` states.
#[derive(Debug, Clone, PartialEq)]
pub enum SecondPlaceMismatch<P, A, R = Infallible> {
    /// The second place answered `at_second`, the first `at_first`.
    Differs {
        first: P,
        second: P,
        at_first: A,
        at_second: A,
    },
    /// The counted second place cost body runs `runs`.
    Ran { first: P, second: P, runs: R },
}

/// The same-evaluation half: asks `ask`, the evaluation that answered the
/// first places, for each second place in the order given; `ask` gives the
/// answer and the runs it cost, and `ran_none` says whether those runs are
/// none. How many pairs it compared, or every mismatch in the order asked.
pub fn same_evaluation<P: Clone, A: Clone, R>(
    placed: &[Placed<P, A>],
    same: impl Fn(&A, &A) -> bool,
    mut ask: impl FnMut(&P) -> (A, R),
    ran_none: impl Fn(&R) -> bool,
) -> Result<usize, Vec<SecondPlaceMismatch<P, A, R>>> {
    let mut mismatches = Vec::new();
    for pair in placed {
        let (at_second, runs) = ask(&pair.second);
        if !same(&pair.answer, &at_second) {
            mismatches.push(differs(pair, at_second));
        }
        if pair.counted && !ran_none(&runs) {
            mismatches.push(SecondPlaceMismatch::Ran {
                first: pair.first.clone(),
                second: pair.second.clone(),
                runs,
            });
        }
    }
    found(placed.len(), mismatches)
}

/// The fresh-evaluation half: asks `ask`, a fresh evaluation the caller has
/// already put through its unrelated work, for each second place in the
/// order given. How many pairs it compared, or every differing answer in
/// the order asked.
pub fn fresh_evaluation<P: Clone, A: Clone>(
    placed: &[Placed<P, A>],
    same: impl Fn(&A, &A) -> bool,
    mut ask: impl FnMut(&P) -> A,
) -> Result<usize, Vec<SecondPlaceMismatch<P, A>>> {
    let mismatches = placed
        .iter()
        .filter_map(|pair| {
            let at_second = ask(&pair.second);
            (!same(&pair.answer, &at_second)).then(|| differs(pair, at_second))
        })
        .collect();
    found(placed.len(), mismatches)
}

fn differs<P: Clone, A: Clone, R>(
    pair: &Placed<P, A>,
    at_second: A,
) -> SecondPlaceMismatch<P, A, R> {
    SecondPlaceMismatch::Differs {
        first: pair.first.clone(),
        second: pair.second.clone(),
        at_first: pair.answer.clone(),
        at_second,
    }
}

fn found<M>(compared: usize, mismatches: Vec<M>) -> Result<usize, Vec<M>> {
    if mismatches.is_empty() {
        Ok(compared)
    } else {
        Err(mismatches)
    }
}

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
        let pairs = [
            placed("A/x", "B/r/x", 1, true),
            placed("A/y", "B/r/y", 2, true),
        ];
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
        let pairs = [
            placed("A/x", "B/r/x", 1, true),
            placed("A/y", "B/r/y", 2, true),
        ];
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
        let pairs = [
            placed("A/x", "B/r/x", 1, true),
            placed("A/y", "B/r/y", 2, true),
        ];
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
        let pairs = [
            placed("A/x", "B/r/x", 1, true),
            placed("A/y", "B/r/y", 2, true),
        ];
        let found = fresh_evaluation(
            &pairs,
            same,
            |second: &&str| {
                if *second == "B/r/x" { 5 } else { 2 }
            },
        );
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
        let pairs = [
            placed("A/x", "B/r/x", 1, true),
            placed("A/y", "B/r/y", 2, false),
        ];
        let answers = BTreeMap::from([("B/r/x", 1_i64), ("B/r/y", 2)]);
        let found = fresh_evaluation(&pairs, same, |second: &&str| answers[*second]);
        assert_eq!(found, Ok(2));
    }
}
