//! `OcctKernel`'s `*_for_test` facades and the test-fixture shape constructors
//! behind them, over the [`ShapeStore`] API.

use reify_ir::{BRepKind, ExportError, GeometryError, GeometryHandleId, QueryError};

use crate::OcctKernel;
use crate::ffi;
use crate::ffi::ffi::{StepGuardFault, StepGuardProbeResult, ToleranceAndPcurveCensus};
use crate::ffi_fault::FfiFault;
use crate::shape_store::{ReprPolicy, ShapeStore};

/// The crate's one test-fixture API, visible to the integration tests in
/// `tests/` and to this crate's own `cfg(test)` modules alike. Gated behind the
/// `test-fixtures` cargo feature, through `lib.rs`'s `mod fixtures` declaration,
/// so that downstream consumers building `reify-kernel-occt` in normal mode do
/// not see these methods on `OcctKernel`'s public API surface.
///
/// Building any test target of this crate activates the self-dev-dep
/// `reify-kernel-occt = { path = ".", features = ["test-fixtures", ...] }` in
/// `Cargo.toml`, and cargo unifies `test-fixtures` into the lib-test build too.
/// Workspace siblings (e.g. `reify-eval`) that depend on this crate via
/// `reify-kernel-occt.workspace = true` do NOT enable the feature, so the
/// helpers remain hidden from production builds.
///
/// Naming: the `_for_test` suffix is retained for self-documentation; the
/// real isolation comes from the cfg gate on the module.
impl OcctKernel {
    /// Run the FULL production STEP export — same mutex, same
    /// `wrap_occt_call("export_step")` label, same INV-AD-4 plane-angle
    /// refusal guard — with exactly one fault injected at the Transfer step or
    /// into the transferred STEP model, returning the guard's audit counts
    /// alongside the file text.
    ///
    /// This is the ONLY way to reach the guard's failure arms; why no real
    /// input can, and what each fault corrupts, are both on
    /// [`StepGuardFault`].
    ///
    /// # Errors
    ///
    /// - `ExportError::InvalidHandle` — if the handle is unknown.
    /// - `ExportError::Kernel(_)` — the guard REFUSED the export (the
    ///   interesting case), Transfer did not return `IFSelect_RetDone`, or the
    ///   fault could not be injected into this fixture. All surface through the
    ///   production fault classification — a refusal or a failed Transfer as
    ///   `KernelFault::ContractViolation` — so a test asserting the refusal is
    ///   asserting exactly what a user would see.
    #[doc(hidden)]
    pub fn export_step_with_injected_fault_for_test(
        &self,
        handle: GeometryHandleId,
        schema: &str,
        fault: StepGuardFault,
    ) -> Result<StepGuardProbeResult, ExportError> {
        export_step_with_injected_fault(&self.store, handle, schema, fault)
    }

    /// The same injected export, REPORTING the guard's finding in
    /// [`StepGuardProbeResult::refusal`] instead of returning `Err`.
    ///
    /// It differs from `export_step_with_injected_fault_for_test` in its
    /// `StepGuardDisposition` and in nothing else; what that word covers is on
    /// the enum itself, in `cpp/step_io.cpp`.
    ///
    /// WHY BOTH EXIST. The refusing hook is the only place the production
    /// behaviour is observable — a guard violation must surface as Reify's
    /// own `KernelFault::ContractViolation`. But on that
    /// path the audit counts are reachable only as digits inside an English
    /// sentence, so every negative test had to scan the message for them. This
    /// one hands the same numbers back as `u32` fields; a test uses both and
    /// asserts the two texts agree.
    ///
    /// `refusal` is empty iff the export was accepted. When it is non-empty no
    /// file was written and `content` is empty — reporting a refusal does not
    /// weaken it into a warning.
    ///
    /// # Errors
    ///
    /// - `ExportError::InvalidHandle` — if the handle is unknown.
    /// - `ExportError::Kernel(_)` — Transfer did not return
    ///   `IFSelect_RetDone` (the disposition governs only the INV-AD-4
    ///   finding), or the fault could not be injected into this fixture. The
    ///   latter is a fixture defect rather than a finding about the model, so
    ///   it still surfaces as an error here: a fixture with nothing to
    ///   corrupt must not read as a guard hit.
    #[doc(hidden)]
    pub fn step_guard_probe_for_test(
        &self,
        handle: GeometryHandleId,
        schema: &str,
        fault: StepGuardFault,
    ) -> Result<StepGuardProbeResult, ExportError> {
        step_guard_probe(&self.store, handle, schema, fault)
    }

    /// Outward unit normal at the centroid of `face` as a typed `[f64; 3]`.
    ///
    /// Test-side counterpart to `kernel.query(GeometryQuery::FaceNormal(id))`
    /// that bypasses the `Value::String` JSON encoding. Useful for tests that
    /// filter faces by their outward-normal direction (e.g. cylinder cap vs.
    /// side) without coupling to the FaceNormal JSON shape.
    ///
    /// Calls the same `query_face_normal` FFI as the production query path,
    /// so semantics (REVERSED-aware outward direction, unit length, centroid
    /// sampling) are identical.
    ///
    /// # Errors
    ///
    /// - `QueryError::InvalidHandle` — if the handle is unknown.
    /// - `QueryError::Kernel` — if the shape is not a face, has no
    ///   underlying surface, or yields a degenerate normal.
    pub fn face_outward_unit_normal_for_test(
        &self,
        face: GeometryHandleId,
    ) -> Result<[f64; 3], QueryError> {
        crate::query::face_outward_unit_normal(&self.store, face)
    }

    /// Max edge tolerance, max vertex tolerance and pcurve count of `handle`'s
    /// shape: what an OCCT destructive boolean edits on its arguments, so a
    /// test can prove a boolean left its operands untouched (task 7441).
    ///
    /// # Errors
    ///
    /// - `QueryError::InvalidHandle` — if the handle is unknown.
    /// - `QueryError::Kernel(KernelFault::ContractViolation { .. })` — if the
    ///   shape has null topology or an edge whose TShape is not a
    ///   `BRep_TEdge`.
    #[doc(hidden)]
    pub fn tolerance_and_pcurve_census_for_test(
        &self,
        handle: GeometryHandleId,
    ) -> Result<ToleranceAndPcurveCensus, QueryError> {
        tolerance_and_pcurve_census(&self.store, handle)
    }

    /// Create a circle face at the given z-height via the OCCT FFI and store
    /// it in the kernel, returning its `GeometryHandleId`.
    ///
    /// Exposed for integration tests that need a `TopAbs_FACE` fixture without
    /// going through the production `GeometryOp` API, which has no standalone
    /// face constructor.
    pub fn store_circle_face_for_test(&mut self, radius: f64, z: f64) -> GeometryHandleId {
        circle_face(&mut self.store, radius, z)
    }

    /// Create a circle wire of `radius` at height `z` and store it as a `BRepKind::Wire`.
    pub fn store_circle_wire_for_test(&mut self, radius: f64, z: f64) -> GeometryHandleId {
        circle_wire(&mut self.store, radius, z)
    }

    /// Create an open cylindrical lateral face and store it as a `BRepKind::Face`.
    pub fn store_cylindrical_face_for_test(
        &mut self,
        radius: f64,
        height: f64,
    ) -> GeometryHandleId {
        cylindrical_face(&mut self.store, radius, height)
    }

    /// Store the EMPTY `TopoDS_Compound` fixture as a `BRepKind::Compound`.
    pub fn store_empty_compound_for_test(&mut self) -> GeometryHandleId {
        empty_compound(&mut self.store)
    }

    /// Store a non-null `OcctShape` wrapping null topology; `ShapeStore::get` refuses it on
    /// every read, whatever its kind. Stamped `BRepKind::Solid`, the kind its tests
    /// always stored it as.
    pub fn store_null_topology_for_test(&mut self) -> GeometryHandleId {
        null_topology(&mut self.store)
    }

    /// Create a `width × height` rectangular face centered at the origin in
    /// the XY plane via the OCCT FFI and store it in the kernel, returning
    /// its `GeometryHandleId` (registered with `BRepKind::Face`).
    ///
    /// Exposed for integration tests of sweep history primitives
    /// (`extrude_with_history`, `revolve_with_history`) that need a planar
    /// face profile. The production `GeometryOp` API has no standalone face
    /// constructor — see this `impl` block's docstring for the rationale.
    pub fn store_rect_face_for_test(&mut self, width: f64, height: f64) -> GeometryHandleId {
        rect_face(&mut self.store, width, height)
    }

    /// Create a `width × height` rectangular face in the XZ plane centered
    /// at `(cx, cy, cz)`, store it in the kernel, and return its
    /// `GeometryHandleId` (registered with `BRepKind::Face`).
    ///
    /// Variant of `store_rect_face_for_test` purpose-built for the
    /// `revolve_with_history` integration test: the rect is placed in the
    /// XZ plane (a plane containing the Z-axis), so revolving it about Z
    /// produces a non-degenerate torus-like solid: create rect in XY plane at
    /// origin → rotate 90° about X → translate to `(cx, cy, cz)`.
    /// `width` becomes the radial dimension (along X), `height` the axial
    /// dimension (along Z).
    pub fn store_rect_face_at_for_test(
        &mut self,
        width: f64,
        height: f64,
        cx: f64,
        cy: f64,
        cz: f64,
    ) -> GeometryHandleId {
        rect_face_at(&mut self.store, width, height, cx, cy, cz)
    }

    /// Create a triangular face in the plane Y=cy with vertices
    /// (x1, cy, z1), (x2, cy, z2), (x3, cy, z3), store it in the kernel,
    /// and return its `GeometryHandleId` (registered with `BRepKind::Face`).
    ///
    /// Used by the revolve history regression test (task 2636, step-3) to
    /// exercise a non-rectangular profile with one radial edge (bottom edge
    /// perpendicular to Z) and two slanted edges.  With cy=0, the face lies
    /// in the XZ plane, suitable for revolving about the Z axis.
    #[allow(clippy::too_many_arguments)] // 3 vertex coords + cy is intrinsic to triangle-face geometry; struct wrapping adds noise.
    pub fn store_triangle_face_at_for_test(
        &mut self,
        x1: f64,
        z1: f64,
        x2: f64,
        z2: f64,
        x3: f64,
        z3: f64,
        cy: f64,
    ) -> GeometryHandleId {
        triangle_face_at(&mut self.store, x1, z1, x2, z2, x3, z3, cy)
    }

    /// Build a non-manifold compound (3 faces sharing 1 edge) and store it.
    ///
    /// Returns the `GeometryHandleId` of the stored compound. Used by
    /// `conformance_integration` tests to verify that `IsManifold` returns `false`
    /// when an edge has 3+ incident faces.
    pub fn store_nonmanifold_compound_for_test(&mut self) -> GeometryHandleId {
        nonmanifold_compound(&mut self.store)
    }

    /// Build a malformed solid (10×10×10 mm box missing one face) and store it.
    ///
    /// The solid's open shell causes `BRepCheck_Analyzer::IsValid()` to return
    /// `false`, exercising the analyzer branch of `is_watertight` (as opposed to
    /// the shape-type guard branch). Used by `conformance_integration` tests.
    pub fn store_malformed_solid_for_test(&mut self) -> GeometryHandleId {
        malformed_solid(&mut self.store)
    }

    /// Build a non-orientable shell (2 faces using a shared edge with the same
    /// orientation) and store it.
    ///
    /// `ShapeAnalysis_Shell::CheckOrientedShells` returns `Standard_True` (problems
    /// found) for this shell, so `is_orientable` returns `false`. Used by
    /// `conformance_integration` tests.
    pub fn store_nonorientable_shell_for_test(&mut self) -> GeometryHandleId {
        nonorientable_shell(&mut self.store)
    }

    /// Extract the closed shell of a 10×10×10 mm box and store it.
    ///
    /// The returned shape has `TopAbs_ShapeType() == TopAbs_SHELL` and passes
    /// all three conformance predicates (`is_watertight`, `is_manifold`,
    /// `is_orientable`). Used by `conformance_integration` tests to exercise
    /// the `TopAbs_SHELL` guard arm in `is_watertight`.
    pub fn store_closed_shell_for_test(&mut self) -> GeometryHandleId {
        closed_shell(&mut self.store)
    }

    /// Build a closed, non-manifold shell and store it.
    ///
    /// The shell consists of two 10 mm³ box volumes sharing a single interior
    /// partition face at X = 10 mm. All 20 unique edges have at least 2 incident
    /// faces (no free edges → closed), but the 4 partition edges each have 3
    /// incident faces (non-manifold).
    ///
    /// Expected predicates: `is_closed=true`, `is_manifold=false`,
    /// `is_watertight=false`.
    ///
    /// Used by `conformance_integration` tests to distinguish the weaker
    /// `is_closed` predicate (no free edges) from `is_watertight` (Closed ∧
    /// Manifold). The C++ fixture validates the closed-non-manifold topology via
    /// a defensive structural self-check.
    pub fn store_closed_nonmanifold_shell_for_test(&mut self) -> GeometryHandleId {
        closed_nonmanifold_shell(&mut self.store)
    }

    /// Build a single straight edge along the X axis and store it.
    ///
    /// The returned shape has `TopAbs_ShapeType() == TopAbs_EDGE`. Used by
    /// `conformance_integration` tests to exercise the `TopAbs_EDGE`
    /// short-circuit path in `is_watertight`.
    pub fn store_edge_for_test(&mut self) -> GeometryHandleId {
        edge(&mut self.store)
    }

    /// Build a single vertex at the origin and store it.
    ///
    /// The returned shape has `TopAbs_ShapeType() == TopAbs_VERTEX`. Used by
    /// `conformance_integration` tests to exercise the `TopAbs_VERTEX`
    /// short-circuit path in `is_watertight`.
    pub fn store_vertex_for_test(&mut self) -> GeometryHandleId {
        vertex(&mut self.store)
    }

    /// Build a single vertex at `(x, y, z)` and store it.
    ///
    /// Parameterised companion to `store_vertex_for_test` for tests that need
    /// to pin a non-origin location (e.g. `vertex_point` round-trip
    /// verification in `tests/vertex_point_integration.rs`).
    // G-allow: task #3535 (done) vertex_point FFI test fixture; permanent integration-test support only (no production consumer intended)
    pub fn store_vertex_at_for_test(&mut self, x: f64, y: f64, z: f64) -> GeometryHandleId {
        vertex_at(&mut self.store, x, y, z)
    }

    /// Build a CompSolid containing one 10×10×10 mm box solid and store it.
    ///
    /// The returned shape has `TopAbs_ShapeType() == TopAbs_COMPSOLID`, which
    /// passes the shape-type guard in `is_watertight` and reaches
    /// `BRepCheck_Analyzer::IsValid()`. Used by `conformance_integration` tests.
    pub fn store_compsolid_for_test(&mut self) -> GeometryHandleId {
        compsolid(&mut self.store)
    }

    /// Apply a rotation+translation placement to `src_handle`'s shape using
    /// `BRepBuilderAPI_Transform(..., Copy=false)`, encoding the transform into
    /// `TopLoc_Location` rather than baking it into geometry.
    ///
    /// This produces a shape with a non-identity `TopLoc_Location`, which
    /// exercises the location-aware evaluation path in `BRepAdaptor_Surface`.
    /// Unlike the production `translate_shape`/`rotate_shape` FFI calls (which
    /// use `Copy=true` and bake the transform), this fixture preserves the
    /// non-identity location so it reaches the BRepAdaptor composition path.
    ///
    /// Used by placed-face integration tests to verify that `curvature_at` and
    /// `surface_normal_at` agree after the BRepAdaptor unification.
    #[allow(clippy::too_many_arguments)]
    pub fn store_placed_for_test(
        &mut self,
        src_handle: GeometryHandleId,
        ax: f64,
        ay: f64,
        az: f64,
        angle_rad: f64,
        dx: f64,
        dy: f64,
        dz: f64,
    ) -> GeometryHandleId {
        placed(
            &mut self.store,
            src_handle,
            ax,
            ay,
            az,
            angle_rad,
            dx,
            dy,
            dz,
        )
    }

    /// Build a half-space via the OCCT FFI and store it in the kernel, returning
    /// `Ok(GeometryHandleId)` on success or `Err(GeometryError)` on failure.
    ///
    /// The boundary plane passes through `(px, py, pz)` with outward normal
    /// `(nx, ny, nz)` pointing toward the retained material side.
    /// A zero-length normal returns `Err` (gp_Dir construction error).
    ///
    /// Used by `tests/half_space_integration.rs` to exercise `make_half_space`
    /// before `GeometryOp::HalfSpace` is wired (step-8).
    pub fn make_half_space_for_test(
        &mut self,
        px: f64,
        py: f64,
        pz: f64,
        nx: f64,
        ny: f64,
        nz: f64,
    ) -> Result<GeometryHandleId, GeometryError> {
        half_space(&mut self.store, px, py, pz, nx, ny, nz)
    }
}

/// Store a fixture shape under a stated kind. A `Fixed` policy always names
/// its kind, so the insert cannot fail.
fn insert_fixture(
    store: &mut ShapeStore,
    shape: cxx::UniquePtr<ffi::ffi::OcctShape>,
    kind: BRepKind,
) -> GeometryHandleId {
    store
        .insert(shape, ReprPolicy::Fixed(kind))
        .expect("a Fixed policy names its kind")
        .id
}

pub(crate) fn export_step_with_injected_fault(
    store: &ShapeStore,
    handle: GeometryHandleId,
    schema: &str,
    fault: StepGuardFault,
) -> Result<StepGuardProbeResult, ExportError> {
    let shape = store.get(handle)?;
    Ok(
        ffi::ffi::export_step_with_injected_fault_for_test(shape, schema, fault)
            .map_err(FfiFault::from)?,
    )
}

pub(crate) fn step_guard_probe(
    store: &ShapeStore,
    handle: GeometryHandleId,
    schema: &str,
    fault: StepGuardFault,
) -> Result<StepGuardProbeResult, ExportError> {
    let shape = store.get(handle)?;
    Ok(ffi::ffi::step_guard_probe_for_test(shape, schema, fault).map_err(FfiFault::from)?)
}

pub(crate) fn tolerance_and_pcurve_census(
    store: &ShapeStore,
    handle: GeometryHandleId,
) -> Result<ToleranceAndPcurveCensus, QueryError> {
    let shape = store.get(handle)?;
    Ok(ffi::ffi::tolerance_and_pcurve_census_for_test(shape).map_err(FfiFault::from)?)
}

pub(crate) fn circle_face(store: &mut ShapeStore, radius: f64, z: f64) -> GeometryHandleId {
    let shape = ffi::ffi::make_circle_face(radius, z)
        .expect("make_circle_face should succeed in test fixture");
    insert_fixture(store, shape, BRepKind::Face)
}

pub(crate) fn circle_wire(store: &mut ShapeStore, radius: f64, z: f64) -> GeometryHandleId {
    let shape = ffi::ffi::make_circle_wire(radius, z)
        .expect("make_circle_wire should succeed in test fixture");
    insert_fixture(store, shape, BRepKind::Wire)
}

pub(crate) fn cylindrical_face(
    store: &mut ShapeStore,
    radius: f64,
    height: f64,
) -> GeometryHandleId {
    let shape = ffi::ffi::make_cylindrical_face(radius, height)
        .expect("make_cylindrical_face should succeed in test fixture");
    insert_fixture(store, shape, BRepKind::Face)
}

pub(crate) fn empty_compound(store: &mut ShapeStore) -> GeometryHandleId {
    let shape = ffi::ffi::make_empty_compound_for_test()
        .expect("make_empty_compound_for_test should succeed");
    insert_fixture(store, shape, BRepKind::Compound)
}

pub(crate) fn null_topology(store: &mut ShapeStore) -> GeometryHandleId {
    let shape = ffi::ffi::make_null_shape_for_test();
    insert_fixture(store, shape, BRepKind::Solid)
}

pub(crate) fn rect_face(store: &mut ShapeStore, width: f64, height: f64) -> GeometryHandleId {
    let shape = ffi::ffi::make_rect_face(width, height, 0.0, 0.0, 0.0)
        .expect("make_rect_face should succeed in test fixture");
    insert_fixture(store, shape, BRepKind::Face)
}

pub(crate) fn rect_face_at(
    store: &mut ShapeStore,
    width: f64,
    height: f64,
    cx: f64,
    cy: f64,
    cz: f64,
) -> GeometryHandleId {
    let face = ffi::ffi::make_rect_face(width, height, 0.0, 0.0, 0.0)
        .expect("make_rect_face should succeed in test fixture");
    let rotated = ffi::ffi::rotate_shape(&face, 1.0, 0.0, 0.0, std::f64::consts::FRAC_PI_2)
        .expect("rotate_shape should succeed in test fixture");
    let translated = ffi::ffi::translate_shape(&rotated, cx, cy, cz)
        .expect("translate_shape should succeed in test fixture");
    insert_fixture(store, translated, BRepKind::Face)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn triangle_face_at(
    store: &mut ShapeStore,
    x1: f64,
    z1: f64,
    x2: f64,
    z2: f64,
    x3: f64,
    z3: f64,
    cy: f64,
) -> GeometryHandleId {
    let shape = ffi::ffi::make_triangle_face(x1, z1, x2, z2, x3, z3, cy)
        .expect("make_triangle_face should succeed in test fixture");
    insert_fixture(store, shape, BRepKind::Face)
}

pub(crate) fn nonmanifold_compound(store: &mut ShapeStore) -> GeometryHandleId {
    let shape = ffi::ffi::make_nonmanifold_compound_for_test()
        .expect("make_nonmanifold_compound_for_test should succeed");
    insert_fixture(store, shape, BRepKind::Compound)
}

pub(crate) fn malformed_solid(store: &mut ShapeStore) -> GeometryHandleId {
    let shape = ffi::ffi::make_malformed_solid_for_test()
        .expect("make_malformed_solid_for_test should succeed");
    insert_fixture(store, shape, BRepKind::Solid)
}

pub(crate) fn nonorientable_shell(store: &mut ShapeStore) -> GeometryHandleId {
    let shape = ffi::ffi::make_nonorientable_shell_for_test()
        .expect("make_nonorientable_shell_for_test should succeed");
    insert_fixture(store, shape, BRepKind::Shell)
}

pub(crate) fn closed_shell(store: &mut ShapeStore) -> GeometryHandleId {
    let shape = ffi::ffi::make_closed_shell_for_test()
        .expect("make_closed_shell_for_test should succeed");
    insert_fixture(store, shape, BRepKind::Shell)
}

pub(crate) fn closed_nonmanifold_shell(store: &mut ShapeStore) -> GeometryHandleId {
    let shape = ffi::ffi::make_closed_nonmanifold_shell_for_test()
        .expect("make_closed_nonmanifold_shell_for_test should succeed");
    insert_fixture(store, shape, BRepKind::Shell)
}

pub(crate) fn edge(store: &mut ShapeStore) -> GeometryHandleId {
    let shape = ffi::ffi::make_edge_for_test().expect("make_edge_for_test should succeed");
    insert_fixture(store, shape, BRepKind::Edge)
}

pub(crate) fn vertex(store: &mut ShapeStore) -> GeometryHandleId {
    let shape = ffi::ffi::make_vertex_for_test().expect("make_vertex_for_test should succeed");
    insert_fixture(store, shape, BRepKind::Vertex)
}

pub(crate) fn vertex_at(store: &mut ShapeStore, x: f64, y: f64, z: f64) -> GeometryHandleId {
    let shape = ffi::ffi::make_vertex_at_for_test(x, y, z)
        .expect("make_vertex_at_for_test should succeed");
    insert_fixture(store, shape, BRepKind::Vertex)
}

pub(crate) fn compsolid(store: &mut ShapeStore) -> GeometryHandleId {
    let shape =
        ffi::ffi::make_compsolid_for_test().expect("make_compsolid_for_test should succeed");
    insert_fixture(store, shape, BRepKind::Compound)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn placed(
    store: &mut ShapeStore,
    src_handle: GeometryHandleId,
    ax: f64,
    ay: f64,
    az: f64,
    angle_rad: f64,
    dx: f64,
    dy: f64,
    dz: f64,
) -> GeometryHandleId {
    let src = store
        .get(src_handle)
        .expect("store_placed_for_test: src_handle must be valid");
    let placed =
        ffi::ffi::apply_test_placement_for_test(src, ax, ay, az, angle_rad, dx, dy, dz)
            .expect("apply_test_placement_for_test should succeed");
    store.insert(placed, ReprPolicy::Inherit(src_handle))
        .expect("store_placed_for_test: src_handle's repr is recorded with its shape")
        .id
}

pub(crate) fn half_space(
    store: &mut ShapeStore,
    px: f64,
    py: f64,
    pz: f64,
    nx: f64,
    ny: f64,
    nz: f64,
) -> Result<GeometryHandleId, GeometryError> {
    let shape = ffi::ffi::make_half_space(px, py, pz, nx, ny, nz)
        .map_err(FfiFault::from)?;
    Ok(store.insert(shape, ReprPolicy::Fixed(BRepKind::Solid))?.id)
}
