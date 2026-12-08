//! The operation classifier and the kernel capability descriptor.

use super::handle::ReprKind;

/// Multi-kernel operation classifier.
///
/// Names every operation a geometry kernel might claim to support. The pair
/// `(Operation, ReprKind)` in [`CapabilityDescriptor::supports`] reads as
/// "this kernel can perform `Operation` and produce `ReprKind`". For ops
/// that consume a geometric input — Booleans, Modify, Transform,
/// Pattern — the `ReprKind` is **both** the input repr the kernel
/// consumes and the output repr it produces. This mirrors the dispatcher's `current_repr == demanded`
/// final-stage probe in `crates/reify-eval/src/dispatcher.rs`: the gate
/// fires only when the currently-realised repr already equals `demanded`,
/// which by this invariant is also the repr the kernel expects on input.
/// For ops with no geometric input — Primitives, Curves, and all eight
/// profile-consuming Sweep variants — the `ReprKind` names only the
/// produced output repr; callers signal this by passing
/// `available = {demanded}` so the BFS treats the demanded repr as
/// trivially in scope without a conversion step. All current Sweep
/// variants (SweepExtrude, SweepRevolve, etc.) consume a 2D
/// curve/profile not tracked in the `ReprKind` lattice, so e.g.
/// `(SweepExtrude, BRep)` for an OCCT adapter means "produces a BRep
/// body"; callers pass `available = {BRep}` accordingly. Curve ops
/// (CurveArc, CurveHelix, etc.) produce BRep edges/wires in OCCT (the
/// only kernel currently registering Curve ops); adapters declare
/// `(CurveArc, BRep)` and similar, and callers pass
/// `available = {demanded}` since curve inputs are scalar parameters,
/// not [`ReprKind`]-tracked geometry. (The v0.2 dispatcher tests do
/// not yet exercise Curve dispatch; this is forward-looking for
/// kernel-adapter authors.) For
/// [`Operation::Convert { from }`] entries, `from` is the
/// input repr and the second tuple element is the output repr — the only
/// shape where the two diverge. Conversions
/// across representation families are modelled here as
/// [`Operation::Convert { from }`] so that the dispatcher's BFS can expand
/// across reprs uniformly over a single feasibility table (PRD
/// `docs/prds/v0_2/multi-kernel.md` "Capability descriptor": `supports:
/// Vec<(Operation, ReprKind)>` is the single feasibility table — no separate
/// `conversions` field).
///
/// Variants enumerate the v0.1 op surface (Booleans×3, Primitives×4,
/// Modify×5, Transform×4, Pattern×5, Sweep×8, Curve×6) plus the v0.2
/// multi-kernel `Convert { from }` variant (one logical entry per source
/// `ReprKind`). Each variant is a coarse op classifier: parameters that vary
/// per call site (e.g. fillet radius, sphere centre) live on
/// [`GeometryOp`], not here. This enum is `Hash + Eq + Copy + Debug` so it
/// can act as a `HashMap`/`BTreeMap` key in the dispatcher.
///
/// [`GeometryOp`]: crate::geometry::GeometryOp
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub enum Operation {
    // ── Booleans ─────────────────────────────────────────────────────────────
    /// Boolean union of two solids/meshes/SDFs.
    BooleanUnion,
    /// Boolean difference (left − right).
    BooleanDifference,
    /// Boolean intersection.
    BooleanIntersection,

    // ── Primitives ───────────────────────────────────────────────────────────
    /// Box primitive (centred at origin, axis-aligned).
    PrimitiveBox,
    /// Cylinder primitive (along Z axis).
    PrimitiveCylinder,
    /// Sphere primitive.
    PrimitiveSphere,
    /// Tube primitive (hollow cylinder).
    PrimitiveTube,
    /// Cone (or frustum) primitive along Z axis.
    PrimitiveCone,
    /// Wedge (trapezoidal prism) primitive with bbox corner at origin.
    PrimitiveWedge,
    /// Torus primitive (ring about the Z axis; non-convex).
    PrimitiveTorus,
    /// Half-space primitive (unbounded solid on one side of a plane).
    PrimitiveHalfSpace,

    // ── Modify (local edits to a single shape) ──────────────────────────────
    /// Fillet (round) edges by radius.
    ModifyFillet,
    /// Chamfer edges by distance.
    ModifyChamfer,
    /// Shell (hollow out) by thickness.
    ModifyShell,
    /// Draft faces by angle.
    ModifyDraft,
    /// Thicken a surface by offset.
    ModifyThicken,
    /// Offset a face ±width/2 and cap into a centered slab solid.
    ModifyZoneSlab,
    /// Offset a solid outward/inward by distance.
    ModifyOffsetSolid,
    /// Offset a surface along its normal by distance (Skin/surface mode).
    ModifyOffsetSurface,
    /// Offset a planar curve by distance, producing a fresh curve.
    ModifyOffsetCurve,

    // ── Transform (rigid / scale) ───────────────────────────────────────────
    /// Translate by vector.
    TransformTranslate,
    /// Rotate around an axis (origin-centred).
    TransformRotate,
    /// Scale (uniform or non-uniform).
    TransformScale,
    /// Rotate around an arbitrary axis.
    TransformRotateAround,
    /// Apply a fully-evaluated rigid transform (unit quaternion + translation)
    /// via TopLoc_Location. Backs the `GeometryOp::ApplyTransform` IR op
    /// emitted by sub-placement / FK frames.
    TransformApplyTransform,
    /// Apply a fully-evaluated general affine map (3×3 dimensionless linear +
    /// Length translation) via gp_GTrsf. Backs the `GeometryOp::AffineApply`
    /// IR op emitted by `affine_apply`. Distinct from `TransformApplyTransform`
    /// (rigid-only, gp_Trsf): this variant carries a non-rigid map (scale,
    /// shear, reflection).
    TransformAffineApply,

    // ── Pattern (replicate) ─────────────────────────────────────────────────
    /// Linear pattern along an axis.
    PatternLinear,
    /// Circular pattern around an axis.
    PatternCircular,
    /// Mirror across a plane.
    PatternMirror,
    /// Linear pattern along two axes (grid).
    PatternLinear2D,
    /// Arbitrary placement list.
    PatternArbitrary,

    // ── Sweep (extrude / revolve / loft / pipe) ─────────────────────────────
    /// Loft through a sequence of profiles.
    SweepLoft,
    /// Extrude a profile linearly.
    SweepExtrude,
    /// Revolve a profile around an axis.
    SweepRevolve,
    /// Sweep a profile along a path.
    SweepSweep,
    /// Symmetric extrude (both directions).
    SweepExtrudeSymmetric,
    /// Infinite extrude: extrude a profile to (semi-)infinity along an axis,
    /// yielding an UNBOUNDED solid.
    SweepExtrudeInfinite,
    /// Sweep with explicit guide rails.
    SweepSweepGuided,
    /// Loft with explicit guide rails.
    SweepLoftGuided,
    /// Pipe along a path.
    SweepPipe,

    // ── Curve (1D primitives) ───────────────────────────────────────────────
    /// Line segment.
    CurveLineSegment,
    /// Arc.
    CurveArc,
    /// Helix.
    CurveHelix,
    /// Interpolated curve through points.
    CurveInterpCurve,
    /// Bezier curve from control points.
    CurveBezierCurve,
    /// NURBS curve.
    CurveNurbsCurve,

    // ── Profile (2D face producers) ─────────────────────────────────────────
    /// Axis-aligned rectangular face centred at origin in the XY plane.
    ProfileRectangle,
    /// Circular face (disk) centred at origin in the XY plane.
    ProfileCircle,
    /// Closed planar polygon face in the XY plane (variadic vertex list).
    ProfilePolygon,
    /// Ellipse face (filled ellipse disk) centred at origin in the XY plane.
    ProfileEllipse,

    // ── Surface (free-form, non-planar producers) ────────────────────────────
    /// NURBS surface (free-form patch, non-planar, non-closed).
    SurfaceNurbs,
    /// Isosurface extraction (marching cubes) from a voxel grid — the
    /// Voxel→Mesh anchor op (task 4999, PRD
    /// `docs/prds/v0_3/voxel-to-mesh-surfacing.md`). Classified Voxel-only-input
    /// (see `classify_op_input_reprs` in `reify-eval/src/engine_build.rs`);
    /// never a terminal `OcctKernel::execute()` target (C-1) — realized via a
    /// Voxel→Mesh conversion edge feeding this Mesh-repr anchor.
    Surface,

    // ── Convert (representation change) ─────────────────────────────────────
    /// Convert geometry from one [`ReprKind`] family to another. The pair
    /// `(Convert { from: BRep }, Mesh)` in a kernel's `supports` table reads
    /// as "this kernel can convert BRep input to Mesh output" (e.g. OCCT
    /// tessellation). The destination repr is the second element of the
    /// `supports` tuple, not encoded here.
    Convert { from: ReprKind },
}

/// Per-kernel feasibility table for v0.2 multi-kernel dispatch.
///
/// Each entry `(op, repr)` in [`Self::supports`] declares that this kernel
/// can perform `op` and produce a result of representation family `repr`.
/// Conversions are encoded as [`Operation::Convert { from }`] so the
/// dispatcher's BFS can expand across reprs uniformly over a single table.
///
/// PRD `docs/prds/v0_2/multi-kernel.md` "Capability descriptor": the
/// descriptor is a feasibility table only — there is no `cost_hint`, no
/// `error_factor`, and no separate `conversions` field. The dispatcher in
/// `crates/reify-eval/src/dispatcher.rs` ranks plans by conversion-stage
/// count alone, with lexicographic tie-breaking on the registered kernel
/// name.
///
/// Co-located with [`ReprKind`] and [`GeometryKernel`] so that future
/// kernel-adapter crates (`-manifold`, `-fidget`, `-openvdb`) — which
/// depend on `reify-types` for the dependency-inverted `GeometryKernel`
/// trait but deliberately NOT on `reify-compiler` or `reify-eval` — can
/// construct descriptors without pulling in dispatch logic.
///
/// [`GeometryKernel`]: crate::geometry::GeometryKernel
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapabilityDescriptor {
    /// The pairs `(op, repr)` this kernel claims to support.
    ///
    /// For ops that consume a geometric input (Booleans, Modify, Transform,
    /// Pattern), `repr` is **both** the input repr the kernel consumes and
    /// the output repr it produces. The
    /// dispatcher's `current_repr == demanded` gate
    /// (in `crates/reify-eval/src/dispatcher.rs`) confirms both
    /// simultaneously: the popped repr must equal `demanded`, and by this
    /// invariant that same equality also confirms the kernel's expected input
    /// repr. A kernel that converts `Mesh` input to a `BRep` result for
    /// [`Operation::BooleanUnion`] MUST NOT declare `(BooleanUnion, BRep)` —
    /// that entry reads as BRep→BRep. Declare
    /// `(Convert { from: Mesh }, BRep)` instead and let the dispatcher chain
    /// the conversion before a BRep-native union kernel.
    ///
    /// For ops with no geometric input — Primitives, Curves, and all
    /// profile-consuming Sweep variants — `repr` names only the produced
    /// output repr; callers signal this by passing `available = {demanded}`
    /// so the BFS treats the demanded repr as trivially in scope. All
    /// current Sweep variants consume a 2D profile/curve not tracked in
    /// the `ReprKind` lattice, so e.g. `(SweepExtrude, BRep)` names only
    /// the produced body repr. Curve ops declare the produced edge/wire
    /// repr — `BRep` in OCCT (the only kernel registering Curve ops in
    /// v0.2); callers pass `available = {demanded}` since curve inputs
    /// are scalar parameters, not [`ReprKind`]-tracked geometry.
    ///
    /// For [`Operation::Convert { from }`] entries, `from` is the input repr
    /// and the second tuple element is the output repr — the only shape where
    /// the two diverge. See the [`Operation::Convert`] variant doc for an
    /// example.
    pub supports: Vec<(Operation, ReprKind)>,
}

impl CapabilityDescriptor {
    /// Return `true` iff this descriptor's [`Self::supports`] table contains
    /// the exact pair `(op, repr)`.
    ///
    /// O(n) linear scan over `self.supports`. The table is small (4 kernels
    /// × ~10–50 entries each in v0.2), and scan order does not matter
    /// because the dispatcher already enumerates kernels in lexicographic
    /// `BTreeMap` order. Hiding the storage shape behind this helper keeps
    /// callers unconcerned with whether the underlying container changes
    /// (e.g. to a `HashSet<(Operation, ReprKind)>` for larger tables).
    pub fn supports(&self, op: Operation, repr: ReprKind) -> bool {
        self.supports.iter().any(|&(o, r)| o == op && r == repr)
    }

    /// Return `true` iff at least one entry's *output* repr — the second tuple
    /// element — equals `repr`.
    ///
    /// For [`Operation::Convert { from }`] entries the `from` field encodes the
    /// *input* repr; only the second tuple element (the produced output repr) is
    /// inspected here.  Concretely, a tessellation-only kernel declaring
    /// `(Convert { from: BRep }, Mesh)` reports `supports_any_repr(BRep)` as
    /// **false** — BRep is the FROM input, not the produced output.
    ///
    /// O(n) linear scan over `self.supports`.  The table is small (4 kernels ×
    /// ~10–50 entries each in v0.2), so no index is maintained.  Hiding the
    /// storage shape behind this helper keeps callers unconcerned with whether
    /// the underlying container changes (e.g. to a `HashSet<(Operation,
    /// ReprKind)>` for larger tables).
    ///
    /// # Callers
    ///
    /// - `pick_lexmin_brep_kernel_in` in `reify-eval` calls this with
    ///   `repr = ReprKind::BRep` to select a BRep-capable kernel during engine
    ///   construction.
    /// - Future v0.3 dispatcher-selection may key on `Mesh`, `Sdf`, or
    ///   `VolumeMesh` using the same predicate.
    pub fn supports_any_repr(&self, repr: ReprKind) -> bool {
        self.supports.iter().any(|&(_, r)| r == repr)
    }
}

#[cfg(test)]
mod tests;
