//! What a host scenario (docs/prds/instances-on-the-core.md section 10) is
//! built from: a source compiled by the second output, the names of its
//! definitions, the paths it asks and the failures it expects.

use std::path::Path;

use reify_core::{DefinitionName, Diagnostic, InstancePath, PathName, Severity};
use reify_eval_instances::{AnswerFailure, HostAnswer};
use reify_eval_source::{DefinitionList, compile_entry};

/// The definition of `solve-nesting/loop-between-solves-is-cycle`'s
/// beams, whose `k` is decided from the `len` it is given.
pub const BEAM: &str = "structure def Beam { param len : Length   param k : Length = auto   \
                        constraint k == 100mm - len / 2 }\n";

/// A `Mid` with an unknown `x` of its own and `mid`, and a `Top` with `top`
/// that gives it `given`, which reads `Top`'s unknown `u`.
pub fn with_an_undecided_inner(definitions: &str, mid: &str, given: &str, top: &str) -> String {
    format!(
        "pub structure def Goal {{ param t : Length = 1mm  maximize t }}\n{definitions}\n\
         structure def Mid {{ param p : Length = 1mm  param x : Length = auto  {mid} }}\n\
         structure def Top {{ param u : Length = auto  sub m : Mid {{ {given} }}  {top} }}"
    )
}

/// The definition list of `source`, compiled as an entry file with no
/// error, so a scenario never runs over a source that stopped lowering
/// cleanly.
pub fn compiled(source: &str) -> DefinitionList {
    let (definitions, errors) = compiled_with_errors(source);
    assert!(
        errors.is_empty(),
        "{source:?} compiles with no error, but gives {errors:?}"
    );
    definitions
}

/// The definition list of `source`, compiled as an entry file, and its
/// errors.
pub fn compiled_with_errors(source: &str) -> (DefinitionList, Vec<Diagnostic>) {
    let output = compile_entry(Path::new("/nonexistent/scenario.ri"), source)
        .unwrap_or_else(|refusal| panic!("the second output lowers {source:?}: {refusal:?}"));
    let errors = output
        .diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    (output.definitions, errors)
}

/// The definition `name` of the entry module.
pub fn in_entry(name: &str) -> DefinitionName {
    DefinitionName::new(None, PathName::new(name).expect("an identifier"))
}

pub fn path(text: &str) -> InstancePath {
    text.parse()
        .unwrap_or_else(|error| panic!("`{text}` is a path: {error}"))
}

pub fn failed(failure: AnswerFailure) -> HostAnswer {
    HostAnswer::Failed(failure)
}
