//! `reify-shell-extract` — mid-surface extraction from a thin solid's signed
//! distance field, for shell-element FEA and wall-thickness checks.
//! PRD: `docs/prds/v0_4/structural-analysis-shells.md`.
//!
//! The input is a Regular3D narrow-band SDF [`reify_ir::SampledField`], such as
//! a grid `reify-kernel-openvdb`'s `lower_to_sampled` lowered or a realized
//! body's SDF. reify-eval's `shell-extract::extract` compute target runs the
//! five phases in order:
//!
//! 1. [`compute_medial_mask`] tags the voxels midway between opposing walls.
//! 2. [`extract_mid_surface`] meshes that mask, with a thickness per vertex.
//! 3. [`prune_branches`] removes the medial surface's spurious branches.
//! 4. [`mesh_mid_surface`] merges duplicate vertices and gates triangle quality.
//! 5. [`segment_regions`] classifies each region as shell- or tet-eligible.
//!
//! [`ShellExtractionResult`] is the cacheable result. [`partition_body`] routes a
//! segmented body's regions to shell or tet elements and finds their interfaces.
//! [`min_wall_thickness`] and [`min_feature_size_measure`] serve the DFM
//! `diagnose` checks.
//!
//! # Branch-pruning smoke test (T3)
//!
//! ```
//! use reify_shell_extract::{prune_branches, PruneOptions, PruneResult, MidSurfaceMesh};
//!
//! let mesh = MidSurfaceMesh { vertices: vec![], triangles: vec![], thickness: vec![] };
//! let result: PruneResult =
//!     prune_branches(&mesh, &PruneOptions::default()).unwrap();
//! assert!(result.mesh.vertices.is_empty() && result.metrics.output_triangle_count == 0);
//! ```
//!
//! # Mid-surface mesher smoke test (T9)
//!
//! ```
//! use reify_shell_extract::{mesh_mid_surface, MesherOptions, MesherResult, MidSurfaceMesh};
//!
//! let mesh = MidSurfaceMesh { vertices: vec![], triangles: vec![], thickness: vec![] };
//! let result: MesherResult =
//!     mesh_mid_surface(&mesh, &MesherOptions::default()).unwrap();
//! assert!(result.mesh.vertices.is_empty() && result.metrics.triangle_count == 0);
//! ```
//!
//! # Region-segmentation smoke test
//!
//! ```
//! use reify_shell_extract::{
//!     segment_regions, MedialMask, MidSurfaceMesh,
//!     SegmentationError, SegmentationOptions, SegmentationResult, SingleBodyMask,
//! };
//!
//! let mask = MedialMask { spacing: [1.0, 1.0, 1.0], origin: [0.0, 0.0, 0.0], voxels: vec![] };
//! let mesh = MidSurfaceMesh { vertices: vec![], triangles: vec![], thickness: vec![] };
//! let single_body = SingleBodyMask::new(mask);
//! let result: SegmentationResult =
//!     segment_regions(&single_body, &mesh, &SegmentationOptions::default()).unwrap();
//! assert!(result.regions.is_empty() && result.vertex_labels.is_empty()
//!         && result.triangle_labels.is_empty());
//! let _: SegmentationError = SegmentationError::InvalidThreshold { value: 0.0 };
//! ```
//!
//! # Mid-surface extraction smoke test
//!
//! ```
//! use reify_shell_extract::{
//!     extract_mid_surface, GridValidationError, MedialMask, MidSurfaceError, MidSurfaceMesh,
//!     MidSurfaceOptions,
//! };
//! use reify_ir::value::{InterpolationKind, SampledField, SampledGridKind};
//! use std::sync::atomic::AtomicBool;
//!
//! let sdf = SampledField {
//!     name: "smoke-mid".to_string(),
//!     kind: SampledGridKind::Regular3D,
//!     bounds_min: vec![0.0, 0.0, 0.0],
//!     bounds_max: vec![0.0, 0.0, 0.0],
//!     spacing: vec![1.0, 1.0, 1.0],
//!     axis_grids: vec![vec![0.0], vec![0.0], vec![0.0]],
//!     interpolation: InterpolationKind::Linear,
//!     data: vec![1.0],
//!     oob_emitted: AtomicBool::new(false),
//! };
//! let mask = MedialMask { spacing: [1.0, 1.0, 1.0], origin: [0.0, 0.0, 0.0], voxels: vec![] };
//! let mesh: MidSurfaceMesh =
//!     extract_mid_surface(&sdf, &mask, &MidSurfaceOptions::default()).unwrap();
//! assert!(mesh.vertices.is_empty() && mesh.triangles.is_empty() && mesh.thickness.is_empty());
//! let _: MidSurfaceError =
//!     MidSurfaceError::GridValidation(GridValidationError::EmptyAxisGrid { axis: 0 });
//! let _: MidSurfaceError = MidSurfaceError::MaskVoxelOutOfBounds { voxel: [0, 0, 0], grid_extent: [1, 1, 1] };
//! ```
//!
//! # Medial-mask extraction smoke test
//!
//! ```
//! use reify_shell_extract::{
//!     GridValidationError, MedialError, MedialMask, MedialOptions, compute_medial_mask,
//! };
//! use reify_ir::value::{InterpolationKind, SampledField, SampledGridKind};
//! use std::sync::atomic::AtomicBool;
//!
//! // Trivial 1×1×1 grid with a single voxel at SDF = +1.0. The mask comes
//! // back empty because a 1×1×1 grid has identically-zero central-difference
//! // gradient (every axis collapses to a single sample), so the lone voxel
//! // is rejected by the GRADIENT_EPSILON degenerate-gradient filter — NOT
//! // by the narrow-band threshold (|φ|=1.0 is well inside the default
//! // 3-voxel band at unit spacing). The ridge-axis fallback declines it
//! // too: φ = +1.0 is exterior, and no axis has an interior neighbour
//! // pair. This still smoke-tests the public surface end-to-end without
//! // invoking the algorithm body.
//! let sdf = SampledField {
//!     name: "smoke".to_string(),
//!     kind: SampledGridKind::Regular3D,
//!     bounds_min: vec![0.0, 0.0, 0.0],
//!     bounds_max: vec![0.0, 0.0, 0.0],
//!     spacing: vec![1.0, 1.0, 1.0],
//!     axis_grids: vec![vec![0.0], vec![0.0], vec![0.0]],
//!     interpolation: InterpolationKind::Linear,
//!     data: vec![1.0],
//!     oob_emitted: AtomicBool::new(false),
//! };
//! let mask: MedialMask = compute_medial_mask(&sdf, &MedialOptions::default()).unwrap();
//! assert!(mask.voxels.is_empty());
//! let _: MedialError =
//!     MedialError::GridValidation(GridValidationError::EmptyAxisGrid { axis: 0 });
//! ```

pub(crate) mod grid;
pub(crate) mod grid_validation;
pub mod medial;
pub mod mesher;
pub mod mid_surface;
pub mod mid_surface_naming;
pub mod partition;
pub mod pruning;
pub mod result;
pub mod segmentation;
pub(crate) mod walk_direction;

pub use grid_validation::GridValidationError;
pub use medial::{
    MedialError, MedialMask, MedialOptions, MinFeatureSize, MinWallThickness,
    compute_medial_mask, min_feature_size_measure, min_wall_thickness,
};
pub use mesher::{MesherError, MesherOptions, MesherResult, QualityMetrics, mesh_mid_surface};
pub use mid_surface::{MidSurfaceError, MidSurfaceMesh, MidSurfaceOptions, extract_mid_surface};
pub use mid_surface_naming::{
    MidSurfaceAttributes, MidSurfaceEdgeRecord, populate_mid_surface_attributes,
};
pub use partition::{
    BodyPartition, PartitionError, PartitionOptions, RegionMeshKind, ShellTetInterface,
    partition_body,
};
pub use pruning::{PruneError, PruneMetrics, PruneOptions, PruneResult, prune_branches};
pub use result::{ShellExtractionResult, ShellExtractionResultError};
pub use segmentation::{
    RegionClassification, RegionInfo, SegmentationError, SegmentationOptions, SegmentationResult,
    SingleBodyMask, segment_regions,
};
