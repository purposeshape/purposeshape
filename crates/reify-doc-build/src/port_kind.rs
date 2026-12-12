//! Resolves a port's domain kind from the std.ports domain trait its type
//! refines.

use std::collections::HashMap;

use reify_compiler::stdlib_loader::load_stdlib;
use reify_compiler::{CompiledTrait, satisfies_trait_bound};
use reify_ir::TypeParam;

/// The std.ports domain base traits, each with the word its ports' kind shows.
const PORT_DOMAINS: [(&str, &str); 4] = [
    ("ElectricalPort", "electrical"),
    ("FluidPort", "fluid"),
    ("MechanicalPort", "mechanical"),
    ("ThermalPort", "thermal"),
];

/// The traits a port's type can name: every stdlib module's, then the
/// documented module's own, which shadow a stdlib trait of the same name.
pub(crate) struct PortKinds<'a> {
    registry: HashMap<String, &'a CompiledTrait>,
}

impl<'a> PortKinds<'a> {
    pub(crate) fn new(local: &'a [CompiledTrait]) -> Self {
        let mut registry: HashMap<String, &'a CompiledTrait> = HashMap::new();
        for t in load_stdlib().iter().flat_map(|m| &m.trait_defs) {
            registry.insert(t.name.clone(), t);
        }
        for t in local {
            registry.insert(t.name.clone(), t);
        }
        Self { registry }
    }

    /// The domains a port typed `type_name` reaches, joined by `", "` in
    /// [`PORT_DOMAINS`] order; `None` when it reaches none, including when
    /// `type_name` is not in the registry.  When `type_name` names one of
    /// `type_params`, that parameter's bounds are what it reaches through.
    pub(crate) fn kind_of(&self, type_name: &str, type_params: &[TypeParam]) -> Option<String> {
        let traits: Vec<String> = match type_params.iter().find(|p| p.name == type_name) {
            Some(param) => param
                .bounds
                .iter()
                .map(|b| b.trait_ref.name.clone())
                .collect(),
            None => vec![type_name.to_string()],
        };
        let domains: Vec<&str> = PORT_DOMAINS
            .iter()
            .filter(|(domain_trait, _)| {
                satisfies_trait_bound(&traits, domain_trait, &self.registry)
            })
            .map(|(_, word)| *word)
            .collect();
        (!domains.is_empty()).then(|| domains.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reify_ir::{TraitBound, TraitRef, TypeParam};
    use reify_test_support::CompiledTraitBuilder;

    fn std_kind(type_name: &str) -> Option<String> {
        PortKinds::new(&[]).kind_of(type_name, &[])
    }

    #[test]
    fn a_domain_trait_and_its_refiners_resolve_to_that_domain() {
        assert_eq!(std_kind("MechanicalPort").as_deref(), Some("mechanical"));
        assert_eq!(
            std_kind("RotaryPort").as_deref(),
            Some("mechanical"),
            "RotaryPort refines MechanicalPort through MotivePort"
        );
        assert_eq!(std_kind("PowerPort").as_deref(), Some("electrical"));
        assert_eq!(std_kind("ThermalContactPort").as_deref(), Some("thermal"));
    }

    #[test]
    fn a_multi_domain_port_lists_its_domains_in_table_order() {
        assert_eq!(
            std_kind("HydraulicPort").as_deref(),
            Some("fluid, mechanical")
        );
    }

    #[test]
    fn a_port_refining_no_domain_trait_has_no_kind() {
        assert_eq!(std_kind("LocatedPort"), None);
        assert_eq!(std_kind("NoSuchTrait"), None);
    }

    #[test]
    fn a_type_parameter_port_takes_its_kind_from_its_bounds() {
        let drive = TypeParam {
            name: "D".into(),
            bounds: vec![TraitBound {
                trait_ref: TraitRef {
                    name: "RotaryPort".into(),
                    type_args: vec![],
                },
            }],
            default: None,
        };
        assert_eq!(
            PortKinds::new(&[]).kind_of("D", &[drive]).as_deref(),
            Some("mechanical")
        );
    }

    #[test]
    fn a_local_trait_refining_a_std_port_resolves_through_it() {
        let local = [CompiledTraitBuilder::new("MyShaft")
            .refinement("RotaryPort")
            .build()];
        assert_eq!(
            PortKinds::new(&local).kind_of("MyShaft", &[]).as_deref(),
            Some("mechanical")
        );
    }

    #[test]
    fn every_domain_row_names_a_std_port_trait() {
        let kinds = PortKinds::new(&[]);
        for (domain_trait, word) in PORT_DOMAINS {
            assert!(
                kinds.registry.contains_key(domain_trait),
                "the {word} row names {domain_trait}, which no stdlib module declares"
            );
            assert!(
                reify_compiler::satisfies_trait_bound(
                    &[domain_trait.to_string()],
                    "Port",
                    &kinds.registry
                ),
                "the {word} row names {domain_trait}, which does not refine Port"
            );
        }
    }
}
