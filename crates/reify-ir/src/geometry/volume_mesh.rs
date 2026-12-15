//! The volumetric mesh value produced by the surface→volume and swept meshing pipelines.

use crate::boundary_attachment::BoundaryAssociation;

/// FEA element-order discriminator for the tetrahedral
/// [`VolumeConnectivity::Tet`] family.
///
/// `P1` tetrahedra carry only corner nodes (linear shape functions). `P2`
/// tetrahedra add the edge midpoints in Gmsh's canonical local ordering
/// (quadratic shape functions). The per-order numbers live on the tag:
/// [`ElementOrderTag::polynomial_degree`] and [`ElementOrderTag::nodes_per_tet`].
///
/// Used both as a field of [`VolumeConnectivity::Tet`] and as one of the
/// inputs to the volume-mesh cache key (`reify_kernel_gmsh::cache_key`), so
/// changing element order between two otherwise-identical mesh requests
/// produces a distinct cache entry. `Hex`/`Wedge` elements are P1-only in
/// v0.3.x and carry no `ElementOrderTag` — see [`VolumeConnectivity`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElementOrderTag {
    /// 4-node tetrahedral element (linear shape functions).
    P1,
    /// 10-node tetrahedral element (quadratic shape functions; 4 corners +
    /// 6 edge midpoints in Gmsh canonical order).
    P2,
}

impl ElementOrderTag {
    /// The shape functions' polynomial degree, the value gmsh's `Mesh.ElementOrder` option takes.
    pub const fn polynomial_degree(self) -> u32 {
        match self {
            Self::P1 => 1,
            Self::P2 => 2,
        }
    }

    /// Nodes per tetrahedral element, which is the flat index-buffer stride.
    pub const fn nodes_per_tet(self) -> usize {
        match self {
            Self::P1 => 4,
            Self::P2 => 10,
        }
    }
}

/// Element connectivity for a [`VolumeMesh`] — exactly one element family
/// per mesh (no within-body mixing).
///
/// Modeled as a discriminated union rather than parallel optional fields on
/// `VolumeMesh` so illegal states (e.g. a mesh carrying both tet and hex
/// indices, or a hex mesh tagged with an `ElementOrderTag`) are
/// unrepresentable. `Tet` carries an explicit [`ElementOrderTag`] (P1 or
/// P2); `Hex` and `Wedge` are P1-only in v0.3.x (task 4986 — hex/wedge
/// Phase-A activation) and so carry no order field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VolumeConnectivity {
    /// Tetrahedral connectivity: 4 indices per element for P1, 10 per
    /// element for P2 (4 corner + 6 edge midpoints in Gmsh canonical order).
    Tet {
        /// Flat per-element index buffer (stride 4 for P1, 10 for P2).
        indices: Vec<u32>,
        /// Element order discriminator (P1 = 4 nodes/elem, P2 = 10 nodes/elem).
        order: ElementOrderTag,
    },
    /// Hex8 connectivity (P1 only): 8 indices per element.
    ///
    /// Index ordering follows the canonical hex8 ordering documented in
    /// `reify_solver_elastic::assembly::hex` / `sweep::SweptConnectivity::Hex`:
    /// bottom face first (CCW), then top face in the same cyclic order.
    Hex {
        /// Flat per-element index buffer (stride 8).
        indices: Vec<u32>,
    },
    /// Wedge (PRI6) connectivity (P1 only): 6 indices per element.
    ///
    /// Index ordering follows the canonical wedge/PRI6 ordering documented in
    /// `reify_solver_elastic::assembly::wedge` / `sweep::SweptConnectivity::Wedge`:
    /// bottom face first (CCW), then top face in the same cyclic order.
    Wedge {
        /// Flat per-element index buffer (stride 6).
        indices: Vec<u32>,
    },
}

/// Volumetric mesh produced by the v0.3 surface→volume meshing pipeline
/// (e.g. Gmsh HXT tets) or the swept hex/wedge pipeline
/// (`reify_solver_elastic::sweep::sweep_2d_mesh_to_3d`, task 4986).
///
/// Mirrors [`Mesh`]'s field shape (`vertices: Vec<f32>` flat XYZ triples,
/// optional flat `normals`) so existing helpers that walk vertex positions
/// can share code. The structural difference is `connectivity`: a
/// [`VolumeConnectivity`] discriminated union carrying exactly one element
/// family's flat per-element index buffer, distinct from `Mesh::indices` (3
/// indices per surface triangle).
///
/// `connectivity` tags the per-element family and arity so downstream
/// consumers (`reify-solver-elastic` for FEA stiffness assembly, future GUI
/// volume renderers) can read the index stride without round-tripping
/// through a separate metadata channel. Convenience accessors
/// (`tet_indices`, `element_order`, `hex_indices`, `wedge_indices`,
/// `nodes_per_element`) bound the churn of matching on `connectivity` at
/// every read site.
///
/// [`Mesh`]: crate::geometry::Mesh
#[derive(Debug, Clone)]
pub struct VolumeMesh {
    /// Vertex positions, flat [x0, y0, z0, x1, y1, z1, ...].
    pub vertices: Vec<f32>,
    /// Element connectivity — exactly one of Tet/Hex/Wedge (no within-body
    /// mixing). See [`VolumeConnectivity`].
    pub connectivity: VolumeConnectivity,
    /// Optional per-vertex normals (flat, same layout as `vertices`); seldom
    /// populated for volume meshes since interior nodes have no canonical
    /// surface-normal direction, but kept here as an `Option` so a future
    /// boundary-extraction step can carry surface normals through without
    /// changing the type's shape.
    pub normals: Option<Vec<f32>>,
    /// Optional per-node B-rep attribution for the realized tet mesh: maps each
    /// surface node index to the source-body face/edge/vertex it was emitted
    /// onto. `None` when the mesh was not produced with attribution (every
    /// current constructor); `Some` only when an attribution-aware producer
    /// (e.g. the gmsh `mesh_surface_to_volume_attributed` path, task 4092)
    /// threads it on. Rides through the entire `store_volume_mesh` →
    /// `volume_mesh` read-back → `RealizedContent::VolumeMesh` projection so
    /// `RealizationReadHandle::boundary()` can surface it without any
    /// `RealizedContent` churn.
    pub boundary: Option<BoundaryAssociation>,
}

impl VolumeMesh {
    /// Borrow this mesh's element connectivity.
    pub fn connectivity(&self) -> &VolumeConnectivity {
        &self.connectivity
    }

    /// Tet element indices (4/elem for P1, 10/elem for P2), or `None` if
    /// this mesh's connectivity is `Hex` or `Wedge`.
    pub fn tet_indices(&self) -> Option<&[u32]> {
        match &self.connectivity {
            VolumeConnectivity::Tet { indices, .. } => Some(indices),
            VolumeConnectivity::Hex { .. } | VolumeConnectivity::Wedge { .. } => None,
        }
    }

    /// Element order discriminator (P1/P2), or `None` if this mesh's
    /// connectivity is `Hex` or `Wedge` (both P1-only, no order field).
    pub fn element_order(&self) -> Option<ElementOrderTag> {
        match &self.connectivity {
            VolumeConnectivity::Tet { order, .. } => Some(*order),
            VolumeConnectivity::Hex { .. } | VolumeConnectivity::Wedge { .. } => None,
        }
    }

    /// Hex8 element indices (8/elem), or `None` if this mesh's connectivity
    /// is `Tet` or `Wedge`.
    pub fn hex_indices(&self) -> Option<&[u32]> {
        match &self.connectivity {
            VolumeConnectivity::Hex { indices } => Some(indices),
            VolumeConnectivity::Tet { .. } | VolumeConnectivity::Wedge { .. } => None,
        }
    }

    /// Wedge/PRI6 element indices (6/elem), or `None` if this mesh's
    /// connectivity is `Tet` or `Hex`.
    pub fn wedge_indices(&self) -> Option<&[u32]> {
        match &self.connectivity {
            VolumeConnectivity::Wedge { indices } => Some(indices),
            VolumeConnectivity::Tet { .. } | VolumeConnectivity::Hex { .. } => None,
        }
    }

    /// Nodes per element for this mesh's connectivity family: 4 (P1 tet), 10
    /// (P2 tet), 8 (hex), or 6 (wedge).
    pub fn nodes_per_element(&self) -> usize {
        match &self.connectivity {
            VolumeConnectivity::Tet { order, .. } => order.nodes_per_tet(),
            VolumeConnectivity::Hex { .. } => 8,
            VolumeConnectivity::Wedge { .. } => 6,
        }
    }

    /// Read the XYZ position of node `idx` from the flat `vertices` buffer
    /// (layout: `[x0, y0, z0, x1, y1, z1, …]`, stride 3).
    ///
    /// Returns `None` if `idx * 3 + 3` would overflow `usize` or fall
    /// outside `vertices.len()`.  Callers map `None` to whatever
    /// crate-local error variant they prefer; e.g.
    /// `compute_dirichlet_bcs` in `reify-mesh-morph::boundary` maps it to
    /// `ProjectionFailure::InvalidNodeIndex(idx)`.
    ///
    /// The raw `f32` representation is returned; widening to `f64` for FEA
    /// arithmetic is the caller's responsibility.
    pub fn vertex(&self, idx: u32) -> Option<[f32; 3]> {
        let i = idx as usize;
        let base = i.checked_mul(3)?;
        let end = base.checked_add(3)?;
        if end > self.vertices.len() {
            return None;
        }
        Some([
            self.vertices[base],
            self.vertices[base + 1],
            self.vertices[base + 2],
        ])
    }

    /// Return the XYZ coordinates of node `idx` as `[f64; 3]`, widening from
    /// the stored `f32` representation.
    ///
    /// This is a f64-widening sibling of [`Self::vertex`], intended for
    /// callers whose downstream computation runs in f64 (FEA arithmetic,
    /// Laplacian smoothing).  All bounds-checking is delegated to `vertex`;
    /// this method adds no new indexing logic.
    ///
    /// Returns `None` for the same out-of-range or overflow conditions as
    /// `vertex`.
    pub fn vertex_f64(&self, idx: u32) -> Option<[f64; 3]> {
        self.vertex(idx)
            .map(|[x, y, z]| [x as f64, y as f64, z as f64])
    }
}

#[cfg(test)]
mod tests;
