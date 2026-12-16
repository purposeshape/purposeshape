//! Which of a program's second-output errors belong to one file's own text.
//!
//! A diagnostic's spans name no module, and the second output reports every
//! module of a program, and the standard library's own errors, in one list.
//! A file's own errors are the program's errors with two multisets removed:
//! the standard library's (the errors of an empty entry), and the own errors
//! of each user module the program imports, each compiled as an entry of its
//! own. An error raised in an imported module's text only within this
//! program stays with the entry.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use reify_compiler::program::CompiledProgram;
use reify_core::{Diagnostic, DiagnosticCode, Severity};
use reify_eval_source::SourceOutput;

use crate::compiles::{self, Existing, Guarded};
use crate::lines::line_of;

/// One error of the second output that belongs to a file's own text.
#[derive(Debug, Clone)]
pub struct Refusal {
    pub code: Option<DiagnosticCode>,
    /// 1-based, of the first label's start; `None` with no label in the text.
    pub line: Option<usize>,
    pub message: String,
}

impl Refusal {
    fn of(diagnostic: &Diagnostic, text: &str) -> Self {
        Self {
            code: diagnostic.code,
            line: diagnostic
                .labels
                .first()
                .and_then(|label| line_of(text, label.span.start as usize)),
            message: diagnostic.message.clone(),
        }
    }
}

/// What tells two diagnostics apart for subtraction.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    code: Option<DiagnosticCode>,
    severity: Severity,
    message: String,
    spans: Vec<(u32, u32)>,
}

impl Key {
    fn of(diagnostic: &Diagnostic) -> Self {
        Self {
            code: diagnostic.code,
            severity: diagnostic.severity,
            message: diagnostic.message.clone(),
            spans: diagnostic
                .labels
                .iter()
                .map(|label| (label.span.start, label.span.end))
                .collect(),
        }
    }
}

/// The own errors of each module compiled so far, memoized by canonical path,
/// and the standard library's errors.
pub struct Attribution {
    baseline: Vec<Diagnostic>,
    modules: HashMap<PathBuf, Vec<Key>>,
}

impl Attribution {
    /// The standard library's errors are those of an empty entry. With no
    /// second output of an empty entry there is no baseline, and no sweep.
    pub fn new() -> Self {
        let baseline = match compiles::second(Path::new("empty.ri"), "") {
            Guarded::Returned(Ok(output)) => errors(&output).cloned().collect(),
            Guarded::Returned(Err(refusal)) => {
                panic!("the second output refuses an empty entry: {refusal:?}")
            }
            Guarded::Panicked(message) => {
                panic!("the second output of an empty entry panicked: {message}")
            }
        };
        Self {
            baseline,
            modules: HashMap::new(),
        }
    }

    /// The standard library's own errors, with no line: no span places one
    /// in a module.
    pub fn baseline_refusals(&self) -> Vec<Refusal> {
        self.baseline
            .iter()
            .map(|diagnostic| Refusal {
                code: diagnostic.code,
                line: None,
                message: diagnostic.message.clone(),
            })
            .collect()
    }

    /// The errors of `output`, the second output of a program whose existing
    /// compile is `program` (when it compiled), that belong to the entry's
    /// own text `text`.
    pub fn own(
        &mut self,
        output: &SourceOutput,
        program: Option<&CompiledProgram>,
        text: &str,
    ) -> Vec<Refusal> {
        self.own_diagnostics(output, program)
            .iter()
            .map(|diagnostic| Refusal::of(diagnostic, text))
            .collect()
    }

    fn own_diagnostics<'o>(
        &mut self,
        output: &'o SourceOutput,
        program: Option<&CompiledProgram>,
    ) -> Vec<&'o Diagnostic> {
        let mut elsewhere: HashMap<Key, usize> = HashMap::new();
        for diagnostic in &self.baseline {
            *elsewhere.entry(Key::of(diagnostic)).or_default() += 1;
        }
        for import in program.map(imported_modules).unwrap_or_default() {
            for key in self.module_own(&import.0, &import.1) {
                *elsewhere.entry(key).or_default() += 1;
            }
        }
        errors(output)
            .filter(|diagnostic| match elsewhere.get_mut(&Key::of(diagnostic)) {
                Some(count) if *count > 0 => {
                    *count -= 1;
                    false
                }
                _ => true,
            })
            .collect()
    }

    /// The own errors of the user module at `path`, whose text is `text`,
    /// compiled as an entry. When its second output refuses or panics it has
    /// none: nothing is subtracted, so its errors stay listed on the entry.
    fn module_own(&mut self, path: &Path, text: &str) -> Vec<Key> {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if let Some(own) = self.modules.get(&canonical) {
            return own.clone();
        }
        // A placeholder, so an import cycle ends here.
        self.modules.insert(canonical.clone(), Vec::new());
        let program = match compiles::existing(path, text) {
            Guarded::Returned(Existing::Compiled { program, .. }) => Some(program),
            Guarded::Returned(Existing::NotParsed) | Guarded::Panicked(_) => None,
        };
        let own: Vec<Key> = match compiles::second(path, text) {
            Guarded::Returned(Ok(output)) => self
                .own_diagnostics(&output, program.as_deref())
                .into_iter()
                .map(Key::of)
                .collect(),
            Guarded::Returned(Err(_)) | Guarded::Panicked(_) => Vec::new(),
        };
        self.modules.insert(canonical, own.clone());
        own
    }
}

/// Every error of `output`.
fn errors(output: &SourceOutput) -> impl Iterator<Item = &Diagnostic> {
    output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
}

/// Each user module `program` compiled other than its entry: its file and
/// text.
fn imported_modules(program: &CompiledProgram) -> Vec<(PathBuf, String)> {
    let entry = program.entry().path.to_dotted();
    program
        .sources
        .iter()
        .filter(|source| source.module_key != entry)
        .map(|source| (source.path.clone(), source.source.clone()))
        .collect()
}
