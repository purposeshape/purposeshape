//! The compiler's builtin-name catalogue: the name families that the typing
//! ladder in `expr.rs` dispatches on, with their `is_*` predicates and
//! result-type functions. A name in two families would be silently shadowed by
//! the earlier ladder arm, so each family is a row of
//! `unresolved_function::BUILTIN_NAME_FAMILIES`, held pairwise disjoint (bar
//! its declared `INTENTIONAL_OVERLAPS`) by
//! `unresolved_function::tests::builtin_name_families_are_pairwise_disjoint`.

use reify_core::field_calculus::{DifferentialOp, differential_codomain};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, DimensionVector, SourceSpan, Type};
use reify_ir::CompiledExpr;

/// The complete set of stdlib geometry constructor names recognised by the
/// compiler. This is the **source of truth** for both [`is_geometry_function`]
/// (derived via `.contains(&name)`) and the dispatch coverage test in
/// `crates/reify-compiler/tests/harness_geometry_solver/geometry_traits_inference_tests.rs`.
///
/// # Maintenance contract
///
/// When adding a new geometry function name here, you **must** also add an
/// explicit arm for it in `infer_traits_for_function_call` (or its `try_*`
/// companion) in `crates/reify-compiler/src/geometry_traits_inference.rs`.
/// The test `every_geometry_function_name_has_explicit_dispatch_arm` will
/// fail loudly if a name is added here without a matching dispatch arm —
/// turning the previously-silent `_ => InferredTraits::all()` fallback into
/// a compile-time-traceable assertion failure.
///
/// Order matches the original `matches!` in the pre-refactor `is_geometry_function`
/// for diff readability. Case-sensitive: Reify function names are snake_case.
pub const GEOMETRY_FUNCTION_NAMES: &[&str] = &[
    "box",
    "cylinder",
    "sphere",
    "linear_pattern",
    "linear_pattern_2d",
    "circular_pattern",
    "mirror",
    "arbitrary_pattern",
    "loft",
    "loft_guided",
    "extrude",
    "revolve",
    "revolve_full",
    "shell",
    "shell_open",
    "thicken",
    "offset_solid",
    "offset_surface",
    "offset_curve",
    "draft",
    "chamfer",
    "chamfer_asymmetric",
    "fillet",
    "fillet_all",
    "union",
    "intersection",
    "difference",
    "union_all",
    "intersection_all",
    "sweep",
    "sweep_guided",
    "extrude_symmetric",
    "extrude_infinite",
    "extrude_infinite_symmetric",
    "translate",
    "rotate",
    "scale",
    "rotate_around",
    "apply_transform",
    "affine_apply",
    "line_segment",
    "arc",
    "helix",
    "interp",
    "bezier",
    "nurbs",
    "tube",
    "torus",
    "pipe",
    "box_centered",
    "cylinder_centered",
    "cone",
    "wedge",
    "rectangle",
    "circle",
    "polygon",
    "ellipse",
    "zone_slab",
    "zone_cylinder",
    "zone_annulus",
    "zone_profile",
    "half_space",
    "nurbs_surface",
    "isosurface",
    "rounded_box",
    "rounded_rect",
];

pub(crate) fn is_geometry_function(name: &str) -> bool {
    GEOMETRY_FUNCTION_NAMES.contains(&name)
}

/// The complete set of stdlib geometry **query-helper** names recognised by
/// the compiler. Sibling to [`GEOMETRY_FUNCTION_NAMES`] — these helpers
/// produce a `Type::Bool` and are dispatched at eval-time by
/// `reify_eval::geometry_ops::try_eval_conformance_query`, which routes to a
/// `GeometryQuery::Is{Watertight,Manifold,Orientable}` against the kernel.
///
/// Kept distinct from `GEOMETRY_FUNCTION_NAMES` because these helpers do not
/// lower to a `CompiledGeometryOp` and must be classified as
/// non-geometry-producing by `is_geometry_let`. Case-sensitive: Reify
/// function names are snake_case.
pub const GEOMETRY_QUERY_HELPER_NAMES: &[&str] = &[
    // Task 2320 / 2318: original watertight / manifold / orientable trio.
    "is_watertight",
    "is_manifold",
    "is_orientable",
    // Task 4171 (θ): closed / connected / bounded conformance predicates.
    "is_closed",
    "is_connected",
    "is_bounded",
];

pub(crate) fn is_geometry_query_helper(name: &str) -> bool {
    GEOMETRY_QUERY_HELPER_NAMES.contains(&name)
}

/// The complete set of stdlib **kinematic-query** helper names recognised by
/// the compiler. Sibling to [`GEOMETRY_QUERY_HELPER_NAMES`] — these helpers
/// consume a Snapshot Map and dispatch at eval-time via
/// `reify_eval::geometry_ops::try_eval_kinematic_query`, which queries the
/// geometry kernel using `GeometryQuery::Distance` per body pair.
///
/// Unlike the conformance-query helpers (which all return `Type::Bool`), the
/// kinematic helpers have three distinct result types — see
/// [`kinematic_query_result_type`]. They share this list only for
/// classification (recognised vs. fallback) — per-name type dispatch lives
/// alongside the call site in `expr.rs`.
///
/// Case-sensitive: Reify function names are snake_case.
pub const GEOMETRY_KINEMATIC_QUERY_NAMES: &[&str] =
    &["interferes", "interferes_with", "min_clearance"];

pub(crate) fn is_geometry_kinematic_query(name: &str) -> bool {
    GEOMETRY_KINEMATIC_QUERY_NAMES.contains(&name)
}

/// Result type per kinematic-query helper. Matches the `Value` shape produced
/// by `reify_eval::geometry_ops::try_eval_kinematic_query`:
///
/// - `interferes(snapshot)`        → `Type::List(Type::Map(...))`
/// - `interferes_with(s, a, b)`    → `Type::Bool`
/// - `min_clearance(s, a, b)`      → `Type::length()`
///
/// Returns `None` for any other name (caller falls through to its default
/// type-inference path).
pub(crate) fn kinematic_query_result_type(name: &str) -> Option<reify_core::Type> {
    use reify_core::Type;
    Some(match name {
        // List of pair Maps `{ "a": Int, "b": Int }`. We deliberately type as
        // List of generic Map (Type::String → Type::Int) rather than a
        // dedicated record type because Reify's surface Type lacks structural
        // record syntax; the per-key contract is documented in the
        // `try_eval_kinematic_query` Some(List(...)) arm.
        "interferes" => Type::List(Box::new(Type::Map(
            Box::new(Type::String),
            Box::new(Type::Int),
        ))),
        "interferes_with" => Type::Bool,
        "min_clearance" => Type::length(),
        _ => return None,
    })
}

/// The complete set of stdlib **topology-selector** helper names recognised by
/// the compiler. Sibling to [`GEOMETRY_KINEMATIC_QUERY_NAMES`] — these helpers
/// produce a per-name typed result and dispatch at eval-time via
/// `reify_eval::geometry_ops::try_eval_topology_selector`.
///
/// Per `docs/prds/topology-selectors.md` §3.9 these are the v0.1 names
/// (3 wired by task 2324 + 11 wired by task 2699):
///
/// ```text
/// // Task 2324 — eval dispatch fully implemented
/// fn closest_point<G: Geometry>(point: Point3<Length>, geometry: G) -> Point3<Length>
/// fn is_on<G: Geometry>(point: Point3<Length>, geometry: G) -> Bool
/// fn angle_between_surfaces(a: Surface, b: Surface) -> Angle
///
/// // Task 2699 — compile-time type wiring only; eval dispatch is task 2691
/// fn edges(solid: Solid) -> List<Geometry>
/// fn faces(solid: Solid) -> List<Geometry>
/// fn edges_by_length(solid: Solid, range: Range<Length>) -> List<Geometry>
/// fn faces_by_area(solid: Solid, range: Range<Area>) -> List<Geometry>
/// fn faces_by_normal(solid: Solid, dir: Direction, tol: Angle) -> List<Geometry>
/// fn edges_parallel_to(solid: Solid, axis: Direction, tol: Angle) -> List<Geometry>
/// fn edges_at_height(solid: Solid, h: Length, tol: Length) -> List<Geometry>
/// fn adjacent_faces(solid: Solid, face: Geometry) -> List<Geometry>
/// fn shared_edges(face1: Geometry, face2: Geometry) -> List<Geometry>
/// fn center_of_mass(solid: Solid, density: Density) -> Point3<Length>
/// fn moment_of_inertia(solid: Solid, density: Density) -> Tensor<2, 3, MomentOfInertia>
/// ```
///
/// Like the kinematic-query helpers, these names share this list only for
/// classification — per-name type dispatch lives in
/// [`topology_selector_result_type`] and the eval-side post-process
/// [`reify_eval::engine_build::post_process_topology_selectors`].
///
/// For the 11 task-2699 names, eval-side dispatch in
/// `reify_eval::geometry_ops::try_eval_topology_selector` falls through to
/// the `_ => return None` arm, leaving cells at `Value::Undef`.
/// `value_type_kind_matches` accepts `Value::Undef` for any type
/// (`reify_eval::lib:196`), so the cell typechecks at compile-time and stays
/// `Undef` at runtime until task 2691 wires the dispatch arms.
///
/// Case-sensitive: Reify function names are snake_case.
///
/// ## Compile-time arg-type enforcement (task 4493 ζ)
///
/// The dimensioned-scalar argument slots for members of this family are
/// statically enforced by [`crate::builtin_signatures::check_builtin_arg_types`]:
/// `center_of_mass`/`moment_of_inertia` arg 1 (`density: Density` →
/// `MASS_DENSITY`); `faces_by_normal`/`edges_parallel_to` arg 2 (`tol: Angle`
/// → `ANGLE`); `edges_at_height` args 1 and 2 (`h`/`tol: Length` → `LENGTH`).
/// A [`reify_core::DiagnosticCode::ArgTypeMismatch`] error is emitted for any
/// definite static dimension mismatch at call-site compile time.
///
/// Since task 5652 that table is keyed on `(name, arity)`, not `name` alone;
/// members of THIS family are non-overloaded and so remain arity-agnostic. Rule
/// and rationale: [`crate::builtin_signatures::builtin_arg_slots`].
///
/// Task 5652 also placed the first non-selector geometry keys in that table —
/// `linear_pattern` / `linear_pattern_2d` (CSG producers in
/// [`GEOMETRY_FUNCTION_NAMES`], deliberately NOT members of this slice) carry
/// LENGTH `spacing` slots. Why they must not be added here:
/// `builtin_signatures::tests::NON_SELECTOR_ARG_SLOT_KEYS`.
pub const GEOMETRY_TOPOLOGY_SELECTOR_NAMES: &[&str] = &[
    // Task 2324 — eval dispatch fully implemented
    "closest_point",
    "is_on",
    "angle_between_surfaces",
    // Task 2699 — compile-time type wiring; eval dispatch is task 2691
    "edges",
    "faces",
    "edges_by_length",
    "faces_by_area",
    "faces_by_normal",
    "edges_parallel_to",
    "edges_at_height",
    "adjacent_faces",
    "shared_edges",
    // Task #4759 — v2 relational-walk selectors (mirror adjacent_faces wiring):
    // `siblings_of_face(parent, face) -> List<Geometry>` (all faces of parent except face)
    // `ancestor_faces_of_edge(parent, edge) -> List<Geometry>` (faces owning edge)
    "siblings_of_face",
    "ancestor_faces_of_edge",
    "center_of_mass",
    "moment_of_inertia",
    // Task 4190 — split(solid, plane) -> List<Solid> via BRepAlgoAPI_Splitter.
    // Joins the topology-selector family (not GEOMETRY_FUNCTION_NAMES) because
    // it returns a multi-output List<Geometry>, matching the topology-selector
    // eval path (try_eval_topology_selector / execute_split).
    "split",
    // Task 4119 δ — Named-leaf constructors for the three SelectorKind variants.
    // `face(geometry, name) -> Selector(Face)`, `edge(geometry, name) ->
    // Selector(Edge)`, `solid_body(geometry, name) -> Selector(Body)`.
    // These join the topology-selector family (not GEOMETRY_FUNCTION_NAMES) so
    // they route through the value-typing path (selector_composition_result_type
    // / topology_selector_result_type) and are excluded from CSG geometry-let
    // routing by `is_selector_expr` in geometry.rs.
    // NOTE: `body` is intentionally absent — it is the RBD mechanism constructor
    // in JOINT_TYPED_FN_NAMES (→ StructureRef("Mechanism")).  `solid_body` is
    // the PRD §11.1 alternative name, verified free across all family lists.
    "face",
    "edge",
    "solid_body",
    // Task 4536 — `mid_surface(body) -> Selector(Face)`. Builds a kind-typed
    // `LeafQuery::ByRole(Role::MidSurfaceFace)` leaf whose resolution filters the
    // realized body's TopologyAttributeTable for the shell-extract mid-surface
    // faces. Joins the topology-selector family (mirrors `faces`) so it routes
    // through topology_selector_result_type → ResolveSelector coercion and is
    // excluded from CSG geometry-let routing by `is_selector_expr` in geometry.rs.
    "mid_surface",
    // Task 4368 — 0-D vertex selector ctors.
    // `vertices(geometry) -> Selector(Vertex)` (All-leaf, arity 1) and
    // `vertex(geometry, name) -> Selector(Vertex)` (Named-leaf, arity 2) join the
    // topology-selector family (mirrors `faces`/`face`) so they route through
    // topology_selector_result_type → ResolveSelector coercion and are excluded
    // from CSG geometry-let routing by `is_selector_expr` in geometry.rs.
    "vertices",
    "vertex",
    // Task 3523 — selector_vocabulary_v2 leaf-predicate constructors (4119 value
    // model). Six `f(solid, ...args) -> Selector(kind)` leaf ctors that resolve by
    // extracting the parent's sub-shapes + filtering (mirrors faces_by_normal /
    // edges_parallel_to). Result kind per topology_selector_result_type below:
    // Face for faces_perpendicular_to / faces_by_surface_kind / extremal_by_bbox /
    // extremal_by_centroid; Edge for edges_perpendicular_to / edges_by_curve_kind.
    // Routed away from CSG geometry-let by is_selector_expr (geometry.rs).
    "faces_perpendicular_to",
    "edges_perpendicular_to",
    "faces_by_surface_kind",
    "edges_by_curve_kind",
    "extremal_by_bbox",
    "extremal_by_centroid",
    // Task 4831 (P3β) — feature-provenance region-reference selectors.
    // `created_by_feature(solid, f) -> Selector(Face)` / `split_by_feature(solid, f)
    // -> Selector(Face)` are Face-kind attribute-table provenance selectors,
    // mirroring `mid_surface`'s registration (join the topology-selector family so
    // they route through topology_selector_result_type → ResolveSelector coercion
    // and are excluded from CSG geometry-let routing by `is_selector_expr` in
    // geometry.rs). Unlike `mid_surface` (role-addressed), these are
    // feature-id-addressed: resolution filters the TopologyAttributeTable by
    // FeatureId equality / mod_history membership (PRD §3 D2).
    "created_by_feature",
    "split_by_feature",
    // Task 5202 — edge-class sugar `NAME(solid[, tol]) -> Selector(Edge)`,
    // kernel-free leaf ctors like edges_perpendicular_to.
    "top_edges",
    "bottom_edges",
    "vertical_edges",
    "concave_edges",
    "convex_edges",
];

pub(crate) fn is_geometry_topology_selector(name: &str) -> bool {
    GEOMETRY_TOPOLOGY_SELECTOR_NAMES.contains(&name)
}

/// Result type per topology-selector helper. Sets the cell's `result_type`
/// so the post-processor does not fall back to the first-arg type (which
/// would be `Type::Geometry` — rejected by `is_representable_cell_type`).
///
/// Task 2324 names — `Value` shape matches eval dispatch:
/// - `closest_point(point, geometry)`        → `Type::point3(Type::length())`
/// - `is_on(point, geometry)`                → `Type::Bool`
/// - `angle_between_surfaces(a, b)`          → `Type::angle()`
///
/// Task 2699 names — compile-time type only; eval dispatch is task 2691.
/// Until then, cells hold `Value::Undef`, which `value_type_kind_matches`
/// accepts for any type (`reify_eval::lib:196`):
/// Task 4118 (γ) — the 7 predicate/all selector constructors evaluate to a
/// typed `Value::Selector(kind)`, so their compile-time result type is
/// `Type::Selector(kind)`. The compiler inserts a `ResolveSelector` coercion
/// node to bridge `Selector → List<Geometry>` at the three consumption sites
/// (param-binding, single()/list-helper, IndexAccess-object):
/// - `edges(solid)`                          → `Type::Selector(Edge)`
/// - `faces(solid)`                          → `Type::Selector(Face)`
/// - `edges_by_length(solid, range)`         → `Type::Selector(Edge)`
/// - `faces_by_area(solid, range)`           → `Type::Selector(Face)`
/// - `faces_by_normal(solid, dir, tol)`      → `Type::Selector(Face)`
/// - `edges_parallel_to(solid, dir, tol)`    → `Type::Selector(Edge)`
/// - `edges_at_height(solid, h, tol)`        → `Type::Selector(Edge)`
/// - `adjacent_faces(solid, face)`           → `Type::List(Geometry)` (relational)
/// - `shared_edges(face1, face2)`            → `Type::List(Geometry)` (relational)
/// - `siblings_of_face(parent, face)`        → `Type::List(Geometry)` (relational, task #4759)
/// - `ancestor_faces_of_edge(parent, edge)`  → `Type::List(Geometry)` (relational, task #4759)
/// - `center_of_mass(solid, density)`        → `Type::point3(Type::length())`
/// - `moment_of_inertia(solid, density)`     → `Type::tensor(2, 3, MomentOfInertia)`
///
/// Returns `None` for any other name (caller falls through to its default
/// type-inference path).
pub fn topology_selector_result_type(name: &str) -> Option<reify_core::Type> {
    use reify_core::Type;
    Some(match name {
        // Task 2324 — eval dispatch fully implemented
        "closest_point" => Type::point3(Type::length()),
        "is_on" => Type::Bool,
        "angle_between_surfaces" => Type::angle(),
        // Task 4118 (γ) — the 7 predicate/all selector constructors are typed
        // `Type::Selector(kind)` (Edge / Face per the constructor). The compiler
        // bridges `Selector → List<Geometry>` via a `ResolveSelector` coercion
        // node at the three consumption sites.
        "edges" => Type::Selector(reify_core::ty::SelectorKind::Edge),
        "faces" => Type::Selector(reify_core::ty::SelectorKind::Face),
        "edges_by_length" => Type::Selector(reify_core::ty::SelectorKind::Edge),
        "faces_by_area" => Type::Selector(reify_core::ty::SelectorKind::Face),
        "faces_by_normal" => Type::Selector(reify_core::ty::SelectorKind::Face),
        "edges_parallel_to" => Type::Selector(reify_core::ty::SelectorKind::Edge),
        "edges_at_height" => Type::Selector(reify_core::ty::SelectorKind::Edge),
        // Task 2699 — relational selectors stay List<Geometry>: adjacent_faces /
        // shared_edges have no `LeafQuery` representation (4117's LeafQuery =
        // {Named,All,ByNormal,ByArea,ByLength,ByHeight,ByParallel}), so they are
        // out of scope for the Selector re-type.
        // Task #4759 — two additional v2 relational-walk selectors, same type:
        // siblings_of_face(parent, face) and ancestor_faces_of_edge(parent, edge)
        // both return List<Geometry> (face sub-handles of the parent solid).
        "adjacent_faces" | "shared_edges" | "siblings_of_face" | "ancestor_faces_of_edge" => {
            Type::List(Box::new(Type::Geometry))
        }
        // Task 4190 — split(solid, plane) -> List<Solid>. Same List<Geometry>
        // result type as the edge/face selectors; eval dispatch via
        // TopologySelectorHelper::Split in try_eval_topology_selector.
        "split" => Type::List(Box::new(Type::Geometry)),
        // Task 4119 δ — Named-leaf constructors (PRD §11.1).
        // `face(geometry, name)` / `edge(geometry, name)` / `solid_body(geometry, name)`
        // each return the per-kind Selector type.  `body` is NOT listed here —
        // it remains the RBD mechanism constructor (StructureRef("Mechanism")).
        "face" => Type::Selector(reify_core::ty::SelectorKind::Face),
        "edge" => Type::Selector(reify_core::ty::SelectorKind::Edge),
        "solid_body" => Type::Selector(reify_core::ty::SelectorKind::Body),
        // Task 4536 — `mid_surface(body)` is a Face-kind selector (like `faces`).
        // Resolution returns the shell-extract MidSurfaceFace handles; the compiler
        // bridges Selector → List<Geometry> via a ResolveSelector coercion node.
        "mid_surface" => Type::Selector(reify_core::ty::SelectorKind::Face),
        // Task 4368 — 0-D vertex selector ctors (like `faces`/`face` but Vertex).
        // Both join the topology-selector family and route through
        // topology_selector_result_type → ResolveSelector coercion.
        "vertices" => Type::Selector(reify_core::ty::SelectorKind::Vertex),
        "vertex" => Type::Selector(reify_core::ty::SelectorKind::Vertex),
        // Task 3523 — selector_vocabulary_v2 leaf-predicate constructors. Each
        // mints a typed Value::Selector(kind); the compiler bridges Selector →
        // List<Geometry> via a ResolveSelector coercion at the consumption sites.
        // faces_/edges_perpendicular_to mirror faces_by_normal/edges_parallel_to;
        // faces_by_surface_kind/edges_by_curve_kind filter by surface/curve kind;
        // extremal_by_bbox/extremal_by_centroid are Face-kind extremal selectors.
        "faces_perpendicular_to" => Type::Selector(reify_core::ty::SelectorKind::Face),
        "edges_perpendicular_to" => Type::Selector(reify_core::ty::SelectorKind::Edge),
        "faces_by_surface_kind" => Type::Selector(reify_core::ty::SelectorKind::Face),
        "edges_by_curve_kind" => Type::Selector(reify_core::ty::SelectorKind::Edge),
        "extremal_by_bbox" => Type::Selector(reify_core::ty::SelectorKind::Face),
        "extremal_by_centroid" => Type::Selector(reify_core::ty::SelectorKind::Face),
        // Task 4831 (P3β) — provenance selectors are Face-kind (D2), like
        // `mid_surface`. Resolution filters the TopologyAttributeTable by
        // FeatureId rather than Role; the compiler bridges Selector →
        // List<Geometry> via the same ResolveSelector coercion node.
        "created_by_feature" => Type::Selector(reify_core::ty::SelectorKind::Face),
        "split_by_feature" => Type::Selector(reify_core::ty::SelectorKind::Face),
        // Task 5202 — the edge-class sugar ctors are Edge-kind leaf selectors.
        "top_edges" | "bottom_edges" | "vertical_edges" | "concave_edges" | "convex_edges" => {
            Type::Selector(reify_core::ty::SelectorKind::Edge)
        }
        "center_of_mass" => Type::point3(Type::length()),
        "moment_of_inertia" => Type::tensor(
            2,
            3,
            Type::Scalar {
                dimension: reify_core::DimensionVector::MOMENT_OF_INERTIA,
            },
        ),
        _ => return None,
    })
}

/// The complete set of **selector-composition** builtin names — the single
/// source of truth for [`selector_composition_result_type`].
///
/// **Maintenance contract**: adding a name here REQUIRES a parallel arm in
/// [`selector_composition_result_type`]. Pinned in BOTH directions, so the
/// slice and the resolver cannot drift: the resolver *reads* this slice as its
/// membership gate (forward — a name cannot reach the resolver without being
/// here), and
/// `unresolved_function::tests::resolver_only_family_slices_match_their_resolvers`
/// iterates this slice directly — not a hand-maintained fixture — asserting
/// every entry is claimed for two `Selector`-typed operands (reverse). Without
/// the reverse test a stale entry could linger here after its resolver arm was
/// removed, and `is_known_builtin` would keep vouching for a name the compiler
/// no longer understands — suppressing the very `UnresolvedFunction` warning
/// this module exists to emit.
///
/// **Deliberate overlap with [`GEOMETRY_FUNCTION_NAMES`]**: `union` and
/// `difference` are ALSO CSG geometry functions. The collision is resolved by
/// operand shape, not by name — `selector_composition_result_type` returns
/// `None` when no operand is `Type::Selector(_)`, so the CSG forms fall
/// through to the `is_geometry_function` arm. `intersect` is
/// selector-composition-only (the CSG spelling is `intersection`).
///
/// Case-sensitive: Reify function names are snake_case.
pub(crate) const SELECTOR_COMPOSITION_NAMES: &[&str] = &["union", "intersect", "difference"];

/// Is `name` in the selector-composition vocabulary? Name-only classification
/// — a `.contains` over [`SELECTOR_COMPOSITION_NAMES`]. Says nothing about
/// whether a given CALL is a selector composition (that is operand-shaped);
/// use [`selector_composition_result_type`] for that.
pub(crate) fn is_selector_composition_name(name: &str) -> bool {
    SELECTOR_COMPOSITION_NAMES.contains(&name)
}

/// Classify `union`/`intersect`/`difference` calls whose operands are
/// `Type::Selector(kind)` — the selector-composition algebra (task 4119 δ).
///
/// Enforces the **K1 kind-closure invariant** at compile time: all operands must
/// carry the SAME `reify_core::ty::SelectorKind`.  On mismatch emits exactly one
/// [`DiagnosticCode::SelectorKindMismatch`] (`E_SELECTOR_KIND_MISMATCH`) diagnostic
/// naming both kinds (using `SelectorKind`'s `Display` impl, e.g. `"FaceSelector"`
/// and `"EdgeSelector"`); returns `Some(Type::Selector(first_kind))` as the
/// anti-cascade result so downstream type-checks receive a valid selector type and
/// do not cascade.
///
/// Returns `None` for:
/// - any name other than `union`, `intersect`, or `difference` (caller falls through)
/// - calls whose selector-type operands are ALL non-`Selector` types (the CSG
///   `union(box, box)` / `difference(box, box)` cases — caller falls through to
///   `is_geometry_function`)
///
/// **Arity** — `difference` is strictly binary (exactly 2 operands); passing the
/// wrong arity emits an `E_SELECTOR_KIND_MISMATCH` error at compile time.
/// `union` and `intersect` are variadic (≥ 2 operands); the ≥-2 floor is enforced
/// at eval time by the `args.len() < 2` gate in `try_eval_topology_selector` (the
/// compile-time path cannot see a sub-2-arity call that passes kind-checking, so
/// no compile-time guard is needed for them).
///
/// Inserted as a ladder arm **before** `is_geometry_function` in
/// `crates/reify-compiler/src/expr.rs` so that selector compositions are given their
/// correct `Type::Selector(k)` result type before the function-name-based fallback
/// assigns `Type::dimensionless_scalar()`.
pub(crate) fn selector_composition_result_type(
    name: &str,
    compiled_args: &[CompiledExpr],
    call_span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Type> {
    if !is_selector_composition_name(name) {
        return None;
    }

    // Collect the `reify_core::ty::SelectorKind` from every selector-typed arg.
    // If no arg is a Selector type, this is a CSG call — return None so the caller
    // falls through to `is_geometry_function`.
    let selector_kinds: Vec<reify_core::ty::SelectorKind> = compiled_args
        .iter()
        .filter_map(|arg| match &arg.result_type {
            Type::Selector(k) => Some(*k),
            _ => None,
        })
        .collect();

    if selector_kinds.is_empty() {
        return None;
    }

    let first_kind = selector_kinds[0];

    // Arity gate for `difference`: it is strictly binary (exactly 2 operands).
    // Emitting here (before the kind check) ensures the user sees an actionable
    // error rather than a silent Undef at eval when the arity gate in
    // `try_eval_topology_selector` returns None.  `union`/`intersect` are variadic
    // (≥ 2) — their sub-2 floor is eval-gated and documented in the rustdoc above.
    if name == "difference" && compiled_args.len() != 2 {
        let n = compiled_args.len();
        diagnostics.push(
            Diagnostic::error(format!(
                "selector `difference` requires exactly 2 operands, got {n}"
            ))
            .with_code(DiagnosticCode::SelectorKindMismatch)
            .with_label(DiagnosticLabel::new(
                call_span,
                format!("expected 2 operands, got {n}"),
            )),
        );
        return Some(Type::Selector(first_kind)); // anti-cascade
    }

    // Reject non-Selector operands mixed with Selector operands.  A call like
    // `union(faces(b), box(…))` routes here (because faces(b) is_selector_expr),
    // but `box(…)` has a non-Selector type — that is always a user error.  Without
    // this check the function would return Some(Selector(Face)) from the K1 path
    // below, compile silently, and only fail at eval when reconstruct_selector_value
    // returns None and the cell is left at Undef.  Emit E_SELECTOR_KIND_MISMATCH at
    // compile time instead.
    let non_selector_count = compiled_args
        .iter()
        .filter(|arg| !matches!(&arg.result_type, Type::Selector(_)))
        .count();
    if non_selector_count > 0 {
        diagnostics.push(
            Diagnostic::error(format!(
                "selector composition requires all operands to be selectors; \
                 {non_selector_count} non-selector operand(s) found",
            ))
            .with_code(DiagnosticCode::SelectorKindMismatch)
            .with_label(DiagnosticLabel::new(
                call_span,
                "non-selector operand in selector composition",
            )),
        );
        return Some(Type::Selector(first_kind)); // anti-cascade
    }

    // Check K1: all selector operands must share the same kind.
    if let Some(&mismatch_kind) = selector_kinds.iter().find(|&&k| k != first_kind) {
        // Emit exactly ONE E_SELECTOR_KIND_MISMATCH naming both kinds.
        diagnostics.push(
            Diagnostic::error(format!(
                "selector composition kind mismatch: cannot compose {} and {}",
                first_kind, mismatch_kind,
            ))
            .with_code(DiagnosticCode::SelectorKindMismatch)
            .with_label(DiagnosticLabel::new(
                call_span,
                "mixed-kind selector composition",
            )),
        );
        // Anti-cascade: return first_kind's type so downstream checks receive a valid
        // (if wrong-kind) selector type and do not cascade.
        return Some(Type::Selector(first_kind));
    }

    // All selector operands have the same kind — valid K1 composition.
    Some(Type::Selector(first_kind))
}

/// The complete set of AffineMap **constructor** free-function names recognised
/// by the compiler (PRD §4.2, task β). A sibling classifier list to the geometry
/// families above. Unlike [`GEOMETRY_FUNCTION_NAMES`] (geometry-handle producers
/// carrying the geometry-traits-inference dispatch contract), these constructors
/// produce a first-class `Value::AffineMap` value, so they live in their own
/// list and lower through the ordinary builtin path
/// (`reify_stdlib::geometry::eval_geometry`), NOT the geometry-op path.
///
/// Every name resolves to the SAME result type — `Type::AffineMap(3)` — via
/// [`affine_map_constructor_result_type`]; the list exists for call-site
/// classification in `expr.rs` (the `is_affine_map_constructor` arm, before the
/// first-arg fallback). Registering them here replaces the wrong first-arg
/// fallback type (e.g. `affine_scale(...)` → Real) and silences the zero-arg
/// "cannot infer return type" warning for `affine_identity()`.
///
/// Case-sensitive: Reify function names are snake_case.
pub const AFFINE_MAP_CONSTRUCTOR_NAMES: &[&str] = &[
    "affine_scale",
    "affine_shear_xy",
    "affine_shear_xz",
    "affine_shear_yx",
    "affine_shear_yz",
    "affine_shear_zx",
    "affine_shear_zy",
    "affine_translate",
    "affine_identity",
    "affine_map",
    "affine_from_transform",
];

pub(crate) fn is_affine_map_constructor(name: &str) -> bool {
    AFFINE_MAP_CONSTRUCTOR_NAMES.contains(&name)
}

/// Result type for every AffineMap constructor: `Type::AffineMap(3)`.
///
/// All 11 constructors share one result type, so this is a single membership
/// check rather than a per-name match. Returns `None` for any name not in
/// [`AFFINE_MAP_CONSTRUCTOR_NAMES`] (caller falls through to its default
/// type-inference path).
pub(crate) fn affine_map_constructor_result_type(name: &str) -> Option<reify_core::Type> {
    if is_affine_map_constructor(name) {
        Some(reify_core::Type::AffineMap(3))
    } else {
        None
    }
}

/// The complete set of **construction-datum constructor** names — the single
/// source of truth for [`datum_constructor_result_type`].
///
/// **Maintenance contract**: adding a name here REQUIRES a parallel arm in
/// [`datum_constructor_result_type`]. Pinned in BOTH directions, so the slice
/// and the resolver cannot drift: the resolver *reads* this slice as its
/// membership gate (forward — a name can never be in the `match` without being
/// here), and
/// `unresolved_function::tests::resolver_only_family_slices_match_their_resolvers`
/// iterates this slice directly — not a hand-maintained fixture — asserting
/// every entry resolves to `Some` at arity 2 (reverse). Without the reverse
/// test a stale entry could linger here after its resolver arm was removed, and
/// `is_known_builtin` would keep vouching for a name the compiler no longer
/// understands — suppressing the very `UnresolvedFunction` warning this module
/// exists to emit.
///
/// **`offset` is arity-gated**, not arity-blind like its fourteen siblings:
/// only the arity-2 `offset(Plane, Length) -> Plane` form is a construction
/// datum (the arity-3 form is a γ relation in
/// [`crate::relation_signatures::RELATION_FN_NAMES`]). It is a member of this
/// slice — membership is a NAME fact — but membership alone does not imply
/// the resolver claims a given call.
/// `unresolved_function::tests::builtin_name_families_are_pairwise_disjoint`
/// sweeps this slice and allowlists `offset` against `RELATION_FN_NAMES` for
/// that reason; the slice itself keeps `offset`, because `is_known_builtin`
/// asks a pure name question.
///
/// Case-sensitive: Reify function names are snake_case.
pub const DATUM_CONSTRUCTOR_NAMES: &[&str] = &[
    "midplane",
    "plane_through",
    "axis_through",
    "frame_at",
    "plane_xy",
    "plane_xz",
    "plane_yz",
    "axis_x",
    "axis_y",
    "axis_z",
    // BoundingBox constructor and its two accessors (task 6081's
    // bounding-box vocabulary). Arity-blind like their siblings: the
    // quantity slot is fixed at LENGTH by the 6081 ruling, so no argument
    // needs inspecting to type them.
    "bbox",
    "bbox_size",
    "bbox_center",
    // Direction constructor (direction-typing β, docs/prds/v0_6/direction-typing.md C4).
    "dir",
    // Arity-gated: construction datum at arity 2 only (see above).
    "offset",
];

/// Arg-aware result type for the construction-datum **constructor**
/// free-functions recognised by the compiler (geometric-relations η, task
/// 4387). A sibling resolver to the constructor families above
/// ([`AFFINE_MAP_CONSTRUCTOR_NAMES`], [`TOLERANCING_MARKER_NAMES`]).
///
/// These are pure kernel-free value-algebra constructors evaluated in
/// reify-stdlib's `eval_builtin` chain (`geometry::eval_geometry`;
/// `direction::eval_direction` for `dir`):
///
/// ```text
/// fn midplane(a: Plane, b: Plane)                  -> Plane
/// fn axis_through(a: Point, b: Point)              -> Axis
/// fn plane_through(a: Point, b: Point, c: Point)   -> Plane
/// fn offset(p: Plane, δ: Length)                   -> Plane   (ARITY-2 overload)
/// fn frame_at(o: Point, x: Direction, z: Direction)-> Frame(3)
/// fn plane_xy(δ: Length)                           -> Plane   (also plane_xz/plane_yz)
/// fn axis_x(o: Point3)                             -> Axis    (also axis_y/axis_z)
/// fn bbox(min: Point3<Length>, max: Point3<Length>)-> BoundingBox
/// fn bbox_size(bb: BoundingBox)                    -> Vector3<Length>
/// fn bbox_center(bb: BoundingBox)                  -> Point3<Length>
/// fn dir(x, y, z)                                  -> Direction  (x, y, z: Int | Real | dimensionless Scalar)
/// fn dir(v: Vector3<Dimensionless>)                -> Direction
/// ```
///
/// Each name resolves to its datum codomain:
/// - `midplane` / `plane_through`          → `Type::Plane`
/// - `plane_xy` / `plane_xz` / `plane_yz`  → `Type::Plane`
/// - `axis_through`                        → `Type::Axis`
/// - `axis_x` / `axis_y` / `axis_z`        → `Type::Axis`
/// - `frame_at`                            → `Type::Frame(3)`
/// - `offset`                              → `Type::Plane` ONLY at arity 2 (see below)
/// - `bbox`                                → `Type::BoundingBox`
/// - `bbox_size`                           → `Vector3<Length>`
/// - `bbox_center`                         → `Point3<Length>`
/// - `dir`                                 → `Type::Direction`
///
/// **BoundingBox is Length-valued (task 6081).** The three `bbox*` names are
/// the BoundingBox constructor and its two accessors. Their quantity slot is
/// fixed at LENGTH by the task-6081 ruling — a bounding box is spatial by
/// construction — so unlike `point3`/`vec3` (whose quantity is
/// argument-DEPENDENT and therefore lives in `math_signatures`) they fit this
/// arity-blind table. The monomorphism is load-bearing in both directions:
/// `reify_stdlib::geometry` rejects non-`Length` corners at `bbox` and emits
/// `Length` components unconditionally from both accessors, so these rows
/// agree with the runtime rather than over-claiming a quantity-polymorphic
/// value. Before this task all three fell through to `expr.rs`'s SILENT
/// first-arg fallback, which typed `bbox(p, p)` as its argument's
/// `Point3<Length>` and both accessors as their `BoundingBox` argument.
///
/// **Neighbour audit (task 5344).** The six axis-aligned constructors
/// `plane_xy`/`plane_xz`/`plane_yz` and `axis_x`/`axis_y`/`axis_z` — which this
/// comment previously merely name-checked as "sibling datum constructors" — are
/// now claimed HERE. They had the same first-arg-fallback defect as the
/// orientation family: `plane_xy(10mm)` typed as its offset's `Scalar<Length>`
/// and `axis_x(o)` as its origin's type. Unlike the zero-arg orientation
/// constructors they mistyped SILENTLY, because each takes exactly ONE argument
/// (`reify_stdlib::geometry`'s `make_plane`/`make_axis` hard-check
/// `args.len() != 1`), so the fallback never reached its zero-arg warning.
///
/// Two names that comment also listed are deliberately NOT claimed here:
/// - `frame3` (and the rest of the orientation/transform/frame family) belongs
///   to `crate::orientation_signatures` — a separate, name-only resolver whose
///   slice is pinned disjoint from this vocabulary.
/// - `point3` / `point2` / `vec3` / `vec2` belong to
///   `crate::math_signatures::MATH_CONSTRUCTION_NAMES` (vec3/vec2 since task
///   4622, point3/point2 since task 5344). `Type::Point` and `Type::Vector`
///   carry an argument-DEPENDENT quantity slot (the "Point / Vector
///   quantity-slot convention" in `reify_core::ty`), so they need a resolver
///   that derives the quantity from the arguments — a different shape than this
///   arity-blind table. The four are twins in eval too (`construct_point_or_vector`
///   serves all of them, one bool apart), so keeping them together is what
///   one-vocabulary-one-resolver requires.
///   `math_construction_names_are_not_claimed_by_the_datum_resolver` pins that
///   THIS resolver returns `None` for every one of them.
///
/// Called from the `expr.rs` `NoUserFunctions` ladder before the first-arg
/// fallback; resolving here replaces the wrong first-arg fallback type (e.g.
/// `axis_through(p, p)` → `Point3<Length>` instead of `Axis`). Returns `None`
/// for any name outside this vocabulary (caller falls through to its default
/// type-inference path).
///
/// **`offset` arity overload**: `offset` is ALSO a γ relation
/// (`offset(Plane, Plane, Length) -> Relation`, in `RELATION_FN_NAMES`). The
/// construction-datum form is the arity-2 `offset(Plane, Length) -> Plane`;
/// this resolver returns `Some(Plane)` for `offset` ONLY at arity 2, and
/// `relation_signatures::relation_fn_result_type` is arity-gated to return
/// `Some(Relation)` for `offset` ONLY at arity 3 — so the two forms never
/// collide (mirrors the `angle`/`distance` arity-gate precedent). The expr.rs
/// ladder places the relation arm BEFORE this one, so arity-3 `offset` claims
/// `Relation` first and arity-2 `offset` falls through to here. This arg-aware
/// shape (mirroring [`affine_map_algebra_result_type`]) exists solely for
/// `offset`'s arity gate; every other name is arity-blind.
///
/// **Arity validation deferred to eval (by design).** Apart from `offset`'s
/// gate, these constructors do NOT check argument count here: a wrong-arity
/// `axis_through(p)` or `frame_at(o)` still types as its codomain (`Axis` /
/// `Frame(3)`), and the arity error surfaces at eval, where the name's eval
/// home (`reify_stdlib::geometry::eval_geometry`, or
/// `reify_stdlib::direction::eval_direction` for `dir`) returns `Value::Undef`
/// on bad args. This mirrors the sibling affine-map constructor family, which is
/// likewise arity-blind at the type level. Pinned by
/// `datum_constructor_tests::wrong_arity_constructor_still_types_as_codomain`.
/// The six axis-aligned neighbours inherit that contract unchanged: a
/// wrong-arity `plane_xy()` still types `Plane` and errors at eval.
///
/// Case-sensitive: Reify function names are snake_case.
pub(crate) fn datum_constructor_result_type(
    name: &str,
    args: &[reify_ir::CompiledExpr],
) -> Option<reify_core::Type> {
    // `DATUM_CONSTRUCTOR_NAMES` is the vocabulary `is_known_builtin` reads; it
    // is deliberately NOT consulted as a guard here. The arms below already
    // encode membership exactly, and gating on the slice would make an arm
    // added here without a slice entry silently DEAD — it would return `None`
    // before its own arm was reached, ride the terminal fallback, and earn a
    // spurious `UnresolvedFunction` warning. Unguarded, the same drift merely
    // leaves the name invisible to the closed-world union, which is the far
    // safer failure. The slice→resolver direction stays pinned by
    // `resolver_only_family_slices_match_their_resolvers`.
    match name {
        "midplane" | "plane_through" => Some(reify_core::Type::Plane),
        "axis_through" => Some(reify_core::Type::Axis),
        "frame_at" => Some(reify_core::Type::Frame(3)),
        // Arity-blind: arity and component kinds are judged at eval by
        // `reify_stdlib::direction`'s classifier.
        "dir" => Some(reify_core::Type::Direction),
        // Axis-aligned construction datums (task 5344 neighbour audit). Same
        // datum vocabulary, same codomains — `make_plane`/`make_axis` in
        // `reify_stdlib::geometry` are the eval side. Arity-blind by design like
        // their siblings above; the one-argument shape is enforced at eval.
        "plane_xy" | "plane_xz" | "plane_yz" => Some(reify_core::Type::Plane),
        "axis_x" | "axis_y" | "axis_z" => Some(reify_core::Type::Axis),
        // Arity overload: the construction-datum `offset` is the arity-2 form
        // only; arity-3 `offset(Plane, Plane, Length)` is γ's relation, claimed
        // by the earlier relation arm.
        "offset" if args.len() == 2 => Some(reify_core::Type::Plane),
        // BoundingBox constructor + accessors (task 6081). Same vocabulary,
        // same eval home (`reify_stdlib::geometry::eval_geometry`); arity-blind
        // like every sibling except `offset`. The quantity slot is fixed at
        // LENGTH by the task-6081 ruling — a bounding box is spatial by
        // construction, and the eval side emits Length components
        // unconditionally, so these monomorphic rows agree with the runtime.
        "bbox" => Some(reify_core::Type::bounding_box()),
        "bbox_size" => Some(reify_core::Type::vec3(reify_core::Type::length())),
        "bbox_center" => Some(reify_core::Type::point3(reify_core::Type::length())),
        _ => None,
    }
}

/// Tolerancing **marker** builtins (η/4480, PRD
/// docs/prds/v0_6/gdt-geometric-zones-and-containment.md task η, contract C3).
///
/// `nominal()` is a zero-arg builtin returning an inert `Geometry`-typed marker
/// — an INVALID-handle `Value::GeometryHandle`, evaluated in
/// `reify_stdlib::tolerancing::eval_tolerancing`. It is the default for
/// `Conforms.actual` (`param actual : Geometry = nominal()`): param defaults
/// compile in a *neutral scope* (`functions::compile_fn_param_defaults`), so a
/// `= tolerance.feature` default cannot evaluate — an inert marker is the only
/// way to keep the param `Geometry`-typed while the constraint body ignores it.
///
/// Single-name family, structurally parallel to the sibling builtin-name
/// families above ([`AFFINE_MAP_CONSTRUCTOR_NAMES`], etc.). It exists for
/// call-site classification in `expr.rs` (the `is_tolerancing_marker` arm in
/// the `NoUserFunctions` ladder, before the zero-arg fallback). Registering it
/// here replaces the wrong fallback — `nominal()` would otherwise reach the
/// zero-arg fallback, typed `Real` with a "cannot infer return type of zero-arg
/// function" warning.
///
/// The marker flows nowhere: the Conforms predicate never reads `actual`, and
/// the η `measure_gdt_conformance` pass keys on an *explicit* `actual` binding,
/// never this default — so the INVALID-handle sentinel never reaches a kernel.
///
/// Case-sensitive: Reify function names are snake_case.
pub const TOLERANCING_MARKER_NAMES: &[&str] = &["nominal"];

pub(crate) fn is_tolerancing_marker(name: &str) -> bool {
    TOLERANCING_MARKER_NAMES.contains(&name)
}

/// Result type for tolerancing marker builtins: `Type::Geometry`.
///
/// Returns `None` for any name not in [`TOLERANCING_MARKER_NAMES`] (caller
/// falls through to its default type-inference path). Mirrors
/// [`affine_map_constructor_result_type`] — uniform result type, single
/// membership check.
pub(crate) fn tolerancing_marker_result_type(name: &str) -> Option<reify_core::Type> {
    if is_tolerancing_marker(name) {
        Some(reify_core::Type::Geometry)
    } else {
        None
    }
}

/// The complete set of **AffineMap algebra** free-function names — the single
/// source of truth for [`affine_map_algebra_result_type`].
///
/// **Maintenance contract**: adding a name here REQUIRES a parallel arm in
/// [`affine_map_algebra_result_type`]. Pinned in BOTH directions, so the slice
/// and the resolver cannot drift: the resolver *reads* this slice as its
/// membership gate (forward), and
/// `unresolved_function::tests::resolver_only_family_slices_match_their_resolvers`
/// iterates this slice directly — not a hand-maintained fixture — asserting
/// every entry resolves to `Some` for a PER-NAME well-shaped first argument
/// (reverse). The per-name part matters: a single shared `AffineMap` fixture
/// would silently under-test `affine_apply`, which gates on `Type::Point`.
/// Without the reverse test a stale entry could linger here after its resolver
/// arm was removed, and `is_known_builtin` would keep vouching for a name the
/// compiler no longer understands.
///
/// **Two members are shadowed in the `expr.rs` ladder** and are listed here
/// because this slice describes the RESOLVER, not the ladder:
/// * `affine_apply` is also in [`GEOMETRY_FUNCTION_NAMES`], whose arm sits
///   EARLIER, so the ladder never reaches this resolver for it.
/// * `determinant` is also in [`crate::math_signatures::MATH_OPERATION_NAMES`],
///   whose arm sits LATER — so a non-`AffineMap` first arg returns `None`
///   here and is then claimed by the math arm (that is the matrix-determinant
///   behaviour this resolver deliberately preserves).
///
/// Neither can therefore reach the terminal first-arg fallback.
///
/// Case-sensitive: Reify function names are snake_case.
pub(crate) const AFFINE_ALGEBRA_NAMES: &[&str] = &[
    "affine_compose",
    "affine_inverse",
    // First-arg-gated members — see the shadowing note above.
    "determinant",
    "affine_apply",
];

/// Is `name` in the AffineMap-algebra vocabulary? Name-only classification —
/// a `.contains` over [`AFFINE_ALGEBRA_NAMES`]. Arg-blind; use
/// [`affine_map_algebra_result_type`] when the first-arg gate matters.
pub(crate) fn is_affine_map_algebra_name(name: &str) -> bool {
    AFFINE_ALGEBRA_NAMES.contains(&name)
}

/// Return-type inference for the AffineMap **algebra** free-functions (task γ,
/// PRD §4.3).  Separate from [`affine_map_constructor_result_type`] because
/// (a) `affine_inverse` returns `Option<AffineMap(3)>` and `determinant`
/// returns `Real` — three different result types across three names — and
/// (b) an existing test pins `!is_affine_map_constructor("affine_compose")`.
///
/// `first_arg_type` is used to disambiguate `determinant`: when the first arg
/// is an `AffineMap(3)` the result is `Real`; when it is something else
/// (e.g. a Matrix) we return `None` and let the caller fall through,
/// preserving the matrix-determinant behaviour.
///
/// That fall-through does **not** reach the terminal first-arg fallback — as
/// this comment asserted until task #5371 measured it. `determinant` is also
/// in [`crate::math_signatures::MATH_OPERATION_NAMES`], whose ladder arm sits
/// LATER and claims it, typing the matrix determinant dimensionally (`Q^N`) —
/// strictly better than first-arg typing. The stale wording here is what made
/// #5371's plan expect a reachable affine shape-mismatch path; see the
/// shadowing note on [`AFFINE_ALGEBRA_NAMES`], which has it right, and the
/// guard test `affine_algebra_names_never_reach_the_terminal_fallback`.
///
/// Returns `None` for any name / arg-type combination not in scope here.
pub(crate) fn affine_map_algebra_result_type(
    name: &str,
    first_arg_type: Option<&reify_core::Type>,
) -> Option<reify_core::Type> {
    // `AFFINE_ALGEBRA_NAMES` is read by `is_known_builtin`, not consulted as a
    // guard here — see `datum_constructor_result_type` for why gating on the
    // slice inverts the failure mode for an unlisted arm.
    match name {
        "affine_compose" => Some(reify_core::Type::AffineMap(3)),
        "affine_inverse" => Some(reify_core::Type::Option(Box::new(
            reify_core::Type::AffineMap(3),
        ))),
        "determinant" => {
            // Only override when the first arg is an AffineMap; otherwise
            // fall through to the LATER math arm, which types the matrix
            // determinant dimensionally (Q^N). NOT to the terminal first-arg
            // fallback — this arm cannot reach it (#5371).
            if matches!(first_arg_type, Some(reify_core::Type::AffineMap(_))) {
                Some(reify_core::Type::dimensionless_scalar())
            } else {
                None
            }
        }
        // Re-homed §4.1 dimensional contract (task 3963): `affine_apply` on a
        // `Point3<Length>` yields `Point3<Length>` — dimensionless linear ·
        // Length + Length translation = Length, because an AffineMap's
        // translation carries Length (RULING #6089). A `Point3<Q≠Length>` is
        // ill-dimensioned and is not claimed, nor is any non-Point/None first
        // arg (the delta/3962 hook: `affine_apply` is a geometry op, so the
        // surface call is intercepted by the geometry-op path before this
        // typing function would see such an arg in practice).
        "affine_apply" => match first_arg_type {
            Some(ty @ reify_core::Type::Point { n: 3, quantity })
                if **quantity == reify_core::Type::length() =>
            {
                Some(ty.clone())
            }
            _ => None,
        },
        _ => None,
    }
}

/// The complete set of stdlib **geometry-query** helper names recognised by
/// the compiler. Fifth geometry-name family, structurally parallel to the
/// existing four ([`GEOMETRY_FUNCTION_NAMES`],
/// [`GEOMETRY_QUERY_HELPER_NAMES`], [`GEOMETRY_KINEMATIC_QUERY_NAMES`],
/// [`GEOMETRY_TOPOLOGY_SELECTOR_NAMES`]).
///
/// Per the PRD §1 frozen list (docs/prds/v0_3/geometry-handle-runtime.md):
///
/// ```text
/// fn volume(g: Solid)                   -> Scalar<Volume>
/// fn area(g: Surface)                   -> Scalar<Area>
/// fn length(g: Curve)                   -> Scalar<Length>
/// fn perimeter(g: Surface)              -> Scalar<Length>
/// fn centroid(g: Geometry)              -> Point3<Length>
/// fn bounding_box(g: Geometry)          -> BoundingBox
/// fn distance(a: Geometry, b: Geometry) -> Scalar<Length>
/// fn contains(a: Geometry, b: Geometry) -> Bool
/// fn intersects(a: Geometry, b: Geometry) -> Bool
/// fn geo_equiv(a: Geometry, b: Geometry) -> Bool
/// fn angle(a: Direction, b: Direction)  -> Scalar<Angle>
/// fn curvature(c: Curve, t: Real)       -> Scalar<Curvature>
/// ```
///
/// **Disjointness contract**: this list MUST remain disjoint from the four
/// other families. Cell classification could double-fire if a name appeared
/// in two families (the geometry-query arm in `expr.rs::infer_type` is
/// dispatched AFTER the topology-selector / kinematic-query / conformance-
/// query arms — a name living in both would silently win at the earlier
/// arm). Pinned by both directions: the
/// `is_geometry_query_rejects_other_family_names` test (other → not in
/// geometry-query) AND the
/// `unresolved_function::tests::builtin_name_families_are_pairwise_disjoint`
/// test (every entry of `GEOMETRY_QUERY_NAMES` is absent from the four
/// sibling slices).
///
/// **Maintenance contract**: adding a name here REQUIRES a parallel entry
/// in [`geometry_query_result_type`]. Mirrors the documented contract on
/// `GEOMETRY_TOPOLOGY_SELECTOR_NAMES`. Pinned by the
/// `geometry_query_names_each_have_a_result_type` test, which iterates this
/// slice directly (not a hand-maintained fixture vec) so a new entry
/// without a parallel result-type arm fails at test time rather than
/// `.expect()`-panicking in production (`expr.rs::infer_type` calls
/// `geometry_query_result_type(name).expect("is_geometry_query implies …")`).
///
/// **Phase 1 trade**: compile-time return-type wiring only. Eval-time
/// dispatch arrives in Phase 6 (GHR-ζ). Until then, cells hold
/// `Value::Undef`, which `value_type_kind_matches` accepts for any type
/// (`reify_eval::lib:196`), so the cell typechecks at compile-time and
/// stays `Undef` at runtime.
///
/// **`curvature` overload note**: the default `Curve`→`Scalar<Curvature>`
/// overload is registered here.  The `Surface`→`Matrix<2,2,Curvature>`
/// overload is handled by the arg-aware structural dispatcher
/// [`geometry_query_arg_aware_result_type`] (task 4315): when the first
/// compiled arg is an inline `faces(...)[i]` IndexAccess, that fn returns
/// `Some(Matrix{2,2,Curvature})` before this table is consulted.  A
/// curvature call whose surface arg arrives via a let-binding or parameter
/// still falls through to this `Scalar<Curvature>` default.
///
/// Call-site dispatch is in `expr.rs::infer_type` (the `else if
/// is_geometry_query(name)` arm, immediately after the topology-selector
/// arm).
///
/// Case-sensitive: Reify function names are snake_case.
pub const GEOMETRY_QUERY_NAMES: &[&str] = &[
    "volume",
    "area",
    "length",
    "perimeter",
    "centroid",
    "bounding_box",
    "distance",
    "contains",
    "intersects",
    "geo_equiv",
    "angle",
    "curvature",
    // KGQ-ζ (task 3615, Phase 6): at-point surface normal.
    // normal(surface: Surface, point: Point3<Length>) -> Direction
    // GHR-α (task 3603) registered the original 12 Phase-1 names above and
    // omitted `normal` (it fell through the gap between the two PRDs). KGQ-ζ
    // absorbs the registration since 3603 is already done.
    "normal",
    // ζ / C4 (task 4479): max deviation between actual and nominal geometries.
    // max_deviation(actual: Geometry, nominal: Geometry) -> Scalar<Length>
    // 2-arg Length-returning query; mirrors `distance`. BRepOnly capability
    // (both operands require OCCT) registered in GeometryQuery::capability_kind().
    "max_deviation",
    // P3α (task 4830): explicit projection from a realized geometry handle to
    // its owning feature identity.
    // feature(geometry: Geometry) -> Feature
    // Registered here (not GEOMETRY_TOPOLOGY_SELECTOR_NAMES) because it
    // returns a VALUE (Type::Feature), not a Selector — PRD D1 OQ#1.
    "feature",
];

pub(crate) fn is_geometry_query(name: &str) -> bool {
    GEOMETRY_QUERY_NAMES.contains(&name)
}

/// The **whole-handle** geometry-query names: the subset of
/// [`GEOMETRY_QUERY_NAMES`] whose eval-time dispatch resolves arg[0] against a
/// realized kernel handle in `named_steps`
/// (`reify_eval::geometry_ops::resolve_geometry_handle_arg` +
/// `dispatch_geometry_query_call`, gated by the eval `is_geometry_query_call`
/// family — `volume`/`area`/`centroid`/`bounding_box` with exactly one arg).
///
/// This is the exact name-set targeted by the compile-time inline-arg hoist
/// (task 5345): a 1-arg query `Q(<inline geometry call>)` sitting in a value
/// cell is desugared into a synthetic geometry let so the query routes through
/// the identical handle-dispatch path as the hand-written let-bound form.
///
/// **Deliberately excluded** (out of scope for the 1-arg inline-arg hoist):
/// - the multi-arg queries `distance` / `contains` / `intersects` /
///   `geo_equiv` / `angle` / `max_deviation` (two geometry/vector operands), and
/// - the non-whole-handle 1-arg queries `length` / `perimeter` / `curvature` /
///   `normal` / `feature` (topology-selector / at-point / projection queries
///   that eval does NOT resolve via `resolve_geometry_handle_arg`).
///
/// **Parity contract**: this slice MUST equal the eval `is_geometry_query_call`
/// name-set and remain a subset of [`GEOMETRY_QUERY_NAMES`]. Both directions
/// are pinned by
/// `tests/harness_geometry_solver/geometry_query_inline_arg_tests.rs`.
pub const WHOLE_HANDLE_GEOMETRY_QUERY_NAMES: &[&str] =
    &["volume", "area", "centroid", "bounding_box"];

pub(crate) fn is_whole_handle_geometry_query(name: &str) -> bool {
    WHOLE_HANDLE_GEOMETRY_QUERY_NAMES.contains(&name)
}

/// The complete set of stdlib **dynamics-query** helper names recognised by
/// the compiler (RBD-β, task 3829). Sixth name family, structurally parallel
/// to the five geometry families above ([`GEOMETRY_FUNCTION_NAMES`],
/// [`GEOMETRY_QUERY_HELPER_NAMES`], [`GEOMETRY_KINEMATIC_QUERY_NAMES`],
/// [`GEOMETRY_TOPOLOGY_SELECTOR_NAMES`], [`GEOMETRY_QUERY_NAMES`]).
///
/// `body_mass_props(body, density?)` is a name-recognised builtin — NOT a
/// `pub fn` — so that a call site lowers to a `CompiledExprKind::FunctionCall`
/// (which `reify_eval::dynamics_ops::try_eval_body_mass_props` dispatches as a
/// build post-process) rather than a `UserFunctionCall`. This mirrors the
/// geometry-query-helper convention exactly: keeping it a builtin (a) makes the
/// eval-side `FunctionCall` dispatch reachable for every real call site, and
/// (b) avoids the `OverloadResolution::NoMatch` default-padding path, so a
/// 1-arg `body_mass_props(body)` call stays 1-arg and the "no explicit
/// density" rung (and thus the `E_DynamicsNoDensity` error on the no-density
/// path) stays reachable. Declaring it as a `pub fn` with an optional `density` default
/// would route to `UserFunctionCall` AND pad the call to 2 args — defeating
/// both — which is why the steward decision reversed the original `pub fn`
/// plan in favour of this builtin registration.
///
/// **Disjointness contract**: like the geometry families, this list MUST
/// remain disjoint from all five geometry families so a name cannot satisfy
/// two classification predicates. Pinned by
/// `unresolved_function::tests::builtin_name_families_are_pairwise_disjoint`.
///
/// **Result type**: every entry resolves to `Type::StructureRef("MassProperties")`,
/// set up-front in `expr.rs::infer_type`'s `NoUserFunctions` ladder (the
/// `is_dynamics_query` arm, immediately before the first-arg fallback) so the
/// cell typechecks; eval-time dispatch overwrites the `Value::Undef` left by
/// the pure `eval_expr` path. Because the type is uniform there is no per-name
/// result-type table (mirrors `GEOMETRY_QUERY_HELPER_NAMES → Type::Bool`).
///
/// Case-sensitive: Reify function names are snake_case.
pub const DYNAMICS_QUERY_NAMES: &[&str] = &["body_mass_props"];

pub(crate) fn is_dynamics_query(name: &str) -> bool {
    DYNAMICS_QUERY_NAMES.contains(&name)
}

/// Dynamics-constructor builtins: `point_mass(mass)` and
/// `mass_properties(mass, com, inertia)` (task 4278, v0.3 flexures
/// uniform-mass substrate).
///
/// These are name-recognised eval-builtins dispatched in
/// `reify_stdlib::dynamics::eval_dynamics` — NOT `.ri` declarations
/// (body_mass_props / DYNAMICS_QUERY_NAMES precedent). The
/// `is_dynamics_constructor` arm in `expr.rs::infer_type`'s
/// `NoUserFunctions` ladder sets the result type to
/// `Type::StructureRef("MassProperties")` **up-front**, which is
/// LOAD-BEARING: without it the first-arg fallback would infer
/// `Scalar<Mass>` for `point_mass(2.5kg)`, tripping
/// `value_type_kind_matches` at eval time. Uniform `StructureRef`
/// result type — no per-name table (mirrors DYNAMICS_QUERY_NAMES).
///
/// **Disjointness contract**: every entry must be absent from every
/// other classification family; pinned by
/// `unresolved_function::tests::builtin_name_families_are_pairwise_disjoint`.
///
/// Case-sensitive: Reify function names are snake_case.
pub const DYNAMICS_CONSTRUCTOR_NAMES: &[&str] = &["mass_properties", "point_mass"];

pub(crate) fn is_dynamics_constructor(name: &str) -> bool {
    DYNAMICS_CONSTRUCTOR_NAMES.contains(&name)
}

/// FEA multi-load-case **envelope** builtins (task #4629, W2).
///
/// These three functions are eval-only, name-dispatched in
/// `reify_stdlib::fea::eval_fea` — there are NO `.ri` pub fn declarations
/// (stdlib convention: fea_multi_case.ri deliberately has no fn-def bodies
/// for these, as fea_multi_case.ri's header note, encoding deviation 3,
/// records). A `.ri` fn body would
/// route the call to `UserFunctionCall` and eval the body rather than
/// name-dispatching to the Rust kernel — breaking eval.
///
/// Without this resolver the `NoUserFunctions` first-arg fallback types all
/// three as `Type::StructureRef("MultiCaseResult")` (the input arg type),
/// rather than as the `Field<Point3<Length>, …>` that eval produces.
///
/// **Return types** (from fea_multi_case.ri doc-comments / eval kernel):
/// - `envelope_von_mises` / `envelope_max_principal` →
///   `Field<Point3<Length>, Scalar<PRESSURE>>`
/// - `envelope_displacement_magnitude` →
///   `Field<Point3<Length>, Scalar<LENGTH>>`
///
/// **Wiring**: `is_fea_envelope_query` is checked in `expr.rs`'s
/// `NoUserFunctions` ladder BEFORE the first-arg fallback, alongside the
/// `is_dynamics_query` / `is_dynamics_constructor` arms and the
/// builtin-signature-registry arm that replaced `is_analysis_typed_fn` /
/// `is_parse_typed_fn` (task #6001 α).
/// Eval dispatch is unchanged (name-dispatched FunctionCall stays).
///
/// **Disjointness contract**: all three names MUST be absent from every
/// sibling classification family; pinned by
/// `unresolved_function::tests::builtin_name_families_are_pairwise_disjoint`.
///
/// Case-sensitive: Reify function names are snake_case.
pub const FEA_ENVELOPE_NAMES: &[&str] = &[
    "envelope_von_mises",
    "envelope_max_principal",
    "envelope_displacement_magnitude",
];

pub(crate) fn is_fea_envelope_query(name: &str) -> bool {
    FEA_ENVELOPE_NAMES.contains(&name)
}

/// Compile-time return type for a FEA envelope builtin.
///
/// All three names reach `expr.rs::infer_type`'s `NoUserFunctions` ladder
/// only when the call has no user-defined overload; the caller gates on
/// [`is_fea_envelope_query`].
///
/// - `envelope_von_mises` / `envelope_max_principal` →
///   `Field<Point3<Length>, Scalar<PRESSURE>>`
///   (per-point peak von Mises / max principal stress across cases)
/// - `envelope_displacement_magnitude` →
///   `Field<Point3<Length>, Scalar<LENGTH>>`
///   (per-point peak displacement magnitude across cases)
///
/// The domain `Point3<Length>` is the FEA mesh node domain, consistent with
/// the `ElasticResult` fields in `std.fea`. The codomain matches
/// `eval_fea`'s `Value::Field` shape so `value_type_kind_matches` succeeds.
///
/// Returns `None` for any name not in [`FEA_ENVELOPE_NAMES`] (caller should
/// not reach this arm for unknown names — `None` lets the fallback win).
pub(crate) fn fea_envelope_result_type(name: &str) -> Option<Type> {
    let domain = Type::Point {
        n: 3,
        quantity: Box::new(Type::Scalar {
            dimension: DimensionVector::LENGTH,
        }),
    };
    match name {
        "envelope_von_mises" | "envelope_max_principal" => Some(Type::Field {
            domain: Box::new(domain),
            codomain: Box::new(Type::Scalar {
                dimension: DimensionVector::PRESSURE,
            }),
        }),
        "envelope_displacement_magnitude" => Some(Type::Field {
            domain: Box::new(domain),
            codomain: Box::new(Type::Scalar {
                dimension: DimensionVector::LENGTH,
            }),
        }),
        _ => None,
    }
}

/// The complete set of stdlib **field-op** names recognised by the compiler
/// (std.fields α, task 4219). A dedicated name family, structurally parallel
/// to the sibling classification families above.
///
/// Per PRD docs/prds/v0_6/std-fields-api.md §5.1:
///
/// ```text
/// fn fn_field(f: Function)                    -> Field<D, C>
/// fn from_samples(pts: List<D>, vals: List<C>, method) -> Field<D, C>
/// fn restrict(f: Field<D,C>, region: Geometry) -> Field<D, C>
/// fn compose(f: Field<B,C>, g: Field<A,B>)    -> Field<A, C>
/// fn sample(f: Field<D,C>, p: D)              -> C   (THE FIX: codomain)
/// fn gradient(f: Field<D,C>)                  -> Field<D, …>
/// fn divergence(f: Field<D,C>)                -> Field<D, …>
/// fn curl(f: Field<D,C>)                      -> Field<D, …>
/// fn laplacian(f: Field<D,C>)                 -> Field<D, …>
/// ```
///
/// **Disjointness contract**: this list MUST remain disjoint from all six
/// sibling families. A name living in two families would silently route
/// through whichever arm is dispatched first in `expr.rs`'s
/// `NoUserFunctions` ladder. Pinned by both directions:
/// `is_field_op_recognises_all_field_op_names` (membership) AND
/// `unresolved_function::tests::builtin_name_families_are_pairwise_disjoint`.
///
/// **Maintenance contract**: adding a name here REQUIRES a parallel arm in
/// [`field_op_result_type`].  Pinned by
/// `field_op_names_each_have_a_result_type`, which iterates this slice
/// directly (not a hand-maintained fixture) and asserts every entry has a
/// matching arm.  Without this test, a name added to the slice without a
/// parallel arm would silently return `None` and fall through to the
/// first-arg fallback — exactly the mistyping the family was created to fix.
///
/// **Phase Tier-1 trade**: compile-time return-type wiring only.
/// `fn_field` / `from_samples` / `restrict` / `compose` eval-time dispatch
/// arrives in tasks β/γ/δ; `sample`/`gradient`/`divergence`/`curl`/
/// `laplacian` already dispatch in `reify-expr`.
///
/// Case-sensitive: Reify function names are snake_case.
pub const FIELD_OP_NAMES: &[&str] = &[
    "fn_field",
    "from_samples",
    "restrict",
    "compose",
    "sample",
    "gradient",
    "divergence",
    "curl",
    "laplacian",
];

pub(crate) fn is_field_op(name: &str) -> bool {
    FIELD_OP_NAMES.contains(&name)
}

/// Compile-time return type for a field-op call, per PRD §5.1.
///
/// Returns `Some(Type)` when `name` is a recognised field-op name AND the
/// argument shape matches (i.e. the call is well-typed for this arm).
/// Returns `None` when:
/// - `name` is not a field-op name, OR
/// - the argument shape doesn't match (e.g. `arg_types[0]` is not a `Field`
///   for `sample`/`gradient`/`restrict`/`compose`, or not a `Function` for
///   `fn_field`).
///
/// A `None` result means the caller should fall through to its default
/// first-arg-fallback type-inference, preserving zero regression for existing
/// code that passes mis-shaped arguments.
///
/// # Relationship to eval-time dispatch
///
/// This function sets the **compile-time** `result_type` on the cell; it does
/// NOT perform eval.  At eval time `reify-expr` dispatches the same names.
/// The two layers must agree on the result type for well-typed calls — the
/// table test `field_op_result_type_matches_prd_5_1_table` (+ the gradient
/// variant) pins the contract.
pub(crate) fn field_op_result_type(
    name: &str,
    arg_types: &[reify_core::Type],
) -> Option<reify_core::Type> {
    // Fast rejection: if the name is not in the field-op family, return None
    // immediately.  This also makes `is_field_op` / `FIELD_OP_NAMES` reachable
    // from production code (the `_ => None` wildcard below handles the same
    // case, but the early return here satisfies the dead_code lint).
    if !is_field_op(name) {
        return None;
    }
    use reify_core::Type;

    match name {
        // fn_field(f: Function{params, return_type}) → Field<params[0], return_type>
        "fn_field" => {
            if let Some(Type::Function {
                params,
                return_type,
            }) = arg_types.first()
            {
                let domain = params.first()?.clone();
                Some(Type::Field {
                    domain: Box::new(domain),
                    codomain: return_type.clone(),
                })
            } else {
                None
            }
        }

        // from_samples(List<D>, List<C>, method) → Field<D, C>
        "from_samples" => {
            if arg_types.len() < 2 {
                return None;
            }
            if let (Type::List(d), Type::List(c)) = (&arg_types[0], &arg_types[1]) {
                Some(Type::Field {
                    domain: d.clone(),
                    codomain: c.clone(),
                })
            } else {
                None
            }
        }

        // restrict(Field<D,C>, region) → Field<D,C>  (type unchanged)
        "restrict" => {
            if let Some(Type::Field { domain, codomain }) = arg_types.first() {
                Some(Type::Field {
                    domain: domain.clone(),
                    codomain: codomain.clone(),
                })
            } else {
                None
            }
        }

        // compose(Field<B,C>, Field<A,B>) → Field<A,C>
        //
        // Requires the shared middle type B: arg[0].domain must equal arg[1].codomain.
        // Returns None if they differ — a mis-composed call must not be silently typed
        // (4219-S2 reviewer note).
        //
        // Reachability note (4219-S2): once the user `.ri` compose fn (task 4224 ζ) is
        // in stdlib/fields.ri, real compose(...) calls resolve via
        // resolve_function_overload → UserFunctionCall BEFORE the NoUserFunctions
        // field-op branch in expr.rs, so this arm is MOOT for real compose(...) calls.
        // It is retained as a defensive, correct-in-isolation typing helper and
        // regression guard exercised by the builtin_families table tests.
        "compose" => {
            if arg_types.len() < 2 {
                return None;
            }
            if let (
                Type::Field {
                    domain: b0,
                    codomain: c,
                },
                Type::Field {
                    domain: a,
                    codomain: b1,
                },
            ) = (&arg_types[0], &arg_types[1])
            {
                // Middle type B must be consistent: arg[0].domain == arg[1].codomain.
                if b0 != b1 {
                    return None;
                }
                Some(Type::Field {
                    domain: a.clone(),
                    codomain: c.clone(),
                })
            } else {
                None
            }
        }

        // sample(Field<D,C>, p) → C   THE §5.1 FIX: codomain, not Field
        "sample" => {
            if let Some(Type::Field { codomain, .. }) = arg_types.first() {
                Some(*codomain.clone())
            } else {
                None
            }
        }

        // gradient(Field<D,C>) → Field<D, result_codomain>
        // 1D (scalar D): result_codomain = gradient_quantity (scalar or Real)
        // nD (Point{n, scalar} D): result_codomain = Vector{n, gradient_quantity}
        "gradient" => {
            if let Some(Type::Field { domain, codomain }) = arg_types.first() {
                differential_codomain(DifferentialOp::Gradient, domain, codomain).map(|cod| {
                    Type::Field {
                        domain: domain.clone(),
                        codomain: Box::new(cod),
                    }
                })
            } else {
                None
            }
        }

        // divergence(Field<Point{n,scalar}, Vector{n,scalar}>) → Field<D, scalar_codomain>
        "divergence" => {
            if let Some(Type::Field { domain, codomain }) = arg_types.first() {
                differential_codomain(DifferentialOp::Divergence, domain, codomain).map(|cod| {
                    Type::Field {
                        domain: domain.clone(),
                        codomain: Box::new(cod),
                    }
                })
            } else {
                None
            }
        }

        // curl(Field<Point{3,scalar}, Vector{3,scalar}>) → Field<D, Vector{3,result}>
        "curl" => {
            if let Some(Type::Field { domain, codomain }) = arg_types.first() {
                differential_codomain(DifferentialOp::Curl, domain, codomain).map(|cod| {
                    Type::Field {
                        domain: domain.clone(),
                        codomain: Box::new(cod),
                    }
                })
            } else {
                None
            }
        }

        // laplacian(Field<D, scalar_codomain>) → Field<D, scalar_codomain/domain²>
        "laplacian" => {
            if let Some(Type::Field { domain, codomain }) = arg_types.first() {
                differential_codomain(DifferentialOp::Laplacian, domain, codomain).map(|cod| {
                    Type::Field {
                        domain: domain.clone(),
                        codomain: Box::new(cod),
                    }
                })
            } else {
                None
            }
        }

        // Unknown name — not a field op.
        _ => None,
    }
}

/// Result type per geometry-query helper. Sets the cell's `result_type` so
/// that downstream `value_type_kind_matches` accepts the post-process
/// `Value` (which is `Value::Undef` until GHR-ζ Phase 6 wires kernel
/// dispatch). Falling through to the first-arg type would mismatch — the
/// first arg is typically a `Geometry`, `Solid`, or `Vec3`, not the helper's
/// actual return type.
///
/// Per PRD §1 frozen list (Phase 1 wiring):
/// - `volume(solid)`         → `Scalar<Volume>`
/// - `area(surface)`         → `Scalar<Area>`
/// - `length(curve)`         → `Scalar<Length>`
/// - `perimeter(surface)`    → `Scalar<Length>`
/// - `centroid(geometry)`    → `Point3<Length>`
/// - `bounding_box(geometry)` → `BoundingBox` (the first-class
///   `Type::BoundingBox` variant; pairs with the existing
///   `Value::BoundingBox { min, max }` value variant
///   (`reify_ir::Value::BoundingBox`), whose value→type inference
///   (`reify_ir::Value::try_infer_type`) returns `Type::BoundingBox`)
/// - `distance(a, b)`        → `Scalar<Length>`
/// - `contains(a, b)`        → `Bool`
/// - `intersects(a, b)`      → `Bool`
/// - `geo_equiv(a, b)`       → `Bool`
/// - `angle(a, b)`           → `Scalar<Angle>`
/// - `curvature(curve, t)`   → `Scalar<Curvature>` (default; Surface overload
///   `curvature(faces(...)[i], pt)` → `Matrix<2,2,Curvature>` handled by
///   [`geometry_query_arg_aware_result_type`] — task 4315)
///
/// KGQ-ζ Phase 6 addition (task 3615):
/// - `normal(surface, point)` → `Direction`, a unit direction (direction-typing C4).
///
/// Returns `None` for any other name (caller falls through to its default
/// type-inference path). Mirrors the contract of the sibling
/// [`topology_selector_result_type`].
pub fn geometry_query_result_type(name: &str) -> Option<reify_core::Type> {
    use reify_core::{DimensionVector, Type};
    Some(match name {
        "volume" => Type::Scalar {
            dimension: DimensionVector::VOLUME,
        },
        "area" => Type::Scalar {
            dimension: DimensionVector::AREA,
        },
        "length" => Type::Scalar {
            dimension: DimensionVector::LENGTH,
        },
        "perimeter" => Type::Scalar {
            dimension: DimensionVector::LENGTH,
        },
        "centroid" => Type::point3(Type::length()),
        "bounding_box" => Type::bounding_box(),
        "distance" => Type::Scalar {
            dimension: DimensionVector::LENGTH,
        },
        "contains" => Type::Bool,
        "intersects" => Type::Bool,
        "geo_equiv" => Type::Bool,
        "angle" => Type::angle(),
        "curvature" => Type::Scalar {
            dimension: DimensionVector::CURVATURE,
        },
        // KGQ-ζ (task 3615, Phase 6): at-point surface normal, a unit Direction.
        "normal" => Type::Direction,
        // ζ / C4 (task 4479): max deviation between actual and nominal.
        // max_deviation(actual: Geometry, nominal: Geometry) -> Scalar<Length>
        // Mirrors the `distance` arm: 2-arg geometry query, Length result.
        "max_deviation" => Type::Scalar {
            dimension: DimensionVector::LENGTH,
        },
        // P3α (task 4830): feature(geometry) -> Feature (PRD D1).
        "feature" => Type::Feature,
        _ => return None,
    })
}

/// The set of face-producing topology-selector names: calling one returns a
/// `List<Geometry>` of **surface** sub-handles.
///
/// This is the Surface-yielding subset of [`GEOMETRY_TOPOLOGY_SELECTOR_NAMES`]
/// (edges / edges_by_length / edges_parallel_to / edges_at_height / shared_edges
/// are excluded — they yield curve sub-handles). Used by the structural surface
/// detector in [`geometry_query_arg_aware_result_type`].
///
/// **Invariant:** every entry here MUST also appear in
/// `GEOMETRY_TOPOLOGY_SELECTOR_NAMES`; the converse need not hold (the curve
/// selectors are legitimately absent). Structurally enforced by the
/// `face_producing_selector_names_is_subset_of_geometry_topology_selector_names`
/// test.
const FACE_PRODUCING_SELECTOR_NAMES: &[&str] = &[
    "faces",
    "faces_by_area",
    "faces_by_normal",
    "adjacent_faces",
];

/// Returns `true` iff `arg.kind` is an `IndexAccess` whose `object` resolves to
/// a `FunctionCall` whose `function.name` is in [`FACE_PRODUCING_SELECTOR_NAMES`].
///
/// Structural surface detection — mirrors the `math_fn_result_type` precedent
/// of inspecting the COMPILED-ARG STRUCTURE rather than the undifferentiated
/// first-arg type (which would be `Type::Geometry` for both faces and edges
/// after index access, offering no discrimination). Called by
/// [`geometry_query_arg_aware_result_type`].
///
/// **Two object shapes (task 4118 γ).** After step-12 inserts the
/// `Selector → List<Geometry>` coercion, a re-typed face selector is wrapped in
/// a `ResolveSelector` coercion node between the `IndexAccess` object and the
/// selector `FunctionCall`:
/// `IndexAccess{ object: ResolveSelector{ FunctionCall{faces} } }`. The detector
/// unwraps that node to reach the inner `FunctionCall`. Still-`List<Geometry>`
/// selectors (e.g. `adjacent_faces`, which has no `Selector` re-typing and so no
/// coercion) keep the bare `IndexAccess{ FunctionCall }` shape, handled by the
/// fallback that inspects `object` directly.
fn is_surface_producing_arg(arg: &reify_ir::CompiledExpr) -> bool {
    use reify_ir::CompiledExprKind;
    let CompiledExprKind::IndexAccess { object, .. } = &arg.kind else {
        return false;
    };
    // Unwrap a ResolveSelector coercion node (re-typed face selectors); else
    // inspect the object directly (still-List selectors like adjacent_faces).
    let inner = match &object.kind {
        CompiledExprKind::ResolveSelector { selector } => selector.as_ref(),
        _ => object.as_ref(),
    };
    if let CompiledExprKind::FunctionCall { function, .. } = &inner.kind {
        return FACE_PRODUCING_SELECTOR_NAMES.contains(&function.name.as_str());
    }
    false
}

/// Arg-aware return-type override for geometry-query functions.
///
/// Currently handles only the **curvature Surface→Matrix<2,2,Curvature>**
/// overload: when `name == "curvature"` AND the first compiled arg is an
/// inline `faces(...)[i]` form (detected via structural inspection by
/// [`is_surface_producing_arg`]), returns
/// `Some(Type::Matrix{m:2, n:2, quantity:Scalar<Curvature>})`.
///
/// For every other `(name, arg)` combination — including curvature with a
/// let-bound solid, a curve IndexAccess, or no arg at all — returns `None`
/// so the caller falls through to [`geometry_query_result_type`]'s default.
///
/// ## Design — why structural inspection?
///
/// There is no `Type`-level Surface/Curve distinction:
/// `topology_selector_result_type` returns `Type::List(Geometry)` for BOTH
/// `faces()` and `edges()`, so a type-based discriminator would see identical
/// types for surface and curve sub-handles. The structural approach (checking
/// which selector the IndexAccess wraps) is the only available signal at the
/// `CompiledExpr` dispatch point, exactly as `math_fn_result_type` uses
/// `CompiledExprKind::ListLiteral` length rather than the undifferentiated
/// `Type::List` to recover the vector dimension.
///
/// ## Scope boundary
///
/// Only the **inline** `faces(...)[i]` form is detected. A curvature call
/// whose surface arg arrives via a let-binding or parameter (a `ValueRef`)
/// degrades to `Scalar<Curvature>`. Threading `Type::Surface` / `Type::Curve`
/// through the type system is a large cross-cutting change deferred to a
/// future task.
///
/// ## Wiring
///
/// Called in `expr.rs`'s `is_geometry_query` arm via
/// `geometry_query_arg_aware_result_type(name, compiled_args.first())
///     .or_else(|| geometry_query_result_type(name))`;
/// [`geometry_query_result_type`] stays **unchanged** (preserving the
/// maintenance-contract tests that iterate it).
pub(crate) fn geometry_query_arg_aware_result_type(
    name: &str,
    first_arg: Option<&reify_ir::CompiledExpr>,
) -> Option<reify_core::Type> {
    use reify_core::{DimensionVector, Type};
    if name == "curvature" && first_arg.is_some_and(is_surface_producing_arg) {
        Some(Type::Matrix {
            m: 2,
            n: 2,
            quantity: Box::new(Type::Scalar {
                dimension: DimensionVector::CURVATURE,
            }),
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
