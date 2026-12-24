//! End-to-end signal for leaf γ (#7260) of
//! `docs/prds/v0_6/shift-invert-eigensolve.md`: the buckling trampoline honors
//! `BucklingOptions.sigma` (a dimensionless load multiplier, applied with no
//! unit conversion), and SAYS SO when the shifted result is a window rather
//! than the bottom of the spectrum.
//!
//! The vehicle is the committed fixture PAIR
//! `tests/prd-gate/fixtures/shift_invert_buckling_{unshifted,shifted}.ri`, whose
//! MODELS are identical except for their `sigma:` literal. So the primary
//! assertion is a MODE-SET DIFFERENCE between two files that differ in exactly
//! one number, not "a warning stopped firing" (PRD §G2). That premise is
//! ENFORCED by assertion (0), and every later assertion is a comparison that
//! means nothing without it.
//!
//! Both solves run shift-invert Lanczos (n_indep 3806; the fixture headers give
//! the arithmetic), so the dense QZ fallback is never what is being tested.
//!
//! Every band below is set against a debug `reify eval` measurement of these
//! two files on 2026-12-10, recorded in each fixture's header.

#[path = "common/fixture_pair.rs"]
mod fixture_pair;

use reify_core::{Diagnostic, DiagnosticCode, Severity, ValueCellId};
use reify_ir::Value;
use reify_test_support::{make_simple_engine, bootstrap_parse_and_compile_with_stdlib};

fn unshifted_source() -> &'static str {
    include_str!("../../../tests/prd-gate/fixtures/shift_invert_buckling_unshifted.ri")
}

fn shifted_source() -> &'static str {
    include_str!("../../../tests/prd-gate/fixtures/shift_invert_buckling_shifted.ri")
}

/// The shifted fixture's `sigma:` literal, transcribed from
/// `shift_invert_buckling_shifted.ri` exactly once.
const SIGMA: f64 = 1300.0;

/// The two eigenvalue cells, the convergence cell and every diagnostic produced
/// by evaluating one fixture.
struct BucklingRun {
    lam0: f64,
    lam1: f64,
    converged: bool,
    diagnostics: Vec<Diagnostic>,
}

impl BucklingRun {
    fn eigenvalues(&self) -> [f64; 2] {
        [self.lam0, self.lam1]
    }

    fn with_code(&self, code: DiagnosticCode) -> Vec<&Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.code == Some(code))
            .collect()
    }
}

/// Compile + eval one fixture and collect its `lam0`/`lam1`/`conv` cells and
/// diagnostics.
fn run_buckling_fixture(source: &str, structure: &str) -> BucklingRun {
    let compiled = bootstrap_parse_and_compile_with_stdlib(source);

    let mut engine = make_simple_engine();
    reify_eval::compute_targets::register_compute_fns(&mut engine);

    let eval_result = engine.eval(&compiled);

    let cell = |name: &str| {
        eval_result
            .values
            .get(&ValueCellId::new(structure, name))
            .unwrap_or_else(|| panic!("cell {structure}.{name} not found in eval result"))
            .clone()
    };
    let eigenvalue = |name: &str| match cell(name) {
        Value::Real(lam) => lam,
        other => panic!("{structure}.{name} must be a Real eigenvalue, got {other:?}"),
    };
    let converged = match cell("conv") {
        Value::Bool(b) => b,
        other => panic!("{structure}.conv must be a Bool, got {other:?}"),
    };

    BucklingRun {
        lam0: eigenvalue("lam0"),
        lam1: eigenvalue("lam1"),
        converged,
        diagnostics: eval_result.diagnostics.clone(),
    }
}

/// Leaf γ's end-to-end deliverable, asserted over the committed fixture pair.
///
/// Both files in one test because the load-bearing claim is a COMPARISON.
///
/// NOT release-gated: MEASURED, the whole test (both 3806-DOF evals) finishes
/// in 3.5 s in a debug build (2.4 s on the pre-wiring branch).
#[test]
fn shift_changes_the_buckling_mode_set_and_warns_once() {
    // (0) THE PREMISE: the pair differs in exactly the one literal under test.
    fixture_pair::assert_fixtures_differ_only_in("sigma:", unshifted_source(), shifted_source());

    let unshifted = run_buckling_fixture(unshifted_source(), "ShiftInvertBucklingUnshifted");
    let shifted = run_buckling_fixture(shifted_source(), "ShiftInvertBucklingShifted");

    // (1) MODE-SET DIFFERENCE — the signal. Measured unshifted max 773.93 and
    //     shifted min 1095.33: ratio 1.4153, so the 1.2 floor has ~15% headroom.
    let max_unshifted = unshifted.lam0.max(unshifted.lam1);
    let min_shifted = shifted.lam0.min(shifted.lam1);
    assert!(
        min_shifted > 1.2 * max_unshifted,
        "the shifted solve must return a DIFFERENT mode set: min(shifted) = {min_shifted} \
         must exceed 1.2 · max(unshifted) = {}; shifted = {:?}, unshifted = {:?}",
        1.2 * max_unshifted,
        shifted.eigenvalues(),
        unshifted.eigenvalues(),
    );

    // (2) CLUSTERING — every shifted eigenvalue is nearer σ than every unshifted
    //     one: measured distances {204.67, 177.24} against {777.75, 526.07}.
    for lam_s in shifted.eigenvalues() {
        for lam_u in unshifted.eigenvalues() {
            assert!(
                (lam_s - SIGMA).abs() < (lam_u - SIGMA).abs(),
                "shifted λ = {lam_s} must be nearer sigma = {SIGMA} than unshifted λ = {lam_u}",
            );
        }
    }

    // (3) CONVERGED — since #7602, `converged` means every returned pair passed
    //     the post-solve residual check, so a spurious Lanczos value fails here.
    assert!(
        shifted.converged,
        "the shifted solve must converge (residual-checked)"
    );

    // (4) ONE WINDOW WARNING on the shifted run, naming the σ applied; none on
    //     the control. Keyed on code and prefix; the prose between is free.
    let skipped = shifted.with_code(DiagnosticCode::ShiftSkippedModes);
    let [warning] = skipped.as_slice() else {
        panic!(
            "the shifted run must carry EXACTLY ONE ShiftSkippedModes diagnostic, got {skipped:?}; \
             all diagnostics: {:?}",
            shifted.diagnostics,
        );
    };
    assert_eq!(warning.severity, Severity::Warning);
    assert!(
        warning.message.starts_with("W_ShiftSkippedModes:"),
        "message must carry the canonical prefix, got: {}",
        warning.message,
    );
    assert!(
        warning.message.contains(&SIGMA.to_string()),
        "the warning must NAME the sigma applied ({SIGMA}), got: {}",
        warning.message,
    );
    assert!(
        unshifted
            .with_code(DiagnosticCode::ShiftSkippedModes)
            .is_empty(),
        "the unshifted run must carry NO ShiftSkippedModes diagnostic, got: {:?}",
        unshifted.with_code(DiagnosticCode::ShiftSkippedModes),
    );

    // (5) NOT CLAIMED UN-HONORED: sigma is honored, so the not-yet-honored
    //     warning would be a false message on either run.
    for (label, run) in [("unshifted", &unshifted), ("shifted", &shifted)] {
        assert!(
            run.with_code(DiagnosticCode::BucklingOptionUnsupported)
                .is_empty(),
            "{label}: sigma is honored, so no BucklingOptionUnsupported, got: {:?}",
            run.with_code(DiagnosticCode::BucklingOptionUnsupported),
        );
    }

    // (6) ZERO Error diagnostics on either run. This is `cmd_eval`'s exit
    //     predicate (the general severity fold), so `reify eval` exits 0 on a
    //     legitimate window inspection.
    for (label, run) in [("unshifted", &unshifted), ("shifted", &shifted)] {
        let errors: Vec<_> = run
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert!(
            errors.is_empty(),
            "{label}: expected ZERO Error diagnostics, got: {errors:?}"
        );
    }
}
