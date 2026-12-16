//! The two compiles of one file, each under a panic guard on a thread of its
//! own with a large stack.
//!
//! The existing compile is judged under the cfg and checker the second
//! output's own resolver compile uses: `CfgSet::default()`, the entry
//! directory's resolver, and every constraint indeterminate.

use std::path::{Path, PathBuf};

use reify_ast::ParsedModule;
use reify_compiler::cfg::CfgSet;
use reify_compiler::parse_with_stdlib;
use reify_compiler::program::{self, CompiledProgram};
use reify_core::{ModulePath, Severity};
use reify_eval_source::{SourceOutput, SourceRefusal, compile_entry};
use reify_ir::Satisfaction;
use reify_test_support::MockConstraintChecker;

/// The stack of each thread a compile of a tracked source runs on.
pub const STACK_BYTES: usize = 256 * 1024 * 1024;

/// Which of the two compiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compile {
    Existing,
    Second,
}

/// What a compile returned, or the message it panicked with.
#[derive(Debug)]
pub enum Guarded<T> {
    Returned(T),
    Panicked(String),
}

/// `f`, run on a thread with a large stack, its panic caught.
pub fn guarded<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Guarded<T> {
    let thread = std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(f)
        .unwrap_or_else(|e| panic!("cannot spawn a compile thread: {e}"));
    match thread.join() {
        Ok(returned) => Guarded::Returned(returned),
        Err(payload) => Guarded::Panicked(panic_message(payload.as_ref())),
    }
}

/// The message a caught panic carried.
pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "a panic with no message".to_owned()
    }
}

/// What the existing compile makes of a file.
pub enum Existing {
    NotParsed,
    /// It compiled; `accepted` when the entry's diagnostics, the errors of
    /// its imports re-homed onto it included, hold no error.
    Compiled {
        program: Box<CompiledProgram>,
        accepted: bool,
    },
}

/// The existing compile of the file at `path`, whose text is `text`.
pub fn existing(path: &Path, text: &str) -> Guarded<Existing> {
    let path = path.to_path_buf();
    let text = text.to_owned();
    guarded(move || existing_unguarded(&path, &text))
}

/// `text` parsed as the existing compile parses an entry, read here only for
/// its errors and its syntax. The module path the existing compile gives an
/// entry is stored only as the parse's `path`, which nothing here reads.
pub fn parse(text: &str) -> ParsedModule {
    parse_with_stdlib(text, ModulePath::single("unread"))
}

fn existing_unguarded(path: &Path, text: &str) -> Existing {
    if !parse(text).errors.is_empty() {
        return Existing::NotParsed;
    }
    let checker = MockConstraintChecker::new().with_default(Satisfaction::Indeterminate);
    let program = program::compile_program(
        path,
        text,
        &program::entry_dir_resolver(path),
        &CfgSet::default(),
        &checker,
    );
    let accepted = !program
        .entry()
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error);
    Existing::Compiled {
        program: Box::new(program),
        accepted,
    }
}

/// The second output of the file at `path`, whose text is `text`.
pub fn second(path: &Path, text: &str) -> Guarded<Result<SourceOutput, SourceRefusal>> {
    let path: PathBuf = path.to_path_buf();
    let text = text.to_owned();
    guarded(move || compile_entry(&path, &text))
}
