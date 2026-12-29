//! A derived sub (`mirror of …` / `image of …`) parses but is not compiled: the
//! compiler refuses it with one coded error that names the sub, its prototype
//! and #6616, the task that lowers the arm.

use reify_core::{Diagnostic, DiagnosticCode};
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};

/// The two-arm assembly of tests/prd-gate/fixtures/adt_mirror_of_arm.ri, with
/// `derived_sub` as its second arm.
fn pair(derived_sub: &str) -> String {
    format!(
        "structure Unit {{ param z : Length = 80mm
    let body = box(10mm, 10mm, z) }}
structure Pair {{
    sub unit_a = Unit() at transform3(orient_identity(), vec3(100mm, 0mm, 0mm))
    {derived_sub}
}}
"
    )
}

fn check(source: &str) -> FaithfulCheck {
    check_source_as("derived_pair", source)
}

fn errors_with_code(check: &FaithfulCheck, code: DiagnosticCode) -> Vec<&Diagnostic> {
    check
        .errors()
        .into_iter()
        .filter(|d| d.code == Some(code))
        .collect()
}

/// The source text under `diagnostic`'s first label.
fn first_label_text<'s>(diagnostic: &Diagnostic, source: &'s str) -> &'s str {
    let label = diagnostic
        .labels
        .first()
        .unwrap_or_else(|| panic!("the refusal carries a label: {diagnostic:?}"));
    &source[label.span.start as usize..label.span.end as usize]
}

/// Assert that refusing `derived_sub`, a `<word> of unit_a` sub named
/// `unit_b`, is all `reify check` says against the source holding it.
fn assert_only_refused(derived_sub: &str, word: &str) {
    let source = pair(derived_sub);
    let check = check(&source);
    let errors = check.errors();
    let [refusal] = errors[..] else {
        panic!("expected exactly the refusal, got {errors:#?}");
    };
    assert_eq!(
        refusal.code,
        Some(DiagnosticCode::DerivedSubNotCompiled),
        "{refusal:?}"
    );
    for needle in ["`unit_b`", &format!("`{word} of unit_a`"), "#6616"] {
        assert!(
            refusal.message.contains(needle),
            "the refusal names {needle}: {}",
            refusal.message
        );
    }
    assert_eq!(first_label_text(refusal, &source), derived_sub);
}

#[test]
fn a_mirror_derived_sub_is_refused_as_not_compiled() {
    assert_only_refused(
        "sub unit_b = mirror of unit_a across plane_yz { z = 55mm }",
        "mirror",
    );
}

#[test]
fn an_image_derived_sub_is_refused_as_not_compiled() {
    assert_only_refused(
        "sub unit_b = image of unit_a under \
         transform3(orient_identity(), vec3(0mm, 50mm, 0mm)) { z = 55mm }",
        "image",
    );
}

/// The refusal reaches a guarded branch. `sub declarations in guarded blocks
/// are not yet supported` is a separate error about the same sub.
#[test]
fn a_derived_sub_in_a_guarded_branch_is_refused_too() {
    let check = check(&pair(
        "param on : Bool = true
    where on {
        sub unit_b = mirror of unit_a across plane_yz { }
    }",
    ));
    let refusals = errors_with_code(&check, DiagnosticCode::DerivedSubNotCompiled);
    assert_eq!(refusals.len(), 1, "{:#?}", check.diagnostics);
    let unknown = errors_with_code(&check, DiagnosticCode::UnknownSubStructure);
    assert!(unknown.is_empty(), "{unknown:#?}");
}

/// A plain sub of a structure that does not exist is still an unknown one.
#[test]
fn a_plain_sub_of_an_unknown_structure_is_not_a_derived_sub() {
    let check = check("structure S { sub x = Missing() }\n");
    let unknown = errors_with_code(&check, DiagnosticCode::UnknownSubStructure);
    assert_eq!(unknown.len(), 1, "{:#?}", check.diagnostics);
    let refusals = errors_with_code(&check, DiagnosticCode::DerivedSubNotCompiled);
    assert!(refusals.is_empty(), "{refusals:#?}");
}
