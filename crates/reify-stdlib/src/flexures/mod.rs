//! Compliant-joint / flexure constructors (Compliant-Joints PRD, v0.3).
//!
//! This module hosts the Howell-style pseudo-rigid-body (PRB) flexure
//! constructors. Each builtin returns a joint `Value::Map` (kind
//! `"revolute"` / `"prismatic"`) extended with the flexure-specific keys
//! (`spring_rate`, `damping`, `neutral`, `pivot`) so a flexure plugs into the
//! mechanism / sweep / snapshot engines exactly like a plain joint — the
//! engines dispatch on the `kind` string and ignore the extra keys (PRD §8.2).
//!
//! Dispatch mirrors the other stdlib modules: [`eval_flexures`] returns
//! `Some(Value)` for a recognised flexure name (including `Some(Value::Undef)`
//! on validation failure) and `None` for any unknown name, so `eval_builtin`
//! can fall through to the next module.

use reify_ir::field_disposition::{AllowlistedField, FieldDispositionDeclaration};
use reify_ir::Value;

mod common;
mod beam;
mod notch;
mod hinge;
mod prismatic;
mod compound;
mod diagnostics;

#[cfg(test)]
mod test_util;

/// Re-export the PRB-constructor diagnostic classifier so the crate root can
/// surface it as `reify_stdlib::flexure_diagnose` (mirroring `stackup::diagnose`
/// → `stackup_diagnose`). reify-expr's `FunctionCall` arm calls it on the
/// builtin result to emit the §5.3 / §1 flexure diagnostics into the eval sink.
pub use diagnostics::flexure_diagnose;

/// Evaluate a flexure stdlib function by name.
///
/// Returns `Some(Value)` for known flexure constructors (including
/// `Some(Value::Undef)` on validation failure), or `None` for unknown names.
pub(crate) fn eval_flexures(name: &str, args: &[Value]) -> Option<Value> {
    // `__flexure_compliance_get` — the Rust intrinsic backing the PRD §4.2
    // `flexure_compliance(joint)` accessor. Routed here as a bare builtin name
    // (FunctionCall → eval_builtin → eval_flexures) from the retained DSL fn
    // body in `stdlib/flexures.ri`.
    if name == "__flexure_compliance_get" {
        return Some(flexure_compliance_get(args));
    }
    beam::eval_beam(name, args)
        .or_else(|| notch::eval_notch(name, args))
        .or_else(|| hinge::eval_hinge(name, args))
        .or_else(|| prismatic::eval_prismatic(name, args))
        .or_else(|| compound::eval_compound(name, args))
}

/// Why the PRB ctor `name` refuses `args`, re-derived by the family's own
/// parse fn — the same one the ctor runs — so the classifier names exactly the
/// fault the ctor refused on (PRD 5 §7 I1). `None` for an accepted call or a
/// name that is not a PRB ctor.
fn input_fault(name: &str, args: &[Value]) -> Option<common::InputFault> {
    beam::input_fault(name, args)
        .or_else(|| notch::input_fault(name, args))
        .or_else(|| hinge::input_fault(name, args))
        .or_else(|| prismatic::input_fault(name, args))
        .or_else(|| compound::input_fault(name, args))
}

/// Surface the cached `FlexureCompliance` record from a PRB-emitting joint Map.
///
/// For a single `Value::Map` argument carrying the reserved hidden
/// `__flexure_compliance` key (every PRB ctor attaches one via
/// [`common::attach_compliance`]), return that populated record. For anything
/// else — a non-flexure joint, a non-Map argument, or wrong arity — return a
/// sentinel-zero default record so the accessor always yields a well-formed
/// `FlexureCompliance` (matching the structure-def defaults: no yield datum ⇒
/// `at_yield = false`, `max_stress = 0 Pa`) rather than `Value::Undef`.
fn flexure_compliance_get(args: &[Value]) -> Value {
    let cached = match args {
        [Value::Map(joint)] => joint
            .get(&Value::String("__flexure_compliance".to_string()))
            .cloned(),
        _ => None,
    };
    // Sentinel-zero default: effective_stiffness 0, stresses 0, no yield datum
    // (⇒ margin sentinel, not-at-yield), zero validity range, no parasitic.
    cached.unwrap_or_else(|| common::make_compliance_record(0.0, 0.0, 0.0, None, None, common::symmetric_angle_range(0.0)))
}

/// INV-PD-2's C1′ declaration for the `FlexureCompliance` the `.ri`
/// `flexure_compliance(joint)` accessor builds, its body calling
/// [`flexure_compliance_get`]: the PRB joint's cached
/// `common::make_compliance_record`. Every field is allowlisted to #12121. For
/// a non-flexure argument the accessor writes a sentinel-zero record across
/// every field rather than `Undef`. And `yield_margin` is the maximally-safe
/// `1.0` sentinel whenever the material carries no yield datum.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by flexures' flexure_compliance_declaration_holds via disposition_test_support::assert_builtin_declaration_holds and by the PVAC gate (#7102)
pub(crate) const FLEXURE_COMPLIANCE_FLEXURE_COMPLIANCE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "flexure_compliance",
    structure: "FlexureCompliance",
    populated: &[],
    degraded: &[],
    allowlisted: &[
        AllowlistedField { field: "effective_stiffness", owner: 12121 },
        AllowlistedField { field: "max_stress", owner: 12121 },
        AllowlistedField { field: "max_stress_at_neutral", owner: 12121 },
        AllowlistedField { field: "yield_margin", owner: 12121 },
        AllowlistedField { field: "parasitic_error", owner: 12121 },
        AllowlistedField { field: "prb_validity_range", owner: 12121 },
        AllowlistedField { field: "at_yield", owner: 12121 },
    ],
};

#[cfg(test)]
mod tests {
    use reify_core::Type;
    use reify_ir::{CompiledExprKind, Value};

    use super::test_util::{axis_y, origin, steel};
    use crate::disposition_test_support::assert_builtin_declaration_holds;

    /// INV-PD-2 C1′: the `.ri` `flexure_compliance(joint)` accessor, whose body
    /// is `__flexure_compliance_get(joint)`, writes a `FlexureCompliance`
    /// holding exactly the declared fields, both for a PRB joint carrying its
    /// cached record and on the non-joint fallback.
    ///
    /// The producer is a `.ri` fn, not an `eval_builtin`, so its name is proven
    /// real against the compiled prelude: a fn named `decl.producer` returns
    /// `decl.structure`, and the builtin its body calls is the one run here.
    #[test]
    fn flexure_compliance_declaration_holds() {
        let decl = super::FLEXURE_COMPLIANCE_FLEXURE_COMPLIANCE_DISPOSITIONS;
        let accessor = reify_test_support::stdlib_prelude::function(decl.producer);
        assert_eq!(
            accessor.return_type,
            Type::StructureRef(decl.structure.to_string()),
            "the prelude fn {} must return {}",
            decl.producer,
            decl.structure
        );
        let builtin = match &accessor.body.result_expr.kind {
            CompiledExprKind::FunctionCall { function, .. } => function.name.as_str(),
            other => panic!(
                "the prelude fn {}'s body must be a builtin call; got {other:?}",
                decl.producer
            ),
        };
        let joint = crate::eval_builtin(
            "prb_cantilever_beam",
            &[
                Value::length(0.02),
                Value::length(0.005),
                Value::length(0.0005),
                steel(),
                origin(),
                axis_y(),
            ],
        );
        assert!(
            matches!(joint, Value::Map(_)),
            "the PRB ctor yields a joint Map carrying its compliance record"
        );
        let cached = crate::eval_builtin(builtin, &[joint]);
        assert_builtin_declaration_holds(&decl, &cached);
        let fallback = crate::eval_builtin(builtin, &[Value::length(0.005)]);
        assert_builtin_declaration_holds(&decl, &fallback);
    }
}
