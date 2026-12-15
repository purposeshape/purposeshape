//! The partition rule shared by INV-PD-1's C1 (an honored-set declaration
//! over a structure's params) and INV-PD-2's C1′-1 (a field-disposition
//! declaration over a structure's fields): the names a declaration lists
//! across its sets are disjoint and their union equals the structure's
//! declared names.

use std::collections::BTreeSet;
use std::fmt;

/// How a declaration's listed names depart from the structure's declared
/// names; each list sorted and free of repeats. The default is exact.
#[derive(Default)]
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
    fn is_exact(&self) -> bool {
        self.overlapping.is_empty() && self.missing.is_empty() && self.stale.is_empty()
    }

    /// `Ok` when the partition is exact; otherwise the domain error `err`
    /// builds from it.
    pub(crate) fn exact_or<E>(self, err: impl FnOnce(Self) -> E) -> Result<(), E> {
        if self.is_exact() {
            Ok(())
        } else {
            Err(err(self))
        }
    }
}

/// Writes each non-empty offender list as ` {label}: [a, b];`, in order.
pub(crate) fn write_offenders<const N: usize>(
    f: &mut fmt::Formatter<'_>,
    labelled: [(&str, &[String]); N],
) -> fmt::Result {
    for (label, names) in labelled {
        if !names.is_empty() {
            write!(f, " {label}: [{}];", names.join(", "))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Renders [`write_offenders`]'s output for `labelled`.
    struct Offenders<'a>([(&'a str, &'a [String]); 3]);

    impl fmt::Display for Offenders<'_> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write_offenders(f, self.0)
        }
    }

    fn names(listed: &[&str]) -> Vec<String> {
        listed.iter().map(|name| name.to_string()).collect()
    }

    // ── Partition::of() ──────────────────────────────────────────────────

    #[test]
    fn chained_sets_covering_exactly_the_declared_names_are_exact() {
        let partition = Partition::of(["b", "a"].into_iter().chain(["c"]), &["c", "a", "b"]);
        assert!(partition.is_exact());
    }

    #[test]
    fn a_name_repeated_within_one_set_is_overlapping() {
        let partition = Partition::of(["a", "a"].into_iter().chain(["b"]), &["a", "b"]);
        assert_eq!(partition.overlapping, names(&["a"]));
        assert!(partition.missing.is_empty() && partition.stale.is_empty());
        assert!(!partition.is_exact());
    }

    #[test]
    fn a_name_listed_three_times_is_reported_once() {
        let partition = Partition::of(["gone", "gone", "gone"], &[]);
        assert_eq!(partition.overlapping, names(&["gone"]));
        assert_eq!(partition.stale, names(&["gone"]));
    }

    #[test]
    fn each_offender_list_is_sorted() {
        let partition = Partition::of(["y", "b", "x", "b", "a", "a"], &["b", "d", "c", "a"]);
        assert_eq!(partition.overlapping, names(&["a", "b"]));
        assert_eq!(partition.missing, names(&["c", "d"]));
        assert_eq!(partition.stale, names(&["x", "y"]));
    }

    // ── Partition::exact_or() ────────────────────────────────────────────

    #[test]
    fn an_exact_partition_builds_no_error() {
        let partition = Partition::of(["a", "b"], &["a", "b"]);
        let result: Result<(), ()> = partition.exact_or(|_| panic!("no error expected"));
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn an_inexact_partition_hands_its_lists_to_the_error_builder() {
        let partition = Partition::of(["a", "a", "x"], &["a", "m"]);
        let result = partition.exact_or(
            |Partition {
                 overlapping,
                 missing,
                 stale,
             }| (overlapping, missing, stale),
        );
        assert_eq!(result, Err((names(&["a"]), names(&["m"]), names(&["x"]))));
    }

    #[test]
    fn the_default_partition_is_exact() {
        assert!(Partition::default().is_exact());
    }

    // ── write_offenders() ────────────────────────────────────────────────

    #[test]
    fn only_non_empty_offender_lists_are_written_in_order() {
        let (first, third) = (names(&["a", "b"]), names(&["c"]));
        let shown = Offenders([("first", &first), ("second", &[]), ("third", &third)]);
        assert_eq!(shown.to_string(), " first: [a, b]; third: [c];");
    }

    #[test]
    fn no_offenders_write_nothing() {
        assert_eq!(
            Offenders([("first", &[]), ("second", &[]), ("third", &[])]).to_string(),
            ""
        );
    }
}
