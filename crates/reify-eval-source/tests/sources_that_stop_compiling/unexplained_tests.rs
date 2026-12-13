//! What goes under Unexplained: a panic of either compile, a refusal no
//! ruling names, and a program the second output refuses outright although
//! the existing compile accepts it.

use reify_core::{DiagnosticCode, ModulePath};
use reify_eval_source::SourceRefusal;

use crate::compiles::{Guarded, guarded};
use crate::own_diagnostics::Refusal;
use crate::rulings::Ruling;
use crate::sweep::{Category, Outcome, Record, UnexplainedKind, Verdict, record};

fn refusal(code: Option<DiagnosticCode>, line: usize) -> Refusal {
    Refusal {
        code,
        line: Some(line),
        message: format!("zz-refusal at line {line}"),
    }
}

/// The census category of `record`, and each unexplained entry as the
/// compile that panicked or the line of the refusal, with its path.
fn unexplained(record: &Record) -> Vec<(String, String)> {
    record
        .unexplained
        .iter()
        .map(|entry| {
            let what = match &entry.kind {
                UnexplainedKind::Panicked { compile, message } => {
                    format!("{compile:?} panicked: {message}")
                }
                UnexplainedKind::Unmapped(refusal) => {
                    format!("{:?} at {:?}", refusal.code, refusal.line)
                }
                UnexplainedKind::ProgramRefused(refusal) => format!("refused: {refusal:?}"),
            };
            (entry.path.clone(), what)
        })
        .collect()
}

#[test]
fn a_panic_of_either_compile_is_caught_and_listed_naming_the_compile() {
    let caught = guarded(|| -> () { panic!("zz-boom") });
    assert!(
        matches!(&caught, Guarded::Panicked(message) if message.contains("zz-boom")),
        "the guard catches the panic and keeps its message: {caught:?}"
    );

    let existing_panics = record(
        "a.ri",
        Outcome::Compiled {
            existing: Guarded::Panicked("zz-boom".to_owned()),
            second: Guarded::Returned(Ok(Vec::new())),
        },
    );
    assert_eq!(existing_panics.category, Category::Unexplained);
    assert_eq!(
        unexplained(&existing_panics),
        vec![(
            "a.ri".to_owned(),
            "Existing panicked: zz-boom".to_owned()
        )]
    );

    let second_panics_on_a_refused_file = record(
        "b.ri",
        Outcome::Compiled {
            existing: Guarded::Returned(Verdict::Refused),
            second: Guarded::Panicked("zz-bang".to_owned()),
        },
    );
    assert_eq!(
        second_panics_on_a_refused_file.category,
        Category::ExistingRefusesSecondRefuses,
        "a file the existing compile refuses keeps its category"
    );
    assert_eq!(
        unexplained(&second_panics_on_a_refused_file),
        vec![("b.ri".to_owned(), "Second panicked: zz-bang".to_owned())],
        "a panic is listed whatever the existing compile said"
    );
}

#[test]
fn a_refusal_with_no_ruling_is_unexplained_and_not_in_part_one() {
    let mixed = record(
        "c.ri",
        Outcome::Compiled {
            existing: Guarded::Returned(Verdict::Accepted),
            second: Guarded::Returned(Ok(vec![
                refusal(Some(DiagnosticCode::ParseSyntaxError), 2),
                refusal(None, 3),
                refusal(Some(DiagnosticCode::PrivateLetReadFromAnotherDefinition), 4),
            ])),
        },
    );
    assert_eq!(mixed.category, Category::Unexplained);
    assert_eq!(
        unexplained(&mixed),
        vec![
            (
                "c.ri".to_owned(),
                "Some(ParseSyntaxError) at Some(2)".to_owned()
            ),
            ("c.ri".to_owned(), "None at Some(3)".to_owned()),
        ]
    );
    let part_one: Vec<(Ruling, Vec<Option<usize>>)> = mixed
        .part_one
        .iter()
        .map(|row| {
            (
                row.ruling,
                row.refusals.iter().map(|refusal| refusal.line).collect(),
            )
        })
        .collect();
    assert_eq!(
        part_one,
        vec![(Ruling::PrivateLet, vec![Some(4)])],
        "only the refusal a ruling names is in part 1"
    );
}

#[test]
fn a_program_refused_outright_although_the_existing_compile_accepts_it_is_unexplained() {
    let refused = record(
        "d.ri",
        Outcome::Compiled {
            existing: Guarded::Returned(Verdict::Accepted),
            second: Guarded::Returned(Err(SourceRefusal::NotParsed {
                module: ModulePath::single("zz_module"),
                errors: Vec::new(),
            })),
        },
    );
    assert_eq!(refused.category, Category::Unexplained);
    let entries = unexplained(&refused);
    assert!(
        matches!(entries.as_slice(), [(path, what)] if path == "d.ri" && what.contains("zz_module")),
        "one entry naming the refusal: {entries:?}"
    );
    assert!(refused.part_one.is_empty());
}
