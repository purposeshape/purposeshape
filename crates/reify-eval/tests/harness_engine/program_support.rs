//! Compiling a multi-module program from source written into a directory.

use std::fs;
use std::path::Path;

use reify_compiler::cfg::CfgSet;
use reify_compiler::module_dag::ModuleResolver;
use reify_compiler::program::{CompiledProgram, compile_program};
use reify_ir::Satisfaction;
use reify_test_support::mocks::MockConstraintChecker;

/// Writes each `(stem, source)` of `modules` to `dir/<stem>.ri` and
/// `main_src` to `dir/main.ri`, then compiles `main.ri` as the entry, with
/// `dir` as the project root and every constraint check indeterminate.
pub(crate) fn compile_in(dir: &Path, modules: &[(&str, &str)], main_src: &str) -> CompiledProgram {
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
