//! The contract-owned FEA structured-detail payload carried by
//! `StructuredComputeDetail::Fea`.
//!
//! A producer converts its solver's own failure detail into these types, so a
//! consumer (the persistent cache, a front end) reads FEA overlays without
//! naming any solver type. Serde-free: each consumer owns its wire form.

/// Geometry a front end needs to render an FEA failure overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeaDetail {
    /// The body is under-constrained: lists its unconstrained rigid-body modes.
    Unconstrained {
        rigid_body_modes: Vec<RigidBodyMode>,
    },
    /// One or more mesh elements are degenerate or otherwise problematic.
    ProblemElements { ids: Vec<ElementId> },
    /// A selector string matched no geometry.
    UnresolvedSelector { selector_path: String },
}

/// One rigid-body degree of freedom of a 3D elastic body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RigidBodyMode {
    TranslationX,
    TranslationY,
    TranslationZ,
    RotationX,
    RotationY,
    RotationZ,
}

impl RigidBodyMode {
    /// The rigid-body null space of a connected 3D body, in canonical order:
    /// three translations, then three rotations, each X, Y, Z.
    pub const ALL: [RigidBodyMode; 6] = [
        RigidBodyMode::TranslationX,
        RigidBodyMode::TranslationY,
        RigidBodyMode::TranslationZ,
        RigidBodyMode::RotationX,
        RigidBodyMode::RotationY,
        RigidBodyMode::RotationZ,
    ];
}

/// A mesh element's index in its mesh's element list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElementId(pub u32);
