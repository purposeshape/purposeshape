//! `cost_robustness_tradeoff` is not accepted (docs/prds/solve-on-the-core.md,
//! section 5.7 and decision D14): a `minimize` or `maximize` whose expression
//! is a call of it is a compile error of the second output, wherever the
//! objective is written. The rule reads the call's name, so the sources here
//! need no money.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};

use crate::common::accepted;

/// The message every refusal of the tradeoff carries.
const MESSAGE: &str = "`cost_robustness_tradeoff` is not accepted; write the cost itself as the \
                       objective, and any margin as a constraint where it is wanted";

/// The diagnostics compiling `source` reports.
fn compiled(source: &str) -> Vec<Diagnostic> {
    accepted(Path::new("tradeoff_objective.ri"), source).diagnostics
}

/// The refusals of the tradeoff among `diagnostics`.
fn refusals(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .filter(|diagnostic| {
            diagnostic.code == Some(DiagnosticCode::CostRobustnessTradeoffNotAccepted)
        })
        .collect()
}

/// The refusals of the tradeoff compiling `source` reports.
fn refused(source: &str) -> Vec<Diagnostic> {
    refusals(compiled(source))
}

/// The text of `source` that the one refusal `source` reports marks, after
/// checking its severity and message.
fn marked_by_the_one_refusal(source: &str) -> &str {
    let refused = refused(source);
    let [one] = refused.as_slice() else {
        panic!("expected one CostRobustnessTradeoffNotAccepted for\n{source}\ngot {refused:#?}");
    };
    assert_eq!(one.severity, Severity::Error, "{source}");
    assert_eq!(one.message, MESSAGE, "{source}");
    let [label] = one.labels.as_slice() else {
        panic!("expected one label, got {one:#?}\n{source}");
    };
    &source[label.span.start as usize..label.span.end as usize]
}

#[test]
fn a_minimize_of_the_tradeoff_is_refused_at_the_objective() {
    let source = "structure def Asm {\n    param c : Real = 2.0\n    minimize \
                  cost_robustness_tradeoff(c, 0.5)\n}\n";
    let marked = marked_by_the_one_refusal(source);
    assert!(
        marked.starts_with("minimize cost_robustness_tradeoff("),
        "marked `{marked}`"
    );
}

#[test]
fn a_maximize_of_the_tradeoff_is_refused_alike() {
    let source = "structure def Asm {\n    param c : Real = 2.0\n    maximize \
                  cost_robustness_tradeoff(c, 0.5)\n}\n";
    let marked = marked_by_the_one_refusal(source);
    assert!(
        marked.starts_with("maximize cost_robustness_tradeoff("),
        "marked `{marked}`"
    );
}

#[test]
fn the_tradeoff_written_under_a_guard_or_in_a_subs_braces_is_refused_once() {
    let guarded = "structure def Asm {\n    param c : Real = 2.0\n    param on : Bool = true\n    \
                   where on { minimize cost_robustness_tradeoff(c, 0.5) }\n}\n";
    let in_braces = "structure def Inner { param c : Real = 2.0 }\n\
                     structure def Asm {\n    sub i : Inner { minimize \
                     cost_robustness_tradeoff(c, 0.5) }\n}\n";
    for source in [guarded, in_braces] {
        let marked = marked_by_the_one_refusal(source);
        assert!(
            marked.starts_with("minimize cost_robustness_tradeoff("),
            "marked `{marked}`\n{source}"
        );
    }
}

#[test]
fn an_objective_of_another_expression_is_not_refused() {
    for objective in ["minimize c", "maximize c"] {
        let source =
            format!("structure def Asm {{\n    param c : Real = auto\n    {objective}\n}}\n");
        let diagnostics = compiled(&source);
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.severity != Severity::Error),
            "{source}\nreported {diagnostics:#?}"
        );
        let refused = refusals(diagnostics);
        assert!(refused.is_empty(), "{source}\nreported {refused:#?}");
    }
}
