//! Judging one leaf arg against a required trait, plus the geometry-argument diagnostics.

use std::collections::HashSet;

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type};
use reify_ir::CompiledExpr;

use crate::conformance::call_promotion::{
    extract_function_call_name, promote_function_call_to_structure_ref,
};
use crate::conformance::realization_let_env::RealizationLetEnv;
use crate::conformance::walk_ctx::{WalkCtx, diag_at};
use crate::entity::{satisfies_trait_bound, trait_satisfies};
use crate::geometry_traits_inference::{GeometryTrait, infer_traits_for_expr_in_env};
use crate::units::is_geometry_function;

/// Emit `DiagnosticCode::GeometryUnbounded` for a geometry-typed argument
/// at a `param g : Bounded`-shaped call site whose inferred trait set lacks
/// `bounded`.
///
/// Pushes exactly one `Diagnostic::error(...)` with code
/// [`DiagnosticCode::GeometryUnbounded`] and a single label at `span`. The
/// canonical message wording is documented on the variant declaration in
/// `crates/reify-types/src/diagnostics.rs` — keep the two in sync.
///
/// **Always Error — carve-out from the task 5302 ctor-field severity knob.**
/// This helper is reached on the ctor walk path but intentionally hard-codes
/// `Severity::Error` rather than reading `WalkCtx.severity`, so the δ one-const
/// flip does NOT govern it (see the `CTOR_FIELD_CONFORMANCE_SEVERITY` /
/// `WalkCtx.severity` carve-out docs). `emit_geometry_unbounded_helper_produces_error_*`
/// pins this.
///
/// Reserved for the **Bounded** case only. `Connected`/`Convex` violations
/// at the same call-site shape reuse [`DiagnosticCode::TypeNotConformingToTrait`]
/// per the task's design decision §2 (the PRD only allocates
/// `E_GEOMETRY_UNBOUNDED` for missing Bounded).
fn emit_geometry_unbounded(
    arg_name: &str,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    diagnostics.push(
        Diagnostic::error(format!(
            "geometry argument '{}' is not Bounded; required by trait parameter",
            arg_name
        ))
        .with_code(DiagnosticCode::GeometryUnbounded)
        .with_label(DiagnosticLabel::new(
            span,
            format!("geometry argument '{}' is not Bounded", arg_name),
        )),
    );
}

/// Emit `DiagnosticCode::GeometryProfileRequired` for a geometry-typed argument
/// at a profile-consuming op (`extrude`/`extrude_symmetric`/`revolve`/`loft`/
/// `loft_guided`/`sweep`/`sweep_guided`/`pipe`) whose statically-known operand
/// violates the op's dimensionality precondition.
///
/// Pushes exactly one `Diagnostic::error(...)` with code
/// [`DiagnosticCode::GeometryProfileRequired`] and a single label at `span`. The
/// `requirement` is parameterized so the one helper serves both the Surface
/// profile consumers (`requirement` e.g. `"a 2D Surface profile (Closed, Planar)"`)
/// and the Curve path consumers (`requirement` e.g. `"a 1D Curve path"`). The
/// canonical message wording is documented on the variant declaration in
/// `crates/reify-core/src/diagnostics.rs` — keep the two in sync.
///
/// `arg_name` is the **consumer's parameter-slot label** (e.g. `"profile"` or
/// `"path"`), shown to the user as the offending argument's name — callers pass
/// the slot role, NOT the operand's own producer function name, so the message
/// points at the role that is wrong (`geometry argument 'profile' must be …`).
/// Callers should pass `span` as the offending operand's own span so the label
/// pinpoints that argument.
///
/// Sibling of [`emit_geometry_unbounded`]: same shape (one Error diagnostic, one
/// label at `span`) and the same non-fatal contract — the caller still lowers
/// the op. See PRD `docs/prds/geometry-primitive-constructors.md` task α.
pub(crate) fn emit_geometry_profile_required(
    arg_name: &str,
    requirement: &str,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    diagnostics.push(
        Diagnostic::error(format!(
            "geometry argument '{}' must be {}",
            arg_name, requirement
        ))
        .with_code(DiagnosticCode::GeometryProfileRequired)
        .with_label(DiagnosticLabel::new(
            span,
            format!("'{}' is not {}", arg_name, requirement),
        )),
    );
}

/// Emit a "does not conform to trait" geometry diagnostic for the `Connected`/`Convex`
/// cases — the symmetric sibling of [`emit_geometry_unbounded`] for the `Bounded` case.
///
/// Pushes exactly one `Diagnostic::error(...)` with code
/// [`DiagnosticCode::TypeNotConformingToTrait`] and a single label at `span`. The PRD
/// only allocates `E_GEOMETRY_UNBOUNDED` for missing `Bounded`; `Connected`/`Convex`
/// reuse `TypeNotConformingToTrait`.
///
/// **Always Error — carve-out from the task 5302 ctor-field severity knob**, for the
/// same reason as its sibling [`emit_geometry_unbounded`]: geometry-trait conformance
/// is not part of α's Warning downgrade set, so this hard-codes `Severity::Error` and
/// is not flipped by the δ const. `emit_geometry_trait_violation_helper_produces_error_*`
/// pins this.
///
/// The message intentionally does **not** include a separate param-name slot. Under
/// reify's keyword-arg convention the arg name and param name are identical in practice,
/// so appending `required by param '{}'` a second time is redundant and was dropped.
fn emit_geometry_trait_violation(
    arg_name: &str,
    required_trait: &str,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    diagnostics.push(
        Diagnostic::error(format!(
            "geometry argument '{}' does not conform to trait '{}'",
            arg_name, required_trait
        ))
        .with_code(DiagnosticCode::TypeNotConformingToTrait)
        .with_label(DiagnosticLabel::new(
            span,
            format!("geometry argument '{}' is not {}", arg_name, required_trait),
        )),
    );
}

/// Shared leaf helper: emit a "does not conform to trait" diagnostic if `arg_type`
/// does not satisfy `required_trait`.
///
/// Handles `Type::StructureRef` (walks trait bounds transitively via
/// `satisfies_trait_bound`) and `Type::TraitObject` (equality-or-refinement via
/// `trait_satisfies`). Other types are skipped silently — callers add their own
/// fallback arm for non-struct/non-trait types.
///
/// This is the single source of the StructureRef/TraitObject diagnostic wording and
/// `DiagnosticCode::TypeNotConformingToTrait` code shared by both the literal walker
/// (`check_leaf_trait_conformance`) and the type-level fallback walker
/// (`walk_param_against_arg_type`).
pub(super) fn emit_leaf_conformance_for_arg_type(
    arg_type: &Type,
    required_trait: &str,
    ctx: &mut WalkCtx<'_>,
) {
    match arg_type {
        Type::StructureRef(struct_name) => {
            let Some(arg_template) = ctx.registries.templates.get(struct_name.as_str()) else {
                return;
            };
            if !satisfies_trait_bound(
                &arg_template.trait_bounds,
                required_trait,
                ctx.registries.traits,
            ) {
                ctx.diagnostics.push(
                    diag_at(
                        ctx.severity,
                        format!(
                            "type '{}' does not conform to trait '{}' required by param '{}'",
                            struct_name, required_trait, ctx.arg_name
                        ),
                    )
                    .with_code(DiagnosticCode::TypeNotConformingToTrait)
                    .with_label(DiagnosticLabel::new(
                        ctx.span,
                        format!(
                            "type '{}' does not conform to trait '{}'",
                            struct_name, required_trait
                        ),
                    )),
                );
            }
        }
        Type::TraitObject(arg_trait_name) => {
            let mut visited = HashSet::new();
            if !trait_satisfies(
                arg_trait_name,
                required_trait,
                ctx.registries.traits,
                &mut visited,
            ) {
                ctx.diagnostics.push(
                    diag_at(
                        ctx.severity,
                        format!(
                            "type '{}' does not conform to trait '{}' required by param '{}'",
                            arg_trait_name, required_trait, ctx.arg_name
                        ),
                    )
                    .with_code(DiagnosticCode::TypeNotConformingToTrait)
                    .with_label(DiagnosticLabel::new(
                        ctx.span,
                        format!(
                            "trait '{}' does not refine trait '{}'",
                            arg_trait_name, required_trait
                        ),
                    )),
                );
            }
        }
        // Non-struct, non-trait arg type — callers handle this with their own fallback arm.
        _ => {}
    }
}

/// Leaf conformance check: verify that `compiled_arg` conforms to `required_trait`.
///
/// Derives `arg_call_name` from `compiled_arg.kind` so that any nested
/// `FunctionCall` discovered by the walk re-uses the existing `Real|Int →
/// StructureRef` promotion.
///
/// Conformance strategy:
/// - `Type::StructureRef` args: uses `satisfies_trait_bound` to walk the structure's declared
///   trait bounds, following refinement chains transitively (e.g. `Rigid : Physical : Material`
///   satisfies a `Material` param).
/// - `Type::TraitObject` args: uses `trait_satisfies` to check equality-or-refinement between
///   the arg trait and the required trait.
///
/// Emits at most one diagnostic per call.
pub(super) fn check_leaf_trait_conformance(
    required_trait: &str,
    compiled_arg: &CompiledExpr,
    ctx: &mut WalkCtx<'_>,
) {
    let arg_type = &compiled_arg.result_type;

    // Derive arg_call_name using the shared helper so both the promotion check
    // (promote_function_call_to_structure_ref) and this suppression guard use the
    // same source of truth for "is this arg a function call?".
    let arg_call_name = extract_function_call_name(compiled_arg);

    // When the compiled arg_type defaulted to a numeric fallback (Real or Int)
    // from a FunctionCall expression and the callee is a known structure
    // template, promote to StructureRef so the conformance check can walk the
    // structure's trait bounds. Int appears when the callee's first arg is a
    // whole-number literal (e.g. `Steel(density: 1000.0)` — the literal 1000.0
    // is canonicalized to Int by the expression compiler).
    let promoted = promote_function_call_to_structure_ref(compiled_arg, ctx.registries.templates);
    let effective_arg_type = promoted.as_ref().unwrap_or(arg_type);

    // Geometry args at compile-inferred trait slots (`Bounded`/`Connected`/`Convex`):
    // route to the per-op inference table instead of the StructureRef/TraitObject
    // walker. The set of compile-inferred geometry traits is closed by the trait
    // markers in `crates/reify-compiler/stdlib/geometry_traits.ri` (task 2297) and
    // mirrored by the [`GeometryTrait`] enum in
    // `crates/reify-compiler/src/geometry_traits_inference.rs`.
    //
    // Per design decision §2 (see plan): missing `Bounded` emits the dedicated
    // [`DiagnosticCode::GeometryUnbounded`] code via [`emit_geometry_unbounded`];
    // missing `Connected`/`Convex` reuse the existing
    // [`DiagnosticCode::TypeNotConformingToTrait`] code (the PRD only allocates
    // `E_GEOMETRY_UNBOUNDED` for the Bounded case).
    //
    // The arg is treated as geometry-typed when **either**:
    //   1. `result_type == Type::Geometry` (a value-ref to a `let g = box(...)`
    //      previously registered as `Type::Geometry`), or
    //   2. it is a `FunctionCall` whose callee is in
    //      [`is_geometry_function`] — `box(...)` etc. compile to a
    //      `Type::dimensionless_scalar()` *placeholder* in the expression
    //      compiler (see the `is_geometry_function` arm of
    //      `compile_expr_guarded_with_expected_inner` in `expr.rs`); without this
    //      fallback the placeholder Scalar would route to the generic-cascade arm.
    let is_geometry_arg = matches!(effective_arg_type, Type::Geometry)
        || extract_function_call_name(compiled_arg)
            .map(is_geometry_function)
            .unwrap_or(false);
    if is_geometry_arg {
        let geom_trait = match required_trait {
            "Bounded" => Some(GeometryTrait::Bounded),
            "Connected" => Some(GeometryTrait::Connected),
            "Convex" => Some(GeometryTrait::Convex),
            _ => None,
        };
        if let Some(trait_kind) = geom_trait {
            let env = RealizationLetEnv::new(ctx.registries.templates);
            let inferred = infer_traits_for_expr_in_env(compiled_arg, &env);
            if !inferred.has(trait_kind) {
                // CARVE-OUT (task 5302 α): these two geometry-trait emit sites
                // deliberately stay `Severity::Error` — they do NOT read
                // `ctx.severity`. `GeometryUnbounded` and the geometry
                // `TypeNotConformingToTrait` belong to the geometry-primitive-
                // constructors PRD, not to this task's ctor-field knob, so they
                // are excluded from α's Warning downgrade set and the δ one-const
                // flip will NOT promote them. A future author who wants
                // geometry-trait ctor diagnostics governed by the knob must thread
                // `ctx.severity` through these helpers (see the
                // `CTOR_FIELD_CONFORMANCE_SEVERITY` / `WalkCtx.severity` docs).
                if matches!(trait_kind, GeometryTrait::Bounded) {
                    emit_geometry_unbounded(ctx.arg_name, ctx.span, ctx.diagnostics);
                } else {
                    emit_geometry_trait_violation(
                        ctx.arg_name,
                        required_trait,
                        ctx.span,
                        ctx.diagnostics,
                    );
                }
            }
            return;
        }
        // Other required traits against a geometry arg fall through to the
        // existing anti-cascade arm below.
    }

    // Check conformance based on effective_arg_type.
    // StructureRef and TraitObject are handled by the shared helper; non-struct/non-trait
    // types fall to the anti-cascade arm below.
    match effective_arg_type {
        Type::StructureRef(_) | Type::TraitObject(_) => {
            emit_leaf_conformance_for_arg_type(effective_arg_type, required_trait, ctx);
        }
        // Unresolved generic type variable — unverifiable at this leaf, mirroring the
        // type-level walker's `TypeParam` skip. A `T`-typed arg forwarded to a trait
        // param (e.g. `structure W<T> { let z = couple(inner) }` with `inner : T`) is
        // "unknown", not "definitely non-conforming"; its conformance is decided when
        // `T` is bound at instantiation. Skipping avoids a false positive (esc-4081
        // amend, reviewer_comprehensive robustness_false_positive).
        Type::TypeParam(_) => {}
        _ => {
            // Anti-cascade: when arg_type is a dimensionless-scalar/Int fallback
            // and arg_call_name refers to an UNKNOWN callee (not in the template
            // registry, so promotion returned None, and not a known geometry
            // function), an "undefined function" diagnostic already fired.
            // Emitting "type does not conform to trait 'X'" here would be
            // misleading — the fallback type is not the author's intended type.
            // Geometry functions (box, sphere, …) return dimensionless_scalar()
            // as a compile-time placeholder and are NOT unknown; they must NOT
            // be suppressed so a non-geometry trait receives the correct error.
            if matches!(arg_type, Type::Scalar { .. } | Type::Int)
                && arg_call_name.is_some_and(|n| !is_geometry_function(n))
            {
                return;
            }
            // Neither StructureRef nor TraitObject — cannot conform to a trait.
            // The original arg_type is used in the message (not the effective type,
            // which equals arg_type here since promotion didn't apply).
            ctx.diagnostics.push(
                diag_at(
                    ctx.severity,
                    format!(
                        "type '{}' does not conform to trait '{}' required by param '{}'",
                        arg_type, required_trait, ctx.arg_name
                    ),
                )
                .with_code(DiagnosticCode::TypeNotConformingToTrait)
                .with_label(DiagnosticLabel::new(
                    ctx.span,
                    format!("expected a type conforming to trait '{}'", required_trait),
                )),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_core::{Diagnostic, DiagnosticCode, Severity, SourceSpan};

    /// `emit_geometry_unbounded` pushes exactly one `Diagnostic` with severity
    /// `Error`, code `Some(DiagnosticCode::GeometryUnbounded)`, a message
    /// mentioning the arg name and the `Bounded` trait, and a `DiagnosticLabel`
    /// at the supplied span. This pins the diagnostic-shape contract
    /// independent of the conformance-walker integration (which is exercised
    /// end-to-end by the inference test file's positive case).
    #[test]
    fn emit_geometry_unbounded_helper_produces_error_with_code_and_label() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let span = SourceSpan::new(7, 19);
        emit_geometry_unbounded("g", span, &mut diagnostics);

        assert_eq!(
            diagnostics.len(),
            1,
            "emit_geometry_unbounded should push exactly one diagnostic"
        );
        let d = &diagnostics[0];
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.code, Some(DiagnosticCode::GeometryUnbounded));
        assert!(
            d.message.contains("Bounded"),
            "message should mention the Bounded trait, got: {}",
            d.message
        );
        assert!(
            d.message.contains("'g'"),
            "message should mention the arg name 'g', got: {}",
            d.message
        );
        assert_eq!(
            d.labels.len(),
            1,
            "expected exactly one label attached at the supplied span"
        );
        assert_eq!(d.labels[0].span, span);
    }

    /// `emit_geometry_profile_required` pushes exactly one `Diagnostic` with
    /// severity `Error`, code `Some(DiagnosticCode::GeometryProfileRequired)`, a
    /// message naming both the arg and the `requirement`, and a single
    /// `DiagnosticLabel` at the supplied span. Pins the diagnostic-shape contract
    /// independent of the geometry.rs consumer wiring (which is exercised
    /// end-to-end in `geometry_profile_precondition_tests.rs`). Mirrors
    /// `emit_geometry_unbounded_helper_produces_error_with_code_and_label`; the
    /// `requirement` is parameterized so the one helper serves both the Surface
    /// profile and Curve path consumers.
    #[test]
    fn emit_geometry_profile_required_helper_produces_error_with_code_and_label() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let span = SourceSpan::new(7, 19);
        emit_geometry_profile_required(
            "g",
            "a 2D Surface profile (Closed, Planar)",
            span,
            &mut diagnostics,
        );

        assert_eq!(
            diagnostics.len(),
            1,
            "emit_geometry_profile_required should push exactly one diagnostic"
        );
        let d = &diagnostics[0];
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.code, Some(DiagnosticCode::GeometryProfileRequired));
        assert!(
            d.message.contains("Surface"),
            "message should mention the requirement text, got: {}",
            d.message
        );
        assert!(
            d.message.contains("'g'"),
            "message should mention the arg name 'g', got: {}",
            d.message
        );
        assert_eq!(
            d.labels.len(),
            1,
            "expected exactly one label attached at the supplied span"
        );
        assert_eq!(d.labels[0].span, span);
    }

    /// `emit_geometry_trait_violation` pushes exactly one `Diagnostic` with severity
    /// `Error`, code `Some(DiagnosticCode::TypeNotConformingToTrait)`, the exact message
    /// `"geometry argument 'g' does not conform to trait 'Connected'"`, and a
    /// `DiagnosticLabel` at the supplied span. This is the symmetric sibling of
    /// `emit_geometry_unbounded` for the `Connected`/`Convex` cases.
    ///
    /// The full `assert_eq!` on `d.message` is the wording contract: it simultaneously
    /// confirms the arg name and trait name are present and that there is no redundant
    /// `"required by param"` suffix (the old inline branch repeated the arg name there).
    #[test]
    fn emit_geometry_trait_violation_helper_produces_error_with_code_and_label() {
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        let span = SourceSpan::new(7, 19);
        emit_geometry_trait_violation("g", "Connected", span, &mut diagnostics);

        assert_eq!(
            diagnostics.len(),
            1,
            "emit_geometry_trait_violation should push exactly one diagnostic"
        );
        let d = &diagnostics[0];
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.code, Some(DiagnosticCode::TypeNotConformingToTrait));
        assert_eq!(
            d.message, "geometry argument 'g' does not conform to trait 'Connected'",
            "message wording contract: arg name + trait name, no 'required by param' suffix"
        );
        assert_eq!(
            d.labels.len(),
            1,
            "expected exactly one label attached at the supplied span"
        );
        assert_eq!(d.labels[0].span, span);
    }
}
