//! How many results the host's core's store holds of each kind, by the
//! kind's id text: a census of the store now, not a counter, which a trim
//! may lower.

use std::collections::BTreeMap;

// G-allow: a measurement of the host's core; read by tests/instance_cost, and by φ (#10665)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredResults {
    by_kind: BTreeMap<&'static str, u64>,
}

impl StoredResults {
    pub(crate) fn of(by_kind: BTreeMap<&'static str, u64>) -> Self {
        Self { by_kind }
    }

    /// The stored results of the kind whose id text is `kind`.
    ///
    /// # Panics
    ///
    /// If `kind` is not a kind this crate registers: the host counts every
    /// one, so a missing id is a caller's error, never a kind with none
    /// stored.
    // G-allow: a measurement of the host's core; read by tests/instance_cost, and by φ (#10665)
    pub fn of_kind(&self, kind: &str) -> u64 {
        self.by_kind.get(kind).copied().unwrap_or_else(|| {
            panic!(
                "`{kind}` is not a kind this crate registers; it registers {:?}",
                self.by_kind.keys()
            )
        })
    }

    /// Each kind's id text and its stored results, in id order.
    // G-allow: a measurement of the host's core; read by tests/instance_cost, and by φ (#10665)
    pub fn by_kind(&self) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        self.by_kind.iter().map(|(kind, stored)| (*kind, *stored))
    }

    /// The stored results of every kind together.
    // G-allow: a measurement of the host's core; read by tests/instance_cost, and by φ (#10665)
    pub fn total(&self) -> u64 {
        self.by_kind.values().sum()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::StoredResults;

    #[test]
    #[should_panic(expected = "instances.not-a-kind")]
    fn of_kind_refuses_a_kind_the_core_does_not_register() {
        StoredResults::of(BTreeMap::from([("instances.cell", 0)])).of_kind("instances.not-a-kind");
    }
}
