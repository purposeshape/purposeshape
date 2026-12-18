//! The completeness a crate that writes kinds states of its two-places
//! entries: exactly one entry per kind it registers.

use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::KindId;

/// Every gap between the kinds a crate registers and its entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coverage {
    /// Registered kinds no entry is for.
    pub without_entry: BTreeSet<KindId>,
    /// Kinds an entry is for that are not registered.
    pub not_registered: BTreeSet<KindId>,
    /// Kinds more than one entry is for.
    pub repeated: BTreeSet<KindId>,
}

/// Whether `covered`, the kind of each entry, names each of `registered`
/// exactly once and nothing else; every gap at once if not.
pub fn every_kind_has_one_entry(
    registered: impl IntoIterator<Item = KindId>,
    covered: impl IntoIterator<Item = KindId>,
) -> Result<(), Coverage> {
    let registered: BTreeSet<KindId> = registered.into_iter().collect();
    let mut entries: BTreeMap<KindId, usize> = BTreeMap::new();
    for kind in covered {
        *entries.entry(kind).or_default() += 1;
    }
    let coverage = Coverage {
        without_entry: registered
            .iter()
            .filter(|kind| !entries.contains_key(kind))
            .copied()
            .collect(),
        not_registered: entries
            .keys()
            .filter(|kind| !registered.contains(kind))
            .copied()
            .collect(),
        repeated: entries
            .iter()
            .filter(|(_, count)| **count > 1)
            .map(|(kind, _)| *kind)
            .collect(),
    };
    if coverage.without_entry.is_empty()
        && coverage.not_registered.is_empty()
        && coverage.repeated.is_empty()
    {
        Ok(())
    } else {
        Err(coverage)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use reify_eval_core::KindId;

    use super::{Coverage, every_kind_has_one_entry};

    const A: KindId = KindId("test.a");
    const B: KindId = KindId("test.b");
    const C: KindId = KindId("test.c");
    const D: KindId = KindId("test.d");

    #[test]
    fn one_entry_per_registered_kind_passes() {
        assert_eq!(every_kind_has_one_entry([A, B, C], [C, A, B]), Ok(()));
    }

    #[test]
    fn a_registered_kind_with_no_entry_is_named() {
        assert_eq!(
            every_kind_has_one_entry([A, B, C], [A, C]),
            Err(Coverage {
                without_entry: BTreeSet::from([B]),
                not_registered: BTreeSet::new(),
                repeated: BTreeSet::new(),
            })
        );
    }

    #[test]
    fn an_entry_whose_kind_is_not_registered_is_named() {
        assert_eq!(
            every_kind_has_one_entry([A, B], [A, B, D]),
            Err(Coverage {
                without_entry: BTreeSet::new(),
                not_registered: BTreeSet::from([D]),
                repeated: BTreeSet::new(),
            })
        );
    }

    #[test]
    fn a_kind_with_two_entries_is_named() {
        assert_eq!(
            every_kind_has_one_entry([A, B], [A, B, A]),
            Err(Coverage {
                without_entry: BTreeSet::new(),
                not_registered: BTreeSet::new(),
                repeated: BTreeSet::from([A]),
            })
        );
    }

    #[test]
    fn every_gap_is_named_in_one_failure() {
        assert_eq!(
            every_kind_has_one_entry([A, B, C], [A, A, D]),
            Err(Coverage {
                without_entry: BTreeSet::from([B, C]),
                not_registered: BTreeSet::from([D]),
                repeated: BTreeSet::from([A]),
            })
        );
    }
}
