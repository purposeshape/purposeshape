//! Task 6104: `reify build` exports a body that ends in a boolean to STL and
//! 3MF. The binary links the Manifold kernel but its engine holds only OCCT,
//! so the body must realize on OCCT. Every test measures the exported mesh.

use std::ops::RangeInclusive;
use std::path::Path;
use std::process::ExitStatus;

use reify_ir::{Mesh, write_stl_binary};
use reify_test_support::stl_bytes::{
    binary_stl_aabb, binary_stl_edge_topology, binary_stl_enclosed_volume,
};

use crate::common;

/// A 50 × 50 × 20 mm plate, centred on the origin, with a 20 mm bore along Z.
/// `cylinder` starts at z = 0, so it is lowered 15 mm to pass right through.
const BORED_PLATE: &str = "structure def Plate {
    let body = difference(box(50mm, 50mm, 20mm),
        translate(cylinder(10mm, 30mm), 0mm, 0mm, -15mm))
}
";

/// The one body an exported mesh must be, in millimetres.
struct Body {
    min: [f32; 3],
    max: [f32; 3],
    volume: RangeInclusive<f64>,
}

/// How far a volume measured from f32-stored vertices may stray from the
/// polyhedron's own, relative to it.
const F32_STORAGE_SLACK: f64 = 1e-5;

/// The volume of a body with only planar faces, whose tessellation is exact.
fn planar_volume(mm3: f64) -> RangeInclusive<f64> {
    mm3 * (1.0 - F32_STORAGE_SLACK)..=mm3 * (1.0 + F32_STORAGE_SLACK)
}

/// [`BORED_PLATE`]'s body, moved `dx` mm along x.
///
/// OCCT puts its mesh nodes on the bore's surface, so the bore becomes an
/// inscribed polygon and removes no more than the exact bore does. Its chords
/// keep to the export's 0.1 mm sagitta
/// (`OcctKernel::DEFAULT_STL_TESSELLATION_TOLERANCE`): each subtends at most
/// 2t with cos t = 1 - 0.1/10, so the polygon removes at least
/// sin(2t)/(2t) of the exact bore.
fn bored_plate_at_x(dx: f32) -> Body {
    let (radius, sagitta) = (10.0_f64, 0.1);
    let stock = 50.0 * 50.0 * 20.0;
    let bore = std::f64::consts::PI * radius * radius * 20.0;
    let chord_angle = 2.0 * (1.0 - sagitta / radius).acos();
    Body {
        min: [dx - 25.0, -25.0, -10.0],
        max: [dx + 25.0, 25.0, 10.0],
        volume: (stock - bore) * (1.0 - F32_STORAGE_SLACK)
            ..=stock - bore * chord_angle.sin() / chord_angle,
    }
}

/// Assert the binary STL `stl` is `want`: one closed, consistently oriented
/// piece with its corners and its volume.
#[track_caller]
fn assert_stl_is(stl: &[u8], want: &Body) {
    let topology = binary_stl_edge_topology(stl);
    assert!(
        topology.closed_and_consistently_oriented && topology.components == 1,
        "the export must be one closed, consistently oriented body; got {topology:?}"
    );
    let aabb = binary_stl_aabb(stl);
    for axis in 0..3 {
        assert!(
            (aabb.min[axis] - want.min[axis]).abs() <= 1e-3
                && (aabb.max[axis] - want.max[axis]).abs() <= 1e-3,
            "the export must span {:?} to {:?} mm; got {aabb:?}",
            want.min,
            want.max
        );
    }
    let volume = binary_stl_enclosed_volume(stl);
    assert!(
        want.volume.contains(&volume),
        "the export must enclose {:?} mm³; got {volume} mm³",
        want.volume
    );
}

/// Write `source` to a design in `dir` and run `reify build` on it with
/// `-o <dir>/<file>`; return `(status, stdout, stderr)`.
fn build_in(dir: &Path, source: &str, file: &str) -> (ExitStatus, String, String) {
    let design = dir.join("design.ri");
    std::fs::write(&design, source).expect("failed to write the design");
    let output = dir.join(file);
    common::run_with_args(&[
        "build",
        design.to_str().expect("temp path is not valid UTF-8"),
        "-o",
        output.to_str().expect("temp path is not valid UTF-8"),
    ])
}

/// Build `source` to `file` and return the exported bytes, asserting exit 0.
#[track_caller]
fn export(source: &str, file: &str) -> Vec<u8> {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let (status, stdout, stderr) = build_in(dir.path(), source, file);
    assert!(
        status.success(),
        "reify build -o {file} must exit 0; got {:?}\nstdout: {stdout}\nstderr: {stderr}",
        status.code()
    );
    std::fs::read(dir.path().join(file)).expect("failed to read the exported file")
}

/// The mesh in a 3MF package `write_3mf` wrote. It stores its parts
/// uncompressed, so the model XML is readable in the raw bytes.
fn mesh_of_3mf(package: &[u8]) -> Mesh {
    /// The value of attribute `name` in the element whose text follows its tag.
    fn attr<T: std::str::FromStr>(element: &str, name: &str) -> T {
        let (_, rest) = element
            .split_once(&format!("{name}=\""))
            .unwrap_or_else(|| panic!("no attribute {name} in the 3MF element"));
        let (value, _) = rest.split_once('"').expect("an unterminated attribute");
        value
            .parse()
            .unwrap_or_else(|_| panic!("unparsable {name}={value:?} in the 3MF"))
    }
    let text = String::from_utf8_lossy(package);
    let elements = |tag: &str| -> Vec<String> {
        text.split(&format!("<{tag} "))
            .skip(1)
            .map(|rest| {
                rest.split_once("/>")
                    .expect("an unclosed element")
                    .0
                    .to_owned()
            })
            .collect()
    };
    Mesh {
        vertices: elements("vertex")
            .iter()
            .flat_map(|v| ["x", "y", "z"].map(|name| attr::<f32>(v, name) / 1000.0))
            .collect(),
        indices: elements("triangle")
            .iter()
            .flat_map(|t| ["v1", "v2", "v3"].map(|name| attr::<u32>(t, name)))
            .collect(),
        normals: None,
    }
}

#[test]
fn a_bored_plate_exports_whole_to_stl() {
    assert_stl_is(&export(BORED_PLATE, "out.stl"), &bored_plate_at_x(0.0));
}

#[test]
fn a_bored_plate_exports_whole_to_3mf() {
    let mesh = mesh_of_3mf(&export(BORED_PLATE, "out.3mf"));
    let mut stl = Vec::new();
    write_stl_binary(&mesh, &mut stl).expect("the 3MF's mesh must be well formed");
    assert_stl_is(&stl, &bored_plate_at_x(0.0));
}

/// No kernel writes OBJ, so a bored plate gets the refusal a plain box gets:
/// its body is realized and only the format is refused.
#[test]
fn a_bored_plate_to_obj_is_refused_for_its_format_only() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");
    let (status, stdout, stderr) = build_in(dir.path(), BORED_PLATE, "out.obj");
    assert!(
        !status.success() && !dir.path().join("out.obj").exists(),
        "an OBJ build must fail and write nothing\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("export format: Obj") && !stderr.contains("internal error"),
        "only the OBJ format may be refused, got: {stderr}"
    );
}

#[test]
fn a_union_exports_whole_to_stl() {
    let stl = export(
        "structure def Joined {
    let body = union(box(10mm, 10mm, 10mm),
        translate(box(10mm, 10mm, 10mm), 5mm, 0mm, 0mm))
}
",
        "out.stl",
    );
    let want = Body {
        min: [-5.0, -5.0, -5.0],
        max: [10.0, 5.0, 5.0],
        volume: planar_volume(1500.0),
    };
    assert_stl_is(&stl, &want);
}

/// The quarter turn swaps the part's 50 mm and 30 mm sides.
#[test]
fn a_boolean_body_in_a_posed_sub_exports_whole_to_stl() {
    let stl = export(
        "structure def Part {
    let body = difference(box(50mm, 30mm, 20mm), box(10mm, 10mm, 40mm))
}
structure def Assy {
    sub part = Part() at transform3(
        orient_axis_angle(dir(0, 0, 1), 90deg), vec3(100mm, 200mm, 300mm))
}
",
        "out.stl",
    );
    let want = Body {
        min: [85.0, 175.0, 290.0],
        max: [115.0, 225.0, 310.0],
        volume: planar_volume(28000.0),
    };
    assert_stl_is(&stl, &want);
}

#[test]
fn a_boolean_then_translate_exports_whole_to_stl() {
    let stl = export(
        "structure def Moved {
    let raw = difference(box(50mm, 50mm, 20mm),
        translate(cylinder(10mm, 30mm), 0mm, 0mm, -15mm))
    let body = translate(raw, 100mm, 0mm, 0mm)
}
",
        "out.stl",
    );
    assert_stl_is(&stl, &bored_plate_at_x(100.0));
}

/// The operands are bodies of their own here, and the export must still hold
/// only the bored plate, not the uncut stock.
#[test]
fn a_boolean_of_let_bound_operands_exports_only_its_result_to_stl() {
    let stl = export(
        "structure def Plate {
    let stock = box(50mm, 50mm, 20mm)
    let hole = translate(cylinder(10mm, 30mm), 0mm, 0mm, -15mm)
    let body = difference(stock, hole)
}
",
        "out.stl",
    );
    assert_stl_is(&stl, &bored_plate_at_x(0.0));
}
