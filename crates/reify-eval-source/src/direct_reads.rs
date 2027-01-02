//! The unknowns one line of a definition, an objective or a constraint,
//! reads directly, and which instance decides each
//! (docs/prds/solve-on-the-core.md 5.7; docs/solve-specification.md 1,
//! "Reads directly"; leaf ψ₅, #12089). The reports name these, so each must
//! be certain.
//!
//! It is a walk from the line, on demand: into the subs and the values the
//! line reads through, through `let`s and parameters, and for a parameter
//! into the argument that holds for it ([`crate::argument_holding`]),
//! written at whatever level. It stops at an unknown: what the solve that
//! decides it reads is not read directly. Where the source does not settle
//! what is read, the walk says so ([`Reads::followed`]) and goes on with the
//! rest. The affect pass's closures answer another question, what can affect
//! a line by any route, and count more than is read.
//!
//! Not followed: a structural query other than `cost(…)` over one, a read of
//! a presence, a forall block's element, a purpose's subject, a port, an
//! instance or a collection read whole, a sub declared more than once, a
//! value a branch or a function value chooses, a parameter several guarded
//! arguments are written for, an argument under a guard over a default
//! written `auto`, a unit the compile could not finish, and a definition
//! inside itself.
//!
//! A geometry value read through a sub written with `at`, or handed to one,
//! is placed by its pose (geometry-on-the-core 5.5, Q5 and Q22), so the pose
//! is read too. So it is where the sub's braces read one of its writer's:
//! that one and the sub's own stand in two frames, the pose between them. A
//! pose that reads an unknown, or is one (`at auto`), is not followed: the
//! affect pass has no placement, so nothing would say that the line can
//! choose it. One that reads parameters alone gives those
//! ([`Reads::placed_by`]).

use std::collections::{HashMap, HashSet};

use reify_core::{DefinitionName, PathElement, PathKey, PathName, PathStep, Type, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind};

use crate::argument_holding::{Holding, holding, own_by_name, own_by_path};
use crate::constructor_sites::definition_text;
use crate::definition_list::Definition;
use crate::forall_range::{CollectionRoot, ForallOver};
use crate::instance_making::may_make_instances;
use crate::made_reads::{MadeDefinition, MadeValue, made_value, read_steps, references_in};
use crate::made_unknowns::may_make_an_unknown;
use crate::member_kind::{MemberKind, is_geometry_type};
use crate::member_table::{CollectionMember, DeclaredType, Member, MemberTable};
use crate::reference_table::{InstanceQuery, Reference, ReferenceRead, ReferenceRoot};
use crate::sub_placement::At;
use crate::table_walk::{Holder, Written, definitions_by_name, walk, written_instances};
use crate::unit::{Argument, ArgumentScope, Unit, Units};
use crate::unit_id::UnitId;

/// How many steps a read may have before the walk takes it for a cell
/// defined through a part of itself, which would go on for ever.
const DEEPEST: usize = 64;

/// A member of a definition's own table, or of the braces one of its subs or
/// keyed entries writes, with the guards it is under.
#[derive(Clone)]
pub(crate) struct Line<'d> {
    pub(crate) definition: &'d Definition,
    /// The braces the member is written in; `None` in the definition's own
    /// text.
    pub(crate) braces: Option<LineBraces<'d>>,
    pub(crate) member: &'d Member,
    /// How many objectives its table holds before it, for an objective; how
    /// many members that give a verdict, for any other: the number the affect
    /// pass and an instance's paths give the line.
    pub(crate) number: usize,
    /// The guards of the groups it is written in, in its own table.
    enclosing: Vec<UnitId>,
}

impl<'d> Line<'d> {
    /// Every guard it is under, so what decides whether what it writes is
    /// there in an instance of its definition: its own and those of the
    /// groups it is written in, then those of the sub whose braces it is in.
    pub(crate) fn presence(&self) -> Vec<PlacedUnit<'d>> {
        let braces = self.braces.as_ref();
        let own = guards_of(self.member, &self.enclosing);
        let own = own.into_iter().map(|unit| PlacedUnit {
            unit,
            braces: braces.map(|braces| braces.written.clone()),
        });
        let of_the_sub = braces.into_iter().flat_map(|braces| &braces.guards);
        own.chain(of_the_sub.map(|unit| PlacedUnit {
            unit: *unit,
            braces: None,
        }))
        .collect()
    }
}

/// A unit of a definition's text, and where its names resolve.
#[derive(Clone)]
pub(crate) struct PlacedUnit<'d> {
    pub(crate) unit: UnitId,
    /// The sub or keyed entry whose braces write it; `None` for one in the
    /// definition's own text.
    pub(crate) braces: Option<Written<'d>>,
}

/// The braces a line is written in.
#[derive(Clone)]
pub(crate) struct LineBraces<'d> {
    /// The sub or keyed entry they are the braces of.
    pub(crate) written: Written<'d>,
    /// Which declaration of that instance it is: how many write the same
    /// one before it in the definition's table, in two branches or from two
    /// traits, those with no braces and those the table rejects counted.
    pub(crate) declaration: usize,
    /// The guards that sub is under, its own included.
    guards: Vec<UnitId>,
}

impl<'d> LineBraces<'d> {
    /// The steps of the instance the braces are written for.
    pub(crate) fn steps(&self) -> Vec<PathStep> {
        self.written.holder.steps()
    }
}

/// Each member of `definition`'s own table in table order, into branches,
/// then each of the braces its subs and keyed entries write, in the order
/// the braces are written.
pub(crate) fn lines(definition: &Definition) -> Vec<Line<'_>> {
    let mut all = Vec::new();
    table_lines(definition, &definition.members, None, &mut all);
    let mut declared: HashMap<Holder, usize> = HashMap::new();
    walk(
        &definition.members,
        &mut Vec::new(),
        &mut |member, enclosing| {
            for written in written_instances(member) {
                let before = declared.entry(written.holder.clone()).or_default();
                let declaration = *before;
                *before += 1;
                if let Some(table) = written.braces {
                    let braces = LineBraces {
                        written,
                        declaration,
                        guards: guards_of(member, enclosing),
                    };
                    table_lines(definition, table, Some(&braces), &mut all);
                }
            }
        },
    );
    all
}

/// Adds to `into` the members of `table`, `definition`'s own or that of
/// `braces`.
fn table_lines<'d>(
    definition: &'d Definition,
    table: &'d MemberTable,
    braces: Option<&LineBraces<'d>>,
    into: &mut Vec<Line<'d>>,
) {
    let (mut objectives, mut verdicts) = (0, 0);
    walk(table, &mut Vec::new(), &mut |member, enclosing| {
        let count = if member.objective.is_some() {
            &mut objectives
        } else {
            &mut verdicts
        };
        into.push(Line {
            definition,
            braces: braces.cloned(),
            member,
            number: *count,
            enclosing: enclosing.to_vec(),
        });
        *count += usize::from(member.objective.is_some() || member.kind.gives_verdict());
    });
}

/// What a line reads directly.
#[derive(Debug, Default)]
pub(crate) struct Reads<'d> {
    /// The unknowns, each once, in the order first read, the line's
    /// expression before the guards it is under.
    pub(crate) unknowns: Vec<UnknownRead<'d>>,
    /// The parameters of the line's own definition it reads that are not
    /// written `auto`: what an instance's writer may give.
    pub(crate) parameters: Vec<PathName>,
    /// The parameters, by the same rule, that place a geometry value it
    /// reads.
    pub(crate) placed_by: Vec<PathName>,
    /// Whether the source settles everything the line reads. Where it does
    /// not, what is listed is still read.
    pub(crate) followed: bool,
}

/// An unknown a line reads directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnknownRead<'d> {
    /// Where its value is, by steps below the instance of the line's
    /// definition, as a reader writes them: a value is passed through by its
    /// cell alone, which for a `let` in a sub's braces is under
    /// [`PathStep::Braces`].
    pub(crate) at: Vec<PathStep>,
    /// The instance whose text writes its `auto`, and so decides it, by the
    /// same steps; none for the line's definition's own.
    pub(crate) owner: Vec<PathStep>,
    /// The definition that instance is of.
    pub(crate) decided_in: &'d DefinitionName,
    /// Whether only a guard the line is under reads it.
    pub(crate) in_guard: bool,
}

/// The direct reads of the lines of a program's definitions.
pub(crate) struct DirectReads<'d> {
    definitions: HashMap<&'d DefinitionName, &'d Definition>,
    /// The definitions by their path text, as a function's body names one.
    by_text: HashMap<String, &'d Definition>,
}

impl<'d> DirectReads<'d> {
    pub(crate) fn new(program: &'d [Definition], stdlib: &'d [Definition]) -> Self {
        let definitions = definitions_by_name(program, stdlib);
        let by_text = definitions
            .values()
            .map(|definition| (definition_text(&definition.name), *definition))
            .collect();
        Self {
            definitions,
            by_text,
        }
    }

    pub(crate) fn definition(&self, name: &DefinitionName) -> Option<&'d Definition> {
        self.definitions.get(name).copied()
    }

    /// The definition a function's body names as `text`.
    pub(crate) fn named_by(&self, text: &str) -> Option<&'d Definition> {
        self.by_text.get(text).copied()
    }

    /// The definition `target` declares an instance of.
    pub(crate) fn declared(&self, target: &DeclaredType) -> Option<&'d Definition> {
        match target {
            DeclaredType::Definition(name) => self.definition(name),
            _ => None,
        }
    }

    /// What `line` reads directly: its expression, its arguments where it
    /// applies a constraint definition, and the guards it is under, those of
    /// the sub whose braces it is written in included.
    pub(crate) fn of_line(&self, line: &Line<'d>) -> Reads<'d> {
        let mut reading = Reading::new(self, line.definition);
        let braces = line.braces.as_ref();
        let Some(frame) = reading.frame(braces.map(|braces| &braces.written)) else {
            return reading.reads;
        };
        reading.expression(frame, line.member);
        reading.in_guard = true;
        for guard in line.presence() {
            let frame = guard.braces.map_or(Frame::Own(ROOT), |_| frame);
            reading.unit(frame, guard.unit);
        }
        reading.reads
    }

    /// What decides how many elements or values the forall block `line`
    /// ranges over: what it reads the values of, or what the collection's
    /// being there and its count read. Not followed for a line that is no
    /// such block, and for one over neither.
    pub(crate) fn of_range(&self, line: &Line<'d>) -> Reads<'d> {
        let mut reading = Reading::new(self, line.definition);
        let braces = line.braces.as_ref();
        let Some(frame) = reading.frame(braces.map(|braces| &braces.written)) else {
            return reading.reads;
        };
        match &line.member.collection {
            Some(CollectionMember::Forall { over: Some(over) }) => reading.ranged(frame, over),
            _ => reading.lost(),
        }
        reading.reads
    }

    /// What the unit `unit` of `definition`'s text reads directly, as
    /// [`DirectReads::of_line`] says. A unit that makes an instance that may
    /// hold an unknown is not followed: its value may hold that unknown.
    pub(crate) fn of_unit(&self, definition: &'d Definition, unit: &PlacedUnit<'d>) -> Reads<'d> {
        self.read_unit(definition, unit, |_| false)
    }

    /// What the unit `unit` of `definition`'s text, which makes an instance
    /// by a constructor call, gives that instance and chooses it by, so
    /// without the instance's own unknowns. Not followed where the unit may
    /// make another beside it, and one it makes may hold an unknown, which may
    /// be among what it gives.
    pub(crate) fn given_to_what_it_makes(
        &self,
        definition: &'d Definition,
        unit: &PlacedUnit<'d>,
    ) -> Reads<'d> {
        self.read_unit(definition, unit, makes_one)
    }

    /// What `unit` reads, an instance it makes left out where `only_gives`
    /// says so.
    fn read_unit(
        &self,
        definition: &'d Definition,
        unit: &PlacedUnit<'d>,
        only_gives: impl Fn(&Unit) -> bool,
    ) -> Reads<'d> {
        let mut reading = Reading::new(self, definition);
        let Some(frame) = reading.frame(unit.braces.as_ref()) else {
            return reading.reads;
        };
        let text = definition.units.get(unit.unit);
        if only_gives(text) || !may_make_an_unknown(text, &|name| self.definition(name)) {
            reading.unit_beside_what_it_makes(frame, unit.unit);
        } else {
            reading.unit(frame, unit.unit);
        }
        reading.reads
    }
}

/// Whether `unit`, which makes an instance by a constructor call, makes no
/// other.
fn makes_one(unit: &Unit) -> bool {
    if made_value(unit).is_some() {
        !unit.may_make_another_looking_into_functions()
    } else {
        !unit.may_make_several_looking_into_functions()
    }
}

/// The guard units of `member`, its own first, then those of the groups
/// `enclosing` it.
fn guards_of(member: &Member, enclosing: &[UnitId]) -> Vec<UnitId> {
    let own = member.guard.and_then(|guard| guard.unit);
    own.into_iter().chain(enclosing.iter().copied()).collect()
}

/// An instance the walk stands in, as an index into [`Reading::places`].
type PlaceId = usize;

/// The instance of the line's own definition.
const ROOT: PlaceId = 0;

/// An instance the walk reads through.
struct Place<'d> {
    definition: &'d Definition,
    /// Its steps, as [`UnknownRead::at`] gives them.
    steps: Vec<PathStep>,
    held: Held<'d>,
}

/// How an instance is held, and what is written for its parameters.
#[derive(Clone)]
enum Held<'d> {
    Root,
    /// By a single sub or a keyed entry of the instance `by`.
    Sub {
        by: PlaceId,
        written: Written<'d>,
    },
    /// As an element of a list collection of `by`, which is given nothing.
    Element {
        by: PlaceId,
    },
    /// As the value of a cell of `by`, made by a constructor call in `unit`,
    /// which stands in `frame`; `given` are the parts of the unit that give
    /// each parameter.
    Made {
        by: PlaceId,
        frame: Frame,
        unit: &'d Unit,
        given: Vec<(PathName, Vec<&'d CompiledExpr>)>,
    },
}

/// Where a unit's names resolve: in an instance's own text, or in the
/// braces an instance is written with, whose units are its writer's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Frame {
    Own(PlaceId),
    Braces(PlaceId),
}

/// How a place is reached from the one holding it, so that each is made
/// once.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Hop {
    Sub(PathName, Option<PathKey>),
    Element(PathName, PathElement),
    /// As the value of the cell at these steps.
    Made(Vec<PathStep>, Frame, UnitId),
}

/// One line's walk.
struct Reading<'a, 'd> {
    program: &'a DirectReads<'d>,
    places: Vec<Place<'d>>,
    by_hop: HashMap<(PlaceId, Hop), PlaceId>,
    read: HashSet<(PlaceId, Vec<PathStep>)>,
    units_read: HashSet<(Frame, UnitId)>,
    /// Whether what is read now is read by a guard the line is under.
    in_guard: bool,
    /// Whether what is read now is a geometry value, which each placement on
    /// the way to it moves.
    geometry: bool,
    /// The subs whose placement has been read, each by the instance that
    /// writes it.
    placements_read: HashSet<(PlaceId, Holder)>,
    /// Where each of `reads.unknowns` is. An assembly's line may read one of
    /// every part, at paths that begin alike, so what is listed already is
    /// looked up here and the list is never searched.
    unknowns_at: HashSet<Vec<PathStep>>,
    reads: Reads<'d>,
}

impl<'a, 'd> Reading<'a, 'd> {
    fn new(program: &'a DirectReads<'d>, definition: &'d Definition) -> Self {
        Self {
            program,
            places: vec![Place {
                definition,
                steps: Vec::new(),
                held: Held::Root,
            }],
            by_hop: HashMap::new(),
            read: HashSet::new(),
            units_read: HashSet::new(),
            in_guard: false,
            geometry: false,
            placements_read: HashSet::new(),
            unknowns_at: HashSet::new(),
            reads: Reads {
                followed: true,
                ..Reads::default()
            },
        }
    }

    fn lost(&mut self) {
        self.reads.followed = false;
    }

    /// Records a read of the unknown at `at`, which the instance `owner`
    /// decides.
    fn unknown(&mut self, at: Vec<PathStep>, owner: PlaceId) {
        if !self.unknowns_at.insert(at.clone()) {
            return;
        }
        let owner = &self.places[owner];
        self.reads.unknowns.push(UnknownRead {
            at,
            owner: owner.steps.clone(),
            decided_in: &owner.definition.name,
            in_guard: self.in_guard,
        });
    }

    /// Where the names of a text resolve that is written in the braces of
    /// `written`, a sub or keyed entry of the line's definition; for `None`,
    /// in that definition's own text. `None`, and not followed, where the
    /// instance the braces are written for is not known.
    fn frame(&mut self, written: Option<&Written<'d>>) -> Option<Frame> {
        let Some(written) = written else {
            return Some(Frame::Own(ROOT));
        };
        let place = self.sub(ROOT, written);
        if place.is_none() {
            self.lost();
        }
        place.map(Frame::Braces)
    }

    /// What `member`'s own text reads, standing in `frame`: its expression,
    /// and the arguments of a constraint definition it applies.
    fn expression(&mut self, frame: Frame, member: &'d Member) {
        if member.unit.is_none() && member.arguments.is_empty() {
            self.lost();
        }
        if let Some(unit) = member.unit {
            self.unit(frame, unit);
        }
        for argument in &member.arguments {
            match argument.unit {
                Some(unit) => self.unit(frame, unit),
                None => self.lost(),
            }
        }
    }

    /// The instance `by` holds `place`, unless it is the line's own.
    fn holder(&self, place: PlaceId) -> Option<PlaceId> {
        match &self.places[place].held {
            Held::Root => None,
            Held::Sub { by, .. } | Held::Element { by } | Held::Made { by, .. } => Some(*by),
        }
    }

    /// The instance whose text writes the units of `frame`.
    fn text_of(&self, frame: Frame) -> PlaceId {
        match frame {
            Frame::Own(place) => place,
            Frame::Braces(place) => self
                .holder(place)
                .expect("braces are written by the instance holding theirs"),
        }
    }

    fn units(&self, frame: Frame) -> &'d Units {
        &self.places[self.text_of(frame)].definition.units
    }

    /// The instance of `definition` that `hop` leads to from `by`, `last`
    /// its last steps. `None` inside itself, where the walk would not end.
    fn place(
        &mut self,
        by: PlaceId,
        hop: Hop,
        last: Vec<PathStep>,
        definition: Option<&'d Definition>,
        held: Held<'d>,
    ) -> Option<PlaceId> {
        let key = (by, hop);
        if let Some(place) = self.by_hop.get(&key) {
            return Some(*place);
        }
        let definition = definition?;
        let mut above = Some(by);
        while let Some(place) = above {
            if self.places[place].definition.name == definition.name {
                return None;
            }
            above = self.holder(place);
        }
        let steps = [self.places[by].steps.clone(), last].concat();
        self.places.push(Place {
            definition,
            steps,
            held,
        });
        let place = self.places.len() - 1;
        self.by_hop.insert(key, place);
        Some(place)
    }

    /// The instance the sub or keyed entry `written` of `by` declares.
    fn sub(&mut self, by: PlaceId, written: &Written<'d>) -> Option<PlaceId> {
        let holder = &written.holder;
        self.place(
            by,
            Hop::Sub(holder.sub.clone(), holder.key.clone()),
            holder.steps(),
            self.program.declared(written.target),
            Held::Sub {
                by,
                written: written.clone(),
            },
        )
    }

    /// Reads the placement of the sub `written` of `by`, where a geometry
    /// value is read through it or handed to it now.
    fn placed(&mut self, by: PlaceId, written: &Written<'d>) {
        let Some(at) = written.at.filter(|_| self.geometry) else {
            return;
        };
        if !self.placements_read.insert((by, written.holder.clone())) {
            return;
        }
        let At::Pose(Some(pose)) = at else {
            self.lost();
            return;
        };
        // The pose is read by itself, to tell whether it reads an unknown.
        let mut alone = Reading::new(self.program, self.places[ROOT].definition);
        self.trade_places(&mut alone);
        alone.unit(Frame::Own(by), *pose);
        self.trade_places(&mut alone);
        if !alone.reads.followed || !alone.reads.unknowns.is_empty() {
            self.lost();
        }
        for parameter in alone
            .reads
            .parameters
            .into_iter()
            .chain(alone.reads.placed_by)
        {
            if !self.reads.placed_by.contains(&parameter) {
                self.reads.placed_by.push(parameter);
            }
        }
    }

    /// Trades the instances walked so far, and the placements read, with
    /// `other`, a walk from the same definition.
    fn trade_places(&mut self, other: &mut Self) {
        std::mem::swap(&mut self.places, &mut other.places);
        std::mem::swap(&mut self.by_hop, &mut other.by_hop);
        std::mem::swap(&mut self.placements_read, &mut other.placements_read);
    }

    /// The element `element` of the list collection `member` of `by`.
    fn element(
        &mut self,
        by: PlaceId,
        member: &'d Member,
        name: &PathName,
        element: PathElement,
    ) -> Option<PlaceId> {
        self.place(
            by,
            Hop::Element(name.clone(), element.clone()),
            vec![PathStep::Member(name.clone()), PathStep::Element(element)],
            self.program.declared(&member.declared_type),
            Held::Element { by },
        )
    }

    /// What a read of `steps` from the instance at `place` reads.
    fn steps(&mut self, place: PlaceId, steps: &[PathStep]) {
        if steps.len() > DEEPEST {
            self.lost();
            return;
        }
        if !self.read.insert((place, steps.to_vec())) {
            return;
        }
        match steps {
            [PathStep::Member(name), rest @ ..] => self.member(place, name, rest),
            [PathStep::Braces, PathStep::Member(name), rest @ ..] => {
                self.braces_let(place, name, rest);
            }
            [PathStep::Count(name)] => self.count(place, name),
            _ => self.lost(),
        }
    }

    /// What a read of `rest` from the member `name` of the instance at
    /// `place` reads, each declaration of it that may be the one present
    /// with the guards it is under.
    fn member(&mut self, place: PlaceId, name: &PathName, rest: &[PathStep]) {
        let declared = declarations(&self.places[place].definition.members, name);
        if declared.is_empty() {
            self.lost();
        }
        let once = declared.len() == 1;
        for (member, guards) in declared {
            match member.kind {
                _ if member.rejected => self.lost(),
                MemberKind::Sub | MemberKind::Collection if !once => self.lost(),
                MemberKind::Sub => {
                    for written in written_instances(member) {
                        self.placed(place, &written);
                        match self.sub(place, &written) {
                            Some(sub) => self.steps(sub, rest),
                            None => self.lost(),
                        }
                    }
                }
                MemberKind::Collection => self.in_collection(place, member, name, rest),
                MemberKind::Cell | MemberKind::GeometryMember if member.parameter => {
                    self.parameter(place, member, name, rest);
                }
                MemberKind::Cell | MemberKind::GeometryMember => {
                    self.own_value(place, member, name, rest);
                }
                _ => self.lost(),
            }
            for guard in guards {
                self.unit(Frame::Own(place), guard);
            }
        }
    }

    /// What a read of `rest` from the collection `member` reads, where
    /// `rest` names one entry or element of it.
    fn in_collection(
        &mut self,
        place: PlaceId,
        member: &'d Member,
        name: &PathName,
        rest: &[PathStep],
    ) {
        let [PathStep::Element(element), rest @ ..] = rest else {
            self.lost();
            return;
        };
        let instance = match element {
            PathElement::Key(key) => written_instances(member)
                .into_iter()
                .find(|written| written.holder.key.as_ref() == Some(key))
                .and_then(|written| self.sub(place, &written)),
            PathElement::Index(_) if member.collection == Some(CollectionMember::List) => {
                self.count(place, name);
                self.element(place, member, name, element.clone())
            }
            _ => None,
        };
        match instance {
            Some(instance) => self.steps(instance, rest),
            None => self.lost(),
        }
    }

    /// What the count of the list collection `name` of `place` reads.
    fn count(&mut self, place: PlaceId, name: &PathName) {
        let mut counts = Vec::new();
        walk(
            &self.places[place].definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                if let Some(CollectionMember::Count { collection }) = &member.collection
                    && collection == name
                {
                    counts.push((member.unit, guards_of(member, enclosing)));
                }
            },
        );
        if counts.is_empty() {
            self.lost();
        }
        for (unit, guards) in counts {
            if unit.is_none() {
                self.lost();
            }
            for unit in unit.into_iter().chain(guards) {
                self.unit(Frame::Own(place), unit);
            }
        }
    }

    /// What decides how many elements or values there are in `over`, which a
    /// forall block standing in `frame` ranges over.
    fn ranged(&mut self, frame: Frame, over: &ForallOver) {
        let (root, steps) = match over {
            ForallOver::Values(unit) => return self.unit(frame, *unit),
            ForallOver::Collection { root, steps } => (root, steps),
        };
        let place = match (root, frame) {
            (CollectionRoot::Instance, Frame::Own(place) | Frame::Braces(place)) => place,
            (CollectionRoot::Writer, _) => self.text_of(frame),
        };
        let [PathStep::Member(name)] = &steps[..] else {
            return self.lost();
        };
        let declared = declarations(&self.places[place].definition.members, name);
        if declared.is_empty() {
            self.lost();
        }
        for (member, guards) in declared {
            match member.collection {
                // A keyed collection's entries are as many as it writes.
                Some(CollectionMember::Keyed(_)) => {}
                Some(CollectionMember::List) => self.count(place, name),
                _ => self.lost(),
            }
            for guard in guards {
                self.unit(Frame::Own(place), guard);
            }
        }
    }

    /// What a read of `rest` from the parameter `member` of `place` reads:
    /// the argument that holds for it, else its default.
    fn parameter(
        &mut self,
        place: PlaceId,
        member: &'d Member,
        name: &PathName,
        rest: &[PathStep],
    ) {
        match self.places[place].held.clone() {
            Held::Root => {
                if !member.unknown && !self.reads.parameters.contains(name) {
                    self.reads.parameters.push(name.clone());
                }
                self.default_of(place, member, name, rest);
            }
            Held::Element { .. } => self.default_of(place, member, name, rest),
            Held::Made {
                frame, unit, given, ..
            } => match given.iter().find(|(parameter, _)| parameter == name) {
                Some((_, parts)) => self.made_argument(place, name, frame, unit, parts, rest),
                None => self.default_of(place, member, name, rest),
            },
            Held::Sub { .. } => {
                let writers = self.writers(place, name);
                let guarded: Vec<bool> = writers
                    .iter()
                    .map(|(_, argument)| argument.guard.is_some())
                    .collect();
                match (holding(&guarded), writers.first()) {
                    (None, _) => self.default_of(place, member, name, rest),
                    (Some(Holding::First), Some((of, argument))) => {
                        self.argument(place, *of, argument, rest);
                        if let Some(guard) = argument.guard {
                            if member.unknown || guard.unit.is_none() {
                                self.lost();
                                return;
                            }
                            if let Some(unit) = guard.unit {
                                self.unit(Frame::Braces(*of), unit);
                            }
                            self.default_of(place, member, name, rest);
                        }
                    }
                    _ => self.lost(),
                }
            }
        }
    }

    /// The arguments written for the parameter `parameter` of `place`, by
    /// name or by path, outermost first, then in written order, each with
    /// the instance whose sub's text writes it. A path passes through single
    /// subs alone.
    fn writers(&self, place: PlaceId, parameter: &PathName) -> Vec<(PlaceId, &'d Argument)> {
        let mut by_level = Vec::new();
        let mut through: Vec<PathName> = Vec::new();
        let mut at = place;
        while let Held::Sub { by, written } = &self.places[at].held {
            let own = if through.is_empty() {
                own_by_name(written.arguments, parameter)
            } else {
                own_by_path(written.path_arguments, &through, parameter)
            };
            by_level.push(own.into_iter().map(|argument| (at, argument)).collect());
            if written.holder.key.is_some() {
                break;
            }
            through.insert(0, written.holder.sub.clone());
            at = *by;
        }
        by_level
            .into_iter()
            .rev()
            .flat_map(|own: Vec<_>| own)
            .collect()
    }

    /// Reads the placement of each sub from `of` down to `place`, where a
    /// geometry value written in `of`'s sub is handed to `place` now, or one
    /// of its writer's is read there.
    fn handed_down(&mut self, place: PlaceId, of: PlaceId) {
        let mut at = place;
        while let Held::Sub { by, written } = self.places[at].held.clone() {
            self.placed(by, &written);
            if at == of {
                return;
            }
            at = by;
        }
    }

    /// What a read of `rest` from the value `argument` gives its parameter
    /// of `place` reads; the sub the argument is written in is `of`'s.
    fn argument(&mut self, place: PlaceId, of: PlaceId, argument: &Argument, rest: &[PathStep]) {
        let writer = self
            .holder(of)
            .expect("an argument is written by the instance holding its sub");
        self.handed_down(place, of);
        let frame = match argument.written {
            ArgumentScope::Call => Frame::Own(writer),
            ArgumentScope::Braces => Frame::Braces(of),
        };
        match argument.unit {
            _ if argument.unknown => {
                let at = self.below(place, &argument.parameter);
                self.unknown(at, writer);
            }
            Some(unit) => self.value(place, member_cell(&argument.parameter), frame, unit, rest),
            None => self.lost(),
        }
    }

    /// What a read of `rest` from the parameter `name` of the made value at
    /// `place` reads: the parts `parts` of `unit`, standing in `frame`, that
    /// give it.
    fn made_argument(
        &mut self,
        place: PlaceId,
        name: &PathName,
        frame: Frame,
        unit: &'d Unit,
        parts: &[&'d CompiledExpr],
        rest: &[PathStep],
    ) {
        let makes_another = unit.may_make_another_looking_into_functions();
        for part in parts {
            if makes_another && may_make_instances(part) {
                self.lost();
            }
            let whole = reference_read(unit, part);
            match whole {
                Some(reference)
                    if matches!(reference.read, ReferenceRead::ArgumentUnknown { .. }) =>
                {
                    let at = self.below(place, name);
                    self.unknown(at, self.text_of(frame));
                }
                _ if value_steps(rest).is_empty() => self.tree(frame, unit, part),
                Some(reference) => self.through_reference(frame, reference, rest),
                None => self.lost(),
            }
        }
    }

    /// The steps of the member `name` of `place`.
    fn below(&self, place: PlaceId, name: &PathName) -> Vec<PathStep> {
        let own = [PathStep::Member(name.clone())];
        [&self.places[place].steps[..], &own].concat()
    }

    /// What a read of `rest` from the default of the parameter `member` of
    /// `place` reads. One with no default reads nothing.
    fn default_of(
        &mut self,
        place: PlaceId,
        member: &'d Member,
        name: &PathName,
        rest: &[PathStep],
    ) {
        if member.unknown || member.unit.is_some() {
            self.own_value(place, member, name, rest);
        }
    }

    /// What a read of `rest` from the value `member` of `place` writes
    /// reads: its own unknown where that is `auto`.
    fn own_value(
        &mut self,
        place: PlaceId,
        member: &'d Member,
        name: &PathName,
        rest: &[PathStep],
    ) {
        match member.unit {
            _ if member.unknown => {
                let at = self.below(place, name);
                self.unknown(at, place);
            }
            Some(unit) => {
                self.value(place, member_cell(name), Frame::Own(place), unit, rest);
            }
            None => self.lost(),
        }
    }

    /// What a read of `rest` from a `let` the braces of `place` declare
    /// reads.
    fn braces_let(&mut self, place: PlaceId, name: &PathName, rest: &[PathStep]) {
        let Held::Sub { written, .. } = self.places[place].held.clone() else {
            self.lost();
            return;
        };
        let declared = written
            .braces
            .map(|table| declarations(table, name))
            .unwrap_or_default();
        if declared.is_empty() {
            self.lost();
        }
        let frame = Frame::Braces(place);
        let cell = vec![PathStep::Braces, PathStep::Member(name.clone())];
        for (member, guards) in declared {
            match member.unit {
                Some(unit) if !member.rejected => {
                    self.value(place, cell.clone(), frame, unit, rest);
                }
                _ => self.lost(),
            }
            for guard in guards {
                self.unit(frame, guard);
            }
        }
    }

    /// What a read of `rest` from the value of the unit `id`, standing in
    /// `frame`, reads. The value is in the cell at `cell` below `place`.
    fn value(
        &mut self,
        place: PlaceId,
        cell: Vec<PathStep>,
        frame: Frame,
        id: UnitId,
        rest: &[PathStep],
    ) {
        let rest = value_steps(rest);
        if rest.is_empty() {
            self.unit(frame, id);
            return;
        }
        let unit = self.units(frame).get(id);
        if !finished(unit) {
            self.lost();
        }
        if let Some(made) = made_value(unit) {
            match self.made(place, cell, frame, id, made) {
                Some(made) => self.steps(made, rest),
                None => self.lost(),
            }
        } else if let Some(reference) = reference_read(unit, &unit.tree) {
            self.through_reference(frame, reference, rest);
        } else {
            self.lost();
        }
    }

    /// The instance `made` is, which the unit `id`, standing in `frame`,
    /// makes: the value of the cell at `cell` below `by`.
    fn made(
        &mut self,
        by: PlaceId,
        cell: Vec<PathStep>,
        frame: Frame,
        id: UnitId,
        made: MadeValue<'d>,
    ) -> Option<PlaceId> {
        let definition = match made.definition {
            MadeDefinition::Bound(name) => self.program.definition(name),
            MadeDefinition::Named(text) => self.program.named_by(text),
        };
        let unit = self.units(frame).get(id);
        self.place(
            by,
            Hop::Made(cell.clone(), frame, id),
            cell,
            definition,
            Held::Made {
                by,
                frame,
                unit,
                given: made.arguments,
            },
        )
    }

    /// What a read of `rest` from what `reference` reads, whole, reads: an
    /// alias, `let v = self.m`.
    fn through_reference(&mut self, frame: Frame, reference: &Reference, rest: &[PathStep]) {
        let steps = match reference.steps.split_last() {
            Some((PathStep::AsValue, steps)) => steps,
            _ => &reference.steps[..],
        };
        if reference.read == ReferenceRead::Value {
            self.steps_from_root(frame, &reference.root, &[steps, value_steps(rest)].concat());
        } else {
            self.lost();
        }
    }

    /// What the unit `id`, standing in `frame`, reads.
    fn unit(&mut self, frame: Frame, id: UnitId) {
        if !self.units_read.insert((frame, id)) {
            return;
        }
        if self
            .units(frame)
            .get(id)
            .may_make_instances_looking_into_functions()
        {
            self.lost();
        }
        self.unit_beside_what_it_makes(frame, id);
    }

    /// What the unit `id`, standing in `frame`, reads, but for what is inside
    /// an instance it makes.
    fn unit_beside_what_it_makes(&mut self, frame: Frame, id: UnitId) {
        let unit = self.units(frame).get(id);
        if !finished(unit) {
            self.lost();
        }
        self.tree(frame, unit, &unit.tree);
        let by_value: HashSet<_> = references_in(&unit.tree).into_iter().collect();
        if unit.read_references.iter().any(|id| !by_value.contains(id)) {
            self.lost();
        }
    }

    /// What `tree`, of `unit`, standing in `frame`, reads.
    fn tree(&mut self, frame: Frame, unit: &'d Unit, tree: &'d CompiledExpr) {
        let costed = costed_queries(tree);
        let geometry = geometry_reads(tree);
        let outer = self.geometry;
        let mut met = HashSet::new();
        for id in references_in(tree) {
            if !met.insert(id) {
                continue;
            }
            let Some(reference) = unit.references.get(id).filter(|_| unit.reads(id)) else {
                self.lost();
                continue;
            };
            self.geometry = geometry.contains(id);
            match &reference.read {
                ReferenceRead::Value => {
                    for steps in read_steps(tree, reference) {
                        self.steps_from_root(frame, &reference.root, &steps);
                    }
                }
                ReferenceRead::ArgumentUnknown { parameter } if self.text_of(frame) == ROOT => {
                    self.unknown(vec![PathStep::Member(parameter.clone())], ROOT);
                }
                ReferenceRead::Query(query) if costed.contains(id) => {
                    self.cost_of(frame, reference, *query);
                }
                ReferenceRead::Presence
                | ReferenceRead::Query(_)
                | ReferenceRead::ArgumentUnknown { .. } => self.lost(),
            }
        }
        self.geometry = outer;
    }

    /// What a read of `steps` from the root `root` of a reference of a unit
    /// standing in `frame` reads.
    fn steps_from_root(&mut self, frame: Frame, root: &ReferenceRoot, steps: &[PathStep]) {
        match (root, frame) {
            (ReferenceRoot::Instance, Frame::Own(place) | Frame::Braces(place)) => {
                self.steps(place, steps);
            }
            (ReferenceRoot::Writer, Frame::Braces(place)) => {
                self.handed_down(place, place);
                self.steps(self.text_of(frame), steps);
            }
            _ => self.lost(),
        }
    }

    /// What `cost(…)` over the structural query `reference` reads: the
    /// `line_cost` of each instance the query lists that has one.
    fn cost_of(&mut self, frame: Frame, reference: &Reference, query: InstanceQuery) {
        let (mut place, steps) = match (&reference.root, frame) {
            (ReferenceRoot::Instance, Frame::Own(place)) => (place, &reference.steps[..]),
            (ReferenceRoot::Writer, Frame::Braces(_)) => {
                (self.text_of(frame), &reference.steps[..])
            }
            _ => return self.lost(),
        };
        for step in steps {
            let PathStep::Member(name) = step else {
                return self.lost();
            };
            let declared = declarations(&self.places[place].definition.members, name);
            let [(member, guards)] = &declared[..] else {
                return self.lost();
            };
            for guard in guards {
                self.unit(Frame::Own(place), *guard);
            }
            let [written] = &written_instances(member)[..] else {
                return self.lost();
            };
            match self.sub(place, written) {
                Some(sub) => place = sub,
                None => return self.lost(),
            }
        }
        match query {
            InstanceQuery::Children => self.cost_of_parts(place, false),
            InstanceQuery::Descendants => self.cost_of_parts(place, true),
            InstanceQuery::Members => self.lost(),
        }
    }

    /// What the costs of the instances `place` holds, and with `deep` of
    /// those they hold in turn, read.
    fn cost_of_parts(&mut self, place: PlaceId, deep: bool) {
        let definition = self.places[place].definition;
        let mut held = Vec::new();
        walk(
            &definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                let holds = matches!(member.kind, MemberKind::Sub | MemberKind::Collection);
                if holds || member.connector().is_some() {
                    held.push((member, guards_of(member, enclosing)));
                }
            },
        );
        for (member, guards) in held {
            let Some(name) = member
                .name
                .as_ref()
                .filter(|name| declarations(&definition.members, name).len() == 1)
                .filter(|_| !member.rejected && member.connection.is_none())
            else {
                self.lost();
                continue;
            };
            let parts = if member.collection == Some(CollectionMember::List) {
                self.count(place, name);
                vec![self.element(place, member, name, PathElement::Index(0))]
            } else {
                written_instances(member)
                    .iter()
                    .map(|written| self.sub(place, written))
                    .collect()
            };
            for part in parts {
                let Some(part) = part else {
                    self.lost();
                    continue;
                };
                let cost = PathName::new(LINE_COST).expect("an identifier");
                let members = &self.places[part].definition.members;
                if !declarations(members, &cost).is_empty() {
                    self.steps(part, &[PathStep::Member(cost)]);
                }
                if deep {
                    self.cost_of_parts(part, deep);
                }
            }
            for guard in guards {
                self.unit(Frame::Own(place), guard);
            }
        }
    }
}

/// The member `cost(…)` adds up over the instances a query lists, which the
/// standard library's `Costed` gives each (`stdlib/io.ri`).
const LINE_COST: &str = "line_cost";

/// The references `tree` reads a geometry value of: whole, or as a member of
/// the structure value they are.
fn geometry_reads(tree: &CompiledExpr) -> HashSet<&ValueCellId> {
    let mut found = HashSet::new();
    gather_geometry(tree, &mut found);
    found
}

fn gather_geometry<'t>(tree: &'t CompiledExpr, found: &mut HashSet<&'t ValueCellId>) {
    if is_geometry_type(&tree.result_type) {
        let mut read = tree;
        while let CompiledExprKind::IndexAccess { object, .. } = &read.kind {
            read = object;
        }
        if let CompiledExprKind::ValueRef(id) = &read.kind {
            found.insert(id);
        }
    }
    tree.for_each_child(&mut |child| gather_geometry(child, found));
}

/// The queries `tree` reads only as the one argument of `cost(…)`.
fn costed_queries(tree: &CompiledExpr) -> HashSet<&ValueCellId> {
    let mut costed = Vec::new();
    gather_costed(tree, &mut costed);
    let read = references_in(tree);
    let times = |ids: &[&ValueCellId], id| ids.iter().filter(|held| **held == id).count();
    let only: Vec<_> = costed
        .iter()
        .filter(|id| times(&read, **id) == times(&costed, **id))
        .copied()
        .collect();
    only.into_iter().collect()
}

fn gather_costed<'t>(tree: &'t CompiledExpr, costed: &mut Vec<&'t ValueCellId>) {
    if let CompiledExprKind::FunctionCall { function, args } = &tree.kind
        && function.qualified_name == "std::cost"
        && let [query] = &args[..]
        && let CompiledExprKind::ValueRef(id) = &query.kind
    {
        costed.push(id);
    }
    tree.for_each_child(&mut |child| gather_costed(child, costed));
}

/// Each member of `table` named `name`, in table order into branches, with
/// the guards it is under.
fn declarations<'t>(table: &'t MemberTable, name: &PathName) -> Vec<(&'t Member, Vec<UnitId>)> {
    let mut found = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, enclosing| {
        if member.name.as_ref() == Some(name) {
            found.push((member, guards_of(member, enclosing)));
        }
    });
    found
}

/// The steps of the cell of the member `name`, below its instance.
fn member_cell(name: &PathName) -> Vec<PathStep> {
    vec![PathStep::Member(name.clone())]
}

/// The steps `rest` takes into a cell's value, past the step that opens it
/// or reads it as one.
fn value_steps(rest: &[PathStep]) -> &[PathStep] {
    match rest {
        [PathStep::Open(None) | PathStep::AsValue, rest @ ..] => rest,
        _ => rest,
    }
}

/// The reference that is the whole of `tree`, a part of `unit`.
fn reference_read<'u>(unit: &'u Unit, tree: &CompiledExpr) -> Option<&'u Reference> {
    match &tree.kind {
        CompiledExprKind::ValueRef(id) => unit.references.get(id),
        _ => None,
    }
}

/// Whether the compile made the whole of `unit`: no part of it has the type
/// of an error, and each function it calls is one.
fn finished(unit: &Unit) -> bool {
    let mut finished =
        unit.unresolved_call().is_none() && unit.indistinguishable_functions().is_none();
    unit.tree
        .walk(&mut |node| finished &= node.result_type != Type::Error);
    finished
}

#[cfg(test)]
mod tests;
