//! The deep summaries of a definition that a problem cannot read from its
//! children (PRD 5.3, leaf γ₁ #11836): what each unknown's own solve is
//! given, which of the definition's inputs some link inside reads together
//! at any depth, each objective's terms and what it reads directly, each
//! guard's sources, and what each written argument reads of unknowns.
//!
//! A link is a constraint that counts, or one term of an objective
//! (specification 1, "Link"): the table's own, and, one level below, each
//! tie class of an instance's inputs lifted onto what is written for them,
//! each constraint and objective term of the braces written for it, and an
//! instance reached whole. The links' sources fall into groups; an unknown
//! is given the inputs of its group, and inputs in one group are tied. All
//! of it only grows with the closures, so the fixpoint still ends.

use std::collections::HashSet;
use std::hash::Hash;

use reify_core::{PathName, PathStep};
use reify_ir::CompiledExpr;

use super::{BelowKey, Closures, Pass, Sources, own_sources, written_below};
use crate::definition_list::Definition;
use crate::guard::Guard;
use crate::made_reads::{made_value, member_reads, references_in};
use crate::member_kind::MemberKind;
use crate::member_table::{DeclaredType, Member, MemberTable};
use crate::objective_terms::{self, Located, Term, TermFrame, TermUnits};
use crate::reference_table::{Reference, ReferenceRead, ReferenceRoot};
use crate::table_affects::{
    ArgumentReads, GuardAffects, ObjectiveAffects, SolvedUnknown, Source, TermAffects,
    UnknownsRead, WrittenValue,
};
use crate::table_reads::Names;
use crate::table_walk::{Frame, braces_tables, named, own_units, walk, written_instances};
use crate::unit::{Argument, ArgumentScope, Unit};
use crate::unit_id::UnitId;

impl<'d> Pass<'d> {
    /// Adds to `fresh` what the links of `definition` say of its unknowns'
    /// solves and its inputs' ties, and what the braces it writes give the
    /// solves of the instances below them.
    pub(super) fn solve_closures(&self, definition: &'d Definition, fresh: &mut Closures) {
        let unknowns = self.unknowns_of(definition);
        for group in components(self.links(definition)) {
            for source in group.iter().filter(|source| unknowns.contains(*source)) {
                fresh
                    .solved
                    .entry(source.clone())
                    .or_default()
                    .extend(group.iter().cloned());
            }
            let inputs: HashSet<PathName> = group
                .iter()
                .filter_map(|source| match source {
                    Source::Member(name) if self.is_parameter(definition, name) => {
                        Some(name.clone())
                    }
                    _ => None,
                })
                .collect();
            for input in &inputs {
                fresh
                    .tied
                    .entry(input.clone())
                    .or_default()
                    .extend(inputs.iter().cloned());
            }
        }
        for (_, written) in braces_tables(&definition.members) {
            let (Some(table), DeclaredType::Definition(name)) = (written.braces, written.target)
            else {
                continue;
            };
            let Some(target) = self.target(name) else {
                continue;
            };
            let frame = Frame::braces(target, definition, Some(table));
            let term_frame = TermFrame::braces(target, table, definition);
            let key = BelowKey::Written(written.holder.clone());
            let mut links: Vec<(Sources, Sources)> = Vec::new();
            walk(table, &mut Vec::new(), &mut |member, enclosing| {
                if member.kind.gives_verdict() {
                    links.push((
                        self.constraint_sources(frame, member, enclosing, None),
                        self.constraint_sources(frame, member, enclosing, Some(&key)),
                    ));
                }
                if member.objective.is_some() {
                    let raw = self.objective_terms(frame, term_frame, member, enclosing, None);
                    let lifted =
                        self.objective_terms(frame, term_frame, member, enclosing, Some(&key));
                    links.extend(
                        raw.into_iter()
                            .zip(lifted)
                            .map(|((_, raw), (_, lifted))| (raw, lifted)),
                    );
                }
            });
            let target_unknowns = self.unknowns_of(target);
            let given = fresh.braces_given.entry(key).or_default();
            for (raw, lifted) in links {
                for unknown in raw
                    .iter()
                    .filter(|source| target_unknowns.contains(*source))
                {
                    given
                        .entry(unknown.clone())
                        .or_default()
                        .extend(lifted.iter().cloned());
                }
            }
        }
    }

    fn unknowns_of(&self, definition: &Definition) -> &Sources {
        self.unknowns
            .get(&definition.name)
            .expect("every definition the pass reaches has its unknowns listed")
    }

    /// The source sets of `definition`'s links, in its terms: its own
    /// constraints and objective terms, and each link one level below.
    fn links(&self, definition: &'d Definition) -> Vec<Sources> {
        let frame = Frame::own(definition);
        let mut links = self.table_constraints(frame, &definition.members, None);
        walk(
            &definition.members,
            &mut Vec::new(),
            &mut |member, enclosing| {
                if member.objective.is_some() {
                    let terms = self.objective_terms(
                        frame,
                        TermFrame::own(definition),
                        member,
                        enclosing,
                        None,
                    );
                    links.extend(terms.into_iter().map(|(_, sources)| sources));
                }
            },
        );
        for below in self.below_instances(definition) {
            let Some(target) = below.target else {
                let mut whole = below.whole;
                for (_, sources, _) in below.inputs {
                    whole.extend(sources);
                }
                for sources in below.braces {
                    whole.extend(sources);
                }
                links.push(whole);
                continue;
            };
            links.push(below.whole.clone());
            for class in self.classes(target) {
                let mut link = below.whole.clone();
                for (parameter, sources, _) in &below.inputs {
                    if class.contains(parameter) {
                        link.extend(sources.iter().cloned());
                    }
                }
                links.push(link);
            }
            for constraint in below.braces {
                let mut link = constraint;
                link.extend(below.whole.iter().cloned());
                links.push(link);
            }
        }
        for (_, written) in braces_tables(&definition.members) {
            let (Some(table), DeclaredType::Definition(name)) = (written.braces, written.target)
            else {
                continue;
            };
            let Some(target) = self.target(name) else {
                continue;
            };
            let frame = Frame::braces(target, definition, Some(table));
            let term_frame = TermFrame::braces(target, table, definition);
            let key = BelowKey::Written(written.holder.clone());
            walk(table, &mut Vec::new(), &mut |member, enclosing| {
                if member.objective.is_some() {
                    let terms =
                        self.objective_terms(frame, term_frame, member, enclosing, Some(&key));
                    links.extend(terms.into_iter().map(|(_, sources)| sources));
                }
            });
        }
        links
    }

    /// The tie classes of `definition`'s parameters, one-member classes
    /// included: each parameter some link inside can be affected by, with
    /// those it shares a group with.
    fn classes(&self, definition: &Definition) -> Vec<HashSet<PathName>> {
        components(self.closures(&definition.name).tied.values().cloned())
    }

    /// The terms of the objective `member`, written in `frame` under the
    /// guards `enclosing`, each with what can affect it: its place, its
    /// constant factors, and the guards it is under. A factor is constant
    /// when no unknown of the frame's instance can affect it. With `lift`,
    /// the sources are in the writer's terms.
    fn objective_terms(
        &self,
        frame: Frame<'d>,
        term_frame: TermFrame<'d>,
        member: &Member,
        enclosing: &[UnitId],
        lift: Option<&BelowKey>,
    ) -> Vec<(Term, Sources)> {
        let Some(unit) = member.unit else {
            return Vec::new();
        };
        let guards = self.units_sources(
            frame,
            enclosing
                .iter()
                .copied()
                .chain(member.guard.and_then(|guard| guard.unit)),
            None,
            lift,
        );
        let unknowns = self.unknowns_of(frame.instance);
        let constant = |at: &Located| {
            self.located_sources(frame, term_frame, at, None)
                .is_disjoint(unknowns)
        };
        objective_terms::terms(unit, term_frame, &constant)
            .into_iter()
            .map(|term| {
                let mut sources = guards.clone();
                sources.extend(self.located_sources(frame, term_frame, &term.at, lift));
                for factor in &term.factors {
                    sources.extend(self.located_sources(frame, term_frame, &factor.at, lift));
                }
                (term, sources)
            })
            .collect()
    }

    /// What can affect the subexpression `at`, located in `term_frame`,
    /// in the terms of `frame`, or of its writer with `lift`.
    fn located_sources(
        &self,
        frame: Frame<'d>,
        term_frame: TermFrame<'d>,
        at: &Located,
        lift: Option<&BelowKey>,
    ) -> Sources {
        let unit = at.unit(term_frame);
        let tree = at.expr(term_frame);
        match (at.units, frame.writer) {
            (TermUnits::Writer, _) | (TermUnits::Instance, None) => {
                self.tree_sources(frame, unit, tree, None, lift)
            }
            (TermUnits::Instance, Some(_)) => {
                let read =
                    self.tree_sources(Frame::own(term_frame.instance), unit, tree, None, None);
                self.in_terms(frame, lift, &read)
            }
        }
    }

    /// Each unknown of `definition`, with the parameters its solve is
    /// given.
    pub(super) fn solved_record(
        &self,
        definition: &Definition,
        order: &[Source],
    ) -> Vec<SolvedUnknown> {
        let unknowns = self.unknowns_of(definition);
        let solved = &self.closures(&definition.name).solved;
        order
            .iter()
            .filter(|source| unknowns.contains(*source))
            .map(|unknown| {
                let given: Sources = solved
                    .get(unknown)
                    .into_iter()
                    .flatten()
                    .filter(|source| {
                        *source != unknown
                            && matches!(source, Source::Member(name)
                                if self.is_parameter(definition, name))
                    })
                    .cloned()
                    .collect();
                SolvedUnknown {
                    unknown: unknown.clone(),
                    given: ordered(&given, order),
                }
            })
            .collect()
    }

    /// The tie classes of `definition`'s parameters that tie two or more,
    /// by their first name.
    pub(super) fn ties_record(&self, definition: &Definition) -> Vec<Names> {
        self.classes_record(definition, 2)
    }

    /// The tie classes of `definition`'s parameters of `least` names or
    /// more, by their first name.
    pub(super) fn classes_record(&self, definition: &Definition, least: usize) -> Vec<Names> {
        let mut ties: Vec<Names> = self
            .classes(definition)
            .into_iter()
            .filter(|class| class.len() >= least)
            .map(|class| {
                let mut names = Names::default();
                for name in &class {
                    names.insert(name);
                }
                names
            })
            .collect();
        ties.sort_by(|a, b| {
            let first = |names: &Names| names.iter().next().map(|name| name.as_str().to_owned());
            first(a).cmp(&first(b))
        });
        ties
    }

    /// Each objective of `table`, standing in `frame`: its terms, and what
    /// reads it directly, by `direct`.
    pub(super) fn objectives_record(
        &self,
        frame: Frame<'d>,
        term_frame: TermFrame<'d>,
        table: &'d MemberTable,
        direct: &Pass<'d>,
        order: &[Source],
    ) -> Vec<ObjectiveAffects> {
        let mut found = Vec::new();
        walk(table, &mut Vec::new(), &mut |member, enclosing| {
            if member.objective.is_none() {
                return;
            }
            let terms = self
                .objective_terms(frame, term_frame, member, enclosing, None)
                .into_iter()
                .map(|(term, sources)| TermAffects {
                    term,
                    sources: ordered(&sources, order),
                })
                .collect();
            let units = enclosing.iter().copied().chain(own_units(member));
            let mut read = direct.units_sources(frame, units, None, None);
            if member.unit.is_none() {
                read.extend(self.everything_of(frame));
            }
            found.push(ObjectiveAffects {
                terms,
                reads_directly: ordered(&read, order),
            });
        });
        found
    }

    /// Every source of `frame`'s table: what a thing the pass cannot see
    /// into is affected by.
    fn everything_of(&self, frame: Frame<'d>) -> Sources {
        let mut everything = self.closures(&frame.instance.name).everything.clone();
        if let Some(writer) = frame.writer {
            everything.extend(super::writer_names(writer, &[]));
        }
        everything
    }

    /// Each guard of `table`, standing in `frame`, and of the braces
    /// arguments `arguments` written with it, by ascending number.
    pub(super) fn guards_record(
        &self,
        frame: Frame<'d>,
        table: &'d MemberTable,
        arguments: &[Argument],
        order: &[Source],
    ) -> Vec<GuardAffects> {
        let mut found: Vec<(u64, Sources)> = Vec::new();
        let mut add = |guard: Option<Guard>| {
            let Some(guard) = guard else {
                return;
            };
            let sources = match guard.unit {
                Some(unit) => self.units_sources(frame, [unit], None, None),
                None => self.everything_of(frame),
            };
            match found.iter_mut().find(|(index, _)| *index == guard.index) {
                Some((_, held)) => held.extend(sources),
                None => found.push((guard.index, sources)),
            }
        };
        walk(table, &mut Vec::new(), &mut |member, _| add(member.guard));
        for argument in arguments
            .iter()
            .filter(|argument| argument.written == ArgumentScope::Braces)
        {
            add(argument.guard);
        }
        found.sort_by_key(|(index, _)| *index);
        found
            .into_iter()
            .map(|(index, sources)| GuardAffects {
                index,
                sources: ordered(&sources, order),
            })
            .collect()
    }

    /// What each argument `definition` writes, and each of its names a
    /// constraint of the braces it writes reads, reads of unknowns; in the
    /// pass that leaves out the edges through a solve.
    pub(super) fn argument_reads(
        &self,
        definition: &'d Definition,
        order: &[Source],
    ) -> Vec<ArgumentReads> {
        let frame = Frame::own(definition);
        let unknowns = self.unknowns_of(definition);
        let own = |read: Sources| -> Vec<Source> {
            let read: Sources = read.intersection(unknowns).cloned().collect();
            ordered(&read, order)
        };
        let mut found = Vec::new();
        walk(&definition.members, &mut Vec::new(), &mut |member, _| {
            for below in written_below(member) {
                let target = below.target.and_then(|name| self.target(name));
                let steps = below.key.steps();
                for argument in below.arguments {
                    let Some(unit) = argument.unit else {
                        continue;
                    };
                    let (read_frame, lift) = match (argument.written, target) {
                        (ArgumentScope::Call, _) => (frame, None),
                        (ArgumentScope::Braces, Some(target)) => (
                            Frame::braces(target, definition, below.braces),
                            Some(&below.key),
                        ),
                        (ArgumentScope::Braces, None) => continue,
                    };
                    let mut reads = BelowReads::default();
                    let read_unit = read_frame.units.get(unit);
                    self.unknown_reads(
                        read_frame,
                        Some(&below.key),
                        read_unit,
                        &read_unit.tree,
                        &mut reads,
                        &mut HashSet::new(),
                    );
                    found.push(ArgumentReads {
                        read: WrittenValue::Argument {
                            steps: steps.clone(),
                            parameter: argument.parameter.clone(),
                        },
                        own: own(self.units_sources(read_frame, [unit], None, lift)),
                        below: reads.listed(),
                    });
                }
                if let (Some(table), Some(target)) = (below.braces, target) {
                    let braces = Frame::braces(target, definition, Some(table));
                    let mut names: Vec<PathName> = Vec::new();
                    for read in self.table_constraints(braces, table, None) {
                        for source in read {
                            if let Source::Writer(name) = source
                                && !names.contains(&name)
                            {
                                names.push(name);
                            }
                        }
                    }
                    names.sort_by(|a, b| a.as_str().cmp(b.as_str()));
                    for name in names {
                        let mut reads = BelowReads::default();
                        let mut visited = HashSet::new();
                        for held in named(&definition.members, &name) {
                            for unit in own_units(held) {
                                let unit = definition.units.get(unit);
                                self.unknown_reads(
                                    frame,
                                    None,
                                    unit,
                                    &unit.tree,
                                    &mut reads,
                                    &mut visited,
                                );
                            }
                        }
                        let read =
                            self.classified(definition, &[PathStep::Member(name.clone())], false);
                        found.push(ArgumentReads {
                            read: WrittenValue::Writer {
                                steps: steps.clone(),
                                name,
                            },
                            own: own(read),
                            below: reads.listed(),
                        });
                    }
                }
            }
            self.made_argument_reads(definition, member, &own, &mut found);
        });
        found
    }

    /// What each argument of the instance `member`'s value is, where the
    /// pass sees the constructor call, reads of unknowns.
    fn made_argument_reads(
        &self,
        definition: &'d Definition,
        member: &'d Member,
        own: &dyn Fn(Sources) -> Vec<Source>,
        found: &mut Vec<ArgumentReads>,
    ) {
        let (Some(name), Some(unit)) = (&member.name, member.unit) else {
            return;
        };
        if member.kind.gives_verdict() || member.parameter {
            return;
        }
        let unit = definition.units.get(unit);
        let Some(made) = made_value(unit) else {
            return;
        };
        if self.made_target(&made.definition).is_none() {
            return;
        }
        let frame = Frame::own(definition);
        let steps = vec![
            PathStep::Member(name.clone()),
            PathStep::Made(made.chain.clone()),
        ];
        for (parameter, trees) in &made.arguments {
            let mut reads = BelowReads::default();
            let mut read = Sources::new();
            for tree in trees {
                read.extend(self.tree_sources(frame, unit, tree, None, None));
                self.unknown_reads(frame, None, unit, tree, &mut reads, &mut HashSet::new());
            }
            found.push(ArgumentReads {
                read: WrittenValue::Argument {
                    steps: steps.clone(),
                    parameter: parameter.clone(),
                },
                own: own(read),
                below: reads.listed(),
            });
        }
    }

    /// Adds to `reads` the unknowns of instances one level below the
    /// table's instance that `tree`, of `unit` standing in `frame`, reads,
    /// through the table's `let`s; `braces` is where the braces `frame`
    /// stands in are written, whose own reads are of that instance.
    fn unknown_reads(
        &self,
        frame: Frame<'d>,
        braces: Option<&BelowKey>,
        unit: &Unit,
        tree: &CompiledExpr,
        reads: &mut BelowReads<'d>,
        visited: &mut HashSet<(bool, PathName)>,
    ) {
        for id in references_in(tree) {
            let Some(reference) = unit.references.get(id).filter(|_| unit.reads(id)) else {
                continue;
            };
            if matches!(reference.read, ReferenceRead::ArgumentUnknown { .. }) {
                continue;
            }
            match (&reference.root, frame.writer, reference.steps.split_first()) {
                (ReferenceRoot::Instance, None, _) => {
                    for steps in read_steps(tree, reference) {
                        self.reads_into(frame.instance, &steps, reads, visited);
                    }
                }
                (ReferenceRoot::Writer, Some(writer), _) => {
                    for steps in read_steps(tree, reference) {
                        self.reads_into(writer, &steps, reads, visited);
                    }
                }
                (
                    ReferenceRoot::Instance,
                    Some(_),
                    Some((PathStep::Braces, [PathStep::Member(name), ..])),
                ) => {
                    let Some(table) = frame.braces else {
                        continue;
                    };
                    if !visited.insert((true, name.clone())) {
                        continue;
                    }
                    for member in named(table, name) {
                        for held in own_units(member) {
                            let held = frame.units.get(held);
                            self.unknown_reads(frame, braces, held, &held.tree, reads, visited);
                        }
                    }
                }
                (ReferenceRoot::Instance, Some(_), _) => {
                    let Some(key) = braces else {
                        continue;
                    };
                    for steps in read_steps(tree, reference) {
                        self.read_below(frame.instance, key.steps(), &steps, reads);
                    }
                }
                _ => {}
            }
        }
    }

    /// Adds to `reads` what a read of `steps` from an instance of
    /// `definition` reads of the unknowns of the instances one level below
    /// it, following its `let`s.
    fn reads_into(
        &self,
        definition: &'d Definition,
        steps: &[PathStep],
        reads: &mut BelowReads<'d>,
        visited: &mut HashSet<(bool, PathName)>,
    ) {
        let Some((PathStep::Member(name), rest)) = steps.split_first() else {
            return;
        };
        for member in named(&definition.members, name) {
            let written = written_instances(member);
            if !written.is_empty() {
                let DeclaredType::Definition(target) = &member.declared_type else {
                    continue;
                };
                let Some(target) = self.target(target) else {
                    continue;
                };
                let (key, rest) = match rest.split_first() {
                    Some((PathStep::Element(reify_core::PathElement::Key(key)), rest)) => {
                        (Some(key), rest)
                    }
                    Some((PathStep::Element(_), rest)) => (None, rest),
                    _ => (None, rest),
                };
                for written in written {
                    if key.is_some() && written.holder.key.as_ref() != key {
                        continue;
                    }
                    let below = BelowKey::Written(written.holder).steps();
                    self.read_below(target, below, rest, reads);
                }
                continue;
            }
            if member.kind == MemberKind::Collection || member.parameter || member.unknown {
                continue;
            }
            let Some(unit) = member.unit else {
                continue;
            };
            let unit = definition.units.get(unit);
            if let Some(made) = made_value(unit)
                && let Some(target) = self.made_target(&made.definition)
                && !rest.is_empty()
            {
                let below = vec![PathStep::Member(name.clone()), PathStep::Made(made.chain)];
                self.read_below(target, below, rest, reads);
                continue;
            }
            if member.kind == MemberKind::Cell && visited.insert((false, name.clone())) {
                self.unknown_reads(
                    Frame::own(definition),
                    None,
                    unit,
                    &unit.tree,
                    reads,
                    visited,
                );
            }
        }
    }

    /// Adds to `reads` the unknowns of the instance of `target` at `below`
    /// that a read of `rest` from it reads, and the member it reads deeper
    /// through.
    fn read_below(
        &self,
        target: &'d Definition,
        below: Vec<PathStep>,
        rest: &[PathStep],
        reads: &mut BelowReads<'d>,
    ) {
        let unknowns = self.unknowns_of(target);
        let read = if rest.is_empty() {
            unknowns.clone()
        } else {
            self.classified(target, rest, false)
        };
        let read: Sources = read.intersection(unknowns).cloned().collect();
        let through: Vec<PathName> = match rest {
            [PathStep::Member(name), _, ..] if holds_instances(target, name) => vec![name.clone()],
            _ => Vec::new(),
        };
        if read.is_empty() && through.is_empty() {
            return;
        }
        reads.add(target, below, read, through);
    }
}

/// The reads of unknowns below, by instance, in the order first met.
#[derive(Default)]
struct BelowReads<'d> {
    found: Vec<(&'d Definition, Vec<PathStep>, Sources, Vec<PathName>)>,
}

impl<'d> BelowReads<'d> {
    fn add(
        &mut self,
        target: &'d Definition,
        steps: Vec<PathStep>,
        unknowns: Sources,
        through: Vec<PathName>,
    ) {
        let held = match self.found.iter_mut().find(|(_, held, _, _)| *held == steps) {
            Some(held) => held,
            None => {
                self.found.push((target, steps, Sources::new(), Vec::new()));
                self.found.last_mut().expect("just pushed")
            }
        };
        held.2.extend(unknowns);
        for name in through {
            if !held.3.contains(&name) {
                held.3.push(name);
            }
        }
    }

    fn listed(self) -> Vec<UnknownsRead> {
        self.found
            .into_iter()
            .map(|(target, steps, unknowns, through)| UnknownsRead {
                steps,
                unknowns: ordered(&unknowns, &own_sources(target)),
                through,
            })
            .collect()
    }
}

/// The steps each read of `reference` in `tree` names: a structure value
/// read through member reads, at those members.
fn read_steps(tree: &CompiledExpr, reference: &Reference) -> Vec<Vec<PathStep>> {
    let chains = (reference.read == ReferenceRead::Value)
        .then(|| member_reads(tree, &reference.id))
        .flatten()
        .filter(|chains| !chains.is_empty());
    match chains {
        Some(chains) => chains
            .into_iter()
            .map(|chain| {
                reference
                    .steps
                    .iter()
                    .cloned()
                    .chain(chain.into_iter().map(PathStep::Member))
                    .collect()
            })
            .collect(),
        None => vec![reference.steps.clone()],
    }
}

/// Whether a member of `definition` called `name` holds instances: a sub,
/// a collection, or a value whose unit may make them.
fn holds_instances(definition: &Definition, name: &PathName) -> bool {
    named(&definition.members, name).iter().any(|member| {
        matches!(member.kind, MemberKind::Sub | MemberKind::Collection)
            || member
                .unit
                .is_some_and(|unit| definition.units.get(unit).may_make_instances())
    })
}

/// `set`, in the order of `order`, then whatever `order` does not hold,
/// by its text.
fn ordered(set: &Sources, order: &[Source]) -> Vec<Source> {
    let mut listed: Vec<Source> = order
        .iter()
        .filter(|source| set.contains(*source))
        .cloned()
        .collect();
    let mut rest: Vec<&Source> = set
        .iter()
        .filter(|source| !order.contains(source))
        .collect();
    rest.sort_by_key(|source| format!("{source:?}"));
    listed.extend(rest.into_iter().cloned());
    listed
}

/// The groups the sets `links` fall into: two items share a group where a
/// chain of sets joins them.
fn components<T: Clone + Eq + Hash>(
    links: impl IntoIterator<Item = HashSet<T>>,
) -> Vec<HashSet<T>> {
    let mut found: Vec<HashSet<T>> = Vec::new();
    for link in links {
        if link.is_empty() {
            continue;
        }
        let mut merged = link;
        let mut kept = Vec::with_capacity(found.len() + 1);
        for group in found.drain(..) {
            if group.iter().any(|item| merged.contains(item)) {
                merged.extend(group);
            } else {
                kept.push(group);
            }
        }
        kept.push(merged);
        found = kept;
    }
    found
}
