//! Per-grid-point reductions across the case axis of a
//! `Map<String, Field<Point3, T : Ordered>>`: `envelope_reduce` behind
//! `envelope_max` / `envelope_min` (the extremum field) and
//! `envelope_argreduce` behind `envelope_argmax` / `envelope_argmin` (the
//! winning case name per grid point).
//!
//! # Per-index reduction invariants (mirrored)
//!
//! The per-grid-point reduction in `envelope_reduce` mirrors the
//! NaN-skip + `total_cmp` + first-occurrence-wins discipline documented
//! on `reify-expr::field_reductions::argmax_argmin_index` (around
//! line 198): non-finite values are skipped via `is_finite()`, extrema
//! are selected via IEEE 754 `total_cmp`, and the first finite case at
//! each index wins on ties (strict `is_lt`/`is_gt`, not `is_le`/`is_ge`).

use std::sync::Arc;

use reify_core::Type;
use reify_ir::{FieldSourceKind, SampledField, Value};

use super::grid::{as_sampled_field, metadata_matches};

/// Per-grid-point reduction across a `Map<String, Field<Point3, T>>` of
/// per-case Sampled fields. `find_min == false` selects the maximum;
/// `find_min == true` selects the minimum.
///
/// # Contract
///
/// **Input:** `args == [Value::Map(BTreeMap<Value::String, Value::Field>)]`
/// where each inner `Value::Field` is `source: Sampled` and carries a
/// `Value::SampledField` in its lambda slot. Domain `Point3`-shaped (any
/// arity 1–3 in practice — Regular1D / Regular2D / Regular3D) and any
/// `Ordered` codomain `T`.
///
/// **Output:** `Value::Field { source: Sampled, lambda: Arc(SampledField), .. }`
/// whose `data[i]` is the per-grid-point extremum across cases. Domain
/// and codomain types propagate unchanged from the validated reference.
///
/// # Semantics
///
/// 1. **Sampled-only staging.** Mirrors the staging policy of
///    `reify-expr::field_reductions` (#2913): FEA results land as
///    `FieldSourceKind::Sampled` via `engine_eval::elaborate_field`, so
///    the eager per-grid-point reduction is sufficient. Non-Sampled
///    sources (Analytical, Composed, Imported, derived wrappers) return
///    `Value::Undef` — the deferred path would require numerical
///    reduction across a Map of lambda-domains, out of scope.
///
/// 2. **Empty Map sanity.** An empty Map returns `Value::Undef` — there
///    is no reference case to validate against, and no per-case data to
///    reduce. Single-case Maps fall through to the same reduction loop
///    as N≥2 (the loop iterates once per case, so finite values flow
///    through unchanged) — this preserves Sampled-only enforcement and
///    yields a result with the canonical `name: "envelope"` regardless
///    of case count, avoiding the behaviour cliff a fast-path would
///    introduce in downstream tooling that keys off `SampledField.name`.
///
/// 3. **NaN-skip + `total_cmp` per index.** At each output index `i`:
///    non-finite values (`!is_finite()`, rejecting both NaN and ±∞) are
///    skipped; finite values fold into `best` via IEEE 754 `total_cmp`
///    with strict `is_lt`/`is_gt` so the first finite case wins on ties.
///    If no case at index `i` is finite, `data[i] = f64::NAN` so
///    downstream reductions can skip the index uniformly via the same
///    `is_finite()` discipline.
///
/// 4. **Strict grid-equality requirement.** All per-case Sampled fields
///    must share identical grid metadata (kind, axis_grids float-bits,
///    bounds_min/max float-bits, spacing float-bits, interpolation,
///    domain_type, codomain_type) — see `metadata_matches`. Mismatched
///    cases return `Value::Undef`. **User-facing implication:** if your
///    cases use different mesh sizes / element orders, the envelope
///    returns `Undef` — solve all cases on a common mesh first.
///    Cross-mesh resampling is out of scope for this primitive (PRD).
///
/// 5. **Silent-Undef diagnostics.** All failure modes (empty Map, type
///    mismatch, non-Sampled source, defective lambda slot, wrong arity,
///    non-Map argument) collapse to `Value::Undef`. Diagnostic emission
///    is deferred to PRD task #10 (Diagnostic mapping for multi-case-
///    specific failure modes); this matches the silent-Undef convention
///    shared with `analysis.rs` / `helpers::sanitize_value`.
pub(super) fn envelope_reduce(args: &[Value], find_min: bool) -> Value {
    // Argument-shape validation contract (pinned by
    // `envelope_max_argument_shape_negative_paths_return_undef`):
    //   1. arity must be exactly 1 (Map<String, Field>).
    //   2. args[0] must be `Value::Map(_)`.
    //   3. each Map value must be `Value::Field { source: Sampled, .. }`
    //      with `lambda.as_ref() == Value::SampledField(_)` — non-Field
    //      values, non-Sampled sources, and lambda-slot mismatches all
    //      reject to `Value::Undef` (defensive arms in the loops below
    //      mirror `field_reductions.rs:96-99`).
    if args.len() != 1 {
        return Value::Undef;
    }
    let map = match &args[0] {
        Value::Map(m) => m,
        _ => return Value::Undef,
    };

    // Empty Map → Undef. Diagnostic emission deferred to PRD task #10
    // (Diagnostic mapping for multi-case-specific failure modes); this
    // short-circuit matches the silent-Undef convention shared with
    // analysis.rs / sanitize_value.
    if map.is_empty() {
        return Value::Undef;
    }

    // No single-case fast path — single-case Maps fall through to the
    // multi-case reduction loop. This (a) enforces the Sampled-only
    // contract uniformly across N=1 and N>1 (a single-case Analytical /
    // Composed / Imported / derived Field rejects to Undef instead of
    // leaking through), and (b) gives the result a uniform
    // `name: "envelope"` regardless of case count — downstream tooling
    // that keys off `SampledField.name` (snapshot tests, viewer labels)
    // sees consistent output. The cost (one Vec<f64> clone) is
    // negligible compared to FEA solve cost.
    //
    // Capture the first case as the canonical reference for grid metadata
    // and per-case Sampled extraction.
    let mut iter = map.values();
    let first = iter.next();
    // Use as_sampled_field to extract the reference case; avoids duplicating
    // the three-level match pattern shared with linear_combine.
    let (ref_domain, ref_codomain, ref_sf): (&Type, &Type, &SampledField) = match first {
        Some(v) => match as_sampled_field(v) {
            Some(t) => t,
            // Defensive: non-Sampled source or Sampled with non-SampledField lambda.
            None => return Value::Undef,
        },
        // Empty Map (already guarded above, but kept for exhaustiveness).
        None => return Value::Undef,
    };

    // Collect per-case data slices, validating metadata equality with
    // the reference along the way. Mismatched grids/types → Undef.
    let mut cases_data: Vec<&[f64]> = Vec::with_capacity(map.len());
    cases_data.push(&ref_sf.data);
    for v in iter {
        let (dom, cod, sf) = match as_sampled_field(v) {
            Some(t) => t,
            None => return Value::Undef,
        };
        if !metadata_matches(ref_sf, sf, ref_domain, ref_codomain, dom, cod) {
            return Value::Undef;
        }
        cases_data.push(&sf.data);
    }

    // Per-grid-point reduction: NaN-skip + total_cmp + first-occurrence-wins.
    //
    // Iteration order: outer over cases, inner over indices (zipped). This
    // (a) lets the compiler vectorise the inner loop — sequential reads
    // from one slice and one shared output vec, no per-index Option<f64>
    // setup — and (b) eliminates the per-access bounds checks: the slices
    // are equal-length (validated by `metadata_matches`), so `iter_mut()
    // .zip(slice.iter())` rides on the iterator's bounds-check-free path.
    //
    // The NaN-as-sentinel encoding: `out_data` is initialised to NaN at
    // every index. Since we only ever write finite values (after the
    // `is_finite` skip), `out.is_finite()` cleanly doubles as the
    // "we've seen a finite value at index i before" predicate. Indices
    // where no case had a finite value retain the NaN sentinel — pinned
    // by `envelope_{max,min}_all_nan_at_index_yields_nan`. The sentinel
    // lets downstream `max(envelope_max(...))` skip the index uniformly
    // via the same `is_finite()` discipline.
    //
    // Per-index protocol:
    //   1. Skip non-finite cases via `is_finite()` (rejects both NaN and
    //      ±∞, matching `sanitize_value`'s discipline).
    //   2. First finite at index `i` initialises `out` (no comparison).
    //   3. Subsequent finites compare against `out` via IEEE 754
    //      `total_cmp` with strict `is_lt`/`is_gt` so the first finite
    //      case wins on ties.
    let n = ref_sf.data.len();
    let mut out_data: Vec<f64> = vec![f64::NAN; n];
    for slice in &cases_data {
        for (out, &v) in out_data.iter_mut().zip(slice.iter()) {
            if !v.is_finite() {
                continue;
            }
            if !out.is_finite() {
                // First finite at this index — initialise without compare.
                *out = v;
            } else {
                let cmp = v.total_cmp(out);
                let take = if find_min { cmp.is_lt() } else { cmp.is_gt() };
                if take {
                    *out = v;
                }
            }
        }
    }

    let result_sf = ref_sf.with_data("envelope", out_data);

    // codomain_type and domain_type are propagated unchanged from the
    // validated reference case — pinned by
    // `envelope_max_pressure_codomain_preserves_dimension`. Future
    // refactors must NOT silently rewrap (e.g. coerce to Type::dimensionless_scalar()) or
    // a Pressure-codomain envelope would be incompatible with downstream
    // dimensional comparisons (`max(envelope) < yield_stress`).
    Value::Field {
        domain_type: ref_domain.clone(),
        codomain_type: ref_codomain.clone(),
        source: FieldSourceKind::Sampled,
        lambda: Arc::new(Value::SampledField(result_sf)),
    }
}

/// Per-grid-point case-identity reduction: for each index, reports which load
/// case produced the per-point extremum (max when `find_min = false`, min when
/// `find_min = true`).
///
/// # Input
///
/// `args == [Map<String, Field<Point3, T>>]` — a single `Value::Map` whose
/// keys are case names (`Value::String`) and whose values are `Value::Field`
/// with `source: Sampled` and a `Value::SampledField` in the lambda slot.
/// All per-case fields must share the same grid metadata (kind, axis_grids,
/// bounds, spacing, interpolation, data length, domain type, codomain type).
///
/// # Output
///
/// `Value::List<Value::String>` parallel (row-major) to the grid, one
/// winning case name per grid point. Indices where no case has a finite
/// value yield `Value::Undef` (the categorical companion to
/// `envelope_reduce`'s NaN sentinel).
///
/// # Reduction discipline
///
/// BTreeMap lexicographic key iteration, per-index NaN-skip (`is_finite()`),
/// IEEE-754 `total_cmp`, STRICT `is_gt`/`is_lt` first-occurrence-wins, with
/// first-finite-init seeding. On an exact tie the first finite case
/// (lexicographically-first iterated key) wins; all-NaN index yields
/// `Value::Undef`. Identical to `envelope_reduce` and `argmax_argmin_index`.
///
/// # Silent-Undef contract (mirrors `envelope_reduce`)
///
/// Returns `Value::Undef` on any shape failure:
///   - arity != 1
///   - args[0] is not `Value::Map`
///   - empty Map
///   - any Map key is not `Value::String`
///   - any Map value is not a Sampled `Value::Field` with a `SampledField` lambda
///   - any non-reference case metadata does not match the reference
pub(super) fn envelope_argreduce(args: &[Value], find_min: bool) -> Value {
    // Arity check
    if args.len() != 1 {
        return Value::Undef;
    }
    let map = match &args[0] {
        Value::Map(m) => m,
        _ => return Value::Undef,
    };

    if map.is_empty() {
        return Value::Undef;
    }

    // Collect (name, &SampledField) pairs in BTreeMap lexicographic order.
    // A non-String key or non-Sampled value → Undef.
    let mut cases: Vec<(&str, &[f64])> = Vec::with_capacity(map.len());
    let mut ref_sf_opt: Option<&SampledField> = None;
    let mut ref_domain_opt: Option<&Type> = None;
    let mut ref_codomain_opt: Option<&Type> = None;

    for (k, v) in map.iter() {
        let name = match k {
            Value::String(s) => s.as_str(),
            _ => return Value::Undef,
        };
        let (dom, cod, sf) = match as_sampled_field(v) {
            Some(t) => t,
            None => return Value::Undef,
        };
        if let Some(ref_sf) = ref_sf_opt {
            // Reject mismatched grids/types — identical to envelope_reduce (fea.rs:1604).
            if !metadata_matches(
                ref_sf,
                sf,
                ref_domain_opt.unwrap(),
                ref_codomain_opt.unwrap(),
                dom,
                cod,
            ) {
                return Value::Undef;
            }
        } else {
            ref_sf_opt = Some(sf);
            ref_domain_opt = Some(dom);
            ref_codomain_opt = Some(cod);
        }
        cases.push((name, &sf.data));
    }

    let ref_sf = ref_sf_opt.unwrap();
    let n = ref_sf.data.len();

    // Per-grid-point winner scan.
    // winners[i]  = Some(case_index) of the current best, or None (no finite seen).
    // best_val[i] = the value of the current winner at index i.
    //               Kept in a separate sequential buffer so the inner comparison
    //               reads best_val[i] (sequential, cache-friendly) rather than
    //               cases[prev_c].1[i] (random-slice access across case buffers,
    //               cache-hostile on large grids × many cases).
    let mut winners: Vec<Option<usize>> = vec![None; n];
    let mut best_val: Vec<f64> = vec![f64::NAN; n];

    for (c, (_name, slice)) in cases.iter().enumerate() {
        for (i, &v) in slice.iter().enumerate() {
            if !v.is_finite() {
                continue;
            }
            match winners[i] {
                None => {
                    // First finite at this index — seed without compare.
                    winners[i] = Some(c);
                    best_val[i] = v;
                }
                Some(_prev_c) => {
                    let cmp = v.total_cmp(&best_val[i]);
                    // Strict first-occurrence-wins: is_gt for argmax, is_lt for argmin.
                    // Mirrors envelope_reduce (fea.rs:1647) and argmax_argmin_index.
                    // On equal total_cmp the existing winner is kept — combined with
                    // BTreeMap lex-order iteration this yields deterministic lex-first
                    // tie-break, pinned by envelope_argmax_tie_breaks_to_lex_first_case.
                    let take = if find_min { cmp.is_lt() } else { cmp.is_gt() };
                    if take {
                        winners[i] = Some(c);
                        best_val[i] = v;
                    }
                }
            }
        }
    }

    // Build output List<String|Undef> parallel to the grid.
    let list: Vec<Value> = winners
        .into_iter()
        .map(|w| match w {
            Some(c) => Value::String(cases[c].0.to_string()),
            None => Value::Undef,
        })
        .collect();

    Value::List(list)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use reify_core::{DimensionVector, Type};
    use reify_ir::{FieldSourceKind, InterpolationKind, SampledField, SampledGridKind, Value};

    use crate::fea::eval_fea;
    use crate::fea::test_support::*;

    // ── test helpers ────────────────────────────────────────────────────────

    /// Construct a 2-D `SampledField` from per-axis grid coords and data
    /// (axis-0 outermost, row-major).
    fn make_sampled_2d(
        name: &str,
        axis0: Vec<f64>,
        axis1: Vec<f64>,
        data: Vec<f64>,
    ) -> SampledField {
        let bounds_min = vec![
            *axis0.first().expect("axis0 must be non-empty"),
            *axis1.first().expect("axis1 must be non-empty"),
        ];
        let bounds_max = vec![
            *axis0.last().expect("axis0 must be non-empty"),
            *axis1.last().expect("axis1 must be non-empty"),
        ];
        let spacing = vec![
            if axis0.len() >= 2 {
                axis0[1] - axis0[0]
            } else {
                1.0
            },
            if axis1.len() >= 2 {
                axis1[1] - axis1[0]
            } else {
                1.0
            },
        ];
        SampledField {
            name: name.to_string(),
            kind: SampledGridKind::Regular2D,
            bounds_min,
            bounds_max,
            spacing,
            axis_grids: vec![axis0, axis1],
            interpolation: InterpolationKind::Linear,
            data,
            oob_emitted: AtomicBool::new(false),
        }
    }

    /// Construct a 3-D `SampledField` from per-axis grid coords and data
    /// (axis-0 outermost, row-major: `data[i0*s1*s2 + i1*s2 + i2]`).
    fn make_sampled_3d(
        name: &str,
        axis0: Vec<f64>,
        axis1: Vec<f64>,
        axis2: Vec<f64>,
        data: Vec<f64>,
    ) -> SampledField {
        let bounds_min = vec![
            *axis0.first().expect("axis0 must be non-empty"),
            *axis1.first().expect("axis1 must be non-empty"),
            *axis2.first().expect("axis2 must be non-empty"),
        ];
        let bounds_max = vec![
            *axis0.last().expect("axis0 must be non-empty"),
            *axis1.last().expect("axis1 must be non-empty"),
            *axis2.last().expect("axis2 must be non-empty"),
        ];
        let spacing = vec![
            if axis0.len() >= 2 {
                axis0[1] - axis0[0]
            } else {
                1.0
            },
            if axis1.len() >= 2 {
                axis1[1] - axis1[0]
            } else {
                1.0
            },
            if axis2.len() >= 2 {
                axis2[1] - axis2[0]
            } else {
                1.0
            },
        ];
        SampledField {
            name: name.to_string(),
            kind: SampledGridKind::Regular3D,
            bounds_min,
            bounds_max,
            spacing,
            axis_grids: vec![axis0, axis1, axis2],
            interpolation: InterpolationKind::Linear,
            data,
            oob_emitted: AtomicBool::new(false),
        }
    }

    // ── envelope_argmax / envelope_argmin basic reduction ───────────────────

    #[test]
    fn envelope_argmax_two_case_returns_winning_case_name_list() {
        // Two cases with 3 grid points each.
        //   idx0: max(1,3) = 3 → "b"
        //   idx1: max(5,2) = 5 → "a"
        //   idx2: max(3,4) = 4 → "b"
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, 5.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![3.0, 2.0, 4.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_argmax", &[map]).unwrap();
        let expected = Value::List(vec![
            Value::String("b".to_string()),
            Value::String("a".to_string()),
            Value::String("b".to_string()),
        ]);
        assert_eq!(result, expected, "envelope_argmax should return the winning case name per grid point");
    }

    #[test]
    fn envelope_argmin_two_case_returns_winning_case_name_list() {
        // Same fixture as argmax but asserting argmin winners.
        //   idx0: min(1,3) = 1 → "a"
        //   idx1: min(5,2) = 2 → "b"
        //   idx2: min(3,4) = 3 → "a"
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, 5.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![3.0, 2.0, 4.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_argmin", &[map]).unwrap();
        let expected = Value::List(vec![
            Value::String("a".to_string()),
            Value::String("b".to_string()),
            Value::String("a".to_string()),
        ]);
        assert_eq!(result, expected, "envelope_argmin should return the winning case name per grid point");
    }

    // ── envelope_argmax negative paths ─────────────────────────────────────

    #[test]
    fn envelope_argmax_negative_paths_return_undef() {
        // Covers the full silent-Undef contract.
        // Cases 1–5 pass from the step-2 skeleton + step-4 as_sampled_field guard.
        // Case 6 (grid mismatch) FAILS at this step because step-4 does not call
        // metadata_matches; added in step-8.

        let axis = vec![0.0, 1.0, 2.0];
        let valid_field = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );

        // 1. arity 0
        assert!(eval_fea("envelope_argmax", &[]).unwrap().is_undef(), "arity 0");

        // 2. arity 2
        let map2 = make_envelope_map(&[("a", valid_field.clone())]);
        assert!(
            eval_fea("envelope_argmax", &[map2, Value::Real(1.0)]).unwrap().is_undef(),
            "arity 2"
        );

        // 3. non-Map arg
        assert!(
            eval_fea("envelope_argmax", &[Value::Real(1.0)]).unwrap().is_undef(),
            "non-Map arg"
        );

        // 4. empty Map
        let empty_map = Value::Map(BTreeMap::new());
        assert!(
            eval_fea("envelope_argmax", &[empty_map]).unwrap().is_undef(),
            "empty Map"
        );

        // 5. Analytical (non-Sampled) source in the Map
        let analytical = Value::Field {
            domain_type: Type::dimensionless_scalar(),
            codomain_type: Type::dimensionless_scalar(),
            source: FieldSourceKind::Analytical,
            lambda: Arc::new(Value::Undef),
        };
        let map_with_analytical = make_envelope_map(&[("a", valid_field.clone()), ("b", analytical)]);
        assert!(
            eval_fea("envelope_argmax", &[map_with_analytical]).unwrap().is_undef(),
            "Analytical source"
        );

        // 6. Grid mismatch: case "b" has a different axis length (4) vs case "a" (3)
        let case_b_mismatch = wrap_sampled_field(
            make_sampled_1d("b", vec![0.0, 1.0, 2.0, 3.0], vec![1.0, 2.0, 3.0, 4.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map_mismatch = make_envelope_map(&[("a", valid_field.clone()), ("b", case_b_mismatch)]);
        assert!(
            eval_fea("envelope_argmax", &[map_mismatch]).unwrap().is_undef(),
            "grid axis length mismatch"
        );
    }

    // ── envelope_argmax NaN / all-NaN behaviour ─────────────────────────────

    #[test]
    fn envelope_argmax_skips_nan_winner_is_first_finite_case() {
        // idx0: "a" is NaN, "b"=3.0 finite → winner is "b"
        // idx1: "a"=5.0, "b"=2.0 → winner is "a" (5 > 2)
        let axis = vec![0.0, 1.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![f64::NAN, 5.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![3.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_argmax", &[map]).unwrap();
        let expected = Value::List(vec![
            Value::String("b".to_string()),
            Value::String("a".to_string()),
        ]);
        assert_eq!(result, expected, "NaN case must not win; first finite case seeds winner");
    }

    #[test]
    fn envelope_argmax_all_nan_index_yields_undef_element() {
        // idx0: both NaN → Value::Undef
        // idx1: "a"=1.0, "b"=2.0 → winner is "b"
        let axis = vec![0.0, 1.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![f64::NAN, 1.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![f64::NAN, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_argmax", &[map]).unwrap();
        let expected = Value::List(vec![Value::Undef, Value::String("b".to_string())]);
        assert_eq!(result, expected, "all-NaN index must yield Value::Undef element");
    }

    // ── tie-break: lex-first wins ───────────────────────────────────────────

    #[test]
    fn envelope_argmax_tie_breaks_to_lex_first_case() {
        let axis = vec![0.0, 1.0, 2.0];

        // (a) Identical data — every index is a true total_cmp-Equal tie.
        // BTreeMap iterates "alpha" before "beta" (lex order), so "alpha" must
        // win every index under strict first-occurrence-wins.
        let alpha = wrap_sampled_field(
            make_sampled_1d("alpha", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let beta = wrap_sampled_field(
            make_sampled_1d("beta", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map_identical = make_envelope_map(&[("alpha", alpha), ("beta", beta)]);
        let result_identical = eval_fea("envelope_argmax", &[map_identical]).unwrap();
        let expected_identical = Value::List(vec![
            Value::String("alpha".to_string()),
            Value::String("alpha".to_string()),
            Value::String("alpha".to_string()),
        ]);
        assert_eq!(result_identical, expected_identical,
            "argmax: identical data — lex-first case 'alpha' must win every index");

        // (b) Signed-zero: under total_cmp, +0.0 > -0.0.
        // "a"=[+0.0, -0.0], "b"=[-0.0, +0.0] → argmax: [+0.0→"a", +0.0→"b"]
        let a_sz = wrap_sampled_field(
            make_sampled_1d("a", axis[..2].to_vec(), vec![0.0, -0.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_sz = wrap_sampled_field(
            make_sampled_1d("b", axis[..2].to_vec(), vec![-0.0, 0.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map_sz = make_envelope_map(&[("a", a_sz), ("b", b_sz)]);
        let result_sz = eval_fea("envelope_argmax", &[map_sz]).unwrap();
        let expected_sz = Value::List(vec![
            Value::String("a".to_string()),  // +0.0 > -0.0 under total_cmp
            Value::String("b".to_string()),
        ]);
        assert_eq!(result_sz, expected_sz,
            "argmax signed-zero: +0.0 > -0.0 under total_cmp");
    }

    #[test]
    fn envelope_argmin_tie_breaks_to_lex_first_case() {
        let axis = vec![0.0, 1.0, 2.0];

        // (a) Identical data — every index is a true total_cmp-Equal tie.
        // "alpha" wins every index (lex-first).
        let alpha = wrap_sampled_field(
            make_sampled_1d("alpha", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let beta = wrap_sampled_field(
            make_sampled_1d("beta", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map_identical = make_envelope_map(&[("alpha", alpha), ("beta", beta)]);
        let result_identical = eval_fea("envelope_argmin", &[map_identical]).unwrap();
        let expected_identical = Value::List(vec![
            Value::String("alpha".to_string()),
            Value::String("alpha".to_string()),
            Value::String("alpha".to_string()),
        ]);
        assert_eq!(result_identical, expected_identical,
            "argmin: identical data — lex-first case 'alpha' must win every index");

        // (b) Signed-zero: under total_cmp, -0.0 < +0.0.
        // "a"=[+0.0, -0.0], "b"=[-0.0, +0.0] → argmin: [-0.0→"b", -0.0→"a"]
        let a_sz = wrap_sampled_field(
            make_sampled_1d("a", axis[..2].to_vec(), vec![0.0, -0.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let b_sz = wrap_sampled_field(
            make_sampled_1d("b", axis[..2].to_vec(), vec![-0.0, 0.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map_sz = make_envelope_map(&[("a", a_sz), ("b", b_sz)]);
        let result_sz = eval_fea("envelope_argmin", &[map_sz]).unwrap();
        let expected_sz = Value::List(vec![
            Value::String("b".to_string()),  // -0.0 < +0.0 under total_cmp
            Value::String("a".to_string()),
        ]);
        assert_eq!(result_sz, expected_sz,
            "argmin signed-zero: -0.0 < +0.0 under total_cmp");
    }

    // ── single-case behaviour ───────────────────────────────────────────────

    #[test]
    fn envelope_max_single_case_yields_envelope_named_copy() {
        // Single-case Map flows through the same reduction loop as N>=2.
        // Finite values pass through unchanged; the result gets the
        // canonical "envelope" name regardless of case count (no
        // behaviour cliff for downstream tooling that keys off
        // SampledField.name).
        let axis = vec![0.0, 1.0, 2.0, 3.0, 4.0];
        let data = vec![1.0, 5.0, 3.0, 4.0, 2.0];
        let sf = make_sampled_1d("f", axis.clone(), data.clone());
        let field = wrap_sampled_field(sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());
        let map = make_envelope_map(&[("only", field)]);

        let result = eval_fea("envelope_max", &[map]).unwrap();
        let result_sf = extract_sampled(&result);

        assert_eq!(result_sf.name, "envelope");
        assert_eq!(result_sf.data, data);
        assert_eq!(result_sf.axis_grids, vec![axis]);
        assert_eq!(result_sf.kind, SampledGridKind::Regular1D);
    }

    #[test]
    fn envelope_min_single_case_yields_envelope_named_copy() {
        let axis = vec![0.0, 1.0, 2.0, 3.0, 4.0];
        let data = vec![1.0, 5.0, 3.0, 4.0, 2.0];
        let sf = make_sampled_1d("f", axis.clone(), data.clone());
        let field = wrap_sampled_field(sf, Type::dimensionless_scalar(), Type::dimensionless_scalar());
        let map = make_envelope_map(&[("only", field)]);

        let result = eval_fea("envelope_min", &[map]).unwrap();
        let result_sf = extract_sampled(&result);

        assert_eq!(result_sf.name, "envelope");
        assert_eq!(result_sf.data, data);
    }

    #[test]
    fn envelope_max_single_case_analytical_source_returns_undef() {
        // Sampled-only contract applies uniformly across N=1 and N>1.
        // A single-case Analytical (or any non-Sampled-source) Field
        // must reject to Undef rather than leaking through unchanged.
        let analytical = Value::Field {
            domain_type: Type::dimensionless_scalar(),
            codomain_type: Type::dimensionless_scalar(),
            source: FieldSourceKind::Analytical,
            lambda: Arc::new(Value::Undef),
        };
        let map = make_envelope_map(&[("only", analytical)]);
        assert!(eval_fea("envelope_max", &[map]).unwrap().is_undef());
    }

    // ── two-case per-grid-point reductions ──────────────────────────────────

    #[test]
    fn envelope_max_two_sampled_real_codomain_returns_per_grid_max() {
        let axis = vec![0.0, 1.0, 2.0, 3.0, 4.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, 5.0, 3.0, 4.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![3.0, 2.0, 4.0, 1.0, 5.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_max", &[map]).unwrap();
        let sf = extract_sampled(&result);

        assert_eq!(sf.kind, SampledGridKind::Regular1D);
        assert_eq!(sf.axis_grids, vec![axis.clone()]);
        assert_eq!(sf.bounds_min, vec![0.0]);
        assert_eq!(sf.bounds_max, vec![4.0]);
        assert_eq!(sf.spacing, vec![1.0]);
        assert_eq!(sf.interpolation, InterpolationKind::Linear);
        assert_eq!(sf.data, vec![3.0, 5.0, 4.0, 4.0, 5.0]);

        // Outer Value::Field domain/codomain types are propagated unchanged.
        match &result {
            Value::Field {
                domain_type,
                codomain_type,
                source,
                ..
            } => {
                assert_eq!(*domain_type, Type::dimensionless_scalar());
                assert_eq!(*codomain_type, Type::dimensionless_scalar());
                assert!(matches!(source, FieldSourceKind::Sampled));
            }
            other => panic!("expected Value::Field, got {:?}", other),
        }
    }

    #[test]
    fn envelope_min_two_sampled_real_codomain_returns_per_grid_min() {
        let axis = vec![0.0, 1.0, 2.0, 3.0, 4.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, 5.0, 3.0, 4.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![3.0, 2.0, 4.0, 1.0, 5.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_min", &[map]).unwrap();
        let sf = extract_sampled(&result);

        assert_eq!(sf.data, vec![1.0, 2.0, 3.0, 1.0, 2.0]);
        assert_eq!(sf.axis_grids, vec![axis]);
        assert_eq!(sf.kind, SampledGridKind::Regular1D);
    }

    // ── codomain dimension preservation ─────────────────────────────────────

    #[test]
    fn envelope_max_pressure_codomain_preserves_dimension() {
        let axis = vec![0.0, 1.0, 2.0];
        let pressure = Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        };
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![100e6, 250e6, 180e6]),
            Type::dimensionless_scalar(),
            pressure.clone(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![150e6, 200e6, 220e6]),
            Type::dimensionless_scalar(),
            pressure.clone(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_max", &[map]).unwrap();

        // The reduction must NOT drop or rewrite codomain_type — it lives on
        // the outer Value::Field and should propagate from the reference case.
        match &result {
            Value::Field { codomain_type, .. } => assert_eq!(*codomain_type, pressure),
            other => panic!("expected Value::Field, got {:?}", other),
        }

        // And the per-index data is still correctly reduced.
        let sf = extract_sampled(&result);
        assert_eq!(sf.data, vec![150e6, 250e6, 220e6]);
    }

    // ── NaN / non-finite per-index handling ─────────────────────────────────

    #[test]
    fn envelope_max_skips_nan_per_index() {
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, f64::NAN, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![f64::NAN, 5.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_max", &[map]).unwrap();
        let sf = extract_sampled(&result);

        // NaN-skip per index → only finite entries participate.
        assert_eq!(sf.data, vec![1.0, 5.0, 3.0]);
    }

    #[test]
    fn envelope_min_skips_nan_per_index() {
        // Mirrors envelope_max_skips_nan_per_index for the find_min path.
        // Same NaN-skip semantics must apply — this pins that find_min
        // doesn't accidentally treat NaN as a participating value (e.g.,
        // by selecting it via partial_cmp behaviour).
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, f64::NAN, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![f64::NAN, 5.0, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_min", &[map]).unwrap();
        let sf = extract_sampled(&result);

        // Per-index min over finite values only: index 0 = min(1.0) = 1.0;
        // index 1 = min(5.0) = 5.0; index 2 = min(3.0, 2.0) = 2.0.
        assert_eq!(sf.data, vec![1.0, 5.0, 2.0]);
    }

    #[test]
    fn envelope_min_all_nan_at_index_yields_nan() {
        // Mirrors envelope_max_all_nan_at_index_yields_nan for find_min.
        // At index 1, case_a=NaN and case_b=+Inf — both non-finite. The
        // result must materialise the all-non-finite NaN sentinel
        // regardless of which extremum (max/min) is requested.
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, f64::NAN, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![3.0, f64::INFINITY, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_min", &[map]).unwrap();
        let sf = extract_sampled(&result);

        assert_eq!(sf.data[0], 1.0);
        assert!(
            sf.data[1].is_nan(),
            "expected NaN at index 1, got {}",
            sf.data[1]
        );
        assert_eq!(sf.data[2], 2.0);
    }

    #[test]
    fn envelope_max_signed_zero_pins_total_cmp_adoption() {
        // Pins three observable properties of envelope_reduce (find_max path):
        //   1. `total_cmp` adoption: under `partial_cmp`, ±0.0 compare as
        //      Equal, so a `partial_cmp + is_gt` regression always picks
        //      case_a and a `partial_cmp + is_ge` regression always picks
        //      case_b — both yield mixed-sign outputs that fail this test.
        //   2. First-finite-init (weakly): a regression that *replaces* the
        //      accumulator with each successive case AND skips the comparison
        //      leg would bleed case_b's signs through at indices where it
        //      differs — but a "wrong-seed-then-still-compare" regression
        //      passes, because the comparison leg resolves the correct sign
        //      regardless. Robust first-occurrence pinning is provided by the
        //      case-identity tests (see "Strong first-occurrence-wins coverage" below).
        //   3. Comparison direction (`v.total_cmp(out)` for max): a swapped
        //      direction would apply find_min semantics and yield -0.0 everywhere.
        //
        // What this does NOT pin:
        //   - Strict (`is_gt`) vs non-strict (`is_ge`) tie-break — under
        //     `total_cmp`, +0.0 and -0.0 are distinct (total_cmp returns Less /
        //     Greater), so there is no actual tie here.
        //   - Strong first-occurrence-wins coverage: with these fixtures the
        //     comparison leg alone resolves the correct sign, so most wrong-seed
        //     regressions still pass. First-finite-init and strict tie-break are
        //     robustly pinned by the case-identity tests
        //     `envelope_argmax_skips_nan_winner_is_first_finite_case` and
        //     `envelope_argmax_tie_breaks_to_lex_first_case`.
        let axis = vec![0.0, 1.0, 2.0];
        // case_a[i] and case_b[i] have opposite signs.
        // Under total_cmp:  +0.0 > -0.0, so envelope_max must pick +0.0 at every index.
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![0.0, -0.0, 0.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![-0.0, 0.0, -0.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_max", &[map]).unwrap();
        let sf = extract_sampled(&result);

        let pos_zero_bits = 0.0_f64.to_bits();
        for (i, &v) in sf.data.iter().enumerate() {
            assert_eq!(
                v.to_bits(),
                pos_zero_bits,
                "index {i}: expected +0.0 (total_cmp max), got bit pattern {:064b}",
                v.to_bits()
            );
        }
    }

    #[test]
    fn envelope_min_signed_zero_pins_total_cmp_adoption() {
        // Mirrors envelope_max_signed_zero_pins_total_cmp_adoption for the
        // find_min path.  Under total_cmp:  -0.0 < +0.0, so envelope_min
        // must pick -0.0 at every index.
        //
        // Pins: total_cmp adoption and comparison direction for the min path.
        // First-finite-init is only weakly covered here (same reasoning as the
        // max variant above); robustly pinned by the case-identity tests
        // `envelope_argmax_skips_nan_winner_is_first_finite_case` and
        // `envelope_argmin_tie_breaks_to_lex_first_case`.
        // Does NOT pin strict vs non-strict tie-break (same reasoning).
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![0.0, -0.0, 0.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![-0.0, 0.0, -0.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_min", &[map]).unwrap();
        let sf = extract_sampled(&result);

        let neg_zero_bits = (-0.0_f64).to_bits();
        for (i, &v) in sf.data.iter().enumerate() {
            assert_eq!(
                v.to_bits(),
                neg_zero_bits,
                "index {i}: expected -0.0 (total_cmp min), got bit pattern {:064b}",
                v.to_bits()
            );
        }
    }

    // ── empty-Map edge ──────────────────────────────────────────────────────

    #[test]
    fn envelope_max_empty_map_returns_undef() {
        let map = Value::Map(BTreeMap::new());
        let result = eval_fea("envelope_max", &[map]).unwrap();
        assert!(result.is_undef());
    }

    #[test]
    fn envelope_min_empty_map_returns_undef() {
        let map = Value::Map(BTreeMap::new());
        let result = eval_fea("envelope_min", &[map]).unwrap();
        assert!(result.is_undef());
    }

    // ── grid / type mismatch rejection ──────────────────────────────────────

    #[test]
    fn envelope_max_grid_axis_lengths_mismatch_returns_undef() {
        let case_a = wrap_sampled_field(
            make_sampled_1d(
                "a",
                vec![0.0, 1.0, 2.0, 3.0, 4.0],
                vec![1.0, 2.0, 3.0, 4.0, 5.0],
            ),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", vec![0.0, 1.0, 2.0, 3.0], vec![1.0, 2.0, 3.0, 4.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);
        assert!(eval_fea("envelope_max", &[map]).unwrap().is_undef());
    }

    #[test]
    fn envelope_max_grid_bounds_min_mismatch_returns_undef() {
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", vec![0.0, 1.0, 2.0, 3.0], vec![1.0, 2.0, 3.0, 4.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", vec![1.0, 2.0, 3.0, 4.0], vec![1.0, 2.0, 3.0, 4.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);
        assert!(eval_fea("envelope_max", &[map]).unwrap().is_undef());
    }

    #[test]
    fn envelope_max_grid_kind_mismatch_returns_undef() {
        // case_a is Regular1D (4 grid points), case_b is Regular2D (2x2=4 grid
        // points). Same data length so any data-length-only check would miss
        // this; the grid-kind / axis-count check rejects.
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", vec![0.0, 1.0, 2.0, 3.0], vec![1.0, 2.0, 3.0, 4.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_2d(
                "b",
                vec![0.0, 1.0],
                vec![0.0, 1.0],
                vec![1.0, 2.0, 3.0, 4.0],
            ),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);
        assert!(eval_fea("envelope_max", &[map]).unwrap().is_undef());
    }

    #[test]
    fn envelope_max_codomain_type_mismatch_returns_undef() {
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::Scalar {
                dimension: DimensionVector::PRESSURE,
            },
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);
        assert!(eval_fea("envelope_max", &[map]).unwrap().is_undef());
    }

    /// The per-case grid match ignores `SampledField::name`: cases solved on
    /// one grid reduce whatever each field is called.
    #[test]
    fn envelope_max_cases_with_different_field_names_on_one_grid_reduce() {
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("case_a", axis.clone(), vec![1.0, 6.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("case_b", axis.clone(), vec![4.0, 2.0, 5.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_max", &[map]).unwrap();

        assert_eq!(extract_sampled(&result).data, vec![4.0, 6.0, 5.0]);
    }

    /// Two cases on one grid whose payloads differ in length (stride 1 vs 2)
    /// cannot be index-paired, so the envelope is Undef.
    #[test]
    fn envelope_max_same_grid_different_data_length_returns_undef() {
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);
        assert!(eval_fea("envelope_max", &[map]).unwrap().is_undef());
    }

    // ── argument-shape negative paths ───────────────────────────────────────
    //
    // Each branch of the argument-shape contract gets its own focused test
    // so a regression points directly at the failing rejection path rather
    // than reporting a generic bundled-test failure.
    //
    // Helpers below are parametric on `name` ("envelope_max" / "envelope_min")
    // so each #[test] shell is a one-liner and a regression bisects directly
    // to the failing branch.

    fn assert_zero_args_returns_undef(name: &str) {
        assert!(eval_fea(name, &[]).unwrap().is_undef());
    }

    #[test]
    fn envelope_max_zero_args_returns_undef() {
        // arity must be exactly 1 (Map<String, Field>).
        assert_zero_args_returns_undef("envelope_max");
    }

    #[test]
    fn envelope_min_zero_args_returns_undef() {
        assert_zero_args_returns_undef("envelope_min");
    }

    fn assert_two_args_returns_undef(name: &str) {
        let map = make_envelope_map(&[]);
        let extra = Value::Real(1.0);
        assert!(eval_fea(name, &[map, extra]).unwrap().is_undef());
    }

    #[test]
    fn envelope_max_two_args_returns_undef() {
        assert_two_args_returns_undef("envelope_max");
    }

    #[test]
    fn envelope_min_two_args_returns_undef() {
        assert_two_args_returns_undef("envelope_min");
    }

    fn assert_non_map_arg_returns_undef(name: &str) {
        assert!(eval_fea(name, &[Value::Real(1.0)]).unwrap().is_undef());
    }

    #[test]
    fn envelope_max_non_map_arg_returns_undef() {
        assert_non_map_arg_returns_undef("envelope_max");
    }

    #[test]
    fn envelope_min_non_map_arg_returns_undef() {
        assert_non_map_arg_returns_undef("envelope_min");
    }

    fn assert_map_with_non_field_value_returns_undef(name: &str) {
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis, vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let mut bad_map = BTreeMap::new();
        bad_map.insert(Value::String("a".to_string()), case_a);
        bad_map.insert(Value::String("b".to_string()), Value::Real(7.0));
        assert!(eval_fea(name, &[Value::Map(bad_map)]).unwrap().is_undef());
    }

    #[test]
    fn envelope_max_map_with_non_field_value_returns_undef() {
        assert_map_with_non_field_value_returns_undef("envelope_max");
    }

    #[test]
    fn envelope_min_map_with_non_field_value_returns_undef() {
        assert_map_with_non_field_value_returns_undef("envelope_min");
    }

    fn assert_analytical_source_returns_undef(name: &str) {
        // Field with FieldSourceKind::Analytical (source != Sampled) → Undef.
        // The source check rejects before any lambda extraction, so we
        // don't need a real lambda body.
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis, vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let analytical = Value::Field {
            domain_type: Type::dimensionless_scalar(),
            codomain_type: Type::dimensionless_scalar(),
            source: FieldSourceKind::Analytical,
            lambda: Arc::new(Value::Undef),
        };
        let map = make_envelope_map(&[("a", case_a), ("b", analytical)]);
        assert!(eval_fea(name, &[map]).unwrap().is_undef());
    }

    #[test]
    fn envelope_max_analytical_source_returns_undef() {
        assert_analytical_source_returns_undef("envelope_max");
    }

    #[test]
    fn envelope_min_analytical_source_returns_undef() {
        assert_analytical_source_returns_undef("envelope_min");
    }

    fn assert_sampled_with_non_sampledfield_lambda_returns_undef(name: &str) {
        // Defensive check — a Sampled-source Field whose lambda is NOT a
        // SampledField rejects to Undef. Mirrors the defensive arms in
        // field_reductions.rs:96-99 ("a Sampled source must carry a
        // SampledField in its lambda slot").
        let axis = vec![0.0, 1.0, 2.0];
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis, vec![1.0, 2.0, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let degenerate_sampled = Value::Field {
            domain_type: Type::dimensionless_scalar(),
            codomain_type: Type::dimensionless_scalar(),
            source: FieldSourceKind::Sampled,
            lambda: Arc::new(Value::Undef),
        };
        let map = make_envelope_map(&[("a", case_a), ("b", degenerate_sampled)]);
        assert!(eval_fea(name, &[map]).unwrap().is_undef());
    }

    #[test]
    fn envelope_max_sampled_source_with_non_sampledfield_lambda_returns_undef() {
        assert_sampled_with_non_sampledfield_lambda_returns_undef("envelope_max");
    }

    #[test]
    fn envelope_min_sampled_source_with_non_sampledfield_lambda_returns_undef() {
        assert_sampled_with_non_sampledfield_lambda_returns_undef("envelope_min");
    }

    // ── FEA-realistic 3-D Point3 / Pressure shape ──────────────────────────

    #[test]
    fn envelope_max_3d_point3_domain_returns_per_grid_max() {
        // 2×2×2 = 8-point Regular3D grid. Chosen so that:
        //   case_a beats case_b at indices 0, 2, 5 (per-grid maxima from a)
        //   case_b beats case_a at indices 1, 3, 4, 6, 7 (per-grid maxima from b)
        let axis = vec![0.0, 1.0];
        let domain = Type::Point {
            n: 3,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::LENGTH,
            }),
        };
        let pressure = Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        };

        let case_a = wrap_sampled_field(
            make_sampled_3d(
                "a",
                axis.clone(),
                axis.clone(),
                axis.clone(),
                vec![10.0, 2.0, 20.0, 4.0, 3.0, 30.0, 6.0, 7.0],
            ),
            domain.clone(),
            pressure.clone(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_3d(
                "b",
                axis.clone(),
                axis.clone(),
                axis.clone(),
                vec![5.0, 8.0, 15.0, 12.0, 9.0, 25.0, 14.0, 18.0],
            ),
            domain.clone(),
            pressure.clone(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_max", &[map]).unwrap();
        let sf = extract_sampled(&result);

        // Grid kind, axis_grids, bounds, spacing all preserved from refs.
        assert_eq!(sf.kind, SampledGridKind::Regular3D);
        assert_eq!(
            sf.axis_grids,
            vec![axis.clone(), axis.clone(), axis.clone()]
        );
        assert_eq!(sf.bounds_min, vec![0.0, 0.0, 0.0]);
        assert_eq!(sf.bounds_max, vec![1.0, 1.0, 1.0]);
        assert_eq!(sf.spacing, vec![1.0, 1.0, 1.0]);

        // Per-index max across cases.
        assert_eq!(sf.data, vec![10.0, 8.0, 20.0, 12.0, 9.0, 30.0, 14.0, 18.0]);

        // Outer Value::Field domain/codomain types are propagated unchanged.
        match &result {
            Value::Field {
                domain_type,
                codomain_type,
                source,
                ..
            } => {
                assert_eq!(*domain_type, domain);
                assert_eq!(*codomain_type, pressure);
                assert!(matches!(source, FieldSourceKind::Sampled));
            }
            other => panic!("expected Value::Field, got {:?}", other),
        }
    }

    #[test]
    fn envelope_max_all_nan_at_index_yields_nan() {
        let axis = vec![0.0, 1.0, 2.0];
        // At index 1, case_a=NaN and case_b=Inf — both non-finite. The
        // result must materialise the all-non-finite sentinel `NaN`,
        // not the first non-finite seen and not 0.0.
        let case_a = wrap_sampled_field(
            make_sampled_1d("a", axis.clone(), vec![1.0, f64::NAN, 3.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let case_b = wrap_sampled_field(
            make_sampled_1d("b", axis.clone(), vec![3.0, f64::INFINITY, 2.0]),
            Type::dimensionless_scalar(),
            Type::dimensionless_scalar(),
        );
        let map = make_envelope_map(&[("a", case_a), ("b", case_b)]);

        let result = eval_fea("envelope_max", &[map]).unwrap();
        let sf = extract_sampled(&result);

        assert_eq!(sf.data[0], 3.0);
        // NaN != NaN under PartialEq — must use is_nan.
        assert!(
            sf.data[1].is_nan(),
            "expected NaN at index 1, got {}",
            sf.data[1]
        );
        assert_eq!(sf.data[2], 3.0);
    }
}
