//! The compile-time (L2) check that bind/dim/sweep receive a DrivingJoint.

use std::collections::HashMap;

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type};
use reify_ir::{CompiledExpr, CompiledExprKind};

use crate::trait_bounds::satisfies_trait_bound;
use crate::types::{CompiledTrait, TopologyTemplate};

// ── Mechanism DrivingJoint bound check (task 4310 — mechanism γ) ─────────────

/// Resolve the nominal joint-structure type of a compiled argument expression.
///
/// **Path A** — `arg.result_type == Type::StructureRef(name)`: returns the name
/// directly. Covers structure-constructor `Coupling()` (once β lands), typed
/// `let` bindings annotated with a joint type, and any future site where the
/// compiler assigns `StructureRef` to a joint expression.
///
/// **Path B** — `arg` is a `CompiledExprKind::FunctionCall` whose callee is a
/// known joint-constructor builtin: maps the lowercase builtin name to the
/// PascalCase nominal type string.
///   couple / gear / screw / rack_and_pinion → "Coupling"
///   fixed                                   → "Fixed"
///   prismatic / revolute / cylindrical /
///   planar / spherical                      → their PascalCase kind names
///
/// Returns `None` for under-typed args (Real, Int, ValueRef without StructureRef
/// result type) and for unknown function names.  Callers skip the check in this
/// case; the α runtime guard backstops these sites (PRD D2).
fn resolve_joint_nominal_type(arg: &CompiledExpr) -> Option<String> {
    // Path A: result_type carries a nominal structure tag.
    //
    // Two variants (task #4605 ε, PRD §4.1):
    //   StructureRef(name)         — e.g. from prismatic(), revolute(), or a
    //                                 literal Coupling joint in a relate block.
    //   Applied { name, .. }       — e.g. from couple(j, ratio) after the
    //                                 couple→Applied change; phantom args are
    //                                 name-ignored (name-only extraction, PRD §4.1).
    //
    // A let-bound coupling (`let c = couple(j, ratio)`) has result_type
    // Applied{"Coupling",[StructureRef("Prismatic")]}; Path B (FunctionCall
    // name-map) does NOT match a ValueRef, so without this Applied arm the L2
    // E_MECHANISM_NONDRIVING_JOINT for `bind(c, v)` would be silently dropped,
    // regressing mechanism_nondriving_joint_diag_e2e.rs.
    match &arg.result_type {
        Type::StructureRef(name) => return Some(name.clone()),
        Type::Applied { name, .. } => return Some(name.clone()),
        _ => {}
    }
    // Path B: arg is a FunctionCall to a known joint-constructor builtin.
    //
    // DRIFT NOTE: this name→PascalCase mapping must stay in sync with the
    // joint-constructor builtins and JOINT_KINDS in reify-stdlib/src/joints.rs
    // (pub(crate), not directly importable here).  The unit test
    // `l2_joint_constructor_name_mapping_exhaustive` (this module's `mod tests`)
    // pins every arm; adding a new joint kind requires updating BOTH this match
    // AND that test.
    if let CompiledExprKind::FunctionCall { function, .. } = &arg.kind {
        let type_name = match function.name.as_str() {
            "couple" | "gear" | "screw" | "rack_and_pinion" => "Coupling",
            "fixed" => "Fixed",
            "prismatic" => "Prismatic",
            "revolute" => "Revolute",
            "cylindrical" => "Cylindrical",
            "planar" => "Planar",
            "spherical" => "Spherical",
            _ => return None,
        };
        return Some(type_name.to_owned());
    }
    None
}

/// Walk a `CompiledExpr` tree and emit
/// [`DiagnosticCode::MechanismNonDrivingJoint`] for each eval-builtin
/// mechanism call whose joint argument resolves to a known non-driving joint type.
///
/// ## Covered builtins (task γ step-8)
///
/// | Builtin | Arity condition | Joint arg index |
/// |---------|-----------------|-----------------|
/// | `bind`  | any             | 0               |
/// | `dim`   | any             | 0               |
/// | `sweep` | arity == 4      | 1               |
///
/// The arity-4 guard on `sweep` disambiguates the kinematic
/// `sweep(mechanism, joint, range, steps)` from the geometry
/// `sweep(profile, path)` (arity 2).  The geometry form is not a
/// mechanism builtin and must not be checked.
///
/// ## Joint-type resolution
///
/// Uses [`resolve_joint_nominal_type`]: Path A (`result_type == StructureRef`)
/// first, then Path B (FunctionCall to a known joint-constructor builtin).
/// Under-typed args (Real, Int, etc. with unknown callee) are silently skipped
/// — the α runtime guard backstops those sites (PRD D2).
///
/// ## Trait-bound check
///
/// Looks up the resolved structure name in `template_registry`.  If the
/// structure's `trait_bounds` do NOT satisfy `DrivingJoint` (checked via
/// [`satisfies_trait_bound`], which walks the refinement chain transitively),
/// one `MechanismNonDrivingJoint` diagnostic is emitted naming the type.
///
/// Coupling (trait_bounds = ["Joint"], NOT "DrivingJoint") → rejected.
/// Prismatic/Revolute/etc. (trait_bounds = ["DrivingJoint"]) → accepted.
///
/// Crucially, the check is **gated on Joint conformance**: if the resolved
/// structure does NOT satisfy `Joint` (i.e. it is not a joint type at all,
/// e.g. someone writes `bind(someBox, v)`), the function silently skips it
/// rather than emitting a misleading "joint type 'Box' does not satisfy
/// DrivingJoint" message.  A future generic type-mismatch pass will handle
/// that case.
///
/// ## L1/L2 disjoint invariant (PRD D2, "one code two sites")
///
/// [`DiagnosticCode::MechanismNonDrivingJoint`] has two emission sites:
/// - **L1 (eval):** `detect_nondriving_joint_errors` in `engine_eval.rs`
/// - **L2 (compile):** this function (task γ)
///
/// Double-emission is not a problem in the `reify check` CLI: `cmd_check`
/// (reify-cli/src/main.rs) returns early on any compile-time
/// `Severity::Error` diagnostic **before** invoking `engine.check()` (eval).
/// So: L2 fires → CLI exits → L1 never runs for the same expression.
/// The two sites are complementary (L2 for direct-constructor / nominal-typed
/// args; L1 for dynamically-determined joint values), not cumulative.
///
/// ## Diagnostic span
///
/// Uses the `representative_span` threaded by
/// [`crate::compile_builder::entities_phase::phase_fn_arg_conformance`] from the
/// enclosing field / constraint / realization.
pub(crate) fn check_expr_mechanism_joint_bound(
    expr: &CompiledExpr,
    template_registry: &HashMap<String, &TopologyTemplate>,
    trait_registry: &HashMap<String, &CompiledTrait>,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    expr.walk(&mut |node: &CompiledExpr| {
        let CompiledExprKind::FunctionCall { function, args } = &node.kind else {
            return;
        };
        // Determine which argument position carries the joint.
        // bind/dim: arg0.  sweep@arity4 (kinematic): arg1.
        // Arity-2 sweep = geometry (CSG) — skip.
        let joint_arg_idx: usize = match function.name.as_str() {
            "bind" | "dim" => 0,
            "sweep" if args.len() == 4 => 1,
            _ => return,
        };
        let Some(joint_arg) = args.get(joint_arg_idx) else {
            return; // Arity too low — skip (malformed / already-diagnosed).
        };
        // Resolve the nominal joint type.
        let Some(type_name) = resolve_joint_nominal_type(joint_arg) else {
            return; // Under-typed / unknown — skip (D2: α runtime backstops).
        };
        // Look up the structure in the template registry.
        let Some(tmpl) = template_registry.get(type_name.as_str()) else {
            return; // Not a known structure in this scope — skip.
        };
        // Gate on Joint conformance: only emit MechanismNonDrivingJoint when the
        // structure actually conforms to Joint.  A non-joint StructureRef (e.g.
        // `bind(someBox, v)`) resolved via Path A would otherwise produce a
        // misleading "joint type 'Box' does not satisfy DrivingJoint" message when
        // Box is not a joint at all.  Skipping here keeps the diagnostic precise:
        // "you passed a Joint that is not a DrivingJoint."  The real type-mismatch
        // error (non-joint arg to bind/dim/sweep) is a separate concern for a
        // future generic type-check pass.
        if !satisfies_trait_bound(&tmpl.trait_bounds, "Joint", trait_registry) {
            return; // Not a Joint at all — skip; type-mismatch diagnostics handle it.
        }
        // Check DrivingJoint conformance (transitive through refinements).
        if !satisfies_trait_bound(&tmpl.trait_bounds, "DrivingJoint", trait_registry) {
            diagnostics.push(
                Diagnostic::error(format!(
                    "joint type '{}' does not satisfy DrivingJoint: \
                     bind/dim/sweep require an independent motion variable; \
                     Coupling (derived motion) and Fixed (0-DOF) cannot be driven",
                    type_name
                ))
                .with_code(DiagnosticCode::MechanismNonDrivingJoint)
                .with_label(DiagnosticLabel::new(
                    span,
                    format!("'{}' is not a DrivingJoint", type_name),
                )),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_core::ContentHash;
    use reify_ir::ResolvedFunction;

    // ── Drift-guard: L2 joint-constructor name → PascalCase type mapping ──────

    /// Pin every arm of [`resolve_joint_nominal_type`]'s Path-B match so that
    /// adding a new joint kind to `reify-stdlib` forces an update here (and in
    /// the match itself).
    ///
    /// **Why this lives here (not in `tests/*.rs`):**
    /// `resolve_joint_nominal_type` is `fn` (private) — only accessible from
    /// `use super::*` inside this `mod tests` block.
    ///
    /// **DRIFT NOTE:** the canonical list of joint constructor builtins and their
    /// runtime `kind` strings lives in `reify-stdlib/src/joints.rs`
    /// (`JOINT_KINDS`, `pub(crate)`) — not directly importable from
    /// `reify-compiler`.  This behavioral test substitutes for a structural
    /// assertion against `JOINT_KINDS`.  A future kind addition requires updates
    /// in BOTH the Path-B match in `resolve_joint_nominal_type` AND this test.
    #[test]
    fn l2_joint_constructor_name_mapping_exhaustive() {
        // Build a minimal FunctionCall CompiledExpr for a given constructor name.
        // result_type = Type::dimensionless_scalar() (arbitrary — Path B ignores it and keeys on
        // the function.name string).
        let make_call = |name: &str| -> CompiledExpr {
            CompiledExpr {
                kind: CompiledExprKind::FunctionCall {
                    function: ResolvedFunction {
                        name: name.to_owned(),
                        qualified_name: format!("std::kinematic::{name}"),
                    },
                    args: vec![],
                },
                result_type: Type::dimensionless_scalar(),
                content_hash: ContentHash(0),
            }
        };

        // ── Non-driving coupling constructors → "Coupling" ────────────────────
        for ctor in ["couple", "gear", "screw", "rack_and_pinion"] {
            assert_eq!(
                resolve_joint_nominal_type(&make_call(ctor)).as_deref(),
                Some("Coupling"),
                "constructor '{ctor}' must resolve to 'Coupling'"
            );
        }

        // ── Non-driving fixed constructor → "Fixed" ───────────────────────────
        assert_eq!(
            resolve_joint_nominal_type(&make_call("fixed")).as_deref(),
            Some("Fixed"),
            "constructor 'fixed' must resolve to 'Fixed'"
        );

        // ── Driving joint constructors → their PascalCase kind names ──────────
        let driving = [
            ("prismatic", "Prismatic"),
            ("revolute", "Revolute"),
            ("cylindrical", "Cylindrical"),
            ("planar", "Planar"),
            ("spherical", "Spherical"),
        ];
        for (ctor, expected) in driving {
            assert_eq!(
                resolve_joint_nominal_type(&make_call(ctor)).as_deref(),
                Some(expected),
                "constructor '{ctor}' must resolve to '{expected}'"
            );
        }

        // ── Unknown constructor → None (skip, no diagnostic) ─────────────────
        assert_eq!(
            resolve_joint_nominal_type(&make_call("unknown_joint")).as_deref(),
            None,
            "unknown constructor must return None (not a recognized joint builtin)"
        );
    }
}
