//! The sweep: every tracked `.ri` file of a repository, each in exactly one
//! census category.

use std::collections::BTreeMap;
use std::path::Path;

/// Where one tracked file falls. Each file falls in exactly one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    /// Under the corpus tree of this PRD, excluded.
    Corpus,
    /// A module of the standard library, judged as the standard library.
    StandardLibrary,
    DoesNotParse,
    ExistingRefusesSecondRefuses,
    ExistingRefusesSecondAccepts,
    BothAccept,
    /// The existing compile accepts it and the second output refuses it, for
    /// rulings every refusal names.
    PartOne,
    Unexplained,
}

/// How many tracked files fall in each category.
#[derive(Debug, Default)]
pub struct Census {
    pub tracked: usize,
    counts: BTreeMap<Category, usize>,
}

impl Census {
    pub fn count(&self, category: Category) -> usize {
        self.counts.get(&category).copied().unwrap_or(0)
    }

    /// The counts of every category, added up.
    pub fn sum(&self) -> usize {
        self.counts.values().sum()
    }
}

/// What a sweep of one repository found.
#[derive(Debug, Default)]
pub struct Sweep {
    pub census: Census,
}

pub fn sweep(_root: &Path) -> Sweep {
    Sweep::default()
}
