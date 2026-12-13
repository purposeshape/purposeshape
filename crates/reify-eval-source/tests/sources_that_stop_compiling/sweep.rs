//! The sweep: every tracked `.ri` file of a repository, each in exactly one
//! census category, and the lists its files' outcomes fill.

use std::collections::BTreeMap;
use std::path::Path;

use reify_eval_source::SourceRefusal;

use crate::compiles::{self, Compile, Existing, Guarded};
use crate::own_diagnostics::{Attribution, Refusal};
use crate::rulings::{Ruling, ruling};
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

/// A file's refusal or panic that no ruling explains.
#[derive(Debug)]
pub struct Unexplained {
    pub path: String,
    pub kind: UnexplainedKind,
}

#[derive(Debug)]
pub enum UnexplainedKind {
    /// An own refusal with no code, or with a code no ruling is mapped to.
    Unmapped(Refusal),
    /// The second output refused the program of a file the existing compile
    /// accepts.
    ProgramRefused(SourceRefusal),
    Panicked { compile: Compile, message: String },
}

/// What a sweep of one repository found.
#[derive(Debug, Default)]
pub struct Sweep {
    pub census: Census,
    pub part_one: Vec<PartOneRow>,
}

impl Sweep {
    fn add(&mut self, record: Record) {
        self.census.add(record.category);
        self.part_one.extend(record.part_one);
    }
}

/// What the existing compile makes of a file that parses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Accepted,
    Refused,
}

/// What became of one tracked file.
#[derive(Debug)]
pub enum Outcome {
    Corpus,
    StandardLibrary,
    DoesNotParse,
    /// Both compiles ran: the existing compile's verdict, and the second
    /// output's own refusals of the file or its refusal of the program.
    Compiled {
        existing: Guarded<Verdict>,
        second: Guarded<Result<Vec<Refusal>, SourceRefusal>>,
    },
}

/// One file's census category and its entries in the lists.
#[derive(Debug)]
pub struct Record {
    pub category: Category,
    pub part_one: Vec<PartOneRow>,
    pub unexplained: Vec<Unexplained>,
}

/// Every `.ri` file `root`'s git index tracks, compiled both ways.
pub fn sweep(root: &Path) -> Sweep {
    let stdlib = StdlibModules::embedded();
    let mut attribution = Attribution::new();
    let mut sweep = Sweep::default();
    for path in tracked::tracked_ri_paths(root) {
        let outcome = outcome(root, &path, &stdlib, &mut attribution);
        sweep.add(record(&path, outcome));
    }
    sweep
}

fn outcome(
    root: &Path,
    path: &str,
    stdlib: &StdlibModules,
    attribution: &mut Attribution,
) -> Outcome {
    if tracked::in_corpus(path) {
        return Outcome::Corpus;
    }
    let absolute = root.join(path);
    let text = std::fs::read_to_string(&absolute)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", absolute.display()));
    if stdlib.module_of(&text).is_some() {
        return Outcome::StandardLibrary;
    }
    let (existing, program) = match compiles::existing(&absolute, &text) {
        Guarded::Returned(Existing::NotParsed) => return Outcome::DoesNotParse,
        Guarded::Returned(Existing::Compiled { program, accepted }) => {
            let verdict = if accepted {
                Verdict::Accepted
            } else {
                Verdict::Refused
            };
            (Guarded::Returned(verdict), Some(program))
        }
        Guarded::Panicked(message) => (Guarded::Panicked(message), None),
    };
    let second = match compiles::second(&absolute, &text) {
        Guarded::Returned(Ok(output)) => {
            Guarded::Returned(Ok(attribution.own(&output, program.as_deref(), &text)))
        }
        Guarded::Returned(Err(refusal)) => Guarded::Returned(Err(refusal)),
        Guarded::Panicked(message) => Guarded::Panicked(message),
    };
    Outcome::Compiled { existing, second }
}

/// One file's outcome, turned into its census category and list entries.
pub fn record(path: &str, outcome: Outcome) -> Record {
    let category = |category| Record {
        category,
        part_one: Vec::new(),
        unexplained: Vec::new(),
    };
    let (existing, second) = match outcome {
        Outcome::Corpus => return category(Category::Corpus),
        Outcome::StandardLibrary => return category(Category::StandardLibrary),
        Outcome::DoesNotParse => return category(Category::DoesNotParse),
        Outcome::Compiled { existing, second } => (existing, second),
    };
    let refusals = match (existing, second) {
        (Guarded::Panicked(_), _) => return category(Category::Unexplained),
        (Guarded::Returned(Verdict::Refused), Guarded::Returned(Ok(refusals)))
            if refusals.is_empty() =>
        {
            return category(Category::ExistingRefusesSecondAccepts);
        }
        (Guarded::Returned(Verdict::Refused), _) => {
            return category(Category::ExistingRefusesSecondRefuses);
        }
        (Guarded::Returned(Verdict::Accepted), Guarded::Returned(Ok(refusals))) => refusals,
        (Guarded::Returned(Verdict::Accepted), _) => return category(Category::Unexplained),
    };
    let mut by_ruling: BTreeMap<Ruling, Vec<Refusal>> = BTreeMap::new();
    for refusal in refusals {
        if let Some(ruling) = refusal.code.and_then(ruling) {
            by_ruling.entry(ruling).or_default().push(refusal);
        }
    }
    let part_one: Vec<PartOneRow> = by_ruling
        .into_iter()
        .map(|(ruling, mut refusals)| {
            refusals.sort_by_key(|refusal| refusal.line);
            PartOneRow {
                path: path.to_owned(),
                ruling,
                refusals,
            }
        })
        .collect();
    Record {
        category: if part_one.is_empty() {
            Category::BothAccept
        } else {
            Category::PartOne
        },
        part_one,
        unexplained: Vec::new(),
    }
}
