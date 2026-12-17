//! The pass that records in each member table what its constraints can read
//! ([`TableReads`]), run once every unit's references are typed. It runs
//! over the program's definitions and the standard library's they reach, as
//! a monotone fixpoint: each definition's closures are rebuilt from the
//! closures of all, the sets only grow, and the pass stops when none grows,
//! which a recursive definition reaches too.
//!
//! A reference is read by its first step from its root: a member's closure
//! (its unit, its guards, a collection's count), and into a sub or a keyed
//! entry, what the arguments written for the parameters read there read. An
//! argument written in braces reads the sub's names bare and the writer's
//! through `self`. A unit that may make instances (rule B, design 15.1)
//! counts all it reads as read inside the instance whose text it is: an
//! argument is its writer's, so an instance it makes never counts for the
//! instance receiving it (Leo's ruling of 2026-12-01); a parameter's default
//! is its own definition's text, and runs only when no argument replaces it,
//! so it reads the parameter's cell and never the argument that may give it.
//! What a reference does not see into, a forall block's element, a
//! structural query, the instance itself, is read whole. A reference a unit
//! reads only as the subject of `constrained` is no read: that predicate
//! reads the guards of the constraints that can read its subject, never the
//! subject's value (the node of reify-eval-instances' `constrained.rs`), so
//! a constraint over it does not make its subject constrained by itself.
//! Nor are the guard cells that node reads reads of the unit holding the
//! predicate: D3's "can read" follows a unit's own text, directly, through
//! a `let` and through an argument, and another constraint's guard is on
//! none of those paths. So `constraint constrained(x)` beside
//! `constraint x >= 1mm where g` does not make `g` constrained.

use std::collections::{HashMap, HashSet};

use reify_core::{DefinitionName, PathElement, PathKey, PathName, PathStep};

use crate::auto_anchors::Anchored;
use crate::definition_list::Definition;
use crate::forall_range::{CollectionRoot, ForallOver};
use crate::member_kind::MemberKind;
use crate::member_table::{CollectionMember, DeclaredType, Member, MemberTable};
use crate::reference_table::{ReferenceRead, ReferenceRoot};
use crate::sub_placement::At;
use crate::table_reads::{ArgumentRead, Readable, TableReads, UnlistedUnknown, WrittenReads};
use crate::unit::{Argument, ArgumentScope, Units};
use crate::unit_id::UnitId;

/// Records what the tables of `definitions` can read, braces tables
/// included, given the units of each own table that anchor their
/// constructor `auto`s, `anchored`, in order; the steps of their references
/// may reach `stdlib`'s.
pub(crate) fn record(definitions: &mut [Definition], anchored: &[Anchored], stdlib: &[Definition]) {
    assert_eq!(
        definitions.len(),
        anchored.len(),
        "one anchored set per definition"
    );
    let recorded: Vec<Recorded> = {
        let pass = Pass::settled(definitions, stdlib);
        definitions
            .iter()
            .zip(anchored)
            .map(|(definition, anchored)| pass.recorded(definition, anchored))
            .collect()
    };
    for (definition, recorded) in definitions.iter_mut().zip(recorded) {
        recorded.apply(&mut definition.members);
    }
}

/// What one definition's tables read: its own, then each braces table in
/// [`braces_tables`]' order.
struct Recorded {
    own: TableReads,
    braces: Vec<TableReads>,
}

impl Recorded {
    fn apply(self, table: &mut MemberTable) {
        table.set_reads(self.own);
        let mut braces = self.braces.into_iter();
        each_braces_mut(table, &mut |held| {
            let reads = braces
                .next()
                .expect("one recorded reads per braces table, in walk order");
            held.set_reads(reads);
        });
    }
}

/// Each instance `table` writes, a single sub or a keyed entry, in the order
/// of its [`TableReads::written`]: what it can read, and the braces it is
/// written with, where it is.
///
/// # Panics
///
/// Where `table`'s reads list a written instance per member another way, or
/// pair one instance with another's place in the walk, which the pass that
/// records them never does.
pub fn written_with_braces(table: &MemberTable) -> Vec<(&WrittenReads, Option<&MemberTable>)> {
    let mut walked = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, _| {
        walked.extend(
            written_instances(member)
                .into_iter()
                .map(|written| (written.holder, written.braces)),
        );
    });
    let written = &table.reads().written;
    assert!(
        written.is_empty() || written.len() == walked.len(),
        "a table's reads list each instance it writes once: {} of {}",
        written.len(),
        walked.len()
    );
    written
        .iter()
        .zip(walked)
        .map(|(recorded, (holder, braces))| {
            assert!(
                recorded.sub == holder.sub && recorded.key == holder.key,
                "a table's reads list the instances it writes in the order it writes them: \
                 `{}` is recorded where the table writes `{}`",
                instance_words(&recorded.sub, recorded.key.as_ref()),
                instance_words(&holder.sub, holder.key.as_ref()),
            );
            (recorded, braces)
        })
        .collect()
}

/// An instance as written: its sub, or its keyed collection and its key.
fn instance_words(sub: &PathName, key: Option<&PathKey>) -> String {
    match key {
        Some(key) => format!("{}[\"{}\"]", sub.as_str(), key.as_str()),
        None => sub.as_str().to_string(),
    }
}

/// Where an instance's sub, or one entry of its keyed collection, is
/// declared: the instance's arguments for it are keyed by this.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Holder {
    sub: PathName,
    key: Option<PathKey>,
}

/// What one definition's reads are built from, in its own terms.
#[derive(Debug, Clone, Default)]
struct Closures {
    /// What reading each named member reads.
    members: HashMap<PathName, Readable>,
    /// What the instance reads when the instance at a holder reads one of
    /// its parameters: the arguments written for it.
    given: HashMap<Holder, HashMap<PathName, Readable>>,
    /// What a read the pass does not see into reads: every member and
    /// argument.
    everything: Readable,
    /// What anything inside an instance reads.
    inside: Readable,
}

impl Closures {
    /// Adds `fresh`; whether anything grew.
    fn absorb(&mut self, fresh: Closures) -> bool {
        let mut grew = self.everything.absorb(&fresh.everything);
        grew |= self.inside.absorb(&fresh.inside);
        for (name, read) in fresh.members {
            grew |= self.members.entry(name).or_default().absorb(&read);
        }
        for (holder, parameters) in fresh.given {
            let held = self.given.entry(holder).or_default();
            for (parameter, read) in parameters {
                grew |= held.entry(parameter).or_default().absorb(&read);
            }
        }
        grew
    }
}

/// Where a table's units stand: the instance their bare names read, the
/// writer `self` reads in braces, and the braces whose `let`s they read.
#[derive(Clone, Copy)]
struct Frame<'d> {
    instance: &'d Definition,
    writer: Option<&'d Definition>,
    /// Where the table's units are: its definition's, or the writer's.
    units: &'d Units,
    braces: Option<&'d MemberTable>,
}

impl<'d> Frame<'d> {
    fn own(definition: &'d Definition) -> Self {
        Self {
            instance: definition,
            writer: None,
            units: &definition.units,
            braces: None,
        }
    }

    /// The frame of the braces `braces`, about an instance of `instance`,
    /// that `writer` writes.
    fn braces(
        instance: &'d Definition,
        writer: &'d Definition,
        braces: Option<&'d MemberTable>,
    ) -> Self {
        Self {
            instance,
            writer: Some(writer),
            units: &writer.units,
            braces,
        }
    }
}

/// An instance a member writes: a single sub, or one keyed entry.
struct Written<'d> {
    holder: Holder,
    target: &'d DeclaredType,
    arguments: &'d [Argument],
    braces: Option<&'d MemberTable>,
}

/// The instances `member` writes.
fn written_instances(member: &Member) -> Vec<Written<'_>> {
    let Some(sub) = &member.name else {
        return Vec::new();
    };
    match (member.kind, &member.collection) {
        (MemberKind::Sub, _) => vec![Written {
            holder: Holder {
                sub: sub.clone(),
                key: None,
            },
            target: &member.declared_type,
            arguments: &member.arguments,
            braces: member.braces.as_ref(),
        }],
        (_, Some(CollectionMember::Keyed(entries))) => entries
            .iter()
            .map(|entry| Written {
                holder: Holder {
                    sub: sub.clone(),
                    key: Some(entry.key.clone()),
                },
                target: &member.declared_type,
                arguments: &entry.arguments,
                braces: entry.braces.as_ref(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The braces tables held in `table`, in the order [`each_braces_mut`]
/// visits them: each member's own, then its keyed entries', then its
/// branches'.
fn braces_tables(table: &MemberTable) -> Vec<(&Member, Written<'_>)> {
    let mut found = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, _| {
        for written in written_instances(member) {
            if written.braces.is_some() {
                found.push((member, written));
            }
        }
    });
    found
}

fn each_braces_mut(table: &mut MemberTable, visit: &mut impl FnMut(&mut MemberTable)) {
    for member in table.iter_mut() {
        if member.kind == MemberKind::Sub
            && member.name.is_some()
            && let Some(braces) = &mut member.braces
        {
            visit(braces);
        }
        if member.name.is_some()
            && let Some(CollectionMember::Keyed(entries)) = &mut member.collection
        {
            for braces in entries.iter_mut().filter_map(|entry| entry.braces.as_mut()) {
                visit(braces);
            }
        }
        for branch in &mut member.branches {
            each_braces_mut(branch, visit);
        }
    }
}

/// Visits each member of `table` in table order, into branches, with the
/// guard units of the groups enclosing it.
fn walk<'t>(
    table: &'t MemberTable,
    enclosing: &mut Vec<UnitId>,
    visit: &mut impl FnMut(&'t Member, &[UnitId]),
) {
    for member in table {
        visit(member, enclosing);
        let pushed = member.guard.and_then(|guard| guard.unit);
        enclosing.extend(pushed);
        for branch in &member.branches {
            walk(branch, enclosing, visit);
        }
        if pushed.is_some() {
            enclosing.pop();
        }
    }
}

/// The units of `member`'s own text: its guard's and its expression's.
fn own_units(member: &Member) -> impl Iterator<Item = UnitId> {
    member
        .guard
        .and_then(|guard| guard.unit)
        .into_iter()
        .chain(member.unit)
}

/// The unit of a single sub's placement, where it has one. It is no part of
/// what reading the sub reads: the placement is a cell of the declarer, not
/// of the sub's instance.
fn placement_unit(member: &Member) -> Option<UnitId> {
    match &member.at {
        Some(At::Pose(unit)) => *unit,
        Some(At::Auto(_)) | None => None,
    }
}

/// The units of `argument`: its guard's and its expression's.
fn argument_units(argument: &Argument) -> impl Iterator<Item = UnitId> {
    argument
        .guard
        .and_then(|guard| guard.unit)
        .into_iter()
        .chain(argument.unit)
}

/// The parameters of `definition`'s instances.
fn parameters(definition: &Definition) -> Vec<PathName> {
    let mut found = Vec::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if member.parameter
            && let Some(name) = &member.name
        {
            found.push(name.clone());
        }
    });
    found
}

/// The members of `table` named `name`, its branches' included.
fn named<'t>(table: &'t MemberTable, name: &PathName) -> Vec<&'t Member> {
    let mut found = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, _| {
        if member.name.as_ref() == Some(name) {
            found.push(member);
        }
    });
    found
}

struct Pass<'d> {
    definitions: HashMap<&'d DefinitionName, &'d Definition>,
    closures: HashMap<&'d DefinitionName, Closures>,
    /// The closures of a definition not yet visited.
    none: Closures,
}

impl<'d> Pass<'d> {
    /// The pass over `program` and the definitions of `stdlib` it reaches,
    /// iterated until no closure grows.
    fn settled(program: &'d [Definition], stdlib: &'d [Definition]) -> Self {
        let definitions: HashMap<&DefinitionName, &Definition> = program
            .iter()
            .chain(stdlib)
            .map(|definition| (&definition.name, definition))
            .collect();
        let order = reachable(program, &definitions);
        for definition in &order {
            definition.units.debug_assert_reads_current();
        }
        let mut pass = Pass {
            definitions,
            closures: HashMap::new(),
            none: Closures::default(),
        };
        loop {
            let mut grew = false;
            for definition in &order {
                let fresh = pass.closures_of_new(definition);
                grew |= pass
                    .closures
                    .entry(&definition.name)
                    .or_default()
                    .absorb(fresh);
            }
            if !grew {
                return pass;
            }
        }
    }

    fn closures(&self, definition: &DefinitionName) -> &Closures {
        self.closures.get(definition).unwrap_or(&self.none)
    }

    /// The definition `declared` names, when the program lists it.
    fn target(&self, declared: &DeclaredType) -> Option<&'d Definition> {
        match declared {
            DeclaredType::Definition(name) => self.definitions.get(name).copied(),
            _ => None,
        }
    }

    /// `definition`'s closures, rebuilt from the closures of all.
    fn closures_of_new(&self, definition: &'d Definition) -> Closures {
        let frame = Frame::own(definition);
        let mut fresh = Closures::default();
        let mut counts: HashMap<PathName, Readable> = HashMap::new();
        walk(
            &definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                if let Some(CollectionMember::Count { collection }) = &member.collection {
                    let read =
                        self.units_read(frame, enclosing.iter().copied().chain(own_units(member)));
                    counts.entry(collection.clone()).or_default().absorb(&read);
                }
            },
        );
        walk(
            &definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                if let Some(name) = &member.name {
                    let mut read = if member.parameter {
                        Readable::of_parameter(name)
                    } else {
                        Readable::of_cell(name)
                    };
                    read.absorb(
                        &self.units_read(frame, enclosing.iter().copied().chain(own_units(member))),
                    );
                    if let Some(count) = counts.get(name) {
                        read.absorb(count);
                    }
                    fresh.members.entry(name.clone()).or_default().absorb(&read);
                }
                for written in written_instances(member) {
                    let Some(target) = self.target(written.target) else {
                        continue;
                    };
                    let braces = Frame::braces(target, definition, written.braces);
                    let given = fresh.given.entry(written.holder.clone()).or_default();
                    for argument in written.arguments {
                        let read = self.argument_read(frame, braces, &written.holder, argument);
                        given
                            .entry(argument.parameter.clone())
                            .or_default()
                            .absorb(&read);
                    }
                }
            },
        );
        for read in fresh.members.values() {
            fresh.everything.absorb(read);
        }
        for (holder, given) in &fresh.given {
            if let Some(sub) = fresh.members.get(&holder.sub) {
                fresh.everything.absorb(sub);
            }
            for read in given.values() {
                fresh.everything.absorb(read);
            }
        }
        fresh.inside = self.table_read(frame, &definition.members).1;
        fresh
    }

    /// What a constraint of `table`, in `frame`, reads, each in the
    /// instance's numbering; and what anything inside an instance of it
    /// reads.
    fn table_read(&self, frame: Frame<'d>, table: &'d MemberTable) -> (Vec<Readable>, Readable) {
        let mut constraints = Vec::new();
        let mut inside = Readable::default();
        walk(table, &mut Vec::new(), &mut |member, enclosing| {
            if member.kind.gives_verdict() {
                let read = self.constraint_read(frame, member, enclosing);
                inside.absorb(&read);
                constraints.push(read);
            }
            for unit in own_units(member) {
                if frame.units.get(unit).may_make_instances() {
                    inside.absorb(&self.units_read(frame, [unit]));
                    if let Some(name) = member.name.as_ref().filter(|_| frame.writer.is_none()) {
                        inside.absorb(&Readable::of_cell(name));
                    }
                }
            }
            if let Some(unit) = placement_unit(member)
                && frame.units.get(unit).may_make_instances()
            {
                inside.absorb(&self.units_read(frame, [unit]));
            }
            if frame.writer.is_none() {
                self.below(frame.instance, member, &mut inside);
            }
        });
        (constraints, inside)
    }

    /// Adds to `inside` what is inside the instances `member`, a member of
    /// `definition`, declares, and what the instances its arguments may make
    /// read, which are `definition`'s.
    fn below(&self, definition: &'d Definition, member: &'d Member, inside: &mut Readable) {
        let frame = Frame::own(definition);
        for written in written_instances(member) {
            let Some(target) = self.target(written.target) else {
                continue;
            };
            let braces = Frame::braces(target, definition, written.braces);
            for argument in written.arguments {
                let makes = argument_units(argument)
                    .any(|unit| definition.units.get(unit).may_make_instances());
                if makes {
                    inside.absorb(&self.argument_read(frame, braces, &written.holder, argument));
                }
            }
            let below = &self.closures(&target.name).inside;
            inside.absorb(&self.lifted(definition, &written.holder, below));
            if let Some(table) = written.braces {
                let (_, braces_inside) = self.table_read(braces, table);
                inside.absorb(&self.lifted(definition, &written.holder, &braces_inside));
            }
        }
        if let (Some(CollectionMember::List), Some(name), Some(target)) = (
            &member.collection,
            &member.name,
            self.target(&member.declared_type),
        ) && !self.closures(&target.name).inside.is_empty()
            && let Some(collection) = self.closures(&definition.name).members.get(name)
        {
            inside.absorb(collection);
        }
    }

    /// What the constraint `member`, written in `frame` under the guards
    /// `enclosing`, reads: its guards, its expression, an applied
    /// definition's arguments, and what a forall block ranges over.
    fn constraint_read(&self, frame: Frame<'d>, member: &Member, enclosing: &[UnitId]) -> Readable {
        let arguments = member.arguments.iter().flat_map(argument_units);
        let mut read = self.units_read(
            frame,
            enclosing
                .iter()
                .copied()
                .chain(own_units(member))
                .chain(arguments),
        );
        match &member.collection {
            Some(CollectionMember::Forall {
                over: Some(ForallOver::Values(unit)),
            }) => {
                read.absorb(&self.units_read(frame, [*unit]));
            }
            Some(CollectionMember::Forall {
                over: Some(ForallOver::Collection { root, steps }),
            }) => match (root, frame.writer) {
                (CollectionRoot::Instance, _) => {
                    read.absorb(&self.classified(frame.instance, steps, true));
                }
                (CollectionRoot::Writer, Some(writer)) => {
                    let names = self.classified(writer, steps, true).cells;
                    read.writer.absorb(&names);
                }
                (CollectionRoot::Writer, None) => {}
            },
            _ => {}
        }
        read
    }

    /// What `argument`, written by `definition` for the instance at
    /// `holder`, reads, in `definition`'s terms: a call-form argument's units
    /// stand in `own`, a braces one's in `braces`, and what those read of the
    /// sub's parameters is what `definition` writes for them.
    fn argument_read(
        &self,
        own: Frame<'d>,
        braces: Frame<'d>,
        holder: &Holder,
        argument: &Argument,
    ) -> Readable {
        match argument.written {
            ArgumentScope::Call => self.units_read(own, argument_units(argument)),
            ArgumentScope::Braces => {
                let read = self.units_read(braces, argument_units(argument));
                self.lifted(own.instance, holder, &read)
            }
        }
    }

    /// `read`, a read of the instance at `holder` of `definition`'s and of
    /// `definition` as its writer, in `definition`'s terms: the writer names
    /// are its own, and each parameter read is what it writes for it.
    fn lifted(&self, definition: &Definition, holder: &Holder, read: &Readable) -> Readable {
        let closures = self.closures(&definition.name);
        let mut lifted = Readable::default();
        for name in &read.writer {
            match closures.members.get(name) {
                Some(member) => lifted.absorb(member),
                None => lifted.absorb(&Readable::of_cell(name)),
            };
        }
        if let Some(given) = closures.given.get(holder) {
            for parameter in &read.parameters {
                if let Some(argument) = given.get(parameter) {
                    lifted.absorb(argument);
                }
            }
        }
        if !read.parameters.is_empty() || !read.cells.is_empty() {
            match closures.members.get(&holder.sub) {
                Some(sub) => lifted.absorb(sub),
                None => lifted.absorb(&Readable::of_cell(&holder.sub)),
            };
        }
        lifted
    }

    /// What the units `units`, standing in `frame`, read.
    fn units_read(&self, frame: Frame<'d>, units: impl IntoIterator<Item = UnitId>) -> Readable {
        let mut read = Readable::default();
        let mut lets = HashSet::new();
        for unit in units {
            read.absorb(&self.unit_read(frame, unit, &mut lets));
        }
        read
    }

    /// What the unit `unit`, standing in `frame`, reads. `lets` holds the
    /// braces `let`s already read, so a ring of them ends.
    fn unit_read(&self, frame: Frame<'d>, unit: UnitId, lets: &mut HashSet<PathName>) -> Readable {
        let unit = frame.units.get(unit);
        let unseen = unit
            .references
            .iter()
            .any(|reference| reference.root == ReferenceRoot::Element);
        let mut read = Readable::default();
        for reference in unit
            .references
            .iter()
            .filter(|reference| unit.reads(&reference.id))
        {
            let whole = unseen || matches!(reference.read, ReferenceRead::Query(_));
            match (
                &reference.read,
                &reference.root,
                reference.steps.split_first(),
            ) {
                (ReferenceRead::ArgumentUnknown { .. }, _, _) => {}
                (_, ReferenceRoot::Instance, Some((PathStep::Braces, rest))) => {
                    read.absorb(&self.braces_let_read(frame, rest, lets));
                }
                (_, ReferenceRoot::Instance, _) => {
                    read.absorb(&self.classified(frame.instance, &reference.steps, whole));
                }
                (_, ReferenceRoot::Writer, _) => {
                    if let Some(writer) = frame.writer {
                        let names = self.classified(writer, &reference.steps, whole).cells;
                        read.writer.absorb(&names);
                    }
                }
                // A purpose's read of its subject is no read of the table
                // it is written in, and bears on no owner (PRD 5.6 item 10).
                (_, ReferenceRoot::Element | ReferenceRoot::Subject(_), _) => {}
            }
        }
        read
    }

    /// What reading the `let` the steps `steps` name, of the braces of
    /// `frame`, reads.
    fn braces_let_read(
        &self,
        frame: Frame<'d>,
        steps: &[PathStep],
        lets: &mut HashSet<PathName>,
    ) -> Readable {
        let (Some(PathStep::Member(name)), Some(braces)) = (steps.first(), frame.braces) else {
            return Readable::default();
        };
        if !lets.insert(name.clone()) {
            return Readable::default();
        }
        let mut read = Readable::default();
        for member in named(braces, name) {
            for unit in own_units(member) {
                read.absorb(&self.unit_read(frame, unit, lets));
            }
        }
        read
    }

    /// What reading the steps `steps` of an instance of `definition` reads,
    /// in its terms; `whole` reads a sub or a collection they reach whole.
    fn classified(&self, definition: &Definition, steps: &[PathStep], whole: bool) -> Readable {
        let closures = self.closures(&definition.name);
        let (name, rest) = match steps.split_first() {
            Some((PathStep::Member(name) | PathStep::Count(name), rest)) => (name, rest),
            _ => return closures.everything.clone(),
        };
        let Some(read) = closures.members.get(name) else {
            return closures.everything.clone();
        };
        let mut read = read.clone();
        if let Some((PathStep::Member(_), _)) = steps.split_first() {
            for member in named(&definition.members, name) {
                read.absorb(&self.instances_read(definition, member, rest, whole));
            }
        }
        read
    }

    /// What reading the steps `rest` into the instances the member `member`
    /// of `definition` declares reads, in `definition`'s terms.
    fn instances_read(
        &self,
        definition: &Definition,
        member: &Member,
        rest: &[PathStep],
        whole: bool,
    ) -> Readable {
        let Some(target) = self.target(&member.declared_type) else {
            return Readable::default();
        };
        let (key, rest) = match rest.split_first() {
            Some((PathStep::Element(PathElement::Key(key)), rest)) if !whole => (Some(key), rest),
            Some((PathStep::Element(_), rest)) if !whole => (None, rest),
            _ => (None, rest),
        };
        let parameters = match rest.first() {
            Some(PathStep::Member(name)) if !whole => self
                .closures(&target.name)
                .members
                .get(name)
                .map(|read| read.parameters.iter().cloned().collect())
                .unwrap_or_else(|| parameters(target)),
            _ => parameters(target),
        };
        let mut read = Readable::default();
        for written in written_instances(member) {
            if key.is_some() && written.holder.key.as_ref() != key {
                continue;
            }
            let mut parameter_read = Readable::default();
            for parameter in &parameters {
                parameter_read.parameters.insert(parameter);
            }
            read.absorb(&self.lifted(definition, &written.holder, &parameter_read));
        }
        read
    }

    /// What each instance `definition`'s table writes can read, in its
    /// terms: each argument, and each constraint of its braces lifted out of
    /// them.
    fn written(&self, definition: &'d Definition) -> Vec<WrittenReads> {
        let own = Frame::own(definition);
        let mut found = Vec::new();
        walk(&definition.members, &mut Vec::new(), &mut |member, _| {
            for written in written_instances(member) {
                let mut reads = WrittenReads {
                    sub: written.holder.sub.clone(),
                    key: written.holder.key.clone(),
                    arguments: Vec::new(),
                    braces_constraints: Vec::new(),
                };
                if let Some(target) = self.target(written.target) {
                    let braces = Frame::braces(target, definition, written.braces);
                    reads.arguments = written
                        .arguments
                        .iter()
                        .map(|argument| ArgumentRead {
                            parameter: argument.parameter.clone(),
                            read: self.argument_read(own, braces, &written.holder, argument),
                        })
                        .collect();
                    if let Some(table) = written.braces {
                        reads.braces_constraints = self
                            .table_read(braces, table)
                            .0
                            .iter()
                            .map(|read| self.lifted(definition, &written.holder, read))
                            .collect();
                    }
                }
                found.push(reads);
            }
        });
        found
    }

    /// What the units of `definition`'s own text that may make instances
    /// read, in its terms, a verdict's units left out: its members', the
    /// arguments it writes, and the members of the braces it writes.
    fn making(&self, definition: &'d Definition) -> Readable {
        let own = Frame::own(definition);
        let mut making = Readable::default();
        walk(&definition.members, &mut Vec::new(), &mut |member, _| {
            if !member.kind.gives_verdict() {
                making.absorb(&self.making_read(own, own_units(member)));
            }
            making.absorb(&self.making_read(own, placement_unit(member)));
            for written in written_instances(member) {
                let Some(target) = self.target(written.target) else {
                    continue;
                };
                let braces = Frame::braces(target, definition, written.braces);
                for argument in written.arguments {
                    if argument_units(argument)
                        .any(|unit| definition.units.get(unit).may_make_instances())
                    {
                        making.absorb(&self.argument_read(own, braces, &written.holder, argument));
                    }
                }
                let Some(table) = written.braces else {
                    continue;
                };
                walk(table, &mut Vec::new(), &mut |member, _| {
                    if !member.kind.gives_verdict() {
                        let read = self.making_read(braces, own_units(member));
                        making.absorb(&self.lifted(definition, &written.holder, &read));
                    }
                });
            }
        });
        making
    }

    /// What those of `units`, standing in `frame`, that may make instances
    /// read.
    fn making_read(&self, frame: Frame<'d>, units: impl IntoIterator<Item = UnitId>) -> Readable {
        let making = units
            .into_iter()
            .filter(|unit| frame.units.get(*unit).may_make_instances());
        self.units_read(frame, making)
    }

    /// What `definition`'s tables read, and the unknowns each cannot list;
    /// `anchored` is the units of its own table that anchor their
    /// constructor `auto`s.
    fn recorded(&self, definition: &'d Definition, anchored: &Anchored) -> Recorded {
        let frame = Frame::own(definition);
        let (constraints, inside) = self.table_read(frame, &definition.members);
        let own = TableReads {
            constraints,
            written: self.written(definition).into(),
            making: Box::new(self.making(definition)),
            inside,
            unlisted: unlisted_in_units(frame, &definition.members, anchored, true),
        };
        let braces = braces_tables(&definition.members)
            .into_iter()
            .map(|(_, written)| {
                let table = written
                    .braces
                    .expect("braces_tables lists only braces written");
                let mut reads = TableReads::default();
                if let Some(target) = self.target(written.target) {
                    let braces = Frame::braces(target, definition, Some(table));
                    let (constraints, inside) = self.table_read(braces, table);
                    reads.constraints = constraints;
                    reads.inside = inside;
                    reads.unlisted.extend(unlisted_in_units(
                        braces,
                        table,
                        &Anchored::none(),
                        false,
                    ));
                }
                reads
            })
            .collect();
        Recorded { own, braces }
    }
}

/// The unknowns the table `table` of `frame`'s instance holds that its
/// `problem` cannot list yet: those written as an applied constraint
/// definition's or an applied purpose's `auto` argument, a port's cells
/// written `auto`, or as a constructor's that has no anchor in `anchored`,
/// in the units of `table`'s members, its subs' placements, its
/// connectors' arguments and its ports' cells, and with `arguments` those
/// its subs' arguments write.
fn unlisted_in_units(
    frame: Frame<'_>,
    table: &MemberTable,
    anchored: &Anchored,
    arguments: bool,
) -> Vec<UnlistedUnknown> {
    let mut found = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, _| {
        let mut units: Vec<UnitId> = own_units(member).chain(placement_unit(member)).collect();
        if member.kind == MemberKind::AppliedConstraintDefinition {
            for argument in &member.arguments {
                if argument.unknown {
                    found.push(UnlistedUnknown::AppliedConstraintArgument {
                        parameter: argument.parameter.clone(),
                    });
                }
                units.extend(argument_units(argument));
            }
        }
        if member.kind == MemberKind::AppliedPurpose {
            found.extend(
                member
                    .arguments
                    .iter()
                    .filter(|argument| argument.unknown)
                    .map(|argument| UnlistedUnknown::PurposeArgument {
                        parameter: argument.parameter.clone(),
                    }),
            );
        }
        if arguments {
            for written in written_instances(member) {
                units.extend(written.arguments.iter().flat_map(argument_units));
            }
        }
        if let Some(connector) = member.connector() {
            units.extend(connector.arguments.iter().flat_map(argument_units));
        }
        if let (Some(body), Some(port)) = (&member.port, &member.name) {
            walk(&body.cells, &mut Vec::new(), &mut |cell, _| {
                if cell.unknown
                    && let Some(name) = &cell.name
                {
                    found.push(UnlistedUnknown::PortCell {
                        port: port.clone(),
                        cell: name.clone(),
                    });
                }
                units.extend(own_units(cell));
            });
        }
        for unit in units {
            let unlisted = anchored.unlisted(unit, frame.units.get(unit));
            found.extend(
                unlisted
                    .into_iter()
                    .map(|parameter| UnlistedUnknown::ConstructorArgument { parameter }),
            );
        }
    });
    found
}

/// The definitions of `definitions` that `program`'s reach through their
/// subs and collections, `program`'s first, each once.
fn reachable<'d>(
    program: &'d [Definition],
    definitions: &HashMap<&'d DefinitionName, &'d Definition>,
) -> Vec<&'d Definition> {
    let mut order: Vec<&Definition> = program.iter().collect();
    let mut seen: HashSet<&DefinitionName> = order.iter().map(|d| &d.name).collect();
    let mut next = 0;
    while let Some(definition) = order.get(next).copied() {
        next += 1;
        walk(&definition.members, &mut Vec::new(), &mut |member, _| {
            let connector = member.connector().map(|connector| &connector.definition);
            let declared = match &member.declared_type {
                DeclaredType::Definition(target) => Some(target),
                _ => None,
            };
            for target in declared.into_iter().chain(connector) {
                if let Some(found) = definitions.get(target)
                    && seen.insert(&found.name)
                {
                    order.push(found);
                }
            }
        });
    }
    order
}

#[cfg(test)]
mod tests;
