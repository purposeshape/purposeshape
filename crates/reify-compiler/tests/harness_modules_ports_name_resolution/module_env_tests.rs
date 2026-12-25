//! The module environment's inputs and identity (PRD
//! cross-module-lexical-scoping ζ, task 11487): every definition records the
//! module it was compiled in (C-I4), and its `DefRef` comes from that stamp
//! (C-I5).

use reify_compiler::{CompiledModule, compile_with_prelude, stdlib_loader};
use reify_core::{DefRef, ModulePath};

/// One definition of every stamped kind: an enum, a structure def, an
/// occurrence, a structure nested in a purpose, a trait, a type alias, a
/// constraint def and a unit. Bodies need no prelude.
const EVERY_KIND: &str = r#"
enum Hue { Red, Green }

structure def Plate { let v = 0 }

occurrence def Hole { let v = 1 }

purpose Check(subject : Structure) {
    structure def Inner { let v = 2 }
}

trait Marked {}

type Ratio = Real

constraint def Positive {
    param x : Real
    x > 0
}

unit meter : Length
"#;

fn compile_at(path: &ModulePath) -> CompiledModule {
    let parsed = reify_syntax::parse(EVERY_KIND, path.clone());
    assert!(
        parsed.errors.is_empty(),
        "fixture must parse cleanly, got {:?}",
        parsed.errors
    );
    compile_with_prelude(&parsed, &[])
}

/// Every definition of `module` names `path` as its module.
fn assert_every_definition_is_stamped(module: &CompiledModule, path: &ModulePath) {
    let names = |v: Vec<&str>| v.join(", ");
    assert_eq!(
        module
            .enum_defs
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["Hue"],
        "NON-VACUITY: the fixture's enum compiled"
    );
    let mut templates: Vec<&str> = module.templates.iter().map(|t| t.name.as_str()).collect();
    templates.sort_unstable();
    assert_eq!(
        templates,
        ["Hole", "Inner", "Plate"],
        "NON-VACUITY: the structure def, the occurrence and the purpose-nested structure compiled"
    );
    assert!(
        !module.trait_defs.is_empty()
            && !module.type_aliases.is_empty()
            && !module.constraint_defs.is_empty()
            && !module.units.is_empty(),
        "NON-VACUITY: traits {}, aliases {}, constraint defs {}, units {}",
        names(module.trait_defs.iter().map(|d| d.name.as_str()).collect()),
        names(
            module
                .type_aliases
                .iter()
                .map(|d| d.name.as_str())
                .collect()
        ),
        names(
            module
                .constraint_defs
                .iter()
                .map(|d| d.name.as_str())
                .collect()
        ),
        names(module.units.iter().map(|d| d.name.as_str()).collect()),
    );

    for e in &module.enum_defs {
        assert_eq!(&e.module, path, "enum {}", e.name);
    }
    for t in &module.templates {
        assert_eq!(&t.module, path, "template {}", t.name);
    }
    for t in &module.trait_defs {
        assert_eq!(&t.module, path, "trait {}", t.name);
    }
    for a in &module.type_aliases {
        assert_eq!(&a.module, path, "type alias {}", a.name);
    }
    for c in &module.constraint_defs {
        assert_eq!(&c.module, path, "constraint def {}", c.name);
    }
    for u in &module.units {
        assert_eq!(&u.module, path, "unit {}", u.name);
    }
}

#[test]
fn every_definition_records_the_module_it_was_compiled_in() {
    let lib_parts = ModulePath::from_dotted("lib.parts").expect("valid dotted path");
    let module = compile_at(&lib_parts);
    assert_every_definition_is_stamped(&module, &lib_parts);

    // A second path, so the stamp is the compile's path and not a constant.
    let single = ModulePath::single("solo");
    let solo = compile_at(&single);
    assert_every_definition_is_stamped(&solo, &single);

    // C-I5: the DefRef of each kind is built from its stamp.
    let def = |name: &str| DefRef::new(lib_parts.clone(), name);
    let enum_def = module
        .enum_defs
        .iter()
        .find(|e| e.name == "Hue")
        .expect("Hue");
    assert_eq!(enum_def.def_ref(), def("Hue"));
    let plate = module
        .templates
        .iter()
        .find(|t| t.name == "Plate")
        .expect("Plate");
    assert_eq!(plate.def_ref(), def("Plate"));
    let inner = module
        .templates
        .iter()
        .find(|t| t.name == "Inner")
        .expect("Inner");
    assert_eq!(inner.def_ref(), def("Inner"));
    let marked = module
        .trait_defs
        .iter()
        .find(|t| t.name == "Marked")
        .expect("Marked");
    assert_eq!(marked.def_ref(), def("Marked"));
    let ratio = module
        .type_aliases
        .iter()
        .find(|a| a.name == "Ratio")
        .expect("Ratio");
    assert_eq!(ratio.def_ref(), def("Ratio"));
    let positive = module
        .constraint_defs
        .iter()
        .find(|c| c.name == "Positive")
        .expect("Positive");
    assert_eq!(positive.def_ref(), def("Positive"));
    let meter = module
        .units
        .iter()
        .find(|u| u.name == "meter")
        .expect("meter");
    assert_eq!(meter.def_ref(), def("meter"));
}

/// A definition of an embedded std module carries its std path. No std module
/// declares both a unit and an enum, so the unit is read from `std.units` and
/// the enum from `std.fields`.
#[test]
fn a_std_definition_records_its_std_module() {
    let stdlib = stdlib_loader::load_stdlib();
    let module_at = |dotted: &str| -> &CompiledModule {
        let path = ModulePath::from_dotted(dotted).expect("valid dotted path");
        stdlib
            .iter()
            .find(|m| m.path == path)
            .unwrap_or_else(|| panic!("the stdlib has a module {dotted}"))
    };

    let units = module_at("std.units");
    let m = units
        .units
        .iter()
        .find(|u| u.name == "m")
        .expect("std.units declares `m`");
    assert_eq!(m.module, units.path);
    assert_eq!(m.def_ref(), DefRef::new(units.path.clone(), "m"));

    let fields = module_at("std.fields");
    let method = fields
        .enum_defs
        .iter()
        .find(|e| e.name == "InterpolationMethod")
        .expect("std.fields declares InterpolationMethod");
    assert_eq!(method.module, fields.path);
    assert_eq!(
        method.def_ref(),
        DefRef::new(fields.path.clone(), "InterpolationMethod")
    );
}
