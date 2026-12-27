//! Author-surface gate for `mechanism_modal_analysis`'s INV-PD-1 C1
//! declaration (docs/prds/v0_6/trampoline-param-drop-closure.md, leaf ζ).
//!
//! ## What this pins
//!
//! The lumped generalized-coordinate model has no finite elements and is
//! solved by the dense direct eigensolver, so `ModalOptions.element_order`,
//! `tol` and `max_iters` cannot change its result. Setting one off its
//! declared default is not dropped silently: each draws one coded
//! `W_PARAM_NOT_APPLICABLE` warning naming the param and
//! `modal::mechanism_modal`, the solve still completes, and the first-mode
//! frequency is the one the declared defaults give. `ModalOptions()` stays
//! silent.
//!
//! Every run asserts that `f1` resolves to a number, so a misspelled callable,
//! which the omega fallback accepts without a diagnostic, cannot read green.
//!
//! Compiled through the check-faithful rung (`reify check`'s strict program
//! compile) and evaluated as `reify eval` does: `Engine::load` of the
//! compiled program, then `Engine::eval`.

use reify_core::{Diagnostic, DiagnosticCode, Severity, ValueCellId};
use reify_eval::compute_targets::register_compute_fns;
use reify_ir::Value;
use reify_test_support::check_faithful::check_source_as;
use reify_test_support::make_simple_engine;

use crate::numeric_cell::as_f64;

const MODULE: &str = "mechanism_modal_param_not_applicable";
const PROBE: &str = "MechanismParamNotApplicableProbe";

/// The `mechanism_modal_shift_unsupported_e2e.rs` probe (0.5 kg carriage on a
/// steel parallelogram flexure) with `options` as its `ModalOptions`.
fn source(options: &str) -> String {
    format!(
        r#"module {MODULE}

import std.dynamics
import std.flexures
import std.materials.fea
import std.modal.analysis
import std.solver.elastic

structure def {PROBE} {{
    let steel = Steel_AISI_1045()
    let z_carriage_mass = 0.5kg

    let z_flexure = prb_parallelogram_flexure(
        20mm, 5mm, 0.5mm, 10mm, steel, dir(0, 0, 1), point3(0mm, 0mm, 0mm))

    let m0 = mechanism()
    let carriage = body(m0, point_mass(z_carriage_mass), z_flexure)

    let z_modal = mechanism_modal_analysis(carriage, {options})
    let f1 = first_frequency(z_modal)
}}
"#
    )
}

/// The first-mode frequency and every eval diagnostic of one probe.
struct ProbeRun {
    f1: f64,
    diagnostics: Vec<Diagnostic>,
}

impl ProbeRun {
    fn coded(&self, code: DiagnosticCode) -> Vec<&Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.code == Some(code))
            .collect()
    }
}

fn run(options: &str) -> ProbeRun {
    let check = check_source_as(MODULE, &source(options));
    assert!(
        check.errors().is_empty(),
        "{options}: the probe must compile with no error-severity diagnostics, got:\n{:#?}",
        check.errors()
    );
    let program = check
        .program
        .unwrap_or_else(|| panic!("{options}: the probe must parse"));
    let mut engine = make_simple_engine();
    register_compute_fns(&mut engine);
    let compiled = engine.load(program);
    let result = engine.eval(&compiled);
    let f1 = match result.values.get(&ValueCellId::new(PROBE, "f1")) {
        Some(Value::Undef) | None => panic!(
            "{options}: {PROBE}.f1 must resolve to a number; diagnostics: {:#?}",
            result.diagnostics
        ),
        Some(value) => as_f64(value),
    };
    ProbeRun {
        f1,
        diagnostics: result.diagnostics.clone(),
    }
}

/// `element_order`, `tol` and `max_iters` off their declared defaults each
/// warn once, and the lumped first-mode frequency is the defaults' one.
#[test]
fn inapplicable_modal_options_warn_and_leave_the_first_frequency_unchanged() {
    let defaults = run("ModalOptions()");
    let spelled =
        run("ModalOptions(element_order: ElementOrder.P2, tol: 0.0000001, max_iters: 50)");

    let warnings = spelled.coded(DiagnosticCode::ParamNotApplicable);
    assert_eq!(
        warnings.len(),
        3,
        "one W_PARAM_NOT_APPLICABLE per inapplicable param, got: {:#?}",
        spelled.diagnostics
    );
    for param in ["element_order", "tol", "max_iters"] {
        let path = format!("ModalOptions.{param} = ");
        let naming: Vec<_> = warnings
            .iter()
            .filter(|w| w.message.contains(&path))
            .collect();
        let [warning] = naming.as_slice() else {
            panic!("exactly one warning must name {path:?}, got: {warnings:#?}");
        };
        assert_eq!(warning.severity, Severity::Warning, "{warning:?}");
        assert!(
            warning.message.contains("modal::mechanism_modal"),
            "the warning must name the trampoline: {}",
            warning.message
        );
    }

    let errors: Vec<_> = spelled
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "a not-applicable param is advisory: {errors:#?}"
    );

    assert_eq!(
        spelled.f1.to_bits(),
        defaults.f1.to_bits(),
        "element_order / tol / max_iters cannot change the lumped result: {} vs {}",
        spelled.f1,
        defaults.f1
    );
}

/// `ModalOptions()` departs from no declared default, so it draws neither
/// C2 diagnostic.
#[test]
fn modal_options_at_the_declared_defaults_are_silent() {
    let defaults = run("ModalOptions()");
    for code in [
        DiagnosticCode::ParamNotApplicable,
        DiagnosticCode::ParamNotHonored,
    ] {
        assert!(
            defaults.coded(code).is_empty(),
            "ModalOptions() must draw no {code:?}, got: {:#?}",
            defaults.coded(code)
        );
    }
    assert!(defaults.f1 > 0.0, "f1 = {}", defaults.f1);
}
