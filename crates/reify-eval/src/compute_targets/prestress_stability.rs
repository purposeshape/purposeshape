//! Trampoline for `solver::prestress_stability` — the self-stress / mechanism /
//! prestress-stability verdict of a free-standing tensegrity (PRD
//! `docs/prds/v0_6/tensegrity-structures.md` §5 / Tier-2 leaf T2).
//!
//! # Contract
//!
//! Receives the `value_inputs` matching the `prestress_stability` signature
//! (`tensegrity.ri`):
//!
//! ```text
//! [0] structure        : Tensegrity      (Value::StructureInstance)
//! [1] force_densities  : List<Real>      (Value::List of Value::Real)
//! ```
//!
//! Geometry is read from the structure's nodes and the members in
//! struts-then-cables order, so `force_densities` indexes the same member list
//! `form_find` and `form_find_free` solve over: pass the form-found net and the
//! form's own `force_densities`. `force_densities` is DIMENSIONLESS-GATED, as on
//! the form-finding trampolines. The analysis treats the network as
//! free-standing (no supports; the rigid-body modes are removed) and models line
//! members only, so a structure carrying membrane surfaces is refused rather
//! than analysed with their stiffness silently dropped.
//!
//! The kernel is [`reify_solver_elastic::analyze_prestress_stability`]; its
//! result maps one-to-one onto the `StabilityResult` structure.
//!
//! # Failure → diagnostic (PRD §8.1)
//!
//! Infeasible input — a short input slice, a malformed `Value`, surfaces, a
//! force-density count that is not the member count, a per-member sign
//! violation, a dimensioned force density, or a kernel refusal — returns
//! [`ComputeOutcome::Failed`] carrying a single `E_PrestressStabilityInfeasible`
//! `Diagnostic::error`. The mnemonic lives in the message text, as on the
//! sibling tensegrity trampolines (`form_find`, `tensegrity_load`,
//! `membrane_load`), not in a `reify-core` `DiagnosticCode` variant. The
//! trampoline never panics and never returns `Undef`.
//!
//! # Registry-free result
//!
//! The trampoline has no `StructureRegistry` access, so the returned
//! `StabilityResult` is minted by `StructureInstanceData::registry_free`.
//!
//! # Placement rationale
//!
//! See `compute_targets/mod.rs` for why trampolines live in `reify-eval`.

use reify_core::Diagnostic;
use reify_ir::field_disposition::FieldDispositionDeclaration;
use reify_ir::{OpaqueState, PersistentMap, StructureInstanceData, Value};
use reify_solver_elastic::{
    MemberKind, SpectrumError, StabilityError, StabilityResult, analyze_prestress_stability,
};
use std::borrow::Cow;

use super::tensegrity_crack::{KernelTopology, crack_dimensionless_list, crack_tensegrity};
use crate::{CancellationHandle, ComputeOutcome, RealizationReadHandle};

/// Diagnostic mnemonic for this trampoline, threaded into the shared
/// `tensegrity_crack` helpers so their located errors carry the same prefix as
/// the inline guards below.
const CODE: &str = "E_PrestressStabilityInfeasible";

/// Trailing clause on a wrong-unit diagnostic from `force_densities`, threaded
/// through [`crack_dimensionless_list`] as this trampoline's caller-owned `hint`.
const DIMENSIONLESS_HINT: &str = "force densities are nullity-invariant RELATIVE ratios, \
     not physical quantities — only their relative magnitudes and signs matter, so drop \
     the unit (write `1.0`, not `1N/1m`)";

/// Trampoline for `solver::prestress_stability`. See the module doc for the
/// input/output contract.
pub fn solve_prestress_stability_trampoline(
    value_inputs: &[Value],
    _realization_inputs: &[RealizationReadHandle],
    _options: &Value,
    _prior_warm_state: Option<&OpaqueState>,
    _cancellation: &CancellationHandle,
) -> ComputeOutcome {
    match run(value_inputs) {
        Ok(result) => ComputeOutcome::Completed {
            result,
            new_warm_state: None,
            cost_per_byte: None,
            diagnostics: vec![],
            structured_detail: vec![],
        },
        Err(message) => ComputeOutcome::Failed {
            diagnostics: vec![Diagnostic::error(message)],
            // pdiag:allow — code-less by design: the PRD mnemonic
            // E_PrestressStabilityInfeasible is the message prefix, the
            // convention of the sibling tensegrity trampolines (module doc).
            structured_detail: vec![],
        },
    }
}

/// Crack the inputs, run the kernel, and build the result. Every failure is an
/// already-prefixed `E_PrestressStabilityInfeasible: …` message.
fn run(value_inputs: &[Value]) -> Result<Value, String> {
    // Shallow-walk capture (engine_eval.rs) only keeps direct ValueRef(let-cell)
    // args, so a caller that fails to let-bind an argument shows up here as a
    // short input slice rather than mis-indexed data.
    if value_inputs.len() < 2 {
        return Err(format!(
            "{CODE}: prestress_stability expects 2 inputs (structure, force_densities); \
             got {}. Let-bind both call arguments so the ComputeNode captures them.",
            value_inputs.len()
        ));
    }

    let KernelTopology {
        nodes,
        members,
        kinds,
        surfaces,
    } = crack_tensegrity(&value_inputs[0], "prestress_stability", CODE)?;
    if !surfaces.is_empty() {
        return Err(format!(
            "{CODE}: prestress_stability analyses line members only — the structure \
             carries {} membrane surface triangle(s), whose stiffness it cannot account \
             for; analyse a net without surfaces",
            surfaces.len()
        ));
    }

    let q = crack_dimensionless_list(
        &value_inputs[1],
        "force_densities",
        CODE,
        DIMENSIONLESS_HINT,
    )?;
    if q.len() != members.len() {
        return Err(format!(
            "{CODE}: prestress_stability needs one force density per member — got {} \
             force densities for {} members (struts then cables)",
            q.len(),
            members.len()
        ));
    }
    if let Some(i) = (0..q.len()).find(|&i| !kinds[i].admits(q[i])) {
        let kind = match kinds[i] {
            MemberKind::Strut => "strut",
            MemberKind::Cable => "cable",
        };
        return Err(format!(
            "{CODE}: sign violation — force_densities[{i}] = {} on member {i}, a {kind}; \
             every cable requires q > 0 (tension) and every strut q < 0 (compression)",
            q[i]
        ));
    }

    let result = analyze_prestress_stability(&nodes, &members, &q)
        .map_err(|e| format!("{CODE}: {}", describe(e)))?;
    Ok(build_result(&result))
}

/// The cause of a kernel refusal, worded for the `.ri` author.
fn describe(e: StabilityError) -> Cow<'static, str> {
    match e {
        StabilityError::DimensionMismatch => {
            "dimension mismatch — the force densities do not match the members one to \
             one, or a member indexes past the node list"
                .into()
        }
        StabilityError::DegenerateMember => {
            "degenerate member — a member joins a node to itself or two coincident \
             nodes, so it has no direction; check the struts and cables connectivity \
             and the node coordinates"
                .into()
        }
        StabilityError::Spectrum(SpectrumError::NonFinite { row, col }) => format!(
            "non-finite matrix — entry [{row},{col}] of the force-density matrix or an \
             equilibrium Gram matrix is NaN or infinite, so it has no spectrum to \
             classify; try smaller force densities"
        )
        .into(),
        StabilityError::Spectrum(SpectrumError::NoConvergence) => {
            "no dense spectrum — an eigendecomposition did not converge; check for \
             extreme or near-degenerate force densities"
                .into()
        }
    }
}

// ── result construction ──────────────────────────────────────────────────────

/// Build the `StabilityResult` `Value::StructureInstance` from the kernel's
/// verdict. Every field is always set — never `Undef`.
fn build_result(result: &StabilityResult) -> Value {
    let fields: PersistentMap<String, Value> = [
        (
            "self_stress_states".to_string(),
            Value::Int(result.self_stress_states as i64),
        ),
        (
            "mechanisms".to_string(),
            Value::Int(result.mechanisms as i64),
        ),
        ("maxwell".to_string(), Value::Int(result.maxwell)),
        ("stable".to_string(), Value::Bool(result.stable)),
        ("super_stable".to_string(), Value::Bool(result.super_stable)),
    ]
    .into_iter()
    .collect();

    Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        "StabilityResult",
        fields,
    )))
}

/// INV-PD-2's C1′ declaration for the `StabilityResult` `solver::prestress_stability`
/// builds through [`build_result`]: every field is the kernel's verdict, and a
/// refusal is a `Failed` outcome rather than a degraded result.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by prestress_stability's every_prestress_stability_disposition_declaration_holds via compute_targets::test_support::assert_declarations_hold and by the PVAC gate (#7102)
pub(crate) const SOLVER_PRESTRESS_STABILITY_STABILITY_RESULT_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "solver::prestress_stability",
    structure: "StabilityResult",
    populated: &[
        "self_stress_states",
        "mechanisms",
        "maxwell",
        "stable",
        "super_stable",
    ],
    degraded: &[],
    allowlisted: &[],
};

#[cfg(test)]
mod tests {
    use crate::compute_targets::test_support::assert_declarations_hold;

    /// INV-PD-2 C1′: the one producer of `StabilityResult` declares every field
    /// it builds, partitioning the structure, and names a registered compute
    /// target.
    #[test]
    fn every_prestress_stability_disposition_declaration_holds() {
        assert_declarations_hold(&[
            super::SOLVER_PRESTRESS_STABILITY_STABILITY_RESULT_DISPOSITIONS,
        ]);
    }
}
