use super::*;
use crate::orientation_signatures::ORIENTATION_TYPED_FN_NAMES;

// --- Step 21: Verify new geometry function names are recognized ---

#[test]
fn compile_geometry_linear_pattern_recognized() {
    assert!(is_geometry_function("linear_pattern"));
}

#[test]
fn compile_geometry_circular_pattern_recognized() {
    assert!(is_geometry_function("circular_pattern"));
}

#[test]
fn compile_geometry_mirror_recognized() {
    assert!(is_geometry_function("mirror"));
}

#[test]
fn compile_geometry_loft_recognized() {
    assert!(is_geometry_function("loft"));
}

#[test]
fn compile_geometry_shell_recognized() {
    assert!(is_geometry_function("shell"));
}

#[test]
fn compile_geometry_thicken_recognized() {
    assert!(is_geometry_function("thicken"));
}

/// `offset_curve` is the curve-offset modify op (ι, task 4193) — a fresh-curve
/// producer that takes a curve target + scalar distance (overloads 2&3 add a
/// 3rd reference-Surface / direction-Vector3 arg). It must be recognised as a
/// geometry-handle producer so the compiler dispatches it through
/// `compile_geometry_call` / `compile_modify_op`.
/// RED until step-10 adds "offset_curve" to GEOMETRY_FUNCTION_NAMES.
#[test]
fn compile_geometry_offset_curve_recognized() {
    assert!(is_geometry_function("offset_curve"));
    assert!(GEOMETRY_FUNCTION_NAMES.contains(&"offset_curve"));
}

#[test]
fn compile_geometry_offset_solid_recognized() {
    assert!(is_geometry_function("offset_solid"));
}

/// `thicken_asymmetric` is the 3-arg asymmetric-offset modify form (κ,
/// task 4194). It must be recognised as a geometry-handle producer so the
/// compiler dispatches it through `compile_geometry_call` / `compile_modify_op`.
#[test]
fn compile_geometry_thicken_asymmetric_recognized() {
    assert!(is_geometry_function("thicken_asymmetric"));
    assert!(GEOMETRY_FUNCTION_NAMES.contains(&"thicken_asymmetric"));
}

/// `offset_surface` (θ, task 4192) offsets a face along its normal by a
/// scalar distance (Skin mode of `BRepOffsetAPI_MakeOffsetShape`, distinct
/// from `offset_solid`, which takes a solid, not a face), producing a fresh
/// Surface. It must be recognised as a geometry-handle producer so the
/// compiler dispatches it through `compile_geometry_call` / `compile_modify_op`.
/// RED until step-6 adds "offset_surface" to GEOMETRY_FUNCTION_NAMES.
#[test]
fn compile_geometry_offset_surface_recognized() {
    assert!(is_geometry_function("offset_surface"));
    assert!(GEOMETRY_FUNCTION_NAMES.contains(&"offset_surface"));
}

#[test]
fn compile_geometry_fillet_all_recognized() {
    assert!(is_geometry_function("fillet_all"));
}

#[test]
fn compile_geometry_draft_recognized() {
    assert!(is_geometry_function("draft"));
}

/// `shell_open` must be a recognised geometry function (step-1 RED).
///
/// RED until step-2 adds "shell_open" to GEOMETRY_FUNCTION_NAMES.
#[test]
fn compile_geometry_shell_open_recognized() {
    assert!(
        is_geometry_function("shell_open"),
        "is_geometry_function(\"shell_open\") must be true after step-2 registration"
    );
}

/// `chamfer_asymmetric` is the 4-arg per-edge two-distance chamfer form
/// (β, task 4185). It must be recognised as a geometry-handle producer so the
/// compiler dispatches it through `compile_geometry_call` / `compile_modify_op`.
/// RED until step-12 adds "chamfer_asymmetric" to GEOMETRY_FUNCTION_NAMES.
#[test]
fn compile_geometry_chamfer_asymmetric_recognized() {
    assert!(is_geometry_function("chamfer_asymmetric"));
    assert!(GEOMETRY_FUNCTION_NAMES.contains(&"chamfer_asymmetric"));
}

// --- Boolean function recognition tests (step-1) ---

#[test]
fn compile_geometry_union_recognized() {
    assert!(is_geometry_function("union"));
}

#[test]
fn compile_geometry_intersection_recognized() {
    assert!(is_geometry_function("intersection"));
}

#[test]
fn compile_geometry_difference_recognized() {
    assert!(is_geometry_function("difference"));
}

#[test]
fn compile_geometry_union_all_recognized() {
    assert!(is_geometry_function("union_all"));
}

#[test]
fn compile_geometry_intersection_all_recognized() {
    assert!(is_geometry_function("intersection_all"));
}

#[test]
fn compile_geometry_linear_pattern_2d_recognized() {
    assert!(is_geometry_function("linear_pattern_2d"));
}

#[test]
fn compile_geometry_arbitrary_pattern_recognized() {
    assert!(is_geometry_function("arbitrary_pattern"));
}

// --- Sweep (pipe) compiler tests (task-310 step-13) ---

#[test]
fn is_geometry_function_sweep() {
    assert!(is_geometry_function("sweep"));
}

// --- Tube and pipe compound-shape tests (task-324 step-3) ---

#[test]
fn is_geometry_function_tube_recognized() {
    assert!(is_geometry_function("tube"));
}

#[test]
fn is_geometry_function_pipe_recognized() {
    assert!(is_geometry_function("pipe"));
}

// --- Torus primitive (task-4157 step-5) ---

#[test]
fn is_geometry_function_torus_recognized() {
    assert!(is_geometry_function("torus"));
}

// --- Centred primitives (task-4159) ---

#[test]
fn is_geometry_function_box_centered_recognized() {
    assert!(is_geometry_function("box_centered"));
}

#[test]
fn is_geometry_function_cylinder_centered_recognized() {
    assert!(is_geometry_function("cylinder_centered"));
}

// --- Cone (task-4156) ---

#[test]
fn is_geometry_function_cone_recognized() {
    // RED until step-6 adds "cone" to GEOMETRY_FUNCTION_NAMES.
    assert!(is_geometry_function("cone"));
}

// --- Geometry query helpers (task 2320 step-1) ---
//
// Sibling list to `GEOMETRY_FUNCTION_NAMES` for the three monomorphic
// conformance-query helpers that return `Type::Bool` and dispatch at
// eval-time via `reify_eval::geometry_ops::try_eval_conformance_query`.

#[test]
fn is_geometry_query_helper_recognises_is_watertight() {
    assert!(is_geometry_query_helper("is_watertight"));
}

#[test]
fn is_geometry_query_helper_recognises_is_manifold() {
    assert!(is_geometry_query_helper("is_manifold"));
}

#[test]
fn is_geometry_query_helper_recognises_is_orientable() {
    assert!(is_geometry_query_helper("is_orientable"));
}

// θ conformance predicates (task #4171) — RED until step-4 adds the names
// to GEOMETRY_QUERY_HELPER_NAMES.

#[test]
fn is_geometry_query_helper_recognises_is_closed() {
    assert!(is_geometry_query_helper("is_closed"));
}

#[test]
fn is_geometry_query_helper_recognises_is_connected() {
    assert!(is_geometry_query_helper("is_connected"));
}

#[test]
fn is_geometry_query_helper_recognises_is_bounded() {
    assert!(is_geometry_query_helper("is_bounded"));
}

#[test]
fn is_geometry_query_helper_rejects_constructor_names() {
    // `box` is a constructor in `GEOMETRY_FUNCTION_NAMES` — it must NOT
    // satisfy the query-helper predicate, otherwise the two lists would
    // overlap and `is_geometry_let` would misclassify the let-binding.
    assert!(!is_geometry_query_helper("box"));
}

#[test]
fn is_geometry_query_helper_rejects_unrelated_names() {
    // `volume` happens not to be a member of either list today; this
    // pins the negative answer so a future addition to the helpers does
    // not silently widen the predicate.
    assert!(!is_geometry_query_helper("volume"));
}

#[test]
fn is_geometry_query_helper_rejects_empty_name() {
    assert!(!is_geometry_query_helper(""));
}

#[test]
fn is_geometry_query_helper_is_case_sensitive() {
    // Reify function names are snake_case; PascalCase variants must not
    // match (mirrors the `GEOMETRY_FUNCTION_NAMES` case-sensitivity
    // contract documented above).
    assert!(!is_geometry_query_helper("IsWatertight"));
}

// --- Geometry topology-selector helpers (task 2324 step-8) ---
//
// Sibling list to `GEOMETRY_KINEMATIC_QUERY_NAMES` for the three
// topology-selector helpers per `docs/prds/topology-selectors.md` §3.9:
//   - `closest_point(point, geometry) -> Point3<Length>`
//   - `is_on(point, geometry) -> Bool`
//   - `angle_between_surfaces(a, b) -> Angle`
// Eval-time dispatch is in
// `reify_eval::geometry_ops::try_eval_topology_selector`, which routes to
// `GeometryQuery::ClosestPointOnShape` / `PointOnShape` / `SurfaceAngle`.

#[test]
fn is_geometry_topology_selector_recognises_closest_point() {
    assert!(is_geometry_topology_selector("closest_point"));
}

#[test]
fn is_geometry_topology_selector_recognises_is_on() {
    assert!(is_geometry_topology_selector("is_on"));
}

#[test]
fn is_geometry_topology_selector_recognises_angle_between_surfaces() {
    assert!(is_geometry_topology_selector("angle_between_surfaces"));
}

#[test]
fn is_geometry_topology_selector_rejects_conformance_query_names() {
    // `is_watertight` belongs to the conformance-query family; the lists
    // must remain disjoint so cell classification doesn't double-fire.
    assert!(!is_geometry_topology_selector("is_watertight"));
}

#[test]
fn is_geometry_topology_selector_rejects_kinematic_query_names() {
    // `interferes` belongs to the kinematic-query family; these lists are
    // disjoint per the `GEOMETRY_KINEMATIC_QUERY_NAMES` doc-comment.
    assert!(!is_geometry_topology_selector("interferes"));
}

#[test]
fn is_geometry_topology_selector_rejects_constructor_names() {
    // `box` is a constructor in `GEOMETRY_FUNCTION_NAMES` and must not
    // overlap with the topology-selector predicate.
    assert!(!is_geometry_topology_selector("box"));
}

#[test]
fn is_geometry_topology_selector_rejects_empty_name() {
    assert!(!is_geometry_topology_selector(""));
}

#[test]
fn is_geometry_topology_selector_is_case_sensitive() {
    // Reify function names are snake_case; PascalCase variants must not
    // match.
    assert!(!is_geometry_topology_selector("ClosestPoint"));
}

#[test]
fn topology_selector_result_type_closest_point_is_point3_length() {
    assert_eq!(
        topology_selector_result_type("closest_point"),
        Some(reify_core::Type::point3(reify_core::Type::length()))
    );
}

#[test]
fn topology_selector_result_type_is_on_is_bool() {
    assert_eq!(
        topology_selector_result_type("is_on"),
        Some(reify_core::Type::Bool)
    );
}

#[test]
fn topology_selector_result_type_angle_between_surfaces_is_angle() {
    assert_eq!(
        topology_selector_result_type("angle_between_surfaces"),
        Some(reify_core::Type::angle())
    );
}

#[test]
fn topology_selector_result_type_returns_none_for_unrecognised_names() {
    assert_eq!(topology_selector_result_type("is_watertight"), None);
    assert_eq!(topology_selector_result_type("interferes"), None);
    assert_eq!(topology_selector_result_type(""), None);
}

#[test]
fn topology_selector_result_type_returns_none_for_list_helper_names() {
    for &name in crate::list_helpers::LIST_HELPER_NAMES {
        assert_eq!(
            topology_selector_result_type(name),
            None,
            "list helper {name:?} must not be typed as a topology selector"
        );
    }
}

// --- Task 2699 topology-selector registry — table-driven coverage ---
//
// Single source of truth for the 11 names wired by task 2699 (PRD §3.9).
// Two test functions iterate this table: one asserts the predicate
// `is_geometry_topology_selector`, the other asserts
// `topology_selector_result_type`. Adding a 12th task-2699 name is a
// one-line table edit — no per-name boilerplate.
fn task_2699_topology_selector_cases() -> Vec<(&'static str, reify_core::Type)> {
    vec![
        // Task 4118 (γ): the 7 predicate/all selector constructors now
        // evaluate to a typed `Value::Selector(kind)` and so are typed
        // `Type::Selector(kind)` at compile time (not `List<Geometry>`).
        // The compiler inserts a `ResolveSelector` coercion node at the
        // three consumption sites (param-binding, single()/list-helper,
        // IndexAccess-object) to bridge `Selector → List<Geometry>`.
        (
            "edges",
            reify_core::Type::Selector(reify_core::ty::SelectorKind::Edge),
        ),
        (
            "faces",
            reify_core::Type::Selector(reify_core::ty::SelectorKind::Face),
        ),
        (
            "edges_by_length",
            reify_core::Type::Selector(reify_core::ty::SelectorKind::Edge),
        ),
        (
            "faces_by_area",
            reify_core::Type::Selector(reify_core::ty::SelectorKind::Face),
        ),
        (
            "faces_by_normal",
            reify_core::Type::Selector(reify_core::ty::SelectorKind::Face),
        ),
        (
            "edges_parallel_to",
            reify_core::Type::Selector(reify_core::ty::SelectorKind::Edge),
        ),
        (
            "edges_at_height",
            reify_core::Type::Selector(reify_core::ty::SelectorKind::Edge),
        ),
        // adjacent_faces / shared_edges remain List<Geometry>: they are
        // RELATIONAL queries with no `LeafQuery` representation (4117's
        // LeafQuery = {Named,All,ByNormal,ByArea,ByLength,ByHeight,
        // ByParallel}), so they are out of scope for the Selector re-type.
        (
            "adjacent_faces",
            reify_core::Type::List(Box::new(reify_core::Type::Geometry)),
        ),
        (
            "shared_edges",
            reify_core::Type::List(Box::new(reify_core::Type::Geometry)),
        ),
        (
            "center_of_mass",
            reify_core::Type::point3(reify_core::Type::length()),
        ),
        (
            "moment_of_inertia",
            reify_core::Type::tensor(
                2,
                3,
                reify_core::Type::Scalar {
                    dimension: reify_core::DimensionVector::MOMENT_OF_INERTIA,
                },
            ),
        ),
    ]
}

#[test]
fn is_geometry_topology_selector_recognises_all_task_2699_names() {
    for (name, _) in task_2699_topology_selector_cases() {
        assert!(
            is_geometry_topology_selector(name),
            "is_geometry_topology_selector({name:?}) must be true (task 2699 §3.9)"
        );
    }
}

#[test]
fn topology_selector_result_type_for_task_2699_names_matches_table() {
    for (name, expected) in task_2699_topology_selector_cases() {
        assert_eq!(
            topology_selector_result_type(name),
            Some(expected.clone()),
            "topology_selector_result_type({name:?}) must equal {expected:?} (task 2699 §3.9)"
        );
    }
}

// Task 4118 (γ): the 7 predicate/all selector constructors are typed
// `Type::Selector(kind)` (Edge / Face per the constructor), NOT
// `List<Geometry>`. The compiler bridges `Selector → List<Geometry>` via a
// `ResolveSelector` coercion node at the three consumption sites.
#[test]
fn topology_selector_result_type_for_re_typed_selectors_is_typed_selector() {
    use reify_core::Type;
    use reify_core::ty::SelectorKind;
    // edges/faces (All) and the predicate selectors.
    assert_eq!(
        topology_selector_result_type("faces"),
        Some(Type::Selector(SelectorKind::Face))
    );
    assert_eq!(
        topology_selector_result_type("edges"),
        Some(Type::Selector(SelectorKind::Edge))
    );
    assert_eq!(
        topology_selector_result_type("faces_by_normal"),
        Some(Type::Selector(SelectorKind::Face))
    );
    assert_eq!(
        topology_selector_result_type("faces_by_area"),
        Some(Type::Selector(SelectorKind::Face))
    );
    assert_eq!(
        topology_selector_result_type("edges_by_length"),
        Some(Type::Selector(SelectorKind::Edge))
    );
    assert_eq!(
        topology_selector_result_type("edges_at_height"),
        Some(Type::Selector(SelectorKind::Edge))
    );
    assert_eq!(
        topology_selector_result_type("edges_parallel_to"),
        Some(Type::Selector(SelectorKind::Edge))
    );
    // Relational selectors stay List<Geometry> (out of scope for the
    // Selector re-type — no LeafQuery representation).
    assert_eq!(
        topology_selector_result_type("adjacent_faces"),
        Some(Type::List(Box::new(Type::Geometry)))
    );
    assert_eq!(
        topology_selector_result_type("shared_edges"),
        Some(Type::List(Box::new(Type::Geometry)))
    );
}

// --- Task 3603 / GHR-α — geometry-query registry (PRD §1 Phase 1) ---
//
// The fifth geometry-name family, structurally parallel to the existing four
// (`GEOMETRY_FUNCTION_NAMES`, `GEOMETRY_QUERY_HELPER_NAMES`,
// `GEOMETRY_KINEMATIC_QUERY_NAMES`, `GEOMETRY_TOPOLOGY_SELECTOR_NAMES`).
// Per PRD §1 frozen list:
//   volume / area / length / perimeter / centroid / bounding_box /
//   distance / contains / intersects / geo_equiv / angle / curvature
//
// Phase 1 registers compile-time return types only; eval-time dispatch
// arrives in Phase 6 (GHR-ζ). Until then, cells hold `Value::Undef`, which
// `value_type_kind_matches` accepts for any type.
fn phase1_geometry_query_cases() -> Vec<(&'static str, reify_core::Type)> {
    use reify_core::{DimensionVector, Type};
    vec![
        (
            "volume",
            Type::Scalar {
                dimension: DimensionVector::VOLUME,
            },
        ),
        (
            "area",
            Type::Scalar {
                dimension: DimensionVector::AREA,
            },
        ),
        (
            "length",
            Type::Scalar {
                dimension: DimensionVector::LENGTH,
            },
        ),
        (
            "perimeter",
            Type::Scalar {
                dimension: DimensionVector::LENGTH,
            },
        ),
        ("centroid", Type::point3(Type::length())),
        ("bounding_box", Type::bounding_box()),
        (
            "distance",
            Type::Scalar {
                dimension: DimensionVector::LENGTH,
            },
        ),
        ("contains", Type::Bool),
        ("intersects", Type::Bool),
        ("geo_equiv", Type::Bool),
        ("angle", Type::angle()),
        (
            "curvature",
            Type::Scalar {
                dimension: DimensionVector::CURVATURE,
            },
        ),
    ]
}

#[test]
fn is_geometry_query_recognises_all_phase1_names() {
    for (name, _) in phase1_geometry_query_cases() {
        assert!(
            is_geometry_query(name),
            "is_geometry_query({name:?}) must be true (GHR-α PRD §1)"
        );
    }
}

#[test]
fn geometry_query_result_type_for_all_phase1_names_matches_table() {
    for (name, expected) in phase1_geometry_query_cases() {
        assert_eq!(
            geometry_query_result_type(name),
            Some(expected.clone()),
            "geometry_query_result_type({name:?}) must equal {expected:?} (GHR-α PRD §1)"
        );
    }
}

/// Disjointness invariant: `is_geometry_query` must reject names from the
/// four other geometry-name families. Without this, cell classification
/// could double-fire when adding the fifth dispatch arm in expr.rs.
#[test]
fn is_geometry_query_rejects_other_family_names() {
    // Constructor family (`GEOMETRY_FUNCTION_NAMES`).
    assert!(!is_geometry_query("box"), "must reject constructor 'box'");
    // Conformance-query family (`GEOMETRY_QUERY_HELPER_NAMES`).
    assert!(
        !is_geometry_query("is_watertight"),
        "must reject conformance-query 'is_watertight'"
    );
    // Kinematic-query family (`GEOMETRY_KINEMATIC_QUERY_NAMES`).
    assert!(
        !is_geometry_query("interferes"),
        "must reject kinematic-query 'interferes'"
    );
    // Topology-selector family (`GEOMETRY_TOPOLOGY_SELECTOR_NAMES`).
    assert!(
        !is_geometry_query("closest_point"),
        "must reject topology-selector 'closest_point'"
    );
    // Empty / unrelated.
    assert!(!is_geometry_query(""), "must reject empty name");
    assert!(
        !is_geometry_query("does_not_exist"),
        "must reject unrelated name"
    );
}

/// Case-sensitivity invariant: Reify function names are snake_case. The
/// PascalCase / camelCase form must not match (mirrors the other four
/// family case-sensitivity contracts).
#[test]
fn is_geometry_query_is_case_sensitive() {
    assert!(!is_geometry_query("Volume"));
    assert!(!is_geometry_query("BoundingBox"));
    assert!(!is_geometry_query("boundingBox"));
}

/// `geometry_query_result_type` returns `None` for any name not in the
/// Phase-1 frozen list — matches the contract of the sibling
/// `topology_selector_result_type`.
#[test]
fn geometry_query_result_type_returns_none_for_unrecognised_names() {
    assert_eq!(geometry_query_result_type("box"), None);
    assert_eq!(geometry_query_result_type("is_watertight"), None);
    assert_eq!(geometry_query_result_type("closest_point"), None);
    assert_eq!(geometry_query_result_type(""), None);
}

/// Maintenance invariant — iterates `GEOMETRY_QUERY_NAMES` *directly*
/// (not a hand-maintained fixture vec) and asserts every entry has a
/// corresponding result-type arm in `geometry_query_result_type`. Without
/// this, a 13th name added to the slice but missing a result-type arm
/// would pass the table-driven test (which iterates the fixture, not the
/// slice) and `.expect()`-panic in production when first called via the
/// `expr.rs::infer_type` dispatch
/// (`geometry_query_result_type(name).expect("is_geometry_query implies result type")`).
#[test]
fn geometry_query_names_each_have_a_result_type() {
    for name in GEOMETRY_QUERY_NAMES {
        assert!(
            geometry_query_result_type(name).is_some(),
            "GEOMETRY_QUERY_NAMES entry {name:?} has no matching arm in \
             geometry_query_result_type — adding a name to the slice \
             REQUIRES adding a parallel arm (or expr.rs will panic at \
             runtime)"
        );
    }
}

// -----------------------------------------------------------------------
// Task 3615 — KGQ-ζ: `normal` compiler registration
// -----------------------------------------------------------------------

/// `is_geometry_query("normal")` must return true once the KGQ-ζ
/// registration lands in step-4. Fails until then.
#[test]
fn is_geometry_query_recognises_normal() {
    assert!(
        is_geometry_query("normal"),
        "is_geometry_query(\"normal\") must be true after KGQ-ζ step-4 registration"
    );
}

/// `geometry_query_result_type("normal")` is `Some(Type::Direction)`: the
/// at-point surface normal is a unit Direction (direction-typing θ-b, C4).
#[test]
fn geometry_query_result_type_for_normal_is_direction() {
    use reify_core::Type;
    assert_eq!(
        geometry_query_result_type("normal"),
        Some(Type::Direction)
    );
}

// ── AffineMap constructor registration tests (step-11, task 3960 β) ────────
//
// These tests iterate the production `AFFINE_MAP_CONSTRUCTOR_NAMES` directly
// (not a local copy), so they track the production list automatically: adding
// a 12th constructor — or removing one — is exercised here without any test
// edit, and a name present in the const but unhandled by the classifier/
// result-type fns fails loudly.

#[test]
fn is_affine_map_constructor_recognises_all_constructor_names() {
    for &name in AFFINE_MAP_CONSTRUCTOR_NAMES {
        assert!(
            is_affine_map_constructor(name),
            "{name} must be recognised as an AffineMap constructor"
        );
    }
}

#[test]
fn is_affine_map_constructor_rejects_unrelated_names() {
    // Transform constructors are a distinct family (rigid vs general affine).
    assert!(!is_affine_map_constructor("box"));
    assert!(!is_affine_map_constructor("transform3"));
    assert!(!is_affine_map_constructor("transform3_identity"));
    // affine_apply / affine_compose are out of scope (tasks γ/ζ).
    assert!(!is_affine_map_constructor("affine_apply"));
    assert!(!is_affine_map_constructor(""));
    // Case-sensitive: PascalCase must not match snake_case names.
    assert!(!is_affine_map_constructor("AffineScale"));
}

#[test]
fn affine_map_constructor_result_type_is_affine_map_3_for_all() {
    for &name in AFFINE_MAP_CONSTRUCTOR_NAMES {
        assert_eq!(
            affine_map_constructor_result_type(name),
            Some(reify_core::Type::AffineMap(3)),
            "{name} must resolve to Type::AffineMap(3)"
        );
    }
}

// ─── η/4480: tolerancing marker (`nominal()`) registration ────────────────

#[test]
fn is_tolerancing_marker_recognises_all_marker_names() {
    for &name in TOLERANCING_MARKER_NAMES {
        assert!(
            is_tolerancing_marker(name),
            "{name} must be recognised as a tolerancing marker builtin"
        );
    }
}

#[test]
fn tolerancing_marker_result_type_is_geometry_for_all() {
    for &name in TOLERANCING_MARKER_NAMES {
        assert_eq!(
            tolerancing_marker_result_type(name),
            Some(reify_core::Type::Geometry),
            "{name} must resolve to Type::Geometry (zero-arg inert marker)"
        );
    }
}

#[test]
fn is_tolerancing_marker_rejects_unrelated_names() {
    // Geometry constructors / queries are distinct families.
    assert!(!is_tolerancing_marker("box"));
    assert!(!is_tolerancing_marker("max_deviation"));
    assert!(!is_tolerancing_marker("effective_tolerance_zone"));
    assert!(!is_tolerancing_marker(""));
    // Case-sensitive: Reify builtin names are snake_case.
    assert!(!is_tolerancing_marker("Nominal"));
    // `nominal` is a common *param* name (DimensionalTolerance.nominal,
    // etc.) — but only the zero-arg call builtin is the marker here.
    assert_eq!(tolerancing_marker_result_type("nominal_diameter"), None);
}

#[test]
fn affine_map_constructor_result_type_returns_none_for_unknown() {
    assert_eq!(affine_map_constructor_result_type("box"), None);
    assert_eq!(affine_map_constructor_result_type("transform3"), None);
    assert_eq!(affine_map_constructor_result_type(""), None);
}

// --- affine_map_algebra_result_type tests (step-8) ---

#[test]
fn algebra_affine_compose_returns_affine_map_3() {
    assert_eq!(
        affine_map_algebra_result_type("affine_compose", None),
        Some(reify_core::Type::AffineMap(3))
    );
    // First arg type does not change the result for affine_compose.
    assert_eq!(
        affine_map_algebra_result_type("affine_compose", Some(&reify_core::Type::AffineMap(3))),
        Some(reify_core::Type::AffineMap(3))
    );
}

#[test]
fn algebra_affine_inverse_returns_option_affine_map_3() {
    assert_eq!(
        affine_map_algebra_result_type("affine_inverse", None),
        Some(reify_core::Type::Option(Box::new(
            reify_core::Type::AffineMap(3)
        )))
    );
    assert_eq!(
        affine_map_algebra_result_type("affine_inverse", Some(&reify_core::Type::AffineMap(3))),
        Some(reify_core::Type::Option(Box::new(
            reify_core::Type::AffineMap(3)
        )))
    );
}

#[test]
fn algebra_determinant_with_affine_map_arg_returns_real() {
    assert_eq!(
        affine_map_algebra_result_type("determinant", Some(&reify_core::Type::AffineMap(3))),
        Some(reify_core::Type::dimensionless_scalar())
    );
}

#[test]
fn algebra_determinant_with_non_affine_arg_returns_none() {
    // When first arg is not AffineMap, fall through to the existing
    // matrix-determinant first-arg behaviour (return None here).
    assert_eq!(affine_map_algebra_result_type("determinant", None), None);
    assert_eq!(
        affine_map_algebra_result_type(
            "determinant",
            Some(&reify_core::Type::dimensionless_scalar())
        ),
        None
    );
}

#[test]
fn algebra_unknown_names_return_none() {
    assert_eq!(affine_map_algebra_result_type("affine_scale", None), None);
    assert_eq!(affine_map_algebra_result_type("affine_apply", None), None);
    assert_eq!(affine_map_algebra_result_type("box", None), None);
    assert_eq!(affine_map_algebra_result_type("", None), None);
}

/// Re-homed §4.1 dimensional contract (task 3963, PRD
/// docs/prds/v0_6/affine-map-type.md task ζ): `affine_apply` on a
/// `Point3<Length>` yields `Point3<Length>` unchanged — dimensionless
/// linear * Length + Length translation = Length, so the result type is
/// dimension-preserving. Mirrors `algebra_determinant_with_affine_map_arg_returns_real`.
///
/// `affine_map_algebra_result_type` is `pub(crate)`, so this in-crate unit
/// test is the only reachable home — an external `tests/` file cannot call
/// it, and `affine_apply` is in `GEOMETRY_FUNCTION_NAMES` so an end-to-end
/// `affine_apply(point, ..)` surface call is intercepted by the geometry-op
/// path before it would ever reach this typing function.
#[test]
fn algebra_affine_apply_with_point_length_arg_returns_same_type() {
    let point3_length = reify_core::Type::Point {
        n: 3,
        quantity: Box::new(reify_core::Type::Scalar {
            dimension: reify_core::DimensionVector::LENGTH,
        }),
    };
    assert_eq!(
        affine_map_algebra_result_type("affine_apply", Some(&point3_length)),
        Some(point3_length.clone()),
        "affine_apply on Point3<Length> must return Point3<Length> unchanged"
    );
    // The delta/3962 hook must still hold: no first-arg type -> None.
    assert_eq!(affine_map_algebra_result_type("affine_apply", None), None);
}

#[test]
fn algebra_affine_apply_claims_only_point3_length() {
    for (label, quantity) in [
        ("Angle", reify_core::Type::angle()),
        ("dimensionless", reify_core::Type::dimensionless_scalar()),
        (
            "Mass",
            reify_core::Type::Scalar {
                dimension: reify_core::DimensionVector::MASS,
            },
        ),
    ] {
        let point = reify_core::Type::point3(quantity);
        assert_eq!(
            affine_map_algebra_result_type("affine_apply", Some(&point)),
            None,
            "Point3<{label}>: RULING #6089 — an AffineMap's translation is Length, so \
             `linear·Q + Length` is ill-dimensioned unless Q is Length and must not be claimed"
        );
    }
}

// --- 2-D profile face producers (task-4160) ---
// RED until step-6 adds "rectangle" and "circle" to GEOMETRY_FUNCTION_NAMES.

#[test]
fn is_geometry_function_rectangle_recognized() {
    // RED until step-6 adds "rectangle" to GEOMETRY_FUNCTION_NAMES.
    assert!(is_geometry_function("rectangle"));
}

#[test]
fn is_geometry_function_circle_recognized() {
    // RED until step-6 adds "circle" to GEOMETRY_FUNCTION_NAMES.
    assert!(is_geometry_function("circle"));
}

// --- 2-D profile face producers (task-4161) ---
// RED until step-6 adds "polygon" and "ellipse" to GEOMETRY_FUNCTION_NAMES.

#[test]
fn is_geometry_function_polygon_recognized() {
    // RED until step-6 adds "polygon" to GEOMETRY_FUNCTION_NAMES.
    assert!(is_geometry_function("polygon"));
}

#[test]
fn is_geometry_function_ellipse_recognized() {
    // RED until step-6 adds "ellipse" to GEOMETRY_FUNCTION_NAMES.
    assert!(is_geometry_function("ellipse"));
}

// --- split topology selector (task 4190, step-5 RED / step-6 GREEN) ---
//
// `split(solid, plane) -> List<Solid>` joins the topology-selector family
// (GEOMETRY_TOPOLOGY_SELECTOR_NAMES), NOT GEOMETRY_FUNCTION_NAMES, because
// it returns List<Solid> (multi-output). Family-disjointness invariant: once
// "split" is added to GEOMETRY_TOPOLOGY_SELECTOR_NAMES, the existing
// disjointness test
// `unresolved_function::tests::builtin_name_families_are_pairwise_disjoint`
// continues to pass because "split" is absent from all other families.

#[test]
fn is_geometry_topology_selector_recognises_split() {
    // RED until step-6 adds "split" to GEOMETRY_TOPOLOGY_SELECTOR_NAMES.
    assert!(is_geometry_topology_selector("split"));
}

#[test]
fn topology_selector_result_type_split_is_list_geometry() {
    // RED until step-6 adds the "split" arm to topology_selector_result_type.
    assert_eq!(
        topology_selector_result_type("split"),
        Some(reify_core::Type::List(Box::new(reify_core::Type::Geometry)))
    );
}

#[test]
fn split_is_not_a_geometry_function() {
    // split is in the topology-selector family, NOT the constructor family.
    assert!(!is_geometry_function("split"));
}

#[test]
fn split_is_not_a_geometry_query_helper() {
    assert!(!is_geometry_query_helper("split"));
}

#[test]
fn split_is_not_a_geometry_kinematic_query() {
    assert!(!is_geometry_kinematic_query("split"));
}

// ── task 4368: vertices / vertex selector ctors ───────────────────────────

/// `"vertices"` and `"vertex"` must be members of
/// `GEOMETRY_TOPOLOGY_SELECTOR_NAMES` so `is_geometry_topology_selector`
/// returns `true` for both.
///
/// RED until step-10 adds them to the names array.
#[test]
fn is_geometry_topology_selector_recognises_vertices_and_vertex() {
    assert!(
        is_geometry_topology_selector("vertices"),
        "\"vertices\" must be in GEOMETRY_TOPOLOGY_SELECTOR_NAMES"
    );
    assert!(
        is_geometry_topology_selector("vertex"),
        "\"vertex\" must be in GEOMETRY_TOPOLOGY_SELECTOR_NAMES"
    );
}

/// `topology_selector_result_type("vertices")` must return
/// `Some(Type::Selector(SelectorKind::Vertex))`.
///
/// RED until step-10 adds the arm.
#[test]
fn topology_selector_result_type_vertices_is_vertex_selector() {
    use reify_core::Type;
    use reify_core::ty::SelectorKind;
    assert_eq!(
        topology_selector_result_type("vertices"),
        Some(Type::Selector(SelectorKind::Vertex)),
        "topology_selector_result_type(\"vertices\") must be Some(Selector(Vertex))"
    );
}

/// `topology_selector_result_type("vertex")` must return
/// `Some(Type::Selector(SelectorKind::Vertex))`.
///
/// RED until step-10 adds the arm.
#[test]
fn topology_selector_result_type_vertex_is_vertex_selector() {
    use reify_core::Type;
    use reify_core::ty::SelectorKind;
    assert_eq!(
        topology_selector_result_type("vertex"),
        Some(Type::Selector(SelectorKind::Vertex)),
        "topology_selector_result_type(\"vertex\") must be Some(Selector(Vertex))"
    );
}

// --- Named-leaf constructors (task 4119 δ, step-8 GREEN) -----------------
//
// `face(geometry, name) -> Selector(Face)`, `edge(geometry, name) ->
// Selector(Edge)`, `solid_body(geometry, name) -> Selector(Body)` join the
// topology-selector family.  `body` is intentionally absent (RBD ctor).

#[test]
fn is_geometry_topology_selector_recognises_face_edge_solid_body() {
    assert!(is_geometry_topology_selector("face"));
    assert!(is_geometry_topology_selector("edge"));
    assert!(is_geometry_topology_selector("solid_body"));
}

#[test]
fn topology_selector_result_type_named_ctors() {
    assert_eq!(
        topology_selector_result_type("face"),
        Some(reify_core::Type::Selector(
            reify_core::ty::SelectorKind::Face
        ))
    );
    assert_eq!(
        topology_selector_result_type("edge"),
        Some(reify_core::Type::Selector(
            reify_core::ty::SelectorKind::Edge
        ))
    );
    assert_eq!(
        topology_selector_result_type("solid_body"),
        Some(reify_core::Type::Selector(
            reify_core::ty::SelectorKind::Body
        ))
    );
}

/// Task 4536 (step-1 RED). `mid_surface(body)` is a topology selector that
/// builds a `Type::Selector(Face)` leaf addressing the shell-extract
/// `Role::MidSurfaceFace` attribute. It must be registered in the selector
/// names table and result-type map exactly like `faces` (which is also
/// `Selector(Face)`), so the compiler inserts the `ResolveSelector` coercion
/// at consumption sites. RED until step-2 registers the name + result-type arm.
#[test]
fn mid_surface_is_a_face_topology_selector() {
    assert!(
        GEOMETRY_TOPOLOGY_SELECTOR_NAMES.contains(&"mid_surface"),
        "`mid_surface` must be in GEOMETRY_TOPOLOGY_SELECTOR_NAMES (the \
         shell-extract MidSurfaceFace selector, task 4536)"
    );
    assert!(is_geometry_topology_selector("mid_surface"));
    assert_eq!(
        topology_selector_result_type("mid_surface"),
        Some(reify_core::Type::Selector(
            reify_core::ty::SelectorKind::Face
        ))
    );
}

/// Guard: `body` must NOT be in GEOMETRY_TOPOLOGY_SELECTOR_NAMES.
/// `body` is the RBD mechanism constructor (JOINT_TYPED_FN_NAMES →
/// StructureRef("Mechanism")); `solid_body` is the Named-leaf BodySelector
/// ctor (PRD §11.1).  This test catches any accidental future collision.
#[test]
fn body_is_not_a_topology_selector_solid_body_is_the_named_ctor() {
    assert!(
        !GEOMETRY_TOPOLOGY_SELECTOR_NAMES.contains(&"body"),
        "`body` must NOT be in GEOMETRY_TOPOLOGY_SELECTOR_NAMES — it is the \
         RBD mechanism constructor (JOINT_TYPED_FN_NAMES); use `solid_body` \
         for the Named-leaf BodySelector ctor (PRD §11.1)"
    );
    assert!(
        is_geometry_topology_selector("solid_body"),
        "`solid_body` must be in GEOMETRY_TOPOLOGY_SELECTOR_NAMES (the Named-leaf \
         BodySelector ctor, PRD §11.1)"
    );
}

// --- Task 3523: selector_vocabulary_v2 leaf-predicate ctors (step-3 RED) --
//
// 6 leaf constructors join the topology-selector family: the perpendicular
// and extremal Face-kind ctors + the surface/curve-kind ctors. RED (assertion
// failure — name absent / result_type None) until step-4 registers them.

#[test]
fn is_geometry_topology_selector_recognises_v2_leaf_ctors() {
    for name in [
        "faces_perpendicular_to",
        "edges_perpendicular_to",
        "faces_by_surface_kind",
        "edges_by_curve_kind",
        "extremal_by_bbox",
        "extremal_by_centroid",
    ] {
        assert!(
            is_geometry_topology_selector(name),
            "`{name}` must be in GEOMETRY_TOPOLOGY_SELECTOR_NAMES (task 3523)"
        );
    }
}

#[test]
fn topology_selector_result_type_v2_face_leaf_ctors_are_face_selector() {
    use reify_core::Type;
    use reify_core::ty::SelectorKind;
    for name in [
        "faces_perpendicular_to",
        "faces_by_surface_kind",
        "extremal_by_bbox",
        "extremal_by_centroid",
    ] {
        assert_eq!(
            topology_selector_result_type(name),
            Some(Type::Selector(SelectorKind::Face)),
            "topology_selector_result_type(\"{name}\") must be Some(Selector(Face))"
        );
    }
}

#[test]
fn topology_selector_result_type_v2_edge_leaf_ctors_are_edge_selector() {
    use reify_core::Type;
    use reify_core::ty::SelectorKind;
    for name in ["edges_perpendicular_to", "edges_by_curve_kind"] {
        assert_eq!(
            topology_selector_result_type(name),
            Some(Type::Selector(SelectorKind::Edge)),
            "topology_selector_result_type(\"{name}\") must be Some(Selector(Edge))"
        );
    }
}

// -----------------------------------------------------------------------
// Task 4315 / S8 ρ (#8905) — geometry_query_arg_aware_result_type
// -----------------------------------------------------------------------
//
// Args are built in the shape the compiler emits: a selector call typed as
// the registry (`topology_selector_result_type`) types it, indexed through
// the same `coerce_selector_arg` call expr.rs's IndexAccess arm makes.

/// A no-arg call to `selector_name`, typed as the registry types it.
fn make_selector_call(selector_name: &str) -> reify_ir::CompiledExpr {
    use reify_core::hash::ContentHash;
    use reify_ir::{CompiledExpr, CompiledExprKind, ResolvedFunction};
    CompiledExpr {
        kind: CompiledExprKind::FunctionCall {
            function: ResolvedFunction {
                name: selector_name.to_string(),
                qualified_name: format!("std::{}", selector_name),
            },
            args: vec![],
        },
        result_type: topology_selector_result_type(selector_name)
            .unwrap_or_else(|| panic!("{selector_name:?} has no registry result type")),
        content_hash: ContentHash::of(selector_name.as_bytes()),
    }
}

/// Wrap `object` in `IndexAccess { object, index: Literal(Int(0)) }` typed `Geometry`.
fn index_0(object: reify_ir::CompiledExpr) -> reify_ir::CompiledExpr {
    use reify_ir::{CompiledExpr, Value};
    let idx = CompiledExpr::literal(Value::Int(0), reify_core::Type::Int);
    CompiledExpr::index_access(object, idx, reify_core::Type::Geometry)
}

/// `object[0]` as expr.rs's IndexAccess arm compiles it: a Selector-typed
/// object is wrapped in `ResolveSelector`, a List-typed one stays bare.
fn indexed(object: reify_ir::CompiledExpr) -> reify_ir::CompiledExpr {
    index_0(crate::coerce::coerce_selector_arg(
        object,
        &reify_core::Type::List(Box::new(reify_core::Type::Geometry)),
    ))
}

fn matrix_2x2_curvature() -> reify_core::Type {
    use reify_core::{DimensionVector, Type};
    Type::Matrix {
        m: 2,
        n: 2,
        quantity: Box::new(Type::Scalar {
            dimension: DimensionVector::CURVATURE,
        }),
    }
}

/// The registered topology selectors whose registry result type satisfies `keep`.
fn selector_names_typed(keep: impl Fn(&reify_core::Type) -> bool) -> Vec<&'static str> {
    GEOMETRY_TOPOLOGY_SELECTOR_NAMES
        .iter()
        .copied()
        .filter(|name| topology_selector_result_type(name).is_some_and(|ty| keep(&ty)))
        .collect()
}

/// Every Face-kind selector, indexed, is a surface: the kind is read from
/// the type, so a new Face ctor needs no edit here.
#[test]
fn curvature_over_every_indexed_face_kind_selector_types_matrix() {
    use reify_core::Type;
    use reify_core::ty::SelectorKind;
    let face_kind = selector_names_typed(|ty| *ty == Type::Selector(SelectorKind::Face));
    for name in ["extremal_by_bbox", "mid_surface"] {
        assert!(
            face_kind.contains(&name),
            "{name:?} must be a registered Selector(Face) selector, got {face_kind:?}"
        );
    }
    for name in face_kind {
        assert_eq!(
            geometry_query_arg_aware_result_type(
                "curvature",
                Some(&indexed(make_selector_call(name)))
            ),
            Some(matrix_2x2_curvature()),
            "curvature({name}(...)[i], pt) must compile-type as Matrix{{2,2,Curvature}}"
        );
    }
}

/// Edge-, Vertex- and Body-kind selectors, indexed, are not surfaces.
#[test]
fn curvature_over_indexed_non_face_kind_selectors_returns_none() {
    use reify_core::Type;
    use reify_core::ty::SelectorKind;
    let other_kinds = selector_names_typed(
        |ty| matches!(ty, Type::Selector(kind) if *kind != SelectorKind::Face),
    );
    for name in ["edges", "vertices", "solid_body"] {
        assert!(
            other_kinds.contains(&name),
            "{name:?} must be a registered non-Face Selector selector, got {other_kinds:?}"
        );
    }
    for name in other_kinds {
        assert_eq!(
            geometry_query_arg_aware_result_type(
                "curvature",
                Some(&indexed(make_selector_call(name)))
            ),
            None,
            "curvature({name}(...)[i], pt) must return None (falls through to Scalar default)"
        );
    }
}

/// `adjacent_faces` is List-typed, so it is indexed bare and classified by name.
#[test]
fn curvature_over_indexed_adjacent_faces_types_matrix() {
    assert_eq!(
        geometry_query_arg_aware_result_type(
            "curvature",
            Some(&indexed(make_selector_call("adjacent_faces")))
        ),
        Some(matrix_2x2_curvature()),
        "curvature(adjacent_faces(...)[i], pt) must compile-type as Matrix{{2,2,Curvature}}"
    );
}

/// `shared_edges` is List-typed like `adjacent_faces` but yields edges.
#[test]
fn curvature_over_indexed_shared_edges_returns_none() {
    assert_eq!(
        geometry_query_arg_aware_result_type(
            "curvature",
            Some(&indexed(make_selector_call("shared_edges")))
        ),
        None,
        "curvature(shared_edges(...)[i], pt) must return None (falls through to Scalar default)"
    );
}

/// An indexed let-bound selector carries its kind in its type, not a call name.
#[test]
fn curvature_over_indexed_let_bound_selector_classifies_by_kind() {
    use reify_core::Type;
    use reify_core::identity::ValueCellId;
    use reify_core::ty::SelectorKind;
    use reify_ir::CompiledExpr;
    let fs = |kind| CompiledExpr::value_ref(ValueCellId::new("S", "fs"), Type::Selector(kind));
    assert_eq!(
        geometry_query_arg_aware_result_type("curvature", Some(&indexed(fs(SelectorKind::Face)))),
        Some(matrix_2x2_curvature()),
        "curvature(fs[i], pt) with fs: Selector(Face) must compile-type as Matrix{{2,2,Curvature}}"
    );
    assert_eq!(
        geometry_query_arg_aware_result_type("curvature", Some(&indexed(fs(SelectorKind::Edge)))),
        None,
        "curvature(fs[i], pt) with fs: Selector(Edge) must return None"
    );
}

/// curvature with a let-bound Geometry handle (`let f = faces(b)[0]`) → None
#[test]
fn curvature_value_ref_arg_returns_none() {
    use reify_core::identity::ValueCellId;
    use reify_ir::CompiledExpr;
    let solid_arg = CompiledExpr::value_ref(
        ValueCellId::new("S", "my_solid"),
        reify_core::Type::Geometry,
    );
    assert_eq!(
        geometry_query_arg_aware_result_type("curvature", Some(&solid_arg)),
        None,
        "curvature(let_bound_handle, pt) must return None (an un-indexed Geometry handle carries no kind)"
    );
}

/// curvature with a bare faces() call (not wrapped in IndexAccess) → None
#[test]
fn curvature_bare_faces_call_returns_none() {
    let bare_faces = make_selector_call("faces");
    assert_eq!(
        geometry_query_arg_aware_result_type("curvature", Some(&bare_faces)),
        None,
        "curvature(faces(...), pt) without index must return None"
    );
}

/// Non-curvature name with an indexed face selector arg → None
#[test]
fn non_curvature_name_with_surface_arg_returns_none() {
    let surface_arg = indexed(make_selector_call("faces"));
    assert_eq!(
        geometry_query_arg_aware_result_type("area", Some(&surface_arg)),
        None,
        "non-curvature name 'area' with surface arg must return None"
    );
}

/// curvature with no first arg → None
#[test]
fn curvature_no_arg_returns_none() {
    use reify_ir::CompiledExpr;
    assert_eq!(
        geometry_query_arg_aware_result_type("curvature", None::<&CompiledExpr>),
        None,
        "curvature with no first arg must return None"
    );
}

/// Regression pin: geometry_query_result_type("curvature") stays Scalar<Curvature>
/// (the arg-aware fn overrides it only for an indexed face selector; the table default
/// must remain unchanged so the .or_else fallthrough keeps working).
#[test]
fn geometry_query_result_type_curvature_unchanged() {
    use reify_core::{DimensionVector, Type};
    assert_eq!(
        geometry_query_result_type("curvature"),
        Some(Type::Scalar {
            dimension: DimensionVector::CURVATURE,
        }),
        "geometry_query_result_type(\"curvature\") must remain Scalar<Curvature> (default table)"
    );
}

/// A Selector-typed name in FACE_PRODUCING_SELECTOR_NAMES would be dead: its
/// indexed form is always ResolveSelector-wrapped and classified by type.
#[test]
fn face_producing_selector_names_are_list_typed() {
    use reify_core::Type;
    for name in FACE_PRODUCING_SELECTOR_NAMES {
        assert_eq!(
            topology_selector_result_type(name),
            Some(Type::List(Box::new(Type::Geometry))),
            "FACE_PRODUCING_SELECTOR_NAMES entry {name:?} must be List<Geometry>-typed; \
             a Selector(Face)-typed selector is classified by its type"
        );
    }
}

/// Structural invariant: every name in FACE_PRODUCING_SELECTOR_NAMES must
/// also appear in GEOMETRY_TOPOLOGY_SELECTOR_NAMES.
///
/// Enforces the documented subset relationship: if a future edit adds a
/// name to FACE_PRODUCING_SELECTOR_NAMES that is absent from
/// GEOMETRY_TOPOLOGY_SELECTOR_NAMES, this test fails immediately rather
/// than silently wiring the structural detector to an unregistered name.
#[test]
fn face_producing_selector_names_is_subset_of_geometry_topology_selector_names() {
    for name in FACE_PRODUCING_SELECTOR_NAMES {
        assert!(
            GEOMETRY_TOPOLOGY_SELECTOR_NAMES.contains(name),
            "FACE_PRODUCING_SELECTOR_NAMES entry {name:?} must also appear in \
             GEOMETRY_TOPOLOGY_SELECTOR_NAMES (documented subset invariant)"
        );
    }
}

// -----------------------------------------------------------------------
// Task 4278 — DYNAMICS_CONSTRUCTOR_NAMES / is_dynamics_constructor (step-9 RED)
// -----------------------------------------------------------------------
//
// Tests for the new DYNAMICS_CONSTRUCTOR_NAMES family and is_dynamics_constructor
// predicate:
//   is_dynamics_constructor("point_mass") → true
//   is_dynamics_constructor("mass_properties") → true
//   unrelated names → false
//   disjointness: every DYNAMICS_CONSTRUCTOR_NAMES entry absent from every
//     other classification family
//
// These tests FAIL TO COMPILE until step-10 adds `DYNAMICS_CONSTRUCTOR_NAMES`
// and `is_dynamics_constructor` — that is the expected RED signal.

/// Task 4278 step-9 (RED). `is_dynamics_constructor("point_mass")` and
/// `is_dynamics_constructor("mass_properties")` must return true. Unrelated
/// names — "box" (geometry constructor), "body_mass_props" (DYNAMICS_QUERY_NAMES),
/// and "sqrt" (math-op) — must return false.
/// RED until step-10 adds `DYNAMICS_CONSTRUCTOR_NAMES` and
/// `is_dynamics_constructor`.
#[test]
fn dynamics_constructor_predicate_recognizes_ctor_names() {
    assert!(
        is_dynamics_constructor("point_mass"),
        "is_dynamics_constructor must recognize 'point_mass' (task 4278)"
    );
    assert!(
        is_dynamics_constructor("mass_properties"),
        "is_dynamics_constructor must recognize 'mass_properties' (task 4278)"
    );
    assert!(
        !is_dynamics_constructor("box"),
        "is_dynamics_constructor must reject geometry name 'box'"
    );
    assert!(
        !is_dynamics_constructor("body_mass_props"),
        "is_dynamics_constructor must reject dynamics-query name 'body_mass_props' \
         (DYNAMICS_QUERY_NAMES is a separate family)"
    );
    assert!(
        !is_dynamics_constructor("sqrt"),
        "is_dynamics_constructor must reject math-op name 'sqrt'"
    );
}

// -----------------------------------------------------------------------
// Task #4629 W2 — FEA envelope builtins: compiler return-type wiring
// -----------------------------------------------------------------------

/// `is_fea_envelope_query` must recognise all three envelope names.
#[test]
fn is_fea_envelope_query_recognises_all_envelope_names() {
    for name in &[
        "envelope_von_mises",
        "envelope_max_principal",
        "envelope_displacement_magnitude",
    ] {
        assert!(
            is_fea_envelope_query(name),
            "is_fea_envelope_query({name:?}) must be true (FEA envelope family, task #4629 W2)"
        );
    }
    // Unrelated names must not be recognised.
    assert!(
        !is_fea_envelope_query("von_mises"),
        "must not claim analysis-reduction von_mises"
    );
    assert!(
        !is_fea_envelope_query("envelope"),
        "must not claim unregistered bare 'envelope'"
    );
    assert!(
        !is_fea_envelope_query("sample"),
        "must not claim field-op 'sample'"
    );
    assert!(!is_fea_envelope_query(""), "must reject empty name");
    assert!(
        !is_fea_envelope_query("Envelope_von_mises"),
        "must be case-sensitive"
    );
}

/// `fea_envelope_result_type` returns the correct `Field<Point3<Length>, …>` type
/// for each registered envelope name and `None` for unknown names.
#[test]
fn fea_envelope_result_type_returns_correct_field_types() {
    use reify_core::{DimensionVector, Type};

    let point3_length = Type::Point {
        n: 3,
        quantity: Box::new(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
    };

    // envelope_von_mises → Field<Point3<Length>, Scalar<PRESSURE>>
    assert_eq!(
        fea_envelope_result_type("envelope_von_mises"),
        Some(Type::Field {
            domain: Box::new(point3_length.clone()),
            codomain: Box::new(Type::Scalar {
                dimension: DimensionVector::PRESSURE
            }),
        }),
        "envelope_von_mises must type as Field<Point3<Length>, Scalar<PRESSURE>>"
    );

    // envelope_max_principal → Field<Point3<Length>, Scalar<PRESSURE>>
    assert_eq!(
        fea_envelope_result_type("envelope_max_principal"),
        Some(Type::Field {
            domain: Box::new(point3_length.clone()),
            codomain: Box::new(Type::Scalar {
                dimension: DimensionVector::PRESSURE
            }),
        }),
        "envelope_max_principal must type as Field<Point3<Length>, Scalar<PRESSURE>>"
    );

    // envelope_displacement_magnitude → Field<Point3<Length>, Scalar<LENGTH>>
    assert_eq!(
        fea_envelope_result_type("envelope_displacement_magnitude"),
        Some(Type::Field {
            domain: Box::new(point3_length),
            codomain: Box::new(Type::Scalar {
                dimension: DimensionVector::LENGTH
            }),
        }),
        "envelope_displacement_magnitude must type as Field<Point3<Length>, Scalar<LENGTH>>"
    );

    // Unknown names → None (fall through to first-arg fallback)
    assert_eq!(
        fea_envelope_result_type("envelope_unknown"),
        None,
        "unknown envelope name must return None"
    );
    assert_eq!(
        fea_envelope_result_type(""),
        None,
        "empty name must return None"
    );
}

// -----------------------------------------------------------------------
// Task 4219 — std.fields α: field-op compiler signatures
// -----------------------------------------------------------------------

/// `is_field_op` must return `true` for every name in `FIELD_OP_NAMES`
/// and `false` for unrelated / empty names.
///
/// RED until `FIELD_OP_NAMES` / `is_field_op` are defined in `builtin_families.rs`.
#[test]
fn is_field_op_recognises_all_field_op_names() {
    for name in &[
        "fn_field",
        "from_samples",
        "restrict",
        "compose",
        "sample",
        "gradient",
        "divergence",
        "curl",
        "laplacian",
    ] {
        assert!(
            is_field_op(name),
            "is_field_op({name:?}) must be true (std.fields α PRD §5.1)"
        );
    }
    // Unrelated names must not be recognised.
    assert!(
        !is_field_op("box"),
        "must reject geometry constructor 'box'"
    );
    assert!(
        !is_field_op("volume"),
        "must reject geometry query 'volume'"
    );
    assert!(!is_field_op("vec"), "must reject math-linalg 'vec'");
    assert!(!is_field_op(""), "must reject empty name");
    assert!(!is_field_op("SAMPLE"), "must be case-sensitive");
}

/// Per PRD §5.1: `field_op_result_type` must resolve each field-op name
/// to the expected return type when given well-shaped arguments.
///
/// Mirrors `geometry_query_result_type_for_all_phase1_names_matches_table`.
/// Model: geometry query table test.
///
/// RED until `field_op_result_type` is implemented in builtin_families.rs.
#[test]
fn field_op_result_type_matches_prd_5_1_table() {
    use reify_core::{DimensionVector, Type};

    // fn_field(Function{params:[Real], return_type:Real}) → Field<Real,Real>
    assert_eq!(
        field_op_result_type(
            "fn_field",
            &[Type::Function {
                params: vec![Type::dimensionless_scalar()],
                return_type: Box::new(Type::dimensionless_scalar()),
            }]
        ),
        Some(Type::Field {
            domain: Box::new(Type::dimensionless_scalar()),
            codomain: Box::new(Type::dimensionless_scalar()),
        }),
        "fn_field(Function{{[Real]->Real}}) must produce Field<Real,Real> (PRD §5.1)"
    );

    // from_samples(List<Point3<Length>>, List<Scalar<Temperature>>, method)
    //   → Field<Point3<Length>, Scalar<Temperature>>
    let p3l = Type::point3(Type::length());
    let s_temp = Type::Scalar {
        dimension: DimensionVector::TEMPERATURE,
    };
    assert_eq!(
        field_op_result_type(
            "from_samples",
            &[
                Type::List(Box::new(p3l.clone())),
                Type::List(Box::new(s_temp.clone())),
                Type::dimensionless_scalar(), // method arg — ignored for typing
            ]
        ),
        Some(Type::Field {
            domain: Box::new(p3l.clone()),
            codomain: Box::new(s_temp.clone()),
        }),
        "from_samples(List<D>,List<C>,_) must produce Field<D,C> (PRD §5.1)"
    );

    // restrict(Field<Real,Real>, _) → Field<Real,Real>  (domain/codomain unchanged)
    let field_rr = Type::Field {
        domain: Box::new(Type::dimensionless_scalar()),
        codomain: Box::new(Type::dimensionless_scalar()),
    };
    assert_eq!(
        field_op_result_type("restrict", &[field_rr.clone(), Type::Geometry]),
        Some(field_rr),
        "restrict(Field<D,C>, _) must return the field type unchanged (PRD §5.1)"
    );

    // compose(Field<B=Real, C=Scalar<Temp>>, Field<A=Point3<Length>, B=Real>)
    //   → Field<A=Point3<Length>, C=Scalar<Temp>>
    let field_b_c = Type::Field {
        domain: Box::new(Type::dimensionless_scalar()), // B
        codomain: Box::new(s_temp.clone()),             // C
    };
    let field_a_b = Type::Field {
        domain: Box::new(p3l.clone()),                    // A
        codomain: Box::new(Type::dimensionless_scalar()), // B
    };
    assert_eq!(
        field_op_result_type("compose", &[field_b_c, field_a_b]),
        Some(Type::Field {
            domain: Box::new(p3l.clone()),      // A
            codomain: Box::new(s_temp.clone()), // C
        }),
        "compose(Field<B,C>, Field<A,B>) must produce Field<A,C> (PRD §5.1)"
    );

    // sample(Field<Real,Real>, Real) → Real   (THE §5.1 FIX: codomain, not Field)
    assert_eq!(
        field_op_result_type(
            "sample",
            &[
                Type::Field {
                    domain: Box::new(Type::dimensionless_scalar()),
                    codomain: Box::new(Type::dimensionless_scalar()),
                },
                Type::dimensionless_scalar(),
            ]
        ),
        Some(Type::dimensionless_scalar()),
        "sample(Field<Real,Real>, Real) must produce Real (codomain), not Field (PRD §5.1 FIX)"
    );

    // sample(Field<Point3<Length>, Scalar<Temperature>>, Point3<Length>)
    //   → Scalar<Temperature>
    assert_eq!(
        field_op_result_type(
            "sample",
            &[
                Type::Field {
                    domain: Box::new(p3l.clone()),
                    codomain: Box::new(s_temp.clone()),
                },
                p3l.clone(),
            ]
        ),
        Some(s_temp.clone()),
        "sample(Field<P3<L>,Sc<T>>, P3<L>) must produce Sc<T> (codomain) (PRD §5.1)"
    );

    // --- divergence/curl/laplacian: dimensional case pins cd/dd^exp quotient ---

    // divergence(Field<Point3<Length>, Vector3<Scalar<Temperature>>)
    //   → Field<Point3<Length>, Scalar<Temperature/Length>>
    // (dimensional quotient cd/dd^1 is asserted — not just dimensionless)
    let v3_temp = Type::vec3(s_temp.clone());
    let div_result_scalar = Type::Scalar {
        dimension: DimensionVector::TEMPERATURE.div(&DimensionVector::LENGTH),
    };
    assert_eq!(
        field_op_result_type(
            "divergence",
            &[Type::Field {
                domain: Box::new(p3l.clone()),
                codomain: Box::new(v3_temp.clone()),
            }]
        ),
        Some(Type::Field {
            domain: Box::new(p3l.clone()),
            codomain: Box::new(div_result_scalar),
        }),
        "divergence(Field<P3<L>,V3<Temp>>) must produce Field<P3<L>,Sc<Temp/L>> (PRD §5.1)"
    );

    // curl(Field<Point3<Length>, Vector3<Scalar<Temperature>>)
    //   → Field<Point3<Length>, Vector3<Scalar<Temperature/Length>>>
    // (dimensional quotient cd/dd^1 per component; n==3 constraint exercised)
    let curl_component_scalar = Type::Scalar {
        dimension: DimensionVector::TEMPERATURE.div(&DimensionVector::LENGTH),
    };
    assert_eq!(
        field_op_result_type(
            "curl",
            &[Type::Field {
                domain: Box::new(p3l.clone()),
                codomain: Box::new(v3_temp.clone()),
            }]
        ),
        Some(Type::Field {
            domain: Box::new(p3l.clone()),
            codomain: Box::new(Type::vec3(curl_component_scalar)),
        }),
        "curl(Field<P3<L>,V3<Temp>>) must produce Field<P3<L>,V3<Temp/L>> (PRD §5.1)"
    );

    // laplacian(Field<Point3<Length>, Scalar<Temperature>>)
    //   → Field<Point3<Length>, Scalar<Temperature/Length²>>
    // (domain_exponent=2 is asserted; laplacian-specific path)
    let lap_result_scalar = Type::Scalar {
        dimension: DimensionVector::TEMPERATURE.div(&DimensionVector::LENGTH.pow(2)),
    };
    assert_eq!(
        field_op_result_type(
            "laplacian",
            &[Type::Field {
                domain: Box::new(p3l.clone()),
                codomain: Box::new(s_temp.clone()),
            }]
        ),
        Some(Type::Field {
            domain: Box::new(p3l.clone()),
            codomain: Box::new(lap_result_scalar),
        }),
        "laplacian(Field<P3<L>,Sc<Temp>>) must produce Field<P3<L>,Sc<Temp/L²>> (PRD §5.1)"
    );
}

/// Gradient codomain promotion + dimension quotient — §5.1 invariant.
///
/// 1D case: gradient(Field<Real,Real>) → Field<Real,Real>
///   (dimensionless/dimensionless fallback → Real codomain; n=1 keeps scalar)
///
/// nD case: gradient(Field<Point3<Length>, Scalar<Temperature>>)
///   → Field<Point3<Length>, Vector{n:3, quantity: Scalar<Temperature/Length>}>
///   (mirrors calculus.rs compute_gradient nD branch)
///
/// RED until `field_op_result_type` is implemented in builtin_families.rs.
#[test]
fn field_op_result_type_gradient_is_codomain_correct() {
    use reify_core::{DimensionVector, Type};

    // 1D case: gradient(Field<Real,Real>) → Field<Real,Real>
    assert_eq!(
        field_op_result_type(
            "gradient",
            &[Type::Field {
                domain: Box::new(Type::dimensionless_scalar()),
                codomain: Box::new(Type::dimensionless_scalar()),
            }]
        ),
        Some(Type::Field {
            domain: Box::new(Type::dimensionless_scalar()),
            codomain: Box::new(Type::dimensionless_scalar()),
        }),
        "gradient(Field<Real,Real>) must produce Field<Real,Real> (1D dimensionless case)"
    );

    // nD case: gradient(Field<Point3<Length>, Scalar<Temperature>>)
    //   → Field<Point3<Length>, Vector{n:3, Scalar<Temperature/Length>}>
    let p3l = Type::point3(Type::length());
    let gradient_qty = Type::Scalar {
        dimension: DimensionVector::TEMPERATURE.div(&DimensionVector::LENGTH),
    };
    let expected = Type::Field {
        domain: Box::new(p3l.clone()),
        codomain: Box::new(Type::Vector {
            n: 3,
            quantity: Box::new(gradient_qty),
        }),
    };
    assert_eq!(
        field_op_result_type(
            "gradient",
            &[Type::Field {
                domain: Box::new(p3l),
                codomain: Box::new(Type::Scalar {
                    dimension: DimensionVector::TEMPERATURE,
                }),
            }]
        ),
        Some(expected),
        "gradient(Field<Point3<Length>,Scalar<Temp>>) must produce \
         Field<Point3<Length>,Vector3<Temp/Length>> (PRD §5.1 gradient codomain)"
    );
}

/// Maintenance invariant — iterates `FIELD_OP_NAMES` *directly* (not a
/// hand-maintained fixture) and asserts every entry returns `Some` from
/// `field_op_result_type` when given well-shaped arguments.
///
/// Without this test, a name added to `FIELD_OP_NAMES` without a parallel
/// arm in `field_op_result_type` would silently return `None` and fall
/// through to the first-arg fallback — exactly the mistyping the family
/// was created to fix.  The `_ => None` wildcard makes the failure
/// invisible to table-driven tests that iterate a hand-maintained fixture
/// rather than the slice itself.
///
/// Mirrors `geometry_query_names_each_have_a_result_type` (builtin_families.rs).
#[test]
fn field_op_names_each_have_a_result_type() {
    use reify_core::Type;

    // Well-shaped args for each name.  One canonical set is enough;
    // exhaustive shape coverage is the job of the table test.
    let field_rr = Type::Field {
        domain: Box::new(Type::dimensionless_scalar()),
        codomain: Box::new(Type::dimensionless_scalar()),
    };
    // divergence / curl require Point{n,scalar} domain + Vector{n,scalar} codomain
    let p3_real = Type::point3(Type::dimensionless_scalar());
    let v3_real = Type::vec3(Type::dimensionless_scalar());
    let field_p3_v3 = Type::Field {
        domain: Box::new(p3_real),
        codomain: Box::new(v3_real),
    };

    for name in FIELD_OP_NAMES {
        let args: Vec<Type> = match *name {
            "fn_field" => vec![Type::Function {
                params: vec![Type::dimensionless_scalar()],
                return_type: Box::new(Type::dimensionless_scalar()),
            }],
            "from_samples" => vec![
                Type::List(Box::new(Type::dimensionless_scalar())),
                Type::List(Box::new(Type::dimensionless_scalar())),
                Type::dimensionless_scalar(),
            ],
            "compose" => vec![field_rr.clone(), field_rr.clone()],
            "divergence" | "curl" => vec![field_p3_v3.clone()],
            // restrict / sample / gradient / laplacian all accept Field<Real,Real>
            _ => vec![field_rr.clone()],
        };
        assert!(
            field_op_result_type(name, &args).is_some(),
            "FIELD_OP_NAMES entry {name:?} has no matching arm in \
             field_op_result_type — adding a name to the slice \
             REQUIRES a parallel arm in field_op_result_type"
        );
    }
}

/// When arg[0] is not a Field (for sample/gradient/restrict/compose) or not
/// a Function (for fn_field), `field_op_result_type` must return `None` so
/// the `expr.rs` caller falls through to its first-arg fallback unchanged —
/// zero regression guarantee for mis-shaped call sites.
///
/// RED until `field_op_result_type` is implemented in builtin_families.rs.
#[test]
fn field_op_result_type_returns_none_for_mismatched_arg_shapes() {
    use reify_core::Type;

    // sample: arg[0] must be Field
    assert_eq!(
        field_op_result_type(
            "sample",
            &[Type::dimensionless_scalar(), Type::dimensionless_scalar()]
        ),
        None,
        "sample with non-Field arg[0] must return None (falls through to first-arg fallback)"
    );

    // gradient: arg[0] must be Field
    assert_eq!(
        field_op_result_type("gradient", &[Type::dimensionless_scalar()]),
        None,
        "gradient with non-Field arg[0] must return None"
    );

    // restrict: arg[0] must be Field
    assert_eq!(
        field_op_result_type(
            "restrict",
            &[Type::dimensionless_scalar(), Type::dimensionless_scalar()]
        ),
        None,
        "restrict with non-Field arg[0] must return None"
    );

    // compose: arg[0] must be Field
    assert_eq!(
        field_op_result_type(
            "compose",
            &[Type::dimensionless_scalar(), Type::dimensionless_scalar()]
        ),
        None,
        "compose with non-Field args must return None"
    );

    // compose: middle type B must match — arg[0].domain must equal arg[1].codomain
    //
    // compose(Field<B=Real, C=Scalar<Temp>>, Field<A=Point3<Length>, B_actual=Bool>)
    //   middle mismatch: arg[0].domain (Real) != arg[1].codomain (Bool)
    //   → must return None (4219-S2 note: a mis-composed call must not be silently typed)
    //
    // RED on current main: the compose arm ignores middle B entirely and returns
    // Some(Field<Point3<Length>, Scalar<Temperature>>).
    // GREEN after step-4 tightens the arm to require b0 == b1.
    {
        use reify_core::DimensionVector;
        let s_temp = Type::Scalar {
            dimension: DimensionVector::TEMPERATURE,
        };
        let p3l = Type::point3(Type::length());
        // arg[0]: Field<B=Real, C=Scalar<Temp>> — codomain Temp, domain Real
        let arg0 = Type::Field {
            domain: Box::new(Type::dimensionless_scalar()), // B (Real)
            codomain: Box::new(s_temp),                     // C (Scalar<Temp>)
        };
        // arg[1]: Field<A=Point3<Length>, B_actual=Bool> — codomain Bool ≠ Real
        let arg1 = Type::Field {
            domain: Box::new(p3l),          // A (Point3<Length>)
            codomain: Box::new(Type::Bool), // B_actual (Bool ≠ Real → mismatch)
        };
        assert_eq!(
            field_op_result_type("compose", &[arg0, arg1]),
            None,
            "compose with mismatched middle type B (arg[0].domain=Real vs arg[1].codomain=Bool) \
             must return None — 4219-S2: a mis-composed call must not be silently typed"
        );
    }

    // fn_field: arg[0] must be Function
    assert_eq!(
        field_op_result_type("fn_field", &[Type::dimensionless_scalar()]),
        None,
        "fn_field with non-Function arg[0] must return None"
    );

    // curl: n must be exactly 3; a 2-component domain/codomain must return None
    let p2_real = Type::Point {
        n: 2,
        quantity: Box::new(Type::dimensionless_scalar()),
    };
    let v2_real = Type::Vector {
        n: 2,
        quantity: Box::new(Type::dimensionless_scalar()),
    };
    assert_eq!(
        field_op_result_type(
            "curl",
            &[Type::Field {
                domain: Box::new(p2_real),
                codomain: Box::new(v2_real),
            }]
        ),
        None,
        "curl with n=2 (not 3) must return None — n==3 constraint"
    );

    // divergence: codomain must be a Vector; scalar codomain must return None
    let p3_real = Type::point3(Type::dimensionless_scalar());
    let s_real = Type::Scalar {
        dimension: reify_core::DimensionVector::LENGTH,
    };
    assert_eq!(
        field_op_result_type(
            "divergence",
            &[Type::Field {
                domain: Box::new(p3_real),
                codomain: Box::new(s_real),
            }]
        ),
        None,
        "divergence with scalar codomain (not Vector) must return None"
    );

    // Empty arg list for any field op must return None (out-of-bounds guard)
    assert_eq!(
        field_op_result_type("sample", &[]),
        None,
        "sample with empty args must return None"
    );
    assert_eq!(
        field_op_result_type("fn_field", &[]),
        None,
        "fn_field with empty args must return None"
    );
}

// -----------------------------------------------------------------------
// Task 4479 — ζ / C4: `max_deviation` compiler registration
// -----------------------------------------------------------------------

/// `is_geometry_query("max_deviation")` must return true once the ζ
/// registration lands in step-6. Fails until then.
///
/// RED until step-6 adds "max_deviation" to GEOMETRY_QUERY_NAMES.
#[test]
fn is_geometry_query_recognises_max_deviation() {
    assert!(
        is_geometry_query("max_deviation"),
        "is_geometry_query(\"max_deviation\") must be true after ζ step-6 registration"
    );
}

/// `geometry_query_result_type("max_deviation")` must return
/// `Some(Type::Scalar { dimension: DimensionVector::LENGTH })` — mirroring
/// the `distance` arm (2-arg Length-returning query, ζ / C4).
///
/// RED until step-6 adds the arm.
#[test]
fn geometry_query_result_type_for_max_deviation_is_scalar_length() {
    use reify_core::{DimensionVector, Type};
    let expected = Type::Scalar {
        dimension: DimensionVector::LENGTH,
    };
    assert_eq!(
        geometry_query_result_type("max_deviation"),
        Some(expected),
        "geometry_query_result_type(\"max_deviation\") must return \
         Some(Scalar<LENGTH>), mirroring the `distance` arm (ζ / C4)"
    );
}

// -----------------------------------------------------------------------
// Task 4830 — P3α: `feature(geometry)` accessor registration
// -----------------------------------------------------------------------

/// `feature(geometry) : Feature` (PRD D1) registers in the
/// geometry-query-helper family (OQ#1 resolution) — NOT
/// `GEOMETRY_TOPOLOGY_SELECTOR_NAMES` — because it returns a VALUE
/// (`Type::Feature`), not a `Selector`. Pins both the membership
/// predicate and the compile-time result type in one test (mirrors the
/// ζ / C4 `max_deviation` precedent immediately above, task 4479).
///
/// RED until step-02 adds `"feature"` to `GEOMETRY_QUERY_NAMES` and the
/// parallel `"feature" => Type::Feature` arm to `geometry_query_result_type`.
#[test]
fn feature_registers_as_geometry_query_with_feature_result_type() {
    use reify_core::Type;
    assert!(
        is_geometry_query("feature"),
        "is_geometry_query(\"feature\") must be true (task 4830, PRD D1 OQ#1)"
    );
    assert_eq!(
        geometry_query_result_type("feature"),
        Some(Type::Feature),
        "geometry_query_result_type(\"feature\") must return Some(Type::Feature) \
         (task 4830, PRD D1)"
    );
}

/// `created_by_feature(solid, f)` / `split_by_feature(solid, f)` (task 4831,
/// P3β / PRD §β D2) register in `GEOMETRY_TOPOLOGY_SELECTOR_NAMES` — NOT
/// `GEOMETRY_QUERY_NAMES` (unlike `feature`, immediately above) — because
/// they return a `Selector(Face)` region reference, mirroring `mid_surface`.
/// Pins both the membership predicate and the compile-time result type.
///
/// RED until step-10 adds both names to `GEOMETRY_TOPOLOGY_SELECTOR_NAMES`
/// and the parallel arms to `topology_selector_result_type`.
#[test]
fn created_by_feature_and_split_by_feature_register_as_topology_selectors_with_face_result_type()
 {
    use reify_core::Type;
    for name in ["created_by_feature", "split_by_feature"] {
        assert!(
            is_geometry_topology_selector(name),
            "is_geometry_topology_selector({name:?}) must be true (task 4831, PRD §β)"
        );
        assert_eq!(
            topology_selector_result_type(name),
            Some(Type::Selector(reify_core::ty::SelectorKind::Face)),
            "topology_selector_result_type({name:?}) must return Some(Selector(Face)) (D2)"
        );
    }
}

#[test]
fn edge_class_sugar_registers_as_topology_selectors_with_edge_result_type() {
    use reify_core::Type;
    for name in [
        "top_edges",
        "bottom_edges",
        "vertical_edges",
        "concave_edges",
        "convex_edges",
    ] {
        assert!(is_geometry_topology_selector(name), "{name} (task 5202)");
        assert_eq!(
            topology_selector_result_type(name),
            Some(Type::Selector(reify_core::ty::SelectorKind::Edge)),
            "{name} (task 5202)"
        );
    }
}

// -----------------------------------------------------------------------
// Task #6001 α — registry-derived family disjointness
// -----------------------------------------------------------------------

// -----------------------------------------------------------------------
// Task #6082 — exhaustive Euler-decomposer-family disjointness
// -----------------------------------------------------------------------


// ── Datum-neighbour audit (task 5344) ────────────────────────────────────
//
// The six axis-aligned construction datums `plane_xy`/`plane_xz`/`plane_yz`
// and `axis_x`/`axis_y`/`axis_z` share the orientation family's defect —
// they fall through `expr.rs`'s `NoUserFunctions` ladder to the first-arg
// fallback — but they belong to the DATUM vocabulary, so they are claimed by
// `datum_constructor_result_type` (whose own doc comment already name-checks
// them as "sibling datum constructors") rather than added to
// `ORIENTATION_TYPED_FN_NAMES`. One datum vocabulary, one resolver.
//
// ARITY IS ONE, NOT ZERO. `reify_stdlib::geometry::make_plane` and
// `make_axis` both hard-check `args.len() != 1`, so these six mistype
// SILENTLY through the first-arg fallback and never trip the zero-arg
// "cannot infer return type" warning that made the orientation family
// visible: `plane_xy(10mm)` adopted `Scalar<Length>` from its offset
// argument, and `axis_x(origin)` adopted the origin's own type. (Measured
// end-to-end, `axis_x(point3(0mm,0mm,0mm))` typed `Scalar<Length>` rather
// than `Point3<Length>`, because the fallback CHAINS: `point3` is itself
// unclaimed and adopts `0mm`'s type first.)
//
// The evaluator's `make_plane`/`make_axis` is the source of truth for this
// audit.

/// Build a typed placeholder argument for the arg-aware datum resolver.
/// Only `result_type` is read, so a `Value::Undef` literal suffices —
/// mirrors the `arg` fixture in `relation_signatures`' test module.
fn datum_arg(ty: reify_core::Type) -> reify_ir::CompiledExpr {
    reify_ir::CompiledExpr::literal(reify_ir::Value::Undef, ty)
}

/// A `Length` scalar — the offset argument `plane_xy(10mm)` passes, and the
/// exact type the first-arg fallback wrongly adopted as the call's own.
fn length_arg() -> reify_ir::CompiledExpr {
    datum_arg(reify_core::Type::Scalar {
        dimension: reify_core::DimensionVector::LENGTH,
    })
}

/// A `Point3<Length>` — the origin argument `axis_x(point3(..))` passes, and
/// the exact type the first-arg fallback wrongly adopted as the call's own.
fn point3_length_arg() -> reify_ir::CompiledExpr {
    datum_arg(reify_core::Type::point3(reify_core::Type::Scalar {
        dimension: reify_core::DimensionVector::LENGTH,
    }))
}

/// `plane_xy` / `plane_xz` / `plane_yz` each take ONE offset argument and
/// return a `Type::Plane` — not the `Scalar<Length>` of that offset.
#[test]
fn axis_aligned_plane_constructors_resolve_to_plane() {
    for name in ["plane_xy", "plane_xz", "plane_yz"] {
        assert_eq!(
            datum_constructor_result_type(name, &[length_arg()]),
            Some(reify_core::Type::Plane),
            "{name}(offset) must resolve to Type::Plane, not the offset's \
             Scalar<Length> (the old first-arg fallback)"
        );
    }
}

/// `axis_x` / `axis_y` / `axis_z` each take ONE `Point3` origin and return a
/// `Type::Axis` — not the `Point3<Length>` of that origin.
#[test]
fn axis_aligned_axis_constructors_resolve_to_axis() {
    for name in ["axis_x", "axis_y", "axis_z"] {
        assert_eq!(
            datum_constructor_result_type(name, &[point3_length_arg()]),
            Some(reify_core::Type::Axis),
            "{name}(origin) must resolve to Type::Axis, not the origin's \
             Point3<Length> (the old first-arg fallback)"
        );
    }
}

/// Regression lock: extending the resolver with the six axis-aligned
/// neighbours must not perturb the vocabulary it already claimed (η/4387),
/// and in particular must leave `offset`'s arity-2 gate exactly as-is — the
/// arity-3 form is γ's relation and must keep returning `None` here.
#[test]
fn datum_constructor_vocabulary_survives_the_neighbour_extension() {
    for name in ["midplane", "plane_through"] {
        assert_eq!(
            datum_constructor_result_type(name, &[]),
            Some(reify_core::Type::Plane),
            "{name} must still resolve to Type::Plane"
        );
    }
    assert_eq!(
        datum_constructor_result_type("axis_through", &[]),
        Some(reify_core::Type::Axis),
        "axis_through must still resolve to Type::Axis"
    );
    assert_eq!(
        datum_constructor_result_type("frame_at", &[]),
        Some(reify_core::Type::Frame(3)),
        "frame_at must still resolve to Type::Frame(3)"
    );
    // `offset` arity gate, both sides — the construction-datum form is
    // arity 2; arity 3 is γ's `offset(Plane, Plane, Length) -> Relation`,
    // claimed by the earlier relation arm and NOT by this resolver.
    assert_eq!(
        datum_constructor_result_type("offset", &[length_arg(), length_arg()]),
        Some(reify_core::Type::Plane),
        "arity-2 offset must still resolve to Type::Plane"
    );
    assert_eq!(
        datum_constructor_result_type("offset", &[length_arg(), length_arg(), length_arg()]),
        None,
        "arity-3 offset must still fall through to γ's relation arm"
    );
}

// ── BoundingBox constructor/accessors (task 6081) ────────────────────────
//
// `bbox` / `bbox_size` / `bbox_center` appeared NOWHERE in reify-compiler
// before this task: they fell through the whole `expr.rs` `NoUserFunctions`
// ladder to the SILENT first-arg fallback, so `bbox(point3(0m,..), ..)`
// typed as `Point3<Length>` — its argument's type, not `BoundingBox` — and
// both accessors mirrored their `BoundingBox` argument identically. They
// are claimed here because they are the same shape as their neighbours
// above: pure kernel-free value-algebra constructors living in the very
// same `reify_stdlib::geometry::eval_geometry` match statement.
//
// The quantity slot is fixed at LENGTH by the task-6081 ruling: a bounding
// box is spatial by construction. That monomorphism is what makes these
// rows sound — the eval side emits Length components unconditionally.

#[test]
fn datum_constructor_result_type_bbox_is_bounding_box() {
    assert_eq!(
        datum_constructor_result_type("bbox", &[]),
        Some(reify_core::Type::bounding_box())
    );
}

#[test]
fn datum_constructor_result_type_bbox_size_is_vec3_length() {
    assert_eq!(
        datum_constructor_result_type("bbox_size", &[]),
        Some(reify_core::Type::vec3(reify_core::Type::length()))
    );
}

#[test]
fn datum_constructor_result_type_bbox_center_is_point3_length() {
    assert_eq!(
        datum_constructor_result_type("bbox_center", &[]),
        Some(reify_core::Type::point3(reify_core::Type::length()))
    );
}

/// Regression lock, mirroring
/// `datum_constructor_vocabulary_survives_the_neighbour_extension`:
/// extending the resolver with the three BoundingBox names must not
/// perturb the vocabulary it already claimed, and in particular must leave
/// `offset`'s arity-2 gate exactly as-is.
#[test]
fn datum_constructor_vocabulary_survives_the_bbox_extension() {
    for name in ["midplane", "plane_through", "plane_xy"] {
        assert_eq!(
            datum_constructor_result_type(name, &[]),
            Some(reify_core::Type::Plane),
            "{name} must still resolve to Type::Plane"
        );
    }
    for name in ["axis_through", "axis_x"] {
        assert_eq!(
            datum_constructor_result_type(name, &[]),
            Some(reify_core::Type::Axis),
            "{name} must still resolve to Type::Axis"
        );
    }
    assert_eq!(
        datum_constructor_result_type("frame_at", &[]),
        Some(reify_core::Type::Frame(3)),
        "frame_at must still resolve to Type::Frame(3)"
    );
    assert_eq!(
        datum_constructor_result_type("offset", &[length_arg(), length_arg()]),
        Some(reify_core::Type::Plane),
        "arity-2 offset must still resolve to Type::Plane"
    );
    assert_eq!(
        datum_constructor_result_type("offset", &[length_arg(), length_arg(), length_arg()]),
        None,
        "arity-3 offset must still fall through to γ's relation arm"
    );
}

/// `project` is deliberately claimed by NEITHER new arm: it mirrors its
/// first argument by design (`reify_stdlib::geometry::eval_geometry` →
/// `project`), so the first-arg fallback is already CORRECT for it and an
/// arm here would be a regression rather than a fix.
#[test]
fn project_is_claimed_by_neither_the_datum_nor_the_orientation_family() {
    assert_eq!(
        datum_constructor_result_type("project", &[point3_length_arg()]),
        None,
        "project must fall through to the first-arg fallback, which \
         deliberately mirrors arg 0"
    );
    assert!(
        !ORIENTATION_TYPED_FN_NAMES.contains(&"project"),
        "project must not be claimed by the orientation family either"
    );
}

/// `MATH_CONSTRUCTION_NAMES` is disjoint from the datum RESOLVER, which
/// cannot be covered by the slice sweep. Probed at arities 1..=3 so
/// `offset`'s arity-2 gate and the three-argument `point3`/`vec3` shapes
/// are all covered.
#[test]
fn math_construction_names_are_not_claimed_by_the_datum_resolver() {
    for name in crate::math_signatures::MATH_CONSTRUCTION_NAMES {
        for arity in 1..=3 {
            let probe_args = vec![
                reify_ir::CompiledExpr::literal(
                    reify_ir::Value::Undef,
                    reify_core::Type::dimensionless_scalar(),
                );
                arity
            ];
            assert!(
                datum_constructor_result_type(name, &probe_args).is_none(),
                "MATH_CONSTRUCTION_NAMES entry {name:?} is also claimed by \
                 datum_constructor_result_type at arity {arity}"
            );
        }
    }
}

/// Premise guard for the slice sweep: every arity-blind datum name is
/// really claimed by the datum resolver (`offset` is arity-gated).
#[test]
fn datum_constructor_slice_is_claimed_by_the_datum_resolver() {
    for name in DATUM_CONSTRUCTOR_NAMES.iter().filter(|n| **n != "offset") {
        assert!(
            datum_constructor_result_type(name, &[]).is_some(),
            "slice drift: {name:?} is no longer claimed by datum_constructor_result_type"
        );
    }
}

/// `frame_at` is the one name where the datum RESOLVER and the orientation
/// family could plausibly collide; the resolver already types it
/// `Type::Frame(3)`, so claiming it in the orientation slice too would
/// double-classify it.
#[test]
fn frame_at_is_claimed_by_the_datum_family_not_the_orientation_family() {
    assert!(!ORIENTATION_TYPED_FN_NAMES.contains(&"frame_at"));
    assert_eq!(
        datum_constructor_result_type("frame_at", &[]),
        Some(reify_core::Type::Frame(3)),
    );
}

/// `dir` is a datum-family name typed `Direction` at every arity: arity
/// and argument kinds are judged at eval by reify-stdlib's classifier.
#[test]
fn dir_is_claimed_by_the_datum_resolver_as_direction() {
    assert!(DATUM_CONSTRUCTOR_NAMES.contains(&"dir"));
    for arity in [0, 1, 3] {
        let probe_args = vec![
            reify_ir::CompiledExpr::literal(
                reify_ir::Value::Undef,
                reify_core::Type::dimensionless_scalar(),
            );
            arity
        ];
        assert_eq!(
            datum_constructor_result_type("dir", &probe_args),
            Some(reify_core::Type::Direction),
            "dir at arity {arity} must type as Direction"
        );
    }
}
