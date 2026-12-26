//! OCCT booleans leave their operand shapes untouched (task 7441).
//!
//! In its default destructive mode an OCCT boolean edits its arguments'
//! sub-shapes in place (adds pcurves, raises edge and vertex tolerances), and
//! the edit reaches every shape sharing those TShapes. That would break
//! `OcctShape`'s IMMUTABLE POST-CONSTRUCTION INVARIANT (`cpp/occt_wrapper.h`)
//! and make a cached shape's tolerances depend on evaluation order, which
//! reaches, for one, the geometric-relation epsilon that
//! `reify-eval/src/feature_datum.rs` reads from `ShapeLocalTolerance`.
//!
//! Each case snapshots the census of every handle it minted, runs one BOP entry
//! point, and requires every census unchanged.
//! A negative control reruns every case with the in-place edit switched back
//! on and requires it to drift, so no case can pass vacuously.

#![cfg(feature = "test-fixtures")]

use reify_ir::{GeometryError, GeometryHandleId, GeometryOp, Value};
use reify_kernel_occt::{
    OcctKernel, OperandPreservation, ToleranceAndPcurveCensus, operand_preservation,
    with_operand_preservation,
};
use reify_test_support::quantities::metres;

const CUBE_SIDE: f64 = 0.01;
const PLATE_SIDE: f64 = 0.04;
const PLATE_THICKNESS: f64 = 0.01;
/// Boss centre offset in x and y; keeps the boss inside the plate's footprint.
const BOSS_OFFSET: f64 = 0.015;
/// Lifts a centred cube onto the centred plate's top face.
const BOSS_SEATED_RISE: f64 = 0.01;
/// A gap under OCCT's fuzzy reach, so the boolean raises tolerances to close it.
const BOSS_GAP: f64 = 5e-8;

fn box_op(x: f64, y: f64, z: f64) -> GeometryOp {
    GeometryOp::Box {
        size_x: metres(x),
        size_y: metres(y),
        size_z: metres(z),
    }
}

fn census(kernel: &OcctKernel, handle: GeometryHandleId) -> ToleranceAndPcurveCensus {
    kernel
        .tolerance_and_pcurve_census_for_test(handle)
        .unwrap_or_else(|e| panic!("census of {handle:?} must succeed: {e}"))
}

/// The census reads real data, so a later before/after equality can never hold
/// merely because the probe answers zeros. A `BRepPrimAPI_MakeBox` shape stores
/// `Precision::Confusion()` (1e-7) on every edge and vertex, and each of its 12
/// edges carries one pcurve on each of its 2 planar faces.
#[test]
fn census_of_a_fresh_box_reads_its_stored_tolerances_and_pcurves() {
    let mut kernel = OcctKernel::new();
    let cube = kernel
        .execute(&box_op(CUBE_SIDE, CUBE_SIDE, CUBE_SIDE))
        .expect("box must succeed")
        .id;
    assert_eq!(
        census(&kernel, cube),
        ToleranceAndPcurveCensus {
            max_edge_tolerance: 1e-7,
            max_vertex_tolerance: 1e-7,
            pcurve_count: 24,
        }
    );
}

/// Builds a case's operands, recording every handle it mints by role.
struct Fixtures<'k> {
    kernel: &'k mut OcctKernel,
    minted: Vec<(&'static str, GeometryHandleId)>,
}

impl Fixtures<'_> {
    fn mint(&mut self, role: &'static str, op: GeometryOp) -> GeometryHandleId {
        let handle = self
            .kernel
            .execute(&op)
            .unwrap_or_else(|e| panic!("fixture {role} must build: {e}"))
            .id;
        self.minted.push((role, handle));
        handle
    }

    fn cube(&mut self, role: &'static str) -> GeometryHandleId {
        self.mint(role, box_op(CUBE_SIDE, CUBE_SIDE, CUBE_SIDE))
    }

    fn plate(&mut self) -> GeometryHandleId {
        self.mint("plate", box_op(PLATE_SIDE, PLATE_SIDE, PLATE_THICKNESS))
    }

    /// A cube translated to `rise` above the plate's centre plane.
    fn boss(&mut self, rise: f64) -> GeometryHandleId {
        let source = self.cube("boss source cube");
        self.mint(
            "boss",
            GeometryOp::Translate {
                target: source,
                dx: BOSS_OFFSET,
                dy: BOSS_OFFSET,
                dz: rise,
            },
        )
    }
}

/// One BOP entry point, applied to handles a case minted.
enum Operation {
    /// `execute_with_history`, the production realization entry.
    WithHistory(GeometryOp),
    /// Plain `execute`.
    Execute(GeometryOp),
    FuseAll(Vec<GeometryHandleId>),
    Split(GeometryOp),
}

impl Operation {
    fn run(self, kernel: &mut OcctKernel) -> Result<(), GeometryError> {
        match self {
            Operation::WithHistory(op) => kernel.execute_with_history(&op).map(drop),
            Operation::Execute(op) => kernel.execute(&op).map(drop),
            Operation::FuseAll(handles) => kernel.fuse_all(&handles).map(drop),
            Operation::Split(op) => kernel.execute_split(&op).map(drop),
        }
    }
}

struct Case {
    name: &'static str,
    /// Mints the case's operands and names the operation over them.
    arrange: fn(&mut Fixtures<'_>) -> Operation,
}

fn cases() -> [Case; 8] {
    [
        Case {
            name: "(a) execute_with_history Union, seated boss",
            arrange: |f| {
                let (left, right) = (f.plate(), f.boss(BOSS_SEATED_RISE));
                Operation::WithHistory(GeometryOp::Union { left, right })
            },
        },
        Case {
            name: "(b) execute_with_history Difference, seated boss",
            arrange: |f| {
                let (left, right) = (f.plate(), f.boss(BOSS_SEATED_RISE));
                Operation::WithHistory(GeometryOp::Difference { left, right })
            },
        },
        Case {
            name: "(c) execute_with_history Union, boss across a gap",
            arrange: |f| {
                let (left, right) = (f.plate(), f.boss(BOSS_SEATED_RISE + BOSS_GAP));
                Operation::WithHistory(GeometryOp::Union { left, right })
            },
        },
        Case {
            name: "(d) execute_with_history Intersection, boss across a gap",
            arrange: |f| {
                let (left, right) = (f.plate(), f.boss(BOSS_SEATED_RISE + BOSS_GAP));
                Operation::WithHistory(GeometryOp::Intersection { left, right })
            },
        },
        Case {
            name: "(e) execute Union, seated boss",
            arrange: |f| {
                let (left, right) = (f.plate(), f.boss(BOSS_SEATED_RISE));
                Operation::Execute(GeometryOp::Union { left, right })
            },
        },
        Case {
            // Spacing 0.75 x side with count 4 is load-bearing: the copies
            // overlap the cached target, which goes in as instance 0.
            name: "(f) execute LinearPattern, overlapping copies",
            arrange: |f| {
                let target = f.cube("pattern target");
                Operation::Execute(GeometryOp::LinearPattern {
                    target,
                    direction: [1.0, 0.0, 0.0],
                    count: 4,
                    spacing: Value::Real(0.75 * CUBE_SIDE),
                })
            },
        },
        Case {
            name: "(g) fuse_all, seated boss",
            arrange: |f| Operation::FuseAll(vec![f.plate(), f.boss(BOSS_SEATED_RISE)]),
        },
        Case {
            // The plane passes through two vertical edges of the centred cube.
            name: "(h) execute_split, diagonal plane",
            arrange: |f| {
                let target = f.cube("split target");
                Operation::Split(GeometryOp::Split {
                    target,
                    plane_origin: [0.0, 0.0, 0.0],
                    plane_normal: [1.0, -1.0, 0.0],
                })
            },
        },
    ]
}

/// Run `case` on a fresh kernel; one line per minted handle whose census the
/// operation changed.
fn census_drift(case: &Case) -> Vec<String> {
    let mut kernel = OcctKernel::new();
    let mut fixtures = Fixtures {
        kernel: &mut kernel,
        minted: Vec::new(),
    };
    let operation = (case.arrange)(&mut fixtures);
    let minted = fixtures.minted;
    let before: Vec<_> = minted
        .iter()
        .map(|&(_, handle)| census(&kernel, handle))
        .collect();
    operation
        .run(&mut kernel)
        .unwrap_or_else(|e| panic!("{}: the operation must succeed: {e}", case.name));
    minted
        .iter()
        .zip(before)
        .filter_map(|(&(role, handle), before)| {
            let after = census(&kernel, handle);
            (after != before).then(|| format!("{role} {handle:?}: {before:?} -> {after:?}"))
        })
        .collect()
}

#[test]
fn every_bop_entry_point_leaves_its_operands_untouched() {
    let drifted: Vec<String> = cases()
        .iter()
        .flat_map(|case| {
            census_drift(case)
                .into_iter()
                .map(move |drift| format!("  {}: {drift}", case.name))
        })
        .collect();
    assert!(
        drifted.is_empty(),
        "a boolean edited an operand in place:\n{}",
        drifted.join("\n")
    );
}

/// Every thread, the test thread included, starts at the production default.
#[test]
fn operands_are_preserved_by_default() {
    assert_eq!(operand_preservation(), OperandPreservation::Preserved);
}

/// The negative control: with OCCT's in-place edit switched back on, every case
/// must drift, so the invariant test above can never pass vacuously.
#[test]
fn every_case_exercises_occts_in_place_edit() {
    let vacuous: Vec<&str> = cases()
        .iter()
        .filter(|case| {
            with_operand_preservation(OperandPreservation::EditedInPlace, || census_drift(case))
                .is_empty()
        })
        .map(|case| case.name)
        .collect();
    assert!(
        vacuous.is_empty(),
        "fixture {vacuous:?} no longer exercises OCCT's in-place edit; pick geometry that does"
    );
}

#[test]
fn with_operand_preservation_restores_the_previous_mode() {
    let outer = operand_preservation();
    with_operand_preservation(OperandPreservation::EditedInPlace, || {
        assert_eq!(operand_preservation(), OperandPreservation::EditedInPlace);
        with_operand_preservation(OperandPreservation::Preserved, || {
            assert_eq!(operand_preservation(), OperandPreservation::Preserved);
        });
        assert_eq!(
            operand_preservation(),
            OperandPreservation::EditedInPlace,
            "leaving the inner scope must restore the outer scope's mode"
        );

        let unwound = std::panic::catch_unwind(|| {
            with_operand_preservation(OperandPreservation::Preserved, || {
                panic!("deliberate panic inside a preserving scope")
            })
        });
        assert!(unwound.is_err(), "the closure's panic must propagate");
        assert_eq!(
            operand_preservation(),
            OperandPreservation::EditedInPlace,
            "unwinding out of a scope must restore the prior mode too"
        );
    });
    assert_eq!(
        operand_preservation(),
        outer,
        "leaving the outermost scope must restore the thread's original mode"
    );
}
