//! How many bodies each kind of this crate has run on a host's core, by the
//! kind's id text: what the two-places run measures (PRD 5.8; contract 5.3,
//! a node reused at a second place costs no body run).

use crate::host::per_kind::PerKind;

// G-allow: a measurement of the host's core; read by scenario_h6, tests/instance_cost and the corpus runner's an_edited_default_re_runs_only_the_cells_that_read_it
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BodyRuns {
    runs: PerKind,
}

impl BodyRuns {
    pub(crate) fn of(by_kind: impl IntoIterator<Item = (&'static str, u64)>) -> Self {
        Self {
            runs: PerKind::of(by_kind),
        }
    }

    /// The runs of each kind since `earlier` was counted.
    // G-allow: a measurement of the host's core; read by scenario_h6, tests/instance_cost and the corpus runner's an_edited_default_re_runs_only_the_cells_that_read_it
    pub fn since(&self, earlier: &BodyRuns) -> BodyRuns {
        Self::of(self.runs.by_kind().map(|(kind, runs)| {
            let before = earlier.runs.get(kind).unwrap_or(0);
            (kind, runs.saturating_sub(before))
        }))
    }

    /// The runs of the kind whose id text is `kind`.
    ///
    /// # Panics
    ///
    /// If `kind` is not a kind this crate registers.
    // G-allow: a measurement of the host's core; read by scenario_s1, scenario_h6 and tests/instance_cost
    pub fn of_kind(&self, kind: &str) -> u64 {
        self.runs.of_kind(kind)
    }

    /// Each kind's id text and its runs, in id order.
    // G-allow: a measurement of the host's core; read by tests/instance_cost
    pub fn by_kind(&self) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        self.runs.by_kind()
    }

    /// The runs of every kind together.
    // G-allow: a measurement of the host's core; read by scenario_h6 and tests/instance_cost
    pub fn total(&self) -> u64 {
        self.runs.total()
    }
}
