//! Bounding box, volume and centroid of one tessellated body, for the
//! design-health manifest (task 5390). Pure geometry over [`reify_ir::Mesh`]
//! (SI metres): no kernel query, so the values carry the tessellation's
//! accuracy, not the exact solid's.

#[cfg(test)]
mod tests {
    use reify_ir::Mesh;

    use super::{Bounds, MeshProperties};

    const SIDE: f32 = 0.01;

    /// The cube `origin + [0, SIDE]^3` as 8 shared vertices and 12 outward-wound
    /// triangles.
    fn cube(origin: [f32; 3]) -> Mesh {
        let [x, y, z] = origin;
        let s = SIDE;
        #[rustfmt::skip]
        let vertices = vec![
            x, y, z,          x + s, y, z,          x + s, y + s, z,          x, y + s, z,
            x, y, z + s,      x + s, y, z + s,      x + s, y + s, z + s,      x, y + s, z + s,
        ];
        #[rustfmt::skip]
        let indices = vec![
            0, 2, 1,  0, 3, 2, // z = 0, facing -z
            4, 5, 6,  4, 6, 7, // z = s, facing +z
            0, 1, 5,  0, 5, 4, // y = 0, facing -y
            3, 7, 6,  3, 6, 2, // y = s, facing +y
            0, 4, 7,  0, 7, 3, // x = 0, facing -x
            1, 2, 6,  1, 6, 5, // x = s, facing +x
        ];
        Mesh {
            vertices,
            indices,
            normals: None,
        }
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
}
