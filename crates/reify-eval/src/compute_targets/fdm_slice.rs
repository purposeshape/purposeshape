// SPDX-License-Identifier: AGPL-3.0-or-later

//! Trampoline for `fdm::slice` — the PrusaSlicer-subprocess ComputeNode that
//! turns an FDM body + `FDMProcess` into a structured `Toolpath` value (task η /
//! 3789, slice 2 of `docs/prds/v0_5/fdm-as-printed-fea.md`).
//!
//! Mirrors the task-δ split (`as_printed_material.rs`): the pure subprocess core
//! (discover / compose / run / parse) lives in `reify_fdm::slice`; this module
//! holds the eval-side trampoline, the `Toolpath → Value::StructureInstance`
//! marshalling, and the full-reslice-with-cache warm state.
//!
//! When PrusaSlicer is absent from `$PATH` (the W_FDM_SLICER_UNAVAILABLE case,
//! PRD open Q4) the node degrades honestly: it still emits a (degraded/empty)
//! `Toolpath` value plus a single `Severity::Info` diagnostic carrying
//! `DiagnosticCode::FdmSlicerUnavailable` — never an error.
//
// The trampoline + warm-state cache are built across task η steps 15–18; the
// `Toolpath → Value` marshalling below lands first (steps 13–14).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use reify_core::{Diagnostic, DiagnosticCode};
use reify_fdm::{
    Bead, BeadRole, Layer, SliceError, SliceSettings, Toolpath, infill_pattern_arg, slice_body,
};
use reify_ir::field_disposition::{AllowlistedField, FieldDispositionDeclaration};
use reify_ir::{OpaqueState, Value};

use super::stdlib_inputs::{
    DecodeStdlibInput, FdmProcess, FdmSliceOptions, InputDecodeError, check_fdm_slice_inputs,
    positional, with_honored_set_warnings,
};
use super::structure;
use crate::{CancellationHandle, ComputeOutcome, RealizationReadHandle};

/// Marshal a [`Toolpath`] into a `Value::StructureInstance` named `"Toolpath"`
/// whose `beads` / `layers` Lists hold nested `Bead` / `Layer` structures and
/// whose `in_layer_adjacency` / `inter_layer_adjacency` Lists hold `(lo, hi)`
/// index pairs (each a 2-element `Int` List).
///
/// This is the idiomatic, content-hash-deterministic carrier for a structured
/// Rust result (mirrors `as_printed_material`'s `AnisotropicMaterial`
/// marshalling): a [`Toolpath`] holds only order-stable `Vec`s, so the produced
/// Value is byte-stable run-to-run for a given Toolpath.
///
/// # Units: the DSL-visible surface is SI and dimensioned
///
/// THIS FUNCTION IS THE UNIT-REGIME BOUNDARY, and this is its canonical
/// statement — `reify_fdm::Toolpath` stays in native G-code millimetres /
/// mm·min⁻¹ / °C (see that struct's docs for why), and the projection built
/// here converts, for EVERY dimensional field, because a half-SI surface would
/// leave the rule unstatable:
///
/// - `width` / `height` / `layer_z` / `Layer.z` → `Length` (SI metres)
/// - the centerline → `Point3<Length>`, the shape `resolve_point3_length_arg`
///   requires of any point passed to a geometry builtin
/// - `speed` → `Velocity` (m·s⁻¹, from mm·min⁻¹)
/// - `nominal_temp` → `Temperature` (K, from °C via the +273.15 the language
///   itself declares for `degC`)
/// - `nominal_temp_observed` → `Bool`, `false` exactly when the parser saw no
///   `M104`/`M109` before the bead, in which case `nominal_temp` carries the
///   `0degC` not-observed sentinel ([`NOT_OBSERVED_NOMINAL_TEMP_C`])
///
/// `layer_index` / `index` / `bead_indices` stay `Int` and
/// `nominal_temp_observed` stays `Bool`: dimensionless by nature. Because each
/// field's declared type now names its own unit, there is no carve-out left to
/// remember or to document. The `.ri` half of the
/// contract is `crates/reify-compiler/stdlib/fdm_slice.ri`, whose declared
/// field types must agree with the list above; `fdm_slice_e2e.rs`'s
/// `stdlib_bead_and_layer_fields_declare_the_si_dimensioned_regime` is what
/// keeps the two in agreement.
///
/// Each conversion is spelled by the native-unit constructor it needs
/// (`super::length_mm` / `point3_length_mm` / `velocity_mm_per_min` /
/// `temperature_deg_c`), so no factor is written at a call site here. The
/// OUTBOUND direction is separate and deliberately unshared: the PrusaSlicer
/// boundary scales m→mm by an explicit `* 1000.0` (`read_slice_settings`, and
/// the STL write reached from `export_body_stl`).
pub fn toolpath_to_value(tp: &Toolpath) -> Value {
    structure(
        "Toolpath",
        vec![
            ("beads", Value::List(tp.beads.iter().map(bead_to_value).collect())),
            ("layers", Value::List(tp.layers.iter().map(layer_to_value).collect())),
            ("in_layer_adjacency", adjacency_list(&tp.in_layer_adjacency)),
            ("inter_layer_adjacency", adjacency_list(&tp.inter_layer_adjacency)),
        ],
    )
}

/// The honest-degradation Toolpath value for the slicer-absent
/// (W_FDM_SLICER_UNAVAILABLE) path: a well-formed `Toolpath` structure with
/// empty `beads` / `layers` / adjacency Lists. Built via [`toolpath_to_value`]
/// on an empty Toolpath so it is field-shape-identical to a real slice result.
///
/// The production consumer is `fdm_slice_dispatch`'s slicer-absent (`slicer_bin
/// == None`) arm, so this is live in non-test builds.
pub(crate) fn degraded_toolpath_value() -> Value {
    toolpath_to_value(&Toolpath {
        beads: Vec::new(),
        layers: Vec::new(),
        in_layer_adjacency: Vec::new(),
        inter_layer_adjacency: Vec::new(),
    })
}

/// The °C value `nominal_temp` carries for a bead with no observed
/// temperature. It must equal the stdlib `Bead.nominal_temp` default
/// (`0degC`), so a marshalled unobserved bead and a default-constructed
/// `Bead()` agree; `fdm_slice_e2e.rs`'s sentinel-agreement test pins that
/// equality.
const NOT_OBSERVED_NOMINAL_TEMP_C: f64 = 0.0;

/// Marshal one [`Bead`] into a `Bead` `StructureInstance`.
fn bead_to_value(b: &Bead) -> Value {
    let centerline = Value::List(
        b.centerline
            .iter()
            .map(|p| super::point3_length_mm(*p))
            .collect(),
    );
    structure(
        "Bead",
        vec![
            ("centerline", centerline),
            ("width", super::length_mm(b.width)),
            ("height", super::length_mm(b.height)),
            ("role", bead_role_value(b.role)),
            ("layer_index", Value::Int(b.layer_index as i64)),
            ("layer_z", super::length_mm(b.layer_z)),
            (
                "nominal_temp",
                super::temperature_deg_c(b.nominal_temp.unwrap_or(NOT_OBSERVED_NOMINAL_TEMP_C)),
            ),
            (
                "nominal_temp_observed",
                Value::Bool(b.nominal_temp.is_some()),
            ),
            ("speed", super::velocity_mm_per_min(b.speed)),
        ],
    )
}

/// Marshal one [`Layer`] into a `Layer` `StructureInstance`.
fn layer_to_value(l: &Layer) -> Value {
    let bead_indices = Value::List(
        l.bead_indices
            .iter()
            .map(|&i| Value::Int(i as i64))
            .collect(),
    );
    structure(
        "Layer",
        vec![
            ("index", Value::Int(l.index as i64)),
            ("z", super::length_mm(l.z)),
            ("bead_indices", bead_indices),
        ],
    )
}

/// INV-PD-2's C1′ declaration for the `Toolpath` `fdm::slice` builds through
/// [`toolpath_to_value`]. A real slice writes every list from the parsed
/// G-code, but the slicer-absent arm's [`degraded_toolpath_value`] writes all
/// four as empty lists field-shape-identical to a slice that laid no bead, an
/// empty list masquerading as computed (C2′), which #12122 owns.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by fdm_slice's every_fdm_slice_disposition_declaration_holds via compute_targets::test_support::assert_declarations_hold and by the PVAC gate
pub(crate) const FDM_SLICE_TOOLPATH_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "fdm::slice",
    structure: "Toolpath",
    populated: &[],
    degraded: &[],
    allowlisted: &[
        AllowlistedField { field: "beads", owner: 12122 },
        AllowlistedField { field: "layers", owner: 12122 },
        AllowlistedField { field: "in_layer_adjacency", owner: 12122 },
        AllowlistedField { field: "inter_layer_adjacency", owner: 12122 },
    ],
};

/// INV-PD-2's C1′ declaration for each `Layer` `fdm::slice` builds through
/// [`layer_to_value`]: every field is the parsed toolpath's layer.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by fdm_slice's every_fdm_slice_disposition_declaration_holds via compute_targets::test_support::assert_declarations_hold and by the PVAC gate
pub(crate) const FDM_SLICE_LAYER_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "fdm::slice",
    structure: "Layer",
    populated: &[
        "index",
        "z",
        "bead_indices",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for each `Bead` `fdm::slice` builds through
/// [`bead_to_value`]: every field is the parsed bead, except `nominal_temp`,
/// which holds the 0 °C [`NOT_OBSERVED_NOMINAL_TEMP_C`] sentinel when the
/// parser saw no M104/M109, a measured-looking value #12122 owns.
/// `nominal_temp_observed` is the parser's own observation flag.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by fdm_slice's every_fdm_slice_disposition_declaration_holds via compute_targets::test_support::assert_declarations_hold and by the PVAC gate
pub(crate) const FDM_SLICE_BEAD_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "fdm::slice",
    structure: "Bead",
    populated: &[
        "centerline",
        "width",
        "height",
        "role",
        "layer_index",
        "layer_z",
        "nominal_temp_observed",
        "speed",
    ],
    degraded: &[],
    allowlisted: &[
        AllowlistedField { field: "nominal_temp", owner: 12122 },
    ],
};

/// Map a [`BeadRole`] to its `BeadRole::<Variant>` enum [`Value`]. The variant
/// names match the stdlib `BeadRole` enum (`fdm_slice.ri`, step-20) and the
/// `reify_fdm::slice::serialize_toolpath_canonical` role spelling.
fn bead_role_value(role: BeadRole) -> Value {
    let variant = match role {
        BeadRole::Perimeter => "Perimeter",
        BeadRole::SolidInfill => "SolidInfill",
        BeadRole::SparseInfill => "SparseInfill",
        BeadRole::Bridge => "Bridge",
        BeadRole::Support => "Support",
    };
    Value::enum_unit("BeadRole", variant)
}

/// Marshal a list of `(lo, hi)` bead-index adjacency pairs into a `List` of
/// 2-element `Int` `List`s.
fn adjacency_list(pairs: &[(usize, usize)]) -> Value {
    Value::List(
        pairs
            .iter()
            .map(|&(lo, hi)| Value::List(vec![Value::Int(lo as i64), Value::Int(hi as i64)]))
            .collect(),
    )
}

// ── ComputeNode trampoline ──────────────────────────────────────────────────

/// The production slicer discovery: the first of
/// [`reify_fdm::DEFAULT_SLICER_NAMES`] found on this process's `$PATH`. PATH is
/// read raw with `var_os`, so a non-UTF-8 PATH is searched as-is and an unset
/// PATH stays unset.
///
/// [`fdm_slice_trampoline`] discovers its slicer through this function. A test
/// that must know whether the trampoline will run a real slicer or take the
/// degraded path calls it too, so the two cannot drift apart.
pub fn discover_default_slicer() -> Option<PathBuf> {
    reify_fdm::discover_slicer(
        std::env::var_os("PATH").as_deref(),
        reify_fdm::DEFAULT_SLICER_NAMES,
    )
}

/// `@optimized("fdm::slice")` ComputeNode trampoline.
///
/// Discovers a PrusaSlicer binary on `$PATH` through
/// [`discover_default_slicer`] (the production discovery step), then delegates
/// to [`fdm_slice_dispatch`] with the resolved binary. Splitting
/// the resolved-binary out as an explicit [`fdm_slice_dispatch`] parameter is the
/// **race-free test seam**: unit tests force the slicer-absent / stub-slicer
/// paths by passing `slicer_bin` directly, never by mutating `$PATH` via
/// `env::set_var` (which the codebase forbids — process-global env writes race
/// across the test harness's threads).
pub fn fdm_slice_trampoline(
    value_inputs: &[Value],
    realization_inputs: &[RealizationReadHandle],
    _options: &Value,
    prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    let slicer = discover_default_slicer();
    fdm_slice_dispatch(
        value_inputs,
        realization_inputs,
        slicer.as_deref(),
        prior_warm_state,
        cancellation,
    )
}

/// The core `fdm::slice` dispatch, parameterised on the **already-resolved**
/// slicer binary (`slicer_bin`) so tests can inject `None` / a stub without
/// touching `$PATH`.
///
/// - `slicer_bin == None` → the W_FDM_SLICER_UNAVAILABLE path (PRD open Q4):
///   degrade honestly to a [`degraded_toolpath_value`] (empty `Toolpath`) plus a
///   single `Severity::Info` [`Diagnostic`] coded
///   [`DiagnosticCode::FdmSlicerUnavailable`] — never an error, so the graph
///   stays live and the "FDMSlice on a body emits a Toolpath" signal holds.
/// - `slicer_bin == Some(_)` → the present-slicer path (subprocess run with
///   cooperative cancellation + reslice-with-cache warm state) lands in step-18.
///
/// The inputs are decoded, then checked against `fdm::slice`'s INV-PD-1
/// declarations, before either path: a param the slice does not yet honor,
/// set off its default, fails the node, and every outcome after the check
/// leads with its not-applicable warnings.
pub(crate) fn fdm_slice_dispatch(
    value_inputs: &[Value],
    realization_inputs: &[RealizationReadHandle],
    slicer_bin: Option<&Path>,
    prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    // A faulty FDMProcess or FDMSliceOptions fails the node whether or not a
    // slicer is installed, and an unresolved one fails quietly.
    let (settings, warnings) = match read_slice_settings(value_inputs) {
        Ok(read) => read,
        Err(err) => return err.into_failed("fdm_slice"),
    };
    with_honored_set_warnings(
        slice_with_settings(
            &settings,
            realization_inputs,
            slicer_bin,
            prior_warm_state,
            cancellation,
        ),
        warnings,
    )
}

/// [`fdm_slice_dispatch`] once its inputs have decoded and passed the
/// INV-PD-1 check: the slicer-absent degradation, a cache HIT, or a fresh
/// slice.
fn slice_with_settings(
    settings: &SliceSettings,
    realization_inputs: &[RealizationReadHandle],
    slicer_bin: Option<&Path>,
    prior_warm_state: Option<&OpaqueState>,
    cancellation: &CancellationHandle,
) -> ComputeOutcome {
    let Some(bin) = slicer_bin else {
        return ComputeOutcome::Completed {
            result: degraded_toolpath_value(),
            new_warm_state: None,
            cost_per_byte: None,
            diagnostics: vec![
                Diagnostic::info(
                    "fdm_slice: no PrusaSlicer binary found on $PATH; emitting an empty \
                     Toolpath. Install PrusaSlicer (or put it on $PATH) to produce a real \
                     toolpath.",
                )
                .with_code(DiagnosticCode::FdmSlicerUnavailable),
            ],
            structured_detail: vec![],
        };
    };

    // ── present-slicer path: key the reslice cache on the settings, run ────────
    // A body realization handle is REQUIRED to key the reslice cache: the content
    // hash is the only distinguishing input between two bodies under identical
    // settings. Collapsing to a 0 sentinel when absent would alias distinct
    // realization-less bodies and confuse a genuine content_hash == 0 realization.
    // A realization-less dispatch is therefore NON-CACHEABLE: no HIT lookup and
    // no warm-state donation. The slicer still runs and cost_per_byte is reported.
    let cache_key = slice_cache_key(realization_inputs, settings);

    // Cache HIT: a prior warm state keyed identically → reuse the cached Toolpath
    // value and skip the subprocess entirely (the η "full-reslice-with-cache"
    // reuse). The Arc makes the re-donation an O(1) refcount bump.
    if let Some(key) = cache_key.as_ref()
        && let Some(cache) = prior_warm_state.and_then(|s| s.downcast_ref::<FdmSliceCache>())
        && cache.key == *key
    {
        let cost = hit_cost(cache);
        return completed_with_cache(cache.clone(), cost);
    }

    // Cache MISS: export the body realization to a temp STL (the slicer's input
    // model), then slice + parse with cooperative cancellation.
    let start = Instant::now();
    match slice_realized_body(realization_inputs, settings, bin, cancellation) {
        Ok(toolpath) => {
            let elapsed = start.elapsed();
            let value = toolpath_to_value(&toolpath);
            match cache_key {
                Some(key) => {
                    let cache = FdmSliceCache {
                        key,
                        result: Arc::new(value),
                    };
                    let cost_per_byte = fresh_slice_cost(elapsed, cache.estimated_size_bytes());
                    completed_with_cache(cache, cost_per_byte)
                }
                // Non-cacheable: the cost is measured against the size the
                // toolpath value would occupy as this node's warm state.
                None => {
                    let size =
                        std::mem::size_of::<FdmSliceCacheKey>() + value_size_estimate(&value);
                    completed_no_cache(value, fresh_slice_cost(elapsed, size))
                }
            }
        }
        // Cancellation: the engine's Cancelled arm already leaves the prior cache +
        // output VCs intact — the trampoline only signals the outcome.
        Err(SliceError::Cancelled) => ComputeOutcome::Cancelled,
        // A genuine export / slicer / parse / io failure surfaces as Failed (an
        // Error diagnostic); SlicerUnavailable never reaches here (bin is Some).
        Err(e) => slice_failure(e),
    }
}

/// Export the body realization to a temp STL (the slicer's input model), then
/// slice it with `bin` and parse the G-code, polling `cancellation`
/// cooperatively. A failed STL export is a [`SliceError::Io`]. Shared by
/// [`fdm_slice_dispatch`] and the `fdm::as_printed_material` ladder's R0 rung.
pub(crate) fn slice_realized_body(
    realization_inputs: &[RealizationReadHandle],
    settings: &SliceSettings,
    bin: &Path,
    cancellation: &CancellationHandle,
) -> Result<Toolpath, SliceError> {
    let (_body_dir, body_path) = export_body_stl(realization_inputs).map_err(|e| {
        SliceError::Io(format!(
            "failed to export the body to an STL for slicing: {e}"
        ))
    })?;
    let cancel_poll = || cancellation.is_cancelled();
    slice_body(
        Some(bin),
        &body_path,
        settings,
        &cancel_poll,
        SLICE_CANCEL_GRACE,
    )
}

// ── present-slicer helpers: settings, cache key, warm state, STL export ─────────

/// SIGTERM→grace→SIGKILL window forwarded to [`slice_body`] for cooperative
/// cancellation (the child is always reaped — no orphan/zombie).
const SLICE_CANCEL_GRACE: Duration = Duration::from_millis(500);

/// The mechanically-relevant [`SliceSettings`] of the `FDMProcess` at
/// `value_inputs[1]` (the stdlib `fdm_slice(body, process, options)` arg
/// order), decoded once through [`FdmProcess`]: no field falls back to a
/// default.
///
/// The `FDMSliceOptions` at `value_inputs[2]` is decoded too, for validation
/// only: its `target_fidelity` must name a fidelity rung (0 or 1, otherwise a
/// coded error) and is otherwise not applicable, because the slice is the
/// same whatever the rung.
///
/// Both decode first, so a malformed input reports as malformed; then
/// [`check_fdm_slice_inputs`] holds them to `fdm::slice`'s INV-PD-1
/// declarations, and its not-applicable warnings come back beside the
/// settings.
fn read_slice_settings(
    value_inputs: &[Value],
) -> Result<(SliceSettings, Vec<Diagnostic>), InputDecodeError> {
    let process_value = positional(value_inputs, 1, "process")?;
    let process = FdmProcess::decode(process_value)?;
    let options_value = positional(value_inputs, 2, "options")?;
    FdmSliceOptions::decode(options_value)?;
    let warnings = check_fdm_slice_inputs(process_value, options_value)?;
    Ok((slice_settings(&process), warnings))
}

/// The mechanically-relevant [`SliceSettings`] of a decoded `FDMProcess`.
pub(crate) fn slice_settings(process: &FdmProcess) -> SliceSettings {
    SliceSettings {
        // `SliceSettings.layer_height` is in mm, passed verbatim to PrusaSlicer
        // `--layer-height`: the outbound m -> mm boundary.
        layer_height: process.layer_height * 1000.0,
        walls: process.walls,
        top_bottom_layers: process.top_bottom_layers,
        infill_density: process.infill_density,
        infill_pattern: process.infill_pattern,
    }
}

/// Deterministic hash of the slicing-relevant settings — the "composed-settings
/// hash" half of [`FdmSliceCacheKey`]. Uses the canonical `infill_pattern_arg`
/// spelling + bit-exact `f64`s so identical settings hash identically
/// (`DefaultHasher` is fixed-seeded, so this is stable within a process — all the
/// cache key needs, since the key is recomputed-and-compared in the same run).
fn settings_hash(s: &SliceSettings) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.layer_height.to_bits().hash(&mut h);
    s.walls.hash(&mut h);
    s.top_bottom_layers.hash(&mut h);
    s.infill_density.to_bits().hash(&mut h);
    infill_pattern_arg(s.infill_pattern).hash(&mut h);
    h.finish()
}

/// Content-hash cache key for a `fdm::slice` dispatch: the body realization's
/// content hash plus the composed-settings hash. Identical `(body, settings)` →
/// identical key → a warm-state cache HIT that skips the subprocess (PRD η).
///
/// NOTE: `value_inputs[2]` (`FDMSliceOptions`, currently just `target_fidelity`)
/// is deliberately EXCLUDED from the key — and is safe to exclude — ONLY because
/// `target_fidelity` is validated ([`read_slice_settings`]) but never reaches
/// the slicer: the slice is the same whatever the rung. Any options
/// field that changes slicer output MUST be folded into `settings_hash` (or
/// otherwise into this key); otherwise a HIT keyed only on `(body, process)`
/// would silently return a Toolpath sliced with the wrong settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FdmSliceCacheKey {
    body_hash: u128,
    settings_hash: u64,
}

/// The reslice cache key of slicing `realization_inputs[0]` with `settings`,
/// or `None` with no body realization handle: the content hash is the only
/// input distinguishing two bodies under identical settings, so a
/// realization-less slice is non-cacheable rather than keyed on a sentinel.
pub(crate) fn slice_cache_key(
    realization_inputs: &[RealizationReadHandle],
    settings: &SliceSettings,
) -> Option<FdmSliceCacheKey> {
    realization_inputs
        .first()
        .map(|body| body_slice_cache_key(body, settings))
}

/// The reslice cache key of slicing the realized `body` with `settings`.
pub(crate) fn body_slice_cache_key(
    body: &RealizationReadHandle,
    settings: &SliceSettings,
) -> FdmSliceCacheKey {
    FdmSliceCacheKey {
        body_hash: body.content_hash.0,
        settings_hash: settings_hash(settings),
    }
}

/// Warm-state cache entry for a completed slice: the key it was computed for plus
/// the marshalled Toolpath `Value` (behind an `Arc` so a HIT re-donation is an
/// O(1) refcount bump). Modelled on `trajectory_ops::ComputeResultCache<K>`.
#[derive(Clone)]
struct FdmSliceCache {
    key: FdmSliceCacheKey,
    result: Arc<Value>,
}

impl FdmSliceCache {
    /// Coarse heap-size estimate (the flat key + the marshalled Toolpath tree).
    fn estimated_size_bytes(&self) -> usize {
        std::mem::size_of::<FdmSliceCacheKey>() + value_size_estimate(self.result.as_ref())
    }
}

/// `cost_per_byte` for a fresh slice: its measured wall-clock time over the
/// size in bytes of the warm state it donates, the cache's
/// `estimated_cold_compute_time_secs / size_bytes`. `None` when either is
/// zero. The one fresh-slice cost policy, shared by `fdm::slice` and the
/// `fdm::as_printed_material` ladder.
pub(crate) fn fresh_slice_cost(elapsed: Duration, warm_state_bytes: usize) -> Option<f64> {
    let secs = elapsed.as_secs_f64();
    (secs > 0.0 && warm_state_bytes > 0).then(|| secs / warm_state_bytes as f64)
}

/// `cost_per_byte` for a cache HIT re-donation: the inverse heap size (the
/// `trajectory_ops::completed_donating` convention for a cheap reuse). The fresh
/// MISS path uses [`fresh_slice_cost`] instead.
fn hit_cost(cache: &FdmSliceCache) -> Option<f64> {
    let size = cache.estimated_size_bytes();
    (size > 0).then(|| 1.0 / size as f64)
}

/// Build a `Completed` outcome donating `cache` as the node's warm state, with
/// the given `cost_per_byte`. One deep clone for the output value cell; the
/// warm-state copy reuses the same `Arc<Value>`.
fn completed_with_cache(cache: FdmSliceCache, cost_per_byte: Option<f64>) -> ComputeOutcome {
    let result = cache.result.as_ref().clone();
    let size = cache.estimated_size_bytes();
    ComputeOutcome::Completed {
        result,
        new_warm_state: Some(OpaqueState::new(cache, size)),
        cost_per_byte,
        diagnostics: Vec::new(),
        structured_detail: vec![],
    }
}

/// Build a `Completed` outcome WITHOUT donating warm state (the realization-absent
/// path). Mirrors [`completed_with_cache`] so both success arms stay in sync if
/// future changes add diagnostics or new fields to `ComputeOutcome::Completed`.
fn completed_no_cache(result: Value, cost_per_byte: Option<f64>) -> ComputeOutcome {
    ComputeOutcome::Completed {
        result,
        new_warm_state: None,
        cost_per_byte,
        diagnostics: Vec::new(),
        structured_detail: vec![],
    }
}

/// FDM slicing's one non-decode failure: one uncoded Error naming `detail`;
/// decode failures go through [`InputDecodeError::into_failed`] instead.
fn slice_failure(detail: impl std::fmt::Display) -> ComputeOutcome {
    ComputeOutcome::failed(vec![Diagnostic::error(format!("fdm_slice: {detail}"))])
}

/// Coarse heap-size estimate of a `Value` tree (mirrors
/// `trajectory_ops::value_size_estimate`; kept local — that copy is private to
/// `trajectory_ops`).
fn value_size_estimate(v: &Value) -> usize {
    let base = std::mem::size_of::<Value>();
    match v {
        Value::String(s) => base + s.len(),
        Value::List(items) | Value::Point(items) | Value::Vector(items) => {
            base + items.iter().map(value_size_estimate).sum::<usize>()
        }
        Value::StructureInstance(d) => {
            base + d.type_name.len()
                + d.fields
                    .iter()
                    .map(|(k, val)| k.len() + value_size_estimate(val))
                    .sum::<usize>()
        }
        _ => base,
    }
}

/// Export the body realization (`realization_inputs[0]`) to a temp **binary STL**
/// — the model file the slicer consumes. Writes the surface mesh when present;
/// otherwise a minimal empty (zero-triangle) STL (the slicer-stub tests ignore
/// the model, and a real slicer simply yields an empty toolpath for empty input).
/// Returns the owning `TempDir` (kept alive until slicing finishes) + the path.
fn export_body_stl(
    realization_inputs: &[RealizationReadHandle],
) -> std::io::Result<(tempfile::TempDir, PathBuf)> {
    use std::io::Write as _;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("reify-body.stl");
    let mut f = std::io::BufWriter::new(std::fs::File::create(&path)?);
    match realization_inputs.first().and_then(|h| h.surface_mesh()) {
        Some(mesh) => {
            // Reify geometry is in SI metres, but PrusaSlicer (and the binary-STL
            // convention it follows) interprets STL coordinates as millimetres.
            // The metre→millimetre conversion now lives INSIDE `write_stl_binary`
            // (task #6187), which takes metres and emits millimetres, so this
            // caller hands it the mesh unscaled: a 10mm part is still presented
            // as 10mm, consistent with the layer_height mm contract. Do NOT
            // re-apply a ×1000 here — that would make this path 1,000,000×.
            // `export_body_stl_scales_metres_to_millimetres` is the guard.
            reify_ir::write_stl_binary(mesh, &mut f)?;
        }
        // Minimal valid binary STL: 80-byte header + a u32 zero triangle count.
        None => {
            f.write_all(&[0u8; 80])?;
            f.write_all(&0u32.to_le_bytes())?;
        }
    }
    f.flush()?;
    Ok((dir, path))
}

#[cfg(test)]
mod tests {
    // `super::*` re-exports the module's `reify_fdm::{Bead, BeadRole, Layer,
    // Toolpath}` + `reify_ir::Value` imports alongside `toolpath_to_value`.
    use super::*;
    use reify_core::DimensionVector;

    use super::super::stdlib_inputs::test_support::{
        assert_one_coded_error, assert_quiet_failure, fdm_process, fdm_slice_options, with_field,
        without_field,
    };
    #[cfg(unix)]
    use crate::compute_targets::slicer_stub::{
        emit_fixture_body, emit_fixture_counting_body, run_count, write_stub_script,
    };

    /// The `[body, FDMProcess, FDMSliceOptions]` value inputs: a complete
    /// FDMProcess and FDMSliceOptions, which `read_slice_settings` decodes;
    /// the body is not read from `value_inputs`. The process carries the
    /// declared default material, so the INV-PD-1 check adds no warning and
    /// a test can count the slice's own diagnostics.
    fn slice_inputs() -> [Value; 3] {
        [
            Value::Undef,
            process_with_the_declared_material(),
            fdm_slice_options(),
        ]
    }

    /// `fdm_process()` with the stdlib's declared default material,
    /// `ABS_Plastic()`. The fixture's hand-built material is not applicable
    /// to a slice, so it draws a warning ([`a_material_off_its_default_completes_with_a_not_applicable_warning`]).
    fn process_with_the_declared_material() -> Value {
        let Value::StructureInstance(defaults) =
            reify_test_support::stdlib_defaults::stdlib_default_instance("FDMProcess")
        else {
            panic!("the stdlib's FDMProcess() is a structure instance");
        };
        let material = defaults
            .fields
            .get("material")
            .cloned()
            .expect("FDMProcess declares a default material");
        with_field(fdm_process(), "material", material)
    }

    /// A hand-built 2-bead / 2-layer Toolpath with one in-layer and one
    /// inter-layer adjacency pair — the marshalling fixture for
    /// [`toolpath_to_value`]. `toolpath_to_value` is a pure projection of the
    /// struct, so the (otherwise odd) shared `(0, 1)` pair on both adjacency
    /// lists is fine: the test distinguishes the two lists by field name.
    fn sample_toolpath() -> Toolpath {
        let bead0 = Bead {
            centerline: vec![[0.0, 0.0, 0.2], [10.0, 0.0, 0.2]],
            width: 0.45,
            height: 0.2,
            role: BeadRole::Perimeter,
            layer_index: 0,
            layer_z: 0.2,
            nominal_temp: Some(210.0),
            speed: 1800.0,
        };
        let bead1 = Bead {
            centerline: vec![[0.0, 0.0, 0.4], [10.0, 0.0, 0.4], [10.0, 5.0, 0.4]],
            width: 0.50,
            height: 0.2,
            role: BeadRole::SolidInfill,
            layer_index: 1,
            layer_z: 0.4,
            nominal_temp: Some(215.0),
            speed: 2400.0,
        };
        Toolpath {
            beads: vec![bead0, bead1],
            layers: vec![
                Layer {
                    index: 0,
                    z: 0.2,
                    bead_indices: vec![0],
                },
                Layer {
                    index: 1,
                    z: 0.4,
                    bead_indices: vec![1],
                },
            ],
            in_layer_adjacency: vec![(0, 1)],
            inter_layer_adjacency: vec![(0, 1)],
        }
    }

    /// Read a named field of a [`Value::StructureInstance`], panicking with a
    /// helpful message if `v` is not a structure or the field is absent-shaped.
    fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
        match v {
            Value::StructureInstance(d) => d.fields.get(key),
            other => panic!("expected a StructureInstance, got {other:?}"),
        }
    }

    /// Unwrap a [`Value::List`] to its element slice.
    fn as_list(v: &Value) -> &[Value] {
        match v {
            Value::List(items) => items,
            other => panic!("expected a List, got {other:?}"),
        }
    }

    /// Assert that `v` is a `Value::Scalar` carrying exactly `dimension` and an
    /// `si_value` equal to `expected_si` to a 1e-12 **relative** tolerance.
    ///
    /// The dimension is checked as well as the magnitude: a magnitude-only
    /// assertion would let a right-number/wrong-dimension Scalar through, which
    /// is precisely the defect class this surface's conversion has to rule out.
    ///
    /// Relative rather than `assert_eq!` because `Value::Scalar` equality is
    /// bitwise over f64. Every expected value here is ONE f64 operation from a
    /// fixture literal, so its relative error is ≤ 2^-53 ≈ 1.11e-16 plus ~1e-16
    /// of literal representation error — 1e-12 clears that by >3000x while
    /// still failing any real unit error (the smallest of which is 1000x).
    fn assert_scalar(v: &Value, expected_si: f64, dimension: DimensionVector, what: &str) {
        match v {
            Value::Scalar {
                si_value,
                dimension: d,
            } => {
                assert_eq!(
                    *d, dimension,
                    "{what}: expected dimension {dimension:?}, got {d:?}"
                );
                let tol = expected_si.abs() * 1e-12;
                assert!(
                    (si_value - expected_si).abs() <= tol,
                    "{what}: expected si_value ~= {expected_si} (tol {tol}), got {si_value}"
                );
            }
            other => panic!("{what}: expected a dimensioned Value::Scalar, got {other:?}"),
        }
    }

    /// [`assert_scalar`] specialised to `DimensionVector::LENGTH` — the check
    /// every marshalled geometry field (and every centerline coordinate) must
    /// satisfy, in SI metres.
    fn assert_length(v: &Value, expected_m: f64, what: &str) {
        assert_scalar(v, expected_m, DimensionVector::LENGTH, what);
    }

    /// The top-level value is a `StructureInstance` named `Toolpath` carrying a
    /// `beads` List of 2 and a `layers` List of 2 `Layer` structures.
    #[test]
    fn toolpath_to_value_yields_named_toolpath_structure() {
        let v = toolpath_to_value(&sample_toolpath());

        match &v {
            Value::StructureInstance(d) => assert_eq!(d.type_name, "Toolpath"),
            other => panic!("expected a Toolpath StructureInstance, got {other:?}"),
        }

        let beads = as_list(field(&v, "beads").expect("beads field present"));
        assert_eq!(beads.len(), 2, "two beads");
        for b in beads {
            match b {
                Value::StructureInstance(d) => assert_eq!(d.type_name, "Bead"),
                other => panic!("expected a Bead StructureInstance, got {other:?}"),
            }
        }

        let layers = as_list(field(&v, "layers").expect("layers field present"));
        assert_eq!(layers.len(), 2, "two layers");
        match &layers[0] {
            Value::StructureInstance(d) => assert_eq!(d.type_name, "Layer"),
            other => panic!("expected a Layer StructureInstance, got {other:?}"),
        }
        assert_eq!(field(&layers[0], "index"), Some(&Value::Int(0)));
        // 0.2 mm -> 2.0e-4 m, Length-dimensioned (the DSL-visible surface is SI).
        assert_length(
            field(&layers[0], "z").expect("layer z field"),
            2.0e-4,
            "layer 0 z (0.2 mm)",
        );
        let bead_indices = as_list(field(&layers[1], "bead_indices").expect("bead_indices"));
        assert_eq!(bead_indices.len(), 1);
        assert_eq!(bead_indices[0], Value::Int(1), "layer 1 owns bead 1");
    }

    /// Assert that `v` is a `Value::Point` of EXACTLY three LENGTH-dimensioned
    /// `Value::Scalar` components, returning their SI-metre magnitudes — the
    /// shape `resolve_point3_length_arg` (`geometry_ops.rs`) requires of any
    /// point fed to a geometry builtin. Bare-`Real` components fail it
    /// (returning None + a Warning), so a centerline built from them is a dead
    /// end in the language; this is the property that makes `Bead.centerline`
    /// actually usable.
    ///
    /// The single shape check for marshalled centerline points: callers that
    /// know the expected coordinates use [`assert_point3_length`], callers that
    /// only bound them (the end-to-end SI-envelope check) use this directly.
    fn point3_length_coords(v: &Value, what: &str) -> [f64; 3] {
        match v {
            Value::Point(coords) => {
                assert_eq!(coords.len(), 3, "{what}: expected exactly 3 components");
                let mut out = [0.0_f64; 3];
                for (i, c) in coords.iter().enumerate() {
                    match c {
                        Value::Scalar {
                            si_value,
                            dimension,
                        } => {
                            assert_eq!(
                                *dimension,
                                DimensionVector::LENGTH,
                                "{what} component {i}: expected LENGTH, got {dimension:?}"
                            );
                            out[i] = *si_value;
                        }
                        other => panic!(
                            "{what} component {i}: expected a dimensioned Scalar, got {other:?}"
                        ),
                    }
                }
                out
            }
            other => panic!("{what}: expected a Value::Point, got {other:?}"),
        }
    }

    /// [`point3_length_coords`] plus an expected-value check on each coordinate
    /// (to [`assert_scalar`]'s relative tolerance).
    fn assert_point3_length(v: &Value, expected_m: [f64; 3], what: &str) {
        let coords = point3_length_coords(v, what);
        for (i, (c, e)) in coords.iter().zip(expected_m.iter()).enumerate() {
            let what_i = format!("{what} component {i}");
            let tol = e.abs() * 1e-12;
            assert!(
                (c - e).abs() <= tol,
                "{what_i}: expected si_value ~= {e} (tol {tol}), got {c}"
            );
        }
    }

    /// Each marshalled bead carries its role (as a `BeadRole` enum value), its
    /// integer layer index, its centerline polyline as a List of
    /// `Point3<Length>`, and every dimensional scalar as an SI, dimensioned
    /// `Value::Scalar` — Length (m), Velocity (m·s⁻¹) and Temperature (K),
    /// converted from the Rust struct's native G-code mm / mm·min⁻¹ / °C at
    /// this marshalling boundary.
    #[test]
    fn bead_fields_carry_role_geometry_and_centerline() {
        let v = toolpath_to_value(&sample_toolpath());
        let beads = as_list(field(&v, "beads").unwrap());

        // role enum mapping: BeadRole::Perimeter -> BeadRole::Perimeter.
        assert_eq!(
            field(&beads[0], "role"),
            Some(&Value::Enum {
                type_name: "BeadRole".to_string(),
                variant: "Perimeter".to_string(),
                payload: vec![],
            }),
            "Perimeter maps to the BeadRole::Perimeter enum value"
        );
        // Geometry: native mm in the Rust struct -> SI metres here (x 1e-3).
        assert_length(
            field(&beads[0], "width").expect("width field"),
            4.5e-4,
            "bead 0 width (0.45 mm)",
        );
        assert_length(
            field(&beads[0], "height").expect("height field"),
            2.0e-4,
            "bead 0 height (0.2 mm)",
        );
        assert_eq!(field(&beads[0], "layer_index"), Some(&Value::Int(0)));
        assert_length(
            field(&beads[0], "layer_z").expect("layer_z field"),
            2.0e-4,
            "bead 0 layer_z (0.2 mm)",
        );
        // The SI regime is TOTAL, not Length-only: a half-converted surface
        // would leave the rule unstatable and every field a thing to look up.
        //
        // 1800 mm·min⁻¹ = 1.8 m·min⁻¹ = 0.03 m·s⁻¹ (÷ 60_000).
        assert_scalar(
            field(&beads[0], "speed").expect("speed field"),
            0.03,
            DimensionVector::VELOCITY,
            "bead 0 speed (1800 mm/min)",
        );
        // 210 °C = 483.15 K. The +273.15 offset is not a free choice — it is the
        // offset the language itself declares for degC (stdlib/units.ri,
        // `pub unit degC : Temperature = 1 offset 273.15`). A Temperature-
        // dimensioned Scalar carries kelvin, so a design author writing
        // `bead.nominal_temp > 200degC` only gets the right answer in K.
        assert_scalar(
            field(&beads[0], "nominal_temp").expect("nominal_temp field"),
            483.15,
            DimensionVector::TEMPERATURE,
            "bead 0 nominal_temp (210 degC)",
        );

        let cl0 = as_list(field(&beads[0], "centerline").expect("centerline field"));
        assert_eq!(cl0.len(), 2, "bead 0 has two centerline points");
        // [0, 0, 0.2] mm and [10, 0, 0.2] mm -> metres.
        assert_point3_length(&cl0[0], [0.0, 0.0, 2.0e-4], "bead 0 centerline point 0");
        assert_point3_length(&cl0[1], [1.0e-2, 0.0, 2.0e-4], "bead 0 centerline point 1");

        // The second bead's distinct role maps through too.
        assert_eq!(
            field(&beads[1], "role"),
            Some(&Value::Enum {
                type_name: "BeadRole".to_string(),
                variant: "SolidInfill".to_string(),
                payload: vec![],
            }),
            "SolidInfill maps to the BeadRole::SolidInfill enum value"
        );
        let cl1 = as_list(field(&beads[1], "centerline").unwrap());
        assert_eq!(cl1.len(), 3, "bead 1 has three centerline points");
        // Every point of every bead carries the Point3<Length> shape, not just
        // the first bead's: [0,0,0.4], [10,0,0.4], [10,5,0.4] mm -> metres.
        assert_point3_length(&cl1[0], [0.0, 0.0, 4.0e-4], "bead 1 centerline point 0");
        assert_point3_length(&cl1[1], [1.0e-2, 0.0, 4.0e-4], "bead 1 centerline point 1");
        assert_point3_length(&cl1[2], [1.0e-2, 5.0e-3, 4.0e-4], "bead 1 centerline point 2");
    }

    /// The feedrate conversion DIVIDES by 60_000 rather than multiplying by a
    /// rounded reciprocal — asserted bitwise, because that is the only way to
    /// observe the difference.
    ///
    /// `1800.0 * (1.0 / 60_000.0)` is 0.030000000000000002; `1800.0 / 60_000.0`
    /// is exactly 0.03. The gap is ~7e-17 relative, so
    /// [`assert_scalar`]'s 1e-12 tolerance (sized to catch unit errors, the
    /// smallest of which is 1000x) cannot see it and neither could any
    /// tolerance-based check. Hence `assert_eq!` on the f64 here: it is the
    /// guard that keeps a round feedrate round through the marshalling
    /// boundary, so a design author's `bead.speed == 30mm/s` is not defeated by
    /// a representation artefact.
    #[test]
    fn speed_conversion_divides_rather_than_multiplying_a_reciprocal() {
        let v = toolpath_to_value(&sample_toolpath());
        let beads = as_list(field(&v, "beads").unwrap());
        let speed = match field(&beads[0], "speed").expect("speed field") {
            Value::Scalar { si_value, .. } => *si_value,
            other => panic!("speed must be a dimensioned Scalar, got {other:?}"),
        };
        assert_eq!(
            speed, 0.03,
            "1800 mm/min must marshal to exactly 0.03 m/s; got {speed:?} \
             (multiplying by a rounded 1.0/60_000.0 reciprocal yields \
             0.030000000000000002)"
        );
    }

    /// A bead with no observed temperature and one at an observed 0 °C setpoint
    /// both marshal `nominal_temp` to 273.15 K; `nominal_temp_observed` is the
    /// field that tells them apart.
    #[test]
    fn nominal_temp_observed_flag_separates_unobserved_from_observed_zero_celsius() {
        let observed_210 = sample_toolpath().beads[0].clone();
        let unobserved = Bead {
            nominal_temp: None,
            ..observed_210.clone()
        };
        let observed_zero = Bead {
            nominal_temp: Some(0.0),
            ..observed_210.clone()
        };
        let v = toolpath_to_value(&Toolpath {
            beads: vec![observed_210, unobserved, observed_zero],
            layers: Vec::new(),
            in_layer_adjacency: Vec::new(),
            inter_layer_adjacency: Vec::new(),
        });
        let beads = as_list(field(&v, "beads").expect("beads field"));

        assert_eq!(
            field(&beads[0], "nominal_temp_observed"),
            Some(&Value::Bool(true)),
            "bead 0 (210 °C) observed its temperature"
        );

        assert_eq!(
            field(&beads[1], "nominal_temp_observed"),
            Some(&Value::Bool(false)),
            "bead 1 observed no temperature"
        );
        assert_scalar(
            field(&beads[1], "nominal_temp").expect("nominal_temp field"),
            273.15,
            DimensionVector::TEMPERATURE,
            "bead 1 nominal_temp (0degC not-observed sentinel)",
        );

        assert_eq!(
            field(&beads[2], "nominal_temp_observed"),
            Some(&Value::Bool(true)),
            "bead 2 (heater-off 0 °C) observed its temperature"
        );
        assert_scalar(
            field(&beads[2], "nominal_temp").expect("nominal_temp field"),
            273.15,
            DimensionVector::TEMPERATURE,
            "bead 2 nominal_temp (observed 0 °C)",
        );
    }

    /// The two adjacency lists are marshalled into distinctly-named fields, each
    /// holding `(lo, hi)` index pairs as 2-element Int lists.
    #[test]
    fn adjacency_pairs_marshalled_into_named_lists() {
        let v = toolpath_to_value(&sample_toolpath());

        let in_layer = as_list(field(&v, "in_layer_adjacency").expect("in_layer_adjacency"));
        assert_eq!(in_layer.len(), 1, "one in-layer pair");
        let p = as_list(&in_layer[0]);
        assert_eq!(p.len(), 2, "a pair is a 2-element list");
        assert_eq!(p[0], Value::Int(0));
        assert_eq!(p[1], Value::Int(1));

        let inter_layer =
            as_list(field(&v, "inter_layer_adjacency").expect("inter_layer_adjacency"));
        assert_eq!(inter_layer.len(), 1, "one inter-layer pair");
        let q = as_list(&inter_layer[0]);
        assert_eq!(q[0], Value::Int(0));
        assert_eq!(q[1], Value::Int(1));
    }

    /// Two **independently-constructed but equal** Toolpaths marshal to
    /// structurally-equal Values — the run-to-run Value determinism the
    /// content-hash cache key relies on. Built as two separate allocations (not
    /// `f(x) == f(x)` on one instance) so a captured heap pointer or an
    /// insertion-order-dependent field map would actually break the assertion.
    #[test]
    fn marshalling_is_deterministic() {
        let a = sample_toolpath();
        let b = sample_toolpath();
        assert_eq!(
            toolpath_to_value(&a),
            toolpath_to_value(&b),
            "two independently-built equal Toolpaths marshal to equal Values"
        );
    }

    /// The slicer-absent degraded value is a well-formed `Toolpath` structure
    /// (same field shape as a real slice) with empty bead / layer / adjacency
    /// Lists — the honest-degradation payload for W_FDM_SLICER_UNAVAILABLE.
    #[test]
    fn degraded_toolpath_value_is_empty_but_well_formed() {
        let v = degraded_toolpath_value();
        match &v {
            Value::StructureInstance(d) => assert_eq!(d.type_name, "Toolpath"),
            other => panic!("expected a Toolpath StructureInstance, got {other:?}"),
        }
        for key in [
            "beads",
            "layers",
            "in_layer_adjacency",
            "inter_layer_adjacency",
        ] {
            assert_eq!(
                as_list(field(&v, key).unwrap_or_else(|| panic!("{key} field present"))).len(),
                0,
                "{key} is empty in the degraded value"
            );
        }
    }

    /// step-15 RED: the slicer-absent trampoline path. With the slicer forced
    /// absent (`slicer_bin = None` — the race-free function-parameter seam, since
    /// the codebase forbids `env::set_var` test seams), `fdm_slice_dispatch`
    /// returns `Completed` with a degraded (empty) Toolpath value and *exactly
    /// one* `Severity::Info` diagnostic coded `FdmSlicerUnavailable` — never an
    /// error (PRD open Q4). Fails to compile until step-16 adds the dispatch
    /// seam + the `FdmSlicerUnavailable` DiagnosticCode.
    #[test]
    fn slicer_absent_dispatch_degrades_with_info_diagnostic() {
        use crate::{CancellationHandle, ComputeOutcome};
        use reify_core::{DiagnosticCode, Severity};

        // The process decodes before the dispatch short-circuits on
        // `slicer_bin == None`; no realization is read on the absent path.
        let value_inputs = slice_inputs();
        let outcome =
            fdm_slice_dispatch(&value_inputs, &[], None, None, &CancellationHandle::new());

        match outcome {
            ComputeOutcome::Completed {
                result,
                new_warm_state,
                cost_per_byte,
                diagnostics,
                ..
            } => {
                assert_eq!(
                    result,
                    degraded_toolpath_value(),
                    "the absent path emits the degraded Toolpath value"
                );
                assert!(new_warm_state.is_none(), "no warm state on the absent path");
                assert!(cost_per_byte.is_none(), "no cost on the absent path");
                assert_eq!(diagnostics.len(), 1, "exactly one diagnostic");
                assert_eq!(
                    diagnostics[0].severity,
                    Severity::Info,
                    "W_FDM_SLICER_UNAVAILABLE is informational, never an error"
                );
                assert_eq!(
                    diagnostics[0].code,
                    Some(DiagnosticCode::FdmSlicerUnavailable),
                    "carries the FdmSlicerUnavailable code"
                );
            }
            other => panic!("expected Completed (degraded), got {other:?}"),
        }
    }

    // ── step-17: present-slicer path — cancellation + warm-state cache ───────────
    //
    // Injected stub "slicers" (CI-portable, no live PrusaSlicer): a `#!/bin/sh`
    // script stands in for the binary, passed straight to the race-free
    // `fdm_slice_dispatch` seam. The stub ignores the body STL the trampoline
    // exports and drives only the outcome a test needs — a fixture-emitting `cp`
    // (the warm-state cache). The pre-cancelled test passes an absent slicer
    // path instead, since a cancelled dispatch must never spawn it.

    /// Absolute path to the committed ζ PrusaSlicer-vocabulary fixture in the
    /// sibling `reify-fdm` crate (the same fixture `reify-fdm`'s own slice tests
    /// drive their stub slicer with). Canonicalized so the `..` is resolved before
    /// it is baked into the `#!/bin/sh` stub.
    #[cfg(unix)]
    fn fixture_gcode_path() -> std::path::PathBuf {
        let rel = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../reify-fdm/tests/fixtures/prusaslicer_bracket.gcode");
        std::fs::canonicalize(&rel)
            .unwrap_or_else(|e| panic!("canonicalize fixture {}: {e}", rel.display()))
    }

    /// One realization handle carrying a fixed content hash (the body-hash half of
    /// the `FdmSliceCacheKey`) and no mesh content (the trampoline exports an empty
    /// STL, which the stub ignores).
    #[cfg(unix)]
    fn body_handle(hash: u128) -> RealizationReadHandle {
        use reify_core::{ContentHash, RealizationNodeId};
        RealizationReadHandle::new(RealizationNodeId::new("body", 0), ContentHash(hash), None)
    }

    /// A pre-cancelled dispatch returns `ComputeOutcome::Cancelled` without ever
    /// spawning the slicer. The slicer path does not exist, so a spawn attempt
    /// would yield `Failed`; `Cancelled` therefore also proves the trampoline
    /// threads the `CancellationHandle` into `slice_body`'s `cancel_poll`.
    #[cfg(unix)]
    #[test]
    fn present_slicer_precancelled_returns_cancelled() {
        let dir = tempfile::tempdir().expect("tempdir");
        let absent = dir.path().join("never-spawned-slicer");

        let cancel = CancellationHandle::new();
        cancel.cancel(); // pre-cancelled: run_slicer's pre-spawn poll sees it.

        let inputs = slice_inputs();
        let realizations = [body_handle(0x1111)];
        let outcome = fdm_slice_dispatch(&inputs, &realizations, Some(&absent), None, &cancel);

        assert!(
            matches!(outcome, ComputeOutcome::Cancelled),
            "a pre-cancelled dispatch must return Cancelled without spawning the slicer \
             (a spawn attempt on the absent path would have produced Failed), got {outcome:?}"
        );
    }

    /// A slicer that exits non-zero fails the slice with one uncoded Error
    /// carrying the `fdm_slice: ` prefix and the slicer's run failure.
    #[cfg(unix)]
    #[test]
    fn a_slicer_that_exits_nonzero_fails_with_one_uncoded_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let stub = write_stub_script(dir.path(), "failing-slicer", "exit 3");

        let outcome = fdm_slice_dispatch(
            &slice_inputs(),
            &[],
            Some(&stub),
            None,
            &CancellationHandle::new(),
        );

        let ComputeOutcome::Failed { diagnostics, .. } = &outcome else {
            panic!("a slicer that exits non-zero must fail the slice, got {outcome:?}");
        };
        assert_eq!(diagnostics.len(), 1, "one diagnostic, got {diagnostics:?}");
        let diagnostic = &diagnostics[0];
        assert_eq!(diagnostic.severity, reify_core::Severity::Error);
        assert_eq!(diagnostic.code, None);
        let message = &diagnostic.message;
        assert!(
            message.starts_with("fdm_slice: slicer run failed:"),
            "unexpected message: {message}"
        );
    }

    // ── trampoline PATH read: a non-UTF-8 PATH is searched, not read as empty ──
    //
    // The trampoline reads `$PATH` itself, so the only race-free way to hand it a
    // non-UTF-8 PATH is a child process: the parent test re-execs this test
    // binary with `Command::env("PATH", ..)` (child-scoped, NOT the forbidden
    // process-global `env::set_var`), and the child test runs the trampoline.
    // Same shape as reify-exec-lookup's `empty_path_components_never_resolve_
    // against_the_cwd`.

    /// Set (to anything) only in the re-exec'd child of
    /// [`trampoline_discovers_a_slicer_in_a_non_utf8_path_directory`].
    #[cfg(unix)]
    const NON_UTF8_PATH_CHILD_ENV: &str = "REIFY_FDM_SLICE_NON_UTF8_PATH_CHILD";

    /// Printed by the child after its assertions, so the parent can tell a child
    /// that ran from a filter that matched no test.
    #[cfg(unix)]
    const NON_UTF8_PATH_CHILD_ASSERTED: &str = "fdm-slice-non-utf8-path-child-asserted";

    /// The child half: a no-op unless [`NON_UTF8_PATH_CHILD_ENV`] is set. Its
    /// PATH (set by the parent) is a single non-UTF-8 directory holding a
    /// `prusa-slicer` stub that exits 3, so a trampoline that searched that PATH
    /// spawns the stub and fails with a slicer run failure.
    #[cfg(unix)]
    #[test]
    fn trampoline_on_non_utf8_path_child() {
        if std::env::var_os(NON_UTF8_PATH_CHILD_ENV).is_none() {
            return;
        }

        let outcome = fdm_slice_trampoline(
            &slice_inputs(),
            &[],
            &Value::Undef,
            None,
            &CancellationHandle::new(),
        );

        let ComputeOutcome::Failed { diagnostics, .. } = &outcome else {
            panic!(
                "the trampoline must discover and run the exit-3 stub slicer in its \
                 non-UTF-8 PATH directory and fail with a slicer run failure; got \
                 {outcome:?} — a non-UTF-8 PATH read as empty takes the \
                 slicer-unavailable path"
            );
        };
        assert_eq!(diagnostics.len(), 1, "one diagnostic, got {diagnostics:?}");
        let message = &diagnostics[0].message;
        assert!(
            message.starts_with("fdm_slice: slicer run failed:"),
            "the trampoline must have spawned the stub slicer, got message: {message}"
        );
        println!("{NON_UTF8_PATH_CHILD_ASSERTED}");
    }

    /// The trampoline discovers a slicer whose `$PATH` directory name is not
    /// valid UTF-8: such a PATH must be searched as-is, not read as empty (which
    /// would degrade to W_FDM_SLICER_UNAVAILABLE with a slicer installed).
    #[cfg(unix)]
    #[test]
    fn trampoline_discovers_a_slicer_in_a_non_utf8_path_directory() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let dir = tempfile::tempdir().expect("tempdir");
        let slicer_dir = dir.path().join(OsStr::from_bytes(b"slicers-\xff"));
        std::fs::create_dir(&slicer_dir).expect("create the non-UTF-8 slicer dir");
        write_stub_script(&slicer_dir, reify_fdm::DEFAULT_SLICER_NAMES[0], "exit 3");
        assert!(
            slicer_dir.to_str().is_none(),
            "the slicer dir must not be valid UTF-8 for this check to bite: {}",
            slicer_dir.display()
        );

        // `module_path!()` is `reify_eval::compute_targets::fdm_slice::tests`;
        // libtest names tests without the crate segment.
        let module = module_path!()
            .split_once("::")
            .map(|(_, rest)| rest)
            .expect("module_path has a crate segment");
        let child = format!("{module}::trampoline_on_non_utf8_path_child");

        // PATH is the stub directory alone: the stub uses only the `exit` builtin
        // under an absolute shebang, and no real slicer on the host can shadow it.
        let exe = std::env::current_exe().expect("path to this test binary");
        let out = std::process::Command::new(exe)
            .args(["--exact", child.as_str(), "--nocapture"])
            .env("PATH", &slicer_dir)
            .env(NON_UTF8_PATH_CHILD_ENV, "1")
            .output()
            .expect("re-exec this test binary");

        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "child test {child} failed ({}):\n{stdout}\n{stderr}",
            out.status
        );
        assert!(
            stdout.contains(NON_UTF8_PATH_CHILD_ASSERTED),
            "child never reached its assertions (filter {child} matched no test?):\n{stdout}"
        );
    }

    /// A fresh dispatch (no prior warm state) runs the stub slicer once and returns
    /// `Completed` with a donated warm state + positive `cost_per_byte`; a second
    /// dispatch with that warm state + identical inputs HITs the cache, reuses the
    /// Toolpath value, and does NOT re-run the slicer (the run-count seam stays at 1).
    #[cfg(unix)]
    #[test]
    fn present_slicer_warm_state_cache_reuses_toolpath() {
        let dir = tempfile::tempdir().expect("tempdir");
        let counter = dir.path().join("run-count");
        let stub = write_stub_script(
            dir.path(),
            "ok-slicer.sh",
            &emit_fixture_counting_body(&fixture_gcode_path(), &counter),
        );

        let inputs = slice_inputs();
        let realizations = [body_handle(0x2222)];
        let never = CancellationHandle::new();

        // ── dispatch 1: cache MISS — runs the slicer, donates warm state ─────────
        let (result1, warm) = match fdm_slice_dispatch(
            &inputs,
            &realizations,
            Some(&stub),
            None,
            &never,
        ) {
            ComputeOutcome::Completed {
                result,
                new_warm_state,
                cost_per_byte,
                ..
            } => {
                assert!(
                    cost_per_byte.is_some_and(|c| c > 0.0),
                    "a fresh slice reports a positive cost_per_byte, got {cost_per_byte:?}"
                );
                let beads = as_list(field(&result, "beads").expect("beads field"));
                assert!(!beads.is_empty(), "the fixture slice has beads");
                (
                    result,
                    new_warm_state.expect("a fresh slice donates warm state"),
                )
            }
            other => panic!("dispatch 1 expected Completed, got {other:?}"),
        };
        let runs_after_first = run_count(&counter);
        assert_eq!(runs_after_first, 1, "the slicer ran exactly once on the MISS");

        // ── dispatch 2: cache HIT — prior warm state + identical inputs ──────────
        let result2 = match fdm_slice_dispatch(
            &inputs,
            &realizations,
            Some(&stub),
            Some(&warm),
            &never,
        ) {
            ComputeOutcome::Completed { result, .. } => result,
            other => panic!("dispatch 2 expected Completed, got {other:?}"),
        };
        let runs_after_second = run_count(&counter);
        assert_eq!(runs_after_second, 1, "the cache HIT must NOT re-run the slicer");
        assert_eq!(result1, result2, "the HIT returns the cached Toolpath value");
    }

    /// END-TO-END unit-regime pin: G-code **text** → the ζ parser →
    /// [`toolpath_to_value`] → DSL `Value`, over the whole path rather than from a
    /// hand-built [`Bead`].
    ///
    /// Every other regime test in this module starts from `sample_toolpath()` (a
    /// hand-built struct) or from a compile-only `.ri` snippet, so none of them can
    /// see a COMPOUNDING error between the parser's native millimetres and this
    /// module's conversion — a parser that silently pre-scaled, or a `MM_TO_M`
    /// applied twice, reads identically at those seams. This test drives the
    /// production [`fdm_slice_dispatch`] through the module's stub-slicer seam (a
    /// `#!/bin/sh` that `cp`s the committed ζ fixture to the composed `-o` path), so
    /// the Values asserted below are the ones a design author actually receives.
    ///
    /// Deliberately NOT a live PrusaSlicer run: no slicer is on `$PATH` here (which
    /// is why `real_slicer_build_is_deterministic_verify_and_lock` skips), and a real
    /// slice's widths and heights come from PrusaSlicer's own config rather than from
    /// anything the `.ri` declares, so its expected values would not be derivable.
    /// Every expectation below IS derivable — one f64 operation from a literal in
    /// `crates/reify-fdm/tests/fixtures/prusaslicer_bracket.gcode`:
    ///
    /// - every `;WIDTH:` in the fixture is `0.45` → `width` == 4.5e-4 m
    /// - every `;HEIGHT:` is `0.2` → `height` == 2.0e-4 m
    /// - `;Z:0.2` / `;Z:0.4` → `layers[0].z` == 2.0e-4 m, `layers[1].z` == 4.0e-4 m
    /// - `M109 S210` holds for every bead (the `M104 S0` sits after the last
    ///   extrusion) → `nominal_temp` == 483.15 K
    /// - every pen-down travel carries `F9000` → `speed` == 0.15 m·s⁻¹
    /// - the `G1 X0 Y0 F9000` before the first `;TYPE:External perimeter` extrude →
    ///   that bead's first centerline point == `[0, 0, 2.0e-4]` m
    #[cfg(unix)]
    #[test]
    fn gcode_text_marshals_into_the_si_regime_end_to_end() {
        let dir = tempfile::tempdir().expect("tempdir");
        let counter = dir.path().join("run-count");
        let stub = write_stub_script(
            dir.path(),
            "si-regime-slicer.sh",
            &emit_fixture_counting_body(&fixture_gcode_path(), &counter),
        );

        let inputs = slice_inputs();
        let realizations = [body_handle(0x6301)];
        let never = CancellationHandle::new();

        let result = match fdm_slice_dispatch(&inputs, &realizations, Some(&stub), None, &never) {
            ComputeOutcome::Completed { result, .. } => result,
            other => panic!("the stub-slicer dispatch expected Completed, got {other:?}"),
        };
        // The stub really ran: these Values came from parsing the fixture TEXT, not
        // from the empty `degraded_toolpath_value` (whose fields would vacuously pass
        // every per-bead assertion below).
        let runs = run_count(&counter);
        assert_eq!(runs, 1, "the stub slicer ran exactly once");

        let beads = as_list(field(&result, "beads").expect("beads field"));
        let layers = as_list(field(&result, "layers").expect("layers field"));

        // Counts read off the fixture, not guessed: two `;LAYER_CHANGE` blocks, and
        // per layer four structural bead runs — `External perimeter` and `Perimeter`
        // (one role, but the travel between them breaks the run) plus the infill
        // pass's two extrudes, which a travel likewise separates. The
        // `;TYPE:Skirt/Brim` run contributes NOTHING: `role_from_prusaslicer_type`
        // maps it to `None`, so its extrusions are skipped.
        assert_eq!(
            layers.len(),
            2,
            "the fixture has two `;LAYER_CHANGE` layers"
        );
        assert_eq!(beads.len(), 8, "four structural bead runs per layer");

        // Per-bead invariants over EVERY bead rather than index-by-index pins: the
        // fixture is uniform in width / height / temperature / feedrate, so a
        // conversion that missed one bead — or one field — surfaces here.
        for (i, b) in beads.iter().enumerate() {
            assert_length(
                field(b, "width").expect("width field"),
                4.5e-4,
                &format!("bead {i} width (;WIDTH:0.45)"),
            );
            assert_length(
                field(b, "height").expect("height field"),
                2.0e-4,
                &format!("bead {i} height (;HEIGHT:0.2)"),
            );
            assert_scalar(
                field(b, "nominal_temp").expect("nominal_temp field"),
                483.15,
                DimensionVector::TEMPERATURE,
                &format!("bead {i} nominal_temp (M109 S210 → 210 °C)"),
            );
            assert_eq!(
                field(b, "nominal_temp_observed"),
                Some(&Value::Bool(true)),
                "bead {i} nominal_temp_observed (M109 S210 precedes every extrude)"
            );
            assert_scalar(
                field(b, "speed").expect("speed field"),
                0.15,
                DimensionVector::VELOCITY,
                &format!("bead {i} speed (F9000 mm·min⁻¹)"),
            );

            // `layer_z` agrees with the owning layer's `;Z:` in the same regime.
            let layer_index = match field(b, "layer_index").expect("layer_index field") {
                Value::Int(n) => *n,
                other => panic!("bead {i} layer_index must be an Int, got {other:?}"),
            };
            let expected_layer_z = if layer_index == 0 { 2.0e-4 } else { 4.0e-4 };
            assert_length(
                field(b, "layer_z").expect("layer_z field"),
                expected_layer_z,
                &format!("bead {i} layer_z (layer {layer_index})"),
            );

            let centerline = as_list(field(b, "centerline").expect("centerline field"));
            assert!(
                centerline.len() >= 2,
                "bead {i} must be a real polyline, got {} points",
                centerline.len()
            );
            for (k, p) in centerline.iter().enumerate() {
                let coords = point3_length_coords(p, &format!("bead {i} centerline point {k}"));
                // The fixture's part occupies 0..10 mm in X/Y and 0.2..0.4 mm in Z, so
                // in SI every coordinate lies within [0, 1.1e-2] m. Read as millimetres
                // the same points are 0..10 — 1000x outside this envelope — which makes
                // the bound the regime assertion at scale; it simultaneously excludes
                // the skirt's x/y = -1 mm, the only negative coordinates in the file.
                for (axis, c) in coords.iter().enumerate() {
                    assert!(
                        (0.0..=1.1e-2).contains(c),
                        "bead {i} centerline point {k} axis {axis}: {c} m falls outside the \
                         fixture's SI envelope [0, 1.1e-2] m — either the mm→m conversion did \
                         not happen (0..10 read as mm) or a sacrificial Skirt/Brim extrusion \
                         (x/y = -1 mm) leaked through"
                    );
                }
            }
        }

        // The Skirt/Brim run really produced no bead, so the FIRST bead is the
        // External perimeter that follows it — pinned by its role and by the pen-down
        // point `G1 X0 Y0 F9000` leaves it at, on the `;Z:0.2` layer.
        assert_eq!(
            field(&beads[0], "role"),
            Some(&Value::Enum {
                type_name: "BeadRole".to_string(),
                variant: "Perimeter".to_string(),
                payload: vec![],
            }),
            "the first bead is the External perimeter (the preceding Skirt/Brim is skipped)"
        );
        let cl0 = as_list(field(&beads[0], "centerline").expect("centerline field"));
        assert_point3_length(
            &cl0[0],
            [0.0, 0.0, 2.0e-4],
            "first bead pen-down point (G1 X0 Y0, `;Z:0.2`)",
        );
        assert_point3_length(
            &cl0[1],
            [1.0e-2, 0.0, 2.0e-4],
            "first bead first extrude endpoint (G1 X10 Y0)",
        );

        // Layer Z in the same SI regime as the beads sitting on it, and the layers
        // partition the beads (so the 8 above are all reachable from a `Layer`).
        assert_eq!(field(&layers[0], "index"), Some(&Value::Int(0)));
        assert_length(
            field(&layers[0], "z").expect("layer z field"),
            2.0e-4,
            "layer 0 z (;Z:0.2)",
        );
        assert_length(
            field(&layers[1], "z").expect("layer z field"),
            4.0e-4,
            "layer 1 z (;Z:0.4)",
        );
        let owned: usize = layers
            .iter()
            .map(|l| as_list(field(l, "bead_indices").expect("bead_indices field")).len())
            .sum();
        assert_eq!(owned, beads.len(), "the layers partition every bead");
    }

    /// What a design author receives for a temperature-less G-code: the
    /// committed fixture with every `M104`/`M109` line removed, driven through
    /// the production [`fdm_slice_dispatch`], marshals every bead as unobserved
    /// (`nominal_temp_observed == false`) carrying the `0degC` sentinel.
    #[cfg(unix)]
    #[test]
    fn temperature_less_gcode_marshals_unobserved_end_to_end() {
        let is_temperature_command =
            |line: &str| matches!(line.split_whitespace().next(), Some("M104" | "M109"));
        let fixture = std::fs::read_to_string(fixture_gcode_path()).expect("read fixture");
        assert!(
            fixture.lines().any(is_temperature_command),
            "premise: the fixture carries M104/M109 lines to remove"
        );
        let temperature_less: String = fixture
            .lines()
            .filter(|line| !is_temperature_command(line))
            .map(|line| format!("{line}\n"))
            .collect();

        let dir = tempfile::tempdir().expect("tempdir");
        let gcode = dir.path().join("temperature-less.gcode");
        std::fs::write(&gcode, temperature_less).expect("write temperature-less G-code");
        let stub = write_stub_script(
            dir.path(),
            "temperature-less-slicer.sh",
            &emit_fixture_body(&gcode),
        );

        let result = match fdm_slice_dispatch(
            &slice_inputs(),
            &[body_handle(0x7138)],
            Some(&stub),
            None,
            &CancellationHandle::new(),
        ) {
            ComputeOutcome::Completed { result, .. } => result,
            other => panic!("the stub-slicer dispatch expected Completed, got {other:?}"),
        };

        let beads = as_list(field(&result, "beads").expect("beads field"));
        assert!(
            !beads.is_empty(),
            "the temperature-less G-code still deposits beads"
        );
        for (i, b) in beads.iter().enumerate() {
            assert_eq!(
                field(b, "nominal_temp_observed"),
                Some(&Value::Bool(false)),
                "bead {i}: no M104/M109 precedes it"
            );
            assert_scalar(
                field(b, "nominal_temp").expect("nominal_temp field"),
                273.15,
                DimensionVector::TEMPERATURE,
                &format!("bead {i} nominal_temp (0degC not-observed sentinel)"),
            );
        }
    }

    /// REVIEW-FIX (blocking issue 1/2, robustness_unit_mismatch): `read_slice_settings`
    /// must convert the `Length` field's SI-metre magnitude to millimetres. A real
    /// `FDMProcess` has `layer_height = 0.2mm` → a `Length` Scalar with `si_value
    /// 0.0002` (m); PrusaSlicer `--layer-height` (and `SliceSettings`' documented mm
    /// contract) expect mm, so the read must yield 0.2 mm, NOT the raw 0.0002.
    /// Platform-independent — no `#[cfg(unix)]` gate.
    #[test]
    fn read_slice_settings_converts_layer_height_metres_to_mm() {
        let (settings, _) =
            read_slice_settings(&slice_inputs()).expect("a complete process decodes");
        assert_eq!(
            settings.layer_height, 0.2,
            "0.0002 m must convert to 0.2 mm, not stay 0.0002"
        );
        // …and the composed slicer arg is the mm value, not the raw metre value.
        let args =
            reify_fdm::compose_slicer_args(&settings, std::path::Path::new("/tmp/out.gcode"));
        let idx = args
            .iter()
            .position(|a| a == "--layer-height")
            .expect("--layer-height present in composed args");
        assert_eq!(
            args[idx + 1], "0.2",
            "--layer-height must be 0.2 (mm), not 0.0002; got {args:?}"
        );
    }

    /// task 6922 η: a bare `layer_height` is rejected, not read as metres.
    #[test]
    fn read_slice_settings_rejects_a_bare_layer_height() {
        let process = with_field(fdm_process(), "layer_height", Value::Real(0.2));
        let Err(err) = read_slice_settings(&[Value::Undef, process, fdm_slice_options()]) else {
            unreachable!("a bare layer_height must be rejected");
        };
        assert_one_coded_error(
            &err.into_failed("fdm_slice"),
            DiagnosticCode::DimensionedArgRejected,
            "FDMProcess.layer_height",
        );
    }

    /// υ #9293: `fdm::slice` decodes its FDMProcess once, before the slicer
    /// check, so a faulty process fails with one coded Error and no
    /// `FdmSlicerUnavailable` Info, and an unresolved one fails quietly.
    fn dispatch_without_a_slicer(process: Value) -> ComputeOutcome {
        fdm_slice_dispatch(
            &[Value::Undef, process, fdm_slice_options()],
            &[],
            None,
            None,
            &CancellationHandle::new(),
        )
    }

    #[test]
    fn a_process_without_a_layer_height_fails_naming_it() {
        assert_one_coded_error(
            &dispatch_without_a_slicer(without_field(fdm_process(), "layer_height")),
            DiagnosticCode::ComputeInputMalformed,
            "FDMProcess.layer_height",
        );
    }

    #[test]
    fn a_vector_build_direction_fails_naming_it() {
        let plus_z = reify_test_support::vec3_dimensionless(0.0, 0.0, 1.0);
        assert_one_coded_error(
            &dispatch_without_a_slicer(with_field(fdm_process(), "build_direction", plus_z)),
            DiagnosticCode::ComputeInputMalformed,
            "FDMProcess.build_direction",
        );
    }

    #[test]
    fn an_unresolved_process_fails_quietly() {
        assert_quiet_failure(&dispatch_without_a_slicer(Value::Undef));
    }

    /// `fdm::slice` decodes its FDMSliceOptions before the slicer check, so an
    /// off-ladder `target_fidelity` fails with one coded Error whether or not a
    /// slicer is installed. A missing binary proves the refusal precedes any
    /// spawn: spawning it would fail with the uncoded `fdm_slice: ...` error.
    #[test]
    fn an_off_ladder_slice_target_fidelity_fails_naming_it_before_any_spawn() {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing = dir.path().join("no-such-slicer");
        for fidelity in [5, -1] {
            let options = with_field(fdm_slice_options(), "target_fidelity", Value::Int(fidelity));
            for slicer_bin in [None, Some(missing.as_path())] {
                assert_one_coded_error(
                    &fdm_slice_dispatch(
                        &[Value::Undef, fdm_process(), options.clone()],
                        &[],
                        slicer_bin,
                        None,
                        &CancellationHandle::new(),
                    ),
                    DiagnosticCode::ComputeInputMalformed,
                    "FDMSliceOptions.target_fidelity",
                );
            }
        }
    }

    #[test]
    fn unresolved_slice_options_fail_quietly() {
        assert_quiet_failure(&fdm_slice_dispatch(
            &[Value::Undef, fdm_process(), Value::Undef],
            &[],
            None,
            None,
            &CancellationHandle::new(),
        ));
    }

    // ── INV-PD-1: fdm::slice's C1 declarations, checked after the decode ────

    /// A `MaterialPropertyProvenance` citing `source`, text no stdlib default
    /// carries.
    fn provenance(source: &str) -> Value {
        structure(
            "MaterialPropertyProvenance",
            vec![
                ("source", Value::String(source.to_owned())),
                ("reference", Value::String("a test reference".to_owned())),
                ("notes", Value::String("a test note".to_owned())),
            ],
        )
    }

    /// `outcome` is the slicer-absent `Completed`: it still carries its
    /// `FdmSlicerUnavailable` Info, and a Warning coded `ParamNotApplicable`
    /// names `path`.
    fn assert_completes_warning_not_applicable(outcome: &ComputeOutcome, path: &str) {
        use reify_core::Severity;
        let ComputeOutcome::Completed { diagnostics, .. } = outcome else {
            panic!(
                "expected Completed with a not-applicable warning naming {path}, got {outcome:?}"
            );
        };
        assert!(
            diagnostics.iter().any(|d| d.severity == Severity::Info
                && d.code == Some(DiagnosticCode::FdmSlicerUnavailable)),
            "the slicer-absent Info is kept: {diagnostics:?}"
        );
        assert!(
            diagnostics.iter().any(|d| d.severity == Severity::Warning
                && d.code == Some(DiagnosticCode::ParamNotApplicable)
                && d.message.contains(path)),
            "a ParamNotApplicable warning must name {path}: {diagnostics:?}"
        );
    }

    /// `build_direction` is decoded but never applied: the STL is exported in
    /// the body frame and PrusaSlicer slices along +Z. Off its default it
    /// fails the slice naming its owner, whether or not a slicer is installed.
    #[test]
    fn a_build_direction_off_its_default_fails_naming_its_owner() {
        let x = reify_test_support::values::direction_val(1.0, 0.0, 0.0);
        let outcome = dispatch_without_a_slicer(with_field(fdm_process(), "build_direction", x));
        let diagnostic = assert_one_coded_error(
            &outcome,
            DiagnosticCode::ParamNotHonored,
            "FDMProcess.build_direction",
        );
        assert!(
            diagnostic.message.contains("#13007"),
            "{:?}",
            diagnostic.message
        );
    }

    #[test]
    fn a_provenance_off_its_default_completes_with_a_not_applicable_warning() {
        let process = with_field(
            fdm_process(),
            "layer_height_provenance",
            provenance("a measured coupon"),
        );
        assert_completes_warning_not_applicable(
            &dispatch_without_a_slicer(process),
            "FDMProcess.layer_height_provenance",
        );
    }

    #[test]
    fn a_slice_target_fidelity_off_its_default_completes_with_a_not_applicable_warning() {
        let options = with_field(fdm_slice_options(), "target_fidelity", Value::Int(1));
        let outcome = fdm_slice_dispatch(
            &[Value::Undef, fdm_process(), options],
            &[],
            None,
            None,
            &CancellationHandle::new(),
        );
        assert_completes_warning_not_applicable(&outcome, "FDMSliceOptions.target_fidelity");
    }

    /// The fixture's hand-built material is not the declared `ABS_Plastic()`:
    /// its elastic constants shape no toolpath, so the slice warns.
    #[test]
    fn a_material_off_its_default_completes_with_a_not_applicable_warning() {
        assert_completes_warning_not_applicable(
            &dispatch_without_a_slicer(fdm_process()),
            "FDMProcess.material",
        );
    }

    /// REVIEW-FIX (blocking issue 2/2, robustness_unit_mismatch): the STL
    /// PrusaSlicer consumes must carry MILLIMETRES, since the binary-STL
    /// convention is mm. A 0.01 m (= 10 mm) triangle must appear as ~10.0 in the
    /// written coordinates, not 0.01.
    ///
    /// The ×1000 conversion has since MOVED into `reify_ir::write_stl_binary`
    /// (task #6187), so `export_body_stl` hands it the SI-metre mesh unscaled
    /// and these assertions are unchanged. That makes this test the
    /// DOUBLE-SCALE guard: re-introducing a caller-side ×1000 makes the path
    /// 1,000,000× and lands here as `max_coord = 10000`.
    /// Platform-independent — no `#[cfg(unix)]` gate.
    #[test]
    fn export_body_stl_scales_metres_to_millimetres() {
        use crate::engine_compute::RealizedContent;
        use reify_core::{ContentHash, RealizationNodeId};
        // A single right triangle spanning 0.01 m = 10 mm in SI-metre mesh coords.
        let mesh = reify_ir::Mesh {
            vertices: vec![0.0, 0.0, 0.0, 0.01, 0.0, 0.0, 0.0, 0.01, 0.0],
            indices: vec![0, 1, 2],
            normals: None,
        };
        let handle = RealizationReadHandle::new(
            RealizationNodeId::new("body", 0),
            ContentHash(0),
            Some(RealizedContent::SurfaceMesh(Arc::new(mesh))),
        );
        let (_dir, path) = export_body_stl(&[handle]).expect("export_body_stl writes the STL");
        let bytes = std::fs::read(&path).expect("read the written STL");

        // Binary STL: 80-byte header, u32 little-endian triangle count, then a
        // 50-byte record per triangle (12-byte facet normal + 9×f32 vertices + 2).
        let tri_count = u32::from_le_bytes(bytes[80..84].try_into().unwrap());
        assert_eq!(tri_count, 1, "exactly one triangle written");
        let mut max_coord = 0.0f32;
        for i in 0..9 {
            let off = 84 + 12 + i * 4;
            let c = f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap());
            max_coord = max_coord.max(c.abs());
        }
        assert!(
            (max_coord - 10.0).abs() < 1e-3,
            "metre→mm ×1000 scaling: max written coord should be ~10.0 mm, got {max_coord}"
        );
    }

    // ── step-1 (task #4874): realization-absent cache-key collision tests ─────────

    /// A present-slicer dispatch with an empty `realization_inputs` slice (no body
    /// realization handle) runs the slicer and returns a real Toolpath value, but
    /// MUST NOT donate a warm state — there is no content hash to key the reslice
    /// cache, so caching would alias distinct realization-less bodies.
    ///
    /// On HEAD this fails: the `unwrap_or(0)` sentinel causes the dispatch to donate
    /// a warm state keyed `(body_hash=0, settings_hash)`, which is indistinguishable
    /// from a genuine `content_hash == 0` body.
    #[cfg(unix)]
    #[test]
    fn realization_absent_present_slicer_donates_no_warm_state() {
        let dir = tempfile::tempdir().expect("tempdir");
        let counter = dir.path().join("run-count");
        let stub = write_stub_script(
            dir.path(),
            "ok-slicer.sh",
            &emit_fixture_counting_body(&fixture_gcode_path(), &counter),
        );

        let inputs = slice_inputs();
        let none: [RealizationReadHandle; 0] = [];
        let never = CancellationHandle::new();

        let outcome = fdm_slice_dispatch(&inputs, &none, Some(&stub), None, &never);
        match outcome {
            ComputeOutcome::Completed {
                result,
                new_warm_state,
                cost_per_byte,
                ..
            } => {
                assert!(
                    new_warm_state.is_none(),
                    "a realization-less dispatch must NOT donate a warm state (collision-unsafe)"
                );
                assert!(
                    cost_per_byte.is_some_and(|c| c > 0.0),
                    "the slicer still ran and reported a cost_per_byte, got {cost_per_byte:?}"
                );
                let beads = as_list(field(&result, "beads").expect("beads field"));
                assert!(!beads.is_empty(), "the fixture slice still produces beads");
            }
            other => panic!("expected Completed, got {other:?}"),
        }
    }

    /// A warm state donated by a `content_hash == 0` body realization must NOT be
    /// served to a realization-less dispatch — the cache key's `body_hash=0` is a
    /// legitimate hash, not the "absent" sentinel. The realization-less dispatch must
    /// MISS and re-run the slicer (run-count advances from 1 to 2).
    ///
    /// On HEAD this fails: `unwrap_or(0)` aliases the realization-less key to the
    /// hash-0 warm state → a wrong cache HIT that does NOT re-run the slicer.
    #[cfg(unix)]
    #[test]
    fn realization_absent_does_not_hit_zero_hash_warm_state() {
        let dir = tempfile::tempdir().expect("tempdir");
        let counter = dir.path().join("run-count");
        let stub = write_stub_script(
            dir.path(),
            "ok-slicer.sh",
            &emit_fixture_counting_body(&fixture_gcode_path(), &counter),
        );

        let inputs = slice_inputs();
        let never = CancellationHandle::new();

        // ── dispatch 1: body with content_hash == 0; donates warm state ──────────
        let realizations = [body_handle(0)];
        let warm = match fdm_slice_dispatch(&inputs, &realizations, Some(&stub), None, &never) {
            ComputeOutcome::Completed { new_warm_state, .. } => {
                new_warm_state.expect("a hash-0 realization must donate warm state")
            }
            other => panic!("dispatch 1 expected Completed, got {other:?}"),
        };
        let count_after_first = run_count(&counter);
        assert_eq!(count_after_first, 1, "slicer ran exactly once on dispatch 1");

        // ── dispatch 2: no realization; prior warm state is the hash-0 donation ──
        // Must MISS (non-cacheable) and re-run the slicer, NOT alias hash-0 key.
        let none: [RealizationReadHandle; 0] = [];
        match fdm_slice_dispatch(&inputs, &none, Some(&stub), Some(&warm), &never) {
            ComputeOutcome::Completed { .. } => {}
            other => panic!("dispatch 2 expected Completed, got {other:?}"),
        }
        let count_after_second = run_count(&counter);
        assert_eq!(
            count_after_second, 2,
            "realization-less dispatch must NOT hit the hash-0 warm state; slicer must re-run"
        );
    }

    /// INV-PD-2 C1′: each `fdm::slice` declaration partitions its structure
    /// and names a registered compute target.
    #[test]
    fn every_fdm_slice_disposition_declaration_holds() {
        crate::compute_targets::test_support::assert_declarations_hold(&[
            super::FDM_SLICE_TOOLPATH_DISPOSITIONS,
            super::FDM_SLICE_LAYER_DISPOSITIONS,
            super::FDM_SLICE_BEAD_DISPOSITIONS,
        ]);
    }
}
