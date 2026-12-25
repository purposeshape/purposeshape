//! The sweep: every tracked `.ri` file of a repository, each in exactly one
//! census category, and the lists its files' outcomes fill.

use std::collections::BTreeMap;
use std::path::Path;

use reify_compiler::program::CompiledProgram;
use reify_eval_source::SourceRefusal;
use reify_test_support::examples_corpus::tracked_ri_paths;

use crate::compiles::{self, Compile, Existing, Guarded};
use crate::definitions;
use crate::meaning::{self, MeaningTest};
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
    /// The existing compile accepts it, and the second output refuses it
    /// only with refusals a ruling names.
    PartOne,
    /// The existing compile panicked; or it accepts the file and the second
    /// output panicked, refused the program, or raised a refusal no ruling
    /// names. Its refusals a ruling names are still in part 1.
    Unexplained,
}

impl Category {
    pub const ALL: [Self; 8] = [
        Self::Corpus,
        Self::StandardLibrary,
        Self::DoesNotParse,
        Self::ExistingRefusesSecondRefuses,
        Self::ExistingRefusesSecondAccepts,
        Self::BothAccept,
        Self::PartOne,
        Self::Unexplained,
    ];

    pub fn text(self) -> &'static str {
        match self {
            Self::Corpus => "under the corpus tree, excluded",
            Self::StandardLibrary => "standard-library modules, judged as the standard library",
            Self::DoesNotParse => "do not parse",
            Self::ExistingRefusesSecondRefuses => {
                "the existing compile refuses, and the second output refuses too"
            }
            Self::ExistingRefusesSecondAccepts => {
                "the existing compile refuses, and the second output accepts"
            }
            Self::BothAccept => "both compiles accept",
            Self::PartOne => "in part 1: every refusal a ruling names",
            Self::Unexplained => "with an unexplained refusal or panic",
        }
    }
}

/// How many tracked files fall in each category.
#[derive(Debug, Default)]
pub struct Census {
    counts: BTreeMap<Category, usize>,
}

impl Census {
    pub fn count(&self, category: Category) -> usize {
        self.counts.get(&category).copied().unwrap_or(0)
    }

    /// The files counted, each in its one category.
    pub fn tracked(&self) -> usize {
        self.counts.values().sum()
    }

    fn add(&mut self, category: Category) {
        *self.counts.entry(category).or_default() += 1;
    }
}

/// A file under one ruling, with its own refusals under it: a row of part 1,
/// or of the list beside it of files both compiles refuse.
#[derive(Debug)]
pub struct RulingRow {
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
    Panicked {
        compile: Compile,
        message: String,
    },
}

/// A file of part 2 under one test, with the lines that meet it.
#[derive(Debug)]
pub struct PartTwoRow {
    pub path: String,
    pub test: MeaningTest,
    pub lines: Vec<usize>,
    pub also_in_part_one: bool,
}

/// What a sweep of one repository found.
#[derive(Debug, Default)]
pub struct Sweep {
    pub census: Census,
    pub part_one: Vec<RulingRow>,
    /// Files the existing compile refuses too, each under a ruling that
    /// names a refusal of it on the second output.
    pub refused_by_both: Vec<RulingRow>,
    pub part_two: Vec<PartTwoRow>,
    pub unexplained: Vec<Unexplained>,
    /// The standard library's own errors, which every program carries.
    pub standard_library_errors: Vec<Refusal>,
}

impl Sweep {
    fn add(&mut self, record: Record) {
        self.census.add(record.category);
        self.part_one.extend(record.part_one);
        self.refused_by_both.extend(record.refused_by_both);
        self.unexplained.extend(record.unexplained);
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
    pub part_one: Vec<RulingRow>,
    pub refused_by_both: Vec<RulingRow>,
    pub unexplained: Vec<Unexplained>,
}

/// Every `.ri` file `root`'s git index tracks, compiled both ways.
pub fn sweep(root: &Path) -> Sweep {
    let stdlib = StdlibModules::embedded();
    let mut attribution = Attribution::new();
    let mut sweep = Sweep {
        standard_library_errors: attribution.baseline_refusals(),
        ..Sweep::default()
    };
    for path in tracked_ri_paths(root) {
        let (outcome, meaning) = outcome(root, &path, &stdlib, &mut attribution);
        let record = record(&path, outcome);
        let also_in_part_one = !record.part_one.is_empty();
        sweep
            .part_two
            .extend(meaning.into_iter().map(|(test, lines)| PartTwoRow {
                path: path.clone(),
                test,
                lines,
                also_in_part_one,
            }));
        sweep.add(record);
    }
    sweep
}

/// The tests a file meets, each with its lines.
type Meaning = Vec<(MeaningTest, Vec<usize>)>;

/// What became of the file at `path`, and, when the existing compile
/// accepts it, the tests it meets.
fn outcome(
    root: &Path,
    path: &str,
    stdlib: &StdlibModules,
    attribution: &mut Attribution,
) -> (Outcome, Meaning) {
    if tracked::in_corpus(path) {
        return (Outcome::Corpus, Vec::new());
    }
    let absolute = root.join(path);
    let text = std::fs::read_to_string(&absolute)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", absolute.display()));
    if stdlib.module_of(&text).is_some() {
        let meaning = meaning(&absolute, &text, None);
        return (Outcome::StandardLibrary, meaning);
    }
    let (existing, program) = match compiles::existing(&absolute, &text) {
        Guarded::Returned(Existing::NotParsed) => return (Outcome::DoesNotParse, Vec::new()),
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
    let meaning = match (&existing, program) {
        (Guarded::Returned(Verdict::Accepted), Some(program)) => {
            meaning(&absolute, &text, Some(program))
        }
        _ => Vec::new(),
    };
    (Outcome::Compiled { existing, second }, meaning)
}

/// The tests the file at `path` meets, names looked up in `program`, the
/// existing compile of it; read on a thread with a large stack.
fn meaning(path: &Path, text: &str, program: Option<Box<CompiledProgram>>) -> Meaning {
    let owned_text = text.to_owned();
    let read = compiles::guarded(move || {
        let parsed = compiles::parse(&owned_text);
        meaning::meets(&parsed, &owned_text, &|written_type| {
            definitions::declared_names(program.as_deref(), written_type)
        })
    });
    match read {
        Guarded::Returned(meaning) => meaning,
        Guarded::Panicked(message) => {
            panic!("reading {} for part 2 panicked: {message}", path.display())
        }
    }
}

/// One file's outcome, turned into its census category and list entries.
/// A panic of either compile is listed whatever the other compile said.
pub fn record(path: &str, outcome: Outcome) -> Record {
    let (existing, second) = match outcome {
        Outcome::Corpus => return Record::of(Category::Corpus),
        Outcome::StandardLibrary => return Record::of(Category::StandardLibrary),
        Outcome::DoesNotParse => return Record::of(Category::DoesNotParse),
        Outcome::Compiled { existing, second } => (existing, second),
    };
    let mut panics = Vec::new();
    let existing = returned(existing, Compile::Existing, path, &mut panics);
    let second = returned(second, Compile::Second, path, &mut panics);
    let mut record = match (existing, second) {
        (None, _) | (Some(Verdict::Accepted), None) => Record::of(Category::Unexplained),
        (Some(Verdict::Refused), Some(Ok(refusals))) if refusals.is_empty() => {
            Record::of(Category::ExistingRefusesSecondAccepts)
        }
        (Some(Verdict::Refused), Some(Ok(refusals))) => refused_by_existing(path, refusals),
        (Some(Verdict::Refused), _) => Record::of(Category::ExistingRefusesSecondRefuses),
        (Some(Verdict::Accepted), Some(Err(refusal))) => Record {
            unexplained: vec![Unexplained {
                path: path.to_owned(),
                kind: UnexplainedKind::ProgramRefused(refusal),
            }],
            ..Record::of(Category::Unexplained)
        },
        (Some(Verdict::Accepted), Some(Ok(refusals))) => accepted_by_existing(path, refusals),
    };
    record.unexplained.extend(panics);
    record
}

impl Record {
    fn of(category: Category) -> Self {
        Self {
            category,
            part_one: Vec::new(),
            refused_by_both: Vec::new(),
            unexplained: Vec::new(),
        }
    }
}

/// What `guarded` returned, or `None` with its panic pushed onto `panics`.
fn returned<T>(
    guarded: Guarded<T>,
    compile: Compile,
    path: &str,
    panics: &mut Vec<Unexplained>,
) -> Option<T> {
    match guarded {
        Guarded::Returned(returned) => Some(returned),
        Guarded::Panicked(message) => {
            panics.push(Unexplained {
                path: path.to_owned(),
                kind: UnexplainedKind::Panicked { compile, message },
            });
            None
        }
    }
}

/// A file the existing compile accepts, with the second output's own
/// refusals of it: each under its ruling in part 1, or unexplained.
fn accepted_by_existing(path: &str, refusals: Vec<Refusal>) -> Record {
    let (part_one, unnamed) = by_ruling(path, refusals);
    let unexplained: Vec<Unexplained> = unnamed
        .into_iter()
        .map(|refusal| Unexplained {
            path: path.to_owned(),
            kind: UnexplainedKind::Unmapped(refusal),
        })
        .collect();
    let category = if !unexplained.is_empty() {
        Category::Unexplained
    } else if !part_one.is_empty() {
        Category::PartOne
    } else {
        Category::BothAccept
    };
    Record {
        category,
        part_one,
        refused_by_both: Vec::new(),
        unexplained,
    }
}

/// A file the existing compile refuses, with the second output's own
/// refusals of it, at least one: each a ruling names goes under that ruling
/// in the list beside part 1. A refusal no ruling names is dropped: the file
/// already does not compile, so nothing changes for it at the switch.
fn refused_by_existing(path: &str, refusals: Vec<Refusal>) -> Record {
    let (refused_by_both, _unnamed) = by_ruling(path, refusals);
    Record {
        refused_by_both,
        ..Record::of(Category::ExistingRefusesSecondRefuses)
    }
}

/// `path`'s refusals grouped by the ruling that names each, a row per ruling
/// with its refusals by line, and the refusals no ruling names.
fn by_ruling(path: &str, refusals: Vec<Refusal>) -> (Vec<RulingRow>, Vec<Refusal>) {
    let mut by_ruling: BTreeMap<Ruling, Vec<Refusal>> = BTreeMap::new();
    let mut unnamed = Vec::new();
    for refusal in refusals {
        match refusal.code.and_then(ruling) {
            Some(ruling) => by_ruling.entry(ruling).or_default().push(refusal),
            None => unnamed.push(refusal),
        }
    }
    let rows = by_ruling
        .into_iter()
        .map(|(ruling, mut refusals)| {
            refusals.sort_by_key(|refusal| refusal.line);
            RulingRow {
                path: path.to_owned(),
                ruling,
                refusals,
            }
        })
        .collect();
    (rows, unnamed)
}
