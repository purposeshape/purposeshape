//! What a walk reached, counted so that a family can require each count it
//! is about to stay above zero.

#[derive(Debug, Default, Clone, Copy)]
pub struct Reach {
    /// Unknowns the definition decides.
    pub decided: usize,
    pub no_value_fits: usize,
    pub not_unique: usize,
    /// Parts whose trials showed an inner "none found", so the definition
    /// cannot settle them (C4).
    pub inner_none_found: usize,
    /// Parts whose trials showed an inner failure.
    pub inner_failure: usize,
    /// Levels in a context whose present unknowns fall into more than one
    /// part.
    pub several_parts: usize,
    /// Contexts judged below the top level.
    pub below_top: usize,
    /// Contexts whose answers duty 5 compared with the all-`auto`
    /// program's.
    pub nesting_compared: usize,
    /// Runs of the solver under test.
    pub runs: usize,
    /// Values the default gave between listed values.
    pub between: usize,
    /// Unknowns the default gave "no bound".
    pub no_bound: usize,
    /// Unknowns the default gave "stretch broken".
    pub stretch_broken: usize,
    /// Unknowns the default gave the listed value with most room.
    pub most_room: usize,
    pub objectives_conflict: usize,
    pub objective_undetermined: usize,
    /// Parts answered "not built yet" for several tied real unknowns.
    pub several_tied: usize,
    /// Levels with an absent unknown beside decided ones.
    pub absent_beside_decided: usize,
    /// Parts with a constraint left out (undetermined for a cause the part
    /// cannot affect) at a candidate that fits.
    pub left_out: usize,
    /// Parts with two fitting candidates that differ in closeness.
    pub closer: usize,
    /// Parts whose terms are in two or more ranks.
    pub two_ranks: usize,
    /// Levels walked under every order: as the full product of orders of
    /// candidates and requests, as every order of candidates with each
    /// order of requests, or, past both bounds, under the gate's orders.
    pub every_product: usize,
    pub every_candidate_order: usize,
    pub every_fell_to_gate: usize,
    /// Parts where the definition answered "blocked" and the solver
    /// another failure of its own, or the reverse: a measure, never a
    /// broken duty.
    pub named_differently: usize,
}

impl Reach {
    pub fn add(&mut self, other: Reach) {
        let Reach {
            decided,
            no_value_fits,
            not_unique,
            inner_none_found,
            inner_failure,
            several_parts,
            below_top,
            nesting_compared,
            runs,
            between,
            no_bound,
            stretch_broken,
            most_room,
            objectives_conflict,
            objective_undetermined,
            several_tied,
            absent_beside_decided,
            left_out,
            closer,
            two_ranks,
            every_product,
            every_candidate_order,
            every_fell_to_gate,
            named_differently,
        } = other;
        self.decided += decided;
        self.no_value_fits += no_value_fits;
        self.not_unique += not_unique;
        self.inner_none_found += inner_none_found;
        self.inner_failure += inner_failure;
        self.several_parts += several_parts;
        self.below_top += below_top;
        self.nesting_compared += nesting_compared;
        self.runs += runs;
        self.between += between;
        self.no_bound += no_bound;
        self.stretch_broken += stretch_broken;
        self.most_room += most_room;
        self.objectives_conflict += objectives_conflict;
        self.objective_undetermined += objective_undetermined;
        self.several_tied += several_tied;
        self.absent_beside_decided += absent_beside_decided;
        self.left_out += left_out;
        self.closer += closer;
        self.two_ranks += two_ranks;
        self.every_product += every_product;
        self.every_candidate_order += every_candidate_order;
        self.every_fell_to_gate += every_fell_to_gate;
        self.named_differently += named_differently;
    }
}

impl std::fmt::Display for Reach {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "decided {}, no value fits {}, not unique {}, inner none found {}, inner failure {}, \
             levels of several parts {}, contexts below the top {}, nesting compared {}, \
             solver runs {}; default: between {}, no bound {}, stretch broken {}, most room {}; \
             objectives conflict {}, objective undetermined {}, several tied real unknowns {}, \
             absent beside decided {}, left out {}, closer {}, two ranks {}; \
             every order: product {}, every candidate order {}, fell to the gate's {}; \
             failures named differently {}",
            self.decided,
            self.no_value_fits,
            self.not_unique,
            self.inner_none_found,
            self.inner_failure,
            self.several_parts,
            self.below_top,
            self.nesting_compared,
            self.runs,
            self.between,
            self.no_bound,
            self.stretch_broken,
            self.most_room,
            self.objectives_conflict,
            self.objective_undetermined,
            self.several_tied,
            self.absent_beside_decided,
            self.left_out,
            self.closer,
            self.two_ranks,
            self.every_product,
            self.every_candidate_order,
            self.every_fell_to_gate,
            self.named_differently
        )
    }
}
