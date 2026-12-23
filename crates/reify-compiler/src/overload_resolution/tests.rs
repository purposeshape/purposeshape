use reify_core::{ContentHash, DimensionVector, Type};
use reify_ir::{CompiledExpr, CompiledFnBody, CompiledFunction, Value};

use super::*;
use crate::type_test_fixtures::tp;

// ── task-4081: resolve_function_overload trait-param wildcard ────────────

/// Helper: build a minimal stub body returning Real(0.0).
fn stub_body() -> CompiledFnBody {
    CompiledFnBody {
        let_bindings: vec![],
        result_expr: CompiledExpr::literal(Value::Real(0.0), Type::dimensionless_scalar()),
    }
}

/// Build a minimal `CompiledFunction` with the given name and params.
fn make_fn(name: &str, params: Vec<(&str, Type)>) -> CompiledFunction {
    let params: Vec<(String, Type)> = params
        .into_iter()
        .map(|(n, t)| (n.to_string(), t))
        .collect();
    let param_defaults = CompiledFunction::no_defaults_for(&params);
    CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: name.to_string(),
        doc: None,
        is_pub: false,
        params,
        param_defaults,
        return_type: Type::dimensionless_scalar(),
        body: stub_body(),
        content_hash: ContentHash::of_str(name),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    }
}

/// (a) A single TraitObject param matches any arg type (StructureRef).
/// RED until step-2: current exact-match makes this NoMatch.
#[test]
fn overload_trait_param_matches_any_structure_ref_arg() {
    let fns = vec![make_fn(
        "f",
        vec![("j", Type::TraitObject("DrivingJoint".to_string()))],
    )];
    let result = resolve_function_overload("f", &[Type::StructureRef("X".to_string())], &fns);
    assert!(
        matches!(result, OverloadResolution::Resolved(_)),
        "trait-object param should resolve against any StructureRef arg"
    );
}

/// (a2) A single TraitObject param also matches a different TraitObject arg.
/// RED until step-2.
#[test]
fn overload_trait_param_matches_any_trait_object_arg() {
    let fns = vec![make_fn(
        "f",
        vec![("j", Type::TraitObject("DrivingJoint".to_string()))],
    )];
    let result = resolve_function_overload("f", &[Type::TraitObject("Other".to_string())], &fns);
    assert!(
        matches!(result, OverloadResolution::Resolved(_)),
        "trait-object param should resolve against any TraitObject arg"
    );
}

/// (b) Mixed fn: trait param is a wildcard, concrete param keeps exact equality.
/// `fn g(j: TraitObject("DrivingJoint"), k: Real)` — calling with (X, Int)
/// must NOT resolve because the concrete Real param doesn't accept Int.
/// RED until step-2 (currently both params fail exact-equality, same result).
#[test]
fn overload_mixed_fn_concrete_param_still_requires_exact_type() {
    let fns = vec![make_fn(
        "g",
        vec![
            ("j", Type::TraitObject("DrivingJoint".to_string())),
            ("k", Type::dimensionless_scalar()),
        ],
    )];
    // arg k is Int, not Real → no match
    let result =
        resolve_function_overload("g", &[Type::StructureRef("X".to_string()), Type::Int], &fns);
    assert!(
        matches!(result, OverloadResolution::NoMatch(_)),
        "concrete Real param must not accept Int; expected NoMatch"
    );
}

/// (c) Baseline all-concrete fn is unchanged: Real matches, Int does not.
/// Must hold both before and after step-2 (no regression).
#[test]
fn overload_all_concrete_fn_unchanged() {
    let fns = vec![make_fn("h", vec![("x", Type::dimensionless_scalar())])];
    let resolved = resolve_function_overload("h", &[Type::dimensionless_scalar()], &fns);
    assert!(
        matches!(resolved, OverloadResolution::Resolved(_)),
        "h(Real) should resolve on Real arg"
    );
    let no_match = resolve_function_overload("h", &[Type::Int], &fns);
    assert!(
        matches!(no_match, OverloadResolution::NoMatch(_)),
        "h(Real) should not resolve on Int arg"
    );
}

// ── task-3702 tests ───────────────────────────────────────────────────────

/// Helper: build a minimal `CompiledFnBody` returning a Real(2.0) literal.
fn stub_body_real() -> CompiledFnBody {
    CompiledFnBody {
        let_bindings: vec![],
        result_expr: CompiledExpr::literal(Value::Real(2.0), Type::dimensionless_scalar()),
    }
}

/// `try_default_padding` with the tightened signature (no `compiled_args`
/// argument) returns the expected candidate and default expressions when
/// exactly one candidate satisfies the padding contract.
///
/// Candidate: `f(x: Real, y: Real)` where param 1 (`y`) has default
/// `Real(2.0)`. Caller provides 1 arg of type `Real` — the trailing
/// default must be filled in.
///
/// Expected: `Some((&cand, vec![Real(2.0) literal]))`.
///
/// RED before step-5: the current `try_default_padding` signature still
/// requires a `compiled_args: &[CompiledExpr]` second argument, so this
/// call (with only 2 positional args) fails to compile.
///
/// task-3702 (tighten try_default_padding signature)
#[test]
fn try_default_padding_new_signature_returns_padded_fn() {
    let default_expr = CompiledExpr::literal(Value::Real(2.0), Type::dimensionless_scalar());
    let cand = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "f".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            ("x".to_string(), Type::dimensionless_scalar()),
            ("y".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, Some(default_expr.clone())],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("f_stub_3702"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };

    // New signature: no compiled_args — only arg_types.
    let result = try_default_padding(&[&cand], &[Type::dimensionless_scalar()]);

    let (matched_fn, defaults) = result.expect("should find a matching candidate");
    assert!(
        std::ptr::eq(matched_fn, &cand),
        "returned candidate must be the same object"
    );
    assert_eq!(defaults.len(), 1, "one trailing default expected");
    assert_eq!(
        defaults[0].content_hash, default_expr.content_hash,
        "default expr content hash must match the Real(2.0) literal"
    );
}

// `try_default_padding` fires a `debug_assert!` (panics in debug builds)
// when a candidate violates the length invariant
// (`param_defaults.len() != params.len()`).
//
// This is the "bad shape" that was previously silently skipped by the
// defensive filter; after task-3702 it is a programming error surfaced in
// debug builds.
//
// Candidate: deliberately constructed via struct-literal with
// `params = vec![("x", Real)]` but `param_defaults = Vec::new()` —
// the legacy empty form that violates the invariant.
//
// task-3702 (tighten try_default_padding signature)
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "param_defaults.len() == params.len()")]
fn try_default_padding_debug_assert_fires_on_misaligned_param_defaults() {
    // Deliberately bad shape: params has 1 entry, param_defaults is empty.
    let bad_cand = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "bad".to_string(),
        doc: None,
        is_pub: false,
        params: vec![("x".to_string(), Type::dimensionless_scalar())],
        param_defaults: Vec::new(), // invariant violation — intentional for this test
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("bad_stub_3702"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };

    // New signature: (named, arg_types). Providing 0 arg types so the
    // candidate has more params than provided (1 > 0) — the invariant
    // check fires before any other filtering.
    let _ = try_default_padding(&[&bad_cand], &[]);
}

// ── task 4231 β: resolve_function_overload selects generic candidates ─────

/// `make_fn` + non-empty `type_params` + a chosen return type.
fn make_generic_fn(
    name: &str,
    params: Vec<(&str, Type)>,
    type_param_names: &[&str],
    return_type: Type,
) -> CompiledFunction {
    let mut f = make_fn(name, params);
    f.type_params = type_param_names
        .iter()
        .map(|n| reify_ir::TypeParam {
            name: n.to_string(),
            bounds: vec![],
            default: None,
        })
        .collect();
    f.return_type = return_type;
    f
}

#[test]
fn overload_selects_generic_candidate() {
    // A generic fn `id<T>(x: T) -> T` must resolve against a concrete arg.
    // RED until step-6: a TypeParam param fails exact-equality → NoMatch.
    let fns = vec![make_generic_fn("id", vec![("x", tp("T"))], &["T"], tp("T"))];
    assert!(
        matches!(
            resolve_function_overload("id", &[Type::length()], &fns),
            OverloadResolution::Resolved(_)
        ),
        "generic candidate should resolve against a concrete arg"
    );
}

#[test]
fn overload_concrete_beats_generic_on_exact_match() {
    // Tie-break (INV-6 guard): concrete f(Real)->Real + generic f<T>(x:T)->T
    // called with Real resolves to the CONCRETE overload (exact match wins).
    let concrete = make_fn("f", vec![("x", Type::dimensionless_scalar())]); // non-generic, returns Real
    let generic = make_generic_fn("f", vec![("x", tp("T"))], &["T"], tp("T"));
    let fns = vec![concrete, generic];
    match resolve_function_overload("f", &[Type::dimensionless_scalar()], &fns) {
        OverloadResolution::Resolved(matched) => {
            assert!(
                matched.type_params.is_empty(),
                "exact concrete overload should win over the generic one"
            );
            assert_eq!(matched.return_type, Type::dimensionless_scalar());
        }
        OverloadResolution::NoMatch(_) => panic!("expected Resolved(concrete), got NoMatch"),
        OverloadResolution::Ambiguous(_) => {
            panic!("expected Resolved(concrete), got Ambiguous")
        }
        OverloadResolution::NoUserFunctions => {
            panic!("expected Resolved(concrete), got NoUserFunctions")
        }
    }
}

#[test]
fn overload_selects_generic_with_field_param() {
    // A generic candidate whose param embeds a type-param inside a
    // NON-collection constructor (Field) must be selectable as a wildcard.
    // Before widening type_carries_type_param this resolved to NoMatch
    // because recursion stopped at Option/List/Set/Map.
    let field_param = Type::Field {
        domain: Box::new(tp("D")),
        codomain: Box::new(Type::dimensionless_scalar()),
    };
    let fns = vec![make_generic_fn(
        "sample",
        vec![("f", field_param)],
        &["D"],
        Type::dimensionless_scalar(),
    )];
    let arg = Type::Field {
        domain: Box::new(Type::length()),
        codomain: Box::new(Type::dimensionless_scalar()),
    };
    assert!(
        matches!(
            resolve_function_overload("sample", &[arg], &fns),
            OverloadResolution::Resolved(_)
        ),
        "generic candidate with a Field<T, Real> param should resolve"
    );
}

// ── task-4544: try_default_padding trait-carrying prefix wildcard ─────────

/// Positive: a TraitObject-typed leading param acts as a wildcard so that a
/// StructureRef arg (a concrete type satisfying the trait at runtime) passes
/// the prefix check and the trailing default is returned.
///
/// Candidate: `f(j: TraitObject("DrivingJoint"), y: Real)` where `y` has
/// default `Real(1.0)`.  Call: `f(StructureRef("X"))` — 1 arg.
///
/// Expected: `Some((&cand, [Real(1.0)]))`.
///
/// RED before step-2: the strict `param_ty == arg_ty` prefix check rejects
/// `TraitObject("DrivingJoint") != StructureRef("X")` → returns None.
#[test]
fn try_default_padding_resolves_when_leading_param_is_trait_carrying() {
    let default_expr = CompiledExpr::literal(Value::Real(1.0), Type::dimensionless_scalar());
    let cand = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "f".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            (
                "j".to_string(),
                Type::TraitObject("DrivingJoint".to_string()),
            ),
            ("y".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, Some(default_expr.clone())],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("f_4544_trait_prefix"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };

    // Provide ONE arg of type StructureRef("X") — the TraitObject param is
    // a wildcard (concrete type conforms at runtime), so the trailing
    // Real default must be returned.
    let result = try_default_padding(&[&cand], &[Type::StructureRef("X".to_string())]);
    let (matched_fn, defaults) = result
        .expect("trait-carrying leading param must act as a wildcard: expected Some, got None");
    assert!(
        std::ptr::eq(matched_fn, &cand),
        "returned candidate must be the same object"
    );
    assert_eq!(defaults.len(), 1, "one trailing default expected");
    assert_eq!(
        defaults[0].content_hash, default_expr.content_hash,
        "returned default must be the Real(1.0) literal"
    );
}

/// Disambiguation: when two same-name candidates both pass the wildcard prefix
/// check (one has a trait-typed leading param, the other has a matching exact
/// concrete param), the exact-match one wins.
///
/// Candidate A: `f(j: TraitObject("T"), y: Real=1.0)` — passes via wildcard for
///   any StructureRef arg.
/// Candidate B: `f(x: StructureRef("X"), y: Real=2.0)` — passes via exact match
///   for a StructureRef("X") arg.
///
/// Call: `f(StructureRef("X"))`.  Both pass the wildcard-inclusive prefix check,
/// so `satisfiable.len() == 2`. The tie-break prefers the exact-match subset
/// (only B), returning candidate B with default `Real(2.0)`.
#[test]
fn try_default_padding_exact_match_wins_over_wildcard() {
    let default_a = CompiledExpr::literal(Value::Real(1.0), Type::dimensionless_scalar());
    let default_b = CompiledExpr::literal(Value::Real(2.0), Type::dimensionless_scalar());
    let cand_a = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "f".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            ("j".to_string(), Type::TraitObject("T".to_string())),
            ("y".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, Some(default_a)],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("f_4544_tiebreak_a"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };
    let cand_b = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "f".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            ("x".to_string(), Type::StructureRef("X".to_string())),
            ("y".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, Some(default_b.clone())],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("f_4544_tiebreak_b"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };

    let result = try_default_padding(&[&cand_a, &cand_b], &[Type::StructureRef("X".to_string())]);
    let (matched_fn, defaults) =
        result.expect("exact-match tie-break must resolve to candidate B; expected Some, got None");
    assert!(
        std::ptr::eq(matched_fn, &cand_b),
        "tie-break must prefer the exact-match candidate (cand_b)"
    );
    assert_eq!(defaults.len(), 1, "one trailing default expected");
    assert_eq!(
        defaults[0].content_hash, default_b.content_hash,
        "returned default must be cand_b's Real(2.0)"
    );
}

/// Negative control: a concrete (non-trait) leading param that mismatches the
/// provided arg type must still return `None` — the loosening is scoped to
/// trait/type-param wildcards only.
///
/// Candidate: `g(x: Int, y: Real)` where `y` has default `Real(1.0)`.
/// Call: `g(Real)` — Int ≠ Real, concrete param, no wildcard.
///
/// Expected: `None` (both before and after step-2).
#[test]
fn try_default_padding_concrete_mismatch_still_returns_none() {
    let default_expr = CompiledExpr::literal(Value::Real(1.0), Type::dimensionless_scalar());
    let cand = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "g".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            ("x".to_string(), Type::Int),
            ("y".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, Some(default_expr)],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("g_4544_concrete_mismatch"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };

    // Provide Real where Int is expected — concrete mismatch, must stay None.
    let result = try_default_padding(&[&cand], &[Type::dimensionless_scalar()]);
    assert!(
        result.is_none(),
        "concrete leading-param mismatch (Int vs Real) must return None even after loosening"
    );
}

/// Ambiguity: two same-name candidates both pass the wildcard prefix check
/// but neither has an exact-match prefix — `try_default_padding` returns
/// `None`, falling through to the caller's generic NoMatch error.
///
/// Candidate A: `f(j: TraitObject("Joint1"), y: Real=1.0)`
/// Candidate B: `f(k: TraitObject("Joint2"), y: Real=2.0)`
///
/// Call: `f(StructureRef("X"))`.  Both pass via wildcard (`TraitObject`
/// matches any arg); neither matches by strict equality.
/// `satisfiable.len() == 2`, exact subset is empty → returns `None`.
///
/// This documents the intentional UX contract: genuinely ambiguous
/// defaultable padding degrades to NoMatch (not Ambiguous).  See the
/// multi-candidate arm comment in `try_default_padding` for rationale.
#[test]
fn try_default_padding_all_wildcard_ambiguity_returns_none() {
    let default_a = CompiledExpr::literal(Value::Real(1.0), Type::dimensionless_scalar());
    let default_b = CompiledExpr::literal(Value::Real(2.0), Type::dimensionless_scalar());
    let cand_a = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "f".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            ("j".to_string(), Type::TraitObject("Joint1".to_string())),
            ("y".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, Some(default_a)],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("f_4544_allwild_a"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };
    let cand_b = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "f".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            ("k".to_string(), Type::TraitObject("Joint2".to_string())),
            ("y".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, Some(default_b)],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("f_4544_allwild_b"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };

    // Both candidates match via wildcard; neither matches by exact equality
    // → exact subset is empty → None (ambiguous padding falls through to
    // NoMatch, not Ambiguous).
    let result = try_default_padding(&[&cand_a, &cand_b], &[Type::StructureRef("X".to_string())]);
    assert!(
        result.is_none(),
        "two wildcard-only candidates must return None (ambiguous padding \
         degrades to NoMatch — see multi-candidate arm of try_default_padding)"
    );
}

// ── task-4788: try_default_padding specificity scoring ───────────────────

/// RED driver: two candidates both pass the wildcard-prefix check but the
/// binary "all-exact subset" tie-break incorrectly returns None because
/// neither candidate has ALL 6 provided params matching by strict equality
/// (cand_b's params 4–5 are `List<TraitObject>` while the args carry
/// concrete `List<StructureRef>`).  Specificity scoring fixes this:
/// cand_b scores 4 exact matches (Field + 3 × Length) while cand_a scores
/// only 3 (3 × Length), so cand_b is the unique strict-maximum winner.
///
/// Mirrors the `solve_elastic_static` A/B failure described in esc-4757-65.
///
/// Candidate A: solve_elastic_static(
///   law: TraitObject("ConstitutiveLaw"),
///   nx: Length, ny: Length, nz: Length,
///   loads: List<TraitObject("Load")>,
///   supports: List<TraitObject("Support")>,
///   options: Real = 1.0)
///
/// Candidate B: identical except params[0] is the concrete Field type.
///
/// Call: 6 args — Field, Length×3, List<StructureRef("PointLoad")>,
///   List<StructureRef("FixedSupport")>.
///
/// Expected: `Some(&cand_b, [options_b])`.
///
/// RED before step-2: current all-exact filter yields empty exact subset
///   (cand_a fails at params[0]; cand_b fails at params[4]) → returns None.
///
/// task-4788 / esc-4757-65
#[test]
fn try_default_padding_specificity_prefers_more_exact_matching_prefix() {
    let default_options_a = CompiledExpr::literal(Value::Real(1.0), Type::dimensionless_scalar());
    let default_options_b = CompiledExpr::literal(Value::Real(2.0), Type::dimensionless_scalar());

    let field_ty = Type::Field {
        domain: Box::new(Type::length()),
        codomain: Box::new(Type::dimensionless_scalar()),
    };

    // Candidate A: first param is a trait object (ConstitutiveLaw).
    let cand_a = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "solve_elastic_static".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            (
                "law".to_string(),
                Type::TraitObject("ConstitutiveLaw".to_string()),
            ),
            ("nx".to_string(), Type::length()),
            ("ny".to_string(), Type::length()),
            ("nz".to_string(), Type::length()),
            (
                "loads".to_string(),
                Type::List(Box::new(Type::TraitObject("Load".to_string()))),
            ),
            (
                "supports".to_string(),
                Type::List(Box::new(Type::TraitObject("Support".to_string()))),
            ),
            ("options".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, None, None, None, None, None, Some(default_options_a)],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("solve_elastic_a_4788"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };

    // Candidate B: first param is the concrete Field type.
    let cand_b = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "solve_elastic_static".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            ("field".to_string(), field_ty.clone()),
            ("nx".to_string(), Type::length()),
            ("ny".to_string(), Type::length()),
            ("nz".to_string(), Type::length()),
            (
                "loads".to_string(),
                Type::List(Box::new(Type::TraitObject("Load".to_string()))),
            ),
            (
                "supports".to_string(),
                Type::List(Box::new(Type::TraitObject("Support".to_string()))),
            ),
            ("options".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![
            None,
            None,
            None,
            None,
            None,
            None,
            Some(default_options_b.clone()),
        ],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("solve_elastic_b_4788"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };

    // 6 concrete args: Field (matches B's param[0] exactly), 3×Length
    // (exact for both), List<StructureRef("PointLoad")> (List<TraitObject>
    // != List<StructureRef> for both), List<StructureRef("FixedSupport")>
    // (same). Score: A=3, B=4. Unique max → B wins.
    let args = vec![
        field_ty.clone(),
        Type::length(),
        Type::length(),
        Type::length(),
        Type::List(Box::new(Type::StructureRef("PointLoad".to_string()))),
        Type::List(Box::new(Type::StructureRef("FixedSupport".to_string()))),
    ];

    let result = try_default_padding(&[&cand_a, &cand_b], &args);
    let (matched_fn, defaults) = result.expect(
        "specificity scoring must resolve to cand_b (score 4 > 3); \
         expected Some, got None — RED: current all-exact filter returns None",
    );
    assert!(
        std::ptr::eq(matched_fn, &cand_b),
        "specificity tie-break must prefer cand_b (4 exact matches vs cand_a's 3)"
    );
    assert_eq!(defaults.len(), 1, "one trailing default (options) expected");
    assert_eq!(
        defaults[0].content_hash, default_options_b.content_hash,
        "returned default must be cand_b's options literal (Real(2.0))"
    );

    // Positive control: confirm cand_a is individually satisfiable so the
    // primary assertion above exercises the multi-candidate scoring arm, not
    // the 1-candidate arm.  If cand_a were dropped by the wildcard-prefix
    // filter, the `try_default_padding(&[&cand_a, &cand_b], …)` call above
    // would resolve via the `satisfiable.len() == 1` arm (returning cand_b
    // directly, no scoring) and the score-3-vs-4 tie-break path would be
    // silently untested.
    let result_a_only = try_default_padding(&[&cand_a], &args);
    assert!(
        result_a_only.is_some(),
        "cand_a must be satisfiable on its own (law: TraitObject(\"ConstitutiveLaw\") \
         is a wildcard that admits the Field arg) — proves the primary assertion \
         exercises the multi-candidate scoring arm (task-4788)"
    );
}

/// Tie guard (green before AND after step-2): two satisfiable candidates
/// with EQUAL positive exact-counts → `try_default_padding` returns `None`.
///
/// This documents that the specificity-scoring tie-break does NOT resolve
/// equal-scoring candidates — it falls through to the caller's NoMatch
/// error, preserving the existing ambiguity-as-NoMatch UX contract.
///
/// Candidate P: `h(a: Real, b: TraitObject("Load"), opt: Real=1.0)`.
/// Candidate Q: `h(a: Real, c: TraitObject("Support"), opt: Real=2.0)`.
/// Call: `h(Real, StructureRef("Concrete"))` — 2 args.
/// Score: P = 1 (param[0] exact, param[1] trait non-exact),
///         Q = 1 (same). Tied → None.
///
/// Cannot be made RED (old and new logic both return None for ties), so it
/// lives here as a co-located green guard that locks in the preserved
/// contract.
///
/// A positive-control sub-case (with a third candidate `cand_r` that scores
/// 2 and uniquely wins) is included alongside the tie assertion.  This proves
/// that `cand_p` and `cand_q` are both satisfiable and reach the multi-candidate
/// arm — if neither were satisfiable the test's `result.is_none()` assertion
/// would be vacuously true via the 0-candidate arm rather than the tie arm.
///
/// task-4788
#[test]
fn try_default_padding_equal_exact_count_returns_none() {
    let default_p = CompiledExpr::literal(Value::Real(1.0), Type::dimensionless_scalar());
    let default_q = CompiledExpr::literal(Value::Real(2.0), Type::dimensionless_scalar());

    let cand_p = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "h".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            ("a".to_string(), Type::dimensionless_scalar()),
            ("b".to_string(), Type::TraitObject("Load".to_string())),
            ("opt".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, None, Some(default_p)],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("h_4788_tie_p"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };
    let cand_q = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "h".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            ("a".to_string(), Type::dimensionless_scalar()),
            ("c".to_string(), Type::TraitObject("Support".to_string())),
            ("opt".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, None, Some(default_q)],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("h_4788_tie_q"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };

    let args = vec![
        Type::dimensionless_scalar(),
        Type::StructureRef("Concrete".to_string()),
    ];

    // Primary assertion: equal scores → None (ambiguous-as-NoMatch contract).
    // Both score 1 (param[0] exact, param[1] wildcard-non-exact) → tied.
    let result = try_default_padding(&[&cand_p, &cand_q], &args);
    assert!(
        result.is_none(),
        "equal specificity scores (both 1) must return None — tied candidates \
         must not be resolved by try_default_padding (task-4788)"
    );

    // Positive control: a third candidate with a strictly-higher score (both
    // params[0] and params[1] are exact → score 2) uniquely wins, proving
    // that cand_p and cand_q ARE satisfiable and reach the multi-candidate
    // scoring arm.  If they were not satisfiable, the None above would come
    // from the 0-candidate arm rather than the equal-count tie arm, and this
    // sub-case would surface the regression by returning None instead of
    // Some(cand_r).
    let default_r = CompiledExpr::literal(Value::Real(3.0), Type::dimensionless_scalar());
    let cand_r = CompiledFunction {
        module: reify_test_support::builders::test_module(),
        name: "h".to_string(),
        doc: None,
        is_pub: false,
        params: vec![
            ("a".to_string(), Type::dimensionless_scalar()),
            ("b".to_string(), Type::StructureRef("Concrete".to_string())),
            ("opt".to_string(), Type::dimensionless_scalar()),
        ],
        param_defaults: vec![None, None, Some(default_r.clone())],
        return_type: Type::dimensionless_scalar(),
        body: stub_body_real(),
        content_hash: ContentHash::of_str("h_4788_tie_r"),
        annotations: vec![],
        optimized_target: None,
        type_params: vec![],
    };
    // cand_r scores 2 (param[0] Real exact, param[1] StructureRef("Concrete")
    // exact); cand_p scores 1, cand_q scores 1 → unique max cand_r → Some.
    let result_three = try_default_padding(&[&cand_p, &cand_q, &cand_r], &args);
    let (matched_fn, matched_defaults) = result_three.expect(
        "cand_r (score 2) must win over tied pair (score 1 each) — \
         proves cand_p/cand_q are satisfiable and reach the scoring arm (task-4788)",
    );
    assert!(
        std::ptr::eq(matched_fn, &cand_r),
        "unique-max candidate (cand_r, score 2) must win over cand_p/cand_q (score 1 each)"
    );
    assert_eq!(
        matched_defaults.len(),
        1,
        "one trailing default (opt) expected"
    );
    assert_eq!(
        matched_defaults[0].content_hash, default_r.content_hash,
        "returned default must be cand_r's opt literal (Real(3.0))"
    );
}

// ── task 4235 ζ: overload dim-param wildcard ──────────────────────────────
//
// `type_carries_dim_param`'s own arm coverage moved to
// `reify_core::overload` with the predicate (#5689); what stays here is the
// COMPILER-side policy it feeds — `resolve_function_overload`'s ladder.

/// Helper: ScalarParam shorthand.
fn sp(name: &str) -> Type {
    Type::ScalarParam(name.to_string())
}

/// Overload wildcard for dim-param: `scale_q<Q: Dimension>(x: Scalar<Q>, k: Real)`
/// called with `(Scalar{LENGTH}, Real)` must resolve to Resolved.
///
/// RED until step-6: the wildcard predicate only checks type_carries_type_param,
/// which returns false for ScalarParam → NoMatch.
#[test]
fn overload_selects_generic_candidate_with_scalar_param() {
    let scale_q = make_generic_fn(
        "scale_q",
        vec![("x", sp("Q")), ("k", Type::dimensionless_scalar())],
        &["Q"],
        sp("Q"),
    );
    let fns = vec![scale_q];
    assert!(
        matches!(
            resolve_function_overload(
                "scale_q",
                &[
                    Type::Scalar {
                        dimension: DimensionVector::LENGTH
                    },
                    Type::dimensionless_scalar()
                ],
                &fns,
            ),
            OverloadResolution::Resolved(_)
        ),
        "generic scale_q<Q> should resolve against (Scalar{{LENGTH}}, Real)"
    );
}

/// INV-6 regression: a non-generic all-concrete fn still resolves only on
/// exact match — adding the dim-param wildcard must not break this.
///
/// GREEN before step-6 too (the non-generic branch is unaffected).
#[test]
fn overload_non_generic_concrete_fn_still_requires_exact_match() {
    let concrete = make_fn(
        "scale_concrete",
        vec![
            (
                "x",
                Type::Scalar {
                    dimension: DimensionVector::LENGTH,
                },
            ),
            ("k", Type::dimensionless_scalar()),
        ],
    );
    let fns = vec![concrete];
    // Calling with (MASS, Real) must NOT resolve — only (LENGTH, Real) is exact.
    assert!(
        matches!(
            resolve_function_overload(
                "scale_concrete",
                &[
                    Type::Scalar {
                        dimension: DimensionVector::MASS
                    },
                    Type::dimensionless_scalar()
                ],
                &fns,
            ),
            OverloadResolution::NoMatch(_)
        ),
        "concrete fn must NOT resolve for wrong dimension arg — exact match only"
    );
}

/// Regression lock (task #4038 δ, esc-4038-2): the CHAINED
/// `fallback(or_else(parse_length_r(x), parse_length_r(y)), dflt)` case, as it
/// typed while parse_length_r was registered headless, until #8021 registered
/// it as `Result<Length, String>`. The test builds that leaky type by hand.
///
/// `or_else<T,E>(Result<T,E>, Result<T,E>)` over two headless-`Enum("Result")`
/// subjects bound neither `T` nor `E`, so its result type leaked out as
/// `Applied{"Result", [TypeParam("T"), TypeParam("E")]}` (a HEADED type
/// carrying nested type-params). That leaky arg then flows into the outer
/// `fallback(...)` overload set — `fallback<T>(Option<T>, T)` and
/// `fallback<T,E>(Result<T,E>, T)`. Before the head-exact-tier narrowing,
/// the bare `type_carries_type_param(arg_ty)` disjunct wildcard-matched the
/// leaky arg against BOTH overloads → spurious `Ambiguous`. With the
/// narrowing (headed args are discriminated by `heads_unifiable`), only the
/// `Result<T,E>` overload survives → `Resolved`.
#[test]
fn overload_chained_result_leaky_arg_resolves_to_result_overload() {
    let leaky_result = Type::Applied {
        name: "Result".to_string(),
        args: vec![tp("T"), tp("E")],
    };
    let option_overload = make_generic_fn(
        "fallback",
        vec![("o", Type::Option(Box::new(tp("T")))), ("dflt", tp("T"))],
        &["T"],
        tp("T"),
    );
    let result_overload = make_generic_fn(
        "fallback",
        vec![
            (
                "r",
                Type::Applied {
                    name: "Result".to_string(),
                    args: vec![tp("T"), tp("E")],
                },
            ),
            ("dflt", tp("T")),
        ],
        &["T", "E"],
        tp("T"),
    );
    let fns = vec![option_overload, result_overload];
    match resolve_function_overload("fallback", &[leaky_result, Type::length()], &fns) {
        OverloadResolution::Resolved(matched) => assert_eq!(
            matched.type_params.len(),
            2,
            "leaky Result<T,E> arg must select the Result<T,E> overload, not Option<T>"
        ),
        OverloadResolution::Ambiguous(_) => {
            panic!("expected Resolved(fallback<T,E> over Result), got Ambiguous")
        }
        OverloadResolution::NoMatch(_) => {
            panic!("expected Resolved(fallback<T,E> over Result), got NoMatch")
        }
        OverloadResolution::NoUserFunctions => {
            panic!("expected Resolved(fallback<T,E> over Result), got NoUserFunctions")
        }
    }
}

/// Precedent lock (reviewer_comprehensive #2, task #4038 δ amendment):
/// the head-exact tier's non-generic exclusion does not regress the
/// chained-leaky-arg resolution above when a same-name NON-generic
/// candidate is also present in the overload set.
///
/// `non_generic_overload` (`fallback(r: Length, dflt: Length)`, no type
/// params) is structurally unrelated to the leaky `Applied{"Result",[T,E]}`
/// arg. Since β #8014 (PRD generic-enum-type-arg-retention §7 C-4) it is
/// rejected at tier 3 (`matches`) already: a headed arg admits a concrete
/// param only where heads unify, and `Length` vs `Result` do not. Only the
/// structurally-matching `result_overload` survives `head_matches`, and
/// resolution stays a clean `Resolved`, identical to
/// `overload_chained_result_leaky_arg_resolves_to_result_overload` above.
#[test]
fn overload_leaky_headed_arg_excludes_non_generic_candidate() {
    let leaky_result = Type::Applied {
        name: "Result".to_string(),
        args: vec![tp("T"), tp("E")],
    };
    let option_overload = make_generic_fn(
        "fallback",
        vec![("o", Type::Option(Box::new(tp("T")))), ("dflt", tp("T"))],
        &["T"],
        tp("T"),
    );
    let result_overload = make_generic_fn(
        "fallback",
        vec![
            (
                "r",
                Type::Applied {
                    name: "Result".to_string(),
                    args: vec![tp("T"), tp("E")],
                },
            ),
            ("dflt", tp("T")),
        ],
        &["T", "E"],
        tp("T"),
    );
    let non_generic_overload = make_fn(
        "fallback",
        vec![("r", Type::length()), ("dflt", Type::length())],
    );
    let fns = vec![option_overload, result_overload, non_generic_overload];
    match resolve_function_overload("fallback", &[leaky_result, Type::length()], &fns) {
        OverloadResolution::Resolved(matched) => assert_eq!(
            matched.type_params.len(),
            2,
            "leaky Result<T,E> arg must still select the Result<T,E> overload with a \
             same-name non-generic candidate present, not go Ambiguous"
        ),
        OverloadResolution::Ambiguous(candidates) => panic!(
            "expected Resolved(fallback<T,E> over Result), got Ambiguous({} candidates) — \
             the non-generic candidate leaked into head_matches",
            candidates.len()
        ),
        OverloadResolution::NoMatch(_) => {
            panic!("expected Resolved(fallback<T,E> over Result), got NoMatch")
        }
        OverloadResolution::NoUserFunctions => {
            panic!("expected Resolved(fallback<T,E> over Result), got NoUserFunctions")
        }
    }
}

/// Compile-side pin for the mixed generic / non-generic overload set that
/// eval-side
/// `mixed_set_head_mismatched_generic_yields_to_non_generic_trait_object`
/// (crates/reify-expr/tests/find_matching_compiled_function_tests.rs)
/// asserts against. That test claims its promotion "is what compile-side
/// `resolve_function_overload` resolves to"; since the whole point of #5685
/// is compile/eval agreement, the claim is pinned here rather than left as
/// prose. `resolve_function_overload` is `pub(crate)` in a private module,
/// so this half can only live compiler-side.
///
/// Both candidates land in `matches` (the generic one via
/// `type_carries_type_param`, the non-generic one via its trait object), so
/// table order alone would hand this to the generic candidate declared
/// FIRST. `head_matches` drops it — `Option<T>` is not head-compatible with
/// `List<PointLoad>` — leaving exactly one candidate, which is what makes
/// this `Resolved` rather than `Ambiguous`.
#[test]
fn overload_mixed_set_head_mismatched_generic_yields_to_non_generic_trait_object() {
    let generic_first = make_generic_fn(
        "f",
        vec![("x", Type::Option(Box::new(tp("T"))))],
        &["T"],
        tp("T"),
    );
    let non_generic_second = make_fn(
        "f",
        vec![(
            "x",
            Type::List(Box::new(Type::TraitObject("Load".to_string()))),
        )],
    );
    let fns = vec![generic_first, non_generic_second];
    let arg = Type::List(Box::new(Type::StructureRef("PointLoad".to_string())));

    match resolve_function_overload("f", &[arg], &fns) {
        OverloadResolution::Resolved(matched) => {
            assert!(
                matched.type_params.is_empty(),
                "a List<PointLoad> arg must select the NON-generic List<Load> \
                 candidate even though a wildcard-eligible generic Option<T> \
                 candidate is declared first — only the former head-matches; \
                 got a candidate with {} type params",
                matched.type_params.len()
            );
            assert!(
                matches!(&matched.params[0].1, Type::List(inner)
                    if matches!(**inner, Type::TraitObject(_))),
                "expected the List<Load> candidate; got params[0] = {:?}",
                matched.params[0].1
            );
        }
        OverloadResolution::Ambiguous(candidates) => panic!(
            "expected Resolved(f(List<Load>)), got Ambiguous({} candidates) — \
             the head tier failed to drop the head-mismatched generic candidate, \
             so eval-side head narrowing would disagree with compile-side",
            candidates.len()
        ),
        OverloadResolution::NoMatch(_) => {
            panic!("expected Resolved(f(List<Load>)), got NoMatch")
        }
        OverloadResolution::NoUserFunctions => {
            panic!("expected Resolved(f(List<Load>)), got NoUserFunctions")
        }
    }
}

/// D4 preservation (task-4232 γ): a BARE `TypeParam` arg (a generic fn body
/// passing a `T`-typed value to a concrete-param overload) must STILL
/// resolve after the head-exact-tier narrowing — the narrowing only strips
/// the wildcard from HEADED nested-type-param args, never bare ones.
#[test]
fn overload_bare_type_param_arg_still_resolves() {
    let concrete = make_fn("g", vec![("x", Type::dimensionless_scalar())]);
    let fns = vec![concrete];
    assert!(
        matches!(
            resolve_function_overload("g", &[tp("U")], &fns),
            OverloadResolution::Resolved(_)
        ),
        "a bare TypeParam arg must still wildcard-resolve a single concrete overload"
    );
}

// ── β #8014 (PRD generic-enum-type-arg-retention §7 C-4): tier 3 arg side ─
// Compile twins of the eval-side pins in
// crates/reify-expr/tests/find_matching_compiled_function_tests.rs.

/// R1 unbound-placeholder shorthand.
fn ph(name: &str) -> Type {
    Type::unbound_placeholder(name)
}

/// `Result<ok, err>` as an `Applied` type.
fn res(ok: Type, err: Type) -> Type {
    Type::applied("Result", vec![ok, err])
}

/// A HEADED type-param-carrying arg is not a resolution wildcard: it admits
/// a concrete param only where heads unify (S-4 closed). Eval twin:
/// `headed_type_param_arg_does_not_resolve_a_head_mismatched_non_generic_candidate`.
#[test]
fn overload_headed_type_param_arg_rejects_a_head_mismatched_concrete_candidate() {
    let fns = vec![make_fn("g", vec![("x", Type::dimensionless_scalar())])];
    let arg = Type::Option(Box::new(tp("T")));
    assert!(
        matches!(
            resolve_function_overload("g", &[arg], &fns),
            OverloadResolution::NoMatch(_)
        ),
        "an Option<T> arg must not wildcard-match a concrete Scalar param"
    );
}

/// Heads that unify only THROUGH an R1 placeholder slot resolve a same-head
/// concrete candidate; a concrete leaf mismatch beside the placeholder does
/// not. Eval twin: `placeholder_slot_arg_resolves_a_same_head_non_generic_candidate`.
#[test]
fn overload_placeholder_slot_arg_resolves_a_same_head_concrete_candidate() {
    let fns = vec![make_fn("f", vec![("r", res(Type::length(), Type::String))])];
    let force = Type::Scalar {
        dimension: DimensionVector::FORCE,
    };
    assert!(
        matches!(
            resolve_function_overload("f", &[res(Type::length(), ph("E"))], &fns),
            OverloadResolution::Resolved(_)
        ),
        "Result<Length, ?E> head-unifies with Result<Length, String>"
    );
    assert!(
        matches!(
            resolve_function_overload("f", &[res(force, ph("E"))], &fns),
            OverloadResolution::NoMatch(_)
        ),
        "Result<Force, ?E> must not match Result<Length, String>"
    );
}

/// A BARE R1 placeholder arg gets no arg-side admission: a concrete param
/// rejects it, while a generic candidate's type-param slot admits it on the
/// param side. Eval twin: `bare_placeholder_arg_selects_only_a_generic_candidate`.
#[test]
fn overload_bare_placeholder_arg_rejects_a_concrete_candidate() {
    let concrete = vec![make_fn("h", vec![("b", Type::Bool)])];
    assert!(
        matches!(
            resolve_function_overload("h", &[ph("E")], &concrete),
            OverloadResolution::NoMatch(_)
        ),
        "a bare placeholder arg is not a wildcard against a concrete Bool param"
    );
    let generic = vec![make_generic_fn("h", vec![("x", tp("T"))], &["T"], tp("T"))];
    assert!(
        matches!(
            resolve_function_overload("h", &[ph("E")], &generic),
            OverloadResolution::Resolved(_)
        ),
        "a generic h<T>(x: T) admits a placeholder arg on the param side"
    );
}

// ── γ #8015 (PRD generic-enum-type-arg-retention §4 step 5): tier 1 ─────
// Eval twin in crates/reify-expr/tests/find_matching_compiled_function_tests.rs.

/// Tier 1 (EXACT) treats an R1 placeholder slot as unknown: a concrete
/// `f(r: Result<Length, String>)` is an exact match for a `Result<Length, ?E>`
/// arg, so it beats the generic `f<T>(x: T)` that the head tier would pick. A
/// concrete mismatch beside the placeholder never selects the concrete candidate.
#[test]
fn exact_tier_placeholder_arg_prefers_concrete_overload_over_generic() {
    let force = Type::Scalar {
        dimension: DimensionVector::FORCE,
    };
    let fns = vec![
        make_fn("f", vec![("r", res(Type::length(), Type::String))]),
        make_generic_fn("f", vec![("x", tp("T"))], &["T"], tp("T")),
    ];
    match resolve_function_overload("f", &[res(Type::length(), ph("E"))], &fns) {
        OverloadResolution::Resolved(matched) => assert!(
            matched.type_params.is_empty(),
            "Result<Length, ?E> must resolve to the concrete overload by exact match, \
             got the generic one"
        ),
        _ => panic!("Result<Length, ?E> must resolve to the concrete overload"),
    }
    // The concrete candidate fails tier 3 (Length is not Force inside
    // `heads_unifiable`), so the generic is the only survivor.
    let near_miss = resolve_function_overload("f", &[res(force, ph("E"))], &fns);
    assert!(
        matches!(&near_miss, OverloadResolution::Resolved(m) if !m.type_params.is_empty()),
        "Result<Force, ?E> must resolve to the generic f<T>(T), not to the concrete \
         Result<Length, String> overload, and not to NoMatch or Ambiguous"
    );
}

// ── task 5494: `provided_prefix_admits_padding` ─────────────────────────

fn real_real_string() -> CompiledFunction {
    make_fn(
        "f",
        vec![
            ("x", Type::dimensionless_scalar()),
            ("y", Type::dimensionless_scalar()),
            ("z", Type::String),
        ],
    )
}

#[test]
fn prefix_admits_padding_needs_strictly_more_params_than_args() {
    let f = real_real_string();
    let all = [
        Type::dimensionless_scalar(),
        Type::dimensionless_scalar(),
        Type::String,
    ];
    assert!(!provided_prefix_admits_padding(&f, &all));
    let too_many = [all.as_slice(), &[Type::Int]].concat();
    assert!(!provided_prefix_admits_padding(&f, &too_many));
}

#[test]
fn prefix_admits_padding_when_every_provided_arg_matches_its_param() {
    let f = real_real_string();
    assert!(provided_prefix_admits_padding(&f, &[]));
    assert!(provided_prefix_admits_padding(
        &f,
        &[Type::dimensionless_scalar()]
    ));
    assert!(provided_prefix_admits_padding(
        &f,
        &[Type::dimensionless_scalar(), Type::dimensionless_scalar()]
    ));
}

#[test]
fn prefix_does_not_admit_padding_when_a_provided_arg_mismatches() {
    let f = real_real_string();
    assert!(!provided_prefix_admits_padding(&f, &[Type::String]));
    assert!(!provided_prefix_admits_padding(
        &f,
        &[Type::dimensionless_scalar(), Type::String]
    ));
}
