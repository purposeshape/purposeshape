//! `GeometryOp::BatchDifference` on the OCCT kernel (task 5317): the batch
//! form of boolean difference, `operands[0]` minus every later operand.
//!
//! The OCCT arm fuses the tools in one n-ary pass and cuts the base once, so
//! it must agree with the pairwise `Difference(base, Union(..))` it replaces:
//! the same volume (both are exact BRep over the same analytic faces), a valid
//! closed solid, and a fixed boolean pass count. Its attribute history keeps
//! the base's records only — every record's `parent_index` i names
//! `operands[i]` — and with a single tool it is exactly the binary
//! difference's history.
//!
//! The geometry is `examples/perforated_plate.ri` in SI metres: a 40 x 40 x
//! 4 mm plate (centred at the origin) and two interleaved, mutually disjoint
//! `LinearPattern2D` grids of r = 2 mm through-cylinders — 3 x 3 on a 10 mm
//! pitch from (-10, -10) mm and 2 x 2 from (-5, -5) mm.

use reify_ir::{
    AttributeHistory, BooleanOpHistoryRecords, GeometryError, GeometryHandleId, GeometryOp,
    GeometryQuery, Value,
};
use reify_kernel_occt::{boolean_pass_count, reset_boolean_pass_count, OcctKernel};
use reify_test_support::quantities::metres;

const PLATE_SIZE: f64 = 0.040;
const THICKNESS: f64 = 0.004;
const HOLE_RADIUS: f64 = 0.002;
/// Three plate thicknesses, shifted down by one and a half, so every hole
/// fully pierces the plate.
const HOLE_HEIGHT: f64 = THICKNESS * 3.0;
const HOLE_Z: f64 = THICKNESS * -1.5;
const GRID_SPACING: f64 = 0.010;
const GRID_A_BASE: f64 = -0.010;
const GRID_B_BASE: f64 = -0.005;
/// A lone extra hole clear of both grids (nearest grid centre (10, 10) mm is
/// sqrt(2) * 5 mm away, more than one hole diameter) and inside the plate.
const EXTRA_HOLE_XY: f64 = 0.015;

/// Relative tolerance of a volume against its analytic value; OCCT volume
/// numerics on these axis-aligned cuts are exact far within it (the
/// tolerance `pattern_single_pass_e2e.rs` uses for the same plate).
const ANALYTIC_REL_TOL: f64 = 1e-6;
/// Relative tolerance between two OCCT constructions of the same solid.
const PARITY_REL_TOL: f64 = 1e-9;

fn v(x: f64) -> Value {
    Value::Real(x)
}

fn within_rel(actual: f64, expected: f64, tol: f64) -> bool {
    (actual - expected).abs() <= tol * expected.abs()
}

/// The perforated plate's analytic volume: the block minus 13 disjoint
/// through-holes, each `pi r^2 t`.
fn analytic_plate_volume(hole_count: f64) -> f64 {
    PLATE_SIZE * PLATE_SIZE * THICKNESS
        - hole_count * std::f64::consts::PI * HOLE_RADIUS * HOLE_RADIUS * THICKNESS
}

fn exec(kernel: &mut OcctKernel, op: GeometryOp) -> GeometryHandleId {
    let kind = op.kind_name();
    kernel
        .execute(&op)
        .unwrap_or_else(|e| panic!("{kind} should succeed: {e:?}"))
        .id
}

fn plate(kernel: &mut OcctKernel) -> GeometryHandleId {
    exec(
        kernel,
        GeometryOp::Box {
            size_x: metres(PLATE_SIZE),
            size_y: metres(PLATE_SIZE),
            size_z: metres(THICKNESS),
        },
    )
}

/// A through-hole cylinder whose axis passes through `(x, y)`.
fn hole_at(kernel: &mut OcctKernel, x: f64, y: f64) -> GeometryHandleId {
    let cylinder = exec(
        kernel,
        GeometryOp::Cylinder {
            radius: metres(HOLE_RADIUS),
            height: metres(HOLE_HEIGHT),
        },
    );
    exec(
        kernel,
        GeometryOp::Translate {
            target: cylinder,
            dx: x,
            dy: y,
            dz: HOLE_Z,
        },
    )
}

/// A `count x count` grid of holes on the shared pitch, first hole at
/// `(base, base)`.
fn hole_grid(kernel: &mut OcctKernel, base: f64, count: usize) -> GeometryHandleId {
    let first = hole_at(kernel, base, base);
    exec(
        kernel,
        GeometryOp::LinearPattern2D {
            target: first,
            direction1: [1.0, 0.0, 0.0],
            count1: count,
            spacing1: v(GRID_SPACING),
            direction2: [0.0, 1.0, 0.0],
            count2: count,
            spacing2: v(GRID_SPACING),
        },
    )
}

fn grid_a(kernel: &mut OcctKernel) -> GeometryHandleId {
    hole_grid(kernel, GRID_A_BASE, 3)
}

fn grid_b(kernel: &mut OcctKernel) -> GeometryHandleId {
    hole_grid(kernel, GRID_B_BASE, 2)
}

fn volume_of(kernel: &mut OcctKernel, id: GeometryHandleId) -> f64 {
    let vol = kernel
        .query(&GeometryQuery::Volume(id))
        .expect("volume query should succeed")
        .as_f64()
        .expect("volume should be numeric");
    assert!(vol > 0.0, "volume must be positive, got {vol}");
    vol
}

fn assert_bool_query(kernel: &OcctKernel, query: GeometryQuery, ctx: &str) {
    match kernel.query(&query) {
        Ok(Value::Bool(true)) => {}
        other => panic!("{ctx}: {query:?} should be Ok(Bool(true)), got {other:?}"),
    }
}

fn batch(operands: Vec<GeometryHandleId>) -> GeometryOp {
    GeometryOp::BatchDifference { operands }
}

/// Every record of `records` as `(stream, parent_index, parent_subshape_index,
/// result_subshape_index)`, sorted, so two histories compare as multisets.
/// Deleted records have no result sub-shape and carry `None` there.
fn record_multiset(records: &BooleanOpHistoryRecords) -> Vec<(&'static str, u8, u32, Option<u32>)> {
    let mut out = Vec::new();
    let historied = [
        ("face_modified", &records.face_modified),
        ("face_generated", &records.face_generated),
        ("edge_modified", &records.edge_modified),
        ("edge_generated", &records.edge_generated),
    ];
    for (stream, list) in historied {
        for r in list {
            out.push((stream, r.parent_index, r.parent_subshape_index, Some(r.result_subshape_index)));
        }
    }
    let deleted = [
        ("face_deleted", &records.face_deleted),
        ("edge_deleted", &records.edge_deleted),
    ];
    for (stream, list) in deleted {
        for r in list {
            out.push((stream, r.parent_index, r.parent_subshape_index, None));
        }
    }
    out.sort();
    out
}

fn boolean_records(history: AttributeHistory, ctx: &str) -> BooleanOpHistoryRecords {
    match history {
        AttributeHistory::Boolean(records) => records,
        other => panic!("{ctx}: expected AttributeHistory::Boolean, got {other:?}"),
    }
}

/// The plate minus both grids in one batch equals the pairwise
/// `Difference(plate, Union(gridA, gridB))`, and both equal the analytic
/// volume; the batch result is a valid closed single solid.
#[test]
fn batch_difference_of_two_grids_matches_the_pairwise_cut() {
    let mut kernel = OcctKernel::new();

    let (base, a, b) = (plate(&mut kernel), grid_a(&mut kernel), grid_b(&mut kernel));
    let batched = exec(&mut kernel, batch(vec![base, a, b]));

    let (base2, a2, b2) = (plate(&mut kernel), grid_a(&mut kernel), grid_b(&mut kernel));
    let tools = exec(&mut kernel, GeometryOp::Union { left: a2, right: b2 });
    let pairwise = exec(&mut kernel, GeometryOp::Difference { left: base2, right: tools });

    let batch_volume = volume_of(&mut kernel, batched);
    let pairwise_volume = volume_of(&mut kernel, pairwise);
    assert!(
        within_rel(batch_volume, pairwise_volume, PARITY_REL_TOL),
        "batch volume {batch_volume:e} must equal pairwise volume {pairwise_volume:e}"
    );
    let expected = analytic_plate_volume(13.0);
    assert!(
        within_rel(batch_volume, expected, ANALYTIC_REL_TOL),
        "batch volume {batch_volume:e} must equal the analytic {expected:e}"
    );
    assert!(
        within_rel(pairwise_volume, expected, ANALYTIC_REL_TOL),
        "pairwise volume {pairwise_volume:e} must equal the analytic {expected:e}"
    );

    for query in [
        GeometryQuery::IsManifold(batched),
        GeometryQuery::IsOrientable(batched),
        GeometryQuery::IsConnected(batched),
        GeometryQuery::IsWatertight(batched),
    ] {
        assert_bool_query(&kernel, query, "batch result");
    }
}

/// A single-tool batch is exactly the binary difference.
#[test]
fn single_tool_batch_difference_matches_the_binary_difference() {
    let mut kernel = OcctKernel::new();

    let (base, a) = (plate(&mut kernel), grid_a(&mut kernel));
    let batched = exec(&mut kernel, batch(vec![base, a]));

    let (base2, a2) = (plate(&mut kernel), grid_a(&mut kernel));
    let binary = exec(&mut kernel, GeometryOp::Difference { left: base2, right: a2 });

    let batch_volume = volume_of(&mut kernel, batched);
    let binary_volume = volume_of(&mut kernel, binary);
    assert!(
        within_rel(batch_volume, binary_volume, PARITY_REL_TOL),
        "single-tool batch volume {batch_volume:e} must equal binary volume {binary_volume:e}"
    );
    let expected = analytic_plate_volume(9.0);
    assert!(
        within_rel(batch_volume, expected, ANALYTIC_REL_TOL),
        "single-tool batch volume {batch_volume:e} must equal the analytic {expected:e}"
    );
}

/// A one-operand op built directly, bypassing `GeometryOp::batch_difference`,
/// is refused at use with the shared invariant's error
/// (`split_batch_difference_operands`), on both entry points.
#[test]
fn one_operand_batch_difference_is_rejected() {
    let mut kernel = OcctKernel::new();
    let base = plate(&mut kernel);
    match kernel.execute(&batch(vec![base])) {
        Err(GeometryError::OperationFailed(msg))
            if msg.contains("a base and at least one tool") => {}
        other => panic!(
            "a one-operand BatchDifference must fail with the shared operand invariant, \
             got {other:?}"
        ),
    }
    match kernel.execute_with_history(&batch(vec![base])) {
        Err(GeometryError::OperationFailed(msg))
            if msg.contains("a base and at least one tool") => {}
        other => panic!(
            "a one-operand BatchDifference must fail with the shared operand invariant \
             with history too, got {other:?}"
        ),
    }
}

/// The batch arm's mechanism, counted after its operands are built: one n-ary
/// fuse of the tools plus one cut, however many tools; a single tool is the
/// one binary cut.
#[test]
fn batch_difference_performs_one_fuse_and_one_cut() {
    let mut kernel = OcctKernel::new();

    let (base, a, b) = (plate(&mut kernel), grid_a(&mut kernel), grid_b(&mut kernel));
    let extra = hole_at(&mut kernel, EXTRA_HOLE_XY, EXTRA_HOLE_XY);
    reset_boolean_pass_count();
    let three_tools = exec(&mut kernel, batch(vec![base, a, b, extra]));
    assert_eq!(
        boolean_pass_count(),
        2,
        "a three-tool batch is one fuse_all pass plus one cut pass"
    );
    let expected = analytic_plate_volume(14.0);
    let got = volume_of(&mut kernel, three_tools);
    assert!(
        within_rel(got, expected, ANALYTIC_REL_TOL),
        "three-tool batch volume {got:e} must equal the analytic {expected:e}"
    );

    let (base2, a2) = (plate(&mut kernel), grid_a(&mut kernel));
    reset_boolean_pass_count();
    exec(&mut kernel, batch(vec![base2, a2]));
    assert_eq!(boolean_pass_count(), 1, "a one-tool batch is the one binary cut");
}

/// With several tools the history keeps the base's records only: every
/// record names `operands[0]`, and the holes modify the plate's top and
/// bottom faces, so there is at least one face record.
#[test]
fn batch_difference_history_keeps_base_records_only() {
    let mut kernel = OcctKernel::new();

    let (base, a, b) = (plate(&mut kernel), grid_a(&mut kernel), grid_b(&mut kernel));
    let (handle, history) = kernel
        .execute_with_history(&batch(vec![base, a, b]))
        .expect("batch difference with history should succeed");
    let records = boolean_records(history, "two-tool batch");

    assert!(
        !records.face_modified.is_empty() || !records.face_generated.is_empty(),
        "the holes modify the plate's top and bottom faces, so some face record exists: \
         {records:?}"
    );
    let multiset = record_multiset(&records);
    assert!(
        multiset.iter().all(|(_, parent_index, _, _)| *parent_index == 0),
        "every record of a multi-tool batch must name the base (parent_index 0): {multiset:?}"
    );

    let (base2, a2, b2) = (plate(&mut kernel), grid_a(&mut kernel), grid_b(&mut kernel));
    let plain = exec(&mut kernel, batch(vec![base2, a2, b2]));
    let with_history = volume_of(&mut kernel, handle.id);
    let without = volume_of(&mut kernel, plain);
    assert!(
        within_rel(with_history, without, PARITY_REL_TOL),
        "execute_with_history volume {with_history:e} must equal execute's {without:e}"
    );
}

/// With one tool the batch history is exactly the binary difference's: the
/// same multiset of records, naming both the base and the tool.
#[test]
fn single_tool_batch_difference_history_is_the_binary_history() {
    let mut kernel = OcctKernel::new();

    let (base, a) = (plate(&mut kernel), grid_a(&mut kernel));
    let (handle, history) = kernel
        .execute_with_history(&batch(vec![base, a]))
        .expect("single-tool batch difference with history should succeed");
    let batch_records = record_multiset(&boolean_records(history, "single-tool batch"));

    let (base2, a2) = (plate(&mut kernel), grid_a(&mut kernel));
    let (_, binary_history) = kernel
        .execute_with_history(&GeometryOp::Difference { left: base2, right: a2 })
        .expect("binary difference with history should succeed");
    let binary_records = record_multiset(&boolean_records(binary_history, "binary difference"));

    for parent_index in [0u8, 1u8] {
        assert!(
            batch_records.iter().any(|(_, p, _, _)| *p == parent_index),
            "a single-tool batch history names parent_index {parent_index}: {batch_records:?}"
        );
    }
    assert_eq!(
        batch_records, binary_records,
        "a single-tool batch history must be the binary difference's"
    );

    let (base3, a3) = (plate(&mut kernel), grid_a(&mut kernel));
    let plain = exec(&mut kernel, batch(vec![base3, a3]));
    let with_history = volume_of(&mut kernel, handle.id);
    let without = volume_of(&mut kernel, plain);
    assert!(
        within_rel(with_history, without, PARITY_REL_TOL),
        "execute_with_history volume {with_history:e} must equal execute's {without:e}"
    );
}
