//! What each value a definition writes for an instance one level below
//! reads of unknowns (PRD 5.3 item 5, leaf γ₁ #11836): an argument, a
//! writer name a constraint of its braces reads, and an argument of the
//! constructor call a made value is. Each is read for the definition's own
//! unknowns and for the unknowns of the instances one level below.

use std::collections::HashSet;

use reify_core::{PathName, PathStep};
use reify_ir::CompiledExpr;

use crate::affect_closures::AffectClosures;
use crate::affect_sources::{BelowKey, Sources, ordered, own_sources, written_below};
use crate::definition_list::Definition;
use crate::made_reads::{made_value, member_reads, references_in};
use crate::member_kind::MemberKind;
use crate::member_table::{DeclaredType, Member};
use crate::reference_table::{Reference, ReferenceRead, ReferenceRoot};
use crate::table_affects::{ArgumentReads, Source, UnknownsRead, WrittenValue};
use crate::table_walk::{Frame, named, own_units, walk, written_instances};
use crate::unit::{ArgumentScope, Unit};

/// What each argument `definition` writes, and each of its names a
/// constraint of the braces it writes reads, reads of unknowns;
/// `closures` are those that leave out the edges through a solve.
pub(crate) fn argument_reads<'d>(
    closures: &AffectClosures<'d>,
    definition: &'d Definition,
    order: &[Source],
) -> Vec<ArgumentReads> {
    let reader = Reader { closures };
    let frame = Frame::own(definition);
    let unknowns = closures.unknowns_of(definition);
    let own = |read: Sources| -> Vec<Source> {
        let read: Sources = read.intersection(unknowns).cloned().collect();
        ordered(&read, order)
    };
    let mut found = Vec::new();
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        for below in written_below(member) {
            let target = below.target.and_then(|name| closures.target(name));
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
                reader.unknown_reads(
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
                    own: own(closures.units_sources(read_frame, [unit], None, lift)),
                    below: reads.listed(),
                });
            }
            if let (Some(table), Some(target)) = (below.braces, target) {
                let braces = Frame::braces(target, definition, Some(table));
                let mut names: Vec<PathName> = Vec::new();
                for read in closures.table_constraints(braces, table, None) {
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
                            reader.unknown_reads(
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
                        closures.classified(definition, &[PathStep::Member(name.clone())], false);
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
        reader.made_argument_reads(definition, member, &own, &mut found);
    });
    found
}

/// The reads of the unknowns of the instances below, over `closures`.
struct Reader<'a, 'd> {
    closures: &'a AffectClosures<'d>,
}

impl<'d> Reader<'_, 'd> {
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
        if self.closures.made_target(&made.definition).is_none() {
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
                read.extend(self.closures.tree_sources(frame, unit, tree, None, None));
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
                let Some(target) = self.closures.target(target) else {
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
                && let Some(target) = self.closures.made_target(&made.definition)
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
        let unknowns = self.closures.unknowns_of(target);
        let read = if rest.is_empty() {
            unknowns.clone()
        } else {
            self.closures.classified(target, rest, false)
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
