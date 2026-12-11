//! The partition rule shared by INV-PD-1's C1 (an honored-set declaration
//! over a structure's params) and INV-PD-2's C1′-1 (a field-disposition
//! declaration over a structure's fields): the names a declaration lists
//! across its sets are disjoint and their union equals the structure's
//! declared names.

use std::collections::BTreeSet;
use std::fmt;

/// How a declaration's listed names depart from the structure's declared
/// names; each list sorted and free of repeats.
pub(crate) struct Partition {
    /// Names listed more than once across the declaration's sets.
    pub(crate) overlapping: Vec<String>,
    /// Declared names the declaration does not list.
    pub(crate) missing: Vec<String>,
    /// Listed names the structure does not declare.
    pub(crate) stale: Vec<String>,
}

impl Partition {
    /// Compares every name in `listed` (all of a declaration's sets,
    /// chained) against `declared`.
    pub(crate) fn of<'l>(listed: impl IntoIterator<Item = &'l str>, declared: &[&str]) -> Self {
        let mut seen = BTreeSet::new();
        let overlapping: BTreeSet<&str> = listed
            .into_iter()
            .filter(|name| !seen.insert(*name))
            .collect();
        let declared: BTreeSet<&str> = declared.iter().copied().collect();
        let names = |set: BTreeSet<&str>| set.into_iter().map(str::to_string).collect::<Vec<_>>();
        Self {
            overlapping: names(overlapping),
            missing: names(declared.difference(&seen).copied().collect()),
            stale: names(seen.difference(&declared).copied().collect()),
        }
    }

    /// The listed sets are disjoint and cover exactly the declared names.
    pub(crate) fn is_exact(&self) -> bool {
        self.overlapping.is_empty() && self.missing.is_empty() && self.stale.is_empty()
    }
}

/// Writes each non-empty offender list as ` {label}: [a, b];`, in order.
pub(crate) fn write_offenders(
    f: &mut fmt::Formatter<'_>,
    labelled: [(&str, &[String]); 3],
) -> fmt::Result {
    for (label, names) in labelled {
        if !names.is_empty() {
            write!(f, " {label}: [{}];", names.join(", "))?;
        }
    }
    Ok(())
}
