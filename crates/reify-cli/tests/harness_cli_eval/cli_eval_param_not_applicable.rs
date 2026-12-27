//! CLI signals for trampoline-param-drop ζ
//! (docs/prds/v0_6/trampoline-param-drop-closure.md row B4, restated onto
//! `reify eval`): a `ModalOptions` param that has no effect on the lumped
//! `mechanism_modal_analysis` solve, set off its declared default, warns
//! `W_PARAM_NOT_APPLICABLE` naming the param and the trampoline, and the solve
//! still prints its first frequency. `ModalOptions()` solves silently, and a
//! non-zero `shift_frequency`, which the lumped path does not honor yet, is
//! refused naming its owner.
//!
//! The CLI prints no diagnostic codes beyond the message's own mnemonic, so
//! code identity is asserted in-process by the reify-eval trampoline tests and
//! `harness_mechanism`'s `mechanism_modal_param_not_applicable_e2e`.

use std::process::ExitStatus;

use crate::common;

const MODULE: &str = "mechanism_modal_param_not_applicable";

/// `examples/flexures/printer_z_compliant_mount.ri`'s Z carriage (0.5 kg on a
/// steel parallelogram flexure) with `options` as its `ModalOptions(...)`
/// argument.
fn carriage(options: &str) -> String {
    format!(
        r#"module {MODULE}

import std.dynamics
import std.flexures
import std.materials.fea
import std.modal.analysis
import std.si_units
import std.solver.elastic

structure MechanismParamNotApplicable {{
    let steel = Steel_AISI_1045()
    let z_flexure = prb_parallelogram_flexure(
        20mm, 5mm, 0.5mm, 10mm, steel, dir(0, 0, 1), point3(0mm, 0mm, 0mm))

    let m0 = mechanism()
    let carriage = body(m0, point_mass(0.5kg), z_flexure)

    let z_modal = mechanism_modal_analysis(carriage, {options})
    let f1 = first_frequency(z_modal)
}}
"#
    )
}

/// `reify eval` of the carriage with `options`, written as `<MODULE>.ri` into
/// a fresh tempdir.
fn eval_carriage(options: &str) -> (ExitStatus, String, String) {
    let dir = tempfile::tempdir().expect("a tempdir");
    let path = dir.path().join(format!("{MODULE}.ri"));
    std::fs::write(&path, carriage(options)).expect("the scene is written");
    common::run_subcommand("eval", &path.to_string_lossy())
}

/// The `MechanismParamNotApplicable.f1 = ` line of `stdout`.
fn f1_line(stdout: &str) -> &str {
    let cell = "MechanismParamNotApplicable.f1 = ";
    stdout
        .lines()
        .find(|line| line.starts_with(cell))
        .unwrap_or_else(|| panic!("the scene must evaluate to {cell}\nstdout: {stdout}"))
}

#[test]
fn eval_warns_inapplicable_params_and_still_solves() {
    let (status, stdout, stderr) = eval_carriage(
        "ModalOptions(element_order: ElementOrder.P2, tol: 0.0000001, max_iters: 50)",
    );
    assert_eq!(
        status.code(),
        Some(0),
        "a not-applicable param is advisory, so reify eval exits 0\nstdout: {stdout}\nstderr: {stderr}"
    );
    for name in [
        "W_PARAM_NOT_APPLICABLE",
        "ModalOptions.element_order",
        "ModalOptions.tol",
        "ModalOptions.max_iters",
        "modal::mechanism_modal",
    ] {
        assert!(
            stderr.contains(name),
            "stderr must name {name}\nstderr: {stderr}"
        );
    }
    let f1 = f1_line(&stdout);
    assert!(!f1.contains("undef"), "the solve completes: {f1}");
}

#[test]
fn eval_is_silent_at_the_declared_defaults() {
    let (status, stdout, stderr) = eval_carriage("ModalOptions()");
    assert_eq!(
        status.code(),
        Some(0),
        "reify eval must exit 0\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stderr.contains("W_PARAM_NOT_APPLICABLE"),
        "ModalOptions() departs from no declared default\nstderr: {stderr}"
    );
    let f1 = f1_line(&stdout);
    assert!(!f1.contains("undef"), "the solve completes: {f1}");
}

#[test]
fn eval_refuses_a_nonzero_shift_naming_its_owner() {
    let (status, stdout, stderr) = eval_carriage("ModalOptions(shift_frequency: 100Hz)");
    assert_eq!(
        status.code(),
        Some(1),
        "reify eval must exit 1\nstdout: {stdout}\nstderr: {stderr}"
    );
    for name in [
        "E_PARAM_NOT_HONORED",
        "ModalOptions.shift_frequency",
        "#7263",
    ] {
        assert!(
            stderr.contains(name),
            "stderr must name {name}\nstderr: {stderr}"
        );
    }
    let f1 = f1_line(&stdout);
    assert!(
        f1.contains("undef"),
        "a refused solve prints no first frequency: {f1}"
    );
}
