//! Bounding box, volume and centroid of one tessellated body, for the
//! design-health manifest (task 5390). Pure geometry over [`reify_ir::Mesh`]
//! (SI metres): no kernel query, so the values carry the tessellation's
//! accuracy, not the exact solid's.

use reify_ir::Mesh;

/// An axis-aligned box, SI metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bounds {
    pub(crate) min: [f64; 3],
    pub(crate) max: [f64; 3],
}

/// What one tessellated body measures, SI units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MeshProperties {
    /// The box around every vertex; `None` for a mesh with no vertex.
    pub(crate) bbox: Option<Bounds>,
    /// The enclosed volume (m^3). Measured only for a mesh that satisfies the
    /// mesh contract ([`Mesh::check_mesh_contract`]: closed and consistently
    /// wound on its position weld), since only then does the sum not depend
    /// on the reference point. `None` for an empty, flat, open or
    /// inward-flipped mesh, one breaking another contract obligation, or a
    /// sum that is zero or not finite, rather than a made-up value.
    pub(crate) volume: Option<f64>,
    /// The centre of the enclosed volume (m); `None` exactly when `volume` is.
    pub(crate) centroid: Option<[f64; 3]>,
}

impl MeshProperties {
    /// Measure `mesh` by the divergence theorem: every triangle and a reference
    /// point span a signed tetrahedron, and the signed volumes and their
    /// volume-weighted centres sum, in f64, to the solid's. The reference point
    /// is the bbox minimum, which keeps the terms small for a body far from the
    /// origin. That sum is independent of the reference point only for a
    /// closed, consistently wound surface, so volume and centroid are measured
    /// only when `mesh` satisfies the mesh contract
    /// ([`Mesh::check_mesh_contract`], INV-GEO-1's one definition of Closed
    /// and ConsistentWinding); any other mesh keeps its bbox and gets `None`.
    pub(crate) fn of(mesh: &Mesh) -> Self {
        let Some(bbox) = bounds(&mesh.vertices) else {
            return Self {
                bbox: None,
                volume: None,
                centroid: None,
            };
        };
        if mesh.check_mesh_contract(0.0).is_err() {
            return Self {
                bbox: Some(bbox),
                volume: None,
                centroid: None,
            };
        }
        let origin = bbox.min;
        let vertex = |i: u32| -> Option<[f64; 3]> {
            let at = 3 * usize::try_from(i).ok()?;
            let xyz = mesh.vertices.get(at..at + 3)?;
            Some([0, 1, 2].map(|axis| f64::from(xyz[axis]) - origin[axis]))
        };

        let mut signed_volume = 0.0;
        let mut moment = [0.0; 3];
        for triangle in mesh.indices.chunks_exact(3) {
            let (Some(a), Some(b), Some(c)) = (
                vertex(triangle[0]),
                vertex(triangle[1]),
                vertex(triangle[2]),
            ) else {
                continue;
            };
            let tetrahedron = dot(a, cross(b, c)) / 6.0;
            signed_volume += tetrahedron;
            for axis in 0..3 {
                // The tetrahedron's centre is (origin + a + b + c) / 4, and the
                // origin is the local zero.
                moment[axis] += tetrahedron * (a[axis] + b[axis] + c[axis]) / 4.0;
            }
        }

        if signed_volume == 0.0 || !signed_volume.is_finite() {
            return Self {
                bbox: Some(bbox),
                volume: None,
                centroid: None,
            };
        }
        let centroid = [0, 1, 2].map(|axis| origin[axis] + moment[axis] / signed_volume);
        Self {
            bbox: Some(bbox),
            volume: Some(signed_volume.abs()),
            centroid: Some(centroid),
        }
    }
}

/// The box around the flat `[x, y, z, ...]` vertex list; `None` when it holds no
/// whole vertex.
fn bounds(vertices: &[f32]) -> Option<Bounds> {
    let mut points = vertices
        .chunks_exact(3)
        .map(|xyz| [0, 1, 2].map(|axis| f64::from(xyz[axis])));
    let first = points.next()?;
    Some(points.fold(
        Bounds {
            min: first,
            max: first,
        },
        |bounds, point| Bounds {
            min: [0, 1, 2].map(|axis| bounds.min[axis].min(point[axis])),
            max: [0, 1, 2].map(|axis| bounds.max[axis].max(point[axis])),
        },
    ))
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use reify_ir::Mesh;
    use reify_test_support::mesh_fixtures::prismatic_box_mesh;

    use super::{Bounds, MeshProperties};

    const SIDE: f32 = 0.01;

    /// The cube `origin + [0, SIDE]^3` as 8 shared vertices and 12 outward-wound
    /// triangles: the workspace box fixture, translated to `origin`.
    fn cube(origin: [f32; 3]) -> Mesh {
        let mut mesh = prismatic_box_mesh(SIDE, SIDE, SIDE);
        for vertex in mesh.vertices.chunks_exact_mut(3) {
            for (coordinate, offset) in vertex.iter_mut().zip(origin) {
                *coordinate += offset;
            }
        }
        mesh
    }

    /// The same triangles with every triangle owning its own three vertices,
    /// as OCCT's per-face-block output is unwelded.
    fn unwelded(mesh: &Mesh) -> Mesh {
        let vertices = mesh
            .indices
            .iter()
            .flat_map(|&i| mesh.vertices[3 * i as usize..3 * i as usize + 3].to_vec())
            .collect();
        Mesh {
            vertices,
            indices: (0..mesh.indices.len() as u32).collect(),
            normals: None,
        }
    }

    /// Whether triangle `triangle` (three indices) lies wholly in the plane
    /// `coordinate[axis] == plane`.
    fn lies_in(mesh: &Mesh, triangle: &[u32], axis: usize, plane: f32) -> bool {
        triangle
            .iter()
            .all(|&i| mesh.vertices[3 * i as usize + axis] == plane)
    }

    /// `mesh` without every triangle that lies wholly in the plane
    /// `coordinate[axis] == plane`: a cube with that face removed. Asserts that
    /// exactly the face's two triangles went, so a fixture change cannot quietly
    /// leave the face in.
    fn without_face(mesh: &Mesh, axis: usize, plane: f32) -> Mesh {
        let kept: Vec<u32> = mesh
            .indices
            .chunks_exact(3)
            .filter(|triangle| !lies_in(mesh, triangle, axis, plane))
            .flatten()
            .copied()
            .collect();
        assert_eq!(
            mesh.indices.len() - kept.len(),
            6,
            "removing the face {axis} = {plane} must drop exactly two triangles"
        );
        Mesh {
            vertices: mesh.vertices.clone(),
            indices: kept,
            normals: None,
        }
    }

    fn assert_close(actual: f64, expected: f64, tolerance: f64, what: &str) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "{what}: {actual} is not within {tolerance} of {expected}"
        );
    }

    /// The f32 side as the mesh stores it, widened exactly.
    fn side() -> f64 {
        f64::from(SIDE)
    }

    #[test]
    fn a_cube_has_its_bbox_volume_and_centre() {
        let props = MeshProperties::of(&cube([0.0; 3]));
        let s = side();
        assert_eq!(
            props.bbox,
            Some(Bounds {
                min: [0.0; 3],
                max: [s; 3]
            })
        );
        let volume = props.volume.expect("a closed cube has a volume");
        assert_close(volume, s * s * s, 1e-9 * s * s * s, "volume");
        let centroid = props.centroid.expect("a closed cube has a centroid");
        for axis in centroid {
            assert_close(axis, s / 2.0, 1e-12, "centroid");
        }
    }

    #[test]
    fn translating_a_cube_shifts_its_centroid_and_keeps_its_volume() {
        let offset = [0.03_f32, -0.02, 0.0];
        let base = MeshProperties::of(&cube([0.0; 3]));
        let moved = MeshProperties::of(&cube(offset));
        let (base_volume, moved_volume) = (base.volume.unwrap(), moved.volume.unwrap());
        // f32 vertices round at the offset's scale (about 4e-9 m), so compare
        // within that rounding rather than bit-exactly.
        assert_close(moved_volume, base_volume, 1e-5 * base_volume, "volume");
        let (base_centroid, moved_centroid) = (base.centroid.unwrap(), moved.centroid.unwrap());
        for axis in 0..3 {
            assert_close(
                moved_centroid[axis] - base_centroid[axis],
                f64::from(offset[axis]),
                1e-8,
                "centroid shift",
            );
        }
    }

    #[test]
    fn an_unwelded_triangle_soup_measures_as_its_welded_cube() {
        let welded = MeshProperties::of(&cube([0.0; 3]));
        let soup = MeshProperties::of(&unwelded(&cube([0.0; 3])));
        assert_eq!(soup.bbox, welded.bbox);
        assert_eq!(soup.volume, welded.volume);
        assert_eq!(soup.centroid, welded.centroid);
    }

    #[test]
    fn an_empty_mesh_has_no_bbox_volume_or_centroid() {
        let empty = Mesh {
            vertices: vec![],
            indices: vec![],
            normals: None,
        };
        let props = MeshProperties::of(&empty);
        assert_eq!(props.bbox, None);
        assert_eq!(props.volume, None);
        assert_eq!(props.centroid, None);
    }

    #[test]
    fn a_flat_quad_has_a_bbox_but_no_volume_or_centroid() {
        let s = SIDE;
        let quad = Mesh {
            vertices: vec![0.0, 0.0, 0.0, s, 0.0, 0.0, s, s, 0.0, 0.0, s, 0.0],
            indices: vec![0, 1, 2, 0, 2, 3],
            normals: None,
        };
        let props = MeshProperties::of(&quad);
        assert_eq!(
            props.bbox,
            Some(Bounds {
                min: [0.0; 3],
                max: [side(), side(), 0.0]
            })
        );
        assert_eq!(props.volume, None);
        assert_eq!(props.centroid, None);
    }

    #[test]
    fn a_tilted_flat_quad_has_no_volume_or_centroid() {
        // The plane x + y = SIDE does not contain the bbox minimum, so the
        // reference-point tetrahedra do not vanish.
        let s = SIDE;
        let quad = Mesh {
            vertices: vec![s, 0.0, 0.0, 0.0, s, 0.0, 0.0, s, s, s, 0.0, s],
            indices: vec![0, 1, 2, 0, 2, 3],
            normals: None,
        };
        let props = MeshProperties::of(&quad);
        assert_eq!(
            props.bbox,
            Some(Bounds {
                min: [0.0; 3],
                max: [side(); 3]
            })
        );
        assert_eq!(props.volume, None, "a flat quad encloses no volume");
        assert_eq!(props.centroid, None, "a flat quad has no volume centroid");
    }

    #[test]
    fn a_cube_missing_any_one_face_has_no_volume_or_centroid() {
        let full = MeshProperties::of(&cube([0.0; 3]));
        for axis in 0..3 {
            for plane in [0.0, SIDE] {
                let props = MeshProperties::of(&without_face(&cube([0.0; 3]), axis, plane));
                let what = format!("the cube without its face {axis} = {plane}");
                assert_eq!(props.bbox, full.bbox, "{what}: bbox");
                assert_eq!(props.volume, None, "{what}: volume");
                assert_eq!(props.centroid, None, "{what}: centroid");
            }
        }
    }

    #[test]
    fn an_open_ended_square_tube_has_no_volume_or_centroid() {
        // Its vector area is exactly zero, so a closure gate built on a
        // vector-area sum would accept it.
        let tube = without_face(&without_face(&cube([0.0; 3]), 2, 0.0), 2, SIDE);
        let props = MeshProperties::of(&tube);
        assert_eq!(props.volume, None, "an open tube encloses no volume");
        assert_eq!(props.centroid, None, "an open tube has no volume centroid");
    }

    #[test]
    fn a_cube_with_one_face_wound_inward_has_no_volume_or_centroid() {
        let outward = cube([0.0; 3]);
        let mut mesh = cube([0.0; 3]);
        let mut flipped = 0;
        for triangle in mesh.indices.chunks_exact_mut(3) {
            if lies_in(&outward, triangle, 2, SIDE) {
                triangle.swap(1, 2);
                flipped += 1;
            }
        }
        assert_eq!(flipped, 2, "the z = SIDE face is two triangles");
        let props = MeshProperties::of(&mesh);
        assert_eq!(props.volume, None, "an inconsistently wound cube");
        assert_eq!(props.centroid, None, "an inconsistently wound cube");
    }
}
