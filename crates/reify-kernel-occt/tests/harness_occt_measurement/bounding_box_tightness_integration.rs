//! `GeometryQuery::BoundingBox` is the tight user-visible box, and
//! `GeometryQuery::ConservativeBoundingBox` is the tolerance-enlarged box the
//! topology selectors filter with (PRD material-waste §11 Q7), measured on the
//! real OCCT kernel.
//!
//! Numeric bases (task #8492's 2026-10-12 record): the tight box errs by at
//! most ~1 ulp (4.3e-19 m) on analytic faces and keeps a ≈1e-7 m residual on a
//! torus; the conservative box pads each extent by ~2e-7 m.

use crate::common::{BBox, bbox_of};
use reify_ir::{GeometryHandleId, GeometryOp, GeometryQuery, Value};
use reify_kernel_occt::OcctKernel;

/// Many ulps of slack over the measured ~1 ulp error on analytic faces, and
/// five orders below the 2e-7 m padding signal.
const ANALYTIC_TOL_M: f64 = 1e-12;

/// The torus keeps a ≈1e-7 m residual; plain `BRepBndLib::Add` overshoots its
/// x/y extents by ~1e-3 m per side.
const TORUS_TOL_M: f64 = 1e-6;

/// Upper bound on the conservative box's tolerance padding of one extent.
const MAX_PADDING_M: f64 = 1e-6;

fn box_40_30_10(kernel: &mut OcctKernel) -> GeometryHandleId {
    kernel
        .execute(&GeometryOp::Box {
            size_x: Value::length(0.040),
            size_y: Value::length(0.030),
            size_z: Value::length(0.010),
        })
        .expect("box creation should succeed")
        .id
}

/// The 40×30×10 mm block minus a cylinder at z 0–4 mm: an internal cavity, so
/// the outer extents are the block's.
fn pocketed_block(kernel: &mut OcctKernel) -> GeometryHandleId {
    let block = box_40_30_10(kernel);
    let pocket = kernel
        .execute(&GeometryOp::Cylinder {
            radius: Value::length(0.005),
            height: Value::length(0.004),
        })
        .expect("cylinder creation should succeed")
        .id;
    kernel
        .execute(&GeometryOp::Difference {
            left: block,
            right: pocket,
        })
        .expect("difference should succeed")
        .id
}

fn torus_10_2(kernel: &mut OcctKernel) -> GeometryHandleId {
    kernel
        .execute(&GeometryOp::Torus {
            major_radius: Value::length(0.010),
            minor_radius: Value::length(0.002),
        })
        .expect("torus creation should succeed")
        .id
}

fn tight(kernel: &OcctKernel, id: GeometryHandleId) -> BBox {
    bbox_of(kernel.query(&GeometryQuery::BoundingBox(id)))
}

fn conservative(kernel: &OcctKernel, id: GeometryHandleId) -> BBox {
    bbox_of(kernel.query(&GeometryQuery::ConservativeBoundingBox(id)))
}

fn assert_spans_within(what: &str, bb: &BBox, expected: (f64, f64, f64), tol: f64) {
    let (sx, sy, sz) = bb.spans();
    for (axis, actual, want) in [
        ("x", sx, expected.0),
        ("y", sy, expected.1),
        ("z", sz, expected.2),
    ] {
        assert!(
            (actual - want).abs() <= tol,
            "{what}: {axis} extent {actual} differs from {want} by more than {tol} m",
        );
    }
}

fn assert_encloses(what: &str, outer: &BBox, inner: &BBox) {
    let mins = [
        (outer.xmin, inner.xmin),
        (outer.ymin, inner.ymin),
        (outer.zmin, inner.zmin),
    ];
    let maxs = [
        (outer.xmax, inner.xmax),
        (outer.ymax, inner.ymax),
        (outer.zmax, inner.zmax),
    ];
    for ((o_min, i_min), (o_max, i_max)) in mins.into_iter().zip(maxs) {
        assert!(
            o_min <= i_min && o_max >= i_max,
            "{what}: conservative box {outer:?} does not enclose tight box {inner:?}",
        );
    }
}

#[test]
fn bounding_box_of_a_box_has_exact_extents() {
    let mut kernel = OcctKernel::new();
    let h = box_40_30_10(&mut kernel);
    assert_spans_within(
        "box",
        &tight(&kernel, h),
        (0.040, 0.030, 0.010),
        ANALYTIC_TOL_M,
    );
}

#[test]
fn bounding_box_of_a_pocketed_block_has_exact_extents() {
    let mut kernel = OcctKernel::new();
    let h = pocketed_block(&mut kernel);
    assert_spans_within(
        "pocketed block",
        &tight(&kernel, h),
        (0.040, 0.030, 0.010),
        ANALYTIC_TOL_M,
    );
}

#[test]
fn bounding_box_of_a_torus_is_within_its_residual_of_exact() {
    let mut kernel = OcctKernel::new();
    let h = torus_10_2(&mut kernel);
    assert_spans_within(
        "torus",
        &tight(&kernel, h),
        (0.024, 0.024, 0.004),
        TORUS_TOL_M,
    );
}

#[test]
fn conservative_bounding_box_encloses_the_tight_box() {
    let mut kernel = OcctKernel::new();
    for (what, h) in [
        ("box", box_40_30_10(&mut kernel)),
        ("pocketed block", pocketed_block(&mut kernel)),
        ("torus", torus_10_2(&mut kernel)),
    ] {
        assert_encloses(what, &conservative(&kernel, h), &tight(&kernel, h));
    }
}

#[test]
fn conservative_bounding_box_keeps_the_tolerance_gap_on_a_box() {
    let mut kernel = OcctKernel::new();
    let h = box_40_30_10(&mut kernel);
    let (cx, cy, cz) = conservative(&kernel, h).spans();
    let (tx, ty, tz) = tight(&kernel, h).spans();
    for (axis, cons, exact) in [("x", cx, tx), ("y", cy, ty), ("z", cz, tz)] {
        let gap = cons - exact;
        assert!(
            gap > 0.0 && gap <= MAX_PADDING_M,
            "{axis}: conservative extent {cons} exceeds exact {exact} by {gap} m, outside (0, {MAX_PADDING_M}]",
        );
    }
}
