//! Beside part 1: a file the existing compile refuses too keeps its census
//! category, and the second output's refusals of it that a ruling names are
//! listed under that ruling, so a source the rulings change is classed by
//! its ruling whatever the existing compile makes of it.

use reify_core::DiagnosticCode;

use crate::fixture_sources::{Fixture, accepted, both_refuse_by_a_ruling, union};
use crate::fixture_tree::fixture_repo;
use crate::rulings::Ruling;
use crate::sweep::sweep;

type Row = (String, Ruling, Vec<(Option<DiagnosticCode>, Option<usize>)>);

#[test]
fn a_ruling_refusal_in_a_file_both_compiles_refuse_is_listed_under_its_ruling() {
    let files = union([both_refuse_by_a_ruling(), vec![accepted()]]);
    let repo = fixture_repo(&files.iter().map(Fixture::source).collect::<Vec<_>>());
    let sweep = sweep(repo.path());
    let rows: Vec<Row> = sweep
        .refused_by_both
        .iter()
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
        .collect();
    assert_eq!(
        rows,
        vec![(
            "inert_objective_free_auto.ri".to_owned(),
            Ruling::FreeAutoOnValue,
            vec![(Some(DiagnosticCode::FreeAutoOnValue), Some(2))]
        )],
        "the `auto(free)` on a value is listed under its ruling, and the accepted file has no row"
    );
    assert!(
        sweep.part_one.is_empty(),
        "part 1 holds only files the existing compile accepts: {:?}",
        sweep.part_one
    );
    assert!(
        sweep.unexplained.is_empty(),
        "a refusal no ruling names in a file both compiles refuse is not unexplained: {:?}",
        sweep.unexplained
    );
}
