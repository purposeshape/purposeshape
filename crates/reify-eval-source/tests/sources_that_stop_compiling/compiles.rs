//! The two compiles of one file, each under a panic guard on a thread of its
//! own with a large stack.
//!
//! The existing compile is judged under the cfg and checker the second
//! output's own resolver compile uses: `CfgSet::default()`, the entry
//! directory's resolver, and every constraint indeterminate.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use reify_ast::ParsedModule;
use reify_compiler::cfg::CfgSet;
use reify_compiler::parse_with_stdlib;
use reify_compiler::stdlib_loader::load_stdlib;
use reify_compiler::program::{self, CompiledProgram};
use reify_compiler::TopologyTemplate;
use reify_core::{ModulePath, Severity};
use reify_eval_source::{SourceOutput, SourceRefusal, compile_entry};
use reify_ir::Satisfaction;
use reify_test_support::MockConstraintChecker;

const STACK_BYTES: usize = 256 * 1024 * 1024;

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

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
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

/// The file at `path`, whose text is `text`, parsed as the existing compile
/// parses an entry.
pub fn parse(path: &Path, text: &str) -> ParsedModule {
    parse_with_stdlib(text, ModulePath::single(module_name(path)))
}

fn existing_unguarded(path: &Path, text: &str) -> Existing {
    let parsed = parse(path, text);
    if !parsed.errors.is_empty() {
        return Existing::NotParsed;
    }
    let checker = MockConstraintChecker::new().with_default(Satisfaction::Indeterminate);
    let program = program::compile_program_with_parsed_entry(
        path,
        text,
        &parsed,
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

/// The entry module's name, as the existing compile names a file.
fn module_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("main")
        .to_owned()
}

/// The second output of the file at `path`, whose text is `text`.
pub fn second(path: &Path, text: &str) -> Guarded<Result<SourceOutput, SourceRefusal>> {
    let path: PathBuf = path.to_path_buf();
    let text = text.to_owned();
    guarded(move || compile_entry(&path, &text))
}

/// The member names of the definition `written_type` names: a value cell, a
/// sub or a port, under a guard or not. It is sought in `program`'s entry,
/// then each module the entry imports, then the standard library; with no
/// program, in the standard library alone.
pub fn declared_names(
    program: Option<&CompiledProgram>,
    written_type: &str,
) -> Option<BTreeSet<String>> {
    let entry = program.into_iter().map(|program| program.entry());
    let imports = program
        .into_iter()
        .flat_map(|program| program.imports.iter().map(|unit| &unit.module));
    let template = entry
        .chain(imports)
        .chain(load_stdlib())
        .flat_map(|module| &module.templates)
        .find(|template| template.name == written_type)?;
    Some(member_names(template))
}

fn member_names(template: &TopologyTemplate) -> BTreeSet<String> {
    let guarded = template
        .guarded_groups
        .iter()
        .flat_map(|group| group.members.iter().chain(&group.else_members));
    template
        .value_cells
        .iter()
        .chain(guarded)
        .map(|cell| cell.id.member.clone())
        .chain(template.sub_components.iter().map(|sub| sub.name.clone()))
        .chain(template.ports.iter().map(|port| port.name.clone()))
        .collect()
}
