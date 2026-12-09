//! A count for each kind this crate registers, by the kind's id text: what
//! `BodyRuns` and `StoredResults` each hold for their own measure.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PerKind {
    by_kind: BTreeMap<&'static str, u64>,
}

impl PerKind {
    pub(crate) fn of(by_kind: impl IntoIterator<Item = (&'static str, u64)>) -> Self {
        Self {
            by_kind: by_kind.into_iter().collect(),
        }
    }

    /// The count of the kind whose id text is `kind`, if it is counted.
    pub(crate) fn get(&self, kind: &str) -> Option<u64> {
        self.by_kind.get(kind).copied()
    }

    /// The count of the kind whose id text is `kind`.
    ///
    /// # Panics
    ///
    /// If `kind` is not a kind this crate registers: the host counts every
    /// one, so a missing id is a caller's error, never a kind counted none.
    pub(crate) fn of_kind(&self, kind: &str) -> u64 {
        self.get(kind).unwrap_or_else(|| {
            panic!(
                "`{kind}` is not a kind this crate registers; it registers {:?}",
                self.by_kind.keys()
            )
        })
    }

    /// Each kind's id text and its count, in id order.
    pub(crate) fn by_kind(&self) -> impl Iterator<Item = (&'static str, u64)> + '_ {
        self.by_kind.iter().map(|(kind, count)| (*kind, *count))
    }

    /// The counts of every kind together.
    pub(crate) fn total(&self) -> u64 {
        self.by_kind.values().sum()
    }
}

#[cfg(test)]
mod tests {
    use super::PerKind;

    #[test]
    #[should_panic(expected = "instances.not-a-kind")]
    fn of_kind_refuses_a_kind_the_crate_does_not_register() {
        PerKind::of([("instances.cell", 0)]).of_kind("instances.not-a-kind");
    }
}
