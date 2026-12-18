//! Which capabilities a kernel serves at runtime, checked against the
//! capability sub-traits its own source implements.
//!
//! A capability's *flat twins* are the `GeometryKernel` methods its sub-trait
//! mirrors. A kernel source agrees with itself when, for every capability, it
//! either implements the sub-trait and overrides each flat twin with a single
//! `<Self as Sub>::method(..)` forward to the same-named sub-trait method, or
//! does neither. The forward is what keeps one home per body, so the flat path
//! and the accessor path cannot answer differently.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use reify_ir::{GeometryKernel, KernelCapability, has_capability};
use strum::IntoEnumIterator;

const GEOMETRY_KERNEL_PATH: &str = "crates/reify-ir/src/geometry/kernel.rs";
const GEOMETRY_KERNEL_SOURCE: &str = include_str!("../../reify-ir/src/geometry/kernel.rs");
const GEOMETRY_KERNEL_TRAIT: &str = "GeometryKernel";

/// The method names `GeometryKernel` and each capability sub-trait declare.
struct Seam {
    kernel_methods: BTreeSet<String>,
    sub_trait_methods: BTreeMap<KernelCapability, BTreeSet<String>>,
}

fn seam() -> &'static Seam {
    static SEAM: OnceLock<Seam> = OnceLock::new();
    SEAM.get_or_init(|| {
        let file = syn::parse_file(GEOMETRY_KERNEL_SOURCE)
            .unwrap_or_else(|e| panic!("{GEOMETRY_KERNEL_PATH} must parse as Rust: {e}"));
        let traits: BTreeMap<String, BTreeSet<String>> = file
            .items
            .iter()
            .filter_map(|item| match item {
                syn::Item::Trait(t) => Some((t.ident.to_string(), declared_method_names(t))),
                _ => None,
            })
            .collect();
        let kernel_methods = traits
            .get(GEOMETRY_KERNEL_TRAIT)
            .cloned()
            .unwrap_or_else(|| {
                panic!(
                    "trait GeometryKernel is no longer defined in {GEOMETRY_KERNEL_PATH}; \
                 point GEOMETRY_KERNEL_SOURCE at the file that now defines it"
                )
            });
        let sub_trait_methods = KernelCapability::iter()
            .map(|capability| {
                let name: &'static str = capability.into();
                let methods = traits.get(name).cloned().unwrap_or_else(|| {
                    panic!(
                        "KernelCapability::{name} names no trait defined in \
                         {GEOMETRY_KERNEL_PATH}; each variant must be named exactly after \
                         its sub-trait"
                    )
                });
                (capability, methods)
            })
            .collect();
        Seam {
            kernel_methods,
            sub_trait_methods,
        }
    })
}

fn declared_method_names(t: &syn::ItemTrait) -> BTreeSet<String> {
    t.items
        .iter()
        .filter_map(|item| match item {
            syn::TraitItem::Fn(f) => Some(f.sig.ident.to_string()),
            _ => None,
        })
        .collect()
}

/// Every method `GeometryKernel` declares, required and defaulted.
pub fn geometry_kernel_method_names() -> BTreeSet<String> {
    seam().kernel_methods.clone()
}

/// The `GeometryKernel` methods that `capability`'s sub-trait mirrors.
fn flat_twins(capability: KernelCapability) -> BTreeSet<String> {
    let seam = seam();
    seam.sub_trait_methods[&capability]
        .intersection(&seam.kernel_methods)
        .cloned()
        .collect()
}

/// The capabilities whose accessor on `kernel` returns `Some`.
pub fn served_capabilities(kernel: &mut dyn GeometryKernel) -> BTreeSet<KernelCapability> {
    KernelCapability::iter()
        .filter(|&capability| has_capability(kernel, capability))
        .collect()
}

/// One trait impl for the kernel type: the trait's last path segment and,
/// for each method the impl defines, the call its whole body forwards to.
struct TraitImpl {
    trait_name: String,
    methods: BTreeMap<String, Option<UfcsForward>>,
}

/// A fn body that is exactly one `<Self as Trait>::method(..)` call, named by
/// the trait's last path segment and the method.
#[derive(PartialEq, Eq)]
struct UfcsForward {
    trait_name: String,
    method: String,
}

fn ufcs_forward(body: &syn::Block) -> Option<UfcsForward> {
    let [syn::Stmt::Expr(syn::Expr::Call(call), None)] = body.stmts.as_slice() else {
        return None;
    };
    let syn::Expr::Path(callee) = call.func.as_ref() else {
        return None;
    };
    let qself = callee.qself.as_ref()?;
    if last_type_segment(&qself.ty).as_deref() != Some("Self") {
        return None;
    }
    let segments = &callee.path.segments;
    if qself.position == 0 || segments.len() != qself.position + 1 {
        return None;
    }
    Some(UfcsForward {
        trait_name: segments[qself.position - 1].ident.to_string(),
        method: segments[qself.position].ident.to_string(),
    })
}

fn trait_impls_for(kernel_source: &str, kernel_type: &str) -> Vec<TraitImpl> {
    let file = syn::parse_file(kernel_source)
        .unwrap_or_else(|e| panic!("the {kernel_type} source must parse as Rust: {e}"));
    let mut found = Vec::new();
    collect_trait_impls(&file.items, kernel_type, &mut found);
    found
}

fn collect_trait_impls(items: &[syn::Item], kernel_type: &str, found: &mut Vec<TraitImpl>) {
    for item in items {
        match item {
            syn::Item::Impl(imp) => {
                let Some((_, trait_path, _)) = &imp.trait_ else {
                    continue;
                };
                if last_type_segment(&imp.self_ty).as_deref() != Some(kernel_type) {
                    continue;
                }
                let Some(trait_segment) = trait_path.segments.last() else {
                    continue;
                };
                found.push(TraitImpl {
                    trait_name: trait_segment.ident.to_string(),
                    methods: imp
                        .items
                        .iter()
                        .filter_map(|item| match item {
                            syn::ImplItem::Fn(f) => {
                                Some((f.sig.ident.to_string(), ufcs_forward(&f.block)))
                            }
                            _ => None,
                        })
                        .collect(),
                });
            }
            syn::Item::Mod(m) => {
                if let Some((_, inner)) = &m.content {
                    collect_trait_impls(inner, kernel_type, found);
                }
            }
            _ => {}
        }
    }
}

fn last_type_segment(ty: &syn::Type) -> Option<String> {
    match ty {
        syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

fn capability_named(trait_name: &str) -> Option<KernelCapability> {
    KernelCapability::iter().find(|&capability| <&'static str>::from(capability) == trait_name)
}

fn implemented_in(impls: &[TraitImpl]) -> BTreeSet<KernelCapability> {
    impls
        .iter()
        .filter_map(|imp| capability_named(&imp.trait_name))
        .collect()
}

/// The capabilities whose sub-trait `kernel_source` implements for the type
/// named `kernel_type`, at top level or inside an inline `mod`. Traits and
/// types match by their last path segment.
pub fn implemented_capabilities(
    kernel_source: &str,
    kernel_type: &str,
) -> BTreeSet<KernelCapability> {
    implemented_in(&trait_impls_for(kernel_source, kernel_type))
}

/// A flat twin out of step with its capability's sub-trait impl.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum FlatOverrideFinding {
    /// The sub-trait is implemented, but `impl GeometryKernel` leaves this
    /// flat twin to the trait default.
    TwinNotOverridden {
        capability: KernelCapability,
        method: String,
    },
    /// `impl GeometryKernel` overrides this flat twin, but the sub-trait is
    /// not implemented.
    OverrideWithoutSubTrait {
        capability: KernelCapability,
        method: String,
    },
    /// The sub-trait is implemented and this flat twin is overridden, but its
    /// body is not a single `<Self as Sub>::method(..)` call to the same
    /// method on the capability's sub-trait, so the flat path and the
    /// accessor path can answer differently.
    TwinNotForwarded {
        capability: KernelCapability,
        method: String,
    },
}

fn flat_override_findings_in(impls: &[TraitImpl]) -> Vec<FlatOverrideFinding> {
    let implemented = implemented_in(impls);
    let overridden: BTreeMap<&String, &Option<UfcsForward>> = impls
        .iter()
        .filter(|imp| imp.trait_name == GEOMETRY_KERNEL_TRAIT)
        .flat_map(|imp| &imp.methods)
        .collect();
    let mut findings = Vec::new();
    for capability in KernelCapability::iter() {
        let is_implemented = implemented.contains(&capability);
        for method in flat_twins(capability) {
            match (is_implemented, overridden.get(&method)) {
                (true, None) => {
                    findings.push(FlatOverrideFinding::TwinNotOverridden { capability, method })
                }
                (false, Some(_)) => findings
                    .push(FlatOverrideFinding::OverrideWithoutSubTrait { capability, method }),
                (true, Some(forward)) => {
                    let expected = UfcsForward {
                        trait_name: <&'static str>::from(capability).to_string(),
                        method: method.clone(),
                    };
                    if forward.as_ref() != Some(&expected) {
                        findings.push(FlatOverrideFinding::TwinNotForwarded { capability, method });
                    }
                }
                (false, None) => {}
            }
        }
    }
    findings
}

/// Every capability whose flat twins in `kernel_source`'s
/// `impl GeometryKernel for <kernel_type>` are out of step with its sub-trait
/// impl, by capability and method.
pub fn flat_override_findings(kernel_source: &str, kernel_type: &str) -> Vec<FlatOverrideFinding> {
    flat_override_findings_in(&trait_impls_for(kernel_source, kernel_type))
}

/// Asserts that `kernel` serves exactly the capabilities whose sub-traits
/// `kernel_source` implements for `kernel_type`, and that every capability's
/// flat twins are overridden all-or-nothing in step with its impl, each
/// override forwarding to its sub-trait method.
pub fn assert_served_capabilities_match_source(
    kernel: &mut dyn GeometryKernel,
    kernel_source: &str,
    kernel_type: &str,
) {
    let impls = trait_impls_for(kernel_source, kernel_type);
    assert!(
        impls
            .iter()
            .any(|imp| imp.trait_name == GEOMETRY_KERNEL_TRAIT),
        "the given source has no `impl GeometryKernel for {kernel_type}`",
    );
    let served = served_capabilities(kernel);
    let implemented = implemented_in(&impls);
    let findings = flat_override_findings_in(&impls);
    assert!(
        served == implemented && findings.is_empty(),
        "{kernel_type} must serve exactly the capabilities whose sub-traits it implements, \
         and override each implemented capability's flat twins all-or-nothing, each by a \
         `<Self as Sub>::method(..)` forward\n\
         served (accessor returns Some): {served:?}\n\
         implemented (sub-trait impls in source): {implemented:?}\n\
         flat-override findings: {findings:#?}",
    );
}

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
                fn closest_point_on_shape(&self, h: GeometryHandleId, p: [f64; 3]) -> R {
                    <Self as BRepProbe>::closest_point_on_shape(self, h, p)
                }
                fn measure_mesh_deviation(&self, h: GeometryHandleId, mesh: &Mesh) -> R {
                    <Self as BRepProbe>::measure_mesh_deviation(self, h, mesh)
                }
                fn brep_probe(&self) -> Option<&dyn BRepProbe> {
                    Some(self)
                }
            }
            impl BRepProbe for K {}
        "#;
        assert_eq!(
            flat_override_findings(source, "K"),
            vec![FlatOverrideFinding::TwinNotOverridden {
                capability: KernelCapability::BRepProbe,
                method: "vertex_point".to_string(),
            }],
        );
    }

    #[test]
    fn a_flat_override_without_its_sub_trait_impl_is_reported() {
        let source = r#"
            impl reify_ir::GeometryKernel for K {
                fn query_many(&self, q: &[GeometryQuery]) -> R { x }
            }
        "#;
        assert_eq!(
            flat_override_findings(source, "K"),
            vec![FlatOverrideFinding::OverrideWithoutSubTrait {
                capability: KernelCapability::BatchQuery,
                method: "query_many".to_string(),
            }],
        );
    }

    #[test]
    fn agreeing_overrides_and_impls_yield_no_finding() {
        let source = r#"
            impl GeometryKernel for K {
                fn closest_point_on_shape(&self, h: GeometryHandleId, p: [f64; 3]) -> R {
                    <Self as BRepProbe>::closest_point_on_shape(self, h, p)
                }
                fn measure_mesh_deviation(&self, h: GeometryHandleId, mesh: &Mesh) -> R {
                    <Self as reify_ir::BRepProbe>::measure_mesh_deviation(self, h, mesh)
                }
                fn vertex_point(&self, h: GeometryHandleId) -> R {
                    <Self as BRepProbe>::vertex_point(self, h)
                }
                fn attribute_hook(&self) -> Option<&dyn KernelAttributeHook> { Some(self) }
            }
            impl BRepProbe for K {}
            impl KernelAttributeHook for K {}
            impl GeometryKernel for Other {
                fn ingest_mesh(&mut self, mesh: &Mesh) -> R { x }
            }
        "#;
        assert_eq!(flat_override_findings(source, "K"), vec![]);
        assert!(flat_override_findings("", "K").is_empty());
    }

    #[test]
    fn a_flat_twin_that_does_not_forward_to_its_sub_trait_method_is_reported() {
        let source = r#"
            impl GeometryKernel for K {
                fn closest_point_on_shape(&self, h: GeometryHandleId, p: [f64; 3]) -> R {
                    own_body(h, p)
                }
                fn measure_mesh_deviation(&self, h: GeometryHandleId, mesh: &Mesh) -> R {
                    <Self as BRepProbe>::closest_point_on_shape(self, h, mesh)
                }
                fn vertex_point(&self, h: GeometryHandleId) -> R {
                    <Self as MultiBody>::vertex_point(self, h)
                }
                fn query_many(&self, q: &[GeometryQuery]) -> R {
                    let r = <Self as BatchQuery>::query_many(self, q);
                    r
                }
            }
            impl BRepProbe for K {}
            impl BatchQuery for K {}
        "#;
        let not_forwarded = |capability, method: &str| FlatOverrideFinding::TwinNotForwarded {
            capability,
            method: method.to_string(),
        };
        assert_eq!(
            flat_override_findings(source, "K"),
            vec![
                not_forwarded(KernelCapability::BRepProbe, "closest_point_on_shape"),
                not_forwarded(KernelCapability::BRepProbe, "measure_mesh_deviation"),
                not_forwarded(KernelCapability::BRepProbe, "vertex_point"),
                not_forwarded(KernelCapability::BatchQuery, "query_many"),
            ],
        );
    }

    #[test]
    fn the_attribute_hook_has_no_flat_twins() {
        assert!(flat_twins(KernelCapability::KernelAttributeHook).is_empty());
    }

    /// A capability moves off the flat trait whole: its sub-trait's methods
    /// are either all still `GeometryKernel` methods (not yet moved) or none
    /// of them are (moved), never a part.
    #[test]
    fn every_capability_sub_trait_is_entirely_flat_or_entirely_moved() {
        let kernel_methods = geometry_kernel_method_names();
        for required in ["execute", "query", "export", "tessellate"] {
            assert!(
                kernel_methods.contains(required),
                "{kernel_methods:?} lack `{required}`"
            );
        }
        for capability in KernelCapability::iter() {
            let methods = &seam().sub_trait_methods[&capability];
            if capability == KernelCapability::KernelAttributeHook {
                continue;
            }
            assert!(
                !methods.is_empty(),
                "{capability:?}'s sub-trait declares no method"
            );
            assert!(
                methods.is_subset(&kernel_methods) || methods.is_disjoint(&kernel_methods),
                "{capability:?}'s methods {methods:?} must be all GeometryKernel methods or none \
                 of them; flat now: {:?}",
                methods.intersection(&kernel_methods).collect::<Vec<_>>(),
            );
        }
    }

    struct ProbeOnlyKernel;

    impl GeometryKernel for ProbeOnlyKernel {
        fn execute(&mut self, _op: &GeometryOp) -> Result<GeometryHandle, GeometryError> {
            Err(GeometryError::OperationFailed(
                "not used by this test".into(),
            ))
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
            Err(TessError::TessellationFailed(
                "not used by this test".into(),
            ))
        }
        fn brep_probe(&self) -> Option<&dyn BRepProbe> {
            Some(self)
        }

        fn reset(&mut self) {}
        reify_ir::no_kernel_capabilities!(
            topology_extraction,
            multi_body,
            op_history,
            mesh_ingest,
            voxelization,
            shape_release,
            voxel_surfacing,
            volume_meshing,
            batch_query,
            optioned_export,
            topology_tessellation,
            attribute_hook,
        );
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

    #[test]
    #[should_panic(expected = "no `impl GeometryKernel for ProbeOnlyKernel`")]
    fn a_source_without_the_kernel_impl_is_refused_rather_than_vacuously_agreeing() {
        assert_served_capabilities_match_source(
            &mut ProbeOnlyKernel,
            "impl GeometryKernel for Elsewhere {}",
            "ProbeOnlyKernel",
        );
    }
}
