//! Author-surface gate for a non-zero `shift_frequency` on
//! `mechanism_modal_analysis`.
//!
//! ## What this pins
//!
//! `ModalOptions.shift_frequency` is HONORED by the FEA `modal_analysis` path
//! (#7261), but the lumped generalized-coordinate path (`run_mechanism_modal`
//! in `crates/reify-eval/src/modal_ops.rs`) always returns its lowest modes.
//! Under C1/C2 of docs/prds/v0_6/trampoline-param-drop-closure.md the lumped
//! path's declaration lists the shift as ignored, owned by #7263, so a
//! non-zero shift is refused as `E_PARAM_NOT_HONORED` naming that owner and
//! no frequency is reported. That refusal replaces #6097's lumped-path shift
//! warning, which let the solve fall back to the lowest modes.
//! The default `0Hz` departs from nothing and solves. An unresolved shift
//! leaves the solve unresolved: `Undef` in, `Undef` out.
//!
//! The refusal lives ONLY on the lumped path. Its negative half — the FEA path
//! never claims an honored shift is un-honored — is pinned in
//! `crates/reify-eval-fea-tests/tests/shift_invert_modal_e2e.rs`.
//!
//! Inlined `.ri` rather than a committed fixture, for the reason
//! `mechanism_modal_damping_e2e.rs`'s header records.

use reify_core::{DiagnosticCode, Severity, ValueCellId};
use reify_eval::compute_targets::register_compute_fns;
use reify_ir::Value;
use reify_test_support::{errors_only, make_simple_engine, bootstrap_parse_and_compile_with_stdlib};

use crate::numeric_cell::as_f64;

/// The `mechanism_modal_damping_e2e.rs` probe (0.5 kg carriage on a steel
/// parallelogram flexure), undamped, with `shift` as the `shift_frequency:`
/// expression. `unbound_shift` is a `Frequency` no one binds.
fn source(shift: &str) -> String {
    format!(
        r#"
structure def MechanismShiftProbe {{
    param unbound_shift : Frequency

    let steel = Steel_AISI_1045()
    let z_carriage_mass = 0.5kg

    let z_flexure = prb_parallelogram_flexure(
        20mm, 5mm, 0.5mm, 10mm, steel, dir(0, 0, 1), point3(0mm, 0mm, 0mm))

    let m0 = mechanism()
    let carriage = body(m0, point_mass(z_carriage_mass), z_flexure)

    let opts = ModalOptions(
        n_modes: 1,
        boundary_conditions: [],
        damping: NoDamping(),
        shift_frequency: {shift},
        tol: 0.000000001,
        max_iters: 200,
        reference_direction: dir(0.0, 0.0, 1.0),
        element_order: ElementOrder.P2
    )

    let z_modal = mechanism_modal_analysis(carriage, opts)
    let f1 = first_frequency(z_modal)
}}
"#
    )
}

/// The first-mode frequency, `None` when it does not resolve to a number,
/// and every eval diagnostic for one shift expression.
struct ShiftRun {
    f1: Option<f64>,
    diagnostics: Vec<reify_core::Diagnostic>,
}

impl ShiftRun {
    fn not_honored(&self) -> Vec<&reify_core::Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.code == Some(DiagnosticCode::ParamNotHonored))
            .collect()
    }
}

fn run(shift: &str) -> ShiftRun {
    let compiled = bootstrap_parse_and_compile_with_stdlib(&source(shift));
    assert!(
        errors_only(&compiled).is_empty(),
        "shift_frequency: {shift}: the probe must compile with no error-severity \
         diagnostics, got:\n{:#?}",
        errors_only(&compiled)
    );
    let mut engine = make_simple_engine();
    register_compute_fns(&mut engine);
    let eval_result = engine.eval(&compiled);
    let f1 = match eval_result
        .values
        .get(&ValueCellId::new("MechanismShiftProbe", "f1"))
    {
        None | Some(Value::Undef) => None,
        Some(value) => Some(as_f64(value)),
    };
    ShiftRun {
        f1,
        diagnostics: eval_result.diagnostics.clone(),
    }
}

/// A non-zero `shift_frequency` on the lumped path is refused, naming the
/// param and its owner, and reports no frequency; the default `0Hz` is not a
/// departure and solves.
#[test]
fn mechanism_modal_nonzero_shift_frequency_is_refused_naming_its_owner() {
    let unshifted = run("0Hz");
    let shifted = run("100Hz");

    // (a) exactly one coded, cited Error naming the param and the owner.
    let refusals = shifted.not_honored();
    let [refusal] = refusals.as_slice() else {
        panic!(
            "a non-zero shift_frequency on the lumped path must carry EXACTLY ONE \
             ParamNotHonored diagnostic; all diagnostics: {:#?}",
            shifted.diagnostics
        );
    };
    assert_eq!(refusal.severity, Severity::Error, "got {refusal:?}");
    assert!(
        refusal.message.starts_with("E_PARAM_NOT_HONORED:"),
        "got: {}",
        refusal.message
    );
    for token in ["ModalOptions.shift_frequency", "#7263"] {
        assert!(
            refusal.message.contains(token),
            "the refusal must contain {token:?}, got: {}",
            refusal.message
        );
    }

    // (b) a refused solve reports no frequency.
    assert_eq!(
        shifted.f1, None,
        "a refused solve must not report a first frequency"
    );

    // (c) the default is not a departure: no refusal, and the solve completes.
    assert!(
        unshifted.not_honored().is_empty(),
        "shift_frequency: 0Hz must not be refused, got: {:#?}",
        unshifted.not_honored()
    );
    assert!(
        unshifted.f1.is_some(),
        "shift_frequency: 0Hz must solve to a number; diagnostics: {:#?}",
        unshifted.diagnostics
    );
}

/// An unbound `shift_frequency` leaves the first frequency unresolved rather
/// than reporting the unshifted one, and is not refused: the shift is
/// undetermined, not departed. The `0Hz` control carries the same unbound
/// param, so the unresolved frequency comes from the shift.
#[test]
fn mechanism_modal_unresolved_shift_frequency_leaves_f1_unresolved() {
    let unresolved = run("unbound_shift");
    let unshifted = run("0Hz");

    assert_eq!(
        unresolved.f1, None,
        "an unresolved shift must not report a first frequency"
    );
    assert!(
        unresolved.not_honored().is_empty(),
        "an unresolved shift must not be refused, got: {:#?}",
        unresolved.not_honored()
    );
    assert!(
        unshifted.f1.is_some(),
        "shift_frequency: 0Hz must solve to a number; diagnostics: {:#?}",
        unshifted.diagnostics
    );
}
