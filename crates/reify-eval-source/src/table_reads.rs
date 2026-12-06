//! What a member table's constraints can read (PRD 5.6 items 5 and 6): for
//! each constraint that gives a verdict, and for anything inside an instance
//! of the table, the instance's parameters and cells, and the names of the
//! scope that wrote the braces the table is written in. Leaf ρ (#10661) reads
//! it for `constrained`, and the instance's `problem` for its outside reads.
//! It also lists the unknowns a table holds that `problem` cannot list yet.

use reify_core::PathName;

/// What one member table's constraints can read. A definition's table and
/// a sub's or a keyed entry's braces carry their own; a group's branch
/// carries none, since its members are counted in the table holding the
/// group.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TableReads {
    /// Per constraint that gives a verdict, in the instance's numbering:
    /// table order, into branches.
    pub constraints: Vec<Readable>,
    /// What anything inside an instance of the table can read: its
    /// constraints, the constraints of the instances below it, and those of
    /// any instance a unit of its own text may make.
    pub inside: Readable,
    /// The unknowns the table holds that `problem` cannot list yet.
    pub unlisted: Vec<UnlistedUnknown>,
}

/// What a constraint can read through any chain of the instance's own
/// cells, its subs' arguments, and units that may make instances.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Readable {
    /// The instance's parameters whose arguments it can read: those an
    /// argument may give.
    pub parameters: Names,
    /// The instance's members it can read, its parameters included: a cell,
    /// or a sub or a collection it reads into, by the first step from the
    /// instance. A parameter read as a cell alone, never through what an
    /// argument gives it, is here and not in `parameters`.
    pub cells: Names,
    /// The names of the scope that wrote the braces the table is written in;
    /// empty for a definition's table.
    pub writer: Names,
}

impl Readable {
    /// A read of the instance's member `name` as a cell, never of what an
    /// argument gives it.
    pub(crate) fn of_cell(name: &PathName) -> Self {
        let mut read = Readable::default();
        read.cells.insert(name);
        read
    }

    /// A read of the instance's parameter `name`: of its cell, and of the
    /// argument that may give it.
    pub(crate) fn of_parameter(name: &PathName) -> Self {
        let mut read = Readable::of_cell(name);
        read.parameters.insert(name);
        read
    }

    /// Adds what `other` reads; whether that read anything new.
    pub(crate) fn absorb(&mut self, other: &Readable) -> bool {
        let parameters = self.parameters.absorb(&other.parameters);
        let cells = self.cells.absorb(&other.cells);
        let writer = self.writer.absorb(&other.writer);
        parameters || cells || writer
    }

    pub fn is_empty(&self) -> bool {
        self.parameters.is_empty() && self.cells.is_empty() && self.writer.is_empty()
    }
}

/// Names, each once, in the order of their text.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Names {
    names: Vec<PathName>,
}

impl Names {
    pub fn iter(&self) -> std::slice::Iter<'_, PathName> {
        self.names.iter()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.position(name).is_ok()
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Adds `name`; whether it was not held.
    pub(crate) fn insert(&mut self, name: &PathName) -> bool {
        match self.position(name.as_str()) {
            Ok(_) => false,
            Err(at) => {
                self.names.insert(at, name.clone());
                true
            }
        }
    }

    /// Adds each of `other`; whether any was not held.
    pub(crate) fn absorb(&mut self, other: &Names) -> bool {
        let mut grew = false;
        for name in other {
            grew |= self.insert(name);
        }
        grew
    }

    fn position(&self, name: &str) -> Result<usize, usize> {
        self.names.binary_search_by(|held| held.as_str().cmp(name))
    }
}

impl<'n> IntoIterator for &'n Names {
    type Item = &'n PathName;
    type IntoIter = std::slice::Iter<'n, PathName>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// An unknown written where the instance's `problem` cannot list it yet,
/// named by its form; each names the leaf that lists it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UnlistedUnknown {
    /// An `auto` written as a constructor call's argument for `parameter`
    /// (#10656).
    ConstructorArgument { parameter: PathName },
    /// An `auto` written as an applied constraint definition's argument for
    /// `parameter` (#10656).
    AppliedConstraintArgument { parameter: PathName },
    /// An `auto` written as a connector's parameter `parameter` (#10659).
    ConnectorParameter { parameter: PathName },
    /// A sub placed `at auto` (#10659).
    Placement { sub: PathName },
}
