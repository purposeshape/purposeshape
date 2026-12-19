//! The cell of each term of each objective an instance's tables write (PRD
//! solve-on-the-core 5.6 and section 15 point 2, leaf ε₁ #11838): an
//! ordinary cell at `/term[o,j]` ([`step_map::term`]) of the unit the
//! second output built for the term, read as a cell of its table's own
//! unit is, under the guards of its objective. So a term that cannot be
//! evaluated is undefined with its cause, like any cell, and one whose
//! objective is not there is not there either.
//!
//! The objectives are numbered as the instance's problem lists them, each
//! member that is an objective in table order, branches included, its own
//! table's then its braces' (`placement::each_member`), an objective with
//! no term units included, so the instance and a solve's walk name a term
//! by one function from what each holds. The summary reads no term cell:
//! a term is evaluated only when a solve, or the host, asks for it.

use reify_eval_core::{Declaration, Step};
use reify_eval_source::MemberTable;

use crate::declarations::{self, CellSource, UnitPlace};
use crate::guards::GuardTest;
use crate::placement::{Placement, each_member};
use crate::step_map;
use crate::table_site::TableSite;

/// The cell of the term at position `term` of the objective at position
/// `objective`, how it is evaluated, and its objective's guard tests,
/// outermost first.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DeclaredTerm {
    objective: usize,
    term: usize,
    source: CellSource,
    guards: Vec<GuardTest>,
}

/// The term cells of the objectives `table`, written at `site`, writes,
/// numbered from `*objectives` on; `*objectives` is advanced past every
/// objective of the table.
pub(crate) fn declared(
    table: &MemberTable,
    site: TableSite<'_>,
    objectives: &mut usize,
) -> Vec<DeclaredTerm> {
    let search = &table.reads().search;
    let mut terms = Vec::new();
    each_member(
        table,
        site,
        &Placement::default(),
        &mut |member, placement| {
            if member.objective.is_none() {
                return;
            }
            let objective = *objectives;
            *objectives += 1;
            let Some(units) = member.unit.and_then(|unit| search.terms_of(unit)) else {
                return;
            };
            let guards = placement.under(site, member.guard);
            terms.extend(units.iter().enumerate().map(|(term, unit)| DeclaredTerm {
                objective,
                term,
                source: site.cell(*unit, None),
                guards: guards.clone(),
            }));
        },
    );
    terms
}

/// The step of each of `terms`, in order.
pub(crate) fn steps(terms: &[DeclaredTerm]) -> impl Iterator<Item = Step> + '_ {
    terms
        .iter()
        .map(|declared| step_map::term(declared.objective, declared.term))
}

/// The cell of the term at position `term` of the objective at position
/// `objective` among `terms`, at `place`, under its objective's guards.
pub(crate) fn declaration(
    terms: &[DeclaredTerm],
    objective: usize,
    term: usize,
    place: &UnitPlace<'_>,
) -> Option<Declaration> {
    let declared = terms
        .iter()
        .find(|declared| declared.objective == objective && declared.term == term)?;
    Some(declarations::under_choice(
        declarations::cell(&declared.source, place),
        std::slice::from_ref(&declared.guards),
    ))
}
