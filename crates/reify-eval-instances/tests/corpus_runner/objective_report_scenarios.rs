//! Scenario S2 (docs/prds/solve-on-the-core.md section 10, leaf ψ₅ #12089):
//! the lines the error "this objective can choose nothing" names are lines
//! to write. Each corpus file of
//! `objective-that-can-choose-nothing-is-a-compile-error`, with the lines its
//! message gives written in place of the subs, compiles with no error and no
//! warning. `Top3`'s message names no line, so the sub it tells the designer
//! to declare is written for it. `Board`, so written, is solved.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval_instances::HostAnswer;
use reify_eval_source::compile_entry;

use crate::ordered_answers::{assert_in_both_orders, candidates, mm};
use crate::solving::solve_kinds;

/// A file of the entry, with its root.
macro_rules! source {
    ($root:literal) => {
        include_str!(concat!(
            "../corpus/solve-reports/objective-that-can-choose-nothing-is-a-compile-error-",
            $root,
            ".ri"
        ))
    };
}

/// The errors and the warnings `source` compiles with.
fn reported(source: &str) -> Vec<Diagnostic> {
    let output = compile_entry(Path::new("/nonexistent/scenario.ri"), source)
        .unwrap_or_else(|refusal| panic!("the second output lowers {source:?}: {refusal:?}"));
    let errors = output
        .diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error);
    errors.chain(output.warnings).collect()
}

/// `source` with each of `lines` in place of the sub it is written over.
fn rewritten(source: &str, lines: &[(&str, &str)]) -> String {
    lines
        .iter()
        .fold(source.to_string(), |source, (sub, line)| {
            assert_eq!(source.matches(sub).count(), 1, "`{sub}` in {source}");
            source.replace(sub, line)
        })
}

#[test]
fn scenario_s2_message_lines_compile() {
    for (source, lines) in [
        (
            source!("top"),
            vec![("sub m : Mid", "sub m : Mid { leaf.t = auto }")],
        ),
        (
            source!("panel"),
            vec![("sub r : Rivet", "sub r : Rivet { n = auto }")],
        ),
        (
            source!("walls"),
            vec![
                (
                    "sub a : Wall { rho = 2 }",
                    "sub a : Wall { rho = 2   t = auto }",
                ),
                (
                    "sub b : Wall { rho = 3 }",
                    "sub b : Wall { rho = 3   t = auto }",
                ),
            ],
        ),
        (
            source!("pinned"),
            vec![(
                "sub p : PegFit { d = 5mm }",
                "sub p : PegFit { d = 5mm   fit = auto }",
            )],
        ),
    ] {
        let reports = reported(source);
        let [error] = &reports[..] else {
            panic!("one error: {reports:#?}\n{source}");
        };
        assert_eq!(error.code, Some(DiagnosticCode::ObjectiveCanChooseNothing));
        for (_, line) in &lines {
            assert!(
                error.message.contains(&format!("here write {line}")),
                "the message names `{line}`: {}",
                error.message
            );
        }
        let written = rewritten(source, &lines);
        let left = reported(&written);
        assert!(left.is_empty(), "{left:#?}\n{written}");
    }
}

/// `Top3`'s error names no line: a value takes no path. Declared as the sub
/// it asks for, its leaf is claimed.
#[test]
fn a_value_declared_as_a_sub_is_claimed() {
    let source = source!("value");
    let reports = reported(source);
    assert!(
        matches!(&reports[..], [error] if error.message.contains("declare it as a sub")),
        "{reports:#?}"
    );
    let written = rewritten(
        source,
        &[("let v = Mid()", "sub v : Mid { leaf.t = auto }")],
    );
    let left = reported(&written);
    assert!(left.is_empty(), "{left:#?}\n{written}");
}

/// `Board` with the line its message names: the constraint pins `fit`, which
/// `Board` now decides, at 5 mm + 0.1 mm.
#[test]
fn the_line_boards_message_names_gives_the_unknown_its_value() {
    let written = rewritten(
        source!("pinned"),
        &[(
            "sub p : PegFit { d = 5mm }",
            "sub p : PegFit { d = 5mm   fit = auto }",
        )],
    );
    let tried = [mm(5.0), mm(5.0 + 0.1), mm(5.2)];
    let listed = candidates(&[("Board/auto[p.fit]", &tried)]);
    assert_in_both_orders(
        &written,
        "Board",
        &solve_kinds(),
        Some(&listed),
        &[("Board.p.fit", HostAnswer::Value(tried[1].clone()))],
    );
}
