//! The pass that records in each member table what its constraints can read
//! ([`TableReads`]), run once every unit's references are typed. It runs
//! over the forms ([`crate::definition_forms`]) of the program's
//! definitions and of the standard library's they reach, as a monotone
//! fixpoint: each form's closures are rebuilt from the closures of all, the
//! sets only grow, and the pass stops when none grows, which a recursive
//! definition reaches too. What a form writes for the instances below it is
//! read through [`Forms::written`] alone, so what an argument another holds
//! in place of reads is in no closure, and a table is recorded once per
//! form of the instance it is of ([`crate::by_handed`], #13150).
//!
//! A reference is followed by its steps from its root: a member's closure
//! (its unit, its guards, a collection's count), and into a sub or a keyed
//! entry, what the rest of the steps read in the form it takes there, each
//! input read, a parameter or a path handed in, taken as what is given for
//! it. A path a definition is itself handed it gives on to the sub the path
//! passes through first, one hop shorter. An argument written in braces, by
//! name or by path, reads the sub's names bare and the writer's through
//! `self`. What a connector is given is not read. A unit that may make
//! instances (rule B, design 15.1) counts all it reads as read inside the
//! instance whose text it is: an argument is its writer's, so an instance it
//! makes never counts for the instance receiving it (Leo's ruling of
//! 2026-12-01); a parameter's default is its own definition's text, and runs
//! only when no argument replaces it, so it reads the parameter's cell and
//! never the argument that may give it. What a reference does not see into,
//! a forall block's element, a structural query, the instance itself, is
//! read whole. A reference a unit reads only as the subject of
//! `constrained` is no read: that predicate reads the guards of the
//! constraints that can read its subject, never the subject's value (the
//! node of reify-eval-instances' `constrained.rs`), so a constraint over
//! it does not make its subject constrained by itself. Nor are the guard
//! cells that node reads reads of the unit holding the predicate: D3's
//! "can read" follows a unit's own text, directly, through a `let` and
//! through an argument, and another constraint's guard is on none of those
//! paths. So `constraint constrained(x)` beside `constraint x >= 1mm where
//! g` does not make `g` constrained.
//!
//! That a connector is left out is a known gap, not a rule
//! (docs/prds/instances-on-the-core.md 5.5, "As built (#13150)").

use std::collections::{HashMap, HashSet};

use reify_core::{PathElement, PathKey, PathName, PathStep};

use crate::auto_anchors::Anchored;
use crate::by_handed::ByHanded;
use crate::definition_forms::{BelowKey, Form, FormKey, Forms, WrittenBelow};
use crate::definition_list::Definition;
use crate::forall_range::{CollectionRoot, ForallOver};
use crate::handed_paths::path_handed;
use crate::member_kind::MemberKind;
use crate::member_table::{CollectionMember, Member, MemberTable};
use crate::reference_table::{ReferenceRead, ReferenceRoot};
use crate::table_frame::Frame;
use crate::table_reads::{
    InputRead, ReadPlace, Readable, TableReads, UnlistedUnknown, WrittenReads,
};
use crate::table_walk::{
    Absorb, Holder, Settling, argument_units, braces_tables, each_braces_mut, named, own_units,
    placement_unit, settle, walk, written_instances,
};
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
        let forms = Forms::of(definitions, stdlib);
        let pass = Pass::settled(&forms);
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

/// What one definition's tables read, by the paths each table's instance is
/// handed: its own, then each braces table in [`braces_tables`]' order.
struct Recorded {
    own: ByHanded<TableReads>,
    braces: Vec<ByHanded<TableReads>>,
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

/// An instance a table writes, a single sub or a keyed entry.
#[derive(Debug, Clone, Copy)]
pub struct WrittenInstance<'t> {
    /// The member that writes it: one declaration of its sub, or its keyed
    /// collection.
    pub member: &'t Member,
    /// What is written for it can read.
    pub reads: &'t WrittenReads,
    /// The braces it is written with, where it is.
    pub braces: Option<&'t MemberTable>,
}

/// Each instance `table` writes, in the order of [`TableReads::written`] of
/// `reads`, one of the table's records, which is the order the table's
/// members write them in, into branches.
///
/// # Panics
///
/// Where `reads` lists a written instance per member another way, or pairs
/// one instance with another's place in the walk, which the pass that
/// records a table's reads never does.
pub fn written_with_braces<'t>(
    table: &'t MemberTable,
    reads: &'t TableReads,
) -> Vec<WrittenInstance<'t>> {
    let mut walked = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, _| {
        walked.extend(
            written_instances(member)
                .into_iter()
                .map(|written| (member, written.holder, written.braces)),
        );
    });
    let written = &reads.written;
    assert!(
        written.is_empty() || written.len() == walked.len(),
        "a table's reads list each instance it writes once: {} of {}",
        written.len(),
        walked.len()
    );
    written
        .iter()
        .zip(walked)
        .map(|(reads, (member, holder, braces))| {
            assert!(
                reads.sub == holder.sub && reads.key == holder.key,
                "a table's reads list the instances it writes in the order it writes them: \
                 `{}` is recorded where the table writes `{}`",
                instance_words(&reads.sub, reads.key.as_ref()),
                instance_words(&holder.sub, holder.key.as_ref()),
            );
            WrittenInstance {
                member,
                reads,
                braces,
            }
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

/// What one form's reads are built from, in its own terms.
#[derive(Default)]
struct Closures<'d> {
    /// What reading each named member reads.
    members: HashMap<PathName, Readable>,
    /// What the instance reads when an instance below reads one of its
    /// inputs, a parameter or a path handed into it: what it is given there.
    /// By the declaration that writes the instance, so that what one arm of
    /// a `where` gives a sub is not read about the instance another writes;
    /// its address stays while the forms are borrowed.
    given: HashMap<*const WrittenBelow<'d>, HashMap<ReadPlace, Readable>>,
    /// What a read the pass does not see into reads: every member, and
    /// everything given.
    everything: Readable,
    /// What anything inside an instance reads.
    inside: Readable,
}

impl<'d> Absorb for Closures<'d> {
    fn absorb(&mut self, fresh: Closures<'d>) -> bool {
        let mut grew = self.everything.absorb(&fresh.everything);
        grew |= self.inside.absorb(&fresh.inside);
        for (name, read) in fresh.members {
            grew |= self.members.entry(name).or_default().absorb(&read);
        }
        for (declaration, inputs) in fresh.given {
            let held = self.given.entry(declaration).or_default();
            for (input, read) in inputs {
                grew |= held.entry(input).or_default().absorb(&read);
            }
        }
        grew
    }
}

struct Pass<'f, 'd> {
    forms: &'f Forms<'d>,
    closures: HashMap<FormKey<'d>, Closures<'d>>,
    /// The closures of a form not yet visited.
    none: Closures<'d>,
}

impl<'f, 'd> Pass<'f, 'd> {
    /// The pass over each of `forms`, iterated until no closure grows.
    fn settled(forms: &'f Forms<'d>) -> Self {
        let order = forms.each();
        for form in &order {
            form.definition.units.debug_assert_reads_current();
        }
        let mut pass = Pass {
            forms,
            closures: HashMap::new(),
            none: Closures::default(),
        };
        settle(&mut pass, &order);
        pass
    }

    fn closures(&self, form: Form<'d>) -> &Closures<'d> {
        self.closures.get(&form.key()).unwrap_or(&self.none)
    }

    /// The instances `member`, of `form`'s table, writes, each a single sub
    /// or a keyed entry, with that holder and what is written for it that
    /// can decide something. A connector is left out: nothing here reads
    /// what one is given.
    fn written_by(
        &self,
        form: Form<'d>,
        member: &'d Member,
    ) -> impl Iterator<Item = (&'f Holder, &'f WrittenBelow<'d>)> + use<'f, 'd> {
        self.forms
            .written(form, member)
            .iter()
            .filter_map(|below| match &below.key {
                BelowKey::Written(holder) => Some((holder, below)),
                BelowKey::Connect(_) => None,
            })
    }
}

impl<'d> Settling for Pass<'_, 'd> {
    type Item = Form<'d>;
    type Closures = Closures<'d>;

    /// `form`'s closures, rebuilt from the closures of all. An argument
    /// another holds in place of is not among what it writes
    /// ([`Forms::written`]), so what such an argument reads is in none of
    /// them.
    fn closures_of_new(&self, form: Form<'d>) -> Closures<'d> {
        let definition = form.definition;
        let frame = Frame::own(form);
        let mut fresh = Closures::default();
        let mut counts: HashMap<PathName, Readable> = HashMap::new();
        walk(
            &definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                if let Some(CollectionMember::Count { collection }) = &member.collection {
                    let units = enclosing.iter().copied().chain(own_units(member));
                    let read = self.units_read(frame, units, None);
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
                    let units = enclosing.iter().copied().chain(own_units(member));
                    read.absorb(&self.units_read(frame, units, None));
                    if let Some(count) = counts.get(name) {
                        read.absorb(count);
                    }
                    fresh.members.entry(name.clone()).or_default().absorb(&read);
                }
                for (_, below) in self.written_by(form, member) {
                    let held = fresh.given.entry(below).or_default();
                    for InputRead { input, read } in self.inputs(form, below) {
                        held.entry(input).or_default().absorb(&read);
                    }
                }
            },
        );
        for read in fresh.members.values() {
            fresh.everything.absorb(read);
        }
        for read in fresh.given.values().flat_map(HashMap::values) {
            fresh.everything.absorb(read);
        }
        fresh.inside = self.table_read(frame, &definition.members, None).1;
        fresh
    }

    fn closure_mut(&mut self, form: Form<'d>) -> &mut Closures<'d> {
        self.closures.entry(form.key()).or_default()
    }
}

impl<'d> Pass<'_, 'd> {
    /// What a constraint of `table`, in `frame`, reads, each in the
    /// instance's numbering; and what anything inside an instance of it
    /// reads. With `lift`, `table` is the braces' of the written instance
    /// `lift`, and both are in the writer's terms.
    fn table_read(
        &self,
        frame: Frame<'d>,
        table: &'d MemberTable,
        lift: Option<&WrittenBelow<'d>>,
    ) -> (Vec<Readable>, Readable) {
        let mut constraints = Vec::new();
        let mut inside = Readable::default();
        walk(table, &mut Vec::new(), &mut |member, enclosing| {
            if member.kind.gives_verdict() {
                let read = self.constraint_read(frame, member, enclosing, lift);
                inside.absorb(&read);
                constraints.push(read);
            }
            for unit in own_units(member) {
                if frame.units.get(unit).may_make_instances() {
                    inside.absorb(&self.units_read(frame, [unit], lift));
                    if let Some(name) = member.name.as_ref().filter(|_| frame.writer.is_none()) {
                        inside.absorb(&Readable::of_cell(name));
                    }
                }
            }
            if let Some(unit) = placement_unit(member)
                && frame.units.get(unit).may_make_instances()
            {
                inside.absorb(&self.units_read(frame, [unit], lift));
            }
            if frame.writer.is_none() {
                self.below(frame.instance, member, &mut inside);
            }
        });
        (constraints, inside)
    }

    /// Adds to `inside` what is inside the instances `member`, a member of
    /// `form`'s table, declares, and what the instances its arguments may
    /// make read, which are `form`'s.
    fn below(&self, form: Form<'d>, member: &'d Member, inside: &mut Readable) {
        for (_, below) in self.written_by(form, member) {
            let Some(target) = below.target else {
                continue;
            };
            inside.absorb(&self.making_arguments(form, below));
            let inner = &self.closures(target).inside;
            inside.absorb(&self.lifted(form, below, inner));
            if let Some(table) = below.braces {
                let braces = Frame::braces(target, form, Some(table));
                inside.absorb(&self.table_read(braces, table, Some(below)).1);
            }
        }
        if let (Some(CollectionMember::List), Some(name), Some(target)) = (
            &member.collection,
            &member.name,
            self.forms.written_definition(&member.declared_type),
        ) && !self.closures(self.forms.plain(target)).inside.is_empty()
            && let Some(collection) = self.closures(form).members.get(name)
        {
            inside.absorb(collection);
        }
    }

    /// What the constraint `member`, written in `frame` under the guards
    /// `enclosing`, reads: its guards, its expression, an applied
    /// definition's arguments, and what a forall block ranges over. With
    /// `lift`, in the writer's terms.
    fn constraint_read(
        &self,
        frame: Frame<'d>,
        member: &Member,
        enclosing: &[UnitId],
        lift: Option<&WrittenBelow<'d>>,
    ) -> Readable {
        let arguments = member.arguments.iter().flat_map(argument_units);
        let units = enclosing
            .iter()
            .copied()
            .chain(own_units(member))
            .chain(arguments);
        let mut read = self.units_read(frame, units, lift);
        match &member.collection {
            Some(CollectionMember::Forall {
                over: Some(ForallOver::Values(unit)),
            }) => {
                read.absorb(&self.units_read(frame, [*unit], lift));
            }
            Some(CollectionMember::Forall {
                over: Some(ForallOver::Collection { root, steps }),
            }) => {
                let over = match root {
                    CollectionRoot::Instance => self.instance_read(frame, steps, true, lift),
                    CollectionRoot::Writer => self.writer_read(frame, steps, true, lift),
                };
                read.absorb(&over);
            }
            _ => {}
        }
        read
    }

    /// What `form` gives the instance `below`, once per input, in the order
    /// first written: what each argument that decides something reads, by
    /// name and then by path; then, for a single sub, each path `form`'s own
    /// instances are handed through it. Nothing where the pass does not know
    /// the instance's definition.
    fn inputs(&self, form: Form<'d>, below: &WrittenBelow<'d>) -> Vec<InputRead> {
        if below.target.is_none() {
            return Vec::new();
        }
        let mut inputs: Vec<InputRead> = Vec::new();
        let mut give = |input: ReadPlace, read: Readable| match inputs
            .iter_mut()
            .find(|given| given.input == input)
        {
            Some(given) => {
                given.read.absorb(&read);
            }
            None => inputs.push(InputRead { input, read }),
        };
        for (input, argument) in arguments(below) {
            give(input, self.argument_read(form, below, argument));
        }
        for path in self.forms.handed_of(form.definition) {
            if below.key == BelowKey::sub(path.first()) {
                give(ReadPlace::handed_on(path), Readable::of_handed(path));
            }
        }
        inputs
    }

    /// What `argument`, written by `form` for the instance `below`, reads,
    /// in `form`'s terms: a call-form argument's units stand in `form`'s own
    /// text, a braces one's, by name or by path, in the braces, and what
    /// those read of the instance's inputs is what `form` gives there.
    fn argument_read(
        &self,
        form: Form<'d>,
        below: &WrittenBelow<'d>,
        argument: &Argument,
    ) -> Readable {
        match (argument.written, below.target) {
            (ArgumentScope::Call, _) => {
                self.units_read(Frame::own(form), argument_units(argument), None)
            }
            (ArgumentScope::Braces, Some(target)) => {
                let braces = Frame::braces(target, form, below.braces);
                self.units_read(braces, argument_units(argument), Some(below))
            }
            (ArgumentScope::Braces, None) => Readable::default(),
        }
    }

    /// What those of the arguments `form` writes for the instance `below`
    /// that may make instances read, in `form`'s terms.
    fn making_arguments(&self, form: Form<'d>, below: &WrittenBelow<'d>) -> Readable {
        let mut read = Readable::default();
        for (_, argument) in arguments(below) {
            if argument_units(argument)
                .any(|unit| form.definition.units.get(unit).may_make_instances())
            {
                read.absorb(&self.argument_read(form, below, argument));
            }
        }
        read
    }

    /// `read`, a read of the instance `below` that `form` writes, in
    /// `form`'s terms: the sub or the entry itself, and, for each input read,
    /// a parameter or a path handed in, what `form` gives there.
    fn lifted(&self, form: Form<'d>, below: &WrittenBelow<'d>, read: &Readable) -> Readable {
        let closures = self.closures(form);
        let mut lifted = Readable::default();
        let given = closures.given.get(&std::ptr::from_ref(below));
        for (input, given) in given.into_iter().flatten() {
            if read.reads_given(input) {
                lifted.absorb(given);
            }
        }
        if read.reads_the_instance()
            && let Some(holder) = below.key.member()
        {
            match closures.members.get(holder) {
                Some(sub) => lifted.absorb(sub),
                None => lifted.absorb(&Readable::of_cell(holder)),
            };
        }
        lifted
    }

    /// What reading the steps `steps` of `frame`'s instance reads, in its
    /// terms; with `lift`, the frame is that of the braces of the written
    /// instance `lift`, and the read is in the writer's terms. `whole` as
    /// [`Self::classified`] takes it.
    fn instance_read(
        &self,
        frame: Frame<'d>,
        steps: &[PathStep],
        whole: bool,
        lift: Option<&WrittenBelow<'d>>,
    ) -> Readable {
        let read = self.classified(frame.instance, steps, whole);
        match (lift, frame.writer) {
            (Some(below), Some(writer)) => self.lifted(writer, below, &read),
            _ => read,
        }
    }

    /// What reading the steps `steps` of `frame`'s writer reads: with
    /// `lift`, in the writer's terms, any path handed into it included;
    /// otherwise as the names of the writer it reads.
    fn writer_read(
        &self,
        frame: Frame<'d>,
        steps: &[PathStep],
        whole: bool,
        lift: Option<&WrittenBelow<'d>>,
    ) -> Readable {
        let Some(writer) = frame.writer else {
            return Readable::default();
        };
        let read = self.classified(writer, steps, whole);
        match lift {
            Some(_) => read,
            None => Readable {
                writer: read.cells,
                ..Readable::default()
            },
        }
    }

    /// What the units `units`, standing in `frame`, read. With `lift`, they
    /// are of the braces of the written instance `lift`, and what they read
    /// is in the writer's terms.
    fn units_read(
        &self,
        frame: Frame<'d>,
        units: impl IntoIterator<Item = UnitId>,
        lift: Option<&WrittenBelow<'d>>,
    ) -> Readable {
        let mut read = Readable::default();
        let mut lets = HashSet::new();
        for unit in units {
            read.absorb(&self.unit_read(frame, unit, &mut lets, lift));
        }
        read
    }

    /// What the unit `unit`, standing in `frame`, reads. `lets` holds the
    /// braces `let`s already read, so a ring of them ends.
    fn unit_read(
        &self,
        frame: Frame<'d>,
        unit: UnitId,
        lets: &mut HashSet<PathName>,
        lift: Option<&WrittenBelow<'d>>,
    ) -> Readable {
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
                    read.absorb(&self.braces_let_read(frame, rest, lets, lift));
                }
                (_, ReferenceRoot::Instance, _) => {
                    read.absorb(&self.instance_read(frame, &reference.steps, whole, lift));
                }
                (_, ReferenceRoot::Writer, _) => {
                    read.absorb(&self.writer_read(frame, &reference.steps, whole, lift));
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
        lift: Option<&WrittenBelow<'d>>,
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
                read.absorb(&self.unit_read(frame, unit, lets, lift));
            }
        }
        read
    }

    /// What reading the steps `steps` of an instance of `form` reads, in its
    /// terms; `whole` reads a sub or a collection they reach whole.
    fn classified(&self, form: Form<'d>, steps: &[PathStep], whole: bool) -> Readable {
        let closures = self.closures(form);
        let (name, rest) = match steps.split_first() {
            Some((PathStep::Member(name) | PathStep::Count(name), rest)) => (name, rest),
            _ => return closures.everything.clone(),
        };
        let Some(read) = closures.members.get(name) else {
            return closures.everything.clone();
        };
        let mut read = read.clone();
        if let Some((PathStep::Member(_), _)) = steps.split_first() {
            for member in named(&form.definition.members, name) {
                read.absorb(&self.instances_read(form, member, rest, whole));
            }
        }
        read
    }

    /// What reading the steps `rest` into the instances the member `member`
    /// of `form` declares reads, in `form`'s terms: in each, what the steps
    /// read of the form it takes, and everything where they name nothing
    /// further or are read whole. The steps get shorter at each level, so
    /// this ends in a recursive definition too.
    fn instances_read(
        &self,
        form: Form<'d>,
        member: &'d Member,
        rest: &[PathStep],
        whole: bool,
    ) -> Readable {
        let (key, rest) = match rest.split_first() {
            Some((PathStep::Element(PathElement::Key(key)), rest)) if !whole => (Some(key), rest),
            Some((PathStep::Element(_), rest)) if !whole => (None, rest),
            _ => (None, rest),
        };
        let mut read = Readable::default();
        for (_, below) in self.written_by(form, member) {
            let Some(target) = below.target.filter(|_| below.key.read_by(key)) else {
                continue;
            };
            let inner = if whole || rest.is_empty() {
                self.closures(target).everything.clone()
            } else {
                self.classified(target, rest, false)
            };
            read.absorb(&self.lifted(form, below, &inner));
        }
        read
    }

    /// What each instance `form`'s table writes can read, in its terms: each
    /// input it is given, and each constraint of its braces.
    fn written(&self, form: Form<'d>) -> Vec<WrittenReads> {
        let mut found = Vec::new();
        walk(
            &form.definition.members,
            &mut Vec::new(),
            &mut |member, _| {
                for (holder, below) in self.written_by(form, member) {
                    let mut reads = WrittenReads {
                        sub: holder.sub.clone(),
                        key: holder.key.clone(),
                        inputs: self.inputs(form, below),
                        braces_constraints: Vec::new(),
                    };
                    if let (Some(target), Some(table)) = (below.target, below.braces) {
                        let braces = Frame::braces(target, form, Some(table));
                        reads.braces_constraints = self.table_read(braces, table, Some(below)).0;
                    }
                    found.push(reads);
                }
            },
        );
        found
    }

    /// What the units of `form`'s own text that may make instances read, in
    /// its terms, a verdict's units left out: its members', the arguments it
    /// writes, by name and by path, and the members of the braces it writes.
    fn making(&self, form: Form<'d>) -> Readable {
        let own = Frame::own(form);
        let mut making = Readable::default();
        walk(
            &form.definition.members,
            &mut Vec::new(),
            &mut |member, _| {
                if !member.kind.gives_verdict() {
                    making.absorb(&self.making_read(own, own_units(member), None));
                }
                making.absorb(&self.making_read(own, placement_unit(member), None));
                for (_, below) in self.written_by(form, member) {
                    let Some(target) = below.target else {
                        continue;
                    };
                    making.absorb(&self.making_arguments(form, below));
                    let Some(table) = below.braces else {
                        continue;
                    };
                    let braces = Frame::braces(target, form, Some(table));
                    walk(table, &mut Vec::new(), &mut |member, _| {
                        if !member.kind.gives_verdict() {
                            let lift = Some(below);
                            making.absorb(&self.making_read(braces, own_units(member), lift));
                        }
                    });
                }
            },
        );
        making
    }

    /// What those of `units`, standing in `frame`, that may make instances
    /// read; `lift` as [`Self::units_read`] takes it.
    fn making_read(
        &self,
        frame: Frame<'d>,
        units: impl IntoIterator<Item = UnitId>,
        lift: Option<&WrittenBelow<'d>>,
    ) -> Readable {
        let making = units
            .into_iter()
            .filter(|unit| frame.units.get(*unit).may_make_instances());
        self.units_read(frame, making, lift)
    }

    /// What `definition`'s tables read, in each form of the instance a table
    /// is of, and the unknowns each cannot list, which are of its text and
    /// so alike in each form; `anchored` is the units of its own table that
    /// anchor their constructor `auto`s.
    fn recorded(&self, definition: &'d Definition, anchored: &Anchored) -> Recorded {
        let units = &definition.units;
        let unlisted = unlisted_in_units(units, &definition.members, anchored, true);
        let own = self
            .forms
            .by_handed(definition, self.forms.of_definition(definition), |form| {
                let (constraints, inside) =
                    self.table_read(Frame::own(form), &definition.members, None);
                TableReads {
                    constraints,
                    written: self.written(form),
                    making: self.making(form),
                    inside,
                    unlisted: unlisted.clone(),
                }
            });
        let writer = self.forms.plain(definition);
        let braces = braces_tables(&definition.members)
            .into_iter()
            .map(|(member, written)| {
                let table = written
                    .braces
                    .expect("braces_tables lists only braces written");
                let taken = self.forms.taken_by(definition, member, &written);
                let Some(target) = taken.first().map(|form| form.definition) else {
                    return ByHanded::default();
                };
                let unlisted = unlisted_in_units(units, table, &Anchored::none(), false);
                self.forms.by_handed(target, taken, |form| {
                    let frame = Frame::braces(form, writer, Some(table));
                    let (constraints, inside) = self.table_read(frame, table, None);
                    TableReads {
                        constraints,
                        inside,
                        unlisted: unlisted.clone(),
                        ..TableReads::default()
                    }
                })
            })
            .collect();
        Recorded { own, braces }
    }
}

/// The arguments written for the instance `below` that decide something, by
/// name and then by path, each with the input it gives.
fn arguments<'b, 'd>(
    below: &'b WrittenBelow<'d>,
) -> impl Iterator<Item = (ReadPlace, &'d Argument)> + use<'b, 'd> {
    let by_name = below
        .arguments
        .iter()
        .map(|argument| (ReadPlace::Member(argument.parameter.clone()), *argument));
    let by_path = below
        .path_arguments
        .iter()
        .filter_map(|path| Some((ReadPlace::Handed(path_handed(path)?), &path.argument)));
    by_name.chain(by_path)
}

/// The unknowns the table `table`, whose units are among `units`, holds that
/// its instance's `problem` cannot list yet: those written as an applied constraint
/// definition's or an applied purpose's `auto` argument, a port's cells
/// written `auto`, or as a constructor's that has no anchor in `anchored`,
/// in the units of `table`'s members, its subs' placements, its
/// connectors' arguments and its ports' cells, and with `arguments` those
/// its subs' arguments, by name or by path, write. An `auto` written by path
/// is a source of the table at its site (leaf ψ₄ #12087), not unlisted.
fn unlisted_in_units(
    held: &Units,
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
                for path in written.path_arguments {
                    units.extend(argument_units(&path.argument));
                }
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
            let unlisted = anchored.unlisted(unit, held.get(unit));
            found.extend(
                unlisted
                    .into_iter()
                    .map(|parameter| UnlistedUnknown::ConstructorArgument { parameter }),
            );
        }
    });
    found
}

#[cfg(test)]
mod tests;
