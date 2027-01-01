//! The runtime `Value` enum, its structure-instance payload and `ValueMap`, with their constructors and accessors.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use reify_core::diagnostics::SourceSpan;
use reify_core::dimension::DimensionVector;
use reify_core::identity::ValueCellId;

use crate::direction::UnitVec3;
use crate::expr::CompiledExpr;
use crate::geometry_id::FeatureId;
use crate::persistent::PersistentMap;
use crate::structure_type_id::StructureTypeId;

use super::sampled_field::SampledField;
use super::geometry_description::GeometryDescription;
use super::selector::{GeometryHandleRef, SelectorValue};

/// The source kind of a field value at runtime.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FieldSourceKind {
    Analytical,
    Sampled,
    Composed,
    Imported,
    /// A field produced by the language-level `gradient()` operator, yielding
    /// the gradient of a parent scalar (or vector) field.  The stored `lambda`
    /// in the associated `Value::Field` holds the original source field; see
    /// `Value::Field.lambda` for the storage-layout contract.
    Gradient,
    /// A field produced by the language-level `divergence()` operator, yielding
    /// the divergence of a parent vector field.  The stored `lambda` in the
    /// associated `Value::Field` holds the original source field; see
    /// `Value::Field.lambda` for the storage-layout contract.
    Divergence,
    /// A field produced by the language-level `curl()` operator, yielding
    /// the curl of a parent vector field.  The stored `lambda` in the
    /// associated `Value::Field` holds the original source field; see
    /// `Value::Field.lambda` for the storage-layout contract.
    Curl,
    /// A field produced by the language-level `laplacian()` operator, yielding
    /// the Laplacian of a parent scalar field.  The stored `lambda` in the
    /// associated `Value::Field` holds the original source field; see
    /// `Value::Field.lambda` for the storage-layout contract.
    Laplacian,
    /// A field produced by the language-level `von_mises()` operator, yielding
    /// the von Mises stress of a parent tensor field.  The stored `lambda` in
    /// the associated `Value::Field` holds the original source field; see
    /// `Value::Field.lambda` for the storage-layout contract.
    VonMises,
    /// A field produced by the language-level `principal_stresses()` operator,
    /// yielding the principal stresses of a parent tensor field.  The stored
    /// `lambda` in the associated `Value::Field` holds the original source
    /// field; see `Value::Field.lambda` for the storage-layout contract.
    PrincipalStresses,
    /// A field produced by the language-level `max_shear()` operator, yielding
    /// the maximum shear stress of a parent tensor field.  The stored `lambda`
    /// in the associated `Value::Field` holds the original source field; see
    /// `Value::Field.lambda` for the storage-layout contract.
    MaxShear,
    /// A field produced by the language-level `safety_factor()` operator,
    /// yielding the safety factor of a parent tensor field with respect to a
    /// yield value.  The stored `lambda` in the associated `Value::Field` is a
    /// `Value::List` containing `[original_field, yield_val]`; see
    /// `Value::Field.lambda` for the storage-layout contract.
    SafetyFactor,
    /// A field produced by the language-level `restrict()` operator, confining
    /// sampling to a geometric region.  The stored `lambda` in the associated
    /// `Value::Field` is a `Value::List` containing `[inner_field, region]`
    /// where `inner_field` is sampled for points inside `region` and
    /// `Value::Undef` is returned for points outside.
    ///
    /// **α scaffold (task 4219)**: the `sample` dispatch returns `Value::Undef`
    /// unconditionally pending the OCCT point-in-region containment hook.
    /// Task δ implements `contains(region, point)` and changes the behaviour to
    /// `inside → sample_field_at(inner_field, at)` / `outside → Value::Undef`.
    Restricted,
    /// A heterogeneous FDM as-printed material field
    /// (`Field<Point3<Length>, AnisotropicMaterial>`) produced by the R-fast
    /// `fdm::as_printed_material_r_fast` ComputeNode (task δ).
    ///
    /// A structure codomain (`AnisotropicMaterial`) cannot be produced from a
    /// DSL-authored field lambda (those evaluate in a restricted scalar-only
    /// scope) nor stored in a `Value::SampledField` (its `data` is `Vec<f64>`,
    /// numeric-only), so this field is Rust-constructed with custom sample
    /// dispatch in `reify-expr::sample_field_at` — exactly mirroring the
    /// `Restricted`/`SafetyFactor`/`Composed` "data-in-lambda-slot + Rust
    /// dispatch" precedent.
    ///
    /// The stored `lambda` in the associated `Value::Field` is a `Value::List`
    /// holding the per-zone data needed to classify+select at sample time:
    /// `[aabb_min, aabb_max, params, cos_threshold, mat_wall, mat_skin,
    /// mat_infill]` (see `Value::Field.lambda` for the storage-layout
    /// contract). Sampling reconstructs the γ `AxisAlignedBox`/
    /// `ZoneProcessParams`, classifies the query point into Wall/Skin/Infill,
    /// and returns the matching precomputed `AnisotropicMaterial` value.
    ///
    /// Opaque to differential / reduction operators (gradient, divergence,
    /// extremum, …): like `Sampled`/`Restricted`, those degrade to
    /// `Value::Undef` for this kind.
    AsPrintedZones,
}

/// Runtime values in Reify (M1 subset).
#[derive(Debug, Clone)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Real(f64),
    String(String),
    /// Dimensioned scalar: value in SI base units, with dimension.
    Scalar {
        si_value: f64,
        dimension: DimensionVector,
    },
    /// Enum variant value: type_name::variant with optional named-field payload.
    ///
    /// `payload` is empty for bare (unit) variants (INV-5: empty payload adds
    /// ZERO bytes to content_hash / eq / ord, preserving byte-for-byte
    /// compatibility with existing persisted hashes).  Named-field payloads
    /// are folded sorted-by-field-name (mirroring `Value::StructureInstance`).
    /// Populated by δ/ε; γ always constructs empty payload via `enum_unit()`.
    Enum {
        type_name: String,
        variant: String,
        /// Named-field payload.  Empty for bare variants (INV-5).
        payload: Vec<(String, Value)>,
    },
    /// Ordered list of values.
    List(Vec<Value>),
    /// Ordered set of unique values.
    ///
    /// Iteration order is governed by `impl Ord for Value`. Float-bearing variants
    /// (`Value::Real`, `Value::Scalar`, `Value::Complex`, `Value::Orientation`)
    /// use [`f64::total_cmp`], which places NaN strictly after `+∞`, `-0.0` before
    /// `+0.0`, and negatives mathematically below positives — the full IEEE 754
    /// totalOrder. See the *Float ordering strategy* comment block at the top of
    /// this module for the rationale (total_cmp vs. to_bits) and migration guidance.
    ///
    /// **Breaking-change warning:** any modification to `impl Ord for Value`
    /// invalidates the iteration order of every persisted or cached
    /// `BTreeSet<Value>` containing float-bearing elements. Consult the *Float
    /// ordering strategy* migration note before changing `Ord`.
    ///
    /// Because `content_hash()` folds over the `BTreeSet` iteration order,
    /// iteration-order stability is also a content-addressing invariant: any `Ord`
    /// change silently shifts `content_hash` for sets containing floats.
    ///
    /// # Example: round-trip preserves iteration order and content hash
    ///
    /// ```rust
    /// use std::collections::BTreeSet;
    /// use reify_ir::Value;
    ///
    /// // Construct a Value::Set containing all float boundary values.
    /// let boundary = [f64::NEG_INFINITY, -1.0_f64, -0.0_f64, 0.0_f64, 1.0_f64, f64::INFINITY, f64::NAN];
    /// let inner: BTreeSet<Value> = boundary.iter().map(|&v| Value::Real(v)).collect();
    /// let original = Value::Set(inner);
    /// let original_hash = original.content_hash();
    ///
    /// // Collect the iteration sequence, rebuild from it — order and hash must be stable.
    /// let seq: Vec<Value> = if let Value::Set(ref s) = original {
    ///     s.iter().cloned().collect()
    /// } else { unreachable!() };
    /// let rebuilt = Value::Set(seq.into_iter().collect());
    ///
    /// assert_eq!(rebuilt, original);
    /// assert_eq!(rebuilt.content_hash(), original_hash);
    /// ```
    Set(BTreeSet<Value>),
    /// Ordered map from values to values.
    ///
    /// Key iteration order follows `impl Ord for Value`. Float-bearing key variants
    /// (`Value::Real`, `Value::Scalar`, `Value::Complex`, `Value::Orientation`)
    /// use [`f64::total_cmp`], so NaN sorts strictly after `+∞`, `-0.0` before
    /// `+0.0`, and negatives mathematically below positives — IEEE 754 totalOrder.
    /// See the *Float ordering strategy* comment block at the top of this module
    /// for the rationale and migration guidance.
    ///
    /// **Breaking-change warning:** any modification to `impl Ord for Value`
    /// invalidates the key iteration order of every persisted or cached
    /// `BTreeMap<Value, _>` containing float-bearing keys. Consult the *Float
    /// ordering strategy* migration note before changing `Ord`.
    ///
    /// Because `content_hash()` folds over the `BTreeMap` key iteration order,
    /// key-ordering stability is also a content-addressing invariant: any `Ord`
    /// change silently shifts `content_hash` for maps with float-bearing keys.
    ///
    /// # Example: round-trip preserves key iteration order and content hash
    ///
    /// ```rust
    /// use std::collections::BTreeMap;
    /// use reify_ir::Value;
    ///
    /// // Construct a Value::Map keyed by all float boundary values.
    /// let boundary = [f64::NEG_INFINITY, -1.0_f64, -0.0_f64, 0.0_f64, 1.0_f64, f64::INFINITY, f64::NAN];
    /// let inner: BTreeMap<Value, Value> = boundary
    ///     .iter()
    ///     .enumerate()
    ///     .map(|(i, &v)| (Value::Real(v), Value::Int(i as i64)))
    ///     .collect();
    /// let original = Value::Map(inner);
    /// let original_hash = original.content_hash();
    ///
    /// // Collect (key, value) pairs, rebuild from them — key order and hash must be stable.
    /// let pairs: Vec<(Value, Value)> = if let Value::Map(ref m) = original {
    ///     m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    /// } else { unreachable!() };
    /// let rebuilt = Value::Map(pairs.into_iter().collect());
    ///
    /// assert_eq!(rebuilt, original);
    /// assert_eq!(rebuilt.content_hash(), original_hash);
    /// ```
    Map(BTreeMap<Value, Value>),
    /// Optional value: Some(value) or None.
    Option(Option<Box<Value>>),
    /// Field value: a typed domain->codomain mapping with stored lambda/data.
    ///
    /// The `lambda` field stores one of four value kinds depending on `source`;
    /// see the `lambda` field doc for the full mapping.
    ///
    /// # Calling convention for `lambda`
    ///
    /// When `lambda` is a `Value::Lambda`, callers may invoke it with either:
    ///
    /// * **(i) `n` scalar arguments** of the domain's component type, where
    ///   `n` is the domain dimensionality derived from `domain_type`
    ///   (e.g. `Point { n, scalar }` → `n`; `Real` / `Scalar { .. }` → 1), or
    /// * **(ii) a single `Value::Point` argument** holding all `n` coordinates.
    ///
    /// Convention (ii) — the `single_point_param` path — applies when and only
    /// when `lambda.params.len() == 1 && n > 1`; otherwise convention (i)
    /// applies.  The source of `n` is `domain_type`.
    Field {
        domain_type: reify_core::ty::Type,
        codomain_type: reify_core::ty::Type,
        source: FieldSourceKind,
        /// The value stored for this field; valid contents depend on `source`:
        ///
        /// | `source` variant(s)                                                         | stored value         |
        /// |-----------------------------------------------------------------------------|----------------------|
        /// | `Analytical`                                                                | `Value::Lambda`      |
        /// | `Composed` (inline-compose form)                                            | `Value::Lambda`      |
        /// | `Composed` (callable-compose list form, task 4219 §5.2)                    | `Value::List[f, g]` where `f` is the outer field and `g` the inner field; `sample(composed, p) == f(g(p))` |
        /// | `Sampled`                                                                   | `Value::SampledField` (v0.2) |
        /// | `Imported`                                                                  | `Value::Undef`       |
        /// | `Gradient`, `Divergence`, `Curl`, `Laplacian`, `VonMises`, `PrincipalStresses`, `MaxShear` | `Value::Field` (the original source field) |
        /// | `SafetyFactor`                                                              | `Value::List` containing `[original_field, yield_val]` |
        /// | `Restricted` (task 4219 §5.3, scaffold)                                    | `Value::List[inner_field, region]`; task δ adds OCCT containment |
        /// | `AsPrintedZones` (task 3786 / FDM δ)                                       | `Value::List[aabb_min, aabb_max, params, cos_threshold, mat_wall, mat_skin, mat_infill]` — body AABB corners (Point3), the FDMProcess-derived zone params, the top/bottom-normal cosine threshold, and the 3 precomputed `AnisotropicMaterial` zone values |
        lambda: Arc<Value>,
    },
    /// Lambda closure: captures environment values and body expression.
    Lambda {
        params: Vec<(String, ValueCellId)>,
        body: Box<CompiledExpr>,
        captures: ValueMap,
    },
    /// Rank-r tensor: recursive nesting of `Vec<Value>` (innermost elements are scalars).
    Tensor(Vec<Value>),
    /// Geometric point with n components (all sharing the same dimension).
    Point(Vec<Value>),
    /// Geometric vector with n components (all sharing the same dimension).
    Vector(Vec<Value>),
    /// Complex number: re and im share one dimension (e.g., complex impedance in ohms).
    Complex {
        re: f64,
        im: f64,
        dimension: DimensionVector,
    },
    /// Orientation as a unit quaternion (w + xi + yj + zk).
    Orientation {
        w: f64,
        x: f64,
        y: f64,
        z: f64,
    },
    /// Coordinate frame: an origin point and a basis orientation. The origin is a
    /// `Point3<Length>` (RULING #6089).
    Frame {
        origin: Box<Value>,
        basis: Box<Value>,
    },
    /// Rigid-body transformation: a rotation (Orientation) and a translation (Vector).
    /// The translation is a `Vector3<Length>` — a displacement (RULING #6089).
    Transform {
        rotation: Box<Value>,
        translation: Box<Value>,
    },
    /// 3D plane: an origin Point3 and a unit normal Vector3 (dimensionless).
    Plane {
        origin: Box<Value>,
        normal: Box<Value>,
    },
    /// 3D axis (ray): an origin Point3 and a unit direction Vector3 (dimensionless).
    Axis {
        origin: Box<Value>,
        direction: Box<Value>,
    },
    /// Finite, dimensionless, unit, signed 3-vector. Unit length is enforced by
    /// `UnitVec3`'s only constructor (direction-typing C2). Distinct from
    /// `Vector3<Length>` and Orientation. Produced by datum projections
    /// (`axis.dir`, `plane.normal`, `frame.x/.y/.z`).
    Direction(UnitVec3),
    /// 3D axis-aligned bounding box: min and max corner Point3 values.
    BoundingBox {
        min: Box<Value>,
        max: Box<Value>,
    },
    /// Range with optional inclusive/exclusive bounds.
    Range {
        lower: Option<Box<Value>>,
        upper: Option<Box<Value>>,
        lower_inclusive: bool,
        upper_inclusive: bool,
    },
    /// User-facing matrix literal (m rows × n cols).
    ///
    /// Before arithmetic evaluation, canonicalized to nested [`Value::Tensor`] (rank-2
    /// Tensor where each element is a Tensor row) via [`Value::canonicalize_matrix()`].
    /// The evaluator in `reify-expr` operates exclusively on the nested-Tensor
    /// representation for matrix arithmetic.
    Matrix(Vec<Vec<Value>>),
    /// Runtime payload for a v0.2 sampled field — see [`SampledField`].
    ///
    /// Stored under the `lambda` slot of a `Value::Field { source: FieldSourceKind::Sampled, .. }`.
    /// `engine_eval::elaborate_field` constructs a fresh `SampledField` per cold-start,
    /// so the per-field-per-session `oob_emitted` AtomicBool resets naturally.
    SampledField(SampledField),
    /// Instance of a `structure def` (e.g. `Steel_AISI_1045()`).
    ///
    /// `type_id` is a placeholder that carries no identity: side-table reads
    /// (declared trait bounds, source span, field layout) resolve by
    /// `type_name` through
    /// [`StructureRegistry::meta_for`](crate::StructureRegistry::meta_for).
    /// `type_name` and `version`
    /// are carried inline so that [`content_hash`](Value::content_hash) — a
    /// pure function with no registry access — can compose a cache key that
    /// is stable across Engine restarts (PRD §5: key on *name*, never the
    /// ephemeral id; `@version(N)` bumps must invalidate). `fields` is the
    /// constructed parameter map (declaration-order-independent: hashing and
    /// equality sort by key).
    StructureInstance(Box<StructureInstanceData>),
    /// A realized geometry object produced by the kernel.
    ///
    /// `realization_ref` identifies the realization node in the topology graph
    /// (entity + slot index). `upstream_values_hash` is a content-hash of the
    /// parameter values that produced the geometry — it participates in equality
    /// and ordering so that cache-key stability is preserved across Engine
    /// restarts (PRD §5). `kernel_handle` is an ephemeral session-scoped id;
    /// it is intentionally excluded from `==` / `Ord` / `content_hash()` (GHR-β
    /// design decision: same geometry rebuilt in a new session must still compare
    /// equal and hash identically).
    GeometryHandle {
        realization_ref: reify_core::identity::RealizationNodeId,
        upstream_values_hash: [u8; 32],
        kernel_handle: Option<crate::geometry_id::GeometryHandleId>,
    },
    /// General 3D affine map x ↦ linear·x + translation.
    ///
    /// `linear` is dimensionless row-major 3×3; `translation` carries Length (meters),
    /// per RULING #6089.
    /// Stored inline (no `Box<Value>`) because the shape is fixed at 9+3 f64s.
    AffineMap {
        linear: [[f64; 3]; 3],
        translation: [f64; 3],
    },
    /// A first-class region reference (canonical name: [`RegionRef`](super::selector::RegionRef) ≡
    /// [`SelectorValue`]).  The held `SelectorValue` is the canonical
    /// region reference per PRD §4/D1: representation-independent,
    /// content-hash-stable, and resolved per-kernel at solve time (task 4116 / α).
    Selector(SelectorValue),
    /// A P1 geometry feature identity token wrapping a structured [`FeatureId`].
    ///
    /// Introduced in task 4808 / P1 γ. Dedicated — NOT backed by `Type::Geometry`;
    /// carries a `FeatureId` (task 4806 / P1 α) which encodes either a realization
    /// root or a derived feature. No production code constructs this variant yet
    /// (that is task δ); the variant exists so exhaustive matches compile and the
    /// content_hash/eq/ord contracts are pinned by the golden test.
    Feature(FeatureId),
    /// A geometry description: what a shape or a selection is, as the tree
    /// of the calls that make it, with that tree's content hash (PRD
    /// `docs/prds/geometry-on-the-core.md` 5.4). Built only on the new
    /// engine; the old engine's geometry is `GeometryHandle` and `Selector`.
    Geometry(GeometryDescription),
    /// Undefined — not yet determined or computation failed.
    Undef,
}

/// Boxed payload of [`Value::StructureInstance`].
///
/// Boxed so the `Value` enum stays compact — inlining four fields (plus the
/// `PersistentMap` header) widened every `Value`-typed stack slot enough to
/// regress `reify-expr`'s 256-deep `eval_user_fn_recursion_depth_exceeded`
/// safety test into a real debug-mode stack overflow (the runtime guard at
/// `MAX_RECURSION_DEPTH` is sized for the pre-SIR-α frame). Boxing costs one
/// heap allocation per ctor call (rare path) and restores the lean frame.
#[derive(Debug, Clone)]
pub struct StructureInstanceData {
    pub type_id: StructureTypeId,
    pub type_name: String,
    pub version: u32,
    pub fields: PersistentMap<String, Value>,
}

// ── Materialized-annotation overlay (task 3556 / annotation-args ε) ─────────
//
// Per-instance `@@materialized_annotations` reserved key in `fields` stores the
// evaluated results of `AtMaterialization` annotation arguments. Uses a
// non-identifier name so it can never collide with user param fields.
//
// Excluded from content_hash / PartialEq / Ord / Display so the persistent
// cache key (PRD §5: name+version+fields) stays stable when the overlay attaches.

/// Reserved key under which the materialized-annotation overlay is stored in
/// `StructureInstanceData.fields`.
///
/// The `@@` prefix is a non-identifier prefix that cannot appear in any
/// user-declared param field name, preventing collisions. The overlay is
/// excluded from `content_hash`, `PartialEq`, `Ord`, and all `Display`/format
/// arms so it does not perturb the persistent cache key or equality semantics.
pub const MATERIALIZED_ANNOTATIONS_KEY: &str = "@@materialized_annotations";

/// Borrowing view of a single materialized annotation's evaluated args.
///
/// Obtained via [`StructureInstanceData::annotation`].
pub struct MaterializedAnnotation<'a> {
    /// Borrowed inner map: `Value::String(arg_name)` → evaluated `Value`.
    inner: &'a std::collections::BTreeMap<Value, Value>,
}

impl<'a> MaterializedAnnotation<'a> {
    /// Return the evaluated value for `arg_name`, or `None` if absent.
    pub fn arg_value(&self, name: &str) -> Option<&'a Value> {
        self.inner.get(&Value::String(name.to_string()))
    }
}

impl StructureInstanceData {
    /// An instance minted without registry access, at version 1 and carrying
    /// [`StructureTypeId::REGISTRY_FREE`]. Its id carries no identity: resolve
    /// the structure by `type_name` through
    /// [`StructureRegistry::meta_for`](crate::StructureRegistry::meta_for).
    pub fn registry_free(
        type_name: impl Into<String>,
        fields: PersistentMap<String, Value>,
    ) -> Self {
        Self {
            type_id: StructureTypeId::REGISTRY_FREE,
            type_name: type_name.into(),
            version: 1,
            fields,
        }
    }

    /// Look up the materialized overlay for annotation `name`.
    ///
    /// Returns `None` when no overlay exists for that annotation
    /// (either the overlay key is absent or the annotation was not recorded).
    pub fn annotation(&self, name: &str) -> Option<MaterializedAnnotation<'_>> {
        if let Some(Value::Map(outer)) = self.fields.get(MATERIALIZED_ANNOTATIONS_KEY)
            && let Some(Value::Map(inner)) = outer.get(&Value::String(name.to_string()))
        {
            return Some(MaterializedAnnotation { inner });
        }
        None
    }

    /// Attach (or update) the evaluated value for a single annotation arg.
    ///
    /// Encodes the overlay as a nested `Value::Map`:
    /// `annotation_name → (arg_name → value)`. Multiple calls for the same
    /// annotation accumulate arg entries; multiple annotations accumulate
    /// annotation entries. Existing entries for other annotations are preserved.
    pub fn set_materialized_annotation(
        &mut self,
        annotation_name: &str,
        arg_name: &str,
        value: Value,
    ) {
        // Read the current overlay (or start with an empty BTreeMap).
        let mut outer: std::collections::BTreeMap<Value, Value> =
            if let Some(Value::Map(m)) = self.fields.get(MATERIALIZED_ANNOTATIONS_KEY) {
                m.clone()
            } else {
                std::collections::BTreeMap::new()
            };

        // Get or insert the inner arg map for this annotation.
        let ann_key = Value::String(annotation_name.to_string());
        let inner: &mut std::collections::BTreeMap<Value, Value> =
            if let Some(Value::Map(inner)) = outer.get_mut(&ann_key) {
                inner
            } else {
                outer.insert(ann_key.clone(), Value::Map(std::collections::BTreeMap::new()));
                if let Some(Value::Map(inner)) = outer.get_mut(&ann_key) {
                    inner
                } else {
                    unreachable!("just inserted the Map above")
                }
            };

        inner.insert(Value::String(arg_name.to_string()), value);
        self.fields.insert(MATERIALIZED_ANNOTATIONS_KEY.to_string(), Value::Map(outer));
    }

    /// Attach the evaluated values for multiple annotation args in a single pass.
    ///
    /// More efficient than repeated [`set_materialized_annotation`] calls when
    /// several args need to be written for the same instance: the outer overlay
    /// `BTreeMap` is cloned exactly once and all inner arg entries are inserted
    /// before storing the result back. With K args, this is O(K) map operations
    /// instead of the O(K²) work that K separate `set_materialized_annotation`
    /// calls would produce.
    ///
    /// Each element of `args` is `(annotation_name, arg_name, value)`. An
    /// empty slice is a no-op.
    ///
    /// [`set_materialized_annotation`]: StructureInstanceData::set_materialized_annotation
    pub fn set_materialized_annotations_batch(
        &mut self,
        args: &[(String, String, Value)],
    ) {
        if args.is_empty() {
            return;
        }
        // Clone the current overlay once (or start with an empty map).
        let mut outer: std::collections::BTreeMap<Value, Value> =
            if let Some(Value::Map(m)) = self.fields.get(MATERIALIZED_ANNOTATIONS_KEY) {
                m.clone()
            } else {
                std::collections::BTreeMap::new()
            };

        for (annotation_name, arg_name, value) in args {
            let ann_key = Value::String(annotation_name.clone());
            let inner: &mut std::collections::BTreeMap<Value, Value> =
                if let Some(Value::Map(inner)) = outer.get_mut(&ann_key) {
                    inner
                } else {
                    outer
                        .insert(ann_key.clone(), Value::Map(std::collections::BTreeMap::new()));
                    if let Some(Value::Map(inner)) = outer.get_mut(&ann_key) {
                        inner
                    } else {
                        unreachable!("just inserted the Map above")
                    }
                };
            inner.insert(Value::String(arg_name.clone()), value.clone());
        }

        self.fields.insert(MATERIALIZED_ANNOTATIONS_KEY.to_string(), Value::Map(outer));
    }
}

// ── Source-span overlay (task 4089 / FEA result-model R2) ───────────────────
//
// Per-instance `@@source_span` reserved key in `fields` stores the `.ri`
// construction-site span of a Load/Support literal (e.g. `FixedSupport(...)`),
// threaded through compile (`CompiledExprKind::StructureInstanceCtor::span`)
// and injected at eval (`eval_structure_instance_ctor`). Mirrors the
// `@@materialized_annotations` overlay precedent immediately above: a
// non-identifier name so it can never collide with a user param field.
//
// Excluded from content_hash / PartialEq / Ord / Display so the persistent
// cache key (PRD §5: name+version+fields) stays stable when the overlay
// attaches — source location must never perturb the persistent cache key or
// multi-case `grids_equal`.

/// Reserved key under which the construction-site source span overlay is
/// stored in `StructureInstanceData.fields`.
///
/// The `@@` prefix is a non-identifier prefix that cannot appear in any
/// user-declared param field name, preventing collisions. The overlay is
/// excluded from `content_hash`, `PartialEq`, `Ord`, and all `Display`/format
/// arms so it does not perturb the persistent cache key or equality semantics.
pub const SOURCE_SPAN_KEY: &str = "@@source_span";

impl StructureInstanceData {
    /// Attach the construction-site source span, or clear it when `None`.
    ///
    /// Encodes `SourceSpan { start, end }` as `Value::List([Value::Int(start),
    /// Value::Int(end)])` under [`SOURCE_SPAN_KEY`]. `span = None` is a no-op
    /// (the overlay key stays absent — "absent" rather than "present but
    /// empty", matching the materialized-annotation overlay convention).
    pub fn with_source_span(mut self, span: Option<SourceSpan>) -> Self {
        if let Some(s) = span {
            self.fields.insert(
                SOURCE_SPAN_KEY.to_string(),
                Value::List(vec![Value::Int(s.start as i64), Value::Int(s.end as i64)]),
            );
        }
        self
    }

    /// Read back the construction-site source span attached by
    /// [`with_source_span`](StructureInstanceData::with_source_span), or
    /// `None` if absent or malformed.
    pub fn source_span(&self) -> Option<SourceSpan> {
        match self.fields.get(SOURCE_SPAN_KEY) {
            Some(Value::List(items)) if items.len() == 2 => match (&items[0], &items[1]) {
                (Value::Int(start), Value::Int(end)) => {
                    Some(SourceSpan::new(*start as u32, *end as u32))
                }
                _ => None,
            },
            _ => None,
        }
    }
}

/// Helper: iterate `StructureInstanceData.fields`, filtering out the overlay keys.
///
/// Used by `content_hash`, `PartialEq`, `Ord`, and Display/format arms so that
/// the overlays never perturb identity or output.
///
/// # Why the exclusion is safe
///
/// The overlays are excluded from `content_hash` / `PartialEq` / `Ord` per
/// PRD §5: the persistent cache key for a `Value::StructureInstance` is
/// `(name, version, user_fields)` — attaching an overlay must not change the
/// key or invalidate cached instances. This is safe because the annotation eval
/// driver in `engine_eval.rs` is an unconditional post-eval pass that runs on
/// every `Engine::eval()` call (guarded only by the `has_struct_instance`
/// fast-exit); the overlay is always reattached after value resolution, so no
/// consumer can observe a stale (pre-overlay) instance from an `eval()` call.
/// The `@@source_span` overlay is injected once at `eval_structure_instance_ctor`
/// time and is never re-derived, so it carries no such re-attachment caveat.
///
/// The `eval_cached()` path does not run the annotation driver (see note in
/// `engine_eval.rs`); consumers that rely on the materialized-annotation
/// overlay must use `eval()` directly. The `@@source_span` overlay is
/// attached at construction and is unaffected by this caveat.
pub(super) fn user_fields(data: &StructureInstanceData) -> impl Iterator<Item = (&String, &Value)> {
    data.fields.iter().filter(|(k, _)| {
        k.as_str() != MATERIALIZED_ANNOTATIONS_KEY && k.as_str() != SOURCE_SPAN_KEY
    })
}

/// Normalize range inclusivity flags: force `inclusive=false` when the
/// corresponding bound is `None` (unbounded endpoint cannot be inclusive).
pub(super) fn normalize_range_flags<T>(
    lower: &Option<T>,
    upper: &Option<T>,
    lower_inclusive: bool,
    upper_inclusive: bool,
) -> (bool, bool) {
    (
        lower_inclusive && lower.is_some(),
        upper_inclusive && upper.is_some(),
    )
}

impl Value {
    /// Construct a bare (unit) `Value::Enum` with an empty payload.
    ///
    /// This is the γ canonical constructor for enum values.  Empty payload
    /// preserves INV-5: the content_hash of a bare enum is byte-for-bit
    /// identical to the pre-γ hash (no length byte added for empty payload).
    pub fn enum_unit(type_name: impl Into<String>, variant: impl Into<String>) -> Self {
        Value::Enum {
            type_name: type_name.into(),
            variant: variant.into(),
            payload: vec![],
        }
    }

    /// Create a scalar with LENGTH dimension from a value in meters.
    pub fn length(meters: f64) -> Self {
        Value::Scalar {
            si_value: meters,
            dimension: DimensionVector::LENGTH,
        }
    }

    /// Create a scalar with ANGLE dimension from a value in radians.
    pub fn angle(radians: f64) -> Self {
        Value::Scalar {
            si_value: radians,
            dimension: DimensionVector::ANGLE,
        }
    }

    /// Create a `Real` or `Scalar` from a raw f64 component and a dimension.
    ///
    /// Returns `Real(value)` when the dimension is dimensionless, or
    /// `Scalar { si_value: value, dimension }` otherwise.  This is the
    /// shared pattern used by complex component extraction (re, im) and
    /// magnitude computation.
    ///
    /// **NaN/Inf safety:** This function does NOT sanitize NaN/Inf inputs —
    /// callers should wrap the result in `sanitize_value()` if the input is
    /// arithmetically derived. The function preserves the caller's `f64`
    /// bit-exactly, which is the desired behaviour for accessor-style callers
    /// (e.g. `re(Complex{NaN, ...})` intentionally surfaces NaN so a later
    /// `sanitize_value` can convert it to `Undef`).
    pub fn from_real_scalar(value: f64, dimension: DimensionVector) -> Self {
        if dimension.is_dimensionless() {
            Value::Real(value)
        } else {
            Value::Scalar {
                si_value: value,
                dimension,
            }
        }
    }

    /// Create a Range value with normalized inclusivity flags.
    ///
    /// When a bound is `None` (unbounded), the corresponding inclusive flag is forced to
    /// `false` — infinity is never "included". This ensures that two logically identical
    /// ranges compare as equal and produce the same content hash regardless of which
    /// inclusive flag the caller passed.
    pub fn range(
        lower: Option<Value>,
        upper: Option<Value>,
        lower_inclusive: bool,
        upper_inclusive: bool,
    ) -> Value {
        let (lower_inclusive, upper_inclusive) =
            normalize_range_flags(&lower, &upper, lower_inclusive, upper_inclusive);
        Value::Range {
            lower: lower.map(Box::new),
            upper: upper.map(Box::new),
            lower_inclusive,
            upper_inclusive,
        }
    }

    pub fn is_undef(&self) -> bool {
        matches!(self, Value::Undef)
    }

    /// Convert a `Value::Matrix` to nested `Value::Tensor` (rank-2 Tensor where each
    /// element is a Tensor row).  All other variants are returned unchanged.
    ///
    /// This is used by the evaluator in `reify-expr` to canonicalize matrix literals
    /// before dispatching to the arithmetic engine, which operates exclusively on the
    /// nested-Tensor representation.
    pub fn canonicalize_matrix(self) -> Self {
        match self {
            Value::Matrix(rows) => Value::Tensor(rows.into_iter().map(Value::Tensor).collect()),
            other => other,
        }
    }

    /// Convert a rank-2 nested `Value::Tensor` back to a `Value::Matrix`.
    ///
    /// Returns `Some(Matrix(...))` if `self` is a `Tensor` with at least one element
    /// and every element is itself a `Tensor`.  Returns `None` otherwise.
    pub fn try_into_matrix(self) -> Option<Self> {
        match self {
            // NB: Only Value::Tensor elements qualify as matrix rows. Point and Vector
            // are geometrically-typed Vec<Value> wrappers and are intentionally excluded —
            // a Tensor-of-Points is a point collection, not a matrix.
            Value::Tensor(rows)
                if !rows.is_empty() && rows.iter().all(|r| matches!(r, Value::Tensor(_))) =>
            {
                let matrix_rows: Vec<Vec<Value>> = rows
                    .into_iter()
                    .map(|r| match r {
                        Value::Tensor(elems) => elems,
                        _ => unreachable!("checked above"),
                    })
                    .collect();
                Some(Value::Matrix(matrix_rows))
            }
            _ => None,
        }
    }

    /// Get the f64 value if this is a numeric type.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(i) => Some(*i as f64),
            Value::Real(r) => Some(*r),
            Value::Scalar { si_value, .. } => Some(*si_value),
            _ => None,
        }
    }

    /// Extract a `GeometryHandleRef` from a `Value::GeometryHandle`.
    /// Returns `None` for any other `Value` variant.
    pub fn as_geometry_handle_ref(&self) -> Option<GeometryHandleRef> {
        match self {
            Value::GeometryHandle {
                realization_ref,
                upstream_values_hash,
                kernel_handle,
            } => Some(GeometryHandleRef {
                realization_ref: realization_ref.clone(),
                upstream_values_hash: *upstream_values_hash,
                kernel_handle: *kernel_handle,
            }),
            _ => None,
        }
    }

    /// Negate each component, returning Undef if any component negation fails.
    fn neg_components(components: Vec<Value>, wrap: fn(Vec<Value>) -> Value) -> Value {
        let results: Vec<Value> = components.into_iter().map(|c| -c).collect();
        if results.iter().any(|v| v.is_undef()) {
            Value::Undef
        } else {
            wrap(results)
        }
    }

    /// Get the dimension of this value (DIMENSIONLESS for non-scalar types).
    pub fn dimension(&self) -> DimensionVector {
        match self {
            Value::Scalar { dimension, .. } => *dimension,
            Value::Complex { dimension, .. } => *dimension,
            // Point/Vector: dimension derives from the first component (all components share one dimension).
            Value::Point(items) | Value::Vector(items) => items
                .first()
                .map(|v| v.dimension())
                .unwrap_or(DimensionVector::DIMENSIONLESS),
            Value::Frame { .. } => DimensionVector::DIMENSIONLESS,
            // Direction is a dimensionless unit vector.
            Value::Direction(_) => DimensionVector::DIMENSIONLESS,
            _ => DimensionVector::DIMENSIONLESS,
        }
    }

    // --- Type-spine consolidated methods ---
    //
    // These methods centralise logic that previously lived as match-on-Value
    // blocks in downstream crates (builders, classifier, LSP analysis).
    // Adding a new Value variant now only requires updating the value module (and
    // ty.rs for the corresponding Type variant), instead of editing 4+
    // files across 4 crates.

    /// Infer the [`Type`] of a runtime [`Value`].
    ///
    /// Used by test builders to derive a type from a literal value.
    /// For variants whose type cannot be fully inferred (Tensor, Matrix, Frame, Transform, Enum),
    /// this method panics — use `CompiledExpr::literal(value, type)` directly.
    ///
    /// For empty collections the following defaults apply (matching the compiler):
    /// - empty `List` / `Set` → element type defaults to `Real`
    /// - empty `Map` → key defaults to `String`, value defaults to `Real`
    /// - `Option(None)` → inner type defaults to `Bool`
    /// - `Range` with no bounds → element type defaults to `Real`
    ///
    /// Empty `Point` and `Vector` are not valid inputs to `infer_type` —
    /// debug builds trip a `debug_assert!`; release builds panic via
    /// `.expect()` (the assertion is compiled out), with a message that
    /// points back to the `debug_assert!`.  Use [`try_infer_type()`] for
    /// ambiguity-aware inference that returns `None` without panicking.
    ///
    /// Use [`try_infer_type()`] when you need to distinguish "genuinely ambiguous"
    /// from "has a known fallback".
    pub fn infer_type(&self) -> reify_core::ty::Type {
        use reify_core::ty::Type;
        match self.try_infer_type() {
            Some(ty) => ty,
            None => match self {
                Value::List(items) => {
                    // G-allow: documented `infer_type()` with-defaults contract (function
                    // docstring above); `try_infer_type()` returns None for ambiguity
                    // (task 3639 review).
                    let elem_ty = items.first().map(|v| v.infer_type()).unwrap_or(Type::dimensionless_scalar());
                    Type::List(Box::new(elem_ty))
                }
                Value::Set(items) => {
                    let elem_ty = items
                        .iter()
                        .next()
                        .map(|v| v.infer_type())
                        // G-allow: documented `infer_type()` with-defaults contract (function
                        // docstring above); `try_infer_type()` returns None for ambiguity
                        // (task 3639 review).
                        .unwrap_or(Type::dimensionless_scalar());
                    Type::Set(Box::new(elem_ty))
                }
                Value::Map(m) => {
                    let (k_ty, v_ty) = m
                        .iter()
                        .next()
                        .map(|(k, v)| (k.infer_type(), v.infer_type()))
                        .unwrap_or((Type::String, Type::dimensionless_scalar()));
                    Type::Map(Box::new(k_ty), Box::new(v_ty))
                }
                Value::Option(Some(inner)) => Type::Option(Box::new(inner.infer_type())),
                Value::Option(None) => Type::Option(Box::new(Type::Bool)),
                Value::Point(components) => {
                    debug_assert!(
                        !components.is_empty(),
                        "infer_type() called on empty Point — nonsensical for engineering \
                         geometry; use try_infer_type() if ambiguity-aware inference is \
                         required (task 3749)"
                    );
                    let first = components
                        .first()
                        .expect("infer_type() on empty Point — see debug_assert above (task 3749)");
                    Type::Point {
                        n: components.len(),
                        quantity: Box::new(first.infer_type()),
                    }
                }
                Value::Vector(components) => {
                    debug_assert!(
                        !components.is_empty(),
                        "infer_type() called on empty Vector — nonsensical for engineering \
                         geometry; use try_infer_type() if ambiguity-aware inference is \
                         required (task 3749)"
                    );
                    let first = components
                        .first()
                        .expect("infer_type() on empty Vector — see debug_assert above (task 3749)");
                    Type::Vector {
                        n: components.len(),
                        quantity: Box::new(first.infer_type()),
                    }
                }
                Value::Range { lower, upper, .. } => {
                    let elem_ty = lower
                        .as_ref()
                        .or(upper.as_ref())
                        .map(|v| v.infer_type())
                        // G-allow: documented `infer_type()` with-defaults contract (function
                        // docstring above); `try_infer_type()` returns None for ambiguity
                        // (task 3639 review).
                        .unwrap_or(Type::dimensionless_scalar());
                    Type::Range(Box::new(elem_ty))
                }
                Value::Tensor(_) => panic!(
                    "infer_type() cannot infer Tensor type (rank/n/quantity). \
                     Use CompiledExpr::literal(value, type) directly."
                ),
                Value::Matrix(_) => panic!(
                    "infer_type() cannot infer Matrix type. \
                     Use CompiledExpr::literal(value, type) directly."
                ),
                Value::Frame { .. } => panic!(
                    "infer_type() cannot infer Frame dimensionality. \
                     Use CompiledExpr::literal(value, type) directly."
                ),
                Value::Transform { .. } => panic!(
                    "infer_type() cannot infer Transform dimensionality. \
                     Use CompiledExpr::literal(value, type) directly."
                ),
                Value::Enum { .. } => panic!(
                    "infer_type() cannot infer Enum's defining module. \
                     Use CompiledExpr::literal(value, type) directly."
                ),
                // try_infer_type() only returns None for the variants above
                // (List, Set, Map, Option(None), Option(Some(ambiguous_inner)),
                // Point(empty/ambiguous), Vector(empty/ambiguous),
                // Range(unbounded/ambiguous), Tensor, Matrix, Frame, Transform, Enum);
                // all other variants return Some, so this arm is unreachable.
                _ => unreachable!("try_infer_type returned None for an unexpected variant"),
            },
        }
    }

    /// Returns the type of this value if it can be unambiguously inferred,
    /// or `None` for genuinely ambiguous cases.
    ///
    /// Returns `None` for:
    /// - Empty `List`, `Set`, `Map` — element/key/value types unknown
    /// - `Option(None)` — inner type unknown
    /// - Empty `Point`, `Vector` — quantity type unknown
    /// - Fully-unbounded `Range` (both bounds `None`) — element type unknown
    /// - `Tensor`, `Matrix`, `Frame`, `Transform` — structurally uninferrable
    /// - `Enum` — a value records its enum by bare name, not which module's
    ///   enum of that name it is (PRD cross-module-lexical-scoping C-I10)
    ///
    /// Ambiguity propagates recursively through container variants: if a
    /// non-empty `List` contains an element that is itself ambiguous (e.g.,
    /// `List([Option(None)])`), this method returns `None` rather than guessing
    /// a default. Use [`infer_type()`] if you want compiler-aligned defaults
    /// applied.
    pub fn try_infer_type(&self) -> Option<reify_core::ty::Type> {
        use reify_core::ty::Type;
        match self {
            Value::Bool(_) => Some(Type::Bool),
            Value::Int(_) => Some(Type::Int),
            Value::Real(_) => Some(Type::dimensionless_scalar()),
            Value::String(_) => Some(Type::String),
            Value::Scalar { dimension, .. } => Some(Type::Scalar {
                dimension: *dimension,
            }),
            Value::Enum { .. } => None,
            Value::List(items) => {
                let first = items.first()?;
                let elem_ty = first.try_infer_type()?;
                Some(Type::List(Box::new(elem_ty)))
            }
            Value::Set(items) => {
                let first = items.iter().next()?;
                let elem_ty = first.try_infer_type()?;
                Some(Type::Set(Box::new(elem_ty)))
            }
            Value::Map(m) => {
                let (k, v) = m.iter().next()?;
                let k_ty = k.try_infer_type()?;
                let v_ty = v.try_infer_type()?;
                Some(Type::Map(Box::new(k_ty), Box::new(v_ty)))
            }
            Value::Option(Some(inner)) => {
                let inner_ty = inner.try_infer_type()?;
                Some(Type::Option(Box::new(inner_ty)))
            }
            Value::Option(None) => None,
            Value::Lambda { params, body, .. } => {
                let param_types = params.iter().map(|_| Type::dimensionless_scalar()).collect();
                Some(Type::Function {
                    params: param_types,
                    return_type: Box::new(body.result_type.clone()),
                })
            }
            Value::Field {
                domain_type,
                codomain_type,
                ..
            } => Some(Type::Field {
                domain: Box::new(domain_type.clone()),
                codomain: Box::new(codomain_type.clone()),
            }),
            Value::Tensor(_) => None,
            Value::Complex { dimension, .. } => Some(Type::complex(Type::Scalar {
                dimension: *dimension,
            })),
            Value::Matrix(_) => None,
            Value::Point(components) => {
                let q = components.first()?.try_infer_type()?;
                Some(Type::Point {
                    n: components.len(),
                    quantity: Box::new(q),
                })
            }
            Value::Vector(components) => {
                let q = components.first()?.try_infer_type()?;
                Some(Type::Vector {
                    n: components.len(),
                    quantity: Box::new(q),
                })
            }
            Value::Orientation { .. } => Some(Type::Orientation(3)),
            Value::Frame { .. } => None,
            Value::Transform { .. } => None,
            Value::Plane { .. } => Some(Type::Plane),
            Value::Axis { .. } => Some(Type::Axis),
            Value::Direction(_) => Some(Type::Direction),
            Value::BoundingBox { .. } => Some(Type::BoundingBox),
            Value::Range { lower, upper, .. } => {
                let bound = lower.as_ref().or(upper.as_ref())?;
                let elem_ty = bound.try_infer_type()?;
                Some(Type::Range(Box::new(elem_ty)))
            }
            // SampledField is the runtime payload stored under Value::Field.lambda
            // for source = sampled fields; it has no standalone Type.
            Value::SampledField(_) => None,
            Value::StructureInstance(data) => Some(Type::StructureRef(data.type_name.clone())),
            Value::GeometryHandle { .. } => Some(Type::Geometry),
            // Dimension is structurally 3 (fixed-size arrays) — deterministic, unlike Frame/Transform.
            Value::AffineMap { .. } => Some(Type::AffineMap(3)),
            Value::Selector(sv) => Some(Type::Selector(sv.kind)), // task 4116 / α
            Value::Feature(_) => Some(Type::Feature), // task 4808 / P1 γ
            Value::Geometry(description) => Some(description.value_type()),
            Value::Undef => Some(Type::Bool),
        }
    }

    /// Returns `true` if this value is a numeric leaf for constraint
    /// domain classification (Int, Real, or Scalar).
    pub fn is_domain_numeric_leaf(&self) -> bool {
        matches!(self, Value::Int(_) | Value::Real(_) | Value::Scalar { .. })
    }

    /// Returns `true` if this value is a logical leaf for constraint
    /// domain classification (Bool).
    pub fn is_domain_logical_leaf(&self) -> bool {
        matches!(self, Value::Bool(_))
    }

    /// The bare discriminant name for this value's variant (e.g. `"Scalar"`,
    /// `"BoundingBox"`), with NO payload interpolated.
    ///
    /// This is the single source of truth for `Value`'s variant-name table:
    /// `ri_literal`'s `.ri`-serializer rejection text and
    /// `reify_constraints::value_kind_label` both delegate here rather than
    /// spelling out their own copy of this match (task #6466).
    ///
    /// Deliberately a fixed `&'static str` per variant rather than
    /// `{value:?}`: a `SampledField` or `Matrix` payload could be enormous,
    /// and this string reaches user-facing surfaces — an MCP rejection error
    /// from the serializer, a constraint diagnostic from the checker.
    ///
    /// **EXHAUSTIVE BY CONSTRUCTION — do not add a `_` arm.** A catch-all is
    /// not a tidiness question here: it would collapse to one useless name
    /// exactly the values a caller is most likely to be holding (a
    /// `Direction`, a `Frame`, a `Range`), and would let a newly added
    /// variant degrade silently instead of failing to compile. Listing every
    /// variant makes the compiler the guard — the same shape
    /// [`Value::format_hover`] already uses.
    ///
    /// That compile error fires **here only**. A delegating call site that
    /// carries its own catch-all — `value_kind_label`'s
    /// `other => other.kind_name()` — silently inherits a new variant's bare
    /// name instead. So when a new variant carries a payload worth
    /// interpolating (the way that function enriches `Scalar<{dimension}>`
    /// and `Enum<{type_name}>`), review those call sites by hand: nothing
    /// will prompt you. The name table itself is pinned variant-by-variant
    /// by `kind_name_is_pinned_for_every_variant` in this file's tests.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Value::Bool(_) => "Bool",
            Value::Int(_) => "Int",
            Value::Real(_) => "Real",
            Value::String(_) => "String",
            Value::Scalar { .. } => "Scalar",
            Value::Enum { .. } => "Enum",
            Value::List(_) => "List",
            Value::Set(_) => "Set",
            Value::Map(_) => "Map",
            Value::Option(_) => "Option",
            Value::Field { .. } => "Field",
            Value::Lambda { .. } => "Lambda",
            Value::Tensor(_) => "Tensor",
            Value::Point(_) => "Point",
            Value::Vector(_) => "Vector",
            Value::Complex { .. } => "Complex",
            Value::Orientation { .. } => "Orientation",
            Value::Frame { .. } => "Frame",
            Value::Transform { .. } => "Transform",
            Value::Plane { .. } => "Plane",
            Value::Axis { .. } => "Axis",
            Value::Direction(_) => "Direction",
            Value::BoundingBox { .. } => "BoundingBox",
            Value::Range { .. } => "Range",
            Value::Matrix(_) => "Matrix",
            Value::SampledField(_) => "SampledField",
            Value::StructureInstance(_) => "StructureInstance",
            Value::GeometryHandle { .. } => "GeometryHandle",
            Value::AffineMap { .. } => "AffineMap",
            Value::Selector(_) => "Selector",
            Value::Feature(_) => "Feature",
            Value::Geometry(_) => "Geometry",
            Value::Undef => "Undef",
        }
    }
}

/// Return `true` iff all four quaternion components are finite (not NaN,
/// not ±∞).
///
/// This is the shared quaternion-finiteness predicate used by:
/// - `sanitize_value` in `reify-expr` and `reify-stdlib` (Orientation arm)
/// - The Transform * Vector, Transform * Point, and Transform * Transform
///   rotation guards in `reify-expr`
///
/// Callers write `!quaternion_is_finite(w, x, y, z)` to test for the
/// "return Undef" branch, preserving existing control-flow patterns.
#[inline]
pub fn quaternion_is_finite(w: f64, x: f64, y: f64, z: f64) -> bool {
    w.is_finite() && x.is_finite() && y.is_finite() && z.is_finite()
}

impl std::ops::Neg for Value {
    type Output = Value;

    /// Negate this value. Returns `Value::Undef` for unsupported types or on
    /// overflow (e.g. `Int(i64::MIN)`).
    fn neg(self) -> Value {
        match self {
            Value::Int(i) => i.checked_neg().map(Value::Int).unwrap_or(Value::Undef),
            Value::Real(r) => Value::Real(-r),
            Value::Scalar {
                si_value,
                dimension,
            } => Value::Scalar {
                si_value: -si_value,
                dimension,
            },
            Value::Complex { re, im, dimension } => Value::Complex {
                re: -re,
                im: -im,
                dimension,
            },
            Value::Tensor(components) => Self::neg_components(components, Value::Tensor),
            Value::Vector(components) => Self::neg_components(components, Value::Vector),
            // Affine geometry: point negation is undefined (spec 3.3.1)
            Value::Point(_) => Value::Undef,
            _ => Value::Undef,
        }
    }
}

/// Map from ValueCellId to Value. Uses PersistentMap (im::HashMap) for
/// O(1) structural-sharing clones.
#[derive(Debug, Clone, Default)]
pub struct ValueMap {
    inner: PersistentMap<ValueCellId, Value>,
}

impl ValueMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, id: &ValueCellId) -> Option<&Value> {
        self.inner.get(id)
    }

    pub fn insert(&mut self, id: ValueCellId, value: Value) {
        self.inner.insert(id, value);
    }

    pub fn remove(&mut self, id: &ValueCellId) {
        self.inner.remove(id);
    }

    pub fn contains(&self, id: &ValueCellId) -> bool {
        self.inner.contains_key(id)
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&ValueCellId, &Value)> {
        self.inner.iter()
    }

    /// Get a value, returning Undef if not present.
    pub fn get_or_undef(&self, id: &ValueCellId) -> Value {
        self.inner.get(id).cloned().unwrap_or(Value::Undef)
    }
}

#[cfg(test)]
mod tests;
