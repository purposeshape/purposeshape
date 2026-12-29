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

/// Assert that `check` reports one refusal per name in `refused`, in order,
/// and no other error.
fn assert_errors_are_refusals_of(check: &FaithfulCheck, refused: &[&str], source: &str) {
    let errors = check.errors();
    let are_the_refusals = errors.len() == refused.len()
        && errors.iter().zip(refused).all(|(error, name)| {
            error.code == Some(DiagnosticCode::DerivedSubNotCompiled)
                && error.message.contains(&format!("derived sub `{name}`"))
        });
    assert!(
        are_the_refusals,
        "expected refusals of {refused:?} for:\n{source}\ngot {errors:#?}"
    );
}

/// A derived sub is an instance of its prototype's structure, so a correct
/// read of one draws no error beside the refusal.
#[test]
fn a_read_of_a_derived_sub_draws_no_second_error() {
    for read in [
        "constraint unit_b.z > 5mm",
        "constraint self.unit_b.z > 5mm",
        "let height : Length = unit_b.z",
        "let both = union(unit_a.body, unit_b.body)",
        "sub unit_c = Unit(z: unit_b.z)",
    ] {
        let source = pair(&format!(
            "sub unit_b = mirror of unit_a across plane_yz {{ }}\n    {read}"
        ));
        assert_errors_are_refusals_of(&check(&source), &["unit_b"], &source);
    }

    let source = pair(
        "sub unit_c = mirror of unit_b across plane_yz { }
    sub unit_b = mirror of unit_a across plane_yz { }
    let two = union(unit_b.body, unit_c.body)",
    );
    assert_errors_are_refusals_of(&check(&source), &["unit_c", "unit_b"], &source);
}

/// A read of a member the prototype's structure does not declare is still an
/// error of its own.
#[test]
fn a_derived_sub_has_only_its_prototypes_members() {
    let check = check(&pair(
        "sub unit_b = mirror of unit_a across plane_yz { }
    constraint unit_b.depth > 5mm",
    ));
    let messages: Vec<&str> = check.errors().iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages.len(), 2, "{messages:#?}");
    assert!(
        messages
            .iter()
            .any(|m| m.contains("'depth'") && m.contains("Unit")),
        "{messages:#?}"
    );
}

/// A derived sub whose prototype names no one instance has no known members, so
/// a read of it adds nothing to the refusal.
#[test]
fn a_read_of_a_derived_sub_of_no_single_prototype_draws_no_second_error() {
    for (prototype, others) in [
        ("missing", ""),
        ("unit_b", ""),
        (
            "units",
            "sub units : List<Unit>\n    constraint units.count == 2",
        ),
    ] {
        let source = pair(&format!(
            "{others}\n    sub unit_b = mirror of {prototype} across plane_yz {{ }}
    constraint unit_b.z > 5mm"
        ));
        assert_errors_are_refusals_of(&check(&source), &["unit_b"], &source);
    }
}

/// A connect or chain endpoint on a derived sub finds its prototype's ports.
#[test]
fn a_port_of_a_derived_sub_can_be_connected() {
    for statement in ["connect left.shaft -> hub.bore", "chain left -> hub"] {
        let source = format!(
            "import std.ports.mechanical
structure Motor {{ port shaft : out MechanicalPort {{}} }}
structure Hub {{ port bore : in MechanicalPort {{}} }}
structure Drive {{
    sub right = Motor()
    sub left = mirror of right across plane_yz {{ }}
    sub hub = Hub()
    {statement}
}}
"
        );
        assert_errors_are_refusals_of(&check(&source), &["left"], &source);
    }
}

/// A trait's derived sub is refused once, and no conformer is asked for a sub
/// of the empty structure name it parses with.
#[test]
fn a_derived_sub_in_a_trait_is_not_required_of_its_conformers() {
    let source = "structure Unit { param z : Length = 80mm }
trait Paired {
    sub unit_a : Unit
    sub unit_b = mirror of unit_a across plane_yz { }
}
structure Declares : Paired {
    sub unit_a = Unit()
    sub unit_b = Unit()
}
structure Omits : Paired { sub unit_a = Unit() }
";
    assert_errors_are_refusals_of(&check(source), &["unit_b"], source);
}

/// A derived sub meets a trait's requirement of its prototype's structure, and
/// of no other.
#[test]
fn a_derived_sub_satisfies_a_requirement_of_its_prototypes_structure() {
    let conformer = |required: &str| {
        format!(
            "structure Unit {{ param z : Length = 80mm }}
structure Other {{ }}
trait Paired {{ sub unit_b : {required} }}
structure Pair : Paired {{
    sub unit_a = Unit()
    sub unit_b = mirror of unit_a across plane_yz {{ }}
}}
"
        )
    };
    let source = conformer("Unit");
    assert_errors_are_refusals_of(&check(&source), &["unit_b"], &source);

    let check = check(&conformer("Other"));
    let missing = errors_with_code(&check, DiagnosticCode::MissingRequiredSubComponent);
    assert_eq!(missing.len(), 1, "{:#?}", check.diagnostics);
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
