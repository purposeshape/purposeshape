//! Geometry queries and export formats through the public kernel: distance, moment of
//! inertia, the null-topology refusal on every query path, and STEP / STL / 3MF export
//! (with 3MF options).

use crate::support::make_box_20_10_5;
use reify_ir::{
    ExportError, ExportFormat, ExportOptions, ExportWarning, GeometryError, GeometryHandleId,
    GeometryOp, GeometryQuery, KernelFault, QueryError, Value,
};
use reify_kernel_occt::OcctKernel;
use reify_test_support::stl_bytes::binary_stl_enclosed_volume;

// --- Query tests ---

#[test]
fn distance_between_shapes() {
    let mut kernel = OcctKernel::new();
    // Create box_a at origin (10x10x10, centered)
    let box_a = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::Real(10.0),
            size_y: Value::Real(10.0),
            size_z: Value::Real(10.0),
        })
        .unwrap();
    // Create box_b and translate to (50,0,0)
    let box_b_raw = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::Real(10.0),
            size_y: Value::Real(10.0),
            size_z: Value::Real(10.0),
        })
        .unwrap();
    let box_b = kernel
        .execute(&GeometryOp::Translate {
            target: box_b_raw.id,
            dx: 50.0,
            dy: 0.0,
            dz: 0.0,
        })
        .unwrap();
    // Distance between them: box_a goes from -5 to 5 on X,
    // box_b goes from 45 to 55 on X, so gap = 40
    let dist = kernel
        .query(&GeometryQuery::Distance {
            from: box_a.id,
            to: box_b.id,
        })
        .unwrap();
    match dist {
        Value::Real(d) => {
            assert!((d - 40.0).abs() < 1.0, "expected distance ~40, got {d}");
        }
        other => panic!("expected Value::Real, got {:?}", other),
    }
}

#[test]
fn moment_of_inertia_box() {
    let mut kernel = OcctKernel::new();
    // Create a 10x10x10 box
    let box_h = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::Real(10.0),
            size_y: Value::Real(10.0),
            size_z: Value::Real(10.0),
        })
        .unwrap();
    // Query MoI around Z axis
    let moi = kernel
        .query(&GeometryQuery::MomentOfInertia {
            handle: box_h.id,
            axis: [0.0, 0.0, 1.0],
        })
        .unwrap();
    match moi {
        Value::Real(v) => {
            // For a box of uniform density (mass=volume=1000),
            // MoI around Z through centroid = M/12 * (w^2 + d^2) = 1000/12 * (100 + 100)
            // = 1000/12 * 200 ≈ 16666.7
            assert!(v > 0.0, "MoI should be positive, got {v}");
            assert!(
                (v - 16666.7).abs() < 100.0,
                "expected MoI ~16666.7, got {v}"
            );
        }
        other => panic!("expected Value::Real, got {:?}", other),
    }
}

/// Twin of `assert_query_cause` in `src/lib.rs`'s `mod tests`; the two live in different crates.
fn assert_query_cause<T: std::fmt::Debug>(
    r: Result<T, QueryError>,
    h: GeometryHandleId,
    what: &str,
) {
    match r {
        Err(QueryError::Kernel(f)) if f == KernelFault::CorruptHandle(h) => {}
        other => panic!("{what}: expected Kernel(CorruptHandle({h:?})), got {other:?}"),
    }
}

/// Structural boundary guard: a NON-null `OcctShape` wrapping null (IsNull)
/// topology must be rejected at `get_shape`, and every query path that
/// flows through `get_shape` must report that rejection's cause as
/// `Kernel(CorruptHandle)` — never a hardware SIGSEGV, and never `InvalidHandle`,
/// which is reserved for an id the kernel does not hold.
///
/// The input is `store_null_topology_for_test()`, which stores
/// `make_null_shape_for_test()` — a default-constructed `OcctShape` whose
/// `.shape` is a null `TopoDS_Shape`. It passes `get_shape`'s
/// null-`UniquePtr` check (the pointer is non-null) but dereferences to null
/// topology, on which `query_volume`'s `ShapeType()` fallback would SIGSEGV
/// were `get_shape` not to refuse it.
///
/// MUST run under `cargo nextest run` (process-per-test isolation) so any
/// crash is contained as a single failing test, not a suite abort.
#[test]
fn get_shape_rejects_null_topology_and_queries_return_err() {
    let mut kernel = OcctKernel::new();
    let h = kernel.store_null_topology_for_test();
    let good_box = make_box_20_10_5(&mut kernel);

    // Structural chokepoint: get_shape refuses null/empty topology loudly.
    match kernel.execute(&GeometryOp::Translate {
        target: h,
        dx: 1.0,
        dy: 0.0,
        dz: 0.0,
    }) {
        Err(GeometryError::CorruptHandle(id)) if id == h => {}
        other => panic!("Translate({h:?}): expected CorruptHandle({h:?}), got {other:?}"),
    }

    // Every query path routes through get_shape, so each reports its
    // cause (never SIGSEGV). Volume is the guaranteed crash vector.
    assert_query_cause(kernel.query(&GeometryQuery::Volume(h)), h, "Volume");
    assert_query_cause(kernel.volume_measurement(h), h, "volume_measurement");
    assert_query_cause(kernel.query(&GeometryQuery::Centroid(h)), h, "Centroid");
    assert_query_cause(
        kernel.query(&GeometryQuery::BoundingBox(h)),
        h,
        "BoundingBox",
    );
    assert_query_cause(
        kernel.query(&GeometryQuery::InertiaTensor {
            handle: h,
            density: 1000.0,
        }),
        h,
        "InertiaTensor",
    );
    assert_query_cause(kernel.extract_faces(h), h, "extract_faces");
    assert_query_cause(kernel.shapes_intersect(h, good_box), h, "shapes_intersect");

    // Contrast: an id the kernel does not hold is the invalid-handle case.
    match kernel.query(&GeometryQuery::Volume(GeometryHandleId(999))) {
        Err(QueryError::InvalidHandle(id)) => assert_eq!(id, GeometryHandleId(999)),
        other => panic!("unknown handle: expected InvalidHandle(999), got {other:?}"),
    }
}

/// `MaxDeviation` tessellates its `actual` operand first, so an unknown
/// `actual` is the tessellation's `InvalidHandle`, carried through as the
/// query's own `InvalidHandle(actual)` — not a failure whose text happens to
/// mention the handle.
#[test]
fn max_deviation_of_an_unknown_actual_is_invalid_handle() {
    let mut kernel = OcctKernel::new();
    let nominal = make_box_20_10_5(&mut kernel);
    let actual = GeometryHandleId(999);
    match kernel.query(&GeometryQuery::MaxDeviation {
        actual,
        nominal,
        tolerance: 0.0001,
    }) {
        Err(QueryError::InvalidHandle(id)) => assert_eq!(id, actual),
        other => panic!("expected InvalidHandle({actual:?}), got {other:?}"),
    }
}

/// A sink that refuses every write.
struct FailingWriter;

impl FailingWriter {
    fn refusal() -> std::io::Error {
        std::io::Error::other("sink refused")
    }
}

impl std::io::Write for FailingWriter {
    fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
        Err(Self::refusal())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A STEP export whose sink refuses the bytes is an `IoError` carrying the
/// sink's own `io::Error` text — the writer failed, not the kernel.
#[test]
fn export_into_a_refusing_sink_is_an_io_error_carrying_the_sink_error() {
    let mut kernel = OcctKernel::new();
    let solid = make_box_20_10_5(&mut kernel);
    match kernel.export(solid, ExportFormat::Step, &mut FailingWriter) {
        Err(ExportError::IoError(m)) => assert_eq!(m, FailingWriter::refusal().to_string()),
        other => panic!("expected IoError from the refusing sink, got {other:?}"),
    }
}

// --- Integration tests ---

#[test]
fn new_ops_export_step() {
    let mut kernel = OcctKernel::new();
    // Mirror
    let box_h = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::Real(10.0),
            size_y: Value::Real(10.0),
            size_z: Value::Real(10.0),
        })
        .unwrap();
    let translated = kernel
        .execute(&GeometryOp::Translate {
            target: box_h.id,
            dx: 15.0,
            dy: 0.0,
            dz: 0.0,
        })
        .unwrap();
    let mirrored = kernel
        .execute(&GeometryOp::Mirror {
            target: translated.id,
            plane_origin: [0.0, 0.0, 0.0],
            plane_normal: [1.0, 0.0, 0.0],
        })
        .unwrap();
    let mut buf = Vec::new();
    kernel
        .export(mirrored.id, ExportFormat::Step, &mut buf)
        .unwrap();
    let content = String::from_utf8(buf).unwrap();
    assert!(
        content.contains("ISO-10303-21"),
        "STEP should contain ISO header"
    );

    // LinearPattern
    let pat = kernel
        .execute(&GeometryOp::LinearPattern {
            target: box_h.id,
            direction: [1.0, 0.0, 0.0],
            count: 3,
            spacing: Value::Real(15.0),
        })
        .unwrap();
    let mut buf2 = Vec::new();
    kernel
        .export(pat.id, ExportFormat::Step, &mut buf2)
        .unwrap();
    let content2 = String::from_utf8(buf2).unwrap();
    assert!(
        content2.contains("ISO-10303-21"),
        "pattern STEP should contain ISO header"
    );
}

#[test]
fn new_ops_export_stl() {
    let mut kernel = OcctKernel::new();
    let box_h = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::Real(10.0),
            size_y: Value::Real(10.0),
            size_z: Value::Real(10.0),
        })
        .unwrap();

    let mut buf = Vec::new();
    kernel
        .export(box_h.id, ExportFormat::Stl, &mut buf)
        .expect("OCCT Stl export of a 10x10x10 box must succeed");

    // Binary STL structure checks (B1/B2 from the PRD)
    let count = u32::from_le_bytes(buf[80..84].try_into().unwrap());
    assert!(count > 0, "STL triangle count must be > 0 for a solid box");
    assert_eq!(
        buf.len(),
        84 + 50 * count as usize,
        "STL byte length must equal 84 + 50*count"
    );

    // AABB check: parse all vertex positions from the binary body and assert
    // each axis extent ≈ 10000.0 (within 10.0).
    //
    // The box is 10 MODEL units = 10 SI metres, and `write_stl_binary` emits
    // millimetres (task #6187), so the expected extent and its tolerance are
    // BOTH the same physical quantities this test has always verified — 10 m
    // and 0.01 m — merely re-expressed in the writer's millimetre regime.
    // The tolerance is scaled alongside the value on purpose: tightening it
    // would pin a fidelity nothing here has measured.
    let mut min = [f32::MAX; 3];
    let mut max = [f32::MIN; 3];
    for tri in 0..count as usize {
        let base = 84 + tri * 50;
        // Skip 12-byte facet normal; each of the 3 vertices is 12 bytes
        for v in 0..3usize {
            let vbase = base + 12 + v * 12;
            for axis in 0..3usize {
                let bytes: [u8; 4] = buf[vbase + axis * 4..vbase + axis * 4 + 4]
                    .try_into()
                    .unwrap();
                let coord = f32::from_le_bytes(bytes);
                if coord < min[axis] {
                    min[axis] = coord;
                }
                if coord > max[axis] {
                    max[axis] = coord;
                }
            }
        }
    }
    for axis in 0..3usize {
        let extent = max[axis] - min[axis];
        assert!(
            (extent - 10000.0).abs() < 10.0,
            "axis {} extent should be ≈10000.0 mm, got {extent}",
            axis
        );
    }
}

/// An STL export honours the documented 0.1 mm chord deviation.
///
/// On a 300 mm-radius cylinder the angular deflection no longer dominates, so
/// the linear deflection sets the facet count. An inscribed polygon with chord
/// sagitta s loses about 4s/(3r) of its volume: 4.4e-4 at s = 0.1 mm, bounded
/// here at 1e-3. Measured: 2.2e-4 at a 0.1 mm deflection, 2.17e-3 at 1 mm and
/// 9.7e-3 at 100 mm, so the bound pins the deflection's order of magnitude
/// without restating the constant. The kernel is fresh so no finer mesh is
/// reused.
#[test]
fn stl_export_honours_the_documented_0_1mm_chord_deviation() {
    const RADIUS_MM: f64 = 300.0;
    const HEIGHT_MM: f64 = 100.0;
    let mut kernel = OcctKernel::new();
    let cylinder = kernel
        .execute(&GeometryOp::Cylinder {
            radius: Value::Real(RADIUS_MM * 1e-3),
            height: Value::Real(HEIGHT_MM * 1e-3),
        })
        .expect("Cylinder should build")
        .id;

    let mut buf = Vec::new();
    kernel
        .export(cylinder, ExportFormat::Stl, &mut buf)
        .expect("STL export of a cylinder should succeed");

    let analytic = std::f64::consts::PI * RADIUS_MM * RADIUS_MM * HEIGHT_MM;
    let enclosed = binary_stl_enclosed_volume(&buf);
    let deficit = (enclosed - analytic).abs() / analytic;
    assert!(
        deficit <= 1e-3,
        "the STL must enclose the cylinder's {analytic} mm³ within the 0.1 mm \
         chord deviation's 1e-3, got {enclosed} mm³ (relative error {deficit})"
    );
}

/// The phrase a mesh export's refusal of a triangle-free tessellation carries.
const ZERO_TRIANGLES_REFUSAL: &str = "zero triangles";

/// A mesh export (STL, 3MF) of a shape that tessellates to no triangles is
/// refused as a `ContractViolation` naming zero triangles and the format, and
/// writes nothing, through both export entry points.
///
/// A line segment has topology, so the empty-shape guard passes it, but no
/// face, so its tessellation carries no triangle. On `Ok`, the panic REPORTS
/// the phantom artifact's size, so the unguarded behaviour is measured rather
/// than asserted from memory. `new_ops_export_stl` and `new_ops_export_3mf`
/// are the non-empty controls.
#[test]
fn mesh_exports_of_a_triangle_free_shape_are_refused_and_write_nothing() {
    let mut kernel = OcctKernel::new();
    let wire = kernel
        .execute(&GeometryOp::LineSegment {
            x1: 0.0,
            y1: 0.0,
            z1: 0.0,
            x2: 0.0,
            y2: 0.0,
            z2: 0.05,
        })
        .expect("LineSegment should build")
        .id;

    for format in [ExportFormat::Stl, ExportFormat::ThreeMF] {
        let mut buf = Vec::new();
        let result = kernel.export(wire, format, &mut buf);
        assert_refused_for_zero_triangles(result, &buf, format, "export");

        let mut buf = Vec::new();
        let result = kernel.export_with_options(wire, format, &ExportOptions::default(), &mut buf);
        assert_refused_for_zero_triangles(result, &buf, format, "export_with_options");
    }
}

#[track_caller]
fn assert_refused_for_zero_triangles<T>(
    result: Result<T, ExportError>,
    buf: &[u8],
    format: ExportFormat,
    entry_point: &str,
) {
    let what = format!("{entry_point} as {format:?}");
    match result {
        Err(ExportError::Kernel(KernelFault::ContractViolation { detail })) => {
            assert!(
                detail.contains(ZERO_TRIANGLES_REFUSAL),
                "{what}: expected a detail containing {ZERO_TRIANGLES_REFUSAL:?}, got: {detail}"
            );
            assert!(
                detail.contains(&format!("{format:?}")),
                "{what}: expected a detail naming the format, got: {detail}"
            );
            assert!(
                buf.is_empty(),
                "{what}: a refused export must write no bytes, but {} were written",
                buf.len()
            );
        }
        Ok(_) => panic!(
            "{what}: expected Kernel(ContractViolation), got Ok — {} bytes written",
            buf.len()
        ),
        Err(other) => panic!("{what}: expected Kernel(ContractViolation), got {other:?}"),
    }
}

/// Degenerate input: CircleProfile with negative radius returns GeometryError::OperationFailed.
///
/// Export a 10×10×10 box to 3MF via the OCCT kernel and assert valid OPC
/// package structure on raw bytes (Stored=uncompressed, no zip reader needed).
///
/// Mirrors `new_ops_export_stl` (:5711). RED before step-6: `ExportFormat::ThreeMF`
/// does not exist → workspace compile fails.
#[test]
fn new_ops_export_3mf() {
    let mut kernel = OcctKernel::new();
    let box_h = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::Real(10.0),
            size_y: Value::Real(10.0),
            size_z: Value::Real(10.0),
        })
        .unwrap();

    let mut buf = Vec::new();
    kernel
        .export(box_h.id, ExportFormat::ThreeMF, &mut buf)
        .expect("OCCT ThreeMF export of a 10x10x10 box must succeed");

    // Stored/uncompressed: OPC part names and model XML appear literally in raw bytes.
    let raw = &buf;

    // The ZIP local-file-header entry for 3D/3dmodel.model must be present.
    assert!(
        raw.windows(b"3D/3dmodel.model".len())
            .any(|w| w == b"3D/3dmodel.model"),
        "raw bytes must contain '3D/3dmodel.model'"
    );

    // At least one <triangle element must appear in the model XML.
    let tri_needle = b"<triangle ";
    let tri_count = raw.windows(tri_needle.len()).filter(|w| *w == tri_needle).count();
    assert!(tri_count > 0, "OCCT 3MF export must contain at least one <triangle>");
}

/// OCCT export_with_options threads color through to the 3MF <basematerials> element.
///
/// (a) color present — export_with_options with ExportOptions{ color: Some(Rgb8{0x88,0x99,0xAA}),
///     include_colors:true, ..Default::default() } → raw bytes contain `displaycolor="#8899AAFF"`;
///     returned warnings Vec is EMPTY (color suppresses NoMaterials).
/// (b) color absent — ExportOptions{ color:None, include_colors:true, ..Default::default() }
///     → raw bytes do NOT contain `displaycolor`; returned warnings ==
///     vec![ExportWarning::ThreeMfNoMaterials].
///
/// RED until step-6: the current export_with_options catch-all delegates ThreeMF to
/// export() (default ThreeMfOptions), ignoring color entirely.
#[test]
fn export_with_options_3mf_threads_color() {
    let mut kernel = OcctKernel::new();
    let box_h = kernel
        .execute(&GeometryOp::Box {
            size_x: Value::Real(10.0),
            size_y: Value::Real(10.0),
            size_z: Value::Real(10.0),
        })
        .unwrap();

    // (a) color present → basematerials emitted, warning suppressed
    {
        let mut buf = Vec::new();
        let warnings = kernel
            .export_with_options(
                box_h.id,
                ExportFormat::ThreeMF,
                &ExportOptions {
                    color: Some(reify_ir::Rgb8 { r: 0x88, g: 0x99, b: 0xAA }),
                    include_colors: true,
                    ..Default::default()
                },
                &mut buf,
            )
            .expect("export_with_options ThreeMF must succeed");

        let displaycolor_needle = b"displaycolor=\"#8899AAFF\"";
        assert!(
            buf.windows(displaycolor_needle.len())
                .any(|w| w == displaycolor_needle),
            "bytes must contain displaycolor=\"#8899AAFF\" when color is Some"
        );
        assert!(
            warnings.is_empty(),
            "no warnings expected when color is provided; got {:?}",
            warnings
        );
    }

    // (b) color absent → no basematerials, ThreeMfNoMaterials warning
    {
        let mut buf = Vec::new();
        let warnings = kernel
            .export_with_options(
                box_h.id,
                ExportFormat::ThreeMF,
                &ExportOptions {
                    color: None,
                    include_colors: true,
                    ..Default::default()
                },
                &mut buf,
            )
            .expect("export_with_options ThreeMF must succeed");

        let displaycolor_needle = b"displaycolor";
        assert!(
            !buf.windows(displaycolor_needle.len())
                .any(|w| w == displaycolor_needle),
            "bytes must NOT contain displaycolor when color is None"
        );
        assert!(
            !buf.windows(b"<basematerials".len())
                .any(|w| w == b"<basematerials"),
            "bytes must NOT contain <basematerials when color is None"
        );
        assert_eq!(
            warnings,
            vec![ExportWarning::ThreeMfNoMaterials],
            "expected ThreeMfNoMaterials warning when color is None and include_colors is true"
        );
    }
}
