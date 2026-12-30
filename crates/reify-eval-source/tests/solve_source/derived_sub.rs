//! A derived sub (`mirror of …` / `image of …`) parses but is not lowered: the
//! second output refuses it with the one coded error the existing compile
//! gives it, once for each place one is written, and lists it in its
//! definition's member table with nothing it writes.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval_source::{DeclaredType, MemberKind};

use crate::common::accepted;
use crate::members::{error_codes, member, table};

/// A structure to derive from and an assembly of it, whose body writes
/// `members` after the prototype `unit_a`.
fn pair(members: &str) -> String {
    format!(
        "structure def Unit {{ param z : Length = 80mm }}
structure def Pair {{
    sub unit_a = Unit()
    {members}
}}
"
    )
}

/// The errors compiling `source` reports.
fn errors(source: &str) -> Vec<Diagnostic> {
    let mut diagnostics = accepted(Path::new("derived_sub.ri"), source).diagnostics;
    diagnostics.retain(|diagnostic| diagnostic.severity == Severity::Error);
    diagnostics
}

/// How many of `errors` carry the code `code`.
fn count(errors: &[Diagnostic], code: DiagnosticCode) -> usize {
    errors
        .iter()
        .filter(|error| error.code == Some(code))
        .count()
}

/// Check that the refusal of `derived_sub`, a `<word> of unit_a` sub named
/// `unit_b`, is the only error the assembly holding it reports.
fn assert_only_refused(derived_sub: &str, word: &str) {
    let source = pair(derived_sub);
    let errors = errors(&source);
    let [refusal] = errors.as_slice() else {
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
    let label = refusal.labels.first().expect("the refusal carries a label");
    assert_eq!(
        &source[label.span.start as usize..label.span.end as usize],
        derived_sub
    );
}

/// Check that `source` reports one refusal of a derived sub, and no sub of an
/// unknown structure.
fn assert_one_refusal(source: &str) {
    let errors = errors(source);
    let refusals = count(&errors, DiagnosticCode::DerivedSubNotCompiled);
    assert_eq!(refusals, 1, "{source}\n{errors:#?}");
    let unknown = count(&errors, DiagnosticCode::UnknownSubStructure);
    assert_eq!(unknown, 0, "{source}\n{errors:#?}");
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
         transform3(orient_identity(), vec3(0mm, 50mm, 0mm)) { }",
        "image",
    );
}

#[test]
fn a_derived_sub_in_a_guarded_block_is_refused_once() {
    assert_one_refusal(&pair(
        "param on : Bool = true
    where on {
        sub unit_b = mirror of unit_a across plane_yz { }
    }",
    ));
}

/// A trait's sub is lowered in the table of every structure that conforms to
/// the trait, and refused where it is written.
#[test]
fn a_derived_sub_in_a_trait_is_refused_once_however_many_conform() {
    assert_one_refusal(
        "structure def Unit { param z : Length = 80mm }
trait Paired {
    sub unit_a : Unit
    sub unit_b = mirror of unit_a across plane_yz { }
}
structure def First : Paired { sub unit_a = Unit() }
structure def Second : Paired { sub unit_a = Unit() }
",
    );
}

/// The derived sub stays in the table, marked as not lowered: nothing it
/// writes is, neither its assignment, its `let` nor its `at`.
#[test]
fn a_derived_sub_is_listed_rejected_with_nothing_it_writes() {
    let source = pair(
        "sub unit_b = mirror of unit_a across plane_yz { z = 55mm  let k = z } \
         at transform3(orient_identity(), vec3(0mm, 50mm, 0mm))",
    );
    let output = accepted(Path::new("derived_sub.ri"), &source);
    assert_eq!(
        error_codes(&output),
        [Some(DiagnosticCode::DerivedSubNotCompiled)],
        "{:#?}",
        output.diagnostics
    );

    let pair = table(&output, "Pair");
    assert!(!member(pair, "unit_a").rejected, "{pair:#?}");
    let derived = member(pair, "unit_b");
    assert_eq!(derived.kind, MemberKind::Sub);
    assert!(derived.rejected, "{derived:#?}");
    assert_eq!(derived.declared_type, DeclaredType::None);
    assert_eq!(derived.unit, None);
    assert_eq!(derived.arguments, []);
    assert_eq!(derived.path_arguments, []);
    assert_eq!(derived.at, None);
    assert_eq!(derived.collection, None);
    assert_eq!(derived.braces, None);
}
