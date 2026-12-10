//! Multi-load-case FEA stdlib functions, name-dispatched by `eval_fea`.
//! The module is partitioned into seven groups, each importing only from the
//! groups listed above it:
//!
//! - `grid`: Sampled-field and codomain-shape adapters (`as_sampled_field`,
//!   `metadata_matches`, `TensorShape`).
//! - `cases`: `MultiCaseResult` / per-case `ElasticResult` container
//!   accessors: the shared per-case leaf that `envelope`, `combine` and
//!   `buckling_cases` import (`extract_cases_map`, `case_field`,
//!   `is_case_container`), and the `case_names` / `result_for` builtins.
//! - `reduce`: per-grid-point extremum and arg-extremum across cases
//!   (`envelope_max` / `envelope_min` / `envelope_argmax` / `envelope_argmin`).
//! - `envelope`: per-case tensor and vector projections enveloped across
//!   cases (`envelope_von_mises`, `envelope_max_principal`,
//!   `envelope_displacement_magnitude`, `min_max_stress`).
//! - `combine`: weighted superposition (`linear_combine`), frame rotation
//!   (`to_global`) and the `linear_combine` `diagnose` hook.
//! - `buckling_cases`: `MultiCaseBucklingResult` reductions
//!   (`worst_buckling_case`, `envelope_critical_load`).
//! - this module: the `eval_fea` dispatcher.
//!
//! # Source-kind staging
//!
//! Same Sampled-only staging as `crates/reify-expr/src/field_reductions.rs`:
//! FEA produces `FieldSourceKind::Sampled` results via
//! `engine_eval::elaborate_field`, so the eager per-grid-point reduction
//! is sufficient. Non-Sampled sources (Analytical, Composed, Imported,
//! and the derived wrappers VonMises / PrincipalStresses / MaxShear /
//! SafetyFactor / Gradient / Divergence / Curl / Laplacian) return
//! `Value::Undef` — the deferred path would require numerical reduction
//! across a Map of lambda-domains, out of scope for this task.

use reify_ir::Value;

mod buckling_cases;
mod cases;
pub(super) mod combine;
mod envelope;
mod grid;
mod reduce;
#[cfg(test)]
mod test_support;

use buckling_cases::{envelope_critical_load, worst_buckling_case};
use cases::{case_names, result_for};
use combine::{linear_combine, to_global};
use envelope::{
    envelope_displacement_magnitude, envelope_max_principal, envelope_von_mises, min_max_stress,
};
use reduce::{envelope_argreduce, envelope_reduce};

/// Evaluate a multi-load-case FEA stdlib function by name.
///
/// Returns `Some(value)` if the name is a recognised FEA function,
/// `None` otherwise (so the dispatch chain in `lib.rs` can fall through).
pub(crate) fn eval_fea(name: &str, args: &[Value]) -> Option<Value> {
    Some(match name {
        "envelope_max" => envelope_reduce(args, false),
        "envelope_min" => envelope_reduce(args, true),
        "case_names" => case_names(args),
        "result_for" => result_for(args),
        "linear_combine" => linear_combine(args),
        // `to_global(stress, frame)` — field-level rotation of a Sampled
        // stress Field by a Sampled local->global frame Field, per grid point
        // sigma_global = F*sigma*F^T (analysis::rotate_stress_3x3). Applies to
        // `result.stress` or any `shell_channels.{top,mid,bottom}` channel
        // field (each is itself a stress Field). No .ri decl / lib.rs
        // interceptor — name-dispatched here, mirroring envelope_von_mises.
        "to_global" => to_global(args),
        "envelope_von_mises" => envelope_von_mises(args),
        "envelope_max_principal" => envelope_max_principal(args),
        "envelope_displacement_magnitude" => envelope_displacement_magnitude(args),
        // `min_max_stress(mcr) -> Map{"min" -> Field, "max" -> Field}` — per-grid
        // min-over-cases of min-principal stress (eigs[0]) and max-over-cases of
        // max-principal stress (eigs[2]). The canonical multi-load-case stress
        // envelope; name-dispatched here, mirroring the envelope_* helpers.
        "min_max_stress" => min_max_stress(args),
        // `worst_case` real implementation lives in
        // `crates/reify-expr/src/lib.rs` (Lambda-aware, requires `EvalContext`).
        // The arm here is a permanent stub returning `Value::Undef` — fired
        // only when the lib.rs dispatch declines (e.g., wrong arg shape).
        // Preserves the "recognised name" contract for direct `eval_builtin`
        // callers; mirrors the dual-arm pattern of `von_mises`, whose lib.rs
        // Field-arg intercept coexists with its registry tensor-arg arm
        // (`EvalBuiltinId::VonMises` in `crate::registry_dispatch`, since
        // registry α / task #6001 retired the `eval_analysis` string matcher).
        "worst_case" => Value::Undef,
        // `solve_load_cases` primary path is the `@optimized("solver::multi_case")`
        // ComputeNode trampoline (`crates/reify-eval/src/compute_targets/multi_case.rs`),
        // which fires when the engine has the trampoline registered.  The
        // `eval_solve_load_cases` interceptor in `crates/reify-expr/src/lib.rs` is
        // the unregistered/pure-eval fallback (EvalContext-aware, calls
        // `invoke_solve_elastic_static` per LoadCase).  This `eval_fea` stub fires
        // only when the lib.rs dispatch declines (wrong arity), preserving the
        // "recognised name" contract for direct `eval_builtin` callers.
        "solve_load_cases" => Value::Undef,
        // `worst_buckling_case` — argmin over cases of modes[0].eigenvalue.
        // Smaller λ = closer to buckling = worst case.  No reference_load needed
        // (a common positive scalar doesn't change argmin).  Implemented directly
        // in eval_fea (no .ri decl, no lib.rs interceptor) because it reads
        // eigenvalue scalars — no Lambda or EvalContext required.
        "worst_buckling_case" => worst_buckling_case(args),
        // `envelope_critical_load` — min over cases of eigenvalue × reference_load.
        // Deviation from PRD §7: takes an explicit reference_load: Force arg
        // (mirrors task ε DD-1 — BucklingResult stores no applied load magnitude).
        "envelope_critical_load" => envelope_critical_load(args),
        // `envelope_argmax(mcr)` / `envelope_argmin(mcr)` — per-grid-point
        // case-identity reductions: for each grid index, report which load
        // case produced the per-point maximum / minimum scalar value.
        // Output: `Value::List<Value::String>` parallel (row-major) to the
        // grid, one winning case name per grid point, with `Value::Undef`
        // at indices where no case is finite. No .ri decl / lib.rs interceptor
        // — name-dispatched here, mirroring the envelope_* siblings.
        "envelope_argmax" => envelope_argreduce(args, false),
        "envelope_argmin" => envelope_argreduce(args, true),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── dispatcher-signal tests ─────────────────────────────────────────────

    #[test]
    fn eval_fea_unknown_returns_none() {
        assert!(eval_fea("foo", &[]).is_none());
    }

    #[test]
    fn eval_fea_envelope_max_returns_some() {
        assert!(eval_fea("envelope_max", &[]).is_some());
    }

    #[test]
    fn eval_fea_envelope_min_returns_some() {
        assert!(eval_fea("envelope_min", &[]).is_some());
    }

    #[test]
    fn eval_fea_envelope_von_mises_returns_some() {
        // Recognised name — `eval_fea` must return `Some(_)`. The actual
        // value is `Value::Undef` on empty args (arity validation rejects),
        // but the dispatch slot is reserved so the dispatch chain in
        // `lib.rs` does not fall through to the unknown-builtin path.
        assert!(eval_fea("envelope_von_mises", &[]).is_some());
    }

    #[test]
    fn eval_fea_envelope_max_principal_returns_some() {
        assert!(eval_fea("envelope_max_principal", &[]).is_some());
    }

    #[test]
    fn eval_fea_envelope_displacement_magnitude_returns_some() {
        assert!(eval_fea("envelope_displacement_magnitude", &[]).is_some());
    }

    #[test]
    fn eval_fea_worst_case_returns_some() {
        // `worst_case` is dispatched in two locations: the real (Lambda-aware)
        // implementation lives in `crates/reify-expr/src/lib.rs` (because
        // invoking a `Value::Lambda` requires `EvalContext`, which `eval_fea`
        // cannot supply), but the name is also reserved here as a stub
        // returning `Value::Undef`. The stub preserves the "recognised name"
        // contract for callers that route through `eval_builtin` directly,
        // matching the dual-arm pattern of `von_mises`, whose lib.rs Field-arg
        // intercept coexists with its registry tensor-arg arm
        // (`EvalBuiltinId::VonMises` in `crate::registry_dispatch`, since
        // registry α / task #6001 retired the `eval_analysis` string matcher).
        assert!(eval_fea("worst_case", &[]).is_some());
    }

    #[test]
    fn eval_fea_envelope_argmax_returns_some() {
        assert!(eval_fea("envelope_argmax", &[]).is_some());
    }

    #[test]
    fn eval_fea_envelope_argmin_returns_some() {
        assert!(eval_fea("envelope_argmin", &[]).is_some());
    }
}
