//! The strict (NS-V1) program compile that `reify check` runs on a file: it
//! follows the entry's user and `std.*` imports under the host cfg, checks the
//! module header against the file's location, and re-homes import diagnostics
//! onto the entry. The one difference from `reify check` is the constraint
//! checker: every constraint is Indeterminate, as at compile time.
//!
//! [`compile_as_check`] is the one derivation of `reify check`'s front end
//! (reify-cli `parse_and_compile_program`); this module and the check-faithful
//! rung (`crate::check_faithful`) both compile through it and differ only in
//! the checker they pass and the shape they report parse errors in.

use std::path::Path;

use reify_ast::ParseError;
use reify_compiler::cfg::CfgSet;
use reify_compiler::parse_with_stdlib;
use reify_compiler::program::{self, CompiledProgram};
use reify_core::ModulePath;
use reify_ir::{ConstraintChecker, Satisfaction};

use crate::mocks::MockConstraintChecker;

/// `reify check`'s front end on `source` as the file at `path`: parse with the
/// stdlib's names under the module path the file stem names (`unnamed` for a
/// stem that is not UTF-8, as the CLI does), stop at the parse errors if there
/// are any, otherwise run the strict program compile with user imports
/// resolved from `path`'s directory, the host cfg (the CLI's default with no
/// `--cfg`) and `checker`.
pub(crate) fn compile_as_check(
    path: &Path,
    source: &str,
    checker: &dyn ConstraintChecker,
) -> Result<CompiledProgram, Vec<ParseError>> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unnamed");
    let parsed = parse_with_stdlib(source, ModulePath::single(stem));
    if !parsed.errors.is_empty() {
        return Err(parsed.errors);
    }
    Ok(program::compile_program_with_parsed_entry(
        path,
        source,
        &parsed,
        &program::entry_dir_resolver(path),
        &CfgSet::host_default(),
        checker,
    ))
}

/// BOOTSTRAP RUNG, deliberately unfaithful to `reify check` (axis 1): a stub
/// (Indeterminate) compile-time constraint checker, not `reify check`'s
/// `SimpleConstraintChecker` (it is otherwise `reify check`'s strict program
/// compile). Prefer the check-faithful rung (`check_faithful::check_source_as`
/// / `check_file`); the rung ratchet (`crate::rung_ratchet`) holds this rung's
/// call sites to its ledger.
///
/// Compile `source` as if it were the file at `path`. A source that does not
/// parse is `Err` with its parse error messages.
pub fn bootstrap_compile_entry_source(path: &Path, source: &str) -> Result<CompiledProgram, Vec<String>> {
    compile_as_check(
        path,
        source,
        &MockConstraintChecker::new().with_default(Satisfaction::Indeterminate),
    )
    .map_err(|errors| errors.into_iter().map(|e| e.message).collect())
}

/// BOOTSTRAP RUNG, deliberately unfaithful to `reify check` (axis 1): a stub
/// (Indeterminate) compile-time constraint checker, not `reify check`'s
/// `SimpleConstraintChecker` (it is otherwise `reify check`'s strict program
/// compile). Prefer the check-faithful rung (`check_faithful::check_source_as`
/// / `check_file`); the rung ratchet (`crate::rung_ratchet`) holds this rung's
/// call sites to its ledger.
///
/// [`bootstrap_compile_entry_source`] over the file's own contents.
pub fn bootstrap_compile_entry_file(path: &Path) -> Result<CompiledProgram, Vec<String>> {
    let source = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("strict_compile: cannot read '{}': {e}", path.display()));
    bootstrap_compile_entry_source(path, &source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp_dirs::prefixed_tempdir;
    use reify_core::{Diagnostic, DiagnosticCode, Severity};

    const PRODUCER: &str = "\
module producer

pub structure def Pulley {
    param width : Length = 10mm
}
";

    const CONSUMER: &str = "\
module consumer

import producer

structure def Rig {
    sub p = Pulley()
}
";

    /// `module plate`, whose GPa is a name of the generated std.si_units and no
    /// builtin unit, preceded by `header`.
    fn plate_source(header: &str) -> String {
        format!(
            "module plate\n\n{header}structure def Plate {{\n    param e : Pressure = 200GPa\n}}\n"
        )
    }

    fn errors(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
        diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect()
    }

    fn has_code(diagnostics: &[Diagnostic], code: DiagnosticCode) -> bool {
        diagnostics.iter().any(|d| d.code == Some(code))
    }

    #[test]
    fn a_user_import_resolves_to_the_sibling_file_of_the_entry() {
        let dir = prefixed_tempdir("strict-compile-sibling-");
        let consumer = dir.path().join("consumer.ri");
        std::fs::write(&consumer, CONSUMER).expect("write consumer.ri");

        let alone = bootstrap_compile_entry_file(&consumer).expect("consumer.ri parses");
        assert!(
            !errors(&alone.entry().diagnostics).is_empty(),
            "with no producer.ri beside it, `import producer` must not resolve"
        );

        std::fs::write(dir.path().join("producer.ri"), PRODUCER).expect("write producer.ri");
        let program = bootstrap_compile_entry_file(&consumer).expect("consumer.ri parses");
        let errors = errors(&program.entry().diagnostics);
        assert!(
            errors.is_empty(),
            "the sibling producer.ri must supply Pulley, got: {errors:?}"
        );
    }

    #[test]
    fn a_module_line_naming_another_location_draws_module_path_mismatch() {
        let dir = prefixed_tempdir("strict-compile-header-");
        let path = dir.path().join("actual.ri");
        let body = "structure def S {\n    param w : Length = 1mm\n}\n";

        let matching = bootstrap_compile_entry_source(&path, &format!("module actual\n\n{body}"))
            .expect("the matching source parses");
        assert!(
            !has_code(
                &matching.entry().diagnostics,
                DiagnosticCode::ModulePathMismatch
            ),
            "`module actual` in actual.ri matches its location, got: {:?}",
            matching.entry().diagnostics
        );

        let mismatched = bootstrap_compile_entry_source(&path, &format!("module wrong.path\n\n{body}"))
            .expect("the mismatched source parses");
        assert!(
            has_code(
                &mismatched.entry().diagnostics,
                DiagnosticCode::ModulePathMismatch
            ),
            "`module wrong.path` in actual.ri must draw E_MODULE_PATH_MISMATCH, got: {:?}",
            mismatched.entry().diagnostics
        );
    }

    #[test]
    fn a_source_that_does_not_parse_is_err_with_its_parse_messages() {
        let dir = prefixed_tempdir("strict-compile-parse-");
        let messages = bootstrap_compile_entry_source(&dir.path().join("broken.ri"), "structure def {")
            .expect_err("an unparsable source must be Err");
        assert!(
            messages.iter().any(|message| !message.is_empty()),
            "the Err must carry the parse error messages, got: {messages:?}"
        );
    }

    #[test]
    fn a_std_name_resolves_only_through_its_import() {
        let dir = prefixed_tempdir("strict-compile-std-");
        let path = dir.path().join("plate.ri");

        let bare = bootstrap_compile_entry_source(&path, &plate_source("")).expect("the bare plate parses");
        let fixits: Vec<&Diagnostic> = bare
            .entry()
            .diagnostics
            .iter()
            .filter(|d| d.code == Some(DiagnosticCode::StdNameNotImported))
            .collect();
        assert!(
            fixits
                .iter()
                .any(|d| d.candidates.iter().any(|c| c == "std.si_units")),
            "GPa with no import must draw E_STD_NAME_NOT_IMPORTED offering std.si_units, got: {:?}",
            bare.entry().diagnostics
        );

        let imported = bootstrap_compile_entry_source(&path, &plate_source("import std.si_units\n\n"))
            .expect("the importing plate parses");
        let errors = errors(&imported.entry().diagnostics);
        assert!(
            errors.is_empty(),
            "`import std.si_units` must make GPa visible, got: {errors:?}"
        );
    }

    #[test]
    fn an_imported_modules_errors_are_rehomed_onto_the_entry() {
        let dir = prefixed_tempdir("strict-compile-rehome-");
        let producer = PRODUCER.replace("10mm", "10mm\n    param e : Pressure = 200GPa");
        std::fs::write(dir.path().join("producer.ri"), producer).expect("write producer.ri");

        let program = bootstrap_compile_entry_source(&dir.path().join("consumer.ri"), CONSUMER)
            .expect("consumer.ri parses");
        let rehomed: Vec<&Diagnostic> = program.rehomed_from("producer").collect();
        assert!(
            rehomed.iter().any(|d| d.severity == Severity::Error
                && d.code == Some(DiagnosticCode::StdNameNotImported)),
            "producer.ri's unimported GPa must reach the entry as a re-homed Error, got: \
             {rehomed:?}"
        );
    }
}
