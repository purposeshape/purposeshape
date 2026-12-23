// SPDX-License-Identifier: AGPL-3.0-or-later

//! Trampoline for `fdm::as_printed_material` — the FDM as-printed material
//! **fidelity ladder** the stdlib `as_printed_material` routes to.
//!
//! `AsPrintedOptions.target_fidelity` names a [`Rung`]: 0 = R-fast, 1 = R0.
//! The node computes exactly one rung, synchronously:
//! [`select_rungs`]`(target_fidelity, true, slicer_found)`, the pinned
//! (`#deterministic`) mode, whose single rung is the achievable cap. It never
//! runs the intermediate rungs: there is no progressive refresh here.
//!
//! - **R-fast** is the field [`r_fast_field`] builds from the `FDMProcess` and
//!   the body's AABB — the same field `fdm::as_printed_material_r_fast`
//!   produces for the same inputs.
//! - **R0** slices the realized body with PrusaSlicer ([`slice_realized_body`],
//!   the slice core `fdm::slice` uses) and maps the toolpath with
//!   [`r0_field`] — the same mapping `fdm::as_printed_material_r0` applies to
//!   G-code.
//!
//! The rung producers stay registered under their own keys and carry the
//! INV-PD-2 field-disposition declarations; this node delegates to their
//! builders and declares none of its own ([`rung_compute_key`] names them in
//! the fallback diagnostics).
//!
//! # Fallbacks, each typed by its outcome
//!
//! - A body with no realized mesh content (the first, pre-hydration dispatch
//!   of every build): the [`degraded_field`], no diagnostic, no slice. A body
//!   that stays contentless is reported once by the engine itself.
//! - R0 asked for and no slicer found: the R-fast field plus one `Info`
//!   [`DiagnosticCode::FdmSlicerUnavailable`].
//! - A slicer found but the slice fails, or its toolpath has no usable
//!   domain: the R-fast field plus one `Warning`
//!   [`DiagnosticCode::FdmSliceFailed`].
//! - Cancellation during the slice: [`ComputeOutcome::Cancelled`].
//! - A faulty `FDMProcess` or `AsPrintedOptions` (an off-ladder
//!   `target_fidelity` included): a coded `Failed` through
//!   [`InputDecodeError::into_failed`]; an unresolved one fails quietly.
//!
//! # Warm state
//!
//! A [`ToolpathCache`] keyed like `fdm::slice`'s cache on (body content hash,
//! slice-settings hash). The engine takes the warm state on dispatch and
//! drops it on a `Completed` outcome that donates none, so every `Completed`
//! outcome donates the newest cache it holds — fresh or prior, R-fast and
//! unrealized-body outcomes included — and a rebuild at `target_fidelity = 1`
//! re-runs no slicer. The R0 mapping is closed-form and cheap, so the field is
//! recomputed from the cached toolpath rather than cached.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use reify_core::{Diagnostic, DiagnosticCode};
use reify_fdm::{Rung, SliceError, Toolpath, select_rungs, serialize_toolpath_canonical};
use reify_ir::{OpaqueState, Value};

use super::as_printed_material::{AS_PRINTED_MATERIAL, body_aabb, degraded_field, r_fast_field};
use super::as_printed_material_r0::{r0_field, toolpath_domain};
use super::fdm_slice::{
    FdmSliceCacheKey, discover_default_slicer, slice_cache_key, slice_realized_body, slice_settings,
};
use super::stdlib_inputs::{
    AsPrintedOptions, DecodeStdlibInput, FdmProcess, InputDecodeError, positional,
};
use crate::{CancellationHandle, ComputeOutcome, RealizationReadHandle};

/// `@optimized("fdm::as_printed_material")` ComputeNode trampoline.
///
/// Discovers PrusaSlicer through [`discover_default_slicer`] (the one
/// production discovery, shared with `fdm::slice`) and delegates to
/// [`as_printed_material_dispatch`]. The resolved binary is an explicit
/// parameter there so tests inject `None` or a stub without mutating `$PATH`.
pub fn as_printed_material_trampoline(
    value_inputs: &[Value],
    realization_inputs: &[RealizationReadHandle],
    _options: &Value,
    prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    let slicer = discover_default_slicer();
    as_printed_material_dispatch(
        value_inputs,
        realization_inputs,
        slicer.as_deref(),
        prior_warm_state,
        cancellation,
    )
}

/// The `fdm::as_printed_material` dispatch, parameterised on the
/// already-resolved slicer binary (`slicer_bin`; `None` when none was found).
/// `value_inputs = [body, FDMProcess, AsPrintedOptions]`, the stdlib arg
/// order. See the module docs for the rung choice, fallbacks and warm state.
pub fn as_printed_material_dispatch(
    value_inputs: &[Value],
    realization_inputs: &[RealizationReadHandle],
    slicer_bin: Option<&Path>,
    prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    // Both decodes run before the realization lookup, so a fault never
    // depends on whether the body has mesh content yet.
    let (process, options) = match decode_inputs(value_inputs) {
        Ok(decoded) => decoded,
        Err(err) => return err.into_failed(AS_PRINTED_MATERIAL),
    };
    let prior = prior_warm_state.and_then(|s| s.downcast_ref::<ToolpathCache>());

    let Some(aabb) = body_aabb(realization_inputs) else {
        return completed(degraded_field(), prior.cloned(), None, Vec::new());
    };

    let target = options.target_fidelity;
    // The pinned mode returns exactly one rung, the achievable cap; R-fast is
    // always achievable.
    let rung = select_rungs(target, true, slicer_bin.is_some())
        .pop()
        .unwrap_or(Rung::RFast);
    let bin = match (rung, slicer_bin) {
        (Rung::R0, Some(bin)) => bin,
        _ => {
            let diagnostics = if target > Rung::RFast {
                vec![slicer_unavailable(target)]
            } else {
                Vec::new()
            };
            return completed(
                r_fast_field(&process, &options, aabb),
                prior.cloned(),
                None,
                diagnostics,
            );
        }
    };

    // ── R0: reuse the cached toolpath for this body + settings, else slice ──
    let settings = slice_settings(&process);
    let key = slice_cache_key(realization_inputs, &settings);
    let (toolpath, cache, cost_per_byte) = match prior.filter(|c| Some(c.key) == key) {
        Some(hit) => (Arc::clone(&hit.toolpath), Some(hit.clone()), hit.hit_cost()),
        None => {
            let start = Instant::now();
            match slice_realized_body(realization_inputs, &settings, bin, cancellation) {
                Ok(toolpath) => {
                    let elapsed = start.elapsed().as_secs_f64();
                    let serialized_len = serialize_toolpath_canonical(&toolpath).len();
                    let cost = (elapsed > 0.0 && serialized_len > 0)
                        .then(|| elapsed / serialized_len as f64);
                    let toolpath = Arc::new(toolpath);
                    let cache = match key {
                        Some(key) => Some(ToolpathCache {
                            key,
                            toolpath: Arc::clone(&toolpath),
                        }),
                        None => prior.cloned(),
                    };
                    (toolpath, cache, cost)
                }
                // The engine's Cancelled arm keeps the prior warm state.
                Err(SliceError::Cancelled) => return ComputeOutcome::Cancelled,
                Err(err) => {
                    return completed(
                        r_fast_field(&process, &options, aabb),
                        prior.cloned(),
                        None,
                        vec![slice_failed(
                            target,
                            format_args!("the slice failed: {err}"),
                        )],
                    );
                }
            }
        }
    };

    match toolpath_domain(&toolpath) {
        Ok(domain) => completed(
            r0_field(&process, &toolpath, domain),
            cache,
            cost_per_byte,
            Vec::new(),
        ),
        Err(refusal) => completed(
            r_fast_field(&process, &options, aabb),
            cache,
            None,
            vec![slice_failed(
                target,
                format_args!("the slice gave no usable toolpath: {refusal}"),
            )],
        ),
    }
}

/// The `FDMProcess` (position 1) and `AsPrintedOptions` (position 2).
fn decode_inputs(
    value_inputs: &[Value],
) -> Result<(FdmProcess, AsPrintedOptions), InputDecodeError> {
    let process = FdmProcess::decode(positional(value_inputs, 1, "process")?)?;
    let options = AsPrintedOptions::decode(positional(value_inputs, 2, "options")?)?;
    Ok((process, options))
}

/// The one `Info` for R0 asked for with no slicer found: R-fast delivered.
fn slicer_unavailable(target: Rung) -> Diagnostic {
    Diagnostic::info(format!(
        "{AS_PRINTED_MATERIAL}: target_fidelity = {} asks for the {target:?} rung ({}), but no \
         PrusaSlicer binary was found on $PATH; delivering the RFast rung ({}). Install \
         PrusaSlicer (or put it on $PATH) to compute {target:?}.",
        target.fidelity(),
        rung_compute_key(target),
        rung_compute_key(Rung::RFast),
    ))
    .with_code(DiagnosticCode::FdmSlicerUnavailable)
}

/// The one `Warning` for a slicer found whose slice is unusable (`reason`):
/// R-fast delivered.
fn slice_failed(target: Rung, reason: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::warning(format!(
        "{AS_PRINTED_MATERIAL}: target_fidelity = {} selects the {target:?} rung ({}), but \
         {reason}; delivering the RFast rung ({}).",
        target.fidelity(),
        rung_compute_key(target),
        rung_compute_key(Rung::RFast),
    ))
    .with_code(DiagnosticCode::FdmSliceFailed)
}

/// A `Completed` outcome donating `cache` (when there is one) as the warm
/// state.
fn completed(
    result: Value,
    cache: Option<ToolpathCache>,
    cost_per_byte: Option<f64>,
    diagnostics: Vec<Diagnostic>,
) -> ComputeOutcome {
    ComputeOutcome::Completed {
        result,
        new_warm_state: cache.map(|cache| {
            let size = cache.estimated_size_bytes();
            OpaqueState::new(cache, size)
        }),
        cost_per_byte,
        diagnostics,
        structured_detail: vec![],
    }
}

/// The ladder's warm state: the toolpath a slice produced, keyed on the
/// (body content hash, slice-settings hash) it was sliced for. The `Arc`
/// makes a re-donation an O(1) refcount bump.
#[derive(Clone)]
struct ToolpathCache {
    key: FdmSliceCacheKey,
    toolpath: Arc<Toolpath>,
}

impl ToolpathCache {
    /// Coarse heap-size estimate: the flat key plus the toolpath's vectors.
    fn estimated_size_bytes(&self) -> usize {
        use std::mem::size_of;
        let tp = self.toolpath.as_ref();
        let beads: usize = tp
            .beads
            .iter()
            .map(|b| size_of::<reify_fdm::Bead>() + b.centerline.len() * size_of::<[f64; 3]>())
            .sum();
        let layers: usize = tp
            .layers
            .iter()
            .map(|l| size_of::<reify_fdm::Layer>() + l.bead_indices.len() * size_of::<usize>())
            .sum();
        let adjacency = (tp.in_layer_adjacency.len() + tp.inter_layer_adjacency.len())
            * size_of::<(usize, usize)>();
        size_of::<Self>() + beads + layers + adjacency
    }

    /// `cost_per_byte` for a cache hit: the inverse heap size (the
    /// `fdm::slice` hit convention for a cheap reuse).
    fn hit_cost(&self) -> Option<f64> {
        let size = self.estimated_size_bytes();
        (size > 0).then(|| 1.0 / size as f64)
    }
}

// ── Rung → producer bridge ──────────────────────────────────────────────────

/// The registered compute target that produces `rung`'s `AsPrintedZones`
/// material field on its own:
/// - `Rung::RFast` → `"fdm::as_printed_material_r_fast"` (δ / 3786)
/// - `Rung::R0`    → `"fdm::as_printed_material_r0"` (θ / 3790)
///
/// The ladder names the requested and the delivered rung's producer in its
/// fallback diagnostics, so a reader can tie a message to a registered target.
pub fn rung_compute_key(rung: Rung) -> &'static str {
    match rung {
        Rung::RFast => "fdm::as_printed_material_r_fast",
        Rung::R0 => "fdm::as_printed_material_r0",
    }
}

#[cfg(test)]
mod iota_tests {
    use super::rung_compute_key;
    use reify_fdm::Rung;

    #[test]
    fn rung_compute_key_r_fast_matches_registered_name() {
        assert_eq!(
            rung_compute_key(Rung::RFast),
            "fdm::as_printed_material_r_fast",
            "RFast rung must map to the δ registered target name"
        );
    }

    #[test]
    fn rung_compute_key_r0_matches_registered_name() {
        assert_eq!(
            rung_compute_key(Rung::R0),
            "fdm::as_printed_material_r0",
            "R0 rung must map to the θ registered target name"
        );
    }

    /// Both rung keys returned by `rung_compute_key` must be registered in
    /// `register_compute_fns`.
    #[test]
    fn rung_keys_are_registered_in_compute_dispatch() {
        use reify_test_support::mocks::MockConstraintChecker;
        let mut engine = crate::Engine::new(
            crate::SolverPosture::SolverFree,
            Box::new(MockConstraintChecker::new()),
            None,
        );
        crate::compute_targets::register_compute_fns(&mut engine);
        for rung in [Rung::RFast, Rung::R0] {
            let key = rung_compute_key(rung);
            assert!(
                engine.compute_dispatch(key).is_some(),
                "rung {rung:?} key {key:?} must be registered in compute dispatch"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use reify_core::{ContentHash, DiagnosticCode, RealizationNodeId, Severity};
    use reify_fdm::Toolpath;
    use reify_ir::{OpaqueState, Value};

    use super::*;
    use crate::compute_targets::as_printed_material::as_printed_material_r_fast_trampoline;
    use crate::compute_targets::fdm_slice::{slice_cache_key, slice_settings};
    use crate::compute_targets::stdlib_inputs::test_support::{
        as_printed_options, assert_one_coded_error, assert_quiet_failure, fdm_process, with_field,
        without_field,
    };
    use crate::compute_targets::stdlib_inputs::{DecodeStdlibInput, FdmProcess};
    use crate::engine_compute::RealizedContent;
    use crate::{CancellationHandle, ComputeOutcome, RealizationReadHandle};

    /// A small multi-zone PrusaSlicer G-code: one wall, one skin and one
    /// infill bead on a single 0.2 mm layer.
    const LADDER_GCODE: &str = "\
M83
;LAYER_CHANGE
;Z:0.2
;HEIGHT:0.2
G1 Z0.2 F7200
;TYPE:External perimeter
;WIDTH:0.45
G1 X0 Y0 F9000
G1 X30 Y0 E2.0
;TYPE:Top solid infill
;WIDTH:0.45
G1 X0 Y5 F9000
G1 X30 Y5 E2.0
;TYPE:Internal infill
;WIDTH:0.45
G1 X0 Y10 F9000
G1 X30 Y10 E2.0
";

    /// `[body, FDMProcess, AsPrintedOptions]` with `target_fidelity = n`.
    fn inputs_at(n: i64) -> [Value; 3] {
        [
            Value::Undef,
            fdm_process(),
            with_field(as_printed_options(), "target_fidelity", Value::Int(n)),
        ]
    }

    /// A realized body: a fixed content hash and a 40 × 20 × 10 mm
    /// axis-aligned box surface mesh, in metres.
    fn realized_body() -> [RealizationReadHandle; 1] {
        let (x, y, z) = (0.04_f32, 0.02_f32, 0.01_f32);
        #[rustfmt::skip]
        let vertices = vec![
            0.0, 0.0, 0.0,   x, 0.0, 0.0,   x, y, 0.0,   0.0, y, 0.0,
            0.0, 0.0, z,     x, 0.0, z,     x, y, z,     0.0, y, z,
        ];
        #[rustfmt::skip]
        let indices = vec![
            0, 2, 1, 0, 3, 2, // bottom
            4, 5, 6, 4, 6, 7, // top
            0, 1, 5, 0, 5, 4, // front
            1, 2, 6, 1, 6, 5, // right
            2, 3, 7, 2, 7, 6, // back
            3, 0, 4, 3, 4, 7, // left
        ];
        let mesh = reify_ir::Mesh {
            vertices,
            indices,
            normals: None,
        };
        [RealizationReadHandle::new(
            RealizationNodeId::new("body", 0),
            ContentHash(0x1a5d_e7a1),
            Some(RealizedContent::SurfaceMesh(Arc::new(mesh))),
        )]
    }

    /// A slicer path that is never on disk: any spawn attempt surfaces as a
    /// slice failure rather than passing silently.
    fn absent_slicer(dir: &Path) -> PathBuf {
        dir.join("no-such-slicer")
    }

    /// A ladder warm state keyed on `realizations` and the fixture process's
    /// slice settings, holding the parsed [`LADDER_GCODE`] toolpath.
    fn matching_cache(realizations: &[RealizationReadHandle]) -> (OpaqueState, Arc<Toolpath>) {
        let process = FdmProcess::decode(&fdm_process()).expect("the fixture process decodes");
        let key = slice_cache_key(realizations, &slice_settings(&process))
            .expect("a realized body keys the slice cache");
        let toolpath =
            Arc::new(reify_fdm::parse_prusaslicer_gcode(LADDER_GCODE).expect("fixture parses"));
        let cache = ToolpathCache {
            key,
            toolpath: Arc::clone(&toolpath),
        };
        (OpaqueState::new(cache, 1), toolpath)
    }

    fn dispatch(
        inputs: &[Value],
        realizations: &[RealizationReadHandle],
        slicer_bin: Option<&Path>,
        prior: Option<&OpaqueState>,
    ) -> ComputeOutcome {
        as_printed_material_dispatch(
            inputs,
            realizations,
            slicer_bin,
            prior,
            &CancellationHandle::new(),
        )
    }

    /// The lambda payload of a completed `AsPrintedZones` field.
    fn lambda_of(result: &Value) -> &Value {
        match result {
            Value::Field {
                source: reify_ir::FieldSourceKind::AsPrintedZones,
                lambda,
                ..
            } => lambda.as_ref(),
            other => panic!("expected an AsPrintedZones field, got {other:?}"),
        }
    }

    /// The law structure name of each of the three zone materials
    /// (wall, skin, infill) packed in `result`'s lambda.
    fn zone_laws(result: &Value) -> Vec<String> {
        let Value::List(items) = lambda_of(result) else {
            panic!("expected the 7-element zone payload, got {result:?}");
        };
        items[4..7]
            .iter()
            .map(|material| {
                let Value::StructureInstance(material) = material else {
                    panic!("expected an AnisotropicMaterial, got {material:?}");
                };
                match material.fields.get("law") {
                    Some(Value::StructureInstance(law)) => law.type_name.clone(),
                    other => panic!("expected a law structure, got {other:?}"),
                }
            })
            .collect()
    }

    /// `warm` is a ladder [`ToolpathCache`] keyed `key`.
    fn assert_carries_cache(warm: &Option<OpaqueState>, key: FdmSliceCacheKey) {
        let cache = warm
            .as_ref()
            .and_then(|s| s.downcast_ref::<ToolpathCache>())
            .unwrap_or_else(|| panic!("expected a ladder ToolpathCache warm state, got {warm:?}"));
        assert!(cache.key == key, "the carried cache must keep its key");
    }

    fn key_of(state: &OpaqueState) -> FdmSliceCacheKey {
        state
            .downcast_ref::<ToolpathCache>()
            .expect("a ladder ToolpathCache")
            .key
    }

    /// (a) target 0 is the R-fast rung: no slicer is consulted, and the field
    /// equals the R-fast producer's for the same inputs.
    #[test]
    fn target_zero_returns_the_r_fast_field_with_no_diagnostic() {
        let dir = tempfile::tempdir().expect("tempdir");
        let slicer = absent_slicer(dir.path());
        let inputs = inputs_at(0);
        let body = realized_body();
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            ..
        } = dispatch(&inputs, &body, Some(&slicer), None)
        else {
            panic!("target 0 must complete");
        };
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let ComputeOutcome::Completed { result: r_fast, .. } =
            as_printed_material_r_fast_trampoline(
                &inputs,
                &body,
                &Value::Undef,
                None,
                &CancellationHandle::new(),
            )
        else {
            panic!("the R-fast producer completes on the same inputs");
        };
        assert_eq!(result, r_fast);
    }

    /// (b) R0 asked for with no slicer found: the R-fast field plus one Info
    /// FdmSlicerUnavailable naming `target_fidelity`.
    #[test]
    fn target_one_without_a_slicer_is_r_fast_with_one_info() {
        let body = realized_body();
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            ..
        } = dispatch(&inputs_at(1), &body, None, None)
        else {
            panic!("a missing slicer degrades, never fails");
        };
        let ComputeOutcome::Completed { result: r_fast, .. } =
            dispatch(&inputs_at(0), &body, None, None)
        else {
            panic!("target 0 completes");
        };
        assert_eq!(result, r_fast, "the delivered rung is R-fast");
        let [diagnostic] = diagnostics.as_slice() else {
            panic!("expected exactly one diagnostic, got {diagnostics:?}");
        };
        assert_eq!(diagnostic.severity, Severity::Info, "{diagnostic:?}");
        assert_eq!(
            diagnostic.code,
            Some(DiagnosticCode::FdmSlicerUnavailable),
            "{diagnostic:?}"
        );
        assert!(
            diagnostic.message.contains("target_fidelity"),
            "{:?}",
            diagnostic.message
        );
    }

    /// (c) An unrealized body (the pre-hydration dispatch of every build):
    /// the degraded field, no diagnostic, nothing spawned, and the prior
    /// warm state carried forward.
    #[test]
    fn an_unrealized_body_degrades_quietly_and_carries_the_cache_forward() {
        let dir = tempfile::tempdir().expect("tempdir");
        let slicer = absent_slicer(dir.path());
        let (prior, _) = matching_cache(&realized_body());
        let key = key_of(&prior);
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            new_warm_state,
            ..
        } = dispatch(&inputs_at(1), &[], Some(&slicer), Some(&prior))
        else {
            panic!("an unrealized body degrades, never fails");
        };
        assert!(
            matches!(lambda_of(&result), Value::Undef),
            "expected the degraded field, got {result:?}"
        );
        assert!(
            diagnostics.is_empty(),
            "an unrealized body is a transient state, reported by no diagnostic and \
             never sliced: {diagnostics:?}"
        );
        assert_carries_cache(&new_warm_state, key);
    }

    /// (d) A faulty input is a coded Failed, realized body or not; an
    /// unresolved process fails quietly.
    #[test]
    fn faulty_inputs_fail_through_the_decoders() {
        let dir = tempfile::tempdir().expect("tempdir");
        let slicer = absent_slicer(dir.path());
        let body = realized_body();
        for realizations in [&body[..], &[]] {
            for off in [2, -1] {
                assert_one_coded_error(
                    &dispatch(&inputs_at(off), realizations, Some(&slicer), None),
                    DiagnosticCode::ComputeInputMalformed,
                    "AsPrintedOptions.target_fidelity",
                );
            }
            let mut no_layer_height = inputs_at(1);
            no_layer_height[1] = without_field(fdm_process(), "layer_height");
            assert_one_coded_error(
                &dispatch(&no_layer_height, realizations, Some(&slicer), None),
                DiagnosticCode::ComputeInputMalformed,
                "FDMProcess.layer_height",
            );
            let mut undef_process = inputs_at(1);
            undef_process[1] = Value::Undef;
            assert_quiet_failure(&dispatch(&undef_process, realizations, Some(&slicer), None));
        }
    }

    /// (e) A prior cache keyed on this body and these settings is an R0 hit:
    /// the orthotropic R0 field over the cached toolpath's bead domain, with
    /// no subprocess (the slicer path does not exist) and the cache donated.
    #[test]
    fn a_matching_cache_is_an_r0_hit_that_skips_the_slicer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let slicer = absent_slicer(dir.path());
        let body = realized_body();
        let (prior, toolpath) = matching_cache(&body);
        let key = key_of(&prior);
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            new_warm_state,
            ..
        } = dispatch(&inputs_at(1), &body, Some(&slicer), Some(&prior))
        else {
            panic!("a cache hit completes");
        };
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(zone_laws(&result), ["OrthotropicMaterial"; 3]);

        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for p in toolpath.beads.iter().flat_map(|b| b.centerline.iter()) {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let mm_to_m = crate::compute_targets::MM_TO_M;
        let Value::List(items) = lambda_of(&result) else {
            panic!("expected the zone payload");
        };
        assert_eq!(
            (&items[0], &items[1]),
            (
                &crate::compute_targets::point3_length(min.map(|c| c * mm_to_m)),
                &crate::compute_targets::point3_length(max.map(|c| c * mm_to_m)),
            ),
            "the R0 domain is the toolpath's bead AABB, not the body's"
        );
        assert_carries_cache(&new_warm_state, key);
    }

    /// (f) R0 selected, a slicer path given, no cache: the slice fails, so
    /// the R-fast field comes back with one Warning FdmSliceFailed.
    #[test]
    fn a_failed_slice_falls_back_to_r_fast_with_one_warning() {
        let dir = tempfile::tempdir().expect("tempdir");
        let slicer = absent_slicer(dir.path());
        let body = realized_body();
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            ..
        } = dispatch(&inputs_at(1), &body, Some(&slicer), None)
        else {
            panic!("a failed slice falls back, never fails");
        };
        assert_eq!(zone_laws(&result), ["TransverseIsotropicMaterial"; 3]);
        let [diagnostic] = diagnostics.as_slice() else {
            panic!("expected exactly one diagnostic, got {diagnostics:?}");
        };
        assert_eq!(diagnostic.severity, Severity::Warning, "{diagnostic:?}");
        assert_eq!(
            diagnostic.code,
            Some(DiagnosticCode::FdmSliceFailed),
            "{diagnostic:?}"
        );
        assert!(
            diagnostic.message.contains("target_fidelity"),
            "{:?}",
            diagnostic.message
        );
        assert!(
            diagnostic.message.contains("slice"),
            "the message must name the slicer failure: {:?}",
            diagnostic.message
        );
    }

    /// (g) target 0 with a matching cache: R-fast, and the cache survives so
    /// a later return to target 1 can reuse it.
    #[test]
    fn target_zero_carries_a_prior_cache_forward() {
        let body = realized_body();
        let (prior, _) = matching_cache(&body);
        let key = key_of(&prior);
        let ComputeOutcome::Completed {
            result,
            new_warm_state,
            ..
        } = dispatch(&inputs_at(0), &body, None, Some(&prior))
        else {
            panic!("target 0 completes");
        };
        assert_eq!(zone_laws(&result), ["TransverseIsotropicMaterial"; 3]);
        assert_carries_cache(&new_warm_state, key);
    }

    /// (h) A pre-cancelled R0 dispatch is Cancelled, never a spawn.
    #[test]
    fn a_cancelled_r0_dispatch_is_cancelled() {
        let dir = tempfile::tempdir().expect("tempdir");
        let slicer = absent_slicer(dir.path());
        let cancel = CancellationHandle::new();
        cancel.cancel();
        let outcome = as_printed_material_dispatch(
            &inputs_at(1),
            &realized_body(),
            Some(&slicer),
            None,
            &cancel,
        );
        assert!(
            matches!(outcome, ComputeOutcome::Cancelled),
            "expected Cancelled, got {outcome:?}"
        );
    }

    /// (i) The ladder is registered under its production target.
    #[test]
    fn the_ladder_is_registered_as_fdm_as_printed_material() {
        use reify_test_support::mocks::MockConstraintChecker;
        let mut engine = crate::Engine::new(
            crate::SolverPosture::SolverFree,
            Box::new(MockConstraintChecker::new()),
            None,
        );
        crate::compute_targets::register_compute_fns(&mut engine);
        assert!(
            engine
                .compute_dispatch("fdm::as_printed_material")
                .is_some()
        );
    }
}
