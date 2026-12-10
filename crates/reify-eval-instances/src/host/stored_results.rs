//! How many results the host's core's store holds of each kind, by the
//! kind's id text: a census of the store now, not a counter, which a trim
//! may lower.

use crate::host::per_kind::PerKind;

// G-allow: a measurement of the host's core; read by tests/instance_cost, and by φ (#10665)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredResults {
    stored: PerKind,
}

impl StoredResults {
    pub(crate) fn of(by_kind: impl IntoIterator<Item = (&'static str, u64)>) -> Self {
        Self {
            stored: PerKind::of(by_kind),
        }
    }

    /// The stored results of the kind whose id text is `kind`.
    ///
    /// # Panics
    ///
    /// If `kind` is not a kind this crate registers.
    // G-allow: a measurement of the host's core; read by tests/instance_cost, and by φ (#10665)
    pub fn of_kind(&self, kind: &str) -> u64 {
        self.stored.of_kind(kind)
    }

    /// Each kind's id text and its stored results, in id order.
    // G-allow: a measurement of the host's core; read by tests/instance_cost, and by φ (#10665)
    pub fn by_kind(&self) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        self.stored.by_kind()
    }

    /// The stored results of every kind together.
    // G-allow: a measurement of the host's core; read by tests/instance_cost, and by φ (#10665)
    pub fn total(&self) -> u64 {
        self.stored.total()
    }
}
