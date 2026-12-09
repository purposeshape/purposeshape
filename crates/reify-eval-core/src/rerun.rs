//! The debug mode's re-run of a body that claimed its result deterministic
//! (contract 5.6, 4.4): the core cannot check such a claim from outside,
//! so it runs a sample of those bodies again, gives each re-run the answers
//! its first run was given, and compares what it asks and what it returns.

use std::any::TypeId;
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
use crate::mailbox::{Ask, Mailbox, Posted, Reply};
use crate::nonce::Unique;
use crate::outcome::{Erased, Outcome};
use crate::path::Path;
use crate::produced::{Claim, Produced};
use crate::snapshot::SnapshotId;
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
/// again. What a read through a view gave is not yet replayed, so not
/// kept.
enum Replied {
    Outcomes(Vec<Outcome<Erased>>),
    Viewed,
    Section,
}

impl Replied {
    fn of(reply: &Reply) -> Self {
        match reply {
            Reply::Outcomes(outcomes) => Replied::Outcomes(outcomes.clone()),
            Reply::Viewed(_) => Replied::Viewed,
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

/// The finished run whose claim of determinism is checked: where it ran,
/// the key it was filed at and what it returned.
pub(crate) struct First<'a> {
    pub snapshot: SnapshotId,
    pub path: Path,
    pub key: Hash128,
    pub outcome: &'a Outcome<Erased>,
}

/// Which runs record a transcript, and the re-runs of their claims.
pub(crate) struct Reruns {
    /// One in how many bodies started is sampled; unset, none.
    one_in: Option<NonZeroU64>,
    /// How many bodies have started.
    started: u64,
}

impl Reruns {
    pub fn new(one_in: Option<NonZeroU64>) -> Self {
        Self { one_in, started: 0 }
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
    /// `transcript`, and tells in `events` how its claim proved false, if
    /// it did.
    pub fn rerun(
        &mut self,
        first: First<'_>,
        transcript: Transcript,
        kind: &dyn ErasedKind,
        events: &mut Vec<Event>,
    ) {
        let content = Content::of_produced(first.outcome, kind, first.key, Unique::ToKey);
        let mut rerun = Rerun::start(kind, transcript);
        let verdict = rerun.replay(kind, first.key, content);
        rerun.discard();
        if let Verdict::Failed(failure) = verdict {
            events.push(Event::ClaimFailed {
                snapshot: first.snapshot,
                path: first.path,
                kind: kind.recipe().kind,
                failure,
            });
        }
    }
}

/// How a re-run ended.
enum Verdict {
    /// As its first run did.
    Agreed,
    Failed(ClaimFailure),
    /// At a request the re-run is not yet given.
    Unserved,
}

/// A body run again on the replies of its first run.
struct Rerun {
    exchanges: std::vec::IntoIter<(Asked, Replied)>,
    /// How many requests the re-run has made.
    made: usize,
    mailbox: Arc<Mailbox>,
    body: Body,
}

impl Rerun {
    fn start(kind: &dyn ErasedKind, transcript: Transcript) -> Self {
        let mailbox = Arc::new(Mailbox::new());
        let body = kind.start(Cx::new(Arc::clone(&mailbox), Cancel::default()));
        Self {
            exchanges: transcript.exchanges.into_iter(),
            made: 0,
            mailbox,
            body,
        }
    }

    /// Polls the body, replying to each request as its first run was
    /// replied, until it ends or a request differs; a result is compared
    /// with `content`, the first run's, as filed at `key`.
    fn replay(&mut self, kind: &dyn ErasedKind, key: Hash128, content: Content) -> Verdict {
        loop {
            let polled = catch_unwind(AssertUnwindSafe(|| {
                self.body
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
            }));
            let ask = match polled {
                Ok(Poll::Ready(produced)) => return self.ended(produced, kind, key, content),
                Ok(Poll::Pending) => match self.mailbox.take_posted() {
                    Posted::Ask(ask) => ask,
                    Posted::TwoRequestsAtOnce => return self.other_request(),
                    Posted::Nothing => {
                        let failure = OutsideFailure::WaitedOutsideCore;
                        return Verdict::Failed(ClaimFailure::EndedOutside(failure));
                    }
                },
                Err(payload) => {
                    let message = panic_message(&*payload);
                    let failure = OutsideFailure::BodyPanicked { message };
                    return Verdict::Failed(ClaimFailure::EndedOutside(failure));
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
            match replied {
                Replied::Outcomes(outcomes) => self.mailbox.reply(Reply::Outcomes(outcomes)),
                Replied::Viewed | Replied::Section => return Verdict::Unserved,
            }
        }
    }

    /// The re-run's request, the next it makes, is not its first run's.
    fn other_request(&self) -> Verdict {
        Verdict::Failed(ClaimFailure::OtherRequest { at: self.made })
    }

    /// What the re-run's end shows of its first run's claim.
    fn ended(
        &mut self,
        produced: Produced<Erased>,
        kind: &dyn ErasedKind,
        key: Hash128,
        content: Content,
    ) -> Verdict {
        let failure = match produced.claimed() {
            Err(failure) => ClaimFailure::EndedOutside(failure),
            Ok(_) if !self.exchanges.as_slice().is_empty() => {
                ClaimFailure::EndedEarly { at: self.made }
            }
            Ok((_, Claim::NotDeterministic)) => ClaimFailure::OtherClaim,
            Ok((outcome, Claim::Deterministic)) => {
                let rerun = Content::of_produced(&outcome, kind, key, Unique::ToKey);
                if rerun == content {
                    return Verdict::Agreed;
                }
                ClaimFailure::OtherContent
            }
        };
        Verdict::Failed(failure)
    }

    /// Drops the re-run, so that a panic while dropping what its body
    /// holds cannot escape the core.
    fn discard(self) {
        let _ = catch_unwind(AssertUnwindSafe(move || drop(self)));
    }
}
