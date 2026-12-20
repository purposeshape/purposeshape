//! The gmsh meshing worker (docs/prds/fea-on-the-core.md 5.2).

fn main() {
    eprintln!("reify-mesh-worker: the serve loop is not built yet");
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use reify_ir::{IdentityBuildError, MeshStage};
    use reify_kernel_gmsh::{GmshMeshError, SizeSpec};
    use reify_meshing::protocol::GMSH_UNAVAILABLE_EXIT_CODE;
    use reify_meshing::{MeshError, SizePolicy};

    use super::*;

    #[test]
    fn every_kernel_refusal_converts_variant_for_variant() {
        let cases = [
            (
                GmshMeshError::Geometry {
                    stage: MeshStage::Classify,
                    message: "segments intersect".to_string(),
                },
                MeshError::Geometry {
                    stage: MeshStage::Classify,
                    message: "segments intersect".to_string(),
                },
            ),
            (
                GmshMeshError::TopologyInvalid(IdentityBuildError::CurveJoinsNoEdge {
                    faces: vec![3, 5],
                }),
                MeshError::TopologyInvalid(IdentityBuildError::CurveJoinsNoEdge {
                    faces: vec![3, 5],
                }),
            ),
            (
                GmshMeshError::EmptyResult {
                    stage: MeshStage::Volume,
                },
                MeshError::EmptyResult {
                    stage: MeshStage::Volume,
                },
            ),
            (
                GmshMeshError::BudgetExceeded {
                    estimated: 70_001,
                    budget: 7,
                },
                MeshError::BudgetExceeded {
                    estimated: 70_001,
                    budget: 7,
                },
            ),
            (
                GmshMeshError::InvalidSize { h: -0.5 },
                MeshError::InvalidSize { h: -0.5 },
            ),
        ];
        for (kernel, answered) in cases {
            assert_eq!(answer_for(kernel), Ok(answered));
        }
        assert_eq!(
            answer_for(GmshMeshError::LibraryUnavailable {
                reason: "finalized".to_string(),
            }),
            Err(Exit {
                code: GMSH_UNAVAILABLE_EXIT_CODE,
                reason: "gmsh is unavailable in this process: finalized".to_string(),
            })
        );
    }

    #[test]
    fn the_size_policy_maps_to_the_kernel_size_spec() {
        assert_eq!(
            size_spec(SizePolicy::User { h: 0.125 }),
            SizeSpec::Uniform { h: 0.125 }
        );
        assert_eq!(size_spec(SizePolicy::Default), SizeSpec::FromFeatures);
    }
}
