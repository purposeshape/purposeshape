//! Which positions lower `Foo(..)` as a structure constructor, compiled
//! through the public entry (task #11488, PRD cross-module-lexical-scoping
//! C-E5). Each scope's constructor role reads the env its writer hands it;
//! these pins hold the per-position answer the existing compile gives.
//!
//! A free fn body constructs a structure declared above it and draws
//! `StructureDeclaredAfterFunction` for one declared below: pinned by
//! harness_structure_declarations/same_module_structure_ctor_compile.rs
//! (`make_widget_body_is_structure_instance_ctor`,
//! `fn_body_ctor_of_later_declared_structure_reports_ordering_error`).

use reify_compiler::{CompiledModule, EntityKind, TopologyTemplate};
use reify_ir::{CompiledExpr, CompiledExprKind};
use reify_test_support::check_faithful::{FaithfulCheck, check_source_as};

fn template<'m>(module: &'m CompiledModule, name: &str) -> &'m TopologyTemplate {
    module
        .templates
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no template named {name}"))
}

fn cell_default<'m>(module: &'m CompiledModule, entity: &str, cell: &str) -> &'m CompiledExpr {
    template(module, entity)
        .value_cells
        .iter()
        .find(|c| c.id.member == cell)
        .unwrap_or_else(|| panic!("{entity} has no cell {cell}"))
        .default_expr
        .as_ref()
        .unwrap_or_else(|| panic!("{entity}.{cell} has no default"))
}

/// The structure `expr` constructs, if it is a constructor.
fn constructed(expr: &CompiledExpr) -> Option<&str> {
    match &expr.kind {
        CompiledExprKind::StructureInstanceCtor { type_name, .. } => Some(type_name),
        _ => None,
    }
}

/// `source` through `reify check`'s front end, as the lone file
/// `constructor_role.ri`.
fn check(source: &str) -> FaithfulCheck {
    check_source_as("constructor_role", source)
}

fn errors(check: &FaithfulCheck) -> Vec<String> {
    check
        .errors()
        .into_iter()
        .map(|d| d.message.clone())
        .collect()
}

/// (a) An entity's `let` constructs a same-module structure declared above
/// it, and a prelude structure.
#[test]
fn an_entity_let_constructs_a_structure_above_it_and_a_prelude_structure() {
    let checked = check(
        r#"
import std.prelude
import std.materials.mechanical

structure def Widget { param w : Length = 1mm }
structure def Host {
    let a = Widget()
    let m = Material(name: "steel", density: 7850kg/m^3, youngs_modulus: 200GPa)
}
"#,
    );
    let module = checked.entry();
    assert_eq!(errors(&checked), Vec::<String>::new());
    assert_eq!(
        constructed(cell_default(module, "Host", "a")),
        Some("Widget")
    );
    assert_eq!(
        constructed(cell_default(module, "Host", "m")),
        Some("Material")
    );
}

/// (c) An ambient `default` at file scope constructs a prelude structure,
/// which the consumer's unfilled member is injected with.
#[test]
fn a_file_scope_ambient_default_constructs_a_prelude_structure() {
    let checked = check(
        r#"
import std.prelude
import std.materials.mechanical
import std.structural.physical

default Material = Material(name: "steel", density: 7850kg/m^3, youngs_modulus: 200GPa)

structure def Bracket : Physical {
    param geometry : Solid = box(10mm, 20mm, 30mm)
}
"#,
    );
    let module = checked.entry();
    assert_eq!(errors(&checked), Vec::<String>::new());
    assert_eq!(
        constructed(cell_default(module, "Bracket", "material")),
        Some("Material")
    );
}

/// (d) A purpose body lowers the module's own structure as a constructor, and
/// not a structure only the prelude declares: a purpose scope binds every
/// template of its module and no prelude one.
#[test]
fn a_purpose_body_constructs_its_modules_structure_and_no_prelude_one() {
    let checked = check(
        r#"
import std.prelude
import std.materials.mechanical

structure def Widget { param w : Length = 1mm }
purpose p(s : Structure) {
    let own = Widget()
    let prelude_only = Material(name: "steel", density: 7850kg/m^3, youngs_modulus: 200GPa)
}
"#,
    );
    let module = checked.entry();
    let purpose = module
        .compiled_purposes
        .iter()
        .find(|p| p.name == "p")
        .expect("purpose p is compiled");
    let let_expr = |name: &str| {
        &purpose
            .lets
            .iter()
            .find(|l| l.name == name)
            .unwrap_or_else(|| panic!("purpose p has no let {name}"))
            .expr
    };
    assert_eq!(constructed(let_expr("own")), Some("Widget"));
    assert_eq!(constructed(let_expr("prelude_only")), None);
}

/// The `let` named `name` in the body of the compiled function `function`.
fn fn_let<'m>(module: &'m CompiledModule, function: &str, name: &str) -> &'m CompiledExpr {
    let compiled = module
        .functions
        .iter()
        .find(|f| f.name == function)
        .unwrap_or_else(|| {
            panic!(
                "no {function}; functions: {:?}",
                module.functions.iter().map(|f| &f.name).collect::<Vec<_>>()
            )
        });
    &compiled
        .body
        .let_bindings
        .iter()
        .find(|(bound, _)| bound == name)
        .unwrap_or_else(|| panic!("{function} binds no {name}"))
        .1
}

/// (e) A trait-static fn body does not lower a structure call as a
/// constructor (esc-5371-12): its scope binds no constructor. The same call
/// in a free fn of the same module constructs, so `Widget` is a structure
/// that position could construct.
#[test]
fn a_trait_static_fn_body_does_not_construct() {
    let checked = check(
        r#"
structure Widget { let w: Length = 1mm }
trait Maker { fn build() -> Real { let x = Widget(w: 2mm); 1.0 } }
pub fn make() -> Real { let x = Widget(w: 2mm); 1.0 }
"#,
    );
    let module = checked.entry();
    assert_eq!(
        template(module, "Widget").entity_kind,
        EntityKind::Structure,
        "NON-VACUITY: Widget compiles as a structure template"
    );
    let made = fn_let(module, "make", "x");
    assert_eq!(
        constructed(made),
        Some("Widget"),
        "NON-VACUITY: a free fn body constructs Widget; got {:?}",
        made.kind
    );
    let x = fn_let(module, "Maker::build", "x");
    assert_eq!(constructed(x), None, "got {:?}", x.kind);
}
