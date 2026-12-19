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

/// The term cells of the objectives the instance's own table, `own`, and
/// the table written in its braces, `braces`, write, each with the site it
/// is written at, numbered as the problem lists them: the own table's
/// objectives, then the braces'.
pub(crate) fn declared<'t>(
    own: (&'t MemberTable, TableSite<'t>),
    braces: Option<(&'t MemberTable, TableSite<'t>)>,
) -> Vec<DeclaredTerm> {
    let mut objectives = 0;
    let mut terms = Vec::new();
    for (table, site) in std::iter::once(own).chain(braces) {
        of_table(table, site, &mut objectives, &mut terms);
    }
    terms
}

/// Adds to `terms` the term cells of the objectives `table`, written at
/// `site`, writes, numbered from `*objectives` on; `*objectives` is
/// advanced past every objective of the table.
fn of_table(
    table: &MemberTable,
    site: TableSite<'_>,
    objectives: &mut usize,
    terms: &mut Vec<DeclaredTerm>,
) {
    let search = &table.reads().search;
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

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::{DimensionVector, InstancePath};
    use reify_ir::Value;

    use crate::cause::Class;
    use crate::host::{Host, Loaded, Settings, TermAnswer};
    use crate::member_kinds::MemberKinds;
    use crate::test_support::{compiled, in_entry};

    /// A model of two objectives, one read through a `let`.
    const TERMS: &str = "structure def T { param rail : Length = 3mm  param post : Length = \
                         4mm  let total = rail + post  minimize total  minimize 2 * post }\n";

    fn path(text: &str) -> InstancePath {
        InstancePath::from_str(text).expect("a test path parses")
    }

    fn loaded(host: &mut Host, source: &str, root: &str) -> Loaded {
        host.load(
            &compiled(source),
            &MemberKinds::built(),
            &[in_entry(root)],
            &Settings::default(),
        )
    }

    fn term(
        host: &mut Host,
        loaded: &Loaded,
        at: &str,
        objective: usize,
        term: usize,
    ) -> TermAnswer {
        host.term(loaded, &path(at), objective, term)
            .unwrap_or_else(|refused| panic!("{at} can be asked: {refused:?}"))
    }

    /// Whether the term `answer` is a length of `expected` millimetres.
    fn assert_term_millimetres(answer: &TermAnswer, expected: f64) {
        match answer {
            TermAnswer::Value(Value::Scalar {
                si_value,
                dimension,
            }) if *dimension == DimensionVector::LENGTH => assert!(
                (si_value * 1000.0 - expected).abs() < 1e-9,
                "{} mm is {expected} mm",
                si_value * 1000.0
            ),
            other => panic!("the term is {expected} mm, not {other:?}"),
        }
    }

    #[test]
    fn each_term_of_each_objective_is_a_cell_of_its_own() {
        let mut host = Host::debugging();
        let loaded = loaded(&mut host, TERMS, "T");
        assert_term_millimetres(&term(&mut host, &loaded, "T", 0, 0), 3.0);
        assert_term_millimetres(&term(&mut host, &loaded, "T", 0, 1), 4.0);
        assert_term_millimetres(&term(&mut host, &loaded, "T", 1, 0), 8.0);
        assert!(host.take_reports().is_empty());
    }

    #[test]
    fn term_cells_are_not_read_by_the_summary_and_run_only_when_asked() {
        let mut host = Host::new();
        let loaded = loaded(&mut host, TERMS, "T");
        let _ = host.answer(&loaded, &path("T/summary"));
        let before = host.body_runs().of_kind("instances.cell");
        for (objective, at) in [(0, 0), (0, 1), (1, 0)] {
            let _ = term(&mut host, &loaded, "T", objective, at);
        }
        assert_eq!(host.body_runs().of_kind("instances.cell") - before, 3);
    }

    #[test]
    fn a_braces_objectives_term_is_answered_at_the_subs_instance() {
        let source = "structure def S { param w : Length = 2mm }\nstructure def B { sub s : S \
                      { minimize w } }\n";
        let mut host = Host::debugging();
        let loaded = loaded(&mut host, source, "B");
        assert_term_millimetres(&term(&mut host, &loaded, "B.s", 0, 0), 2.0);
        assert!(host.take_reports().is_empty());
    }

    #[test]
    fn a_term_reading_a_root_parameter_with_no_value_is_undefined_of_class_partial() {
        let source = "structure def U { param a : Length  minimize a }\n";
        let mut host = Host::debugging();
        let loaded = loaded(&mut host, source, "U");
        assert_eq!(
            term(&mut host, &loaded, "U", 0, 0),
            TermAnswer::Undefined(Class::Partial)
        );
    }

    #[test]
    fn a_term_the_instance_does_not_have_is_absent_never_a_panic() {
        let mut host = Host::debugging();
        let loaded = loaded(&mut host, TERMS, "T");
        assert_eq!(term(&mut host, &loaded, "T", 5, 0), TermAnswer::Absent);
        assert_eq!(term(&mut host, &loaded, "T", 0, 7), TermAnswer::Absent);
        assert!(host.take_reports().is_empty());
    }
}
