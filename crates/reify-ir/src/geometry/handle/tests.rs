use super::*;
use crate::geometry::GeometryQuery;

#[test]
fn b_rep_kind_face_and_edge_variants_exist() {
    // Construct and pattern-match the BRepKind::Edge variant.
    let edge_repr = BRepKind::Edge;
    match edge_repr {
        BRepKind::Edge => {}
        other => panic!("expected BRepKind::Edge, got {:?}", other),
    }

    // Construct and pattern-match the BRepKind::Face variant.
    let face_repr = BRepKind::Face;
    match face_repr {
        BRepKind::Face => {}
        other => panic!("expected BRepKind::Face, got {:?}", other),
    }

    // Edge and Face must be distinguishable from each other and from
    // existing variants (Wire/Shell/Solid/Compound).
    assert_ne!(BRepKind::Edge, BRepKind::Face);
    assert_ne!(BRepKind::Edge, BRepKind::Wire);
    assert_ne!(BRepKind::Face, BRepKind::Shell);
    assert_ne!(BRepKind::Edge, BRepKind::Solid);
    assert_ne!(BRepKind::Face, BRepKind::Compound);

    // Construct and pattern-match the new GeometryQuery::EdgeLength variant.
    let edge_len = GeometryQuery::EdgeLength(GeometryHandleId(7));
    match &edge_len {
        GeometryQuery::EdgeLength(id) => {
            assert_eq!(*id, GeometryHandleId(7));
        }
        _ => panic!("expected EdgeLength variant"),
    }

    // Construct and pattern-match GeometryQuery::EdgeTangent.
    let edge_tan = GeometryQuery::EdgeTangent(GeometryHandleId(11));
    match &edge_tan {
        GeometryQuery::EdgeTangent(id) => {
            assert_eq!(*id, GeometryHandleId(11));
        }
        _ => panic!("expected EdgeTangent variant"),
    }

    // Construct and pattern-match GeometryQuery::FaceNormal.
    let face_norm = GeometryQuery::FaceNormal(GeometryHandleId(13));
    match &face_norm {
        GeometryQuery::FaceNormal(id) => {
            assert_eq!(*id, GeometryHandleId(13));
        }
        _ => panic!("expected FaceNormal variant"),
    }
}

#[test]
fn brep_kind_vertex_variant_is_pattern_matchable_and_distinct() {
    let v = BRepKind::Vertex;
    match v {
        BRepKind::Vertex => {}
        other => panic!("expected BRepKind::Vertex, got {:?}", other),
    }

    // Vertex must be distinguishable from all other BRepKind variants.
    assert_ne!(BRepKind::Vertex, BRepKind::Edge);
    assert_ne!(BRepKind::Vertex, BRepKind::Face);
    assert_ne!(BRepKind::Vertex, BRepKind::Solid);
    assert_ne!(BRepKind::Vertex, BRepKind::Shell);
    assert_ne!(BRepKind::Vertex, BRepKind::Wire);
    assert_ne!(BRepKind::Vertex, BRepKind::Compound);
}

/// Verify that `BRepKind` (renamed from `ReprKind`) retains `Hash + Eq + Copy + Debug`
/// so it can act as a `HashMap` key and be compared / logged by callers.
///
/// All seven B-rep sub-shape variants must be pairwise distinct.
#[test]
fn b_rep_kind_variants_round_trip_through_hashmap_key() {
    use std::collections::HashMap;
    let variants = [
        BRepKind::Solid,
        BRepKind::Shell,
        BRepKind::Wire,
        BRepKind::Compound,
        BRepKind::Edge,
        BRepKind::Face,
        BRepKind::Vertex,
    ];

    // All variants are pairwise distinct.
    for i in 0..variants.len() {
        for j in 0..variants.len() {
            if i != j {
                assert_ne!(
                    variants[i], variants[j],
                    "expected distinct variants at {i} and {j}"
                );
            }
        }
    }

    // All seven variants survive a HashMap round-trip (requires Hash + Eq).
    let mut map: HashMap<BRepKind, u32> = HashMap::new();
    for (idx, v) in variants.iter().enumerate() {
        map.insert(*v, idx as u32); // *v requires Copy
    }
    assert_eq!(
        map.len(),
        7,
        "all 7 BRepKind variants must be stored as distinct keys"
    );
    for (idx, v) in variants.iter().enumerate() {
        assert_eq!(
            map[v], idx as u32,
            "HashMap lookup must recover inserted value for {v:?}"
        );
    }
}

/// Verify that the v0.3 multi-kernel `ReprKind` (BRep | Mesh | Sdf | Voxel |
/// VolumeMesh) has `Hash + Eq + Copy + Debug` and that all five variants are
/// pairwise distinct.
///
/// The compile-time `match` arm at the end proves exhaustiveness — any future
/// variant addition will cause a compile error here, prompting the developer to
/// update the test and the RealizationCache's handling.
#[test]
fn repr_kind_kernel_family_variants_round_trip_through_hashmap_key() {
    use std::collections::HashMap;
    let variants = [
        ReprKind::BRep,
        ReprKind::Mesh,
        ReprKind::Sdf,
        ReprKind::Voxel,
        ReprKind::VolumeMesh,
    ];

    // All five variants are pairwise distinct (10 pairs).
    for i in 0..variants.len() {
        for j in 0..variants.len() {
            if i != j {
                assert_ne!(
                    variants[i], variants[j],
                    "expected distinct variants at {i} and {j}"
                );
            }
        }
    }

    // All five variants survive a HashMap round-trip (requires Hash + Eq + Copy).
    let mut map: HashMap<ReprKind, u32> = HashMap::new();
    for (idx, v) in variants.iter().enumerate() {
        map.insert(*v, idx as u32); // *v requires Copy
    }
    assert_eq!(
        map.len(),
        5,
        "all 5 ReprKind variants must be stored as distinct keys"
    );
    for (idx, v) in variants.iter().enumerate() {
        assert_eq!(
            map[v], idx as u32,
            "HashMap lookup must recover inserted value for {v:?}"
        );
    }

    // Compile-time exhaustiveness check: this match must cover all variants.
    // If a new variant is added, this will fail to compile.
    let v = ReprKind::BRep;
    match v {
        ReprKind::BRep => {}
        ReprKind::Mesh => {}
        ReprKind::Sdf => {}
        ReprKind::Voxel => {}
        ReprKind::VolumeMesh => {}
    }
}
