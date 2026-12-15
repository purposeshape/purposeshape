//! Per-case tensor and vector projections enveloped across the cases of a
//! `MultiCaseResult`: `envelope_von_mises`, `envelope_max_principal`,
//! `envelope_displacement_magnitude` and `min_max_stress`. Each case's Sampled
//! `stress` or `displacement` field is projected per grid point to a scalar
//! (`TensorProjection`), then `reduce::envelope_reduce` takes the extremum
//! across cases.

use std::collections::BTreeMap;
use std::sync::Arc;

use reify_core::Type;
use reify_ir::{FieldSourceKind, SampledField, Value};

use super::cases::{case_field, extract_cases_map};
use super::grid::{TensorShape, as_sampled_field};
use super::reduce::envelope_reduce;

/// Compute von Mises equivalent stress per grid point for a 3×3 row-major
/// stress window. Thin wrapper around
/// `crate::analysis::compute_von_mises_3x3` — kept as a local symbol so the
/// call sites in `TensorProjection::apply` stay self-documenting (they
/// project a stress window per grid point on the hot path) without
/// duplicating the closed-form formula.
///
/// `compute_von_mises_3x3` is the single source of truth for the von Mises
/// closed-form formula; routing through it (rather than the eager
/// `eval_builtin("von_mises", ...)` dispatch path that wraps `Value::Tensor`)
/// avoids the per-grid-point Value wrap/unwrap cost on the SampledField.data
/// hot path.
///
/// Input layout: d[0]=σ_xx, d[1]=σ_xy, d[2]=σ_xz,
///               d[3]=σ_yx, d[4]=σ_yy, d[5]=σ_yz,
///               d[6]=σ_zx, d[7]=σ_zy, d[8]=σ_zz
fn apply_von_mises_to_3x3_window(d: &[f64]) -> f64 {
    crate::analysis::compute_von_mises_3x3(d)
}

/// Per-grid envelope of von Mises stress across cases.
///
/// # Input shape
///
/// `args == [MultiCaseResult-shaped Map]` — `Value::Map { "cases" ->
/// Value::Map<Value::String, ElasticResult-Map> }`. Each per-case
/// ElasticResult Map must have a `stress` field bound to a Sampled
/// `Value::Field` whose codomain is a 3×3 tensor (`Type::Matrix { m: 3, n: 3, .. }`
/// or `Type::Tensor { rank: 2, n: 3, .. }`). The codomain quantity (e.g.
/// `Pressure`) is propagated unchanged to the result's scalar codomain.
///
/// # Output
///
/// `Value::Field { source: Sampled, codomain_type: <quantity>, .. }` whose
/// `data[i]` equals `max over cases of vm(stress[case].data[i*9..i*9+9])`.
/// Domain and grid metadata propagate unchanged from the per-case Sampled
/// fields (which `envelope_reduce` validates for equality).
///
/// # Failure modes (silent-Undef per PRD task #10 deferral)
///
/// - arity != 1
/// - `args[0]` is not a valid `MultiCaseResult` shape
/// - empty cases Map (delegated to `envelope_reduce`'s empty guard)
/// - any case ElasticResult is not `Value::Map`
/// - any case ElasticResult is missing the `stress` key
/// - any case stress field is not Sampled (Analytical / Composed / derived)
/// - any case stress field's codomain is not 3×3 tensor-shaped
/// - any case stress field's `data.len()` != grid_count * 9 (stride violation)
/// - per-case grid mismatch (delegated to `envelope_reduce`'s
///   `metadata_matches` enforcement)
pub(super) fn envelope_von_mises(args: &[Value]) -> Value {
    envelope_tensor_projection(args, "stress", TensorProjection::VonMises, false)
}

/// Per-grid envelope of the largest principal stress across cases.
///
/// Same input/output shape as `envelope_von_mises`, but the per-grid scalar
/// projection is the largest eigenvalue of the 3×3 symmetric stress tensor
/// (computed via the closed-form `analysis::compute_eigenvalues_3x3`, which
/// returns eigenvalues sorted ascending — `eigs[2]` is the maximum).
///
/// Same failure modes as `envelope_von_mises`: silent-Undef on any shape
/// mismatch, missing field, wrong codomain, stride violation, or per-case
/// grid mismatch (delegated to `envelope_reduce`'s `metadata_matches`).
pub(super) fn envelope_max_principal(args: &[Value]) -> Value {
    envelope_tensor_projection(args, "stress", TensorProjection::MaxPrincipal, false)
}

/// Per-grid envelope of the Euclidean magnitude of the displacement vector
/// across cases.
///
/// # Input shape
///
/// `args == [MultiCaseResult-shaped Map]` — `Value::Map { "cases" ->
/// Value::Map<Value::String, ElasticResult-Map> }`. Each per-case
/// ElasticResult Map must have a `displacement` field bound to a Sampled
/// `Value::Field` whose codomain is a 3-vector (`Type::Vector { n: 3, .. }`
/// or `Type::Tensor { rank: 1, n: 3, .. }`). The codomain quantity (e.g.
/// `Length`) is propagated unchanged to the result's scalar codomain —
/// magnitude does not introduce or strip dimensions.
///
/// # Output
///
/// `Value::Field { source: Sampled, codomain_type: <quantity>, .. }` whose
/// `data[i]` equals `max over cases of |displacement[case].data[i*3..i*3+3]|`,
/// where `|·|` is the Euclidean norm `sqrt(x² + y² + z²)`. Domain and grid
/// metadata propagate unchanged from the per-case Sampled fields (which
/// `envelope_reduce` validates for equality).
///
/// # Failure modes (silent-Undef per PRD task #10 deferral)
///
/// - arity != 1
/// - `args[0]` is not a valid `MultiCaseResult` shape
/// - empty cases Map (delegated to `envelope_reduce`'s empty guard)
/// - any case ElasticResult is not `Value::Map`
/// - any case ElasticResult is missing the `displacement` key
/// - any case displacement field is not Sampled (Analytical / Composed / derived)
/// - any case displacement field's codomain is not 3-vector-shaped
/// - any case displacement field's `data.len()` != grid_count * 3 (stride violation)
/// - per-case grid mismatch (delegated to `envelope_reduce`'s
///   `metadata_matches` enforcement)
pub(super) fn envelope_displacement_magnitude(args: &[Value]) -> Value {
    envelope_tensor_projection(args, "displacement", TensorProjection::Magnitude, false)
}

/// Per-grid min/max principal-stress envelope across cases — the canonical
/// multi-load-case structural stress envelope (most-tensile / most-compressive
/// principal stress).
///
/// # Input shape
///
/// `args == [MultiCaseResult]` — a `Value::Map` or `Value::StructureInstance`
/// whose `cases` field is a `Value::Map<case-name, ElasticResult>` (cracked by
/// `extract_cases_map`, so both outer shapes are accepted). Each per-case
/// ElasticResult must carry a Sampled `stress` Field with a 3×3 tensor codomain
/// (stride 9) on a shared grid.
///
/// # Output
///
/// `Value::Map { "min" -> Field, "max" -> Field }` where, per grid point i:
///   - `max.data[i]` = max over cases of the maximum principal stress
///     (`eigs[2]` of the 3×3 symmetric stress tensor — most tensile)
///   - `min.data[i]` = min over cases of the minimum principal stress
///     (`eigs[0]` — most compressive)
///
/// Both directions reuse `envelope_tensor_projection`: max is
/// `(MaxPrincipal, find_min=false)`, min is `(MinPrincipal, find_min=true)`.
/// Eigenvalues come from the closed-form `analysis::compute_eigenvalues_3x3`
/// (sorted ascending), so `eigs[0]`/`eigs[2]` are the min/max principal stresses.
///
/// # Performance — deliberate two-call trade-off
///
/// This invokes `envelope_tensor_projection` twice over the same cases, so each
/// per-grid 3×3 stress tensor is eigen-decomposed twice — once for `eigs[0]`
/// (MinPrincipal) and once for `eigs[2]` (MaxPrincipal) — even though
/// `compute_eigenvalues_3x3` returns the full ascending triple in a single
/// pass. Each call also independently re-cracks the cases Map and re-validates
/// every per-case ElasticResult. A fused single-pass implementation (one
/// decomposition per tensor feeding both the min and max `envelope_reduce`
/// directions) would roughly halve the eigenvalue work.
///
/// The duplication is chosen deliberately, mirroring the two-pass rationale on
/// `envelope_tensor_projection`: reusing the validated projection-then-reduce
/// machinery verbatim keeps the per-case validation, stride handling,
/// grid-equality enforcement, and the NaN-skip/`total_cmp` reduction discipline
/// single-sourced rather than reimplemented for a fused min+max pass. The
/// closed-form 3×3 eigensolver is cheap relative to the per-case field-walk
/// allocations, so at expected FEA field × case sizes the redundant
/// decomposition is not the bottleneck.
///
/// This is also the plan's chosen design: the `MinPrincipal` variant and the
/// `find_min` flag exist precisely so both envelope directions route through the
/// one validated `envelope_tensor_projection` → `envelope_reduce` path. A fused
/// min+max pass has no other caller for that machinery, so it would additionally
/// have to retire the `MinPrincipal` projection — trading a settled,
/// single-sourced abstraction for a marginal saving on an already-cheap solver.
/// If/when profiling shows the redundant decomposition dominates, fold both
/// directions into one decomposition-per-tensor pass that emits `eigs[0]` and
/// `eigs[2]` together (two `envelope_reduce` calls over the shared projected
/// buffers) and remove the then-unused `MinPrincipal` variant in the same change.
///
/// # Failure modes (silent-Undef)
///
/// Returns `Value::Undef` if EITHER sub-projection is Undef — i.e. arity != 1,
/// a malformed MultiCaseResult, an empty cases Map, a missing/non-Sampled
/// `stress` field, a non-3×3 codomain, a stride violation, or a per-case grid
/// mismatch. Both sub-calls share the same validation (so they fail together on
/// a shape error); the explicit per-result Undef check keeps the contract
/// robust regardless of which direction is evaluated first.
pub(super) fn min_max_stress(args: &[Value]) -> Value {
    let min_field =
        envelope_tensor_projection(args, "stress", TensorProjection::MinPrincipal, true);
    if min_field.is_undef() {
        return Value::Undef;
    }
    let max_field =
        envelope_tensor_projection(args, "stress", TensorProjection::MaxPrincipal, false);
    if max_field.is_undef() {
        return Value::Undef;
    }
    let mut result_map = BTreeMap::new();
    result_map.insert(Value::String("min".to_string()), min_field);
    result_map.insert(Value::String("max".to_string()), max_field);
    Value::Map(result_map)
}

/// Per-grid scalar projection applied per-case before envelope_reduce.
#[derive(Clone, Copy)]
enum TensorProjection {
    /// von Mises equivalent stress on a 3×3 row-major window.
    VonMises,
    /// Largest principal stress (`eigs[2]` of the 3×3 symmetric tensor,
    /// where eigenvalues are sorted ascending). Routes through
    /// `crate::analysis::compute_eigenvalues_3x3` (`pub(crate)`-promoted
    /// for this cross-module reuse).
    MaxPrincipal,
    /// Smallest principal stress (`eigs[0]` of the 3×3 symmetric tensor,
    /// where eigenvalues are sorted ascending). Routes through the same
    /// `crate::analysis::compute_eigenvalues_3x3` closed-form solver. The
    /// min-over-cases direction of the `min_max_stress` envelope (most
    /// compressive principal stress).
    MinPrincipal,
    /// Euclidean magnitude of a 3-vector window: `sqrt(x² + y² + z²)`.
    /// Used by `envelope_displacement_magnitude`. The output preserves
    /// the input quantity unchanged (Length → Length); magnitude does
    /// not introduce or strip dimensions.
    Magnitude,
}

impl TensorProjection {
    fn shape(self) -> TensorShape {
        match self {
            TensorProjection::VonMises
            | TensorProjection::MaxPrincipal
            | TensorProjection::MinPrincipal => TensorShape::Matrix3x3,
            TensorProjection::Magnitude => TensorShape::Vector3,
        }
    }

    /// Apply the per-window scalar projection. Window must be at least
    /// `self.shape().stride()` floats long; only the first stride elements
    /// are read.
    fn apply(self, window: &[f64]) -> f64 {
        match self {
            TensorProjection::VonMises => apply_von_mises_to_3x3_window(window),
            TensorProjection::MaxPrincipal => {
                match crate::analysis::compute_eigenvalues_3x3(window) {
                    // eigs sorted ascending; eigs[2] is the largest.
                    Some(eigs) => eigs[2],
                    // Reached for a non-finite (out-of-solid sentinel) window
                    // since task #6376 — yields the NaN sentinel the
                    // downstream is_finite() gates already skip.
                    None => f64::NAN,
                }
            }
            TensorProjection::MinPrincipal => {
                match crate::analysis::compute_eigenvalues_3x3(window) {
                    // eigs sorted ascending; eigs[0] is the smallest.
                    Some(eigs) => eigs[0],
                    // Reached for a non-finite (out-of-solid sentinel) window
                    // since task #6376 — yields the NaN sentinel the
                    // downstream is_finite() gates already skip.
                    None => f64::NAN,
                }
            }
            TensorProjection::Magnitude => {
                debug_assert!(
                    window.len() >= 3,
                    "TensorProjection::Magnitude requires window of at least 3 elements (got {})",
                    window.len()
                );
                // Stride-3 Vector3 magnitude. Closed-form sqrt of squared
                // components — independent of the analysis module since
                // there's no shared scalar formula to factor through.
                (window[0] * window[0] + window[1] * window[1] + window[2] * window[2]).sqrt()
            }
        }
    }
}

/// Shared body for `envelope_von_mises` / `envelope_max_principal` /
/// `envelope_displacement_magnitude`: validate the MultiCaseResult shape,
/// extract the per-case Sampled tensor/vector field, apply a per-grid-point
/// scalar projection, then dispatch to `envelope_reduce` for the across-case
/// max reduction.
///
/// `field_name` is the per-case ElasticResult key to read (`"stress"` or
/// `"displacement"`). `projection` controls the codomain shape (matrix vs
/// vector), the data stride, and the per-window scalar projection function.
///
/// # Two-pass layout
///
/// Per-case scalar projection is materialised into a fresh `Vec<f64>` of
/// length `grid_count` and wrapped in a per-case Sampled `Value::Field`
/// before `envelope_reduce` runs the across-case max. This is two passes
/// over the data and N intermediate `Vec<f64>` allocations for an N-case
/// fixture — chosen deliberately over a streaming reduction so:
/// - `envelope_reduce`'s grid-equality check (`metadata_matches`) runs on
///   already-projected scalar fields with stride-1 codomain, matching the
///   pre-existing reduction's invariants without bespoke argument shapes;
/// - the per-grid `total_cmp` + first-finite-init + NaN-skip discipline
///   lives in exactly one place (`envelope_reduce`) rather than being
///   reimplemented per projection;
/// - failure modes (grid mismatch, missing axis, etc.) report through the
///   shared `envelope_reduce` path with consistent silent-Undef semantics.
///
/// If/when FEA grids reach sizes where the intermediate allocations matter
/// (\~1e6 grid points · \~10 cases · \~1 float = \~80 MB), folding the
/// projection into `envelope_reduce`'s per-index loop via a closure becomes
/// the right trade-off; until then, the two-pass shape keeps the reduction
/// invariants centralised.
fn envelope_tensor_projection(
    args: &[Value],
    field_name: &str,
    projection: TensorProjection,
    find_min: bool,
) -> Value {
    if args.len() != 1 {
        return Value::Undef;
    }
    let cases_map = match extract_cases_map(&args[0]) {
        Some(m) => m,
        None => return Value::Undef,
    };
    if cases_map.is_empty() {
        return Value::Undef;
    }

    let shape = projection.shape();
    let stride = shape.stride();

    // Build per-case Map<String, Value::Field> of projected scalar fields.
    let mut projected_map: BTreeMap<Value, Value> = BTreeMap::new();
    for (case_name, case_val) in cases_map {
        // Per-case Sampled-field extraction: validates ElasticResult Map
        // shape, field-name lookup, Sampled-source contract, SampledField-
        // lambda invariant, and the stride contract (data.len() == grid_count
        // * expected_stride). Codomain shape is intentionally NOT checked
        // here — the projection-specific extract_quantity check (`Matrix3x3`
        // vs `Vector3`) lives below so this helper stays projection-agnostic
        // and can serve future per-case-Sampled-field accessors.
        let (dom, cod, sf) = match extract_per_case_sampled_field(case_val, field_name, stride) {
            Some(t) => t,
            None => return Value::Undef,
        };
        // Codomain must match the projection's expected tensor shape.
        let scalar_quantity = match shape.extract_quantity(cod) {
            Some(q) => q,
            None => return Value::Undef,
        };
        let grid_count: usize = sf.axis_grids.iter().map(|g| g.len()).product();

        // Apply the per-grid-point projection to produce a scalar buffer.
        let mut scalar_data: Vec<f64> = Vec::with_capacity(grid_count);
        for i in 0..grid_count {
            let window = &sf.data[i * stride..i * stride + stride];
            scalar_data.push(projection.apply(window));
        }

        // Construct a per-case projected SampledField with stride-1 scalar
        // codomain. Grid metadata propagates unchanged from the input — only
        // the data buffer length changes (grid_count * stride → grid_count).
        let projected_sf = sf.with_data(sf.name.clone(), scalar_data);
        let projected_field = Value::Field {
            domain_type: dom.clone(),
            codomain_type: scalar_quantity,
            source: FieldSourceKind::Sampled,
            lambda: Arc::new(Value::SampledField(projected_sf)),
        };
        projected_map.insert(case_name.clone(), projected_field);
    }

    // Dispatch to envelope_reduce for the per-grid-point extremum across cases.
    // `find_min` selects the reduction direction: false → per-grid max (the
    // envelope_* helpers), true → per-grid min (the min direction of
    // min_max_stress). envelope_reduce enforces grid-equality (`metadata_matches`)
    // and the NaN-skip + total_cmp + first-occurrence-wins reduction discipline.
    envelope_reduce(&[Value::Map(projected_map)], find_min)
}

/// Extract a per-case Sampled `Field` from an `ElasticResult` instance,
/// validating the full silent-Undef contract for the three envelope helpers
/// (`envelope_von_mises`, `envelope_max_principal`,
/// `envelope_displacement_magnitude`).
///
/// Returns `Some((domain, codomain, sf))` when ALL of the following hold:
///   - `elastic_result` is `Value::Map` or `Value::StructureInstance`
///     (the ElasticResult struct shape — both the synthetic/fixture Map shape
///     and the real solve_load_cases StructureInstance shape are accepted)
///   - the container has the `field_name` key
///   - the value at that key is `Value::Field { source: Sampled, .. }`
///   - the Sampled lambda slot carries `Value::SampledField`
///   - `sf.data.len() == axis_grids product * expected_stride`
///     (the stride contract: stride 9 for 3×3 tensor codomain, stride 3
///     for 3-vector codomain — see `TensorShape::stride()`)
///
/// Returns `None` on any failure. Codomain shape (e.g. `Matrix3x3` vs
/// `Vector3`) is intentionally NOT checked here so the helper is reusable
/// across projections; the projection-specific `TensorShape::extract_quantity`
/// check happens at the call site.
///
/// The return tuple ordering `(dom, cod, sf)` matches `as_sampled_field`'s
/// `(&Type, &Type, &SampledField)` ordering, so callers that touch both
/// helpers can use the same destructuring shape and avoid foot-gun
/// reorderings.
fn extract_per_case_sampled_field<'a>(
    elastic_result: &'a Value,
    field_name: &str,
    expected_stride: usize,
) -> Option<(&'a Type, &'a Type, &'a SampledField)> {
    let field_val = case_field(elastic_result, field_name)?;
    let (dom, cod, sf) = as_sampled_field(field_val)?;
    let grid_count: usize = sf.axis_grids.iter().map(|g| g.len()).product();
    if sf.data.len() != grid_count * expected_stride {
        return None;
    }
    Some((dom, cod, sf))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use reify_core::{DimensionVector, Type};
    use reify_ir::Value;
    use reify_test_support::multi_case_result_value;

    use super::*;
    use crate::fea::eval_fea;
    use crate::fea::test_support::*;

    // ── envelope_von_mises round-trip ───────────────────────────────────────

    /// Hand-rolled 3×3 tensor row-major windows used by the round-trip tests.
    /// Tensor data layout: d[0]=σ_xx, d[1]=σ_xy, d[2]=σ_xz,
    ///                     d[3]=σ_yx, d[4]=σ_yy, d[5]=σ_yz,
    ///                     d[6]=σ_zx, d[7]=σ_zy, d[8]=σ_zz
    /// (matches the layout `analysis.rs::von_mises` expects.)
    /// Shared body for the Map-shape and SI-shape von_Mises envelope round-trip
    /// tests. `make_er(displacement, stress)` builds one per-case ElasticResult.
    ///
    /// 1-D 3-grid-point fixture: hand-crafted tensors with known closed-form vm
    /// (computed off-line — pins literals instead of re-implementing the formula):
    ///   Case A: P0 uniaxial 100→vm=100, P1 pure-shear 50→vm=50√3, P2 hydrostatic→vm=0
    ///   Case B: P0 hydrostatic→vm=0, P1 uniaxial 200→vm=200, P2 pure-shear 100→vm=100√3
    ///   Envelope: data=[100, 200, 100·√3]
    fn run_envelope_von_mises_two_case_round_trip(make_er: impl Fn(Value, Value) -> Value) {
        let axis = vec![0.0, 1.0, 2.0];
        let pressure = Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        };
        let tensor_codomain = Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(pressure.clone()),
        };
        let domain = Type::dimensionless_scalar();

        let a_tensors: Vec<[f64; 9]> = vec![
            [100.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], // P0 uniaxial σ_xx=100
            [0.0, 50.0, 0.0, 50.0, 0.0, 0.0, 0.0, 0.0, 0.0], // P1 pure shear σ_xy=50
            [200.0, 0.0, 0.0, 0.0, 200.0, 0.0, 0.0, 0.0, 200.0], // P2 hydrostatic 200
        ];
        let b_tensors: Vec<[f64; 9]> = vec![
            [50.0, 0.0, 0.0, 0.0, 50.0, 0.0, 0.0, 0.0, 50.0], // P0 hydrostatic 50
            [200.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],  // P1 uniaxial σ_xx=200
            [0.0, 100.0, 0.0, 100.0, 0.0, 0.0, 0.0, 0.0, 0.0], // P2 pure shear σ_xy=100
        ];

        let a_stress = wrap_sampled_field(
            make_sampled_tensor_3x3_1d("a_stress", axis.clone(), a_tensors.clone()),
            domain.clone(),
            tensor_codomain.clone(),
        );
        let b_stress = wrap_sampled_field(
            make_sampled_tensor_3x3_1d("b_stress", axis.clone(), b_tensors.clone()),
            domain.clone(),
            tensor_codomain.clone(),
        );

        // envelope_von_mises only inspects `stress`; displacement is a placeholder.
        let disp_placeholder = wrap_sampled_field(
            make_sampled_1d("disp", axis.clone(), vec![0.0, 0.0, 0.0]),
            domain.clone(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_er(disp_placeholder.clone(), a_stress);
        let case_b = make_er(disp_placeholder, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);

        let result = eval_fea("envelope_von_mises", &[mcr]).unwrap();
        let result_sf = extract_sampled(&result);

        // Hand-computed expected per-grid envelope (see doc comment above).
        // `3.0_f64.sqrt()` is the closed-form √3.
        let expected: [f64; 3] = [
            100.0,                  // max(vm_A=100, vm_B=0)
            200.0,                  // max(vm_A=50·√3, vm_B=200)
            100.0 * 3.0_f64.sqrt(), // max(vm_A=0, vm_B=100·√3)
        ];

        assert_eq!(
            result_sf.data.len(),
            axis.len(),
            "result must have one scalar per grid point"
        );
        for (i, (got, want)) in result_sf.data.iter().zip(expected.iter()).enumerate() {
            assert!(
                (got - want).abs() < 1e-6,
                "grid point {i}: got {got}, want {want} (envelope of per-case vm)"
            );
        }

        // Output codomain must be Pressure (same dimension as input tensor quantity).
        match &result {
            Value::Field { codomain_type, .. } => assert_eq!(*codomain_type, pressure),
            other => panic!("expected Value::Field, got {:?}", other),
        }
    }

    #[test]
    fn envelope_von_mises_two_case_round_trip_returns_per_grid_max_of_per_case_von_mises() {
        run_envelope_von_mises_two_case_round_trip(make_fixture_elastic_result_with_fields);
    }

    // ── min_max_stress (step-9 / step-10) ───────────────────────────────────
    //
    // `min_max_stress(mcr) -> Value::Map{"min" -> Field, "max" -> Field}` where,
    // per grid point, max = max-over-cases of the maximum-principal stress
    // (eigs[2]) and min = min-over-cases of the minimum-principal stress
    // (eigs[0]) — the canonical multi-load-case structural stress envelope.

    /// Shared body for the Map-shape and SI-shape min_max_stress tests. Diagonal
    /// per-case tensors make the eigenvalues exactly the (sorted) diagonal
    /// entries, so the expected min/max envelope is closed-form and exact.
    fn run_min_max_stress_two_case(make_er: impl Fn(Value, Value) -> Value) {
        let axis = vec![0.0, 1.0];
        let domain = Type::dimensionless_scalar();
        let pressure = Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        };
        let tensor_codomain = Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(pressure.clone()),
        };

        // Diagonal tensors → eigenvalues == sorted diagonal entries.
        let a_tensors: Vec<[f64; 9]> = vec![
            [100.0, 0.0, 0.0, 0.0, 50.0, 0.0, 0.0, 0.0, 10.0], // eigs [10, 50, 100]
            [-30.0, 0.0, 0.0, 0.0, 20.0, 0.0, 0.0, 0.0, 5.0],  // eigs [-30, 5, 20]
        ];
        let b_tensors: Vec<[f64; 9]> = vec![
            [80.0, 0.0, 0.0, 0.0, 60.0, 0.0, 0.0, 0.0, 40.0], // eigs [40, 60, 80]
            [0.0, 0.0, 0.0, 0.0, 100.0, 0.0, 0.0, 0.0, -50.0], // eigs [-50, 0, 100]
        ];

        let a_stress = wrap_sampled_field(
            make_sampled_tensor_3x3_1d("a_stress", axis.clone(), a_tensors),
            domain.clone(),
            tensor_codomain.clone(),
        );
        let b_stress = wrap_sampled_field(
            make_sampled_tensor_3x3_1d("b_stress", axis.clone(), b_tensors),
            domain.clone(),
            tensor_codomain,
        );
        let disp = wrap_sampled_field(
            make_sampled_1d("disp", axis.clone(), vec![0.0, 0.0]),
            domain.clone(),
            domain,
        );

        let case_a = make_er(disp.clone(), a_stress);
        let case_b = make_er(disp, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);

        let result = eval_fea("min_max_stress", &[mcr]).unwrap();
        let map = match &result {
            Value::Map(m) => m,
            other => panic!("expected Value::Map, got {:?}", other),
        };
        let min_f = map
            .get(&Value::String("min".to_string()))
            .expect("result must have 'min' key");
        let max_f = map
            .get(&Value::String("max".to_string()))
            .expect("result must have 'max' key");
        let min_sf = extract_sampled(min_f);
        let max_sf = extract_sampled(max_f);

        // min over cases of eigs[0]: P0 min(10,40)=10, P1 min(-30,-50)=-50.
        // max over cases of eigs[2]: P0 max(100,80)=100, P1 max(20,100)=100.
        let expected_min = [10.0, -50.0];
        let expected_max = [100.0, 100.0];
        assert!(
            approx_eq_slice(&min_sf.data, &expected_min, 1e-9),
            "min-principal envelope mismatch: got {:?}, want {:?}",
            min_sf.data,
            expected_min
        );
        assert!(
            approx_eq_slice(&max_sf.data, &expected_max, 1e-9),
            "max-principal envelope mismatch: got {:?}, want {:?}",
            max_sf.data,
            expected_max
        );

        // Both fields carry the Pressure codomain (same dimension as input).
        for f in [min_f, max_f] {
            match f {
                Value::Field { codomain_type, .. } => assert_eq!(*codomain_type, pressure),
                other => panic!("expected Value::Field, got {:?}", other),
            }
        }
    }

    /// RED before step-10: `min_max_stress` is not dispatched in `eval_fea`, so
    /// `eval_fea("min_max_stress", ..)` returns `None` and `.unwrap()` panics.
    #[test]
    fn min_max_stress_two_case_map_per_case() {
        run_min_max_stress_two_case(make_fixture_elastic_result_with_fields);
    }

    /// Same envelope over `Value::StructureInstance` per-case ElasticResults
    /// (the solve_load_cases runtime shape). RED before step-10.
    #[test]
    fn min_max_stress_two_case_structure_instance_per_case() {
        run_min_max_stress_two_case(make_elastic_result_si_with_fields);
    }

    /// All shape-failure modes collapse to `Value::Undef`. RED before step-10.
    #[test]
    fn min_max_stress_shape_failures_return_undef() {
        let grid = vec![0.0, 1.0];

        // arity != 1 (zero args, two args).
        assert!(eval_fea("min_max_stress", &[]).unwrap().is_undef());
        let good_mcr = multi_case_result_value(&[(
            "A",
            make_fixture_elastic_result_with_fields(
                make_valid_displacement_field_v3(&grid),
                make_valid_stress_field_3x3(&grid),
            ),
        )]);
        assert!(
            eval_fea("min_max_stress", &[good_mcr, Value::Real(1.0)])
                .unwrap()
                .is_undef()
        );
        // bad mcr (not a Map/StructureInstance MultiCaseResult).
        assert!(
            eval_fea("min_max_stress", &[Value::Real(1.0)])
                .unwrap()
                .is_undef()
        );
        // stress codomain not 3x3 (a Vector3 displacement field stands in for stress).
        let bad_stress_mcr = multi_case_result_value(&[(
            "A",
            make_fixture_elastic_result_with_fields(
                make_valid_displacement_field_v3(&grid),
                make_valid_displacement_field_v3(&grid),
            ),
        )]);
        assert!(
            eval_fea("min_max_stress", &[bad_stress_mcr])
                .unwrap()
                .is_undef()
        );
    }

    // ── envelope_max_principal round-trip ───────────────────────────────────

    /// Closed-form largest principal stress for a 3×3 symmetric stress
    /// window — duplicates the analysis.rs `compute_eigenvalues_3x3`
    /// computation independently so the round-trip test is independent
    /// of the implementation under test.
    ///
    /// For diagonal tensors (off-diagonal = 0) eigenvalues are exactly the
    /// diagonal entries — chosen on purpose to keep the expectation
    /// closed-form simple. For block-diagonal 2×2 tensors we use the
    /// quadratic-formula expression.
    fn max_principal_diagonal(d: &[f64; 9]) -> f64 {
        // Used by the test fixture below where every tensor is diagonal:
        // eigenvalues = (d[0], d[4], d[8]); max = max of those three.
        // (The general formula is not duplicated here — the test fixture
        // sticks to diagonal tensors so the expected output stays trivial.)
        let mut diag = [d[0], d[4], d[8]];
        diag.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        diag[2]
    }

    /// Shared body for the Map-shape and SI-shape max_principal envelope round-trip
    /// tests. `make_er(displacement, stress)` builds one per-case ElasticResult.
    ///
    /// Diagonal stress tensors — eigenvalues = diagonal entries exactly, giving
    /// closed-form max-principal = max(σ_xx, σ_yy, σ_zz):
    ///   Case A: P0→100, P1→80, P2→10  |  Case B: P0→200, P1→50, P2→150
    ///   Envelope: data=[200, 80, 150]
    fn run_envelope_max_principal_two_case_round_trip(make_er: impl Fn(Value, Value) -> Value) {
        let axis = vec![0.0, 1.0, 2.0];
        let pressure = Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        };
        let tensor_codomain = Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(pressure.clone()),
        };
        let domain = Type::dimensionless_scalar();

        let a_tensors: Vec<[f64; 9]> = vec![
            [100.0, 0.0, 0.0, 0.0, 50.0, 0.0, 0.0, 0.0, 20.0],
            [-30.0, 0.0, 0.0, 0.0, 80.0, 0.0, 0.0, 0.0, 60.0],
            [10.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 10.0],
        ];
        let b_tensors: Vec<[f64; 9]> = vec![
            [40.0, 0.0, 0.0, 0.0, 200.0, 0.0, 0.0, 0.0, 60.0],
            [50.0, 0.0, 0.0, 0.0, 50.0, 0.0, 0.0, 0.0, 50.0],
            [0.0, 0.0, 0.0, 0.0, -10.0, 0.0, 0.0, 0.0, 150.0],
        ];

        let a_stress = wrap_sampled_field(
            make_sampled_tensor_3x3_1d("a_stress", axis.clone(), a_tensors.clone()),
            domain.clone(),
            tensor_codomain.clone(),
        );
        let b_stress = wrap_sampled_field(
            make_sampled_tensor_3x3_1d("b_stress", axis.clone(), b_tensors.clone()),
            domain.clone(),
            tensor_codomain.clone(),
        );

        // envelope_max_principal only inspects `stress`; displacement is a placeholder.
        let disp_placeholder = wrap_sampled_field(
            make_sampled_1d("disp", axis.clone(), vec![0.0, 0.0, 0.0]),
            domain.clone(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_er(disp_placeholder.clone(), a_stress);
        let case_b = make_er(disp_placeholder, b_stress);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);

        let result = eval_fea("envelope_max_principal", &[mcr]).unwrap();
        let result_sf = extract_sampled(&result);

        // Independently compute expected per-grid envelope via max_principal_diagonal.
        let expected: Vec<f64> = (0..axis.len())
            .map(|i| {
                max_principal_diagonal(&a_tensors[i]).max(max_principal_diagonal(&b_tensors[i]))
            })
            .collect();

        assert_eq!(
            result_sf.data.len(),
            axis.len(),
            "result must have one scalar per grid point"
        );
        for (i, (got, want)) in result_sf.data.iter().zip(expected.iter()).enumerate() {
            assert!(
                (got - want).abs() < 1e-6,
                "grid point {i}: got {got}, want {want} (envelope of per-case max_principal)"
            );
        }

        // Output codomain must be Pressure (preserved from input tensor's quantity).
        match &result {
            Value::Field { codomain_type, .. } => assert_eq!(*codomain_type, pressure),
            other => panic!("expected Value::Field, got {:?}", other),
        }
    }

    #[test]
    fn envelope_max_principal_two_case_round_trip_returns_per_grid_max_of_per_case_max_eigenvalue()
    {
        run_envelope_max_principal_two_case_round_trip(make_fixture_elastic_result_with_fields);
    }

    // ── envelope_displacement_magnitude round-trip ──────────────────────────

    /// Closed-form Euclidean magnitude of a 3-vector window.
    /// Independently duplicates the per-grid-point projection used by
    /// `envelope_displacement_magnitude` so the round-trip test does not
    /// rely on the implementation under test.
    fn vector3_magnitude(v: &[f64; 3]) -> f64 {
        (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
    }

    /// Shared body for the Map-shape and SI-shape displacement-magnitude envelope
    /// round-trip tests. `make_er(displacement, stress)` builds one per-case
    /// ElasticResult.
    ///
    /// Hand-crafted vectors with known closed-form magnitudes:
    ///   Case A: P0=[3,4,0]→5, P1=[0,0,0]→0, P2=[1,1,1]→√3
    ///   Case B: P0=[0,0,0]→0, P1=[6,8,0]→10, P2=[2,0,0]→2
    ///   Envelope: data=[5, 10, 2]
    fn run_envelope_displacement_magnitude_two_case_round_trip(
        make_er: impl Fn(Value, Value) -> Value,
    ) {
        let axis = vec![0.0, 1.0, 2.0];
        let length = Type::Scalar {
            dimension: DimensionVector::LENGTH,
        };
        let vector_codomain = Type::Vector {
            n: 3,
            quantity: Box::new(length.clone()),
        };
        let domain = Type::dimensionless_scalar();

        let a_vectors: Vec<[f64; 3]> = vec![[3.0, 4.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
        let b_vectors: Vec<[f64; 3]> = vec![[0.0, 0.0, 0.0], [6.0, 8.0, 0.0], [2.0, 0.0, 0.0]];

        let a_disp = wrap_sampled_field(
            make_sampled_vector3_1d("a_disp", axis.clone(), a_vectors.clone()),
            domain.clone(),
            vector_codomain.clone(),
        );
        let b_disp = wrap_sampled_field(
            make_sampled_vector3_1d("b_disp", axis.clone(), b_vectors.clone()),
            domain.clone(),
            vector_codomain.clone(),
        );

        // envelope_displacement_magnitude only inspects `displacement`; stress is a placeholder.
        let stress_placeholder = wrap_sampled_field(
            make_sampled_1d("stress", axis.clone(), vec![0.0, 0.0, 0.0]),
            domain.clone(),
            Type::dimensionless_scalar(),
        );
        let case_a = make_er(a_disp, stress_placeholder.clone());
        let case_b = make_er(b_disp, stress_placeholder);
        let mcr = multi_case_result_value(&[("A", case_a), ("B", case_b)]);

        let result = eval_fea("envelope_displacement_magnitude", &[mcr]).unwrap();
        let result_sf = extract_sampled(&result);

        // Independently compute expected per-grid envelope via vector3_magnitude.
        let expected: Vec<f64> = (0..axis.len())
            .map(|i| vector3_magnitude(&a_vectors[i]).max(vector3_magnitude(&b_vectors[i])))
            .collect();

        assert_eq!(
            result_sf.data.len(),
            axis.len(),
            "result must have one scalar per grid point"
        );
        for (i, (got, want)) in result_sf.data.iter().zip(expected.iter()).enumerate() {
            assert!(
                (got - want).abs() < 1e-6,
                "grid point {i}: got {got}, want {want} (envelope of per-case magnitude)"
            );
        }

        // Output codomain must be Length (preserved from input vector's quantity).
        match &result {
            Value::Field { codomain_type, .. } => assert_eq!(*codomain_type, length),
            other => panic!("expected Value::Field, got {:?}", other),
        }
    }

    #[test]
    fn envelope_displacement_magnitude_two_case_round_trip_returns_per_grid_max_of_per_case_norm() {
        run_envelope_displacement_magnitude_two_case_round_trip(
            make_fixture_elastic_result_with_fields,
        );
    }

    // ── step-3: envelope_* accept per-case StructureInstance ─────────────────
    //
    // SI per-case ElasticResults (solve_load_cases shape) must produce the same
    // per-grid-maximum output as Map per-cases for the same fixture.
    // Each test delegates to the shared round-trip helper defined above.

    #[test]
    fn envelope_von_mises_structure_instance_per_case_returns_per_grid_max_not_undef() {
        run_envelope_von_mises_two_case_round_trip(make_elastic_result_si_with_fields);
    }

    #[test]
    fn envelope_max_principal_structure_instance_per_case_not_undef() {
        run_envelope_max_principal_two_case_round_trip(make_elastic_result_si_with_fields);
    }

    #[test]
    fn envelope_displacement_magnitude_structure_instance_per_case_not_undef() {
        run_envelope_displacement_magnitude_two_case_round_trip(
            make_elastic_result_si_with_fields,
        );
    }

    // ── envelope_{von_mises,max_principal,displacement_magnitude} negatives ─
    //
    // Argument-shape negatives for the three Tensor/Vector → scalar envelope
    // helpers. Each branch of the silent-Undef contract gets its own focused
    // test so a regression bisects directly to the failing rejection path
    // rather than reporting a generic bundled-test failure.
    //
    // Helpers below are parametric on:
    //   - `name`: the eval_fea dispatch name ("envelope_von_mises", etc.)
    //   - `field_name`: which per-case ElasticResult key to populate
    //     ("stress" for von_mises / max_principal, "displacement" for magnitude)
    //   - the expected codomain shape (3×3 matrix vs 3-vector) and stride (9 vs 3)
    //
    // Mirrors the existing `assert_zero_args_returns_undef` family at lines
    // 1683-1810 that parameterises over envelope_max / envelope_min.

    /// Build a 3x3 stress tensor field with the right codomain and a
    /// stride-9 buffer matching the given grid count. Used as the "valid
    /// other case" alongside an intentionally-bad case to exercise the
    /// per-case validation paths.
    fn make_valid_stress_field_3x3(grid: &[f64]) -> Value {
        let pressure = Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        };
        let tensor_codomain = Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(pressure),
        };
        // Diagonal identity tensors at every grid point — eigenvalues = (1,1,1),
        // vm = 0; arbitrary content since this case is the "valid other".
        let tensors: Vec<[f64; 9]> = grid
            .iter()
            .map(|_| [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0])
            .collect();
        wrap_sampled_field(
            make_sampled_tensor_3x3_1d("valid_stress", grid.to_vec(), tensors),
            Type::dimensionless_scalar(),
            tensor_codomain,
        )
    }

    /// Build a per-case ElasticResult Map populating only the requested
    /// field; siblings get Undef placeholders. Used by negative tests
    /// where we want to control exactly which field the validator sees.
    fn make_elastic_result_with_only_field(field_name: &str, field_val: Value) -> Value {
        let mut m = BTreeMap::new();
        m.insert(Value::String(field_name.to_string()), field_val);
        Value::Map(m)
    }

    fn assert_envelope_helper_zero_args_returns_undef(name: &str) {
        // arity must be exactly 1 (MultiCaseResult-shaped Map).
        assert!(eval_fea(name, &[]).unwrap().is_undef());
    }

    #[test]
    fn envelope_von_mises_zero_args_returns_undef() {
        assert_envelope_helper_zero_args_returns_undef("envelope_von_mises");
    }

    #[test]
    fn envelope_max_principal_zero_args_returns_undef() {
        assert_envelope_helper_zero_args_returns_undef("envelope_max_principal");
    }

    #[test]
    fn envelope_displacement_magnitude_zero_args_returns_undef() {
        assert_envelope_helper_zero_args_returns_undef("envelope_displacement_magnitude");
    }

    fn assert_envelope_helper_two_args_returns_undef(name: &str) {
        // arity must be exactly 1; an extra positional argument rejects.
        let mcr = multi_case_result_value(&[]);
        let extra = Value::Real(1.0);
        assert!(eval_fea(name, &[mcr, extra]).unwrap().is_undef());
    }

    #[test]
    fn envelope_von_mises_two_args_returns_undef() {
        assert_envelope_helper_two_args_returns_undef("envelope_von_mises");
    }

    #[test]
    fn envelope_max_principal_two_args_returns_undef() {
        assert_envelope_helper_two_args_returns_undef("envelope_max_principal");
    }

    #[test]
    fn envelope_displacement_magnitude_two_args_returns_undef() {
        assert_envelope_helper_two_args_returns_undef("envelope_displacement_magnitude");
    }

    fn assert_envelope_helper_non_map_arg_returns_undef(name: &str) {
        // First argument must be a Value::Map (the MultiCaseResult struct).
        assert!(eval_fea(name, &[Value::Real(1.0)]).unwrap().is_undef());
    }

    #[test]
    fn envelope_von_mises_non_map_arg_returns_undef() {
        assert_envelope_helper_non_map_arg_returns_undef("envelope_von_mises");
    }

    #[test]
    fn envelope_max_principal_non_map_arg_returns_undef() {
        assert_envelope_helper_non_map_arg_returns_undef("envelope_max_principal");
    }

    #[test]
    fn envelope_displacement_magnitude_non_map_arg_returns_undef() {
        assert_envelope_helper_non_map_arg_returns_undef("envelope_displacement_magnitude");
    }

    fn assert_envelope_helper_map_without_cases_field_returns_undef(name: &str) {
        // Outer Map must have a "cases" key (extract_cases_map enforces).
        let mut bad_outer = BTreeMap::new();
        bad_outer.insert(
            Value::String("not_cases".to_string()),
            Value::Map(BTreeMap::new()),
        );
        assert!(eval_fea(name, &[Value::Map(bad_outer)]).unwrap().is_undef());
    }

    #[test]
    fn envelope_von_mises_map_without_cases_field_returns_undef() {
        assert_envelope_helper_map_without_cases_field_returns_undef("envelope_von_mises");
    }

    #[test]
    fn envelope_max_principal_map_without_cases_field_returns_undef() {
        assert_envelope_helper_map_without_cases_field_returns_undef("envelope_max_principal");
    }

    #[test]
    fn envelope_displacement_magnitude_map_without_cases_field_returns_undef() {
        assert_envelope_helper_map_without_cases_field_returns_undef(
            "envelope_displacement_magnitude",
        );
    }

    fn assert_envelope_helper_cases_field_non_map_returns_undef(name: &str) {
        // "cases" key value must be a Value::Map (extract_cases_map enforces).
        let mut bad_outer = BTreeMap::new();
        bad_outer.insert(Value::String("cases".to_string()), Value::Real(7.0));
        assert!(eval_fea(name, &[Value::Map(bad_outer)]).unwrap().is_undef());
    }

    #[test]
    fn envelope_von_mises_cases_field_non_map_returns_undef() {
        assert_envelope_helper_cases_field_non_map_returns_undef("envelope_von_mises");
    }

    #[test]
    fn envelope_max_principal_cases_field_non_map_returns_undef() {
        assert_envelope_helper_cases_field_non_map_returns_undef("envelope_max_principal");
    }

    #[test]
    fn envelope_displacement_magnitude_cases_field_non_map_returns_undef() {
        assert_envelope_helper_cases_field_non_map_returns_undef("envelope_displacement_magnitude");
    }

    /// Per-case ElasticResult is missing the field that the helper reads.
    /// `present_field` is the unrelated field that exists on the case (so
    /// the case is a non-empty Map but lacks `expected_field_name`).
    fn assert_envelope_helper_per_case_missing_required_field_returns_undef(
        name: &str,
        expected_field_name: &str,
        present_field_name: &str,
        present_field_value: Value,
    ) {
        let bad_case = make_elastic_result_with_only_field(present_field_name, present_field_value);
        let mcr = multi_case_result_value(&[("A", bad_case)]);
        assert!(
            eval_fea(name, &[mcr]).unwrap().is_undef(),
            "{name} should return undef when per-case is missing required field \
             '{expected_field_name}' (case only carried '{present_field_name}')",
        );
    }

    #[test]
    fn envelope_von_mises_per_case_missing_stress_field_returns_undef() {
        let grid = vec![0.0, 1.0, 2.0];
        // ElasticResult with displacement only, no "stress" key.
        let disp_only = make_valid_displacement_field_v3(&grid);
        assert_envelope_helper_per_case_missing_required_field_returns_undef(
            "envelope_von_mises",
            "stress",
            "displacement",
            disp_only,
        );
    }

    #[test]
    fn envelope_max_principal_per_case_missing_stress_field_returns_undef() {
        let grid = vec![0.0, 1.0, 2.0];
        let disp_only = make_valid_displacement_field_v3(&grid);
        assert_envelope_helper_per_case_missing_required_field_returns_undef(
            "envelope_max_principal",
            "stress",
            "displacement",
            disp_only,
        );
    }

    #[test]
    fn envelope_displacement_magnitude_per_case_missing_displacement_field_returns_undef() {
        let grid = vec![0.0, 1.0, 2.0];
        // ElasticResult with stress only, no "displacement" key.
        let stress_only = make_valid_stress_field_3x3(&grid);
        assert_envelope_helper_per_case_missing_required_field_returns_undef(
            "envelope_displacement_magnitude",
            "displacement",
            "stress",
            stress_only,
        );
    }

    /// Per-case field has the right key but the wrong codomain shape — e.g.
    /// scalar Real codomain instead of Matrix<3,3,Pressure> for von_mises.
    fn assert_envelope_helper_per_case_field_wrong_codomain_returns_undef(
        name: &str,
        field_name: &str,
    ) {
        let grid = vec![0.0, 1.0, 2.0];
        // Build a Sampled Real-codomain field — wrong shape for any of the
        // three helpers (which need Matrix3x3 or Vector3 codomain).
        let bad_field = wrap_sampled_field(
            make_sampled_1d("bad", grid, vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let bad_case = make_elastic_result_with_only_field(field_name, bad_field);
        let mcr = multi_case_result_value(&[("A", bad_case)]);
        assert!(eval_fea(name, &[mcr]).unwrap().is_undef());
    }

    #[test]
    fn envelope_von_mises_per_case_field_wrong_codomain_returns_undef() {
        assert_envelope_helper_per_case_field_wrong_codomain_returns_undef(
            "envelope_von_mises",
            "stress",
        );
    }

    #[test]
    fn envelope_max_principal_per_case_field_wrong_codomain_returns_undef() {
        assert_envelope_helper_per_case_field_wrong_codomain_returns_undef(
            "envelope_max_principal",
            "stress",
        );
    }

    #[test]
    fn envelope_displacement_magnitude_per_case_field_wrong_codomain_returns_undef() {
        assert_envelope_helper_per_case_field_wrong_codomain_returns_undef(
            "envelope_displacement_magnitude",
            "displacement",
        );
    }

    /// Per-case field has the right codomain but the data buffer length
    /// violates the expected stride (data.len() != grid_count * stride).
    fn assert_envelope_helper_per_case_field_wrong_stride_returns_undef(
        name: &str,
        field_name: &str,
        expected_codomain: Type,
        bad_data_len: usize,
    ) {
        let grid = vec![0.0, 1.0, 2.0];
        // Construct a SampledField with the right codomain Type but a data
        // buffer whose length is off by one — should reject at the stride
        // check `data.len() != grid_count * stride`.
        let bad_data: Vec<f64> = (0..bad_data_len).map(|i| i as f64).collect();
        let bad_sf = make_sampled_1d("bad_stride", grid, bad_data);
        let bad_field = wrap_sampled_field(bad_sf, Type::dimensionless_scalar(), expected_codomain);
        let bad_case = make_elastic_result_with_only_field(field_name, bad_field);
        let mcr = multi_case_result_value(&[("A", bad_case)]);
        assert!(eval_fea(name, &[mcr]).unwrap().is_undef());
    }

    #[test]
    fn envelope_von_mises_per_case_field_wrong_stride_returns_undef() {
        // Matrix<3,3,Pressure> expects stride 9; supply a 10-float buffer
        // (not a multiple of 9 for grid_count=3).
        let pressure = Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        };
        let codomain = Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(pressure),
        };
        assert_envelope_helper_per_case_field_wrong_stride_returns_undef(
            "envelope_von_mises",
            "stress",
            codomain,
            10, // grid_count=3, stride=9 → expected len=27; 10 violates
        );
    }

    #[test]
    fn envelope_max_principal_per_case_field_wrong_stride_returns_undef() {
        let pressure = Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        };
        let codomain = Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(pressure),
        };
        assert_envelope_helper_per_case_field_wrong_stride_returns_undef(
            "envelope_max_principal",
            "stress",
            codomain,
            10,
        );
    }

    #[test]
    fn envelope_displacement_magnitude_per_case_field_wrong_stride_returns_undef() {
        // Vector<3,Length> expects stride 3; supply a 4-float buffer
        // (not a multiple of 3 for grid_count=3 — expected len=9; 4 violates).
        let length = Type::Scalar {
            dimension: DimensionVector::LENGTH,
        };
        let codomain = Type::Vector {
            n: 3,
            quantity: Box::new(length),
        };
        assert_envelope_helper_per_case_field_wrong_stride_returns_undef(
            "envelope_displacement_magnitude",
            "displacement",
            codomain,
            4,
        );
    }

    // ── TensorProjection::Magnitude precondition ─────────────────────────────

    /// In dev (debug_assertions on), calling Magnitude.apply on a window
    /// shorter than the stride-3 contract must panic with diagnostic
    /// context — mirrors the >= 9 asserts on compute_von_mises_3x3 /
    /// compute_eigenvalues_3x3 elsewhere in the file.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "at least 3 elements")]
    fn tensor_projection_magnitude_window_too_short_panics_in_dev() {
        let _ = TensorProjection::Magnitude.apply(&[1.0, 2.0]); // length 2 < 3
    }

    // ── step-3 (task θ): Kernel↔Sampled-encoding boundary contract ─────────
    // PRD §5 first bullet: div/gradient/curl Sampled fields round-trip through
    // extract_per_case_sampled_field with data.len()==grid_count*stride for
    // stride ∈ {1, 9, 3} AND codomain_type arity == stride.  Complements
    // β's reify-eval raw-data assertion (e2e_cantilever_gradient_curl_field_contract_and_identities)
    // giving the contract genuine two-way coverage (overlay G5).

    /// In-test arity helper: number of f64 scalars per grid node encoded in
    /// a Sampled field with this codomain type.
    ///   - Scalar (dimensioned/dimensionless) → 1
    ///   - Vector { n } → n
    ///   - Tensor { rank, n } → n^rank (rows-major square tensor)
    ///   - Matrix { m, n } → m * n
    ///   - any other type → 1 (unused in practice; prevents test panic)
    fn sampled_field_arity(codomain: &Type) -> usize {
        match codomain {
            Type::Scalar { .. } => 1,
            Type::Vector { n, .. } => *n,
            Type::Tensor { rank, n, .. } => n.pow(*rank as u32),
            Type::Matrix { m, n, .. } => m * n,
            _ => 1,
        }
    }

    /// Kernel↔Sampled-encoding boundary contract (PRD §5, task θ step-3).
    ///
    /// Builds a synthetic ElasticResult-shaped Value::Map on a 5-node Regular1D
    /// grid with three Sampled channels matching solver_elastic.ri's declared
    /// codomains:
    ///   - divergence  (stride 1, codomain = Real/dimensionless scalar)
    ///   - gradient    (stride 9, codomain = Tensor<2,3,Real>)
    ///   - curl        (stride 3, codomain = Vector3<Real>)
    ///
    /// Assertions:
    ///   (1) extract_per_case_sampled_field returns Some for each correct stride,
    ///       with data.len() == grid_count * stride.
    ///   (2) The returned codomain_type arity == stride for each channel.
    ///   (3) NEGATIVE: stride-mismatch and missing-field queries return None.
    #[test]
    fn kernel_sampled_encoding_boundary_contract_div_grad_curl() {
        // 5-node Regular1D grid (matches δ's proven make_1d_scalar(5,1.0,..) fixture).
        let axis: Vec<f64> = vec![0.0, 1.0, 2.0, 3.0, 4.0];
        let n = axis.len(); // 5

        // ── divergence channel: stride 1, codomain = Real (dimensionless scalar) ──
        let div_sf = make_sampled_1d(
            "divergence",
            axis.clone(),
            vec![0.1, 0.2, 0.3, 0.4, 0.5],
        );
        let div_field = wrap_sampled_field(
            div_sf,
            Type::point3(Type::length()),
            Type::dimensionless_scalar(),
        );

        // ── gradient channel: stride 9, codomain = Tensor<2,3,Real> ──────────────
        let grad_tensors: Vec<[f64; 9]> = (0..n)
            .map(|i| {
                let v = i as f64 * 0.1;
                [v, v, v, v, v, v, v, v, v]
            })
            .collect();
        let grad_sf = make_sampled_tensor_3x3_1d("gradient", axis.clone(), grad_tensors);
        let grad_field = wrap_sampled_field(
            grad_sf,
            Type::point3(Type::length()),
            Type::tensor(2, 3, Type::dimensionless_scalar()),
        );

        // ── curl channel: stride 3, codomain = Vector3<Real> ─────────────────────
        let curl_vecs: Vec<[f64; 3]> = (0..n)
            .map(|i| {
                let v = i as f64 * 0.01;
                [v, v, v]
            })
            .collect();
        let curl_sf = make_sampled_vector3_1d("curl", axis.clone(), curl_vecs);
        let curl_field = wrap_sampled_field(
            curl_sf,
            Type::point3(Type::length()),
            Type::vec3(Type::dimensionless_scalar()),
        );

        // Build a synthetic ElasticResult-shaped Value::Map (field-keyed by String).
        let result = make_envelope_map(&[
            ("divergence", div_field),
            ("gradient", grad_field),
            ("curl", curl_field),
        ]);

        // ── (1) stride-match: each extract_per_case_sampled_field returns Some ────
        let (_, div_cod_rt, div_sf_rt) =
            extract_per_case_sampled_field(&result, "divergence", 1)
                .expect("divergence stride-1 round-trip must succeed");
        let (_, grad_cod_rt, grad_sf_rt) =
            extract_per_case_sampled_field(&result, "gradient", 9)
                .expect("gradient stride-9 round-trip must succeed");
        let (_, curl_cod_rt, curl_sf_rt) =
            extract_per_case_sampled_field(&result, "curl", 3)
                .expect("curl stride-3 round-trip must succeed");

        // Verify data.len() == grid_count * stride for each channel.
        let grid_count: usize = div_sf_rt.axis_grids.iter().map(|g| g.len()).product();
        assert_eq!(
            div_sf_rt.data.len(),
            grid_count,
            "divergence data.len() must equal grid_count*1"
        );
        assert_eq!(
            grad_sf_rt.data.len(),
            grid_count * 9,
            "gradient data.len() must equal grid_count*9"
        );
        assert_eq!(
            curl_sf_rt.data.len(),
            grid_count * 3,
            "curl data.len() must equal grid_count*3"
        );

        // ── (2) codomain_type arity == stride ─────────────────────────────────────
        assert_eq!(
            sampled_field_arity(div_cod_rt),
            1,
            "divergence codomain arity must be 1 (stride 1)"
        );
        assert_eq!(
            sampled_field_arity(grad_cod_rt),
            9,
            "gradient codomain arity must be 9 (stride 9)"
        );
        assert_eq!(
            sampled_field_arity(curl_cod_rt),
            3,
            "curl codomain arity must be 3 (stride 3)"
        );

        // ── (3) negative: stride mismatch and missing field return None ───────────
        assert!(
            extract_per_case_sampled_field(&result, "divergence", 3).is_none(),
            "stride mismatch (divergence queried with stride 3) must return None"
        );
        assert!(
            extract_per_case_sampled_field(&result, "nonexistent_field", 1).is_none(),
            "missing field name must return None"
        );
    }
}
