//! Realization-read types: `RealizedContent`, `RealizationReadHandle`.
//!
//! Moved from `reify-eval`'s `engine_compute.rs` (task A / #4934). See
//! `docs/prds/v0_6/realization-read-api.md` task α §3.1.

use std::sync::Arc;

use reify_core::{ContentHash, RealizationNodeId};
use reify_ir::{Mesh, SampledField, VolumeMesh};

/// The content of a realized geometry node.
///
/// Wraps the three concrete content kinds the realization pipeline can produce,
/// each held behind an `Arc` for cheap cloning and multi-consumer sharing.
/// `Arc<T>: Clone` is unconditional, so this enum derives `Clone` even though
/// `SampledField` itself is not `Clone` (PRD §3.1 realization-read-api.md).
///
/// `None` content on a [`RealizationReadHandle`] (BRep-only or honest degradation)
/// means every accessor returns `None` — no content is fabricated, no panic
/// occurs (invariants §3.2-5 of the PRD).
///
/// See `docs/prds/v0_6/realization-read-api.md` task α §3.1.
#[derive(Debug, Clone)]
pub enum RealizedContent {
    /// A signed-distance field (volumetric scalar field).
    Sdf(Arc<SampledField>),
    /// A tessellated surface mesh.
    SurfaceMesh(Arc<Mesh>),
    /// A tetrahedral volume mesh.
    VolumeMesh(Arc<VolumeMesh>),
}

/// Minimal read-only wrapper over a realization node identity and its optional content.
///
/// Passed to `ComputeFn` invocations that declare realization inputs.
/// `content_hash` identifies the content (matches the compute-cache key's
/// realization hash). The `content()` accessor returns the payload when content
/// is available; `None` when BRep-only or not yet hydrated (honest-degradation
/// invariant §3.2-5, realization-read-api.md §3.2).
///
/// The `content` field is private: `new()` is the sole construction path,
/// honouring PRD §3.1 "only the Engine-side constructor builds handles".
///
/// See `docs/prds/v0_6/realization-read-api.md` task α §3.1/§3.2.
#[derive(Debug, Clone)]
pub struct RealizationReadHandle {
    /// Identity of the realization node this handle references.
    pub node_id: RealizationNodeId,
    /// Content hash of the realization (mirrors the compute-cache key).
    pub content_hash: ContentHash,
    /// Optional content payload.  Private so `new()` is the sole construction
    /// path (PRD §3.1).
    content: Option<RealizedContent>,
}

impl RealizationReadHandle {
    /// Construct a handle from its three components.
    ///
    /// `pub` (not `pub(crate)`) because external integration tests and future
    /// η two-way boundary tests construct handles from outside this crate.
    pub fn new(
        node_id: RealizationNodeId,
        content_hash: ContentHash,
        content: Option<RealizedContent>,
    ) -> Self {
        Self {
            node_id,
            content_hash,
            content,
        }
    }

    /// Return a reference to the content payload, or `None` when absent.
    pub fn content(&self) -> Option<&RealizedContent> {
        self.content.as_ref()
    }

    /// Return a reference to the inner [`SampledField`] when the content is
    /// [`RealizedContent::Sdf`]; `None` otherwise.
    pub fn sdf(&self) -> Option<&SampledField> {
        match self.content.as_ref() {
            Some(RealizedContent::Sdf(a)) => Some(a),
            _ => None,
        }
    }

    /// Return a reference to the inner [`Mesh`] when the content is
    /// [`RealizedContent::SurfaceMesh`]; `None` otherwise.
    pub fn surface_mesh(&self) -> Option<&Mesh> {
        match self.content.as_ref() {
            Some(RealizedContent::SurfaceMesh(a)) => Some(a),
            _ => None,
        }
    }

    /// Return a reference to the inner [`VolumeMesh`] when the content is
    /// [`RealizedContent::VolumeMesh`]; `None` otherwise.
    pub fn volume_mesh(&self) -> Option<&VolumeMesh> {
        match self.content.as_ref() {
            Some(RealizedContent::VolumeMesh(a)) => Some(a),
            _ => None,
        }
    }

    /// Return a reference to the per-node B-rep `reify_ir::BoundaryAssociation`
    /// threaded onto the realized [`VolumeMesh`] (task 4092 — FEA face-selector
    /// boundary conditions), or `None` when no attribution is present.
    ///
    /// Boundary rides *inside* the `Arc<VolumeMesh>` (the
    /// `Option<BoundaryAssociation>` field added in step-2), so this is a
    /// one-line delegation through [`Self::volume_mesh`] — no new
    /// [`RealizedContent`] variant and no `realization_content` projection
    /// churn. Returns `None` for a `VolumeMesh` produced without attribution
    /// (`boundary: None`), for non-`VolumeMesh` content, and for a `None`-content
    /// handle. The FEA trampoline maps the resolved face handles to clamp/load
    /// node sets via this accessor + `boundary_node_set`.
    pub fn boundary(&self) -> Option<&reify_ir::BoundaryAssociation> {
        self.volume_mesh().and_then(|vm| vm.boundary.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use reify_core::{ContentHash, RealizationNodeId};
    use reify_ir::{
        BoundaryAssociation, ElementOrderTag, GeometryHandleId, InterpolationKind, Mesh,
        NodeAttachment, SampledField, SampledGridKind, VolumeConnectivity, VolumeMesh,
    };

    use super::{RealizationReadHandle, RealizedContent};

    #[test]
    fn handle_new_stores_content_hash_and_content_accessor_returns_it() {
        let h = RealizationReadHandle::new(
            RealizationNodeId::new("n", 0),
            ContentHash(7),
            Some(RealizedContent::SurfaceMesh(Arc::new(Mesh {
                vertices: vec![],
                indices: vec![],
                normals: None,
            }))),
        );
        assert_eq!(
            h.content_hash,
            ContentHash(7),
            "content_hash field must be stored"
        );
        assert!(
            matches!(h.content(), Some(RealizedContent::SurfaceMesh(_))),
            "content() must return the stored variant",
        );
    }

    #[test]
    fn typed_accessor_volume_mesh_returns_some_others_none() {
        let h = RealizationReadHandle::new(
            RealizationNodeId::new("v", 0),
            ContentHash(1),
            Some(RealizedContent::VolumeMesh(Arc::new(VolumeMesh {
                vertices: vec![],
                connectivity: VolumeConnectivity::Tet {
                    indices: vec![],
                    order: ElementOrderTag::P1,
                },
                normals: None,
                boundary: None,
            }))),
        );
        assert!(
            h.volume_mesh().is_some(),
            "volume_mesh() must return Some for VolumeMesh content"
        );
        assert!(
            h.sdf().is_none(),
            "sdf() must return None for VolumeMesh content"
        );
        assert!(
            h.surface_mesh().is_none(),
            "surface_mesh() must return None for VolumeMesh content"
        );
    }

    #[test]
    fn typed_accessor_surface_mesh_returns_some_others_none() {
        let h = RealizationReadHandle::new(
            RealizationNodeId::new("s", 0),
            ContentHash(2),
            Some(RealizedContent::SurfaceMesh(Arc::new(Mesh {
                vertices: vec![],
                indices: vec![],
                normals: None,
            }))),
        );
        assert!(
            h.surface_mesh().is_some(),
            "surface_mesh() must return Some for SurfaceMesh content"
        );
        assert!(
            h.sdf().is_none(),
            "sdf() must return None for SurfaceMesh content"
        );
        assert!(
            h.volume_mesh().is_none(),
            "volume_mesh() must return None for SurfaceMesh content"
        );
    }

    #[test]
    fn typed_accessor_sdf_returns_some_others_none() {
        let sf = SampledField {
            name: "test".to_string(),
            kind: SampledGridKind::Regular1D,
            bounds_min: vec![0.0],
            bounds_max: vec![1.0],
            spacing: vec![1.0],
            axis_grids: vec![vec![0.0, 1.0]],
            interpolation: InterpolationKind::Linear,
            data: vec![0.0, 1.0],
            oob_emitted: AtomicBool::new(false),
        };
        let h = RealizationReadHandle::new(
            RealizationNodeId::new("f", 0),
            ContentHash(3),
            Some(RealizedContent::Sdf(Arc::new(sf))),
        );
        assert!(h.sdf().is_some(), "sdf() must return Some for Sdf content");
        assert!(
            matches!(h.content(), Some(RealizedContent::Sdf(_))),
            "content() must return Some(Sdf) for Sdf content",
        );
        assert!(
            h.surface_mesh().is_none(),
            "surface_mesh() must return None for Sdf content"
        );
        assert!(
            h.volume_mesh().is_none(),
            "volume_mesh() must return None for Sdf content"
        );
    }

    #[test]
    fn typed_accessors_all_none_when_content_is_none() {
        let h = RealizationReadHandle::new(RealizationNodeId::new("x", 0), ContentHash(0), None);
        assert!(
            h.content().is_none(),
            "content() must be None for None-content handle"
        );
        assert!(
            h.sdf().is_none(),
            "sdf() must be None for None-content handle"
        );
        assert!(
            h.surface_mesh().is_none(),
            "surface_mesh() must be None for None-content handle"
        );
        assert!(
            h.volume_mesh().is_none(),
            "volume_mesh() must be None for None-content handle"
        );
    }

    #[test]
    fn boundary_accessor_returns_threaded_association_else_none() {
        // A non-trivial threaded association: two surface nodes on distinct faces.
        let mut b = BoundaryAssociation::default();
        b.associate(0, NodeAttachment::OnFace(GeometryHandleId(7)));
        b.associate(3, NodeAttachment::OnFace(GeometryHandleId(9)));

        let with = RealizationReadHandle::new(
            RealizationNodeId::new("b", 0),
            ContentHash(10),
            Some(RealizedContent::VolumeMesh(Arc::new(VolumeMesh {
                vertices: vec![0.0; 12],
                connectivity: VolumeConnectivity::Tet {
                    indices: vec![0, 1, 2, 3],
                    order: ElementOrderTag::P1,
                },
                normals: None,
                boundary: Some(b.clone()),
            }))),
        );
        // boundary() returns Some(&b) and equals the threaded association.
        assert_eq!(
            with.boundary(),
            Some(&b),
            "boundary() must return the threaded BoundaryAssociation by reference"
        );
        // The mesh accessor is unperturbed — boundary rides inside the Arc<VolumeMesh>.
        assert!(
            with.volume_mesh().is_some(),
            "volume_mesh() must still return Some when boundary is threaded"
        );

        // VolumeMesh with boundary None → boundary() is None.
        let no_boundary = RealizationReadHandle::new(
            RealizationNodeId::new("b", 1),
            ContentHash(11),
            Some(RealizedContent::VolumeMesh(Arc::new(VolumeMesh {
                vertices: vec![],
                connectivity: VolumeConnectivity::Tet {
                    indices: vec![],
                    order: ElementOrderTag::P1,
                },
                normals: None,
                boundary: None,
            }))),
        );
        assert!(
            no_boundary.boundary().is_none(),
            "boundary() must be None for a VolumeMesh whose boundary is None"
        );

        // Non-VolumeMesh content → boundary() is None.
        let surface = RealizationReadHandle::new(
            RealizationNodeId::new("b", 2),
            ContentHash(12),
            Some(RealizedContent::SurfaceMesh(Arc::new(Mesh {
                vertices: vec![],
                indices: vec![],
                normals: None,
            }))),
        );
        assert!(
            surface.boundary().is_none(),
            "boundary() must be None for non-VolumeMesh content"
        );

        // No content → boundary() is None.
        let empty =
            RealizationReadHandle::new(RealizationNodeId::new("b", 3), ContentHash(13), None);
        assert!(
            empty.boundary().is_none(),
            "boundary() must be None for a None-content handle"
        );
    }

    #[test]
    fn clone_shares_arc_allocation_ptr_eq() {
        let h = RealizationReadHandle::new(
            RealizationNodeId::new("c", 0),
            ContentHash(42),
            Some(RealizedContent::VolumeMesh(Arc::new(VolumeMesh {
                vertices: vec![],
                connectivity: VolumeConnectivity::Tet {
                    indices: vec![],
                    order: ElementOrderTag::P1,
                },
                normals: None,
                boundary: None,
            }))),
        );
        let c = h.clone();
        // Clone must share the inner Arc allocation (ptr_eq invariant §8).
        assert!(
            std::ptr::eq(h.volume_mesh().unwrap(), c.volume_mesh().unwrap()),
            "cloned handle must share the same Arc allocation (ptr_eq)",
        );
        assert_eq!(
            h.content_hash, c.content_hash,
            "content_hash must match after clone"
        );
    }
}
