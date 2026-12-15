//! What a partial result shows (contract 9): the node that published it is
//! intermediate, and so is every reader that, run against what is answered
//! now, reaches an answer from it. A reader's intermediate answer comes
//! from a display run of its body, never from its real run, which reads
//! final answers only: so nothing computed from a partial is filed,
//! indexed, joined or confirmed, and the reader's final answer comes from
//! a run that read the final input, as if answered again from the start.
//!
//! A display run reads a child it declares as its real run would find it,
//! but starts nothing there (as ruled, esc-10574-4): "A child it declares
//! is answered where that child, declared the same under it, is answered
//! or shows an intermediate outcome; otherwise it gives up." So contract
//! Example 7 happens in its real shape, a reader shown intermediate from a
//! slow child it declares.

use std::collections::{BTreeSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use crate::answer::Answer;
use crate::cancel::Cancel;
use crate::counters::Counters;
use crate::cx::Cx;
use crate::declaration::Declaration;
use crate::declared_children::DeclaredChildren;
use crate::erased_kind::{Body, ErasedKind};
use crate::event::Event;
use crate::index::{Index, Indexes, NodeKey};
use crate::input::Input;
use crate::intermediate::Intermediates;
use crate::kinds::Kinds;
use crate::mailbox::{Ask, Mailbox, Posted, Reply};
use crate::outcome::{Erased, Outcome};
use crate::path_table::{PathId, PathTable};
use crate::previous::Given;
use crate::requests::Requests;
use crate::resolve::{self, Target};
use crate::step::Step;
use crate::waits::Waits;
use crate::wanted::Wanted;

/// What a publication touches: the core's kinds and indexes, the wait
/// relation it follows, the requests it tells, and where it tells them;
/// the intermediates it records, the counters of display runs, the
/// declaration of each node in progress that runs a body or a lookup, and
/// whether the run at a node has published a partial of its own.
pub(crate) struct Publication<'a, D, O>
where
    D: Fn(NodeKey) -> Option<Arc<Declaration>>,
    O: Fn(NodeKey) -> bool,
{
    pub kinds: &'a Kinds,
    pub indexes: &'a Indexes,
    pub paths: &'a mut PathTable,
    pub waits: &'a Waits,
    pub requests: &'a Requests,
    pub events: &'a mut Vec<Event>,
    pub intermediates: &'a mut Intermediates,
    pub counters: &'a mut Counters,
    pub declaration_of: D,
    /// Whether the body at a node has published a partial of its own
    /// (`Task::latest_partial`): its node shows that partial while its
    /// run lives, and no display run takes its place (contract 9: "A
    /// partial is shown at its run's node while the run lives").
    pub publishes_own: O,
}

impl<D, O> Publication<'_, D, O>
where
    D: Fn(NodeKey) -> Option<Arc<Declaration>>,
    O: Fn(NodeKey) -> bool,
{
    /// Makes `outcome`, computed from partials shown at `origins`, the
    /// intermediate outcome the node at `key` shows, and tells it to every
    /// live request that wants that node.
    fn show(&mut self, key: NodeKey, outcome: Outcome<Erased>, origins: BTreeSet<NodeKey>) {
        let path = self.paths.path(key.path);
        for request in self.requests.wanting(&key) {
            self.events.push(Event::Answered {
                request,
                snapshot: key.state.snapshot,
                path: path.clone(),
                answer: Answer::Intermediate(outcome.clone()),
            });
        }
        self.intermediates.set(key, outcome, origins);
    }
}

/// Shows `outcome` as the intermediate outcome of each node of `from`, in
/// a snapshot's own state (a run that published a partial, and the
/// lookups joined to it, which take what it shows: contract 10), each its
/// own origin, to every live request that wants it. Then, once each, each
/// node waiting on a node whose outcome shown changed so, in a snapshot's
/// own state, whose declaration is known and whose run has published no
/// partial of its own, has its body run for display (`run`), against what
/// is answered and shown now. A display that reaches an answer is shown
/// the same way, its origins those of the intermediate outcomes it read;
/// one that reaches none leaves its node showing nothing (contract 9: "it
/// gives up and its node is shown nothing"), and what that node showed
/// before is forgotten, nobody being told. Either way, where what the
/// node shows changed, its own waiters are run for display in turn. A
/// display run is counted as a display run of its kind, never as a body
/// run (`Counters::display_runs`). Nothing else is touched: no wait is
/// added, no work started, nothing filed.
pub(crate) fn publish<D, O>(from: &[NodeKey], outcome: Outcome<Erased>, mut at: Publication<'_, D, O>)
where
    D: Fn(NodeKey) -> Option<Arc<Declaration>>,
    O: Fn(NodeKey) -> bool,
{
    let mut visited: BTreeSet<_> = from.iter().copied().collect();
    for key in from {
        at.show(*key, outcome.clone(), BTreeSet::from([*key]));
    }
    let mut changed: VecDeque<_> = from.iter().copied().collect();
    while let Some(key) = changed.pop_front() {
        for waiter in at.waits.waiters(key) {
            if waiter.state.view.is_some()
                || (at.publishes_own)(waiter)
                || !visited.insert(waiter)
            {
                continue;
            }
            let Some(declaration) = (at.declaration_of)(waiter) else {
                continue;
            };
            let Some(kind) = at.kinds.get(declaration.kind()) else {
                continue;
            };
            let given = at.indexes.previous(waiter).map(|last| last.result.given);
            let index = at.indexes.of(waiter.state);
            let place = Place {
                node: waiter,
                declaration: &declaration,
                paths: &mut *at.paths,
                index,
                intermediates: &*at.intermediates,
                declaration_of: &at.declaration_of,
                declared: DeclaredChildren::default(),
                origins: BTreeSet::new(),
            };
            let displayed = run(kind, given, place);
            at.counters
                .count_display_run(declaration.kind(), displayed.ran_to_end);
            let shown_changed = match displayed.shown {
                Some((outcome, origins)) => {
                    at.show(waiter, outcome, origins);
                    true
                }
                None => at.intermediates.stop_showing(waiter),
            };
            if shown_changed {
                changed.push_back(waiter);
            }
        }
    }
}

/// Where a display run reads: the node it runs for and its declaration,
/// that node's state's index, the intermediate outcomes shown and the
/// declaration of each node in progress; the children it has declared so
/// far, and the origins of the intermediate outcomes it has read so far.
struct Place<'a> {
    node: NodeKey,
    declaration: &'a Declaration,
    paths: &'a mut PathTable,
    index: &'a Index,
    intermediates: &'a Intermediates,
    declaration_of: &'a dyn Fn(NodeKey) -> Option<Arc<Declaration>>,
    declared: DeclaredChildren,
    origins: BTreeSet<NodeKey>,
}

/// Runs a body of `kind` for display, handed `given` from last time as a
/// real run at its node would be, to its end against what `place` answers
/// now: each read of a ref by the final answer its target has, or else by
/// the intermediate outcome it shows; each child it declares, at its
/// node's path one step down, by the final answer there where that answer
/// was declared the same, or else by the intermediate outcome the node in
/// progress there shows where that node is declared the same. It gives
/// up, showing nothing, where a read or a child would wait on anything
/// else, where it declares two different children at one step or reads
/// through a view, asks for a section, makes two requests at once, panics
/// or waits outside the core; it shows nothing either where its body
/// returns a failure outside the inputs, though that body ran to its end.
/// It declares nothing to the core, files nothing, adds no wait and
/// starts no work. Its notes of progress, partials and kept state are
/// dropped with it. With what it reached, the origins of the intermediate
/// outcomes it read; a final answer read adds none.
fn run(kind: &dyn ErasedKind, given: Option<Given>, mut place: Place<'_>) -> Displayed {
    let mailbox = Arc::new(Mailbox::new(given));
    let body = kind.start(Cx::new(Arc::clone(&mailbox), Cancel::default()));
    let mut display = Display { mailbox, body };
    let ended = display.poll_to_end(&mut place);
    display.discard();
    match ended {
        Ended::Returned(outcome) => Displayed {
            ran_to_end: true,
            shown: outcome.map(|outcome| (outcome, place.origins)),
        },
        Ended::GaveUp => Displayed {
            ran_to_end: false,
            shown: None,
        },
    }
}

/// What a display run did: whether its body ran to its end, returning
/// whatever it returned (as a display run is counted:
/// `Counters::display_runs`), and what it reached, with the origins of the
/// intermediate outcomes it read; none where it gave up or returned a
/// failure outside the inputs.
struct Displayed {
    ran_to_end: bool,
    shown: Option<(Outcome<Erased>, BTreeSet<NodeKey>)>,
}

/// How a display run's polling ended: its body returned, with the outcome
/// it claimed (none for a failure outside the inputs), or it gave up.
enum Ended {
    Returned(Option<Outcome<Erased>>),
    GaveUp,
}

struct Display {
    mailbox: Arc<Mailbox>,
    body: Body,
}

impl Display {
    /// Polls the body, replying to each read from `place`, until it ends or
    /// gives up.
    fn poll_to_end(&mut self, place: &mut Place<'_>) -> Ended {
        loop {
            let polled = catch_unwind(AssertUnwindSafe(|| {
                self.body
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
            }));
            let wanted = match polled {
                Ok(Poll::Ready(produced)) => {
                    return Ended::Returned(produced.claimed().ok().map(|(outcome, _)| outcome));
                }
                Ok(Poll::Pending) => match self.mailbox.take_posted() {
                    Posted::Ask(Ask::Read(wanted)) if !self.mailbox.has_opened_view() => wanted,
                    Posted::Ask(_) | Posted::TwoRequestsAtOnce | Posted::Nothing => {
                        return Ended::GaveUp;
                    }
                },
                Err(_) => return Ended::GaveUp,
            };
            let outcomes: Option<Vec<_>> = wanted.iter().map(|item| read(item, place)).collect();
            let Some(outcomes) = outcomes else {
                return Ended::GaveUp;
            };
            self.mailbox.reply(Reply::Outcomes(outcomes));
        }
    }

    /// Drops the display run, so that a panic while dropping what its body
    /// holds cannot escape the core.
    fn discard(self) {
        let _ = catch_unwind(AssertUnwindSafe(move || drop(self)));
    }
}

/// What `item` reads at `place` now: none where a display run gives up on
/// it. An intermediate outcome read adds its origins to `place`'s.
fn read(item: &Wanted, place: &mut Place<'_>) -> Option<Outcome<Erased>> {
    let r = match item {
        Wanted::Ref(r) => r,
        Wanted::Child(step, declaration) => return child(step, declaration, place),
    };
    let reader = place.node.path;
    let (target, _) = resolve::target(reader, place.declaration, r, place.paths, place.index);
    match target {
        Target::Absent => Some(Outcome::Absent),
        Target::Input(key) => Some(
            place
                .index
                .input(&key)
                .map_or(Outcome::Absent, Input::outcome),
        ),
        Target::Constant(constant) => Some(constant.outcome()),
        Target::Node(path) => match place.index.entry(path) {
            Some(entry) => Some(entry.outcome.clone()),
            None => shown_at(path, place),
        },
    }
}

/// What the child `declaration` at `step` below `place`'s node reads now,
/// compared as the core compares a run's children (`DeclaredChildren`):
/// the final answer at the child's path where it was declared the same,
/// or else the intermediate outcome the node in progress there shows
/// where that node is declared the same; none, giving up, for anything
/// else, and for a step this display run declared otherwise before.
fn child(
    step: &Step,
    declaration: &Arc<Declaration>,
    place: &mut Place<'_>,
) -> Option<Outcome<Erased>> {
    place.declared.declare(step, declaration).ok()?;
    let path = place.paths.child(place.node.path, step);
    if let Some(entry) = place.index.entry(path) {
        let same = entry.declaration.as_deref() == Some(&**declaration);
        return same.then(|| entry.outcome.clone());
    }
    let node = NodeKey {
        state: place.node.state,
        path,
    };
    let in_progress = (place.declaration_of)(node)?;
    if *in_progress != **declaration {
        return None;
    }
    shown_at(path, place)
}

/// The intermediate outcome the node at `path` in `place`'s state shows,
/// adding its origins to `place`'s; none where it shows none.
fn shown_at(path: PathId, place: &mut Place<'_>) -> Option<Outcome<Erased>> {
    let node = NodeKey {
        state: place.node.state,
        path,
    };
    let shown = place.intermediates.shown(node)?;
    place.origins.extend(shown.origins.iter().copied());
    Some(shown.outcome.clone())
}
