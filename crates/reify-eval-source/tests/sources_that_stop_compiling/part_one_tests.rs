//! Part 1: a file the existing compile accepts and the second output refuses
//! is listed once per ruling, with each of its own refusals' code and line.

use reify_core::DiagnosticCode;

use crate::fixture_sources::{Fixture, accepted, part_one, union};
use crate::fixture_tree::fixture_repo;
use crate::rulings::Ruling;
use crate::sweep::sweep;

type Row = (String, Ruling, Vec<(Option<DiagnosticCode>, Option<usize>)>);

#[test]
fn each_file_is_listed_under_its_ruling_with_only_its_own_refusals() {
    let files = union([part_one(), vec![accepted()]]);
    let repo = fixture_repo(&files.iter().map(Fixture::source).collect::<Vec<_>>());
    let rows: Vec<Row> = sweep(repo.path())
        .part_one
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
    let private_let = Some(DiagnosticCode::PrivateLetReadFromAnotherDefinition);
    assert_eq!(
        rows,
        vec![
            (
                "cost_robustness_tradeoff.ri".to_owned(),
                Ruling::CostRobustnessTradeoff,
                vec![(
                    Some(DiagnosticCode::CostRobustnessTradeoffNotAccepted),
                    Some(12)
                )]
            ),
            (
                "free_auto_on_a_value.ri".to_owned(),
                Ruling::FreeAutoOnValue,
                vec![(Some(DiagnosticCode::FreeAutoOnValue), Some(1))]
            ),
            (
                "imports/lib.ri".to_owned(),
                Ruling::PrivateLet,
                vec![(private_let, Some(8))]
            ),
            (
                "imports/main.ri".to_owned(),
                Ruling::PrivateLet,
                vec![(private_let, Some(5))]
            ),
            (
                "objective_below.ri".to_owned(),
                Ruling::ObjectiveChoosesNothing,
                vec![(Some(DiagnosticCode::ObjectiveCanChooseNothing), Some(7))]
            ),
            (
                "objective_in_purpose.ri".to_owned(),
                Ruling::ObjectiveInPurpose,
                vec![(Some(DiagnosticCode::ObjectiveInPurpose), Some(3))]
            ),
            (
                "private_let.ri".to_owned(),
                Ruling::PrivateLet,
                vec![(private_let, Some(7))]
            ),
        ],
        "one row per file and ruling; the library's read is not repeated on the entry \
         that imports it, and the accepted file has no row"
    );
}
