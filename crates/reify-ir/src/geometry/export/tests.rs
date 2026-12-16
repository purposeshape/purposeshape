use super::*;
use strum::IntoEnumIterator;

// ── STL serializer unit tests ────────────────────────────────────────────

/// Helper: parse a u32 from little-endian bytes at `buf[offset..offset+4]`.
fn le_u32(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap())
}

/// Helper: parse an f32 from little-endian bytes at `buf[offset..offset+4]`.
fn le_f32(buf: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap())
}

#[test]
fn write_stl_binary_single_triangle_byte_layout() {
    // Single CCW triangle in the z=0 plane.
    let mesh = Mesh {
        vertices: vec![
            0.0_f32, 0.0, 0.0, // v0
            1.0, 0.0, 0.0, // v1
            0.0, 1.0, 0.0, // v2
        ],
        indices: vec![0, 1, 2],
        normals: None,
    };
    let mut buf = Vec::new();
    write_stl_binary(&mesh, &mut buf).expect("write_stl_binary should succeed");

    // Byte length: 80 header + 4 triangle count + 1*(12 normal + 36 verts + 2 attr) = 84+50
    assert_eq!(buf.len(), 134, "single triangle: expected 84+50=134 bytes");

    // Header must be exactly 80 bytes and must NOT start with b"solid"
    let header = &buf[0..80];
    assert_ne!(
        &header[0..5],
        b"solid",
        "binary STL header must NOT start with 'solid'"
    );

    // Triangle count == 1
    assert_eq!(le_u32(&buf, 80), 1, "triangle count must be 1");

    // Facet normal for z=0 CCW triangle: |nz| ≈ 1, nx ≈ ny ≈ 0
    let nx = le_f32(&buf, 84);
    let ny = le_f32(&buf, 88);
    let nz = le_f32(&buf, 92);
    assert!(
        nx.abs() < 1e-5,
        "nx should be ≈0 for z=0 triangle, got {nx}"
    );
    assert!(
        ny.abs() < 1e-5,
        "ny should be ≈0 for z=0 triangle, got {ny}"
    );
    assert!(
        nz.abs() > 0.999,
        "|nz| should be ≈1 for z=0 triangle, got {nz}"
    );

    // Vertices must round-trip exactly, converted to the writer's
    // millimetre regime: the 1 m fixture edges emit as 1000 mm.
    // Vertex 0 at bytes 96..108
    assert_eq!(le_f32(&buf, 96), 0.0_f32, "v0.x");
    assert_eq!(le_f32(&buf, 100), 0.0_f32, "v0.y");
    assert_eq!(le_f32(&buf, 104), 0.0_f32, "v0.z");
    // Vertex 1 at bytes 108..120
    assert_eq!(le_f32(&buf, 108), 1000.0_f32, "v1.x");
    assert_eq!(le_f32(&buf, 112), 0.0_f32, "v1.y");
    assert_eq!(le_f32(&buf, 116), 0.0_f32, "v1.z");
    // Vertex 2 at bytes 120..132
    assert_eq!(le_f32(&buf, 120), 0.0_f32, "v2.x");
    assert_eq!(le_f32(&buf, 124), 1000.0_f32, "v2.y");
    assert_eq!(le_f32(&buf, 128), 0.0_f32, "v2.z");

    // Attribute byte count at bytes 132..134 must be 0
    let attr = u16::from_le_bytes(buf[132..134].try_into().unwrap());
    assert_eq!(attr, 0, "attribute byte count must be 0");
}

#[test]
fn write_stl_binary_two_triangle_quad() {
    // Two-triangle quad (4 verts, 2 triangles)
    let mesh = Mesh {
        vertices: vec![
            0.0_f32, 0.0, 0.0, // v0
            1.0, 0.0, 0.0, // v1
            1.0, 1.0, 0.0, // v2
            0.0, 1.0, 0.0, // v3
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        normals: None,
    };
    let mut buf = Vec::new();
    write_stl_binary(&mesh, &mut buf).expect("write_stl_binary should succeed");

    // Byte length: 84 + 2*50 = 184
    assert_eq!(buf.len(), 184, "two-triangle quad: expected 84+100=184 bytes");

    // Triangle count == 2
    assert_eq!(le_u32(&buf, 80), 2, "triangle count must be 2");
}

#[test]
fn write_stl_binary_empty_mesh() {
    let mesh = Mesh {
        vertices: vec![],
        indices: vec![],
        normals: None,
    };
    let mut buf = Vec::new();
    write_stl_binary(&mesh, &mut buf).expect("empty mesh should not panic");

    // Byte length: 84 (header + 0 triangles)
    assert_eq!(buf.len(), 84, "empty mesh: expected 84 bytes");
    assert_eq!(le_u32(&buf, 80), 0, "triangle count must be 0");
}

#[test]
fn write_stl_binary_out_of_bounds_index_returns_error() {
    // Triangle index 5 is out of bounds for 3-vertex mesh
    let mesh = Mesh {
        vertices: vec![0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 5], // index 5 is out of bounds
        normals: None,
    };
    let mut buf = Vec::new();
    let result = write_stl_binary(&mesh, &mut buf);
    assert!(result.is_err(), "out-of-bounds index should return Err");
    assert_eq!(
        result.unwrap_err().kind(),
        std::io::ErrorKind::InvalidData,
        "error kind must be InvalidData"
    );
}

/// The binary STL writer must emit MILLIMETRES: a `[0, 0.030]^3` cube in
/// reify's SI-metre model space must land on exactly 0 and exactly 30 in the
/// payload, not on 0.03 — the de-facto STL convention every consumer
/// (PrusaSlicer, Cura, every mesh viewer) assumes is millimetres.
///
/// **Why the bound is exact `==` rather than an epsilon.** The identity
/// `0.030_f32 * MM_PER_METRE_F32 == 30.0_f32` is MEASURED, and the table
/// establishing it is written out on [`MM_PER_METRE_F32`]: multiplying in
/// f32 re-rounds onto the f32 grid at the millimetre magnitude, whose ulp
/// (1.9e-6 at 30) is COARSER than the scaled input's deviation from the
/// round decimal (6.7e-7 at 30), so the product lands back exactly on the
/// decimal. The identical fixture and the identical multiply are already
/// pinned GREEN for the 3MF writer by
/// `write_3mf_emits_exact_millimetre_coordinates_without_conversion_noise`,
/// so the exactness transfers rather than being assumed here. Any epsilon
/// loose enough to be worth writing would also admit the f64-route noise
/// (`29.999999329447746`) that exactness exists to reject.
#[test]
fn write_stl_binary_emits_exact_millimetre_vertices() {
    let mesh = cube_30mm_mesh();
    let mut buf = Vec::new();
    write_stl_binary(&mesh, &mut buf).expect("write_stl_binary should succeed");

    // Binary STL: 80-byte header, u32 triangle count at 80..84, then a
    // 50-byte record per triangle = 12-byte facet normal + 9×f32 vertices
    // + 2-byte attribute count.
    let tri_count = le_u32(&buf, 80) as usize;
    assert_eq!(tri_count, 12, "a 12-triangle cube must emit 12 triangles");

    let mut coords: Vec<[f32; 3]> = Vec::with_capacity(tri_count * 3);
    for t in 0..tri_count {
        let tri_base = 84 + t * 50 + 12; // skip the facet normal
        for v in 0..3 {
            let o = tri_base + v * 12;
            coords.push([le_f32(&buf, o), le_f32(&buf, o + 4), le_f32(&buf, o + 8)]);
        }
    }

    // (a) Every emitted coordinate is exactly 0 or exactly 30 mm.
    for (i, c) in coords.iter().enumerate() {
        for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
            let v = c[axis];
            assert!(
                v == 0.0_f32 || v == 30.0_f32,
                "vertex {i} {name} = {v} — a [0, 0.030] m cube must emit exactly 0 or 30 in \
                     a millimetre-regime binary STL; either the metre→millimetre conversion is \
                     missing (0.03) or it is introducing avoidable representation noise (see \
                     MM_PER_METRE_F32)"
            );
        }
    }

    // (b) Both values must actually OCCUR on every axis, so a collapsed or
    // all-zero payload cannot satisfy (a) vacuously.
    for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
        assert!(
            coords.iter().any(|c| c[axis] == 0.0_f32),
            "no vertex carries {name} = 0"
        );
        assert!(
            coords.iter().any(|c| c[axis] == 30.0_f32),
            "no vertex carries {name} = 30"
        );
    }

    // (c) ...and the per-axis AABB extent is exactly 30 mm — the physical
    // quantity a consumer actually reads off the file.
    for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
        let min = coords.iter().map(|c| c[axis]).fold(f32::INFINITY, f32::min);
        let max = coords
            .iter()
            .map(|c| c[axis])
            .fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(
            max - min,
            30.0_f32,
            "{name} extent must be exactly 30 mm (min {min}, max {max})"
        );
    }
}

// ── ASCII serializer unit tests ──────────────────────────────────────────

#[test]
fn write_stl_ascii_single_triangle_structure() {
    let mesh = Mesh {
        vertices: vec![
            0.0_f32, 0.0, 0.0, // v0
            1.0, 0.0, 0.0, // v1
            0.0, 1.0, 0.0, // v2
        ],
        indices: vec![0, 1, 2],
        normals: None,
    };
    let mut buf = Vec::new();
    write_stl_ascii(&mesh, &mut buf).expect("write_stl_ascii should succeed");
    let text = std::str::from_utf8(&buf).expect("ascii output must be valid UTF-8");

    // Must start with "solid" and end with "endsolid"
    assert!(
        text.starts_with("solid"),
        "ascii STL must start with 'solid'"
    );
    assert!(
        text.contains("endsolid"),
        "ascii STL must contain 'endsolid'"
    );

    // Exactly 1 "facet normal" and 1 "outer loop"
    assert_eq!(
        text.matches("facet normal").count(),
        1,
        "single triangle: expected 1 'facet normal'"
    );
    assert_eq!(
        text.matches("outer loop").count(),
        1,
        "single triangle: expected 1 'outer loop'"
    );

    // Exactly 3 "vertex " lines
    assert_eq!(
        text.matches("vertex ").count(),
        3,
        "single triangle: expected 3 'vertex ' entries"
    );

    // Each specific vertex line must appear verbatim in the output. The
    // writer emits millimetres, so the 1 m fixture edges appear as 1000.
    // (Rust formats 0.0f32 as "0" and 1000.0f32 as "1000" via Display.)
    assert!(
        text.contains("vertex 0 0 0"),
        "vertex (0,0,0) must appear in ascii output"
    );
    assert!(
        text.contains("vertex 1000 0 0"),
        "vertex (1,0,0) m must appear as 1000 mm in ascii output"
    );
    assert!(
        text.contains("vertex 0 1000 0"),
        "vertex (0,1,0) m must appear as 1000 mm in ascii output"
    );
}

/// The ASCII sibling of `write_stl_binary_emits_exact_millimetre_vertices`:
/// a `[0, 0.030]^3` cube in reify's SI-metre model space must reach the
/// emitted text as exactly 0 and exactly 30, not 0.03.
///
/// **Why exact `==`.** Identical reasoning to the binary test: the identity
/// `0.030_f32 * MM_PER_METRE_F32 == 30.0_f32` is MEASURED in the table on
/// [`MM_PER_METRE_F32`], and the same fixture through the same multiply is
/// already pinned GREEN for the 3MF writer. Any epsilon worth writing would
/// also admit the f64-route noise (`29.999999329447746`).
///
/// Asserted on the PARSED values, not on the literal decimal text, for the
/// reason given on
/// `write_3mf_emits_exact_millimetre_coordinates_without_conversion_noise`:
/// the property under test is EXACTNESS, and pinning literal strings would
/// additionally freeze the writer to `{}` shortest-round-trip formatting, so
/// a legitimate formatting change would read here as a precision regression
/// when it is not. `write_stl_ascii_single_triangle_structure` keeps its
/// literal-string asserts — that test is about ASCII STRUCTURE.
#[test]
fn write_stl_ascii_emits_exact_millimetre_vertices() {
    let mesh = cube_30mm_mesh();
    let mut buf = Vec::new();
    write_stl_ascii(&mesh, &mut buf).expect("write_stl_ascii should succeed");
    let text = std::str::from_utf8(&buf).expect("ascii output must be valid UTF-8");

    // Each `vertex X Y Z` line carries three whitespace-separated f32s.
    let coords: Vec<[f32; 3]> = text
        .split("vertex ")
        .skip(1)
        .map(|tail| {
            let mut it = tail.split_whitespace();
            let mut next = || {
                it.next()
                    .expect("a `vertex ` line must carry 3 tokens")
                    .parse::<f32>()
                    .expect("each vertex token must parse as f32")
            };
            [next(), next(), next()]
        })
        .collect();
    assert_eq!(
        coords.len(),
        36,
        "a 12-triangle cube must emit 36 `vertex ` entries"
    );

    // (a) Every emitted coordinate is exactly 0 or exactly 30 mm.
    for (i, c) in coords.iter().enumerate() {
        for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
            let v = c[axis];
            assert!(
                v == 0.0_f32 || v == 30.0_f32,
                "vertex {i} {name} = {v} — a [0, 0.030] m cube must emit exactly 0 or 30 in \
                     a millimetre-regime ASCII STL; either the metre→millimetre conversion is \
                     missing (0.03) or it is introducing avoidable representation noise (see \
                     MM_PER_METRE_F32)"
            );
        }
    }

    // (b) Both values must actually OCCUR on every axis, so a collapsed or
    // all-zero payload cannot satisfy (a) vacuously.
    for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
        assert!(
            coords.iter().any(|c| c[axis] == 0.0_f32),
            "no vertex carries {name} = 0"
        );
        assert!(
            coords.iter().any(|c| c[axis] == 30.0_f32),
            "no vertex carries {name} = 30"
        );
    }

    // (c) ...and the per-axis AABB extent is exactly 30 mm.
    for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
        let min = coords.iter().map(|c| c[axis]).fold(f32::INFINITY, f32::min);
        let max = coords
            .iter()
            .map(|c| c[axis])
            .fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(
            max - min,
            30.0_f32,
            "{name} extent must be exactly 30 mm (min {min}, max {max})"
        );
    }
}

#[test]
fn write_stl_ascii_two_triangle_quad() {
    let mesh = Mesh {
        vertices: vec![
            0.0_f32, 0.0, 0.0, // v0
            1.0, 0.0, 0.0, // v1
            1.0, 1.0, 0.0, // v2
            0.0, 1.0, 0.0, // v3
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        normals: None,
    };
    let mut buf = Vec::new();
    write_stl_ascii(&mesh, &mut buf).expect("write_stl_ascii should succeed");
    let text = std::str::from_utf8(&buf).expect("ascii output must be valid UTF-8");

    assert_eq!(
        text.matches("facet normal").count(),
        2,
        "two-triangle quad: expected 2 'facet normal'"
    );
    assert_eq!(
        text.matches("outer loop").count(),
        2,
        "two-triangle quad: expected 2 'outer loop'"
    );
    assert_eq!(
        text.matches("vertex ").count(),
        6,
        "two-triangle quad: expected 6 'vertex ' entries"
    );
}

#[test]
fn write_stl_ascii_empty_mesh() {
    let mesh = Mesh {
        vertices: vec![],
        indices: vec![],
        normals: None,
    };
    let mut buf = Vec::new();
    write_stl_ascii(&mesh, &mut buf).expect("empty mesh should not panic");
    let text = std::str::from_utf8(&buf).expect("must be valid UTF-8");
    assert!(text.starts_with("solid"), "must start with solid");
    assert!(text.contains("endsolid"), "must contain endsolid");
    assert_eq!(
        text.matches("facet normal").count(),
        0,
        "empty mesh: no facets"
    );
}

// ── % 3 validation tests ────────────────────────────────────────────────

#[test]
fn write_stl_binary_non_multiple_of_three_indices_returns_error() {
    // 2 indices — indices.len() % 3 == 2; trailing indices must not be silently dropped.
    let mesh = Mesh {
        vertices: vec![0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0],
        indices: vec![0, 1],
        normals: None,
    };
    let mut buf = Vec::new();
    let result = write_stl_binary(&mesh, &mut buf);
    assert!(result.is_err(), "non-multiple-of-3 index buffer must return Err");
    assert_eq!(
        result.unwrap_err().kind(),
        std::io::ErrorKind::InvalidData,
        "error kind must be InvalidData"
    );
}

#[test]
fn write_stl_ascii_non_multiple_of_three_indices_returns_error() {
    // 4 indices — indices.len() % 3 == 1; trailing index must not be silently dropped.
    let mesh = Mesh {
        vertices: vec![0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5, 0.5, 1.0],
        indices: vec![0, 1, 2, 3],
        normals: None,
    };
    let mut buf = Vec::new();
    let result = write_stl_ascii(&mesh, &mut buf);
    assert!(result.is_err(), "non-multiple-of-3 index buffer must return Err");
    assert_eq!(
        result.unwrap_err().kind(),
        std::io::ErrorKind::InvalidData,
        "error kind must be InvalidData"
    );
}

// ── 3MF serializer tests ─────────────────────────────────────────────────

/// Helper: build a 12-triangle unit cube mesh (8 vertices, 36 indices).
///
/// Judgment call (task #7137): this cube cannot delegate to the canonical
/// `reify_test_support::mesh_fixtures::unit_cube_mesh`. Its `Mesh` is the
/// `--test` build of this crate, a different type from the one
/// `reify-test-support` links, and a `reify-test-support` dev-dep would
/// invert the layering (it normal-deps `reify-compiler`, which normal-deps
/// this crate). So the vertices stay local, and the index block is the
/// shared data file `box_triangle_indices.rs` that the canonical builder
/// also `include!`s.
fn unit_cube_mesh() -> Mesh {
    // 8 corners of a unit cube [0,1]^3
    #[rustfmt::skip]
    let vertices: Vec<f32> = vec![
        0.0, 0.0, 0.0, // v0
        1.0, 0.0, 0.0, // v1
        1.0, 1.0, 0.0, // v2
        0.0, 1.0, 0.0, // v3
        0.0, 0.0, 1.0, // v4
        1.0, 0.0, 1.0, // v5
        1.0, 1.0, 1.0, // v6
        0.0, 1.0, 1.0, // v7
    ];
    let indices: Vec<u32> = include!("../../box_triangle_indices.rs").to_vec();
    Mesh { vertices, indices, normals: None }
}

/// [`unit_cube_mesh`]'s local corner literal follows the corner order
/// under which the shared index block is outward-wound: every triangle's
/// facet normal points away from the cube's centre.
///
/// Per triangle rather than a divergence-theorem volume, because the -X,
/// -Y and -Z faces of `[0,1]^3` lie on the coordinate planes, where a
/// flipped triangle adds nothing to a volume taken about the origin.
#[test]
fn unit_cube_mesh_triangles_each_face_outward() {
    let mesh = unit_cube_mesh();
    let corner =
        |i: u32| -> [f32; 3] { std::array::from_fn(|k| mesh.vertices[3 * i as usize + k]) };
    let corner_count = (mesh.vertices.len() / 3) as f32;
    let centre: [f32; 3] = std::array::from_fn(|k| {
        mesh.vertices.iter().skip(k).step_by(3).sum::<f32>() / corner_count
    });

    for (t, tri) in mesh.indices.chunks_exact(3).enumerate() {
        let [a, b, c] = [corner(tri[0]), corner(tri[1]), corner(tri[2])];
        let normal = compute_facet_normal(a, b, c);
        let outward: f32 = (0..3)
            .map(|k| normal[k] * ((a[k] + b[k] + c[k]) / 3.0 - centre[k]))
            .sum();
        assert!(
            outward > 0.0,
            "triangle {t} {tri:?} has facet normal {normal:?}, which does not \
                 point out of the cube (dot with centroid - centre = {outward})"
        );
    }
}

/// Helper: [`unit_cube_mesh`]'s `[0,1]^3` corners expressed in reify's
/// SI-metre model space as `[0, 0.030]^3` — a 30 mm cube, topology
/// unchanged.
///
/// Shared by every test that pins an export writer's LENGTH REGIME (3MF and
/// both STL writers): 0.030 m is the fixture value whose f32 metre→mm
/// conversion is measured on [`MM_PER_METRE_F32`], so the same cube pins
/// magnitude and exactness for every writer that makes the millimetre
/// promise.
fn cube_30mm_mesh() -> Mesh {
    let mut mesh = unit_cube_mesh();
    for v in &mut mesh.vertices {
        *v *= 0.030_f32;
    }
    mesh
}

#[test]
fn write_3mf_box_produces_valid_3mf_package() {
    use std::io::Cursor;
    let mesh = unit_cube_mesh();
    let tri_count = mesh.indices.len() / 3; // 12
    let vert_count = mesh.vertices.len() / 3; // 8

    let mut buf = Vec::new();
    write_3mf(&mesh, ThreeMfOptions::default(), &mut buf)
        .expect("write_3mf should succeed");

    // --- ZIP structure assertions ---
    let mut archive = zip::ZipArchive::new(Cursor::new(&buf))
        .expect("output should be a valid ZIP archive");

    // Required OPC parts
    let names: std::collections::HashSet<String> = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().to_string())
        .collect();
    assert!(names.contains("[Content_Types].xml"), "missing [Content_Types].xml");
    assert!(names.contains("_rels/.rels"), "missing _rels/.rels");
    assert!(names.contains("3D/3dmodel.model"), "missing 3D/3dmodel.model");

    // --- 3dmodel.model content assertions ---
    let mut model_file = archive.by_name("3D/3dmodel.model").unwrap();
    let mut model_xml = String::new();
    std::io::Read::read_to_string(&mut model_file, &mut model_xml).unwrap();

    let actual_triangles = model_xml.matches("<triangle ").count();
    assert_eq!(actual_triangles, tri_count,
        "expected {tri_count} <triangle> elements, got {actual_triangles}");

    let actual_verts = model_xml.matches("<vertex ").count();
    assert_eq!(actual_verts, vert_count,
        "expected {vert_count} <vertex> elements, got {actual_verts}");

    // --- Determinism: two calls on the same mesh produce byte-identical output ---
    let mut buf2 = Vec::new();
    write_3mf(&mesh, ThreeMfOptions::default(), &mut buf2)
        .expect("second write_3mf should succeed");
    assert_eq!(buf, buf2, "write_3mf must be byte-deterministic");
}

/// Write a 30 mm cube through [`write_3mf`] and read the package back:
/// returns the `3D/3dmodel.model` XML plus every `<vertex>`'s parsed
/// `[x, y, z]`.
///
/// The mesh is the unit cube's `[0,1]^3` corners expressed in reify's
/// SI-metre model space as `[0, 0.030]^3` — topology unchanged. Shared by
/// the two tests that pin the writer's length regime: one asserts the unit
/// DECLARATION and the coordinate MAGNITUDES agree, the other that the
/// metre→millimetre conversion adds no representation noise.
fn read_back_30mm_cube_3mf() -> (String, Vec<[f64; 3]>) {
    use std::io::Cursor;

    let mesh = cube_30mm_mesh();

    let mut buf = Vec::new();
    write_3mf(&mesh, ThreeMfOptions::default(), &mut buf)
        .expect("write_3mf should succeed");

    // `write_3mf` stores entries with CompressionMethod::Stored, so the
    // default-features-off `zip` dependency can read them back as-is.
    let mut archive = zip::ZipArchive::new(Cursor::new(&buf))
        .expect("output should be a valid ZIP archive");
    let mut model_file = archive.by_name("3D/3dmodel.model").unwrap();
    let mut model_xml = String::new();
    std::io::Read::read_to_string(&mut model_file, &mut model_xml).unwrap();
    drop(model_file);

    fn attr(tail: &str, name: &str) -> f64 {
        // Attributes appear in x, y, z order inside one element, and this
        // element's three attributes all precede the next element's, so
        // the FIRST match after the split point is the right one.
        let key = format!("{name}=\"");
        let start = tail.find(&key).expect("vertex must carry the attribute") + key.len();
        let end = tail[start..].find('"').expect("attribute must be quoted") + start;
        tail[start..end]
            .parse::<f64>()
            .unwrap_or_else(|_| panic!("vertex {name} must be a parsable number"))
    }

    let coords = model_xml
        .split("<vertex ")
        .skip(1)
        .map(|tail| [attr(tail, "x"), attr(tail, "y"), attr(tail, "z")])
        .collect();
    (model_xml, coords)
}

/// 3MF export must keep its unit DECLARATION and its vertex PAYLOAD in
/// agreement: reify model space is SI metres, the package declares
/// `unit="millimeter"`, so the vertices it carries must be millimetres.
///
/// The two halves DISAGREE today, and that asymmetry IS the defect. The
/// declaration half already passes — `write_3mf` hardcodes
/// `unit="millimeter"` — while the payload half fails, because the vertex
/// buffer is emitted verbatim with no metre→millimetre conversion. A 30 mm
/// cube is written as 0.030 and read by any 3MF consumer as 30 µm — a
/// 1000× shrink, the same mislabel as the STEP half of this bug.
///
/// The 1e-5 mm bound is derived, not guessed. `Mesh::vertices` is
/// `Vec<f32>` and the conversion is done in f32 (see `MM_PER_METRE_F32`),
/// so each emitted coordinate carries at most 2^-23 relative error — the
/// input's own representation error plus one re-rounding at the millimetre
/// magnitude. Across the two AABB endpoints that is 2·30·2^-23 ≈ 7.2e-6 mm
/// worst case, so 1e-5 is the tightest honest bound; 1e-6 (the f64 STEP
/// path's bound) is NOT derivable here. In practice the error is 0.0 — the
/// f32 re-rounding puts `0.030 m` exactly on `30` mm and `0.0` on `0.0` —
/// but that exactness is pinned by
/// `write_3mf_emits_exact_millimetre_coordinates_without_conversion_noise`,
/// NOT here: this test stays about the unit regime alone, so a change to
/// how coordinates are formatted can never fail it as a unit regression.
/// 1e-5 sits ~6 orders below the 0.030-vs-30.0 gap it guards, so it cannot
/// pass while the bug lives.
#[test]
fn write_3mf_declares_millimetres_and_scales_metre_vertices() {
    let (model_xml, coords) = read_back_30mm_cube_3mf();

    // (1) DECLARATION half — passes today, and is otherwise unasserted
    // anywhere in the tree.
    assert!(
        model_xml.contains("unit=\"millimeter\""),
        "3MF model part should declare unit=\"millimeter\""
    );

    // (2) PAYLOAD half — every <vertex x=".." y=".." z=".."/> value,
    // folded into a per-axis AABB.
    assert_eq!(coords.len(), 8, "a cube should emit 8 <vertex> elements");
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for c in &coords {
        for axis in 0..3 {
            min[axis] = min[axis].min(c[axis]);
            max[axis] = max[axis].max(c[axis]);
        }
    }

    for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
        let extent = max[axis] - min[axis];
        assert!(
            (extent - 30.0).abs() < 1e-5,
            "a 30 mm cube (0.030 m in reify model space) should span 30.0 mm on {name} in a \
                 millimetre-declared 3MF package, but the vertex AABB extent is {extent} \
                 (min {}, max {}) — declaration and payload disagree",
            min[axis],
            max[axis]
        );
    }
}

/// The metre→millimetre conversion must land EXACTLY on the millimetre
/// values the author wrote: the conversion arithmetic itself must add no
/// representation noise.
///
/// This is what makes the f32-vs-f64 choice at the emit site a TESTED
/// behaviour rather than a comment. Doing the multiply as
/// `f64::from(v) * 1000.0` emits `29.999999329447746` for a `0.030 m`
/// coordinate — comfortably inside the sibling unit-regime test's 1e-5 mm
/// AABB tolerance, so that test stays green, while every emitted
/// coordinate grows from 2 to 18 characters of false precision. The
/// measured table and the full reasoning live on `MM_PER_METRE_F32`.
///
/// Asserted on the PARSED values, not on the emitted decimal strings: the
/// property is exactness, and pinning the literal text would additionally
/// freeze the writer to f32 `{}` (shortest-round-trip) formatting, so a
/// legitimate formatting change — `{:.6}` for a picky consumer, a fixed
/// decimal count for byte-determinism — would fail here and read as a
/// precision regression when it is not.
///
/// The `==` comparisons are exact ON PURPOSE. Both endpoints are exactly
/// representable in f32 and in f64, so exact equality is the correct
/// predicate here, and any epsilon loose enough to be worth writing would
/// also admit the `29.999999329447746` this test exists to reject.
#[test]
fn write_3mf_emits_exact_millimetre_coordinates_without_conversion_noise() {
    let (_model_xml, coords) = read_back_30mm_cube_3mf();
    assert_eq!(coords.len(), 8, "a cube should emit 8 <vertex> elements");

    // The cube's corners are [0, 0.030]^3 m, so in millimetres every
    // emitted coordinate must be exactly 0 or exactly 30.
    for (i, c) in coords.iter().enumerate() {
        for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
            let v = c[axis];
            assert!(
                v == 0.0 || v == 30.0,
                "vertex {i} {name} = {v} — a [0, 0.030] m cube must emit exactly 0 or 30 in \
                     a millimetre-declared 3MF package; the metre→millimetre conversion is \
                     introducing avoidable representation noise (see MM_PER_METRE_F32)"
            );
        }
    }

    // ...and both values must actually OCCUR on every axis, so a collapsed
    // or all-zero payload cannot satisfy the check above vacuously.
    for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
        assert!(
            coords.iter().any(|c| c[axis] == 0.0),
            "no vertex carries {name} = 0"
        );
        assert!(
            coords.iter().any(|c| c[axis] == 30.0),
            "no vertex carries {name} = 30"
        );
    }
}

#[test]
fn write_3mf_malformed_mesh_returns_err() {
    // 4 indices — not a multiple of 3; must be rejected.
    let mesh = Mesh {
        vertices: vec![0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5, 0.5, 1.0],
        indices: vec![0, 1, 2, 3],
        normals: None,
    };
    let mut buf = Vec::new();
    let result = write_3mf(&mesh, ThreeMfOptions::default(), &mut buf);
    assert!(result.is_err(), "non-multiple-of-3 index buffer must return Err");
    assert_eq!(
        result.unwrap_err().kind(),
        std::io::ErrorKind::InvalidData,
        "error kind must be InvalidData"
    );
}

#[test]
fn write_3mf_malformed_vertex_buffer_returns_err() {
    // 7 floats — not a multiple of 3; the trailing dangling float must be
    // rejected rather than silently truncated (asymmetric-validation fix).
    let mesh = Mesh {
        vertices: vec![0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.5],
        indices: vec![],
        normals: None,
    };
    let mut buf = Vec::new();
    let result = write_3mf(&mesh, ThreeMfOptions::default(), &mut buf);
    assert!(result.is_err(), "non-multiple-of-3 vertex buffer must return Err");
    assert_eq!(
        result.unwrap_err().kind(),
        std::io::ErrorKind::InvalidData,
        "error kind must be InvalidData"
    );
}

#[test]
fn write_3mf_materials_gate_emits_w_3mf_no_materials() {
    use std::io::Cursor;
    let mesh = unit_cube_mesh();

    // (a) include_materials: true → warning emitted, geometry still written
    {
        let mut buf = Vec::new();
        let warnings = write_3mf(
            &mesh,
            ThreeMfOptions { color: None, include_materials: true, include_colors: false },
            &mut buf,
        )
        .expect("write_3mf with include_materials should succeed");

        assert_eq!(warnings, vec![ThreeMfWarning::NoMaterials],
            "include_materials:true must emit NoMaterials warning");
        assert_eq!(warnings[0].code(), "W_3MF_NO_MATERIALS",
            "NoMaterials.code() must return 'W_3MF_NO_MATERIALS'");

        // Geometry must still be present
        let mut archive = zip::ZipArchive::new(Cursor::new(&buf)).unwrap();
        let mut model_file = archive.by_name("3D/3dmodel.model").unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut model_file, &mut xml).unwrap();
        assert!(xml.matches("<triangle ").count() > 0,
            "geometry must be written even when include_materials:true");
    }

    // (b) include_colors: true → warning emitted
    {
        let mut buf = Vec::new();
        let warnings = write_3mf(
            &mesh,
            ThreeMfOptions { color: None, include_materials: false, include_colors: true },
            &mut buf,
        )
        .expect("write_3mf with include_colors should succeed");

        assert_eq!(warnings, vec![ThreeMfWarning::NoMaterials],
            "include_colors:true must emit NoMaterials warning");
    }

    // (c) default (both false) → no warnings
    {
        let mut buf = Vec::new();
        let warnings = write_3mf(&mesh, ThreeMfOptions::default(), &mut buf)
            .expect("write_3mf with defaults should succeed");

        assert!(warnings.is_empty(),
            "default ThreeMfOptions (both flags false) must produce no warnings");
    }
}

/// [RED step-1 / task δ #4763] `write_3mf` with `color: Some(Rgb8)` must:
/// (a) emit a `<basematerials id="2">` resource with `displaycolor="#8899AAFF"`
///     (uppercase hex + fixed FF alpha);
/// (b) add `pid="2" pindex="0"` to the `<object>` tag;
/// (c) write 12 triangles (geometry present);
/// (d) return an EMPTY warnings Vec (color present ⇒ NoMaterials suppressed
///     even when include_materials/include_colors are both true).
///
/// Fails to compile until step-2 adds `color: Option<Rgb8>` to ThreeMfOptions.
#[test]
fn write_3mf_color_emits_basematerials_and_suppresses_warning() {
    use crate::color::Rgb8;
    use std::io::Cursor;
    let mesh = unit_cube_mesh();
    let mut buf = Vec::new();
    let warnings = write_3mf(
        &mesh,
        ThreeMfOptions {
            color: Some(Rgb8 { r: 0x88, g: 0x99, b: 0xAA }),
            include_materials: true,
            include_colors: true,
        },
        &mut buf,
    )
    .expect("write_3mf with color should succeed");

    // (d) color present → warning suppressed even with include_* true
    assert!(
        warnings.is_empty(),
        "color present must suppress NoMaterials warning; got: {warnings:?}"
    );

    let mut archive = zip::ZipArchive::new(Cursor::new(&buf)).unwrap();
    let mut model_file = archive.by_name("3D/3dmodel.model").unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut model_file, &mut xml).unwrap();

    // (a) basematerials resource with exact displaycolor
    assert!(xml.contains("<basematerials"), "XML must contain <basematerials; xml:\n{xml}");
    assert!(
        xml.contains("displaycolor=\"#8899AAFF\""),
        "displaycolor must be uppercase hex + FF alpha; xml:\n{xml}"
    );

    // (b) object tag carries pid and pindex
    assert!(xml.contains("pid=\"2\""), "object must carry pid=\"2\"; xml:\n{xml}");
    assert!(xml.contains("pindex=\"0\""), "object must carry pindex=\"0\"; xml:\n{xml}");

    // (c) geometry still present
    let tri_count = xml.matches("<triangle ").count();
    assert_eq!(tri_count, 12, "unit cube must have 12 triangles; got {tri_count}");
}

// ── Export-options surface (task ε: STEPVersion → schema selection) ──────

/// Pins the kernel-neutral export-options surface introduced for STEP
/// schema selection. `StepSchema` is a kernel-agnostic enum whose
/// `as_str()` yields the DSL `STEPVersion` variant names ("AP203" /
/// "AP214" / "AP242"); the OCCT-private token mapping (AP214→AP214DIS,
/// AP242→AP242DIS) lives in `occt_wrapper.cpp`, NOT here. The default
/// schema is AP214, matching the DSL `STEPOutput.version` default.
#[test]
fn step_schema_default_and_as_str() {
    // Default schema is AP214 (mirrors STEPOutput.version's DSL default).
    assert_eq!(StepSchema::default(), StepSchema::Ap214);

    // as_str() yields the DSL variant names (kernel-neutral), NOT the
    // OCCT-private write.step.schema tokens.
    assert_eq!(StepSchema::Ap203.as_str(), "AP203");
    assert_eq!(StepSchema::Ap214.as_str(), "AP214");
    assert_eq!(StepSchema::Ap242.as_str(), "AP242");
}

/// `ExportOptions` carries per-export knobs; its `Default` selects the
/// default STEP schema (AP214), so an absent DSL `version` round-trips to
/// the same schema OCCT would write today.
#[test]
fn export_options_default_is_ap214() {
    let opts = ExportOptions::default();
    assert_eq!(opts.step_schema, StepSchema::Ap214);
}

/// `ExportWarning` is the kernel-neutral signal the OCCT writer raises on
/// honest AP242→AP214 degradation; the reify-eval driver translates it
/// into a user-facing diagnostic. It must be constructible and `Eq`.
#[test]
fn export_warning_is_constructible_and_eq() {
    let w = ExportWarning::StepAp242Fallback;
    assert_eq!(w, ExportWarning::StepAp242Fallback);
}

// ── Export-format spelling vocabulary ────────────────────────────────────

/// A variant whose every spelling another variant already claims is
/// unreachable by `from_spelling`; this fails for it as for an empty list.
#[test]
fn every_export_format_is_reachable_by_some_spelling() {
    for format in ExportFormat::iter() {
        assert!(
            ExportFormat::all_spellings().any(|s| ExportFormat::from_spelling(s) == Some(format)),
            "{format:?} is named by no spelling"
        );
    }
}

/// The single literal pin of the user-facing vocabulary: which format each
/// spelling names, in the order the GUI's `reify_export` schema advertises.
#[test]
fn all_spellings_name_their_formats_in_declaration_order() {
    assert_eq!(
        ExportFormat::all_spellings()
            .map(|s| (s, ExportFormat::from_spelling(s)))
            .collect::<Vec<_>>(),
        [
            ("step", Some(ExportFormat::Step)),
            ("stp", Some(ExportFormat::Step)),
            ("stl", Some(ExportFormat::Stl)),
            ("obj", Some(ExportFormat::Obj)),
            ("3mf", Some(ExportFormat::ThreeMF)),
        ]
    );
}

/// The CLI case-folds a file suffix before lookup, so an uppercase spelling
/// would be unreachable from the CLI.
#[test]
fn every_spelling_is_lowercase_ascii() {
    for s in ExportFormat::all_spellings() {
        assert!(
            s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()),
            "spelling {s:?} is not lowercase ASCII"
        );
    }
}

#[test]
fn from_spelling_refuses_a_spelling_no_format_has() {
    for s in ["dxf", "", "STEP", ".step"] {
        assert_eq!(ExportFormat::from_spelling(s), None, "{s:?}");
    }
}

// ── Zero-triangle precondition for mesh exports ──────────────────────────

/// A mesh with no triangle is refused for every mesh format, as a contract
/// violation naming zero triangles and the format.
#[test]
fn require_triangles_for_export_refuses_an_empty_mesh() {
    let empty = Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        normals: None,
    };
    for format in [ExportFormat::Stl, ExportFormat::ThreeMF] {
        match require_triangles_for_export(&empty, format) {
            Err(crate::ExportError::Kernel(crate::KernelFault::ContractViolation { detail })) => {
                assert!(
                    detail.contains("zero triangles"),
                    "{format:?}: expected a detail naming zero triangles, got: {detail}"
                );
                assert!(
                    detail.contains(&format!("{format:?}")),
                    "{format:?}: expected a detail naming the format, got: {detail}"
                );
            }
            other => panic!("{format:?}: expected Kernel(ContractViolation), got {other:?}"),
        }
    }
}

#[test]
fn require_triangles_for_export_accepts_a_one_triangle_mesh() {
    let one_triangle = Mesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2],
        normals: None,
    };
    for format in [ExportFormat::Stl, ExportFormat::ThreeMF] {
        if let Err(e) = require_triangles_for_export(&one_triangle, format) {
            panic!("{format:?}: a one-triangle mesh must be exportable, got {e:?}");
        }
    }
}
