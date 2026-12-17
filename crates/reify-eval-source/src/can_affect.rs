//! The pass that records what each source of a member table can affect
//! ([`TableAffects`], PRD 5.3 item 1, leaf γ₁ #11836), run right after
//! [`crate::can_read::record`], whose fields it never changes.
//!
//! Each table records, per source, the constraints it can affect, and each
//! instance one level below it reaches: whole, where the source can affect
//! the instance's existence or the pass cannot see what it is given, and
//! otherwise with the inputs it reaches there, that instance's own
//! constraints those inputs reach, and the constraints its braces write.
//! A definition's own table also records the deep summaries a problem
//! cannot read from its children: what each unknown's own solve is given,
//! which of its inputs some link inside reads together at any depth, each
//! objective's terms and what it reads directly, each guard's sources, and
//! what each written argument reads of unknowns.
//!
//! This is the top of the pass's layers, each a crate-level module that
//! imports only those below it: `affect_sources` names a table's sources
//! and the instances its members write, `affect_closures` settles what can
//! affect each thing and reads over it, and `argument_reads` lists what the
//! values a definition writes read of unknowns.

use std::collections::BTreeSet;

use crate::affect_closures::{AffectClosures, BelowInstance};
use crate::affect_sources::{Sources, named_sources, numbers_holding, ordered, own_sources};
use crate::argument_reads::argument_reads;
use crate::definition_list::Definition;
use crate::guard::Guard;
use crate::member_table::{DeclaredType, MemberTable};
use crate::objective_terms::TermFrame;
use crate::table_affects::{
    BelowReach, BelowTies, GuardAffects, InputsReached, ObjectiveAffects, Reach, Reached,
    SolvedUnknown, Source, SourceAffects, TableAffects, TermAffects,
};
use crate::table_reads::Names;
use crate::table_walk::{Frame, braces_tables, each_braces_mut, own_units, walk};
use crate::unit::{Argument, ArgumentScope};

/// Records what the sources of the tables of `definitions` can affect,
/// braces tables included; the definitions they write or make may be
/// `stdlib`'s.
pub(crate) fn record(definitions: &mut [Definition], stdlib: &[Definition]) {
    let recorded: Vec<Recorded> = {
        let direct = AffectClosures::settled(definitions, stdlib, false);
        let closures = AffectClosures::settled(definitions, stdlib, true);
        definitions
            .iter()
            .map(|definition| recorded(&closures, &direct, definition))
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

/// What `definition`'s tables' sources affect; `direct` is the closures
/// that leave out the edges through a solve.
fn recorded<'d>(
    closures: &AffectClosures<'d>,
    direct: &AffectClosures<'d>,
    definition: &'d Definition,
) -> Recorded {
    let frame = Frame::own(definition);
    let constraints = closures.table_constraints(frame, &definition.members, None);
    let through: Vec<Sources> = constraints
        .iter()
        .map(|read| closures.through_solves(definition, read))
        .collect();
    let below = closures.below_instances(definition);
    let order = own_sources(definition);
    let own = TableAffects {
        sources: order
            .iter()
            .map(|source| {
                let constraints = match source {
                    Source::Member(name) if closures.is_parameter(definition, name) => &through,
                    _ => &constraints,
                };
                SourceAffects {
                    reach: reach_of(source, constraints, &below),
                    source: source.clone(),
                }
            })
            .collect(),
        solved: solved_record(closures, definition, &order),
        ties: ties_record(closures, definition),
        below_ties: below
            .iter()
            .filter_map(|instance| {
                let classes = classes_record(closures, instance.target?, 1);
                (!classes.is_empty()).then(|| BelowTies {
                    steps: instance.steps.clone(),
                    classes,
                })
            })
            .collect(),
        objectives: objectives_record(
            closures,
            frame,
            TermFrame::own(definition),
            &definition.members,
            direct,
            &order,
        ),
        guards: guards_record(closures, frame, &definition.members, &[], &order),
        arguments: argument_reads(direct, definition, &order),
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
            let Some(target) = closures.target(name) else {
                return TableAffects::default();
            };
            let frame = Frame::braces(target, definition, Some(table));
            let constraints = closures.table_constraints(frame, table, None);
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
                objectives: objectives_record(
                    closures,
                    frame,
                    TermFrame::braces(target, table, definition),
                    table,
                    direct,
                    &sources,
                ),
                guards: guards_record(closures, frame, table, written.arguments, &sources),
                arguments: Vec::new(),
            }
        })
        .collect();
    Recorded { own, braces }
}

/// Each unknown of `definition`, with the parameters its solve is
/// given.
fn solved_record(
    closures: &AffectClosures<'_>,
    definition: &Definition,
    order: &[Source],
) -> Vec<SolvedUnknown> {
    let unknowns = closures.unknowns_of(definition);
    order
        .iter()
        .filter(|source| unknowns.contains(*source))
        .map(|unknown| {
            let given: Sources = closures
                .solved_given(definition, unknown)
                .filter(|source| {
                    *source != unknown
                        && matches!(source, Source::Member(name)
                            if closures.is_parameter(definition, name))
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
fn ties_record(closures: &AffectClosures<'_>, definition: &Definition) -> Vec<Names> {
    classes_record(closures, definition, 2)
}

/// The tie classes of `definition`'s parameters of `least` names or
/// more, by their first name.
fn classes_record(
    closures: &AffectClosures<'_>,
    definition: &Definition,
    least: usize,
) -> Vec<Names> {
    let mut ties: Vec<Names> = closures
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
fn objectives_record<'d>(
    closures: &AffectClosures<'d>,
    frame: Frame<'d>,
    term_frame: TermFrame<'d>,
    table: &'d MemberTable,
    direct: &AffectClosures<'d>,
    order: &[Source],
) -> Vec<ObjectiveAffects> {
    let mut found = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, enclosing| {
        if member.objective.is_none() {
            return;
        }
        let terms = closures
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
            read.extend(closures.everything(frame));
        }
        found.push(ObjectiveAffects {
            terms,
            reads_directly: ordered(&read, order),
        });
    });
    found
}

/// Each guard of `table`, standing in `frame`, and of the braces
/// arguments `arguments` written with it, by ascending number.
fn guards_record<'d>(
    closures: &AffectClosures<'d>,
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
            Some(unit) => closures.units_sources(frame, [unit], None, None),
            None => closures.everything(frame),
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

#[cfg(test)]
mod tests;
