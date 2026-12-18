//! The units a search reads under a trial (PRD solve-on-the-core 5.6, leaf
//! ε₁ #11838): a measure beside each constraint that has one
//! ([`crate::measure_split`]), and a unit per term of each objective, the
//! terms the affect pass recorded (`TableAffects::objectives`), so the term
//! units are exactly the terms the relation links unknowns by.
//!
//! The pass runs last, after [`crate::can_affect::record`], whose record it
//! never changes. It appends the units it builds to the definition whose
//! units the table's units are, the definition's own for its table and the
//! writer's for braces, which is the definition walked; so no earlier pass
//! sees a unit no member names, and the units a member names keep their
//! ids. Each table records them in [`SearchReads`], keyed by the unit of
//! the constraint or objective each is built from.

use std::collections::HashMap;

use reify_core::DefinitionName;

use crate::assembled_unit;
use crate::definition_list::Definition;
use crate::let_frame::LetFrame;
use crate::measure_split;
use crate::member_table::{DeclaredType, MemberTable};
use crate::search_reads::{MeasureUnit, SearchReads};
use crate::table_walk::{braces_tables, each_braces_mut, walk};
use crate::unit::Unit;
use crate::unit_id::UnitId;

/// Records the measure and term units of every table of `definitions`,
/// braces tables included; the definitions they write may be `stdlib`'s.
pub(crate) fn record(definitions: &mut [Definition], stdlib: &[Definition]) {
    let built: Vec<Built> = {
        let targets: HashMap<&DefinitionName, &Definition> = definitions
            .iter()
            .chain(stdlib)
            .map(|definition| (&definition.name, definition))
            .collect();
        definitions
            .iter()
            .map(|definition| built(definition, &targets))
            .collect()
    };
    for (definition, built) in definitions.iter_mut().zip(built) {
        for (id, unit) in built.units {
            assert_eq!(
                definition.units.push(unit),
                id,
                "a built unit of `{}` takes the id it was recorded with",
                definition.name.name().as_str()
            );
        }
        set_search(&mut definition.members, built.own);
        let mut braces = built.braces.into_iter();
        each_braces_mut(&mut definition.members, &mut |held| {
            let search = braces
                .next()
                .expect("one recorded search per braces table, in walk order");
            set_search(held, search);
        });
    }
}

fn set_search(table: &mut MemberTable, search: SearchReads) {
    let mut reads = table.reads().clone();
    reads.search = Box::new(search);
    table.set_reads(reads);
}

/// What one definition's tables give a search: the units built, each with
/// the id it takes, and the record of its own table, then of each braces
/// table in `braces_tables`' order.
struct Built {
    units: Vec<(UnitId, Unit)>,
    own: SearchReads,
    braces: Vec<SearchReads>,
}

/// The units `definition`'s tables give a search; `targets` holds every
/// definition a braces table may be written for.
fn built(definition: &Definition, targets: &HashMap<&DefinitionName, &Definition>) -> Built {
    let mut units = Vec::new();
    let own = table_search(
        definition,
        LetFrame::own(definition),
        &definition.members,
        &mut units,
    );
    let braces = braces_tables(&definition.members)
        .into_iter()
        .map(|(_, written)| {
            let table = written
                .braces
                .expect("braces_tables lists only braces written");
            let DeclaredType::Definition(name) = written.target else {
                return SearchReads::default();
            };
            let Some(target) = targets.get(name) else {
                return SearchReads::default();
            };
            table_search(
                definition,
                LetFrame::braces(target, table, definition),
                table,
                &mut units,
            )
        })
        .collect();
    Built { units, own, braces }
}

/// The record of `table`, standing in `frame`, whose units are `writer`'s:
/// each unit it builds is added to `units`, numbered after `writer`'s own
/// and those built before it.
fn table_search(
    writer: &Definition,
    frame: LetFrame<'_>,
    table: &MemberTable,
    units: &mut Vec<(UnitId, Unit)>,
) -> SearchReads {
    let mut push = |unit: Unit| {
        let id = UnitId::at(writer.units.len() + units.len());
        units.push((id, unit));
        id
    };
    let mut search = SearchReads::default();
    let mut objectives = table.reads().affects.objectives.iter();
    walk(table, &mut Vec::new(), &mut |member, _| {
        if member.kind.gives_verdict()
            && let Some(unit) = member.unit
            && let Some(shape) = measure_split::split(unit, frame)
        {
            let built = assembled_unit::measure(frame, writer.units.get(unit), &shape);
            search.measures.push((
                unit,
                MeasureUnit {
                    unit: push(built),
                    shape,
                },
            ));
        }
        if member.objective.is_some() {
            let affects = objectives.next().unwrap_or_else(|| {
                panic!(
                    "the affect pass records each objective of `{}`'s tables",
                    writer.name.name().as_str()
                )
            });
            if let Some(unit) = member.unit {
                let source = writer.units.get(unit);
                let terms = affects
                    .terms
                    .iter()
                    .map(|term| push(assembled_unit::term(frame, source, &term.term)))
                    .collect();
                search.terms.push((unit, terms));
            }
        }
    });
    assert!(
        objectives.next().is_none(),
        "the affect pass records no objective `{}`'s tables do not hold",
        writer.name.name().as_str()
    );
    search
}

#[cfg(test)]
mod tests;
