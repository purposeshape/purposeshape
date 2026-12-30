//! What a walk reached, counted, so that a walk that passed because it met
//! nothing worth walking shows.

use std::fmt;

use super::drive::Ran;
use super::judge::Told;

pub const TOLD_CYCLE: &str = "orders told \"cycle\"";
pub const TOLD_PENDING: &str = "orders told a path is pending";
pub const MET_TWO_RANKS: &str = "orders with work of two priorities ready at once";
pub const DELIVERED_OUT_OF_TURN: &str =
    "orders with a section delivered ahead of one started before it";
pub const ENDED: &str = "runs whose timed request was ended";
pub const NOT_ENDED: &str = "runs whose timed request was not ended";

#[derive(Debug, Default)]
pub struct Reached {
    orders: u64,
    /// Orders with a choice of more than one option.
    with_a_choice: u64,
    most_options: usize,
    /// The rounds of the longest run.
    longest_run: u64,
    told_cycle: u64,
    told_pending: u64,
    met_two_ranks: u64,
    delivered_out_of_turn: u64,
    ended: u64,
    not_ended: u64,
}

impl Reached {
    pub fn ran(&mut self, ran: &Ran, told: Told) {
        let options = ran.made.iter().map(|choice| choice.options).max();
        let options = options.unwrap_or(0);
        self.orders += 1;
        self.with_a_choice += u64::from(options > 1);
        self.most_options = self.most_options.max(options);
        self.longest_run = self.longest_run.max(ran.rounds);
        self.told_cycle += u64::from(told.cycle);
        self.told_pending += u64::from(told.pending);
        self.met_two_ranks += u64::from(ran.met_two_ranks);
        self.delivered_out_of_turn += u64::from(ran.delivered_out_of_turn());
    }

    /// Counts a run beside a timed request, which its budget `ended` or
    /// did not.
    pub fn raced(&mut self, ended: bool) {
        self.ended += u64::from(ended);
        self.not_ended += u64::from(!ended);
    }

    fn counts(&self) -> [(&'static str, u64); 10] {
        [
            ("orders", self.orders),
            ("orders with a choice", self.with_a_choice),
            ("most options at one choice", self.most_options as u64),
            ("longest run in rounds", self.longest_run),
            (TOLD_CYCLE, self.told_cycle),
            (TOLD_PENDING, self.told_pending),
            (MET_TWO_RANKS, self.met_two_ranks),
            (DELIVERED_OUT_OF_TURN, self.delivered_out_of_turn),
            (ENDED, self.ended),
            (NOT_ENDED, self.not_ended),
        ]
    }

    /// The name of each count that is zero.
    pub fn unreached(&self) -> Vec<&'static str> {
        let counts = self.counts().into_iter();
        counts
            .filter(|(_, count)| *count == 0)
            .map(|(name, _)| name)
            .collect()
    }
}

impl fmt::Display for Reached {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let counts = self.counts().into_iter();
        let reached = counts.filter(|(_, count)| *count > 0);
        let counts: Vec<_> = reached
            .map(|(name, count)| format!("{name}: {count}"))
            .collect();
        write!(f, "{}", counts.join(", "))
    }
}
