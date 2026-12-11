//! Format-neutral view of the doc model: the decisions every formatter
//! shares, so each formatter keeps only its markup emitters.

use std::collections::BTreeMap;

use crate::cross_refs::CrossRefs;
use crate::model::{AnnotationDoc, ItemDoc};

/// A [`CrossRefs`] plus its inverse, conformer name to the traits it conforms
/// to, built once per render so each item's "Conforms to" lookup is a map
/// lookup rather than a scan over every trait.
pub(crate) struct CrossRefIndex<'a> {
    cross_refs: &'a CrossRefs,
    /// Inverse of `cross_refs.trait_to_conformers`, each list sorted and
    /// deduplicated.
    conformer_to_traits: BTreeMap<&'a str, Vec<&'a str>>,
}

impl<'a> CrossRefIndex<'a> {
    pub(crate) fn new(cross_refs: &'a CrossRefs) -> Self {
        let mut conformer_to_traits: BTreeMap<&'a str, Vec<&'a str>> = BTreeMap::new();
        for (trait_name, conformers) in &cross_refs.trait_to_conformers {
            for conformer in conformers {
                conformer_to_traits
                    .entry(conformer.as_str())
                    .or_default()
                    .push(trait_name.as_str());
            }
        }
        for v in conformer_to_traits.values_mut() {
            v.sort();
            v.dedup();
        }
        Self {
            cross_refs,
            conformer_to_traits,
        }
    }

    /// The traits `name` conforms to, sorted and deduplicated; empty when it
    /// conforms to none.
    pub(crate) fn conforms_to(&self, name: &str) -> &[&'a str] {
        self.conformer_to_traits
            .get(name)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The items that contain `name` as a sub-component, sorted and
    /// deduplicated; empty when none does.
    pub(crate) fn used_by(&self, name: &str) -> Vec<&'a str> {
        let mut containers: Vec<&'a str> = self
            .cross_refs
            .entity_to_containers
            .get(name)
            .map(|cs| cs.iter().map(String::as_str).collect())
            .unwrap_or_default();
        containers.sort();
        containers.dedup();
        containers
    }
}

/// Whether `item` is a `@test` item, which the formatters list apart from the
/// public API surface.
pub(crate) fn is_test(item: &ItemDoc) -> bool {
    find_annotation(item.annotations(), "test").is_some()
}

/// The `@deprecated` message: `None` when the annotation is absent.
pub(crate) fn deprecation(anns: &[AnnotationDoc]) -> Option<&str> {
    first_arg_of(anns, "deprecated")
}

/// The `@optimized` target: `None` when the annotation is absent.
pub(crate) fn optimized_target(anns: &[AnnotationDoc]) -> Option<&str> {
    first_arg_of(anns, "optimized")
}

/// The `@solver_hint` strategy: `None` when the annotation is absent.
pub(crate) fn solver_hint(anns: &[AnnotationDoc]) -> Option<&str> {
    first_arg_of(anns, "solver_hint")
}

/// The first `name` annotation's first argument with a string literal's quotes
/// stripped, or `""` when it has no argument; `None` when no such annotation.
fn first_arg_of<'a>(anns: &'a [AnnotationDoc], name: &str) -> Option<&'a str> {
    find_annotation(anns, name).map(|a| {
        a.args
            .first()
            .map(|s| crate::util::unquote(s))
            .unwrap_or("")
    })
}

fn find_annotation<'a>(anns: &'a [AnnotationDoc], name: &str) -> Option<&'a AnnotationDoc> {
    anns.iter().find(|a| a.name == name)
}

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
