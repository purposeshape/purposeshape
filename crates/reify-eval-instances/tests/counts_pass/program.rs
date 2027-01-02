//! One source as the walk hands it to the real crates: compiled by the
//! second output, loaded on a fresh host of the instance and solve kinds,
//! with what the reference tries for each unknown it lists.

use std::path::Path;

use reify_core::{DefinitionName, DiagnosticCode, InstancePath, PathName, Severity};
use reify_eval_core::{Input, InputKey};
use reify_eval_instances::{Host, Loaded, MemberKinds, Registration, Settings, SnapshotInputs};
use reify_eval_solve::ReferenceCandidates;
use reify_eval_source::{DefinitionList, compile_entry};
use reify_ir::Value;

#[derive(Debug, Clone)]
pub struct Program {
    pub text: String,
    root: DefinitionName,
    tried: Vec<(InstancePath, Vec<Value>)>,
}

impl Program {
    pub fn new(text: impl Into<String>, root: &str) -> Self {
        let name =
            PathName::new(root).unwrap_or_else(|error| panic!("`{root}` is no name: {error:?}"));
        Self {
            text: text.into(),
            root: DefinitionName::new(None, name),
            tried: Vec::new(),
        }
    }

    /// The program with the reference trying `values` at `unknown`.
    pub fn trying(mut self, unknown: &str, values: &[crate::design::Literal]) -> Self {
        self.tried.push((
            path(unknown),
            values.iter().map(|value| value.value()).collect(),
        ));
        self
    }

    /// The program loaded on a fresh host of the instance and solve kinds
    /// in the core's debug mode; or why it cannot be: the second output's
    /// refusal, its errors, or the candidates the reference refuses.
    pub fn loaded(&self) -> Result<(Host, Loaded), String> {
        self.loaded_on(
            reify_eval_solve::kinds(Registration::new()),
            &reify_eval_solve::with_solves(MemberKinds::built()),
            Vec::new(),
        )
    }

    /// The program loaded as [`Program::loaded`] loads it, on a host of the
    /// kinds of `registration` instead, its members evaluated by `kinds`,
    /// with the snapshot inputs `extra` beside the reference's candidates.
    pub fn loaded_on(
        &self,
        registration: Registration,
        kinds: &MemberKinds,
        extra: Vec<(InputKey, Input)>,
    ) -> Result<(Host, Loaded), String> {
        let output = compile_entry(Path::new("/nonexistent/counts-pass.ri"), &self.text)
            .map_err(|refusal| format!("the second output refused it: {refusal:?}"))?;
        // A gate writes a value for each unknown of a design, and what its
        // objectives then read is no unknown: that error is the gate's doing.
        let errors: Vec<&str> = output
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .filter(|diagnostic| diagnostic.code != Some(DiagnosticCode::ObjectiveInert))
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        if !errors.is_empty() {
            return Err(format!("it does not compile: {}", errors.join("; ")));
        }
        let candidates = ReferenceCandidates::new(self.tried.iter().cloned())
            .map_err(|refused| format!("the reference refuses its candidates: {refused:?}"))?;
        let inputs = extra
            .into_iter()
            .fold(candidates.snapshot_inputs(), |inputs, (key, input)| {
                inputs.with(key, input)
            });
        Ok(load(
            &output.definitions,
            &self.root,
            &inputs,
            registration,
            kinds,
        ))
    }
}

fn load(
    definitions: &DefinitionList,
    root: &DefinitionName,
    inputs: &SnapshotInputs,
    registration: Registration,
    kinds: &MemberKinds,
) -> (Host, Loaded) {
    let mut host = Host::debugging_with(registration);
    let loaded = host.load_with_inputs(
        definitions,
        kinds,
        std::slice::from_ref(root),
        &Settings::default(),
        inputs,
    );
    (host, loaded)
}

/// What the host's core reported of itself while it was asked: nothing on
/// a sound core.
pub fn quiet(host: &mut Host) -> Result<(), String> {
    let reports = host.take_reports();
    if reports.is_empty() {
        Ok(())
    } else {
        Err(format!("the host's core reported of itself: {reports:?}"))
    }
}

/// The typed path `text` spells.
pub fn path(text: &str) -> InstancePath {
    text.parse()
        .unwrap_or_else(|error| panic!("`{text}` is not a typed path: {error:?}"))
}
