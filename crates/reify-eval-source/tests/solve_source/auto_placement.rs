//! Where an `auto` may be written (design 6.3 rule 2): an unknown exists
//! whenever its declaration does, so an `auto` where evaluation may skip or
//! repeat it is rejected, and an `auto` written once in a member's own value
//! is not, a guarded member's included. A member-level `match` arm group,
//! a guard too, holds only `sub name : Type`, so no `auto` is written there.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode};

use crate::common::accepted;

/// A definition with an unknown to make, and an enum to match on.
const PRELUDE: &str = "structure def Plate { param t : Length   constraint t >= 3mm }\n\
                       structure def Beam { param len : Length   constraint len >= 1mm }\n\
                       enum Kind { A, B }\n";

/// The diagnostics compiling `body`, after the prelude, reports.
fn diagnostics(body: &str) -> Vec<Diagnostic> {
    let source = format!("{PRELUDE}{body}\n");
    accepted(Path::new("auto_placement.ri"), &source).diagnostics
}

/// The diagnostics of `body` with the code `code`.
fn coded(body: &str, code: DiagnosticCode) -> Vec<Diagnostic> {
    diagnostics(body)
        .into_iter()
        .filter(|diagnostic| diagnostic.code == Some(code))
        .collect()
}

const IF_ARM: &str = "structure def Asm {\n    param big : Bool = true\n    let d = if big then \
                      Plate(t: auto) else Plate(t: 4mm)\n}";

const MATCH_ARM: &str = "structure def Asm {\n    param kind : Kind = Kind.A\n    let d = match \
                         kind {\n        A => Plate(t: auto),\n        B => Plate(t: 4mm)\n    \
                         }\n}";

const LAMBDA: &str = "structure def Asm { let f = |i : Int| Plate(t: auto) }";

const FUNCTION_BODY: &str = "fn mk() -> Plate = Plate(t: auto)\nstructure def Asm { let d = mk() }";

const MEMBER_FUNCTION_BODY: &str =
    "structure def Asm {\n    fn mk() -> Plate { Plate(t: auto) }\n    let d = mk()\n}";

const QUANTIFIER_BODY: &str =
    "structure def Asm { constraint forall w in [1mm, 2mm]: Plate(t: auto).t > w }";

const FORALL_BLOCK: &str = "structure def Asm {\n    param vs : List<Length> = [1mm, 2mm]\n    \
                            forall v in vs: constraint Plate(t: auto).t > v\n}";

/// The message of the one `AutoNotEvaluatedOnce` `body` reports.
fn not_evaluated_once(body: &str) -> String {
    match coded(body, DiagnosticCode::AutoNotEvaluatedOnce).as_slice() {
        [one] => one.message.clone(),
        other => panic!("expected one AutoNotEvaluatedOnce for\n{body}\ngot {other:#?}"),
    }
}

#[test]
fn an_auto_in_an_arm_of_an_if_is_not_evaluated_once() {
    assert_eq!(
        not_evaluated_once(IF_ARM),
        "`auto` inside an arm of an `if`; put the member under `where`, or use a collection"
    );
}

#[test]
fn an_auto_in_an_arm_of_an_expression_match_is_not_evaluated_once() {
    assert_eq!(
        not_evaluated_once(MATCH_ARM),
        "`auto` inside an arm of a `match`; put the member under `where`, or use a collection"
    );
}

#[test]
fn an_auto_in_a_lambda_is_not_evaluated_once() {
    assert_eq!(
        not_evaluated_once(LAMBDA),
        "`auto` inside a lambda; write `let u : Length = auto` outside it and pass `u` in"
    );
}

#[test]
fn an_auto_in_a_function_body_is_not_evaluated_once_module_level_or_member() {
    for body in [FUNCTION_BODY, MEMBER_FUNCTION_BODY] {
        assert_eq!(
            not_evaluated_once(body),
            "`auto` inside a function body; write `let u : Length = auto` outside it and pass \
             `u` in",
            "{body}"
        );
    }
}

#[test]
fn an_auto_in_a_quantifiers_body_or_a_forall_blocks_constraint_is_not_evaluated_once() {
    for body in [QUANTIFIER_BODY, FORALL_BLOCK] {
        assert_eq!(
            not_evaluated_once(body),
            "`auto` inside a quantifier's body; put the member under `where`, or use a \
             collection",
            "{body}"
        );
    }
}

#[test]
fn a_let_with_no_type_whose_value_is_auto_is_rejected() {
    let untyped = coded(
        "structure def Asm { let u = auto   constraint u >= 1mm }",
        DiagnosticCode::UntypedAutoLet,
    );
    let messages: Vec<&str> = untyped.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["`let u = auto` needs a type, as in `let u : Length = auto`"]
    );
}

#[test]
fn an_auto_written_once_in_a_members_own_value_is_neither_rejection() {
    let accepted = [
        "structure def Asm { param t : Length = auto }",
        "structure def Asm { let u : Length = auto }",
        "structure def Asm { sub a : Beam { len = auto } }",
        "structure def Asm { sub p = Plate(t: auto) }",
        "structure def Asm { sub ps : Keyed<Plate> { \"a\" => { t = auto } } }",
        "structure def Asm { let d = Plate(t: auto) }",
        "structure def Asm { let d = if Plate(t: auto).t > 3mm then 1 else 2 }",
        "structure def Asm {\n    param on : Bool = true\n    where on { param t : Length = auto \
         }\n}",
    ];
    for body in accepted {
        let rejected: Vec<Diagnostic> = diagnostics(body)
            .into_iter()
            .filter(|diagnostic| {
                matches!(
                    diagnostic.code,
                    Some(DiagnosticCode::AutoNotEvaluatedOnce | DiagnosticCode::UntypedAutoLet)
                )
            })
            .collect();
        assert!(rejected.is_empty(), "{body}\nreported {rejected:#?}");
    }
}

#[test]
fn an_auto_in_a_subs_braces_member_is_reported_once_as_auto_in_sub_braces() {
    let body = "structure def Asm {\n    param big : Bool = true\n    sub b : Beam {\n        \
                len = 2mm\n        let d = if big then Plate(t: auto) else Plate(t: 4mm)\n    \
                }\n}";
    assert_eq!(coded(body, DiagnosticCode::AutoInSubBraces).len(), 1);
    assert!(coded(body, DiagnosticCode::AutoNotEvaluatedOnce).is_empty());
}
