//! CLI signals for trampoline-param-drop δ
//! (docs/prds/v0_6/trampoline-param-drop-closure.md, restated onto
//! `reify eval`): on a `solve_buckling_load_cases` sweep a `LoadCase` that
//! sets `options` (an `ElasticOptions`, which no buckling solve reads) still
//! solves but warns, naming the case, that the param has no effect on
//! `solver::buckling_multi_case`; a case leaving it at its default `none` is
//! silent; and a shared `BucklingOptions` param the trampoline declares but
//! does not honor yet, set off its default, fails the sweep naming the param
//! and the live task that owns honoring it.
//!
//! The CLI prints no diagnostic codes beyond the message's own mnemonic, so
//! code identity is asserted in-process by the reify-eval trampoline tests.

use std::process::ExitStatus;

use crate::common;

const MODULE: &str = "buckling_multi_case_options";

/// A short column (cheap under a debug build) swept as one `LoadCase` whose
/// `options:` argument line is `case_options` (empty for none), with
/// `buckling_options` as the shared `BucklingOptions(...)` argument. The
/// support names a box face, which every support decode accepts.
fn column(case_options: &str, buckling_options: &str) -> String {
    format!(
        r#"module {MODULE}

import std.fea.multi_case
import std.materials.fea
import std.si_units
import std.solver.buckling
import std.solver.elastic

structure BucklingMultiCaseOptions {{
    param length : Length = 40mm
    param width  : Length = 20mm
    param height : Length = 20mm

    let material = Steel_AISI_1045()
    let case_a = LoadCase(
        name:     "a",
        loads:    [PointLoad(point: vertex(body, "top"), force: 1000.0N)],
        supports: [FixedSupport(target: face(body, "z_min"))],
        {case_options}
    )

    let result = solve_buckling_load_cases(
        material, length, width, height, [case_a], {buckling_options}
    )
    let body = box(length, width, height)
}}
"#
    )
}

/// `reify eval` of the column, written as `<MODULE>.ri` into a fresh tempdir.
fn eval_column(case_options: &str, buckling_options: &str) -> (ExitStatus, String, String) {
    let dir = tempfile::tempdir().expect("a tempdir");
    let path = dir.path().join(format!("{MODULE}.ri"));
    std::fs::write(&path, column(case_options, buckling_options)).expect("the scene is written");
    common::run_subcommand("eval", &path.to_string_lossy())
}

/// Case "a" solved, as the result line prints it. A bare `BucklingResult`
/// would also match the enclosing `MultiCaseBucklingResult` of a refused
/// sweep, which holds no case.
const SOLVED_CASE: &str = r#""a": BucklingResult"#;

/// The `BucklingMultiCaseOptions.result = ` line of `stdout`.
fn result_line(stdout: &str) -> &str {
    let cell = "BucklingMultiCaseOptions.result = ";
    stdout
        .lines()
        .find(|line| line.starts_with(cell))
        .unwrap_or_else(|| panic!("the scene must evaluate to {cell}\nstdout: {stdout}"))
}

#[test]
fn eval_warns_that_a_case_options_has_no_effect_on_a_buckling_sweep() {
    let (status, stdout, stderr) = eval_column(
        "options:  ElasticOptions(max_iter: 5),",
        "BucklingOptions(n_modes: 1)",
    );
    assert_eq!(
        status.code(),
        Some(0),
        "reify eval must exit 0\nstdout: {stdout}\nstderr: {stderr}"
    );
    for name in [
        "W_PARAM_NOT_APPLICABLE",
        "LoadCase.options",
        "solver::buckling_multi_case",
        r#"(in LoadCase "a")"#,
    ] {
        assert!(
            stderr.contains(name),
            "stderr must name {name}\nstderr: {stderr}"
        );
    }
    let result = result_line(&stdout);
    assert!(
        result.contains(SOLVED_CASE),
        "the case still solves and prints its BucklingResult: {result}"
    );
}

#[test]
fn eval_is_silent_when_no_case_sets_options() {
    let (status, stdout, stderr) = eval_column("", "BucklingOptions(n_modes: 1)");
    assert_eq!(
        status.code(),
        Some(0),
        "reify eval must exit 0\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stderr.contains("W_PARAM_NOT_APPLICABLE"),
        "a case leaving options at its default none is silent\nstderr: {stderr}"
    );
    let result = result_line(&stdout);
    assert!(
        result.contains(SOLVED_CASE),
        "the case solves and prints its BucklingResult: {result}"
    );
}

#[test]
fn eval_refuses_an_unhonored_buckling_mode_naming_its_owner() {
    let (status, stdout, stderr) = eval_column("", r#"BucklingOptions(n_modes: 1, mode: "dense")"#);
    assert_eq!(
        status.code(),
        Some(1),
        "reify eval must exit 1\nstdout: {stdout}\nstderr: {stderr}"
    );
    for name in ["E_PARAM_NOT_HONORED", "BucklingOptions.mode", "#7179"] {
        assert!(
            stderr.contains(name),
            "stderr must name {name}\nstderr: {stderr}"
        );
    }
    let result = result_line(&stdout);
    assert!(
        !result.contains(SOLVED_CASE),
        "a refused sweep prints no solved BucklingResult: {result}"
    );
}
