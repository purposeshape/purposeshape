//! Read back, and check, what `reify_ir::write_stl_binary` wrote.
//!
//! Binary STL is 80 header bytes, a `u32` little-endian triangle count at
//! 80..84, then a 50-byte record per triangle: a 12-byte facet normal, 9 f32
//! vertex coordinates, and a 2-byte attribute count.
//!
//! This module is deliberately NOT glob-exported from `lib.rs` (see the note
//! there); readers write `use reify_test_support::stl_bytes::binary_stl_aabb;`.

/// The per-axis AABB of every vertex in a binary STL payload, plus its
/// triangle count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StlAabb {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub triangles: usize,
}

impl StlAabb {
    /// `max - min` per axis.
    pub fn extent(&self) -> [f32; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }
}

/// Measure a binary STL payload, asserting its byte length agrees with its
/// declared triangle count.
///
/// An extent is the right invariant to measure: it survives everything that
/// legitimately varies — the tessellator's triangle count, facet ordering, and
/// where the body is centred — while remaining a strictly physical quantity.
/// Facet normals are skipped rather than checked: they are dimensionless unit
/// directions, so they carry no size or unit signal.
pub fn binary_stl_aabb(bytes: &[u8]) -> StlAabb {
    let facets = facets(bytes);
    let triangles = facets.len();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for vertex in facets.flatten() {
        for axis in 0..3 {
            min[axis] = min[axis].min(vertex[axis]);
            max[axis] = max[axis].max(vertex[axis]);
        }
    }
    StlAabb {
        min,
        max,
        triangles,
    }
}

/// The volume a binary STL payload encloses, in the payload's own units cubed
/// (mm³ for `write_stl_binary`), by the divergence theorem: the sum of
/// `v0 · (v1 × v2) / 6` over every facet, accumulated in `f64`.
///
/// Positive for a closed mesh whose facets wind outward. Unlike an extent, it
/// measures the whole surface, so a mesh that dropped faces or flattened a
/// curved wall shows up as a deficit even when its AABB is intact.
pub fn binary_stl_enclosed_volume(bytes: &[u8]) -> f64 {
    let widen = |v: [f32; 3]| v.map(f64::from);
    facets(bytes)
        .map(|[v0, v1, v2]| {
            let (a, b, c) = (widen(v0), widen(v1), widen(v2));
            let b_cross_c = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            (a[0] * b_cross_c[0] + a[1] * b_cross_c[1] + a[2] * b_cross_c[2]) / 6.0
        })
        .sum()
}

/// The edge topology of a binary STL payload: whether its surface is closed
/// and consistently oriented, and how many edge-connected pieces it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StlEdgeTopology {
    /// Every undirected edge is used by exactly two facets, once in each
    /// direction, and no facet has a repeated vertex. False for an empty
    /// payload, which has no surface to close.
    pub closed_and_consistently_oriented: bool,
    /// The connected components of the facets, two facets being connected
    /// when they share an edge (sharing only a vertex does not connect them).
    pub components: usize,
}

/// Weld a binary STL payload's vertices by their exact f32 bits and measure
/// its edge topology.
///
/// Exact-bit welding is right for a writer that stores each mesh vertex once
/// and emits the same bits for every facet that uses it, as
/// `write_stl_binary` does. A closed, consistently oriented surface is what
/// the enclosed-volume reading assumes, so measure this before trusting
/// [`binary_stl_enclosed_volume`].
pub fn binary_stl_edge_topology(bytes: &[u8]) -> StlEdgeTopology {
    use std::collections::HashMap;

    let mut vertex_ids: HashMap<[u32; 3], usize> = HashMap::new();
    let triangles: Vec<[usize; 3]> = facets(bytes)
        .map(|facet| {
            facet.map(|vertex| {
                let next = vertex_ids.len();
                *vertex_ids.entry(vertex.map(f32::to_bits)).or_insert(next)
            })
        })
        .collect();

    // Directed-edge use counts, and the facets on each undirected edge.
    let mut directed: HashMap<(usize, usize), usize> = HashMap::new();
    let mut by_edge: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    let mut degenerate = false;
    for (facet, &[a, b, c]) in triangles.iter().enumerate() {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            degenerate |= u == v;
            *directed.entry((u, v)).or_default() += 1;
            by_edge.entry((u.min(v), u.max(v))).or_default().push(facet);
        }
    }
    let closed_and_consistently_oriented = !triangles.is_empty()
        && !degenerate
        && directed
            .iter()
            .all(|(&(u, v), &uses)| uses == 1 && directed.get(&(v, u)) == Some(&1));

    // Union-find over facets joined by a shared edge.
    let mut parent: Vec<usize> = (0..triangles.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for sharing in by_edge.values() {
        for &other in &sharing[1..] {
            let (ra, rb) = (root(&mut parent, sharing[0]), root(&mut parent, other));
            parent[ra] = rb;
        }
    }
    let components = (0..triangles.len())
        .filter(|&i| root(&mut parent, i) == i)
        .count();

    StlEdgeTopology {
        closed_and_consistently_oriented,
        components,
    }
}

/// A right circular cylinder whose axis runs along Z, in millimetres.
#[derive(Debug, Clone, Copy)]
pub struct CylinderAlongZ {
    pub radius_mm: f64,
    pub length_mm: f64,
}

/// Assert a binary STL payload is a non-empty tessellation of `cylinder` by an
/// exporter whose chords stay within `chord_sagitta_mm` of the surface.
///
/// Every bound follows from that sagitta s, for nodes on the surface:
/// - a chord with sagitta s subtends a half-angle θ with cos θ = 1 − s/r, so
///   the node nearest each extreme direction sits at least r − s out, and each
///   transverse extent lies in [2(r − s), 2r];
/// - the axial extent is the length between the planar caps;
/// - an inscribed polygon whose chords each subtend at most 2θ keeps at least
///   sin(2θ)/(2θ) of the disk's area, so the enclosed volume's relative
///   deficit is at most 1 − sin(2θ)/(2θ), about 4s/(3r).
#[track_caller]
pub fn assert_binary_stl_is_cylinder_along_z(
    bytes: &[u8],
    cylinder: CylinderAlongZ,
    chord_sagitta_mm: f64,
) {
    const F32_STORAGE_SLACK_MM: f64 = 1e-3;
    let CylinderAlongZ {
        radius_mm,
        length_mm,
    } = cylinder;
    assert!(
        0.0 < chord_sagitta_mm && chord_sagitta_mm < radius_mm,
        "the chord sagitta must lie in (0, r) = (0, {radius_mm}) mm, got {chord_sagitta_mm} mm"
    );

    let aabb = binary_stl_aabb(bytes);
    assert!(
        aabb.triangles > 0,
        "the STL must carry the cylinder, got {} bytes and 0 triangles",
        bytes.len()
    );
    let [x_extent, y_extent, z_extent] = aabb.extent().map(f64::from);
    let transverse = 2.0 * (radius_mm - chord_sagitta_mm)..=2.0 * radius_mm + F32_STORAGE_SLACK_MM;
    for (axis, extent) in [("x", x_extent), ("y", y_extent)] {
        assert!(
            transverse.contains(&extent),
            "{axis} extent must span the {} mm disk within the {chord_sagitta_mm} mm \
             sagitta ({transverse:?}), got {extent} mm",
            2.0 * radius_mm
        );
    }
    assert!(
        (z_extent - length_mm).abs() <= F32_STORAGE_SLACK_MM,
        "z extent must be the {length_mm} mm length between planar caps, got {z_extent} mm"
    );

    let chord_angle = 2.0 * (1.0 - chord_sagitta_mm / radius_mm).acos();
    let max_volume_deficit = 1.0 - chord_angle.sin() / chord_angle;
    let analytic = std::f64::consts::PI * radius_mm * radius_mm * length_mm;
    let enclosed = binary_stl_enclosed_volume(bytes);
    let relative_error = (enclosed - analytic).abs() / analytic;
    assert!(
        relative_error <= max_volume_deficit,
        "the STL must enclose the cylinder's {analytic} mm³ within the sagitta's \
         {max_volume_deficit} relative deficit, got {enclosed} mm³ (relative error \
         {relative_error})"
    );
}

/// The three vertices of every facet record, after asserting the payload's
/// byte length agrees with its declared triangle count.
fn facets(bytes: &[u8]) -> impl ExactSizeIterator<Item = [[f32; 3]; 3]> + '_ {
    assert!(
        bytes.len() >= 84,
        "a binary STL must carry at least an 80-byte header and a u32 count, got {} bytes",
        bytes.len()
    );
    let n_triangles = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    assert_eq!(
        bytes.len(),
        84 + 50 * n_triangles,
        "binary STL byte length must equal 84 + 50*count"
    );
    bytes[84..].chunks_exact(50).map(|record| {
        std::array::from_fn(|vertex| {
            std::array::from_fn(|axis| {
                let at = 12 + vertex * 12 + axis * 4;
                f32::from_le_bytes(record[at..at + 4].try_into().unwrap())
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{
        CylinderAlongZ, StlEdgeTopology, assert_binary_stl_is_cylinder_along_z, binary_stl_aabb,
        binary_stl_edge_topology, binary_stl_enclosed_volume,
    };
    use crate::mesh_fixtures::prismatic_box_mesh;
    use reify_ir::{Mesh, write_stl_binary};

    fn stl_of(mesh: &Mesh) -> Vec<u8> {
        let mut bytes = Vec::new();
        write_stl_binary(mesh, &mut bytes).expect("write_stl_binary should accept the fixture");
        bytes
    }

    /// A 10 × 20 × 30 mm box: distinct sides catch an axis or offset slip in
    /// the record walk, and the writer's metre → millimetre scale shows in
    /// every number.
    fn box_10_20_30_mm() -> Mesh {
        prismatic_box_mesh(0.01, 0.02, 0.03)
    }

    #[test]
    fn aabb_reads_every_vertex_of_every_record_in_millimetres() {
        let aabb = binary_stl_aabb(&stl_of(&box_10_20_30_mm()));
        assert_eq!(aabb.triangles, 12);
        assert_eq!(aabb.min, [0.0, 0.0, 0.0]);
        let [x, y, z] = aabb.extent();
        assert!(
            (x - 10.0).abs() <= 1e-4 && (y - 20.0).abs() <= 1e-4 && (z - 30.0).abs() <= 1e-4,
            "extent must be 10 × 20 × 30 mm, got {:?}",
            aabb.extent()
        );
    }

    #[test]
    fn enclosed_volume_of_an_outward_wound_box_is_its_volume_in_cubic_millimetres() {
        let enclosed = binary_stl_enclosed_volume(&stl_of(&box_10_20_30_mm()));
        assert!(
            (enclosed - 6000.0).abs() <= 6000.0 * 1e-6,
            "a 10 × 20 × 30 mm box encloses 6000 mm³, got {enclosed}"
        );
    }

    #[test]
    fn reversed_winding_negates_the_enclosed_volume() {
        let mut inward = box_10_20_30_mm();
        for triangle in inward.indices.chunks_exact_mut(3) {
            triangle.swap(1, 2);
        }
        let outward = binary_stl_enclosed_volume(&stl_of(&box_10_20_30_mm()));
        let reversed = binary_stl_enclosed_volume(&stl_of(&inward));
        assert_eq!(reversed, -outward);
    }

    #[test]
    #[should_panic(expected = "84 + 50*count")]
    fn a_payload_shorter_than_its_declared_count_is_refused() {
        let mut bytes = stl_of(&box_10_20_30_mm());
        bytes.truncate(bytes.len() - 50);
        binary_stl_aabb(&bytes);
    }
    /// A prism over a regular `sides`-gon inscribed in a `radius_mm` circle,
    /// `length_mm` long along +Z, with outward-wound fan caps: what a
    /// tessellator that puts every node on the surface writes for a cylinder.
    fn inscribed_prism(radius_mm: f32, length_mm: f32, sides: u32) -> Mesh {
        let to_metres = 1e-3;
        let mut vertices = Vec::new();
        for z in [0.0, length_mm] {
            for side in 0..sides {
                let angle = std::f32::consts::TAU * side as f32 / sides as f32;
                vertices.extend([angle.cos() * radius_mm, angle.sin() * radius_mm, z]);
            }
        }
        vertices.extend([0.0, 0.0, 0.0, 0.0, 0.0, length_mm]);
        let (bottom_centre, top_centre) = (2 * sides, 2 * sides + 1);
        let mut indices = Vec::new();
        for side in 0..sides {
            let next = (side + 1) % sides;
            let (top, top_next) = (sides + side, sides + next);
            indices.extend([bottom_centre, next, side]);
            indices.extend([top_centre, top, top_next]);
            indices.extend([side, next, top_next]);
            indices.extend([side, top_next, top]);
        }
        Mesh {
            vertices: vertices.into_iter().map(|c| c * to_metres).collect(),
            indices,
            normals: None,
        }
    }

    const DISK: CylinderAlongZ = CylinderAlongZ {
        radius_mm: 3.0,
        length_mm: 50.0,
    };

    /// At r = 3 mm and s = 0.1 mm the chord half-angle is acos(1 − s/r) ≈
    /// 0.259 rad, so 13 sides (half-angle π/13 ≈ 0.242) is the coarsest
    /// regular polygon whose chords all stay within the sagitta.
    #[test]
    fn the_coarsest_prism_within_the_sagitta_is_accepted_as_the_cylinder() {
        let stl = stl_of(&inscribed_prism(3.0, 50.0, 13));
        assert_binary_stl_is_cylinder_along_z(&stl, DISK, 0.1);
    }

    /// Six sides leave a 0.4 mm sagitta, so the hexagon's flat-to-flat y
    /// extent, 2r·sin 60° ≈ 5.2 mm, falls short of 2(r − s) = 5.8 mm.
    #[test]
    #[should_panic(expected = "y extent must span the 6 mm disk")]
    fn a_prism_coarser_than_the_sagitta_is_refused() {
        let stl = stl_of(&inscribed_prism(3.0, 50.0, 6));
        assert_binary_stl_is_cylinder_along_z(&stl, DISK, 0.1);
    }

    /// Twelve sides put a node on every axis, so both transverse extents are
    /// exactly 6 mm, but each chord's sagitta is r(1 − cos 15°) ≈ 0.102 mm and
    /// the dodecagon loses 1 − sin 30°/(π/6) ≈ 4.51 % of the disk, past the
    /// 0.1 mm sagitta's 4.40 %.
    #[test]
    #[should_panic(expected = "relative deficit")]
    fn a_prism_with_full_extents_but_too_little_volume_is_refused() {
        let stl = stl_of(&inscribed_prism(3.0, 50.0, 12));
        assert_binary_stl_is_cylinder_along_z(&stl, DISK, 0.1);
    }

    #[test]
    #[should_panic(expected = "z extent must be the 50 mm length")]
    fn a_prism_of_the_wrong_length_is_refused() {
        let stl = stl_of(&inscribed_prism(3.0, 40.0, 64));
        assert_binary_stl_is_cylinder_along_z(&stl, DISK, 0.1);
    }

    /// A mesh over millimetre `vertices` (stored in metres, as
    /// `write_stl_binary` expects) and the facets `indices`.
    fn mesh_mm(vertices: &[[f32; 3]], indices: &[u32]) -> Mesh {
        Mesh {
            vertices: vertices.iter().flatten().map(|c| c * 1e-3).collect(),
            indices: indices.to_vec(),
            normals: None,
        }
    }

    const TETRA_VERTICES: [[f32; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    /// The four faces of [`TETRA_VERTICES`], each wound outward.
    const TETRA_FACES: [u32; 12] = [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3];

    #[test]
    fn an_outward_wound_tetrahedron_is_closed_oriented_and_one_piece() {
        let topology = binary_stl_edge_topology(&stl_of(&mesh_mm(&TETRA_VERTICES, &TETRA_FACES)));
        assert_eq!(
            topology,
            StlEdgeTopology {
                closed_and_consistently_oriented: true,
                components: 1,
            }
        );
    }

    #[test]
    fn a_two_facet_strip_is_open_and_one_piece() {
        let strip = mesh_mm(
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            &[0, 1, 2, 0, 2, 3],
        );
        let topology = binary_stl_edge_topology(&stl_of(&strip));
        assert_eq!(
            topology,
            StlEdgeTopology {
                closed_and_consistently_oriented: false,
                components: 1,
            }
        );
    }

    /// Flipping one face keeps every edge used twice but runs three of them
    /// the same way twice.
    #[test]
    fn a_tetrahedron_with_one_flipped_face_is_closed_but_not_oriented() {
        let mut faces = TETRA_FACES;
        faces.swap(10, 11);
        let topology = binary_stl_edge_topology(&stl_of(&mesh_mm(&TETRA_VERTICES, &faces)));
        assert!(!topology.closed_and_consistently_oriented, "got {topology:?}");
        assert_eq!(topology.components, 1);
    }

    /// Two tetrahedra touching at one vertex: closed, but two pieces, since a
    /// shared vertex is not a shared edge.
    #[test]
    fn two_tetrahedra_meeting_at_a_vertex_are_two_components() {
        let mut vertices = TETRA_VERTICES.to_vec();
        vertices.extend([[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]]);
        // The point reflection of the first tetrahedron through vertex 0
        // (1 -> 4, 2 -> 5, 3 -> 6). A reflection reverses winding, so each
        // mapped face is flipped to stay outward.
        let mut faces = TETRA_FACES.to_vec();
        faces.extend([0, 4, 5, 0, 6, 4, 0, 5, 6, 4, 6, 5]);
        let topology = binary_stl_edge_topology(&stl_of(&mesh_mm(&vertices, &faces)));
        assert_eq!(
            topology,
            StlEdgeTopology {
                closed_and_consistently_oriented: true,
                components: 2,
            }
        );
    }

    #[test]
    fn a_header_only_stl_has_no_closed_surface_and_no_component() {
        let empty = Mesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            normals: None,
        };
        assert_eq!(
            binary_stl_edge_topology(&stl_of(&empty)),
            StlEdgeTopology {
                closed_and_consistently_oriented: false,
                components: 0,
            }
        );
    }

    #[test]
    #[should_panic(expected = "the STL must carry the cylinder")]
    fn a_header_only_stl_is_refused() {
        let empty = Mesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            normals: None,
        };
        assert_binary_stl_is_cylinder_along_z(&stl_of(&empty), DISK, 0.1);
    }
}
