//! `reify check` takes every `std.*` module from the embedded stdlib, through
//! the ordinary module DAG (stdlib-namespace boundary #9, NS-M1; κ #5503 and
//! η #5500). An unknown std path fails like a missing user module, a known
//! one resolves, and a stdlib directory on disk is never read.

use std::fs;
use std::path::Path;

use crate::common;

const NONEXISTENT_STD_IMPORT: &str = "tests/prd-gate/fixtures/stdlib_ns_std_nonexistent_import.ri";
const STD_UNITS_IMPORT: &str = "tests/prd-gate/fixtures/stdlib_units_import_resolves.ri";

/// The workspace-relative `rel`, which must exist so that no assertion over a
/// check of it can pass vacuously.
fn workspace_path(rel: &str) -> String {
    let path = common::workspace_root().join(rel);
    assert!(
        path.exists(),
        "{rel} is missing; if it was renamed or relocated, update this module's const"
    );
    path.to_string_lossy().into_owned()
}

fn error_lines(stderr: &str) -> Vec<&str> {
    stderr
        .lines()
        .filter(|line| line.starts_with("error:"))
        .collect()
}

#[test]
fn check_std_nonexistent_import_fixture_fails_naming_the_module() {
    let (status, stdout, stderr) =
        common::run_with_args(&["check", &workspace_path(NONEXISTENT_STD_IMPORT)]);

    assert!(
        !status.success(),
        "an unknown std module must fail the check.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        error_lines(&stderr)
            .iter()
            .any(|line| line.contains("unknown std module 'std.nonexistent'")),
        "stderr must carry the unknown-std-module error.\nstderr: {stderr}"
    );
}

#[test]
fn check_std_units_import_fixture_exits_zero() {
    let (status, stdout, stderr) =
        common::run_with_args(&["check", &workspace_path(STD_UNITS_IMPORT)]);

    assert!(
        status.success(),
        "`import std.units` must resolve.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(error_lines(&stderr), Vec::<&str>::new(), "stderr: {stderr}");
}

#[test]
fn check_ignores_stdlib_directories_on_disk() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let unparseable = "pub structure def {{{ not reify\n";
    for stdlib_dir in ["stdlib", "std", "crates/reify-compiler/stdlib"] {
        write(&dir.path().join(stdlib_dir), "units.ri", unparseable);
    }
    let main = write(
        dir.path(),
        "main.ri",
        "module main\nimport std.units\nstructure def S {\n    param w : Length = 2m\n}\n",
    );

    let (status, stdout, stderr) = common::run_with_args(&["check", &main]);

    assert!(
        status.success(),
        "std.units comes from the embedded stdlib, never the disk.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(error_lines(&stderr), Vec::<&str>::new(), "stderr: {stderr}");
    assert!(
        !stderr.contains("units.ri"),
        "no on-disk stdlib file may be read.\nstderr: {stderr}"
    );
}

fn write(dir: &Path, name: &str, source: &str) -> String {
    fs::create_dir_all(dir).expect("create fixture dir");
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path.to_string_lossy().into_owned()
}
