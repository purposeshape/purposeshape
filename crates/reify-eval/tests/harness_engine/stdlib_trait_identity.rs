//! Stdlib trait targets resolve by identity, not by name (PRD
//! docs/prds/check-surface.md C6/D13, B9).
//!
//! A conformance check against a stdlib trait (`Buy`, `Discard`, `Input`,
//! `Output`, `Physical`, `GeometricTolerance`) holds only when the
//! environment binds that name to the definition its std module declares. A
//! module-local trait that merely shares the name is not the stdlib trait.
//! These pins drive the public seam alone: `reify_eval::trait_registry` over a
//! [`DefEnv`], and `reify_compiler::satisfies_trait_bound` for the walk.

use std::fs;
use std::path::Path;

use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::ModuleResolver;
use reify_compiler::program::{CompiledProgram, compile_program};
use reify_compiler::stdlib_loader::load_stdlib;
use reify_compiler::{CompiledModule, CompiledTrait, satisfies_trait_bound};
use reify_core::{ModulePath, Severity, Type, ValueCellId};
use reify_eval::{DefEnv, StdlibTrait, trait_registry};
use reify_ir::{
    PersistentMap, Satisfaction, StructureInstanceData, StructureTypeId, Value, ValueMap,
};
use reify_test_support::mocks::MockConstraintChecker;
use reify_test_support::{
    CompiledModuleBuilder, TopologyTemplateBuilder, TraitDefBuilder, make_simple_engine,
};

/// A trait named `name` refining `refinements`.
fn trait_def(name: &str, refinements: &[&str]) -> CompiledTrait {
    refinements
        .iter()
        .fold(TraitDefBuilder::new(name), |b, r| b.refinement(*r))
        .build()
}

/// A module at the non-std path `user` declaring `local_traits`.
fn user_module(local_traits: impl IntoIterator<Item = CompiledTrait>) -> CompiledModule {
    local_traits
        .into_iter()
        .fold(
            CompiledModuleBuilder::new(ModulePath::single("user")),
            CompiledModuleBuilder::trait_def,
        )
        .build()
}

fn bounds(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

/// B9: a module-local trait named like a stdlib target is not that target,
/// while the same bound with no local trait reaches the stdlib definition.
#[test]
fn stdlib_trait_targets_resolve_by_identity() {
    for target in StdlibTrait::ALL {
        let name = target.name();
        let bounded = TopologyTemplateBuilder::new("Bounded")
            .trait_bound(name)
            .build();

        let shadowing = CompiledModuleBuilder::new(ModulePath::single("user"))
            .trait_def(trait_def(name, &[]))
            .template(bounded.clone())
            .build();
        let registry = trait_registry(&DefEnv::of_module(&shadowing, load_stdlib()));
        assert!(
            !registry.binds_stdlib(target),
            "a module-local `trait {name}` must not bind the stdlib {target:?}"
        );
        assert!(
            !registry.conforms(&bounded.trait_bounds, target),
            "a bound on a module-local `trait {name}` must not conform to the stdlib {target:?}"
        );

        let plain = CompiledModuleBuilder::new(ModulePath::single("user"))
            .template(bounded.clone())
            .build();
        let registry = trait_registry(&DefEnv::of_module(&plain, load_stdlib()));
        assert!(
            registry.binds_stdlib(target),
            "with no local trait, `{name}` must bind the stdlib {target:?}"
        );
        assert!(
            registry.conforms(&bounded.trait_bounds, target),
            "with no local trait, a `{name}` bound must conform to the stdlib {target:?}"
        );
    }
}

fn compile_in(dir: &Path, main_src: &str) -> CompiledProgram {
    let entry_path = dir.join("main.ri");
    fs::write(&entry_path, main_src).unwrap();
    compile_program(
        &entry_path,
        main_src,
        &ModuleResolver::new(dir, dir.join("stdlib")),
        &CfgSet::default(),
        &MockConstraintChecker::new().with_default(Satisfaction::Indeterminate),
    )
}

/// An explicit `import std.x` puts a copy of the std module in the program's
/// import tier. Identity is the declaring module, not the instance, so a
/// binding to that copy is still the stdlib trait.
#[test]
fn stdlib_identity_survives_the_import_tier_copy() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_in(
        dir.path(),
        "module main\n\
         import std.io\n\
         import std.structural.physical\n\
         import std.tolerancing\n\
         import std.units\n\
         structure def Bolt : Buy {\n\
             param supplier : String = \"Fastenal\"\n\
             param part_number : String = \"BOLT-M6-20\"\n\
             param unit_cost : Money = 0.50USD\n\
             param lead_time : Time = 24h\n\
         }\n",
    );
    let errors: Vec<&str> = program
        .entry()
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.as_str())
        .collect();
    assert!(
        errors.is_empty(),
        "precondition: compiles cleanly: {errors:?}"
    );
    let imported: Vec<String> = program
        .imports
        .iter()
        .map(|unit| unit.import_path.clone())
        .collect();
    for module in ["std.io", "std.structural.physical", "std.tolerancing"] {
        assert!(
            imported.iter().any(|path| path == module),
            "precondition: `{module}` is in the import tier: {imported:?}"
        );
    }

    let registry = trait_registry(&DefEnv::from_program(&program));
    for target in StdlibTrait::ALL {
        assert!(
            registry.binds_stdlib(target),
            "`import {}` must still bind the stdlib {target:?}",
            target.declaring_module()
        );
    }
    assert!(
        registry.conforms(&bounds(&["Buy"]), StdlibTrait::Buy),
        "Bolt's `Buy` bound must conform to the stdlib Buy"
    );

    // The six traits are not `pub` today, so a direct import's surface omits
    // them and the prelude instance binds. Marked `pub`, the import tier's
    // copies win: the case a pointer comparison against the prelude would
    // misclassify.
    let mut program = program;
    for unit in &mut program.imports {
        for definition in &mut unit.module.trait_defs {
            definition.is_pub = true;
        }
    }
    let env = DefEnv::from_program(&program);
    let bound_by_name = trait_registry(&env).into_by_name();
    for target in StdlibTrait::ALL {
        let prelude_instance = load_stdlib()
            .iter()
            .find(|m| m.path.to_dotted() == target.declaring_module())
            .and_then(|m| m.trait_defs.iter().find(|t| t.name == target.name()))
            .unwrap_or_else(|| panic!("precondition: the prelude declares {target:?}"));
        let bound = bound_by_name
            .get(target.name())
            .copied()
            .unwrap_or_else(|| panic!("precondition: {target:?} is bound"));
        assert!(
            !std::ptr::eq(bound, prelude_instance),
            "precondition: {target:?} binds the import tier's copy, not the prelude instance"
        );
    }
    let registry = trait_registry(&env);
    for target in StdlibTrait::ALL {
        assert!(
            registry.binds_stdlib(target),
            "the import tier's copy of `{}` is still the stdlib {target:?}",
            target.declaring_module()
        );
    }
}

/// Parity between `StdlibTrait`'s name/module table and the stdlib source:
/// each target is declared in the module the table names.
#[test]
fn every_stdlib_trait_target_is_declared_where_it_names() {
    let empty = user_module([]);
    let env = DefEnv::of_module(&empty, load_stdlib());
    for target in StdlibTrait::ALL {
        assert!(
            env.resolve_in::<CompiledTrait>(target.declaring_module(), target.name())
                .is_some(),
            "{target:?}: `{}` declares no trait `{}`",
            target.declaring_module(),
            target.name()
        );
    }
}

/// Output conformance over the real prelude lattice (`Output : Sink`,
/// `Input : Source`): direct and transitive bounds conform; a supertrait, a
/// sibling and no bound do not.
#[test]
fn output_conformance_is_direct_or_transitive() {
    let m = user_module([trait_def("MyExport", &["Output"])]);
    let registry = trait_registry(&DefEnv::of_module(&m, load_stdlib()));

    assert!(registry.conforms(&bounds(&["Output"]), StdlibTrait::Output));
    assert!(
        registry.conforms(&bounds(&["MyExport"]), StdlibTrait::Output),
        "a user `trait MyExport : Output` must conform to Output"
    );
    assert!(
        !registry.conforms(&bounds(&["Sink"]), StdlibTrait::Output),
        "Sink is a supertrait of Output, not Output"
    );
    assert!(
        !registry.conforms(&bounds(&["Input"]), StdlibTrait::Output),
        "Input refines Source, never Output"
    );
    assert!(!registry.conforms(&[], StdlibTrait::Output));
}

/// The BOM targets over the real std.io lattice: `Costed : Buy`, and each of
/// Discard and Input conforms to itself alone.
#[test]
fn lifecycle_conformance_over_the_std_io_lattice() {
    let m = user_module([]);
    let registry = trait_registry(&DefEnv::of_module(&m, load_stdlib()));

    assert!(
        registry.conforms(&bounds(&["Costed"]), StdlibTrait::Buy),
        "the prelude's `Costed : Buy` must conform to Buy"
    );
    assert!(registry.conforms(&bounds(&["Discard"]), StdlibTrait::Discard));
    assert!(registry.conforms(&bounds(&["Input"]), StdlibTrait::Input));

    assert!(
        !registry.conforms(&bounds(&["Discard"]), StdlibTrait::Buy),
        "Discard is not Buy"
    );
    assert!(
        !registry.conforms(&bounds(&["Input"]), StdlibTrait::Buy),
        "Input is not Buy"
    );
    for target in StdlibTrait::ALL {
        assert!(
            !registry.conforms(&[], target),
            "empty bounds conform to nothing, including {target:?}"
        );
    }
}

/// A refinement cycle terminates: `false` when it never reaches the target,
/// `true` when a member also refines it, and a cycle member stays reachable.
#[test]
fn refinement_cycle_terminates() {
    let cyclic = user_module([trait_def("A", &["B"]), trait_def("B", &["A"])]);
    let registry = trait_registry(&DefEnv::of_module(&cyclic, load_stdlib()));
    assert!(
        !registry.conforms(&bounds(&["A"]), StdlibTrait::Output),
        "an A⇄B cycle that never reaches Output must return false"
    );
    assert!(
        satisfies_trait_bound(&bounds(&["A"]), "B", &registry.into_by_name()),
        "the cycle member B is reachable from A"
    );

    let cyclic_with_output =
        user_module([trait_def("A", &["B"]), trait_def("B", &["A", "Output"])]);
    let registry = trait_registry(&DefEnv::of_module(&cyclic_with_output, load_stdlib()));
    assert!(
        registry.conforms(&bounds(&["A"]), StdlibTrait::Output),
        "a cycle that also refines Output (B : A + Output) must conform"
    );
}

/// An evaluated instance of `type_name` with no fields.
fn instance(type_name: &str) -> Value {
    Value::StructureInstance(Box::new(StructureInstanceData {
        type_id: StructureTypeId(0),
        type_name: type_name.to_string(),
        version: 0,
        fields: PersistentMap::default(),
    }))
}

/// `Widget` holding a `bolt : Bolt` sub, where `Bolt` is bounded by `Buy`;
/// with `local_buy`, the module also declares its own `trait Buy`.
fn widget_with_bolt(local_buy: bool) -> CompiledModule {
    let builder = CompiledModuleBuilder::new(ModulePath::single("user"));
    let builder = if local_buy {
        builder.trait_def(trait_def("Buy", &[]))
    } else {
        builder
    };
    builder
        .template(
            TopologyTemplateBuilder::new("Bolt")
                .trait_bound("Buy")
                .build(),
        )
        .template(
            TopologyTemplateBuilder::new("Widget")
                .sub_component("bolt", "Bolt", Vec::new())
                .build(),
        )
        .build()
}

/// B9 at the BOM: a sub bounded by a module-local `trait Buy` is not a
/// purchased line.
#[test]
fn bom_does_not_buy_a_module_local_buy() {
    let engine = make_simple_engine();
    let mut values = ValueMap::new();
    values.insert(ValueCellId::new("Widget", "bolt"), instance("Bolt"));

    let shadowed = engine.build_bom_report(&widget_with_bolt(true), &values);
    assert!(
        shadowed.lines.is_empty(),
        "a module-local `trait Buy` must not make a BOM line: {:?}",
        shadowed.lines
    );

    let stdlib = engine.build_bom_report(&widget_with_bolt(false), &values);
    assert_eq!(
        stdlib.lines.len(),
        1,
        "control: a sub bounded by the stdlib Buy is one BOM line"
    );
    assert!(
        stdlib.lines[0].undetermined,
        "control: a fieldless Bolt's line has an undetermined cost"
    );
}

/// `Part` with a `tol : MyTol` param, where `MyTol` is bounded by
/// `GeometricTolerance`; with `local_tolerance`, the module also declares its
/// own `trait GeometricTolerance`.
fn part_with_tolerance(local_tolerance: bool) -> CompiledModule {
    let builder = CompiledModuleBuilder::new(ModulePath::single("user"));
    let builder = if local_tolerance {
        builder.trait_def(trait_def("GeometricTolerance", &[]))
    } else {
        builder
    };
    builder
        .template(
            TopologyTemplateBuilder::new("MyTol")
                .trait_bound("GeometricTolerance")
                .build(),
        )
        .template(
            TopologyTemplateBuilder::new("Part")
                .param("Part", "tol", Type::StructureRef("MyTol".into()), None)
                .build(),
        )
        .build()
}

/// B9 at GD&T enumeration: an instance bounded by a module-local
/// `trait GeometricTolerance` is not a callout.
#[test]
fn gdt_enumeration_ignores_a_module_local_geometric_tolerance() {
    let engine = make_simple_engine();
    let mut values = ValueMap::new();
    values.insert(ValueCellId::new("Part", "tol"), instance("MyTol"));

    let shadowed = engine.enumerate_gdt_callouts(&part_with_tolerance(true), &values);
    assert!(
        shadowed.is_empty(),
        "a module-local `trait GeometricTolerance` must not make a GD&T callout"
    );

    let stdlib = engine.enumerate_gdt_callouts(&part_with_tolerance(false), &values);
    assert_eq!(
        stdlib.len(),
        1,
        "control: an instance bounded by the stdlib GeometricTolerance is one callout"
    );
}
