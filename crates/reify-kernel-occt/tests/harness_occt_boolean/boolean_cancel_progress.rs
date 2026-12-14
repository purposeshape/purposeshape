//! Per-evaluation cancel and progress of OCCT boolean builds (task 7438).
//!
//! An `OpControl` handed to `OcctKernel::execute_with_history_controlled`
//! cancels the op it drives and receives that op's progress. Every test owns
//! its kernel and its control, drives the kernel on the test thread (so the
//! per-thread pass counter and parallelism mode apply to it), and asserts no
//! timing.
//!
//! A mid-Build cancel is made deterministic by `execute_with_history_probed`:
//! its port counts every cancel poll the Build makes, before and after its
//! break latches, and cancels the control at a chosen one, so the latch flips
//! at a known point inside the Build.

#![cfg(feature = "test-fixtures")]

use std::mem::discriminant;

use reify_ir::{
    AttributeHistory, GeometryError, GeometryHandle, GeometryHandleId, GeometryOp, GeometryQuery,
    OpControl,
};
use reify_kernel_occt::{
    BooleanParallelism, BreakProbe, OcctKernel, boolean_pass_count, reset_boolean_pass_count,
    with_boolean_parallelism,
};

use crate::perforated_plate;

/// Runs fixture ops on `kernel`, uncontrolled.
fn on(kernel: &mut OcctKernel) -> impl FnMut(&GeometryOp) -> GeometryHandleId + '_ {
    move |op| {
        kernel
            .execute(op)
            .unwrap_or_else(|e| panic!("fixture op {op:?} must succeed: {e:?}"))
            .id
    }
}

/// The plate minus its grid of holes, as an op on `kernel`.
fn perforation(kernel: &mut OcctKernel) -> GeometryOp {
    perforated_plate::perforation(&mut on(kernel))
}

/// The pattern fusing the grid of holes, as an op on `kernel`.
fn hole_grid(kernel: &mut OcctKernel) -> GeometryOp {
    perforated_plate::hole_grid(&mut on(kernel))
}

fn volume(kernel: &OcctKernel, shape: &GeometryHandle) -> f64 {
    kernel
        .query(&GeometryQuery::Volume(shape.id))
        .expect("volume query must succeed")
        .as_f64()
        .expect("volume must be a real")
}

fn serially<T>(f: impl FnOnce() -> T) -> T {
    with_boolean_parallelism(BooleanParallelism::Serial, f)
}

#[test]
fn refuses_a_cancelled_control_before_any_build() {
    serially(|| {
        let mut kernel = OcctKernel::new();
        let difference = perforation(&mut kernel);
        let control = OpControl::new();
        control.cancel.cancel();
        reset_boolean_pass_count();

        let outcome = kernel.execute_with_history_controlled(&difference, &control);

        assert!(
            matches!(outcome, Err(GeometryError::Cancelled)),
            "a cancelled control must refuse the op as Cancelled, got {outcome:?}"
        );
        assert_eq!(boolean_pass_count(), 0, "a refused op must run no boolean");
    });
}

#[test]
fn a_live_control_publishes_progress_and_returns_the_uncontrolled_result() {
    serially(|| {
        let mut kernel = OcctKernel::new();
        let difference = perforation(&mut kernel);
        let control = OpControl::new();

        let (controlled, controlled_history) = kernel
            .execute_with_history_controlled(&difference, &control)
            .expect("a live control must let the op complete");
        let (uncontrolled, uncontrolled_history) = kernel
            .execute_with_history(&difference)
            .expect("the uncontrolled op must complete");

        assert_eq!(
            volume(&kernel, &controlled),
            volume(&kernel, &uncontrolled),
            "a control must not change the result"
        );
        assert_eq!(
            discriminant(&controlled_history),
            discriminant(&uncontrolled_history),
            "a control must not change the history kind"
        );
        assert!(
            matches!(controlled_history, AttributeHistory::Boolean(_)),
            "a Difference records boolean history, got {controlled_history:?}"
        );
        let (_, progress) = control
            .progress
            .latest()
            .expect("a controlled boolean must publish progress");
        assert!(!progress.phase.is_empty(), "progress names its phase: {progress:?}");
        assert!(progress.step_max > 0.0, "progress has a phase extent: {progress:?}");
        assert!(
            (0.0..=1.0).contains(&progress.fraction),
            "progress fraction is within [0, 1]: {progress:?}"
        );
    });
}

#[test]
fn controlled_pattern_op_is_refused_when_cancelled() {
    serially(|| {
        let mut kernel = OcctKernel::new();
        let pattern = hole_grid(&mut kernel);
        let control = OpControl::new();
        control.cancel.cancel();
        reset_boolean_pass_count();

        let outcome = kernel.execute_with_history_controlled(&pattern, &control);

        assert!(
            matches!(outcome, Err(GeometryError::Cancelled)),
            "a cancelled control must refuse the pattern fuse as Cancelled, got {outcome:?}"
        );
        assert_eq!(boolean_pass_count(), 0, "a refused pattern must run no fuse");
    });
}

/// The Difference's polls with nothing cancelled, and its volume, on a fresh kernel.
fn observed_polls_and_volume() -> (u64, f64) {
    let mut kernel = OcctKernel::new();
    let difference = perforation(&mut kernel);
    let (outcome, polls) =
        kernel.execute_with_history_probed(&difference, &OpControl::new(), BreakProbe::Observe);
    let (shape, _) = outcome.expect("a Difference that is only observed must complete");
    (polls, volume(&kernel, &shape))
}

#[test]
fn mid_build_cancel_returns_cancelled_and_the_kernel_stays_healthy() {
    serially(|| {
        let (polls, uncontrolled_volume) = observed_polls_and_volume();
        assert!(
            polls >= 4,
            "the Build must poll for a break often enough to cancel inside it, polled {polls}"
        );

        let mut kernel = OcctKernel::new();
        let difference = perforation(&mut kernel);
        let control = OpControl::new();
        reset_boolean_pass_count();

        let (outcome, cancelled_polls) = kernel.execute_with_history_probed(
            &difference,
            &control,
            BreakProbe::CancelAfterPolls(polls / 2),
        );

        assert!(
            matches!(outcome, Err(GeometryError::Cancelled)),
            "a cancel mid-Build must answer Cancelled, got {outcome:?}"
        );
        assert!(control.is_cancelled());
        assert_eq!(boolean_pass_count(), 0, "a cancelled Build completes no pass");
        assert!(
            cancelled_polls < polls,
            "a Build cancelled at poll {} of {polls} must stop early, but polled {cancelled_polls} \
             times in all",
            polls / 2
        );

        let (after, _) = kernel
            .execute_with_history(&difference)
            .expect("the kernel must stay healthy after a cancel");
        assert_eq!(volume(&kernel, &after), uncontrolled_volume);
    });
}

#[test]
fn mid_build_cancel_is_cancelled_in_parallel_mode() {
    with_boolean_parallelism(BooleanParallelism::Parallel, || {
        let mut kernel = OcctKernel::new();
        let difference = perforation(&mut kernel);
        let control = OpControl::new();

        let (outcome, _) = kernel.execute_with_history_probed(
            &difference,
            &control,
            BreakProbe::CancelAfterPolls(1),
        );

        assert!(
            matches!(outcome, Err(GeometryError::Cancelled)),
            "a parallel Build cancelled at its first poll must answer Cancelled, never a \
             solid, got {outcome:?}"
        );
        kernel
            .execute_with_history(&difference)
            .expect("the kernel must stay healthy after a parallel cancel");
    });
}

#[test]
fn pattern_build_cancels_mid_fuse() {
    serially(|| {
        let mut kernel = OcctKernel::new();
        let pattern = hole_grid(&mut kernel);

        let (outcome, _) = kernel.execute_with_history_probed(
            &pattern,
            &OpControl::new(),
            BreakProbe::CancelAfterPolls(1),
        );

        assert!(
            matches!(outcome, Err(GeometryError::Cancelled)),
            "a pattern fuse cancelled at its first poll must answer Cancelled, got {outcome:?}"
        );
    });
}

/// How far below 1.0 an unwound Build's position may land: its scope
/// portions are summed in floating point.
const UNWOUND_ROUNDING: f64 = 1e-9;

#[test]
fn no_publication_once_the_break_latches() {
    serially(|| {
        let (polls, _) = observed_polls_and_volume();
        let mut kernel = OcctKernel::new();
        let difference = perforation(&mut kernel);
        let control = OpControl::new();

        let (outcome, _) = kernel.execute_with_history_probed(
            &difference,
            &control,
            BreakProbe::CancelAfterPolls(polls / 2),
        );
        assert!(matches!(outcome, Err(GeometryError::Cancelled)));

        // The cancelled Build's scopes close as it unwinds, driving its
        // position to 1.0 up to the rounding of summed scope portions; only a
        // publication after the latch could store that.
        let (_, last) = control
            .progress
            .latest()
            .expect("a Build cancelled halfway must have published before its break");
        assert!(
            1.0 - last.fraction > UNWOUND_ROUNDING,
            "nothing may publish once the break latched, but the last snapshot is {last:?}"
        );
    });
}
