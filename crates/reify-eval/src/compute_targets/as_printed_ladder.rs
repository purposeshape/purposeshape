// SPDX-License-Identifier: AGPL-3.0-or-later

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
        let ComputeOutcome::Completed {
            result: r_fast, ..
        } = as_printed_material_r_fast_trampoline(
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
        let ComputeOutcome::Completed {
            result: r_fast, ..
        } = dispatch(&inputs_at(0), &body, None, None)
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
        assert!(engine.compute_dispatch("fdm::as_printed_material").is_some());
    }
}
