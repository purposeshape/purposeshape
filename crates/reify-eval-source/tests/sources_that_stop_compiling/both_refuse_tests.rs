//! Beside part 1: a file the existing compile refuses too keeps its census
//! category, and the second output's refusals of it that a ruling names are
//! listed under that ruling, so a source the rulings change is classed by
//! its ruling whatever the existing compile makes of it.

use reify_core::DiagnosticCode;

use crate::compiles::Guarded;
use crate::fixture_sources::{Fixture, accepted, both_refuse_by_a_ruling, union};
use crate::fixture_tree::fixture_repo;
use crate::own_diagnostics::Refusal;
use crate::rulings::Ruling;
use crate::sweep::{Category, Outcome, RulingRow, Verdict, record, sweep};

type Row = (String, Ruling, Vec<(Option<DiagnosticCode>, Option<usize>)>);

/// Each row as its path, its ruling, and its refusals' codes and lines.
fn rows(list: &[RulingRow]) -> Vec<Row> {
    list.iter()
        .map(|row| {
            (
                row.path.clone(),
                row.ruling,
                row.refusals
                    .iter()
                    .map(|refusal| (refusal.code, refusal.line))
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn a_ruling_refusal_in_a_file_both_compiles_refuse_is_listed_under_its_ruling() {
    let files = union([both_refuse_by_a_ruling(), vec![accepted()]]);
    let repo = fixture_repo(&files.iter().map(Fixture::source).collect::<Vec<_>>());
    let sweep = sweep(repo.path());
    let rows = rows(&sweep.refused_by_both);
    assert_eq!(
        rows,
        vec![
            (
                "inert_objective_free_auto.ri".to_owned(),
                Ruling::FreeAutoOnValue,
                vec![(Some(DiagnosticCode::FreeAutoOnValue), Some(2))]
            ),
            (
                "inert_objective_free_auto.ri".to_owned(),
                Ruling::ObjectiveReadsNoUnknown,
                vec![(Some(DiagnosticCode::ObjectiveInert), Some(6))]
            ),
        ],
        "each refusal is listed under its ruling, and the accepted file has no row"
    );
    assert!(
        sweep.part_one.is_empty(),
        "part 1 holds only files the existing compile accepts: {:?}",
        sweep.part_one
    );
    assert!(
        sweep.unexplained.is_empty(),
        "each of the fixture's second-output refusals is a ruling's, so nothing is unexplained: {:?}",
        sweep.unexplained
    );
}

fn refusal(code: Option<DiagnosticCode>, line: usize) -> Refusal {
    Refusal {
        code,
        line: Some(line),
        message: format!("zz-refusal at line {line}"),
    }
}

#[test]
fn a_refusal_no_ruling_names_in_a_file_both_compiles_refuse_is_dropped() {
    let both_refuse = record(
        "a.ri",
        Outcome::Compiled {
            existing: Guarded::Returned(Verdict::Refused),
            second: Guarded::Returned(Ok(vec![
                refusal(Some(DiagnosticCode::FreeAutoOnValue), 2),
                refusal(Some(DiagnosticCode::UnresolvedName), 3),
            ])),
        },
    );
    assert_eq!(
        both_refuse.category,
        Category::ExistingRefusesSecondRefuses,
        "a file the existing compile refuses keeps its category"
    );
    let rows = rows(&both_refuse.refused_by_both);
    assert_eq!(
        rows,
        vec![(
            "a.ri".to_owned(),
            Ruling::FreeAutoOnValue,
            vec![(Some(DiagnosticCode::FreeAutoOnValue), Some(2))]
        )],
        "only the refusal a ruling names is listed, under that ruling"
    );
    assert!(
        both_refuse.unexplained.is_empty(),
        "a refusal no ruling names in a file both compiles refuse is not unexplained: {:?}",
        both_refuse.unexplained
    );
    assert!(
        both_refuse.part_one.is_empty(),
        "part 1 holds only files the existing compile accepts: {:?}",
        both_refuse.part_one
    );
}
