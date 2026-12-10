//! `reify build -o <path>`: the path's suffix selects the export format
//! through the shared `ExportFormat` vocabulary, or the build is refused.

use std::path::Path;
use std::process::ExitStatus;

use reify_ir::ExportFormat;

use crate::common;

/// Run `reify build <design> -o <output_path>`; return `(status, stdout, stderr)`.
fn run_build_to(design: &str, output_path: &Path) -> (ExitStatus, String, String) {
    common::run_with_args(&[
        "build",
        design,
        "-o",
        output_path.to_str().expect("temp path is not valid UTF-8"),
    ])
}

fn box_fixture() -> String {
    common::fixture_path("box_3mf.ri")
}

/// `.obj` names a real format, so the CLI hands it to the kernel, which
/// refuses it the way the GUI's `production_kernel_refuses_obj_and_writes_nothing`
/// observes through the same `engine.build`.
#[test]
fn build_to_obj_reaches_the_kernel_which_refuses_it_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let output_path = dir.path().join("out.obj");

    let (status, stdout, stderr) = run_build_to(&box_fixture(), &output_path);

    assert!(
        !status.success(),
        "an OBJ build must fail: no kernel writes OBJ\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !output_path.exists(),
        "a refused OBJ build must write nothing"
    );
    assert!(
        !stdout.contains("Wrote"),
        "stdout must not report a write, got: {stdout}"
    );
    assert!(
        stderr.contains("export error") && stderr.contains("export format: Obj"),
        "stderr must carry the kernel's OBJ refusal, got: {stderr}"
    );
    assert!(
        !stderr.contains("defaulting to STEP"),
        "an .obj path must not fall back to STEP, got: {stderr}"
    );
}

#[test]
fn build_to_a_suffix_no_format_has_is_refused_before_writing() {
    for name in ["out.dxf", "out"] {
        let dir = tempfile::tempdir().expect("failed to create temp dir");
        let output_path = dir.path().join(name);

        let (status, stdout, stderr) = run_build_to(&box_fixture(), &output_path);

        assert!(
            !status.success(),
            "-o {name} must be refused\nstdout: {stdout}\nstderr: {stderr}"
        );
        assert!(!output_path.exists(), "-o {name} must write nothing");
        let shown = output_path.to_str().expect("temp path is not valid UTF-8");
        assert!(
            stderr.contains(shown),
            "stderr must name the offending path {shown:?}, got: {stderr}"
        );
        for spelling in ExportFormat::all_spellings() {
            assert!(
                stderr.contains(&format!(".{spelling}")),
                "stderr must list accepted suffix .{spelling}, got: {stderr}"
            );
        }
    }
}

/// The suffix is checked before the design is read, so a typo costs no
/// compile or realization: a design that does not exist is never mentioned.
#[test]
fn an_unknown_suffix_is_refused_before_the_design_is_read() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let missing_design = dir.path().join("missing.ri");
    let output_path = dir.path().join("out.dxf");

    let (status, stdout, stderr) = run_build_to(
        missing_design
            .to_str()
            .expect("temp path is not valid UTF-8"),
        &output_path,
    );

    assert!(
        !status.success(),
        "-o out.dxf must be refused\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.contains(".step"),
        "stderr must carry the suffix refusal, got: {stderr}"
    );
    assert!(
        !stderr.contains("missing.ri"),
        "the design must not be read before the suffix is refused, got: {stderr}"
    );
}

#[test]
fn build_suffix_selects_the_format_it_spells_case_insensitively() {
    let cases: [(&str, &[u8]); 3] = [
        ("out.stp", b"ISO-10303-21"),
        ("OUT.STL", b"Reify binary STL"),
        ("out.3MF", b"PK\x03\x04"),
    ];
    for (name, magic) in cases {
        let dir = tempfile::tempdir().expect("failed to create temp dir");
        let output_path = dir.path().join(name);

        let (status, stdout, stderr) = run_build_to(&box_fixture(), &output_path);

        assert!(
            status.success(),
            "-o {name} should build; got exit {:?}\nstdout: {stdout}\nstderr: {stderr}",
            status.code()
        );
        let bytes = std::fs::read(&output_path).expect("failed to read output file");
        let head = &bytes[..bytes.len().min(32)];
        assert!(
            bytes.starts_with(magic),
            "-o {name} must start with {:?}, got leading bytes {:?}",
            String::from_utf8_lossy(magic),
            String::from_utf8_lossy(head)
        );
    }
}
