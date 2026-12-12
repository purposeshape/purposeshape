#[cfg(test)]
mod tests {
    use super::*;
    use reify_core::ContentHash;

    fn trait_refining(name: &str, parents: &[&str]) -> CompiledTrait {
        CompiledTrait {
            name: name.to_string(),
            is_pub: false,
            doc: None,
            type_params: vec![],
            refinements: parents.iter().map(|p| p.to_string()).collect(),
            required_members: vec![],
            defaults: vec![],
            content_hash: ContentHash(0),
            annotations: vec![],
            pragmas: vec![],
        }
    }

    fn registry(traits: &[CompiledTrait]) -> HashMap<String, &CompiledTrait> {
        traits.iter().map(|t| (t.name.clone(), t)).collect()
    }

    fn bounds(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_bound_satisfies_itself_without_any_registry_entry() {
        let reg = registry(&[]);
        assert!(satisfies_trait_bound(&bounds(&["A"]), "A", &reg));
    }

    #[test]
    fn a_refinement_chain_is_walked_transitively() {
        let traits = [
            trait_refining("A", &["B"]),
            trait_refining("B", &["C"]),
            trait_refining("C", &[]),
        ];
        let reg = registry(&traits);
        assert!(satisfies_trait_bound(&bounds(&["A"]), "C", &reg));
    }

    #[test]
    fn every_parent_of_a_multi_parent_trait_is_walked() {
        let traits = [
            trait_refining("A", &["B", "C"]),
            trait_refining("B", &[]),
            trait_refining("C", &["D"]),
            trait_refining("D", &[]),
        ];
        let reg = registry(&traits);
        assert!(satisfies_trait_bound(&bounds(&["A"]), "D", &reg));
    }

    #[test]
    fn bounds_that_never_reach_the_required_trait_do_not_satisfy_it() {
        let traits = [trait_refining("A", &["B"]), trait_refining("B", &[])];
        let reg = registry(&traits);
        assert!(!satisfies_trait_bound(&bounds(&["A"]), "C", &reg));
        assert!(!satisfies_trait_bound(&[], "A", &reg));
    }

    #[test]
    fn a_refinement_cycle_terminates_unsatisfied() {
        let traits = [trait_refining("A", &["B"]), trait_refining("B", &["A"])];
        let reg = registry(&traits);
        assert!(!satisfies_trait_bound(&bounds(&["A"]), "Z", &reg));
        assert!(!trait_satisfies("A", "Z", &reg, &mut HashSet::new()));
    }

    #[test]
    fn a_later_bound_is_searched_after_an_earlier_one_fails() {
        let traits = [trait_refining("A", &["C"]), trait_refining("C", &[])];
        let reg = registry(&traits);
        assert!(satisfies_trait_bound(&bounds(&["X", "A"]), "C", &reg));
    }
}
