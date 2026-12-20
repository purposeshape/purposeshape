//! A small program as the walk hands it to the real crates: its source, the
//! roots it is loaded with, and what the solve crate's reference tries for
//! each unknown (docs/prds/solve-on-the-core.md 5.5).

use std::path::Path;

use reify_core::{DefinitionName, DimensionVector, InstancePath, PathName, Severity};
use reify_eval_instances::{Host, Loaded, MemberKinds, Registration, Settings, SnapshotInputs};
use reify_eval_solve::ReferenceCandidates;
use reify_eval_source::{DefinitionList, compile_entry, default_roots};
use reify_ir::Value;

#[derive(Debug, Clone)]
pub struct Program {
    pub text: String,
    roots: Vec<DefinitionName>,
    tried: Vec<(InstancePath, Vec<Value>)>,
}

impl Program {
    pub fn new(text: impl Into<String>, roots: &[&str]) -> Self {
        Self {
            text: text.into(),
            roots: roots.iter().map(|root| definition(root)).collect(),
            tried: Vec::new(),
        }
    }

    /// The program with `values` for the reference to try, in order, at the
    /// unknown `unknown` names.
    pub fn trying(mut self, unknown: &str, values: &[Value]) -> Self {
        self.tried.push((path(unknown), values.to_vec()));
        self
    }

    /// The program as the second output lowers it; or why it cannot be
    /// evaluated: the refusal, the errors reported, or the candidates the
    /// reference refuses.
    pub fn compiled(&self) -> Result<Compiled, String> {
        let output = compile_entry(Path::new("/nonexistent/same-meaning.ri"), &self.text)
            .map_err(|refusal| format!("the second output refused it: {refusal:?}"))?;
        let errors: Vec<&str> = output
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        if !errors.is_empty() {
            return Err(format!("it does not compile: {}", errors.join("; ")));
        }
        let candidates = if self.tried.is_empty() {
            None
        } else {
            let candidates =
                ReferenceCandidates::new(self.tried.iter().cloned()).map_err(|refused| {
                    format!("the reference refuses its candidates: {refused:?}")
                })?;
            Some(candidates)
        };
        Ok(Compiled {
            definitions: output.definitions,
            roots: self.roots.clone(),
            candidates,
        })
    }
}

/// A program the second output lowered, which any number of fresh hosts
/// load.
pub struct Compiled {
    definitions: DefinitionList,
    roots: Vec<DefinitionName>,
    candidates: Option<ReferenceCandidates>,
}

impl Compiled {
    /// A fresh host whose core evaluates the solve crate's kinds, in the
    /// core's debug mode, and the program loaded on it, its candidates a
    /// snapshot input the reference reads.
    pub fn loaded(&self) -> (Host, Loaded) {
        let mut host = Host::debugging_with(reify_eval_solve::kinds(Registration::new()));
        let kinds = reify_eval_solve::with_solves(MemberKinds::built());
        let settings = Settings::default();
        let loaded = match &self.candidates {
            None => host.load(&self.definitions, &kinds, &self.roots, &settings),
            Some(candidates) => {
                let (key, input) = candidates.input();
                host.load_with_inputs(
                    &self.definitions,
                    &kinds,
                    &self.roots,
                    &settings,
                    &SnapshotInputs::new().with(key, input),
                )
            }
        };
        (host, loaded)
    }

    /// The names of the file's default roots, in name order.
    pub fn default_root_names(&self) -> Vec<String> {
        let mut names: Vec<String> = default_roots(&self.definitions)
            .iter()
            .map(|root| root.name().as_str().to_owned())
            .collect();
        names.sort();
        names
    }
}

/// The typed path `text` spells.
pub fn path(text: &str) -> InstancePath {
    text.parse()
        .unwrap_or_else(|error| panic!("`{text}` is not a typed path: {error:?}"))
}

fn definition(name: &str) -> DefinitionName {
    let name = PathName::new(name).unwrap_or_else(|error| panic!("`{name}` is no name: {error:?}"));
    DefinitionName::new(None, name)
}

/// The length the evaluator gives the literal `<millimetres>mm`.
pub fn mm(millimetres: f64) -> Value {
    Value::Scalar {
        si_value: millimetres * 0.001,
        dimension: DimensionVector::LENGTH,
    }
}
