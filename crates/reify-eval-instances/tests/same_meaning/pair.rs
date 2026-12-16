//! One design written two ways: the two programs, the map between their
//! paths, and what the law that pairs them does not claim.

use reify_core::{InstancePath, PathStep};

use crate::program::{Program, path};

pub struct Pair {
    /// What was chosen to make this pair, for a failure's first line.
    pub what: String,
    pub left: Program,
    pub right: Program,
    pub held: Vec<Held>,
    pub left_out: LeftOut,
}

impl Pair {
    /// The paths the left program is asked: what each held thing asks of
    /// it.
    pub fn left_paths(&self) -> Vec<InstancePath> {
        self.held
            .iter()
            .flat_map(Held::left_paths)
            .cloned()
            .collect()
    }

    /// The paths the right program is asked: what each held thing asks of
    /// it, then where each added thing says what it adds.
    pub fn right_paths(&self) -> Vec<InstancePath> {
        self.held
            .iter()
            .flat_map(Held::right_paths)
            .cloned()
            .chain(self.left_out.added.iter().map(Added::asked))
            .collect()
    }
}

/// One thing a law holds of a pair's answers.
#[derive(Debug, Clone)]
pub enum Held {
    /// The left program at `left` and the right at `right` answer alike.
    Alike {
        left: InstancePath,
        right: InstancePath,
    },
    /// The verdicts the left program gives at `each`, taken together, are
    /// the verdict the right gives at `whole`.
    Together {
        each: Vec<InstancePath>,
        whole: InstancePath,
    },
    /// The two programs have the same default roots, the left's named as
    /// `renamed` names them.
    SameDefaultRoots { renamed: Vec<(String, String)> },
    /// The right program runs no more solve bodies than the left, for the
    /// paths each is asked.
    NoMoreSolves,
    /// The two programs run the same bodies, kind by kind, for the paths
    /// each is asked. Only meaningful where each is asked the same paths
    /// (`Pair::left_paths`, `Pair::right_paths`), so the judge refuses a
    /// pair that holds it and asks them otherwise: one that adds things, or
    /// holds two paths alike that differ.
    SameBodyRuns,
}

impl Held {
    /// Both programs answer alike at the path `text` spells.
    pub fn at(text: &str) -> Held {
        Held::between(text, text)
    }

    /// The left program at `left` answers as the right at `right`.
    pub fn between(left: &str, right: &str) -> Held {
        Held::Alike {
            left: path(left),
            right: path(right),
        }
    }

    pub fn together(each: &[String], whole: &str) -> Held {
        Held::Together {
            each: each.iter().map(|text| path(text)).collect(),
            whole: path(whole),
        }
    }

    /// The paths this asks of the left program.
    pub fn left_paths(&self) -> Vec<&InstancePath> {
        match self {
            Held::Alike { left, .. } => vec![left],
            Held::Together { each, .. } => each.iter().collect(),
            Held::SameDefaultRoots { .. } | Held::NoMoreSolves | Held::SameBodyRuns => Vec::new(),
        }
    }

    /// The paths this asks of the right program.
    pub fn right_paths(&self) -> Vec<&InstancePath> {
        match self {
            Held::Alike { right, .. } => vec![right],
            Held::Together { whole, .. } => vec![whole],
            Held::SameDefaultRoots { .. } | Held::NoMoreSolves | Held::SameBodyRuns => Vec::new(),
        }
    }
}

/// What a law does not claim of a pair, so the judge does not compare it.
#[derive(Debug, Clone, Default)]
pub struct LeftOut {
    /// The class of an undetermined verdict or presence, and so how a
    /// summary splits its undetermined by class.
    pub class: bool,
    /// The things the right program has and the left has not, or has in a
    /// form that counts nothing in any summary, none inside another. A
    /// summary of the right counts what each of them answers there, beside
    /// what the left counts.
    pub added: Vec<Added>,
}

impl LeftOut {
    pub fn nothing() -> Self {
        Self::default()
    }

    pub fn class() -> Self {
        Self {
            class: true,
            added: Vec::new(),
        }
    }
}

/// A thing only the right program has, by what a summary at or above it
/// counts of it; or one the right program writes in place of a form of
/// the left's that counts nothing in any summary, such as a constraint that
/// holds there. The left's form is not asked, so a replaced thing whose
/// left form counts something cannot be named here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    /// A cell: a failed member where it failed.
    Cell(InstancePath),
    /// A constraint: its verdict, in the constraints group.
    Verdict(InstancePath),
    /// An instance: its summary, group for group, or the instance itself
    /// among the members where it failed or its presence is undetermined.
    Instance(InstancePath),
    /// A purpose instance: everything its summary counts, in the purposes
    /// group, or the purpose instance itself there where it failed or its
    /// presence is undetermined.
    Purpose(InstancePath),
}

impl Added {
    /// Where the thing is.
    pub fn at(&self) -> &InstancePath {
        match self {
            Added::Cell(at) | Added::Verdict(at) | Added::Instance(at) | Added::Purpose(at) => at,
        }
    }

    /// The path whose answer in the right program says what the thing
    /// adds: the cell or the verdict itself, or an instance's summary.
    pub fn asked(&self) -> InstancePath {
        match self {
            Added::Cell(at) | Added::Verdict(at) => at.clone(),
            Added::Instance(at) | Added::Purpose(at) => at
                .then(PathStep::Summary)
                .unwrap_or_else(|error| panic!("`{at}` has no summary: {error:?}")),
        }
    }
}
