//! The check-faithful rung's contract, through its public seam
//! (`reify_test_support::check_faithful`, PRD
//! `docs/prds/v0_6/spec-conformance-suite.md` §8.6).
//!
//! Every case discriminates the faithful rung from the ambient rungs it
//! replaces on one of the four unfaithfulness axes: module identity, the real
//! constraint checker, the stdlib prelude, and parse/compile staging. Cases
//! assert on severity, code, phase and span only, never on message text.
//!
//! Compiled only with the `check-faithful` feature (the workspace build
//! enables it through `eval-helpers`; on its own:
//! `cargo test -p reify-test-support --features check-faithful --test check_faithful`).

// bootstrap-rung:allow — each case contrasts the check-faithful rung with the bootstrap rung it replaces
#![cfg(feature = "check-faithful")]

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_test_support::check_faithful::{
    FaithfulCheck, FaithfulPhase, check_file, check_file_source, check_source_as,
};
use reify_test_support::temp_dirs::prefixed_tempdir;

fn has_code(check: &FaithfulCheck, code: DiagnosticCode) -> bool {
    check
        .diagnostics
        .iter()
        .any(|d| d.diagnostic.code == Some(code))
}

fn primary_span(d: &Diagnostic) -> Option<(u32, u32)> {
    d.labels
        .first()
        .filter(|l| !l.span.is_prelude())
        .map(|l| (l.span.start, l.span.end))
}

fn errors(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

/// Axis 3 — module identity is the file stem, not a hardcoded `test`: the
/// File-site compile checks the module header against it.
#[test]
fn the_module_name_is_the_file_stem_the_header_is_checked_against() {
    let src = "module gadget\n\nstructure def S {\n    param w : Length = 1mm\n}\n";

    let mismatched = check_source_as("widget", src);
    assert!(
        has_code(&mismatched, DiagnosticCode::ModulePathMismatch),
        "`module gadget` checked as widget.ri must draw E_MODULE_PATH_MISMATCH, got: {:?}",
        mismatched.diagnostics
    );
    assert!(
        mismatched
            .diagnostics
            .iter()
            .filter(|d| d.diagnostic.code == Some(DiagnosticCode::ModulePathMismatch))
            .all(|d| d.phase == FaithfulPhase::Check),
        "the header check is a compile-phase diagnostic, got: {:?}",
        mismatched.diagnostics
    );

    let matching = check_source_as("gadget", src);
    assert!(
        !has_code(&matching, DiagnosticCode::ModulePathMismatch),
        "`module gadget` checked as gadget.ri matches its location, got: {:?}",
        matching.diagnostics
    );

    // The ambient rung has no file location, so it never checks the header.
    let ambient = reify_test_support::bootstrap_compile_source_named(src, "widget");
    assert!(
        !ambient
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::ModulePathMismatch)),
        "the ambient rung is expected NOT to check the header (that is axis 3), got: {:?}",
        ambient.diagnostics
    );
}

/// The constant-foldable `auto:` source of reify-compiler's
/// `compile_program_import_uses_stub`: its only candidate's constraint is
/// constant-false.
const INFEASIBLE_AUTO: &str = r#"
trait Seal {}
pub structure def GasketSeal : Seal { param d : Real = 2.0 }
pub structure def Bearing<T: Seal> {
    param seal : T
    constraint 0 > 1
}
pub structure def Assembly { sub b = Bearing<auto: Seal>() }
"#;

/// Axis 1 — the real constraint checker: `reify check` judges the
/// constant-false constraint and rejects every candidate, where the stub
/// (Indeterminate) checker of the ambient rung accepts them.
#[test]
fn the_real_checker_rejects_infeasible_auto_candidates() {
    let faithful = check_source_as("bearing", INFEASIBLE_AUTO);
    assert!(
        faithful
            .diagnostics
            .iter()
            .any(|d| d.phase == FaithfulPhase::Check
                && d.diagnostic.severity == Severity::Error
                && d.diagnostic.code == Some(DiagnosticCode::AutoTypeParamNoCandidate)),
        "the real checker must reject the constant-false candidate with \
         E_AUTO_TYPE_PARAM_NO_CANDIDATE, got: {:?}",
        faithful.diagnostics
    );

    let ambient = reify_test_support::bootstrap_compile_source_with_stdlib(INFEASIBLE_AUTO);
    assert!(
        !ambient
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::AutoTypeParamNoCandidate)),
        "the ambient rung's stub checker is expected to accept the candidate (that is \
         axis 1), got: {:?}",
        ambient.diagnostics
    );
}

/// `reify check` stops at parse errors: they are reported, tagged Parse, each
/// at its own span, and nothing is compiled.
#[test]
fn a_parse_error_is_reported_in_the_parse_phase_and_stops_the_check() {
    let check = check_source_as("broken", "structure def {\n");
    assert!(
        check.program.is_none(),
        "reify check compiles nothing once parsing fails"
    );
    assert!(
        !check.diagnostics.is_empty(),
        "the parse errors must be reported"
    );
    for d in &check.diagnostics {
        assert_eq!(d.phase, FaithfulPhase::Parse, "got: {d:?}");
        assert_eq!(d.diagnostic.severity, Severity::Error, "got: {d:?}");
        assert!(
            primary_span(&d.diagnostic).is_some(),
            "every parse error carries its primary span, got: {d:?}"
        );
    }
    assert!(
        !check.errors().is_empty(),
        "errors() includes the parse-phase errors"
    );
}

/// Every compile diagnostic is returned, in the Check phase, each at a span.
#[test]
fn every_compile_error_is_returned_untruncated() {
    let src = "\
module trio

structure def A {
    param x : Length = nope_alpha
}

structure def B {
    param y : Length = nope_beta
}

structure def C {
    param z : Length = nope_gamma
}
";
    let check = check_source_as("trio", src);
    assert!(check.program.is_some(), "the source parses");
    let errors: Vec<_> = check
        .diagnostics
        .iter()
        .filter(|d| d.diagnostic.severity == Severity::Error)
        .collect();
    for d in &errors {
        assert_eq!(d.phase, FaithfulPhase::Check, "got: {d:?}");
    }
    for name in ["nope_alpha", "nope_beta", "nope_gamma"] {
        let offset = src.find(name).expect("the name is in the source") as u32;
        assert!(
            errors.iter().any(|d| primary_span(&d.diagnostic)
                .is_some_and(|(start, end)| start <= offset && offset < end)),
            "the unresolved `{name}` must have its own Error at its span; errors: {errors:?}"
        );
    }
    assert_eq!(
        check.errors().len(),
        errors.len(),
        "errors() is every Error-severity diagnostic"
    );
}

/// Axis 2 — the stdlib: a std item named through its import is visible, as
/// under `reify check`; the ambient empty-prelude rung cannot see it.
#[test]
fn a_std_item_resolves_through_its_import() {
    let src = "\
module plate

import std.si_units

structure def Plate {
    param e : Pressure = 200GPa
}
";
    let faithful = check_source_as("plate", src);
    let faithful_errors = faithful.errors();
    assert!(
        faithful_errors.is_empty(),
        "`import std.si_units` makes GPa visible under reify check, got: {faithful_errors:?}"
    );
    assert!(
        errors(&faithful.entry().diagnostics).is_empty(),
        "entry() is the compiled entry module, got: {:?}",
        faithful.entry().diagnostics
    );

    let ambient = reify_test_support::bootstrap_compile_source(src);
    assert!(
        !errors(&ambient.diagnostics).is_empty(),
        "the ambient empty-prelude rung is expected not to resolve GPa (that is axis 2), \
         got: {:?}",
        ambient.diagnostics
    );
}

const SIBLING: &str = "\
module sibling

pub structure def Pulley {
    param width : Length = 10mm
}
";

const ENTRY: &str = "\
module rig

import sibling

structure def Rig {
    sub p = Pulley()
}
";

/// An anonymous source is a lone file: a user import does not resolve. A real
/// file resolves it from its own directory, as the binary does.
#[test]
fn a_user_import_resolves_only_beside_a_real_file() {
    let lone = check_source_as("rig", ENTRY);
    assert!(
        !lone.errors().is_empty(),
        "check_source_as compiles a lone file, so `import sibling` must not resolve, got: {:?}",
        lone.diagnostics
    );

    let dir = prefixed_tempdir("check-faithful-sibling-");
    let entry = dir.path().join("rig.ri");
    std::fs::write(&entry, ENTRY).expect("write rig.ri");
    std::fs::write(dir.path().join("sibling.ri"), SIBLING).expect("write sibling.ri");
    let beside = check_file(&entry);
    let beside_errors = beside.errors();
    assert!(
        beside_errors.is_empty(),
        "check_file resolves `import sibling` from rig.ri's own directory, got: \
         {beside_errors:?}"
    );
}

/// A caller that has already read a file hands its text over: that text is
/// what is compiled, at the file's own path (its stem and its directory).
#[test]
fn check_file_source_compiles_the_given_text_at_the_files_path() {
    let dir = prefixed_tempdir("check-faithful-given-");
    let entry = dir.path().join("rig.ri");
    std::fs::write(&entry, ENTRY).expect("write rig.ri");
    std::fs::write(dir.path().join("sibling.ri"), SIBLING).expect("write sibling.ri");

    let given = check_file_source(&entry, ENTRY);
    assert!(
        given.errors().is_empty(),
        "`import sibling` resolves from the path's directory, got: {:?}",
        given.diagnostics
    );
    assert_eq!(
        format!("{:?}", given.diagnostics),
        format!("{:?}", check_file(&entry).diagnostics),
        "the file's own text gives exactly check_file's report"
    );

    // Text that differs from the file on disk is what is checked.
    let broken = check_file_source(&entry, "structure def {\n");
    assert!(
        broken.program.is_none() && !broken.diagnostics.is_empty(),
        "the given text, not the file's, is parsed: {:?}",
        broken.diagnostics
    );
    assert!(
        broken
            .diagnostics
            .iter()
            .all(|d| d.phase == FaithfulPhase::Parse),
        "{:?}",
        broken.diagnostics
    );
}
