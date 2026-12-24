//! Topology selectors: the geometry handle reference, the selector expression tree and the canonical region reference.

use reify_core::hash::ContentHash;
use reify_core::ty::SelectorKind;
use crate::float_identity;
use crate::geometry_id::{FeatureId, Role};

// ── Topology-Selector substrate (task 4116 / α) ────────────────────────────

/// Named reference to a realized geometry handle, carrying only the
/// stable identity fields (realization_ref, upstream_values_hash) plus the
/// ephemeral kernel_handle for convenience.
///
/// `kernel_handle` is **excluded** from [`SelectorValue::content_hash`] and
/// from Value-level equality/ordering (GHR-β §DD: same geometry rebuilt in a
/// new session must compare equal and hash identically).
///
/// ## Equality semantics
///
/// `PartialEq` deliberately excludes `kernel_handle`, matching the
/// content-hash contract.  Use field access (`a.kernel_handle`) if you need
/// to compare ephemeral handles directly.
#[derive(Clone, Debug)]
pub struct GeometryHandleRef {
    pub realization_ref: reify_core::identity::RealizationNodeId,
    pub upstream_values_hash: [u8; 32],
    /// `None` = symbolic/unrealized (eval-path mint, task #4652).
    /// `Some(id)` = live session-scoped kernel handle (build/realize path).
    pub kernel_handle: Option<crate::geometry_id::GeometryHandleId>,
}

impl PartialEq for GeometryHandleRef {
    /// Equality excludes `kernel_handle` (ephemeral, GHR-β §DD).
    fn eq(&self, other: &Self) -> bool {
        self.realization_ref == other.realization_ref
            && self.upstream_values_hash == other.upstream_values_hash
    }
}

impl Eq for GeometryHandleRef {}

/// Query that selects geometry elements from a realized handle (§4.2).
///
/// `Named` / `All` accept any [`SelectorKind`].
/// `ByNormal` / `ByArea` require [`SelectorKind::Face`].
/// `ByLength` / `ByHeight` / `ByParallel` / `BoundaryOfFacesByNormal` /
/// `ByConvexity` require [`SelectorKind::Edge`].
/// `ByRole` requires the kind implied by its [`Role`] (MidSurfaceFace → Face,
/// MidSurfaceEdge → Edge; any other role accepts any kind).
#[derive(Clone, Debug, PartialEq)]
pub enum LeafQuery {
    /// Select by role keyword (top, bottom, start, end, side), resolved
    /// against the body's recorded construction-history attributes; any other
    /// label selects nothing. Accepts any kind. Compute targets also read the
    /// same string by name as an FEA target.
    Named(String),
    /// Select all elements of the target kind.
    All,
    /// Select faces whose outward normal is within `tol_rad` of `dir`.
    ByNormal { dir: [f64; 3], tol_rad: f64 },
    /// Select faces whose area is in `[min_m2, max_m2]` (m²).
    ByArea { min_m2: f64, max_m2: f64 },
    /// Select edges whose length is in `[min_m, max_m]` (m).
    ByLength { min_m: f64, max_m: f64 },
    /// Select edges whose centroid z-coordinate is within `tol_m` of `z_m`.
    ByHeight { z_m: f64, tol_m: f64 },
    /// Select edges parallel to `axis` within `tol_rad`.
    ByParallel { axis: [f64; 3], tol_rad: f64 },
    /// Select the edges bounding the region of faces whose outward normal is
    /// within `tol_rad` of `dir` (task 5202: `top_edges` / `bottom_edges`):
    /// every edge with an ancestor face in that region, unless it has two or
    /// more ancestors and all lie in the region (it is then interior to it).
    BoundaryOfFacesByNormal { dir: [f64; 3], tol_rad: f64 },
    /// Select the edges of a solid whose dihedral class is `convexity`
    /// (task 5202: `convex_edges` / `concave_edges`). Edges whose two faces
    /// meet within `tol_rad` of tangent belong to neither class.
    ByConvexity { convexity: EdgeConvexity, tol_rad: f64 },
    /// Select elements carrying a derived-geometry [`Role`] attribute in the
    /// realized body's `TopologyAttributeTable` (task 4536). The motivating
    /// case is `mid_surface(body)` → `ByRole(Role::MidSurfaceFace)`, which
    /// resolves to the shell-extract mid-surface faces. Unlike the kernel-query
    /// leaves, resolution reads the attribute table (no kernel call), since the
    /// synthetic mid-surface ids are not enumerable via `extract_faces`.
    ByRole(Role),
    // ── Task 3523: selector_vocabulary_v2 leaf predicates ──────────────────
    /// Select elements whose face-normal / edge-tangent is within `tol_rad`
    /// of perpendicular to `axis`.  Kind-AGNOSTIC (`required_kind() == None`):
    /// resolution dispatches on the selector's kind — Face →
    /// `faces_perpendicular_to`, Edge → `edges_perpendicular_to` — mirroring
    /// the shared-dispatch behaviour of [`LeafQuery::All`].
    ByPerpendicular { axis: [f64; 3], tol_rad: f64 },
    /// Select faces whose underlying surface is of the given kind (Plane,
    /// Cylinder, …).  Requires [`SelectorKind::Face`].
    BySurfaceKind(crate::geometry_id::FaceSurfaceKind),
    /// Select edges whose underlying curve is of the given kind (Line,
    /// Circle, …).  Requires [`SelectorKind::Edge`].
    ByCurveKind(crate::geometry_id::EdgeCurveKind),
    /// Select the element(s) extreme along an axis by AABB bound.  Kind-agnostic
    /// (`required_kind() == None`) so a future `edges_extremal_by_*` reuses the
    /// variant: resolution extracts sub-shapes of the selector's kind, then
    /// filters. `axis_index` is 0/1/2 (X/Y/Z) and `max` selects the Max (true)
    /// or Min (false) sense — both stored kind-neutrally because reify-ir cannot
    /// reference reify-eval's `Axis`/`ExtremalSense`.
    ByExtremalBbox { axis_index: u8, max: bool, tol_m: f64 },
    /// Select the element(s) extreme along an axis by centroid coordinate.
    /// Same kind-agnostic / `axis_index`+`max` encoding as [`Self::ByExtremalBbox`].
    ByExtremalCentroid { axis_index: u8, max: bool, tol_m: f64 },
    // ── Task 4831 (P3β): feature-provenance region-reference leaves ────────
    /// Select the **faces created by** the feature identified by `FeatureId`
    /// — i.e. `TopologyAttributeTable` entries whose `feature_id` equals the
    /// given id (`created_by_feature(solid, f)`, naming-convergence PRD
    /// `docs/prds/naming-convergence/P3-feature-provenance-query-surface.md`
    /// §β/D2). Requires [`SelectorKind::Face`] (D2: Face-only, not
    /// kind-parametric — see the deferred-extension note below).
    ///
    /// **Deferred extension (breadcrumb, PRD §3 D2 + P0 OQ#4):** a
    /// kind-parametric variant (`Selector(Edge)`/`Selector(Vertex)`
    /// provenance, e.g. edges/vertices created by a feature) is a candidate
    /// future extension, scoped out of the P3 charter which ships only the
    /// `Selector(Face)` surface. The attribute-table seeding already records
    /// per-edge and per-vertex `feature_id` (data-ready) — only the selector
    /// surface (a new `LeafQuery` variant + `required_kind` arm) is deferred.
    CreatedByFeature(FeatureId),
    /// Select the **faces split by** the feature identified by `FeatureId`
    /// — i.e. `TopologyAttributeTable` entries whose `mod_history` contains a
    /// [`crate::geometry_id::ModEntry`] with `splitting_feature_id` equal to the
    /// given id (`split_by_feature(solid, f)`, PRD §β/D2). Requires
    /// [`SelectorKind::Face`] — same D2 Face-only discipline and deferred
    /// kind-parametric extension as [`Self::CreatedByFeature`].
    SplitByFeature(FeatureId),
}

/// Dihedral class of an edge between two faces of a solid (task 5202):
/// convex where the solid's interior angle at the edge is below π, concave
/// where it is above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeConvexity {
    Convex,
    Concave,
}

impl EdgeConvexity {
    /// Frozen content-hash byte — an explicit per-variant discriminant, never
    /// derived from `Debug` or declaration order, so a rename cannot change a
    /// cached selector's hash (same contract as `Role::content_hash_bytes`).
    fn content_hash_byte(self) -> u8 {
        match self {
            EdgeConvexity::Convex => 0,
            EdgeConvexity::Concave => 1,
        }
    }
}

impl LeafQuery {
    /// The [`SelectorKind`] this query requires, or `None` if it accepts any kind.
    pub fn required_kind(&self) -> Option<SelectorKind> {
        match self {
            // Task 3523: BySurfaceKind is Face-only; ByCurveKind is Edge-only.
            LeafQuery::ByNormal { .. }
            | LeafQuery::ByArea { .. }
            | LeafQuery::BySurfaceKind(_) => Some(SelectorKind::Face),
            LeafQuery::ByLength { .. }
            | LeafQuery::ByHeight { .. }
            | LeafQuery::ByParallel { .. }
            | LeafQuery::BoundaryOfFacesByNormal { .. }
            | LeafQuery::ByConvexity { .. }
            | LeafQuery::ByCurveKind(_) => Some(SelectorKind::Edge),
            // Attribute-role leaf (task 4536): the role implies the kind so
            // K1 kind-closure rejects e.g. an Edge selector carrying a
            // MidSurfaceFace leaf. Roles without a surfaced selector kind map
            // to None (accept any kind) — keeps the match total without
            // presuming a kind for roles not yet wired to a selector.
            LeafQuery::ByRole(Role::MidSurfaceFace) => Some(SelectorKind::Face),
            LeafQuery::ByRole(Role::MidSurfaceEdge) => Some(SelectorKind::Edge),
            LeafQuery::ByRole(_) => None,
            // Task 3523: ByPerpendicular is shared (resolves per kind); the two
            // extremal variants are kind-agnostic (resolution extracts the
            // selector's kind), so all three accept any kind.
            LeafQuery::Named(_)
            | LeafQuery::All
            | LeafQuery::ByPerpendicular { .. }
            | LeafQuery::ByExtremalBbox { .. }
            | LeafQuery::ByExtremalCentroid { .. } => None,
            // Task 4831 (P3β): provenance leaves are Face-only (PRD §3 D2) —
            // unlike ByRole, both variants require Face unconditionally since
            // they carry no kind-implying payload (a bare FeatureId).
            LeafQuery::CreatedByFeature(_) | LeafQuery::SplitByFeature(_) => {
                Some(SelectorKind::Face)
            }
        }
    }
}

/// Tree-shaped selector node composing geometry queries.
#[derive(Clone, Debug, PartialEq)]
pub enum SelectorNode {
    Leaf {
        target: GeometryHandleRef,
        query: LeafQuery,
    },
    Union(Vec<SelectorValue>),
    Intersect(Vec<SelectorValue>),
    Difference(Box<SelectorValue>, Box<SelectorValue>),
}

/// The canonical **region reference** — a representation-independent,
/// content-hash-stable, deferred query spec resolved per-kernel at solve time
/// (PRD §4/D1, naming-convergence P0α).
///
/// See [`RegionRef`] for the canonical alias exposed at the crate root.
///
/// ## PRD §4 invariants carried by this type
///
/// * **Invariant 1 (representation-independence):** two `SelectorValue`s whose
///   [`GeometryHandleRef`]s differ only in the ephemeral `kernel_handle` field
///   compare EQUAL and share the same [`content_hash()`](Self::content_hash).
///   The kernel handle is resolved at solve time and excluded from identity
///   (GHR-β §DD).
/// * **Invariant 2 (dimensionality-not-topology):** the [`SelectorKind`]
///   encodes manifold dimensionality (0/1/2/3-manifold), NOT a B-rep
///   TopAbs_* noun.  See [`SelectorKind`] and PRD §3/D2.
///
/// ## Equality semantics
///
/// `PartialEq` delegates to [`content_hash`](Self::content_hash) so that
/// `sv_a == sv_b` is always consistent with
/// `Value::Selector(sv_a) == Value::Selector(sv_b)`.
/// This means:
/// * `kernel_handle` is excluded (ephemeral, GHR-β §DD).
/// * `Union`/`Intersect` children are order-independent (commutative sets;
///   hashed after sorting — see `compute_content_hash`).
/// * NaN-bearing float fields compare reflexively (NaN-canonicalized).
///
/// The content hash is computed once at construction time and cached, giving
/// O(1) equality and ordering comparisons.
#[derive(Clone)]
pub struct SelectorValue {
    pub kind: SelectorKind,
    pub node: SelectorNode,
    /// Cached content hash, computed eagerly in every constructor.
    /// Never construct this field manually — always go through the public
    /// constructors (`leaf`, `union`, `intersect`, `difference`) so the hash
    /// stays in sync with `kind` and `node`.
    hash: ContentHash,
}

/// Canonical alias for the region reference — the concrete Rust type that
/// represents a **region reference** in the Reify IR layer (PRD §4/D1,
/// naming-convergence P0α).
///
/// A `RegionRef` is a representation-independent, content-hash-stable, deferred
/// query spec resolved per-kernel at solve time.  It carries two invariants:
///
/// * **Invariant 1 (representation-independence):** two `RegionRef`s whose
///   geometry-handle refs differ only in the ephemeral `kernel_handle` field
///   compare EQUAL (kernel_handle excluded from `content_hash`, GHR-β §DD).
/// * **Invariant 2 (dimensionality-not-topology):** the [`SelectorKind`]
///   inside encodes manifold dimensionality (0/1/2/3-manifold), NOT a B-rep
///   TopAbs_* noun (PRD §3/D2).
///
/// ## DEFERRED alternatives (PRD §3/§4)
///
/// * **new-Region-supertype (REJECTED):** a parallel `Region` type was
///   considered as the canonical region-reference name.  Rejected because
///   `Selector`/`SelectorValue` is already content-hash-stable,
///   kernel-handle-excluded, and representation-independent — a new type
///   would force migrating every consumer for zero semantic gain (PRD §3 D1).
///   See also `SelectorKind` breadcrumb for the "banish-to-kernel-layer"
///   alternative (in `reify-core/src/ty.rs`, PRD §3 D2).
///
/// Exposed flat at the crate root as `reify_ir::RegionRef`; also accessible
/// as `reify_ir::value::RegionRef`.
pub type RegionRef = SelectorValue;

impl std::fmt::Debug for SelectorValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Omit `hash` from Debug output — it's a derived cache field, not
        // part of the logical identity.
        f.debug_struct("SelectorValue")
            .field("kind", &self.kind)
            .field("node", &self.node)
            .finish()
    }
}

impl PartialEq for SelectorValue {
    /// Equality goes through `content_hash` so kernel_handle, NaN, and
    /// child ordering are all handled consistently with `Value::Selector`
    /// equality and `SelectorValue::content_hash`.
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
    }
}

impl Eq for SelectorValue {}

impl SelectorValue {
    /// Construct a leaf selector.
    ///
    /// Fails with [`SelectorError::KindMismatch`] when
    /// `query.required_kind() == Some(k) && k != kind`.
    pub fn leaf(
        kind: SelectorKind,
        target: GeometryHandleRef,
        query: LeafQuery,
    ) -> Result<Self, SelectorError> {
        if let Some(required) = query.required_kind()
            && required != kind
        {
            return Err(SelectorError::KindMismatch {
                expected: required,
                found: kind,
            });
        }
        let node = SelectorNode::Leaf { target, query };
        let hash = Self::compute_content_hash(kind, &node);
        Ok(Self { kind, node, hash })
    }

    /// Construct a union of same-kind selectors.
    ///
    /// Fails with [`SelectorError::EmptyComposition`] if `children` is empty,
    /// or [`SelectorError::KindMismatch`] if any child has a different kind.
    pub fn union(children: Vec<SelectorValue>) -> Result<Self, SelectorError> {
        let kind = Self::check_composition(&children)?;
        let node = SelectorNode::Union(children);
        let hash = Self::compute_content_hash(kind, &node);
        Ok(Self { kind, node, hash })
    }

    /// Construct an intersection of same-kind selectors.
    ///
    /// Fails with [`SelectorError::EmptyComposition`] if `children` is empty,
    /// or [`SelectorError::KindMismatch`] if any child has a different kind.
    pub fn intersect(children: Vec<SelectorValue>) -> Result<Self, SelectorError> {
        let kind = Self::check_composition(&children)?;
        let node = SelectorNode::Intersect(children);
        let hash = Self::compute_content_hash(kind, &node);
        Ok(Self { kind, node, hash })
    }

    /// Construct a difference of two same-kind selectors.
    ///
    /// Fails with [`SelectorError::KindMismatch`] if `a.kind != b.kind`.
    pub fn difference(a: SelectorValue, b: SelectorValue) -> Result<Self, SelectorError> {
        if a.kind != b.kind {
            return Err(SelectorError::KindMismatch {
                expected: a.kind,
                found: b.kind,
            });
        }
        let kind = a.kind;
        let node = SelectorNode::Difference(Box::new(a), Box::new(b));
        let hash = Self::compute_content_hash(kind, &node);
        Ok(Self { kind, node, hash })
    }

    /// Validate that `children` is non-empty and all share the same kind.
    fn check_composition(children: &[SelectorValue]) -> Result<SelectorKind, SelectorError> {
        let first = children.first().ok_or(SelectorError::EmptyComposition)?;
        let kind = first.kind;
        for child in children.iter().skip(1) {
            if child.kind != kind {
                return Err(SelectorError::KindMismatch {
                    expected: kind,
                    found: child.kind,
                });
            }
        }
        Ok(kind)
    }

    /// Return the cached content hash for this selector.
    ///
    /// Computed once at construction time (O(direct children)); O(1) after
    /// that, making equality and ordering comparisons on `Value::Selector`
    /// values O(1) as well.
    ///
    /// Tag 30 (after AffineMap=29).  All f64 fields are NaN-canonicalized.
    /// `kernel_handle` inside leaf targets is excluded (GHR-β §DD).
    /// `Union`/`Intersect` child hashes are sorted before combining so
    /// commutative compositions always produce the same hash regardless of
    /// child order.
    pub fn content_hash(&self) -> ContentHash {
        self.hash
    }

    /// Compute the content hash from a `(kind, node)` pair.
    ///
    /// Called once from each constructor to populate `Self::hash`.
    /// `Union`/`Intersect` children are sorted by their own hash values so
    /// that the two operations are recognised as commutative set operations.
    fn compute_content_hash(kind: SelectorKind, node: &SelectorNode) -> ContentHash {
        // Task 3523: explicit FROZEN per-variant byte discriminants for the
        // FaceSurfaceKind / EdgeCurveKind enums embedded in BySurfaceKind /
        // ByCurveKind. As with `Role::content_hash_bytes` (reviewer suggestion 4
        // on task 4536), the byte is an explicit frozen mapping — NOT the derived
        // `Debug`/`as`-cast discriminant — so reordering or renaming an enum
        // variant cannot silently change a cached selector's content hash.
        fn surface_kind_byte(k: crate::geometry_id::FaceSurfaceKind) -> u8 {
            use crate::geometry_id::FaceSurfaceKind as K;
            match k {
                K::Plane => 0,
                K::Cylinder => 1,
                K::Cone => 2,
                K::Sphere => 3,
                K::Torus => 4,
                K::BezierSurface => 5,
                K::BSplineSurface => 6,
                K::OffsetSurface => 7,
                K::Other => 8,
            }
        }
        fn curve_kind_byte(k: crate::geometry_id::EdgeCurveKind) -> u8 {
            use crate::geometry_id::EdgeCurveKind as K;
            match k {
                K::Line => 0,
                K::Circle => 1,
                K::Ellipse => 2,
                K::Hyperbola => 3,
                K::Parabola => 4,
                K::BezierCurve => 5,
                K::BSplineCurve => 6,
                K::OffsetCurve => 7,
                K::Other => 8,
            }
        }

        fn hash_query(q: &LeafQuery) -> ContentHash {
            match q {
                LeafQuery::Named(s) => ContentHash::of(&[0u8]).combine(ContentHash::of_str(s)),
                LeafQuery::All => ContentHash::of(&[1u8]),
                LeafQuery::ByNormal { dir, tol_rad } => {
                    let mut buf = [0u8; 33]; // 1 + 4×8
                    buf[0] = 2;
                    buf[1..9].copy_from_slice(&float_identity::bits(dir[0]).to_le_bytes());
                    buf[9..17].copy_from_slice(&float_identity::bits(dir[1]).to_le_bytes());
                    buf[17..25].copy_from_slice(&float_identity::bits(dir[2]).to_le_bytes());
                    buf[25..33].copy_from_slice(&float_identity::bits(*tol_rad).to_le_bytes());
                    ContentHash::of(&buf)
                }
                LeafQuery::ByArea { min_m2, max_m2 } => {
                    let mut buf = [0u8; 17]; // 1 + 2×8
                    buf[0] = 3;
                    buf[1..9].copy_from_slice(&float_identity::bits(*min_m2).to_le_bytes());
                    buf[9..17].copy_from_slice(&float_identity::bits(*max_m2).to_le_bytes());
                    ContentHash::of(&buf)
                }
                LeafQuery::ByLength { min_m, max_m } => {
                    let mut buf = [0u8; 17]; // 1 + 2×8
                    buf[0] = 4;
                    buf[1..9].copy_from_slice(&float_identity::bits(*min_m).to_le_bytes());
                    buf[9..17].copy_from_slice(&float_identity::bits(*max_m).to_le_bytes());
                    ContentHash::of(&buf)
                }
                LeafQuery::ByHeight { z_m, tol_m } => {
                    let mut buf = [0u8; 17]; // 1 + 2×8
                    buf[0] = 5;
                    buf[1..9].copy_from_slice(&float_identity::bits(*z_m).to_le_bytes());
                    buf[9..17].copy_from_slice(&float_identity::bits(*tol_m).to_le_bytes());
                    ContentHash::of(&buf)
                }
                LeafQuery::ByParallel { axis, tol_rad } => {
                    let mut buf = [0u8; 33]; // 1 + 4×8
                    buf[0] = 6;
                    buf[1..9].copy_from_slice(&float_identity::bits(axis[0]).to_le_bytes());
                    buf[9..17].copy_from_slice(&float_identity::bits(axis[1]).to_le_bytes());
                    buf[17..25].copy_from_slice(&float_identity::bits(axis[2]).to_le_bytes());
                    buf[25..33].copy_from_slice(&float_identity::bits(*tol_rad).to_le_bytes());
                    ContentHash::of(&buf)
                }
                // Task 4536: fresh tag byte 7 (0–6 already taken by the leaves
                // above). The role is encoded via `Role::content_hash_bytes()`
                // — an explicit, frozen per-variant byte discriminant (NOT the
                // derived `Debug` string), so renaming a `Role` variant cannot
                // silently change a cached selector's content hash. See the
                // INVARIANT on `Role::content_hash_bytes` (reviewer suggestion 4).
                LeafQuery::ByRole(role) => {
                    ContentHash::of(&[7u8]).combine(ContentHash::of(&role.content_hash_bytes()))
                }
                // Task 3523: fresh tag bytes 8–12 (0–7 already taken above).
                LeafQuery::ByPerpendicular { axis, tol_rad } => {
                    let mut buf = [0u8; 33]; // 1 + 4×8
                    buf[0] = 8;
                    buf[1..9].copy_from_slice(&float_identity::bits(axis[0]).to_le_bytes());
                    buf[9..17].copy_from_slice(&float_identity::bits(axis[1]).to_le_bytes());
                    buf[17..25].copy_from_slice(&float_identity::bits(axis[2]).to_le_bytes());
                    buf[25..33].copy_from_slice(&float_identity::bits(*tol_rad).to_le_bytes());
                    ContentHash::of(&buf)
                }
                LeafQuery::BySurfaceKind(k) => {
                    ContentHash::of(&[9u8, surface_kind_byte(*k)])
                }
                LeafQuery::ByCurveKind(k) => {
                    ContentHash::of(&[10u8, curve_kind_byte(*k)])
                }
                LeafQuery::ByExtremalBbox { axis_index, max, tol_m } => {
                    let mut buf = [0u8; 11]; // 1 + 1 + 1 + 8
                    buf[0] = 11;
                    buf[1] = *axis_index;
                    buf[2] = *max as u8;
                    buf[3..11].copy_from_slice(&float_identity::bits(*tol_m).to_le_bytes());
                    ContentHash::of(&buf)
                }
                LeafQuery::ByExtremalCentroid { axis_index, max, tol_m } => {
                    let mut buf = [0u8; 11]; // 1 + 1 + 1 + 8
                    buf[0] = 12;
                    buf[1] = *axis_index;
                    buf[2] = *max as u8;
                    buf[3..11].copy_from_slice(&float_identity::bits(*tol_m).to_le_bytes());
                    ContentHash::of(&buf)
                }
                // Task 4831 (P3β): fresh tag bytes 13–14 (0–12 already taken
                // above). FROZEN — never renumber. The FeatureId is encoded
                // via its own frozen `content_hash_bytes()` (NOT the
                // Debug/Display string), mirroring the ByRole
                // `[7u8] + role.content_hash_bytes()` precedent above, so a
                // FeatureId variant rename cannot silently change a cached
                // selector's content hash.
                LeafQuery::CreatedByFeature(fid) => {
                    ContentHash::of(&[13u8]).combine(ContentHash::of(&fid.content_hash_bytes()))
                }
                LeafQuery::SplitByFeature(fid) => {
                    ContentHash::of(&[14u8]).combine(ContentHash::of(&fid.content_hash_bytes()))
                }
                // Task 5202: fresh tag byte 15 (0–14 taken above). FROZEN —
                // never renumber. Same payload layout as ByParallel.
                LeafQuery::BoundaryOfFacesByNormal { dir, tol_rad } => {
                    let mut buf = [0u8; 33]; // 1 + 4×8
                    buf[0] = 15;
                    buf[1..9].copy_from_slice(&float_identity::bits(dir[0]).to_le_bytes());
                    buf[9..17].copy_from_slice(&float_identity::bits(dir[1]).to_le_bytes());
                    buf[17..25].copy_from_slice(&float_identity::bits(dir[2]).to_le_bytes());
                    buf[25..33].copy_from_slice(&float_identity::bits(*tol_rad).to_le_bytes());
                    ContentHash::of(&buf)
                }
                // Task 5202: fresh tag byte 16. FROZEN — never renumber.
                LeafQuery::ByConvexity { convexity, tol_rad } => {
                    let mut buf = [0u8; 10]; // 1 + 1 + 8
                    buf[0] = 16;
                    buf[1] = convexity.content_hash_byte();
                    buf[2..10].copy_from_slice(&float_identity::bits(*tol_rad).to_le_bytes());
                    ContentHash::of(&buf)
                }
            }
        }

        fn hash_ghr(ghr: &GeometryHandleRef) -> ContentHash {
            // kernel_handle excluded (ephemeral, GHR-β §DD).
            ContentHash::of_str(&ghr.realization_ref.entity)
                .combine(ContentHash::of(&ghr.realization_ref.index.to_le_bytes()))
                .combine(ContentHash::of(&ghr.upstream_values_hash))
        }

        fn hash_node(node: &SelectorNode) -> ContentHash {
            match node {
                SelectorNode::Leaf { target, query } => ContentHash::of(&[0u8])
                    .combine(hash_ghr(target))
                    .combine(hash_query(query)),
                SelectorNode::Union(children) => {
                    // Sort child hashes before combining: Union is a commutative
                    // set operation, so union(vec![a,b]) == union(vec![b,a]).
                    let mut child_hashes: Vec<u128> =
                        children.iter().map(|c| c.content_hash().0).collect();
                    child_hashes.sort_unstable();
                    let mut h = ContentHash::of(&[1u8]);
                    h = h.combine(ContentHash::of(&(children.len() as u64).to_le_bytes()));
                    for ch in child_hashes {
                        h = h.combine(ContentHash(ch));
                    }
                    h
                }
                SelectorNode::Intersect(children) => {
                    // Same canonicalization as Union: Intersect is also commutative.
                    let mut child_hashes: Vec<u128> =
                        children.iter().map(|c| c.content_hash().0).collect();
                    child_hashes.sort_unstable();
                    let mut h = ContentHash::of(&[2u8]);
                    h = h.combine(ContentHash::of(&(children.len() as u64).to_le_bytes()));
                    for ch in child_hashes {
                        h = h.combine(ContentHash(ch));
                    }
                    h
                }
                SelectorNode::Difference(a, b) => ContentHash::of(&[3u8])
                    .combine(a.content_hash())
                    .combine(b.content_hash()),
            }
        }

        let kind_byte: u8 = match kind {
            SelectorKind::Face => 0,
            SelectorKind::Edge => 1,
            SelectorKind::Body => 2,
            // Vertex uses 3 (fresh, distinct discriminant; 0/1/2 are frozen)
            SelectorKind::Vertex => 3,
        };
        // tag=30
        ContentHash::of(&[30, kind_byte]).combine(hash_node(node))
    }
}

/// Errors from K1 (kind-closure) constructor validation.
#[derive(Clone, Debug, PartialEq)]
pub enum SelectorError {
    /// The query requires `expected` but the selector has kind `found`.
    KindMismatch { expected: SelectorKind, found: SelectorKind },
    /// Union/Intersect was called with an empty children list.
    EmptyComposition,
}

impl std::fmt::Display for SelectorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SelectorError::KindMismatch { expected, found } => {
                write!(f, "selector kind mismatch: expected {expected}, found {found}")
            }
            SelectorError::EmptyComposition => {
                write!(f, "union/intersect requires at least one child selector")
            }
        }
    }
}

impl std::error::Error for SelectorError {}

#[cfg(test)]
mod tests;
