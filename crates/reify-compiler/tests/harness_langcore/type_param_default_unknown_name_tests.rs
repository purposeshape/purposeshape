//! A type-parameter default that names nothing is one coded error at the
//! default, in every declaration kind that declares a type-parameter list, never
//! a guessed `StructureRef` (#5994; #8151 case b).

use reify_core::{Diagnostic, DiagnosticCode};
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};

/// Check `source` as `reify check` would, as the file
/// `type_param_default_unknown_name.ri`.
fn faithful(source: &str) -> FaithfulCheck {
    check_source_as("type_param_default_unknown_name", source)
}

/// The written default every row is instantiated with, in place of `DEFAULT`.
const PLACEHOLDER: &str = "DEFAULT";

/// One declaration kind that declares a type-parameter list: its label and its
/// source, with `DEFAULT` where the first defaulted parameter's default goes.
struct Row {
    kind: &'static str,
    decl: &'static str,
}

/// Every declaration position the grammar admits a type-parameter default in.
fn rows() -> Vec<Row> {
    vec![
        Row {
            kind: "structure def",
            decl: "structure def W<T = DEFAULT> { param d : Real = 1.0 }",
        },
        Row {
            kind: "occurrence def",
            decl: "occurrence def O<T = DEFAULT> { param scale : Length = 1mm }",
        },
        Row {
            kind: "enum",
            decl: "enum H<T = DEFAULT> { A }",
        },
        Row {
            kind: "trait",
            decl: "trait Tr<T = DEFAULT> { param w : Length }",
        },
        Row {
            kind: "fn",
            decl: "fn f<T = DEFAULT>(x: Real) -> Real { x }",
        },
        Row {
            kind: "constraint def",
            decl: "constraint def C<T = DEFAULT> {\n    param x : Length\n    x > 0mm\n}",
        },
        Row {
            kind: "type alias",
            decl: "type P<T = DEFAULT> = T",
        },
        Row {
            kind: "purpose",
            decl: "purpose sized<T = DEFAULT>(subject : Structure) {\n    constraint subject.t >= 1mm\n}",
        },
        Row {
            kind: "joint",
            decl: "joint cyl<T = DEFAULT>(a: Axis, b: Axis) \
                   with { angle: Angle, travel: Length } = concentric(a, b)",
        },
        Row {
            kind: "associated fn",
            decl: "structure def G {\n    param d : Length = 1mm\n    \
                   fn g<T = DEFAULT>(self, x: Real) -> Real { x }\n}",
        },
        Row {
            kind: "purpose-nested structure def",
            decl: "purpose outer(subject : Structure) {\n    constraint subject.t >= 1mm\n    \
                   structure def Inner<T = DEFAULT> {\n        param t : Length = 2mm\n    }\n}",
        },
    ]
}

/// `row`'s source with `default` written in place of `DEFAULT`, checked as
/// `reify check` would.
fn compile_row(row: &Row, default: &str) -> (String, FaithfulCheck) {
    assert!(
        row.decl.contains(PLACEHOLDER),
        "fixture bug: {} row has no {PLACEHOLDER} placeholder",
        row.kind
    );
    let source = format!("{}\n", row.decl.replacen(PLACEHOLDER, default, 1));
    let check = faithful(&source);
    (source, check)
}

fn messages(diagnostics: &[&Diagnostic]) -> Vec<String> {
    diagnostics.iter().map(|d| d.message.clone()).collect()
}

/// Why `check`, of `source` with the default `Nope`, is not the one coded
/// error at the default; `None` when it is.
fn unknown_name_problem(source: &str, check: &FaithfulCheck) -> Option<String> {
    let errors = check.errors();
    let [error] = errors.as_slice() else {
        return Some(format!(
            "expected exactly one Error, got {}: {:?}",
            errors.len(),
            messages(&errors)
        ));
    };
    if error.code != Some(DiagnosticCode::UnresolvedType) {
        return Some(format!(
            "expected code UnresolvedType, got {:?}: {:?}",
            error.code, error.message
        ));
    }
    let start = source.find("Nope").expect("the source writes Nope") as u32;
    let end = start + "Nope".len() as u32;
    let inside = error
        .labels
        .first()
        .is_some_and(|l| start <= l.span.start && l.span.end <= end);
    if !inside {
        return Some(format!(
            "expected the primary label inside the written default {start}..{end}, got {:?}",
            error.labels.first().map(|l| l.span)
        ));
    }
    if !(error.message.contains("'T'") && error.message.contains("Nope")) {
        return Some(format!(
            "expected the message to name the parameter 'T' and Nope: {:?}",
            error.message
        ));
    }
    None
}

/// (a)+(b) Every row with `T = Nope` draws exactly one coded `UnresolvedType`
/// error labelled at the default, naming `T` and `Nope`.
#[test]
fn unknown_name_in_a_default_is_one_coded_error_at_the_default_in_every_kind() {
    let failures: Vec<String> = rows()
        .iter()
        .filter_map(|row| {
            let (source, check) = compile_row(row, "Nope");
            unknown_name_problem(&source, &check).map(|p| format!("{}: {p}", row.kind))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Control: the same rows with `T = Length` draw no Error, so the error above is
/// the default's and nothing else in the row.
#[test]
fn known_name_in_a_default_draws_no_error_in_any_kind() {
    let failures: Vec<String> = rows()
        .iter()
        .filter_map(|row| {
            let (_, check) = compile_row(row, "Length");
            let errors = check.errors();
            (!errors.is_empty()).then(|| format!("{}: {:?}", row.kind, messages(&errors)))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Control: a default using a `Dimension`-bounded earlier sibling in a
/// dimension slot (`<Q: Dimension, T = Scalar<Q>>`) draws no Error in any kind:
/// the sibling keeps its kind in the default, as in an annotation.
#[test]
fn dimension_kinded_sibling_in_a_default_draws_no_error_in_any_kind() {
    let failures: Vec<String> = rows()
        .iter()
        .filter_map(|row| {
            let written = row
                .decl
                .replacen("T = DEFAULT", "Q: Dimension, T = Scalar<Q>", 1);
            assert_ne!(
                written, row.decl,
                "fixture bug: {} row has no `T = DEFAULT`",
                row.kind
            );
            let check = faithful(&format!("{written}\n"));
            let errors = check.errors();
            (!errors.is_empty()).then(|| format!("{}: {:?}", row.kind, messages(&errors)))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// An unknown name nested in an applied default is exactly one Error too, and
/// it names the unknown name.
#[test]
fn unknown_name_nested_in_an_applied_default_is_one_error() {
    let check = faithful("structure def W<T = List<Nope>> { param d : Real = 1.0 }\n");
    let errors = check.errors();
    let [error] = errors.as_slice() else {
        panic!("expected exactly one Error: {:?}", messages(&errors));
    };
    assert!(error.message.contains("Nope"), "{:?}", error.message);
}
