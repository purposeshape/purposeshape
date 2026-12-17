//! What a member table's constraints can read (PRD 5.6 items 5 and 6): for
//! each constraint that gives a verdict, and for anything inside an instance
//! of the table, the instance's parameters and cells, and the names of the
//! scope that wrote the braces the table is written in. The instance's
//! `problem` reads it for its outside reads. `constrained` (D3) reads a
//! definition's own constraints, what each instance it writes is given and
//! has written in its braces, and what its units that may make instances
//! read; `inside` stays one union over everything below, which `constrained`
//! does not read. It also lists the unknowns a table holds that `problem`
//! cannot list yet.

use reify_core::{PathKey, PathName};

use crate::table_affects::TableAffects;

/// What one member table's constraints can read. A definition's table and
/// a sub's or a keyed entry's braces carry their own; a group's branch
/// carries none, since its members are counted in the table holding the
/// group.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TableReads {
    /// Per constraint that gives a verdict, in the instance's numbering:
    /// table order, into branches.
    pub constraints: Vec<Readable>,
    /// Per instance the table writes, a single sub or a keyed collection's
    /// entry, in table order, into branches: what it is given and what is
    /// written in its braces can read. Empty for a braces table. Boxed, as
    /// `making` is, so a member table held inline in an enum's variant stays
    /// small.
    pub written: Box<[WrittenReads]>,
    /// What the units of the table's own text that may make instances (rule
    /// B, design 15.1) can read: its members', the arguments it writes and
    /// the members of the braces it writes, a verdict's units left out,
    /// since a verdict is counted as itself. Empty for a braces table.
    pub making: Box<Readable>,
    /// What anything inside an instance of the table can read: its
    /// constraints, the constraints of the instances below it, and those of
    /// any instance a unit of its own text may make.
    pub inside: Readable,
    /// The unknowns the table holds that `problem` cannot list yet.
    pub unlisted: Vec<UnlistedUnknown>,
    /// What each source of the table can affect ([`crate::can_affect`]),
    /// recorded after the reads above, which it never changes. Boxed, as
    /// `making` is.
    pub affects: Box<TableAffects>,
}

/// What one instance a table writes can read, in the writer's terms.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WrittenReads {
    /// The sub, or the keyed collection whose entry it is.
    pub sub: PathName,
    /// The entry's key, for a keyed collection's entry.
    pub key: Option<PathKey>,
    /// Each argument written for it, in its order of writing.
    pub arguments: Vec<ArgumentRead>,
    /// Each constraint written in its braces, in the braces' numbering.
    pub braces_constraints: Vec<Readable>,
}

/// What the argument written for `parameter` can read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArgumentRead {
    pub parameter: PathName,
    pub read: Readable,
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
/// named by its form; each names the leaf that lists it, or says why none
/// will.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UnlistedUnknown {
    /// An `auto` written as a constructor call's argument for `parameter`
    /// that rule F gives no anchor (`crate::auto_anchors`).
    ConstructorArgument { parameter: PathName },
    /// An `auto` written as an applied constraint definition's argument for
    /// `parameter`, which is not evaluated.
    AppliedConstraintArgument { parameter: PathName },
    /// An `auto` written as a purpose application's value argument for
    /// `parameter`, which no ruling places.
    PurposeArgument { parameter: PathName },
    /// The cell `cell` of the port `port`'s body, written `auto`: a port's
    /// own unknown, which `problem` cannot list; not built here.
    PortCell { port: PathName, cell: PathName },
}
