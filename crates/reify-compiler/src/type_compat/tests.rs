use super::*;
use crate::type_test_fixtures::mass_ty;

// ── Selector conformance + Selector→List<Geometry> coercion (task 4117 / β) ─

/// `type_compatible(Selector(Face), Selector(Face))` must be `true`.
///
/// Relies on the existing identity short-circuit (line 78). Already passes;
/// locked here as a regression guard.
#[test]
fn type_compatible_selector_same_kind_is_true() {
    use reify_core::ty::SelectorKind;
    assert!(
        type_compatible(
            &Type::Selector(SelectorKind::Face),
            &Type::Selector(SelectorKind::Face)
        ),
        "Selector(Face) param with Selector(Face) arg must be compatible"
    );
}

/// `type_compatible(Selector(Face), Selector(Edge))` must be `false`.
///
/// Different kinds must be rejected. Already passes via default `_ => false`
/// in `implicitly_converts_to`; locked here as a regression guard.
#[test]
fn type_compatible_selector_cross_kind_is_false() {
    use reify_core::ty::SelectorKind;
    assert!(
        !type_compatible(
            &Type::Selector(SelectorKind::Face),
            &Type::Selector(SelectorKind::Edge)
        ),
        "Selector(Face) param with Selector(Edge) arg must be incompatible"
    );
}

/// `type_compatible(List<Geometry>, Selector(Face))` must be `true`.
///
/// PRD §4.4: a selector arg coerces to a `List<Geometry>` param (one-directional).
/// RED until step-4 adds the explicit guard in `type_compatible`.
#[test]
fn type_compatible_list_geometry_param_with_selector_face_arg_is_true() {
    use reify_core::ty::SelectorKind;
    assert!(
        type_compatible(
            &Type::List(Box::new(Type::Geometry)),
            &Type::Selector(SelectorKind::Face)
        ),
        "List<Geometry> param with Selector(Face) arg must be compatible (PRD §4.4)"
    );
}

/// `type_compatible(List<Geometry>, Selector(Body))` must be `true`.
///
/// Same rule for Body-kind selectors.
/// RED until step-4 adds the explicit guard in `type_compatible`.
#[test]
fn type_compatible_list_geometry_param_with_selector_body_arg_is_true() {
    use reify_core::ty::SelectorKind;
    assert!(
        type_compatible(
            &Type::List(Box::new(Type::Geometry)),
            &Type::Selector(SelectorKind::Body)
        ),
        "List<Geometry> param with Selector(Body) arg must be compatible (PRD §4.4)"
    );
}

/// `type_compatible(List<Geometry>, Selector(Edge))` must be `true`.
///
/// Symmetry check for the Edge selector kind: the `Selector(_)` wildcard in
/// the coercion guard covers all three kinds; this test locks the Edge case
/// explicitly alongside Face and Body to guard against future kind-specific
/// narrowing of the guard.
#[test]
fn type_compatible_list_geometry_param_with_selector_edge_arg_is_true() {
    use reify_core::ty::SelectorKind;
    assert!(
        type_compatible(
            &Type::List(Box::new(Type::Geometry)),
            &Type::Selector(SelectorKind::Edge)
        ),
        "List<Geometry> param with Selector(Edge) arg must be compatible (PRD §4.4)"
    );
}

/// `type_compatible(Selector(Face), List<Geometry>)` must be `false`.
///
/// One-directional: a `List<Geometry>` arg must NOT satisfy a `Selector`-typed
/// param. Already passes (no rule admits this); locked here to prevent
/// inadvertently adding the reverse direction.
#[test]
fn type_compatible_selector_param_with_list_geometry_arg_is_false() {
    use reify_core::ty::SelectorKind;
    assert!(
        !type_compatible(
            &Type::Selector(SelectorKind::Face),
            &Type::List(Box::new(Type::Geometry))
        ),
        "Selector(Face) param with List<Geometry> arg must be incompatible (one-directional)"
    );
}

/// `type_compatible(List<Real>, Selector(Face))` must be `false`.
///
/// Only `List<Geometry>` coerces from a selector — other list element types
/// must not be widened.
#[test]
fn type_compatible_list_real_param_with_selector_arg_is_false() {
    use reify_core::ty::SelectorKind;
    assert!(
        !type_compatible(
            &Type::List(Box::new(Type::dimensionless_scalar())),
            &Type::Selector(SelectorKind::Face)
        ),
        "List<Real> param with Selector(Face) arg must be incompatible (only List<Geometry> coerces)"
    );
}

// ── AnySelector compat (task 4369 / A2) ────────────────────────────────────
//
// Contract (PRD §4.2/D3): `type_compatible(AnySelector, Selector(k))` is
// true for every concrete k (the agnostic param accepts all kinds).  The
// rule is ONE-DIRECTIONAL: a single-kind param does NOT accept an agnostic
// arg.  Non-selector arguments are also rejected.
//
// Tests (a)/(b)/(c) are RED until step-4 adds the rule in `type_compatible`.
// Tests (d)/(e)/(f)/(g) are GREEN from pre-1 and serve as regression guards.

/// (a) AnySelector param accepts a Face-kind selector arg.
/// RED until step-4.
#[test]
fn type_compatible_any_selector_param_face_arg_is_true() {
    use reify_core::ty::SelectorKind;
    assert!(
        type_compatible(&Type::AnySelector, &Type::Selector(SelectorKind::Face)),
        "AnySelector param with Selector(Face) arg must be compatible (PRD §4.2/D3)"
    );
}

/// (b) AnySelector param accepts an Edge-kind selector arg.
/// RED until step-4.
#[test]
fn type_compatible_any_selector_param_edge_arg_is_true() {
    use reify_core::ty::SelectorKind;
    assert!(
        type_compatible(&Type::AnySelector, &Type::Selector(SelectorKind::Edge)),
        "AnySelector param with Selector(Edge) arg must be compatible (PRD §4.2/D3)"
    );
}

/// (c) AnySelector param accepts a Body-kind selector arg.
/// RED until step-4.
#[test]
fn type_compatible_any_selector_param_body_arg_is_true() {
    use reify_core::ty::SelectorKind;
    assert!(
        type_compatible(&Type::AnySelector, &Type::Selector(SelectorKind::Body)),
        "AnySelector param with Selector(Body) arg must be compatible (PRD §4.2/D3)"
    );
}

/// (d) AnySelector param rejects a non-selector arg.
/// GREEN from pre-1 (no rule fires → falls through to false).
#[test]
fn type_compatible_any_selector_param_real_arg_is_false() {
    assert!(
        !type_compatible(&Type::AnySelector, &Type::dimensionless_scalar()),
        "AnySelector param with Real arg must be incompatible"
    );
}

/// (e) ONE-DIRECTIONAL: a single-kind param does NOT accept an agnostic arg.
/// GREEN from pre-1 (no rule fires for this direction).
#[test]
fn type_compatible_face_selector_param_any_selector_arg_is_false() {
    use reify_core::ty::SelectorKind;
    assert!(
        !type_compatible(&Type::Selector(SelectorKind::Face), &Type::AnySelector),
        "Selector(Face) param with AnySelector arg must be incompatible (one-directional)"
    );
}

/// (f) Regression: single-kind cross-kind rejection unchanged.
/// GREEN from pre-1 (exact-equality check is untouched).
#[test]
fn type_compatible_any_selector_regression_face_body_cross_kind_is_false() {
    use reify_core::ty::SelectorKind;
    assert!(
        !type_compatible(
            &Type::Selector(SelectorKind::Face),
            &Type::Selector(SelectorKind::Body)
        ),
        "Selector(Face) param with Selector(Body) arg must be incompatible (kind mismatch)"
    );
}

/// (g) Identity: AnySelector param with AnySelector arg is compatible.
/// GREEN from pre-1 (from==to short-circuit in implicitly_converts_to).
#[test]
fn type_compatible_any_selector_identity_is_true() {
    assert!(
        type_compatible(&Type::AnySelector, &Type::AnySelector),
        "AnySelector param with AnySelector arg must be compatible (identity)"
    );
}

// type_compatible(dimensionless_scalar, Int) must return true (Int-widening
// for the canonical dimensionless type). RED today: returns false (only
// the (Type::dimensionless_scalar(), Type::Int) guard matches).
#[test]
fn type_compatible_dimensionless_scalar_accepts_int() {
    assert!(
        type_compatible(&Type::dimensionless_scalar(), &Type::Int),
        "dimensionless_scalar() should be compatible with Type::Int (Int-widening)"
    );
}

// ── constraint_arg_type_conforms (task 4546; task 5762, δ₂; task 10029) ──

/// (gap) Bool passed where Length expected → false.
/// This is the primary gap this task closes.
#[test]
fn constraint_arg_type_conforms_bool_for_length_is_false() {
    assert!(
        !constraint_arg_type_conforms(&Type::length(), &Type::Bool),
        "Bool passed as Length param must be rejected"
    );
}

/// (Int-for-Length rejected, task 10029) Int passed where Length expected → false.
#[test]
fn constraint_arg_type_conforms_int_for_length_is_false() {
    assert!(
        !constraint_arg_type_conforms(&Type::length(), &Type::Int),
        "Int passed as Length param must be rejected"
    );
}

/// (Scalar-at-Int rejected, task 10029) Length passed where Int expected → false.
#[test]
fn constraint_arg_type_conforms_length_arg_for_int_param_is_false() {
    assert!(
        !constraint_arg_type_conforms(&Type::Int, &Type::length()),
        "Length arg passed as Int param must be rejected"
    );
}

/// (Scalar-at-Int rejected, task 10029) dimensionless Real passed where Int
/// expected → false. Rule 3's Int→dimensionless widening is one-way.
#[test]
fn constraint_arg_type_conforms_dimensionless_arg_for_int_param_is_false() {
    assert!(
        !constraint_arg_type_conforms(&Type::Int, &Type::dimensionless_scalar()),
        "dimensionless Real arg passed as Int param must be rejected"
    );
}

/// (Rule 3 widening kept) Int passed where a dimensionless Real param is
/// declared → true.
#[test]
fn constraint_arg_type_conforms_int_for_dimensionless_is_true() {
    assert!(
        constraint_arg_type_conforms(&Type::dimensionless_scalar(), &Type::Int),
        "Int passed as dimensionless Real param must be accepted (Int widening)"
    );
}

/// (cross-dimension rejected, task 5762) Mass passed where Length expected → false.
#[test]
fn constraint_arg_type_conforms_mass_for_length_is_false() {
    assert!(
        !constraint_arg_type_conforms(&Type::length(), &mass_ty()),
        "Mass scalar passed as Length param must be rejected (cross-dimension)"
    );
}

/// (cross-dimension rejected, task 5762) dimensionless Real passed where
/// Length expected → false.
#[test]
fn constraint_arg_type_conforms_dimensionless_for_length_is_false() {
    assert!(
        !constraint_arg_type_conforms(&Type::length(), &Type::dimensionless_scalar()),
        "dimensionless Real scalar passed as Length param must be rejected (cross-dimension)"
    );
}

/// (cross-dimension rejected, task 5762) Length passed where a dimensionless
/// Real param is declared → false. The reverse direction of the case above.
#[test]
fn constraint_arg_type_conforms_length_for_dimensionless_is_false() {
    assert!(
        !constraint_arg_type_conforms(&Type::dimensionless_scalar(), &Type::length()),
        "Length scalar passed as dimensionless Real param must be rejected (cross-dimension)"
    );
}

/// (D4-5 fence) a dimension-generic `ScalarParam` arg passed where Length is
/// declared → true. Guards against over-removing Rule 4.
#[test]
fn constraint_arg_type_conforms_scalar_param_arg_for_length_is_true() {
    assert!(
        constraint_arg_type_conforms(&Type::length(), &Type::ScalarParam("Q".into())),
        "ScalarParam arg passed as Length param must be accepted (dimension-generic fence)"
    );
}

/// (D4-5 fence) Length passed where a dimension-generic `ScalarParam` param
/// is declared → true.
#[test]
fn constraint_arg_type_conforms_length_arg_for_scalar_param_is_true() {
    assert!(
        constraint_arg_type_conforms(&Type::ScalarParam("Q".into()), &Type::length()),
        "Length arg passed as ScalarParam param must be accepted (dimension-generic fence)"
    );
}

/// (D4-5 fence) Int passed where a dimension-generic `ScalarParam` param is
/// declared → true.
#[test]
fn constraint_arg_type_conforms_int_arg_for_scalar_param_is_true() {
    assert!(
        constraint_arg_type_conforms(&Type::ScalarParam("Q".into()), &Type::Int),
        "Int arg passed as ScalarParam param must be accepted (dimension-generic fence)"
    );
}

/// (D4-5 fence) a dimension-generic `ScalarParam` arg passed where Int is
/// declared → true. The fence accepts a `ScalarParam` on either side against
/// any scalar kind.
#[test]
fn constraint_arg_type_conforms_scalar_param_arg_for_int_param_is_true() {
    assert!(
        constraint_arg_type_conforms(&Type::Int, &Type::ScalarParam("Q".into())),
        "ScalarParam arg passed as Int param must be accepted (dimension-generic fence)"
    );
}

/// (D4-5 fence, non-scalar side) Bool arg passed where a dimension-generic
/// `ScalarParam` is declared → false. The fence needs a scalar kind on the
/// other side; a `ScalarParam` alone does not accept.
#[test]
fn constraint_arg_type_conforms_bool_arg_for_scalar_param_is_false() {
    assert!(
        !constraint_arg_type_conforms(&Type::ScalarParam("Q".into()), &Type::Bool),
        "Bool arg passed as ScalarParam param must be rejected"
    );
}

/// (D4-5 fence, non-scalar side) a dimension-generic `ScalarParam` arg passed
/// where Bool is declared → false. The reverse of the case above.
#[test]
fn constraint_arg_type_conforms_scalar_param_arg_for_bool_param_is_false() {
    assert!(
        !constraint_arg_type_conforms(&Type::Bool, &Type::ScalarParam("Q".into())),
        "ScalarParam arg passed as Bool param must be rejected"
    );
}

/// (identity) Length vs Length → true.
#[test]
fn constraint_arg_type_conforms_length_for_length_is_true() {
    assert!(
        constraint_arg_type_conforms(&Type::length(), &Type::length()),
        "Length vs Length must be accepted"
    );
}

/// (same-enum identity) Enum("Q") vs Enum("Q") → true.
#[test]
fn constraint_arg_type_conforms_same_enum_is_true() {
    let enum_q = reify_test_support::test_enum_type("Q");
    assert!(
        constraint_arg_type_conforms(&enum_q, &enum_q),
        "Enum(Q) vs Enum(Q) must be accepted"
    );
}

/// (generic-param skip) TypeParam("T") in param position → true regardless of arg.
#[test]
fn constraint_arg_type_conforms_type_param_param_is_true() {
    assert!(
        constraint_arg_type_conforms(&Type::TypeParam("T".to_string()), &Type::Bool),
        "TypeParam-carrying param must be skipped (generic machinery handles it)"
    );
}

/// (Bool vs Bool) concrete identical non-numeric → true.
#[test]
fn constraint_arg_type_conforms_bool_for_bool_is_true() {
    assert!(
        constraint_arg_type_conforms(&Type::Bool, &Type::Bool),
        "Bool vs Bool must be accepted"
    );
}

/// (anti-cascade) Error on param side → true.
#[test]
fn constraint_arg_type_conforms_error_param_is_true() {
    assert!(
        constraint_arg_type_conforms(&Type::Error, &Type::length()),
        "Error param must be accepted (anti-cascade)"
    );
}

/// (anti-cascade) Error on arg side → true.
#[test]
fn constraint_arg_type_conforms_error_arg_is_true() {
    assert!(
        constraint_arg_type_conforms(&Type::length(), &Type::Error),
        "Error arg must be accepted (anti-cascade)"
    );
}

/// (cross-category rejected) String passed where Length expected → false.
#[test]
fn constraint_arg_type_conforms_string_for_length_is_false() {
    assert!(
        !constraint_arg_type_conforms(&Type::length(), &Type::String),
        "String passed as Length param must be rejected"
    );
}

// ── enum_types_compatible: the args-aware enum-compat oracle (PRD §7 C-2) ──

fn oracle_enum_def(name: &str, type_params: &[&str]) -> EnumDef {
    EnumDef {
        module: reify_core::ModulePath::single("test"),
        name: name.to_string(),
        variants: vec![],
        doc: None,
        type_params: type_params
            .iter()
            .map(|p| reify_ir::TypeParam {
                name: p.to_string(),
                bounds: vec![],
                default: None,
            })
            .collect(),
        is_pub: true,
    }
}

fn oracle_enum_defs() -> Vec<EnumDef> {
    vec![
        oracle_enum_def("Result", &["T", "E"]),
        oracle_enum_def("Tree", &["T"]),
        oracle_enum_def("Hue", &[]),
    ]
}

fn applied(name: &str, args: Vec<Type>) -> Type {
    Type::Applied {
        name: name.to_string(),
        args,
    }
}

fn result_of(value: Type, error: Type) -> Type {
    applied("Result", vec![value, error])
}

fn force_ty() -> Type {
    Type::Scalar {
        dimension: reify_core::DimensionVector::FORCE,
    }
}

#[test]
fn enum_types_compatible_compares_spelled_args_and_tolerates_unknowns() {
    use crate::type_test_fixtures::tp;
    let bare = |name: &str| reify_test_support::test_enum_type(name);
    let rows: Vec<(&str, Type, Type, bool)> = vec![
        (
            "identical applied enum",
            result_of(Type::length(), Type::String),
            result_of(Type::length(), Type::String),
            true,
        ),
        (
            "S-2: spelled args disagree",
            result_of(force_ty(), Type::String),
            result_of(Type::length(), Type::String),
            false,
        ),
        (
            "arity mismatch",
            applied("Result", vec![Type::length()]),
            result_of(Type::length(), Type::String),
            false,
        ),
        (
            "D-3: bare declared <- applied supplied",
            bare("Result"),
            result_of(Type::length(), Type::String),
            true,
        ),
        (
            "D-3: applied declared <- bare supplied",
            result_of(Type::length(), Type::String),
            bare("Result"),
            true,
        ),
        ("one definition, bare", bare("Hue"), bare("Hue"), true),
        (
            "same name, other module, bare",
            bare("Hue"),
            reify_test_support::enum_type_in("other", "Hue"),
            false,
        ),
        (
            "same name, other module, as a spelled argument",
            applied("Tree", vec![bare("Hue")]),
            applied(
                "Tree",
                vec![reify_test_support::enum_type_in("other", "Hue")],
            ),
            false,
        ),
        (
            "other enum, bare",
            bare("Hue"),
            result_of(Type::length(), Type::String),
            false,
        ),
        (
            "other enum, both applied",
            applied("Tree", vec![Type::length()]),
            applied("Result", vec![Type::length()]),
            false,
        ),
        (
            "R1 placeholder in the supplied arg",
            result_of(Type::length(), Type::String),
            result_of(Type::length(), Type::unbound_placeholder("E")),
            true,
        ),
        (
            "R1 placeholder in the declared arg",
            result_of(Type::length(), Type::unbound_placeholder("E")),
            result_of(Type::length(), Type::String),
            true,
        ),
        (
            "user type param in the declared arg",
            result_of(tp("T"), Type::String),
            result_of(Type::length(), Type::String),
            true,
        ),
        (
            "user type param in the supplied arg",
            result_of(Type::length(), Type::String),
            result_of(tp("T"), Type::String),
            true,
        ),
        (
            "Int widens to a dimensionless declared arg",
            result_of(Type::dimensionless_scalar(), Type::String),
            result_of(Type::Int, Type::String),
            true,
        ),
        (
            "D-3 at depth: nested bare supplied enum",
            result_of(result_of(Type::length(), Type::String), Type::String),
            result_of(bare("Result"), Type::String),
            true,
        ),
        (
            "nested spelled args disagree",
            result_of(result_of(Type::length(), Type::String), Type::String),
            result_of(result_of(force_ty(), Type::String), Type::String),
            false,
        ),
        (
            "applied generic structure is not an enum",
            applied("Coupling", vec![Type::dimensionless_scalar()]),
            applied("Coupling", vec![Type::dimensionless_scalar()]),
            false,
        ),
        (
            "error in the declared arg",
            result_of(Type::Error, Type::String),
            result_of(Type::length(), Type::String),
            true,
        ),
        (
            "error in the supplied arg",
            result_of(Type::length(), Type::String),
            result_of(Type::Error, Type::String),
            true,
        ),
    ];
    let enum_defs = oracle_enum_defs();
    for (label, declared, supplied, expected) in rows {
        assert_eq!(
            enum_types_compatible(&declared, &supplied, &enum_defs),
            expected,
            "{label}: declared '{declared}' <- supplied '{supplied}'"
        );
    }
}

// ── R1 placeholder rule at the identity sites (PRD §4 step 5) ───────────────

#[test]
fn identity_sites_treat_an_r1_placeholder_slot_as_unknown() {
    let with_placeholder = result_of(Type::length(), Type::unbound_placeholder("E"));
    let concrete = result_of(Type::length(), Type::String);
    let other_value = result_of(force_ty(), Type::String);
    for (label, a, b, expected) in [
        (
            "placeholder -> concrete",
            &with_placeholder,
            &concrete,
            true,
        ),
        (
            "concrete -> placeholder",
            &concrete,
            &with_placeholder,
            true,
        ),
        (
            "placeholder -> concrete, value slot disagrees",
            &with_placeholder,
            &other_value,
            false,
        ),
    ] {
        assert_eq!(
            implicitly_converts_to(a, b),
            expected,
            "implicitly_converts_to, {label}: '{a}' -> '{b}'"
        );
        assert_eq!(
            type_compatible(a, b),
            expected,
            "type_compatible, {label}: '{a}' <- '{b}'"
        );
    }
}

#[test]
fn fn_param_default_compatible_treats_an_r1_placeholder_slot_as_unknown() {
    let concrete = result_of(Type::length(), Type::String);
    assert!(
        fn_param_default_compatible(
            &concrete,
            &result_of(Type::length(), Type::unbound_placeholder("E"))
        ),
        "a Result<Length, ?E> default must be accepted at a Result<Length, String> param"
    );
    assert!(
        !fn_param_default_compatible(
            &concrete,
            &result_of(force_ty(), Type::unbound_placeholder("E"))
        ),
        "a Result<Force, ?E> default must be rejected at a Result<Length, String> param"
    );
    assert!(
        !fn_param_default_compatible(&Type::Int, &Type::unbound_placeholder("T")),
        "a bare placeholder default must be rejected at a concrete Int param: an explicit \
         call with that argument is rejected at tier 3"
    );
}
