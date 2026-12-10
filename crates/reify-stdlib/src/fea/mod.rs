//! Multi-load-case FEA reductions over a
//! `Map<String, Field<Point3, T : Ordered>>` of per-case scalar fields:
//!
//! - **Value reductions** (`envelope_max` / `envelope_min`): per-grid-point
//!   extremum field — `Field<Point3, T>` whose value at each index is the
//!   max/min across the case axis.
//! - **Case-identity reductions** (`envelope_argmax` / `envelope_argmin`):
//!   per-grid-point winning case name — `List<String>` parallel to the grid,
//!   with `Value::Undef` at indices where no case has a finite value.
//!
//! Both families are compositional primitives: any per-case scalar field
//! (von Mises, displacement magnitude, etc.) flows through.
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

use std::collections::BTreeMap;
use std::sync::Arc;

use reify_core::{Diagnostic, DiagnosticCode, Type};
use reify_ir::{FieldSourceKind, SampledField, Value};

mod cases;
mod envelope;
mod grid;
mod reduce;
#[cfg(test)]
mod test_support;

use cases::{case_field, case_names, extract_cases_map, is_case_container, result_for};
use envelope::{
    envelope_displacement_magnitude, envelope_max_principal, envelope_von_mises, min_max_stress,
};
use grid::{TensorShape, as_sampled_field, metadata_matches};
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

/// Weighted linear superposition of per-case `ElasticResult` displacement and
/// stress fields from a `MultiCaseResult`.
///
/// # Input shape
///
/// `args == [MultiCaseResult-shaped Map, Map<Value::String, numeric>]`
///
/// - `args[0]`: A `MultiCaseResult` struct instance
///   (`Value::Map { "cases" -> Value::Map<Value::String, ElasticResult-Map> }`).
/// - `args[1]`: A non-empty `Value::Map<Value::String, numeric>` of (case name,
///   weight) pairs. Accepted weight types are `Value::Real` and `Value::Int`.
///   Per Invariant V (real-dimensionless unification) a dimensionless quantity
///   is always materialized as `Value::Real`, so any `Value::Scalar` reaching
///   this consumer is dimensioned (e.g. `1.4 m`) and is rejected to
///   `Value::Undef` — the contract is stated here in production code rather
///   than relying on test coverage alone (Task 2544 convention). Non-finite
///   values — NaN, ±Inf — also reject to `Value::Undef`.
///
/// # Output
///
/// A synthesised `ElasticResult`-shaped `Value::Map` with keys:
///   - `displacement`: combined Sampled Field (weighted sum, name="linear_combine")
///   - `stress`:       combined Sampled Field (weighted sum, name="linear_combine")
///   - `frame`:        inherited from the reference (first weighted,
///     BTreeMap-lex-first) case's `frame` field — the cases share one mesh, so
///     they share one per-element local->global rotation. Inherited only when
///     that frame is a structurally-valid Sampled rotation field: a stride-9 3×3
///     matrix (`data.len == grid*9`, 3×3 codomain) whose grid-point count matches
///     the combined stress grid. `Value::Undef` when the cases carry no frame
///     (tet-elastic convention per solver_elastic.ri:282-289) or the reference
///     frame is non-Sampled / non-3×3 / stride-violating / grid-inconsistent
///     with its stress.
///   - `max_von_mises`: `Value::Real(max(|combined_stress.data|))` over finite data,
///     or `Value::Undef` when the stress buffer is empty or contains no finite values
///   - `converged`:   `Value::Bool(true)`
///   - `iterations`:  `Value::Undef` (synthesised, not solved — distinguishes from solver-converged-on-iter-0)
///
/// # Failure modes (silent-Undef per PRD task #10 deferral)
///
/// - arity != 2
/// - `args[0]` is not a valid `MultiCaseResult` (non-Map / no `cases` key /
///   `cases` not a Map)
/// - `args[1]` is not `Value::Map` or is empty
/// - any weight key is not `Value::String`
/// - any weight value is not `Value::Real` or `Value::Int` (per Invariant V a
///   dimensionless quantity arrives as `Value::Real`; any `Value::Scalar` is
///   dimensioned — such as `1.4 m` — and is rejected)
/// - any weight value has a non-finite representation (NaN, ±Inf)
/// - a weight name is absent from `base_results.cases`
/// - a case value is not a `Value::Map` or `Value::StructureInstance`
/// - a case Map/StructureInstance is missing `displacement` or `stress` key
/// - a displacement or stress field is not Sampled-source
/// - a displacement or stress field has Sampled-source but non-SampledField lambda
/// - displacement or stress fields across cases fail `metadata_matches`
///   (grid, domain_type, codomain_type inequality)
fn linear_combine(args: &[Value]) -> Value {
    if args.len() != 2 {
        return Value::Undef;
    }

    // Unwrap args[0] as a MultiCaseResult (via extract_cases_map).
    let cases_map = match extract_cases_map(&args[0]) {
        Some(m) => m,
        None => return Value::Undef,
    };

    // args[1] must be a non-empty Map<String, numeric>.
    let weights_map = match &args[1] {
        Value::Map(m) => m,
        _ => return Value::Undef,
    };
    if weights_map.is_empty() {
        return Value::Undef;
    }

    // Validate weights: collect (weight: f64, case_val: &Value) pairs.
    // Each entry must have a String key, a finite numeric weight, a known case
    // name, and a Map-or-StructureInstance case entry.
    let mut weighted_cases: Vec<(f64, &Value)> = Vec::with_capacity(weights_map.len());
    for (name_val, weight_val) in weights_map {
        // Key must be a string.
        let case_name = match name_val {
            Value::String(s) => s,
            _ => return Value::Undef,
        };
        // Weight must be Real, Int, or a dimensionless Scalar.
        // Explicit pattern match makes the dimensionless-only contract visible
        // in production code (Task 2544 convention: contract in impl, not just tests).
        let weight = match weight_val {
            Value::Real(r) => *r,
            Value::Int(i) => *i as f64,
            // Per Invariant V a dimensionless quantity arrives as Value::Real;
            // any Value::Scalar reaching here is dimensioned and is rejected.
            _ => return Value::Undef,
        };
        // Non-finite weights (NaN, ±Inf) would poison the accumulator — reject.
        if !weight.is_finite() {
            return Value::Undef;
        }
        // Case name must exist in base_results.cases.
        let case_val = match cases_map.get(&Value::String(case_name.clone())) {
            Some(v) => v,
            None => return Value::Undef,
        };
        // Case value must be a Map or StructureInstance (ElasticResult).
        // Accepts both: Value::Map (synthetic / legacy shape) and
        // Value::StructureInstance (solve_load_cases real-solver shape).
        if !is_case_container(case_val) {
            return Value::Undef;
        }
        weighted_cases.push((weight, case_val));
    }

    // Borrow the first weighted case's sampled fields as the reference for
    // metadata and types. Only lightweight metadata (kind, bounds, spacing,
    // axis_grids, types) is cloned for the output; the data buffer is accessed
    // via slice — no per-case Vec<f64> clone for large field buffers.
    // Safety: weighted_cases is non-empty by the is_empty() guard above.
    let ref_case = weighted_cases[0].1;
    let ref_disp_val = match case_field(ref_case, "displacement") {
        Some(v) => v,
        None => return Value::Undef,
    };
    let (ref_disp_dom, ref_disp_cod, ref_disp_sf) = match as_sampled_field(ref_disp_val) {
        Some(t) => t,
        None => return Value::Undef,
    };
    let ref_stress_val = match case_field(ref_case, "stress") {
        Some(v) => v,
        None => return Value::Undef,
    };
    let (ref_stress_dom, ref_stress_cod, ref_stress_sf) = match as_sampled_field(ref_stress_val) {
        Some(t) => t,
        None => return Value::Undef,
    };

    let n_disp = ref_disp_sf.data.len();
    let n_stress = ref_stress_sf.data.len();

    // Initialise accumulators to 0.0.
    let mut combined_disp: Vec<f64> = vec![0.0; n_disp];
    let mut combined_stress: Vec<f64> = vec![0.0; n_stress];

    // Outer loop over weighted cases; inner loop over indices.
    // Mirrors envelope_reduce's outer-cases / inner-indices nesting for
    // vectorisation and bounds-check-free iteration.
    // Borrows each case's SampledField data slice — no per-case Vec clone.
    for (i, (weight, case_val)) in weighted_cases.iter().enumerate() {
        let disp_val = match case_field(case_val, "displacement") {
            Some(v) => v,
            None => return Value::Undef,
        };
        let (dom_d, cod_d, sf_d) = match as_sampled_field(disp_val) {
            Some(t) => t,
            None => return Value::Undef,
        };
        let stress_val = match case_field(case_val, "stress") {
            Some(v) => v,
            None => return Value::Undef,
        };
        let (dom_s, cod_s, sf_s) = match as_sampled_field(stress_val) {
            Some(t) => t,
            None => return Value::Undef,
        };

        // Validate metadata against reference (skip first case — it IS the ref).
        if i > 0 {
            if !metadata_matches(ref_disp_sf, sf_d, ref_disp_dom, ref_disp_cod, dom_d, cod_d) {
                return Value::Undef;
            }
            if !metadata_matches(
                ref_stress_sf,
                sf_s,
                ref_stress_dom,
                ref_stress_cod,
                dom_s,
                cod_s,
            ) {
                return Value::Undef;
            }
        }

        for (out, &v) in combined_disp.iter_mut().zip(sf_d.data.iter()) {
            *out += weight * v;
        }
        for (out, &v) in combined_stress.iter_mut().zip(sf_s.data.iter()) {
            *out += weight * v;
        }
    }

    // Compute max_von_mises: max(|combined_stress|) over finite values.
    // Scalar interpretation (pre-task-#3117); finite-only for NaN-safety.
    // Uses reduce(f64::max) rather than fold(0.0, f64::max) so that an empty
    // or all-non-finite filter yields None → Value::Undef, distinguishing
    // "no finite data" from "genuine zero stress". Mirrors envelope_reduce's
    // NaN-sentinel discipline at fea.rs:517-524.
    let mvm: Option<f64> = combined_stress
        .iter()
        .filter(|v| v.is_finite())
        .map(|v| v.abs())
        .reduce(f64::max);
    let mvm_value = match mvm {
        Some(v) => Value::Real(v),
        None => Value::Undef,
    };

    // The accumulated data buffers move onto the reference cases' grids.
    let out_disp_sf = ref_disp_sf.with_data("linear_combine", combined_disp);
    let out_stress_sf = ref_stress_sf.with_data("linear_combine", combined_stress);

    let out_disp_field = Value::Field {
        domain_type: ref_disp_dom.clone(),
        codomain_type: ref_disp_cod.clone(),
        source: FieldSourceKind::Sampled,
        lambda: Arc::new(Value::SampledField(out_disp_sf)),
    };
    let out_stress_field = Value::Field {
        domain_type: ref_stress_dom.clone(),
        codomain_type: ref_stress_cod.clone(),
        source: FieldSourceKind::Sampled,
        lambda: Arc::new(Value::SampledField(out_stress_sf)),
    };

    // Build the synthesised ElasticResult Map.
    let mut result_map = BTreeMap::new();
    result_map.insert(Value::String("displacement".to_string()), out_disp_field);
    result_map.insert(Value::String("stress".to_string()), out_stress_field);
    // frame: inherited from the reference (first weighted, BTreeMap-lex-first)
    // case. A frame is a geometric per-element local->global rotation of the
    // SHARED mesh — identical across cases since grid-equality is enforced on
    // displacement/stress (metadata_matches) — so the combined result inherits
    // the reference case's frame rather than superposing. A weighted sum of
    // rotation matrices is not a rotation, so it would be physically
    // meaningless. Frame-less (tet) cases yield Undef (case_field returns None),
    // preserving the tet-elastic convention and the existing `frame.is_undef()`
    // test whose fixture carries no frame field.
    //
    // Frame guard (robustness): the frame is inherited ONLY when it is a
    // structurally-valid Sampled rotation field — a stride-9 3×3 matrix on the
    // same grid as the combined stress. Three conditions, mirroring to_global's
    // own frame contract so a frame that to_global would reject is rejected at
    // construction here too:
    //   1. codomain is a 3×3 matrix/tensor (`Matrix3x3::extract_quantity`), so a
    //      scalar/vector frame whose grid-point count merely happens to match is
    //      NOT inherited verbatim;
    //   2. grid-point count matches the combined stress grid — compared via the
    //      axis_grids product, a stride-independent grid signature compared ACROSS
    //      the two fields (NOT a cross-field data.len comparison: the stress
    //      codomain may carry any stride, e.g. a stride-1 scalar in synthetic
    //      fixtures, so the two buffer lengths legitimately differ on a shared
    //      grid);
    //   3. the frame's OWN buffer is exactly stride-9 (`data.len == grid*9`).
    // metadata_matches enforces grid-equality across cases for displacement and
    // stress, but the frame channel is never cross-validated — so without this
    // guard a malformed reference frame (wrong codomain, wrong stride, or wrong
    // grid) would be inherited verbatim into `result.frame` and only caught later
    // by to_global's re-validation. A non-Sampled, non-3×3, stride-violating, or
    // grid-inconsistent frame collapses to Undef, consistent with the
    // silent-Undef discipline.
    let ref_stress_grid_count: usize =
        ref_stress_sf.axis_grids.iter().map(|g| g.len()).product();
    let frame_value = match case_field(ref_case, "frame") {
        Some(frame_val) => match as_sampled_field(frame_val) {
            Some((_, frame_cod, frame_sf)) => {
                let frame_grid_count: usize =
                    frame_sf.axis_grids.iter().map(|g| g.len()).product();
                if TensorShape::Matrix3x3.extract_quantity(frame_cod).is_some()
                    && frame_grid_count == ref_stress_grid_count
                    && frame_sf.data.len() == frame_grid_count * 9
                {
                    frame_val.clone()
                } else {
                    Value::Undef
                }
            }
            // Present but not a Sampled field.
            None => Value::Undef,
        },
        None => Value::Undef,
    };
    result_map.insert(Value::String("frame".to_string()), frame_value);
    result_map.insert(Value::String("max_von_mises".to_string()), mvm_value);
    result_map.insert(Value::String("converged".to_string()), Value::Bool(true));
    // iterations = Undef: synthesised result, not solved — distinguishes from
    // a solver-converged-on-iter-0 result. Distinct from the `frame` field
    // above, which is now inherited from the reference case (Undef only when the
    // cases carry no frame), not unconditionally Undef.
    // .ri audit (task 3246): fea_multi_case.ri:143 doc-comment is stale
    // (says "0"; doc alignment deferred per FILES_TO_MODIFY scope).
    // solver_elastic.ri's `iterations : Int` field belongs to the
    // solver-produced ElasticResult, not to linear_combine's synthesised
    // output — no runtime .ri code pattern-matches Int on this field.
    result_map.insert(Value::String("iterations".to_string()), Value::Undef);

    Value::Map(result_map)
}

/// Rotate a Sampled stress `Field` from its local frame into the global frame
/// using a Sampled local->global frame `Field`, per grid point
/// `sigma_global = F*sigma*F^T` (via `analysis::rotate_stress_3x3`).
///
/// # Input shape
///
/// `args == [stress: Field<Point3, Tensor<2,3,Pressure>>,
///           frame:  Field<Point3, Matrix<3,3,_>>]`
///
/// Both must be Sampled `Value::Field`s carrying stride-9 row-major 3x3 data
/// on the SAME grid (equal grid-point count). The frame is each element's
/// `ShellFrame::local_to_global` rotation (the `shell_channels` frame channel);
/// `result.stress` or any `shell_channels.{top,mid,bottom}` channel field is a
/// valid stress argument (each is itself a `Field<Point3, Tensor<2,3,Pressure>>`).
///
/// # Output
///
/// A Sampled `Value::Field` whose per-grid stride-9 tensor is the rotated
/// global-frame stress, carrying the STRESS field's grid metadata (kind,
/// axis_grids, bounds, spacing, interpolation), domain/codomain types, and
/// `SampledField.name == "to_global"`.
///
/// # Failure modes (silent-Undef discipline, mirroring the envelope_* helpers)
///
/// - arity != 2
/// - `args[0]` (stress) or `args[1]` (frame) is not a Sampled `Value::Field`
/// - stress codomain is not a 3x3 tensor/matrix (stride 9)
/// - frame codomain is not a 3x3 matrix/tensor (stride 9)
/// - either field's `data.len()` != grid_count * 9 (stride violation)
/// - stress and frame are not on the same grid (`SampledField::same_grid`:
///   kind, interpolation, bounds, spacing, or axis-grid coordinates differ) —
///   not merely a point-count mismatch; genuinely-different grids with equal
///   point counts are rejected too, so two fields are never silently
///   index-paired across mismatched grids
fn to_global(args: &[Value]) -> Value {
    if args.len() != 2 {
        return Value::Undef;
    }
    let (stress_dom, stress_cod, stress_sf) = match as_sampled_field(&args[0]) {
        Some(t) => t,
        None => return Value::Undef,
    };
    let (_frame_dom, frame_cod, frame_sf) = match as_sampled_field(&args[1]) {
        Some(t) => t,
        None => return Value::Undef,
    };
    // Both codomains must be 3x3 matrices/tensors (stride 9). `extract_quantity`
    // returns Some(_) for `Matrix{3,3,_}` / `Tensor{rank:2,n:3,_}`; reusing it
    // keeps the to_global codomain contract identical to the envelope_* helpers'.
    if TensorShape::Matrix3x3.extract_quantity(stress_cod).is_none() {
        return Value::Undef;
    }
    if TensorShape::Matrix3x3.extract_quantity(frame_cod).is_none() {
        return Value::Undef;
    }
    let stress_grid: usize = stress_sf.axis_grids.iter().map(|g| g.len()).product();
    let frame_grid: usize = frame_sf.axis_grids.iter().map(|g| g.len()).product();
    // Stride contract: both buffers must be exactly stride-9 (grid_count * 9 for
    // a row-major 3×3 tensor). Checked first so a stride violation is reported
    // even when the two grids are otherwise coherent.
    if stress_sf.data.len() != stress_grid * 9 || frame_sf.data.len() != frame_grid * 9 {
        return Value::Undef;
    }
    // Full grid-signature coherence, not merely point-count parity. `same_grid`
    // compares kind, interpolation, bounds, spacing, and axis_grids coordinates
    // (the same grid signature `metadata_matches` enforces for linear_combine's
    // cases), so two fields with equal point counts but genuinely different grids
    // — different axis coordinates, or a 2×3 vs a 6×1 shape — are rejected rather
    // than silently index-paired into physically meaningless output. It compares
    // ONLY the sampling grid, deliberately ignoring domain/codomain types: stress
    // is a `Tensor<Pressure>` while frame is a dimensionless rotation matrix, so
    // their codomains legitimately differ even on a shared mesh. The stride
    // check above already holds both payloads to grid_count * 9.
    if !stress_sf.same_grid(frame_sf) {
        return Value::Undef;
    }

    // Per grid point: sigma_global = F * sigma_local * F^T.
    let mut out_data: Vec<f64> = Vec::with_capacity(stress_sf.data.len());
    for i in 0..stress_grid {
        let sigma = &stress_sf.data[i * 9..i * 9 + 9];
        let f = &frame_sf.data[i * 9..i * 9 + 9];
        let rotated = crate::analysis::rotate_stress_3x3(sigma, f);
        out_data.extend_from_slice(&rotated);
    }

    // Carry the stress field's grid metadata; only the data buffer is new.
    let out_sf = stress_sf.with_data("to_global", out_data);
    Value::Field {
        domain_type: stress_dom.clone(),
        codomain_type: stress_cod.clone(),
        source: FieldSourceKind::Sampled,
        lambda: Arc::new(Value::SampledField(out_sf)),
    }
}

/// Resolve a per-case ElasticResult's displacement and stress sampled-field
/// triples `((domain, codomain, field), (domain, codomain, field))`, or `None`
/// if the case value is not a `Value::Map` or `Value::StructureInstance`, or
/// either field is missing / non-Sampled.
/// Used by `diagnose`'s incompatible-mesh check to mirror `linear_combine`'s
/// own `as_sampled_field` resolution of the per-case `displacement`/`stress`
/// fields, so the diagnosed cause matches the real `Undef` cause and the
/// structural fields fed to `metadata_matches` are identical.
#[allow(clippy::type_complexity)]
fn resolve_case_fields(
    case_val: &Value,
) -> Option<((&Type, &Type, &SampledField), (&Type, &Type, &SampledField))> {
    let disp = as_sampled_field(case_field(case_val, "displacement")?)?;
    let stress = as_sampled_field(case_field(case_val, "stress")?)?;
    Some((disp, stress))
}

/// Post-hoc classifier for `linear_combine` failures, mirroring
/// `stackup::diagnose`. Called at the `eval_builtin` `Undef` site (which has no
/// `EvalContext`/diagnostics sink of its own) to re-derive the specific
/// multi-load-case error behind an `Undef` result and attach a stable
/// `DiagnosticCode`.
///
/// Returns `Some(Diagnostic)` only for the task-#10 modes; every other `Undef`
/// cause (and every other builtin name) returns `None`, so the result
/// propagates silently — same discipline as `stackup::diagnose`'s
/// 'Not diagnosed' set.
///
/// Check ordering faithfully mirrors `linear_combine`'s own per-entry `Undef`
/// order: arity → cases_map → weights-map → empty-weights → then, per weight
/// entry in BTreeMap key order, non-String key / non-finite weight / unknown
/// case / non-container case value → finally the incompatible-mesh comparison,
/// resolved lazily per case. The FIRST entry to fail ANY check determines the
/// verdict, exactly as `linear_combine` bails at its first failing entry, so a
/// malformed earlier entry is never masked by — nor misattributed to — a later
/// one (e.g. a non-container case value at an earlier entry yields `None`, not
/// a spurious unknown-case diagnostic for a later entry).
///
/// **Diagnosed** (`linear_combine`):
/// - `MultiLoadEmptyWeights` — weights map is empty
/// - `MultiLoadUnknownCaseInWeights` — a weight references a case name absent
///   from the `MultiCaseResult` (first such entry, in BTreeMap key order)
/// - `MultiLoadIncompatibleMeshes` — two weighted cases have
///   structurally-mismatched displacement/stress fields (the proxy for
///   differing `mesh_size`/`element_order`); the first weighted case is the
///   reference and the first case that fails `metadata_matches` is reported
///
/// **Not diagnosed** (Undef propagates silently, no code):
/// - arity error (`args.len() != 2`)
/// - `args[0]` not a `MultiCaseResult`, or `args[1]` not a `Value::Map`
/// - non-String weight key / non-numeric or non-finite weight value
/// - case value not a Map or StructureInstance / missing `displacement`|`stress` / non-Sampled field
pub fn diagnose(name: &str, args: &[Value]) -> Option<Diagnostic> {
    // Only `linear_combine` produces these multi-load-case diagnostics.
    if name != "linear_combine" {
        return None;
    }
    if args.len() != 2 {
        return None; // arity error handled elsewhere
    }
    // args[0] must be a MultiCaseResult; args[1] must be a Map. Either shape
    // mismatch is left to silent-Undef (no task-specified message).
    let cases_map = extract_cases_map(&args[0])?;
    let weights_map = match &args[1] {
        Value::Map(m) => m,
        _ => return None,
    };
    if weights_map.is_empty() {
        return Some(
            Diagnostic::error(
                "linear_combine: weights map is empty. Specify at least one weighted base case.",
            )
            .with_code(DiagnosticCode::MultiLoadEmptyWeights),
        );
    }

    // Phase 1 — single pass over weights in BTreeMap key order, mirroring
    // linear_combine's first validation loop (fea.rs:140-173). The FIRST entry
    // to fail ANY of these checks is exactly where linear_combine bails, so the
    // diagnosed (or undiagnosed) cause matches the real Undef cause:
    //   - non-String key                     → undiagnosed (None)
    //   - non-numeric/non-finite wt          → undiagnosed (None)
    //   - unknown case name                  → MultiLoadUnknownCaseInWeights
    //   - case value not Map/StructureInstance → undiagnosed (None)
    // The is_case_container check lives in THIS pass — not a later loop — so a
    // non-container case value at an earlier entry is never misattributed to a
    // later unknown-case entry. Collect (name, case_val) pairs for phase 2,
    // retaining the case NAMES linear_combine discards.
    let mut cases: Vec<(&str, &Value)> = Vec::with_capacity(weights_map.len());
    for (name_val, weight_val) in weights_map {
        let case_name = match name_val {
            Value::String(s) => s,
            _ => return None, // non-String key: linear_combine Undefs, undiagnosed
        };
        // Weight must be Real/Int/dimensionless-Scalar AND finite (mirrors the
        // weight parse + is_finite guard in linear_combine).
        let weight_ok = match weight_val {
            Value::Real(r) => r.is_finite(),
            Value::Int(_) => true,
            // Per Invariant V a dimensionless quantity arrives as Value::Real;
            // any Value::Scalar reaching here is dimensioned and is rejected.
            _ => false,
        };
        if !weight_ok {
            return None; // non-numeric / non-finite weight: undiagnosed
        }
        let case_val = match cases_map.get(&Value::String(case_name.clone())) {
            Some(v) => v,
            None => {
                let mut available: Vec<&str> = cases_map
                    .keys()
                    .filter_map(|k| match k {
                        Value::String(s) => Some(s.as_str()),
                        _ => None,
                    })
                    .collect();
                available.sort_unstable();
                let list = available.join(", ");
                return Some(
                    Diagnostic::error(format!(
                        "linear_combine: weights map references unknown case '{case_name}'. Available cases: [{list}]. Did you misspell the case name?"
                    ))
                    .with_code(DiagnosticCode::MultiLoadUnknownCaseInWeights),
                );
            }
        };
        // Case value must be a Map or StructureInstance (ElasticResult). linear_combine
        // bails here at the first offending entry, BEFORE examining later entries,
        // so return None now rather than deferring this check to phase 2 — that
        // deferral is what would otherwise misattribute the failure to a later
        // unknown-case entry.
        if !is_case_container(case_val) {
            return None; // non-Map/non-SI case value: linear_combine Undefs, undiagnosed
        }
        cases.push((case_name.as_str(), case_val));
    }

    // Phase 2 — incompatible-mesh check, mirroring linear_combine's reference
    // resolution (fea.rs:180-196) + per-case loop (fea.rs:209-250). Resolve the
    // first weighted case as the reference, then walk the rest IN ORDER,
    // resolving each case's displacement+stress and immediately comparing its
    // metadata against the reference — bailing at the first case that fails,
    // exactly as linear_combine does. Resolving lazily per case (rather than all
    // up front) ensures a malformed LATER case can't mask an incompatible-mesh
    // failure at an EARLIER case. On the first failure report the reference
    // (name1) and mismatching (name2) names. A case whose displacement|stress
    // field is missing/non-Sampled stays undiagnosed (None) — linear_combine
    // Undefs it with no task-specified message.
    if let Some((&(ref_name, ref_val), rest)) = cases.split_first() {
        let ((ref_dom_d, ref_cod_d, ref_sf_d), (ref_dom_s, ref_cod_s, ref_sf_s)) =
            resolve_case_fields(ref_val)?;
        for &(name, case_val) in rest {
            let ((dom_d, cod_d, sf_d), (dom_s, cod_s, sf_s)) = resolve_case_fields(case_val)?;
            let disp_ok = metadata_matches(ref_sf_d, sf_d, ref_dom_d, ref_cod_d, dom_d, cod_d);
            let stress_ok = metadata_matches(ref_sf_s, sf_s, ref_dom_s, ref_cod_s, dom_s, cod_s);
            if !disp_ok || !stress_ok {
                return Some(
                    Diagnostic::error(format!(
                        "linear_combine: cases '{ref_name}' and '{name}' use incompatible meshes (different mesh_size or element_order in their ElasticOptions). Superposition requires matching mesh / element-order layouts. Re-solve with consistent options or compute envelopes instead."
                    ))
                    .with_code(DiagnosticCode::MultiLoadIncompatibleMeshes),
                );
            }
        }
    }
    None
}

// ── Buckling multi-case helpers ───────────────────────────────────────────────
//
// `worst_buckling_case` and `envelope_critical_load` operate on
// `MultiCaseBucklingResult` values (Value::Map{"cases"->Map<String,BucklingResult>}).
// They mirror the pattern of `case_names`/`result_for` for `MultiCaseResult`:
// - both are name-dispatched in `eval_fea` (no .ri decl, no lib.rs interceptor)
// - both use `extract_cases_map` to crack the outer Map
// - both follow silent-Undef discipline (all shape failures → Value::Undef)
//
// PRD reference: docs/prds/v0_5/buckling-eigensolver.md §7 + §13 task η.

/// Extract `modes[0].eigenvalue` from a `BucklingResult` StructureInstance.
///
/// Returns `Some(f64)` when the value is present and finite, `None` on any
/// shape failure:
///   - `case_val` is not a `Value::StructureInstance`
///   - `fields["modes"]` is absent or not a `Value::List`
///   - modes list is empty
///   - `modes[0]` is not a `Value::StructureInstance`
///   - `modes[0].fields["eigenvalue"]` is absent or not `Value::Real`
///
/// Called by both `worst_buckling_case` and `envelope_critical_load` so the
/// eigenvalue-extraction logic lives in exactly one place.
fn extract_first_mode_eigenvalue(case_val: &Value) -> Option<f64> {
    let data = match case_val {
        Value::StructureInstance(d) => d,
        _ => return None,
    };
    let modes = match data.fields.get(&"modes".to_string()) {
        Some(Value::List(v)) => v,
        _ => return None,
    };
    let first_mode = modes.first()?;
    let mode_data = match first_mode {
        Value::StructureInstance(d) => d,
        _ => return None,
    };
    match mode_data.fields.get(&"eigenvalue".to_string()) {
        Some(Value::Real(v)) => Some(*v),
        _ => None,
    }
}

/// Return the name of the `BucklingResult` case with the smallest first-mode
/// eigenvalue (`modes[0].eigenvalue`) from a `MultiCaseBucklingResult`.
///
/// Smaller λ = smaller load multiplier = closer to buckling = worst case.
/// A common positive reference load does not change the argmin, so no
/// reference_load argument is needed (unlike `envelope_critical_load`).
///
/// # Input shape
///
/// `args == [Value::Map { "cases" -> Value::Map<Value::String, BucklingResult> }]`
///
/// # Output
///
/// `Value::String(name)` of the min-λ case, or `Value::Undef` on any
/// shape failure or when no case yields a finite eigenvalue.
///
/// Tie-break: BTreeMap lexicographic iteration + strict `<` first-occurrence-wins
/// (same discipline as `case_names` / `result_for` / `envelope_reduce`).
///
/// # Failure modes (silent-Undef discipline)
///
///   - arity != 1
///   - `args[0]` is not `Value::Map` or has no `"cases"` key
///   - no case yields a finite `modes[0].eigenvalue`
fn worst_buckling_case(args: &[Value]) -> Value {
    if args.len() != 1 {
        return Value::Undef;
    }
    let cases = match extract_cases_map(&args[0]) {
        Some(c) => c,
        None => return Value::Undef,
    };

    let mut best_name: Option<&str> = None;
    let mut best_lambda = f64::INFINITY;

    for (key, case_val) in cases {
        let name = match key {
            Value::String(s) => s.as_str(),
            _ => continue, // non-String key — skip silently
        };
        let lambda = match extract_first_mode_eigenvalue(case_val) {
            Some(v) if v.is_finite() => v,
            _ => continue, // shape failure or non-finite eigenvalue — skip
        };
        // Strict `<`: first finite case that achieves the minimum wins.
        // BTreeMap iterates in lexicographic key order, giving deterministic
        // lex-first tie-break for free (mirrors case_names / worst_case).
        if lambda.total_cmp(&best_lambda).is_lt() {
            best_lambda = lambda;
            best_name = Some(name);
        }
    }

    best_name
        .map(|s| Value::String(s.to_string()))
        .unwrap_or(Value::Undef)
}

/// Return the minimum critical load across all cases in a
/// `MultiCaseBucklingResult`.
///
/// Computes `min(modes[0].eigenvalue) × reference_load` and returns it as a
/// `Value::Scalar` with the same dimension as `reference_load`.
///
/// # Input shape
///
/// `args == [mcbr: Value::Map { "cases" -> ... },
///           reference_load: Value::Scalar { si_value, dimension }]`
///
/// # Design deviation from PRD §7
///
/// PRD §7 declared `envelope_critical_load(mcbr) -> Force` (single arg).
/// This deviates by adding an explicit `reference_load: Force` parameter,
/// mirroring task ε's DD-1 for `critical_load(result, reference_load)`.
/// BucklingResult is frozen to 4 fields and stores no applied-load magnitude;
/// the kernel returns only a dimensionless multiplier λ = P_cr / F_applied,
/// so the reference load must be supplied explicitly to recover a Force result.
/// The "match per-case singletons" observable requires the same reference_load
/// used by per-case `critical_load(result_for(mcbr, name), ref)` calls.
///
/// # Failure modes (silent-Undef discipline)
///
///   - arity != 2
///   - `args[0]` is not `Value::Map` or has no `"cases"` key
///   - `args[1]` is not `Value::Scalar`
///   - no case yields a finite `modes[0].eigenvalue`
fn envelope_critical_load(args: &[Value]) -> Value {
    if args.len() != 2 {
        return Value::Undef;
    }
    let (ref_si, ref_dim) = match &args[1] {
        Value::Scalar {
            si_value,
            dimension,
        } => (*si_value, *dimension),
        _ => return Value::Undef,
    };
    let cases = match extract_cases_map(&args[0]) {
        Some(c) => c,
        None => return Value::Undef,
    };

    let mut min_lambda: Option<f64> = None;

    for case_val in cases.values() {
        let lambda = match extract_first_mode_eigenvalue(case_val) {
            Some(v) if v.is_finite() => v,
            _ => continue,
        };
        min_lambda = Some(match min_lambda {
            None => lambda,
            Some(prev) => {
                if lambda.total_cmp(&prev).is_lt() {
                    lambda
                } else {
                    prev
                }
            }
        });
    }

    match min_lambda {
        Some(lambda) => Value::Scalar {
            si_value: lambda * ref_si,
            dimension: ref_dim,
        },
        None => Value::Undef,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::test_support::*;

    use std::collections::BTreeMap;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use reify_test_support::multi_case_result_value;
    use reify_core::{DimensionVector, Type};
    use reify_ir::{
        FieldSourceKind, InterpolationKind, PersistentMap, SampledField, SampledGridKind,
        StructureInstanceData, StructureTypeId, Value,
    };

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

    // ── linear_combine dispatcher signal ────────────────────────────────────

    #[test]
    fn linear_combine_dispatcher_returns_some() {
        // `linear_combine` must be a recognised FEA function name — `eval_fea`
        // must return `Some(_)`, not `None`. The actual value may be Undef
        // (wrong arity), but `None` would mean the arm is missing.
        assert!(eval_fea("linear_combine", &[]).is_some());
    }

    #[test]
    fn linear_combine_zero_args_returns_undef() {
        // arity must be exactly 2 (base_results, weights).
        assert!(eval_fea("linear_combine", &[]).unwrap().is_undef());
    }

    #[test]
    fn linear_combine_three_args_returns_undef() {
        // arity must be exactly 2 — three args rejects.
        let a = Value::Int(1);
        let b = Value::Int(2);
        let c = Value::Int(3);
        assert!(eval_fea("linear_combine", &[a, b, c]).unwrap().is_undef());
    }

    // ── linear_combine base/weights argument-shape rejection ────────────────

    #[test]
    fn linear_combine_non_map_base_returns_undef() {
        // args[0] must be a Map — an Int rejects immediately.
        let weights = Value::Map(BTreeMap::new());
        assert!(
            eval_fea("linear_combine", &[Value::Int(42), weights])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_base_without_cases_field_returns_undef() {
        // A Map without a "cases" key is not a valid MultiCaseResult struct.
        let mut m = BTreeMap::new();
        m.insert(Value::String("other_field".to_string()), Value::Int(1));
        let base = Value::Map(m);
        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::String("A".to_string()), Value::Real(1.0));
        let weights = Value::Map(weights_map);
        assert!(
            eval_fea("linear_combine", &[base, weights])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_base_cases_field_non_map_returns_undef() {
        // "cases" key present but value is not a Map.
        let mut m = BTreeMap::new();
        m.insert(Value::String("cases".to_string()), Value::Int(99));
        let base = Value::Map(m);
        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::String("A".to_string()), Value::Real(1.0));
        let weights = Value::Map(weights_map);
        assert!(
            eval_fea("linear_combine", &[base, weights])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_non_map_weights_returns_undef() {
        // args[1] must be a Map — a Real rejects immediately.
        let mcr = multi_case_result_value(&[]);
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Real(1.0)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_empty_weights_returns_undef() {
        // weights map must be non-empty.
        let mcr = multi_case_result_value(&[("A", make_fixture_elastic_result(0))]);
        let empty_weights = Value::Map(BTreeMap::new());
        assert!(
            eval_fea("linear_combine", &[mcr, empty_weights])
                .unwrap()
                .is_undef()
        );
    }

    // ── linear_combine weights iteration validation ──────────────────────────

    #[test]
    fn linear_combine_non_string_weight_key_returns_undef() {
        // Weight keys must be Value::String — Int key rejects.
        let mcr = multi_case_result_value(&[("A", make_fixture_elastic_result(0))]);
        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::Int(7), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(weights_map)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_non_numeric_weight_value_returns_undef() {
        // Weight values must be numeric (as_f64() returns Some) — String rejects.
        let mcr = multi_case_result_value(&[("A", make_fixture_elastic_result(0))]);
        let mut weights_map = BTreeMap::new();
        weights_map.insert(
            Value::String("A".to_string()),
            Value::String("oops".to_string()),
        );
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(weights_map)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_unknown_case_name_returns_undef() {
        // Weight references a case name absent from base_results.cases.
        let mcr = multi_case_result_value(&[("A", make_fixture_elastic_result(0))]);
        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::String("missing".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(weights_map)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_case_value_not_a_map_returns_undef() {
        // base_results.cases["A"] is Value::Int(123) — not a Map.
        let mcr = multi_case_result_value(&[("A", Value::Int(123))]);
        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::String("A".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(weights_map)])
                .unwrap()
                .is_undef()
        );
    }

    // ── linear_combine test helpers ─────────────────────────────────────────

    /// Build a fixture `ElasticResult`-shaped Map carrying a non-Undef Sampled
    /// `frame` field in addition to displacement and stress. Used by the
    /// `linear_combine` frame-derivation test (step-5/step-6): the combined
    /// result must inherit the reference case's `frame`, not always emit Undef.
    fn make_fixture_elastic_result_with_frame(
        displacement: Value,
        stress: Value,
        frame: Value,
    ) -> Value {
        let mut m = BTreeMap::new();
        m.insert(Value::String("displacement".to_string()), displacement);
        m.insert(Value::String("stress".to_string()), stress);
        m.insert(Value::String("frame".to_string()), frame);
        m.insert(Value::String("max_von_mises".to_string()), Value::Real(0.0));
        m.insert(Value::String("converged".to_string()), Value::Bool(true));
        m.insert(Value::String("iterations".to_string()), Value::Int(0));
        Value::Map(m)
    }

    // ── to_global tests (step-3 / step-4) ───────────────────────────────────
    //
    // `to_global(stress, frame)` rotates a Sampled stress Field (stride-9 3x3
    // tensor, local frame) by a Sampled frame Field (stride-9 3x3 local->global
    // rotation) per grid point: sigma_global = F*sigma*F^T. Output is a Sampled
    // stress Field carrying the stress field's grid metadata, name "to_global".

    /// Build a Sampled 3x3-matrix Field with the given per-grid matrices and a
    /// `Matrix<3,3,quantity>` codomain (stride-9 row-major buffer).
    fn make_matrix3x3_field(name: &str, grid: &[f64], mats: Vec<[f64; 9]>, quantity: Type) -> Value {
        let codomain = Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(quantity),
        };
        wrap_sampled_field(
            make_sampled_tensor_3x3_1d(name, grid.to_vec(), mats),
            Type::dimensionless_scalar(),
            codomain,
        )
    }

    fn pressure_ty() -> Type {
        Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        }
    }

    const IDENTITY_3X3: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    // +90deg about z, local->global, row-major: [[0,-1,0],[1,0,0],[0,0,1]].
    const Z90_3X3: [f64; 9] = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

    /// Identity-frame to_global is a per-grid no-op: output stress == input.
    ///
    /// RED before step-4: `to_global` is not dispatched in `eval_fea`, so
    /// `eval_fea("to_global", ..)` returns `None` and `.unwrap()` panics.
    #[test]
    fn to_global_identity_frame_is_noop() {
        let grid = vec![0.0, 1.0];
        let s0 = [1.0, 4.0, 5.0, 4.0, 2.0, 6.0, 5.0, 6.0, 3.0];
        let s1 = [10.0, 0.0, 0.0, 0.0, 20.0, 0.0, 0.0, 0.0, 30.0];
        let stress = make_matrix3x3_field("stress", &grid, vec![s0, s1], pressure_ty());
        let frame = make_matrix3x3_field(
            "frame",
            &grid,
            vec![IDENTITY_3X3, IDENTITY_3X3],
            Type::dimensionless_scalar(),
        );
        let result = eval_fea("to_global", &[stress, frame]).unwrap();
        let out = extract_sampled(&result);
        let mut expected = Vec::new();
        expected.extend_from_slice(&s0);
        expected.extend_from_slice(&s1);
        assert!(
            approx_eq_slice(&out.data, &expected, 1e-12),
            "identity-frame to_global must be a no-op, got {:?}",
            out.data
        );
        assert_eq!(out.name, "to_global");
    }

    /// A +90deg-about-z frame rotates a known per-grid stress field to the
    /// hand-computed global tensors, and the output is a Sampled Field carrying
    /// the stress field's grid metadata, domain/codomain, and name "to_global".
    ///
    /// RED before step-4 (see `to_global_identity_frame_is_noop`).
    #[test]
    fn to_global_z90_frame_matches_hand_computed_and_preserves_metadata() {
        let grid = vec![0.0, 1.0];
        let s0 = [1.0, 4.0, 5.0, 4.0, 2.0, 6.0, 5.0, 6.0, 3.0];
        let s1 = [10.0, 0.0, 0.0, 0.0, 20.0, 0.0, 0.0, 0.0, 30.0];
        let stress = make_matrix3x3_field("stress", &grid, vec![s0, s1], pressure_ty());
        let frame = make_matrix3x3_field(
            "frame",
            &grid,
            vec![Z90_3X3, Z90_3X3],
            Type::dimensionless_scalar(),
        );

        // Capture reference grid metadata + domain/codomain from the stress field.
        let (ref_dom, ref_cod, ref_sf) = as_sampled_field(&stress).unwrap();
        let ref_axis = ref_sf.axis_grids.clone();
        let ref_bounds_min = ref_sf.bounds_min.clone();
        let ref_bounds_max = ref_sf.bounds_max.clone();
        let ref_spacing = ref_sf.spacing.clone();
        let ref_kind = ref_sf.kind;
        let ref_dom_c = ref_dom.clone();
        let ref_cod_c = ref_cod.clone();

        let result = eval_fea("to_global", &[stress, frame]).unwrap();

        // Hand-computed: point0 = z90 of s0; point1 = z90 of diag swaps xx<->yy.
        let e0 = [2.0, -4.0, -6.0, -4.0, 1.0, 5.0, -6.0, 5.0, 3.0];
        let e1 = [20.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 30.0];
        let mut expected = Vec::new();
        expected.extend_from_slice(&e0);
        expected.extend_from_slice(&e1);
        let out = extract_sampled(&result);
        assert!(
            approx_eq_slice(&out.data, &expected, 1e-12),
            "z90 to_global mismatch: {:?}",
            out.data
        );
        assert_eq!(out.axis_grids, ref_axis, "axis_grids must be preserved");
        assert_eq!(out.bounds_min, ref_bounds_min, "bounds_min must be preserved");
        assert_eq!(out.bounds_max, ref_bounds_max, "bounds_max must be preserved");
        assert_eq!(out.spacing, ref_spacing, "spacing must be preserved");
        assert_eq!(out.kind, ref_kind, "grid kind must be preserved");
        assert_eq!(out.name, "to_global");
        match &result {
            Value::Field {
                domain_type,
                codomain_type,
                source,
                ..
            } => {
                assert_eq!(domain_type, &ref_dom_c, "domain_type must be preserved");
                assert_eq!(codomain_type, &ref_cod_c, "codomain_type must be preserved");
                assert!(matches!(source, FieldSourceKind::Sampled));
            }
            other => panic!("expected Sampled Value::Field, got {:?}", other),
        }
    }

    /// All shape-failure modes collapse to `Value::Undef` (silent-Undef).
    ///
    /// RED before step-4 (see `to_global_identity_frame_is_noop`).
    #[test]
    fn to_global_negative_paths_return_undef() {
        let grid = vec![0.0, 1.0];
        let s0 = [1.0, 4.0, 5.0, 4.0, 2.0, 6.0, 5.0, 6.0, 3.0];
        let valid_stress = make_matrix3x3_field("stress", &grid, vec![s0, s0], pressure_ty());
        let valid_frame = make_matrix3x3_field(
            "frame",
            &grid,
            vec![IDENTITY_3X3, IDENTITY_3X3],
            Type::dimensionless_scalar(),
        );

        // arity != 2 (one arg, three args).
        assert!(
            eval_fea("to_global", std::slice::from_ref(&valid_stress))
                .unwrap()
                .is_undef()
        );
        assert!(
            eval_fea(
                "to_global",
                &[valid_stress.clone(), valid_frame.clone(), Value::Real(1.0)]
            )
            .unwrap()
            .is_undef()
        );
        // non-Sampled stress arg.
        assert!(
            eval_fea("to_global", &[Value::Real(1.0), valid_frame.clone()])
                .unwrap()
                .is_undef()
        );
        // non-Sampled frame arg.
        assert!(
            eval_fea("to_global", &[valid_stress.clone(), Value::Real(1.0)])
                .unwrap()
                .is_undef()
        );
        // stress codomain not 3x3 (a Vector3 displacement field).
        assert!(
            eval_fea(
                "to_global",
                &[make_valid_displacement_field_v3(&grid), valid_frame.clone()]
            )
            .unwrap()
            .is_undef()
        );
        // frame codomain not 3x3 (a Vector3 field).
        assert!(
            eval_fea(
                "to_global",
                &[valid_stress.clone(), make_valid_displacement_field_v3(&grid)]
            )
            .unwrap()
            .is_undef()
        );
        // stride violation: a 3×3 codomain but a data buffer length that is not
        // grid_count*9 — pins the defensive stride guard in `to_global`
        // (`data.len() != grid * 9`). `make_matrix3x3_field` always emits a
        // correct stride, so build the malformed field directly via the
        // length-agnostic `make_sampled_1d` (grid has 2 points → valid len 18;
        // supply 17 = 2*9 - 1). The field still passes `as_sampled_field`, the
        // 3×3-codomain gate, and grid-count equality, so it reaches line 486.
        let matrix3x3_cod = Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(pressure_ty()),
        };
        let short_stress = wrap_sampled_field(
            make_sampled_1d("stress", grid.clone(), vec![0.0_f64; grid.len() * 9 - 1]),
            Type::dimensionless_scalar(),
            matrix3x3_cod.clone(),
        );
        assert!(
            eval_fea("to_global", &[short_stress, valid_frame.clone()])
                .unwrap()
                .is_undef(),
            "stress stride violation (data.len != grid*9) must be Undef"
        );
        // Pin the right-hand operand of the same `||` guard: valid stress, but a
        // frame field whose data buffer length is not grid_count*9.
        let short_frame = wrap_sampled_field(
            make_sampled_1d("frame", grid.clone(), vec![0.0_f64; grid.len() * 9 - 1]),
            Type::dimensionless_scalar(),
            matrix3x3_cod,
        );
        assert!(
            eval_fea("to_global", &[valid_stress.clone(), short_frame])
                .unwrap()
                .is_undef(),
            "frame stride violation (data.len != grid*9) must be Undef"
        );

        // stress/frame grid-count mismatch (2 vs 3 grid points).
        let grid3 = vec![0.0, 1.0, 2.0];
        let frame3 = make_matrix3x3_field(
            "frame",
            &grid3,
            vec![IDENTITY_3X3, IDENTITY_3X3, IDENTITY_3X3],
            Type::dimensionless_scalar(),
        );
        assert!(
            eval_fea("to_global", &[valid_stress, frame3])
                .unwrap()
                .is_undef()
        );
    }

    /// Robustness guard (review amendment): two Sampled 3×3 fields with EQUAL
    /// grid-point counts but genuinely different grids (here, different axis
    /// coordinates) are grid-incoherent and must collapse to Undef rather than
    /// being silently index-paired. Pins the full-signature `same_grid` guard
    /// (kind + bounds + spacing + axis-grid coordinates), which a bare
    /// point-count comparison would have passed.
    #[test]
    fn to_global_mismatched_grid_same_count_returns_undef() {
        // Both fields carry 2 grid points and valid stride-9 buffers, so the
        // stride guard and any point-count check pass; only the full
        // grid-signature compare distinguishes them: stress on axis [0,1],
        // frame on axis [0,2] (same count, different coordinates → different
        // bounds_max/spacing/axis_grids).
        let s = [1.0, 4.0, 5.0, 4.0, 2.0, 6.0, 5.0, 6.0, 3.0];
        let stress = make_matrix3x3_field("stress", &[0.0, 1.0], vec![s, s], pressure_ty());
        let frame = make_matrix3x3_field(
            "frame",
            &[0.0, 2.0],
            vec![IDENTITY_3X3, IDENTITY_3X3],
            Type::dimensionless_scalar(),
        );
        assert!(
            eval_fea("to_global", &[stress, frame]).unwrap().is_undef(),
            "grid-incoherent stress/frame (equal point count, different axis \
             coordinates) must collapse to Undef"
        );
    }

    // ── linear_combine happy path ────────────────────────────────────────────

    #[test]
    fn linear_combine_single_case_weight_two_doubles_displacement_and_stress() {
        // Single-case MultiCaseResult where case "A" has Sampled 1-D Real-codomain
        // fields. Calling linear_combine with weight=2.0 should double all data.
        let axis = vec![0.0, 1.0, 2.0];

        let disp_sf = make_sampled_1d("disp", axis.clone(), vec![1.0, 2.0, 3.0]);
        let disp_field = wrap_sampled_field(disp_sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());

        let stress_sf = make_sampled_1d("stress", axis.clone(), vec![10.0, 20.0, 30.0]);
        let stress_field = wrap_sampled_field(stress_sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());

        let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
        let mcr = multi_case_result_value(&[("A", case_a)]);

        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::String("A".to_string()), Value::Real(2.0));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();

        // Result must be a Map (struct instance), not Undef.
        assert!(
            !result.is_undef(),
            "linear_combine should return a Map, not Undef"
        );
        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };

        // Check displacement field: data should be [2.0, 4.0, 6.0].
        let disp = result_map
            .get(&Value::String("displacement".to_string()))
            .expect("result must have 'displacement' key");
        let disp_sf = extract_sampled(disp);
        assert_eq!(
            disp_sf.data,
            vec![2.0, 4.0, 6.0],
            "displacement data should be 2x input"
        );

        // Check stress field: data should be [20.0, 40.0, 60.0].
        let stress = result_map
            .get(&Value::String("stress".to_string()))
            .expect("result must have 'stress' key");
        let stress_sf = extract_sampled(stress);
        assert_eq!(
            stress_sf.data,
            vec![20.0, 40.0, 60.0],
            "stress data should be 2x input"
        );

        // frame must be Undef (tet-elastic convention).
        let frame = result_map
            .get(&Value::String("frame".to_string()))
            .expect("result must have 'frame' key");
        assert!(frame.is_undef(), "frame must be Value::Undef");

        // max_von_mises = max(|[20,40,60]|) = 60.0.
        let mvm = result_map
            .get(&Value::String("max_von_mises".to_string()))
            .expect("result must have 'max_von_mises' key");
        assert_eq!(*mvm, Value::Real(60.0), "max_von_mises should be 60.0");

        // converged = true.
        let converged = result_map
            .get(&Value::String("converged".to_string()))
            .expect("result must have 'converged' key");
        assert_eq!(*converged, Value::Bool(true));

        // iterations = Undef (synthesised, not solved — distinguishes from solver-converged-on-iter-0).
        let iterations = result_map
            .get(&Value::String("iterations".to_string()))
            .expect("result must have 'iterations' key");
        assert_eq!(*iterations, Value::Undef);
    }

    /// `linear_combine` inherits the reference (BTreeMap-lex-first weighted)
    /// case's `frame` field rather than emitting `Value::Undef`, when the cases
    /// carry a frame. The reference case is the lex-first weight key ("D" < "L"),
    /// so the output frame must bit-equal case "D"'s frame (identity), NOT case
    /// "L"'s (z90) — proving it is the *reference* case's frame, not just *a*
    /// frame. A frame is a geometric per-element local->global rotation of the
    /// SHARED mesh (grid-equality already enforced on displacement/stress), so
    /// inheriting one case's frame is well-defined; summing rotations is not.
    ///
    /// RED before step-6: `linear_combine` hard-codes `frame: Value::Undef`
    /// (fea.rs:364), so the non-Undef assertion fails. The frame-less companion
    /// (`frame == Undef`) is covered by
    /// `linear_combine_single_case_weight_two_doubles_displacement_and_stress`.
    #[test]
    fn linear_combine_inherits_reference_case_frame() {
        let axis = vec![0.0, 1.0];
        let grid = vec![0.0, 1.0];

        // Shared-grid displacement + stress so metadata_matches passes across
        // both cases. The frame field is NOT metadata-validated, so the two
        // cases may legitimately carry distinct frame Values.
        let make_disp = || {
            wrap_sampled_field(
                make_sampled_1d("disp", axis.clone(), vec![1.0, 2.0]),
                Type::dimensionless_scalar(),
                Type::dimensionless_scalar(),
            )
        };
        let make_stress = || {
            wrap_sampled_field(
                make_sampled_1d("stress", axis.clone(), vec![10.0, 20.0]),
                Type::dimensionless_scalar(),
                Type::dimensionless_scalar(),
            )
        };

        // Distinct frames per case: D = identity, L = z90.
        let frame_d = make_matrix3x3_field(
            "frame_d",
            &grid,
            vec![IDENTITY_3X3, IDENTITY_3X3],
            Type::dimensionless_scalar(),
        );
        let frame_l = make_matrix3x3_field(
            "frame_l",
            &grid,
            vec![Z90_3X3, Z90_3X3],
            Type::dimensionless_scalar(),
        );

        let case_d =
            make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_d.clone());
        let case_l =
            make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_l.clone());
        let mcr = multi_case_result_value(&[("D", case_d), ("L", case_l)]);

        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::String("D".to_string()), Value::Real(1.0));
        weights_map.insert(Value::String("L".to_string()), Value::Real(1.0));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();
        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };

        let frame = result_map
            .get(&Value::String("frame".to_string()))
            .expect("result must have 'frame' key");
        assert!(
            !frame.is_undef(),
            "frame must be inherited (non-Undef) when the cases carry a frame"
        );
        assert_eq!(
            *frame, frame_d,
            "frame must bit-equal the reference (lex-first 'D') case's frame"
        );
        assert_ne!(
            *frame, frame_l,
            "frame must NOT be the non-reference 'L' case's frame"
        );
    }

    /// Robustness guard: when the reference (lex-first) case carries a frame
    /// whose grid-point count does NOT match its stress grid, the combined
    /// `frame` collapses to `Value::Undef` rather than inheriting a
    /// grid-inconsistent rotation (which would misbehave downstream in
    /// `to_global`). The independently-valid displacement/stress combination is
    /// unaffected.
    #[test]
    fn linear_combine_frame_grid_mismatch_collapses_to_undef() {
        let axis = vec![0.0, 1.0]; // displacement/stress grid: 2 points
        let frame_axis = vec![0.0, 1.0, 2.0]; // reference frame grid: 3 points (mismatch)

        let make_disp = || {
            wrap_sampled_field(
                make_sampled_1d("disp", axis.clone(), vec![1.0, 2.0]),
                Type::dimensionless_scalar(),
                Type::dimensionless_scalar(),
            )
        };
        let make_stress = || {
            wrap_sampled_field(
                make_sampled_1d("stress", axis.clone(), vec![10.0, 20.0]),
                Type::dimensionless_scalar(),
                Type::dimensionless_scalar(),
            )
        };

        // Reference ("D", lex-first) frame on a mismatched 3-point grid.
        let frame_bad = make_matrix3x3_field(
            "frame_bad",
            &frame_axis,
            vec![IDENTITY_3X3, IDENTITY_3X3, IDENTITY_3X3],
            Type::dimensionless_scalar(),
        );
        // Companion case frame on the correct 2-point grid (not the reference).
        let frame_ok = make_matrix3x3_field(
            "frame_ok",
            &axis,
            vec![IDENTITY_3X3, IDENTITY_3X3],
            Type::dimensionless_scalar(),
        );

        let case_d =
            make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_bad);
        let case_l = make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_ok);
        let mcr = multi_case_result_value(&[("D", case_d), ("L", case_l)]);

        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::String("D".to_string()), Value::Real(1.0));
        weights_map.insert(Value::String("L".to_string()), Value::Real(1.0));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();
        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };

        // Displacement/stress still combine — the frame guard does not poison
        // the independently-valid superposition.
        assert!(
            result_map.contains_key(&Value::String("displacement".to_string())),
            "displacement must still be combined despite the frame grid mismatch"
        );
        assert!(
            result_map.contains_key(&Value::String("stress".to_string())),
            "stress must still be combined despite the frame grid mismatch"
        );

        // The grid-inconsistent reference frame collapses to Undef.
        let frame = result_map
            .get(&Value::String("frame".to_string()))
            .expect("result must have 'frame' key");
        assert!(
            frame.is_undef(),
            "frame must collapse to Undef when the reference frame grid-point count \
             mismatches the stress grid"
        );
    }

    /// Robustness guard (review amendment): when the reference (lex-first) case's
    /// frame is a Sampled field whose grid-point count matches the stress grid but
    /// whose codomain is NOT a 3×3 matrix (here, a stride-1 scalar field), the
    /// combined `frame` collapses to Undef rather than inheriting a
    /// structurally-invalid rotation field. Pins the codomain (and own-stride)
    /// half of the frame guard, mirroring to_global's 3×3-codomain contract — the
    /// grid-count check alone would have inherited this malformed frame verbatim.
    #[test]
    fn linear_combine_frame_wrong_codomain_collapses_to_undef() {
        let axis = vec![0.0, 1.0]; // shared 2-point grid for disp / stress / frame

        let make_disp = || {
            wrap_sampled_field(
                make_sampled_1d("disp", axis.clone(), vec![1.0, 2.0]),
                Type::dimensionless_scalar(),
                Type::dimensionless_scalar(),
            )
        };
        let make_stress = || {
            wrap_sampled_field(
                make_sampled_1d("stress", axis.clone(), vec![10.0, 20.0]),
                Type::dimensionless_scalar(),
                Type::dimensionless_scalar(),
            )
        };

        // Reference ("D", lex-first) frame: a stride-1 SCALAR field on the
        // matching 2-point grid. Grid-point count matches the stress grid, but the
        // codomain is not 3×3 — so it must NOT be inherited.
        let frame_scalar = wrap_sampled_field(
            make_sampled_1d("frame_scalar", axis.clone(), vec![1.0, 1.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        // Companion case ("L") frame is a valid 3×3 (not the reference).
        let frame_ok = make_matrix3x3_field(
            "frame_ok",
            &axis,
            vec![IDENTITY_3X3, IDENTITY_3X3],
            Type::dimensionless_scalar(),
        );

        let case_d =
            make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_scalar);
        let case_l = make_fixture_elastic_result_with_frame(make_disp(), make_stress(), frame_ok);
        let mcr = multi_case_result_value(&[("D", case_d), ("L", case_l)]);

        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::String("D".to_string()), Value::Real(1.0));
        weights_map.insert(Value::String("L".to_string()), Value::Real(1.0));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();
        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };

        // Displacement/stress still combine — the frame guard does not poison the
        // independently-valid superposition.
        assert!(
            result_map.contains_key(&Value::String("displacement".to_string())),
            "displacement must still be combined despite the non-3×3 frame"
        );

        let frame = result_map
            .get(&Value::String("frame".to_string()))
            .expect("result must have 'frame' key");
        assert!(
            frame.is_undef(),
            "frame must collapse to Undef when the reference frame codomain is not 3×3"
        );
    }

    // ── linear_combine multi-case LRFD happy path ───────────────────────────

    /// Shared body for the Map-shape and SI-shape LRFD weighted-sum tests.
    /// `make_er(displacement, stress)` builds one per-case ElasticResult;
    /// calling it twice with different builders verifies both shapes produce
    /// identical numerical output.
    fn run_linear_combine_lrfd_body(make_er: impl Fn(Value, Value) -> Value) {
        // Two cases "D" and "L" with the LRFD combination 1.4D + 1.7L.
        // Expected combined disp: [1.4*1+1.7*10, 1.4*2+1.7*20] = [18.4, 36.8]
        // Expected combined stress: [1.4*100+1.7*1000, 1.4*200+1.7*2000] = [1840, 3680]
        let axis = vec![0.0, 1.0];

        let d_disp = wrap_sampled_field(
            make_sampled_1d("disp_d", axis.clone(), vec![1.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let d_stress = wrap_sampled_field(
            make_sampled_1d("stress_d", axis.clone(), vec![100.0, 200.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let l_disp = wrap_sampled_field(
            make_sampled_1d("disp_l", axis.clone(), vec![10.0, 20.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let l_stress = wrap_sampled_field(
            make_sampled_1d("stress_l", axis.clone(), vec![1000.0, 2000.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );

        let case_d = make_er(d_disp, d_stress);
        let case_l = make_er(l_disp, l_stress);
        let mcr = multi_case_result_value(&[("D", case_d), ("L", case_l)]);

        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::String("D".to_string()), Value::Real(1.4));
        weights_map.insert(Value::String("L".to_string()), Value::Real(1.7));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();
        assert!(!result.is_undef(), "linear_combine should return a Map");

        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };

        let disp = result_map
            .get(&Value::String("displacement".to_string()))
            .expect("result must have 'displacement' key");
        let disp_sf = extract_sampled(disp);
        assert!(
            approx_eq_slice(&disp_sf.data, &[18.4, 36.8], 1e-9),
            "displacement data mismatch: {:?}",
            disp_sf.data
        );

        let stress = result_map
            .get(&Value::String("stress".to_string()))
            .expect("result must have 'stress' key");
        let stress_sf = extract_sampled(stress);
        assert!(
            approx_eq_slice(&stress_sf.data, &[1840.0, 3680.0], 1e-9),
            "stress data mismatch: {:?}",
            stress_sf.data
        );

        let mvm = result_map
            .get(&Value::String("max_von_mises".to_string()))
            .expect("result must have 'max_von_mises' key");
        match mvm {
            Value::Real(v) => assert!((v - 3680.0).abs() <= 1e-9, "max_von_mises mismatch: {}", v),
            other => panic!("expected Value::Real for max_von_mises, got {:?}", other),
        }
    }

    #[test]
    fn linear_combine_lrfd_d_and_l_produces_correct_weighted_sum() {
        run_linear_combine_lrfd_body(make_fixture_elastic_result_with_fields);
    }

    // SI per-case ElasticResults (solve_load_cases real-solver shape) must
    // produce identical output to Map per-cases for the same LRFD fixture.
    #[test]
    fn linear_combine_structure_instance_per_case_superposes_not_undef() {
        run_linear_combine_lrfd_body(make_elastic_result_si_with_fields);
    }

    #[test]
    fn linear_combine_negative_weight_produces_signed_difference() {
        // Negative weights are valid (e.g. 1.4D - 0.7L LRFD code combination).
        // Pins IEEE-754 multiply-and-add behaviour for negative weight values.
        // A = [10.0, 20.0], B = [4.0, 8.0], weights {A: 1.4, B: -0.7}
        // expected = [1.4*10 - 0.7*4, 1.4*20 - 0.7*8] = [14.0-2.8, 28.0-5.6] = [11.2, 22.4]
        let axis = vec![0.0, 1.0];
        let a_disp = wrap_sampled_field(
            make_sampled_1d("da", axis.clone(), vec![10.0, 20.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let a_stress = wrap_sampled_field(
            make_sampled_1d("sa", axis.clone(), vec![100.0, 200.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_disp = wrap_sampled_field(
            make_sampled_1d("db", axis.clone(), vec![4.0, 8.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_stress = wrap_sampled_field(
            make_sampled_1d("sb", axis.clone(), vec![40.0, 80.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_fixture_elastic_result_with_fields(a_disp, a_stress);
        let case_b = make_fixture_elastic_result_with_fields(b_disp, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);

        let mut weights_map = BTreeMap::new();
        weights_map.insert(Value::String("A".to_string()), Value::Real(1.4));
        weights_map.insert(Value::String("B".to_string()), Value::Real(-0.7));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(weights_map)]).unwrap();
        assert!(!result.is_undef());
        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };
        let disp = result_map
            .get(&Value::String("displacement".to_string()))
            .expect("result must have 'displacement' key");
        let disp_sf = extract_sampled(disp);
        assert!(
            approx_eq_slice(&disp_sf.data, &[11.2, 22.4], 1e-9),
            "displacement data mismatch with negative weight: {:?}",
            disp_sf.data
        );
        // stress = [1.4*100 - 0.7*40, 1.4*200 - 0.7*80] = [140-28, 280-56] = [112, 224]
        let stress = result_map
            .get(&Value::String("stress".to_string()))
            .expect("result must have 'stress' key");
        let stress_sf = extract_sampled(stress);
        assert!(
            approx_eq_slice(&stress_sf.data, &[112.0, 224.0], 1e-9),
            "stress data mismatch with negative weight: {:?}",
            stress_sf.data
        );
        // max_von_mises = max(|[112, 224]|) = 224.0
        match result_map
            .get(&Value::String("max_von_mises".to_string()))
            .unwrap()
        {
            Value::Real(v) => assert!((v - 224.0).abs() <= 1e-9, "max_von_mises: {}", v),
            other => panic!("expected Real, got {:?}", other),
        }
    }

    // ── linear_combine mesh/codomain/source incompatibility rejection ────────

    #[test]
    fn linear_combine_displacement_grid_axis_lengths_mismatch_returns_undef() {
        // Case A displacement has 5 grid points, case B has 4 — mismatch → Undef.
        let a_disp = wrap_sampled_field(
            make_sampled_1d(
                "da",
                vec![0.0, 1.0, 2.0, 3.0, 4.0],
                vec![1.0, 2.0, 3.0, 4.0, 5.0],
            ),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let a_stress = wrap_sampled_field(
            make_sampled_1d(
                "sa",
                vec![0.0, 1.0, 2.0, 3.0, 4.0],
                vec![10.0, 20.0, 30.0, 40.0, 50.0],
            ),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_disp = wrap_sampled_field(
            make_sampled_1d("db", vec![0.0, 1.0, 2.0, 3.0], vec![1.0, 2.0, 3.0, 4.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_stress = wrap_sampled_field(
            make_sampled_1d("sb", vec![0.0, 1.0, 2.0, 3.0], vec![10.0, 20.0, 30.0, 40.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_fixture_elastic_result_with_fields(a_disp, a_stress);
        let case_b = make_fixture_elastic_result_with_fields(b_disp, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        wm.insert(Value::String("B".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_stress_grid_bounds_min_mismatch_returns_undef() {
        // Cases share displacement grids but stress grids differ in bounds_min.
        let axis_a = vec![0.0, 1.0, 2.0];
        let axis_b = vec![1.0, 2.0, 3.0]; // different bounds
        let shared = wrap_sampled_field(
            make_sampled_1d("d", axis_a.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let a_stress = wrap_sampled_field(
            make_sampled_1d("sa", axis_a.clone(), vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_stress = wrap_sampled_field(
            make_sampled_1d("sb", axis_b, vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_fixture_elastic_result_with_fields(shared.clone(), a_stress);
        let case_b = make_fixture_elastic_result_with_fields(shared, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        wm.insert(Value::String("B".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    /// Per-case stress fields on one grid whose payloads differ in length
    /// (stride 1 vs 2) cannot be superposed, so the combination is Undef.
    #[test]
    fn linear_combine_stress_same_grid_different_data_length_returns_undef() {
        let axis = vec![0.0, 1.0, 2.0];
        let shared_disp = wrap_sampled_field(
            make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let a_stress = wrap_sampled_field(
            make_sampled_1d("sa", axis.clone(), vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_stress = wrap_sampled_field(
            make_sampled_1d("sb", axis, vec![10.0, 11.0, 20.0, 21.0, 30.0, 31.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_fixture_elastic_result_with_fields(shared_disp.clone(), a_stress);
        let case_b = make_fixture_elastic_result_with_fields(shared_disp, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        wm.insert(Value::String("B".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_codomain_type_mismatch_returns_undef() {
        // Case A stress has Real codomain, case B has Pressure codomain.
        let axis = vec![0.0, 1.0, 2.0];
        let shared_disp = wrap_sampled_field(
            make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let a_stress = wrap_sampled_field(
            make_sampled_1d("sa", axis.clone(), vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_stress = wrap_sampled_field(
            make_sampled_1d("sb", axis.clone(), vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::Scalar {
                dimension: DimensionVector::PRESSURE,
            },
        );
        let case_a = make_fixture_elastic_result_with_fields(shared_disp.clone(), a_stress);
        let case_b = make_fixture_elastic_result_with_fields(shared_disp, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        wm.insert(Value::String("B".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_displacement_non_sampled_source_returns_undef() {
        // Case B's displacement has FieldSourceKind::Analytical — non-Sampled → Undef.
        let axis = vec![0.0, 1.0, 2.0];
        let shared_stress = wrap_sampled_field(
            make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let a_disp = wrap_sampled_field(
            make_sampled_1d("da", axis, vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_disp = Value::Field {
            domain_type: Type::dimensionless_scalar(),
            codomain_type: Type::dimensionless_scalar(),
            source: FieldSourceKind::Analytical,
            lambda: Arc::new(Value::Undef),
        };
        let case_a = make_fixture_elastic_result_with_fields(a_disp, shared_stress.clone());
        let case_b = make_fixture_elastic_result_with_fields(b_disp, shared_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        wm.insert(Value::String("B".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_displacement_sampled_with_non_sampledfield_lambda_returns_undef() {
        // Case B's displacement is Sampled-source but lambda is Value::Undef (degenerate).
        let axis = vec![0.0, 1.0, 2.0];
        let shared_stress = wrap_sampled_field(
            make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let a_disp = wrap_sampled_field(
            make_sampled_1d("da", axis, vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_disp = Value::Field {
            domain_type: Type::dimensionless_scalar(),
            codomain_type: Type::dimensionless_scalar(),
            source: FieldSourceKind::Sampled,
            lambda: Arc::new(Value::Undef), // Sampled but non-SampledField lambda
        };
        let case_a = make_fixture_elastic_result_with_fields(a_disp, shared_stress.clone());
        let case_b = make_fixture_elastic_result_with_fields(b_disp, shared_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        wm.insert(Value::String("B".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    // ── linear_combine Pressure codomain preservation ────────────────────────

    #[test]
    fn linear_combine_pressure_codomain_stress_preserves_dimension() {
        // Both cases have Pressure-codomain stress. The combined result must:
        //   1. propagate codomain_type = Type::Scalar { PRESSURE } (not coerce to Real)
        //   2. produce correct weighted data
        //   3. compute max_von_mises over the combined Pressure-valued data
        let axis = vec![0.0, 1.0];
        let pressure = Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        };

        let a_disp = wrap_sampled_field(
            make_sampled_1d("da", axis.clone(), vec![1.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_disp = wrap_sampled_field(
            make_sampled_1d("db", axis.clone(), vec![1.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );

        let a_stress = wrap_sampled_field(
            make_sampled_1d("sa", axis.clone(), vec![100e6, 250e6]),
            Type::dimensionless_scalar(),
            pressure.clone(),
        );
        let b_stress = wrap_sampled_field(
            make_sampled_1d("sb", axis.clone(), vec![150e6, 200e6]),
            Type::dimensionless_scalar(),
            pressure.clone(),
        );

        let case_a = make_fixture_elastic_result_with_fields(a_disp, a_stress);
        let case_b = make_fixture_elastic_result_with_fields(b_disp, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);

        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        wm.insert(Value::String("B".to_string()), Value::Real(1.0));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(wm)]).unwrap();
        assert!(!result.is_undef());

        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };

        // Stress field must preserve Pressure codomain_type.
        let stress_field = result_map
            .get(&Value::String("stress".to_string()))
            .expect("result must have 'stress' key");
        match stress_field {
            Value::Field { codomain_type, .. } => {
                assert_eq!(*codomain_type, pressure, "codomain_type must be Pressure");
            }
            other => panic!("expected Value::Field, got {:?}", other),
        }

        // Combined stress data: [100e6+150e6, 250e6+200e6] = [250e6, 450e6].
        let stress_sf = extract_sampled(stress_field);
        assert!(
            approx_eq_slice(&stress_sf.data, &[250e6, 450e6], 1.0),
            "stress data mismatch: {:?}",
            stress_sf.data
        );

        // max_von_mises = 450e6.
        match result_map
            .get(&Value::String("max_von_mises".to_string()))
            .unwrap()
        {
            Value::Real(v) => assert!((v - 450e6).abs() <= 1.0, "max_von_mises: {}", v),
            other => panic!("expected Real, got {:?}", other),
        }
    }

    // ── linear_combine NaN safety ────────────────────────────────────────────

    #[test]
    fn linear_combine_combined_stress_with_nan_yields_finite_max_von_mises() {
        // If one stress data element propagates to NaN (e.g. from a NaN input),
        // max_von_mises should be the max of the *finite* values, not NaN.
        // Consistent with envelope_reduce's is_finite discipline.
        let axis = vec![0.0, 1.0, 2.0];

        let a_disp = wrap_sampled_field(
            make_sampled_1d("da", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        // Stress data with NaN at index 1.
        let a_stress = wrap_sampled_field(
            make_sampled_1d("sa", axis.clone(), vec![100.0, f64::NAN, 300.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );

        let case_a = make_fixture_elastic_result_with_fields(a_disp, a_stress);
        let mcr = multi_case_result_value(&[("A", case_a)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(wm)]).unwrap();
        assert!(!result.is_undef());

        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };

        // max_von_mises must be finite — NaN at index 1 is skipped.
        // Finite values: |100.0|=100.0, |300.0|=300.0 → max = 300.0.
        match result_map
            .get(&Value::String("max_von_mises".to_string()))
            .unwrap()
        {
            Value::Real(v) => {
                assert!(v.is_finite(), "max_von_mises must be finite, got {}", v);
                assert!(
                    (*v - 300.0).abs() <= 1e-9,
                    "max_von_mises must be 300.0, got {}",
                    v
                );
            }
            other => panic!("expected Value::Real, got {:?}", other),
        }
    }

    // ── linear_combine all-non-finite stress → Undef max_von_mises ──────────

    #[test]
    fn linear_combine_all_nonfinite_stress_yields_undef_max_von_mises() {
        // When all combined stress data is non-finite (e.g. all NaN), the
        // max_von_mises slot must be Value::Undef — not Value::Real(0.0).
        // RED: current fold(0.0, f64::max) at fea.rs:220-224 collapses the
        // empty/all-non-finite filter result to Real(0.0), which is
        // indistinguishable from genuine zero stress.
        // After step-5 lands the reduce(f64::max) returns None → Undef.
        let axis = vec![0.0, 1.0, 2.0];
        let disp_field = wrap_sampled_field(
            make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        // All stress data is NaN — no finite values.
        let stress_field = wrap_sampled_field(
            make_sampled_1d("s", axis, vec![f64::NAN, f64::NAN, f64::NAN]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
        let mcr = multi_case_result_value(&[("A", case_a)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(wm)]).unwrap();
        // The function should not return Undef wholesale — only the
        // max_von_mises slot is Undef; the displacement field is still present.
        assert!(
            !result.is_undef(),
            "linear_combine must return a Map even when all stress is NaN"
        );
        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };

        // Displacement must still be present.
        assert!(
            result_map.contains_key(&Value::String("displacement".to_string())),
            "result must contain displacement even when stress is all-NaN"
        );

        // max_von_mises must be Undef — distinguishable from genuine zero stress.
        let mvm = result_map
            .get(&Value::String("max_von_mises".to_string()))
            .expect("result must have 'max_von_mises' key");
        assert!(
            mvm.is_undef(),
            "max_von_mises must be Value::Undef when all stress is non-finite, \
             got {:?} — must be distinguishable from genuine zero stress",
            mvm
        );
    }

    #[test]
    fn linear_combine_empty_stress_buffer_yields_undef_max_von_mises() {
        // When the stress SampledField has zero data points (n_stress = 0),
        // combined_stress is an empty Vec.  reduce(f64::max) on an empty
        // iterator returns None → max_von_mises must be Value::Undef.
        //
        // This pins the second None-branch of the reduce logic: the
        // all-non-finite test (above) exercises "non-empty but all-NaN";
        // this test exercises "empty buffer" directly.  A future refactor
        // reintroducing fold(0.0, f64::max) on an empty buffer would
        // collapse this to Real(0.0) and be caught immediately.
        let axis = vec![0.0];
        let disp_field = wrap_sampled_field(
            make_sampled_1d("d", axis, vec![1.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        // Stress field with zero data points — construct directly since
        // make_sampled_1d panics on empty axis.
        let empty_stress_sf = SampledField {
            name: "s".to_string(),
            kind: SampledGridKind::Regular1D,
            bounds_min: vec![0.0],
            bounds_max: vec![0.0],
            spacing: vec![1.0],
            axis_grids: vec![vec![]],
            interpolation: InterpolationKind::Linear,
            data: vec![],
            oob_emitted: AtomicBool::new(false),
        };
        let stress_field = wrap_sampled_field(empty_stress_sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());
        let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
        let mcr = multi_case_result_value(&[("A", case_a)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(wm)]).unwrap();
        assert!(
            !result.is_undef(),
            "linear_combine must return a Map even when stress buffer is empty"
        );
        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };

        // Displacement field must still be produced.
        assert!(
            result_map.contains_key(&Value::String("displacement".to_string())),
            "result must contain displacement even when stress buffer is empty"
        );

        // max_von_mises must be Undef — empty buffer is distinct from genuine
        // zero stress (which would have finite data summing to zero).
        let mvm = result_map
            .get(&Value::String("max_von_mises".to_string()))
            .expect("result must have 'max_von_mises' key");
        assert!(
            mvm.is_undef(),
            "max_von_mises must be Value::Undef when stress buffer is empty (n_stress=0), \
             got {:?} — empty buffer is distinct from genuine zero stress",
            mvm
        );
    }

    // ── linear_combine malformed ElasticResult Map rejection ─────────────────

    #[test]
    fn linear_combine_case_missing_displacement_key_returns_undef() {
        // Case A's ElasticResult Map has no "displacement" key (only stress etc.)
        let axis = vec![0.0, 1.0, 2.0];
        let stress_field = wrap_sampled_field(
            make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        // Build a partial ElasticResult missing the displacement key.
        let mut partial = BTreeMap::new();
        partial.insert(Value::String("stress".to_string()), stress_field);
        partial.insert(
            Value::String("max_von_mises".to_string()),
            Value::Real(30.0),
        );
        partial.insert(Value::String("converged".to_string()), Value::Bool(true));
        partial.insert(Value::String("iterations".to_string()), Value::Int(0));
        let partial_case = Value::Map(partial);

        let mcr = multi_case_result_value(&[("A", partial_case)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_case_missing_stress_key_returns_undef() {
        // Case A's ElasticResult Map has no "stress" key (only displacement etc.)
        let axis = vec![0.0, 1.0, 2.0];
        let disp_field = wrap_sampled_field(
            make_sampled_1d("d", axis, vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        // Build a partial ElasticResult missing the stress key.
        let mut partial = BTreeMap::new();
        partial.insert(Value::String("displacement".to_string()), disp_field);
        partial.insert(Value::String("max_von_mises".to_string()), Value::Real(3.0));
        partial.insert(Value::String("converged".to_string()), Value::Bool(true));
        partial.insert(Value::String("iterations".to_string()), Value::Int(0));
        let partial_case = Value::Map(partial);

        let mcr = multi_case_result_value(&[("A", partial_case)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    // ── linear_combine NaN/Inf weight rejection ──────────────────────────────

    #[test]
    fn linear_combine_nan_weight_returns_undef() {
        // A NaN weight would poison the accumulator and cause max_von_mises to
        // collapse to 0.0 (via the is_finite filter). Reject at the weight-
        // validation stage instead — matching the silent-Undef discipline.
        let axis = vec![0.0, 1.0, 2.0];
        let disp_field = wrap_sampled_field(
            make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let stress_field = wrap_sampled_field(
            make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
        let mcr = multi_case_result_value(&[("A", case_a)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(f64::NAN));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef(),
            "NaN weight must reject to Undef"
        );
    }

    #[test]
    fn linear_combine_inf_weight_returns_undef() {
        // ±Inf weights would poison the accumulator just as NaN does.
        // This is a regression-pin test: the existing is_finite() guard at
        // fea.rs:132 already rejects ±Inf, so it passes against current code.
        // It locks the guard in place before the weight-extraction rewrite in
        // step-3 (dimensionless-only Scalar match).
        let axis = vec![0.0, 1.0, 2.0];
        let disp_field = wrap_sampled_field(
            make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let stress_field = wrap_sampled_field(
            make_sampled_1d("s", axis, vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
        let mcr = multi_case_result_value(&[("A", case_a)]);

        // +Inf weight must reject to Undef.
        let mut wm_pos = BTreeMap::new();
        wm_pos.insert(Value::String("A".to_string()), Value::Real(f64::INFINITY));
        assert!(
            eval_fea("linear_combine", &[mcr.clone(), Value::Map(wm_pos)])
                .unwrap()
                .is_undef(),
            "+Inf weight must reject to Undef"
        );

        // -Inf weight must reject to Undef.
        let mut wm_neg = BTreeMap::new();
        wm_neg.insert(
            Value::String("A".to_string()),
            Value::Real(f64::NEG_INFINITY),
        );
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm_neg)])
                .unwrap()
                .is_undef(),
            "-Inf weight must reject to Undef"
        );
    }

    // ── linear_combine dimensionful scalar weight rejection ──────────────────

    #[test]
    fn linear_combine_dimensionful_scalar_weight_returns_undef() {
        // A Value::Scalar with a non-dimensionless dimension (e.g. 1.4 m) must
        // reject to Undef. RED: current weight_val.as_f64() at fea.rs:127-130
        // silently accepts the SI-numeric component (1.4) regardless of dimension,
        // so the call succeeds and returns a Map. After step-3 lands the explicit
        // pattern match rejects non-dimensionless Value::Scalar.
        let axis = vec![0.0, 1.0, 2.0];
        let disp_field = wrap_sampled_field(
            make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let stress_field = wrap_sampled_field(
            make_sampled_1d("s", axis, vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
        let mcr = multi_case_result_value(&[("A", case_a)]);

        // Weight is 1.4 m — a dimensionful scalar (LENGTH dimension).
        let mut wm = BTreeMap::new();
        wm.insert(
            Value::String("A".to_string()),
            Value::Scalar {
                si_value: 1.4,
                dimension: DimensionVector::LENGTH,
            },
        );
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef(),
            "dimensionful scalar weight (1.4 m) must reject to Undef"
        );
    }

    // ── linear_combine stress-field source rejection (symmetric with disp) ───

    #[test]
    fn linear_combine_stress_non_sampled_source_returns_undef() {
        // Case B's stress has FieldSourceKind::Analytical — non-Sampled → Undef.
        // Symmetric to linear_combine_displacement_non_sampled_source_returns_undef.
        let axis = vec![0.0, 1.0, 2.0];
        let shared_disp = wrap_sampled_field(
            make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let a_stress = wrap_sampled_field(
            make_sampled_1d("sa", axis, vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_stress = Value::Field {
            domain_type: Type::dimensionless_scalar(),
            codomain_type: Type::dimensionless_scalar(),
            source: FieldSourceKind::Analytical,
            lambda: Arc::new(Value::Undef),
        };
        let case_a = make_fixture_elastic_result_with_fields(shared_disp.clone(), a_stress);
        let case_b = make_fixture_elastic_result_with_fields(shared_disp, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        wm.insert(Value::String("B".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn linear_combine_stress_sampled_with_non_sampledfield_lambda_returns_undef() {
        // Case B's stress is Sampled-source but lambda is Value::Undef (degenerate).
        // Symmetric to linear_combine_displacement_sampled_with_non_sampledfield_lambda_returns_undef.
        let axis = vec![0.0, 1.0, 2.0];
        let shared_disp = wrap_sampled_field(
            make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let a_stress = wrap_sampled_field(
            make_sampled_1d("sa", axis, vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_stress = Value::Field {
            domain_type: Type::dimensionless_scalar(),
            codomain_type: Type::dimensionless_scalar(),
            source: FieldSourceKind::Sampled,
            lambda: Arc::new(Value::Undef), // Sampled but non-SampledField lambda
        };
        let case_a = make_fixture_elastic_result_with_fields(shared_disp.clone(), a_stress);
        let case_b = make_fixture_elastic_result_with_fields(shared_disp, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        wm.insert(Value::String("B".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    // ── linear_combine Int weight accepted ───────────────────────────────────

    #[test]
    fn linear_combine_int_weight_accepted() {
        // Value::Int is a valid weight (as_f64() returns Some and the result is
        // finite). Pinned because the doc lists Int as accepted and a match that
        // accidentally restricts to Real would silently break integer weights.
        let axis = vec![0.0, 1.0, 2.0];
        let disp_sf = make_sampled_1d("d", axis.clone(), vec![1.0, 2.0, 3.0]);
        let disp_field = wrap_sampled_field(disp_sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());
        let stress_sf = make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]);
        let stress_field = wrap_sampled_field(stress_sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());
        let case_a = make_fixture_elastic_result_with_fields(disp_field, stress_field);
        let mcr = multi_case_result_value(&[("A", case_a)]);

        let mut wm = BTreeMap::new();
        // Int weight 2 — must be treated identically to Real(2.0).
        wm.insert(Value::String("A".to_string()), Value::Int(2));

        let result = eval_fea("linear_combine", &[mcr, Value::Map(wm)]).unwrap();
        assert!(!result.is_undef(), "Int weight must be accepted");

        let result_map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };
        let disp = result_map
            .get(&Value::String("displacement".to_string()))
            .unwrap();
        let disp_sf = extract_sampled(disp);
        assert_eq!(
            disp_sf.data,
            vec![2.0, 4.0, 6.0],
            "Int(2) weight must double displacement"
        );
    }

    // ── linear_combine displacement codomain mismatch ────────────────────────

    #[test]
    fn linear_combine_displacement_codomain_type_mismatch_returns_undef() {
        // Case A displacement has Real codomain, case B has Pressure codomain.
        // Symmetric to linear_combine_codomain_type_mismatch_returns_undef
        // (which only tests stress codomain mismatch).
        let axis = vec![0.0, 1.0, 2.0];
        let shared_stress = wrap_sampled_field(
            make_sampled_1d("s", axis.clone(), vec![10.0, 20.0, 30.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let a_disp = wrap_sampled_field(
            make_sampled_1d("da", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_disp = wrap_sampled_field(
            make_sampled_1d("db", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::Scalar {
                dimension: DimensionVector::PRESSURE,
            }, // codomain mismatch
        );
        let case_a = make_fixture_elastic_result_with_fields(a_disp, shared_stress.clone());
        let case_b = make_fixture_elastic_result_with_fields(b_disp, shared_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);
        let mut wm = BTreeMap::new();
        wm.insert(Value::String("A".to_string()), Value::Real(1.0));
        wm.insert(Value::String("B".to_string()), Value::Real(1.0));
        assert!(
            eval_fea("linear_combine", &[mcr, Value::Map(wm)])
                .unwrap()
                .is_undef()
        );
    }

    // ── task 3029: fea::diagnose unit tests (multi-load-case FEA #10) ─────────

    // step-5 (RED): empty weights map → MultiLoadEmptyWeights diagnostic.
    // Mirrors the trigger in linear_combine_empty_weights_returns_undef. RED
    // until fea::diagnose is introduced in step-6.
    #[test]
    fn diagnose_linear_combine_empty_weights() {
        let mcr = multi_case_result_value(&[("A", make_fixture_elastic_result(0))]);
        let empty_weights = Value::Map(BTreeMap::new());
        let diag = diagnose("linear_combine", &[mcr, empty_weights])
            .expect("empty weights must produce a diagnostic");
        assert_eq!(
            diag.code,
            Some(reify_core::DiagnosticCode::MultiLoadEmptyWeights)
        );
        assert_eq!(
            diag.message,
            "linear_combine: weights map is empty. Specify at least one weighted base case."
        );
    }

    // step-7 (RED): weights map references an unknown (misspelled) case →
    // MultiLoadUnknownCaseInWeights, with the available case names sorted and
    // comma-space joined. RED until the unknown-case arm lands in step-8.
    #[test]
    fn diagnose_linear_combine_unknown_case() {
        let mcr = multi_case_result_value(&[
            ("operating", make_fixture_elastic_result(0)),
            ("overload", make_fixture_elastic_result(0)),
        ]);
        let mut weights = BTreeMap::new();
        weights.insert(Value::String("operatng".to_string()), Value::Real(1.0));
        let diag = diagnose("linear_combine", &[mcr, Value::Map(weights)])
            .expect("unknown case must produce a diagnostic");
        assert_eq!(
            diag.code,
            Some(reify_core::DiagnosticCode::MultiLoadUnknownCaseInWeights)
        );
        assert_eq!(
            diag.message,
            "linear_combine: weights map references unknown case 'operatng'. Available cases: [operating, overload]. Did you misspell the case name?"
        );
    }

    // step-9 (RED): two cases whose displacement fields use incompatible meshes
    // (different grid lengths → metadata_matches false) → MultiLoadIncompatibleMeshes.
    // The first weighted case (BTreeMap key order → 'operating') is the reference
    // (<name1>); the first case whose field metadata mismatches it ('overload')
    // is named in <name2>. A grid-length mismatch is the structural proxy for
    // differing mesh_size / element_order in ElasticOptions. RED until the
    // incompatible-mesh arm lands in step-10.
    /// Shared body for the Map-shape and SI-shape incompatible-mesh diagnose tests.
    /// `make_er(displacement, stress)` builds one per-case ElasticResult.
    ///
    /// 'operating' has 5 grid points; 'overload' has 4 — grid-length mismatch is
    /// the proxy for differing mesh_size / element_order in ElasticOptions.
    fn run_diagnose_linear_combine_incompatible_meshes_body(
        make_er: impl Fn(Value, Value) -> Value,
    ) {
        let op_disp = wrap_sampled_field(
            make_sampled_1d(
                "od",
                vec![0.0, 1.0, 2.0, 3.0, 4.0],
                vec![1.0, 2.0, 3.0, 4.0, 5.0],
            ),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let op_stress = wrap_sampled_field(
            make_sampled_1d(
                "os",
                vec![0.0, 1.0, 2.0, 3.0, 4.0],
                vec![10.0, 20.0, 30.0, 40.0, 50.0],
            ),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let ov_disp = wrap_sampled_field(
            make_sampled_1d("vd", vec![0.0, 1.0, 2.0, 3.0], vec![1.0, 2.0, 3.0, 4.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let ov_stress = wrap_sampled_field(
            make_sampled_1d("vs", vec![0.0, 1.0, 2.0, 3.0], vec![10.0, 20.0, 30.0, 40.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let operating = make_er(op_disp, op_stress);
        let overload = make_er(ov_disp, ov_stress);
        let mcr = multi_case_result_value(&[("operating", operating), ("overload", overload)]);
        let mut weights = BTreeMap::new();
        weights.insert(Value::String("operating".to_string()), Value::Real(1.0));
        weights.insert(Value::String("overload".to_string()), Value::Real(1.0));
        let diag = diagnose("linear_combine", &[mcr, Value::Map(weights)])
            .expect("incompatible meshes must produce a diagnostic");
        assert_eq!(
            diag.code,
            Some(reify_core::DiagnosticCode::MultiLoadIncompatibleMeshes)
        );
        assert_eq!(
            diag.message,
            "linear_combine: cases 'operating' and 'overload' use incompatible meshes \
             (different mesh_size or element_order in their ElasticOptions). \
             Superposition requires matching mesh / element-order layouts. \
             Re-solve with consistent options or compute envelopes instead."
        );
    }

    #[test]
    fn diagnose_linear_combine_incompatible_meshes() {
        run_diagnose_linear_combine_incompatible_meshes_body(
            make_fixture_elastic_result_with_fields,
        );
    }

    // amend (task 3029): regression guard for the reviewer-flagged ordering
    // divergence. A weight entry naming an EXISTING case whose value is a
    // non-Map (e.g. a bare Int, not an ElasticResult struct) is where
    // linear_combine bails — undiagnosed — at fea.rs:168-171, BEFORE it
    // examines any later weight entry. diagnose must mirror that per-entry bail:
    // visiting the non-Map case 'aaa' first (BTreeMap key order: 'aaa' < 'zzz')
    // must yield None, NOT a spurious MultiLoadUnknownCaseInWeights for the
    // later unknown case 'zzz'. (Before the phase-1 case-value-Map check was
    // hoisted ahead of the later entries, diagnose mis-emitted unknown-case for
    // 'zzz' even though linear_combine's real Undef cause was the non-Map 'aaa'.)
    #[test]
    fn diagnose_linear_combine_non_map_case_before_unknown_stays_undiagnosed() {
        let mcr = multi_case_result_value(&[("aaa", Value::Int(5))]);
        let mut weights = BTreeMap::new();
        weights.insert(Value::String("aaa".to_string()), Value::Real(1.0));
        weights.insert(Value::String("zzz".to_string()), Value::Real(1.0));
        assert!(
            diagnose("linear_combine", &[mcr, Value::Map(weights)]).is_none(),
            "a non-Map case value at an earlier weight entry must stay undiagnosed \
             (mirroring linear_combine's per-entry bail), not be misattributed to \
             the later unknown-case entry"
        );
    }

    // SI per-case ElasticResults (solve_load_cases shape) must trigger the same
    // MultiLoadIncompatibleMeshes diagnostic as Map per-cases for identical mesh
    // mismatch — verifying the diagnose-mirrors-linear_combine invariant holds
    // for real-solver inputs.
    #[test]
    fn diagnose_linear_combine_incompatible_meshes_over_structure_instance_cases() {
        run_diagnose_linear_combine_incompatible_meshes_body(make_elastic_result_si_with_fields);
    }

    // ── worst_buckling_case unit tests ──────────────────────────────────────
    //
    // RED until step-4 adds the "worst_buckling_case" arm to eval_fea:
    //   eval_fea("worst_buckling_case", ...) returns None (unrecognised name).
    //
    // GREEN after step-4:
    //   eval_fea returns Some(Value::Undef) for bad args, Some(Value::String)
    //   for the case with the smallest modes[0].eigenvalue.

    /// Build a minimal `BucklingResult` StructureInstance with one BucklingMode at
    /// the given eigenvalue.  Mirrors the trampoline's output shape.
    fn make_buckling_result(eigenvalue: f64) -> Value {
        let mode_fields: PersistentMap<String, Value> = [
            ("eigenvalue".to_string(), Value::Real(eigenvalue)),
            ("mode_shape".to_string(), Value::Undef),
        ]
        .into_iter()
        .collect();
        let mode = Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(u32::MAX),
            type_name: "BucklingMode".to_string(),
            version: 1,
            fields: mode_fields,
        }));
        let result_fields: PersistentMap<String, Value> = [
            ("modes".to_string(), Value::List(vec![mode])),
            ("converged".to_string(), Value::Bool(true)),
            ("iterations".to_string(), Value::Int(0)),
            ("pre_stress".to_string(), Value::Undef),
        ]
        .into_iter()
        .collect();
        Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(u32::MAX),
            type_name: "BucklingResult".to_string(),
            version: 1,
            fields: result_fields,
        }))
    }

    /// Build a `MultiCaseBucklingResult`-shaped `Value::Map` from
    /// `(name, BucklingResult)` pairs.
    fn make_mcbr(cases: &[(&str, Value)]) -> Value {
        let inner: BTreeMap<Value, Value> = cases
            .iter()
            .map(|(n, v)| (Value::String((*n).to_string()), v.clone()))
            .collect();
        let mut outer = BTreeMap::new();
        outer.insert(Value::String("cases".to_string()), Value::Map(inner));
        Value::Map(outer)
    }

    // ── dispatcher-signal tests (worst_buckling_case) ───────────────────────

    #[test]
    fn eval_fea_worst_buckling_case_returns_some() {
        // "worst_buckling_case" must be a recognised name in eval_fea.
        // RED: before step-4, returns None → assertion fails.
        assert!(eval_fea("worst_buckling_case", &[]).is_some());
    }

    // ── correctness tests ────────────────────────────────────────────────────

    #[test]
    fn worst_buckling_case_returns_min_eigenvalue_case() {
        // "low" has eigenvalue 2.0, "high" has eigenvalue 4.0.
        // worst_buckling_case must return "low" (smallest λ = closest to buckling).
        let mcbr = make_mcbr(&[
            ("low", make_buckling_result(2.0)),
            ("high", make_buckling_result(4.0)),
        ]);
        assert_eq!(
            eval_fea("worst_buckling_case", &[mcbr]).unwrap(),
            Value::String("low".to_string())
        );
    }

    #[test]
    fn worst_buckling_case_lex_first_min_tie_break() {
        // Two cases with identical eigenvalue — lexicographically-first name wins.
        // BTreeMap iterates in "aaa" < "bbb" order, so "aaa" is first-occurrence.
        let mcbr = make_mcbr(&[
            ("aaa", make_buckling_result(3.0)),
            ("bbb", make_buckling_result(3.0)),
        ]);
        assert_eq!(
            eval_fea("worst_buckling_case", &[mcbr]).unwrap(),
            Value::String("aaa".to_string())
        );
    }

    // ── silent-Undef negative paths ─────────────────────────────────────────

    #[test]
    fn worst_buckling_case_zero_args_returns_undef() {
        assert!(eval_fea("worst_buckling_case", &[]).unwrap().is_undef());
    }

    #[test]
    fn worst_buckling_case_two_args_returns_undef() {
        let mcbr = make_mcbr(&[("a", make_buckling_result(2.0))]);
        assert!(
            eval_fea("worst_buckling_case", &[mcbr, Value::Undef])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn worst_buckling_case_non_map_arg_returns_undef() {
        assert!(eval_fea("worst_buckling_case", &[Value::Undef])
            .unwrap()
            .is_undef());
    }

    #[test]
    fn worst_buckling_case_missing_cases_key_returns_undef() {
        let map = Value::Map(BTreeMap::new());
        assert!(eval_fea("worst_buckling_case", &[map]).unwrap().is_undef());
    }

    #[test]
    fn worst_buckling_case_empty_modes_list_returns_undef() {
        // BucklingResult with empty modes → no eigenvalue → silent Undef.
        let result_fields: PersistentMap<String, Value> = [
            ("modes".to_string(), Value::List(vec![])),
            ("converged".to_string(), Value::Bool(true)),
        ]
        .into_iter()
        .collect();
        let case_val = Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(u32::MAX),
            type_name: "BucklingResult".to_string(),
            version: 1,
            fields: result_fields,
        }));
        let mcbr = make_mcbr(&[("only", case_val)]);
        assert!(eval_fea("worst_buckling_case", &[mcbr]).unwrap().is_undef());
    }

    #[test]
    fn worst_buckling_case_non_real_eigenvalue_returns_undef() {
        // BucklingMode with eigenvalue: Undef (non-Real) → skip → no finite eigenvalue → Undef.
        let mode_fields: PersistentMap<String, Value> = [
            ("eigenvalue".to_string(), Value::Undef),
        ]
        .into_iter()
        .collect();
        let mode = Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(u32::MAX),
            type_name: "BucklingMode".to_string(),
            version: 1,
            fields: mode_fields,
        }));
        let result_fields: PersistentMap<String, Value> = [
            ("modes".to_string(), Value::List(vec![mode])),
        ]
        .into_iter()
        .collect();
        let case_val = Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(u32::MAX),
            type_name: "BucklingResult".to_string(),
            version: 1,
            fields: result_fields,
        }));
        let mcbr = make_mcbr(&[("only", case_val)]);
        assert!(eval_fea("worst_buckling_case", &[mcbr]).unwrap().is_undef());
    }

    // ── envelope_critical_load unit tests ───────────────────────────────────
    //
    // Symmetrical with the worst_buckling_case tests above.
    // Uses the same make_buckling_result / make_mcbr helpers.

    // ── dispatcher-signal test (envelope_critical_load) ─────────────────────

    #[test]
    fn eval_fea_envelope_critical_load_returns_some() {
        // "envelope_critical_load" must be a recognised name in eval_fea.
        assert!(eval_fea("envelope_critical_load", &[]).is_some());
    }

    // ── correctness tests ────────────────────────────────────────────────────

    #[test]
    fn envelope_critical_load_returns_min_eigenvalue_times_reference() {
        // "low" has λ=2.0, "high" has λ=4.0, reference=1000 N.
        // envelope = min(2.0, 4.0) × 1000 = 2000 N.
        let mcbr = make_mcbr(&[
            ("low", make_buckling_result(2.0)),
            ("high", make_buckling_result(4.0)),
        ]);
        let ref_load = Value::Scalar {
            si_value: 1000.0,
            dimension: DimensionVector::FORCE,
        };
        let result = eval_fea("envelope_critical_load", &[mcbr, ref_load])
            .unwrap();
        match result {
            Value::Scalar { si_value, dimension } => {
                assert_eq!(dimension, DimensionVector::FORCE);
                assert!(
                    (si_value - 2000.0).abs() < 1e-10,
                    "expected 2000.0 N, got {si_value}"
                );
            }
            other => panic!("expected Value::Scalar{{Force}}, got: {other:?}"),
        }
    }

    #[test]
    fn envelope_critical_load_dimension_propagates_from_reference() {
        // The returned Scalar must carry the same dimension as reference_load.
        let mcbr = make_mcbr(&[("a", make_buckling_result(5.0))]);
        let ref_load = Value::Scalar {
            si_value: 500.0,
            dimension: DimensionVector::FORCE,
        };
        let result = eval_fea("envelope_critical_load", &[mcbr, ref_load])
            .unwrap();
        match result {
            Value::Scalar { dimension, .. } => {
                assert_eq!(dimension, DimensionVector::FORCE);
            }
            other => panic!("expected Value::Scalar, got: {other:?}"),
        }
    }

    // ── silent-Undef negative paths ─────────────────────────────────────────

    #[test]
    fn envelope_critical_load_zero_args_returns_undef() {
        assert!(eval_fea("envelope_critical_load", &[]).unwrap().is_undef());
    }

    #[test]
    fn envelope_critical_load_one_arg_returns_undef() {
        let mcbr = make_mcbr(&[("a", make_buckling_result(3.0))]);
        assert!(eval_fea("envelope_critical_load", &[mcbr])
            .unwrap()
            .is_undef());
    }

    #[test]
    fn envelope_critical_load_three_args_returns_undef() {
        let mcbr = make_mcbr(&[("a", make_buckling_result(3.0))]);
        let ref_load = Value::Scalar {
            si_value: 1000.0,
            dimension: DimensionVector::FORCE,
        };
        assert!(
            eval_fea("envelope_critical_load", &[mcbr, ref_load, Value::Undef])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn envelope_critical_load_non_map_first_arg_returns_undef() {
        let ref_load = Value::Scalar {
            si_value: 1000.0,
            dimension: DimensionVector::FORCE,
        };
        assert!(
            eval_fea("envelope_critical_load", &[Value::Undef, ref_load])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn envelope_critical_load_non_scalar_ref_returns_undef() {
        let mcbr = make_mcbr(&[("a", make_buckling_result(3.0))]);
        assert!(
            eval_fea("envelope_critical_load", &[mcbr, Value::Undef])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn envelope_critical_load_no_finite_eigenvalue_returns_undef() {
        // All cases have shape-failure eigenvalues → no finite min → Undef.
        let mode_fields: PersistentMap<String, Value> = [
            ("eigenvalue".to_string(), Value::Undef),
        ]
        .into_iter()
        .collect();
        let mode = Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(u32::MAX),
            type_name: "BucklingMode".to_string(),
            version: 1,
            fields: mode_fields,
        }));
        let result_fields: PersistentMap<String, Value> = [
            ("modes".to_string(), Value::List(vec![mode])),
        ]
        .into_iter()
        .collect();
        let case_val = Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(u32::MAX),
            type_name: "BucklingResult".to_string(),
            version: 1,
            fields: result_fields,
        }));
        let mcbr = make_mcbr(&[("only", case_val)]);
        let ref_load = Value::Scalar {
            si_value: 1000.0,
            dimension: DimensionVector::FORCE,
        };
        assert!(
            eval_fea("envelope_critical_load", &[mcbr, ref_load])
                .unwrap()
                .is_undef()
        );
    }
}
