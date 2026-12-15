use super::*;

use std::collections::HashSet;

use reify_core::Severity;

/// `try_emit_cross_sub_geometry` must panic (not silently fall back) when
/// `sub_realization_names` contains an entry for a sub but `sub_component_types`
/// does not — in **all** build modes (debug and release).
///
/// ## What this test pins
///
/// The `sub_component_types.get(sub_name)` lookup enforces the
/// `sub_realization_names ⊂ sub_component_types` invariant in both debug and
/// release builds (task-3431), unlike the previous `debug_assert!` +
/// `.unwrap_or(sub_name)` combination which only caught violations in debug
/// builds and silently mis-named the child structure in release.  The panic
/// message dynamically names the offending sub instance (task-3439), so
/// `expected = "'inner'"` proves both that the correct enforcement site fired
/// **and** that the runtime sub name reached the panic message.
///
/// ## Why this test is NOT `#[cfg(debug_assertions)]`-gated
///
/// The explicit goal of task-3431 is to make the enforcement active in **release**
/// builds too. Gating the test on `debug_assertions` would only verify debug-only
/// behavior — exactly the gap this task closes. Omitting the gate ensures the
/// `#[should_panic]` assertion is checked in both profiles.
///
/// ## Why this test calls `try_emit_cross_sub_geometry` directly
///
/// The invariant-violating state (a sub in `sub_realization_names` with no
/// corresponding entry in `sub_component_types`) is unreachable via the public
/// compile API — `entity.rs` always populates both maps together. The helper
/// must be called directly to reach the panicking code path.
///
/// ## Why `expected = "'inner'"` rather than a static tag
///
/// `'inner'` can only appear in the panic message when the runtime `sub_name`
/// value is interpolated — the format literal contains no instance name.  This
/// pins both release-enforcement and dynamic naming (task-3439) in one assertion,
/// without coupling to the surrounding prose of the message.
#[test]
#[should_panic(expected = "'inner'")]
fn try_emit_cross_sub_geometry_panics_on_invariant_violation_in_all_builds() {
    use std::collections::BTreeSet;
    let mut scope = CompilationScope::new("Outer");
    // Populate sub_realization_names["inner"] = {"body"} but deliberately leave
    // sub_component_types empty — this violates the invariant and must panic.
    scope
        .sub_realization_names
        .insert("inner".to_string(), BTreeSet::from(["body".to_string()]));
    // sub_component_types intentionally not populated.
    try_emit_cross_sub_geometry(
        &scope,
        "inner",
        "body",
        reify_core::SourceSpan::prelude(),
        &mut Vec::new(),
    );
}

/// `resolve_cluster_inner_member` must NOT panic when called with an empty
/// `per_arm` slice (review-cycle-1 robustness fix; task 2373 step-21/22).
///
/// Before the fix, the helper computed `missing` = empty (vacuously true on
/// empty input), entered the all-arms-have-the-field branch, then indexed
/// `lookups[0]` → index-out-of-bounds panic.
///
/// Contract: an empty `per_arm` is treated as "cluster has no resolvable arm
/// structures" and emits the same diagnostic shape as the inner-call-site
/// fallback in expr.rs's `compile_expr_guarded_with_expected_inner`, then
/// returns a poison literal so downstream expressions don't cascade. Both
/// `sub_qualifier = None` and `sub_qualifier = Some(...)` paths are covered:
/// the latter pins the `"sub '<name>'"` qualifier substring expected by
/// external-scope callers.
#[test]
fn resolve_cluster_inner_member_empty_per_arm_returns_poison_without_panic() {
    // Case 1: sub_qualifier = None (inner self.<cluster>.<inner> call site).
    let per_arm: Vec<(String, std::collections::BTreeMap<String, Type>)> = vec![];
    let mut diagnostics: Vec<Diagnostic> = vec![];
    let result = resolve_cluster_inner_member(
        &per_arm,
        "anything",
        "Bolt",
        "head",
        None,
        SourceSpan::prelude(),
        &mut diagnostics,
    );
    // (b) returned CompiledExpr.result_type == Type::Error.
    assert_eq!(
        result.result_type,
        Type::Error,
        "empty per_arm must return a poison literal (Type::Error), got: {:?}",
        result.result_type
    );
    // (c) exactly one Severity::Error diagnostic mentioning the cluster shape.
    assert_eq!(
        diagnostics.len(),
        1,
        "empty per_arm must push exactly one diagnostic, got {} diagnostics: {:?}",
        diagnostics.len(),
        diagnostics
    );
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert!(
        diagnostics[0].message.contains("match-arm cluster"),
        "diagnostic must mention 'match-arm cluster' for cluster shape; got: {:?}",
        diagnostics[0].message
    );
    assert!(
        diagnostics[0].message.contains("head"),
        "diagnostic must name the empty cluster ('head'); got: {:?}",
        diagnostics[0].message
    );

    // Case 2: sub_qualifier = Some("bolt") (external <sub>.<cluster>.<inner>
    // call site). Diagnostic must contain the qualifier fragment.
    let mut diagnostics2: Vec<Diagnostic> = vec![];
    let result2 = resolve_cluster_inner_member(
        &per_arm,
        "anything",
        "Driver.bolt",
        "head",
        Some("bolt"),
        SourceSpan::prelude(),
        &mut diagnostics2,
    );
    assert_eq!(
        result2.result_type,
        Type::Error,
        "empty per_arm with sub qualifier must also return Type::Error"
    );
    assert_eq!(diagnostics2.len(), 1);
    assert_eq!(diagnostics2[0].severity, Severity::Error);
    assert!(
        diagnostics2[0].message.contains("sub 'bolt'"),
        "external-call-site diagnostic must include qualifier `sub 'bolt'`; got: {:?}",
        diagnostics2[0].message
    );
}

/// Builds the shared per-arm fixture for the missing-arm unit tests:
/// `HexHead` has `head_thickness : Real`; `SocketHead` is missing it.
/// Reuses the canonical Hex/Socket arm-name pairing from the integration
/// tests (`match_arm_decl_group_typing_tests.rs`) so both test layers share
/// the same conceptual fixture.
fn missing_arm_fixture() -> Vec<(String, std::collections::BTreeMap<String, Type>)> {
    vec![
        (
            "HexHead".to_string(),
            [("head_thickness".to_string(), Type::dimensionless_scalar())]
                .into_iter()
                .collect(),
        ),
        // SocketHead is missing "head_thickness" → it is the missing arm.
        ("SocketHead".to_string(), std::collections::BTreeMap::new()),
    ]
}

/// Covers the missing-arm branch of `resolve_cluster_inner_member` with
/// `sub_qualifier = None` (self.<cluster>.<inner> call site).  Pins the
/// poison-literal return to lock in the anti-cascade contract at the helper
/// boundary: when one or more match-arm types lack the requested field the
/// helper must name those arms in the diagnostic and return `Type::Error` so
/// downstream expressions do not attempt to dereference an absent cell.
#[test]
fn resolve_cluster_inner_member_missing_arm_unqualified_diagnostic() {
    let per_arm = missing_arm_fixture();
    let mut diagnostics: Vec<Diagnostic> = vec![];
    let result = resolve_cluster_inner_member(
        &per_arm,
        "head_thickness",
        "Bolt",
        "head",
        None,
        SourceSpan::prelude(),
        &mut diagnostics,
    );
    assert_eq!(
        result.result_type,
        Type::Error,
        "missing-arm path must return a poison literal (Type::Error); got: {:?}",
        result.result_type
    );
    assert_eq!(
        diagnostics.len(),
        1,
        "missing-arm path must emit exactly one diagnostic; got {} diagnostics: {:?}",
        diagnostics.len(),
        diagnostics
    );
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert!(
        diagnostics[0].message.contains("SocketHead"),
        "diagnostic must name the missing arm 'SocketHead'; got: {:?}",
        diagnostics[0].message
    );
    assert!(
        !diagnostics[0].message.contains("sub '"),
        "unqualified call must not include 'sub \\'' qualifier preamble; got: {:?}",
        diagnostics[0].message
    );
}

/// Covers the missing-arm branch of `resolve_cluster_inner_member` with
/// `sub_qualifier = Some("bolt")` (external <sub>.<cluster>.<inner> call site).
/// Companion to `resolve_cluster_inner_member_missing_arm_unqualified_diagnostic`
/// (unqualified case); the two tests together lock in both qualifier branches of
/// `resolve_cluster_inner_member`'s format strings independently so a regression
/// in the qualifier-preamble path shows up as a distinct failure.
#[test]
fn resolve_cluster_inner_member_missing_arm_qualified_diagnostic() {
    let per_arm = missing_arm_fixture();
    let mut diagnostics: Vec<Diagnostic> = vec![];
    // scoped_entity uses the external-call shape "Driver.bolt" to mirror the
    // external-case fixture of the empty-per_arm sibling test,
    // `resolve_cluster_inner_member_empty_per_arm_returns_poison_without_panic`.
    let result = resolve_cluster_inner_member(
        &per_arm,
        "head_thickness",
        "Driver.bolt",
        "head",
        Some("bolt"),
        SourceSpan::prelude(),
        &mut diagnostics,
    );
    assert_eq!(
        result.result_type,
        Type::Error,
        "missing-arm path with qualifier must return Type::Error; got: {:?}",
        result.result_type
    );
    assert_eq!(
        diagnostics.len(),
        1,
        "missing-arm path must emit exactly one diagnostic; got {} diagnostics: {:?}",
        diagnostics.len(),
        diagnostics
    );
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert!(
        diagnostics[0].message.contains("SocketHead"),
        "diagnostic must name the missing arm 'SocketHead'; got: {:?}",
        diagnostics[0].message
    );
    assert!(
        diagnostics[0].message.contains("sub 'bolt'"),
        "qualified diagnostic must contain \"sub 'bolt'\"; got: {:?}",
        diagnostics[0].message
    );
}

/// `try_resolve_cross_sub_geometry_value_ref` must emit
/// `CompiledExprKind::CrossSubGeometryRef` (the typed discriminator added in
/// task-3508), NOT `CompiledExprKind::ValueRef`.
///
/// Before task-3508 the producer called `CompiledExpr::value_ref`, so the
/// bare-let drop site in entity.rs had to use the fragile
/// `entity.contains('.')` heuristic. After task-3508 the producer calls
/// `CompiledExpr::cross_sub_geometry_ref`, making the consumer's
/// pattern match structurally unambiguous.
///
/// RED until step-4 flips the producer from `value_ref` to
/// `cross_sub_geometry_ref`.
#[test]
fn try_resolve_cross_sub_geometry_value_ref_emits_typed_discriminator() {
    use std::collections::{BTreeMap, BTreeSet};
    use reify_core::Type;
    use reify_ir::CompiledExprKind;

    let mut scope = CompilationScope::new("Outer");
    scope
        .sub_component_types
        .insert("inner".to_string(), "Inner".to_string());
    // Empty inner member-type map so the realization-name branch governs.
    scope
        .sub_member_types
        .insert("inner".to_string(), BTreeMap::new());
    scope
        .sub_realization_names
        .insert("inner".to_string(), BTreeSet::from(["body".to_string()]));

    // (a) helper must return Some.
    let result = try_resolve_cross_sub_geometry_value_ref(&scope, "inner", "body");
    assert!(result.is_some(), "expected Some from the helper for a known realization");

    let result = result.unwrap();

    // (b) kind must be CrossSubGeometryRef (not ValueRef) — the typed discriminator.
    assert!(
        matches!(result.kind, CompiledExprKind::CrossSubGeometryRef(_)),
        "producer must emit CrossSubGeometryRef, not ValueRef, after task 3508 (got {:?})",
        result.kind
    );
    // (c) kind must NOT be ValueRef.
    assert!(
        !matches!(result.kind, CompiledExprKind::ValueRef(_)),
        "producer must not emit ValueRef after task 3508"
    );
    // (d) inner ValueCellId must carry the scoped entity stamp and member name.
    if let CompiledExprKind::CrossSubGeometryRef(vid) = &result.kind {
        assert_eq!(vid.entity, "Outer.inner");
        assert_eq!(vid.member, "body");
    }
    // (e) result_type must be Type::Geometry.
    assert_eq!(result.result_type, Type::Geometry);
}

fn span() -> reify_core::SourceSpan {
    reify_core::SourceSpan::new(0, 1)
}

#[test]
fn later_declared_structure_error_fires_only_for_names_declared_later() {
    let later = HashSet::from(["Later".to_string()]);
    let mut scope = CompilationScope::new("f");
    scope.set_unavailable_local_template_names(&later);
    let diag = later_declared_structure_error(&scope, "Later", span())
        .expect("a structure declared below the fn is a declaration-order error");
    assert_eq!(
        diag.code,
        Some(DiagnosticCode::StructureDeclaredAfterFunction)
    );
    assert!(
        diag.message.contains("structure def Later"),
        "{}",
        diag.message
    );
    assert!(later_declared_structure_error(&scope, "Above", span()).is_none());
}

#[test]
fn later_declared_structure_error_is_none_for_scopes_without_the_rule() {
    let scope = CompilationScope::new("S");
    assert!(later_declared_structure_error(&scope, "Later", span()).is_none());
}
