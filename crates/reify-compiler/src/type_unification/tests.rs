use std::collections::{HashMap, HashSet};

use reify_core::{DimensionVector, Type};

use super::*;
use crate::type_test_fixtures::tp;

// ── task 4231 β: unify (call-site type-arg inference) ────────────────────
//
// Structural single-pass unification: bind TypeParam leaves from argument
// types; the ONLY error is a type-param double-binding (TypeArgConflict).
// Conservative on structural mismatch (Ok, no binding). PRD D2.

#[test]
fn unify_binds_bare_type_param() {
    // (a) unify(TypeParam("T"), Real) → Ok, subst == {T: Real}.
    let mut subst = HashMap::new();
    assert!(unify(&tp("T"), &Type::dimensionless_scalar(), &mut subst).is_ok());
    assert_eq!(subst.get("T"), Some(&Type::dimensionless_scalar()));
    assert_eq!(subst.len(), 1);
}

#[test]
fn unify_recurses_into_list() {
    // (b) unify(List(TypeParam("T")), List(Int)) → Ok, {T: Int}.
    let mut subst = HashMap::new();
    assert!(
        unify(
            &Type::List(Box::new(tp("T"))),
            &Type::List(Box::new(Type::Int)),
            &mut subst,
        )
        .is_ok()
    );
    assert_eq!(subst.get("T"), Some(&Type::Int));
    assert_eq!(subst.len(), 1);
}

#[test]
fn unify_recurses_into_field_both_positions() {
    // (c) unify(Field{B, C}, Field{Real, Length}) → Ok, {B: Real, C: Length}.
    let mut subst = HashMap::new();
    assert!(
        unify(
            &Type::Field {
                domain: Box::new(tp("B")),
                codomain: Box::new(tp("C")),
            },
            &Type::Field {
                domain: Box::new(Type::dimensionless_scalar()),
                codomain: Box::new(Type::length()),
            },
            &mut subst,
        )
        .is_ok()
    );
    assert_eq!(subst.get("B"), Some(&Type::dimensionless_scalar()));
    assert_eq!(subst.get("C"), Some(&Type::length()));
    assert_eq!(subst.len(), 2);
}

#[test]
fn unify_double_bind_conflict_errors() {
    // (d) bind T:Int then T:Real with the SAME subst → second call Errs,
    //     conflict.param == "T".
    let mut subst = HashMap::new();
    assert!(unify(&tp("T"), &Type::Int, &mut subst).is_ok());
    let err = unify(&tp("T"), &Type::dimensionless_scalar(), &mut subst)
        .expect_err("re-binding T to a different type must conflict");
    assert_eq!(err.param, "T");
    assert_eq!(err.existing, Type::Int);
    assert_eq!(err.incoming, Type::dimensionless_scalar());
}

#[test]
fn unify_erased_type_param_binding_yields_to_concrete() {
    // Task #4038 δ (esc-4038-2): a param first bound to a bare `TypeParam`
    // arg (erased/unknown — e.g. the leaked `Applied{"Result",[T,E]}` from a
    // chained `or_else`) must UPGRADE to the concrete arg for the same param
    // rather than hard-conflicting (the E_FALLBACK_TYPE `T vs Scalar[m]`
    // regression).
    let mut subst = HashMap::new();
    // Erased first, then concrete → upgrade to concrete, no conflict.
    assert!(unify(&tp("T"), &tp("U"), &mut subst).is_ok());
    assert!(unify(&tp("T"), &Type::length(), &mut subst).is_ok());
    assert_eq!(subst.get("T"), Some(&Type::length()));

    // Concrete first, then erased → keep concrete, no conflict.
    let mut subst2 = HashMap::new();
    assert!(unify(&tp("T"), &Type::length(), &mut subst2).is_ok());
    assert!(unify(&tp("T"), &tp("U"), &mut subst2).is_ok());
    assert_eq!(subst2.get("T"), Some(&Type::length()));
}

#[test]
fn unify_two_distinct_erased_params_still_conflict() {
    // Guard: two DIFFERING erased bindings (distinct generic params, e.g.
    // `pair(a: A, b: B)`) must still conflict — the weak-binding relaxation
    // only covers the erased-vs-concrete case, never erased-vs-erased.
    let mut subst = HashMap::new();
    assert!(unify(&tp("T"), &tp("A"), &mut subst).is_ok());
    let err = unify(&tp("T"), &tp("B"), &mut subst)
        .expect_err("two distinct erased params must still conflict");
    assert_eq!(err.param, "T");
}

#[test]
fn unify_concrete_vs_headed_concrete_still_conflicts() {
    // Boundary lock (reviewer_comprehensive #1, task #4038 δ amendment):
    // the erased-vs-concrete relaxation above is scoped to a bare
    // `TypeParam` leaf ONLY. A HEADED type that merely carries a nested
    // type-param — e.g. the leaky `Applied{"Result",[A,B]}` built by hand
    // below — is NOT a bare `TypeParam` at its own head, so binding it
    // against an existing CONCRETE binding for a different type must still
    // hard-conflict. (#4038 δ met that type from a chained
    // `or_else(parse_length_r(x), parse_length_r(y))`, while parse_length_r
    // was registered headless; #8021 gave it its args.)
    // Without this guard a genuinely-wrong program (e.g. passing a
    // `Result<..>`-shaped value where a `Length` was already bound to the
    // same type parameter) would be silently accepted instead of raising
    // `E_FN_TYPE_ARG_CONFLICT`.
    let mut subst = HashMap::new();
    assert!(unify(&tp("T"), &Type::length(), &mut subst).is_ok());
    let leaky_result = Type::Applied {
        name: "Result".to_string(),
        args: vec![tp("A"), tp("B")],
    };
    let err = unify(&tp("T"), &leaky_result, &mut subst).expect_err(
        "concrete Length binding vs a differently-headed concrete arg must still conflict",
    );
    assert_eq!(err.param, "T");
    assert_eq!(err.existing, Type::length());
    assert_eq!(err.incoming, leaky_result);

    // Symmetric direction: headed-concrete bound first, then a different
    // concrete type — also still conflicts.
    let mut subst2 = HashMap::new();
    let leaky_result2 = Type::Applied {
        name: "Result".to_string(),
        args: vec![tp("A"), tp("B")],
    };
    assert!(unify(&tp("T"), &leaky_result2, &mut subst2).is_ok());
    let err2 = unify(&tp("T"), &Type::length(), &mut subst2).expect_err(
        "headed concrete binding vs a differently-headed concrete arg must still conflict",
    );
    assert_eq!(err2.param, "T");
}

#[test]
fn unify_consistent_rebind_ok() {
    // (e) unify T against Int twice → both Ok, no error, single binding.
    let mut subst = HashMap::new();
    assert!(unify(&tp("T"), &Type::Int, &mut subst).is_ok());
    assert!(unify(&tp("T"), &Type::Int, &mut subst).is_ok());
    assert_eq!(subst.get("T"), Some(&Type::Int));
    assert_eq!(subst.len(), 1);
}

#[test]
fn unify_conservative_on_structural_mismatch() {
    // (f) unify(List(TypeParam("T")), Int) → Ok with EMPTY subst
    //     (declared constructor != arg constructor: no binding, no error).
    let mut subst = HashMap::new();
    assert!(unify(&Type::List(Box::new(tp("T"))), &Type::Int, &mut subst).is_ok());
    assert!(subst.is_empty());
}

#[test]
fn unify_accumulates_across_calls() {
    // (g) two unify calls sharing one subst accumulate distinct params.
    let mut subst = HashMap::new();
    assert!(unify(&tp("A"), &Type::Int, &mut subst).is_ok());
    assert!(unify(&tp("B"), &Type::length(), &mut subst).is_ok());
    assert_eq!(subst.get("A"), Some(&Type::Int));
    assert_eq!(subst.get("B"), Some(&Type::length()));
    assert_eq!(subst.len(), 2);
}

// ── task γ #4031 amendment: type_mentions_conflicted_param ───────────────

#[test]
fn type_mentions_conflicted_param_recurses_and_checks_membership() {
    let conflicted: HashSet<String> = ["T".to_string()].into_iter().collect();

    // Bare match: the leaf itself, name in the conflicted set.
    assert!(type_mentions_conflicted_param(&tp("T"), &conflicted));
    // Bare non-match: a DIFFERENT type-param name is not in the set.
    assert!(!type_mentions_conflicted_param(&tp("U"), &conflicted));
    // Non-type-param leaf: never mentions anything.
    assert!(!type_mentions_conflicted_param(
        &Type::dimensionless_scalar(),
        &conflicted
    ));

    // Compound nesting: List<T> mentions conflicted "T" (the case the
    // amendment's anti-cascade skip must catch that a bare-TypeParam-only
    // check would miss).
    assert!(type_mentions_conflicted_param(
        &Type::List(Box::new(tp("T"))),
        &conflicted
    ));
    // Compound nesting with an UNCONFLICTED param: List<U> does not
    // mention "T".
    assert!(!type_mentions_conflicted_param(
        &Type::List(Box::new(tp("U"))),
        &conflicted
    ));
    // Deeper nesting: Applied (user-defined generic, e.g. Tree<T>) args.
    assert!(type_mentions_conflicted_param(
        &Type::Applied {
            name: "Tree".to_string(),
            args: vec![tp("T")],
        },
        &conflicted
    ));
    // Field domain/codomain, in parity with unify/type_carries_type_param.
    assert!(type_mentions_conflicted_param(
        &Type::Field {
            domain: Box::new(tp("T")),
            codomain: Box::new(Type::dimensionless_scalar()),
        },
        &conflicted
    ));
}

#[test]
fn type_mentions_conflicted_param_finds_t_through_every_child_slot() {
    /// Places its leaf in exactly one child slot, at depth >= 2.
    type Shape = fn(Type) -> Type;
    let conflicted: HashSet<String> = ["T".to_string()].into_iter().collect();
    let shapes: Vec<(&str, Shape)> = vec![
        ("C<[Function([Int]) -> _]>", |leaf| Type::Applied {
            name: "C".to_string(),
            args: vec![Type::Function {
                params: vec![Type::Int],
                return_type: Box::new(leaf),
            }],
        }),
        ("Option<Map<Int, _>>", |leaf| {
            Type::Option(Box::new(Type::Map(Box::new(Type::Int), Box::new(leaf))))
        }),
        ("Map<Option<_>, Int>", |leaf| {
            Type::Map(Box::new(Type::Option(Box::new(leaf))), Box::new(Type::Int))
        }),
        ("Union[Int, Projection(_)::M]", |leaf| {
            Type::Union(vec![
                Type::Int,
                Type::Projection {
                    base: Box::new(leaf),
                    member: "M".to_string(),
                },
            ])
        }),
        ("Union[List<_>, Int]", |leaf| {
            Type::Union(vec![Type::List(Box::new(leaf)), Type::Int])
        }),
        ("List<Matrix<_>>", |leaf| {
            Type::List(Box::new(Type::Matrix {
                m: 3,
                n: 3,
                quantity: Box::new(leaf),
            }))
        }),
        ("Option<Tensor<_>>", |leaf| {
            Type::Option(Box::new(Type::Tensor {
                rank: 2,
                n: 3,
                quantity: Box::new(leaf),
            }))
        }),
        ("Set<Point<_>>", |leaf| {
            Type::Set(Box::new(Type::Point {
                n: 3,
                quantity: Box::new(leaf),
            }))
        }),
        ("Keyed<Vector<_>>", |leaf| {
            Type::Keyed(Box::new(Type::Vector {
                n: 3,
                quantity: Box::new(leaf),
            }))
        }),
        ("Range<Complex<Keyed<Set<_>>>>", |leaf| {
            Type::Range(Box::new(Type::Complex(Box::new(Type::Keyed(Box::new(
                Type::Set(Box::new(leaf)),
            ))))))
        }),
        ("Field<List<_>, Scalar>", |leaf| Type::Field {
            domain: Box::new(Type::List(Box::new(leaf))),
            codomain: Box::new(Type::dimensionless_scalar()),
        }),
        ("Field<Scalar, List<_>>", |leaf| Type::Field {
            domain: Box::new(Type::dimensionless_scalar()),
            codomain: Box::new(Type::List(Box::new(leaf))),
        }),
        ("Function([Set<_>, Int]) -> Int", |leaf| Type::Function {
            params: vec![Type::Set(Box::new(leaf)), Type::Int],
            return_type: Box::new(Type::Int),
        }),
        ("Function([Int, Set<_>]) -> Int", |leaf| Type::Function {
            params: vec![Type::Int, Type::Set(Box::new(leaf))],
            return_type: Box::new(Type::Int),
        }),
        ("C<[Option<_>, Int]>", |leaf| Type::Applied {
            name: "C".to_string(),
            args: vec![Type::Option(Box::new(leaf)), Type::Int],
        }),
        ("C<[Int, Option<_>]>", |leaf| Type::Applied {
            name: "C".to_string(),
            args: vec![Type::Int, Type::Option(Box::new(leaf))],
        }),
    ];
    // (label, leaf, expected answer when the leaf sits in any shape's slot)
    let leaves = [
        ("conflicted TypeParam T", tp("T"), true),
        ("unconflicted TypeParam U", tp("U"), false),
        (
            "dimension param ScalarParam T",
            Type::ScalarParam("T".to_string()),
            false,
        ),
        ("concrete Scalar", Type::dimensionless_scalar(), false),
    ];
    for (shape_label, shape) in &shapes {
        for (leaf_label, leaf, expected) in &leaves {
            assert_eq!(
                type_mentions_conflicted_param(&shape(leaf.clone()), &conflicted),
                *expected,
                "{shape_label} with _ = {leaf_label}"
            );
        }
    }
}

// ── task 4235 ζ: unify dimension-slot binding (D8) ───────────────────────

/// (a) `unify(ScalarParam("Q"), Scalar{LENGTH})` binds Q → Scalar{LENGTH}.
///
/// RED until step-2: the leaf arm `(Type::ScalarParam(_), _) => Ok(())` binds
/// nothing, so subst stays empty.
#[test]
fn unify_scalar_param_binds_to_concrete_scalar() {
    let mut subst = HashMap::new();
    let result = unify(
        &Type::ScalarParam("Q".to_string()),
        &Type::Scalar {
            dimension: DimensionVector::LENGTH,
        },
        &mut subst,
    );
    assert!(
        result.is_ok(),
        "expected Ok for ScalarParam(Q) vs Scalar{{LENGTH}}, got {result:?}"
    );
    assert_eq!(
        subst.get("Q"),
        Some(&Type::Scalar {
            dimension: DimensionVector::LENGTH
        }),
        "subst[\"Q\"] should be Scalar{{LENGTH}} after binding, got {:?}",
        subst.get("Q")
    );
}

/// (b) Re-unifying the SAME `(ScalarParam("Q"), Scalar{LENGTH})` after Q is
/// already bound to Scalar{LENGTH} is idempotent — no error.
///
/// RED until step-2: the leaf arm binds nothing, so (a) never binds; the
/// idempotent check is vacuous before (a) passes — but (a) failing is itself
/// the RED signal, so (b) is an additional gate once (a) is green.
#[test]
fn unify_scalar_param_idempotent_rebind() {
    let mut subst = HashMap::new();
    subst.insert(
        "Q".to_string(),
        Type::Scalar {
            dimension: DimensionVector::LENGTH,
        },
    );
    let result = unify(
        &Type::ScalarParam("Q".to_string()),
        &Type::Scalar {
            dimension: DimensionVector::LENGTH,
        },
        &mut subst,
    );
    assert!(
        result.is_ok(),
        "idempotent rebind of Q→Scalar{{LENGTH}} should be Ok, got {result:?}"
    );
}

/// (c) After Q→Scalar{LENGTH}, unifying with Scalar{MASS} → TypeArgConflict.
///
/// RED until step-2: the leaf arm never sets subst, so the conflict arm can
/// never fire.
#[test]
fn unify_scalar_param_conflict_emits_type_arg_conflict() {
    let mut subst = HashMap::new();
    subst.insert(
        "Q".to_string(),
        Type::Scalar {
            dimension: DimensionVector::LENGTH,
        },
    );
    let result = unify(
        &Type::ScalarParam("Q".to_string()),
        &Type::Scalar {
            dimension: DimensionVector::MASS,
        },
        &mut subst,
    );
    match result.map_err(|conflict| *conflict) {
        Err(TypeArgConflict {
            param,
            existing,
            incoming,
        }) => {
            assert_eq!(param, "Q", "conflict param should be Q");
            assert_eq!(
                existing,
                Type::Scalar {
                    dimension: DimensionVector::LENGTH
                },
                "existing should be Scalar{{LENGTH}}"
            );
            assert_eq!(
                incoming,
                Type::Scalar {
                    dimension: DimensionVector::MASS
                },
                "incoming should be Scalar{{MASS}}"
            );
        }
        Ok(()) => panic!("expected TypeArgConflict for Q (LENGTH) vs Scalar{{MASS}}, got Ok"),
    }
}

/// (d) Non-scalar arg (`Bool`) against `ScalarParam("Q")` binds nothing and
/// returns Ok (conservative per D8).
///
/// GREEN even before step-2 (the leaf arm already returns Ok for any arg).
#[test]
fn unify_scalar_param_non_scalar_arg_binds_nothing() {
    let mut subst = HashMap::new();
    let result = unify(&Type::ScalarParam("Q".to_string()), &Type::Bool, &mut subst);
    assert!(
        result.is_ok(),
        "non-scalar arg against ScalarParam should be Ok, got {result:?}"
    );
    assert!(
        subst.is_empty(),
        "subst should remain empty for non-scalar arg against ScalarParam, got {subst:?}"
    );
}

// ── task 4602 β: Applied / Projection coverage ──────────────────────────
// Tests for the new behavioral branches: unify (element-wise Applied,
// Projection base, and structural-mismatch fallthrough) and
// substitute_type_params (Applied arg rebuild and Projection base rebuild)
// — the two that are still compiler-owned. The matching
// `type_carries_type_param` / `type_carries_dim_param` Applied-args and
// Projection-base recursion cases moved to `reify_core::overload` with the
// predicates themselves (#5689), near-misses included.

/// unify(Applied{C,[TypeParam(T)]}, Applied{C,[StructureRef(X)]}) must bind T=X.
#[test]
fn unify_applied_same_name_arity_binds_type_param() {
    let mut subst = HashMap::new();
    let declared = Type::applied("C", vec![tp("T")]);
    let arg = Type::applied("C", vec![Type::StructureRef("X".to_string())]);
    assert!(unify(&declared, &arg, &mut subst).is_ok());
    assert_eq!(subst.get("T"), Some(&Type::StructureRef("X".to_string())));
    assert_eq!(subst.len(), 1);
}

/// unify(Applied{C,…}, Applied{D,…}) with differing name → Ok, no binding.
#[test]
fn unify_applied_differing_name_binds_nothing() {
    let mut subst = HashMap::new();
    let declared = Type::applied("C", vec![tp("T")]);
    let arg = Type::applied("D", vec![Type::StructureRef("X".to_string())]);
    assert!(unify(&declared, &arg, &mut subst).is_ok());
    assert!(subst.is_empty(), "differing name: expected no binding");
}

/// unify(Applied{C,[T]}, Applied{C,[X,Y]}) with differing arity → Ok, no binding.
#[test]
fn unify_applied_differing_arity_binds_nothing() {
    let mut subst = HashMap::new();
    let declared = Type::applied("C", vec![tp("T")]);
    let arg = Type::applied(
        "C",
        vec![
            Type::StructureRef("X".to_string()),
            Type::StructureRef("Y".to_string()),
        ],
    );
    assert!(unify(&declared, &arg, &mut subst).is_ok());
    assert!(subst.is_empty(), "differing arity: expected no binding");
}

/// unify(Projection{TypeParam(T),"M"}, Projection{StructureRef(X),"M"})
/// must unify the bases and bind T=X.
#[test]
fn unify_projection_same_member_unifies_base() {
    let mut subst = HashMap::new();
    let declared = Type::projection(tp("T"), "M");
    let arg = Type::projection(Type::StructureRef("X".to_string()), "M");
    assert!(unify(&declared, &arg, &mut subst).is_ok());
    assert_eq!(subst.get("T"), Some(&Type::StructureRef("X".to_string())));
    assert_eq!(subst.len(), 1);
}

/// Projection with differing members → Ok, no binding (structural mismatch
/// via the Applied/Projection fallthrough).
#[test]
fn unify_projection_differing_member_binds_nothing() {
    let mut subst = HashMap::new();
    let declared = Type::projection(tp("T"), "M1");
    let arg = Type::projection(Type::StructureRef("X".to_string()), "M2");
    assert!(unify(&declared, &arg, &mut subst).is_ok());
    assert!(subst.is_empty(), "differing member: expected no binding");
}

/// Applied-vs-StructureRef hits the fallthrough and conservatively binds
/// nothing (β posture; δ/normalize_type is responsible for this pair).
#[test]
fn unify_applied_vs_structure_ref_conservative_beta_binds_nothing() {
    let mut subst = HashMap::new();
    let declared = Type::applied("C", vec![tp("T")]);
    let arg = Type::StructureRef("C".to_string());
    assert!(unify(&declared, &arg, &mut subst).is_ok());
    assert!(
        subst.is_empty(),
        "Applied-vs-StructureRef must bind nothing in β (see unify doc β note)"
    );
}

// ── R1 unbound placeholders (PRD generic-enum-type-arg-retention §6 R1(c)) ──
//
// A placeholder unifies with anything, another placeholder included, and never
// conflicts. User type params keep the conflict rule
// (`unify_two_distinct_erased_params_still_conflict`).

fn placeholder(param: &str) -> Type {
    Type::unbound_placeholder(param)
}

#[test]
fn unify_placeholder_vs_different_placeholder_never_conflicts() {
    let mut subst = HashMap::new();
    assert!(unify(&tp("T"), &placeholder("T"), &mut subst).is_ok());
    assert!(
        unify(&tp("T"), &placeholder("E"), &mut subst).is_ok(),
        "two distinct placeholders bound to one param must not conflict"
    );
    assert_eq!(subst.get("T"), Some(&placeholder("T")));
}

#[test]
fn unify_existing_placeholder_yields_to_user_type_param() {
    let mut subst = HashMap::new();
    assert!(unify(&tp("T"), &placeholder("T"), &mut subst).is_ok());
    assert!(
        unify(&tp("T"), &tp("U"), &mut subst).is_ok(),
        "a user type param must displace a placeholder binding, not conflict with it"
    );
    assert_eq!(subst.get("T"), Some(&tp("U")));
}

#[test]
fn unify_existing_user_type_param_absorbs_incoming_placeholder() {
    let mut subst = HashMap::new();
    assert!(unify(&tp("T"), &tp("U"), &mut subst).is_ok());
    assert!(
        unify(&tp("T"), &placeholder("E"), &mut subst).is_ok(),
        "an incoming placeholder must not conflict with a user type param binding"
    );
    assert_eq!(subst.get("T"), Some(&tp("U")));
}

#[test]
fn unify_placeholder_then_concrete_upgrades() {
    let mut subst = HashMap::new();
    assert!(unify(&tp("T"), &placeholder("T"), &mut subst).is_ok());
    assert!(unify(&tp("T"), &Type::length(), &mut subst).is_ok());
    assert_eq!(subst.get("T"), Some(&Type::length()));
}

#[test]
fn unify_concrete_then_placeholder_keeps_concrete() {
    let mut subst = HashMap::new();
    assert!(unify(&tp("T"), &Type::length(), &mut subst).is_ok());
    assert!(unify(&tp("T"), &placeholder("E"), &mut subst).is_ok());
    assert_eq!(subst.get("T"), Some(&Type::length()));
}

#[test]
fn unify_declared_placeholder_binds_nothing() {
    let mut subst = HashMap::new();
    assert!(unify(&placeholder("E"), &Type::String, &mut subst).is_ok());
    assert!(
        subst.is_empty(),
        "a declared-side placeholder is no parameter of the generic and must bind nothing; \
         got {subst:?}"
    );
}

#[test]
fn unify_or_else_shape_with_placeholder_args() {
    let result_of = |value: Type, error: Type| Type::Applied {
        name: "Result".to_string(),
        args: vec![value, error],
    };
    let declared = result_of(tp("T"), tp("E"));
    let mut subst = HashMap::new();
    assert!(
        unify(
            &declared,
            &result_of(Type::length(), placeholder("E")),
            &mut subst
        )
        .is_ok()
    );
    assert!(
        unify(
            &declared,
            &result_of(placeholder("T"), Type::String),
            &mut subst
        )
        .is_ok()
    );
    assert_eq!(subst.get("T"), Some(&Type::length()));
    assert_eq!(subst.get("E"), Some(&Type::String));
    assert_eq!(subst.len(), 2);
}

// A placeholder NESTED inside a binding or an incoming type is still R1: the
// two sides agree modulo placeholders, so they merge slot by slot rather than
// conflict (PRD §4 step 3, §7 C-2).

fn result_of(value: Type, error: Type) -> Type {
    Type::Applied {
        name: "Result".to_string(),
        args: vec![value, error],
    }
}

#[test]
fn unify_nested_placeholders_on_both_sides_merge_slot_by_slot() {
    let mut subst = HashMap::new();
    assert!(
        unify(
            &tp("T"),
            &result_of(Type::length(), placeholder("E")),
            &mut subst
        )
        .is_ok()
    );
    assert!(
        unify(
            &tp("T"),
            &result_of(placeholder("T"), Type::String),
            &mut subst
        )
        .is_ok(),
        "bindings agreeing modulo nested placeholders must not conflict"
    );
    assert_eq!(
        subst.get("T"),
        Some(&result_of(Type::length(), Type::String))
    );
}

#[test]
fn unify_concrete_binding_absorbs_incoming_nested_placeholder() {
    let mut subst = HashMap::new();
    assert!(
        unify(
            &tp("T"),
            &result_of(Type::length(), Type::String),
            &mut subst
        )
        .is_ok()
    );
    assert!(
        unify(
            &tp("T"),
            &result_of(Type::length(), placeholder("E")),
            &mut subst
        )
        .is_ok()
    );
    assert_eq!(
        subst.get("T"),
        Some(&result_of(Type::length(), Type::String))
    );
}

#[test]
fn unify_nested_placeholder_does_not_mask_a_concrete_mismatch() {
    let mut subst = HashMap::new();
    assert!(
        unify(
            &tp("T"),
            &result_of(Type::length(), placeholder("E")),
            &mut subst
        )
        .is_ok()
    );
    assert!(
        unify(
            &tp("T"),
            &result_of(Type::dimensionless_scalar(), Type::String),
            &mut subst
        )
        .is_err(),
        "Length vs Real in the value slot is a genuine conflict"
    );
}

// `merge_modulo_placeholders` walks every constructor, so a placeholder nested
// under a non-`Applied` head (here `Option`) also takes the known side, and the
// conflict that follows is order-independent.

fn option_of(inner: Type) -> Type {
    Type::Option(Box::new(inner))
}

#[test]
fn unify_merges_placeholders_nested_under_any_constructor_in_either_order() {
    let with_placeholder = option_of(result_of(Type::length(), placeholder("E")));
    let with_string = option_of(result_of(Type::length(), Type::String));
    let with_int = option_of(result_of(Type::length(), Type::Int));
    for (first, second) in [
        (&with_placeholder, &with_string),
        (&with_string, &with_placeholder),
    ] {
        let mut subst = HashMap::new();
        assert!(unify(&tp("T"), first, &mut subst).is_ok());
        assert!(unify(&tp("T"), second, &mut subst).is_ok());
        assert_eq!(
            subst.get("T"),
            Some(&with_string),
            "the known String slot must survive the merge"
        );
        assert!(
            unify(&tp("T"), &with_int, &mut subst).is_err(),
            "String vs Int in the error slot is a genuine conflict"
        );
    }
}
