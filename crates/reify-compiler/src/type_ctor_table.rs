//! The one type-constructor table: every structure and enum a module may name, with
//! its declared type parameters (PRD
//! docs/prds/v0_6/generic-instantiation-and-call-binding.md §5 D2).
//!
//! "Is N a structure" and "what are N's type parameters" are both read here, so the
//! two cannot disagree. A local constructor is held as written, because its defaults
//! need the full resolver and are resolved on demand at each use site; a prelude
//! constructor has no AST and is held compiled.

use std::collections::{HashMap, HashSet};

use reify_core::DefRef;

/// A constructor's declared type parameters.
#[derive(Debug, Clone)]
pub(crate) enum CtorTypeParams {
    /// A local declaration's parameters as written: names, bounds, default `TypeExpr`s.
    Written(Vec<reify_ast::TypeParamDecl>),
    /// A prelude constructor's compiled parameters.
    Compiled(Vec<reify_ir::TypeParam>),
}

/// An enum a module may name: the definition the name means there, and its
/// declared type parameters.
#[derive(Debug, Clone)]
pub(crate) struct EnumCtor {
    pub(crate) def: DefRef,
    pub(crate) type_params: CtorTypeParams,
}

/// Every structure and enum a module may name, each with its declared type
/// parameters. Structures and enums are separate namespaces.
#[derive(Debug, Clone, Default)]
pub(crate) struct TypeCtorTable {
    structures: HashMap<String, CtorTypeParams>,
    structure_names: HashSet<String>,
    enums: HashMap<String, EnumCtor>,
}

impl TypeCtorTable {
    /// The table of `structures` and `enums`, keeping the first entry for each name.
    pub(crate) fn new(
        structures: impl IntoIterator<Item = (String, CtorTypeParams)>,
        enums: impl IntoIterator<Item = EnumCtor>,
    ) -> Self {
        let structures = first_per_name(structures);
        let structure_names = structures.keys().cloned().collect();
        TypeCtorTable {
            structures,
            structure_names,
            enums: first_per_name(enums.into_iter().map(|e| (e.def.name.clone(), e))),
        }
    }

    /// A table in which every one of `names` is a non-generic structure, with no enums.
    #[cfg(test)]
    pub(crate) fn of_structure_names<S: Into<String>>(names: impl IntoIterator<Item = S>) -> Self {
        Self::new(
            names
                .into_iter()
                .map(|name| (name.into(), CtorTypeParams::Compiled(Vec::new()))),
            std::iter::empty(),
        )
    }

    /// The structure named `name`'s declared type parameters.
    pub(crate) fn structure(&self, name: &str) -> Option<&CtorTypeParams> {
        self.structures.get(name)
    }

    /// The enum named `name`.
    pub(crate) fn enum_(&self, name: &str) -> Option<&EnumCtor> {
        self.enums.get(name)
    }

    /// Every structure name in the table.
    pub(crate) fn structure_names(&self) -> &HashSet<String> {
        &self.structure_names
    }

    /// Whether `name` is a structure in the table.
    pub(crate) fn is_structure(&self, name: &str) -> bool {
        self.structure_names.contains(name)
    }
}

fn first_per_name<T>(entries: impl IntoIterator<Item = (String, T)>) -> HashMap<String, T> {
    let mut table = HashMap::new();
    for (name, entry) in entries {
        table.entry(name).or_insert(entry);
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    use reify_core::{ModulePath, SourceSpan, Type};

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

    /// The enum `name` of `module`, declaring `type_params`.
    fn enum_ctor(module: &str, name: &str, type_params: CtorTypeParams) -> EnumCtor {
        EnumCtor {
            def: DefRef::new(ModulePath::single(module), name),
            type_params,
        }
    }

    #[test]
    fn structure_and_enum_lookups_return_their_entries() {
        let table = TypeCtorTable::new(
            vec![("Holder".to_string(), written(&["U", "T"]))],
            vec![enum_ctor("m", "Ge", compiled(&["T"]))],
        );
        assert_eq!(
            written_names(table.structure("Holder").expect("Holder is a structure")),
            ["U", "T"]
        );
        let ge = table.enum_("Ge").expect("Ge is an enum");
        assert_eq!(ge.def, DefRef::new(ModulePath::single("m"), "Ge"));
        match &ge.type_params {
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
            vec![enum_ctor("m", "Zq", written(&[]))],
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
                enum_ctor("entry", "Ge", written(&["A"])),
                enum_ctor("lib", "Ge", compiled(&["B", "C"])),
            ],
        );
        assert_eq!(written_names(table.structure("Fit").expect("Fit")), ["L"]);
        let ge = table.enum_("Ge").expect("Ge");
        assert_eq!(ge.def, DefRef::new(ModulePath::single("entry"), "Ge"));
        assert_eq!(written_names(&ge.type_params), ["A"]);
    }

    #[test]
    fn structure_names_holds_exactly_the_structure_keys() {
        let table = TypeCtorTable::new(
            vec![
                ("Holder".to_string(), written(&["T"])),
                ("Bolt".to_string(), compiled(&[])),
                ("Bolt".to_string(), written(&[])),
            ],
            vec![enum_ctor("m", "Zq", written(&[]))],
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
