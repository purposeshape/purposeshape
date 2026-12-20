//! The step of the gmsh meshing sequence that refused a request.

use std::fmt;

/// The step of the meshing sequence (`docs/prds/v0_6/meshing-service.md` §5
/// C4) at which a mesher failed or produced nothing. Shared by the gmsh
/// kernel's error and `reify-meshing`'s `MeshError`, which may not see each
/// other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MeshStage {
    /// Building the discrete model from the input body.
    Model,
    /// Splitting the discrete surfaces into parametrisable regions.
    Classify,
    /// Creating geometry over the classified model, volumes included.
    Geometry,
    /// Generating the surface mesh.
    Surface,
    /// Generating the volume mesh.
    Volume,
    /// Reading the generated mesh back.
    ReadBack,
}

impl fmt::Display for MeshStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Model => "discrete model",
            Self::Classify => "classify",
            Self::Geometry => "create geometry",
            Self::Surface => "surface generation",
            Self::Volume => "volume generation",
            Self::ReadBack => "read back",
        })
    }
}
