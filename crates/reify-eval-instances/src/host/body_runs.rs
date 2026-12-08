//! How many bodies each kind of this crate has run on a host's core, by the
//! kind's id text: what the two-places run measures (PRD 5.8; contract 5.3,
//! a node reused at a second place costs no body run).

use std::collections::BTreeMap;

// G-allow: a measurement of the host's core; read by scenario_h6 and tests/instance_cost, and by φ (#10665)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BodyRuns {
    by_kind: BTreeMap<&'static str, u64>,
}

impl BodyRuns {
    pub(crate) fn of(by_kind: impl IntoIterator<Item = (&'static str, u64)>) -> Self {
        Self {
            by_kind: by_kind.into_iter().collect(),
        }
    }

    /// The runs of each kind since `earlier` was counted.
    // G-allow: a measurement of the host's core; read by scenario_h6 and tests/instance_cost, and by φ (#10665)
    pub fn since(&self, earlier: &BodyRuns) -> BodyRuns {
        Self::of(self.by_kind.iter().map(|(kind, runs)| {
            let before = earlier.by_kind.get(kind).copied().unwrap_or(0);
            (*kind, runs.saturating_sub(before))
        }))
    }

    /// The runs of the kind whose id text is `kind`.
    ///
    /// # Panics
    ///
    /// If `kind` is not a kind this crate registers: the host counts every
    /// one, so a missing id is a caller's error, never a kind that ran none.
    // G-allow: a measurement of the host's core; read by scenario_s1, and by μ₁ (#10655)
    pub fn of_kind(&self, kind: &str) -> u64 {
        self.by_kind.get(kind).copied().unwrap_or_else(|| {
            panic!(
                "`{kind}` is not a kind this crate registers; it registers {:?}",
                self.by_kind.keys()
            )
        })
    }

    /// Each kind's id text and its runs, in id order.
    // G-allow: a measurement of the host's core; read by tests/instance_cost, and by φ (#10665)
    pub fn by_kind(&self) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        self.by_kind.iter().map(|(kind, runs)| (*kind, *runs))
    }

    /// The runs of every kind together.
    // G-allow: a measurement of the host's core; read by scenario_h6 and tests/instance_cost, and by φ (#10665)
    pub fn total(&self) -> u64 {
        self.by_kind.values().sum()
    }
}

#[cfg(test)]
mod tests {
    use super::BodyRuns;

    #[test]
    #[should_panic(expected = "instances.not-a-kind")]
    fn of_kind_refuses_a_kind_the_core_does_not_register() {
        BodyRuns::of([("instances.cell", 0)]).of_kind("instances.not-a-kind");
    }
}
