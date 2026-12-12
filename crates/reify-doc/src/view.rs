//! Format-neutral view of the doc model: the decisions every formatter
//! shares, so each formatter keeps only its markup emitters.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::cross_refs::CrossRefs;
use crate::expr_text::ExprText;
use crate::model::{AnnotationDoc, ItemDoc, ParamDoc, PortDoc};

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

/// The table of contents' group labels, in the PRD's display order; each is an
/// [`ItemDoc::group`] value.
const TOC_GROUP_ORDER: [&str; 6] = [
    "Traits",
    "Structures",
    "Occurrences",
    "Enums",
    "Functions",
    "Constants",
];

/// `items` grouped for the table of contents: groups in [`TOC_GROUP_ORDER`],
/// empty groups omitted, each group's items sorted by name.
pub(crate) fn toc_groups<'a>(items: &[&'a ItemDoc]) -> Vec<(&'static str, Vec<&'a ItemDoc>)> {
    TOC_GROUP_ORDER
        .into_iter()
        .filter_map(|group| {
            let mut in_group: Vec<&'a ItemDoc> = items
                .iter()
                .copied()
                .filter(|i| i.group() == group)
                .collect();
            in_group.sort_by(|a, b| a.name().cmp(b.name()));
            (!in_group.is_empty()).then_some((group, in_group))
        })
        .collect()
}

/// What a table cell shows when its value is absent.
pub(crate) const MISSING: &str = "—";

/// One table cell, typed by how it renders; each formatter maps every variant
/// to its own markup.
#[derive(Debug, PartialEq)]
pub(crate) enum Cell<'a> {
    /// Text set as code.
    Code(&'a str),
    /// Plain text.
    Text(Cow<'a, str>),
    /// An expression: its source set as code, or its unavailable placeholder.
    Expr(&'a ExprText),
    /// Prose, followed by an emphasized note when there is one.
    Described { text: &'a str, note: Option<String> },
    /// An absent value, shown as [`MISSING`].
    Missing,
}

/// A titled table whose every row has one cell per column.
#[derive(Debug, PartialEq)]
pub(crate) struct Table<'a, const N: usize> {
    pub(crate) title: &'static str,
    pub(crate) columns: [&'static str; N],
    pub(crate) rows: Vec<[Cell<'a>; N]>,
}

/// The Parameters table of a structure or occurrence; `None` without params.
pub(crate) fn params_table(params: &[ParamDoc]) -> Option<Table<'_, 5>> {
    if params.is_empty() {
        return None;
    }
    let rows = params
        .iter()
        .map(|p| {
            [
                Cell::Code(&p.name),
                Cell::Code(&p.type_repr),
                text_or_missing(p.dimension.as_deref()),
                p.default_repr.as_ref().map_or(Cell::Missing, Cell::Expr),
                Cell::Described {
                    text: p.doc.as_deref().unwrap_or("").trim(),
                    note: solver_hint(&p.annotations).map(|hint| format!("hint: {hint}")),
                },
            ]
        })
        .collect();
    Some(Table {
        title: "Parameters",
        columns: ["Name", "Type", "Dimension", "Default", "Description"],
        rows,
    })
}

/// The Ports table of a structure or occurrence; `None` without ports.
pub(crate) fn ports_table(ports: &[PortDoc]) -> Option<Table<'_, 5>> {
    if ports.is_empty() {
        return None;
    }
    let rows = ports
        .iter()
        .map(|p| {
            [
                Cell::Code(&p.name),
                text_or_missing(p.kind.as_deref()),
                Cell::Text(Cow::Borrowed(&p.direction)),
                Cell::Code(&p.type_name),
                if p.members.is_empty() {
                    Cell::Missing
                } else {
                    Cell::Text(Cow::Owned(p.members.join(", ")))
                },
            ]
        })
        .collect();
    Some(Table {
        title: "Ports",
        columns: ["Name", "Kind", "Role", "Type", "Description"],
        rows,
    })
}

fn text_or_missing(value: Option<&str>) -> Cell<'_> {
    value.map_or(Cell::Missing, |v| Cell::Text(Cow::Borrowed(v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cross_refs::CrossRefs;
    use crate::expr_text::ExprText;
    use crate::model::{AnnotationDoc, ItemDoc, ItemHeader, ItemKind, ParamDoc, PortDoc};

    fn ann(name: &str, args: &[&str]) -> AnnotationDoc {
        AnnotationDoc {
            name: name.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
        }
    }

    fn item(name: &str, annotations: Vec<AnnotationDoc>, kind: ItemKind) -> ItemDoc {
        ItemDoc {
            header: ItemHeader {
                name: name.into(),
                doc: None,
                is_pub: true,
                annotations,
                pragmas: vec![],
            },
            kind,
        }
    }

    fn function_item(name: &str, annotations: Vec<AnnotationDoc>) -> ItemDoc {
        item(
            name,
            annotations,
            ItemKind::Function {
                signature: format!("fn {name}()"),
            },
        )
    }

    fn structure_kind() -> ItemKind {
        ItemKind::Structure {
            params: vec![],
            ports: vec![],
            constraints: vec![],
            sub_components: vec![],
            realizations: vec![],
            meta: vec![],
        }
    }

    /// One item of every `ItemKind`, plus two structures out of name order.
    fn one_item_of_every_kind() -> Vec<ItemDoc> {
        let expr = || ExprText::Source("1".into());
        vec![
            item("Zeta", vec![], structure_kind()),
            item(
                "Purp",
                vec![],
                ItemKind::Purpose {
                    expr_repr: expr(),
                    direction: "minimize".into(),
                },
            ),
            function_item("compute", vec![]),
            item("Alpha", vec![], structure_kind()),
            item(
                "mm",
                vec![],
                ItemKind::Unit {
                    base_unit: "Metre".into(),
                    scale: "0.001".into(),
                },
            ),
            item(
                "Color",
                vec![],
                ItemKind::Enum {
                    variants: vec!["Red".into()],
                },
            ),
            item(
                "Rigid",
                vec![],
                ItemKind::Trait {
                    type_params: vec![],
                    members: vec![],
                },
            ),
            item(
                "Alias",
                vec![],
                ItemKind::TypeAlias {
                    type_params: vec![],
                    type_repr: "Real".into(),
                },
            ),
            item(
                "Motion",
                vec![],
                ItemKind::Occurrence {
                    params: vec![],
                    ports: vec![],
                    constraints: vec![],
                    sub_components: vec![],
                    realizations: vec![],
                    meta: vec![],
                },
            ),
            item(
                "gap",
                vec![],
                ItemKind::Field {
                    type_repr: "Length".into(),
                    default_repr: None,
                },
            ),
            item(
                "Positive",
                vec![],
                ItemKind::ConstraintDef { expr_repr: expr() },
            ),
        ]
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

    fn group_names<'a>(
        groups: &[(&'static str, Vec<&'a ItemDoc>)],
    ) -> Vec<(&'static str, Vec<&'a str>)> {
        groups
            .iter()
            .map(|(label, items)| (*label, items.iter().map(|i| i.name()).collect()))
            .collect()
    }

    #[test]
    fn toc_groups_follow_the_fixed_group_order_with_items_by_name() {
        let items = one_item_of_every_kind();
        let refs: Vec<&ItemDoc> = items.iter().collect();

        assert_eq!(
            group_names(&toc_groups(&refs)),
            vec![
                ("Traits", vec!["Rigid"]),
                ("Structures", vec!["Alpha", "Zeta"]),
                ("Occurrences", vec!["Motion"]),
                ("Enums", vec!["Color"]),
                ("Functions", vec!["compute"]),
                ("Constants", vec!["Alias", "Positive", "Purp", "gap", "mm"]),
            ]
        );
    }

    #[test]
    fn toc_groups_omit_groups_without_items() {
        let items = one_item_of_every_kind();
        let refs: Vec<&ItemDoc> = items
            .iter()
            .filter(|i| {
                matches!(
                    i.kind,
                    ItemKind::Structure { .. } | ItemKind::Function { .. }
                )
            })
            .collect();

        assert_eq!(
            group_names(&toc_groups(&refs)),
            vec![
                ("Structures", vec!["Alpha", "Zeta"]),
                ("Functions", vec!["compute"]),
            ]
        );
        assert!(toc_groups(&[]).is_empty());
    }

    fn param(name: &str, dimension: Option<&str>) -> ParamDoc {
        ParamDoc {
            name: name.into(),
            doc: None,
            type_repr: "Length".into(),
            dimension: dimension.map(Into::into),
            default_repr: None,
            annotations: vec![],
        }
    }

    fn port(name: &str, kind: Option<&str>, members: &[&str]) -> PortDoc {
        PortDoc {
            name: name.into(),
            kind: kind.map(Into::into),
            direction: "out".into(),
            type_name: "MechanicalPort".into(),
            members: strings(members),
        }
    }

    #[test]
    fn params_table_is_absent_without_params() {
        assert_eq!(params_table(&[]), None);
    }

    #[test]
    fn params_table_owns_the_title_columns_and_cells() {
        let default = ExprText::Source("100 mm".into());
        let params = [ParamDoc {
            name: "length".into(),
            doc: Some(" Bolt length. ".into()),
            type_repr: "Length".into(),
            dimension: Some("length".into()),
            default_repr: Some(default.clone()),
            annotations: vec![ann("solver_hint", &["\"discrete\""])],
        }];
        let table = params_table(&params).expect("one param gives a table");

        assert_eq!(table.title, "Parameters");
        assert_eq!(
            table.columns,
            ["Name", "Type", "Dimension", "Default", "Description"]
        );
        assert_eq!(
            table.rows,
            vec![[
                Cell::Code("length"),
                Cell::Code("Length"),
                Cell::Text("length".into()),
                Cell::Expr(&default),
                Cell::Described {
                    text: "Bolt length.",
                    note: Some("hint: discrete".into()),
                },
            ]]
        );
    }

    #[test]
    fn params_table_marks_absent_values_missing() {
        let params = [param("diameter", None)];
        let table = params_table(&params).expect("one param gives a table");

        assert_eq!(
            table.rows,
            vec![[
                Cell::Code("diameter"),
                Cell::Code("Length"),
                Cell::Missing,
                Cell::Missing,
                Cell::Described {
                    text: "",
                    note: None,
                },
            ]]
        );
    }

    #[test]
    fn ports_table_is_absent_without_ports() {
        assert_eq!(ports_table(&[]), None);
    }

    #[test]
    fn ports_table_owns_the_title_columns_and_cells() {
        let ports = [port("head", Some("mechanical"), &["d"])];
        let table = ports_table(&ports).expect("one port gives a table");

        assert_eq!(table.title, "Ports");
        assert_eq!(
            table.columns,
            ["Name", "Kind", "Role", "Type", "Description"]
        );
        assert_eq!(
            table.rows,
            vec![[
                Cell::Code("head"),
                Cell::Text("mechanical".into()),
                Cell::Text("out".into()),
                Cell::Code("MechanicalPort"),
                Cell::Text("d".into()),
            ]]
        );
    }

    #[test]
    fn ports_table_marks_absent_values_missing_and_joins_members() {
        let ports = [
            port("frame", None, &[]),
            port("pwr", None, &["voltage", "current"]),
        ];
        let table = ports_table(&ports).expect("two ports give a table");

        assert_eq!(table.rows[0][1], Cell::Missing);
        assert_eq!(table.rows[0][4], Cell::Missing);
        assert_eq!(table.rows[1][4], Cell::Text("voltage, current".into()));
    }
}
