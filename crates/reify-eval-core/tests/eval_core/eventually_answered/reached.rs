//! What a walk reached, counted, so that a walk that passed because it met
//! nothing worth walking shows. Each count is of runs, so that what it
//! names came about in one run, not in two that each met half of it.

use std::fmt;

use super::allowance::Allowance;
use super::drive::Ran;
use super::transcript::Told;

pub const TOLD_CYCLE: &str = "orders told \"cycle\"";
pub const TOLD_CYCLE_AFTER_A_WAIT: &str =
    "orders with a request told \"cycle\" once a section was waited for";
pub const TOLD_PENDING: &str = "orders told a path is pending";
pub const MET_TWO_RANKS: &str = "orders with work of two priorities ready at once";
pub const WAITED_FOR_A_CONFIRMATION: &str =
    "orders with a request that waited for what its snapshot inherited to be confirmed";
pub const DELIVERED_OUT_OF_TURN: &str =
    "orders with a section delivered ahead of one started before it";
pub const ENDED_BY_TIME: &str = "runs whose request a time budget ended";
pub const ENDED_BY_PATHS: &str = "runs whose request a paths budget ended";
pub const ENDED_AT_WORK: &str = "runs whose request was ended after its work had begun";
pub const ENDED_IN_A_SECTION: &str = "runs whose request was ended with its section in flight";
pub const NOT_ENDED: &str = "runs whose budget ended no request";

#[derive(Debug, Default)]
pub struct Reached {
    orders: u64,
    distinct: u64,
    /// Orders with a choice of more than one option.
    with_a_choice: u64,
    most_options: usize,
    /// The rounds of the longest run.
    longest_run: u64,
    told_cycle: u64,
    told_cycle_after_a_wait: u64,
    told_pending: u64,
    met_two_ranks: u64,
    waited_for_a_confirmation: u64,
    delivered_out_of_turn: u64,
    ended_by_time: u64,
    ended_by_paths: u64,
    ended_at_work: u64,
    ended_in_a_section: u64,
    not_ended: u64,
}

impl Reached {
    pub fn ran(&mut self, ran: &Ran) {
        let options = ran.made.iter().map(|choice| choice.options).max();
        let options = options.unwrap_or(0);
        self.orders += 1;
        self.with_a_choice += u64::from(options > 1);
        self.most_options = self.most_options.max(options);
        self.longest_run = self.longest_run.max(ran.rounds);
        self.told_cycle += u64::from(ran.told.cycle);
        self.told_cycle_after_a_wait += u64::from(ran.told.cycle_after_a_wait);
        self.told_pending += u64::from(ran.told.pending);
        self.met_two_ranks += u64::from(ran.met_two_ranks);
        self.waited_for_a_confirmation += u64::from(ran.waited_for_a_confirmation);
        self.delivered_out_of_turn += u64::from(ran.delivered_out_of_turn());
    }

    /// Counts a run whose one request with a budget might spend
    /// `allowance`, and where the requests were told `told`.
    pub fn raced(&mut self, allowance: Allowance, told: Told) {
        let at_work = told.ended_after_a_round && allowance.lets_work_begin();
        let by_paths = matches!(allowance, Allowance::Paths(_));
        self.ended_by_time += u64::from(told.ended && !by_paths);
        self.ended_by_paths += u64::from(told.ended && by_paths);
        self.ended_at_work += u64::from(at_work);
        self.ended_in_a_section += u64::from(told.ended_in_a_section);
        self.not_ended += u64::from(!told.ended);
    }

    /// Notes that a case was walked in `distinct` orders that differ.
    pub fn walked(&mut self, distinct: u64) {
        self.distinct += distinct;
    }

    fn counts(&self) -> [(&'static str, u64); 16] {
        [
            ("orders", self.orders),
            ("distinct", self.distinct),
            ("orders with a choice", self.with_a_choice),
            ("most options at one choice", self.most_options as u64),
            ("longest run in rounds", self.longest_run),
            (TOLD_CYCLE, self.told_cycle),
            (TOLD_CYCLE_AFTER_A_WAIT, self.told_cycle_after_a_wait),
            (TOLD_PENDING, self.told_pending),
            (MET_TWO_RANKS, self.met_two_ranks),
            (WAITED_FOR_A_CONFIRMATION, self.waited_for_a_confirmation),
            (DELIVERED_OUT_OF_TURN, self.delivered_out_of_turn),
            (ENDED_BY_TIME, self.ended_by_time),
            (ENDED_BY_PATHS, self.ended_by_paths),
            (ENDED_AT_WORK, self.ended_at_work),
            (ENDED_IN_A_SECTION, self.ended_in_a_section),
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
