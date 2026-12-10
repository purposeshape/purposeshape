//! `draft`'s neutral plane, from `.ri` source to the kernel op (task 5818).
//!
//! The `plane` argument is a datum (`plane_xy(z)` evaluates to a
//! `Value::Plane`), and it must reach `GeometryOp::Draft` as
//! `plane_origin`/`plane_normal` whatever steps ran before it. Two layers:
//!
//! - always on, through a `MockGeometryKernel`: the 3-arg form with a
//!   let-bound target and with an inline target;
//! - OCCT-gated: the 4-arg curated form, drafting a centred 20mm cube's +X wall
//!   about its base and about its top. The wall's section width is
//!   `w(z) = s + k(z - z_n)`, so the two volume changes are `±0.5·s³·tan(angle)`,
//!   equal in magnitude and opposite in sign.

#[path = "../common/kernel_recording.rs"]
mod kernel_recording;

use std::collections::BTreeMap;

use reify_constraints::SimpleConstraintChecker;
use reify_core::Severity;
use reify_eval::{BuildScheduler, Engine, SolverPosture};
use reify_ir::{ExportFormat, GeometryKernel, GeometryOp};
use reify_test_support::{MockGeometryKernel, compile_source_with_stdlib, errors_only};

const Z_TOLERANCE_M: f64 = 1e-12;

fn build(source: &str, kernel: Box<dyn GeometryKernel>) -> Vec<String> {
    let compiled = compile_source_with_stdlib(source);
    let compile_errors = errors_only(&compiled);
    assert!(
        compile_errors.is_empty(),
        "the fixture must compile with no errors, got: {compile_errors:#?}"
    );
    let mut engine = Engine::new(
        SolverPosture::SolverFree,
        Box::new(SimpleConstraintChecker),
        Some(kernel),
    );
    engine.set_build_scheduler(BuildScheduler::UnifiedDag);
    engine
        .build(&compiled, ExportFormat::Step)
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect()
}

/// The plane-origin z of a Draft op, as a key that groups re-dispatches of
/// the same authored draft.
fn origin_z_key(plane_origin: &[f64; 3]) -> i64 {
    (plane_origin[2] / Z_TOLERANCE_M).round() as i64
}

#[test]
fn draft_plane_argument_reaches_the_kernel_op() {
    let kernel = MockGeometryKernel::new();
    let ops = kernel.operations_ref();
    let errors = build(
        r#"pub structure S {
    let b = box(20mm, 20mm, 20mm)
    let lo = draft(b, 5deg, plane_xy(-10mm))
    let hi = draft(box(20mm, 20mm, 20mm), 5deg, plane_xy(10mm))
}"#,
        Box::new(kernel),
    );
    assert!(
        errors.is_empty(),
        "the build must emit no Severity::Error diagnostic; errors={errors:#?}"
    );

    let ops = ops.lock().unwrap();
    let mut origin_zs: BTreeMap<i64, f64> = BTreeMap::new();
    for record in ops.iter() {
        if let GeometryOp::Draft {
            faces,
            plane_origin,
            plane_normal,
            ..
        } = &record.op
        {
            assert!(
                faces.is_empty(),
                "3-arg draft drafts all faces: {:?}",
                record.op
            );
            assert_eq!(*plane_normal, [0.0, 0.0, 1.0], "plane_xy's normal is +Z");
            assert_eq!(
                [plane_origin[0], plane_origin[1]],
                [0.0, 0.0],
                "plane_xy's origin lies on the z axis: {:?}",
                record.op
            );
            origin_zs.insert(origin_z_key(plane_origin), plane_origin[2]);
        }
    }
    let zs: Vec<f64> = origin_zs.into_values().collect();
    assert_eq!(
        zs.len(),
        2,
        "expected the two authored neutral planes, got plane-origin z values {zs:?}"
    );
    for (got, want) in zs.iter().zip([-0.01, 0.01]) {
        assert!(
            (got - want).abs() < Z_TOLERANCE_M,
            "plane-origin z values must be the authored planes [-0.01, 0.01], got {zs:?}"
        );
    }
}

/// The #4727 acceptance: a curated `.ri` draft builds about the authored plane.
#[test]
fn curated_draft_from_ri_source_builds_about_the_authored_plane() {
    if !reify_kernel_occt::OCCT_AVAILABLE {
        eprintln!(
            "skipping curated_draft_from_ri_source_builds_about_the_authored_plane: \
             OCCT not available"
        );
        return;
    }

    let (kernel, recording) = kernel_recording::recording_kernel(
        Box::new(reify_kernel_occt::OcctKernelHandle::spawn()),
        kernel_recording::volume,
    );
    let errors = build(
        r#"pub structure S {
    let b = box(20mm, 20mm, 20mm)
    let sides = faces_by_normal(b, dir(1, 0, 0), 1deg)
    let base = draft(b, sides, 5deg, plane_xy(-10mm))
    let top = draft(b, sides, 5deg, plane_xy(10mm))
}"#,
        Box::new(kernel),
    );
    assert!(
        errors.is_empty(),
        "the build must emit no Severity::Error diagnostic; errors={errors:#?}"
    );

    let recorded = std::mem::take(&mut *recording.lock().unwrap());
    let v_box = recorded
        .iter()
        .find(|r| matches!(r.op, GeometryOp::Box { .. }))
        .and_then(|r| r.measured)
        .expect("the box must be built and have a volume");
    let mut drafted: BTreeMap<i64, (f64, Option<f64>)> = BTreeMap::new();
    for r in &recorded {
        if let GeometryOp::Draft {
            faces,
            plane_origin,
            ..
        } = &r.op
        {
            assert_eq!(
                faces.len(),
                1,
                "faces_by_normal(+X) selects the one +X wall; draft op {:?} -> {:?}",
                r.op,
                r.handle
            );
            drafted.insert(origin_z_key(plane_origin), (plane_origin[2], r.measured));
        }
    }
    let drafted: Vec<(f64, Option<f64>)> = drafted.into_values().collect();
    let [(z_base, Some(v_base)), (z_top, Some(v_top))] = drafted[..] else {
        panic!(
            "expected exactly two curated drafts, each with a volume, got \
             (plane-origin z, volume) = {drafted:?}"
        );
    };
    assert!(
        (z_base + 0.01).abs() < Z_TOLERANCE_M && (z_top - 0.01).abs() < Z_TOLERANCE_M,
        "the drafts must sit on the authored planes z = -0.01 and z = +0.01, \
         got {z_base} and {z_top}"
    );

    let prism = 0.5 * 0.02_f64.powi(3) * 5.0_f64.to_radians().tan();
    let dv_base = v_base - v_box;
    let dv_top = v_top - v_box;
    let sign = dv_base.signum();
    assert!(
        (dv_base - sign * prism).abs() < 1e-6 * prism
            && (dv_top + sign * prism).abs() < 1e-6 * prism,
        "drafting the +X wall about the base and about the top must change the \
         volume by ±{prism:.6e} m³, equal and opposite: base {dv_base:.6e}, \
         top {dv_top:.6e}"
    );
}
