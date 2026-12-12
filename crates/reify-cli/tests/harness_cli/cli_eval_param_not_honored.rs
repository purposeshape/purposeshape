//! CLI signals for trampoline-param-drop α
//! (docs/prds/v0_6/trampoline-param-drop-closure.md rows B2/B3, restated onto
//! `reify eval`): an `ElasticOptions` param `solver::elastic_static` declares
//! but does not honor yet, set off its declared default, fails the solve
//! naming the param and the live task that owns honoring it, and no solved
//! result is printed; the same param spelled at its default solves silently.
//!
//! The CLI prints no diagnostic codes beyond the message's own mnemonic, so
//! code identity is asserted in-process by the reify-eval trampoline tests.

use std::process::ExitStatus;

use crate::common;

const MODULE: &str = "elastic_param_not_honored";

/// `examples/fea_cantilever_smoke.ri`'s cantilever with `options` as its
/// `ElasticOptions(...)` argument.
fn cantilever(options: &str) -> String {
    format!(
        r#"module {MODULE}

import std.fea.multi_case
import std.materials.fea
import std.si_units
import std.solver.elastic

structure ElasticParamNotHonored {{
    param length : Length = 1000mm
    param width  : Length = 100mm
    param height : Length = 100mm

    let material = Steel_AISI_1045()
    let tip_load = PointLoad(point: vertex(body, "tip"), force: 1000.0N)
    let mount    = FixedSupport(target: face(body, "root"))

    let result = solve_elastic_static(
        material, length, width, height, [tip_load], [mount], {options}
    )
    let body = box(length, width, height)
}}
"#
    )
}

/// `reify eval` of the cantilever with `options`, written as `<MODULE>.ri`
/// into a fresh tempdir.
fn eval_cantilever(options: &str) -> (ExitStatus, String, String) {
    let dir = tempfile::tempdir().expect("a tempdir");
    let path = dir.path().join(format!("{MODULE}.ri"));
    std::fs::write(&path, cantilever(options)).expect("the scene is written");
    common::run_subcommand("eval", &path.to_string_lossy())
}

/// The `ElasticParamNotHonored.result = ` line of `stdout`.
fn result_line(stdout: &str) -> &str {
    let cell = "ElasticParamNotHonored.result = ";
    stdout
        .lines()
        .find(|line| line.starts_with(cell))
        .unwrap_or_else(|| panic!("the scene must evaluate to {cell}\nstdout: {stdout}"))
}

#[test]
fn eval_refuses_force_tet_naming_its_owner() {
    let (status, stdout, stderr) = eval_cantilever("ElasticOptions(force_tet: true)");
    assert_eq!(
        status.code(),
        Some(1),
        "reify eval must exit 1\nstdout: {stdout}\nstderr: {stderr}"
    );
    for name in ["E_PARAM_NOT_HONORED", "ElasticOptions.force_tet", "#4746"] {
        assert!(
            stderr.contains(name),
            "stderr must name {name}\nstderr: {stderr}"
        );
    }
    let result = result_line(&stdout);
    assert!(
        !result.contains("displacement:"),
        "a refused solve prints no solved displacement: {result}"
    );
}

#[test]
fn eval_is_silent_when_force_tet_is_spelled_at_its_default() {
    let (status, stdout, stderr) = eval_cantilever("ElasticOptions(force_tet: false)");
    assert_eq!(
        status.code(),
        Some(0),
        "reify eval must exit 0\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stderr.contains("E_PARAM_NOT_HONORED"),
        "a param spelled at its default is silent\nstderr: {stderr}"
    );
    let result = result_line(&stdout);
    assert!(
        result.contains("displacement:"),
        "the solve completes and prints its displacement: {result}"
    );
}
