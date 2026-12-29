//! Task 5317: `reify build examples/perforated_plate.ri -o <x>.stl` takes the
//! Manifold batch-difference route. The module passes reify build's static gate
//! (`module_routes_batch_difference_to_manifold`), so the build acquires
//! Manifold and subtracts both hole grids from the plate in one
//! `batch_difference` pass. The STEP build of the same file stays on OCCT.

use std::process::{Command, ExitStatus, Stdio};

use reify_test_support::stl_bytes::{
    binary_stl_aabb, binary_stl_edge_topology, binary_stl_enclosed_volume,
};

/// The tracked `examples/perforated_plate.ri`, as an absolute path.
fn perforated_plate_path() -> String {
    reify_test_support::examples_corpus::examples_dir()
        .join("perforated_plate.ri")
        .to_string_lossy()
        .into_owned()
}

/// Run the cargo-built `reify` with `args`; returns `(status, stdout, stderr)`.
fn run_reify(args: &[&str]) -> (ExitStatus, String, String) {
    let output = Command::new(reify_test_support::test_package::bin_exe("reify"))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("failed to execute the cargo-built reify binary");
    (
        output.status,
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The `--verbose` provenance line for the plate's realization, e.g.
/// `  PerforatedPlate#realization[0]: kernel: occt, repr: BRep`.
fn plate_provenance_line(stdout: &str) -> &str {
    stdout
        .lines()
        .find(|line| line.contains("PerforatedPlate") && line.contains("kernel:"))
        .unwrap_or_else(|| panic!("--verbose must print the plate's provenance\nstdout: {stdout}"))
}

/// Run `reify build examples/perforated_plate.ri -o <dir>/<file> --verbose`,
/// asserting it exits 0 and writes the file; returns stdout and the file path.
fn build_plate(dir: &std::path::Path, file: &str) -> (String, std::path::PathBuf) {
    let output_path = dir.join(file);
    let example = perforated_plate_path();
    let (status, stdout, stderr) = run_reify(&[
        "build",
        &example,
        "-o",
        output_path.to_str().expect("temp path is not valid UTF-8"),
        "--verbose",
    ]);
    assert!(
        status.success(),
        "reify build perforated_plate.ri -o {file} must exit 0; got {:?}\nstdout: {stdout}\nstderr: {stderr}",
        status.code()
    );
    assert!(
        stdout.contains("Wrote"),
        "stdout should report the written file\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(output_path.exists(), "{file} must be written");
    (stdout, output_path)
}

/// The STL build realizes the plate on Manifold and writes one closed,
/// consistently oriented 40 × 40 × 4 mm body whose volume lies in the
/// inscribed-hole window: V_exact = 40·40·4 − 13·π·2²·4 mm³ ≤ V ≤ 1.01·V_exact
/// (less f32 rounding). The basis is in reify-eval's
/// `perforated_plate_stl_build_routes_the_batch_difference_to_manifold`: OCCT's
/// on-surface mesh nodes inscribe each hole, and a 0.1 mm sagitta loses at
/// most 0.75 % of V_exact.
#[test]
fn build_perforated_plate_stl_routes_the_batch_difference_to_manifold() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let (stdout, stl_path) = build_plate(dir.path(), "plate.stl");

    let provenance = plate_provenance_line(&stdout);
    assert!(
        provenance.contains("kernel: manifold, repr: Mesh"),
        "the plate must realize on Manifold as a Mesh; got {provenance:?}\nstdout: {stdout}"
    );

    let triangles_line = stdout
        .lines()
        .find(|line| line.starts_with("Triangles:"))
        .unwrap_or_else(|| panic!("stdout should print 'Triangles: N'\nstdout: {stdout}"));
    let printed: usize = triangles_line
        .trim_start_matches("Triangles:")
        .trim()
        .parse()
        .unwrap_or_else(|e| panic!("unparsable {triangles_line:?}: {e}"));

    let stl = std::fs::read(&stl_path).expect("failed to read the written STL");
    let aabb = binary_stl_aabb(&stl);
    assert_eq!(
        aabb.triangles, printed,
        "the printed triangle count must match the file"
    );
    for (axis, (extent, want)) in aabb
        .extent()
        .into_iter()
        .zip([40.0_f32, 40.0, 4.0])
        .enumerate()
    {
        assert!(
            (extent - want).abs() <= 1e-3,
            "axis {axis}: the plate must span {want} mm, got {extent} mm ({aabb:?})"
        );
    }

    let topology = binary_stl_edge_topology(&stl);
    assert!(
        topology.closed_and_consistently_oriented && topology.components == 1,
        "the plate must be one closed, consistently oriented body; got {topology:?}"
    );

    let v_exact = 40.0 * 40.0 * 4.0 - 13.0 * std::f64::consts::PI * 2.0 * 2.0 * 4.0;
    let volume = binary_stl_enclosed_volume(&stl);
    assert!(
        v_exact * (1.0 - 1e-5) <= volume && volume <= v_exact * 1.01,
        "the plate must enclose [{}, {}] mm³; got {volume} mm³",
        v_exact * (1.0 - 1e-5),
        v_exact * 1.01
    );
}

/// The STEP build of the same file is unchanged: it realizes on OCCT.
#[test]
fn build_perforated_plate_step_stays_on_occt() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let (stdout, _) = build_plate(dir.path(), "plate.step");
    let provenance = plate_provenance_line(&stdout);
    assert!(
        provenance.contains("kernel: occt"),
        "the STEP build must stay on OCCT; got {provenance:?}\nstdout: {stdout}"
    );
}

/// The gate admits 3MF as well as STL: the 3MF build of the same file also
/// realizes the plate on Manifold and writes the file.
#[test]
fn build_perforated_plate_3mf_routes_the_batch_difference_to_manifold() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let (stdout, path) = build_plate(dir.path(), "plate.3mf");
    let provenance = plate_provenance_line(&stdout);
    assert!(
        provenance.contains("kernel: manifold, repr: Mesh"),
        "the 3MF build must realize the plate on Manifold as a Mesh; got {provenance:?}\nstdout: {stdout}"
    );
    let len = std::fs::metadata(&path)
        .expect("failed to stat the 3MF")
        .len();
    assert!(len > 0, "the written 3MF must not be empty");
}

/// OBJ is not admitted: `ManifoldKernel::export` has no OBJ arm, so an OBJ
/// build must never route the plate to Manifold, whatever its exit status.
#[test]
fn build_perforated_plate_obj_does_not_route_to_manifold() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let output_path = dir.path().join("plate.obj");
    let example = perforated_plate_path();
    let (status, stdout, stderr) = run_reify(&[
        "build",
        &example,
        "-o",
        output_path.to_str().expect("temp path is not valid UTF-8"),
        "--verbose",
    ]);
    assert!(
        !stdout.contains("kernel: manifold") && !stderr.contains("on manifold kernel"),
        "an OBJ build must not route to Manifold (exit {:?})\nstdout: {stdout}\nstderr: {stderr}",
        status.code()
    );
}

/// Two instances of the batch plate, the second posed 100 mm along +x. The
/// plate body is the batch difference, so an STL build of this assembly must
/// either write both instances or write nothing: a failing build must never
/// leave a partial (one-plate) file at the `-o` path.
const POSED_ASSEMBLY: &str = "module assy

structure def Plate {
    let plate = difference(box(40mm, 40mm, 4mm),
        linear_pattern(translate(cylinder(2mm, 12mm), -10mm, 0mm, -6mm), dir(1, 0, 0), 3, 10mm))
}

structure def Assy {
    sub a = Plate()
    sub b = Plate() at transform3(orient_identity(), vec3(100mm, 0mm, 0mm))
}
";

/// The artifact contract for an assembly of the batch plate: exit 0 with both
/// instances in the file, or a non-zero exit with no file. It holds whichever
/// kernel the build takes, so it stays green when the general route (#5220 /
/// #6104) later lets this assembly build.
#[test]
fn a_posed_assembly_of_the_batch_plate_never_leaves_a_partial_stl() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let source_path = dir.path().join("assy.ri");
    std::fs::write(&source_path, POSED_ASSEMBLY).expect("failed to write assy.ri");
    let stl_path = dir.path().join("assy.stl");
    let (status, stdout, stderr) = run_reify(&[
        "build",
        source_path.to_str().expect("temp path is not valid UTF-8"),
        "-o",
        stl_path.to_str().expect("temp path is not valid UTF-8"),
    ]);

    if status.success() {
        assert!(
            stl_path.exists(),
            "a successful build must write the STL\nstdout: {stdout}\nstderr: {stderr}"
        );
        let stl = std::fs::read(&stl_path).expect("failed to read the written STL");
        let aabb = binary_stl_aabb(&stl);
        assert!(
            aabb.min[0] <= -20.0 + 1e-3 && aabb.max[0] >= 120.0 - 1e-3,
            "a successful build must hold both instances (x from -20 mm to 120 mm); got {aabb:?}"
        );
    } else {
        assert!(
            !stl_path.exists(),
            "a failed build (exit {:?}) must leave no file at the -o path; it wrote {} bytes\n\
             stdout: {stdout}\nstderr: {stderr}",
            status.code(),
            std::fs::metadata(&stl_path).map(|m| m.len()).unwrap_or(0)
        );
    }
}

/// Write `source`, build it to STL with the cargo-built `reify`, and return
/// the written bytes.
fn build_source_stl(source: &str) -> Vec<u8> {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let source_path = dir.path().join("t.ri");
    std::fs::write(&source_path, source).expect("failed to write t.ri");
    let stl_path = dir.path().join("t.stl");
    let (status, stdout, stderr) = run_reify(&[
        "build",
        source_path.to_str().expect("temp path is not valid UTF-8"),
        "-o",
        stl_path.to_str().expect("temp path is not valid UTF-8"),
    ]);
    assert!(
        status.success(),
        "reify build of {source:?} must exit 0; got {:?}\nstdout: {stdout}\nstderr: {stderr}",
        status.code()
    );
    std::fs::read(&stl_path).expect("failed to read the written STL")
}

/// Task 13170: square tools on a diagonal, each touching its neighbour along
/// one vertical edge. The holes are planar, so the written mesh encloses
/// exactly 60·40·4 − 3·6·6·4 = 9168 mm³.
#[test]
fn build_stl_of_a_plate_with_corner_touching_holes() {
    let stl = build_source_stl(
        "structure def P { let out = difference(box(60mm,40mm,4mm), \
         linear_pattern(box(6mm,6mm,10mm), dir(1,1,0), 3, 8.48528137423857mm)) }",
    );
    let volume = binary_stl_enclosed_volume(&stl);
    assert!(
        (volume - 9168.0).abs() <= 0.1,
        "the plate must enclose 9168 mm³; got {volume} mm³"
    );
}

/// Task 13170: cylinders pitched at their own diameter, each touching its
/// neighbour along a line. Each removes π·3²·2 mm³ (the cylinder's base is at
/// mid-thickness), and the inscribed tessellation removes slightly less.
#[test]
fn build_stl_of_a_plate_with_tangent_holes() {
    let stl = build_source_stl(
        "structure def P { let out = difference(box(60mm,40mm,4mm), \
         linear_pattern(cylinder(3mm,10mm), dir(1,0,0), 3, 6mm)) }",
    );
    let removed_exact = 3.0 * std::f64::consts::PI * 3.0 * 3.0 * 2.0;
    let v_exact = 60.0 * 40.0 * 4.0 - removed_exact;
    let volume = binary_stl_enclosed_volume(&stl);
    assert!(
        v_exact - 0.1 <= volume && volume <= v_exact + 0.02 * removed_exact,
        "the plate must enclose about {v_exact} mm³; got {volume} mm³"
    );
}
