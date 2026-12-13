//! The sweep: every tracked `.ri` file of a repository, each in exactly one
//! census category.

use std::collections::BTreeMap;
use std::path::Path;

use reify_core::Severity;

use crate::compiles::{self, Existing, Guarded};
use crate::own_diagnostics::Refusal;
use crate::rulings::Ruling;
use crate::tracked::{self, StdlibModules};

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

    fn add(&mut self, category: Category) {
        self.tracked += 1;
        *self.counts.entry(category).or_default() += 1;
    }
}

/// A file of part 1 under one ruling, with its own refusals under it.
#[derive(Debug)]
pub struct PartOneRow {
    pub path: String,
    pub ruling: Ruling,
    pub refusals: Vec<Refusal>,
}

/// What a sweep of one repository found.
#[derive(Debug, Default)]
pub struct Sweep {
    pub census: Census,
    pub part_one: Vec<PartOneRow>,
}

/// Every `.ri` file `root`'s git index tracks, compiled both ways.
pub fn sweep(root: &Path) -> Sweep {
    let stdlib = StdlibModules::embedded();
    let mut sweep = Sweep::default();
    for path in tracked::tracked_ri_paths(root) {
        sweep.census.add(category(root, &path, &stdlib));
    }
    sweep
}

fn category(root: &Path, path: &str, stdlib: &StdlibModules) -> Category {
    if tracked::in_corpus(path) {
        return Category::Corpus;
    }
    let absolute = root.join(path);
    let text = std::fs::read_to_string(&absolute)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", absolute.display()));
    if stdlib.module_of(&text).is_some() {
        return Category::StandardLibrary;
    }
    let accepted = match compiles::existing(&absolute, &text) {
        Guarded::Panicked(_) => return Category::Unexplained,
        Guarded::Returned(Existing::NotParsed) => return Category::DoesNotParse,
        Guarded::Returned(Existing::Compiled { accepted, .. }) => accepted,
    };
    let second_refuses = match compiles::second(&absolute, &text) {
        Guarded::Panicked(_) => true,
        Guarded::Returned(Err(_)) => true,
        Guarded::Returned(Ok(output)) => output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error),
    };
    match (accepted, second_refuses) {
        (true, false) => Category::BothAccept,
        (true, true) => Category::PartOne,
        (false, true) => Category::ExistingRefusesSecondRefuses,
        (false, false) => Category::ExistingRefusesSecondAccepts,
    }
}
