//! Two unguarded assignments to one target in one braces body: the first
//! holds (docs/prds/solve-on-the-core.md D19, specification 4.9), and the
//! second output warns at the second, on a channel of its own,
//! `SourceOutput.warnings`, which holds the second output's own coded
//! warnings alone (leaf ψ₃, #12085).

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval_source::SourceOutput;

use crate::common::accepted;

fn compiled(source: &str) -> SourceOutput {
    accepted(Path::new("repeated_assignments.ri"), source)
}

fn assert_no_error(output: &SourceOutput) {
    let errors: Vec<&Diagnostic> = output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "no error: {errors:#?}");
}

/// Assert `source` raises exactly one warning, `RepeatedBracesAssignment`,
/// labelled at `second` and naming it and `first`.
fn assert_one_repeat(source: &str, first: &str, second: &str) {
    let output = compiled(source);
    assert_no_error(&output);
    assert_eq!(output.warnings.len(), 1, "{:#?}", output.warnings);
    let warning = &output.warnings[0];
    assert_eq!(
        warning.code,
        Some(DiagnosticCode::RepeatedBracesAssignment),
        "{warning:#?}"
    );
    assert_eq!(warning.severity, Severity::Warning, "{warning:#?}");
    let label = warning
        .labels
        .first()
        .unwrap_or_else(|| panic!("the warning is labelled: {warning:?}"));
    assert_eq!(
        &source[label.span.start as usize..label.span.end as usize],
        second,
        "labelled at the second assignment: {warning:#?}"
    );
    for needle in [format!("`{second}`"), format!("`{first}`")] {
        assert!(
            warning.message.contains(&needle),
            "the warning names {needle}: {}",
            warning.message
        );
    }
}

fn assert_no_warning(source: &str) {
    let output = compiled(source);
    assert_no_error(&output);
    assert!(
        output.warnings.is_empty(),
        "no warning: {:#?}\n{source}",
        output.warnings
    );
}

#[test]
fn a_name_assigned_twice_unguarded_warns_at_the_second() {
    assert_one_repeat(
        "structure def LeafP    { param w : Length = 3mm }\n\
         structure def TwoPlain { sub p : LeafP { w = 5mm   w = 6mm } }\n",
        "w = 5mm",
        "w = 6mm",
    );
}

#[test]
fn a_path_assigned_twice_unguarded_warns_at_the_second() {
    assert_one_repeat(
        "structure def LeafP   { param w : Length = 3mm }\n\
         structure def MidP    { sub leaf : LeafP }\n\
         structure def TwoPath { sub m : MidP { leaf.w = 5mm   leaf.w = 6mm } }\n",
        "leaf.w = 5mm",
        "leaf.w = 6mm",
    );
}

#[test]
fn a_keyed_entry_assigning_twice_warns_once() {
    assert_one_repeat(
        "structure def Rib { param t : Length = 3mm }\n\
         structure def Deck { sub ks : Keyed<Rib> { \"a\" => { t = 4mm   t = 5mm } } }\n",
        "t = 4mm",
        "t = 5mm",
    );
}

#[test]
fn repeats_of_which_any_is_guarded_raise_no_warning() {
    assert_no_warning(
        "structure def LeafP { param w : Length = 3mm }\n\
         structure def Two { param a : Bool = true   param b : Bool = false   \
         sub p : LeafP { w = 5mm where a   w = 6mm where b } }\n",
    );
    assert_no_warning(
        "structure def LeafP { param w : Length = 3mm }\n\
         structure def Two { param a : Bool = true   \
         sub p : LeafP { w = 5mm where a   w = 6mm } }\n",
    );
}

#[test]
fn different_targets_raise_no_warning() {
    assert_no_warning(
        "structure def LeafP { param w : Length = 3mm   param v : Length = 1mm }\n\
         structure def MidP  { param w : Length = 2mm   sub leaf : LeafP }\n\
         structure def Two   { sub m : MidP { leaf.w = 5mm   leaf.v = 6mm } }\n\
         structure def Three { sub m : MidP { w = 5mm   leaf.w = 6mm } }\n",
    );
}

#[test]
fn the_channel_holds_the_second_outputs_own_warnings_alone() {
    let output = compiled(
        "structure def A { param w : Length = 1mm   \
         let k : Length = if nonesuch(1) > 0 then w else w }\n",
    );
    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Warning),
        "the expression compiler warns on this source: {:#?}",
        output.diagnostics
    );
    assert!(
        output.warnings.is_empty(),
        "no warning of the second output's own: {:#?}",
        output.warnings
    );
}
