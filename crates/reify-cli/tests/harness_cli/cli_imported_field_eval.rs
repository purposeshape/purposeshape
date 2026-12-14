//! CLI smoke tests for the `imported` field source (task 4537).
//!
//! # Test groups
//!
//! 1. **Compile/structure gate** (`openvdb_stress_example_compiles_and_has_expected_shape`) —
//!    cfg-independent: reads `examples/imported_field/openvdb_stress.ri` from disk,
//!    compiles it with stdlib, and asserts zero Severity::Error diagnostics, exactly
//!    one field named `fea_stress` with an Imported source, and a StressProbe structure
//!    binding `s_inside`, `s_surface`, and `s_outside`. RED until the example file exists.
//!
//! 2. **CLI sample-print smoke** (`openvdb_stress_cli_eval_prints_sampled_values`) —
//!    `cfg(has_openvdb)`: copies the example next to a generated cube-SDF fixture
//!    in a tempdir and runs `reify eval` from the design's own directory and from
//!    a sibling one. The relative `fixtures/sample.vdb` resolves against the .ri
//!    file's directory (task #10543), so both runs exit 0 and print the same
//!    scalars, with the correct SDF-sign property.
//!
//! 3. **Missing-fixture diagnostic**
//!    (`openvdb_stress_missing_fixture_names_the_resolved_absolute_path`) —
//!    without the fixture, `reify eval` exits non-zero and its diagnostic names
//!    the resolved absolute path, not the literal.

// ── Test 1: Compile/structure gate (cfg-independent) ─────────────────────────

use crate::common;

use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use reify_compiler::CompiledFieldSource;
use reify_test_support::{compile_source_with_stdlib, errors_only};

/// Read the shipped example from disk, compile it, and assert structural invariants.
///
/// RED until `examples/imported_field/openvdb_stress.ri` is created (step-2).
#[test]
fn openvdb_stress_example_compiles_and_has_expected_shape() {
    let example_path = common::example_path("imported_field/openvdb_stress.ri");

    assert!(
        std::path::Path::new(&example_path).exists(),
        "example file not found at {}; create examples/imported_field/openvdb_stress.ri (step-2)",
        example_path
    );

    let source = std::fs::read_to_string(&example_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {}", example_path, e));

    let compiled = compile_source_with_stdlib(&source);

    // Zero Severity::Error diagnostics (no FieldImportedV02, no parse/compile errors).
    let errors = errors_only(&compiled);
    assert!(
        errors.is_empty(),
        "expected no Severity::Error diagnostics; got: {:?}",
        errors
            .iter()
            .map(|d| (d.severity, d.code, &d.message))
            .collect::<Vec<_>>()
    );

    // Exactly one compiled field named `fea_stress` with an Imported source.
    let field = compiled
        .fields
        .iter()
        .find(|f| f.name == "fea_stress")
        .expect("expected a field named 'fea_stress' in compiled module");
    assert!(
        matches!(field.source, CompiledFieldSource::Imported { .. }),
        "expected CompiledFieldSource::Imported for fea_stress, got {:?}",
        field.source
    );

    // StressProbe structure must exist and bind the three probe cells.
    let stress_probe = compiled
        .templates
        .iter()
        .find(|t| t.name == "StressProbe")
        .expect("expected a structure named 'StressProbe' in compiled module");

    for cell_name in ["s_inside", "s_surface", "s_outside"] {
        assert!(
            stress_probe.value_cells.iter().any(|c| c.id.member == cell_name),
            "StressProbe is missing value cell '{}'",
            cell_name
        );
    }
}

// ── Shared staging for the CLI runs ──────────────────────────────────────────

/// Copy the shipped example into `<root>/design/` and create an empty
/// `<root>/elsewhere/`. Returns the design directory.
fn stage_example(root: &Path) -> PathBuf {
    let design = root.join("design");
    std::fs::create_dir_all(&design).expect("create design/");
    std::fs::create_dir_all(root.join("elsewhere")).expect("create elsewhere/");
    std::fs::copy(
        common::example_path("imported_field/openvdb_stress.ri"),
        design.join("openvdb_stress.ri"),
    )
    .expect("copy openvdb_stress.ri into the tempdir");
    design
}

/// `reify eval <design>` run from `cwd` with a fresh cache dir and sandbox.
fn eval_from(cwd: &Path, design: &str) -> (ExitStatus, String, String) {
    let cache = tempfile::tempdir().expect("cache tempdir");
    let sandbox = tempfile::tempdir().expect("sandbox tempdir");
    let out = common::cache_eval_command(Path::new(design), cache.path(), sandbox.path())
        .current_dir(cwd)
        .output()
        .expect("spawn reify eval");
    (
        out.status,
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

// ── Test 2: CLI smoke (cfg(has_openvdb)) ──────────────────────────────────────

/// Generate a cube-SDF .vdb fixture beside a copy of the example and run
/// `reify eval` from the design directory and from a sibling directory. Both
/// must exit 0 and print the same scalars, with the correct SDF sign.
///
/// Probe coordinates match the cube SDF generated by `realize_voxel_from_mesh`
/// (half-extent 1.0, voxel_size 0.1, half_width 3.0) and are validated by
/// `imported_field_e2e.rs` G2#3:
///   - x = 0.85 → inside face → SDF < 0
///   - x = 1.15 → outside face → SDF > 0
///   - x = 1.00 → surface → near zero / within narrow band
#[cfg(has_openvdb)]
#[test]
fn openvdb_stress_cli_eval_prints_sampled_values() {
    use reify_kernel_openvdb::OpenVdbKernel;
    use reify_kernel_openvdb::test_fixtures::{box_mesh, vertex_and_triangle_arrays};

    let root = tempfile::tempdir().expect("tempfile::tempdir");
    let design = stage_example(root.path());

    // ── Fixture: closed cube mesh, half-extent 1.0 ─────────────────────────────
    let (verts, tris) = vertex_and_triangle_arrays(&box_mesh(1.0, 1.0, 1.0));
    let fixtures_dir = design.join("fixtures");
    std::fs::create_dir_all(&fixtures_dir).expect("create fixtures/ subdir");
    let mut kernel = OpenVdbKernel::new();
    let handle = kernel
        .realize_voxel_from_mesh(&verts, &tris, 0.1_f64, 3.0_f64)
        .expect("realize_voxel_from_mesh should succeed for unit cube");
    kernel
        .write_vdb_grid(handle, &fixtures_dir.join("sample.vdb"), "vonMises")
        .expect("write_vdb_grid should succeed");

    // ── Run from the design directory, then from a sibling one ─────────────────
    let runs = [
        eval_from(&design, "openvdb_stress.ri"),
        eval_from(
            &root.path().join("elsewhere"),
            "../design/openvdb_stress.ri",
        ),
    ];
    for (status, stdout, stderr) in &runs {
        assert!(
            status.success(),
            "reify eval exited with {:?}\nstdout:\n{}\nstderr:\n{}",
            status.code(),
            stdout,
            stderr
        );
    }
    let stdout = &runs[1].1;
    assert_eq!(
        &runs[0].1, stdout,
        "stdout differs between the design dir and a sibling cwd"
    );

    // ── Parse printed scalars and assert SDF-sign property ─────────────────────
    // CLI prints lines like: `StressProbe.s_inside = -0.15`
    fn parse_cell(stdout: &str, cell: &str) -> f64 {
        stdout
            .lines()
            .find(|l| l.contains(cell))
            .unwrap_or_else(|| panic!("stdout missing line for '{}'; got:\n{}", cell, stdout))
            .split('=')
            .nth(1)
            .unwrap_or_else(|| panic!("no '=' on line for '{}'", cell))
            .trim()
            .parse::<f64>()
            .unwrap_or_else(|e| panic!("failed to parse f64 for '{}': {}", cell, e))
    }

    let s_inside = parse_cell(stdout, "s_inside");
    let s_outside = parse_cell(stdout, "s_outside");
    let s_surface = parse_cell(stdout, "s_surface");

    assert!(
        s_inside < 0.0,
        "s_inside should be negative (interior of cube SDF); got {}",
        s_inside
    );
    assert!(
        s_outside > 0.0,
        "s_outside should be positive (exterior of cube SDF); got {}",
        s_outside
    );
    // Surface probe should be within the narrow band (half_width=3.0 voxels × voxel_size=0.1 → ≈ ±0.3).
    // A wrong-magnitude regression (e.g. wrong grid, unit scaling error) would still be finite but
    // would fall outside this range.
    assert!(
        s_surface.abs() < 0.3,
        "s_surface should be near zero (within narrow band ≈ ±0.3); got {}",
        s_surface
    );
}

// ── Test 3: missing fixture names the resolved absolute path ─────────────────

#[test]
fn openvdb_stress_missing_fixture_names_the_resolved_absolute_path() {
    let root = tempfile::tempdir().expect("tempfile::tempdir");
    let design = stage_example(root.path());

    let (status, stdout, stderr) = eval_from(
        &root.path().join("elsewhere"),
        "../design/openvdb_stress.ri",
    );

    let expected = std::fs::canonicalize(&design)
        .expect("canonicalize design dir")
        .join("fixtures/sample.vdb");
    let report = format!("stdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(
        !status.success(),
        "reify eval should fail without the fixture\n{report}"
    );
    assert!(stderr.contains("failed to import VDB file"), "{report}");
    assert!(
        stderr.contains(&format!("'{}'", expected.display())),
        "diagnostic should name {}\n{report}",
        expected.display()
    );
}
