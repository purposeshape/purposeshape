//! Part 1: a file the existing compile accepts and the second output refuses
//! is listed once per ruling, with each of its own refusals' code and line.

use reify_core::DiagnosticCode;

use crate::fixture_tree::fixture_repo;
use crate::rulings::Ruling;
use crate::sweep::sweep;

/// A read of a `let` that is not `pub` from another definition, at line 7.
const PRIVATE_LET: &str = "structure def A {\n    \
                               let x = 1mm\n\
                           }\n\
                           \n\
                           structure def B {\n    \
                               sub a : A\n    \
                               let y = a.x\n\
                           }\n";

/// A purpose that holds an objective at line 3 and is applied nowhere.
const OBJECTIVE_IN_PURPOSE: &str = "purpose lean(subject : Structure) {\n    \
                                        constraint subject.t >= 1mm\n    \
                                        minimize subject.t\n\
                                    }\n";

/// A library whose `Holder` reads `Plate`'s private `let` at line 8.
const LIB: &str = "pub structure def Plate {\n    \
                       param t : Length = 3mm\n    \
                       let area = t * 40mm\n\
                   }\n\
                   \n\
                   pub structure def Holder {\n    \
                       sub p : Plate\n    \
                       let a = p.area\n\
                   }\n";

/// An entry that imports the library and reads the same `let` at line 5.
const MAIN: &str = "import lib\n\
                    \n\
                    structure def Rig {\n    \
                        sub p : Plate\n    \
                        let b = p.area\n\
                    }\n";

const BOTH_ACCEPT: &str = "structure def Plate {\n    \
                               param t : Length = 3mm\n    \
                               constraint t >= 1mm\n\
                           }\n";

/// The files this test sweeps, each at its repo-relative path.
pub fn fixtures() -> Vec<(&'static str, String)> {
    [
        ("private_let.ri", PRIVATE_LET),
        ("objective_in_purpose.ri", OBJECTIVE_IN_PURPOSE),
        ("imports/lib.ri", LIB),
        ("imports/main.ri", MAIN),
        ("both_accept.ri", BOTH_ACCEPT),
    ]
    .into_iter()
    .map(|(path, text)| (path, text.to_owned()))
    .collect()
}

type Row = (String, Ruling, Vec<(Option<DiagnosticCode>, Option<usize>)>);

#[test]
fn each_file_is_listed_under_its_ruling_with_only_its_own_refusals() {
    let repo = fixture_repo(&fixtures());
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
