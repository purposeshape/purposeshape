//! The contract-owned FEA structured-detail payload carried by
//! `StructuredComputeDetail::Fea`.
//!
//! A producer converts its solver's own failure detail into these types, so a
//! consumer (the persistent cache, a front end) reads FEA overlays without
//! naming any solver type. Serde-free: each consumer owns its wire form.

/// Geometry a front end needs to render an FEA overlay: a failure's, or
/// where a coordinate target resolved.
///
/// `PartialEq` only, not `Eq`: `PointTargetResolved` carries an `f64`
/// centroid.
#[derive(Debug, Clone, PartialEq)]
pub enum FeaDetail {
    /// The body is under-constrained: lists its unconstrained rigid-body modes.
    Unconstrained {
        rigid_body_modes: Vec<RigidBodyMode>,
    },
    /// One or more mesh elements are degenerate or otherwise problematic.
    ProblemElements { ids: Vec<ElementId> },
    /// A selector string matched no geometry.
    UnresolvedSelector { selector_path: String },
    /// An Info-level payload, not a failure: one coordinate target resolved
    /// on the solved mesh (coordinate-target-fea ζ #8252).
    PointTargetResolved {
        /// Which stdlib kind the target is.
        kind: PointTargetKind,
        /// The target's 0-based position in its solve's support (or load)
        /// list: the `PointSupport #<i>` a diagnostic names.
        index: u32,
        /// How many mesh nodes the target's patch resolved to: 1 for a
        /// radius-0 target.
        node_count: u32,
        /// The arithmetic mean of the patch nodes' coordinates, in SI metres.
        centroid: [f64; 3],
    },
}

/// The stdlib kind of a coordinate target named by
/// [`FeaDetail::PointTargetResolved`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointTargetKind {
    /// `PointSupport`.
    Support,
    /// `PointForce`.
    Force,
    /// `PointMass`.
    Mass,
}

impl PointTargetKind {
    /// The stdlib structure name of this kind, as a `.ri` source spells it:
    /// the one home of those names for every consumer of the payload.
    pub const fn stdlib_name(self) -> &'static str {
        match self {
            PointTargetKind::Support => "PointSupport",
            PointTargetKind::Force => "PointForce",
            PointTargetKind::Mass => "PointMass",
        }
    }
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
