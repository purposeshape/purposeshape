//! An enum type is its definition (PRD cross-module-lexical-scoping C-I6,
//! C-I10): two modules' same-named enums are two types, a type renders bare
//! unless a message asks for the qualified form, and a content hash folds the
//! defining module.

use std::collections::HashSet;

use reify_core::{ContentHash, DefRef, ModulePath, Type};

fn def(module: &str, name: &str) -> DefRef {
    DefRef::new(ModulePath::from_dotted(module).unwrap(), name)
}

fn enum_type(module: &str, name: &str) -> Type {
    Type::Enum(def(module, name))
}

fn list(inner: Type) -> Type {
    Type::List(Box::new(inner))
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_string(), b.to_string())
}

#[test]
fn an_enum_type_is_equal_only_to_the_same_module_and_name() {
    let nmod = enum_type("nmod", "Grade");
    assert_ne!(nmod, enum_type("main", "Grade"));
    assert_ne!(nmod, enum_type("nmod", "Other"));
    assert_eq!(nmod, enum_type("nmod", "Grade"));
    let set: HashSet<Type> = [nmod.clone(), enum_type("nmod", "Grade")].into();
    assert_eq!(set.len(), 1);
}

#[test]
fn an_enum_type_displays_and_is_named_by_its_bare_name() {
    let nmod = enum_type("nmod", "Grade");
    assert_eq!(nmod.to_string(), "Enum(Grade)");
    assert_eq!(nmod.as_name(), Some("Grade"));
}

#[test]
fn qualified_renders_the_module_of_an_enum_at_any_depth() {
    let nmod = enum_type("a.nmod", "Grade");
    assert_eq!(nmod.qualified().to_string(), "Enum(a.nmod::Grade)");
    assert_eq!(
        list(nmod.clone()).qualified().to_string(),
        "List<Enum(a.nmod::Grade)>"
    );
    let function = Type::Function {
        params: vec![Type::Int, nmod.clone()],
        return_type: Box::new(Type::Applied {
            name: "Result".to_string(),
            args: vec![nmod, Type::String],
        }),
    };
    assert_eq!(
        function.qualified().to_string(),
        "Function(Int, Enum(a.nmod::Grade)) -> Result<Enum(a.nmod::Grade), String>"
    );
}

#[test]
fn qualified_is_display_for_a_type_with_no_enum() {
    for ty in [Type::Int, Type::length(), list(Type::length())] {
        assert_eq!(ty.qualified().to_string(), ty.to_string());
    }
}

#[test]
fn a_pair_of_definitions_prints_qualified_only_when_the_bare_names_collide() {
    let main = def("main", "Grade");
    assert_eq!(
        DefRef::pair_names(&def("nmod", "Grade"), &main),
        pair("nmod::Grade", "main::Grade")
    );
    assert_eq!(
        DefRef::pair_names(&main, &def("main", "Other")),
        pair("Grade", "Other")
    );
    assert_eq!(DefRef::pair_names(&main, &main), pair("Grade", "Grade"));
}

#[test]
fn a_pair_of_types_prints_qualified_only_when_two_definitions_collide() {
    let main = enum_type("main", "Grade");
    let lib = enum_type("lib", "Grade");
    assert_eq!(
        Type::pair_names(&lib, &main),
        pair("Enum(lib::Grade)", "Enum(main::Grade)")
    );
    assert_eq!(
        Type::pair_names(&list(lib), &list(main.clone())),
        pair("List<Enum(lib::Grade)>", "List<Enum(main::Grade)>")
    );
    assert_eq!(
        Type::pair_names(&main, &enum_type("main", "Other")),
        pair("Enum(Grade)", "Enum(Other)")
    );
    assert_eq!(
        Type::pair_names(&Type::Int, &main),
        pair("Int", "Enum(Grade)")
    );
}

/// The collision is between two definitions, wherever each is named, not between
/// the two whole renderings.
#[test]
fn definitions_collide_at_any_depth() {
    let main = enum_type("main", "Grade");
    let lib = enum_type("lib", "Grade");
    assert_eq!(
        Type::pair_names(&list(lib.clone()), &main),
        pair("List<Enum(lib::Grade)>", "Enum(main::Grade)")
    );
    let both = Type::Map(Box::new(lib.clone()), Box::new(main.clone()));
    assert_eq!(
        Type::pair_names(&both, &Type::Int),
        pair("Map<Enum(lib::Grade), Enum(main::Grade)>", "Int")
    );
    assert_eq!(
        Type::pair_names(&list(main.clone()), &main),
        pair("List<Enum(Grade)>", "Enum(Grade)")
    );
    assert_eq!(
        Type::pair_names(&list(lib), &enum_type("main", "Other")),
        pair("List<Enum(Grade)>", "Enum(Other)")
    );
}

/// Two of the three collide, so all three print qualified, the third as well.
#[test]
fn a_message_naming_many_types_qualifies_all_of_them_when_two_collide() {
    let main = enum_type("main", "Grade");
    let lib = enum_type("lib", "Grade");
    let other = enum_type("main", "Other");
    let spell = Type::spelling_among(&[&main, &other, &lib]);
    assert_eq!(spell(&main), "Enum(main::Grade)");
    assert_eq!(spell(&other), "Enum(main::Other)");
    let spell = Type::spelling_among(&[&main, &other, &main]);
    assert_eq!(spell(&main), "Enum(Grade)");
}

#[test]
fn a_content_hash_folds_an_enums_module_and_moves_no_other_type() {
    let nmod = enum_type("nmod", "Grade");
    let main = enum_type("main", "Grade");
    assert_ne!(nmod.content_hash(), main.content_hash());
    assert_ne!(list(nmod.clone()).content_hash(), list(main).content_hash());
    assert_eq!(
        nmod.content_hash(),
        enum_type("nmod", "Grade").content_hash()
    );
    for ty in [Type::Int, Type::length()] {
        assert_eq!(ty.content_hash(), ContentHash::of_str(&ty.to_string()));
    }
}
