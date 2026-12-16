//! The check-faithful rung: compile a source exactly as `reify check`'s front
//! end does, and report every diagnostic it raises, tagged with the phase that
//! raised it (PRD `docs/prds/v0_6/spec-conformance-suite.md` §8.6).
//!
//! This is the faithful default for a test that asks "what does `reify check`
//! say about this source". It closes the four axes on which the bootstrap
//! rungs (`bootstrap_compile_source` and kin) are deliberately unfaithful to the binary:
//!
//! 1. **The constraint checker.** Constraints are judged by the real
//!    `reify_constraints::SimpleConstraintChecker` that reify-cli injects, not
//!    a stub that answers Indeterminate.
//! 2. **The prelude and the compile regime.** The source goes through the
//!    strict program compile (`reify_compiler::program`), which follows its
//!    `std.*` and user imports, applies NS-V1 visibility and NS-V2 fix-its and
//!    rejects a stdlib shadow — not an empty prelude, and not the ambient
//!    whole-stdlib compile.
//! 3. **Module identity.** The module path is the file stem, and the module
//!    header is checked against it, not a hardcoded `test`.
//! 4. **Constraint verdicts by default.** Nothing defaults to Satisfied, as
//!    `MockConstraintChecker::new()` does.
//!
//! The front end is one derivation, `strict_compile::compile_as_check`, shared
//! with [`crate::strict_compile`], whose only difference is its Indeterminate
//! checker.
//!
//! # What it does not produce
//!
//! `reify check` goes on to evaluate the compiled program (its engine runs the
//! solver and the compute trampolines). This rung stops after compiling, so it
//! reports no eval-phase diagnostic: the shared engine constructor that would
//! let a test build `reify check`'s engine is DCI α #6773.

use std::path::Path;

use reify_ast::ParseError;
use reify_compiler::CompiledModule;
use reify_compiler::program::CompiledProgram;
use reify_constraints::SimpleConstraintChecker;
use reify_core::{Diagnostic, DiagnosticLabel, Severity};

use crate::strict_compile::compile_as_check;
use crate::temp_dirs::prefixed_tempdir;

/// Which stage of `reify check`'s front end raised a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FaithfulPhase {
    /// Parsing. A source with a parse error is not compiled.
    Parse,
    /// The strict program compile.
    Check,
}

/// One diagnostic and the phase that raised it.
#[derive(Debug, Clone)]
pub struct PhasedDiagnostic {
    pub phase: FaithfulPhase,
    pub diagnostic: Diagnostic,
}

/// What `reify check`'s front end reports for one source.
#[derive(Debug, Clone)]
pub struct FaithfulCheck {
    /// Every diagnostic, in the order `reify check` raises them: the parse
    /// errors, or else the compiled entry's diagnostics (its own, then the
    /// ones re-homed from its imports). Never truncated.
    pub diagnostics: Vec<PhasedDiagnostic>,
    /// The compiled program, or `None` when the source did not parse.
    pub program: Option<CompiledProgram>,
}

impl FaithfulCheck {
    /// Every `Severity::Error` diagnostic, of either phase, in order.
    pub fn errors(&self) -> Vec<&Diagnostic> {
        self.diagnostics
            .iter()
            .map(|d| &d.diagnostic)
            .filter(|d| d.severity == Severity::Error)
            .collect()
    }

    /// The compiled entry module.
    ///
    /// # Panics
    /// Panics, at the caller's location, naming the parse errors when the
    /// source did not parse.
    #[track_caller]
    pub fn entry(&self) -> &CompiledModule {
        match &self.program {
            Some(program) => program.entry(),
            None => panic!(
                "check_faithful: the source did not parse, so nothing was compiled: {:?}",
                self.diagnostics
            ),
        }
    }
}

/// Check `source` as the lone file `<module_name>.ri`, in a directory holding
/// no other module: a `std.*` import resolves, a user import does not.
pub fn check_source_as(module_name: &str, source: &str) -> FaithfulCheck {
    let dir = prefixed_tempdir("check-faithful-");
    let path = dir.path().join(format!("{module_name}.ri"));
    std::fs::write(&path, source)
        .unwrap_or_else(|e| panic!("check_faithful: cannot write '{}': {e}", path.display()));
    check_at(&path, source)
}

/// Check the file at `path`, at its own path: exactly `reify check <path>`'s
/// front end, so its user imports resolve from its own directory.
///
/// # Panics
/// Panics when the file cannot be read.
#[track_caller]
pub fn check_file(path: &Path) -> FaithfulCheck {
    let source = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("check_faithful: cannot read '{}': {e}", path.display()));
    check_at(path, &source)
}

fn check_at(path: &Path, source: &str) -> FaithfulCheck {
    match compile_as_check(path, source, &SimpleConstraintChecker) {
        Err(parse_errors) => FaithfulCheck {
            diagnostics: parse_errors.iter().map(parse_diagnostic).collect(),
            program: None,
        },
        Ok(program) => FaithfulCheck {
            diagnostics: program
                .entry()
                .diagnostics
                .iter()
                .map(|d| PhasedDiagnostic {
                    phase: FaithfulPhase::Check,
                    diagnostic: d.clone(),
                })
                .collect(),
            program: Some(program),
        },
    }
}

/// A parse error as the Error diagnostic the compiler forwards it as
/// (reify-compiler `compile_builder::pre_pass::forward_parse_errors`), with
/// the code its kind is reported under.
fn parse_diagnostic(error: &ParseError) -> PhasedDiagnostic {
    PhasedDiagnostic {
        phase: FaithfulPhase::Parse,
        diagnostic: Diagnostic::error(format!("parse error: {}", error.message))
            .with_code(error.kind.diagnostic_code())
            .with_label(DiagnosticLabel::new(error.span, "parse error")),
    }
}
