//! The one type-constructor table: every structure and enum a module may name, with
//! its declared type parameters (PRD
//! docs/prds/v0_6/generic-instantiation-and-call-binding.md §5 D2).

#[cfg(test)]
mod tests {
    use super::*;

    use reify_core::{SourceSpan, Type};

    fn written(names: &[&str]) -> CtorTypeParams {
        CtorTypeParams::Written(
            names
                .iter()
                .map(|n| reify_ast::TypeParamDecl {
                    name: n.to_string(),
                    bounds: vec![],
                    default: None,
                    span: SourceSpan::new(0, 0),
                })
                .collect(),
        )
    }

    fn compiled(names: &[&str]) -> CtorTypeParams {
        CtorTypeParams::Compiled(
            names
                .iter()
                .map(|n| reify_ir::TypeParam {
                    name: n.to_string(),
                    bounds: vec![],
                    default: Some(Type::Int),
                })
                .collect(),
        )
    }

    fn written_names(params: &CtorTypeParams) -> Vec<String> {
        match params {
            CtorTypeParams::Written(decls) => decls.iter().map(|d| d.name.clone()).collect(),
            CtorTypeParams::Compiled(_) => panic!("expected a Written entry, got {params:?}"),
        }
    }

    #[test]
    fn structure_and_enum_lookups_return_their_entries() {
        let table = TypeCtorTable::new(
            vec![("Holder".to_string(), written(&["U", "T"]))],
            vec![("Ge".to_string(), compiled(&["T"]))],
        );
        assert_eq!(
            written_names(table.structure("Holder").expect("Holder is a structure")),
            ["U", "T"]
        );
        match table.enum_("Ge").expect("Ge is an enum") {
            CtorTypeParams::Compiled(params) => {
                assert_eq!(params.len(), 1);
                assert_eq!(params[0].name, "T");
            }
            other => panic!("expected a Compiled entry, got {other:?}"),
        }
        assert!(table.structure("Nope").is_none());
        assert!(table.enum_("Nope").is_none());
    }

    #[test]
    fn structure_and_enum_namespaces_are_separate() {
        let table = TypeCtorTable::new(
            vec![("Fit".to_string(), written(&[]))],
            vec![("Zq".to_string(), written(&[]))],
        );
        assert!(
            table.structure("Zq").is_none(),
            "an enum must not answer structure()"
        );
        assert!(
            table.enum_("Fit").is_none(),
            "a structure must not answer enum_()"
        );
        assert!(!table.is_structure("Zq"));
    }

    #[test]
    fn the_first_entry_for_a_name_wins() {
        // A local Written `Fit` listed before a prelude Compiled `Fit`.
        let table = TypeCtorTable::new(
            vec![
                ("Fit".to_string(), written(&["L"])),
                ("Fit".to_string(), compiled(&[])),
            ],
            vec![
                ("Ge".to_string(), written(&["A"])),
                ("Ge".to_string(), compiled(&["B", "C"])),
            ],
        );
        assert_eq!(written_names(table.structure("Fit").expect("Fit")), ["L"]);
        assert_eq!(written_names(table.enum_("Ge").expect("Ge")), ["A"]);
    }

    #[test]
    fn structure_names_holds_exactly_the_structure_keys() {
        let table = TypeCtorTable::new(
            vec![
                ("Holder".to_string(), written(&["T"])),
                ("Bolt".to_string(), compiled(&[])),
                ("Bolt".to_string(), written(&[])),
            ],
            vec![("Zq".to_string(), written(&[]))],
        );
        let names: HashSet<String> = ["Holder", "Bolt"].iter().map(|s| s.to_string()).collect();
        assert_eq!(table.structure_names(), &names);
        for name in ["Holder", "Bolt"] {
            assert!(table.is_structure(name), "{name}");
        }
        for name in ["Zq", "Nope"] {
            assert!(!table.is_structure(name), "{name}");
        }
    }

    #[test]
    fn of_structure_names_makes_non_generic_structures_and_no_enums() {
        let table = TypeCtorTable::of_structure_names(["Bolt", "Steel"]);
        for name in ["Bolt", "Steel"] {
            match table.structure(name) {
                Some(CtorTypeParams::Compiled(params)) => {
                    assert!(params.is_empty(), "{name} is non-generic")
                }
                other => panic!("{name}: expected Compiled(vec![]), got {other:?}"),
            }
        }
        assert_eq!(table.structure_names().len(), 2);
        assert!(table.enum_("Bolt").is_none());
    }
}
