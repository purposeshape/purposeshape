//! Cross-crate integration test exercising the real `manifold3d`-backed
//! `ManifoldKernel` end-to-end: ingestion → chained Union/Difference/
//! Intersection → tessellation.
//!
//! # Why this test exists
//!
//! The in-crate `mod tests` unit tests in `src/kernel.rs` validate each
//! boolean arm and `tessellate` in isolation. This integration binary
//! pins three additional concerns:
//!
//! 1. The `test-fixtures`-gated API surface — concretely
//!    [`reify_kernel_manifold::test_fixtures::unit_cube_mesh`] and
//!    [`reify_kernel_manifold::test_fixtures::manifold_factory_for_test`] —
//!    is reachable from outside the crate when the feature is active.
//!    A regression that drops the self-dev-dep activation in
//!    `Cargo.toml:61` would break this test at compile time with an
//!    actionable message (see the `compile_error!` guard below).
//! 2. The kernel correctly chains operations: each output handle from
//!    one boolean arm is a valid input handle for the next.
//! 3. Tessellating a derived (not just ingested) `Manifold` returns a
//!    non-empty mesh — exercises the round-trip
//!    `from_mesh_f64 → boolean → to_mesh_f64` path the production
//!    pipeline relies on.
//!
//! # Compile-time feature guard
//!
//! Mirrors the now-deleted `tests/common/mod.rs` pattern, scoped to this
//! single test binary. If a future Cargo.toml refactor accidentally drops
//! the `features = ["test-fixtures"]` activation on the self-dev-dep,
//! this guard fires at compile time with an explanatory message rather
//! than producing a confusing "unknown function" error from the missing
//! `unit_cube_mesh` / `test_fixtures` API surface.

#[cfg(not(feature = "test-fixtures"))]
compile_error!(
    "boolean_ops_integration.rs requires the `test-fixtures` feature. \
     The self-dev-dep in crates/reify-kernel-manifold/Cargo.toml:61 should \
     activate this feature for ALL integration test binaries — if you are \
     seeing this error, that activation has been dropped. Restore it via \
     `reify-kernel-manifold = { path = \".\", features = [\"test-fixtures\"] }` \
     in [dev-dependencies]."
);

use reify_kernel_manifold::{kernel::ManifoldKernel, test_fixtures::unit_cube_mesh};
use reify_ir::{
    GeometryError, GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, MeshIngest, Value,
};

/// Round-trip integration: construct kernel → ingest two cubes → chain
/// three boolean ops → tessellate the final result.
///
/// Geometric setup: two unit cubes overlapping by 0.5 on the x axis.
///   - `a = [0,1]³`
///   - `b = [0.5, 1.5] × [0,1] × [0,1]`
///   - `u = a ∪ b` (~1.5×1×1 hull)
///   - `d = a - b` (the [0, 0.5] x-slab of `a`)
///   - `result = u ∩ d` (= `d`, since `d ⊂ u`)
///
/// We tessellate `result` and pin the structural mesh contract: at least
/// one vertex, at least one triangle, vertex count divisible by 3 (xyz),
/// index count divisible by 3 (triangles). We deliberately do NOT pin the
/// vertex count exactly — Manifold may merge co-planar faces or simplify
/// the boundary; the `Manifold::merge` semantics are the manifold-csg
/// crate's invariant, not a property this Reify integration test should
/// double-pin.
#[test]
fn boolean_ops_round_trip_via_factory_and_geometry_kernel_trait_object() {
    // `ManifoldKernel::new()` is the production factory shape (its
    // boxed sibling `manifold_factory()` calls `::new()` then `Box::new`).
    // `ingest_mesh` is now a production trait method on `GeometryKernel`, so
    // we could use either the concrete type or the boxed factory here; we use
    // the concrete type for clarity.
    let mut kernel = ManifoldKernel::new();

    let a: GeometryHandleId = kernel
        .ingest_mesh(&reify_test_support::validated(unit_cube_mesh([0.0, 0.0, 0.0])))
        .expect("unit_cube_mesh fixture must be a valid manifold")
        .id;
    let b: GeometryHandleId = kernel
        .ingest_mesh(&reify_test_support::validated(unit_cube_mesh([0.5, 0.0, 0.0])))
        .expect("unit_cube_mesh fixture must be a valid manifold")
        .id;

    let u = kernel
        .execute(&GeometryOp::Union { left: a, right: b })
        .expect("Union of two valid cubes must succeed");

    let d = kernel
        .execute(&GeometryOp::Difference { left: a, right: b })
        .expect("Difference of two valid cubes must succeed");

    let result = kernel
        .execute(&GeometryOp::Intersection {
            left: u.id,
            right: d.id,
        })
        .expect("Intersection of u and d must succeed (d ⊂ u, so result = d)");

    let mesh = kernel
        .tessellate(result.id, 0.0)
        .expect("tessellate of derived Manifold must succeed");

    assert!(
        !mesh.vertices.is_empty(),
        "tessellated chained-boolean mesh must have at least one vertex",
    );
    assert!(
        !mesh.indices.is_empty(),
        "tessellated chained-boolean mesh must have at least one triangle",
    );
    assert_eq!(
        mesh.vertices.len() % 3,
        0,
        "tessellated mesh vertices must come in xyz triplets",
    );
    assert_eq!(
        mesh.indices.len() % 3,
        0,
        "tessellated mesh indices must come in triangle triplets",
    );

    // Geometric sanity: result = u ∩ d where d = a - b = [0, 0.5] × [0,1]².
    // The tessellated mesh's x-extent must be capped at ≈ 0.5 (d's slab),
    // NOT at ≈ 1.5 (u's full x-extent). This pins that Intersection actually
    // clipped to `d` — a silent bug that returned `u` instead would produce
    // max_x ≈ 1.5 and fail here.
    //
    // Vertices are stored as a flat [x0,y0,z0, x1,y1,z1, ...] f32 array.
    // Tolerance 1e-4 absorbs manifold-csg floating-point rounding at the
    // shared x=0.5 face.
    let max_x = mesh
        .vertices
        .chunks(3)
        .map(|v| v[0])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        max_x <= 0.5 + 1e-4,
        "max x-coordinate of u ∩ d must be ≤ 0.5 (d's x-slab bound); got {max_x:.6} — \
         if this is ~1.5, Intersection returned u instead of d",
    );
    // Lower-bound pin: result must actually fill d's full slab up to x=0.5,
    // not collapse to a degenerate sliver near x=0. Catches a hypothetical
    // regression where Intersection returns a near-empty result that still
    // passes the nonempty-mesh and upper-bound checks.
    assert!(
        max_x >= 0.5 - 1e-4,
        "max x-coordinate of u ∩ d must reach d's far face at 0.5; got {max_x:.6} — \
         if max_x ≪ 0.5, Intersection produced a degenerate sliver",
    );
}

// ── BatchDifference (task 5317) ─────────────────────────────────────────────
//
// The batch difference shares the `BooleanDifference` classifier, so a kernel
// that claims difference executes it: `operands[0]` minus every later operand,
// through manifold-csg's `Manifold::batch_difference`. Manifold answers no
// Volume query, so the results are compared by bounding box, surface area and
// point containment. Every cube corner sits at a dyadic offset, so each value
// is exact up to float rounding.

/// Ingest `unit_cube_mesh(offset)`, the unit cube spanning
/// `[offset, offset + 1]`.
fn cube_at(kernel: &mut ManifoldKernel, offset: [f32; 3]) -> GeometryHandleId {
    kernel
        .ingest_mesh(&reify_test_support::validated(unit_cube_mesh(offset)))
        .expect("unit_cube_mesh fixture must be a valid manifold")
        .id
}

/// `[xmin, ymin, zmin, xmax, ymax, zmax]` of a whole-mesh handle, decoded
/// from the `{"xmin":_,…,"zmax":_}` BoundingBox reply.
fn bbox_of(kernel: &ManifoldKernel, id: GeometryHandleId) -> [f64; 6] {
    let json = match kernel.query(&GeometryQuery::BoundingBox(id)) {
        Ok(Value::String(s)) => s,
        other => panic!("BoundingBox must answer a JSON string, got {other:?}"),
    };
    let mut out = [f64::NAN; 6];
    for field in json.trim().trim_matches(|c| c == '{' || c == '}').split(',') {
        let (key, val) = field.split_once(':').expect("bbox field is key:value");
        let idx = ["xmin", "ymin", "zmin", "xmax", "ymax", "zmax"]
            .iter()
            .position(|k| *k == key.trim().trim_matches('"'))
            .unwrap_or_else(|| panic!("unexpected bbox key {key:?} in {json:?}"));
        out[idx] = val.trim().parse().expect("bbox value is numeric");
    }
    assert!(out.iter().all(|c| !c.is_nan()), "bbox {json:?} is missing a key");
    out
}

fn surface_area_of(kernel: &ManifoldKernel, id: GeometryHandleId) -> f64 {
    match kernel.query(&GeometryQuery::SurfaceArea(id)) {
        Ok(Value::Real(a)) => a,
        other => panic!("SurfaceArea must answer a Real, got {other:?}"),
    }
}

fn contains(kernel: &ManifoldKernel, id: GeometryHandleId, p: [f64; 3]) -> bool {
    match kernel.query(&GeometryQuery::Contains {
        handle: id,
        px: p[0],
        py: p[1],
        pz: p[2],
        tolerance: reify_ir::DEFAULT_CONTAINS_TOLERANCE_M,
    }) {
        Ok(Value::Bool(b)) => b,
        other => panic!("Contains must answer a Bool, got {other:?}"),
    }
}

fn assert_bbox(actual: [f64; 6], expected: [f64; 6], ctx: &str) {
    for (a, e) in actual.iter().zip(expected) {
        assert!(
            (a - e).abs() <= 1e-9,
            "{ctx}: bbox {actual:?} must be {expected:?} within 1e-9"
        );
    }
}

fn assert_area(actual: f64, expected: f64, ctx: &str) {
    assert!(
        (actual - expected).abs() <= 1e-9 * expected,
        "{ctx}: surface area {actual} must be {expected} within 1e-9 relative"
    );
}

/// Two disjoint tools trim both ends of the base: `[0,1]^3` minus
/// `[0.75, 1.75]` and `[-0.75, 0.25]` in x leaves the `[0.25, 0.75]` slab.
#[test]
fn batch_difference_subtracts_every_disjoint_tool_from_the_base() {
    let mut kernel = ManifoldKernel::new();
    let base = cube_at(&mut kernel, [0.0, 0.0, 0.0]);
    let t1 = cube_at(&mut kernel, [0.75, 0.0, 0.0]);
    let t2 = cube_at(&mut kernel, [-0.75, 0.0, 0.0]);

    let result = kernel
        .execute(&GeometryOp::BatchDifference {
            operands: vec![base, t1, t2],
        })
        .expect("BatchDifference of valid cubes must succeed")
        .id;

    assert_bbox(
        bbox_of(&kernel, result),
        [0.25, 0.0, 0.0, 0.75, 1.0, 1.0],
        "disjoint-tool batch",
    );
    assert_area(surface_area_of(&kernel, result), 4.0, "disjoint-tool batch");
    assert!(contains(&kernel, result, [0.5, 0.5, 0.5]), "the slab keeps its centre");
    assert!(!contains(&kernel, result, [0.1, 0.5, 0.5]), "t2 removed x < 0.25");
    assert!(!contains(&kernel, result, [0.9, 0.5, 0.5]), "t1 removed x > 0.75");
}

/// Overlapping tools: the batch result equals the pairwise
/// `Difference(base, Union(t1, t2))` on fresh handles — `[0,1]^3` minus
/// `[0.5, 1.5]` and `[0.25, 1.25]` in x leaves the `[0, 0.25]` slab.
#[test]
fn batch_difference_of_overlapping_tools_matches_the_pairwise_difference() {
    let mut kernel = ManifoldKernel::new();
    let base = cube_at(&mut kernel, [0.0, 0.0, 0.0]);
    let t1 = cube_at(&mut kernel, [0.5, 0.0, 0.0]);
    let t2 = cube_at(&mut kernel, [0.25, 0.0, 0.0]);
    let batched = kernel
        .execute(&GeometryOp::BatchDifference {
            operands: vec![base, t1, t2],
        })
        .expect("BatchDifference of overlapping cubes must succeed")
        .id;

    let base2 = cube_at(&mut kernel, [0.0, 0.0, 0.0]);
    let t1b = cube_at(&mut kernel, [0.5, 0.0, 0.0]);
    let t2b = cube_at(&mut kernel, [0.25, 0.0, 0.0]);
    let tools = kernel
        .execute(&GeometryOp::Union { left: t1b, right: t2b })
        .expect("Union of overlapping cubes must succeed")
        .id;
    let pairwise = kernel
        .execute(&GeometryOp::Difference { left: base2, right: tools })
        .expect("Difference must succeed")
        .id;

    let batch_bbox = bbox_of(&kernel, batched);
    assert_bbox(batch_bbox, bbox_of(&kernel, pairwise), "batch vs pairwise");
    assert_bbox(batch_bbox, [0.0, 0.0, 0.0, 0.25, 1.0, 1.0], "overlapping-tool batch");
    let batch_area = surface_area_of(&kernel, batched);
    assert_area(batch_area, surface_area_of(&kernel, pairwise), "batch vs pairwise");
    assert_area(batch_area, 3.0, "overlapping-tool batch");
}

/// A one-operand op is refused by the shared operand invariant, not by the
/// kernel's unsupported-op arm.
#[test]
fn one_operand_batch_difference_is_rejected_by_the_operand_invariant() {
    let mut kernel = ManifoldKernel::new();
    let base = cube_at(&mut kernel, [0.0, 0.0, 0.0]);
    match kernel.execute(&GeometryOp::BatchDifference { operands: vec![base] }) {
        Err(GeometryError::OperationFailed(msg)) => assert!(
            msg.contains("a base and at least one tool"),
            "the refusal must name the operand invariant, got {msg:?}"
        ),
        other => panic!("a one-operand BatchDifference must be OperationFailed, got {other:?}"),
    }
}
