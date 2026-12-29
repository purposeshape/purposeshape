//! The paths an instance is handed, each with whether an argument written
//! for it is under a braces guard: what decides which of the arguments its
//! definition writes for the instances below another argument replaces
//! ([`crate::argument_holding`]). It says no more of the writers than that,
//! so two instances whose writers differ but whose paths and guards do not
//! are handed the same.
//!
//! A path here has a hop left in the instance: one that ends at a parameter
//! of the instance is an argument of its own.

use std::collections::{BTreeMap, BTreeSet};

use reify_core::PathName;

use crate::table_affects::HandedPath;

/// The paths an instance is handed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HandedIn {
    /// Whether an argument written for each path is under a guard.
    guarded: BTreeMap<HandedPath, bool>,
}

impl HandedIn {
    /// What `writers` hand an instance: each argument written by path for
    /// it, by its path and whether it is guarded. The writers of one path
    /// are taken together: it is guarded where any of them is.
    pub fn of(writers: impl IntoIterator<Item = (HandedPath, bool)>) -> Self {
        let mut guarded: BTreeMap<HandedPath, bool> = BTreeMap::new();
        for (path, under_guard) in writers {
            *guarded.entry(path).or_default() |= under_guard;
        }
        Self { guarded }
    }

    /// Whether nothing is handed.
    pub fn is_empty(&self) -> bool {
        self.guarded.is_empty()
    }

    /// Whether an argument written for `path` is under a guard; `None` where
    /// the path is not handed.
    pub fn guarded(&self, path: &HandedPath) -> Option<bool> {
        self.guarded.get(path).copied()
    }

    /// What the instance of the single sub `sub` of an instance handed these
    /// is handed: each path passing through `sub` with a hop left below it,
    /// that much shorter, with those the declarer writes in the sub's
    /// braces, `written`. A path whose last hop is `sub` ends at a parameter
    /// of its instance, so it is not handed on.
    pub(crate) fn below(
        &self,
        sub: &PathName,
        written: impl IntoIterator<Item = (HandedPath, bool)>,
    ) -> Self {
        let passed = self
            .guarded
            .iter()
            .filter(|(path, _)| path.first() == sub)
            .filter_map(|(path, guarded)| Some((path.below()?, *guarded)));
        Self::of(passed.chain(written))
    }

    /// These, but for the paths not in `paths`.
    pub(crate) fn among(&self, paths: &BTreeSet<HandedPath>) -> Self {
        Self {
            guarded: self
                .guarded
                .iter()
                .filter(|(path, _)| paths.contains(path))
                .map(|(path, guarded)| (path.clone(), *guarded))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::HandedIn;
    use crate::affects_test_support::{handed_path, name};
    use crate::table_affects::HandedPath;

    /// Handed `writers`, each a path as text and whether it is guarded.
    fn handed(writers: &[(&str, bool)]) -> HandedIn {
        HandedIn::of(pairs(writers))
    }

    fn pairs(writers: &[(&str, bool)]) -> Vec<(HandedPath, bool)> {
        writers
            .iter()
            .map(|(path, guarded)| (handed_path(path), *guarded))
            .collect()
    }

    #[test]
    fn the_writers_of_one_path_are_guarded_where_any_is() {
        let held = handed(&[("a.t", false), ("b.t", true), ("a.t", true), ("c.t", false)]);
        assert_eq!(held.guarded(&handed_path("a.t")), Some(true));
        assert_eq!(held.guarded(&handed_path("b.t")), Some(true));
        assert_eq!(held.guarded(&handed_path("c.t")), Some(false));
        assert_eq!(held.guarded(&handed_path("d.t")), None);
        assert!(!held.is_empty());
        assert!(handed(&[]).is_empty());
    }

    #[test]
    fn a_sub_is_handed_what_is_left_of_each_path_through_it_and_what_is_written_for_it() {
        let held = handed(&[
            ("m.leaf.t", false),
            ("m.leaf.s", true),
            ("m.p", false),
            ("other.leaf.t", false),
        ]);
        assert_eq!(
            held.below(&name("m"), pairs(&[("leaf.t", true), ("side.u", false)])),
            handed(&[("leaf.t", true), ("leaf.s", true), ("side.u", false)]),
            "`m.p` ends at `m`'s parameter, and `other.leaf.t` passes through another sub"
        );
        assert_eq!(held.below(&name("absent"), []), HandedIn::default());
    }

    #[test]
    fn only_the_paths_named_are_kept() {
        let paths = BTreeSet::from([handed_path("a.t"), handed_path("c.t")]);
        assert_eq!(
            handed(&[("a.t", true), ("b.t", false)]).among(&paths),
            handed(&[("a.t", true)])
        );
    }

    #[test]
    fn what_is_handed_does_not_depend_on_the_order_of_its_writers() {
        assert_eq!(
            handed(&[("a.t", false), ("b.t", true), ("a.t", true)]),
            handed(&[("a.t", true), ("a.t", false), ("b.t", true)])
        );
        assert_ne!(handed(&[("a.t", false)]), handed(&[("a.t", true)]));
        assert_ne!(handed(&[("a.t", false)]), handed(&[("b.t", false)]));
    }
}
