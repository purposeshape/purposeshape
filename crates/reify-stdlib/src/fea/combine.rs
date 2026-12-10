//! Weighted superposition and frame rotation of per-case `ElasticResult`
//! fields: `linear_combine` sums a `MultiCaseResult`'s displacement and
//! stress fields under a weights map, `to_global` rotates a Sampled stress
//! field into the global frame, and `diagnose` re-derives the multi-load-case
//! diagnostic behind a `linear_combine` `Undef`.

use std::collections::BTreeMap;
use std::sync::Arc;

use reify_core::{Diagnostic, DiagnosticCode, Type};
use reify_ir::{FieldSourceKind, SampledField, Value};

use super::cases::{case_field, extract_cases_map, is_case_container};
use super::grid::{TensorShape, as_sampled_field, metadata_matches};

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
pub(super) fn linear_combine(args: &[Value]) -> Value {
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
pub(super) fn to_global(args: &[Value]) -> Value {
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

#[cfg(test)]
mod tests;
