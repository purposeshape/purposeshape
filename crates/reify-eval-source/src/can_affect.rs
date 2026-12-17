//! The pass that records what each source of a member table can affect
//! ([`TableAffects`], PRD 5.3 item 1, leaf γ₁ #11836), run right after
//! [`crate::can_read::record`], whose fields it never changes. Like that
//! pass, it runs over the program's definitions and the standard library's
//! they reach (made instances' included) as a monotone fixpoint: each
//! definition's closures are rebuilt from the closures of all, the sets
//! only grow, and the pass stops when none grows, which a recursive
//! definition reaches too.
//!
//! A closure here is the set of sources that can affect a thing: a named
//! member's value (a sub's or a collection's: whether it exists, and its
//! count), its presence (its guards and count), and what each instance one
//! level below is given for each of its parameters. A read is followed
//! member by member: into a written sub or keyed entry, a member of the
//! child is what its own definition's closure says of its parameters,
//! lifted onto the arguments written for them; into a structure value, the
//! same through the arguments of the constructor call the value is
//! (`crate::made_reads`), a named function's body included. Whatever the
//! pass does not see into is read whole: a forall block's element, a
//! structural query, a value no constructor call the pass sees makes (rule
//! B). Where it cannot tell, the constraint counts: a constraint with no
//! unit is affected by every source of its table.
//!
//! Each table records, per source, the constraints it can affect, and each
//! instance one level below it reaches: whole, where the source can affect
//! the instance's existence or the pass cannot see what it is given, and
//! otherwise with the inputs it reaches there, that instance's own
//! constraints those inputs reach, and the constraints its braces write.

use std::collections::{BTreeSet, HashMap, HashSet};

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, DefinitionName, PathElement, PathName, PathStep,
};
use reify_ir::CompiledExpr;

use crate::constructor_auto::ConstructorAuto;
use crate::constructor_sites::definition_text;
use crate::definition_list::Definition;
use crate::forall_range::{CollectionRoot, ForallOver};
use crate::made_reads::{MadeDefinition, made_value, member_reads, references_in};
use crate::member_kind::MemberKind;
use crate::member_table::{CollectionMember, DeclaredType, Member, MemberTable};
use crate::objective_terms::TermFrame;
use crate::reference_table::{Reference, ReferenceRead, ReferenceRoot};
use crate::sub_placement::At;
use crate::table_affects::{
    BelowReach, BelowTies, InputsReached, Reach, Reached, Source, SourceAffects, TableAffects,
};
use crate::table_reads::Names;
use crate::table_walk::{
    Frame, Holder, argument_units, braces_tables, each_braces_mut, named, own_units, parameters,
    walk, written_instances,
};
use crate::unit::{Argument, ArgumentScope, Unit};
use crate::unit_id::UnitId;

/// The sources that can affect one thing.
type Sources = HashSet<Source>;

/// Records what the sources of the tables of `definitions` can affect,
/// braces tables included; the definitions they write or make may be
/// `stdlib`'s.
pub(crate) fn record(definitions: &mut [Definition], stdlib: &[Definition]) {
    let recorded: Vec<Recorded> = {
        let direct = Pass::settled(definitions, stdlib, false);
        let pass = Pass::settled(definitions, stdlib, true);
        definitions
            .iter()
            .map(|definition| pass.recorded(definition, &direct))
            .collect()
    };
    for (definition, recorded) in definitions.iter_mut().zip(recorded) {
        set_affects(&mut definition.members, recorded.own);
        let mut braces = recorded.braces.into_iter();
        each_braces_mut(&mut definition.members, &mut |held| {
            let affects = braces
                .next()
                .expect("one recorded affects per braces table, in walk order");
            set_affects(held, affects);
        });
    }
}

fn set_affects(table: &mut MemberTable, affects: TableAffects) {
    let mut reads = table.reads().clone();
    reads.affects = Box::new(affects);
    table.set_reads(reads);
}

/// What one definition's tables' sources affect: its own, then each braces
/// table in [`braces_tables`]' order.
struct Recorded {
    own: TableAffects,
    braces: Vec<TableAffects>,
}

/// An instance one level below that a member writes: a single sub, a keyed
/// entry, or a typed connect's connector.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum BelowKey {
    Written(Holder),
    Connect(u64),
}

impl BelowKey {
    fn steps(&self) -> Vec<PathStep> {
        match self {
            BelowKey::Written(holder) => [PathStep::Member(holder.sub.clone())]
                .into_iter()
                .chain(
                    holder
                        .key
                        .iter()
                        .map(|key| PathStep::Element(PathElement::Key(key.clone()))),
                )
                .collect(),
            BelowKey::Connect(index) => vec![PathStep::Connect(*index)],
        }
    }

    /// Where the unknowns written as its arguments are named (rule F).
    fn anchor(&self) -> AutoAnchor {
        match self {
            BelowKey::Written(holder) => AutoAnchor::Member {
                name: holder.sub.clone(),
                key: holder.key.clone(),
            },
            BelowKey::Connect(index) => AutoAnchor::Connect(*index),
        }
    }
}

/// An instance a member writes, with what is written for it.
struct WrittenBelow<'d> {
    key: BelowKey,
    target: Option<&'d DefinitionName>,
    arguments: &'d [Argument],
    braces: Option<&'d MemberTable>,
}

/// The instances `member` writes one level below its table's instance.
fn written_below(member: &Member) -> Vec<WrittenBelow<'_>> {
    let mut found: Vec<WrittenBelow<'_>> = written_instances(member)
        .into_iter()
        .map(|written| WrittenBelow {
            key: BelowKey::Written(written.holder),
            target: match written.target {
                DeclaredType::Definition(name) => Some(name),
                _ => None,
            },
            arguments: written.arguments,
            braces: written.braces,
        })
        .collect();
    if let Some(connection) = &member.connection
        && let Some(connector) = &connection.connector
    {
        found.push(WrittenBelow {
            key: BelowKey::Connect(connection.index),
            target: Some(&connector.definition),
            arguments: &connector.arguments,
            braces: None,
        });
    }
    found
}

/// Where the constructor `auto`s one unit writes are named, and which of
/// them rule F anchors there.
struct AutosAt<'a> {
    anchor: AutoAnchor,
    argument: Option<PathName>,
    listed: &'a [ConstructorAuto],
}

impl<'a> AutosAt<'a> {
    /// Those of the member `name`'s own expression.
    fn member(name: &PathName, listed: &'a [ConstructorAuto]) -> Self {
        Self {
            anchor: AutoAnchor::Member {
                name: name.clone(),
                key: None,
            },
            argument: None,
            listed,
        }
    }

    /// Those of the argument `argument`, written for what `key` names.
    fn argument(key: &BelowKey, argument: &'a Argument) -> Self {
        Self {
            anchor: key.anchor(),
            argument: Some(argument.parameter.clone()),
            listed: &argument.constructor_autos,
        }
    }

    fn site(&self, segments: Vec<AutoSiteSegment>) -> Source {
        let segments = self
            .argument
            .iter()
            .cloned()
            .map(AutoSiteSegment::Argument)
            .chain(segments)
            .collect();
        Source::Auto(
            AutoSite::new(self.anchor.clone(), segments)
                .expect("an argument, or a chain then the argument it fills, is a whole site"),
        )
    }

    /// The `auto` written as the whole argument.
    fn whole(&self) -> Source {
        self.site(Vec::new())
    }

    /// Each anchored constructor `auto`.
    fn constructor_sources(&self) -> impl Iterator<Item = Source> + '_ {
        self.listed.iter().map(|auto| self.constructor(auto))
    }

    fn constructor(&self, auto: &ConstructorAuto) -> Source {
        self.site(vec![
            AutoSiteSegment::Chain(auto.chain.clone()),
            AutoSiteSegment::Argument(auto.argument.clone()),
        ])
    }

    /// The anchored constructor `auto` `unit` reads as `reference`.
    fn of_reference(&self, unit: &Unit, reference: &Reference) -> Option<Source> {
        unit.constructor_autos()
            .into_iter()
            .find(|(id, auto)| id == &reference.id && self.listed.contains(auto))
            .map(|(_, auto)| self.constructor(&auto))
    }
}

/// How a unit's reads are taken: `autos` names the constructor `auto`s
/// they read; with `lift`, the unit is of the braces written at `lift` and
/// its reads are taken in the writer's terms.
#[derive(Clone, Copy)]
struct How<'a> {
    autos: Option<&'a AutosAt<'a>>,
    lift: Option<&'a BelowKey>,
}

/// The site of the sub `name`'s placement written `at auto`.
fn placement_source(name: &PathName) -> Source {
    Source::Auto(
        AutoSite::new(
            AutoAnchor::Member {
                name: name.clone(),
                key: None,
            },
            vec![AutoSiteSegment::Placement],
        )
        .expect("a placement is a whole site"),
    )
}

/// What one definition's sources affect, in its own terms.
#[derive(Debug, Clone, Default)]
struct Closures {
    /// What can affect each named member's value; a sub's or a
    /// collection's: whether it exists, and its count.
    members: HashMap<PathName, Sources>,
    /// What can affect whether each named member is present: its guards,
    /// the enclosing groups', and a collection's count.
    presence: HashMap<PathName, Sources>,
    /// What can affect what each instance below is given for each of its
    /// parameters.
    given: HashMap<BelowKey, HashMap<PathName, Sources>>,
    /// Every source: what a read the pass does not see into, or a
    /// constraint with no unit, is affected by.
    everything: Sources,
    /// For each unknown a solve of the instance decides, the sources of
    /// the links of its group: a read from above of the unknown passes
    /// through that solve to these (the pass that follows solves only).
    solved: HashMap<Source, Sources>,
    /// For each parameter some link inside the instance can be affected
    /// by, at any depth, the parameters that link's group can be affected
    /// by.
    tied: HashMap<PathName, HashSet<PathName>>,
    /// For each instance below written with braces, and each of its
    /// unknowns a constraint or an objective of those braces reads, what
    /// else, in this instance's terms, can affect that link: what that
    /// unknown's solve is given from here.
    braces_given: HashMap<BelowKey, HashMap<Source, Sources>>,
}

impl Closures {
    /// Adds `fresh`; whether anything grew.
    fn absorb(&mut self, fresh: Closures) -> bool {
        let mut grew = grow(&mut self.everything, fresh.everything);
        for (name, sources) in fresh.members {
            grew |= grow(self.members.entry(name).or_default(), sources);
        }
        for (name, sources) in fresh.presence {
            grew |= grow(self.presence.entry(name).or_default(), sources);
        }
        for (key, parameters) in fresh.given {
            let held = self.given.entry(key).or_default();
            for (parameter, sources) in parameters {
                grew |= grow(held.entry(parameter).or_default(), sources);
            }
        }
        for (unknown, sources) in fresh.solved {
            grew |= grow(self.solved.entry(unknown).or_default(), sources);
        }
        for (parameter, tied) in fresh.tied {
            let held = self.tied.entry(parameter).or_default();
            let before = held.len();
            held.extend(tied);
            grew |= held.len() > before;
        }
        for (key, unknowns) in fresh.braces_given {
            let held = self.braces_given.entry(key).or_default();
            for (unknown, sources) in unknowns {
                grew |= grow(held.entry(unknown).or_default(), sources);
            }
        }
        grew
    }
}

/// Adds `fresh` to `into`; whether it grew.
fn grow(into: &mut Sources, fresh: Sources) -> bool {
    let before = into.len();
    into.extend(fresh);
    into.len() > before
}

/// An instance one level below a definition's own table, as its sources
/// reach it.
struct BelowInstance<'d> {
    steps: Vec<PathStep>,
    /// Its definition, where the pass knows it.
    target: Option<&'d Definition>,
    /// The sources that reach it whole.
    whole: Sources,
    /// Per parameter given: the sources that can affect it, and the
    /// instance's own constraints that parameter can affect.
    inputs: Vec<(PathName, Sources, Vec<u64>)>,
    /// Per constraint its braces write: the sources, in the owner's terms,
    /// that can affect it.
    braces: Vec<Sources>,
}

struct Pass<'d> {
    /// Whether a read of an unknown below passes through the solve that
    /// decides it: the pass of what can affect a thing by any route. The
    /// other pass leaves those edges out, and gives what reads a thing
    /// directly (specification 1, "Reads directly").
    through_solves: bool,
    definitions: HashMap<&'d DefinitionName, &'d Definition>,
    /// Each definition by its path text, which a named function's body
    /// names a constructor's definition by.
    by_text: HashMap<String, &'d Definition>,
    /// Each definition's parameters.
    parameters: HashMap<&'d DefinitionName, HashSet<PathName>>,
    /// Each definition's unknowns, as sources of its own.
    unknowns: HashMap<&'d DefinitionName, Sources>,
    closures: HashMap<&'d DefinitionName, Closures>,
    /// The closures of a definition not yet visited.
    none: Closures,
}

impl<'d> Pass<'d> {
    /// The pass over `program` and the definitions of `stdlib` it reaches,
    /// iterated until no closure grows; `through_solves` says whether a read
    /// of an unknown below passes through its solve.
    fn settled(program: &'d [Definition], stdlib: &'d [Definition], through_solves: bool) -> Self {
        let definitions: HashMap<&DefinitionName, &Definition> = program
            .iter()
            .chain(stdlib)
            .map(|definition| (&definition.name, definition))
            .collect();
        let by_text = definitions
            .values()
            .map(|definition| (definition_text(&definition.name), *definition))
            .collect();
        let parameters = definitions
            .values()
            .map(|definition| {
                (
                    &definition.name,
                    parameters(definition).into_iter().collect(),
                )
            })
            .collect();
        let unknowns = definitions
            .values()
            .map(|definition| (&definition.name, unknown_sources(definition)))
            .collect();
        let mut pass = Pass {
            through_solves,
            definitions,
            by_text,
            parameters,
            unknowns,
            closures: HashMap::new(),
            none: Closures::default(),
        };
        let order = pass.reached(program);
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

    /// The definitions `program`'s reach through their subs, collections,
    /// connectors and the instances their units make, `program`'s first,
    /// each once.
    fn reached(&self, program: &'d [Definition]) -> Vec<&'d Definition> {
        let mut order: Vec<&Definition> = program.iter().collect();
        let mut seen: HashSet<&DefinitionName> = order.iter().map(|d| &d.name).collect();
        let mut next = 0;
        while let Some(definition) = order.get(next).copied() {
            next += 1;
            let mut targets = Vec::new();
            walk(&definition.members, &mut Vec::new(), &mut |member, _| {
                targets.extend(
                    written_below(member)
                        .into_iter()
                        .filter_map(|below| below.target.and_then(|name| self.target(name))),
                );
                if let DeclaredType::Definition(name) = &member.declared_type {
                    targets.extend(self.target(name));
                }
            });
            for (_, unit) in definition.units.iter() {
                targets.extend(
                    unit.sites
                        .iter()
                        .filter_map(|site| self.target(&site.definition)),
                );
                if let Some(made) = made_value(unit) {
                    targets.extend(self.made_target(&made.definition));
                }
            }
            for target in targets {
                if seen.insert(&target.name) {
                    order.push(target);
                }
            }
        }
        order
    }

    fn closures(&self, definition: &DefinitionName) -> &Closures {
        self.closures.get(definition).unwrap_or(&self.none)
    }

    fn target(&self, name: &DefinitionName) -> Option<&'d Definition> {
        self.definitions.get(name).copied()
    }

    fn made_target(&self, made: &MadeDefinition<'_>) -> Option<&'d Definition> {
        match made {
            MadeDefinition::Bound(name) => self.target(name),
            MadeDefinition::Named(text) => self.by_text.get(*text).copied(),
        }
    }

    fn is_parameter(&self, definition: &Definition, name: &PathName) -> bool {
        self.parameters
            .get(&definition.name)
            .is_some_and(|parameters| parameters.contains(name))
    }

    /// `definition`'s closures, rebuilt from the closures of all.
    fn closures_of_new(&self, definition: &'d Definition) -> Closures {
        let frame = Frame::own(definition);
        let mut fresh = Closures::default();
        let mut counts: HashMap<PathName, Sources> = HashMap::new();
        walk(
            &definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                if let Some(CollectionMember::Count { collection }) = &member.collection {
                    let read = self.units_sources(
                        frame,
                        enclosing.iter().copied().chain(own_units(member)),
                        None,
                        None,
                    );
                    counts.entry(collection.clone()).or_default().extend(read);
                }
            },
        );
        walk(
            &definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                if let Some(name) = &member.name {
                    let guards = enclosing
                        .iter()
                        .copied()
                        .chain(member.guard.and_then(|guard| guard.unit));
                    let mut presence = self.units_sources(frame, guards, None, None);
                    presence.extend(counts.get(name).into_iter().flatten().cloned());
                    let mut value = presence.clone();
                    if member.parameter || member.unknown {
                        value.insert(Source::Member(name.clone()));
                    }
                    value.extend(self.units_sources(frame, member.unit, None, None));
                    value.extend(
                        AutosAt::member(name, &member.constructor_autos).constructor_sources(),
                    );
                    if let Some(At::Auto(_)) = &member.at {
                        fresh.everything.insert(placement_source(name));
                    }
                    fresh.members.entry(name.clone()).or_default().extend(value);
                    fresh
                        .presence
                        .entry(name.clone())
                        .or_default()
                        .extend(presence);
                }
                for below in written_below(member) {
                    let Some(target) = below.target.and_then(|name| self.target(name)) else {
                        continue;
                    };
                    let braces = Frame::braces(target, definition, below.braces);
                    let given = fresh.given.entry(below.key.clone()).or_default();
                    for argument in below.arguments {
                        let read = self.argument_sources(frame, braces, &below.key, argument);
                        given
                            .entry(argument.parameter.clone())
                            .or_default()
                            .extend(read);
                    }
                }
            },
        );
        let mut everything = Sources::new();
        for sources in fresh.members.values() {
            everything.extend(sources.iter().cloned());
        }
        for given in fresh.given.values() {
            for sources in given.values() {
                everything.extend(sources.iter().cloned());
            }
        }
        fresh.everything.extend(everything);
        if self.through_solves {
            self.solve_closures(definition, &mut fresh);
        }
        fresh
    }

    /// What can affect the argument `argument`, written by `own`'s instance
    /// for the instance `key` names, in `own`'s terms: a call-form
    /// argument's units stand in `own`, a braces one's in `braces`, each
    /// read of them taken in `own`'s terms; and the `auto`s written in it.
    fn argument_sources(
        &self,
        own: Frame<'d>,
        braces: Frame<'d>,
        key: &BelowKey,
        argument: &Argument,
    ) -> Sources {
        let mut sources = self.argument_units_sources(own, braces, key, argument);
        let autos = AutosAt::argument(key, argument);
        sources.extend(autos.constructor_sources());
        if argument.unknown {
            sources.insert(autos.whole());
        }
        sources
    }

    /// What can affect what the units of `argument` read, in `own`'s terms.
    fn argument_units_sources(
        &self,
        own: Frame<'d>,
        braces: Frame<'d>,
        key: &BelowKey,
        argument: &Argument,
    ) -> Sources {
        match argument.written {
            ArgumentScope::Call => self.units_sources(own, argument_units(argument), None, None),
            ArgumentScope::Braces => {
                self.units_sources(braces, argument_units(argument), None, Some(key))
            }
        }
    }

    /// `read`, in the terms of an instance of `target` that `owner` writes
    /// at `key`, and of `owner` as the writer of its braces, in `owner`'s
    /// terms: a writer name is what affects that member of `owner`, and a
    /// parameter of `target` what affects the argument written for it. An
    /// unknown of `target` is followed through the solve that decides it,
    /// in the pass that follows solves: to its group's inputs, and to what
    /// the braces written at `key` give that solve. The sources of
    /// `target`'s own are its own, and are dropped.
    fn lifted(
        &self,
        owner: &Definition,
        target: &Definition,
        key: &BelowKey,
        read: &Sources,
    ) -> Sources {
        let read = self.through_solves(target, read);
        let closures = self.closures(&owner.name);
        let given = closures.given.get(key);
        let braces_given = closures
            .braces_given
            .get(key)
            .filter(|_| self.through_solves);
        let mut lifted = Sources::new();
        for source in &read {
            match source {
                Source::Writer(name) => {
                    lifted.extend(closures.members.get(name).into_iter().flatten().cloned());
                }
                Source::Member(parameter) if self.is_parameter(target, parameter) => {
                    lifted.extend(
                        given
                            .and_then(|given| given.get(parameter))
                            .into_iter()
                            .flatten()
                            .cloned(),
                    );
                }
                Source::Member(_) | Source::Auto(_) => {}
            }
            if let Some(found) = braces_given.and_then(|given| given.get(source)) {
                lifted.extend(found.iter().cloned());
            }
        }
        lifted
    }

    /// `read`, in `target`'s terms, with each unknown of `target` it holds
    /// followed through the solve that decides it, in the pass that follows
    /// solves.
    fn through_solves(&self, target: &Definition, read: &Sources) -> Sources {
        let mut expanded = read.clone();
        if self.through_solves {
            let solved = &self.closures(&target.name).solved;
            for source in read {
                expanded.extend(solved.get(source).into_iter().flatten().cloned());
            }
        }
        expanded
    }

    /// What can affect the units `units`, standing in `frame`; `autos` names
    /// the constructor `auto`s they read. With `lift`, the units are a
    /// braces' written at `lift` and the sources are in the writer's terms.
    fn units_sources(
        &self,
        frame: Frame<'d>,
        units: impl IntoIterator<Item = UnitId>,
        autos: Option<&AutosAt<'_>>,
        lift: Option<&BelowKey>,
    ) -> Sources {
        let mut sources = Sources::new();
        let mut lets = HashSet::new();
        for unit in units {
            sources.extend(self.unit_sources(frame, unit, autos, &mut lets, lift));
        }
        sources
    }

    /// What can affect the unit `unit`, standing in `frame`. `lets` holds
    /// the braces `let`s already read, so a ring of them ends.
    fn unit_sources(
        &self,
        frame: Frame<'d>,
        unit: UnitId,
        autos: Option<&AutosAt<'_>>,
        lets: &mut HashSet<PathName>,
        lift: Option<&BelowKey>,
    ) -> Sources {
        let unit = frame.units.get(unit);
        let mut sources = Sources::new();
        for reference in unit
            .references
            .iter()
            .filter(|reference| unit.reads(&reference.id))
        {
            sources.extend(self.reference_sources(
                frame,
                unit,
                &unit.tree,
                reference,
                How { autos, lift },
                lets,
            ));
        }
        sources
    }

    /// What can affect the part `tree` of `unit`'s tree, standing in
    /// `frame`.
    fn tree_sources(
        &self,
        frame: Frame<'d>,
        unit: &Unit,
        tree: &CompiledExpr,
        autos: Option<&AutosAt<'_>>,
        lift: Option<&BelowKey>,
    ) -> Sources {
        let mut sources = Sources::new();
        let mut lets = HashSet::new();
        for id in references_in(tree) {
            if let Some(reference) = unit.references.get(id)
                && unit.reads(id)
            {
                sources.extend(self.reference_sources(
                    frame,
                    unit,
                    tree,
                    reference,
                    How { autos, lift },
                    &mut lets,
                ));
            }
        }
        sources
    }

    /// What can affect what `unit`, standing in `frame`, reads as
    /// `reference` in `tree`, its tree or a part of it: a structure value
    /// read only through member reads is read at those members. With
    /// `lift`, in the writer's terms: a read of the writer is taken there
    /// whole path and all, and a read of the instance is lifted.
    fn reference_sources(
        &self,
        frame: Frame<'d>,
        unit: &Unit,
        tree: &CompiledExpr,
        reference: &Reference,
        how: How<'_>,
        lets: &mut HashSet<PathName>,
    ) -> Sources {
        let How { autos, lift } = how;
        let unseen = unit
            .references
            .iter()
            .any(|reference| reference.root == ReferenceRoot::Element);
        let whole = unseen || matches!(reference.read, ReferenceRead::Query(_));
        match (
            &reference.read,
            &reference.root,
            reference.steps.split_first(),
        ) {
            (ReferenceRead::ArgumentUnknown { .. }, _, _) => autos
                .and_then(|autos| autos.of_reference(unit, reference))
                .into_iter()
                .collect(),
            (_, ReferenceRoot::Instance, Some((PathStep::Braces, rest))) => {
                self.braces_let_sources(frame, rest, lets, lift)
            }
            (_, ReferenceRoot::Instance, _) => {
                let read = self.instance_sources(frame.instance, tree, reference, whole);
                self.in_terms(frame, lift, &read)
            }
            (_, ReferenceRoot::Writer, _) => match (frame.writer, lift) {
                (Some(writer), Some(_)) => self.instance_sources(writer, tree, reference, whole),
                (Some(writer), None) => writer_names(writer, &reference.steps),
                (None, _) => Sources::new(),
            },
            (_, ReferenceRoot::Element | ReferenceRoot::Subject(_), _) => Sources::new(),
        }
    }

    /// What can affect what `reference`, of `tree`, reads of an instance of
    /// `definition` by the reference's steps, in its terms.
    fn instance_sources(
        &self,
        definition: &'d Definition,
        tree: &CompiledExpr,
        reference: &Reference,
        whole: bool,
    ) -> Sources {
        if reference.read != ReferenceRead::Value || whole {
            return self.classified(definition, &reference.steps, whole);
        }
        match member_reads(tree, &reference.id).filter(|chains| !chains.is_empty()) {
            Some(chains) => chains
                .iter()
                .flat_map(|chain| {
                    let steps: Vec<PathStep> = reference
                        .steps
                        .iter()
                        .cloned()
                        .chain(chain.iter().cloned().map(PathStep::Member))
                        .collect();
                    self.classified(definition, &steps, false)
                })
                .collect(),
            None => self.classified(definition, &reference.steps, false),
        }
    }

    /// `read`, in the terms of `frame`'s instance, in the writer's terms
    /// where `lift` names the braces' place.
    fn in_terms(&self, frame: Frame<'d>, lift: Option<&BelowKey>, read: &Sources) -> Sources {
        match (lift, frame.writer) {
            (Some(key), Some(writer)) => self.lifted(writer, frame.instance, key, read),
            _ => read.clone(),
        }
    }

    /// What can affect the `let` the steps `steps` name, of the braces of
    /// `frame`.
    fn braces_let_sources(
        &self,
        frame: Frame<'d>,
        steps: &[PathStep],
        lets: &mut HashSet<PathName>,
        lift: Option<&BelowKey>,
    ) -> Sources {
        let (Some(PathStep::Member(name)), Some(braces)) = (steps.first(), frame.braces) else {
            return Sources::new();
        };
        if !lets.insert(name.clone()) {
            return Sources::new();
        }
        let mut sources = Sources::new();
        for member in named(braces, name) {
            for unit in own_units(member) {
                sources.extend(self.unit_sources(frame, unit, None, lets, lift));
            }
        }
        sources
    }

    /// What can affect the steps `steps` of an instance of `definition`, in
    /// its terms; `whole` reads a sub, a collection or a value they reach
    /// whole.
    fn classified(&self, definition: &'d Definition, steps: &[PathStep], whole: bool) -> Sources {
        let closures = self.closures(&definition.name);
        let (name, rest) = match steps.split_first() {
            Some((PathStep::Member(name) | PathStep::Count(name), rest)) => (name, rest),
            _ => return closures.everything.clone(),
        };
        let Some(value) = closures.members.get(name) else {
            return closures.everything.clone();
        };
        if !matches!(steps.first(), Some(PathStep::Member(_))) || rest.is_empty() {
            return value.clone();
        }
        let mut sources = closures.presence.get(name).cloned().unwrap_or_default();
        for member in named(&definition.members, name) {
            match self.member_read(definition, member, rest, whole) {
                Some(read) => sources.extend(read),
                None => sources.extend(value.iter().cloned()),
            }
        }
        sources
    }

    /// What can affect the steps `rest` into what the member `member` of
    /// `definition` holds, in `definition`'s terms: into the instances it
    /// writes, or into the structure value it is, member by member; `None`
    /// where the pass cannot see into it, whose reader then reads the
    /// member whole.
    fn member_read(
        &self,
        definition: &'d Definition,
        member: &'d Member,
        rest: &[PathStep],
        whole: bool,
    ) -> Option<Sources> {
        let written = written_instances(member);
        if !written.is_empty() {
            let DeclaredType::Definition(name) = &member.declared_type else {
                return None;
            };
            let target = self.target(name)?;
            let (key, rest) = match rest.split_first() {
                Some((PathStep::Element(PathElement::Key(key)), rest)) if !whole => {
                    (Some(key), rest)
                }
                Some((PathStep::Element(_), rest)) => (None, rest),
                _ => (None, rest),
            };
            let inner = if whole || rest.is_empty() {
                self.every_parameter(target)
            } else {
                self.classified(target, rest, false)
            };
            let mut sources = Sources::new();
            for written in written {
                if key.is_some() && written.holder.key.as_ref() != key {
                    continue;
                }
                let below = BelowKey::Written(written.holder);
                sources.extend(self.lifted(definition, target, &below, &inner));
            }
            return Some(sources);
        }
        if member.kind == MemberKind::Collection {
            return Some(Sources::new());
        }
        if member.parameter || whole || !matches!(rest.first(), Some(PathStep::Member(_))) {
            return None;
        }
        let name = member.name.as_ref()?;
        let unit = definition.units.get(member.unit?);
        let made = made_value(unit)?;
        let target = self.made_target(&made.definition)?;
        let inner = self.through_solves(target, &self.classified(target, rest, false));
        let autos = AutosAt::member(name, &member.constructor_autos);
        let frame = Frame::own(definition);
        let mut sources = Sources::new();
        for (parameter, given) in &made.arguments {
            if self.is_parameter(target, parameter)
                && inner.contains(&Source::Member(parameter.clone()))
            {
                for tree in given {
                    sources.extend(self.tree_sources(frame, unit, tree, Some(&autos), None));
                }
            }
        }
        Some(sources)
    }

    /// Each parameter of `definition`, as a source of its own.
    fn every_parameter(&self, definition: &Definition) -> Sources {
        self.parameters
            .get(&definition.name)
            .into_iter()
            .flatten()
            .map(|parameter| Source::Member(parameter.clone()))
            .collect()
    }

    /// What can affect each constraint of `table`, in `frame`, in the
    /// instance's numbering; with `lift`, in the writer's terms.
    fn table_constraints(
        &self,
        frame: Frame<'d>,
        table: &'d MemberTable,
        lift: Option<&BelowKey>,
    ) -> Vec<Sources> {
        let mut constraints = Vec::new();
        walk(table, &mut Vec::new(), &mut |member, enclosing| {
            if member.kind.gives_verdict() {
                constraints.push(self.constraint_sources(frame, member, enclosing, lift));
            }
        });
        constraints
    }

    /// What can affect the constraint `member`, written in `frame` under the
    /// guards `enclosing`: its guards, its expression, an applied
    /// definition's arguments, and what a forall block ranges over; every
    /// source of the table where it has no unit. With `lift`, in the
    /// writer's terms.
    fn constraint_sources(
        &self,
        frame: Frame<'d>,
        member: &Member,
        enclosing: &[UnitId],
        lift: Option<&BelowKey>,
    ) -> Sources {
        let arguments = member.arguments.iter().flat_map(argument_units);
        let units = enclosing
            .iter()
            .copied()
            .chain(own_units(member))
            .chain(arguments);
        let mut sources = self.units_sources(frame, units, None, lift);
        match &member.collection {
            Some(CollectionMember::Forall {
                over: Some(ForallOver::Values(unit)),
            }) => {
                sources.extend(self.units_sources(frame, [*unit], None, lift));
            }
            Some(CollectionMember::Forall {
                over: Some(ForallOver::Collection { root, steps }),
            }) => match (root, frame.writer) {
                (CollectionRoot::Instance, _) => {
                    let read = self.classified(frame.instance, steps, true);
                    sources.extend(self.in_terms(frame, lift, &read));
                }
                (CollectionRoot::Writer, Some(writer)) => {
                    sources.extend(self.writer_read(writer, steps, lift));
                }
                (CollectionRoot::Writer, None) => {}
            },
            _ => {}
        }
        if member.kind == MemberKind::Constraint && member.unit.is_none() && !member.rejected {
            let everything = &self.closures(&frame.instance.name).everything;
            sources.extend(self.in_terms(frame, lift, everything));
            if let Some(writer) = frame.writer {
                sources.extend(self.writer_read(writer, &[], lift));
            }
        }
        sources
    }

    /// What a read of `writer` by the steps `steps`, read whole, can be
    /// affected by: in `writer`'s own terms with `lift`; otherwise as the
    /// names of the writer it reads.
    fn writer_read(
        &self,
        writer: &'d Definition,
        steps: &[PathStep],
        lift: Option<&BelowKey>,
    ) -> Sources {
        match lift {
            Some(_) => self.classified(writer, steps, true),
            None => writer_names(writer, steps),
        }
    }

    /// The own constraints of `definition` each of its parameters can
    /// affect: by reading it, or, in the pass that follows solves, by
    /// reading an unknown of the instance whose solve it is given.
    fn parameter_reach(&self, definition: &'d Definition) -> HashMap<PathName, Vec<u64>> {
        let constraints: Vec<Sources> = self
            .table_constraints(Frame::own(definition), &definition.members, None)
            .iter()
            .map(|read| self.through_solves(definition, read))
            .collect();
        self.parameters
            .get(&definition.name)
            .into_iter()
            .flatten()
            .map(|parameter| {
                let source = Source::Member(parameter.clone());
                (parameter.clone(), numbers_holding(&constraints, &source))
            })
            .collect()
    }

    /// The instances one level below `definition`'s own table, in table
    /// order, as its sources reach them.
    fn below_instances(&self, definition: &'d Definition) -> Vec<BelowInstance<'d>> {
        let frame = Frame::own(definition);
        let closures = self.closures(&definition.name);
        let mut found = Vec::new();
        walk(
            &definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                let presence = match member.name.as_ref() {
                    Some(name) => closures.presence.get(name).cloned().unwrap_or_default(),
                    None => {
                        let guards = enclosing
                            .iter()
                            .copied()
                            .chain(member.guard.and_then(|guard| guard.unit));
                        self.units_sources(frame, guards, None, None)
                    }
                };
                for below in written_below(member) {
                    found.push(self.written_instance(definition, &below, &presence));
                }
                if let (Some(name), Some(unit)) = (&member.name, member.unit)
                    && !member.kind.gives_verdict()
                {
                    found.extend(self.made_instances(definition, member, name, unit, &presence));
                }
                if let (Some(CollectionMember::List), Some(name)) =
                    (&member.collection, &member.name)
                {
                    found.push(BelowInstance {
                        steps: vec![PathStep::Member(name.clone())],
                        target: None,
                        whole: closures.members.get(name).cloned().unwrap_or_default(),
                        inputs: Vec::new(),
                        braces: Vec::new(),
                    });
                }
            },
        );
        found
    }

    /// The instance `below` of `definition`'s, present under `presence`.
    fn written_instance(
        &self,
        definition: &'d Definition,
        below: &WrittenBelow<'d>,
        presence: &Sources,
    ) -> BelowInstance<'d> {
        let closures = self.closures(&definition.name);
        let given = closures.given.get(&below.key);
        let steps = below.key.steps();
        let Some(target) = below.target.and_then(|name| self.target(name)) else {
            let mut whole = presence.clone();
            for sources in given.into_iter().flat_map(HashMap::values) {
                whole.extend(sources.iter().cloned());
            }
            return BelowInstance {
                steps,
                target: None,
                whole,
                inputs: Vec::new(),
                braces: Vec::new(),
            };
        };
        let reach = self.parameter_reach(target);
        let inputs = given
            .into_iter()
            .flatten()
            .map(|(parameter, sources)| {
                let constraints = reach.get(parameter).cloned().unwrap_or_default();
                (parameter.clone(), sources.clone(), constraints)
            })
            .collect();
        let braces = below
            .braces
            .map(|table| {
                let frame = Frame::braces(target, definition, Some(table));
                self.table_constraints(frame, table, Some(&below.key))
            })
            .unwrap_or_default();
        BelowInstance {
            steps,
            target: Some(target),
            whole: presence.clone(),
            inputs,
            braces,
        }
    }

    /// The instances the unit `unit` of `definition`'s member `member`,
    /// called `name`, makes: the one it is, member by member, where the pass
    /// sees the constructor call; each other site whole; and where it sees
    /// none, every instance at or below the member whole.
    fn made_instances(
        &self,
        definition: &'d Definition,
        member: &'d Member,
        name: &PathName,
        unit: UnitId,
        presence: &Sources,
    ) -> Vec<BelowInstance<'d>> {
        let frame = Frame::own(definition);
        let unit = definition.units.get(unit);
        let made = (!member.parameter)
            .then(|| made_value(unit))
            .flatten()
            .and_then(|made| Some((self.made_target(&made.definition)?, made)));
        let Some((target, made)) = made else {
            if !unit.may_make_instances() {
                return Vec::new();
            }
            let mut whole = presence.clone();
            whole.extend(self.unit_sources(
                frame,
                unit_id(member),
                None,
                &mut HashSet::new(),
                None,
            ));
            return vec![BelowInstance {
                steps: vec![PathStep::Member(name.clone())],
                target: None,
                whole,
                inputs: Vec::new(),
                braces: Vec::new(),
            }];
        };
        let autos = AutosAt::member(name, &member.constructor_autos);
        let reach = self.parameter_reach(target);
        let inputs = made
            .arguments
            .iter()
            .map(|(parameter, given)| {
                let mut sources = Sources::new();
                for tree in given {
                    sources.extend(self.tree_sources(frame, unit, tree, Some(&autos), None));
                }
                let constraints = reach.get(parameter).cloned().unwrap_or_default();
                (parameter.clone(), sources, constraints)
            })
            .collect();
        let mut found = vec![BelowInstance {
            steps: vec![
                PathStep::Member(name.clone()),
                PathStep::Made(made.chain.clone()),
            ],
            target: Some(target),
            whole: presence.clone(),
            inputs,
            braces: Vec::new(),
        }];
        let others: Vec<_> = unit
            .sites
            .iter()
            .filter_map(|site| site.chain.clone())
            .filter(|chain| chain != &made.chain)
            .collect();
        if !others.is_empty() {
            let mut whole = presence.clone();
            whole.extend(self.unit_sources(
                frame,
                unit_id(member),
                Some(&autos),
                &mut HashSet::new(),
                None,
            ));
            found.extend(others.into_iter().map(|chain| BelowInstance {
                steps: vec![PathStep::Member(name.clone()), PathStep::Made(chain)],
                target: None,
                whole: whole.clone(),
                inputs: Vec::new(),
                braces: Vec::new(),
            }));
        }
        found
    }

    /// What `definition`'s tables' sources affect; `direct` is the pass
    /// that leaves out the edges through a solve.
    fn recorded(&self, definition: &'d Definition, direct: &Pass<'d>) -> Recorded {
        let frame = Frame::own(definition);
        let constraints = self.table_constraints(frame, &definition.members, None);
        let through: Vec<Sources> = constraints
            .iter()
            .map(|read| self.through_solves(definition, read))
            .collect();
        let below = self.below_instances(definition);
        let order = own_sources(definition);
        let own = TableAffects {
            sources: order
                .iter()
                .map(|source| {
                    let constraints = match source {
                        Source::Member(name) if self.is_parameter(definition, name) => &through,
                        _ => &constraints,
                    };
                    SourceAffects {
                        reach: reach_of(source, constraints, &below),
                        source: source.clone(),
                    }
                })
                .collect(),
            solved: self.solved_record(definition, &order),
            ties: self.ties_record(definition),
            below_ties: below
                .iter()
                .filter_map(|instance| {
                    let classes = self.classes_record(instance.target?, 1);
                    (!classes.is_empty()).then(|| BelowTies {
                        steps: instance.steps.clone(),
                        classes,
                    })
                })
                .collect(),
            objectives: self.objectives_record(
                frame,
                TermFrame::own(definition),
                &definition.members,
                direct,
                &order,
            ),
            guards: self.guards_record(frame, &definition.members, &[], &order),
            arguments: direct.argument_reads(definition, &order),
        };
        let braces = braces_tables(&definition.members)
            .into_iter()
            .map(|(_, written)| {
                let table = written
                    .braces
                    .expect("braces_tables lists only braces written");
                let DeclaredType::Definition(name) = written.target else {
                    return TableAffects::default();
                };
                let Some(target) = self.target(name) else {
                    return TableAffects::default();
                };
                let frame = Frame::braces(target, definition, Some(table));
                let constraints = self.table_constraints(frame, table, None);
                let mut sources = named_sources(target);
                walk(&definition.members, &mut Vec::new(), &mut |member, _| {
                    if let Some(name) = &member.name {
                        let writer = Source::Writer(name.clone());
                        if !sources.contains(&writer)
                            && constraints.iter().any(|read| read.contains(&writer))
                        {
                            sources.push(writer);
                        }
                    }
                });
                TableAffects {
                    sources: sources
                        .iter()
                        .map(|source| SourceAffects {
                            reach: reach_of(source, &constraints, &[]),
                            source: source.clone(),
                        })
                        .collect(),
                    solved: Vec::new(),
                    ties: Vec::new(),
                    below_ties: Vec::new(),
                    objectives: self.objectives_record(
                        frame,
                        TermFrame::braces(target, table, definition),
                        table,
                        direct,
                        &sources,
                    ),
                    guards: self.guards_record(frame, table, written.arguments, &sources),
                    arguments: Vec::new(),
                }
            })
            .collect();
        Recorded { own, braces }
    }
}

/// The unit of `member`'s own expression.
fn unit_id(member: &Member) -> UnitId {
    member
        .unit
        .expect("a member whose unit makes instances has a unit")
}

/// The names of `writer`'s members that a read of the steps `steps` from
/// it reads, by the first step; every member, where there is none.
fn writer_names(writer: &Definition, steps: &[PathStep]) -> Sources {
    match steps.first() {
        Some(PathStep::Member(name) | PathStep::Count(name)) => {
            [Source::Writer(name.clone())].into_iter().collect()
        }
        _ => {
            let mut names = Sources::new();
            walk(&writer.members, &mut Vec::new(), &mut |member, _| {
                names.extend(member.name.clone().map(Source::Writer));
            });
            names
        }
    }
}

/// The numbers of the constraints of `constraints` `source` can affect.
fn numbers_holding(constraints: &[Sources], source: &Source) -> Vec<u64> {
    (0u64..)
        .zip(constraints)
        .filter(|(_, read)| read.contains(source))
        .map(|(number, _)| number)
        .collect()
}

/// What `source` can affect, of the constraints `constraints` and the
/// instances below `below`.
fn reach_of(source: &Source, constraints: &[Sources], below: &[BelowInstance]) -> Reach {
    Reach {
        constraints: numbers_holding(constraints, source),
        below: below
            .iter()
            .filter_map(|instance| {
                let reached = reached_at(source, instance)?;
                Some(BelowReach {
                    steps: instance.steps.clone(),
                    reached,
                })
            })
            .collect(),
    }
}

/// How `source` reaches `instance`; `None` where it does not.
fn reached_at(source: &Source, instance: &BelowInstance) -> Option<Reached> {
    if instance.whole.contains(source) {
        return Some(Reached::Whole);
    }
    let mut inputs = Names::default();
    let mut constraints = BTreeSet::new();
    for (parameter, sources, reach) in &instance.inputs {
        if sources.contains(source) {
            inputs.insert(parameter);
            constraints.extend(reach.iter().copied());
        }
    }
    let braces_constraints = numbers_holding(&instance.braces, source);
    (!inputs.is_empty() || !braces_constraints.is_empty()).then(|| {
        Reached::Inputs(InputsReached {
            inputs,
            constraints: constraints.into_iter().collect(),
            braces_constraints,
        })
    })
}

/// The sources of `definition`'s own table, in the order its walk first
/// meets them: its named unknowns and parameters, the constructor `auto`s
/// rule F anchors at its members, its subs' placements written `at auto`,
/// and the `auto`s written as its subs', keyed entries' and connectors'
/// arguments.
fn own_sources(definition: &Definition) -> Vec<Source> {
    let mut sources: Vec<Source> = Vec::new();
    let mut push = |source: Source| {
        if !sources.contains(&source) {
            sources.push(source);
        }
    };
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if let Some(name) = &member.name {
            if member.parameter || member.unknown {
                push(Source::Member(name.clone()));
            }
            AutosAt::member(name, &member.constructor_autos)
                .constructor_sources()
                .for_each(&mut push);
            if let Some(At::Auto(_)) = &member.at {
                push(placement_source(name));
            }
        }
        for below in written_below(member) {
            for argument in below.arguments {
                let autos = AutosAt::argument(&below.key, argument);
                if argument.unknown {
                    push(autos.whole());
                }
                autos.constructor_sources().for_each(&mut push);
            }
        }
    });
    sources
}

/// The unknowns of `definition`'s instances, as sources of its own: its
/// named unknowns, and every `auto` rule F anchors at it.
fn unknown_sources(definition: &Definition) -> Sources {
    let mut names = HashSet::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if member.unknown
            && let Some(name) = &member.name
        {
            names.insert(name.clone());
        }
    });
    own_sources(definition)
        .into_iter()
        .filter(|source| match source {
            Source::Member(name) => names.contains(name),
            Source::Auto(_) => true,
            Source::Writer(_) => false,
        })
        .collect()
}

/// The named sources of `definition`: its named unknowns and parameters, in
/// walk order, which its braces read bare.
fn named_sources(definition: &Definition) -> Vec<Source> {
    let mut sources: Vec<Source> = Vec::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if let Some(name) = &member.name
            && (member.parameter || member.unknown)
        {
            let source = Source::Member(name.clone());
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
    });
    sources
}

mod summaries;

#[cfg(test)]
mod tests;
