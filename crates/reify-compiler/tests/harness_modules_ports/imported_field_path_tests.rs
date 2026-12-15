//! A relative imported-field `path` resolves against the directory of the
//! `.ri` file that declares it; an absolute path, or a module with no file,
//! keeps the path as written (task #10543).

use std::fs;
use std::path::{Path, PathBuf};

use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::{ModuleResolver, compile_project_with_entry_source_cfg};
use reify_compiler::program::{CompiledProgram, compile_detached_entry, compile_program};
use reify_compiler::{CompiledFieldSource, CompiledModule, parse_with_stdlib};
use reify_core::{ModulePath, Severity};
use reify_ir::Satisfaction;
use reify_test_support::mocks::MockConstraintChecker;

fn checker() -> MockConstraintChecker {
    MockConstraintChecker::new().with_default(Satisfaction::Indeterminate)
}

fn compile_at(entry_path: &Path, dir: &Path, source: &str) -> CompiledProgram {
    compile_program(
        entry_path,
        source,
        &ModuleResolver::new(dir, dir.join("stdlib")),
        &CfgSet::default(),
        &checker(),
    )
}

fn field_src(module_name: &str, path_literal: &str) -> String {
    let lit = path_literal.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "module {module_name}\nfield def fea_stress : Point3 -> Real {{\n    source = imported {{\n        path = \"{lit}\"\n        format = OpenVDB\n        grid = \"vonMises\"\n    }}\n}}\n"
    )
}

fn imported_path(module: &CompiledModule, field: &str) -> Option<String> {
    let compiled = module
        .fields
        .iter()
        .find(|f| f.name == field)
        .unwrap_or_else(|| panic!("no field '{field}' in module {:?}", module.path));
    match &compiled.source {
        CompiledFieldSource::Imported { path, .. } => path.clone(),
        other => panic!("field '{field}' is not Imported: {other:?}"),
    }
}

fn canonical_join(dir: &Path, relative: &str) -> String {
    fs::canonicalize(dir)
        .expect("canonicalize test dir")
        .join(relative)
        .to_str()
        .expect("utf-8 test dir")
        .to_owned()
}

fn assert_no_errors(module: &CompiledModule) {
    let errors: Vec<_> = module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| &d.message)
        .collect();
    assert!(
        errors.is_empty(),
        "unexpected Error diagnostics: {errors:?}"
    );
}

fn write(path: &Path, source: &str) -> PathBuf {
    fs::create_dir_all(path.parent().expect("fixture has a parent")).expect("create fixture dir");
    fs::write(path, source).expect("write fixture");
    path.to_path_buf()
}

#[test]
fn relative_imported_path_resolves_against_the_entry_files_directory() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = field_src("main", "fixtures/sample.vdb");
    let entry = write(&dir.path().join("main.ri"), &source);

    let program = compile_at(&entry, dir.path(), &source);

    let path = imported_path(program.entry(), "fea_stress").expect("path is set");
    assert_eq!(path, canonical_join(dir.path(), "fixtures/sample.vdb"));
    assert!(Path::new(&path).is_absolute(), "not absolute: {path}");
}

#[test]
fn imported_module_path_resolves_against_its_own_files_directory() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(
        &dir.path().join("parts/stress.ri"),
        &field_src("parts.stress", "data/s.vdb"),
    );
    let source = "module main\nimport parts.stress\n";
    let entry = write(&dir.path().join("main.ri"), source);

    let program = compile_at(&entry, dir.path(), source);

    assert_no_errors(program.entry());
    let unit = program
        .imports
        .iter()
        .find(|u| u.import_path == "parts.stress")
        .expect("parts.stress is an import unit");
    assert_eq!(
        imported_path(&unit.module, "fea_stress").as_deref(),
        Some(canonical_join(&dir.path().join("parts"), "data/s.vdb").as_str())
    );
}

#[test]
fn absolute_imported_path_is_left_unchanged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let absolute = std::path::absolute(elsewhere.path().join("x.vdb"))
        .expect("absolute")
        .to_str()
        .expect("utf-8 tempdir")
        .to_owned();
    let source = field_src("main", &absolute);
    let entry = write(&dir.path().join("main.ri"), &source);

    let program = compile_at(&entry, dir.path(), &source);

    assert_eq!(
        imported_path(program.entry(), "fea_stress").as_deref(),
        Some(absolute.as_str())
    );
}

#[test]
fn detached_entry_keeps_the_written_path() {
    let source = field_src("main", "fixtures/sample.vdb");
    let parsed = parse_with_stdlib(&source, ModulePath::single("main"));

    let program = compile_detached_entry(&parsed, &CfgSet::default(), &checker());

    assert_eq!(
        imported_path(program.entry(), "fea_stress").as_deref(),
        Some("fixtures/sample.vdb")
    );
}

#[test]
fn entry_path_spelling_does_not_change_the_resolved_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("sub")).expect("create sub/");
    let source = field_src("main", "fixtures/sample.vdb");
    let entry = write(&dir.path().join("main.ri"), &source);
    let spelled = dir.path().join("sub/../main.ri");

    let plain = compile_at(&entry, dir.path(), &source);
    let dotted = compile_at(&spelled, dir.path(), &source);

    assert_eq!(
        imported_path(plain.entry(), "fea_stress"),
        imported_path(dotted.entry(), "fea_stress")
    );
    assert_eq!(plain.entry().content_hash, dotted.entry().content_hash);
}

#[test]
fn bare_filename_entry_resolves_against_the_working_directory() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = field_src("main", "fixtures/sample.vdb");
    let cwd = std::env::current_dir().expect("current_dir");

    let program = compile_at(Path::new("main.ri"), dir.path(), &source);

    assert_eq!(
        imported_path(program.entry(), "fea_stress").as_deref(),
        Some(canonical_join(&cwd, "fixtures/sample.vdb").as_str())
    );
}

#[test]
fn entry_in_a_missing_directory_resolves_against_its_absolute_directory() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = field_src("main", "fixtures/sample.vdb");
    let missing = dir.path().join("missing");

    let program = compile_at(&missing.join("main.ri"), dir.path(), &source);

    let expected = std::path::absolute(&missing)
        .expect("absolute")
        .join("fixtures/sample.vdb")
        .to_str()
        .expect("utf-8 tempdir")
        .to_owned();
    assert_eq!(
        imported_path(program.entry(), "fea_stress").as_deref(),
        Some(expected.as_str())
    );
}

#[test]
fn compile_project_entry_resolves_against_the_entry_files_directory() {
    let dir = tempfile::tempdir().expect("tempdir");
    let source = field_src("main", "fixtures/sample.vdb");
    let entry = write(&dir.path().join("main.ri"), &source);

    let modules = compile_project_with_entry_source_cfg(
        &entry,
        &source,
        &ModuleResolver::new(dir.path(), dir.path().join("stdlib")),
        &CfgSet::default(),
    )
    .unwrap_or_else(|diags| panic!("compile_project failed: {diags:?}"));

    let entry_module = modules
        .iter()
        .find(|m| m.path == ModulePath::single("main"))
        .expect("the entry module is compiled");
    assert_eq!(
        imported_path(entry_module, "fea_stress").as_deref(),
        Some(canonical_join(dir.path(), "fixtures/sample.vdb").as_str())
    );
}
