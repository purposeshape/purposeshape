//! A boolean must never edit its operands (task #7383).
//!
//! `normalize_boolean_result` runs `ShapeUpgrade_UnifySameDomain` on every
//! binary boolean's result. A BRepAlgoAPI result shares its untouched
//! sub-shapes with its operands, so any in-place edit the unifier makes to its
//! input also lands on the operands, which are store shapes other operations
//! reuse. The fixture is the printer ToolBody (a box studded with three
//! spheres and two pin boxes), fused as four translated copies: the chain that
//! made `reify check prj/printer_v01/printer.ri` fail or crash. The crashing
//! realization fused `apply_transform` poses, which share their topology with
//! the posed shape, so one test fuses poses and watches that shared source.

use reify_ir::{GeometryHandleId, GeometryOp, GeometryQuery, Value};
use reify_kernel_occt::{OcctKernel, Transform3};
use reify_test_support::quantities::metres;

const STUD_RADIUS_M: f64 = 0.006;
const STUD_BX_M: f64 = 0.022 * 0.866_025_4;
const COPY_PITCH_M: f64 = 0.050;
const COPY_COUNT: usize = 4;
const UNIFICATION_FREE_CHAIN_VOLUME_M3: f64 = 1.906_234_138_44e-3;

fn boxed(kernel: &mut OcctKernel, x: f64, y: f64, z: f64) -> GeometryHandleId {
    kernel
        .execute(&GeometryOp::Box {
            size_x: metres(x),
            size_y: metres(y),
            size_z: metres(z),
        })
        .expect("box creation should succeed")
        .id
}

fn sphere(kernel: &mut OcctKernel, radius: f64) -> GeometryHandleId {
    kernel
        .execute(&GeometryOp::Sphere {
            radius: metres(radius),
        })
        .expect("sphere creation should succeed")
        .id
}

fn translated(
    kernel: &mut OcctKernel,
    target: GeometryHandleId,
    dx: f64,
    dy: f64,
    dz: f64,
) -> GeometryHandleId {
    kernel
        .execute(&GeometryOp::Translate { target, dx, dy, dz })
        .expect("translate should succeed")
        .id
}

fn bool_query(kernel: &OcctKernel, q: GeometryQuery) -> bool {
    match kernel.query(&q) {
        Ok(Value::Bool(b)) => b,
        other => panic!("expected Value::Bool from {:?}, got {:?}", q, other),
    }
}

fn real_query(kernel: &OcctKernel, q: GeometryQuery) -> f64 {
    match kernel.query(&q) {
        Ok(Value::Real(v)) => v,
        other => panic!("expected Value::Real from {:?}, got {:?}", q, other),
    }
}

fn fuse(
    kernel: &mut OcctKernel,
    left: GeometryHandleId,
    right: GeometryHandleId,
    what: &str,
) -> GeometryHandleId {
    match kernel.boolean_fuse_with_history(left, right) {
        Ok((handle, _records)) => handle.id,
        Err(e) => panic!("{what}: boolean_fuse_with_history failed: {e:?}"),
    }
}

/// The printer ToolBody, built as the left fold `union_all` lowers to.
fn tool_body(kernel: &mut OcctKernel) -> GeometryHandleId {
    let body = boxed(kernel, 0.060, 0.060, 0.150);
    let mut parts = Vec::new();
    for (dx, dz) in [(0.0, 0.047), (-STUD_BX_M, 0.014), (STUD_BX_M, 0.014)] {
        let stud = sphere(kernel, STUD_RADIUS_M);
        parts.push(translated(kernel, stud, dx, 0.032, dz));
    }
    for dx in [-0.020, 0.020] {
        let pin = boxed(kernel, 0.008, 0.016, 0.008);
        parts.push(translated(kernel, pin, dx, -0.038, 0.060));
    }
    parts.into_iter().enumerate().fold(body, |acc, (i, part)| {
        fuse(kernel, acc, part, &format!("tool body part {}", i + 1))
    })
}

/// Fresh translated copies of the tool, one per pitch step, `k = 0` included.
fn tool_copies(kernel: &mut OcctKernel) -> Vec<GeometryHandleId> {
    let tool = tool_body(kernel);
    (0..COPY_COUNT)
        .map(|k| translated(kernel, tool, COPY_PITCH_M * k as f64, 0.0, 0.0))
        .collect()
}

/// Location-only poses of `tool`, as `apply_transform` places them, one per
/// pitch step, `k = 0` included. Each shares its topology with `tool`.
fn tool_poses(kernel: &mut OcctKernel, tool: GeometryHandleId) -> Vec<GeometryHandleId> {
    (0..COPY_COUNT)
        .map(|k| {
            let pose = Transform3 {
                qw: 1.0,
                qx: 0.0,
                qy: 0.0,
                qz: 0.0,
                tx: COPY_PITCH_M * k as f64,
                ty: 0.0,
                tz: 0.0,
            };
            kernel
                .apply_transform_to_handle(tool, &pose)
                .expect("apply_transform_to_handle should succeed")
        })
        .collect()
}

struct ShapeSnapshot {
    name: &'static str,
    id: GeometryHandleId,
    volume: f64,
}

impl ShapeSnapshot {
    fn take(kernel: &OcctKernel, name: &'static str, id: GeometryHandleId, step: usize) -> Self {
        assert!(
            bool_query(kernel, GeometryQuery::IsWatertight(id)),
            "copy-fuse {step}: the {name} must be watertight BEFORE the fuse"
        );
        Self {
            name,
            id,
            volume: real_query(kernel, GeometryQuery::Volume(id)),
        }
    }

    fn assert_untouched(&self, kernel: &OcctKernel, step: usize) {
        assert!(
            bool_query(kernel, GeometryQuery::IsWatertight(self.id)),
            "copy-fuse {step}: the {} stopped being watertight after the fuse; \
             the boolean edited it",
            self.name
        );
        let after = real_query(kernel, GeometryQuery::Volume(self.id));
        let rel = (after - self.volume).abs() / self.volume.abs();
        assert!(
            rel <= 1e-12,
            "copy-fuse {step}: the {}'s volume moved from {:.12e} to {:.12e} m^3 \
             (relative {rel:.3e}); the boolean edited it",
            self.name,
            self.volume,
            after
        );
    }
}

#[test]
fn fuse_chain_never_corrupts_its_operands() {
    let mut kernel = OcctKernel::new();
    let copies = tool_copies(&mut kernel);
    let mut acc = copies[0];
    for (step, &next) in copies.iter().enumerate().skip(1) {
        let left = ShapeSnapshot::take(&kernel, "left operand", acc, step);
        let right = ShapeSnapshot::take(&kernel, "right operand", next, step);
        acc = fuse(&mut kernel, acc, next, &format!("copy-fuse {step}"));
        left.assert_untouched(&kernel, step);
        right.assert_untouched(&kernel, step);
    }
}

#[test]
fn fuse_chain_of_location_only_poses_never_corrupts_their_shared_source() {
    let mut kernel = OcctKernel::new();
    let tool = tool_body(&mut kernel);
    let poses = tool_poses(&mut kernel, tool);
    for (k, &pose) in poses.iter().enumerate() {
        assert!(
            kernel
                .shapes_share_tshape(pose, tool)
                .expect("shapes_share_tshape should succeed"),
            "pose {k} must share its topology with the tool, or this test checks nothing \
             the operand tests do not"
        );
    }
    let source = ShapeSnapshot::take(&kernel, "posed tool (never an operand)", tool, 1);
    let mut acc = poses[0];
    for (step, &next) in poses.iter().enumerate().skip(1) {
        acc = fuse(&mut kernel, acc, next, &format!("copy-fuse {step}"));
        source.assert_untouched(&kernel, step);
    }
}

#[test]
fn fuse_chain_of_sphere_studded_copies_completes_with_the_unification_free_volume() {
    let mut kernel = OcctKernel::new();
    let copies = tool_copies(&mut kernel);
    let mut acc = copies[0];
    for (step, &next) in copies.iter().enumerate().skip(1) {
        acc = fuse(&mut kernel, acc, next, &format!("copy-fuse {step}"));
    }
    assert!(
        bool_query(&kernel, GeometryQuery::IsWatertight(acc)),
        "the fused chain of {COPY_COUNT} tool copies must be watertight"
    );
    let volume = real_query(&kernel, GeometryQuery::Volume(acc));
    let rel = (volume - UNIFICATION_FREE_CHAIN_VOLUME_M3).abs() / UNIFICATION_FREE_CHAIN_VOLUME_M3;
    assert!(
        rel <= 1e-6,
        "the fused chain's volume is {volume:.12e} m^3, expected \
         {UNIFICATION_FREE_CHAIN_VOLUME_M3:.12e} m^3 (relative {rel:.3e})"
    );
}
