//! Why a unit's rounds end ([`super::rounds`]): each that asks for more
//! holds more answers than the last that asked did.
//!
//! A round that asks is answered item for item, and each answer is kept
//! until the rounds end, or ends them. So what the rounds hold grows with
//! every need, and a round that asks while they hold no more than when the
//! last one asked asks again for what they were already answered, as every
//! round after it would. That half is asserted here ([`Progress::ask`]).
//!
//! What there is to hold is bounded: each reference and each placement is
//! one of the unit's own tables, and each make, open and call stands at the
//! chain of one evaluation of its tree, of which an evaluation that ends
//! has only so many. That half is argued, not checked: rounds that found
//! something new to ask for each time would each pass here.
//!
//! No host is told of such a loop otherwise. A need whose answers are all
//! there is answered within the request it is part of, so a request with no
//! budget would never come back. The core answers this panic as the body's
//! failure (contract 9): what waits on the node is told it is pending, with
//! the message, and everything else the request asks is answered.

#[cfg(test)]
use std::cell::Cell;

use reify_eval_source::UnitContent;

/// How far a unit's rounds have come.
#[derive(Default)]
pub(super) struct Progress {
    /// The rounds begun, each one evaluation of the unit.
    round: usize,
    /// How many answers the rounds held when a round last asked.
    held_when_last_asked: Option<usize>,
}

impl Progress {
    /// A round begins.
    pub(super) fn begin(&mut self) {
        self.round += 1;
        #[cfg(test)]
        MOST_ROUNDS.set(MOST_ROUNDS.get().max(self.round));
    }

    /// The round that began last asks for more, the rounds of `unit` holding
    /// `held` answers.
    ///
    /// # Panics
    ///
    /// If they held as many when a round last asked: it asks again for what
    /// they were answered, and would for ever.
    pub(super) fn ask(&mut self, unit: &UnitContent, held: usize) {
        let round = self.round;
        if let Some(last) = self.held_when_last_asked.replace(held) {
            assert!(
                held > last,
                "round {round} of the unit {unit:?} asks again for what its rounds were already \
                 answered: they hold {held} answers, and held {last} when a round last asked"
            );
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The most rounds one unit took on this thread since they were taken.
    static MOST_ROUNDS: Cell<usize> = const { Cell::new(0) };
}

/// The most rounds one unit took on this thread since this was last asked,
/// its last evaluation included. The core runs each body on the thread that
/// turns it, so a test that turns a core itself is given that core's.
#[cfg(test)]
pub(crate) fn take_most_rounds() -> usize {
    MOST_ROUNDS.take()
}

#[cfg(test)]
mod tests {
    use reify_eval_source::UnitContent;

    use super::{Progress, take_most_rounds};
    use crate::test_support::{compiled, member_unit};

    fn unit() -> UnitContent {
        let definitions = compiled("structure def S { param w : Length = 1mm  let v = w * 2 }\n");
        member_unit(&definitions, "S", "v").content
    }

    #[test]
    #[should_panic(expected = "asks again")]
    fn a_round_that_asks_holding_no_more_than_the_last_that_asked_is_refused() {
        let unit = unit();
        let mut progress = Progress::default();
        progress.begin();
        progress.ask(&unit, 1);
        progress.begin();
        progress.ask(&unit, 1);
    }

    #[test]
    fn rounds_that_hold_more_each_time_they_ask_go_on() {
        let unit = unit();
        let mut progress = Progress::default();
        for held in [0, 1, 4] {
            progress.begin();
            progress.ask(&unit, held);
        }
        progress.begin();
    }

    #[test]
    fn the_most_rounds_one_unit_took_are_kept_until_they_are_taken() {
        take_most_rounds();
        for rounds in [3, 2] {
            let mut progress = Progress::default();
            for _ in 0..rounds {
                progress.begin();
            }
        }
        assert_eq!(take_most_rounds(), 3);
        assert_eq!(take_most_rounds(), 0);
    }
}
