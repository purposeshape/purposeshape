//! The hint of a constraint that is violated or undetermined
//! (docs/prds/solve-on-the-core.md D20 and 5.8, leaf ψ₅ #12089): each
//! unknown it reads directly that is decided below it, and the line that
//! would claim it. A constraint that reads an unknown decided below only
//! checks it (ruled 2026-11-25), so one that holds has nothing to say.
//!
//! What a constraint reads, and its lines, are the second output's, recorded
//! from source per definition (`reify_eval_source::ConstraintReads`) and
//! kept beside the snapshot, since a line is source text, which no node reads
//! (contract 3.1). What the instance is given is not in its definition's
//! text: an unknown a path handed in from further out gives a value, or
//! claims, is not decided below, so it is left out. Nor is what is there: an
//! unknown of what is absent is none of this design's, so it is left out too.

use std::sync::Arc;

use reify_core::{DefinitionName, DiagnosticCode, InstancePath, PathElement, PathStep};
use reify_eval_source::{Claim, ConstraintReads, HandedPath};

use crate::affect::Input;
use crate::core_seam::Read;
use crate::host::demand::{self, DemandError};
use crate::host::{Host, HostAnswer, Loaded};
use crate::instance::PresentInstance;
use crate::problem::Problem;
use crate::verdict::{Verdict, VerdictState};

/// What a constraint that is violated or undetermined reads that is decided
/// below it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HintAnswer {
    /// Each unknown, in the order first read; never none.
    pub unknowns: Vec<HintedUnknown>,
}

impl HintAnswer {
    /// The code a report shows the hint with.
    // G-allow: the session layer (#10551) shows the hint by it; the corpus runner asserts it until then
    pub fn code(&self) -> DiagnosticCode {
        DiagnosticCode::ConstraintReadsUnknownDecidedBelow
    }
}

/// An unknown decided below the constraint that reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HintedUnknown {
    /// Its typed steps below the root.
    pub at: Vec<PathStep>,
    /// The definition of the instance that decides it.
    pub decided_in: DefinitionName,
    /// The line that would claim it, in the text that writes the
    /// constraint; or why none does.
    pub claim: Claim,
}

impl Host {
    /// The hint of the constraint at `path` of the program `loaded`; none
    /// where `path` holds no verdict, where it is satisfied, and where the
    /// constraint reads nothing that is decided below it.
    // G-allow: the corpus runner compares its `hint` rows with it (PRD solve-on-the-core 12.1 rule 9)
    pub fn hint(
        &mut self,
        loaded: &Loaded,
        path: &InstancePath,
    ) -> Result<Option<HintAnswer>, DemandError> {
        let at = demand::core_path(path)?;
        let snapshot = &loaded.snapshot;
        let Read::Value(verdict) = self.on_core.read_at::<Verdict>(snapshot, at) else {
            return Ok(None);
        };
        if verdict.state == VerdictState::Satisfied {
            return Ok(None);
        }
        let Some(WrittenAt {
            writer,
            braces_of,
            below,
        }) = written_at(path)
        else {
            return Ok(None);
        };
        let Some(instance) = self.present(loaded, &writer)? else {
            return Ok(None);
        };
        // Two declarations of the sub write braces of one path, and only the
        // present one's hold the constraint that was asked of.
        let declaration = match &braces_of {
            None => 0,
            Some(braces_of) => match self.present(loaded, braces_of)? {
                Some(instance) => instance.declaration(),
                None => return Ok(None),
            },
        };
        let recorded = loaded.constraint_reads.get(instance.definition());
        let Some(reads) = recorded
            .into_iter()
            .flatten()
            .find(|reads: &&ConstraintReads| reads.at == below && reads.declaration == declaration)
        else {
            return Ok(None);
        };
        let at = demand::core_path(&below_of(&writer, [PathStep::Problem]))?;
        let Read::Value(problem) = self.on_core.read_at::<Problem>(snapshot, at) else {
            return Ok(None);
        };
        let given = |at: &[PathStep]| {
            let inputs = problem.relation.inputs.iter();
            inputs.into_iter().any(|input| match &input.input {
                Input::Handed(path) => names(path, at),
                Input::Parameter(_) | Input::Writer(_) => false,
            })
        };
        let mut unknowns = Vec::new();
        for unknown in reads.unknowns.iter().filter(|unknown| !given(&unknown.at)) {
            if !self.is_absent(loaded, &writer, &unknown.at)? {
                unknowns.push(HintedUnknown {
                    at: [writer.steps(), &unknown.at].concat(),
                    decided_in: unknown.decided_in.clone(),
                    claim: unknown.claim.clone(),
                });
            }
        }
        Ok((!unknowns.is_empty()).then_some(HintAnswer { unknowns }))
    }

    /// Whether the cell at `at` below the instance `writer` of `loaded`, or
    /// what holds it on the way, is absent. `at` passes through a value by
    /// its cell alone, as a reader writes it. Where it is not settled what is
    /// there, nothing is said to be absent.
    fn is_absent(
        &mut self,
        loaded: &Loaded,
        writer: &InstancePath,
        at: &[PathStep],
    ) -> Result<bool, DemandError> {
        let mut below = Vec::new();
        for step in at {
            below.push(step.clone());
            // Braces are no node: what they declare is.
            if *step == PathStep::Braces {
                continue;
            }
            match self.answer(loaded, &below_of(writer, below.iter().cloned()))? {
                HostAnswer::Absent => return Ok(true),
                HostAnswer::Present => {}
                HostAnswer::Value(_) => below.push(PathStep::Open(None)),
                _ => return Ok(false),
            }
        }
        Ok(false)
    }

    /// The instance at `path` of `loaded`, where there is one.
    fn present(
        &mut self,
        loaded: &Loaded,
        path: &InstancePath,
    ) -> Result<Option<Arc<PresentInstance>>, DemandError> {
        let at = demand::core_path(path)?;
        let read = self
            .on_core
            .read_at::<PresentInstance>(&loaded.snapshot, at);
        Ok(match read {
            Read::Value(instance) => Some(instance),
            _ => None,
        })
    }
}

/// Where the text that writes a constraint stands.
struct WrittenAt {
    /// The instance whose text it is: the constraint's own, or for one in
    /// braces the instance that declares the sub or keyed entry they are of.
    writer: InstancePath,
    /// The instance the braces it is in are written for; `None` for one in
    /// no braces.
    braces_of: Option<InstancePath>,
    /// The constraint's steps below `writer`.
    below: Vec<PathStep>,
}

/// Where the text that writes the constraint at `path` stands. None where
/// `path` ends at no constraint.
fn written_at(path: &InstancePath) -> Option<WrittenAt> {
    let steps = path.steps();
    let (PathStep::Constraint(_), holder) = steps.split_last()? else {
        return None;
    };
    let writer = match holder {
        [
            writer @ ..,
            PathStep::Member(_),
            PathStep::Element(PathElement::Key(_)),
            PathStep::Braces,
        ]
        | [writer @ .., PathStep::Member(_), PathStep::Braces] => writer,
        _ => holder,
    };
    let instance =
        |steps: &[PathStep]| InstancePath::from_steps(path.root().clone(), steps.to_vec()).ok();
    let braces_of = match holder.split_last() {
        Some((PathStep::Braces, sub)) => Some(instance(sub)?),
        _ => None,
    };
    Some(WrittenAt {
        writer: instance(writer)?,
        braces_of,
        below: steps[writer.len()..].to_vec(),
    })
}

/// The path of `instance` followed by `steps`.
fn below_of(instance: &InstancePath, steps: impl IntoIterator<Item = PathStep>) -> InstancePath {
    let steps = instance.steps().iter().cloned().chain(steps).collect();
    InstancePath::from_steps(instance.root().clone(), steps)
        .unwrap_or_else(|error| panic!("a node of an instance is a path: {error}"))
}

/// Whether the handed path `path` is for the place at `at`.
fn names(path: &HandedPath, at: &[PathStep]) -> bool {
    let written = path.through().iter().chain([path.parameter()]);
    let mut at = at.iter();
    written
        .into_iter()
        .all(|name| matches!(at.next(), Some(PathStep::Member(member)) if member == name))
        && at.next().is_none()
}
