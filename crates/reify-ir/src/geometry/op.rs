//! The geometry operation vocabulary and its per-op descriptor table.

use super::capability::Operation;
use super::error::GeometryError;
use super::parents::{GeometryOpParents, ParentRole};
use crate::geometry_id::GeometryHandleId;
use crate::quantity::Length;
use crate::value::Value;

/// Operations that can be sent to a geometry kernel.
#[derive(Debug, Clone, strum::EnumDiscriminants)]
#[strum_discriminants(name(GeometryOpDiscriminants), derive(strum::EnumIter, strum::EnumCount, Hash))]
// HalfSpace carries 6 bare `Value` fields, making it the largest variant and
// tripping clippy::large_enum_variant. Every sibling primitive variant holds
// bare `Value`s by design, so boxing only HalfSpace would be inconsistent and
// merely shift the lint to the next-largest; enum-wide boxing is a separate
// optimization, out of scope for the half_space producer.
#[allow(clippy::large_enum_variant)]
pub enum GeometryOp {
    /// Create a box primitive centered at origin; the slots are its full X/Y/Z extents.
    Box {
        size_x: Length,
        size_y: Length,
        size_z: Length,
    },
    /// Create a cylinder primitive along Z axis.
    Cylinder { radius: Length, height: Length },
    /// Create a sphere primitive.
    Sphere { radius: Length },
    /// Create a tube (hollow cylinder) along Z axis.
    ///
    /// Composed at the kernel layer as `boolean_cut(make_cylinder(outer_r, h),
    /// make_cylinder(inner_r, h))`. Requires `inner_r < outer_r`.
    Tube {
        outer_r: Length,
        inner_r: Length,
        height: Length,
    },
    /// Create a cone or frustum primitive along Z axis.
    ///
    /// `bottom_radius` is the radius at Z=0; `top_radius` at Z=height.
    /// Setting `top_radius == 0` yields a pointed cone (apex at top).
    /// Requires at least one radius > 0 (both-zero is a degenerate line).
    Cone {
        bottom_radius: Length,
        top_radius: Length,
        height: Length,
    },
    /// Create a wedge (trapezoidal prism) with bbox corner at origin.
    ///
    /// The cross-section is a trapezoid with parallel sides `width` (at y=0)
    /// and `top_width` (at y=depth), separated by `depth`, extruded by `height`.
    /// `top_width == 0` is valid (degenerate triangular-prism wedge).
    /// Volume = depth * height * (width + top_width) / 2.
    Wedge {
        width: Length,
        depth: Length,
        height: Length,
        top_width: Length,
    },
    /// Create a torus primitive centered at origin about the Z axis.
    ///
    /// Built at the kernel layer via `BRepPrimAPI_MakeTorus(major_radius,
    /// minor_radius)`. Requires `minor_radius < major_radius` (a
    /// self-intersecting torus is rejected at the kernel boundary).
    Torus {
        major_radius: Length,
        minor_radius: Length,
    },
    /// Half-space primitive (unbounded solid on one side of a plane).
    ///
    /// The boundary plane passes through `(px, py, pz)` with outward normal
    /// `(nx, ny, nz)` pointing toward the retained material side.
    /// Unbounded (Bounded = false) — the first Bounded=false producer.
    HalfSpace {
        px: Value,
        py: Value,
        pz: Value,
        nx: Value,
        ny: Value,
        nz: Value,
    },
    /// Boolean union.
    Union {
        left: GeometryHandleId,
        right: GeometryHandleId,
    },
    /// Boolean difference (left - right).
    Difference {
        left: GeometryHandleId,
        right: GeometryHandleId,
    },
    /// Boolean intersection.
    Intersection {
        left: GeometryHandleId,
        right: GeometryHandleId,
    },
    /// Batch boolean difference: `operands[0]` minus every later operand —
    /// the contract of manifold-csg's `Manifold::batch_difference` ("subtract
    /// all subsequent manifolds from the first").
    ///
    /// Holds a base and at least one tool (`operands.len() >= 2`): build it
    /// with [`GeometryOp::batch_difference`] and read it with
    /// [`split_batch_difference_operands`], which enforce that invariant from
    /// one definition. It shares the `BooleanDifference` classifier, so every
    /// kernel that claims difference executes it. Its Boolean attribute
    /// history names `operands[i]` with `parent_index` i.
    ///
    /// No surface function compiles to it directly: it is the compiler's
    /// peephole product of `difference(x, union_all(..))` and
    /// `difference(x, <pattern>)`.
    BatchDifference { operands: Vec<GeometryHandleId> },
    /// Fillet (round) edges by radius.
    ///
    /// `edges` is the curated selection of edges to round. An **empty** list is
    /// the all-edges back-compat path (legacy 2-arg `fillet(solid, radius)`); a
    /// non-empty list names the specific edges to round (3-arg
    /// `fillet(solid, edges, radius)`).
    Fillet {
        target: GeometryHandleId,
        edges: Vec<GeometryHandleId>,
        radius: Value,
    },
    /// Chamfer edges by distance.
    ///
    /// `edges` is the curated selection of edges to chamfer. An **empty** list
    /// is the all-edges back-compat path (legacy 2-arg `chamfer(solid, distance)`);
    /// a non-empty list names the specific edges to chamfer (3-arg
    /// `chamfer(solid, edges, distance)`). Mirrors `Fillet`.
    Chamfer {
        target: GeometryHandleId,
        edges: Vec<GeometryHandleId>,
        distance: Value,
    },
    /// Chamfer edges with two distinct setbacks (asymmetric chamfer).
    ///
    /// `d1` is applied to the reference face of each selected edge and `d2` to
    /// the other adjacent face (`BRepFilletAPI_MakeChamfer::Add(d1, d2, E, F)`).
    /// `edges` is the curated selection (4-arg `chamfer_asymmetric(solid, edges,
    /// d1, d2)`); an **empty** list is the all-edges back-compat path
    /// (reachable only via direct IR — the .ri surface always carries an
    /// explicit edge selection). Mirrors `Chamfer`'s edge contract but carries
    /// distinct d1/d2 and a per-edge reference face at the kernel.
    ChamferAsymmetric {
        target: GeometryHandleId,
        edges: Vec<GeometryHandleId>,
        d1: Value,
        d2: Value,
    },
    /// Translate by vector (dx, dy, dz in meters).
    Translate {
        target: GeometryHandleId,
        dx: f64,
        dy: f64,
        dz: f64,
    },
    /// Rotate around axis by angle.
    ///
    /// **Angular unit contract** (INV-AD-4; #6184). `angle_rad` is SI RADIANS,
    /// and positive is right-handed about `axis`. The `_rad` SUFFIX IS THE
    /// CONTRACT — it is load-bearing, not decoration, and it is the same name
    /// the value carries all the way down: IR -> the cxx bridge
    /// (`reify-kernel-occt/src/ffi.rs`) -> the C++ wrapper, where OCCT's
    /// `gp_Trsf::SetRotation` takes radians too. Nothing on that path converts,
    /// because every layer is SI-coherent (rad = 1). Contrast lengths, which
    /// also cross unscaled here but ARE rescaled x1000 by the STEP writer at
    /// export.
    ///
    /// The sibling angular variants [`GeometryOp::RotateAround`] and
    /// [`GeometryOp::Revolve`] carry the same contract.
    Rotate {
        target: GeometryHandleId,
        axis: [f64; 3],
        angle_rad: f64,
    },
    /// Uniform scale by factor around a center point.
    Scale {
        target: GeometryHandleId,
        factor: f64,
    },
    /// Rotate around an arbitrary axis passing through a given point.
    ///
    /// `angle_rad` is SI RADIANS, positive right-handed about `axis` — see
    /// [`GeometryOp::Rotate`] for the full angular unit contract (#6184).
    RotateAround {
        target: GeometryHandleId,
        point: [f64; 3],
        axis: [f64; 3],
        angle_rad: f64,
    },
    /// Apply a fully-evaluated rigid transform (unit quaternion + translation)
    /// to a target shape, producing a fresh handle that references the source
    /// via a TopLoc_Location. The source handle is left unmodified, so the
    /// same child can be placed in multiple frames.
    ///
    /// **Field ordering**: `rotation = [qw, qx, qy, qz]` (scalar-first), and
    /// `translation = [tx, ty, tz]`. The kernel-side dispatch converts these
    /// into the OCCT `Transform3` struct, whose `From<&Transform3>` impl for
    /// `Transform3Props` then routes through `build_trsf`, which validates
    /// the unit-quaternion invariant and constructs `gp_Quaternion(qx, qy,
    /// qz, qw)` (OCCT's xyzw ordering).
    ///
    /// **Why raw floats**: this enum lives in `reify-ir`, which is kernel-
    /// agnostic; `Transform3` lives in `reify-kernel-occt`. Carrying raw
    /// float arrays keeps the IR layered cleanly. The pattern matches
    /// `Rotate { axis: [f64; 3], … }` and `RotateAround { point: [f64; 3],
    /// axis: [f64; 3], … }`.
    ApplyTransform {
        target: GeometryHandleId,
        rotation: [f64; 4],
        translation: [f64; 3],
    },
    /// Apply a fully-evaluated general affine map (`x ↦ linear·x +
    /// translation`) to a target shape, producing a fresh handle. Dispatches
    /// to `gp_GTrsf` / `BRepBuilderAPI_GTransform` (`ffi::gtransform_shape`)
    /// rather than `ApplyTransform`'s rigid-only `gp_Trsf` path, so it can
    /// carry non-uniform scale, shear, and reflection (det<0) — not just
    /// rotation + translation.
    ///
    /// `linear` is dimensionless row-major 3×3; `translation` is in meters —
    /// same convention as `Value::AffineMap`, which this op's field values
    /// are copied from verbatim (no re-evaluation).
    AffineApply {
        target: GeometryHandleId,
        linear: [[f64; 3]; 3],
        translation: [f64; 3],
    },
    /// Apply a per-axis (non-rigid) scale to a target shape, producing a fresh
    /// handle. Dispatches to `gp_GTrsf` / `BRepBuilderAPI_GTransform`
    /// (`ffi::gtransform_shape`) with a diagonal linear part `diag(sx,sy,sz)`
    /// and zero translation — the dedicated backing op for the documented
    /// `scale(geometry, factors: Vector3<Real>)` overload (stdlib-reference
    /// §3.7), distinct from the uniform `Scale { factor: f64 }` fast-path
    /// (`gp_Trsf` via `ffi::scale_shape`) and from `AffineApply` (general
    /// dense 3×3 linear map, e.g. shear).
    ///
    /// `sx`/`sy`/`sz` must each be finite and non-zero (zero or non-finite
    /// components are rejected before reaching OCCT — negative components,
    /// i.e. reflections, are valid).
    ScaleNonUniform {
        target: GeometryHandleId,
        sx: f64,
        sy: f64,
        sz: f64,
    },
    /// Create a linear pattern of copies along a direction.
    LinearPattern {
        target: GeometryHandleId,
        direction: [f64; 3],
        count: usize,
        spacing: Value,
    },
    /// Create a circular pattern of copies around an axis.
    CircularPattern {
        target: GeometryHandleId,
        axis_origin: [f64; 3],
        axis_dir: [f64; 3],
        count: usize,
        angle: Value,
    },
    /// Mirror a shape across a plane.
    Mirror {
        target: GeometryHandleId,
        plane_origin: [f64; 3],
        plane_normal: [f64; 3],
    },
    /// Create a 2D grid pattern of copies along two directions.
    LinearPattern2D {
        target: GeometryHandleId,
        direction1: [f64; 3],
        count1: usize,
        spacing1: Value,
        direction2: [f64; 3],
        count2: usize,
        spacing2: Value,
    },
    /// Create copies at user-specified per-instance rigid transforms.
    ///
    /// Each element is `(rotation, translation)`: `rotation` is a scalar-first
    /// unit quaternion `[qw, qx, qy, qz]` and `translation` is `[dx, dy, dz]`
    /// in SI metres — mirroring [`GeometryOp::ApplyTransform`]'s field
    /// convention so the kernel builds each instance with the same rigid
    /// transform machinery. Translation-only instances (the legacy
    /// scalar-triple call form) carry the identity quaternion
    /// `[1.0, 0.0, 0.0, 0.0]`.
    ArbitraryPattern {
        target: GeometryHandleId,
        transforms: Vec<([f64; 4], [f64; 3])>,
    },
    /// Loft through a sequence of profiles.
    Loft { profiles: Vec<GeometryHandleId> },
    /// Extrude a 2D profile along Z axis by distance.
    Extrude {
        profile: GeometryHandleId,
        distance: Value,
    },
    /// Create a revolved solid by rotating a profile around an axis.
    ///
    /// `angle_rad` is SI RADIANS, positive right-handed about `axis_dir` — see
    /// [`GeometryOp::Rotate`] for the full angular unit contract (#6184). A
    /// full revolution is therefore `2.0 * PI`, not 360.
    Revolve {
        profile: GeometryHandleId,
        axis_origin: [f64; 3],
        axis_dir: [f64; 3],
        angle_rad: f64,
    },
    /// Sweep a profile along a path wire (BRepOffsetAPI_MakePipe).
    Sweep {
        profile: GeometryHandleId,
        path: GeometryHandleId,
    },
    /// Create a pipe along `path` with circular cross-section of `radius`.
    ///
    /// Composed at the kernel layer by posing the circular cross-section on
    /// the path's **start frame** — centred at the path wire's start point,
    /// with the section plane's normal aligned to the path's start tangent —
    /// then sweeping that face along `path`. The circular cross-section and
    /// the way it is constructed remain private kernel-internal details.
    ///
    /// # Orientation
    ///
    /// **Any** finite start-tangent orientation is accepted: there is no
    /// preferred axis and no antiparallel singularity.
    ///
    /// A path whose start tangent has a non-finite component is rejected at
    /// `execute` with `GeometryError::OperationFailed`. That signals a
    /// malformed path wire, *not* an unsupported orientation.
    ///
    /// `Sweep { profile, path }` remains the right operation for a
    /// **non-circular** cross-section, where the caller supplies the profile
    /// wire and is responsible for posing it.
    Pipe {
        path: GeometryHandleId,
        radius: Value,
    },
    /// Extrude a 2D profile symmetrically along Z axis — distance/2 each way.
    ///
    /// The extruded solid's centroid (along the extrusion direction) aligns
    /// with the original profile's centroid. Implemented as a
    /// `make_prism(profile, 0, 0, distance)` followed by a
    /// `translate_shape(result, 0, 0, -distance/2)`.
    ExtrudeSymmetric {
        profile: GeometryHandleId,
        distance: Value,
    },
    /// Extrude a profile to (semi-)infinity along an axis direction, yielding
    /// an UNBOUNDED solid.  `both=true` means bi-infinite (both directions);
    /// `both=false` means semi-infinite in the direction given by `axis`.
    /// The axis is a unit-normalised [dx, dy, dz] vector (normalisation
    /// performed by the eval producer to ensure kernel correctness).
    ExtrudeInfinite {
        profile: GeometryHandleId,
        axis: [f64; 3],
        both: bool,
    },
    /// Sweep a profile along a spine path, with an auxiliary guide wire
    /// constraining orientation (BRepOffsetAPI_MakePipeShell + SetMode(aux, false)).
    SweepGuided {
        profile: GeometryHandleId,
        path: GeometryHandleId,
        guide: GeometryHandleId,
    },
    /// Loft through multiple profile sections with one or more guide wires.
    ///
    /// Uses BRepOffsetAPI_MakePipeShell: first guide becomes the spine, each
    /// profile is added as a section via `Add`, and an optional second guide
    /// is applied via `SetMode(aux_wire, false)` as an auxiliary constraint.
    /// Requires `profiles.len() >= 2` and `guides.len() >= 1`.
    LoftGuided {
        profiles: Vec<GeometryHandleId>,
        guides: Vec<GeometryHandleId>,
    },
    /// Create a line segment wire between two points.
    LineSegment {
        x1: f64,
        y1: f64,
        z1: f64,
        x2: f64,
        y2: f64,
        z2: f64,
    },
    /// Create a circular arc wire.
    ///
    /// `start_angle`/`end_angle` are SI RADIANS — see [`GeometryOp::Rotate`]
    /// for the full angular unit contract (INV-AD-4; #6184). They cross to
    /// OCCT completely unconverted, where they are the CURVE PARAMETERS of the
    /// `Geom_Circle` handed to `BRepBuilderAPI_MakeEdge(circle, U1, U2)` in
    /// `make_arc_wire` (`reify-kernel-occt/cpp/occt_wrapper.cpp`). For a
    /// `Geom_Circle` that parameter space IS radians, by OCCT's own
    /// parameterisation rather than by an explicit angle argument — so a full
    /// circle is `2.0 * PI`, not 360. Pinned end to end by
    /// `export_step_declares_si_radians_for_wireframe_curve_parameters`
    /// (`crates/reify-kernel-occt/tests/harness_occt_kernel/handle_step_export.rs`),
    /// which reads the two angles back out of the exported STEP `TRIMMED_CURVE` as
    /// its `PARAMETER_VALUE` bounds.
    /// Arc — not [`GeometryOp::Helix`] — is the wireframe op on that path.
    ///
    /// **Why these two carry no `_rad` suffix.** These are crate-local Rust
    /// identifiers and the enum derives no serde, so a rename is
    /// COMPILE-CHECKED: it would break loudly at every construct and
    /// destructure site — eval's shorthand struct literal, the kernel's
    /// dispatch arm, the tests — never silently. What it would also do is
    /// diverge from two INDEPENDENT identifiers that merely spell the same:
    /// the untyped string key of the compiler→eval boundary (`compile_curve_op`
    /// in `reify-compiler/src/geometry_curve.rs` mints them as owned literals;
    /// `curve_arc` in `reify-eval/src/geometry_ops.rs` looks them up by name),
    /// and the published `arc(...)` signature in
    /// `docs/reify-stdlib-reference.md`. No `.ri` source names them — the
    /// compiler checks an exact 5-argument count and assigns those keys
    /// POSITIONALLY — so no design file is involved either way. Churn plus
    /// cosmetic divergence, in exchange for a suffix: the rename was
    /// CONSIDERED AND DECLINED (#6521), so the absence is a recorded decision,
    /// not an oversight, and `Rotate`'s "the `_rad` suffix IS the contract" is
    /// discharged HERE, by this comment, instead. The eval gate below does not
    /// supersede the question either: `required_angle_args` hands back
    /// `[f64; N]`, so these two fields are still raw SI-radian `f64` past it
    /// and a `_rad` suffix would still be type-accurate.
    ///
    /// **GATED at eval.** A dimensioned `90deg` literal is resolved to radians
    /// in the units layer (`reify-core/src/units.rs`: `deg` = PI/180 tagged
    /// `DimensionVector::ANGLE`), and a BARE number is REJECTED rather than
    /// read silently as radians: `curve_arc` (`reify-eval/src/geometry_ops.rs`)
    /// reads BOTH positions through `required_angle_args(["start_angle",
    /// "end_angle"], ..)`, which classifies each against `angle_spec()` and,
    /// on a dimensionless one, pushes the contract-C1 `Diagnostic::error`
    /// coded `DimensionedArgRejected` ("expects Angle, got Real; pass a
    /// dimensioned angle such as `45deg` or `1.5rad`") and drops the op. It is
    /// the GROUP reader, so a pair of bare angles is named in ONE rebuild
    /// rather than one slot per rebuild. What reaches these two fields FROM
    /// EVAL is therefore always an ACCEPTED SI-radian magnitude — but
    /// directly-constructed IR bypasses the gate entirely, and the kernel's
    /// `Arc` dispatch (`reify-kernel-occt/src/lib.rs`) validates only `radius`
    /// and `axis`, so a non-finite angle from hand-built IR reaches
    /// `make_arc_wire` unchecked.
    ///
    /// Landed under #6924, which delivered leaves γ/δ/ε of
    /// `docs/prds/v0_6/angle-units-surface-convergence.md` in one pass;
    /// chartered by #5779 (leaf γ, these two positions) and #5780 (leaf δ,
    /// [`GeometryOp::Draft`]'s angle).
    Arc {
        center: [f64; 3],
        radius: f64,
        start_angle: f64,
        end_angle: f64,
        axis: [f64; 3],
    },
    /// Create a helix wire.
    ///
    /// **No angular value crosses this boundary** (INV-AD-4; #6521) — that
    /// absence is the declaration, not an omission of one. `radius`, `pitch`
    /// and `height` are all LENGTHS, and all three are length-GATED at eval by
    /// `required_length_args` in `curve_helix`
    /// (`reify-eval/src/geometry_ops.rs`), whose note already records that
    /// `pitch` is a length PER TURN rather than an angle. The turn count is the
    /// dimensionless ratio `height / pitch`, so INV-AD-4's crossing clause is
    /// not triggered here.
    ///
    /// **The only angle is internal to the C++ and is RADIANS.**
    /// `make_helix_wire` (`reify-kernel-occt/cpp/occt_wrapper.cpp`) derives
    /// `n_turns = height / pitch` and then a total sweep `u_length = n_turns *
    /// 2.0 * M_PI` in the u-parameter of a `Geom_CylindricalSurface`, whose
    /// (u, v) space that source annotates "u = angle". The `2*PI` — not 360 —
    /// is what makes it radians (doctrine D4,
    /// `docs/prds/v0_6/angle-dimension-completion.md`). It is a DERIVED
    /// INTERNAL quantity, so it is declared for the reader rather than gated:
    /// there is no angular argument here to gate.
    ///
    /// **Helix is not on the wireframe STEP angle path AS EXERCISED TODAY**;
    /// [`GeometryOp::Arc`] is. #6184's wireframe pin
    /// (`export_step_declares_si_radians_for_wireframe_curve_parameters`,
    /// `crates/reify-kernel-occt/tests/harness_occt_kernel/handle_step_export.rs`) is
    /// fixtured on an arc, and no test in
    /// the tree exports a helix handle. That is a statement about the FIXTURES,
    /// not a property of the system: `OcctKernel::export`
    /// (`reify-kernel-occt/src/lib.rs`) is shape-type agnostic — it resolves
    /// any handle through `get_shape` and hands it straight to
    /// `ffi::export_step` — so a helix WIRE can be exported directly, exactly
    /// as that pin exports a bare arc wire, at which point its pcurve on the
    /// `Geom_CylindricalSurface` carries the radian u-parameter above into the
    /// STEP output. In practice a helix usually reaches STEP as BRep instead,
    /// after being consumed as a sweep/pipe spine into a solid.
    Helix {
        radius: f64,
        pitch: f64,
        height: f64,
    },
    /// Create an interpolated curve through points.
    InterpCurve { points: Vec<[f64; 3]> },
    /// Create a Bézier curve from control points.
    BezierCurve { control_points: Vec<[f64; 3]> },
    /// Create a NURBS curve.
    NurbsCurve {
        control_points: Vec<[f64; 3]>,
        weights: Vec<f64>,
        knots: Vec<f64>,
        degree: usize,
    },
    /// Apply draft angle to faces.
    ///
    /// `faces` is the curated selection of faces to draft. An **empty** list is
    /// the all-draftable back-compat path (legacy 3-arg `draft(solid, angle, plane)`);
    /// a non-empty list names the specific faces to draft (4-arg
    /// `draft(solid, faces, angle, neutral_plane)`).
    Draft {
        target: GeometryHandleId,
        /// Curated face selection. Empty = all draftable faces (3-arg back-compat).
        faces: Vec<GeometryHandleId>,
        /// Draft angle. The `Value`'s SI magnitude is RADIANS — see
        /// [`GeometryOp::Rotate`] for the full angular unit contract
        /// (INV-AD-4; #6184).
        ///
        /// This position is weaker than every site #6184 touched: being a
        /// `Value` rather than an `f64`, it carries neither a `_rad` suffix nor
        /// an f64's implied convention, so the contract has nowhere to live but
        /// here. The kernel DISCARDS the dimension tag — `extract_f64`
        /// in the `GeometryOp::Draft` dispatch arm
        /// (`reify-kernel-occt/src/lib.rs`) takes the SI magnitude and hands
        /// the bare f64 to `BRepOffsetAPI_DraftAngle::Add`, which reads
        /// radians. `Value::angle(x)` and `Value::Real(x)` are therefore
        /// DELIBERATELY equivalent here, not accidentally so: pinned at the
        /// `Value` layer by `angle_and_real_agree_bit_exactly_under_as_f64`
        /// (`reify-ir/src/value/value_type/tests.rs`) and at real OCCT output by
        /// `draft_angle_dimensioned_matches_bare_real_volume`
        /// (`crates/reify-kernel-occt/tests/harness_occt_kernel/modify_ops.rs`).
        ///
        /// Since the gate below landed, that equivalence reaches only
        /// DIRECTLY-CONSTRUCTED IR — which is exactly what both pins build.
        /// `required_angle_value` re-wraps the ACCEPTED radians through
        /// `reify_ir::Value::angle`, so a bare `Value::Real` no longer arrives
        /// here from eval at all. The equivalence still holds and still
        /// matters — it is what lets the kernel read this field with a
        /// tag-blind `extract_f64`, and lets a test hand-build the op either
        /// way — but it is no longer what decides how an author's bare number
        /// is read.
        ///
        /// **Magnitude pinned:** a draft angle of `0.1` means 0.1 RADIANS, not
        /// 0.1 degrees — pinned at real OCCT output by
        /// `draft_angle_magnitude_is_read_as_radians`
        /// (`crates/reify-kernel-occt/tests/harness_occt/draft_integration.rs`),
        /// which checks the drafted wall's tilt and the swept volume against
        /// closed forms. The two tests above pin tag-transparency only.
        ///
        /// **GATED at eval**, like [`GeometryOp::Arc`]'s two angles: a bare
        /// number is REJECTED, not read silently as radians. `modify_draft`
        /// (`reify-eval/src/geometry_ops.rs`) reads this slot through
        /// `required_angle_value("angle", ..)` — ONE read covering both
        /// arities, so no ungated route from eval into this field survives.
        /// Landed under #6924; chartered by #5780, leaf δ of
        /// `docs/prds/v0_6/angle-units-surface-convergence.md`, whose C1
        /// gated-position list carries this position and Arc's together.
        angle: Value,
        /// Neutral-plane origin in SI metres, from the `plane` argument (a
        /// `Value::Plane` datum, never a step handle). Same contract as
        /// [`GeometryOp::Mirror`]'s `plane_origin`.
        plane_origin: [f64; 3],
        /// Neutral-plane unit normal, which is also the pull direction. Same
        /// contract as [`GeometryOp::Mirror`]'s `plane_normal`.
        plane_normal: [f64; 3],
    },
    /// Thicken a shape by offset.
    Thicken {
        target: GeometryHandleId,
        offset: Value,
    },
    /// Thicken a single planar face asymmetrically: `above` on the side of its
    /// outward normal, `below` on the other (κ, task 4194). Distinct from
    /// `Thicken` because it carries two independent setbacks rather than one
    /// symmetric offset, as `ChamferAsymmetric` is to `Chamfer`; unlike
    /// `ChamferAsymmetric` it has no `edges` selector, since the whole face is
    /// thickened. It shares `Thicken`'s capability row
    /// (`Operation::ModifyThicken`) although the OCCT kernel builds it by a
    /// different primitive: a prism of the face, not an offset shape.
    ThickenAsymmetric {
        target: GeometryHandleId,
        above: Value,
        below: Value,
    },
    /// Offset a planar curve (wire) by `distance`, producing a fresh curve.
    ///
    /// Three overloads share this single variant; the optional `reference`
    /// and `direction` are mutually exclusive and selected at eval time:
    /// - both `None` → planar 2-D offset (BRepOffsetAPI_MakeOffset on the wire);
    /// - `reference: Some(face)` → offset on a reference Surface (a `faces()`
    ///   sub-handle, resolved to an OCCT face via `get_shape` at execute time);
    /// - `direction: Some([dx,dy,dz])` → planar offset, then displaced by
    ///   `distance` along this UNIT vector: the components of the `Direction`
    ///   (`dir(x, y, z)`) the author passed, unit by construction.
    ///
    /// A positive `distance` grows the curve outward (e.g. radius 10mm → 12mm).
    /// Produces fresh `BRepKind::Wire` geometry via the normal single-output
    /// execute path, like [`GeometryOp::Thicken`].
    OffsetCurve {
        target: GeometryHandleId,
        distance: Value,
        reference: Option<GeometryHandleId>,
        direction: Option<[f64; 3]>,
    },
    /// Offset a face ±width/2 and cap into a centered slab solid (GD&T zone).
    ZoneSlab {
        target: GeometryHandleId,
        width: Value,
    },
    /// Offset a solid outward (positive) or inward (negative) by distance.
    /// Every face moves |distance| along its normal and sharp edges stay sharp.
    OffsetSolid {
        target: GeometryHandleId,
        distance: Value,
    },
    /// Offset a surface along its normal by `distance`, using the Skin
    /// (surface) mode of `BRepOffsetAPI_MakeOffsetShape` — distinct from
    /// [`GeometryOp::OffsetSolid`], which takes a solid, not a face. Produces
    /// fresh `BRepKind::Face` geometry via the early-return execute path,
    /// like the profile producers (e.g. [`GeometryOp::RectangleProfile`]).
    ///
    /// A positive `distance` offsets along the face's +normal (e.g. a planar
    /// face in the XY plane with +Z normal lands at z ≈ +distance).
    OffsetSurface {
        target: GeometryHandleId,
        distance: Value,
    },
    /// Shell a solid (hollow it out, removing specified faces).
    ///
    /// Invariant: at most one of `faces_to_remove` and `open_face_handles` is
    /// non-empty.  Legacy numeric `shell()` populates `faces_to_remove`;
    /// curated `shell_open()` populates `open_face_handles`.
    Shell {
        target: GeometryHandleId,
        thickness: Value,
        faces_to_remove: Vec<usize>,
        /// Curated face handles for `shell_open(solid, thickness, open_faces)`.
        /// Empty when using the legacy numeric `shell()` path.
        /// Mirrors `GeometryOp::Draft.faces` (no serde — `GeometryOp` is not
        /// serde-serialized; the field default is `vec![]` at all construction sites).
        open_face_handles: Vec<GeometryHandleId>,
    },

    /// Split a solid into pieces by an unbounded planar cutting tool.
    ///
    /// `plane_origin` and `plane_normal` define the cutting plane in the same
    /// metre-scaled coordinate system used by all other `GeometryOp` variants
    /// (mirroring [`GeometryOp::Mirror`]'s field layout).  The normal need not
    /// be unit-length; the C++ implementation normalises it before constructing
    /// the `gp_Pln`.
    ///
    /// This variant is dispatched via [`MultiBody::execute_split`], NOT
    /// [`GeometryKernel::execute`].  Calling `execute` with this variant returns
    /// `Err(GeometryError::OperationFailed(_))` to preserve the single-handle
    /// return contract.
    ///
    /// Joins the topology-selector family (GEOMETRY_TOPOLOGY_SELECTOR_NAMES in
    /// `reify-compiler`): `let pieces = split(solid, plane)` is typed as
    /// `List<Geometry>` at compile time and evaluated via
    /// `MultiBody::execute_split` at eval time.
    ///
    /// [`MultiBody::execute_split`]: crate::geometry::MultiBody::execute_split
    /// [`GeometryKernel::execute`]: crate::geometry::GeometryKernel::execute
    Split {
        target: GeometryHandleId,
        plane_origin: [f64; 3],
        plane_normal: [f64; 3],
    },

    // ── Profile (2-D face producers) ─────────────────────────────────────
    /// Axis-aligned rectangular face centred at origin in the XY plane at z=0.
    ///
    /// Corners at (±width/2, ±height/2, 0).  The resulting `BRep` face is
    /// consumable by `Extrude`, `Revolve`, `Loft`, and any other sweep that
    /// expects a `Surface`-dimension profile.
    RectangleProfile { width: Value, height: Value },
    /// Circular face (disk) centred at origin in the XY plane at z=0.
    ///
    /// The resulting `BRep` face is consumable by `Extrude`, `Revolve`,
    /// `Loft`, and any other sweep that expects a `Surface`-dimension profile.
    CircleProfile { radius: Value },
    /// Closed planar polygon face in the XY plane at z=0, centred as given by
    /// the caller-supplied vertices.  `points` is a list of 2-D (x, y) vertices
    /// in order; at least 3 non-collinear points are required.
    ///
    /// The resulting `BRep` face is consumable by `Extrude`, `Revolve`,
    /// `Loft`, and any other sweep that expects a `Surface`-dimension profile.
    PolygonProfile { points: Vec<[f64; 2]> },
    /// Ellipse face (filled ellipse disk) centred at origin in the XY plane at z=0.
    ///
    /// `semi_major` and `semi_minor` are the half-axis lengths; both must be
    /// finite and positive.  The kernel normalises `major = max(a, b)` internally.
    ///
    /// The resulting `BRep` face is consumable by `Extrude`, `Revolve`,
    /// `Loft`, and any other sweep that expects a `Surface`-dimension profile.
    EllipseProfile { semi_major: Value, semi_minor: Value },
    /// Create a NURBS surface (free-form, non-planar, non-closed).
    ///
    /// `control_points` is a 2-D grid (n_u × n_v) of 3-D pole positions;
    /// `weights` is the same shape and must be positive; `u_knots`/`v_knots`
    /// are the full clamped knot vectors (length n_u+u_degree+1 and
    /// n_v+v_degree+1 respectively); `u_degree`/`v_degree` ≥ 1.
    ///
    /// The result is a `BRepKind::Face` consumable by surface-query operations
    /// (bounding_box, STEP export) but NOT as an extrude/loft profile
    /// (closed=false → GeometryProfileRequired).
    NurbsSurface {
        control_points: Vec<Vec<[f64; 3]>>,
        weights: Vec<Vec<f64>>,
        u_knots: Vec<f64>,
        v_knots: Vec<f64>,
        u_degree: usize,
        v_degree: usize,
    },
    /// Isosurface extraction (marching cubes) from a voxel grid.
    ///
    /// `grid` is the sole parent handle (`ParentRole::SingleTarget`) — the
    /// voxel grid to surface. `iso_level` is the marching-cubes iso value in
    /// SI metres (a `Length` decoded to `f64`; default 0.0). `adaptive`
    /// selects adaptive vs. uniform marching cubes (default false). Both
    /// fields are field-compatible with `MarchingCubesOptions`
    /// (`reify-kernel-openvdb`) by design — `reify-ir` cannot name that type
    /// (it lives in a crate that already depends on `reify-ir`, so the
    /// reverse reference would be a cycle); task γ reconstructs
    /// `MarchingCubesOptions { iso_level, adaptive }` at the (Voxel, Mesh)
    /// conversion stage. This op is a Mesh-repr terminal anchor fed by that
    /// conversion edge (C-1); it is never dispatched to `OcctKernel::execute()`.
    Surface {
        grid: GeometryHandleId,
        iso_level: f64,
        adaptive: bool,
    },
}

/// The one exhaustive variant → parent-fields projection behind
/// [`GeometryOp::parents`] and [`GeometryOp::parents_mut`]. Match ergonomics
/// bind `&` or `&mut` fields from `$op`; `$as_slice` borrows the loft
/// profiles the same way.
macro_rules! project_parents {
    ($op:expr, $as_slice:ident) => {
        match $op {
            GeometryOp::Box { .. }
            | GeometryOp::Cylinder { .. }
            | GeometryOp::Sphere { .. }
            | GeometryOp::Tube { .. }
            | GeometryOp::Cone { .. }
            | GeometryOp::Wedge { .. }
            | GeometryOp::Torus { .. }
            | GeometryOp::HalfSpace { .. }
            | GeometryOp::LineSegment { .. }
            | GeometryOp::Arc { .. }
            | GeometryOp::Helix { .. }
            | GeometryOp::InterpCurve { .. }
            | GeometryOp::BezierCurve { .. }
            | GeometryOp::NurbsCurve { .. }
            | GeometryOp::RectangleProfile { .. }
            | GeometryOp::CircleProfile { .. }
            | GeometryOp::PolygonProfile { .. }
            | GeometryOp::EllipseProfile { .. }
            | GeometryOp::NurbsSurface { .. }
            | GeometryOp::Pipe { .. } => GeometryOpParents::None,
            GeometryOp::Union { left, right }
            | GeometryOp::Difference { left, right }
            | GeometryOp::Intersection { left, right } => GeometryOpParents::Pair { left, right },
            GeometryOp::BatchDifference { operands } => {
                GeometryOpParents::VariadicOperands(operands.$as_slice())
            }
            GeometryOp::Fillet { target, .. }
            | GeometryOp::Chamfer { target, .. }
            | GeometryOp::ChamferAsymmetric { target, .. }
            | GeometryOp::Translate { target, .. }
            | GeometryOp::Rotate { target, .. }
            | GeometryOp::Scale { target, .. }
            | GeometryOp::ScaleNonUniform { target, .. }
            | GeometryOp::RotateAround { target, .. }
            | GeometryOp::ApplyTransform { target, .. }
            | GeometryOp::AffineApply { target, .. }
            | GeometryOp::LinearPattern { target, .. }
            | GeometryOp::CircularPattern { target, .. }
            | GeometryOp::Mirror { target, .. }
            | GeometryOp::LinearPattern2D { target, .. }
            | GeometryOp::ArbitraryPattern { target, .. }
            | GeometryOp::Draft { target, .. }
            | GeometryOp::Thicken { target, .. }
            | GeometryOp::ThickenAsymmetric { target, .. }
            | GeometryOp::OffsetCurve { target, .. }
            | GeometryOp::OffsetSolid { target, .. }
            | GeometryOp::OffsetSurface { target, .. }
            | GeometryOp::Shell { target, .. }
            | GeometryOp::ZoneSlab { target, .. } => GeometryOpParents::SingleTarget(target),
            GeometryOp::Surface { grid, .. } => GeometryOpParents::SingleTarget(grid),
            GeometryOp::Extrude { profile, .. }
            | GeometryOp::ExtrudeSymmetric { profile, .. }
            | GeometryOp::ExtrudeInfinite { profile, .. }
            | GeometryOp::Revolve { profile, .. }
            | GeometryOp::Sweep { profile, .. }
            | GeometryOp::SweepGuided { profile, .. } => GeometryOpParents::SingleProfile(profile),
            GeometryOp::Loft { profiles } | GeometryOp::LoftGuided { profiles, .. } => {
                GeometryOpParents::VariadicProfiles(profiles.$as_slice())
            }
            GeometryOp::Split { target, .. } => GeometryOpParents::TopologySelector(target),
        }
    };
}

impl GeometryOp {
    /// Stable static label for this variant — used in error messages so format
    /// strings interpolate a stable token rather than the full `Debug` print.
    ///
    /// Returning `&'static str` makes the method zero-allocation.
    ///
    /// # Completeness contract
    ///
    /// This method reads from [`GEOMETRY_OP_DESCRIPTORS`] via [`descriptor_for`]
    /// rather than an exhaustive `match`.  Completeness is **enforced by test,
    /// not the type system**: `geometry_op_descriptors_table_is_complete` asserts
    /// exactly one descriptor per [`GeometryOpDiscriminants`] discriminant and
    /// must pass for every build.  When adding a new [`GeometryOp`] variant,
    /// add a matching row to [`GEOMETRY_OP_DESCRIPTORS`] in the same diff —
    /// the compiler will not catch the omission, but the completeness test will.
    /// An unregistered variant returns the sentinel `"<unregistered>"` at
    /// runtime rather than panicking (PRD §3 panic-free requirement).
    pub fn kind_name(&self) -> &'static str {
        // Re-driven from GEOMETRY_OP_DESCRIPTORS (PRD §3, panic-free).
        // The sentinel "<unregistered>" is unreachable when the table is
        // complete — enforced by geometry_op_descriptors_table_is_complete.
        descriptor_for(GeometryOpDiscriminants::from(self))
            .map(|d| d.kind_token)
            .unwrap_or("<unregistered>")
    }

    /// The parent handles of this op: the handles whose sub-shapes propagate
    /// into the result, shaped by their [`ParentRole`].
    ///
    /// Routes (sweep and pipe paths), guides and sub-handle selections
    /// (edges, faces, the offset reference, open faces) are
    /// not parents. The projection is one exhaustive match, so a new variant
    /// does not compile until it is classified there.
    // G-allow: consumers are the new evaluation engine's realize kind, built by #12298, and the next GeometryOp variant with parents; the old engine's parent walk is held behind #10510
    pub fn parents(&self) -> GeometryOpParents<&GeometryHandleId, &[GeometryHandleId]> {
        project_parents!(self, as_slice)
    }

    /// [`parents`](Self::parents) with mutable handles, so each parent can be
    /// rewritten in place without reshaping the op.
    // G-allow: consumer is parent substitution in the new evaluation engine's realize kind, built by #12298; the old engine's substitute_op_parents is held behind #10510
    pub fn parents_mut(
        &mut self,
    ) -> GeometryOpParents<&mut GeometryHandleId, &mut [GeometryHandleId]> {
        project_parents!(self, as_mut_slice)
    }

    /// A [`GeometryOp::BatchDifference`] of `base` minus every one of
    /// `tools`.
    ///
    /// Errs with [`GeometryError::OperationFailed`] when `tools` is empty:
    /// a batch difference holds a base and at least one tool.
    pub fn batch_difference(
        base: GeometryHandleId,
        tools: Vec<GeometryHandleId>,
    ) -> Result<GeometryOp, GeometryError> {
        let mut operands = Vec::with_capacity(tools.len() + 1);
        operands.push(base);
        operands.extend(tools);
        split_batch_difference_operands(&operands)?;
        Ok(GeometryOp::BatchDifference { operands })
    }

    /// The [`ParentRole`] implied by [`parents`](Self::parents).
    // G-allow: consumer is the new evaluation engine's realize kind, built by #12298, alongside the held descriptor_for(..).parent_role reads (#10510)
    pub fn parent_role(&self) -> ParentRole {
        self.parents().role()
    }
}

/// The operands of a [`GeometryOp::BatchDifference`] as `(base, tools)`.
///
/// This is the one definition of the batch-difference operand invariant — a
/// base and at least one tool — which [`GeometryOp::batch_difference`] checks
/// at construction and every kernel arm checks at use. Errs with
/// [`GeometryError::OperationFailed`] naming the invariant and the operand
/// count when `operands` holds fewer than two handles.
pub fn split_batch_difference_operands(
    operands: &[GeometryHandleId],
) -> Result<(GeometryHandleId, &[GeometryHandleId]), GeometryError> {
    match operands {
        [base, tools @ ..] if !tools.is_empty() => Ok((*base, tools)),
        _ => {
            let n = operands.len();
            Err(GeometryError::OperationFailed(format!(
                "BatchDifference needs a base and at least one tool (operands.len() >= 2), \
                 got {n} operand{}",
                if n == 1 { "" } else { "s" }
            )))
        }
    }
}

/// Per-variant descriptor row in [`GEOMETRY_OP_DESCRIPTORS`].
///
/// Each row encodes the Axis-1 classification facts for one [`GeometryOp`]
/// variant: the discriminant (for keyed lookup), the kernel-dispatch
/// [`Operation`] classifier (if any), the parent handle arity class, the
/// stable kind token (verbatim variant name), and the surface function names
/// that route to this variant at compile time.
///
/// Mirrors the `NAMED_DIMENSIONS` static-table pattern from
/// `reify-core/src/dimension.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpDescriptor {
    /// Discriminant for keyed lookup via [`descriptor_for`].
    pub disc: GeometryOpDiscriminants,
    /// Kernel-dispatch operation classifier.
    ///
    /// `None` for topology selectors (e.g. `Split`) that have no
    /// `Operation` — their `geometry_op_to_operation` arm is `unreachable!()`.
    pub operation: Option<Operation>,
    /// Copy of [`GeometryOp::parent_role`] for readers holding only a
    /// discriminant; `descriptor_parent_role_column_matches_derived_parent_role`
    /// pins it to the derived role for every variant.
    pub parent_role: ParentRole,
    /// Stable static label matching [`GeometryOp::kind_name`].
    pub kind_token: &'static str,
    /// Surface function names that compile to this variant.
    ///
    /// Best-effort in L1 (high-confidence groupings only; ambiguous
    /// builder-routed names finalized in L3).  `Split.names = &[]`
    /// (no surface fn name — Split is dispatched via `execute_split`).
    pub names: &'static [&'static str],
}

/// Descriptor table with one row per [`GeometryOp`] variant: the per-variant
/// classification facts of Axis 1 of the geometry-op dispatch registry
/// (PRD §3/§9), readable by discriminant alone.
///
/// Where each column's fact lives:
/// - `kind_token`: here; [`GeometryOp::kind_name`] reads it.
/// - `names`: copied from the compiler dispatch lists in
///   `reify-compiler/src/geometry.rs`.
/// - `operation`: copied from `geometry_op_to_operation` in
///   `reify-eval/src/engine_build.rs`, unverified (see the drift risk below).
/// - `parent_role`: a test-pinned copy of [`GeometryOp::parent_role`], which
///   derives it from [`GeometryOp::parents`] (see [`OpDescriptor::parent_role`]).
///
/// Use [`descriptor_for`] for keyed lookup.  The completeness test
/// `geometry_op_descriptors_table_is_complete` asserts exactly one row per
/// [`GeometryOpDiscriminants`] discriminant — adding a new [`GeometryOp`]
/// variant without a matching row hard-fails that test.
///
/// # Drift risk: `operation` (unverified copy until L2)
///
/// The `operation` column is hand-transcribed from `geometry_op_to_operation`
/// in `reify-eval/src/engine_build.rs`.  No cross-crate test currently
/// validates that it agrees with that authoritative function — only a few
/// rows are spot-checked in the completeness test.  If the source function
/// changes, the remaining rows may silently diverge.
///
/// This copy is intentional for L1 (PRD §9): the table is re-homed into
/// `reify-ir` so downstream crates can read it without depending on
/// `reify-eval`.  The drift risk is eliminated when L2 rewires
/// `geometry_op_to_operation` to read this table directly (at which point the
/// table becomes authoritative and the source function is deleted).  Until
/// that rewire lands, treat this column as an unverified copy and
/// cross-check against the source function when modifying either.
pub static GEOMETRY_OP_DESCRIPTORS: &[OpDescriptor] = &[
    // ── Primitives ───────────────────────────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::Box,
        operation: Some(Operation::PrimitiveBox),
        parent_role: ParentRole::None,
        kind_token: "Box",
        names: &["box", "box_centered"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Cylinder,
        operation: Some(Operation::PrimitiveCylinder),
        parent_role: ParentRole::None,
        kind_token: "Cylinder",
        names: &["cylinder", "cylinder_centered"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Sphere,
        operation: Some(Operation::PrimitiveSphere),
        parent_role: ParentRole::None,
        kind_token: "Sphere",
        names: &["sphere"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Tube,
        operation: Some(Operation::PrimitiveTube),
        parent_role: ParentRole::None,
        kind_token: "Tube",
        names: &["tube"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Cone,
        operation: Some(Operation::PrimitiveCone),
        parent_role: ParentRole::None,
        kind_token: "Cone",
        names: &["cone"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Wedge,
        operation: Some(Operation::PrimitiveWedge),
        parent_role: ParentRole::None,
        kind_token: "Wedge",
        names: &["wedge"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Torus,
        operation: Some(Operation::PrimitiveTorus),
        parent_role: ParentRole::None,
        kind_token: "Torus",
        names: &["torus"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::HalfSpace,
        operation: Some(Operation::PrimitiveHalfSpace),
        parent_role: ParentRole::None,
        kind_token: "HalfSpace",
        names: &["half_space"],
    },
    // ── Booleans ─────────────────────────────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::Union,
        operation: Some(Operation::BooleanUnion),
        parent_role: ParentRole::Pair,
        kind_token: "Union",
        names: &["union", "union_all"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Difference,
        operation: Some(Operation::BooleanDifference),
        parent_role: ParentRole::Pair,
        kind_token: "Difference",
        names: &["difference"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Intersection,
        operation: Some(Operation::BooleanIntersection),
        parent_role: ParentRole::Pair,
        kind_token: "Intersection",
        names: &["intersection", "intersection_all"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::BatchDifference,
        operation: Some(Operation::BooleanDifference),
        parent_role: ParentRole::VariadicOperands,
        kind_token: "BatchDifference",
        // No surface fn name: the compiler's `difference` peephole emits it
        // for `difference(x, union_all(..))` and `difference(x, <pattern>)`.
        names: &[],
    },
    // ── Modify ────────────────────────────────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::Fillet,
        operation: Some(Operation::ModifyFillet),
        parent_role: ParentRole::SingleTarget,
        kind_token: "Fillet",
        names: &["fillet", "fillet_all"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Chamfer,
        operation: Some(Operation::ModifyChamfer),
        parent_role: ParentRole::SingleTarget,
        kind_token: "Chamfer",
        names: &["chamfer"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::ChamferAsymmetric,
        operation: Some(Operation::ModifyChamfer),
        parent_role: ParentRole::SingleTarget,
        kind_token: "ChamferAsymmetric",
        names: &["chamfer_asymmetric"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Draft,
        operation: Some(Operation::ModifyDraft),
        parent_role: ParentRole::SingleTarget,
        kind_token: "Draft",
        names: &["draft"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Thicken,
        operation: Some(Operation::ModifyThicken),
        parent_role: ParentRole::SingleTarget,
        kind_token: "Thicken",
        names: &["thicken"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::ThickenAsymmetric,
        operation: Some(Operation::ModifyThicken),
        parent_role: ParentRole::SingleTarget,
        kind_token: "ThickenAsymmetric",
        names: &["thicken_asymmetric"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::OffsetCurve,
        operation: Some(Operation::ModifyOffsetCurve),
        parent_role: ParentRole::SingleTarget,
        kind_token: "OffsetCurve",
        names: &["offset_curve"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::ZoneSlab,
        operation: Some(Operation::ModifyZoneSlab),
        parent_role: ParentRole::SingleTarget,
        kind_token: "ZoneSlab",
        names: &["zone_slab"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::OffsetSolid,
        operation: Some(Operation::ModifyOffsetSolid),
        parent_role: ParentRole::SingleTarget,
        kind_token: "OffsetSolid",
        names: &["offset_solid"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::OffsetSurface,
        operation: Some(Operation::ModifyOffsetSurface),
        parent_role: ParentRole::SingleTarget,
        kind_token: "OffsetSurface",
        names: &["offset_surface"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Shell,
        operation: Some(Operation::ModifyShell),
        parent_role: ParentRole::SingleTarget,
        kind_token: "Shell",
        names: &["shell", "shell_open"],
    },
    // ── Transform ────────────────────────────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::Translate,
        operation: Some(Operation::TransformTranslate),
        parent_role: ParentRole::SingleTarget,
        kind_token: "Translate",
        names: &["translate"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Rotate,
        operation: Some(Operation::TransformRotate),
        parent_role: ParentRole::SingleTarget,
        kind_token: "Rotate",
        names: &["rotate"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Scale,
        operation: Some(Operation::TransformScale),
        parent_role: ParentRole::SingleTarget,
        kind_token: "Scale",
        names: &["scale"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::RotateAround,
        operation: Some(Operation::TransformRotateAround),
        parent_role: ParentRole::SingleTarget,
        kind_token: "RotateAround",
        names: &["rotate_around"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::ApplyTransform,
        operation: Some(Operation::TransformApplyTransform),
        parent_role: ParentRole::SingleTarget,
        kind_token: "ApplyTransform",
        names: &["apply_transform"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::AffineApply,
        operation: Some(Operation::TransformAffineApply),
        parent_role: ParentRole::SingleTarget,
        kind_token: "AffineApply",
        names: &["affine_apply"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::ScaleNonUniform,
        operation: Some(Operation::TransformScale),
        parent_role: ParentRole::SingleTarget,
        kind_token: "ScaleNonUniform",
        // No distinct surface fn name: the `scale` name is owned by the
        // uniform Scale descriptor. ScaleNonUniform is reached via the
        // compiler's arg-shape dispatch (Vector3 2nd arg), not a distinct
        // function name — mirrors the Split.names=&[] precedent below.
        names: &[],
    },
    // ── Pattern ──────────────────────────────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::LinearPattern,
        operation: Some(Operation::PatternLinear),
        parent_role: ParentRole::SingleTarget,
        kind_token: "LinearPattern",
        names: &["linear_pattern"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::CircularPattern,
        operation: Some(Operation::PatternCircular),
        parent_role: ParentRole::SingleTarget,
        kind_token: "CircularPattern",
        names: &["circular_pattern"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Mirror,
        operation: Some(Operation::PatternMirror),
        parent_role: ParentRole::SingleTarget,
        kind_token: "Mirror",
        names: &["mirror"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::LinearPattern2D,
        operation: Some(Operation::PatternLinear2D),
        parent_role: ParentRole::SingleTarget,
        kind_token: "LinearPattern2D",
        names: &["linear_pattern_2d"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::ArbitraryPattern,
        operation: Some(Operation::PatternArbitrary),
        parent_role: ParentRole::SingleTarget,
        kind_token: "ArbitraryPattern",
        names: &["arbitrary_pattern"],
    },
    // ── Sweep (single-profile + Pipe) ────────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::Extrude,
        operation: Some(Operation::SweepExtrude),
        parent_role: ParentRole::SingleProfile,
        kind_token: "Extrude",
        names: &["extrude"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::ExtrudeSymmetric,
        operation: Some(Operation::SweepExtrudeSymmetric),
        parent_role: ParentRole::SingleProfile,
        kind_token: "ExtrudeSymmetric",
        names: &["extrude_symmetric"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::ExtrudeInfinite,
        operation: Some(Operation::SweepExtrudeInfinite),
        parent_role: ParentRole::SingleProfile,
        kind_token: "ExtrudeInfinite",
        names: &["extrude_infinite", "extrude_infinite_symmetric"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Revolve,
        operation: Some(Operation::SweepRevolve),
        parent_role: ParentRole::SingleProfile,
        kind_token: "Revolve",
        names: &["revolve", "revolve_full"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Sweep,
        operation: Some(Operation::SweepSweep),
        parent_role: ParentRole::SingleProfile,
        kind_token: "Sweep",
        names: &["sweep"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::SweepGuided,
        operation: Some(Operation::SweepSweepGuided),
        parent_role: ParentRole::SingleProfile,
        kind_token: "SweepGuided",
        names: &["sweep_guided"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Pipe,
        operation: Some(Operation::SweepPipe),
        parent_role: ParentRole::None,
        kind_token: "Pipe",
        names: &["pipe"],
    },
    // ── Loft (multi-profile) ─────────────────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::Loft,
        operation: Some(Operation::SweepLoft),
        parent_role: ParentRole::VariadicProfiles,
        kind_token: "Loft",
        names: &["loft"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::LoftGuided,
        operation: Some(Operation::SweepLoftGuided),
        parent_role: ParentRole::VariadicProfiles,
        kind_token: "LoftGuided",
        names: &["loft_guided"],
    },
    // ── Curve constructors ───────────────────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::LineSegment,
        operation: Some(Operation::CurveLineSegment),
        parent_role: ParentRole::None,
        kind_token: "LineSegment",
        names: &["line_segment"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Arc,
        operation: Some(Operation::CurveArc),
        parent_role: ParentRole::None,
        kind_token: "Arc",
        names: &["arc"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Helix,
        operation: Some(Operation::CurveHelix),
        parent_role: ParentRole::None,
        kind_token: "Helix",
        names: &["helix"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::InterpCurve,
        operation: Some(Operation::CurveInterpCurve),
        parent_role: ParentRole::None,
        kind_token: "InterpCurve",
        names: &["interp"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::BezierCurve,
        operation: Some(Operation::CurveBezierCurve),
        parent_role: ParentRole::None,
        kind_token: "BezierCurve",
        names: &["bezier"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::NurbsCurve,
        operation: Some(Operation::CurveNurbsCurve),
        parent_role: ParentRole::None,
        kind_token: "NurbsCurve",
        names: &["nurbs"],
    },
    // ── Topology selector ────────────────────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::Split,
        // No Operation classifier — Split is dispatched via execute_split,
        // not execute, so geometry_op_to_operation's Split arm is
        // unreachable!(). Option<Operation> faithfully encodes this.
        operation: None,
        parent_role: ParentRole::TopologySelector,
        kind_token: "Split",
        names: &[],
    },
    // ── Profile (2-D face producers) ─────────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::RectangleProfile,
        operation: Some(Operation::ProfileRectangle),
        parent_role: ParentRole::None,
        kind_token: "RectangleProfile",
        names: &["rectangle"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::CircleProfile,
        operation: Some(Operation::ProfileCircle),
        parent_role: ParentRole::None,
        kind_token: "CircleProfile",
        names: &["circle"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::PolygonProfile,
        operation: Some(Operation::ProfilePolygon),
        parent_role: ParentRole::None,
        kind_token: "PolygonProfile",
        names: &["polygon"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::EllipseProfile,
        operation: Some(Operation::ProfileEllipse),
        parent_role: ParentRole::None,
        kind_token: "EllipseProfile",
        names: &["ellipse"],
    },
    // ── Surface (free-form, non-planar) ─────────────────────────────────────
    OpDescriptor {
        disc: GeometryOpDiscriminants::NurbsSurface,
        operation: Some(Operation::SurfaceNurbs),
        parent_role: ParentRole::None,
        kind_token: "NurbsSurface",
        names: &["nurbs_surface"],
    },
    OpDescriptor {
        disc: GeometryOpDiscriminants::Surface,
        operation: Some(Operation::Surface),
        parent_role: ParentRole::SingleTarget,
        kind_token: "Surface",
        names: &["isosurface"],
    },
];

/// Look up the descriptor for a [`GeometryOp`] discriminant.
///
/// Returns `None` only if `d` is absent from [`GEOMETRY_OP_DESCRIPTORS`]
/// (impossible when the table is complete — enforced by the
/// `geometry_op_descriptors_table_is_complete` test).
///
/// Mirrors `DimensionVector::canonical_name`'s linear scan over
/// `NAMED_DIMENSIONS` (`reify-core/src/dimension.rs`).
pub fn descriptor_for(d: GeometryOpDiscriminants) -> Option<&'static OpDescriptor> {
    GEOMETRY_OP_DESCRIPTORS.iter().find(|r| r.disc == d)
}

#[cfg(test)]
mod tests;
