//! Booleans in a real build leave their cached operand shapes untouched (task 7441).
//!
//! Each boolean's operands are read when the boolean returns and compared with
//! what they read when the kernel first returned them. That this geometry is
//! sensitive to OCCT's in-place edit at all is proven at kernel level by the
//! negative control in reify-kernel-occt's
//! `tests/harness_occt_boolean/boolean_operand_preservation.rs`. The per-thread
//! mode that control toggles cannot reach `OcctKernelHandle`'s worker thread,
//! so this layer has no negative control of its own.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use reify_constraints::SimpleConstraintChecker;
use reify_core::Severity;
use reify_eval::{Engine, SolverPosture};
use reify_ir::{ExportFormat, GeometryHandleId, GeometryOp};
use reify_kernel_occt::{OcctKernelHandle, ToleranceAndPcurveCensus};
use reify_test_support::kernel_doubles::ObservingKernel;
use reify_test_support::{bootstrap_compile_source_with_stdlib, errors_only};

/// The boss sits on the plate's top face whether `box` is centred or
/// corner-anchored, because the two are equally thick.
const SOURCE: &str = r#"
structure S {
    let plate = box(40mm, 40mm, 10mm)
    let boss = translate(box(10mm, 10mm, 10mm), 15mm, 15mm, 10mm)
    let joined = union(plate, boss)
    let notched = difference(plate, boss)
}
"#;

/// One boolean operand's census when the kernel returned it, and when the
/// boolean consuming it returned.
#[derive(Debug)]
struct OperandReading {
    boolean: &'static str,
    operand: GeometryHandleId,
    at_birth: Option<ToleranceAndPcurveCensus>,
    after_boolean: ToleranceAndPcurveCensus,
}

#[derive(Default)]
struct Observed {
    births: HashMap<GeometryHandleId, ToleranceAndPcurveCensus>,
    operands: Vec<OperandReading>,
}

fn binary_boolean(op: &GeometryOp) -> Option<(&'static str, [GeometryHandleId; 2])> {
    match *op {
        GeometryOp::Union { left, right } => Some(("Union", [left, right])),
        GeometryOp::Difference { left, right } => Some(("Difference", [left, right])),
        GeometryOp::Intersection { left, right } => Some(("Intersection", [left, right])),
        _ => None,
    }
}

fn census(kernel: &OcctKernelHandle, handle: GeometryHandleId) -> ToleranceAndPcurveCensus {
    kernel
        .tolerance_and_pcurve_census_for_test(handle)
        .unwrap_or_else(|e| panic!("census of {handle:?} must succeed: {e}"))
}

/// Build `SOURCE` through the real realization path, reading every boolean's
/// operands as it returns.
fn build_observing_boolean_operands() -> Observed {
    let compiled = bootstrap_compile_source_with_stdlib(SOURCE);
    let compile_errors = errors_only(&compiled);
    assert!(
        compile_errors.is_empty(),
        "the fixture must compile with no errors, got: {compile_errors:#?}"
    );

    let observed = Arc::new(Mutex::new(Observed::default()));
    let sink = Arc::clone(&observed);
    let kernel = ObservingKernel::<OcctKernelHandle>::new(Box::new(OcctKernelHandle::spawn()))
        .on_execute(move |kernel, op, result| {
            let Ok(handle) = result else { return };
            let mut observed = sink.lock().unwrap();
            if let Some((boolean, operands)) = binary_boolean(op) {
                for operand in operands {
                    let reading = OperandReading {
                        boolean,
                        operand,
                        at_birth: observed.births.get(&operand).copied(),
                        after_boolean: census(kernel, operand),
                    };
                    observed.operands.push(reading);
                }
            }
            observed.births.insert(handle.id, census(kernel, handle.id));
        });
    let mut engine = Engine::new(
        SolverPosture::SolverFree,
        Box::new(SimpleConstraintChecker),
        Some(Box::new(kernel)),
    );
    let result = engine.build(&compiled, ExportFormat::Step);
    let build_errors: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| &d.message)
        .collect();
    assert!(
        build_errors.is_empty(),
        "the build must have no errors, got: {build_errors:#?}"
    );
    drop(engine);
    std::mem::take(&mut *observed.lock().unwrap())
}

#[test]
fn realized_booleans_leave_their_operands_untouched() {
    let operands = build_observing_boolean_operands().operands;
    assert!(
        operands.len() >= 4,
        "fixture: the build must realize at least the union and the difference, \
         observed operands: {operands:#?}"
    );
    let unborn: Vec<_> = operands.iter().filter(|r| r.at_birth.is_none()).collect();
    assert!(
        unborn.is_empty(),
        "every boolean operand must have been returned by an earlier op: {unborn:#?}"
    );
    let drifted: Vec<String> = operands
        .iter()
        .filter(|r| r.at_birth != Some(r.after_boolean))
        .map(|r| {
            format!(
                "  {} operand {:?}: {:?} -> {:?}",
                r.boolean, r.operand, r.at_birth, r.after_boolean
            )
        })
        .collect();
    assert!(
        drifted.is_empty(),
        "a realized boolean edited an operand in place:\n{}",
        drifted.join("\n")
    );
}
