//! `FidgetKernel` — Tree-backed SDF kernel wired to fidget 0.4's pure-Rust JIT.
//!
//! Each successful `execute(...)` call allocates a fresh
//! [`GeometryHandleId`] and stores a symbolic [`fidget::context::Tree`]
//! against it. SDF point evaluation goes through
//! [`FidgetKernel::evaluate_sdf_at`] which builds a `JitShape` per call
//! (a per-handle `JitShape` cache is a non-breaking optimisation for a
//! follow-up task; see step-10's design note in plan.json).
//!
//! Storing the symbolic `Tree` (not a compiled `JitShape`) keeps the kernel
//! cheap for Boolean composition: Union/Difference/Intersection are
//! Tree-level ops (`min`/`max` on the symbolic graph) and never need to
//! JIT-compile the operands.
//!
//! # Wired capabilities (PRD §8 task κ)
//!
//! Wired in this task:
//! - `execute(Sphere)` and `execute(Box)` — SDF primitives needed to build
//!   test inputs. Kernel-only; not added to `CapabilityDescriptor` per the
//!   task spec (descriptor side is unchanged).
//! - `execute(Union | Difference | Intersection)` — the three SDF Booleans
//!   the descriptor already claims.
//! - `evaluate_sdf_at(handle, x, y, z)` — JIT-compiled point evaluation
//!   (arch §10.8 "JIT compilation as the production-performance deliverable").
//! - `iso_mesh(handle, &IsoMeshOptions)` — SDF→Mesh iso-surface meshing via
//!   fidget-mesh Manifold Dual Contouring (PRD §8 task κ). The `tessellate`
//!   trait method now delegates to this inherent method.
//!
//! Deferred (out of scope for this task):
//! - `query` / `export` on Sdf reps (require meshing + downstream wiring).
//!
//! # Meshing region and depth derivation
//!
//! fidget-mesh meshes the canonical `[-1, 1]³` cube (identity
//! `world_to_model` in [`fidget::mesh::Settings`]). The SDF is remapped
//! via [`Tree::remap_xyz`] so that the `[-H, H]³` world region maps to
//! `[-1, 1]³`, where `H = DEFAULT_MESH_HALF_EXTENT`. Output vertices are
//! scaled back by `H`. SDF Trees carry no intrinsic bounds, so `H` is a
//! fixed constant (PRD §4 — `IsoMeshOptions` intentionally has no bounds
//! field). Octree depth is derived from `target_edge_length`: the mesh
//! edge length at depth `d` is `2·H / 2^d`, so
//! `depth = ceil(log2(2·H / target_edge_length))`, clamped to
//! `[MIN_MESH_DEPTH, MAX_MESH_DEPTH]`.
//!
//! # Design templates
//!
//! `crates/reify-kernel-occt/src/lib.rs:140-143` — `extract_f64` helper
//! pattern for `Value` → `f64` conversion at the GeometryOp boundary.

use std::collections::BTreeMap;

use fidget::context::Tree;
use fidget::shape::EzShape;

use reify_ir::{BOX_DIMENSIONS_MUST_BE_FINITE_POSITIVE, ExportError, ExportFormat, GeometryError, GeometryHandle, GeometryHandleId, GeometryKernel, GeometryOp, GeometryQuery, KernelId, Mesh, QueryError, SPHERE_RADIUS_MUST_BE_FINITE_POSITIVE, TessError, Value, unsupported_export_format, unsupported_op, unsupported_query};

use crate::IsoMeshOptions;

/// Half-extent of the canonical meshing region.
///
/// The SDF is remapped so that the world cube `[-H, H]³` maps to the
/// canonical `[-1, 1]³` that fidget-mesh meshes (identity `world_to_model`
/// in [`fidget::mesh::Settings`]). Output vertices are scaled back by `H`.
///
/// 8.0 encompasses any SDF primitive defined in this kernel (a unit-radius
/// sphere has its surface at distance 1 from the origin, well inside
/// `[-8, 8]³`). SDF Trees carry no intrinsic bounds so this is fixed per
/// PRD §4 — `IsoMeshOptions` intentionally has no bounds field.
const DEFAULT_MESH_HALF_EXTENT: f64 = 8.0;

/// Minimum octree depth for meshing (2³ = 8 subdivisions per axis).
///
/// Avoids degenerate or empty meshes for very large `target_edge_length`
/// values.
const MIN_MESH_DEPTH: u8 = 3;

/// Maximum octree depth for meshing (2⁷ = 128 subdivisions per axis).
///
/// At `H = 8.0` and depth 7 the mesh edge length is ≈ 0.125. Bounding
/// depth caps the cost for very fine `target_edge_length` values (depth 7
/// ≈ 50k triangles for a sphere; depth 8 would be ≈ 200k).
const MAX_MESH_DEPTH: u8 = 7;

/// Tree-backed Fidget SDF kernel.
///
/// Internal handle ids start at `1` and increment per allocation; `0` and
/// `u64::MAX` (the [`GeometryHandleId::INVALID`] sentinel) are never returned.
///
/// `Tree` is `Send + Sync` (it wraps `Arc<TreeOp>`), `BTreeMap<K, V>` is
/// auto-`Send + Sync` when `K` and `V` are, and `u64` is trivially both —
/// so `FidgetKernel` is `Send + Sync` without any `unsafe impl`.
pub struct FidgetKernel {
    trees: BTreeMap<GeometryHandleId, Tree>,
    /// Next handle id to hand out. Starts at `1`; INVALID = `u64::MAX`
    /// is structurally unreachable since we'd OOM on `BTreeMap` insertion
    /// long before reaching it.
    next_id: u64,
}

impl FidgetKernel {
    /// Construct a new `FidgetKernel` with no allocated handles.
    pub fn new() -> Self {
        Self {
            trees: BTreeMap::new(),
            next_id: 1,
        }
    }

    /// Allocate a fresh handle id (post-increment).
    ///
    /// Uses `checked_add` so the "BTreeMap would OOM first" invariant is
    /// load-bearing in code rather than only in prose: if we ever reach
    /// `u64::MAX` allocations the panic message points back here.
    fn allocate_id(&mut self) -> GeometryHandleId {
        let id = GeometryHandleId(self.next_id);
        self.next_id = self.next_id.checked_add(1).expect(
            "FidgetKernel handle id overflow — handle BTreeMap would have \
             OOM'd long before this; if you see this panic, the invariant \
             was wrong",
        );
        id
    }

    /// Insert a Tree against a fresh id and return the corresponding
    /// [`GeometryHandle`].
    ///
    /// `repr` is `None`: Fidget's symbolic SDF [`Tree`] belongs to the
    /// [`ReprKind::Sdf`] family — an SDF is `f(x,y,z) → distance`, not a
    /// topology, so there is no meaningful B-rep sub-shape classification.
    /// `repr` carries `None` per task 3179's architectural decision (option
    /// (b)). See also task 3093 review esc-3093-33, which first identified
    /// the semantic abuse.
    fn insert_tree(&mut self, tree: Tree) -> GeometryHandle {
        let id = self.allocate_id();
        self.trees.insert(id, tree);
        GeometryHandle { id, repr: None }
    }

    /// Look up two handles, cloning the underlying Trees. Errors with
    /// `InvalidReference(left)` first (left is checked before right) — the
    /// stable contract pinned by
    /// `fidget_kernel_execute_boolean_with_unknown_handle_returns_invalid_reference`.
    fn lookup_pair(
        &self,
        left: GeometryHandleId,
        right: GeometryHandleId,
    ) -> Result<(Tree, Tree), GeometryError> {
        let a = self.lookup(left)?;
        let b = self.lookup(right)?;
        Ok((a, b))
    }

    /// Look up one handle, cloning its Tree; `InvalidReference(id)` when it
    /// is not stored.
    fn lookup(&self, id: GeometryHandleId) -> Result<Tree, GeometryError> {
        self.trees
            .get(&id)
            .cloned()
            .ok_or(GeometryError::InvalidReference(id))
    }

    /// Build the SDF of a sphere of radius `r` centred at the origin:
    /// `sqrt(x² + y² + z²) − r`.
    fn sphere_tree(r: f64) -> Tree {
        let x = Tree::x();
        let y = Tree::y();
        let z = Tree::z();
        // (x² + y² + z²).sqrt() − r
        let r_sq = x.square() + y.square() + z.square();
        r_sq.sqrt() - r
    }

    /// Build the standard Inigo-Quilez axis-aligned-box SDF for a box
    /// centred at the origin with full X/Y/Z extents `(size_x, size_y, size_z)`.
    /// Half-extents `b = (size_x/2, size_y/2, size_z/2)`:
    ///
    /// ```text
    /// q = abs(p) − b
    /// length(max(q, 0)) + min(max(q.x, q.y, q.z), 0)
    /// ```
    ///
    /// The first term measures distance outside the box; the second term
    /// measures depth inside the box (negative).
    ///
    /// # Precondition
    ///
    /// Callers must pass finite positive extents (`size_x`, `size_y`, `size_z`
    /// all satisfy `value.is_finite() && value > 0.0`). Input validation is
    /// enforced at the `execute(Box)` boundary before this method is called.
    fn box_tree(size_x: f64, size_y: f64, size_z: f64) -> Tree {
        let bx = size_x * 0.5;
        let by = size_y * 0.5;
        let bz = size_z * 0.5;

        // q = |p| − b
        let qx = Tree::x().abs() - bx;
        let qy = Tree::y().abs() - by;
        let qz = Tree::z().abs() - bz;

        // outside_part = sqrt(max(qx,0)² + max(qy,0)² + max(qz,0)²)
        let qx_pos = qx.max(0.0);
        let qy_pos = qy.max(0.0);
        let qz_pos = qz.max(0.0);
        let outside_part = (qx_pos.square() + qy_pos.square() + qz_pos.square()).sqrt();

        // inside_part = min(max(qx, qy, qz), 0)
        // qy, qz are not used after this expression — move them in directly.
        let inside_part = qx.max(qy).max(qz).min(0.0);

        outside_part + inside_part
    }

    /// Public SDF evaluation entry point.
    ///
    /// Builds a `JitShape::from(tree.clone())`, requests a
    /// `ez_point_tape()`, and runs `eval(&tape, x, y, z)`. Per-call JIT
    /// compilation is acceptable for v0.2 — a `Mutex<HashMap<GeometryHandleId,
    /// JitShape>>` cache layer is a non-breaking optimisation later.
    ///
    /// Scaling note: callers that evaluate the same handle many times
    /// (e.g. per-pixel raster sampling) currently pay one full JIT
    /// compilation per call. A per-handle `JitShape` cache (keyed on the
    /// `GeometryHandleId`, invalidated when the Tree changes — which it
    /// never does today since handles are immutable post-insert) is
    /// non-breaking and is a natural next optimisation if a caller begins
    /// hot-looping this path.
    ///
    /// `f32` mirrors fidget's native float width; reify's `f64` callers
    /// should cast at the boundary.
    pub fn evaluate_sdf_at(
        &self,
        handle: GeometryHandleId,
        x: f32,
        y: f32,
        z: f32,
    ) -> Result<f32, QueryError> {
        let tree = self
            .trees
            .get(&handle)
            .ok_or(QueryError::InvalidHandle(handle))?;

        let shape = fidget::jit::JitShape::from(tree.clone());
        let mut eval = fidget::jit::JitShape::new_point_eval();
        let tape = shape.ez_point_tape();
        let (value, _trace) = eval
            .eval(&tape, x, y, z)
            .map_err(|e| QueryError::QueryFailed(format!("Fidget SDF eval failed: {e}")))?;
        Ok(value)
    }

    /// SDF→Mesh iso-surface meshing via fidget-mesh Manifold Dual Contouring.
    ///
    /// Meshes the level-set `tree == opts.iso_value` by:
    /// 1. Applying the iso offset: `t = tree − iso_value` (so the meshed
    ///    surface is the zero-crossing of `t`).
    /// 2. Remapping `[-H, H]³` to the canonical `[-1, 1]³` that fidget-mesh
    ///    operates on via [`Tree::remap_xyz`] (see module doc for H).
    /// 3. Deriving octree depth from `target_edge_length` (see module doc).
    /// 4. Running [`fidget::mesh::Octree::build`] + [`walk_dual`].
    /// 5. Converting the output to reify [`Mesh`] (flat `f32` vertices scaled
    ///    back by H; flat `u32` triangle indices).
    ///
    /// This is the real meshing consumer for `IsoMeshOptions`; the trait's
    /// `tessellate` method delegates here with `iso_value = 0.0` and
    /// `target_edge_length = tolerance`.
    ///
    /// # Errors
    ///
    /// - [`TessError::InvalidHandle`] — `handle` was not registered.
    /// - [`TessError::TessellationFailed`] — fidget octree build was
    ///   cancelled (e.g. via `CancelToken`). This is not expected in
    ///   normal usage (the default `Settings` never sets the token).
    pub fn iso_mesh(
        &self,
        handle: GeometryHandleId,
        opts: &IsoMeshOptions,
    ) -> Result<Mesh, TessError> {
        // 1. Look up the Tree.
        let tree = self
            .trees
            .get(&handle)
            .ok_or(TessError::InvalidHandle(handle))?
            .clone();

        // 2. Apply iso offset so we mesh at `tree == iso_value`.
        let t = tree - opts.iso_value;

        // 3. Remap coords: [-H,H]³ → [-1,1]³ (identity world_to_model in
        //    Settings then covers the canonical cube, which our SDF now lives in).
        let h = DEFAULT_MESH_HALF_EXTENT;
        let scaled = t.remap_xyz(h * Tree::x(), h * Tree::y(), h * Tree::z());

        // 4. Derive octree depth.
        //    Resolution = 2·H / 2^depth; target_edge_length ≈ resolution.
        //    depth = ceil(log2(2·H / target_edge_length)), clamped to [MIN, MAX].
        let depth = if opts.target_edge_length <= 0.0 || !opts.target_edge_length.is_finite() {
            MAX_MESH_DEPTH
        } else {
            let raw = (2.0 * h / opts.target_edge_length).log2().ceil() as i32;
            raw.clamp(MIN_MESH_DEPTH as i32, MAX_MESH_DEPTH as i32) as u8
        };

        // 5. Build the octree and mesh.
        let shape = fidget::jit::JitShape::from(scaled);
        let octree = fidget::mesh::Octree::build(
            &shape,
            &fidget::mesh::Settings {
                depth,
                ..Default::default()
            },
        )
        .ok_or_else(|| {
            TessError::TessellationFailed("fidget octree build cancelled".into())
        })?;
        let m = octree.walk_dual();

        // 6. Convert to reify Mesh.
        //    Vertices: nalgebra::Vector3<f32> → flat Vec<f32>, scaled back by H.
        let h_f32 = h as f32;
        let vertices: Vec<f32> = m
            .vertices
            .iter()
            .flat_map(|v| [v.x * h_f32, v.y * h_f32, v.z * h_f32])
            .collect();
        //    Triangles: nalgebra::Vector3<usize> → flat Vec<u32> indices.
        let indices: Vec<u32> = m
            .triangles
            .iter()
            .flat_map(|tri| [tri.x as u32, tri.y as u32, tri.z as u32])
            .collect();

        Ok(Mesh {
            vertices,
            indices,
            normals: None,
        })
    }
}

impl Default for FidgetKernel {
    fn default() -> Self {
        Self::new()
    }
}

/// Extract an `f64` from a `Value` (Int/Real/Scalar). Mirrors the OCCT
/// adapter's `extract_f64` (`crates/reify-kernel-occt/src/lib.rs:224`).
///
/// # Why this stays after the C4 tripwire landed (task #5751)
///
/// All four of fidget's numeric extraction sites are length-semantic and now
/// go through [`extract_length_f64`]; fidget's catch-all arm rejects every
/// other op, so no production caller remains. It is kept as the *ungated*
/// shape mirrored from the OCCT adapter — which still has five deliberately
/// ungated sites (3 dimensionless unit-normal components, 2 ANGLE) — and as
/// the reference side of the C4 accept/reject parity test, which asserts
/// `extract_length_f64` and `extract_f64` agree on disposition and payload for
/// every `Value` shape.
#[allow(dead_code)]
fn extract_f64(v: &Value) -> Result<f64, GeometryError> {
    v.as_f64()
        .ok_or_else(|| GeometryError::OperationFailed("expected numeric value".into()))
}

/// Length-semantic numeric extraction + the C4 kernel LENGTH tripwire.
///
/// Identical accept/reject disposition and `Ok` payload to [`extract_f64`];
/// the only differences are (a) a `tracing::warn!` naming op kind and field
/// when a non-LENGTH value arrives, (b) the opt-in debug assertion, and (c) an
/// `Err` string that names op kind and field instead of the bare
/// `"expected numeric value"`.
///
/// **A tripwire, not a gate** (PRD D5 / ratified decision 4): a violation is
/// *reported* and execution proceeds exactly as before. A fired tripwire means
/// a hole in the eval-layer gate (`required_length_value` /
/// `required_length_values`, `crates/reify-eval/src/geometry_ops.rs:482`/`:523`),
/// not a kernel bug. Canonical rationale, plus the C2 corollary about
/// `GeometryOp` construction routes, lives with the shared classifier in
/// `crates/reify-ir/src/kernel_validation.rs`. Contract:
/// `docs/prds/v0_6/units-length-gate-completion.md` C4/D5, boundary rows 13-14.
///
/// It is the SECOND, INDEPENDENT detection layer: the first is the closure
/// guard (leaf ι), which is not yet landed. The closure guard reasons about
/// where a value came from; this observes what actually arrived at the kernel
/// boundary. Neither subsumes the other, so this one keeps working if the
/// first is bypassed or has a hole.
///
/// All FOUR fidget numeric-extraction sites are length-semantic
/// (`Sphere.radius`, `Box.size_x`/`size_y`/`size_z`), so fidget has no
/// deliberately-ungated site; the OCCT adapter keeps five (3 dimensionless
/// unit-normal components, 2 ANGLE), enumerated in `kernel_validation.rs`.
///
/// The warn is emitted HERE rather than from `reify-ir` because the house
/// pattern for a kernel diagnostic is a `tracing::warn!` whose `target:` names
/// the emitting crate (`reify_kernel_gmsh::repair`,
/// `reify_kernel_manifold::kernel`), and because it keeps `reify-ir` — a
/// dependency of 13+ crates — free of a `tracing` edge. The message string
/// still comes from the single `kernel_validation.rs` formatter, so the two
/// kernels cannot drift.
fn extract_length_f64(
    v: &Value,
    op: &GeometryOp,
    field: &'static str,
) -> Result<f64, GeometryError> {
    let op_kind = op.kind_name();
    if let Some(msg) = reify_ir::check_length_field(op_kind, field, v) {
        tracing::warn!(
            target: "reify_kernel_fidget::length_tripwire",
            reason = "non_length_field",
            op_kind = op_kind,
            field = field,
            "{msg}"
        );
    }
    v.as_f64().ok_or_else(|| {
        GeometryError::OperationFailed(reify_ir::non_numeric_kernel_field_message(op_kind, field))
    })
}

/// Returns `true` iff `v` is both finite and strictly positive.
///
/// Centralises the `v.is_finite() && v > 0.0` predicate so that
/// `validate_positive_finite` and the `Box` arm's combined-dimension check
/// share a single definition; if the "positive-finite" contract ever tightens
/// (e.g. to exclude subnormals) only this site needs updating.
#[inline]
fn is_positive_finite(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

impl GeometryKernel for FidgetKernel {
    fn execute(&mut self, op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
        match op {
            // Input validation runs at the boundary so `sphere_tree` can
            // assume a finite positive radius.
            GeometryOp::Sphere { radius } => {
                let r = extract_length_f64(radius, op, "radius")?;
                if !is_positive_finite(r) {
                    return Err(GeometryError::OperationFailed(
                        SPHERE_RADIUS_MUST_BE_FINITE_POSITIVE.into(),
                    ));
                }
                let tree = Self::sphere_tree(r);
                Ok(self.insert_tree(tree))
            }
            GeometryOp::Box {
                size_x,
                size_y,
                size_z,
            } => {
                let x = extract_length_f64(size_x, op, "size_x")?;
                let y = extract_length_f64(size_y, op, "size_y")?;
                let z = extract_length_f64(size_z, op, "size_z")?;
                // Combined check: all three dimensions validated together so
                // a single shared const covers any failure.  Using
                // `BOX_DIMENSIONS_MUST_BE_FINITE_POSITIVE` (from
                // `reify_types`) makes the error string byte-identical to
                // OCCT's emission — structural, not just conventional.
                if !(is_positive_finite(x) && is_positive_finite(y) && is_positive_finite(z)) {
                    return Err(GeometryError::OperationFailed(
                        BOX_DIMENSIONS_MUST_BE_FINITE_POSITIVE.into(),
                    ));
                }
                let tree = Self::box_tree(x, y, z);
                Ok(self.insert_tree(tree))
            }
            GeometryOp::Union { left, right } => {
                let (a, b) = self.lookup_pair(*left, *right)?;
                let tree = a.min(b);
                Ok(self.insert_tree(tree))
            }
            GeometryOp::Intersection { left, right } => {
                let (a, b) = self.lookup_pair(*left, *right)?;
                let tree = a.max(b);
                Ok(self.insert_tree(tree))
            }
            GeometryOp::Difference { left, right } => {
                // Difference (left − right) is `max(a, neg(b))` — the
                // half-space outside `right` intersected with `left`.
                let (a, b) = self.lookup_pair(*left, *right)?;
                let tree = a.max(b.neg());
                Ok(self.insert_tree(tree))
            }
            GeometryOp::BatchDifference { operands } => {
                // `operands[0]` minus every later operand: the Difference
                // arm's `max(a, neg(b))`, folded over the tools in order.
                let (base, tools) = reify_ir::geometry::split_batch_difference_operands(operands)?;
                let mut tree = self.lookup(base)?;
                for &tool in tools {
                    tree = tree.max(self.lookup(tool)?.neg());
                }
                Ok(self.insert_tree(tree))
            }
            other => Err(unsupported_op(other, KernelId::Fidget)),
        }
    }

    /// Drop every SDF tree, keeping `next_id` so an id is never reused.
    fn reset(&mut self) {
        // Exhaustive (no `..`): a new field is a compile error here until it
        // is classified as cleared or kept.
        let Self { trees, next_id: _ } = self;
        trees.clear();
    }

    /// A dangling primary handle is `InvalidHandle` (PRD L6); every query on a
    /// live Sdf handle is unsupported, since queries need meshing first.
    fn query(&self, query: &GeometryQuery) -> Result<Value, QueryError> {
        let handle = query.primary_handle();
        if !self.trees.contains_key(&handle) {
            return Err(QueryError::InvalidHandle(handle));
        }
        Err(unsupported_query(query, KernelId::Fidget))
    }

    fn export(
        &self,
        handle: GeometryHandleId,
        format: ExportFormat,
        _writer: &mut dyn std::io::Write,
    ) -> Result<(), ExportError> {
        if !self.trees.contains_key(&handle) {
            return Err(ExportError::InvalidHandle(handle));
        }
        Err(unsupported_export_format(format, KernelId::Fidget))
    }

    /// Delegates to [`FidgetKernel::iso_mesh`] with `iso_value = 0.0` and
    /// `target_edge_length = tolerance`.
    ///
    /// Wired per PRD §8 task κ — the stub that returned
    /// `TessError::TessellationFailed("…§10.8…")` is replaced by real
    /// Manifold Dual Contouring via fidget-mesh.
    fn tessellate(&self, handle: GeometryHandleId, tolerance: f64) -> Result<Mesh, TessError> {
        self.iso_mesh(
            handle,
            &IsoMeshOptions {
                iso_value: 0.0,
                target_edge_length: tolerance,
            },
        )
    }
    // extract_edges, extract_faces, execute_with_history, query_many all use
    // the trait defaults — they error in the standard "not supported" fashion.

    reify_ir::no_kernel_capabilities!();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins the contract that `execute(GeometryOp::Sphere { radius })`
    /// returns a fresh handle with `repr: None`.
    ///
    /// # Architectural context
    ///
    /// A Fidget SDF [`Tree`] belongs to the [`ReprKind::Sdf`] family — an SDF
    /// is `f(x,y,z) → distance`, not a topology, so there is no meaningful
    /// B-rep sub-shape classification. `repr` must be `None` per task 3179's
    /// architectural decision (option (b)).
    ///
    /// - **Task 3093 review esc-3093-33**: The original semantic-abuse
    ///   acknowledgement — `insert_tree` once carried an inline comment "the
    ///   closest fine-grained classifier for 'implicit-surface-defined solid'",
    ///   explicitly noting the misclassification.
    /// - **Architectural rule**: `BRepKind` is a *B-rep sub-shape classifier
    ///   for OCCT handles*. Non-B-rep kernels (Mesh/Sdf/Voxel/VolumeMesh
    ///   families per [`ReprKind`]) have no B-rep sub-shape. `None` is
    ///   structurally honest and guards against re-filing `ReprKind::Sdf`
    ///   handles under a B-rep variant.
    #[test]
    fn fidget_kernel_execute_sphere_returns_handle_with_unclassified_repr() {
        let mut kernel = FidgetKernel::new();
        let result = kernel.execute(&GeometryOp::Sphere {
            radius: Value::Real(1.0),
        });
        let handle = result.expect("Sphere execution must succeed on FidgetKernel");
        assert!(handle.repr.is_none());
        assert_ne!(
            handle.id,
            GeometryHandleId::INVALID,
            "FidgetKernel must allocate a real handle id, not the INVALID sentinel",
        );
    }

    /// Pins the Box-primitive SDF construction (the standard Inigo-Quilez
    /// box SDF).
    #[test]
    fn fidget_kernel_execute_box_returns_handle() {
        let mut kernel = FidgetKernel::new();
        let result = kernel.execute(&GeometryOp::Box {
            size_x: Value::Real(2.0),
            size_y: Value::Real(2.0),
            size_z: Value::Real(2.0),
        });
        let handle = result.expect("Box execution must succeed on FidgetKernel");
        assert!(handle.repr.is_none());
        assert_ne!(handle.id, GeometryHandleId::INVALID);
    }

    /// Each size slot bounds the SDF on its own axis: the surface crosses zero
    /// between 0.9× and 1.1× that axis's half-extent. Distinct per-axis sizes
    /// make any slot transposition move a crossing and fail.
    #[test]
    fn fidget_box_size_slots_drive_the_x_y_z_extents() {
        let mut kernel = FidgetKernel::new();
        let handle = kernel
            .execute(&GeometryOp::Box {
                size_x: Value::length(2.0),
                size_y: Value::length(4.0),
                size_z: Value::length(6.0),
            })
            .expect("Box execution must succeed on FidgetKernel")
            .id;

        let on_axis = |axis: usize, coord: f32| {
            let mut p = [0.0_f32; 3];
            p[axis] = coord;
            kernel
                .evaluate_sdf_at(handle, p[0], p[1], p[2])
                .expect("SDF evaluation must succeed")
        };
        for (axis, half) in [(0, 1.0_f32), (1, 2.0), (2, 3.0)] {
            let inside = on_axis(axis, 0.9 * half);
            let outside = on_axis(axis, 1.1 * half);
            assert!(
                inside < 0.0,
                "axis {axis}: 0.9×half must be inside, sdf = {inside}"
            );
            assert!(
                outside > 0.0,
                "axis {axis}: 1.1×half must be outside, sdf = {outside}"
            );
        }
    }

    /// Helper: build two unit-radius spheres and return their handles.
    fn two_spheres(kernel: &mut FidgetKernel) -> (GeometryHandleId, GeometryHandleId) {
        let a = kernel
            .execute(&GeometryOp::Sphere {
                radius: Value::Real(1.0),
            })
            .expect("first Sphere");
        let b = kernel
            .execute(&GeometryOp::Sphere {
                radius: Value::Real(1.0),
            })
            .expect("second Sphere");
        (a.id, b.id)
    }

    #[test]
    fn fidget_kernel_execute_union_composes_two_spheres() {
        let mut kernel = FidgetKernel::new();
        let (left, right) = two_spheres(&mut kernel);
        let union = kernel
            .execute(&GeometryOp::Union { left, right })
            .expect("Union must succeed on FidgetKernel");
        assert!(union.repr.is_none());
        assert_ne!(union.id, GeometryHandleId::INVALID);
        assert_ne!(union.id, left);
        assert_ne!(union.id, right);
    }

    #[test]
    fn fidget_kernel_execute_difference_composes_two_spheres() {
        let mut kernel = FidgetKernel::new();
        let (left, right) = two_spheres(&mut kernel);
        let diff = kernel
            .execute(&GeometryOp::Difference { left, right })
            .expect("Difference must succeed on FidgetKernel");
        assert!(diff.repr.is_none());
        assert_ne!(diff.id, GeometryHandleId::INVALID);
        assert_ne!(diff.id, left);
        assert_ne!(diff.id, right);
    }

    fn sphere_of_radius(kernel: &mut FidgetKernel, radius: f64) -> GeometryHandleId {
        kernel
            .execute(&GeometryOp::Sphere {
                radius: Value::Real(radius),
            })
            .expect("Sphere build")
            .id
    }

    /// `BatchDifference` (task 5317) shares the `BooleanDifference`
    /// classifier, so this kernel executes it: on concentric spheres
    /// a (r = 3) minus b (r = 1) minus c (r = 2) is the shell 2 < r < 3, and
    /// it answers inside/outside exactly like the nested binary
    /// `Difference(Difference(a, b), c)`.
    #[test]
    fn fidget_kernel_execute_batch_difference_matches_nested_difference() {
        let mut kernel = FidgetKernel::new();
        let a = sphere_of_radius(&mut kernel, 3.0);
        let b = sphere_of_radius(&mut kernel, 1.0);
        let c = sphere_of_radius(&mut kernel, 2.0);
        let batched = kernel
            .execute(&GeometryOp::BatchDifference {
                operands: vec![a, b, c],
            })
            .expect("BatchDifference must succeed on FidgetKernel");
        assert!(batched.repr.is_none());
        assert_ne!(batched.id, GeometryHandleId::INVALID);
        for operand in [a, b, c] {
            assert_ne!(batched.id, operand, "the batch result is a fresh handle");
        }

        let a_minus_b = kernel
            .execute(&GeometryOp::Difference { left: a, right: b })
            .expect("Difference must succeed")
            .id;
        let nested = kernel
            .execute(&GeometryOp::Difference {
                left: a_minus_b,
                right: c,
            })
            .expect("Difference must succeed")
            .id;

        // (label, sample point on +x, inside a∖b∖c?)
        let samples: [(&str, f32, bool); 4] = [
            ("inside a only", 2.5, true),
            ("inside b (and c)", 0.5, false),
            ("inside c only", 1.5, false),
            ("outside all", 4.0, false),
        ];
        for (label, x, inside) in samples {
            let got = kernel.evaluate_sdf_at(batched.id, x, 0.0, 0.0).expect("eval batch");
            let want = kernel.evaluate_sdf_at(nested, x, 0.0, 0.0).expect("eval nested");
            assert_eq!(
                got < 0.0,
                want < 0.0,
                "{label}: batch SDF {got} and nested SDF {want} must agree on inside/outside"
            );
            assert_eq!(got < 0.0, inside, "{label}: batch SDF {got}");
        }
    }

    #[test]
    fn fidget_kernel_execute_batch_difference_rejects_a_lone_operand() {
        let mut kernel = FidgetKernel::new();
        let a = sphere_of_radius(&mut kernel, 1.0);
        match kernel.execute(&GeometryOp::BatchDifference { operands: vec![a] }) {
            Err(GeometryError::OperationFailed(msg)) => assert!(
                msg.contains("a base and at least one tool"),
                "the refusal must name the operand invariant, got {msg:?}"
            ),
            other => panic!("a one-operand BatchDifference must be OperationFailed, got {other:?}"),
        }
    }

    #[test]
    fn fidget_kernel_execute_intersection_composes_two_spheres() {
        let mut kernel = FidgetKernel::new();
        let (left, right) = two_spheres(&mut kernel);
        let inter = kernel
            .execute(&GeometryOp::Intersection { left, right })
            .expect("Intersection must succeed on FidgetKernel");
        assert!(inter.repr.is_none());
        assert_ne!(inter.id, GeometryHandleId::INVALID);
        assert_ne!(inter.id, left);
        assert_ne!(inter.id, right);
    }

    /// The execute catch-all is the shared reify-ir rejection naming the op
    /// and the fidget kernel.
    #[test]
    fn fidget_kernel_execute_unsupported_op_names_op_in_message() {
        let mut kernel = FidgetKernel::new();
        let ops = [
            GeometryOp::Fillet {
                target: GeometryHandleId(1),
                edges: vec![],
                radius: Value::Real(0.1),
            },
            GeometryOp::Translate {
                target: GeometryHandleId(1),
                dx: 0.0,
                dy: 0.0,
                dz: 0.0,
            },
        ];
        for op in &ops {
            let GeometryError::OperationFailed(want) =
                reify_ir::unsupported_op(op, KernelId::Fidget)
            else {
                panic!("the shared op rejection must be OperationFailed");
            };
            match kernel.execute(op) {
                Err(GeometryError::OperationFailed(got)) => assert_eq!(got, want),
                other => panic!("expected OperationFailed for {op:?}, got {other:?}"),
            }
        }
    }

    /// Sphere SDF must match the analytical formula to within 1e-5 at
    /// canonical sample points (origin → −r, on-surface → 0, outside → +d).
    #[test]
    fn fidget_kernel_evaluate_sdf_at_sphere_matches_analytical() {
        let mut kernel = FidgetKernel::new();
        let sphere = kernel
            .execute(&GeometryOp::Sphere {
                radius: Value::Real(1.0),
            })
            .expect("Sphere build");
        let h = sphere.id;

        let cases: &[(f32, f32, f32, f32)] = &[
            (0.0, 0.0, 0.0, -1.0),
            (1.0, 0.0, 0.0, 0.0),
            (2.0, 0.0, 0.0, 1.0),
            (0.5, 0.5, 0.5, (0.75_f32).sqrt() - 1.0),
        ];
        for &(x, y, z, expected) in cases {
            let got = kernel
                .evaluate_sdf_at(h, x, y, z)
                .expect("eval must succeed");
            assert!(
                (got - expected).abs() < 1e-5,
                "sphere SDF({x},{y},{z}): expected {expected}, got {got}",
            );
        }
    }

    /// Box SDF must match the analytical formula on canonical axis points
    /// for the unit cube (full extents 2×2×2, half-extents 1).
    #[test]
    fn fidget_kernel_evaluate_sdf_at_box_matches_analytical() {
        let mut kernel = FidgetKernel::new();
        let cube = kernel
            .execute(&GeometryOp::Box {
                size_x: Value::Real(2.0),
                size_y: Value::Real(2.0),
                size_z: Value::Real(2.0),
            })
            .expect("Box build");
        let h = cube.id;

        let cases: &[(f32, f32, f32, f32)] = &[
            // origin: deepest interior point — distance to each face = 1
            (0.0, 0.0, 0.0, -1.0),
            // on +X face
            (1.0, 0.0, 0.0, 0.0),
            // 1 unit beyond +X face
            (2.0, 0.0, 0.0, 1.0),
            // on +Y face
            (0.0, 1.0, 0.0, 0.0),
            // on +Z face
            (0.0, 0.0, 1.0, 0.0),
        ];
        for &(x, y, z, expected) in cases {
            let got = kernel
                .evaluate_sdf_at(h, x, y, z)
                .expect("eval must succeed");
            assert!(
                (got - expected).abs() < 1e-5,
                "box SDF({x},{y},{z}): expected {expected}, got {got}",
            );
        }
    }

    /// On a LIVE handle, `query` and `export` each return the shared reify-ir
    /// rejection naming the query or export format and the fidget kernel.
    ///
    /// `tessellate` is no longer in this test: per PRD §8 task κ, the
    /// formerly-stubbed error path was replaced by real meshing via
    /// `iso_mesh`. The `fidget_kernel_tessellate_sphere_produces_nonempty_mesh`
    /// test covers the new contract; `fidget_kernel_iso_mesh_unknown_handle_errors`
    /// pins the `InvalidHandle` path.
    #[test]
    fn fidget_kernel_query_and_export_return_the_shared_rejection() {
        let mut kernel = FidgetKernel::new();
        let live = kernel
            .execute(&GeometryOp::Sphere {
                radius: Value::Real(1.0),
            })
            .expect("Sphere execution must succeed on FidgetKernel")
            .id;

        // (a) query
        let query = GeometryQuery::Volume(live);
        let QueryError::QueryFailed(want) = reify_ir::unsupported_query(&query, KernelId::Fidget)
        else {
            panic!("the shared query rejection must be QueryFailed");
        };
        match kernel.query(&query) {
            Err(QueryError::QueryFailed(got)) => assert_eq!(got, want),
            other => panic!("expected QueryFailed, got {other:?}"),
        }

        // (b) export
        let ExportError::FormatError(want) =
            reify_ir::unsupported_export_format(ExportFormat::Step, KernelId::Fidget)
        else {
            panic!("the shared export rejection must be FormatError");
        };
        let mut sink: Vec<u8> = Vec::new();
        match kernel.export(live, ExportFormat::Step, &mut sink) {
            Err(ExportError::FormatError(got)) => assert_eq!(got, want),
            other => panic!("expected FormatError, got {other:?}"),
        }
        assert!(sink.is_empty(), "a rejected export must write nothing");
    }

    /// A never-minted handle is named before the kind is refused (PRD L6):
    /// `query` and `export` report `InvalidHandle` carrying that id.
    #[test]
    fn fidget_kernel_query_and_export_on_a_dangling_handle_report_invalid_handle() {
        let kernel = FidgetKernel::new();
        let d = GeometryHandleId(999);

        for query in [
            GeometryQuery::Volume(d),
            GeometryQuery::BoundingBox(d),
            GeometryQuery::Distance { from: d, to: d },
        ] {
            match kernel.query(&query) {
                Err(QueryError::InvalidHandle(id)) => {
                    assert_eq!(id, d, "{}", query.kind_name())
                }
                other => panic!(
                    "{}: expected InvalidHandle({d:?}), got {other:?}",
                    query.kind_name()
                ),
            }
        }

        let mut sink: Vec<u8> = Vec::new();
        for format in [ExportFormat::Step, ExportFormat::Stl] {
            match kernel.export(d, format, &mut sink) {
                Err(ExportError::InvalidHandle(id)) => assert_eq!(id, d, "{format:?}"),
                other => panic!("{format:?}: expected InvalidHandle({d:?}), got {other:?}"),
            }
        }
        assert!(sink.is_empty(), "a rejected export must write nothing");
    }

    /// `evaluate_sdf_at` on an unknown handle reports `InvalidHandle`, as the trait query path does.
    #[test]
    fn fidget_kernel_evaluate_sdf_at_unknown_handle_returns_invalid_handle() {
        let kernel = FidgetKernel::new();
        let err = kernel
            .evaluate_sdf_at(GeometryHandleId(999), 0.0, 0.0, 0.0)
            .expect_err("unknown handle must error");
        match err {
            QueryError::InvalidHandle(id) => assert_eq!(id, GeometryHandleId(999)),
            other => panic!("expected InvalidHandle, got {other:?}"),
        }
    }

    /// `execute(Sphere)` must reject every non-positive or non-finite radius
    /// with `GeometryError::OperationFailed` whose message contains both
    /// `"sphere radius"` and `"finite positive"`.  The integer-coercion path
    /// (`Value::Int(-1)`) is included to confirm that the check runs on the
    /// `f64` produced by `extract_f64`, not on the raw `Value` tag.
    ///
    /// A valid `Value::Real(1.0)` sanity case at the end is a regression
    /// guard that the helper does not over-reject.
    #[test]
    fn fidget_kernel_execute_sphere_rejects_invalid_radius() {
        let bad_radii: &[Value] = &[
            Value::Real(-1.0),
            Value::Real(0.0),
            Value::Real(f64::NAN),
            Value::Real(f64::INFINITY),
            Value::Real(f64::NEG_INFINITY),
            Value::Int(-1),
        ];

        for radius in bad_radii {
            let mut kernel = FidgetKernel::new();
            let result = kernel.execute(&GeometryOp::Sphere {
                radius: radius.clone(),
            });
            match result {
                Err(GeometryError::OperationFailed(msg)) => {
                    assert_eq!(
                        msg.as_str(),
                        SPHERE_RADIUS_MUST_BE_FINITE_POSITIVE,
                        "sphere-radius rejection message must be byte-identical to the shared const; radius={radius:?}, got {msg:?}",
                    );
                }
                Ok(handle) => panic!(
                    "execute(Sphere) with radius={radius:?} must fail, but returned Ok({handle:?})",
                ),
                Err(other) => panic!(
                    "execute(Sphere) with radius={radius:?} must return \
                     OperationFailed, got {other:?}",
                ),
            }
        }

        // Sanity: a valid radius must still succeed (regression guard).
        let mut kernel = FidgetKernel::new();
        kernel
            .execute(&GeometryOp::Sphere {
                radius: Value::Real(1.0),
            })
            .expect("execute(Sphere) with radius=1.0 must succeed");
    }

    /// `execute(Box)` must reject every triple that contains a non-positive or
    /// non-finite dimension with `GeometryError::OperationFailed` whose
    /// message contains both `"box dimensions"` and `"finite positive"`.
    ///
    /// Each bad-axis case exercises a single invalid dimension while keeping
    /// the other two valid, plus one all-bad case. A sanity triple
    /// `(2.0, 2.0, 2.0)` at the end confirms the helper does not
    /// over-reject.
    #[test]
    fn fidget_kernel_execute_box_rejects_invalid_dimensions() {
        // (size_x, size_y, size_z) triples — each has at least one bad axis.
        let bad_triples: &[(Value, Value, Value)] = &[
            // negative size_x
            (Value::Real(-1.0), Value::Real(1.0), Value::Real(1.0)),
            // zero size_y
            (Value::Real(1.0), Value::Real(0.0), Value::Real(1.0)),
            // NaN size_z
            (Value::Real(1.0), Value::Real(1.0), Value::Real(f64::NAN)),
            // +Inf size_x
            (
                Value::Real(f64::INFINITY),
                Value::Real(1.0),
                Value::Real(1.0),
            ),
            // -Inf size_y
            (
                Value::Real(1.0),
                Value::Real(f64::NEG_INFINITY),
                Value::Real(1.0),
            ),
            // all bad
            (Value::Real(-1.0), Value::Real(-2.0), Value::Real(-3.0)),
        ];

        for (size_x, size_y, size_z) in bad_triples {
            let mut kernel = FidgetKernel::new();
            let result = kernel.execute(&GeometryOp::Box {
                size_x: size_x.clone(),
                size_y: size_y.clone(),
                size_z: size_z.clone(),
            });
            match result {
                Err(GeometryError::OperationFailed(msg)) => {
                    assert_eq!(
                        msg.as_str(),
                        BOX_DIMENSIONS_MUST_BE_FINITE_POSITIVE,
                        "box-dimensions rejection message must be byte-identical to the shared const; triple=({size_x:?},{size_y:?},{size_z:?}), got {msg:?}",
                    );
                }
                Ok(handle) => panic!(
                    "execute(Box) with ({size_x:?},{size_y:?},{size_z:?}) must fail, but returned Ok({handle:?})",
                ),
                Err(other) => panic!(
                    "execute(Box) with ({size_x:?},{size_y:?},{size_z:?}) must return \
                     OperationFailed, got {other:?}",
                ),
            }
        }

        // Sanity: valid dimensions must still succeed (regression guard).
        let mut kernel = FidgetKernel::new();
        kernel
            .execute(&GeometryOp::Box {
                size_x: Value::Real(2.0),
                size_y: Value::Real(2.0),
                size_z: Value::Real(2.0),
            })
            .expect("execute(Box) with valid dimensions must succeed");
    }

    /// `iso_mesh` on a sphere SDF must produce a non-empty mesh with valid
    /// geometry: at least one vertex and one triangle, with vertex count and
    /// index count both divisible by 3.
    #[test]
    fn fidget_kernel_iso_mesh_sphere_produces_nonempty_mesh() {
        use crate::IsoMeshOptions;
        let mut kernel = FidgetKernel::new();
        let sphere = kernel
            .execute(&GeometryOp::Sphere {
                radius: Value::Real(1.0),
            })
            .expect("Sphere build");
        let result = kernel.iso_mesh(sphere.id, &IsoMeshOptions::default());
        let mesh = result.expect("iso_mesh on sphere must succeed");
        assert!(
            !mesh.vertices.is_empty(),
            "iso_mesh must produce at least one vertex; got {} vertices",
            mesh.vertices.len(),
        );
        assert_eq!(
            mesh.vertices.len() % 3,
            0,
            "vertex count must be divisible by 3 (flat xyz layout); got {}",
            mesh.vertices.len(),
        );
        assert!(
            !mesh.indices.is_empty(),
            "iso_mesh must produce at least one index; got {} indices",
            mesh.indices.len(),
        );
        assert_eq!(
            mesh.indices.len() % 3,
            0,
            "index count must be divisible by 3 (triangle list); got {}",
            mesh.indices.len(),
        );
    }

    /// `iso_mesh` on an unknown handle must return `Err(TessError::InvalidHandle(_))`.
    #[test]
    fn fidget_kernel_iso_mesh_unknown_handle_errors() {
        use crate::IsoMeshOptions;
        let kernel = FidgetKernel::new();
        let result = kernel.iso_mesh(GeometryHandleId(999), &IsoMeshOptions::default());
        match result {
            Err(TessError::InvalidHandle(id)) => {
                assert_eq!(id, GeometryHandleId(999), "must report the invalid handle id");
            }
            Ok(_) => panic!("iso_mesh on unknown handle must fail"),
            Err(other) => panic!("expected InvalidHandle, got {:?}", other),
        }
    }

    /// `tessellate(handle, tolerance)` must now succeed and return a non-empty
    /// mesh (it delegates to `iso_mesh` with `iso_value=0.0`).  Verifies that
    /// the trait's previously-stubbed error path is replaced by real meshing.
    #[test]
    fn fidget_kernel_tessellate_sphere_produces_nonempty_mesh() {
        let mut kernel = FidgetKernel::new();
        let sphere = kernel
            .execute(&GeometryOp::Sphere {
                radius: Value::Real(1.0),
            })
            .expect("Sphere build");
        // tolerance = 0.5 → depth = ceil(log2(16/0.5)) = ceil(5.0) = 5
        let result = kernel.tessellate(sphere.id, 0.5);
        let mesh = result.expect("tessellate on sphere must succeed");
        assert!(
            !mesh.vertices.is_empty(),
            "tessellate must produce at least one vertex; got {}",
            mesh.vertices.len(),
        );
        assert_eq!(
            mesh.indices.len() % 3,
            0,
            "index count must be divisible by 3; got {}",
            mesh.indices.len(),
        );
    }

    /// Pins the stable contract that the FIRST missing handle is the one
    /// named in `InvalidReference` — `left` is checked before `right`.
    #[test]
    fn fidget_kernel_execute_boolean_with_unknown_handle_returns_invalid_reference() {
        let mut kernel = FidgetKernel::new();
        let bogus_left = GeometryHandleId(999);
        let bogus_right = GeometryHandleId(1000);
        let result = kernel.execute(&GeometryOp::Union {
            left: bogus_left,
            right: bogus_right,
        });
        match result {
            Err(GeometryError::InvalidReference(id)) => {
                assert_eq!(id, bogus_left, "first missing handle must be named");
            }
            other => panic!(
                "expected Err(InvalidReference({:?})), got {:?}",
                bogus_left, other
            ),
        }
    }

    // ── C4 kernel LENGTH tripwire (task #5751) ───────────────────────────────
    //
    // Boundary rows 13/14 of `docs/prds/v0_6/units-length-gate-completion.md`
    // through the real fidget kernel path. The tripwire is a DETECTOR, never
    // a gate: every one of these asserts the `execute` result is unchanged.

    /// A bare `Value::Real` at each of Box's three length fields emits one
    /// diagnostic per field, naming the op kind and that field — and `execute`
    /// still returns `Ok`.
    #[test]
    fn fidget_kernel_execute_box_bare_length_emits_tripwire_diagnostic() {
        let mut kernel = FidgetKernel::new();
        let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
        let result = tracing::subscriber::with_default(subscriber, || {
            kernel.execute(&GeometryOp::Box {
                size_x: Value::Real(2.0),
                size_y: Value::Real(2.0),
                size_z: Value::Real(2.0),
            })
        });

        capture.assert_count_and_any_message_contains(3, "Box");
        capture.assert_any_event_field_contains("field", "size_x");
        capture.assert_any_event_field_contains("field", "size_y");
        capture.assert_any_event_field_contains("field", "size_z");
        assert!(
            result.is_ok(),
            "the tripwire is a detector, not a gate: {result:?}"
        );
    }

    /// The single-field case: the diagnostic names BOTH the op kind and the
    /// field in one message.
    #[test]
    fn fidget_kernel_execute_sphere_bare_radius_names_op_kind_and_field() {
        let mut kernel = FidgetKernel::new();
        let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
        let result = tracing::subscriber::with_default(subscriber, || {
            kernel.execute(&GeometryOp::Sphere {
                radius: Value::Real(1.0),
            })
        });

        capture.assert_count(1);
        let msg = &capture.messages()[0];
        assert!(msg.contains("Sphere"), "{msg}");
        assert!(msg.contains("radius"), "{msg}");
        capture.assert_any_event_field_contains("op_kind", "Sphere");
        capture.assert_any_event_field_contains("field", "radius");
        assert!(result.is_ok(), "{result:?}");
    }

    /// Negative control: a properly dimensioned LENGTH value emits ZERO
    /// diagnostics. Without this, a formatter that always fires would pass
    /// every other assertion here.
    #[test]
    fn fidget_kernel_execute_dimensioned_length_emits_no_tripwire_diagnostic() {
        let mut kernel = FidgetKernel::new();
        let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
        let result = tracing::subscriber::with_default(subscriber, || {
            kernel.execute(&GeometryOp::Box {
                size_x: Value::length(0.002),
                size_y: Value::length(0.002),
                size_z: Value::length(0.002),
            })
        });

        capture.assert_count(0);
        assert!(result.is_ok(), "{result:?}");
    }

    /// Boundary row 13 through the real kernel path, half 1 (op kind).
    ///
    /// `#[cfg(debug_assertions)]` is mandatory: in release the assertion is
    /// compiled out and an ungated `#[should_panic]` would falsely pass.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "Sphere")]
    fn fidget_armed_bare_length_panics_naming_the_op_kind() {
        let _g = reify_ir::arm_length_tripwire_assert();
        let mut kernel = FidgetKernel::new();
        let _ = kernel.execute(&GeometryOp::Sphere {
            radius: Value::Real(1.0),
        });
    }

    /// Boundary row 13 through the real kernel path, half 2 (field name).
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "radius")]
    fn fidget_armed_bare_length_panics_naming_the_field() {
        let _g = reify_ir::arm_length_tripwire_assert();
        let mut kernel = FidgetKernel::new();
        let _ = kernel.execute(&GeometryOp::Sphere {
            radius: Value::Real(1.0),
        });
    }

    /// Completeness: ALL FOUR fidget length fields are gated. A site left on
    /// the plain context-free `extract_f64` fails here.
    #[test]
    fn fidget_length_field_enumeration_is_complete() {
        // (op under test, op kind token, field name) — a bare `Value::Real`
        // in the field under test, dimensioned LENGTH everywhere else, so the
        // single expected diagnostic is unambiguous.
        let cases: Vec<(GeometryOp, &str, &str)> = vec![
            (
                GeometryOp::Sphere {
                    radius: Value::Real(1.0),
                },
                "Sphere",
                "radius",
            ),
            (
                GeometryOp::Box {
                    size_x: Value::Real(2.0),
                    size_y: Value::length(0.002),
                    size_z: Value::length(0.002),
                },
                "Box",
                "size_x",
            ),
            (
                GeometryOp::Box {
                    size_x: Value::length(0.002),
                    size_y: Value::Real(2.0),
                    size_z: Value::length(0.002),
                },
                "Box",
                "size_y",
            ),
            (
                GeometryOp::Box {
                    size_x: Value::length(0.002),
                    size_y: Value::length(0.002),
                    size_z: Value::Real(2.0),
                },
                "Box",
                "size_z",
            ),
        ];

        for (op, op_kind, field) in cases {
            let mut kernel = FidgetKernel::new();
            let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
            tracing::subscriber::with_default(subscriber, || {
                let _ = kernel.execute(&op);
            });
            capture.assert_count_and_any_message_contains(1, op_kind);
            capture.assert_any_event_field_contains("field", field);
            assert_eq!(
                capture.messages()[0],
                reify_ir::check_length_field(op_kind, field, &Value::Real(1.0))
                    .expect("a bare Real is a violation"),
                "{op_kind}.{field}: the kernel must emit the shared formatter's \
                 string verbatim, not a re-rolled literal"
            );
        }
    }

    /// C4's "legacy fixtures stay green" half for this kernel: with NO
    /// subscriber and NO arm, a bare-`Value::Real` Box behaves exactly as it
    /// did before the tripwire — mirrors `fidget_kernel_execute_box_returns_handle`.
    #[test]
    fn fidget_bare_value_fixtures_stay_green_without_subscriber_or_arm() {
        assert!(!reify_ir::length_tripwire_assert_armed());
        let mut kernel = FidgetKernel::new();
        let handle = kernel
            .execute(&GeometryOp::Box {
                size_x: Value::Real(2.0),
                size_y: Value::Real(2.0),
                size_z: Value::Real(2.0),
            })
            .expect("Box execution must still succeed on FidgetKernel");
        assert!(handle.repr.is_none());
        assert_ne!(handle.id, GeometryHandleId::INVALID);
    }

    /// **C4 accept/reject parity (step-9A).**
    ///
    /// For every `Value` shape, `extract_length_f64` and `extract_f64` agree on
    /// the accept/reject DISPOSITION, and where both accept, on the `f64`
    /// payload bit-for-bit.
    ///
    /// Error STRINGS are deliberately excluded from the parity claim: C4 itself
    /// requires the length-field error to change from the bare
    /// `"expected numeric value"` to one naming op kind and field. An error
    /// message is not accept/reject behaviour — the same inputs are still
    /// `Err`, only the string improves — so this asserts the upgrade instead.
    #[test]
    fn fidget_length_tripwire_never_changes_accept_reject() {
        let op = GeometryOp::Sphere {
            radius: Value::Real(2.0),
        };
        let cases = vec![
            Value::Int(2),
            Value::Real(2.0),
            Value::length(2.0),
            Value::Scalar {
                si_value: 2.0,
                dimension: reify_core::DimensionVector::MASS,
            },
            Value::String("x".into()),
            Value::Undef,
        ];
        for v in cases {
            let gated = extract_length_f64(&v, &op, "radius");
            let plain = extract_f64(&v);
            assert_eq!(
                gated.is_ok(),
                plain.is_ok(),
                "disposition diverged for {v:?}"
            );
            match (gated, plain) {
                (Ok(a), Ok(b)) => assert_eq!(a.to_bits(), b.to_bits(), "payload diverged for {v:?}"),
                (Err(GeometryError::OperationFailed(s)), Err(_)) => {
                    assert!(s.contains("Sphere"), "{v:?}: {s}");
                    assert!(s.contains("radius"), "{v:?}: {s}");
                    assert!(
                        !s.contains("expected numeric value"),
                        "{v:?}: still the bare legacy string: {s}"
                    );
                }
                (g, p) => panic!("unexpected pairing for {v:?}: {g:?} vs {p:?}"),
            }
        }
    }

    /// **Release contract, boundary row 14 (step-9C).**
    ///
    /// In a release build the assertion is compiled out entirely, so even with
    /// the arm held a bare-`Value::Real` `execute` must (i) not panic,
    /// (ii) still emit the diagnostic naming op kind and field, and (iii) return
    /// the SAME disposition as the dimensioned control.
    ///
    /// This is the half a debug-only test cannot reach. It executes for real on
    /// the merge gate, which forces `--profile both` (`scripts/verify.sh`,
    /// `DF_VERIFY_ROLE=merge`).
    #[cfg(not(debug_assertions))]
    #[test]
    fn fidget_release_armed_bare_length_reports_without_panicking() {
        let _g = reify_ir::arm_length_tripwire_assert();
        assert!(reify_ir::length_tripwire_assert_armed());

        let mut kernel = FidgetKernel::new();
        let (subscriber, capture) = reify_test_support::warn_capturing_subscriber();
        let bare = tracing::subscriber::with_default(subscriber, || {
            kernel.execute(&GeometryOp::Box {
                size_x: Value::Real(0.002),
                size_y: Value::Real(0.002),
                size_z: Value::Real(0.002),
            })
        });

        capture.assert_count_and_any_message_contains(3, "Box");
        capture.assert_any_event_field_contains("field", "size_x");

        // Same SI magnitudes, properly dimensioned: the disposition must match.
        let control = kernel.execute(&GeometryOp::Box {
            size_x: Value::length(0.002),
            size_y: Value::length(0.002),
            size_z: Value::length(0.002),
        });
        assert_eq!(
            bare.is_ok(),
            control.is_ok(),
            "armed release build changed the accept/reject disposition: \
             bare={bare:?} control={control:?}"
        );
    }

    #[test]
    fn fidget_serves_no_capability() {
        use reify_test_support::kernel_capabilities::{
            assert_served_capabilities_match_source, served_capabilities,
        };

        let mut k = FidgetKernel::new();
        assert_served_capabilities_match_source(&mut k, include_str!("kernel.rs"), "FidgetKernel");
        assert!(served_capabilities(&mut k).is_empty());
    }
}
