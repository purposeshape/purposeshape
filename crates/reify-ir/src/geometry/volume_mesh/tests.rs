use super::*;

/// Verify the v0.3 `VolumeMesh` struct and `ElementOrderTag` enum round-trip
/// through both P1 (4-node tetrahedron) and P2 (10-node tetrahedron) element
/// orders, and that `Clone` + `Debug` derives are intact so the type can be
/// stored in `RealizationCache<VolumeMesh>` and logged through tracing.
///
/// The struct is the surface→volume meshing pipeline's output payload —
/// `reify-solver-elastic` (sibling task #2914) reads it to assemble FEA
/// stiffness matrices, so the field shape and element-order discriminator
/// are part of the public API contract.
#[test]
fn volume_mesh_struct_round_trip_with_p1_and_p2_element_order_tags() {
    // P1 tetrahedron: 4 corner vertices, 4 indices per element.
    let p1_mesh = VolumeMesh {
        vertices: vec![
            0.0, 0.0, 0.0, // v0
            1.0, 0.0, 0.0, // v1
            0.0, 1.0, 0.0, // v2
            0.0, 0.0, 1.0, // v3
        ],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![0, 1, 2, 3],
            order: ElementOrderTag::P1,
        },
        normals: None,
        boundary: None,
    };
    assert_eq!(
        p1_mesh.vertices.len(),
        12,
        "P1 tet has 4 vertices × 3 floats = 12 flat coordinates"
    );
    assert_eq!(
        p1_mesh.tet_indices().expect("tet mesh has tet_indices").len(),
        4,
        "P1 tet has 4 corner indices (one tetrahedron)"
    );
    assert_eq!(p1_mesh.element_order(), Some(ElementOrderTag::P1));

    // P2 tetrahedron: 4 corner + 6 edge-midpoint vertices = 10 nodes per element.
    let p2_mesh = VolumeMesh {
        vertices: vec![
            0.0, 0.0, 0.0, // v0 (corner)
            1.0, 0.0, 0.0, // v1 (corner)
            0.0, 1.0, 0.0, // v2 (corner)
            0.0, 0.0, 1.0, // v3 (corner)
            0.5, 0.0, 0.0, // v4 (mid 0-1)
            0.5, 0.5, 0.0, // v5 (mid 1-2)
            0.0, 0.5, 0.0, // v6 (mid 0-2)
            0.0, 0.0, 0.5, // v7 (mid 0-3)
            0.5, 0.0, 0.5, // v8 (mid 1-3)
            0.0, 0.5, 0.5, // v9 (mid 2-3)
        ],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
            order: ElementOrderTag::P2,
        },
        normals: None,
        boundary: None,
    };
    assert_eq!(
        p2_mesh.tet_indices().expect("tet mesh has tet_indices").len(),
        10,
        "P2 tet has 10 indices per element (4 corner + 6 edge midpoints, Gmsh canonical order)"
    );
    assert_ne!(
        ElementOrderTag::P1,
        ElementOrderTag::P2,
        "P1 and P2 are distinct discriminants"
    );

    // Clone + Debug derives are part of the public surface so the type can
    // be stored in caches and logged through tracing.
    let cloned = p1_mesh.clone();
    let _ = format!("{:?}", cloned);
}

// ──────────────────────────────────────────────────────────────────
// VolumeConnectivity — one-element-family-per-mesh discriminated union
// (task 4986, C-1). `Tet` carries an `ElementOrderTag` (P1/P2); `Hex`
// and `Wedge` are P1-only (no order field) — illegal states (e.g. a P2
// hex, or a mesh mixing tet + hex indices) are unrepresentable by
// construction.
// ──────────────────────────────────────────────────────────────────

/// Construct one `VolumeMesh` per element family (P1 tet, P2 tet, hex,
/// wedge) via `connectivity: VolumeConnectivity::…` and verify the
/// convenience accessors (`tet_indices`, `element_order`, `hex_indices`,
/// `wedge_indices`) report `Some` only for their own variant's family
/// and `None` for every other family. Also pins that `vertex`/
/// `vertex_f64` keep reading the flat stride-3 `vertices` buffer
/// unchanged regardless of which connectivity family is stored.
#[test]
fn volume_mesh_connectivity_accessors_distinguish_tet_hex_wedge() {
    let p1_tet = VolumeMesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![0, 1, 2, 3],
            order: ElementOrderTag::P1,
        },
        normals: None,
        boundary: None,
    };
    assert_eq!(p1_tet.tet_indices(), Some(&[0u32, 1, 2, 3][..]));
    assert_eq!(p1_tet.element_order(), Some(ElementOrderTag::P1));
    assert_eq!(p1_tet.hex_indices(), None, "a tet mesh has no hex_indices");
    assert_eq!(p1_tet.wedge_indices(), None, "a tet mesh has no wedge_indices");
    // (f) vertex/vertex_f64 read the flat stride-3 buffer unchanged.
    assert_eq!(p1_tet.vertex(1), Some([1.0, 0.0, 0.0]));
    assert_eq!(p1_tet.vertex_f64(1), Some([1.0_f64, 0.0, 0.0]));

    let p2_tet = VolumeMesh {
        vertices: vec![0.0; 30],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
            order: ElementOrderTag::P2,
        },
        normals: None,
        boundary: None,
    };
    assert_eq!(
        p2_tet.tet_indices(),
        Some(&[0u32, 1, 2, 3, 4, 5, 6, 7, 8, 9][..])
    );
    assert_eq!(p2_tet.element_order(), Some(ElementOrderTag::P2));
    assert_eq!(p2_tet.hex_indices(), None);
    assert_eq!(p2_tet.wedge_indices(), None);

    let hex = VolumeMesh {
        vertices: vec![0.0; 24],
        connectivity: VolumeConnectivity::Hex {
            indices: vec![0, 1, 2, 3, 4, 5, 6, 7],
        },
        normals: None,
        boundary: None,
    };
    assert_eq!(hex.tet_indices(), None, "a hex mesh has no tet_indices");
    assert_eq!(
        hex.element_order(),
        None,
        "hex is P1-only — no order field to report"
    );
    assert_eq!(hex.hex_indices(), Some(&[0u32, 1, 2, 3, 4, 5, 6, 7][..]));
    assert_eq!(hex.wedge_indices(), None);

    let wedge = VolumeMesh {
        vertices: vec![0.0; 18],
        connectivity: VolumeConnectivity::Wedge {
            indices: vec![0, 1, 2, 3, 4, 5],
        },
        normals: None,
        boundary: None,
    };
    assert_eq!(wedge.tet_indices(), None);
    assert_eq!(
        wedge.element_order(),
        None,
        "wedge is P1-only — no order field to report"
    );
    assert_eq!(wedge.hex_indices(), None);
    assert_eq!(wedge.wedge_indices(), Some(&[0u32, 1, 2, 3, 4, 5][..]));
}

/// Verify the nodes-per-element stride helper reports the correct arity
/// for each element family: P1 tet = 4, P2 tet = 10, hex = 8, wedge = 6.
#[test]
fn volume_mesh_nodes_per_element_reports_correct_stride_per_family() {
    let with_connectivity = |connectivity: VolumeConnectivity| VolumeMesh {
        vertices: vec![],
        connectivity,
        normals: None,
        boundary: None,
    };
    assert_eq!(
        with_connectivity(VolumeConnectivity::Tet {
            indices: vec![],
            order: ElementOrderTag::P1,
        })
        .nodes_per_element(),
        4,
        "P1 tet: 4 corner nodes/element"
    );
    assert_eq!(
        with_connectivity(VolumeConnectivity::Tet {
            indices: vec![],
            order: ElementOrderTag::P2,
        })
        .nodes_per_element(),
        10,
        "P2 tet: 4 corner + 6 edge-midpoint nodes/element"
    );
    assert_eq!(
        with_connectivity(VolumeConnectivity::Hex { indices: vec![] }).nodes_per_element(),
        8,
        "hex8: 8 nodes/element"
    );
    assert_eq!(
        with_connectivity(VolumeConnectivity::Wedge { indices: vec![] }).nodes_per_element(),
        6,
        "wedge/PRI6: 6 nodes/element"
    );
}

// ──────────────────────────────────────────────────────────────────
// VolumeMesh::vertex — safe flat-XYZ indexing helper
//
// The helper centralises the overflow-safe bounds-check/indexing
// pattern previously inlined at reify-mesh-morph/src/boundary.rs
// and (parallel duplicate) laplacian.rs.
// ──────────────────────────────────────────────────────────────────

/// Verify `VolumeMesh::vertex` returns `Some([x, y, z])` for valid indices
/// and `None` for out-of-range or overflow inputs.
///
/// Fixture: 3-node mesh with distinct coordinates so each triple is
/// unambiguous.  The five sub-cases cover (a) first node, (b) last valid
/// node, (c) one-past-end, (d) u32::MAX overflow guard, and (e) empty mesh.
#[test]
fn volume_mesh_vertex_returns_some_for_valid_indices_and_none_for_out_of_range_or_overflow() {
    let mesh = VolumeMesh {
        vertices: vec![
            1.0, 2.0, 3.0, // v0
            4.0, 5.0, 6.0, // v1
            7.0, 8.0, 9.0, // v2
        ],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![],
            order: ElementOrderTag::P1,
        },
        normals: None,
        boundary: None,
    };

    // (a) first node
    assert_eq!(mesh.vertex(0), Some([1.0, 2.0, 3.0]));
    // (b) last valid node — base = 6, end = 9 == vertices.len()
    assert_eq!(mesh.vertex(2), Some([7.0, 8.0, 9.0]));
    // (c) one past end — base = 9, end = 12 > 9
    assert_eq!(mesh.vertex(3), None);
    // (d) large index — on 32-bit targets checked_mul(3) overflows; on
    //     64-bit (typical CI) it falls through to the `end > len` check.
    //     Either path returns None, which is what matters.
    assert_eq!(mesh.vertex(u32::MAX), None);

    // (e) empty mesh — any index is out of range
    let empty = VolumeMesh {
        vertices: vec![],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![],
            order: ElementOrderTag::P1,
        },
        normals: None,
        boundary: None,
    };
    assert_eq!(empty.vertex(0), None);
}

/// Verify `VolumeMesh::vertex_f64` widens f32 → f64 for a valid index
/// and passes `None` through from `vertex` for an out-of-range index.
///
/// Bounds-check coverage (one-past-end, u32::MAX overflow, empty mesh) is
/// already exercised by the f32 `vertex` test above; `vertex_f64` delegates
/// entirely to `vertex` and only maps the widening, so duplicating those
/// cases here would add maintenance overhead without testing new logic.
#[test]
fn volume_mesh_vertex_f64_widens_f32_to_f64_and_passes_through_none() {
    let mesh = VolumeMesh {
        vertices: vec![1.0f32, 2.0, 3.0],
        connectivity: VolumeConnectivity::Tet {
            indices: vec![],
            order: ElementOrderTag::P1,
        },
        normals: None,
        boundary: None,
    };
    // valid index — f32 values widened to f64
    assert_eq!(mesh.vertex_f64(0), Some([1.0_f64, 2.0, 3.0]));
    // out-of-range — None passes through from vertex
    assert_eq!(mesh.vertex_f64(1), None);
}

// ──────────────────────────────────────────────────────────────────
// ElementOrderTag — the per-order degree and tet-stride tables
// ──────────────────────────────────────────────────────────────────

#[test]
fn element_order_tag_polynomial_degree_is_one_for_p1_and_two_for_p2() {
    assert_eq!(ElementOrderTag::P1.polynomial_degree(), 1);
    assert_eq!(ElementOrderTag::P2.polynomial_degree(), 2);
}

#[test]
fn element_order_tag_nodes_per_tet_is_four_for_p1_and_ten_for_p2() {
    assert_eq!(ElementOrderTag::P1.nodes_per_tet(), 4);
    assert_eq!(ElementOrderTag::P2.nodes_per_tet(), 10);
}

#[test]
fn nodes_per_tet_matches_volume_mesh_nodes_per_element() {
    let with_connectivity = |connectivity: VolumeConnectivity| VolumeMesh {
        vertices: vec![],
        connectivity,
        normals: None,
        boundary: None,
    };
    for order in [ElementOrderTag::P1, ElementOrderTag::P2] {
        let mesh = with_connectivity(VolumeConnectivity::Tet {
            indices: vec![],
            order,
        });
        assert_eq!(
            mesh.nodes_per_element(),
            order.nodes_per_tet(),
            "{order:?}: VolumeMesh::nodes_per_element disagrees with ElementOrderTag::nodes_per_tet"
        );
    }
}
