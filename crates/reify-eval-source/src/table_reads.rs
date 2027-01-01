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
//!
//! An instance is given values at two kinds of place ([`ReadPlace`]): its
//! parameters, by name, and the parameters of instances further in, by path
//! (`sub m : Mid { leaf.t = self.u }`). A read is followed one instance at a
//! time: a definition handed a path gives it on to the sub it passes through
//! first, one hop shorter, as it gives an argument (docs/prds/
//! instances-on-the-core.md 5.5, #13150).

use std::collections::BTreeSet;

use reify_core::{PathKey, PathName};

use crate::names::Names;
use crate::table_affects::HandedPath;

/// What one member table's constraints can read, where the table's instance
/// is handed one set of paths that replace an argument
/// ([`crate::by_handed`]). A definition's table and a sub's or a keyed
/// entry's braces carry their own; a group's branch carries none, since its
/// members are counted in the table holding the group.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TableReads {
    /// Per constraint that gives a verdict, in the instance's numbering:
    /// table order, into branches.
    pub constraints: Vec<Readable>,
    /// Per instance the table writes, a single sub or a keyed collection's
    /// entry, in table order, into branches: what it is given and what is
    /// written in its braces can read. Empty for a braces table.
    pub written: Vec<WrittenReads>,
    /// What the units of the table's own text that may make instances (rule
    /// B, design 15.1) can read: its members', the arguments it writes and
    /// the members of the braces it writes, a verdict's units left out,
    /// since a verdict is counted as itself. Empty for a braces table.
    pub making: Readable,
    /// What anything inside an instance of the table can read: its
    /// constraints, the constraints of the instances below it, and those of
    /// any instance a unit of its own text may make.
    pub inside: Readable,
    /// The unknowns the table holds that `problem` cannot list yet.
    pub unlisted: Vec<UnlistedUnknown>,
}

/// What one instance a table writes can read, in the writer's terms.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WrittenReads {
    /// The sub, or the keyed collection whose entry it is.
    pub sub: PathName,
    /// The entry's key, for a keyed collection's entry.
    pub key: Option<PathKey>,
    /// Each input it is given something for, once, in the order first
    /// written: its parameters by name, then the paths handed into it, those
    /// written in its braces before those its writer is itself handed. An
    /// argument another holds in place of is not counted.
    pub inputs: Vec<InputRead>,
    /// Each constraint written in its braces, in the braces' numbering.
    pub braces_constraints: Vec<Readable>,
}

/// What an instance is given at `input` can read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InputRead {
    pub input: ReadPlace,
    pub read: Readable,
}

/// A place of an instance that something can read: a member of its own, or
/// the value handed into it by a path, for a parameter further in.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReadPlace {
    Member(PathName),
    Handed(HandedPath),
}

impl ReadPlace {
    /// What the path `path`, handed into an instance, gives the sub it
    /// passes through first: the path one hop shorter, or the parameter it
    /// ends at.
    pub(crate) fn handed_on(path: &HandedPath) -> Self {
        match path.below() {
            Some(below) => ReadPlace::Handed(below),
            None => ReadPlace::Member(path.parameter().clone()),
        }
    }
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
    /// The paths handed into the instance whose values it can read.
    pub handed: BTreeSet<HandedPath>,
    /// The names of the scope that wrote the braces the table is written in;
    /// empty for a definition's table. They are those the writer's plain form
    /// (`crate::definition_forms`) reads, whatever the writer itself is
    /// handed: a read of the writer's `m.leaf.t` names what the writer's own
    /// argument for it reads, also where a path handed into the writer
    /// replaces that argument.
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

    /// A read of the value handed into the instance by `path`.
    pub(crate) fn of_handed(path: &HandedPath) -> Self {
        let mut read = Readable::default();
        read.handed.insert(path.clone());
        read
    }

    /// Whether it can read `place`: a member as a cell, whether or not
    /// through what an argument gives it.
    pub fn reads(&self, place: &ReadPlace) -> bool {
        match place {
            ReadPlace::Member(name) => self.cells.contains(name.as_str()),
            ReadPlace::Handed(path) => self.handed.contains(path),
        }
    }

    /// Whether it can read what the instance is given at `input`.
    pub(crate) fn reads_given(&self, input: &ReadPlace) -> bool {
        match input {
            ReadPlace::Member(name) => self.parameters.contains(name.as_str()),
            ReadPlace::Handed(path) => self.handed.contains(path),
        }
    }

    /// Whether it reads anything of the instance, not its writer alone.
    pub(crate) fn reads_the_instance(&self) -> bool {
        !(self.parameters.is_empty() && self.cells.is_empty() && self.handed.is_empty())
    }

    /// Adds what `other` reads; whether that read anything new.
    pub(crate) fn absorb(&mut self, other: &Readable) -> bool {
        let parameters = self.parameters.absorb(&other.parameters);
        let cells = self.cells.absorb(&other.cells);
        let before = self.handed.len();
        self.handed.extend(other.handed.iter().cloned());
        let writer = self.writer.absorb(&other.writer);
        parameters || cells || self.handed.len() > before || writer
    }

    pub fn is_empty(&self) -> bool {
        !self.reads_the_instance() && self.writer.is_empty()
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
