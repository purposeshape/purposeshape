//! The debug mode's re-run of a body that claimed its result deterministic
//! (contract 5.6, 4.4): the core cannot check such a claim from outside,
//! so it runs a sample of those bodies again, gives each re-run the answers
//! its first run was given, and compares what it asks and what it returns.

use std::any::TypeId;
use std::collections::BTreeMap;
use std::mem;
use std::num::NonZeroU64;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use crate::cancel::Cancel;
use crate::content::Content;
use crate::cx::Cx;
use crate::erased_kind::{Body, ErasedKind};
use crate::event::{ClaimFailure, Event};
use crate::failure::{OutsideFailure, panic_message};
use crate::hash::Hash128;
use crate::index::NodeKey;
use crate::kind_id::KindId;
use crate::kinds::Kinds;
use crate::mailbox::{Ask, Mailbox, Posted, Reply, SectionAsk, Viewed};
use crate::nonce::Unique;
use crate::outcome::{Erased, Outcome};
use crate::path::Path;
use crate::produced::{Claim, Produced};
use crate::resource::Resources;
use crate::serve::section::{Delivery, InFlight};
use crate::wanted::Wanted;

/// What a request asked of the core, as a re-run's request is compared
/// with it.
#[derive(PartialEq)]
enum Asked {
    Read(Vec<Wanted>),
    ViewRead {
        ordinal: u32,
        substitution: Content,
        wanted: Arc<[Wanted]>,
    },
    /// A section on the resource of this type.
    Section(TypeId),
}

impl Asked {
    fn of(ask: &Ask) -> Self {
        match ask {
            Ask::Read(wanted) => Asked::Read(wanted.clone()),
            Ask::ViewRead {
                ordinal,
                substitution,
                wanted,
            } => Asked::ViewRead {
                ordinal: *ordinal,
                substitution: Content::of_substitution(substitution),
                wanted: Arc::clone(wanted),
            },
            Ask::Exclusive(section) => Asked::Section(section.resource),
        }
    }
}

/// What the core replied to a request. A section's product is the body's
/// own work, moved into it, so it is not kept: a re-run runs its section
/// again.
enum Replied {
    Outcomes(Vec<Outcome<Erased>>),
    Viewed(Vec<Viewed<Erased>>),
    Section,
}

impl Replied {
    fn of(reply: &Reply) -> Self {
        match reply {
            Reply::Outcomes(outcomes) => Replied::Outcomes(outcomes.clone()),
            Reply::Viewed(viewed) => Replied::Viewed(viewed.clone()),
            Reply::Product(_) => Replied::Section,
        }
    }
}

/// What a sampled run asked of the core and was replied, in order.
#[derive(Default)]
pub(crate) struct Transcript {
    exchanges: Vec<(Asked, Replied)>,
    /// The request awaiting its reply.
    awaiting: Option<Asked>,
}

impl Transcript {
    /// Notes the request the body just made.
    pub fn asked(&mut self, ask: &Ask) {
        self.awaiting = Some(Asked::of(ask));
    }

    /// Notes the reply to the request the body made last.
    pub fn replied(&mut self, reply: &Reply) {
        let asked = self
            .awaiting
            .take()
            .expect("the core replies only to a request the body made");
        self.exchanges.push((asked, Replied::of(reply)));
    }
}

/// The finished run whose claim of determinism is checked: its node, the
/// path of that node, the key it was filed at and what it returned.
pub(crate) struct First<'a> {
    pub node: NodeKey,
    pub path: Path,
    pub key: Hash128,
    pub outcome: &'a Outcome<Erased>,
}

/// Where a re-run's sections run: on the resources' threads, among the
/// sections in flight, as any section does.
pub(crate) struct Sections<'a> {
    pub in_flight: &'a mut InFlight,
    pub resources: &'a mut Resources,
}

/// Which runs record a transcript, and the re-runs waiting on a section.
pub(crate) struct Reruns {
    /// One in how many bodies started is sampled; unset, none.
    one_in: Option<NonZeroU64>,
    /// How many bodies have started.
    started: u64,
    /// The re-runs waiting on a section, by its serial.
    waiting: BTreeMap<u64, Rerun>,
}

impl Reruns {
    pub fn new(one_in: Option<NonZeroU64>) -> Self {
        Self {
            one_in,
            started: 0,
            waiting: BTreeMap::new(),
        }
    }

    /// A transcript for the body the core starts now, if it is one of the
    /// sample: the first body, then one in every `one_in`.
    pub fn sample(&mut self) -> Option<Transcript> {
        let one_in = self.one_in?;
        let sampled = self.started.is_multiple_of(one_in.get());
        self.started += 1;
        sampled.then(Transcript::default)
    }

    /// Runs the body of `kind` again for the run `first`, which ended
    /// claiming its result deterministic after the exchanges of
    /// `transcript`, until it ends or waits on a section it starts among
    /// `sections`; tells in `events` how its claim proved false, if it did
    /// by then.
    pub fn rerun(
        &mut self,
        first: First<'_>,
        transcript: Transcript,
        kind: &dyn ErasedKind,
        sections: Sections<'_>,
        events: &mut Vec<Event>,
    ) {
        let rerun = Rerun::start(first, transcript, kind);
        self.go_on(rerun, kind, sections, events);
    }

    /// Gives a finished section to the re-run waiting on it, which goes on
    /// as `rerun` says; a section that failed ends it. Returns the delivery
    /// if no re-run waits on it.
    pub fn deliver(
        &mut self,
        delivery: Delivery,
        kinds: &Kinds,
        sections: Sections<'_>,
        events: &mut Vec<Event>,
    ) -> Option<Delivery> {
        let Some(rerun) = self.waiting.remove(&delivery.serial) else {
            return Some(delivery);
        };
        match delivery.product {
            Ok(product) => {
                rerun.mailbox.reply(Reply::Product(product));
                let kind = kinds.get(rerun.kind).expect("a re-run is of a kind it ran");
                self.go_on(rerun, kind, sections, events);
            }
            Err(failure) => rerun.end(Some(ClaimFailure::EndedOutside(failure)), events),
        }
        None
    }

    /// Drops every re-run waiting on a section.
    pub fn clear(&mut self) {
        for (_, rerun) in mem::take(&mut self.waiting) {
            rerun.discard();
        }
    }

    fn go_on(
        &mut self,
        mut rerun: Rerun,
        kind: &dyn ErasedKind,
        sections: Sections<'_>,
        events: &mut Vec<Event>,
    ) {
        let ask = match rerun.replay(kind) {
            Replayed::Ended(failure) => return rerun.end(failure, events),
            Replayed::Section(ask) => ask,
        };
        let Sections {
            in_flight,
            resources,
        } = sections;
        match in_flight.start(&rerun.node, ask, Cancel::default(), resources) {
            Ok(serial) => {
                self.waiting.insert(serial, rerun);
            }
            Err(failure) => rerun.end(Some(ClaimFailure::EndedOutside(failure)), events),
        }
    }
}

/// Where a re-run's replay stopped.
enum Replayed {
    /// It ended, with how its first run's claim proved false, if it did.
    Ended(Option<ClaimFailure>),
    /// At a section as its first run asked, which it runs again.
    Section(SectionAsk),
}

/// A body run again on the replies of its first run.
struct Rerun {
    /// The node of the first run, on whose behalf its sections run.
    node: NodeKey,
    path: Path,
    kind: KindId,
    /// The first run's key, at which the re-run's content is taken.
    key: Hash128,
    /// The first run's content, as if its result were deterministic.
    content: Content,
    exchanges: std::vec::IntoIter<(Asked, Replied)>,
    /// How many requests the re-run has made.
    made: usize,
    mailbox: Arc<Mailbox>,
    body: Body,
}

impl Rerun {
    fn start(first: First<'_>, transcript: Transcript, kind: &dyn ErasedKind) -> Self {
        let content = Content::of_produced(first.outcome, kind, first.key, Unique::ToKey);
        let mailbox = Arc::new(Mailbox::new());
        let body = kind.start(Cx::new(Arc::clone(&mailbox), Cancel::default()));
        Self {
            node: first.node,
            path: first.path,
            kind: kind.recipe().kind,
            key: first.key,
            content,
            exchanges: transcript.exchanges.into_iter(),
            made: 0,
            mailbox,
            body,
        }
    }

    /// Polls the body, replying to each read as its first run was replied,
    /// until it ends, a request differs, or it asks for a section.
    fn replay(&mut self, kind: &dyn ErasedKind) -> Replayed {
        loop {
            let polled = catch_unwind(AssertUnwindSafe(|| {
                self.body
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
            }));
            let ask = match polled {
                Ok(Poll::Ready(produced)) => return Replayed::Ended(self.ended(produced, kind)),
                Ok(Poll::Pending) => match self.mailbox.take_posted() {
                    Posted::Ask(ask) => ask,
                    Posted::TwoRequestsAtOnce => return self.other_request(),
                    Posted::Nothing => {
                        let failure = OutsideFailure::WaitedOutsideCore;
                        return Replayed::Ended(Some(ClaimFailure::EndedOutside(failure)));
                    }
                },
                Err(payload) => {
                    let message = panic_message(&*payload);
                    let failure = OutsideFailure::BodyPanicked { message };
                    return Replayed::Ended(Some(ClaimFailure::EndedOutside(failure)));
                }
            };
            let plain_read_in_view = matches!(ask, Ask::Read(_)) && self.mailbox.has_opened_view();
            let Some((asked, replied)) = self.exchanges.next() else {
                return self.other_request();
            };
            if plain_read_in_view || Asked::of(&ask) != asked {
                return self.other_request();
            }
            self.made += 1;
            let reply = match replied {
                Replied::Outcomes(outcomes) => Reply::Outcomes(outcomes),
                Replied::Viewed(viewed) => Reply::Viewed(viewed),
                Replied::Section => {
                    let Ask::Exclusive(section) = ask else {
                        unreachable!("a request equal to a section's asks for a section")
                    };
                    return Replayed::Section(section);
                }
            };
            self.mailbox.reply(reply);
        }
    }

    /// The re-run's request, the next it makes, is not its first run's.
    fn other_request(&self) -> Replayed {
        Replayed::Ended(Some(ClaimFailure::OtherRequest { at: self.made }))
    }

    /// How the re-run's end shows its first run's claim false, if it does.
    fn ended(&mut self, produced: Produced<Erased>, kind: &dyn ErasedKind) -> Option<ClaimFailure> {
        match produced.claimed() {
            Err(failure) => Some(ClaimFailure::EndedOutside(failure)),
            Ok(_) if !self.exchanges.as_slice().is_empty() => {
                Some(ClaimFailure::EndedEarly { at: self.made })
            }
            Ok((_, Claim::NotDeterministic)) => Some(ClaimFailure::OtherClaim),
            Ok((outcome, Claim::Deterministic)) => {
                let rerun = Content::of_produced(&outcome, kind, self.key, Unique::ToKey);
                (rerun != self.content).then_some(ClaimFailure::OtherContent)
            }
        }
    }

    /// Discards the re-run and tells in `events` how its first run's claim
    /// proved false, if it did.
    fn end(self, failure: Option<ClaimFailure>, events: &mut Vec<Event>) {
        let (snapshot, path, kind) = (self.node.state.snapshot, self.path.clone(), self.kind);
        self.discard();
        if let Some(failure) = failure {
            events.push(Event::ClaimFailed {
                snapshot,
                path,
                kind,
                failure,
            });
        }
    }

    /// Drops the re-run, so that a panic while dropping what its body
    /// holds cannot escape the core.
    fn discard(self) {
        let _ = catch_unwind(AssertUnwindSafe(move || drop(self)));
    }
}
