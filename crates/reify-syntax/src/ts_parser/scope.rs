#[cfg(test)]
mod tests {
    use reify_ast::ImportKind;
    use tree_sitter::Node;

    use super::super::fault_diagnosis::with_root;
    use super::{FileScope, classify_import};

    fn collect_then<R>(source: &str, prelude: &[&str], check: impl FnOnce(&FileScope) -> R) -> R {
        with_root(source, |root| check(&FileScope::collect(root, source, prelude)))
    }

    fn first_import(root: Node<'_>) -> Node<'_> {
        let mut cursor = root.walk();
        root.children(&mut cursor)
            .find(|child| child.kind() == "import_declaration")
            .expect("fixture must contain an import_declaration")
    }

    #[test]
    fn known_enums_are_the_prelude_seed_plus_the_files_own_declarations() {
        collect_then("enum Color { Red }\n", &["CorrosionClass"], |scope| {
            assert!(scope.is_known_enum("Color"));
            assert!(scope.is_known_enum("CorrosionClass"));
            assert!(!scope.is_known_enum("Shade"));
        });
    }

    #[test]
    fn a_namespace_import_binds_its_alias_else_its_final_segment() {
        collect_then("import a.b as pp\n", &[], |scope| {
            assert!(scope.binds_namespace("pp"));
            assert!(!scope.binds_namespace("b"));
            assert_eq!(scope.entity_binding("pp"), None);
        });
        collect_then("import a.b\n", &[], |scope| {
            assert!(scope.binds_namespace("b"));
            assert_eq!(scope.entity_binding("b"), None);
        });
    }

    #[test]
    fn an_entity_import_binds_its_local_name_as_an_entity_not_a_namespace() {
        collect_then("import a.b.Widget\n", &[], |scope| {
            assert_eq!(
                scope.entity_binding("Widget"),
                Some(&ImportKind::Entity("Widget".into()))
            );
            assert!(!scope.binds_namespace("Widget"));
        });
        collect_then("import a.b.Widget as W\n", &[], |scope| {
            assert_eq!(
                scope.entity_binding("W"),
                Some(&ImportKind::EntityAliased {
                    entity: "Widget".into(),
                    alias: "W".into(),
                })
            );
            assert_eq!(scope.entity_binding("Widget"), None);
            assert!(!scope.binds_namespace("W"));
        });
        collect_then("import a.b.{C, D}\n", &[], |scope| {
            let destructured = ImportKind::Destructured(vec!["C".into(), "D".into()]);
            assert_eq!(scope.entity_binding("C"), Some(&destructured));
            assert_eq!(scope.entity_binding("D"), Some(&destructured));
            assert!(!scope.binds_namespace("C"));
            assert!(!scope.binds_namespace("D"));
        });
    }

    #[test]
    fn a_refused_import_still_binds_its_alias() {
        let source = "import a.1.b as pp\n";
        with_root(source, |root| {
            assert!(
                root.has_error(),
                "the fixture must carry a CST fault, or it proves nothing about refusal"
            );
            let scope = FileScope::collect(root, source, &[]);
            assert!(scope.binds_namespace("pp"));
        });
    }

    #[test]
    fn classify_import_returns_the_module_path_and_the_written_kind() {
        let source = "import a.b.Widget as W\n";
        with_root(source, |root| {
            assert_eq!(
                classify_import(first_import(root), source),
                Some((
                    "a.b".to_string(),
                    ImportKind::EntityAliased {
                        entity: "Widget".into(),
                        alias: "W".into(),
                    },
                ))
            );
        });
        let source = "import a.b\n";
        with_root(source, |root| {
            assert_eq!(
                classify_import(first_import(root), source),
                Some(("a.b".to_string(), ImportKind::Module))
            );
        });
    }
}
