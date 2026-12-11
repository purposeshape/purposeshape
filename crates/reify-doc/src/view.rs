#[cfg(test)]
mod tests {
    use super::*;
    use crate::cross_refs::CrossRefs;
    use crate::model::{AnnotationDoc, ItemDoc, ItemHeader, ItemKind};

    fn ann(name: &str, args: &[&str]) -> AnnotationDoc {
        AnnotationDoc {
            name: name.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
        }
    }

    fn function_item(name: &str, annotations: Vec<AnnotationDoc>) -> ItemDoc {
        ItemDoc {
            header: ItemHeader {
                name: name.into(),
                doc: None,
                is_pub: true,
                annotations,
                pragmas: vec![],
            },
            kind: ItemKind::Function {
                signature: format!("fn {name}()"),
            },
        }
    }

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn conforms_to_lists_each_trait_once_in_name_order() {
        let mut refs = CrossRefs::default();
        refs.trait_to_conformers
            .insert("Rigid".into(), strings(&["Bolt", "Bolt"]));
        refs.trait_to_conformers
            .insert("Fastener".into(), strings(&["Nut", "Bolt"]));
        let index = CrossRefIndex::new(&refs);

        assert_eq!(index.conforms_to("Bolt"), ["Fastener", "Rigid"]);
        assert_eq!(index.conforms_to("Nut"), ["Fastener"]);
        assert!(index.conforms_to("Washer").is_empty());
    }

    #[test]
    fn used_by_lists_each_container_once_in_name_order() {
        let mut refs = CrossRefs::default();
        refs.entity_to_containers
            .insert("Wheel".into(), strings(&["Robot", "Cart", "Robot"]));
        let index = CrossRefIndex::new(&refs);

        assert_eq!(index.used_by("Wheel"), vec!["Cart", "Robot"]);
        assert!(index.used_by("Axle").is_empty());
    }

    #[test]
    fn is_test_requires_a_test_annotation() {
        assert!(is_test(&function_item("checks", vec![ann("test", &[])])));
        assert!(!is_test(&function_item(
            "helper",
            vec![ann("deprecated", &[])]
        )));
        assert!(!is_test(&function_item("plain", vec![])));
    }

    #[test]
    fn deprecation_is_the_unquoted_first_arg() {
        assert_eq!(
            deprecation(&[ann("deprecated", &["\"use Bolt instead\""])]),
            Some("use Bolt instead")
        );
        assert_eq!(deprecation(&[ann("deprecated", &[])]), Some(""));
        assert_eq!(deprecation(&[ann("optimized", &["\"x\""])]), None);
        assert_eq!(deprecation(&[]), None);
        assert_eq!(
            deprecation(&[ann("deprecated", &["\"first\" + \"second\""])]),
            Some("\"first\" + \"second\""),
            "a concatenation is not one string literal, so it stays verbatim"
        );
    }

    #[test]
    fn optimized_target_is_the_unquoted_first_arg() {
        assert_eq!(
            optimized_target(&[ann("optimized", &["\"mass\""])]),
            Some("mass")
        );
        assert_eq!(optimized_target(&[ann("optimized", &[])]), Some(""));
        assert_eq!(optimized_target(&[ann("deprecated", &["\"x\""])]), None);
        assert_eq!(
            optimized_target(&[ann("optimized", &["\"first\" + \"second\""])]),
            Some("\"first\" + \"second\"")
        );
    }

    #[test]
    fn solver_hint_is_the_unquoted_first_arg() {
        assert_eq!(
            solver_hint(&[ann("solver_hint", &["\"discrete\""])]),
            Some("discrete")
        );
        assert_eq!(solver_hint(&[ann("solver_hint", &[])]), Some(""));
        assert_eq!(solver_hint(&[ann("deprecated", &["\"x\""])]), None);
        assert_eq!(
            solver_hint(&[ann("solver_hint", &["\"first\" + \"second\""])]),
            Some("\"first\" + \"second\"")
        );
    }

    #[test]
    fn the_first_matching_annotation_wins() {
        let anns = [
            ann("deprecated", &["\"first\""]),
            ann("deprecated", &["\"second\""]),
            ann("optimized", &["\"mass\""]),
            ann("optimized", &["\"cost\""]),
            ann("solver_hint", &["\"discrete\""]),
            ann("solver_hint", &["\"continuous\""]),
        ];
        assert_eq!(deprecation(&anns), Some("first"));
        assert_eq!(optimized_target(&anns), Some("mass"));
        assert_eq!(solver_hint(&anns), Some("discrete"));
    }
}
