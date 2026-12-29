//! What a request asks for: a set of paths, each at a priority (contract
//! 2.5).

use std::collections::BTreeMap;

use crate::path::Path;
use crate::priority::Priority;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Demand {
    paths: BTreeMap<Path, Priority>,
}

impl Demand {
    /// A demand for `paths`, each at the lowest priority.
    pub fn of(paths: impl IntoIterator<Item = Path>) -> Self {
        Self::at(Priority::default(), paths)
    }

    /// A demand for `paths`, each at `priority`.
    pub fn at(priority: Priority, paths: impl IntoIterator<Item = Path>) -> Self {
        Self::default().with(priority, paths)
    }

    /// This demand and one for `paths`, each at `priority`. A path both
    /// name is demanded at the higher of its priorities.
    pub fn with(mut self, priority: Priority, paths: impl IntoIterator<Item = Path>) -> Self {
        for path in paths {
            let demanded = self.paths.entry(path).or_default();
            *demanded = priority.max(*demanded);
        }
        self
    }

    pub(crate) fn into_paths(self) -> impl Iterator<Item = (Path, Priority)> {
        self.paths.into_iter()
    }
}
