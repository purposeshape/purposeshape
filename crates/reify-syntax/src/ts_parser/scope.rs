//! A file's pass-1 scope: the enum names it declares and the names its imports bind, collected
//! once before any declaration is lowered and frozen from then on.
//!
//! Expression lowering reads it to tell `Type.Variant` (an `EnumAccess`) from a member access,
//! and to gate a qualified call on an import binding (docs/prds/v0_6/stdlib-namespace.md D-7).
//! Like its siblings `fault_diagnosis` and `detached_unit`, this module reads only a bare
//! `tree_sitter::Node` plus the source text and no lowering state.

use std::collections::{HashMap, HashSet};

use reify_ast::{EntityBinding, ImportBinding, ImportKind};
use tree_sitter::Node;

/// The module path and the [`ImportKind`] one `import_declaration` writes, or `None` when the
/// node has no `path` field.
///
/// The one classification shared by the AST's `ImportDecl` (`lower_import`) and the bindings
/// [`FileScope::collect`] records, so the two can never disagree about what an import binds.
/// Pure: it reads only the CST and `source` and pushes no diagnostic.
pub(super) fn classify_import(node: Node<'_>, source: &str) -> Option<(String, ImportKind)> {
    let text = |n: Node<'_>| &source[n.byte_range()];

    // Extract the dot-separated path segments from import_path node
    let path_node = node.child_by_field_name("path")?;
    let mut segments = Vec::new();
    let mut cursor = path_node.walk();
    for child in path_node.children(&mut cursor) {
        if child.kind() == "identifier" {
            segments.push(text(child).to_string());
        }
    }

    // Determine the ImportKind based on optional suffix nodes
    let items_node = node.child_by_field_name("items");
    let alias_node = node.child_by_field_name("alias");

    let classified = if let Some(items) = items_node {
        // Destructured: `import a.b.{C, D}` — canonical per the
        // `import_path` production in `docs/reify-language-spec.md` §15
        // "Grammar Summary".
        //
        // The `items`/`alias` FIELDS are what select the ImportKind here,
        // which is why the brace list stays a field on `import_declaration`
        // rather than folding into `import_path` as the spec EBNF nests it.
        let path = segments.join(".");
        let mut names = Vec::new();
        let mut items_cursor = items.walk();
        for child in items.children(&mut items_cursor) {
            if child.kind() == "identifier" {
                names.push(text(child).to_string());
            }
        }
        (path, ImportKind::Destructured(names))
    } else if let Some(alias) = alias_node {
        let alias_name = text(alias).to_string();
        // Check if the last segment looks like an entity (starts with uppercase)
        if segments.len() >= 2
            && segments
                .last()
                .is_some_and(|s| s.starts_with(|c: char| c.is_uppercase()))
        {
            // EntityAliased: `import a.b.Entity as Alias`
            let entity = segments.pop().unwrap();
            let path = segments.join(".");
            (
                path,
                ImportKind::EntityAliased {
                    entity,
                    alias: alias_name,
                },
            )
        } else {
            // Aliased: `import a.b as x`
            let path = segments.join(".");
            (path, ImportKind::Aliased { alias: alias_name })
        }
    } else {
        // No items, no alias — check if last segment is an entity (uppercase)
        if segments.len() >= 2
            && segments
                .last()
                .is_some_and(|s| s.starts_with(|c: char| c.is_uppercase()))
        {
            // Entity: `import a.b.Entity`
            let entity = segments.pop().unwrap();
            let path = segments.join(".");
            (path, ImportKind::Entity(entity))
        } else {
            // Module: `import a.b`
            let path = segments.join(".");
            (path, ImportKind::Module)
        }
    };
    Some(classified)
}

/// The names one source file declares as enums or binds by import, read by expression
/// lowering. Built once by [`FileScope::collect`] and never mutated afterwards.
#[derive(Default)]
pub(super) struct FileScope<'a> {
    /// Enum names collected in the first pass for disambiguation.
    known_enums: HashSet<&'a str>,
    /// Module-namespace bindings introduced by this file's `import`
    /// declarations, collected in the SAME order-independent first pass as
    /// `known_enums` (task 5495 μ): one D-7 qualifier per import whose
    /// `ImportKind::binding()` is `Namespace`. See [`FileScope::collect`] for
    /// why entity bindings do not qualify a call.
    /// Read by `lower_namespaced_call`'s qualifier gate.
    namespace_bindings: HashSet<String>,
    /// The local names this file's imports bind as entities (the `Entities` arm
    /// of `ImportKind::binding()`), each mapped to the `ImportKind` that bound
    /// it so a diagnostic can be worded by the form written (task 5495 μ).
    /// Populated by the same [`FileScope::collect`] pass.
    ///
    /// This map is what lets `lower_namespaced_call` tell "this name is bound,
    /// but as an entity" from "this name is not bound at all". Both are
    /// rejections, but only the latter is fixed by declaring an import: telling
    /// an author who wrote `import a.b.Widget` to "declare one as `import
    /// <path>.Widget`" hands back the line they already wrote.
    entity_bindings: HashMap<String, ImportKind>,
}

impl<'a> FileScope<'a> {
    /// Collect the scope of the file rooted at `root`: `prelude_enum_names` plus the file's own
    /// `enum_declaration` names, and the bindings its `import_declaration`s introduce (task
    /// 5495 μ; PRD `docs/prds/v0_6/stdlib-namespace.md` D-7).
    ///
    /// D-7 defines the qualifier of a qualified reference as the import's
    /// binding name — the alias if `as` was used, else the final path segment
    /// (`import a.b as pp` binds `pp`, `import a.b` binds `b`). Whether an import
    /// binds a namespace or entities, and each name it binds, come from
    /// `ImportKind::binding` (reify-ast); this function applies D-7's qualifier
    /// rule to the namespace case.
    ///
    /// An import whose binding is `Entities` deliberately contributes NO
    /// qualifier: it binds ENTITY names, not module namespaces. `Widget.mk()`
    /// (from `import a.b.Widget`) is a method call on an entity — syntax Reify
    /// does not have, and a hard parse error before μ — so letting those names
    /// qualify would reopen a narrower version of the very hole this gate closes.
    ///
    /// Those names are still recorded, in `entity_bindings`, each under its
    /// `local_name()` (the name the AUTHOR WRITES) and mapped to the
    /// `ImportKind` that bound it. They must not qualify a call, but they are
    /// not UNBOUND either, and the two cases need different remedies: only the
    /// wholly-unbound one is fixed by declaring an import. Both maps are filled
    /// from the same [`classify_import`] result, so a name can never be classified one
    /// way here and another way by the import system.
    ///
    /// Both this pass and `lower_import` share [`classify_import`], and this pass asks the
    /// returned `ImportKind` for its `binding()` rather than re-deriving
    /// Module-vs-Entity from the CST: the uppercase-final-segment heuristic
    /// then has exactly one implementation and this gate cannot drift from what
    /// the import system actually binds. `classify_import` is pure — it pushes
    /// no diagnostic — so no error is duplicated by classifying the node twice.
    ///
    /// Runs over the whole file before any declaration is lowered, the same
    /// order-independent pass that seeds `known_enums`, so an `import parts as pp`
    /// written after the structure that uses `pp.Pulley()` still binds.
    ///
    /// **A refused import binds too.** This pass does not ask whether lowering
    /// will accept the import. One whose CST carries a nested fault is refused
    /// there with a single `invalid import:` diagnostic, yet the names its
    /// recoverable parts declare (`pp` in `import a.1.b as pp`, `C` in
    /// `import a.b.{C D}`) are recorded here. Skipping them would report each use of
    /// `pp` a second time as unbound, advising the author to declare
    /// `import <path> as pp`, which is the very line being refused. The bindings
    /// are best effort, which is safe because the module already carries an error.
    ///
    /// **Per-file by construction: nothing outside the file seeds these
    /// bindings.** `known_enums` takes an external seed
    /// (`parse_with_prelude_enums`) because enum names are pub DEFS, which cross
    /// module boundaries; a namespace binding never does. The qualifier is the
    /// importing file's OWN binding name (docs/prds/v0_6/stdlib-namespace.md
    /// NS-Q1 / D-7), and a `pub import` re-exports its target's pub defs, not
    /// its binding (docs/prds/v0_6/resolution-unification.md D-7). So `import
    /// std.prelude` binds `prelude` alone: what the facade re-exports is reached
    /// as `prelude.Name` or unqualified, never as `units.Name`.
    pub(super) fn collect(root: Node<'_>, source: &'a str, prelude_enum_names: &[&'a str]) -> Self {
        let mut scope = Self {
            known_enums: prelude_enum_names.iter().copied().collect(),
            ..Self::default()
        };
        let mut cursor = root.walk();
        for child in root.children(&mut cursor) {
            if child.kind() == "enum_declaration"
                && let Some(name_node) = child.child_by_field_name("name")
            {
                scope.known_enums.insert(&source[name_node.byte_range()]);
            }
            if child.kind() != "import_declaration" {
                continue;
            }
            let Some((path, kind)) = classify_import(child, source) else {
                continue;
            };
            match kind.binding() {
                ImportBinding::Namespace { alias } => {
                    let qualifier = alias.or_else(|| path.rsplit('.').next());
                    if let Some(qualifier) = qualifier.filter(|q| !q.is_empty()) {
                        scope.namespace_bindings.insert(qualifier.to_string());
                    }
                }
                ImportBinding::Entities(entities) => {
                    let local_names = entities.iter().map(EntityBinding::local_name);
                    for name in local_names.filter(|n| !n.is_empty()) {
                        scope.entity_bindings.insert(name.to_string(), kind.clone());
                    }
                }
            }
        }
        scope
    }

    /// Whether `name` is an enum this file declares or the prelude supplies.
    pub(super) fn is_known_enum(&self, name: &str) -> bool {
        self.known_enums.contains(name)
    }

    /// Whether an import in this file binds `qualifier` as a module namespace (D-7).
    pub(super) fn binds_namespace(&self, qualifier: &str) -> bool {
        self.namespace_bindings.contains(qualifier)
    }

    /// The `ImportKind` that bound `name` as an entity, if an import in this file did.
    pub(super) fn entity_binding(&self, name: &str) -> Option<&ImportKind> {
        self.entity_bindings.get(name)
    }
}

#[cfg(test)]
mod tests {
    use reify_ast::ImportKind;
    use tree_sitter::Node;

    use super::super::fault_diagnosis::with_root;
    use super::{FileScope, classify_import};

    fn collect_then<R>(source: &str, prelude: &[&str], check: impl FnOnce(&FileScope) -> R) -> R {
        with_root(source, |root| {
            check(&FileScope::collect(root, source, prelude))
        })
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
