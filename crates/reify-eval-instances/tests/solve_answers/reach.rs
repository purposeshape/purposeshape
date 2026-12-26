//! What a walk reached, counted so that a family can require each count it
//! is about to stay above zero.

#[derive(Debug, Default, Clone, Copy)]
pub struct Reach {
    /// Unknowns the definition decides.
    pub decided: usize,
    pub no_value_fits: usize,
    pub not_unique: usize,
    /// Parts whose trials showed nothing, so the definition cannot settle
    /// them (C4).
    pub unsettled: usize,
    /// Levels in a context whose present unknowns fall into more than one
    /// part.
    pub several_parts: usize,
    /// Contexts judged below the top level.
    pub below_top: usize,
    /// Runs of the solver under test.
    pub runs: usize,
    /// Answers the default gave: a value between listed ones, no bound, or
    /// a broken stretch.
    pub defaults: usize,
    /// Unknowns given "objectives conflict" or "objective undetermined".
    pub objectives_stopped: usize,
    /// Parts answered "not built yet" for several tied real unknowns.
    pub several_tied: usize,
    /// Parts where the definition answered "blocked" and the solver
    /// another failure of its own, or the reverse: a measure, never a
    /// broken duty.
    pub named_differently: usize,
}

impl Reach {
    pub fn add(&mut self, other: Reach) {
        self.decided += other.decided;
        self.no_value_fits += other.no_value_fits;
        self.not_unique += other.not_unique;
        self.unsettled += other.unsettled;
        self.several_parts += other.several_parts;
        self.below_top += other.below_top;
        self.runs += other.runs;
        self.defaults += other.defaults;
        self.objectives_stopped += other.objectives_stopped;
        self.several_tied += other.several_tied;
        self.named_differently += other.named_differently;
    }
}

impl std::fmt::Display for Reach {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "decided {}, no value fits {}, not unique {}, unsettled {}, levels of several parts {}, \
             contexts below the top {}, solver runs {}, defaults {}, stopped by a rank {}, \
             several tied real unknowns {}, failures named differently {}",
            self.decided,
            self.no_value_fits,
            self.not_unique,
            self.unsettled,
            self.several_parts,
            self.below_top,
            self.runs,
            self.defaults,
            self.objectives_stopped,
            self.several_tied,
            self.named_differently
        )
    }
}
