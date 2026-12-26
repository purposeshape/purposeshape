//! Unit tests for `selector_resolve` (task 8747).

use super::*;
use crate::topology_selectors::test_support::{CountingKernel, query_failed_text};
use reify_core::DiagnosticCode;
use reify_core::identity::RealizationNodeId;
use reify_core::ty::SelectorKind;
use reify_ir::value::{GeometryHandleRef, LeafQuery, SelectorValue};
use reify_ir::{
    CapKind, FeatureId, GeometryHandleId, KernelHandle, KernelId, ModEntry, Role,
    TopologyAttribute, TopologyAttributeTable, Value,
};
use std::collections::HashSet;

// ── resolve_against_face_normals: the kernel-free carried-topology mode ──────

/// A symbolic part reference (`kernel_handle: None`), the norm on the eval
/// path: the face-normal resolver never dereferences it.
fn symbolic_part() -> GeometryHandleRef {
    GeometryHandleRef {
        realization_ref: RealizationNodeId::new("part", 0),
        upstream_values_hash: [3u8; 32],
        kernel_handle: None,
    }
}

fn by_normal(dir: [f64; 3], tol_rad: f64) -> SelectorValue {
    SelectorValue::leaf(
        SelectorKind::Face,
        symbolic_part(),
        LeafQuery::ByNormal { dir, tol_rad },
    )
    .expect("Face kind matches ByNormal")
}

fn one_degree() -> f64 {
    1.0_f64.to_radians()
}

fn ids(v: &[u64]) -> Vec<GeometryHandleId> {
    v.iter().copied().map(GeometryHandleId).collect()
}

/// Duplicate-bearing per-face normals, so the K3 dedup of each combinator is
/// observable: +z faces are 3, 1, 3 (in that order) and +y faces are 2, 2.
fn dup_face_normals() -> Vec<(GeometryHandleId, [f64; 3])> {
    vec![
        (GeometryHandleId(3), [0.0, 0.0, 1.0]),
        (GeometryHandleId(2), [0.0, 1.0, 0.0]),
        (GeometryHandleId(1), [0.0, 0.0, 1.0]),
        (GeometryHandleId(3), [0.0, 0.0, 1.0]),
        (GeometryHandleId(2), [0.0, 1.0, 0.0]),
    ]
}

/// A cone around (0, 1, 1) wide enough (50°) to take both the +z and the +y
/// faces, each 45° off its axis.
fn z_or_y() -> SelectorValue {
    by_normal([0.0, 1.0, 1.0], 50.0_f64.to_radians())
}

#[test]
fn face_normals_by_normal_leaf_selects_in_first_seen_order() {
    let face_normals = vec![
        (GeometryHandleId(5), [0.0, 0.0, 1.0]),
        (GeometryHandleId(2), [1.0, 0.0, 0.0]),
        (GeometryHandleId(9), [0.0, 0.0, 4.0]),
    ];
    let resolved =
        resolve_against_face_normals(&by_normal([0.0, 0.0, 1.0], one_degree()), &face_normals)
            .expect("ByNormal resolves");
    assert_eq!(resolved, ids(&[5, 9]), "the +z faces, in slice order");
}

#[test]
fn face_normals_non_by_normal_leaf_is_the_verbatim_decline() {
    let all = SelectorValue::leaf(SelectorKind::Face, symbolic_part(), LeafQuery::All)
        .expect("All accepts any kind");
    let msg = query_failed_text(resolve_against_face_normals(&all, &dup_face_normals()));
    assert_eq!(
        msg,
        format!(
            "resolve_against_carried_topology: leaf query {:?} is not resolvable against carried topology (only ByNormal is baked — carried topology carries per-face normals + boundary only)",
            LeafQuery::All
        )
    );
}

#[test]
fn face_normals_degenerate_normal_bad_tol_and_zero_dir_give_normal_cone_texts() {
    let degenerate = vec![
        (GeometryHandleId(1), [0.0, 0.0, 1.0]),
        (GeometryHandleId(3), [0.0, 0.0, 0.0]),
    ];
    assert_eq!(
        query_failed_text(resolve_against_face_normals(
            &by_normal([0.0, 0.0, 1.0], one_degree()),
            &degenerate
        )),
        "FaceNormal(GeometryHandleId(3)) returned a degenerate (near-zero) normal"
    );
    assert_eq!(
        query_failed_text(resolve_against_face_normals(
            &by_normal([0.0, 0.0, 1.0], f64::NAN),
            &dup_face_normals()
        )),
        "faces_by_normal: angular_tol_rad must be finite and in [0, π] (got NaN)"
    );
    assert_eq!(
        query_failed_text(resolve_against_face_normals(
            &by_normal([0.0, 0.0, 0.0], one_degree()),
            &dup_face_normals()
        )),
        "faces_by_normal: target direction must be non-zero and finite"
    );
}

#[test]
fn face_normals_union_dedups_in_first_seen_order() {
    let plus_z = by_normal([0.0, 0.0, 1.0], one_degree());
    let plus_y = by_normal([0.0, 1.0, 0.0], one_degree());
    let union = SelectorValue::union(vec![plus_z, plus_y]).expect("same-kind union");
    assert_eq!(
        resolve_against_face_normals(&union, &dup_face_normals()).expect("resolves"),
        ids(&[3, 1, 2]),
        "+z gives 3,1,3 and +y gives 2,2; the union keeps first sightings"
    );
}

#[test]
fn face_normals_intersect_keeps_first_child_order_with_dedup() {
    let plus_z = by_normal([0.0, 0.0, 1.0], one_degree());
    let intersect = SelectorValue::intersect(vec![z_or_y(), plus_z]).expect("same-kind intersect");
    assert_eq!(
        resolve_against_face_normals(&intersect, &dup_face_normals()).expect("resolves"),
        ids(&[3, 1]),
        "the first child (3,2,1,3,2) filtered to +z members, deduped, in its order"
    );
}

#[test]
fn face_normals_difference_removes_b_and_dedups_a() {
    let plus_y = by_normal([0.0, 1.0, 0.0], one_degree());
    let difference = SelectorValue::difference(z_or_y(), plus_y).expect("same-kind difference");
    assert_eq!(
        resolve_against_face_normals(&difference, &dup_face_normals()).expect("resolves"),
        ids(&[3, 1]),
        "a (3,2,1,3,2) minus b (2,2), deduped, in a's order"
    );
}

#[test]
fn face_normals_empty_slice_resolves_to_empty() {
    assert_eq!(
        resolve_against_face_normals(&by_normal([0.0, 0.0, 1.0], one_degree()), &[])
            .expect("resolves"),
        Vec::<GeometryHandleId>::new()
    );
    let union = SelectorValue::union(vec![by_normal([0.0, 0.0, 1.0], one_degree()), z_or_y()])
        .expect("same-kind union");
    assert_eq!(
        resolve_against_face_normals(&union, &[]).expect("resolves"),
        Vec::<GeometryHandleId>::new()
    );
}

// ── resolve() executor (task 4118, step-1) ─────────────────────────────
//
// Pin the behavior of the single `resolve()` executor that lowers a
// constructed `SelectorValue` (the kernel-free 4117 substrate) to a
// concrete `Vec<GeometryHandleId>`: each `LeafQuery` delegates to the
// existing predicate fn (verbatim reuse), `All` extracts every sub-shape
// of the kind, and composites (`Union`/`Intersect`/`Difference`)
// set-combine the children's id lists with K3 dedup in canonical
// first-seen (`TopExp::MapShapes`) order.

/// Build a `GeometryHandleRef` target with the given ephemeral kernel id.
/// `CountingKernel::extract_edges`/`extract_faces` ignore the handle
/// argument, so only `kernel_handle` matters for routing the predicate fn.
fn target_ref(kernel_id: u64) -> GeometryHandleRef {
    GeometryHandleRef {
        realization_ref: reify_core::identity::RealizationNodeId::new("B", 0),
        upstream_values_hash: [0u8; 32],
        kernel_handle: Some(GeometryHandleId(kernel_id)),
    }
}

// (a) predicate leaves delegate to the existing filter fns ───────────────

#[test]
fn resolve_leaf_by_normal_delegates_to_faces_by_normal() {
    let face_ids = vec![
        GeometryHandleId(301),
        GeometryHandleId(302),
        GeometryHandleId(303),
    ];
    let mut kernel = CountingKernel::new()
        .with_faces(face_ids.clone())
        .with_response(
            face_ids[0],
            Value::String("{\"x\":0,\"y\":0,\"z\":1}".into()),
        )
        .with_response(
            face_ids[1],
            Value::String("{\"x\":1,\"y\":0,\"z\":0}".into()),
        )
        .with_response(
            face_ids[2],
            Value::String("{\"x\":0,\"y\":0,\"z\":-1}".into()),
        );
    let sv = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::ByNormal {
            dir: [0.0, 0.0, 1.0],
            tol_rad: 1f64.to_radians(),
        },
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(got, vec![face_ids[0]], "ByNormal selects the +Z face");
    assert!(diags.is_empty(), "no diagnostics on a clean resolve");
}

#[test]
fn resolve_leaf_by_area_delegates_to_faces_by_area() {
    let face_ids = vec![
        GeometryHandleId(201),
        GeometryHandleId(202),
        GeometryHandleId(203),
    ];
    let mut kernel = CountingKernel::new()
        .with_faces(face_ids.clone())
        .with_response(face_ids[0], Value::Real(200e-6))
        .with_response(face_ids[1], Value::Real(300e-6))
        .with_response(face_ids[2], Value::Real(600e-6));
    let sv = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::ByArea {
            min_m2: 199e-6,
            max_m2: 201e-6,
        },
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(got, vec![face_ids[0]], "ByArea selects the 200e-6 m² face");
}

#[test]
fn resolve_leaf_by_length_delegates_to_edges_by_length() {
    let edge_ids = vec![
        GeometryHandleId(101),
        GeometryHandleId(102),
        GeometryHandleId(103),
    ];
    let mut kernel = CountingKernel::new()
        .with_edges(edge_ids.clone())
        .with_response(edge_ids[0], Value::Real(0.005))
        .with_response(edge_ids[1], Value::Real(0.010))
        .with_response(edge_ids[2], Value::Real(0.015));
    let sv = SelectorValue::leaf(
        SelectorKind::Edge,
        target_ref(1),
        LeafQuery::ByLength {
            min_m: 0.008,
            max_m: 0.012,
        },
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(got, vec![edge_ids[1]], "ByLength selects the 10mm edge");
}

#[test]
fn resolve_leaf_by_height_delegates_to_edges_at_height() {
    // bbox payloads: edge 0 at z=0, edges 1 & 2 at z=10mm. The window
    // z=10mm ± 1mm selects edges 1 and 2 (both zmin and zmax in range).
    let edge_ids = vec![
        GeometryHandleId(101),
        GeometryHandleId(102),
        GeometryHandleId(103),
    ];
    let bbox = |z: f64| -> Value {
        Value::String(format!(
            "{{\"xmin\":0,\"ymin\":0,\"zmin\":{z},\"xmax\":1,\"ymax\":1,\"zmax\":{z}}}"
        ))
    };
    let mut kernel = CountingKernel::new()
        .with_edges(edge_ids.clone())
        .with_response(edge_ids[0], bbox(0.0))
        .with_response(edge_ids[1], bbox(0.010))
        .with_response(edge_ids[2], bbox(0.010));
    let sv = SelectorValue::leaf(
        SelectorKind::Edge,
        target_ref(1),
        LeafQuery::ByHeight {
            z_m: 0.010,
            tol_m: 0.001,
        },
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![edge_ids[1], edge_ids[2]],
        "ByHeight selects both edges on the z=10mm plane"
    );
}

#[test]
fn resolve_leaf_by_parallel_delegates_to_edges_parallel_to() {
    let edge_ids = vec![
        GeometryHandleId(401),
        GeometryHandleId(402),
        GeometryHandleId(403),
    ];
    let mut kernel = CountingKernel::new()
        .with_edges(edge_ids.clone())
        .with_response(
            edge_ids[0],
            Value::String("{\"x\":1,\"y\":0,\"z\":0}".into()),
        )
        .with_response(
            edge_ids[1],
            Value::String("{\"x\":-1,\"y\":0,\"z\":0}".into()),
        )
        .with_response(
            edge_ids[2],
            Value::String("{\"x\":0,\"y\":1,\"z\":0}".into()),
        );
    let sv = SelectorValue::leaf(
        SelectorKind::Edge,
        target_ref(1),
        LeafQuery::ByParallel {
            axis: [1.0, 0.0, 0.0],
            tol_rad: 1f64.to_radians(),
        },
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![edge_ids[0], edge_ids[1]],
        "ByParallel is sign-tolerant on ±X"
    );
}

// ── Task 3523: v2 leaf-predicate delegation ──────────────────────────────
// Each test pins that `resolve_leaf` routes the new `LeafQuery` variant to
// the matching `selector_vocabulary_v2` helper and returns its (count-
// deterministic) handle set. Mirrors `resolve_leaf_by_normal_delegates_to_
// faces_by_normal` above. Counts are first-principles, kernel-mocked — no
// OCCT needed (the OCCT-gated real-geometry counts live in
// tests/selector_vocabulary_v2_leaf_wiring_e2e.rs, step-13).

#[test]
fn resolve_leaf_by_perpendicular_face_delegates_to_faces_perpendicular_to() {
    // Three faces with normals +Z, +X, -Z. A `ByPerpendicular` over the
    // Face kind dispatches to `faces_perpendicular_to`, which retains
    // faces whose normal is ⊥ to +Z (|n·Z| ≤ sin tol): only the +X face.
    let face_ids = vec![
        GeometryHandleId(301),
        GeometryHandleId(302),
        GeometryHandleId(303),
    ];
    let mut kernel = CountingKernel::new()
        .with_faces(face_ids.clone())
        .with_response(face_ids[0], Value::String("{\"x\":0,\"y\":0,\"z\":1}".into()))
        .with_response(face_ids[1], Value::String("{\"x\":1,\"y\":0,\"z\":0}".into()))
        .with_response(face_ids[2], Value::String("{\"x\":0,\"y\":0,\"z\":-1}".into()));
    let sv = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::ByPerpendicular {
            axis: [0.0, 0.0, 1.0],
            tol_rad: 1f64.to_radians(),
        },
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![face_ids[1]],
        "ByPerpendicular/Face selects the +X face (normal ⊥ +Z)"
    );
    assert!(diags.is_empty(), "no diagnostics on a clean resolve");
}

#[test]
fn resolve_leaf_by_perpendicular_edge_delegates_to_edges_perpendicular_to() {
    // Three edges with tangents +Z, +X, +Y. A `ByPerpendicular` over the
    // Edge kind dispatches to `edges_perpendicular_to`, which retains
    // edges whose tangent is ⊥ to +Z: the +X and +Y edges (not the +Z one).
    let edge_ids = vec![
        GeometryHandleId(401),
        GeometryHandleId(402),
        GeometryHandleId(403),
    ];
    let mut kernel = CountingKernel::new()
        .with_edges(edge_ids.clone())
        .with_response(edge_ids[0], Value::String("{\"x\":0,\"y\":0,\"z\":1}".into()))
        .with_response(edge_ids[1], Value::String("{\"x\":1,\"y\":0,\"z\":0}".into()))
        .with_response(edge_ids[2], Value::String("{\"x\":0,\"y\":1,\"z\":0}".into()));
    let sv = SelectorValue::leaf(
        SelectorKind::Edge,
        target_ref(1),
        LeafQuery::ByPerpendicular {
            axis: [0.0, 0.0, 1.0],
            tol_rad: 1f64.to_radians(),
        },
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![edge_ids[1], edge_ids[2]],
        "ByPerpendicular/Edge selects the two edges with tangents ⊥ +Z"
    );
}

#[test]
fn resolve_leaf_by_surface_kind_delegates_to_faces_by_surface_kind() {
    // Three faces classified Plane / Cylinder / Plane. A `BySurfaceKind(Plane)`
    // leaf dispatches to `faces_by_surface_kind` and keeps the two planes.
    let face_ids = vec![
        GeometryHandleId(311),
        GeometryHandleId(312),
        GeometryHandleId(313),
    ];
    let mut kernel = CountingKernel::new()
        .with_faces(face_ids.clone())
        .with_response(face_ids[0], Value::String("Plane".into()))
        .with_response(face_ids[1], Value::String("Cylinder".into()))
        .with_response(face_ids[2], Value::String("Plane".into()));
    let sv = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::BySurfaceKind(reify_ir::FaceSurfaceKind::Plane),
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![face_ids[0], face_ids[2]],
        "BySurfaceKind(Plane) keeps the two planar faces in extract order"
    );
}

#[test]
fn resolve_leaf_by_curve_kind_delegates_to_edges_by_curve_kind() {
    // Three edges classified Line / Circle / Line. A `ByCurveKind(Line)`
    // leaf dispatches to `edges_by_curve_kind` and keeps the two lines.
    let edge_ids = vec![
        GeometryHandleId(411),
        GeometryHandleId(412),
        GeometryHandleId(413),
    ];
    let mut kernel = CountingKernel::new()
        .with_edges(edge_ids.clone())
        .with_response(edge_ids[0], Value::String("Line".into()))
        .with_response(edge_ids[1], Value::String("Circle".into()))
        .with_response(edge_ids[2], Value::String("Line".into()));
    let sv = SelectorValue::leaf(
        SelectorKind::Edge,
        target_ref(1),
        LeafQuery::ByCurveKind(reify_ir::EdgeCurveKind::Line),
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![edge_ids[0], edge_ids[2]],
        "ByCurveKind(Line) keeps the two line edges in extract order"
    );
}

#[test]
fn resolve_leaf_by_extremal_bbox_delegates_to_extremal_by_bbox() {
    // Three faces with bbox zmax = 10mm / 5mm / 0mm. `ByExtremalBbox`
    // {axis_index:2 (Z), max:true} extracts the parent's faces and
    // delegates to `extremal_by_bbox`, which (with a tight tol) returns
    // only the single face at the global +Z extreme.
    let face_ids = vec![
        GeometryHandleId(321),
        GeometryHandleId(322),
        GeometryHandleId(323),
    ];
    let bbox = |zmax: f64| -> Value {
        Value::String(format!(
            "{{\"xmin\":0,\"ymin\":0,\"zmin\":0,\"xmax\":1,\"ymax\":1,\"zmax\":{zmax}}}"
        ))
    };
    let mut kernel = CountingKernel::new()
        .with_faces(face_ids.clone())
        .with_response(face_ids[0], bbox(0.010))
        .with_response(face_ids[1], bbox(0.005))
        .with_response(face_ids[2], bbox(0.0));
    let sv = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::ByExtremalBbox {
            axis_index: 2,
            max: true,
            tol_m: 1e-6,
        },
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![face_ids[0]],
        "ByExtremalBbox(Z,Max) selects the single highest-bbox face"
    );
    assert_eq!(
        kernel.extract_faces_calls(),
        1,
        "extremal leaf extracts the parent's faces exactly once"
    );
}

#[test]
fn resolve_leaf_by_extremal_centroid_delegates_to_extremal_by_centroid() {
    // Three faces with centroid z = 10mm / 5mm / 0mm. `ByExtremalCentroid`
    // {axis_index:2 (Z), max:true} extracts the parent's faces and
    // delegates to `extremal_by_centroid`, returning the single face whose
    // centroid is at the global +Z extreme.
    let face_ids = vec![
        GeometryHandleId(331),
        GeometryHandleId(332),
        GeometryHandleId(333),
    ];
    let centroid = |z: f64| -> Value {
        Value::String(format!("{{\"x\":0,\"y\":0,\"z\":{z}}}"))
    };
    let mut kernel = CountingKernel::new()
        .with_faces(face_ids.clone())
        .with_response(face_ids[0], centroid(0.010))
        .with_response(face_ids[1], centroid(0.005))
        .with_response(face_ids[2], centroid(0.0));
    let sv = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::ByExtremalCentroid {
            axis_index: 2,
            max: true,
            tol_m: 1e-6,
        },
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![face_ids[0]],
        "ByExtremalCentroid(Z,Max) selects the single highest-centroid face"
    );
    assert_eq!(
        kernel.extract_faces_calls(),
        1,
        "extremal leaf extracts the parent's faces exactly once"
    );
}

// (b) All leaves extract every sub-shape of the kind ─────────────────────

#[test]
fn resolve_leaf_all_faces_extracts_all_faces() {
    let face_ids = vec![GeometryHandleId(301), GeometryHandleId(302)];
    let mut kernel = CountingKernel::new().with_faces(face_ids.clone());
    let sv =
        SelectorValue::leaf(SelectorKind::Face, target_ref(1), LeafQuery::All).expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(got, face_ids, "All/Face yields the extract_faces order");
    assert!(diags.is_empty());
}

#[test]
fn resolve_leaf_all_edges_extracts_all_edges() {
    let edge_ids = vec![
        GeometryHandleId(101),
        GeometryHandleId(102),
        GeometryHandleId(103),
    ];
    let mut kernel = CountingKernel::new().with_edges(edge_ids.clone());
    let sv =
        SelectorValue::leaf(SelectorKind::Edge, target_ref(1), LeafQuery::All).expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(got, edge_ids, "All/Edge yields the extract_edges order");
}

// ── SelectorKind::Vertex resolve (step-5 RED / task 4368) ──
// (The SubKind::Vertex byte test stays with SubKind in topology_selectors.)
// Mirrors resolve_leaf_all_faces_extracts_all_faces above.
// Fails to compile: SubKind::Vertex missing, resolve_leaf All-arm
// non-exhaustive for Vertex.

#[test]
fn resolve_leaf_all_vertices_extracts_all_vertices() {
    let vertex_ids = vec![GeometryHandleId(401), GeometryHandleId(402), GeometryHandleId(403)];
    let mut kernel = CountingKernel::new().with_vertices(vertex_ids.clone());
    let sv =
        SelectorValue::leaf(SelectorKind::Vertex, target_ref(1), LeafQuery::All).expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(got, vertex_ids, "All/Vertex yields the extract_vertices order");
    assert!(diags.is_empty(), "no diagnostics expected");
    assert_eq!(
        kernel.extract_vertices_calls(),
        1,
        "resolve of Vertex All-leaf must call extract_vertices exactly once"
    );
}

/// Non-keyword Named-leaf contract for the kind-generic `LeafQuery::Named`
/// arm, instantiated with `SelectorKind::Vertex`: `"tip"` is not a role
/// keyword, so `resolve()` must return `Ok(Vec::new())` (empty selection) and
/// push exactly one `TopologyTagStale` WARNING diagnostic. String names
/// select no region; only the five role keywords resolve, through the
/// attribute table. The Vertex kind is the instantiation vehicle, not the
/// subject under test.
///
/// The test specifically pins that the arm never issues a kernel
/// `extract_vertices` call for a non-keyword label: it short-circuits
/// before any kernel query.
#[test]
fn resolve_leaf_named_kind_generic_arm_warns_stale_and_resolves_empty() {
    use reify_core::Severity;
    // No staged vertices needed — the Named arm is kernel-free (short-circuits
    // before any extract_vertices call).
    let mut kernel = CountingKernel::new();
    let sv = SelectorValue::leaf(SelectorKind::Vertex, target_ref(1), LeafQuery::Named("tip".into()))
        .expect("leaf");
    let mut diags = Vec::new();
    let result = resolve(&sv, &mut kernel, &mut diags);

    // (1) resolve must succeed (Ok), not panic.
    let got = result.expect("resolve(Named/Vertex) must return Ok (not Err)");

    // (2) A non-keyword label selects nothing.
    assert!(
        got.is_empty(),
        "Named/Vertex(\"tip\") must resolve to empty (not a role keyword); got: {got:?}"
    );

    // (3) Exactly one TopologyTagStale warning pushed.
    assert_eq!(
        diags.len(),
        1,
        "Named/Vertex must push exactly one diagnostic (TopologyTagStale warning); \
         got {}: {diags:#?}",
        diags.len()
    );
    let diag = &diags[0];
    assert_eq!(
        diag.severity,
        Severity::Warning,
        "Named/Vertex diagnostic must be Warning severity"
    );
    assert_eq!(
        diag.code,
        Some(DiagnosticCode::TopologyTagStale),
        "Named/Vertex diagnostic must carry TopologyTagStale code"
    );

    // (4) No kernel queries issued — the Named arm short-circuits before any
    //     extract_vertices call for a non-keyword label.
    assert_eq!(
        kernel.extract_vertices_calls(),
        0,
        "Named/Vertex must NOT call extract_vertices (Named arm is kernel-free)"
    );
}

// (b-named) Named leaves: role keywords resolve through the attribute resolver
//
// A Face `Named(label)` leaf whose label is a role keyword (`role_keyword`)
// enumerates the faces and resolves the unique one recorded under that role,
// exactly the `@face("top")` path. Any other label, and a role keyword on an
// Edge, Vertex or Body leaf, is kernel-free empty plus one `TopologyTagStale`.

/// Faces 10/11/12 recorded under `KernelId::Occt` as Cap(Top)/Cap(Bottom)/Side,
/// the shape the cylinder seeder writes.
fn cylinder_cap_table() -> TopologyAttributeTable {
    let mut table = TopologyAttributeTable::default();
    for (id, role) in [
        (10, Role::Cap(CapKind::Top)),
        (11, Role::Cap(CapKind::Bottom)),
        (12, Role::Side),
    ] {
        table.record(
            KernelHandle {
                kernel: KernelId::Occt,
                id: GeometryHandleId(id),
            },
            role_attr(role, 0),
        );
    }
    table
}

fn cylinder_faces() -> Vec<GeometryHandleId> {
    vec![GeometryHandleId(10), GeometryHandleId(11), GeometryHandleId(12)]
}

#[test]
fn resolve_with_attributes_named_role_keyword_resolves_via_attribute_table() {
    let table = cylinder_cap_table();
    for (label, expected) in [("top", 10), ("bottom", 11)] {
        let mut kernel = CountingKernel::new().with_faces(cylinder_faces());
        let sv = body_sv(SelectorKind::Face, LeafQuery::Named(label.into()));
        let mut diags = Vec::new();
        let got = resolve_with_attributes(&sv, &mut kernel, &table, &mut diags)
            .expect("resolve_with_attributes ok");
        assert_eq!(
            got,
            vec![GeometryHandleId(expected)],
            "Named({label:?}) must resolve to the face recorded under that role"
        );
        assert!(diags.is_empty(), "a unique role match pushes no diagnostic; got {diags:?}");
        assert_eq!(
            kernel.extract_faces_calls(),
            1,
            "a role-keyword Named face leaf enumerates its candidates exactly once"
        );
    }
}

#[test]
fn resolve_named_non_keyword_label_is_kernel_free_empty_with_one_tag_stale() {
    use reify_core::Severity;
    let table = cylinder_cap_table();
    let mut kernel = CountingKernel::new().with_faces(cylinder_faces());
    let sv = body_sv(SelectorKind::Face, LeafQuery::Named("x_min".into()));
    let mut diags = Vec::new();
    let got = resolve_with_attributes(&sv, &mut kernel, &table, &mut diags)
        .expect("resolve_with_attributes ok");
    assert!(got.is_empty(), "a non-keyword Named leaf selects nothing; got {got:?}");
    assert_eq!(diags.len(), 1, "exactly one diagnostic; got {diags:#?}");
    assert_eq!(diags[0].severity, Severity::Warning);
    assert_eq!(diags[0].code, Some(DiagnosticCode::TopologyTagStale));
    assert_eq!(
        kernel.extract_faces_calls(),
        0,
        "a non-keyword Named leaf must not call extract_faces"
    );
}

#[test]
fn resolve_named_role_keyword_without_construction_history_is_empty_with_one_tag_stale() {
    use reify_core::Severity;
    // The table-free `resolve()` sees no recorded history for any candidate,
    // so the attribute resolver reports FallbackToComputed.
    let mut kernel = CountingKernel::new().with_faces(cylinder_faces());
    let sv = body_sv(SelectorKind::Face, LeafQuery::Named("top".into()));
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert!(got.is_empty(), "no construction history selects nothing; got {got:?}");
    assert_eq!(diags.len(), 1, "exactly one diagnostic; got {diags:#?}");
    assert_eq!(diags[0].severity, Severity::Warning);
    assert_eq!(diags[0].code, Some(DiagnosticCode::TopologyTagStale));
}

#[test]
fn resolve_with_attributes_named_role_keyword_unresolved_pushes_one_attribute_stale() {
    use reify_core::Severity;
    // History is recorded for the candidates, but none carries Cap(Top).
    let mut table = TopologyAttributeTable::default();
    for (id, role) in [(10, Role::Cap(CapKind::Bottom)), (11, Role::Side)] {
        table.record(
            KernelHandle {
                kernel: KernelId::Occt,
                id: GeometryHandleId(id),
            },
            role_attr(role, 0),
        );
    }
    let mut kernel =
        CountingKernel::new().with_faces(vec![GeometryHandleId(10), GeometryHandleId(11)]);
    let sv = body_sv(SelectorKind::Face, LeafQuery::Named("top".into()));
    let mut diags = Vec::new();
    let got = resolve_with_attributes(&sv, &mut kernel, &table, &mut diags)
        .expect("resolve_with_attributes ok");
    assert!(got.is_empty(), "an unresolved role keyword selects nothing; got {got:?}");
    assert_eq!(diags.len(), 1, "exactly one diagnostic; got {diags:#?}");
    assert_eq!(diags[0].severity, Severity::Warning);
    assert_eq!(diags[0].code, Some(DiagnosticCode::TopologyAttributeStale));
}

#[test]
fn resolve_with_attributes_named_role_keyword_split_cluster_pushes_one_split_warning() {
    use reify_core::Severity;
    // Faces 10 and 11 are the split children of one Cap(Top)/0 parent: the
    // same parent key, distinct mod_history.
    let mut table = TopologyAttributeTable::default();
    for (id, split_index) in [(10, 0), (11, 1)] {
        let mut attr = role_attr(Role::Cap(CapKind::Top), 0);
        attr.mod_history = vec![ModEntry {
            splitting_feature_id: FeatureId::realization("Fuse", 0),
            split_index,
        }];
        table.record(
            KernelHandle {
                kernel: KernelId::Occt,
                id: GeometryHandleId(id),
            },
            attr,
        );
    }
    let mut kernel =
        CountingKernel::new().with_faces(vec![GeometryHandleId(10), GeometryHandleId(11)]);
    let sv = body_sv(SelectorKind::Face, LeafQuery::Named("top".into()));
    let mut diags = Vec::new();
    let got = resolve_with_attributes(&sv, &mut kernel, &table, &mut diags)
        .expect("resolve_with_attributes ok");
    assert!(
        got.is_empty(),
        "a split role keyword selects nothing; got {got:?}"
    );
    assert_eq!(
        diags.len(),
        1,
        "only the resolver's warning; got {diags:#?}"
    );
    assert_eq!(diags[0].severity, Severity::Warning);
    assert_eq!(
        diags[0].code,
        Some(DiagnosticCode::TopologyAttributeAmbiguousAfterSplit)
    );
}

/// Role keywords name faces only: no seeder records a Cap or Side role on an
/// edge or a vertex (edges are `NewEdge`, vertices corner roles), and a body
/// has no sub-shape role at all. So a role keyword on an Edge, Vertex or Body
/// Named leaf selects nothing, kernel-free, with one warning saying so —
/// even over a table that (synthetically) records the role on that kind.
#[test]
fn resolve_named_role_keyword_on_a_non_face_kind_is_kernel_free_empty_with_one_tag_stale() {
    use reify_core::Severity;
    let ids = vec![GeometryHandleId(10), GeometryHandleId(11)];
    let mut table = TopologyAttributeTable::default();
    table.record(
        KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(10),
        },
        role_attr(Role::Cap(CapKind::Top), 0),
    );
    for kind in [SelectorKind::Edge, SelectorKind::Vertex, SelectorKind::Body] {
        let mut kernel = CountingKernel::new()
            .with_faces(ids.clone())
            .with_edges(ids.clone())
            .with_vertices(ids.clone());
        let sv = body_sv(kind, LeafQuery::Named("top".into()));
        let mut diags = Vec::new();
        let got = resolve_with_attributes(&sv, &mut kernel, &table, &mut diags)
            .unwrap_or_else(|e| panic!("[{kind:?}] a non-face role keyword must be Ok: {e:?}"));
        assert!(got.is_empty(), "[{kind:?}] selects nothing; got {got:?}");
        assert_eq!(
            diags.len(),
            1,
            "[{kind:?}] exactly one diagnostic; got {diags:#?}"
        );
        assert_eq!(diags[0].severity, Severity::Warning);
        assert_eq!(diags[0].code, Some(DiagnosticCode::TopologyTagStale));
        assert!(
            diags[0].message.contains("role keywords name faces only"),
            "[{kind:?}] the warning must say role keywords name faces; got {:?}",
            diags[0].message
        );
        assert_eq!(
            (
                kernel.extract_faces_calls(),
                kernel.extract_edges_calls(),
                kernel.extract_vertices_calls()
            ),
            (0, 0, 0),
            "[{kind:?}] a non-face role keyword must not enumerate sub-shapes"
        );
    }
}

// (b') ByRole leaves resolve against the TopologyAttributeTable ───────────
//
// Task 4536: `resolve_with_attributes()` is the table-threaded twin of
// `resolve()`. A `ByRole(role)` leaf filters the attribute table by role
// (kernel-free — the synthetic mid-surface ids are not enumerable via
// `extract_faces`) and returns the matching ids sorted by
// `(local_index, id)`. The legacy `resolve()` wrapper delegates with an
// empty default table, so a `ByRole` leaf resolves to empty there.

/// Build a `TopologyAttribute` with the given role + local_index, keyed to
/// a fixed feature so only `role`/`local_index` vary across a fixture.
fn role_attr(role: Role, local_index: u32) -> TopologyAttribute {
    TopologyAttribute {
        feature_id: FeatureId::realization("body", 0),
        role,
        local_index,
        mod_history: vec![],
    }
}

#[test]
fn resolve_with_attributes_byrole_filters_table_kernel_free() {
    // Two MidSurfaceFace entries (recorded in REVERSE local_index order),
    // one MidSurfaceEdge, one unrelated Side role.
    let face_a = GeometryHandleId(5001); // local_index 0
    let face_b = GeometryHandleId(5002); // local_index 1
    let edge = GeometryHandleId(5003);
    let other = GeometryHandleId(5004);
    let mut table = TopologyAttributeTable::default();
    // Record face_b (local_index 1) BEFORE face_a (local_index 0) so the
    // output order is governed by the (local_index, id) sort, not by the
    // (unspecified) HashMap iteration / insertion order.
    table.record(KernelHandle { kernel: KernelId::Occt, id: face_b }, role_attr(Role::MidSurfaceFace, 1));
    table.record(KernelHandle { kernel: KernelId::Occt, id: face_a }, role_attr(Role::MidSurfaceFace, 0));
    table.record(KernelHandle { kernel: KernelId::Occt, id: edge }, role_attr(Role::MidSurfaceEdge, 0));
    table.record(KernelHandle { kernel: KernelId::Occt, id: other }, role_attr(Role::Side, 0));

    // Disjoint sentinel sub-shapes: if the ByRole arm wrongly fell through
    // to extract_faces/extract_edges, the result would contain these.
    let mut kernel = CountingKernel::new()
        .with_faces(vec![GeometryHandleId(9001)])
        .with_edges(vec![GeometryHandleId(9002)]);

    let sv = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::ByRole(Role::MidSurfaceFace),
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve_with_attributes(&sv, &mut kernel, &table, &mut diags)
        .expect("resolve_with_attributes ok");

    assert_eq!(
        got,
        vec![face_a, face_b],
        "ByRole(MidSurfaceFace) returns exactly the two MidSurfaceFace ids, \
         ordered by (local_index, id) — excludes the edge/other-role ids"
    );
    assert!(
        diags.is_empty(),
        "the kernel-free table filter pushes no diagnostics"
    );
    assert_eq!(
        kernel.extract_faces_calls(),
        0,
        "ByRole must not call extract_faces"
    );
    assert_eq!(
        kernel.extract_edges_calls(),
        0,
        "ByRole must not call extract_edges"
    );
    assert_eq!(kernel.query_calls(), 0, "ByRole issues no kernel query");
    assert_eq!(
        kernel.query_many_calls(),
        0,
        "ByRole issues no kernel query_many"
    );
}

#[test]
fn resolve_with_attributes_byrole_empty_table_is_empty_ok() {
    let table = TopologyAttributeTable::default();
    let mut kernel = CountingKernel::new();
    let sv = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::ByRole(Role::MidSurfaceFace),
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve_with_attributes(&sv, &mut kernel, &table, &mut diags)
        .expect("resolve_with_attributes ok");
    assert!(
        got.is_empty(),
        "ByRole over an empty table resolves to empty"
    );
    assert!(
        diags.is_empty(),
        "the empty→Undef decision lives in resolve_selector_to_list, not in resolve_leaf"
    );
}

#[test]
fn resolve_backcompat_wrapper_byrole_resolves_empty() {
    // The legacy resolve() (no table param) delegates with an empty default
    // table, so a ByRole leaf resolves to empty — harmless for the
    // external/legacy callers (tests/selector_boundary_gate.rs), which never
    // build ByRole leaves.
    let mut kernel = CountingKernel::new();
    let sv = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::ByRole(Role::MidSurfaceFace),
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert!(
        got.is_empty(),
        "back-compat resolve() sees the empty default table for a ByRole leaf"
    );
    assert!(diags.is_empty());
}

// (b'') CreatedByFeature/SplitByFeature leaves resolve against the
// TopologyAttributeTable (task 4831, P3β) ────────────────────────────────
//
// Same kernel-free table-walk model as ByRole, gated to face-kind roles
// AND filtered by FeatureId equality (CreatedByFeature) / mod_history
// membership (SplitByFeature) rather than by Role.

/// Build a `TopologyAttribute` for an explicit feature/role/local_index,
/// with an optional mod_history postfix (for SplitByFeature fixtures).
fn feature_attr(
    feature_id: FeatureId,
    role: Role,
    local_index: u32,
    mod_history: Vec<ModEntry>,
) -> TopologyAttribute {
    TopologyAttribute { feature_id, role, local_index, mod_history }
}

#[test]
fn resolve_with_attributes_created_by_feature_filters_by_feature_and_face_kind() {
    let f1 = FeatureId::realization("f1", 0);
    let f2 = FeatureId::realization("f2", 0);

    let f1_face_a = GeometryHandleId(6001); // local_index 0
    let f1_face_b = GeometryHandleId(6002); // local_index 1
    let f1_edge = GeometryHandleId(6003); // face-gated out
    let f2_face_a = GeometryHandleId(6004); // local_index 0
    let f2_face_b = GeometryHandleId(6005); // local_index 1

    let mut table = TopologyAttributeTable::default();
    // f1's faces recorded OUT OF ORDER (local_index 1 before 0) so the
    // output order is governed by the (local_index, id) sort.
    table.record(KernelHandle { kernel: KernelId::Occt, id: f1_face_b }, feature_attr(f1.clone(), Role::Cap(CapKind::Top), 1, vec![]));
    table.record(KernelHandle { kernel: KernelId::Occt, id: f1_face_a }, feature_attr(f1.clone(), Role::Side, 0, vec![]));
    table.record(KernelHandle { kernel: KernelId::Occt, id: f1_edge }, feature_attr(f1.clone(), Role::NewEdge, 0, vec![]));
    table.record(KernelHandle { kernel: KernelId::Occt, id: f2_face_b }, feature_attr(f2.clone(), Role::Cap(CapKind::Bottom), 1, vec![]));
    table.record(KernelHandle { kernel: KernelId::Occt, id: f2_face_a }, feature_attr(f2.clone(), Role::Side, 0, vec![]));

    // Disjoint sentinel sub-shapes: if the arm wrongly fell through to
    // extract_faces/extract_edges, the result would contain these.
    let mut kernel = CountingKernel::new()
        .with_faces(vec![GeometryHandleId(9001)])
        .with_edges(vec![GeometryHandleId(9002)]);

    let sv_f1 = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::CreatedByFeature(f1),
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got_f1 = resolve_with_attributes(&sv_f1, &mut kernel, &table, &mut diags)
        .expect("resolve_with_attributes ok");
    assert_eq!(
        got_f1,
        vec![f1_face_a, f1_face_b],
        "CreatedByFeature(f1) returns exactly f1's 2 face ids, ordered by \
         (local_index, id) — excludes f1's edge entry and all of f2's entries"
    );
    assert!(diags.is_empty(), "the kernel-free table filter pushes no diagnostics");

    let sv_f2 = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::CreatedByFeature(f2),
    )
    .expect("leaf");
    let got_f2 = resolve_with_attributes(&sv_f2, &mut kernel, &table, &mut diags)
        .expect("resolve_with_attributes ok");
    assert_eq!(
        got_f2,
        vec![f2_face_a, f2_face_b],
        "CreatedByFeature(f2) returns exactly f2's 2 face ids"
    );

    // Invariants 3+4: both non-empty, and disjoint from each other.
    assert!(!got_f1.is_empty());
    assert!(!got_f2.is_empty());
    let f1_set: HashSet<_> = got_f1.iter().copied().collect();
    let f2_set: HashSet<_> = got_f2.iter().copied().collect();
    assert!(
        f1_set.is_disjoint(&f2_set),
        "CreatedByFeature(f1) and CreatedByFeature(f2) must resolve to disjoint face sets"
    );

    assert_eq!(kernel.extract_faces_calls(), 0, "CreatedByFeature must not call extract_faces");
    assert_eq!(kernel.extract_edges_calls(), 0, "CreatedByFeature must not call extract_edges");
}

#[test]
fn resolve_with_attributes_split_by_feature_filters_by_mod_history_and_face_kind() {
    let f3 = FeatureId::realization("f3", 0);
    let other_feature = FeatureId::realization("other", 0);

    let split_face_a = GeometryHandleId(6101); // local_index 0
    let split_face_b = GeometryHandleId(6102); // local_index 1
    let split_edge = GeometryHandleId(6103); // face-gated out despite matching mod_history
    let unsplit_face = GeometryHandleId(6104); // no f3 mod_history entry

    let split_entry = ModEntry { splitting_feature_id: f3.clone(), split_index: 0 };
    let other_entry = ModEntry { splitting_feature_id: other_feature.clone(), split_index: 0 };

    let mut table = TopologyAttributeTable::default();
    // Recorded OUT OF ORDER (local_index 1 before 0).
    table.record(
        KernelHandle { kernel: KernelId::Occt, id: split_face_b },
        feature_attr(other_feature.clone(), Role::Cap(CapKind::Top), 1, vec![split_entry.clone()]),
    );
    table.record(
        KernelHandle { kernel: KernelId::Occt, id: split_face_a },
        feature_attr(other_feature.clone(), Role::Side, 0, vec![split_entry.clone()]),
    );
    table.record(
        KernelHandle { kernel: KernelId::Occt, id: split_edge },
        feature_attr(other_feature.clone(), Role::NewEdge, 0, vec![split_entry]),
    );
    table.record(
        KernelHandle { kernel: KernelId::Occt, id: unsplit_face },
        feature_attr(other_feature, Role::Side, 2, vec![other_entry]),
    );

    let mut kernel = CountingKernel::new()
        .with_faces(vec![GeometryHandleId(9001)])
        .with_edges(vec![GeometryHandleId(9002)]);

    let sv = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::SplitByFeature(f3),
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve_with_attributes(&sv, &mut kernel, &table, &mut diags)
        .expect("resolve_with_attributes ok");
    assert_eq!(
        got,
        vec![split_face_a, split_face_b],
        "SplitByFeature(f3) returns exactly the face entries whose mod_history \
         contains a ModEntry{{splitting_feature_id: f3}}, ordered by (local_index, id) \
         — excludes the edge entry and the entry split by a different feature"
    );
    assert!(diags.is_empty());
    assert_eq!(kernel.extract_faces_calls(), 0, "SplitByFeature must not call extract_faces");
    assert_eq!(kernel.extract_edges_calls(), 0, "SplitByFeature must not call extract_edges");
}

#[test]
fn resolve_with_attributes_provenance_leaves_empty_table_is_empty_ok() {
    let table = TopologyAttributeTable::default();
    let mut kernel = CountingKernel::new();
    let fid = FeatureId::realization("f1", 0);

    let sv_created = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::CreatedByFeature(fid.clone()),
    )
    .expect("leaf");
    let mut diags = Vec::new();
    let got = resolve_with_attributes(&sv_created, &mut kernel, &table, &mut diags)
        .expect("resolve_with_attributes ok");
    assert!(got.is_empty(), "CreatedByFeature over an empty table resolves to empty");
    assert!(
        diags.is_empty(),
        "the empty→Undef decision lives in resolve_selector_to_list, not in resolve_leaf"
    );

    let sv_split = SelectorValue::leaf(
        SelectorKind::Face,
        target_ref(1),
        LeafQuery::SplitByFeature(fid),
    )
    .expect("leaf");
    let got = resolve_with_attributes(&sv_split, &mut kernel, &table, &mut diags)
        .expect("resolve_with_attributes ok");
    assert!(got.is_empty(), "SplitByFeature over an empty table resolves to empty");
    assert!(diags.is_empty());
}

// role_is_face classification (task 4831): wildcard-free over every `Role`
// variant, so a future Role addition is a compile error here until
// classified.
#[test]
fn role_is_face_classifies_face_vs_edge_vertex_roles() {
    for role in [
        Role::Cap(CapKind::Top),
        Role::Cap(CapKind::Bottom),
        Role::Cap(CapKind::Start),
        Role::Cap(CapKind::End),
        Role::Side,
        Role::RevolvedFace,
        Role::AxisFace,
        Role::SweptFace,
        Role::LoftedFace,
        Role::MidSurfaceFace,
        Role::LocalFeatureFace,
    ] {
        assert!(role_is_face(role), "{role:?} must classify as a face role");
    }
    for role in [
        Role::NewEdge,
        Role::MidSurfaceEdge,
        Role::CornerVertex {
            x: reify_ir::AxisSign::Pos,
            y: reify_ir::AxisSign::Pos,
            z: reify_ir::AxisSign::Pos,
        },
        Role::CapCornerVertex { face: CapKind::Top },
    ] {
        assert!(!role_is_face(role), "{role:?} must NOT classify as a face role");
    }
}

// (c) composites set-combine with K3 dedup in first-seen order ───────────

/// Shared 4-edge fixture: lengths 5,10,15,20 mm at ids 101..=104.
fn four_edge_kernel() -> (Vec<GeometryHandleId>, CountingKernel) {
    let edge_ids = vec![
        GeometryHandleId(101),
        GeometryHandleId(102),
        GeometryHandleId(103),
        GeometryHandleId(104),
    ];
    let kernel = CountingKernel::new()
        .with_edges(edge_ids.clone())
        .with_response(edge_ids[0], Value::Real(0.005))
        .with_response(edge_ids[1], Value::Real(0.010))
        .with_response(edge_ids[2], Value::Real(0.015))
        .with_response(edge_ids[3], Value::Real(0.020));
    (edge_ids, kernel)
}

/// An edge `ByLength` leaf over the shared 4-edge fixture.
fn len_leaf(min_m: f64, max_m: f64) -> SelectorValue {
    SelectorValue::leaf(
        SelectorKind::Edge,
        target_ref(1),
        LeafQuery::ByLength { min_m, max_m },
    )
    .expect("leaf")
}

#[test]
fn resolve_union_is_set_union_first_seen_order() {
    let (edge_ids, mut kernel) = four_edge_kernel();
    // A = {101,102} (4–12mm), B = {102,103} (8–16mm).
    let sv = SelectorValue::union(vec![len_leaf(0.004, 0.012), len_leaf(0.008, 0.016)])
        .expect("union");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![edge_ids[0], edge_ids[1], edge_ids[2]],
        "union dedups 102 and preserves first-seen order"
    );
}

#[test]
fn resolve_intersect_is_set_intersection() {
    let (edge_ids, mut kernel) = four_edge_kernel();
    let sv = SelectorValue::intersect(vec![
        len_leaf(0.004, 0.012), // {101,102}
        len_leaf(0.008, 0.016), // {102,103}
    ])
    .expect("intersect");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![edge_ids[1]],
        "intersect keeps only the shared 102"
    );
}

#[test]
fn resolve_difference_is_set_difference() {
    let (edge_ids, mut kernel) = four_edge_kernel();
    let sv = SelectorValue::difference(
        len_leaf(0.004, 0.012), // {101,102}
        len_leaf(0.008, 0.016), // {102,103}
    )
    .expect("difference");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert_eq!(
        got,
        vec![edge_ids[0]],
        "difference A−B drops 102, keeps 101"
    );
}

#[test]
fn resolve_intersect_empty_when_disjoint() {
    let (_edge_ids, mut kernel) = four_edge_kernel();
    let sv = SelectorValue::intersect(vec![
        len_leaf(0.004, 0.006), // {101}
        len_leaf(0.014, 0.016), // {103}
    ])
    .expect("intersect");
    let mut diags = Vec::new();
    let got = resolve(&sv, &mut kernel, &mut diags).expect("resolve ok");
    assert!(got.is_empty(), "disjoint intersection resolves to []");
}

// ── region_gated_leaves: per-leaf gate classification (tasks #4812, #12409) ──
//
// `region_gated_leaves(sv)` yields, for every gated leaf in left-most order,
// the capability the fail-closed gate needs, the `.ri` helper name for the
// diagnostic, and the leaf's own target. The per-leaf capability match is
// EXHAUSTIVE — every LeafQuery variant must be covered, so a future variant
// addition is a compile error in the source.
//
// Classification:
//   - geometric-predicate/bulk leaves + All → BRepAndMesh
//   - ByRole / CreatedByFeature / SplitByFeature → BRepOnly
//   - Face Named(role keyword)              → BRepOnly
//   - any other Named leaf                  → not gated (omitted)
//
// A compound selector is gated leaf by leaf, never by its first leaf alone.

/// The gated capabilities of `sv`, one per gated leaf in left-most order.
fn gated_capabilities(sv: &SelectorValue) -> Vec<reify_ir::QueryCapability> {
    crate::realized_world::region_gated_leaves(sv)
        .into_iter()
        .map(|l| l.capability)
        .collect()
}

/// The gate diagnostic names of `sv`, one per gated leaf in left-most order.
fn gated_names(sv: &SelectorValue) -> Vec<String> {
    crate::realized_world::region_gated_leaves(sv)
        .into_iter()
        .map(|l| l.display_name())
        .collect()
}

/// Helper: a SelectorValue leaf with a synthetic body handle.
fn body_sv(kind: SelectorKind, query: LeafQuery) -> SelectorValue {
    SelectorValue::leaf(kind, target_ref(1), query).expect("leaf")
}

#[test]
fn gated_leaf_capability_all_face_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(SelectorKind::Face, LeafQuery::All);
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh],
        "All-leaf selectors should be BRepAndMesh (resolves on BRep and Mesh)"
    );
}

#[test]
fn gated_leaf_capability_all_edge_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(SelectorKind::Edge, LeafQuery::All);
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_all_vertex_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(SelectorKind::Vertex, LeafQuery::All);
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_all_body_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(SelectorKind::Body, LeafQuery::All);
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_normal_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(
        SelectorKind::Face,
        LeafQuery::ByNormal { dir: [0.0, 0.0, 1.0], tol_rad: 0.01 },
    );
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_area_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(SelectorKind::Face, LeafQuery::ByArea { min_m2: 0.0, max_m2: 1.0 });
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_length_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(SelectorKind::Edge, LeafQuery::ByLength { min_m: 0.0, max_m: 1.0 });
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_height_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(SelectorKind::Edge, LeafQuery::ByHeight { z_m: 0.0, tol_m: 0.001 });
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_parallel_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(
        SelectorKind::Edge,
        LeafQuery::ByParallel { axis: [1.0, 0.0, 0.0], tol_rad: 0.01 },
    );
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_perpendicular_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(
        SelectorKind::Face,
        LeafQuery::ByPerpendicular { axis: [0.0, 1.0, 0.0], tol_rad: 0.01 },
    );
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_surface_kind_is_brep_and_mesh() {
    use reify_ir::{FaceSurfaceKind, QueryCapability};
    let sv = body_sv(SelectorKind::Face, LeafQuery::BySurfaceKind(FaceSurfaceKind::Plane));
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_curve_kind_is_brep_and_mesh() {
    use reify_ir::{EdgeCurveKind, QueryCapability};
    let sv = body_sv(SelectorKind::Edge, LeafQuery::ByCurveKind(EdgeCurveKind::Line));
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_extremal_bbox_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(
        SelectorKind::Face,
        LeafQuery::ByExtremalBbox { axis_index: 2, max: true, tol_m: 0.001 },
    );
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_extremal_centroid_is_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let sv = body_sv(
        SelectorKind::Face,
        LeafQuery::ByExtremalCentroid { axis_index: 1, max: false, tol_m: 0.001 },
    );
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaf_capability_by_role_is_brep_only() {
    use reify_ir::{QueryCapability, Role};
    let sv = body_sv(SelectorKind::Face, LeafQuery::ByRole(Role::MidSurfaceFace));
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepOnly],
        "ByRole is history-dependent; resolves on BRep only (task 4262 / PRD §5)"
    );
}

// task 4831 (P3β): D3 fail-closed sub-case (a) — non-BRep reprs gated off.
#[test]
fn gated_leaf_capability_created_by_feature_is_brep_only() {
    use reify_ir::QueryCapability;
    let fid = FeatureId::realization("f1", 0);
    let sv = body_sv(SelectorKind::Face, LeafQuery::CreatedByFeature(fid));
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepOnly],
        "CreatedByFeature is history-dependent; resolves on BRep only (PRD §3 D3)"
    );
}

#[test]
fn gated_leaf_capability_split_by_feature_is_brep_only() {
    use reify_ir::QueryCapability;
    let fid = FeatureId::realization("f1", 0);
    let sv = body_sv(SelectorKind::Face, LeafQuery::SplitByFeature(fid));
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepOnly],
        "SplitByFeature is history-dependent; resolves on BRep only (PRD §3 D3)"
    );
}

#[test]
fn gated_leaf_name_names_the_edge_class_sugar_the_user_wrote() {
    let boundary = |dir| {
        let sv = body_sv(
            SelectorKind::Edge,
            LeafQuery::BoundaryOfFacesByNormal { dir, tol_rad: 0.01 },
        );
        gated_names(&sv)
    };
    assert_eq!(boundary([0.0, 0.0, 1.0]), ["top_edges"]);
    assert_eq!(boundary([0.0, 0.0, -1.0]), ["bottom_edges"]);
    assert_eq!(boundary([1.0, 0.0, 0.0]), ["edges_bounding_faces_by_normal"]);
}

#[test]
fn gated_leaf_name_created_by_feature_contains_name() {
    let fid = FeatureId::realization("f1", 0);
    let sv = body_sv(SelectorKind::Face, LeafQuery::CreatedByFeature(fid));
    assert!(gated_names(&sv)[0].contains("created_by_feature"));
}

#[test]
fn gated_leaf_name_split_by_feature_contains_name() {
    let fid = FeatureId::realization("f1", 0);
    let sv = body_sv(SelectorKind::Face, LeafQuery::SplitByFeature(fid));
    assert!(gated_names(&sv)[0].contains("split_by_feature"));
}

#[test]
fn gated_leaf_capability_named_role_keyword_is_brep_only() {
    // A role keyword reads construction history, like ByRole.
    use reify_ir::QueryCapability;
    let sv = body_sv(SelectorKind::Face, LeafQuery::Named("top".into()));
    assert_eq!(gated_capabilities(&sv), [QueryCapability::BRepOnly]);
}

#[test]
fn gated_leaves_omit_a_named_non_keyword_leaf() {
    // A non-keyword label never reads geometry, so it is not gated; its
    // TopologyTagStale+empty path holds on every repr.
    let sv = body_sv(SelectorKind::Face, LeafQuery::Named("x_min".into()));
    assert!(
        crate::realized_world::region_gated_leaves(&sv).is_empty(),
        "a non-keyword Named leaf must not be gated"
    );
}

#[test]
fn gated_leaves_omit_a_role_keyword_named_leaf_of_a_non_face_kind() {
    // Role keywords name faces only, so an Edge/Vertex/Body role keyword
    // reads no construction history and, like any non-keyword label, is not
    // gated: `vertex(body, "top")` is not refused on a mesh body.
    for kind in [SelectorKind::Edge, SelectorKind::Vertex, SelectorKind::Body] {
        let sv = body_sv(kind, LeafQuery::Named("top".into()));
        assert!(
            crate::realized_world::region_gated_leaves(&sv).is_empty(),
            "[{kind:?}] a non-face role-keyword Named leaf must not be gated"
        );
    }
}

#[test]
fn gated_leaf_name_named_names_the_ctor_the_user_wrote() {
    let sv = body_sv(SelectorKind::Face, LeafQuery::Named("top".into()));
    assert_eq!(gated_names(&sv), ["face(\"top\")"]);
}

#[test]
fn gated_leaves_of_a_mixed_union_list_each_leaf_own_capability() {
    // Regression (#12409, finding fk-7d3117ccf8a7): a Union whose FIRST leaf is
    // BRepAndMesh but whose later leaf is BRepOnly (ByRole) yields BOTH leaves,
    // so the gate can refuse the BRepOnly one on a Mesh repr.
    use reify_ir::QueryCapability;
    let first = body_sv(
        SelectorKind::Face,
        LeafQuery::ByNormal { dir: [0.0, 0.0, 1.0], tol_rad: 0.01 },
    );
    let second = body_sv(SelectorKind::Face, LeafQuery::ByRole(reify_ir::Role::MidSurfaceFace));
    let sv = SelectorValue::union(vec![first, second]).expect("union");
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh, QueryCapability::BRepOnly]
    );
}

#[test]
fn gated_leaf_names_of_a_mixed_union_name_each_leaf_not_the_first() {
    // review:12409:5aff098c1e33: the name must come from the leaf that is gated,
    // so the BRepOnly leaf is named by its own helper, not `faces_by_normal`.
    let first = body_sv(
        SelectorKind::Face,
        LeafQuery::ByNormal { dir: [0.0, 0.0, 1.0], tol_rad: 0.01 },
    );
    let second = body_sv(SelectorKind::Face, LeafQuery::ByRole(reify_ir::Role::MidSurfaceFace));
    let sv = SelectorValue::union(vec![first, second]).expect("union");
    assert_eq!(
        gated_names(&sv),
        ["faces_by_normal", "faces_by_role(MidSurfaceFace)"]
    );
}

#[test]
fn gated_leaves_of_an_all_brep_and_mesh_union_are_all_brep_and_mesh() {
    use reify_ir::QueryCapability;
    let first = body_sv(
        SelectorKind::Face,
        LeafQuery::ByNormal { dir: [0.0, 0.0, 1.0], tol_rad: 0.01 },
    );
    let second = body_sv(SelectorKind::Face, LeafQuery::All);
    let sv = SelectorValue::union(vec![first, second]).expect("union");
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh, QueryCapability::BRepAndMesh]
    );
}

#[test]
fn gated_leaves_skip_a_named_first_leaf_but_keep_a_later_geometric_one() {
    // An un-gated (non-keyword) Named first leaf does not hide a later gated
    // leaf.
    use reify_ir::QueryCapability;
    let first = body_sv(SelectorKind::Face, LeafQuery::Named("x_min".into()));
    let second = body_sv(SelectorKind::Face, LeafQuery::All);
    let sv = SelectorValue::union(vec![first, second]).expect("union");
    assert_eq!(gated_capabilities(&sv), [QueryCapability::BRepAndMesh]);
}

#[test]
fn gated_leaves_of_a_difference_list_the_minuend_then_the_subtrahend() {
    use reify_ir::QueryCapability;
    let a = body_sv(SelectorKind::Face, LeafQuery::All);
    let b = body_sv(SelectorKind::Face, LeafQuery::ByRole(reify_ir::Role::MidSurfaceFace));
    let sv = SelectorValue::difference(a, b).expect("difference");
    assert_eq!(
        gated_capabilities(&sv),
        [QueryCapability::BRepAndMesh, QueryCapability::BRepOnly]
    );
}
