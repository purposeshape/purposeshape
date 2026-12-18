//! A fresh evaluation, asked one place per request for the places a session
//! answered, gives the same answers: the order check of contract 2.2 O6
//! (PRD docs/prds/evaluation-core.md 5.5 item 4) and, asked in the session's
//! order, check 2 of 5.5 item 2. No core type appears here: the caller's
//! `ask` is the fresh evaluation.

use std::fmt::Debug;

/// What a session first observed at place `at`.
#[derive(Debug, Clone, PartialEq)]
pub struct Answered<P, A> {
    pub at: P,
    pub seen: A,
}

/// The order the fresh evaluation is asked in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The order the session first answered the places in.
    AsAnswered,
    /// Latest first.
    Reverse,
}

/// Where the fresh evaluation's answers differ from the session's.
#[derive(Debug, Clone, PartialEq)]
pub enum FreshMismatch<P, A, U> {
    /// The fresh evaluation answered `at` otherwise.
    Differs { at: P, session: A, fresh: A },
    /// The fresh evaluation told no answer at `at`, for the reason `why`.
    Unanswered { at: P, why: U },
}

/// Asks `ask` for each of `answered` once, in `order`; how many places it
/// compared, or every mismatch in the order asked.
pub fn fresh_check<P: Clone, A: PartialEq + Clone + Debug, U>(
    answered: &[Answered<P, A>],
    order: Order,
    mut ask: impl FnMut(&P) -> Result<A, U>,
) -> Result<usize, Vec<FreshMismatch<P, A, U>>> {
    let mut asked: Vec<_> = answered.iter().collect();
    if order == Order::Reverse {
        asked.reverse();
    }
    let mut mismatches = Vec::new();
    for first in asked {
        match ask(&first.at) {
            Ok(fresh) if fresh == first.seen => {}
            Ok(fresh) => mismatches.push(FreshMismatch::Differs {
                at: first.at.clone(),
                session: first.seen.clone(),
                fresh,
            }),
            Err(why) => mismatches.push(FreshMismatch::Unanswered {
                at: first.at.clone(),
                why,
            }),
        }
    }
    if mismatches.is_empty() {
        Ok(answered.len())
    } else {
        Err(mismatches)
    }
}

/// The order check (contract 2.2 O6): `ask`, a fresh evaluation, asked for
/// each of `answered` latest first, answers as the session did.
pub fn order_check<P: Clone, A: PartialEq + Clone + Debug, U>(
    answered: &[Answered<P, A>],
    ask: impl FnMut(&P) -> Result<A, U>,
) -> Result<usize, Vec<FreshMismatch<P, A, U>>> {
    fresh_check(answered, Order::Reverse, ask)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use super::{Answered, FreshMismatch, Order, fresh_check, order_check};

    fn answered(pairs: &[(&'static str, i64)]) -> Vec<Answered<&'static str, i64>> {
        pairs
            .iter()
            .map(|&(at, seen)| Answered { at, seen })
            .collect()
    }

    #[test]
    fn an_evaluation_that_answers_alike_in_any_order_passes() {
        let fixed = BTreeMap::from([("p1", 10_i64), ("p2", 20), ("p3", 30)]);
        let session = answered(&[("p1", 10), ("p2", 20), ("p3", 30)]);
        let found = order_check(&session, |at: &&str| Ok::<_, ()>(fixed[*at]));
        assert_eq!(found, Ok(3));
    }

    #[test]
    fn an_answer_that_depends_on_what_was_asked_before_is_reported() {
        // Answers how many places it was asked before, as the toy Turnstile
        // does through its resource.
        let session = answered(&[("p1", 0), ("p2", 1), ("p3", 2)]);
        let mut asked_before = 0_i64;
        let found = order_check(&session, |_: &&str| {
            asked_before += 1;
            Ok::<_, ()>(asked_before - 1)
        });
        // Asked latest first: p3 gets 0, p2 gets 1, p1 gets 2.
        assert_eq!(
            found,
            Err(vec![
                FreshMismatch::Differs {
                    at: "p3",
                    session: 2,
                    fresh: 0,
                },
                FreshMismatch::Differs {
                    at: "p1",
                    session: 0,
                    fresh: 2,
                },
            ])
        );
    }

    #[test]
    fn the_order_check_asks_latest_first_and_check_two_asks_as_answered() {
        let session = answered(&[("p1", 1), ("p2", 2), ("p3", 3)]);
        let value = |at: &str| -> i64 { at[1..].parse().expect("a numbered place") };

        let log = RefCell::new(Vec::new());
        let ask = |at: &&'static str| {
            log.borrow_mut().push(*at);
            Ok::<_, ()>(value(at))
        };
        assert_eq!(order_check(&session, ask), Ok(3));
        assert_eq!(log.take(), ["p3", "p2", "p1"]);

        let ask = |at: &&'static str| {
            log.borrow_mut().push(*at);
            Ok::<_, ()>(value(at))
        };
        assert_eq!(fresh_check(&session, Order::Reverse, ask), Ok(3));
        assert_eq!(log.take(), ["p3", "p2", "p1"]);

        let ask = |at: &&'static str| {
            log.borrow_mut().push(*at);
            Ok::<_, ()>(value(at))
        };
        assert_eq!(fresh_check(&session, Order::AsAnswered, ask), Ok(3));
        assert_eq!(log.take(), ["p1", "p2", "p3"]);
    }

    #[test]
    fn a_place_the_fresh_evaluation_does_not_answer_is_reported_with_why() {
        let session = answered(&[("p1", 1), ("p2", 2)]);
        let found = fresh_check(&session, Order::AsAnswered, |at: &&str| {
            if *at == "p2" {
                Err("ended: cancelled")
            } else {
                Ok(1)
            }
        });
        assert_eq!(
            found,
            Err(vec![FreshMismatch::Unanswered {
                at: "p2",
                why: "ended: cancelled",
            }])
        );
    }
}
