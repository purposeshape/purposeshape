//! Which capabilities a kernel serves at runtime, checked against the
//! capability sub-traits its own source implements.

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    use reify_ir::{
        BRepProbe, ExportError, ExportFormat, GeometryError, GeometryHandle, GeometryHandleId,
        GeometryKernel, GeometryOp, GeometryQuery, KernelCapability, Mesh, QueryError, TessError,
        Value,
    };
    use strum::IntoEnumIterator;

    const IMPLS: &str = r#"
        impl TopologyExtraction for K {}
        impl reify_ir::geometry::MeshIngest for K {}
        impl BatchQuery for Other {}
        impl std::fmt::Display for K {}
        impl K {
            fn extract_edges(&mut self) {}
        }
        mod inner {
            impl super::Voxelization for K {}
            impl ShapeRelease for Other {}
        }
    "#;

    #[test]
    fn implemented_capabilities_match_impls_by_trait_and_type_name() {
        assert_eq!(
            implemented_capabilities(IMPLS, "K"),
            BTreeSet::from([
                KernelCapability::TopologyExtraction,
                KernelCapability::MeshIngest,
                KernelCapability::Voxelization,
            ]),
        );
        assert_eq!(
            implemented_capabilities(IMPLS, "Other"),
            BTreeSet::from([KernelCapability::BatchQuery, KernelCapability::ShapeRelease]),
        );
        assert!(implemented_capabilities(IMPLS, "Absent").is_empty());
    }

    #[test]
    fn a_sub_trait_impl_whose_flat_twin_is_left_to_the_default_is_reported() {
        let source = r#"
            impl GeometryKernel for K {
                fn execute(&mut self, op: &GeometryOp) -> R { x }
                fn extract_edges(&mut self, h: GeometryHandleId) -> R { x }
                fn extract_faces(&mut self, h: GeometryHandleId) -> R { x }
                fn topology_extraction(&mut self) -> Option<&mut dyn TopologyExtraction> {
                    Some(self)
                }
            }
            impl TopologyExtraction for K {}
        "#;
        assert_eq!(
            flat_override_findings(source, "K"),
            vec![FlatOverrideFinding::TwinNotOverridden {
                capability: KernelCapability::TopologyExtraction,
                method: "extract_vertices".to_string(),
            }],
        );
    }

    #[test]
    fn a_flat_override_without_its_sub_trait_impl_is_reported() {
        let source = r#"
            impl reify_ir::GeometryKernel for K {
                fn ingest_mesh(&mut self, mesh: &Mesh) -> R { x }
            }
        "#;
        assert_eq!(
            flat_override_findings(source, "K"),
            vec![FlatOverrideFinding::OverrideWithoutSubTrait {
                capability: KernelCapability::MeshIngest,
                method: "ingest_mesh".to_string(),
            }],
        );
    }

    #[test]
    fn agreeing_overrides_and_impls_yield_no_finding() {
        let source = r#"
            impl GeometryKernel for K {
                fn extract_edges(&mut self, h: GeometryHandleId) -> R { x }
                fn extract_faces(&mut self, h: GeometryHandleId) -> R { x }
                fn extract_vertices(&mut self, h: GeometryHandleId) -> R { x }
                fn attribute_hook(&self) -> Option<&dyn KernelAttributeHook> { Some(self) }
            }
            impl TopologyExtraction for K {}
            impl KernelAttributeHook for K {}
            impl GeometryKernel for Other {
                fn ingest_mesh(&mut self, mesh: &Mesh) -> R { x }
            }
        "#;
        assert_eq!(flat_override_findings(source, "K"), vec![]);
        assert!(flat_override_findings("", "K").is_empty());
    }

    #[test]
    fn the_attribute_hook_has_no_flat_twins() {
        assert!(flat_twins(KernelCapability::KernelAttributeHook).is_empty());
    }

    #[test]
    fn every_capability_names_a_sub_trait_whose_methods_are_flat_kernel_methods() {
        let kernel_methods = geometry_kernel_method_names();
        for required in ["execute", "query", "export", "tessellate"] {
            assert!(kernel_methods.contains(required), "{kernel_methods:?} lack `{required}`");
        }
        for capability in KernelCapability::iter() {
            let methods = sub_trait_method_names(capability);
            if capability == KernelCapability::KernelAttributeHook {
                continue;
            }
            assert!(!methods.is_empty(), "{capability:?}'s sub-trait declares no method");
            assert!(
                methods.is_subset(&kernel_methods),
                "{capability:?}'s methods {methods:?} are not all GeometryKernel methods",
            );
            assert_eq!(flat_twins(capability), methods);
        }
    }

    struct ProbeOnlyKernel;

    impl GeometryKernel for ProbeOnlyKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            Err(GeometryError::OperationFailed("not used by this test".into()))
        }
        fn query(&self, _q: &GeometryQuery) -> Result<Value, QueryError> {
            Err(QueryError::QueryFailed("not used by this test".into()))
        }
        fn export(
            &self,
            _h: GeometryHandleId,
            _f: ExportFormat,
            _w: &mut dyn std::io::Write,
        ) -> Result<(), ExportError> {
            Err(ExportError::FormatError("not used by this test".into()))
        }
        fn tessellate(&self, _h: GeometryHandleId, _t: f64) -> Result<Mesh, TessError> {
            Err(TessError::TessellationFailed("not used by this test".into()))
        }
        fn brep_probe(&self) -> Option<&dyn BRepProbe> {
            Some(self)
        }
    }

    impl BRepProbe for ProbeOnlyKernel {
        fn vertex_point(&self, _handle: GeometryHandleId) -> Result<[f64; 3], QueryError> {
            Ok([0.0; 3])
        }
        fn measure_mesh_deviation(&self, _handle: GeometryHandleId, _mesh: &Mesh) -> Option<f64> {
            Some(0.0)
        }
        fn closest_point_on_shape(
            &self,
            _handle: GeometryHandleId,
            point: [f64; 3],
        ) -> Result<[f64; 3], QueryError> {
            Ok(point)
        }
    }

    #[test]
    fn served_capabilities_lists_the_accessors_returning_some() {
        assert_eq!(
            served_capabilities(&mut ProbeOnlyKernel),
            BTreeSet::from([KernelCapability::BRepProbe]),
        );
    }
}
