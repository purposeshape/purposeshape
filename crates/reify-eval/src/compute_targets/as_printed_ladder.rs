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
//!   [`r0_field`] — the mapping `fdm::as_printed_material_r0` applies to
//!   G-code — over the **body's** AABB, not the toolpath's bead AABB. A slicer
//!   may lay the model out on its own bed (PrusaSlicer's CLI arranges it in XY
//!   unless told not to, and slices from its lowest point), so the toolpath's
//!   coordinates need not be the body's frame, the one the body-consuming FEA
//!   meshes live in. The zone constants and bead-direction frames the toolpath
//!   supplies do not depend on where the model sits.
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
//! - A slicer found but the slice fails, its toolpath has no usable bead, or
//!   R0 refuses to map it (no observed temperature or no layer timing): the
//!   R-fast field plus one `Warning` [`DiagnosticCode::FdmSliceFailed`].
//! - A body realized only as a volume mesh, with no cached toolpath: the same
//!   `Warning`, naming the missing surface mesh. The slicer reads a surface
//!   STL, so it is never spawned on an empty model.
//! - Cancellation during the slice: [`ComputeOutcome::Cancelled`].
//! - A faulty `FDMProcess` or `AsPrintedOptions` (an off-ladder
//!   `target_fidelity` included): a coded `Failed` through
//!   [`InputDecodeError::into_failed`]; an unresolved one fails quietly.
//! - An `FDMProcess` `*_provenance` citation off its declared default: the
//!   outcome, whichever it is, leads with one `Warning`
//!   [`DiagnosticCode::ParamNotApplicable`] per citation
//!   ([`check_as_printed_inputs`], INV-PD-1).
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
use reify_fdm::{Rung, SliceError, SliceSettings, Toolpath, select_rungs};
use reify_ir::{OpaqueState, Value};

use super::as_printed_material::{AS_PRINTED_MATERIAL, body_aabb, degraded_field, r_fast_field};
use super::as_printed_material_r0::{r0_field, toolpath_domain};
use super::fdm_slice::{
    FdmSliceCacheKey, body_slice_cache_key, discover_default_slicer, fresh_slice_cost,
    slice_realized_body, slice_settings,
};
use super::stdlib_inputs::{
    AsPrintedOptions, DecodeStdlibInput, FdmProcess, InputDecodeError, check_as_printed_inputs,
    positional, with_honored_set_warnings,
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
///
/// The inputs are decoded, then checked against the ladder's INV-PD-1
/// declarations, before any rung runs: every outcome after the check leads
/// with its not-applicable warnings, and Cancelled passes through.
pub fn as_printed_material_dispatch(
    value_inputs: &[Value],
    realization_inputs: &[RealizationReadHandle],
    slicer_bin: Option<&Path>,
    prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    // Both decodes run before the realization lookup, so a fault never
    // depends on whether the body has mesh content yet.
    let (process, options, warnings) = match decode_and_check_inputs(value_inputs) {
        Ok(decoded) => decoded,
        Err(err) => return err.into_failed(AS_PRINTED_MATERIAL),
    };
    with_honored_set_warnings(
        ladder_outcome(
            &process,
            &options,
            realization_inputs,
            slicer_bin,
            prior_warm_state,
            cancellation,
        ),
        warnings,
    )
}

/// [`as_printed_material_dispatch`] once its inputs have decoded and passed
/// the INV-PD-1 check: the degraded field, the R-fast rung, or R0 and its
/// fallbacks.
fn ladder_outcome(
    process: &FdmProcess,
    options: &AsPrintedOptions,
    realization_inputs: &[RealizationReadHandle],
    slicer_bin: Option<&Path>,
    prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    let prior = prior_warm_state.and_then(|s| s.downcast_ref::<ToolpathCache>());

    let Some(aabb) = body_aabb(realization_inputs) else {
        return completed(degraded_field(), prior.cloned(), None, Vec::new());
    };
    // `body_aabb` read mesh content from `realization_inputs[0]`, so the body
    // handle exists.
    let body = &realization_inputs[0];

    let target = options.target_fidelity;
    let rungs = select_rungs(target, true, slicer_bin.is_some());
    let [rung] = rungs[..] else {
        unreachable!(
            "pinned (#deterministic) select_rungs returns exactly one rung, got {rungs:?}"
        );
    };
    let r_fast = |cache: Option<ToolpathCache>, diagnostics: Vec<Diagnostic>| {
        completed(
            r_fast_field(process, options, aabb),
            cache,
            None,
            diagnostics,
        )
    };
    let bin = match (rung, slicer_bin) {
        (Rung::R0, Some(bin)) => bin,
        // The pinned rung falls short of the target only when no slicer was
        // found.
        _ if target > rung => return r_fast(prior.cloned(), vec![slicer_unavailable(target)]),
        _ => return r_fast(prior.cloned(), Vec::new()),
    };

    match r0_toolpath(body, process, bin, prior, cancellation) {
        // The domain is the body's AABB, the frame the body-consuming FEA
        // meshes live in, not the toolpath's bead AABB: see the module docs.
        Ok(r0) => match r0_field(process, &r0.toolpath, [aabb.min, aabb.max]) {
            Ok(field) => completed(field.value, Some(r0.cache), r0.cost_per_byte, field.notes),
            Err(refusal) => r_fast(
                Some(r0.cache),
                vec![slice_failed(target, unusable_toolpath(refusal))],
            ),
        },
        // The engine's Cancelled arm keeps the prior warm state.
        Err(R0Fallback::Cancelled) => ComputeOutcome::Cancelled,
        Err(R0Fallback::Unusable { reason, cache }) => {
            r_fast(cache, vec![slice_failed(target, reason)])
        }
    }
}

/// The toolpath the R0 rung maps, the cache that holds it and the
/// `cost_per_byte` of getting it.
struct R0Toolpath {
    toolpath: Arc<Toolpath>,
    cache: ToolpathCache,
    cost_per_byte: Option<f64>,
}

/// Why the R0 rung delivers no field.
enum R0Fallback {
    /// The slice was cancelled.
    Cancelled,
    /// There is no usable toolpath, for `reason`: R-fast is delivered instead,
    /// donating `cache`.
    Unusable {
        reason: String,
        cache: Option<ToolpathCache>,
    },
}

/// R0's toolpath for `body`: the `prior` cache's when it was sliced for this
/// body and these settings, else a fresh slice with `bin`. A toolpath with no
/// usable bead is [`R0Fallback::Unusable`], still donating its cache so the
/// next dispatch does not re-slice.
fn r0_toolpath(
    body: &RealizationReadHandle,
    process: &FdmProcess,
    bin: &Path,
    prior: Option<&ToolpathCache>,
    cancellation: &CancellationHandle,
) -> Result<R0Toolpath, R0Fallback> {
    let settings = slice_settings(process);
    let key = body_slice_cache_key(body, &settings);
    let r0 = match prior.filter(|cache| cache.key == key) {
        Some(hit) => R0Toolpath {
            toolpath: Arc::clone(&hit.toolpath),
            cache: hit.clone(),
            cost_per_byte: hit.hit_cost(),
        },
        None => slice_fresh(body, &settings, key, bin, prior, cancellation)?,
    };
    match toolpath_domain(&r0.toolpath) {
        Ok(_) => Ok(r0),
        Err(refusal) => Err(R0Fallback::Unusable {
            reason: unusable_toolpath(refusal),
            cache: Some(r0.cache),
        }),
    }
}

/// The [`slice_failed`] reason for a toolpath the slice gave and R0 cannot use.
fn unusable_toolpath(refusal: impl std::fmt::Display) -> String {
    format!("the slice gave no usable toolpath: {refusal}")
}

/// Slice `body` with `bin` and cache the toolpath under `key`. A failure
/// donates the `prior` cache. The slicer reads the body's surface mesh as an
/// STL, so a body realized only as a volume mesh (as when a solver also
/// meshes it) is refused before any spawn rather than sliced as an empty
/// model.
fn slice_fresh(
    body: &RealizationReadHandle,
    settings: &SliceSettings,
    key: FdmSliceCacheKey,
    bin: &Path,
    prior: Option<&ToolpathCache>,
    cancellation: &CancellationHandle,
) -> Result<R0Toolpath, R0Fallback> {
    let unusable = |reason: String| R0Fallback::Unusable {
        reason,
        cache: prior.cloned(),
    };
    if body.surface_mesh().is_none() {
        return Err(unusable(
            "the body is realized only as a volume mesh, with no surface mesh to slice".to_string(),
        ));
    }
    let start = Instant::now();
    let toolpath =
        match slice_realized_body(std::slice::from_ref(body), settings, bin, cancellation) {
            Ok(toolpath) => Arc::new(toolpath),
            Err(SliceError::Cancelled) => return Err(R0Fallback::Cancelled),
            Err(err) => return Err(unusable(format!("the slice failed: {err}"))),
        };
    let cache = ToolpathCache {
        key,
        toolpath: Arc::clone(&toolpath),
    };
    let cost_per_byte = fresh_slice_cost(start.elapsed(), cache.estimated_size_bytes());
    Ok(R0Toolpath {
        toolpath,
        cache,
        cost_per_byte,
    })
}

/// The `FDMProcess` (position 1) and `AsPrintedOptions` (position 2), and
/// the not-applicable warnings of [`check_as_printed_inputs`]. Both decode
/// first, so a malformed input reports as malformed, then the check holds
/// them to the ladder's INV-PD-1 declarations.
fn decode_and_check_inputs(
    value_inputs: &[Value],
) -> Result<(FdmProcess, AsPrintedOptions, Vec<Diagnostic>), InputDecodeError> {
    let process_value = positional(value_inputs, 1, "process")?;
    let process = FdmProcess::decode(process_value)?;
    let options_value = positional(value_inputs, 2, "options")?;
    let options = AsPrintedOptions::decode(options_value)?;
    let warnings = check_as_printed_inputs(process_value, options_value)?;
    Ok((process, options, warnings))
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

    /// `register_compute_fns` registers the ladder under its production
    /// target and every rung's producer under the key `rung_compute_key`
    /// names for it.
    #[test]
    fn the_ladder_and_every_rung_key_are_registered_in_compute_dispatch() {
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
                .is_some(),
            "the ladder must be registered as fdm::as_printed_material"
        );
        for rung in Rung::ALL {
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
    #[cfg(unix)]
    use crate::compute_targets::slicer_stub::{
        emit_fixture_counting_body, run_count, write_stub_script,
    };
    use crate::compute_targets::stdlib_inputs::test_support::{
        as_printed_options, assert_one_coded_error, assert_quiet_failure, fdm_process,
        provenance_citing, with_field, without_field,
    };
    use crate::compute_targets::stdlib_inputs::{DecodeStdlibInput, FdmProcess};
    use crate::engine_compute::RealizedContent;
    use crate::{CancellationHandle, ComputeOutcome, RealizationReadHandle};

    /// A small multi-zone PrusaSlicer G-code: one wall, one skin and one
    /// infill bead on a single 0.2 mm layer.
    const LADDER_GCODE: &str = "\
M83
M104 S210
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
        let mesh = reify_test_support::mesh_fixtures::prismatic_box_mesh(0.04, 0.02, 0.01);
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
    /// slice settings, holding `toolpath`.
    fn cache_holding(
        realizations: &[RealizationReadHandle],
        toolpath: Toolpath,
    ) -> (OpaqueState, Arc<Toolpath>) {
        let process = FdmProcess::decode(&fdm_process()).expect("the fixture process decodes");
        let key = slice_cache_key(realizations, &slice_settings(&process))
            .expect("a realized body keys the slice cache");
        let toolpath = Arc::new(toolpath);
        let cache = ToolpathCache {
            key,
            toolpath: Arc::clone(&toolpath),
        };
        (OpaqueState::new(cache, 1), toolpath)
    }

    /// [`cache_holding`] the parsed [`LADDER_GCODE`] toolpath.
    fn matching_cache(realizations: &[RealizationReadHandle]) -> (OpaqueState, Arc<Toolpath>) {
        cache_holding(realizations, parsed(LADDER_GCODE))
    }

    fn parsed(gcode: &str) -> Toolpath {
        reify_fdm::parse_prusaslicer_gcode(gcode).expect("fixture parses")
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
    /// the orthotropic R0 field over the body's AABB, with no subprocess (the
    /// slicer path does not exist) and the cache donated. The domain is the
    /// body's, not the toolpath's bead AABB: a slicer lays the model out on
    /// its own bed, so the toolpath's coordinates are not the body's frame.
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
        let point = crate::compute_targets::point3_length;
        let bead_domain = (
            point(min.map(|c| c * mm_to_m)),
            point(max.map(|c| c * mm_to_m)),
        );
        let body_box = body_aabb(&body).expect("the realized body has an AABB");
        let body_domain = (point(body_box.min), point(body_box.max));
        assert_ne!(bead_domain, body_domain, "the fixture tells the two apart");
        let Value::List(items) = lambda_of(&result) else {
            panic!("expected the zone payload");
        };
        assert_eq!(
            (items[0].clone(), items[1].clone()),
            body_domain,
            "the R0 domain is the body's AABB, not the toolpath's bead AABB"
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

    /// A counting stub slicer in `dir` that emits [`LADDER_GCODE`]: its path
    /// and the run counter it appends to.
    #[cfg(unix)]
    fn counting_stub(dir: &Path) -> (PathBuf, PathBuf) {
        let gcode = dir.join("ladder.gcode");
        std::fs::write(&gcode, LADDER_GCODE).expect("write the stub's G-code");
        let counter = dir.join("run-count");
        let stub = write_stub_script(
            dir,
            "counting-slicer",
            &emit_fixture_counting_body(&gcode, &counter),
        );
        (stub, counter)
    }

    /// (i) A fresh slice (no prior warm state) maps to R0 and donates a
    /// cache keyed on this body and these settings; the next dispatch with
    /// that state is a hit that re-runs no slicer.
    #[cfg(unix)]
    #[test]
    fn a_fresh_slice_donates_a_cache_the_next_dispatch_hits() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (stub, counter) = counting_stub(dir.path());
        let body = realized_body();
        let process = FdmProcess::decode(&fdm_process()).expect("the fixture process decodes");
        let key = slice_cache_key(&body, &slice_settings(&process))
            .expect("a realized body keys the slice cache");

        let ComputeOutcome::Completed {
            result,
            diagnostics,
            new_warm_state,
            cost_per_byte,
            ..
        } = dispatch(&inputs_at(1), &body, Some(&stub), None)
        else {
            panic!("a fresh slice completes");
        };
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(zone_laws(&result), ["OrthotropicMaterial"; 3]);
        assert!(
            cost_per_byte.is_some_and(|c| c > 0.0),
            "a fresh slice reports a positive cost_per_byte, got {cost_per_byte:?}"
        );
        assert_eq!(
            run_count(&counter),
            1,
            "the fresh slice ran the slicer once"
        );
        assert_carries_cache(&new_warm_state, key);

        let warm = new_warm_state.expect("the fresh slice donated its cache");
        let ComputeOutcome::Completed { result: again, .. } =
            dispatch(&inputs_at(1), &body, Some(&stub), Some(&warm))
        else {
            panic!("a cache hit completes");
        };
        assert_eq!(
            again, result,
            "the hit maps the cached toolpath to the same field"
        );
        assert_eq!(run_count(&counter), 1, "the cache hit re-runs no slicer");
    }

    /// A cached `toolpath` R0 cannot use gives the R-fast field, one Warning
    /// FdmSliceFailed whose message has every one of `needles`, and the cache
    /// carried forward.
    fn assert_unusable_toolpath_is_r_fast(toolpath: Toolpath, needles: &[&str]) {
        let dir = tempfile::tempdir().expect("tempdir");
        let slicer = absent_slicer(dir.path());
        let body = realized_body();
        let (prior, _) = cache_holding(&body, toolpath);
        let key = key_of(&prior);
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            new_warm_state,
            ..
        } = dispatch(&inputs_at(1), &body, Some(&slicer), Some(&prior))
        else {
            panic!("an unusable toolpath falls back, never fails");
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
        for needle in needles {
            assert!(
                diagnostic.message.contains(needle),
                "the message must have {needle:?}: {:?}",
                diagnostic.message
            );
        }
        assert_carries_cache(&new_warm_state, key);
    }

    /// (j) A cached toolpath with no bead is no usable R0 input.
    #[test]
    fn a_beadless_toolpath_falls_back_to_r_fast_and_keeps_the_cache() {
        let beadless = Toolpath {
            beads: Vec::new(),
            layers: Vec::new(),
            in_layer_adjacency: Vec::new(),
            inter_layer_adjacency: Vec::new(),
        };
        assert_unusable_toolpath_is_r_fast(beadless, &["no usable toolpath"]);
    }

    /// (j′) Neither is one R0 refuses to map: the warning names the zone and
    /// what the print lacks for it.
    #[test]
    fn a_toolpath_r0_refuses_falls_back_to_r_fast_naming_the_zone_and_keeps_the_cache() {
        let temperature_less = parsed(&LADDER_GCODE.replace("M104 S210\n", ""));
        assert!(
            temperature_less
                .beads
                .iter()
                .all(|b| b.nominal_temp.is_none()),
            "premise: no bead observed a temperature"
        );
        assert_unusable_toolpath_is_r_fast(
            temperature_less,
            &["no usable toolpath", "wall", "temperature"],
        );
    }

    /// (j″) A print that lays no infill bead is usable: R0 completes with the
    /// infill zone borrowed, and one Info says so.
    #[test]
    fn a_borrowed_zone_completes_r0_with_an_info_note() {
        let dir = tempfile::tempdir().expect("tempdir");
        let slicer = absent_slicer(dir.path());
        let body = realized_body();
        let (solid, _) = LADDER_GCODE
            .split_once(";TYPE:Internal infill")
            .expect("the fixture lays an infill bead");
        let (prior, _) = cache_holding(&body, parsed(solid));
        let outcome = dispatch(&inputs_at(1), &body, Some(&slicer), Some(&prior));
        let (result, diagnostics) = completed_diagnostics(&outcome);
        assert_eq!(zone_laws(result), ["OrthotropicMaterial"; 3]);
        let [note] = diagnostics else {
            panic!("expected exactly one note, got {diagnostics:?}");
        };
        assert_eq!(note.severity, Severity::Info, "{note:?}");
        assert!(note.message.contains("infill"), "{:?}", note.message);
    }

    /// A body realized only as a volume mesh (one tetrahedron spanning the
    /// same 40 × 20 × 10 mm box corners), under the fixture content hash.
    fn volume_only_body() -> [RealizationReadHandle; 1] {
        let mesh = reify_ir::VolumeMesh {
            vertices: vec![
                0.0, 0.0, 0.0, //
                0.04, 0.0, 0.0, //
                0.0, 0.02, 0.0, //
                0.0, 0.0, 0.01,
            ],
            connectivity: reify_ir::VolumeConnectivity::Tet {
                indices: vec![0, 1, 2, 3],
                order: reify_ir::ElementOrderTag::P1,
            },
            normals: None,
            boundary: None,
        };
        [RealizationReadHandle::new(
            RealizationNodeId::new("body", 0),
            ContentHash(0x1a5d_e7a1),
            Some(RealizedContent::VolumeMesh(Arc::new(mesh))),
        )]
    }

    /// (k) R0 selected on a body realized only as a volume mesh: there is no
    /// surface to export, so the slicer is never spawned. The R-fast field
    /// comes back with one Warning FdmSliceFailed naming the missing surface
    /// mesh, not a slicer failure.
    #[cfg(unix)]
    #[test]
    fn a_volume_mesh_only_body_falls_back_to_r_fast_without_spawning_the_slicer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (stub, counter) = counting_stub(dir.path());
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            new_warm_state,
            ..
        } = dispatch(&inputs_at(1), &volume_only_body(), Some(&stub), None)
        else {
            panic!("a body with no surface mesh falls back, never fails");
        };
        assert_eq!(run_count(&counter), 0, "nothing to slice: no spawn");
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
            diagnostic.message.contains("surface mesh"),
            "the message must name the missing surface mesh: {:?}",
            diagnostic.message
        );
        assert!(
            !diagnostic.message.contains("the slice failed"),
            "no slice was attempted: {:?}",
            diagnostic.message
        );
        assert!(new_warm_state.is_none(), "no prior cache, none made");
    }

    /// The field and the diagnostics of `outcome`, a `Completed` one.
    fn completed_diagnostics(outcome: &ComputeOutcome) -> (&Value, &[reify_core::Diagnostic]) {
        let ComputeOutcome::Completed {
            result,
            diagnostics,
            ..
        } = outcome
        else {
            panic!("expected Completed, got {outcome:?}");
        };
        (result, diagnostics)
    }

    /// (l) INV-PD-1: a provenance param is a citation record the ladder never
    /// reads. Off its default the field is unchanged and a ParamNotApplicable
    /// Warning names it, on the R-fast rung and on an unrealized body alike.
    /// The fixture process without it draws no such warning: its hand-built
    /// material is honored here, unlike on `fdm::slice`.
    #[test]
    fn a_provenance_off_its_default_completes_with_a_not_applicable_warning() {
        const PATH: &str = "FDMProcess.infill_density_provenance";
        let body = realized_body();
        let plain = inputs_at(0);
        let mut cited = inputs_at(0);
        cited[1] = with_field(
            fdm_process(),
            "infill_density_provenance",
            provenance_citing("a measured coupon"),
        );
        for realizations in [&body[..], &[]] {
            let plain_outcome = dispatch(&plain, realizations, None, None);
            let (plain_field, plain_diagnostics) = completed_diagnostics(&plain_outcome);
            assert!(
                !plain_diagnostics
                    .iter()
                    .any(|d| d.code == Some(DiagnosticCode::ParamNotApplicable)),
                "the fixture process draws no not-applicable warning: {plain_diagnostics:?}"
            );
            let cited_outcome = dispatch(&cited, realizations, None, None);
            let (field, diagnostics) = completed_diagnostics(&cited_outcome);
            assert_eq!(field, plain_field, "a citation changes no field");
            assert!(
                diagnostics.iter().any(|d| d.severity == Severity::Warning
                    && d.code == Some(DiagnosticCode::ParamNotApplicable)
                    && d.message.contains(PATH)),
                "a ParamNotApplicable warning must name {PATH}: {diagnostics:?}"
            );
        }
    }
}
