//! A lookup (contract 4.2): a node in progress following the store from
//! its recipe's key through the contents of what each stored request
//! reads, and past each stored section step with the outside engine its
//! own core's resource states (proposed contract 5.1), until it reaches a
//! result or a key where nothing is filed. A
//! stored request that declares children declares them again, at the
//! lookup's own path (contract 7.1). At the records of what a
//! view-opener's trials rested on (contract 6) it checks each in turn, in
//! a view of its own that supposes what the trials supposed, member by
//! member in the order they were first read, gathering what that view
//! reads outside it as a run's views gather it.

use std::any::TypeId;
use std::mem;
use std::sync::Arc;

use crate::content::Content;
use crate::declaration::Declaration;
use crate::declared_children::{DeclaredChildren, RunDeclarers};
use crate::dependence::Dependence;
use crate::engine::{EngineUse, OutsideEngine};
use crate::entry::{Entry, Place, Views};
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::index::{Declared, Index, NodeKey, StateId};
use crate::key::Key;
use crate::path_table::{PathId, PathTable};
use crate::record::Answers;
use crate::rested_on::{Read, Recording, RestedOn, Trials};
use crate::store::StoredResult;

pub(crate) struct Lookup {
    declared: Declared,
    /// The level of the deepest substitution the answer it finds depends
    /// on so far: its declaration's, or that of an answer a request it
    /// moved past read.
    dependence: Dependence,
    key: Key,
    /// The children the requests it moved past declared.
    children: DeclaredChildren,
    /// What the answer it finds read so far, in order: its own
    /// declaration, then what the requests it moved past read.
    reads: Vec<(Place, Content)>,
    /// The outside engine of each section step it moved past, in order,
    /// as its own core's resources state them.
    engines: Vec<EngineUse>,
    /// Whether it is queued to be stepped; as a task's `owed_poll`.
    queued: bool,
    /// The check of the records filed where it stands, once it reaches
    /// them.
    check: Option<Check>,
}

/// A lookup's check of the records at the key `at`: the record it is
/// checking, how many of its members held, the view it checks them in,
/// once open, and what that view has read outside it.
struct Check {
    at: Key,
    records: Vec<Arc<RestedOn>>,
    record: usize,
    held: usize,
    view: Option<StateId>,
    recording: Recording<NodeKey>,
}

impl Check {
    /// What the trials of the lookup's node at `at` rested on, by the
    /// record that held: each of its members as it names a place from
    /// `at`, and what the view of that record read outside it, with each
    /// input and declaration member; none where the view's reads could not
    /// be recorded.
    fn trials(self, at: PathId, paths: &mut PathTable) -> Option<Trials> {
        let record = &self.records[self.record];
        let members = record
            .members()
            .iter()
            .map(|(member, content)| Some((member.read_from(at, paths)?, *content)))
            .collect::<Option<Vec<_>>>()?;
        let not_nodes = members
            .iter()
            .filter(|(read, _)| !matches!(read, Read::Node(_)));
        let outside = self.recording.outside_beside(not_nodes.cloned())?;
        Some(Trials {
            members: members.into_iter().map(|(read, _)| read).collect(),
            outside,
        })
    }
}

/// What a check does next.
pub(crate) enum CheckStep {
    /// Open a view for this record, if it can apply.
    Open(Arc<RestedOn>),
    /// Answer the member of the record at this position in the view.
    Member(Arc<RestedOn>, usize, StateId),
    /// Every member held: the result is filed at the key.
    Held(Key),
    /// No record is left to check.
    Exhausted,
}

impl Lookup {
    /// A lookup for a node `declared` so, starting at `key`.
    pub fn new(declared: Declared, key: Key) -> Self {
        Self {
            dependence: declared.dependence,
            reads: vec![(Place::OwnDeclaration, declared.read)],
            declared,
            key,
            children: DeclaredChildren::default(),
            engines: Vec::new(),
            queued: false,
            check: None,
        }
    }

    pub fn declaration(&self) -> &Arc<Declaration> {
        &self.declared.declaration
    }

    /// The outside engine of each section step it moved past so far, in
    /// order.
    pub fn engines(&self) -> &[EngineUse] {
        &self.engines
    }

    /// The children the requests it moved past declared.
    pub fn children(&self) -> &DeclaredChildren {
        &self.children
    }

    /// The ancestors whose runs declared the way down to its node's path.
    pub fn run_declarers(&self) -> &RunDeclarers {
        &self.declared.run_declarers
    }

    /// The level of the deepest substitution the answer it finds depends
    /// on so far.
    pub fn dependence(&self) -> Dependence {
        self.dependence
    }

    /// Gives up the lookup, which found nothing to apply, leaving what the
    /// node was declared as for the body that runs in its place.
    pub fn miss(self) -> Declared {
        self.declared
    }

    /// Gives up the lookup, which found `result` stored at `stored_at`: the
    /// node's final answer, with the result's claim and the key it was
    /// found at, the node's declaration, the children it declared with
    /// theirs, the level of the deepest substitution the result depended
    /// on, what it read and the engines of the section steps it passed. Found after checking what a view-opener's
    /// trials rested on, it is a view-opener's answer, with what those
    /// trials rested on and what its check's view read outside it
    /// (`Check::trials`), its node being at `at`.
    pub fn found(
        self,
        result: StoredResult,
        stored_at: Key,
        at: PathId,
        paths: &mut PathTable,
    ) -> Entry {
        let views = match self.check {
            Some(check) => Views::Opened(check.trials(at, paths)),
            None => Views::NoneOpened,
        };
        Entry {
            declaration: Some(self.declared.declaration),
            children_declared: self.children.into_record(),
            reads: self.reads.into(),
            views,
            run_declarers: self.declared.run_declarers,
            claim: Some(result.claim),
            kept: result.kept,
            asked_last_time: result.asked_last_time,
            stored_at: Some(stored_at),
            engines: self.engines.into(),
            ..Entry::settled(result.outcome, result.content, self.dependence)
        }
    }

    pub fn key(&self) -> Key {
        self.key
    }

    /// Moves on past the request stored at its key, given what it read in
    /// its own state, whose index is `own`.
    pub fn advance(&mut self, mut answers: Answers, own: &Index) {
        self.dependence = self.dependence.max(answers.dependence());
        answers.record_children(&mut self.children);
        self.reads.extend(answers.places(own));
        self.key = self.key.then(answers.wanted(), answers.contents());
    }

    /// Moves on past the section step stored at its key, on the resource
    /// of type `resource`, which states `engine` in its own core. A section
    /// reads no place, so nothing is added to what its answer read.
    pub fn advance_section(&mut self, resource: TypeId, engine: &OutsideEngine) {
        self.key = self.key.after_section(engine);
        self.engines.push(EngineUse {
            resource,
            engine: engine.clone(),
        });
    }

    /// Starts checking `records`, filed where it stands, oldest first.
    pub fn check(&mut self, records: Vec<Arc<RestedOn>>) {
        self.check = Some(Check {
            at: self.key,
            records,
            record: 0,
            held: 0,
            view: None,
            recording: Recording::default(),
        });
    }

    /// Whether it is checking records.
    pub fn is_checking(&self) -> bool {
        self.check.is_some()
    }

    /// What its check does next; none if it is not checking.
    pub fn check_step(&self) -> Option<CheckStep> {
        let check = self.check.as_ref()?;
        let Some(record) = check.records.get(check.record) else {
            return Some(CheckStep::Exhausted);
        };
        Some(match check.view {
            None => CheckStep::Open(Arc::clone(record)),
            Some(_) if check.held == record.members().len() => {
                CheckStep::Held(record.key_after(check.at))
            }
            Some(view) => CheckStep::Member(Arc::clone(record), check.held, view),
        })
    }

    /// The record of what its check's view reads outside it, while it is
    /// checking.
    pub fn recording(&mut self) -> Option<&mut Recording<NodeKey>> {
        self.check.as_mut().map(|check| &mut check.recording)
    }

    /// Records that the view `view` checks the current record.
    pub fn opened_check(&mut self, view: StateId) {
        if let Some(check) = &mut self.check {
            check.view = Some(view);
        }
    }

    /// Records that the member it answered held.
    pub fn member_held(&mut self) {
        if let Some(check) = &mut self.check {
            check.held += 1;
        }
    }

    /// Moves on to the next record, the current one not applying, and
    /// gives up the view that checked it, to be closed.
    pub fn next_record(&mut self) -> Option<StateId> {
        let check = self.check.as_mut()?;
        check.record += 1;
        check.held = 0;
        check.recording = Recording::default();
        check.view.take()
    }

    /// The view its check holds open, to be closed when it ends.
    pub fn check_view(&self) -> Option<StateId> {
        self.check.as_ref()?.view
    }

    /// Marks it queued: `false` if it already was.
    pub fn queue(&mut self) -> bool {
        !mem::replace(&mut self.queued, true)
    }

    /// Whether it was queued, which from then on it is not.
    pub fn take_queued(&mut self) -> bool {
        mem::take(&mut self.queued)
    }
}

impl Fingerprinted for Lookup {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Lookup {
            declared,
            dependence,
            key,
            children,
            reads,
            engines,
            queued,
            check,
        } = self;
        canon.item(declared)?;
        canon.item(dependence)?;
        canon.item(key)?;
        canon.item(children)?;
        canon.item(reads)?;
        canon.item(engines)?;
        canon.flag(*queued).item(check)
    }
}

/// A check of the records where a lookup stands, before it opens a view
/// to check them in; one with a view open is never described.
impl Fingerprinted for Check {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Check {
            at,
            records,
            record,
            held,
            view,
            recording,
        } = self;
        canon.quiet(view.is_none())?;
        canon.item(at)?;
        canon.item(records)?;
        canon.count(*record).count(*held).item(recording)
    }
}
