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
