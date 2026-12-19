#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use reify_ir::{
        BoundaryTopology, ElementOrderTag, IdentityBuildError, Mesh, MeshStage, TessellatedBody,
    };

    use super::*;

    /// Asserts that `shown` names every value, each as it formats on its own.
    fn assert_names(shown: &dyn std::fmt::Display, values: &[&dyn std::fmt::Display]) {
        let text = shown.to_string();
        for value in values {
            let value = value.to_string();
            assert!(text.contains(&value), "{text:?} does not name {value}");
        }
    }

    #[test]
    fn each_mesh_error_names_its_values() {
        assert_names(
            &MeshError::BudgetExceeded {
                estimated: 123_457,
                budget: 98_765,
            },
            &[&123_457, &98_765],
        );
        assert_names(&MeshError::InvalidSize { h: -0.375 }, &[&-0.375]);
        assert_names(
            &MeshError::Geometry {
                stage: MeshStage::Classify,
                message: "PLC error: segments intersect".to_string(),
            },
            &[&MeshStage::Classify, &"PLC error: segments intersect"],
        );
        assert_names(
            &MeshError::TopologyInvalid(IdentityBuildError::CurveJoinsNoEdge {
                faces: vec![41, 43],
            }),
            &[&41, &43],
        );
        assert_names(
            &MeshError::EmptyResult {
                stage: MeshStage::Volume,
            },
            &[&MeshStage::Volume],
        );
    }

    #[test]
    fn a_mesh_error_is_a_std_error() {
        let error: Box<dyn std::error::Error> = Box::new(MeshError::InvalidSize { h: 0.0 });
        assert!(!error.to_string().is_empty());
    }

    fn empty_body() -> TessellatedBody {
        TessellatedBody {
            mesh: Mesh {
                vertices: vec![],
                indices: vec![],
                normals: None,
            },
            topology: BoundaryTopology {
                face_of_triangle: vec![],
                edges: vec![],
                vertices: vec![],
                solids: vec![],
            },
        }
    }

    #[test]
    fn a_request_carries_what_it_was_given() {
        let body = Arc::new(empty_body());
        let user = MeshRequest {
            body: Arc::clone(&body),
            size: SizePolicy::User { h: 0.125 },
            order: ElementOrderTag::P2,
            budget: 4_000_000,
        };
        assert!(Arc::ptr_eq(&user.body, &body));
        assert_eq!(user.size, SizePolicy::User { h: 0.125 });
        assert_eq!(user.order, ElementOrderTag::P2);
        assert_eq!(user.budget, 4_000_000);

        let default = MeshRequest {
            body: Arc::clone(&body),
            size: SizePolicy::Default,
            order: ElementOrderTag::P1,
            budget: 17,
        };
        assert_eq!(default.size, SizePolicy::Default);
        assert_eq!(default.order, ElementOrderTag::P1);
        assert_eq!(default.budget, 17);
        assert_eq!(Arc::strong_count(&body), 3);
    }

    #[test]
    fn the_pipeline_version_starts_at_one() {
        assert_eq!(MESH_PIPELINE_VERSION, 1);
    }
}
