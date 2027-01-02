//! The pass that records what each source of a member table can affect
//! ([`TableAffects`], PRD 5.3 item 1, leaf γ₁ #11836), run right after
//! [`crate::can_read::record`]. It records into the table's own
//! [`MemberTable::affects_by_handed`], beside what the table can read, which
//! it never changes: one record per form of the instance the table is of
//! ([`crate::definition_forms`]), since an argument a path from further out
//! replaces decides nothing and only the paths an instance is handed tell
//! which that is (#13149). A program in which no path replaces an argument
//! has the plain records alone.
//!
//! Each table records, per source, the constraints it can affect, a forall
//! block over a keyed collection verdict by verdict (#13237), and each
//! instance one level below it reaches: whole, where the source can affect
//! the instance's existence or the pass cannot see what it is given, and
//! otherwise with the inputs it reaches there, what the instance's braces read
//! of the table's instance that it can affect (#13156), the constraints those
//! braces write, and that instance's own constraints it can affect: by those
//! inputs, or by what the braces give the solve of one of the instance's own
//! unknowns (#13214). A definition's own table also records the deep summaries a
//! problem cannot read from its children: for each instance one level below, which
//! of its inputs some link inside it reads together at any depth; each
//! objective's terms and what it reads directly; each guard's sources, and
//! those of each guard it writes on an argument in the braces of an instance
//! below; what each written argument reads of unknowns; and what each source
//! reaches directly one level below, by no solve between
//! ([`crate::reached_directly`], introduced by #13160). Each table also
//! records where an undetermined verdict's cause can start, and what can
//! affect each such place ([`crate::gap_places`], leaf γ₂ #11837), and, for
//! each `auto` it writes by path, each hop's guard tests with what can affect
//! each in its own terms (leaf ψ₄ #12087). And it records of each instance one
//! level below whether a constraint may be inside it, at any depth, and which
//! of the table's sources an objective inside reads directly
//! ([`crate::inside`], introduced by #13325). What each unknown's own solve is
//! given, and the tie classes of the definition's own inputs, stay in the
//! settled closures: the pass reads them there when it records an owner, and
//! nothing reads a copy.
//!
//! This is the top of the pass's layers, each a crate-level module that
//! imports only those below it: `definition_forms` lists each definition's forms
//! and what each writes for the instances below it, `below_contents` says of
//! such an instance whether the pass lists all that is inside it,
//! `affect_sources` names a form's sources, `affect_closures` settles what can
//! affect each thing and reads over it, `inside` settles over that what lies
//! inside each instance one level below, `argument_reads` lists what the
//! values a definition writes read of unknowns, `reached_directly` lists
//! what each source reaches directly one level below, and `gap_places`
//! lists where a gap can start and what can affect each such place.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use reify_core::{PathName, PathStep};

use crate::affect_closures::{AffectClosures, BelowInstance};
use crate::affect_sources::{
    Claim, SourceOrder, Sources, VerdictSources, claims, ordered, verdicts_holding, writer_reads,
};
use crate::argument_reads::argument_reads;
use crate::by_handed::ByHanded;
use crate::definition_forms::{BelowKey, Form, Forms};
use crate::definition_list::Definition;
use crate::gap_places::places;
use crate::guard::Guard;
use crate::inside::{Held, Inside};
use crate::let_frame::LetFrame;
use crate::member_table::MemberTable;
use crate::names::Names;
use crate::reached_directly::DirectRoutes;
use crate::table_affects::{
    BelowGiven, BelowGuards, BelowReach, BelowTies, BracesObjective, ClaimHops, GuardAffects,
    HandedPath, InputsReached, InstanceBelow, ObjectiveAffects, Reach, Reached, Source,
    SourceAffects, TableAffects, TermAffects, TieClass, WriterRead,
};
use crate::table_frame::Frame;
use crate::table_walk::{Absorb, Written, braces_tables, each_braces_mut, walk};
use crate::unit::{Argument, ArgumentScope};
use crate::unit_id::UnitId;

/// Records what the sources of the tables of `definitions` can affect,
/// braces tables included; the definitions they write or make may be
/// `stdlib`'s.
pub(crate) fn record(definitions: &mut [Definition], stdlib: &[Definition]) {
    let recorded: Vec<Recorded> = {
        let forms = Forms::of(definitions, stdlib);
        let direct = AffectClosures::settled(&forms, false);
        let closures = AffectClosures::settled(&forms, true);
        let inside = Inside::settled(&direct);
        definitions
            .iter()
            .map(|definition| recorded(&closures, &direct, &inside, definition))
            .collect()
    };
    for (definition, recorded) in definitions.iter_mut().zip(recorded) {
        definition.members.set_affects(recorded.own);
        let mut braces = recorded.braces.into_iter();
        each_braces_mut(&mut definition.members, &mut |held| {
            let affects = braces
                .next()
                .expect("one recorded affects per braces table, in walk order");
            held.set_affects(affects);
        });
    }
}

/// What one definition's tables' sources affect, by the paths each table's
/// instance is handed: its own, then each braces table in
/// [`braces_tables`]' order.
struct Recorded {
    own: ByHanded<TableAffects>,
    braces: Vec<ByHanded<TableAffects>>,
}

/// What `definition`'s tables' sources affect, in each form of the instance
/// a table is of; `closures` follow the edges through a solve, and `direct`,
/// over which `inside` is settled, leave them out.
fn recorded<'d>(
    closures: &AffectClosures<'_, 'd>,
    direct: &AffectClosures<'_, 'd>,
    inside: &Inside<'d>,
    definition: &'d Definition,
) -> Recorded {
    assert!(
        closures.follows_solves() && !direct.follows_solves(),
        "the pass records over both closures, each the right way round"
    );
    let forms = closures.forms();
    let braces = braces_tables(&definition.members)
        .into_iter()
        .map(|(member, written)| {
            // The forms the instance the braces are written for takes, over
            // those of its writer. What names a read of the writer is the
            // definitions it passes through, never the writer's form, so the
            // record is one per form of the instance.
            let taken = forms.taken_by(definition, member, &written);
            let Some(target) = taken.first().map(|form| form.definition) else {
                return ByHanded::default();
            };
            forms.by_handed(target, taken, |form| {
                braces_record(closures, direct, form, &written, definition)
            })
        })
        .collect();
    Recorded {
        own: forms.by_handed(definition, forms.of_definition(definition), |form| {
            own_record(closures, direct, inside, form)
        }),
        braces,
    }
}

/// What the sources of `form`'s own table affect.
fn own_record<'d>(
    closures: &AffectClosures<'_, 'd>,
    direct: &AffectClosures<'_, 'd>,
    inside: &Inside<'d>,
    form: Form<'d>,
) -> TableAffects {
    let forms = closures.forms();
    let definition = form.definition;
    let frame = Frame::own(form);
    let verdicts = closures.table_verdicts(frame, &definition.members, None);
    let through = closures.verdicts_of(form);
    let below: Vec<Below<'d>> = closures
        .below_instances(form)
        .into_iter()
        .map(|instance| Below {
            verdicts: closures.verdicts_below(form, &instance),
            instance,
        })
        .collect();
    let mut order = closures.own_sources_of(form).clone();
    order.extend(
        forms
            .handed_of(definition)
            .iter()
            .cloned()
            .map(Source::Handed),
    );
    let claims = claims_record(closures, form, &order);
    let routes = DirectRoutes::of(direct, form);
    TableAffects {
        sources: order
            .iter()
            .map(|source| {
                let verdicts = if closures.is_input(definition, source) {
                    through
                } else {
                    &verdicts
                };
                SourceAffects {
                    reach: reach_of(source, verdicts, &below),
                    directly: routes.reached_by(source),
                    source: source.clone(),
                }
            })
            .collect(),
        below_ties: below
            .iter()
            .map(|below| &below.instance)
            .filter_map(|instance| {
                let classes = classes_record(closures, instance.target?);
                (!classes.is_empty()).then(|| BelowTies {
                    steps: instance.steps.clone(),
                    classes,
                })
            })
            .collect(),
        below_given: below
            .iter()
            .map(|below| &below.instance)
            .filter(|instance| !instance.given_to_solves.is_empty())
            .map(|instance| BelowGiven {
                steps: instance.steps.clone(),
                reads: instance.given_to_solves.clone(),
            })
            .collect(),
        objectives: objectives_record(
            closures,
            frame,
            LetFrame::own(definition),
            &definition.members,
            direct,
            &order,
        ),
        guards: guards_record(closures, frame, &definition.members, [], &order),
        braces_guards: braces_guards_record(closures, form, &order),
        arguments: argument_reads(direct, form, &order),
        places: places(closures, frame, &definition.members, &order, &claims),
        instances_below: instances_below_record(inside, form, &below, &order),
        claims,
    }
}

/// Each instance one level below `form`, once, in table order: what lies
/// inside it, and the terms of its braces, as `below` lists them; each in
/// `form`'s sources, listed in `order`. Two declarations of one name are one
/// instance, which may hold what either does.
fn instances_below_record<'d>(
    inside: &Inside<'d>,
    form: Form<'d>,
    below: &[Below<'d>],
    order: &SourceOrder,
) -> Vec<InstanceBelow> {
    let mut joined: IndexMap<&[PathStep], Held> = IndexMap::new();
    for (steps, held) in inside.below(form) {
        joined.entry(steps).or_default().absorb(held);
    }
    joined
        .into_iter()
        .map(|(steps, held)| InstanceBelow {
            steps: steps.to_vec(),
            may_hold_constraint: held.constraint,
            objectives_read_directly_by: ordered(&held.read, order),
            braces_objectives: below
                .iter()
                .map(|below| &below.instance)
                .filter(|instance| instance.steps == steps)
                .filter_map(|instance| Some((instance.declaration?, &instance.braces_terms)))
                .flat_map(|(declaration, objectives)| {
                    let objectives = objectives.iter().enumerate();
                    objectives.map(move |(number, terms)| BracesObjective {
                        declaration,
                        number,
                        terms: terms.iter().map(|term| ordered(term, order)).collect(),
                    })
                })
                .collect(),
        })
        .collect()
}

/// What the sources of the braces table `written` affect, which `writer`
/// writes for an instance of `target`.
fn braces_record<'d>(
    closures: &AffectClosures<'_, 'd>,
    direct: &AffectClosures<'_, 'd>,
    target: Form<'d>,
    written: &Written<'d>,
    writer: &'d Definition,
) -> TableAffects {
    let forms = closures.forms();
    let table = written
        .braces
        .expect("braces_tables lists only braces written");
    let frame = Frame::braces(target, forms.plain(writer), Some(table));
    let term_frame = LetFrame::braces(target.definition, table, writer);
    let verdicts = closures.table_verdicts(frame, table, None);
    let terms = closures.table_terms(frame, term_frame, table, None);
    let mut sources = closures.own_sources_of(target).clone();
    sources.extend(
        forms
            .handed_of(target.definition)
            .iter()
            .cloned()
            .map(Source::Handed),
    );
    // By the writer's member each starts at, in its table's order.
    let of_verdicts = verdicts.iter().map(|verdict| &verdict.sources);
    let mut read = writer_reads(of_verdicts.chain(terms.iter().flatten()));
    let mut members: Vec<&PathName> = Vec::new();
    walk(&writer.members, &mut Vec::new(), &mut |member, _| {
        members.extend(&member.name);
    });
    read.sort_by_key(|read| members.iter().position(|name| Some(*name) == read.first()));
    sources.extend(read.into_iter().map(Source::Writer));
    TableAffects {
        sources: sources
            .iter()
            .map(|source| SourceAffects {
                reach: reach_of(source, &verdicts, &[]),
                directly: Vec::new(),
                source: source.clone(),
            })
            .collect(),
        below_ties: Vec::new(),
        below_given: Vec::new(),
        objectives: objectives_record(closures, frame, term_frame, table, direct, &sources),
        guards: guards_record(
            closures,
            frame,
            table,
            written
                .arguments
                .iter()
                .chain(written.path_arguments.iter().map(|path| &path.argument)),
            &sources,
        ),
        braces_guards: Vec::new(),
        arguments: Vec::new(),
        places: places(closures, frame, table, &sources, &[]),
        instances_below: Vec::new(),
        claims: Vec::new(),
    }
}

/// The tie classes of `form`'s inputs, a class of one included, by their
/// first parameter, then their first handed path.
fn classes_record<'d>(closures: &AffectClosures<'_, 'd>, form: Form<'d>) -> Vec<TieClass> {
    let mut ties: Vec<TieClass> = closures
        .classes(form)
        .into_iter()
        .map(|class| {
            let mut tie = TieClass::default();
            for input in &class {
                match input {
                    Source::Member(name) => {
                        tie.inputs.insert(name);
                    }
                    Source::Handed(path) => tie.handed.push(path.clone()),
                    Source::Auto(_) | Source::Writer(_) => {}
                }
            }
            tie.handed.sort();
            tie
        })
        .collect();
    ties.sort_by(|a, b| {
        let first = |tie: &TieClass| {
            (
                tie.inputs
                    .iter()
                    .next()
                    .map(|name| name.as_str().to_owned()),
                tie.handed.first().cloned(),
            )
        };
        first(a).cmp(&first(b))
    });
    ties
}

/// Each claim `form`'s table writes, each hop guard test with the sources
/// that can affect it, in `form`'s terms, listed in `order`: the guard's own
/// sources in the form declaring the hop, lifted through each instance on
/// the path.
fn claims_record<'d>(
    closures: &AffectClosures<'_, 'd>,
    form: Form<'d>,
    order: &SourceOrder,
) -> Vec<ClaimHops> {
    claims(closures.forms(), form)
        .into_iter()
        .map(|claim| {
            let Claim {
                mut record,
                key,
                declaring,
            } = claim;
            let names: Vec<_> = record.hops.iter().map(|hop| hop.name.clone()).collect();
            for (at, hop) in record.hops.iter_mut().enumerate() {
                for test in hop.declarations.iter_mut().flatten() {
                    let mut read = guard_sources(closures, declaring[at], test.index);
                    for below in (1..=at).rev() {
                        read = closures.lifted(
                            declaring[below - 1],
                            declaring[below],
                            &BelowKey::sub(&names[below - 1]),
                            &read,
                        );
                    }
                    read = closures.lifted(form, declaring[0], &key, &read);
                    test.sources = ordered(&read, order);
                }
            }
            record
        })
        .collect()
}

/// What can affect the guard numbered `index` of `form`'s own table, in its
/// terms: its unit's sources, or every source where it has none.
fn guard_sources<'d>(closures: &AffectClosures<'_, 'd>, form: Form<'d>, index: u64) -> Sources {
    let frame = Frame::own(form);
    let definition = form.definition;
    let mut found = None;
    walk(&definition.members, &mut Vec::new(), &mut |member, _| {
        if let Some(guard) = member.guard.filter(|guard| guard.index == index) {
            found = Some(guard);
        }
    });
    match found.and_then(|guard| guard.unit) {
        Some(unit) => closures.units_sources(frame, [unit], None, None),
        None => closures.everything(frame, None),
    }
}

/// Each objective of `table`, standing in `frame`: its terms, and what
/// reads it directly, by `direct`.
fn objectives_record<'d>(
    closures: &AffectClosures<'_, 'd>,
    frame: Frame<'d>,
    term_frame: LetFrame<'d>,
    table: &'d MemberTable,
    direct: &AffectClosures<'_, 'd>,
    order: &SourceOrder,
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
        let read = direct.objective_sources(frame, member, enclosing, None);
        found.push(ObjectiveAffects {
            terms,
            reads_directly: ordered(&read, order),
        });
    });
    found
}

/// Each guard of `table`, standing in `frame`, and of the braces
/// arguments `arguments` written with it, by name or by path, by ascending
/// number.
fn guards_record<'d>(
    closures: &AffectClosures<'_, 'd>,
    frame: Frame<'d>,
    table: &'d MemberTable,
    arguments: impl IntoIterator<Item = &'d Argument>,
    order: &SourceOrder,
) -> Vec<GuardAffects> {
    let mut guards: Vec<Guard> = Vec::new();
    walk(table, &mut Vec::new(), &mut |member, _| {
        guards.extend(member.guard);
    });
    guards.extend(guards_in_braces(arguments));
    numbered(guards, order, |unit| match unit {
        Some(unit) => closures.units_sources(frame, [unit], None, None),
        None => closures.everything(frame, None),
    })
}

/// The guards of the arguments `form`'s table writes in the braces of each
/// instance below whose definition the pass knows, by name or by path, in
/// table order, with what can affect each in `form`'s terms: a guard's own
/// unit, each read of it lifted onto what `form` writes for that instance, or
/// every source of `form` where the guard has no unit. An argument another
/// replaces writes none ([`Forms::written`]). An instance given no such guard
/// has no entry, and neither has one whose definition the pass does not know,
/// whatever is written for it.
fn braces_guards_record<'d>(
    closures: &AffectClosures<'_, 'd>,
    form: Form<'d>,
    order: &SourceOrder,
) -> Vec<BelowGuards> {
    let mut found = Vec::new();
    walk(
        &form.definition.members,
        &mut Vec::new(),
        &mut |member, _| {
            for below in closures.forms().written(form, member) {
                let Some(target) = below.target else {
                    continue;
                };
                let by_path = below.path_arguments.iter().map(|path| &path.argument);
                let frame = Frame::braces(target, form, below.braces);
                let guards = numbered(
                    guards_in_braces(below.arguments.iter().copied().chain(by_path)),
                    order,
                    |unit| match unit {
                        Some(unit) => closures.units_sources(frame, [unit], None, Some(&below.key)),
                        None => closures.everything(Frame::own(form), None),
                    },
                );
                if !guards.is_empty() {
                    found.push(BelowGuards {
                        steps: below.key.steps(),
                        guards,
                    });
                }
            }
        },
    );
    found
}

/// The guard of each of `arguments` that is written under one in braces.
fn guards_in_braces<'d>(
    arguments: impl IntoIterator<Item = &'d Argument>,
) -> impl Iterator<Item = Guard> {
    arguments
        .into_iter()
        .filter(|argument| argument.written == ArgumentScope::Braces)
        .filter_map(|argument| argument.guard)
}

/// `guards` by ascending number, one record for each number, with what
/// `sources` says of its unit, listed in `order`.
fn numbered(
    guards: impl IntoIterator<Item = Guard>,
    order: &SourceOrder,
    sources: impl Fn(Option<UnitId>) -> Sources,
) -> Vec<GuardAffects> {
    let mut found: BTreeMap<u64, Sources> = BTreeMap::new();
    for guard in guards {
        found
            .entry(guard.index)
            .or_default()
            .extend(sources(guard.unit));
    }
    found
        .into_iter()
        .map(|(index, sources)| GuardAffects {
            index,
            sources: ordered(&sources, order),
        })
        .collect()
}

/// What `source` can affect, of the verdicts `verdicts` and the instances
/// below `below`.
fn reach_of(source: &Source, verdicts: &[VerdictSources], below: &[Below<'_>]) -> Reach {
    Reach {
        constraints: verdicts_holding(verdicts, source),
        below: below
            .iter()
            .filter_map(|below| {
                let reached = reached_at(source, below)?;
                Some(BelowReach {
                    steps: below.instance.steps.clone(),
                    reached,
                })
            })
            .collect(),
    }
}

/// An instance one level below, with what can affect each verdict of its own
/// constraints in its owner's terms.
struct Below<'d> {
    instance: BelowInstance<'d>,
    verdicts: Vec<VerdictSources>,
}

/// How `source` reaches the instance `below`; `None` where it does not.
fn reached_at(source: &Source, below: &Below<'_>) -> Option<Reached> {
    let Below { instance, verdicts } = below;
    if instance.whole.contains(source) {
        return Some(Reached::Whole);
    }
    let mut inputs = Names::default();
    let mut handed: Vec<HandedPath> = Vec::new();
    for (input, sources) in &instance.inputs {
        if sources.contains(source) {
            match input {
                Source::Member(parameter) => {
                    inputs.insert(parameter);
                }
                Source::Handed(path) => handed.push(path.clone()),
                Source::Auto(_) | Source::Writer(_) => continue,
            }
        }
    }
    handed.sort();
    handed.dedup();
    let writer: Vec<WriterRead> = instance
        .writer
        .iter()
        .filter(|(_, sources)| sources.contains(source))
        .map(|(read, _)| read.clone())
        .collect();
    let braces_constraints = verdicts_holding(&instance.braces, source);
    let reached = !inputs.is_empty()
        || !handed.is_empty()
        || !writer.is_empty()
        || !braces_constraints.is_empty();
    reached.then(|| {
        Reached::Inputs(InputsReached {
            inputs,
            handed,
            writer,
            constraints: verdicts_holding(verdicts, source),
            braces_constraints,
        })
    })
}

#[cfg(test)]
mod forall_tests;

#[cfg(test)]
mod tests;
