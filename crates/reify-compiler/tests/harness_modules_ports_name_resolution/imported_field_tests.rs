//! A `field def` reached through an import: an importer's compile binds its
//! import tier's `pub` fields by name_env's rule, and keeps a non-`pub` one
//! out (spec §7; docs/prds/v0_6/cross-module-lexical-scoping.md §10 Q2).
//!
//! Each test compiles a REAL tempdir program through `compile_program`.

use std::fs;
use std::path::Path;

use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::ModuleResolver;
use reify_compiler::program::{CompiledProgram, compile_program};
use reify_compiler::{CompiledField, CompiledFieldSource, TopologyTemplate};
use reify_core::{Diagnostic, FIELD_ENTITY_PREFIX, Severity, Type, ValueCellId};
use reify_ir::{CompiledExprKind, Satisfaction};
use reify_test_support::mocks::MockConstraintChecker;

/// `pub fl : Real -> Real` (always 100) and a pub function, so `lib` has a
/// non-field export too.
const LIB_WITH_PUB_FIELD: &str = "module lib\n\
     pub field def fl : Real -> Real { source = analytical { |x| 100.0 } }\n\
     pub fn one() -> Real { 1.0 }\n";

/// Write `modules` (`(stem, source)`) and `main.ri` into `dir`, then compile
/// the program rooted at `main.ri`.
fn compile_in(dir: &Path, modules: &[(&str, &str)], main_src: &str) -> CompiledProgram {
    for (stem, src) in modules {
        fs::write(dir.join(format!("{stem}.ri")), src).unwrap();
    }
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

fn errors_of(program: &CompiledProgram) -> Vec<&Diagnostic> {
    program
        .entry()
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn template<'p>(program: &'p CompiledProgram, name: &str) -> &'p TopologyTemplate {
    program
        .entry()
        .templates
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("the entry declares template {name}"))
}

fn entry_field<'p>(program: &'p CompiledProgram, name: &str) -> &'p CompiledField {
    program
        .entry()
        .fields
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("the entry declares field {name}"))
}

fn field_cell(name: &str) -> ValueCellId {
    ValueCellId::new(FIELD_ENTITY_PREFIX, name)
}

#[test]
fn an_importer_names_a_direct_imports_pub_field() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_in(
        dir.path(),
        &[("lib", LIB_WITH_PUB_FIELD)],
        "module main\nimport lib\n\
         structure def Entry {\n    let ff = fl\n    let s = sample(fl, 2.0)\n}\n",
    );
    let errors = errors_of(&program);
    assert!(
        errors.is_empty(),
        "an imported pub field binds: {errors:#?}"
    );

    let ff = template(&program, "Entry")
        .value_cells
        .iter()
        .find(|cell| cell.id.member == "ff")
        .expect("Entry declares let ff");
    assert!(
        matches!(ff.cell_type, Type::Field { .. }),
        "ff is typed as a field, got {:?}",
        ff.cell_type
    );
    let default = ff.default_expr.as_ref().expect("ff has a default");
    assert!(
        matches!(&default.kind, CompiledExprKind::ValueRef(id) if *id == field_cell("fl")),
        "ff reads lib's field cell, got {:?}",
        default.kind
    );
}

#[test]
fn a_private_imported_field_stays_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_in(
        dir.path(),
        &[(
            "lib",
            "module lib\n\
             field def priv : Real -> Real { source = analytical { |x| 7.0 } }\n\
             pub fn one() -> Real { 1.0 }\n",
        )],
        "module main\nimport lib\nstructure def Entry {\n    let ff = priv\n}\n",
    );
    let errors = errors_of(&program);
    assert!(
        errors.iter().any(|d| d.message.contains("priv")),
        "a non-pub imported field is not bound: {errors:#?}"
    );
}

#[test]
fn a_field_re_exported_through_pub_import_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_in(
        dir.path(),
        &[
            ("lib", LIB_WITH_PUB_FIELD),
            ("mid", "module mid\npub import lib\n"),
        ],
        "module main\nimport mid\nstructure def Entry {\n    let ff = fl\n}\n",
    );
    let errors = errors_of(&program);
    assert!(
        errors.is_empty(),
        "a pub field re-exported through `pub import` binds: {errors:#?}"
    );
}

#[test]
fn an_importers_composed_field_captures_an_imported_field() {
    let dir = tempfile::tempdir().unwrap();
    let program = compile_in(
        dir.path(),
        &[("lib", LIB_WITH_PUB_FIELD)],
        "module main\nimport lib\n\
         field def g : Real -> Real { source = composed { |x| fl(x) * 2.0 } }\n",
    );
    let errors = errors_of(&program);
    assert!(errors.is_empty(), "the composed body binds fl: {errors:#?}");

    let CompiledFieldSource::Composed { expr } = &entry_field(&program, "g").source else {
        panic!("g is a composed field");
    };
    let CompiledExprKind::Lambda { captures, .. } = &expr.kind else {
        panic!("g's composed source is a lambda, got {:?}", expr.kind);
    };
    assert!(
        captures.contains(&field_cell("fl")),
        "g captures lib's field cell, got {captures:?}"
    );
}

#[test]
fn a_cross_module_field_composition_mismatch_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let lib = format!(
        "{LIB_WITH_PUB_FIELD}\
         pub field def fb : Real -> Bool {{ source = analytical {{ |x| x > 1.0 }} }}\n"
    );
    let program = compile_in(
        dir.path(),
        &[("lib", &lib)],
        "module main\nimport lib\n\
         field def g : Real -> Real { source = composed { |x| fl(fb(x)) } }\n",
    );
    let errors = errors_of(&program);
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("field composition type mismatch")),
        "fb's Bool codomain does not feed fl's Real domain: {errors:#?}"
    );
}
