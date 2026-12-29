//! A running body and what it was started with.

use std::any::TypeId;
use std::collections::BTreeMap;
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use crate::cancel::Cancel;
use crate::content::Content;
use crate::cx::Cx;
use crate::declaration::Declaration;
use crate::declared_children::{ChildDeclarations, DeclaredChildren, RunDeclarers};
use crate::dependence::Dependence;
use crate::engine::{EngineUse, OutsideEngine};
use crate::entry::{Place, Reads};
use crate::erased_kind::{Body, ErasedKind};
use crate::fingerprint::{Canon, Described, Fingerprinted, Serial, Undescribable};
use crate::index::{Declared, Index, LastAnswer, LastResult, NodeKey, StateId};
use crate::intermediate::shown_content;
use crate::job::{Note, Product};
use crate::key::{Chain, Key};
use crate::kinds::Kinds;
use crate::mailbox::{Mailbox, Posted, Reply};
use crate::outcome::Erased;
use crate::previous::KeptState;
use crate::produced::Produced;
use crate::record::Answers;
use crate::rerun::Transcript;
use crate::rested_on::{Read, Recording};

/// What a finished body leaves for its node's answer.
pub(crate) struct Finished {
    pub declaration: Arc<Declaration>,
    /// The keys its reads took it through.
    pub chain: Chain,
    /// The children its run declared, with their declarations.
    pub children: ChildDeclarations,
    /// The level of the deepest substitution its answer depended on.
    pub dependence: Dependence,
    /// Whether its run opened a view.
    pub opened_view: bool,
    /// What the trials of its views rested on.
    pub recording: Recording<NodeKey>,
    /// What its answer read in its own state, in order: its own
    /// declaration, then what its reads named.
    pub reads: Vec<(Place, Content)>,
    /// The ancestors whose runs declared the way down to its path.
    pub run_declarers: RunDeclarers,
    /// The state its body last kept beside its result (contract 5.7).
    pub kept: Option<KeptState>,
    /// Whether its body asked what it was given from last time and was
    /// given something (contract 5.7).
    pub used_previous: bool,
    /// Whether its body asked for last time at all, given something or not
    /// (contract 5.6, as ruled, esc-10573-3).
    pub asked_last_time: bool,
    /// Last time's answer at its path, where its run was handed it.
    pub last: Option<LastResult>,
}

pub(crate) struct Task {
    declaration: Arc<Declaration>,
    /// The level of the deepest substitution its answer depends on so far:
    /// its declaration's, or that of an answer a read of its own returned.
    dependence: Dependence,
    /// The state of each view its run opened, by ordinal, once its first
    /// read opened it.
    views: BTreeMap<u32, StateId>,
    /// The keys its reads have taken it through, from its recipe's key.
    chain: Chain,
    /// The children its answered reads declared.
    children: DeclaredChildren,
    /// What the trials of its views have rested on so far.
    recording: Recording<NodeKey>,
    /// What it has read in its own state so far, in order, from its own
    /// declaration.
    reads: Vec<(Place, Content)>,
    run_declarers: RunDeclarers,
    /// What last time's answer at its path read in its own state, by place,
    /// where its run was given that answer (contract 5.7).
    last_reads: Option<BTreeMap<Read, Content>>,
    /// Last time's answer at its path, with the state kept beside it, where
    /// its run was given it: held until the run finishes, so that no value
    /// it makes can share the address of the one it was given.
    last: Option<LastResult>,
    mailbox: Arc<Mailbox>,
    cancel: Cancel,
    /// The section the body waits on, if it waits on one.
    section: Option<u64>,
    /// The key that section was asked at, where its run's chain records
    /// the section step (`ran_section`); none after a read through a view.
    /// What a drop of the run while the section runs remembers
    /// (`DroppedSections`).
    section_asked_at: Option<Key>,
    /// The partial result the core last took from its run: what its node
    /// shows while the run lives, no display run taking its place, and
    /// what a lookup joining the run is shown (contract 9, 10).
    latest_partial: Option<Arc<Erased>>,
    /// Whether the body is queued to be polled. A ready-queue entry for a
    /// task that is not owed a poll is stale: left by a dropped task whose
    /// successor has the same key.
    owed_poll: bool,
    /// What it asked and was replied so far, where the debug mode may draw
    /// its run, as it finishes, into the sample of a check that re-runs it
    /// (`Reruns::record`).
    transcript: Option<Transcript>,
    /// How many section products it has been given: under O2 a body's
    /// state is a function of its declaration and every reply it was
    /// given, and its chain records its reads alone.
    products_given: u64,
    body: Body,
}

impl Task {
    /// Starts the body of `kind` for a node `declared` so, given `previous`
    /// from last time (contract 5.7), recording what it asks and is replied
    /// in `transcript`, if given one: where the debug mode may re-run it
    /// once it finishes.
    pub fn start(
        kind: &dyn ErasedKind,
        declared: Declared,
        previous: Option<LastAnswer>,
        transcript: Option<Transcript>,
    ) -> Self {
        let Declared {
            declaration,
            dependence,
            read,
            run_declarers,
        } = declared;
        let last_reads = previous.as_ref().map(|last| read_contents(&last.reads));
        let last = previous.map(|last| last.result);
        let mailbox = Arc::new(Mailbox::new(last.as_ref().map(|last| last.given.clone())));
        let cancel = Cancel::default();
        let body = kind.start(Cx::new(Arc::clone(&mailbox), cancel.clone()));
        Self {
            declaration,
            dependence,
            views: BTreeMap::new(),
            chain: Chain::new(kind.recipe()),
            children: DeclaredChildren::default(),
            recording: Recording::default(),
            reads: vec![(Place::OwnDeclaration, read)],
            run_declarers,
            last_reads,
            last,
            mailbox,
            cancel,
            section: None,
            section_asked_at: None,
            latest_partial: None,
            owed_poll: false,
            transcript,
            products_given: 0,
            body,
        }
    }

    pub fn declaration(&self) -> &Arc<Declaration> {
        &self.declaration
    }

    /// The outside engine of each section its body asked for so far, in
    /// order (`Chain::engines`).
    pub fn engines(&self) -> &[EngineUse] {
        self.chain.engines()
    }

    /// The children its answered reads declared.
    pub fn children(&self) -> &DeclaredChildren {
        &self.children
    }

    /// The ancestors whose runs declared the way down to its path.
    pub fn run_declarers(&self) -> &RunDeclarers {
        &self.run_declarers
    }

    /// The level of the deepest substitution its answer depends on so far.
    pub fn dependence(&self) -> Dependence {
        self.dependence
    }

    /// Where its chain would be filed if it ended now (`Chain::filed_at`).
    pub fn filed_at(&self) -> Key {
        self.chain.filed_at()
    }

    /// The state of the view its run opened as `ordinal`, if a read has
    /// opened it.
    pub fn view(&self, ordinal: u32) -> Option<StateId> {
        self.views.get(&ordinal).copied()
    }

    /// Records that `state` is the view its run opened as `ordinal`.
    pub fn opened(&mut self, ordinal: u32, state: StateId) {
        self.views.insert(ordinal, state);
    }

    /// Whether its run has opened a view, by `Cx::suppose`, whether or not
    /// it has read through it yet.
    pub fn has_opened_view(&self) -> bool {
        self.mailbox.has_opened_view()
    }

    /// The states of the views its run opened that are still open.
    pub fn views(&self) -> impl Iterator<Item = StateId> + '_ {
        self.views.values().copied()
    }

    /// The states of the views whose handles its body has dropped since it
    /// was last asked, which are no longer its open views. A view dropped
    /// before any read through it opened it has no state.
    pub fn take_dropped_views(&mut self) -> Vec<StateId> {
        let dropped = self.mailbox.take_dropped_views();
        dropped
            .into_iter()
            .filter_map(|ordinal| self.views.remove(&ordinal))
            .collect()
    }

    /// What the trials of its views have rested on so far.
    pub fn recording(&mut self) -> &mut Recording<NodeKey> {
        &mut self.recording
    }

    /// The flag a section this body starts reads as `cancelled`.
    pub fn cancel_flag(&self) -> Cancel {
        self.cancel.clone()
    }

    /// Runs the body until it finishes or is suspended. Nothing wakes a
    /// body: the core queues it again when its reply is in the mailbox.
    pub fn poll(&mut self) -> Poll<Produced<Erased>> {
        self.body
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
    }

    /// The notes of progress the body made since this was last asked, in
    /// order.
    pub fn take_progress(&self) -> Vec<Note> {
        self.mailbox.take_progress()
    }

    /// The partial result the body last published since this was last
    /// asked, if any.
    pub fn take_partial(&self) -> Option<Arc<Erased>> {
        self.mailbox.take_partial()
    }

    /// Keeps `partial`, which the core took from its run and found of its
    /// kind's result's type, as its run's latest.
    pub fn published(&mut self, partial: Arc<Erased>) {
        self.latest_partial = Some(partial);
    }

    /// The partial result the core last took from its run, if any.
    pub fn latest_partial(&self) -> Option<&Arc<Erased>> {
        self.latest_partial.as_ref()
    }

    /// What the body asked for when it was last suspended.
    pub fn take_posted(&mut self) -> Posted {
        let posted = self.mailbox.take_posted();
        if let (Some(transcript), Posted::Ask(ask)) = (&mut self.transcript, &posted) {
            transcript.asked(ask);
        }
        posted
    }

    /// Replies to what the body asked for.
    fn reply(&mut self, reply: Reply) {
        if let Some(transcript) = &mut self.transcript {
            transcript.replied(&reply);
        }
        self.mailbox.reply(reply);
    }

    /// What it asked and was replied, if it recorded that.
    pub fn take_transcript(&mut self) -> Option<Transcript> {
        self.transcript.take()
    }

    /// Replies to its read, which its chain and its reads record, with the
    /// children it declared; its answer depends from then on on each
    /// substitution any answer did. A read through a view it opened is replied to with what
    /// depended on that view's substitution, which its own answer does not
    /// depend on: its run is in the state that opened the view. Its chain
    /// records that read with what it is told: each content and whether it
    /// depended. What such a read rested on, `recorder::replied` notes in
    /// its recording before the reply. `own` is the index of its own state.
    pub fn answer_read(&mut self, mut answers: Answers, own: &Index) {
        if let Some(substitution) = answers.through_view() {
            let depended: Vec<_> = answers.depended().collect();
            let (wanted, contents) = (answers.wanted(), answers.contents());
            self.chain
                .read_through_view(substitution, wanted, contents, &depended);
            self.reply(Reply::Viewed(answers.into_viewed()));
            return;
        }
        self.dependence = self.dependence.max(answers.dependence());
        answers.record_children(&mut self.children);
        self.note_changed(&answers);
        self.reads.extend(answers.places(own));
        self.chain
            .read(Arc::clone(answers.wanted()), answers.contents());
        self.reply(Reply::Outcomes(answers.into_outcomes()));
    }

    /// Notes for its body, where its run was given last time's answer,
    /// whether each item of `answers`, a read in its own state, found at
    /// the place it named a content other than last time's answer read
    /// there (contract 5.7). An item that named no place notes nothing.
    fn note_changed(&self, answers: &Answers) {
        let Some(last) = &self.last_reads else {
            return;
        };
        for (wanted, item) in answers.wanted().iter().zip(answers.items()) {
            if let Some(read) = item.read {
                let changed = last.get(read) != Some(&item.content);
                self.mailbox.note_changed(wanted, changed);
            }
        }
    }

    /// Records in its chain that its body asked for a section on the
    /// resource of type `resource`, which states `engine`
    /// (`Chain::section`): the key the request was made at, where lookups
    /// follow the step; none once its run has read through a view, when
    /// the engine is noted in its recording instead, so that it enters the
    /// frame of the record its run is filed with (contract 6).
    pub fn ran_section(&mut self, resource: TypeId, engine: &OutsideEngine) -> Option<Key> {
        let at = self.chain.section(resource, engine);
        if at.is_none() {
            self.recording.ran_section(EngineUse {
                resource,
                engine: engine.clone(),
            });
        }
        at
    }

    /// Notes that the body waits on the section `serial`, asked at
    /// `asked_at`, the key `ran_section` gave.
    pub fn begin_section(&mut self, serial: u64, asked_at: Option<Key>) {
        self.section = Some(serial);
        self.section_asked_at = asked_at;
    }

    /// The key the section the body waits on was asked at, if it waits on
    /// one and its run's chain records that step.
    pub fn section_asked_at(&self) -> Option<Key> {
        self.section_asked_at
    }

    /// Gives the body what its section returned; it no longer waits.
    pub fn resume(&mut self, product: Product) {
        self.section = None;
        self.section_asked_at = None;
        self.products_given += 1;
        self.reply(Reply::Product(product));
    }

    pub fn waits_on(&self, serial: u64) -> bool {
        self.section == Some(serial)
    }

    /// Whether the body waits on a section it started: a costly step taken.
    pub fn in_section(&self) -> bool {
        self.section.is_some()
    }

    /// Marks the body as owed a poll: `false` if it already was, so that it
    /// is queued once.
    pub fn owe_poll(&mut self) -> bool {
        !mem::replace(&mut self.owed_poll, true)
    }

    /// Whether the body is owed a poll, leaving it so: it is queued, and
    /// awaits nothing.
    pub fn is_owed_poll(&self) -> bool {
        self.owed_poll
    }

    /// Whether the body is owed a poll, which from then on it is not.
    pub fn take_poll(&mut self) -> bool {
        mem::take(&mut self.owed_poll)
    }

    /// Drops the task, so that a panic while dropping what its body holds
    /// cannot escape the core.
    pub fn discard(self) {
        let _ = catch_unwind(AssertUnwindSafe(move || drop(self)));
    }

    /// Discards the finished body, keeping what it was started with, the
    /// chain its reads took it through, the children they declared, the level of the deepest substitution its answer depended
    /// on, whether its run opened a view, what it read, the state it kept,
    /// whether its body asked for last time, and last time's answer at its
    /// path, where it was given it.
    pub fn finish(self) -> Finished {
        let Self {
            declaration,
            dependence,
            chain,
            children,
            recording,
            reads,
            run_declarers,
            last,
            mailbox,
            body,
            ..
        } = self;
        let opened_view = mailbox.has_opened_view();
        let kept = mailbox.take_kept();
        let used_previous = mailbox.used_previous();
        let asked_last_time = mailbox.asked_last_time();
        let _ = catch_unwind(AssertUnwindSafe(move || drop((body, mailbox))));
        Finished {
            declaration,
            chain,
            children: children.into_record(),
            dependence,
            opened_view,
            recording,
            reads,
            run_declarers,
            kept,
            used_previous,
            asked_last_time,
            last,
        }
    }

    /// Tells the section the body waits on, if any, that nobody wants the
    /// node any more, then discards the task.
    pub fn abandon(self) {
        self.cancel.set();
        self.discard();
    }
}

/// Each place `reads` names, with the content read there.
fn read_contents(reads: &Reads) -> BTreeMap<Read, Content> {
    reads
        .iter()
        .filter_map(|(place, content)| match place {
            Place::Read(read) => Some((read.clone(), *content)),
            Place::OwnDeclaration => None,
        })
        .collect()
}

/// A suspended body, by what its state is a function of (O2): its recipe
/// and every read with what it was given, which its chain's key hashes, its
/// declaration, what it was handed from last time and the products it was
/// given; with what it waits on. A body that opened a view or keeps a
/// transcript is never described. Its latest partial is described by
/// `describe_partials`, which is given the kinds that name its content.
impl Fingerprinted for Task {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Task {
            declaration,
            dependence,
            views,
            chain,
            children,
            recording,
            reads,
            run_declarers,
            last_reads,
            last,
            mailbox,
            cancel,
            section,
            section_asked_at,
            latest_partial: _,
            owed_poll,
            transcript,
            products_given,
            body: _,
        } = self;
        canon.quiet(views.is_empty() && transcript.is_none())?;
        canon.item(declaration)?;
        canon.item(dependence)?;
        canon.item(chain)?;
        canon.item(children)?;
        canon.item(recording)?;
        canon.item(reads)?;
        canon.item(run_declarers)?;
        canon.item(last_reads)?;
        canon.item(last)?;
        canon.item(&**mailbox)?;
        canon.item(&section.map(Serial::Section))?;
        canon.item(section_asked_at)?;
        canon.flag(cancel.is_set()).flag(*owed_poll);
        canon.number(*products_given);
        Ok(())
    }
}

/// The latest partial of each run of `tasks` that has one, with its node,
/// by its content as its kind among `kinds` hashes it; undescribable where
/// the kind does not hash it by value.
pub(crate) fn describe_partials(
    canon: &mut Canon,
    tasks: &BTreeMap<NodeKey, Task>,
    kinds: &Kinds,
) -> Described {
    let partials: Vec<_> = tasks
        .iter()
        .filter_map(|(key, task)| Some((key, task, task.latest_partial.as_ref()?)))
        .collect();
    canon.sequence(partials.into_iter(), |canon, (key, task, partial)| {
        canon.item(key)?;
        let kind = kinds.get(task.declaration.kind()).ok_or(Undescribable)?;
        canon.hash(shown_content(kind, &**partial)?);
        Ok(())
    })
}
