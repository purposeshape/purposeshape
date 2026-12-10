//! Geometry handles and their representation classifiers.

use crate::geometry_id::GeometryHandleId;

/// An opaque handle to a geometry object managed by a kernel.
#[derive(Debug, Clone)]
pub struct GeometryHandle {
    pub id: GeometryHandleId,
    /// B-rep sub-shape classification for this handle.
    ///
    /// `Some(BRepKind::*)` for B-rep kernels (OCCT / OpenCASCADE) where
    /// sub-shape classification is meaningful (Solid, Shell, Wire, Compound,
    /// Edge, Face). `None` for non-B-rep kernels (Mesh/Sdf/Voxel/VolumeMesh
    /// families per [`ReprKind`]) where no B-rep sub-shape exists.
    ///
    /// Use [`ReprKind`] for the coarse kernel-family classifier; `repr` is
    /// only populated when the kernel is a genuine B-rep kernel (OCCT).
    pub repr: Option<BRepKind>,
}

/// B-rep sub-shape classifier for geometry handles managed by the OCCT kernel.
///
/// Renamed from `ReprKind` (task 2640) to free the `ReprKind` name for the
/// multi-kernel coarse classifier (`BRep | Mesh | Sdf | Voxel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BRepKind {
    /// B-rep solid.
    Solid,
    /// Shell (open or closed).
    Shell,
    /// Wire.
    Wire,
    /// Compound of multiple shapes.
    Compound,
    /// Single edge — produced by `extract_edges`.
    ///
    /// Distinct from `Wire` (which is a sequence of edges joined end-to-end).
    Edge,
    /// Single face — produced by `extract_faces`.
    ///
    /// Distinct from `Shell` (which is a collection of faces, possibly closed).
    Face,
    /// Single vertex — produced by `extract_vertices`.
    ///
    /// Distinct from `Wire`/`Shell`/`Solid` (higher-dimensional aggregates).
    /// 0-dimensional analogue of `Edge` (1-D) / `Face` (2-D). Registered by
    /// `OcctKernel::extract_vertices` (task B) for each `TopoDS_Vertex`
    /// enumerated by `TopExp::MapShapes(.., TopAbs_VERTEX, ..)`.
    Vertex,
}

/// Multi-kernel representation family classifier.
///
/// Classifies the broad representation family a geometry handle belongs to,
/// independent of any particular kernel's internal sub-shape hierarchy.
/// Use this as the outer key of [`crate::RealizationCache`] (together with
/// `entity_id` and tolerance) to keep per-family caches isolated.
///
/// Defined in PRD `docs/prds/v0_2/multi-kernel.md` "Resolved design decisions":
/// four variants at the kernel-family level. Extensible in non-breaking minor
/// versions — match arms should always include a catch-all to remain forward-
/// compatible once this enum is stabilised.
///
/// See also [`BRepKind`] for the finer-grained B-rep sub-shape classifier
/// (Solid / Shell / Wire / Compound / Edge / Face) used by the OCCT kernel.
///
/// `Ord` / `PartialOrd` are derived (in declaration order: BRep < Mesh < Sdf
/// < Voxel < VolumeMesh) so the dispatcher can seed its BFS frontier in a
/// deterministic order via `BTreeSet<ReprKind>` even when the caller passes
/// `&HashSet<ReprKind>` of `available` reprs. Without this, the seeding loop
/// would inherit HashMap salt order and selection across multi-seed cases
/// would depend on hashing rather than the registered kernel set, breaking
/// the PRD's "Selection deterministic" contract.
///
/// `VolumeMesh` is appended last in the v0.3 extension so the existing
/// `BRep < Mesh < Sdf < Voxel` ordering stays unchanged for callers that
/// pass legacy four-variant `available` sets — kernel selection on the
/// surface-mesh path remains bit-identical.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum ReprKind {
    /// Boundary-representation solid (OCCT / OpenCASCADE B-rep kernel).
    ///
    /// `Default` is implemented with `BRep` as the `#[default]` variant
    /// (the v0.2 baseline) so that `strum::EnumIter` can synthesise the
    /// data-carrying `Operation::Convert { from: ReprKind }` variant via
    /// `ReprKind::default()` when iterating over `Operation` variants
    /// (classifier completeness test, task 4049).
    ///
    /// **Do not use `ReprKind::default()` in production demand or kernel-
    /// selection logic.** A silent default to BRep there would mask a
    /// missing-repr case rather than surfacing it as a diagnostic.
    #[default]
    BRep,
    /// Surface mesh (triangle or quad mesh, e.g. Manifold).
    Mesh,
    /// Signed-distance field / implicit surface (e.g. Fidget).
    Sdf,
    /// Volumetric voxel grid (e.g. OpenVDB).
    Voxel,
    /// Volumetric tetrahedral mesh (e.g. Gmsh HXT). Distinct from [`ReprKind::Mesh`]
    /// (boundary-only triangulation) — `VolumeMesh` carries interior tet
    /// elements for FEA assembly. Produced by the v0.3 surface→volume
    /// meshing pipeline (`reify-kernel-gmsh`).
    VolumeMesh,
}

#[cfg(test)]
mod tests;
