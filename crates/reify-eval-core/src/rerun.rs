//! The debug mode's re-runs of a sample of runs (contract 5.6, 4.4), each
//! given the answers its first run was given, in order. Two checks share
//! them. A body that claimed its result deterministic is run again, and
//! what it asks and returns is compared with its first run: the core
//! cannot check such a claim from outside. A run that returned last time's
//! value again is run again cold, handed nothing from last time, and its
//! kind is asked whether that value is within its tolerance of the cold
//! one (`Kind::within_tolerance`). Each check draws its sample as a run
//! finishes, among the runs it applies to: the first, then one in every n.
//! A run dropped before it finishes takes no place in either sample.

use std::any::TypeId;
use std::collections::BTreeMap;
use std::mem;
use std::num::NonZeroU64;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use crate::cancel::Cancel;
use crate::content::Content;
use crate::counters::Counters;
use crate::cx::Cx;
use crate::erased_kind::{Body, ErasedKind};
use crate::event::{ClaimFailure, Event};
use crate::failure::{OutsideFailure, panic_message};
use crate::fingerprint::{Canon, Described, Fingerprinted};
use crate::hash::Hash128;
use crate::index::NodeKey;
use crate::kind_id::KindId;
use crate::kinds::Kinds;
use crate::mailbox::{Ask, Mailbox, Posted, Reply, SectionAsk, Viewed};
use crate::outcome::{Erased, Outcome};
use crate::path::Path;
use crate::path_table::PathTable;
use crate::previous::returned_again;
use crate::produced::{Claim, Produced};
use crate::read_answers::ReadAnswers;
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
#[derive(Clone)]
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

/// What a run that may be sampled asked of the core and was replied, in
/// order.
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

/// A finished run, which the debug mode may re-run: its node, its kind,
/// the key it was filed at, what it returned, what it stands by, and last
/// time's outcome where it was handed it.
pub(crate) struct First<'a> {
    pub node: NodeKey,
    pub kind: KindId,
    pub key: Hash128,
    pub outcome: &'a Outcome<Erased>,
    pub claim: Claim,
    pub given: Option<&'a Outcome<Erased>>,
}

/// Where a re-run's sections run: on the resources' threads, among the
/// sections in flight, as any section does.
pub(crate) struct Sections<'a> {
    pub in_flight: &'a mut InFlight,
    pub resources: &'a mut Resources,
}

/// Where a re-run is told: that it ran, and whether its check was made
/// only in part or not at all, among the counters; how its first run's
/// claim proved false, among the events.
pub(crate) struct Told<'a> {
    pub events: &'a mut Vec<Event>,
    pub counters: &'a mut Counters,
}

/// One in how many of the runs each check applies to the debug mode runs
/// again; unset, none.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Sampling {
    /// Of the runs that stand by a claim of determinism
    /// (`Builder::rerun_claims`).
    pub claims: Option<NonZeroU64>,
    /// Of the runs that returned last time's value again
    /// (`Builder::rerun_returned_again`).
    pub returned_again: Option<NonZeroU64>,
}

/// One check's sample of the runs offered to it: the first, then one in
/// every `one_in`.
struct Sample {
    one_in: Option<NonZeroU64>,
    /// How many runs have been offered.
    seen: u64,
}

impl Sample {
    fn new(one_in: Option<NonZeroU64>) -> Self {
        Self { one_in, seen: 0 }
    }

    fn is_set(&self) -> bool {
        self.one_in.is_some()
    }

    /// Whether the run offered now is drawn.
    fn draw(&mut self) -> bool {
        let Some(one_in) = self.one_in else {
            return false;
        };
        let drawn = self.seen.is_multiple_of(one_in.get());
        self.seen += 1;
        drawn
    }
}

/// Which runs record a transcript, each check's sample, and the re-runs
/// waiting on a section.
pub(crate) struct Reruns {
    claims: Sample,
    returned_again: Sample,
    /// The re-runs waiting on a section, by its serial.
    waiting: BTreeMap<u64, Rerun>,
}

impl Reruns {
    pub fn new(sampling: Sampling) -> Self {
        Self {
            claims: Sample::new(sampling.claims),
            returned_again: Sample::new(sampling.returned_again),
            waiting: BTreeMap::new(),
        }
    }

    /// A transcript for the body the core starts now, if a check may draw
    /// its run as it finishes: every body where claims are sampled, and
    /// every run handed a value from last time (`handed_a_value`) where
    /// results returned again are. It draws nothing.
    pub fn record(&self, handed_a_value: bool) -> Option<Transcript> {
        let recorded = self.claims.is_set() || (self.returned_again.is_set() && handed_a_value);
        recorded.then(Transcript::default)
    }

    /// Re-runs the finished run `first`, recorded in `transcript`, if a
    /// check applies to it and draws it: a claim's check where it stands
    /// by a claim of determinism, a tolerance check where it returned last
    /// time's value again. Runs its body again until it ends or waits on a
    /// section it starts among `sections`, and tells in `told` that it
    /// re-ran and how it ended, if it did by then. A run that returned a
    /// value again used `previous`, so it stands by no claim, and the two
    /// checks never both apply.
    pub fn rerun(
        &mut self,
        first: First<'_>,
        transcript: Option<Transcript>,
        kinds: &Kinds,
        paths: &PathTable,
        sections: Sections<'_>,
        told: Told<'_>,
    ) {
        let (sample, applies) = match (first.claim, first.given, first.outcome) {
            (Claim::Deterministic, _, _) => (&mut self.claims, Applies::Claim),
            (Claim::NotDeterministic, Some(given), Outcome::Value(again))
                if returned_again(first.outcome, given) =>
            {
                (&mut self.returned_again, Applies::ReturnedAgain(again))
            }
            (Claim::NotDeterministic, ..) => return,
        };
        let (true, Some(transcript)) = (sample.draw(), transcript) else {
            return;
        };
        let kind = kinds.get(first.kind).expect("a body ran of this kind");
        let check = match applies {
            Applies::Claim => Check::Claim {
                key: first.key,
                content: Content::of_deterministic(first.outcome, kind, first.key),
            },
            Applies::ReturnedAgain(again) => Check::ReturnedAgain {
                again: Arc::clone(again),
            },
        };
        check.count_rerun(told.counters);
        let path = paths.path(first.node.path);
        let rerun = Rerun::start(&first, path, check, transcript, kind);
        self.go_on(rerun, kind, sections, told);
    }

    /// Gives a finished section to the re-run waiting on it, which goes on
    /// as `rerun` says, telling in `told` how it ended; a section that
    /// failed ends it. Returns the delivery if no re-run waits on it.
    pub fn deliver(
        &mut self,
        delivery: Delivery,
        kinds: &Kinds,
        sections: Sections<'_>,
        told: Told<'_>,
    ) -> Option<Delivery> {
        let Some(rerun) = self.waiting.remove(&delivery.serial) else {
            return Some(delivery);
        };
        match delivery.product {
            Ok(product) => {
                rerun.mailbox.reply(Reply::Product(product));
                let kind = kinds.get(rerun.kind).expect("a re-run is of a kind it ran");
                self.go_on(rerun, kind, sections, told);
            }
            Err(failure) => {
                let judged = rerun.check.ended_outside(failure);
                rerun.end(judged, told);
            }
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
        told: Told<'_>,
    ) {
        let ask = match rerun.replay(kind) {
            Replayed::Ended(judged) => return rerun.end(judged, told),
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
            Err(failure) => {
                let judged = rerun.check.ended_outside(failure);
                rerun.end(judged, told);
            }
        }
    }
}

/// Which check applies to a finished run, decided before its sample draws
/// it: what the check is built from once it is drawn.
enum Applies<'a> {
    /// The run stands by a claim of determinism.
    Claim,
    /// The run returned `again`, last time's value, again.
    ReturnedAgain(&'a Arc<Erased>),
}

/// What a re-run checks of its first run.
enum Check {
    /// Its claim of determinism: the re-run's content, taken at the first
    /// run's `key`, and its requests are compared with the first run's
    /// `content`, taken as if its result were deterministic, and requests.
    Claim { key: Hash128, content: Content },
    /// That `again`, last time's value it returned again, is within its
    /// kind's tolerance of the outcome the re-run gives cold. Every event
    /// that keeps the re-run from a cold outcome on its run's answers
    /// leaves it not judged, never reported, as does a kind that could not
    /// say, or panicked when asked.
    ReturnedAgain { again: Arc<Erased> },
}

impl Check {
    /// What a re-run that ended with `failure` outside the inputs shows.
    fn ended_outside(&self, failure: OutsideFailure) -> Judged {
        match self {
            Check::Claim { .. } => Judged::failed(ClaimFailure::EndedOutside(failure)),
            Check::ReturnedAgain { .. } => Judged::in_part(),
        }
    }

    /// What a re-run whose request `at`, counted from 0, is not its first
    /// run's shows: through a view it may differ (O2), so a result returned
    /// again cannot be judged.
    fn other_request(&self, at: usize) -> Judged {
        match self {
            Check::Claim { .. } => Judged::failed(ClaimFailure::OtherRequest { at }),
            Check::ReturnedAgain { .. } => Judged::in_part(),
        }
    }

    /// Counts in `counters` a re-run made for this check.
    fn count_rerun(&self, counters: &mut Counters) {
        match self {
            Check::Claim { .. } => counters.count_determinism_rerun(),
            Check::ReturnedAgain { .. } => counters.count_tolerance_rerun(),
        }
    }

    /// Counts in `counters` a re-run whose check was made only in part.
    fn count_in_part(&self, counters: &mut Counters) {
        match self {
            Check::Claim { .. } => counters.count_rerun_not_compared_by_bits(),
            Check::ReturnedAgain { .. } => counters.count_tolerance_rerun_not_judged(),
        }
    }
}

/// What a re-run's end showed of its first run.
struct Judged {
    /// How the first run's claim proved false, if it did.
    failure: Option<ClaimFailure>,
    /// Whether the check was made only in part, or not at all. Of a claim:
    /// the re-run ended claiming determinism with a value its kind does not
    /// hash by value, having made every request its first run made, so
    /// only the requests were compared. Of a result returned again: the
    /// re-run reached no cold outcome on its run's answers, or its kind
    /// could not say, or panicked when asked.
    in_part: bool,
}

impl Judged {
    fn failed(failure: ClaimFailure) -> Self {
        Self {
            failure: Some(failure),
            in_part: false,
        }
    }

    /// A check made in full that found nothing.
    fn held() -> Self {
        Self {
            failure: None,
            in_part: false,
        }
    }

    /// A check made only in part, or not at all, that found nothing.
    fn in_part() -> Self {
        Self {
            failure: None,
            in_part: true,
        }
    }
}

/// Where a re-run's replay stopped.
enum Replayed {
    /// It ended, with what that showed of its first run.
    Ended(Judged),
    /// At a section as its first run asked, which it runs again.
    Section(SectionAsk),
}

/// A body run again on the replies of its first run, handed nothing from
/// last time.
struct Rerun {
    /// The node of the first run, on whose behalf its sections run.
    node: NodeKey,
    path: Path,
    kind: KindId,
    check: Check,
    /// What the first run asked and was replied, in order: kept whole, so
    /// that a tolerance check can show its kind every plain read's answer.
    exchanges: Vec<(Asked, Replied)>,
    /// How many requests the re-run has made: its place in `exchanges`.
    made: usize,
    mailbox: Arc<Mailbox>,
    body: Body,
}

impl Rerun {
    fn start(
        first: &First<'_>,
        path: Path,
        check: Check,
        transcript: Transcript,
        kind: &dyn ErasedKind,
    ) -> Self {
        let mailbox = Arc::new(Mailbox::new(None));
        let body = kind.start(Cx::new(Arc::clone(&mailbox), Cancel::default()));
        Self {
            node: first.node,
            path,
            kind: first.kind,
            check,
            exchanges: transcript.exchanges,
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
                        return Replayed::Ended(self.check.ended_outside(failure));
                    }
                },
                Err(payload) => {
                    let message = panic_message(&*payload);
                    let failure = OutsideFailure::BodyPanicked { message };
                    return Replayed::Ended(self.check.ended_outside(failure));
                }
            };
            let plain_read_in_view = matches!(ask, Ask::Read(_)) && self.mailbox.has_opened_view();
            let Some((asked, replied)) = self.exchanges.get(self.made) else {
                return self.other_request();
            };
            if plain_read_in_view || Asked::of(&ask) != *asked {
                return self.other_request();
            }
            let replied = replied.clone();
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
        Replayed::Ended(self.check.other_request(self.made))
    }

    /// What the re-run's end shows of its first run.
    fn ended(&mut self, produced: Produced<Erased>, kind: &dyn ErasedKind) -> Judged {
        let claimed = match produced.claimed() {
            Ok(claimed) => claimed,
            Err(failure) => return self.check.ended_outside(failure),
        };
        match &self.check {
            Check::Claim { key, content } => {
                let early = (self.made < self.exchanges.len()).then_some(self.made);
                ended_by_claim(claimed, early, *key, content, kind)
            }
            Check::ReturnedAgain { again } => {
                let (cold, _) = claimed;
                let read = ReadAnswers::new(plain_reads(&self.exchanges));
                let said = catch_unwind(AssertUnwindSafe(|| {
                    kind.within_tolerance(&**again, &cold, &read)
                }));
                match said {
                    Ok(Some(true)) => Judged::held(),
                    Ok(Some(false)) => Judged::failed(ClaimFailure::BeyondTolerance),
                    Ok(None) => Judged::in_part(),
                    Err(payload) => {
                        // A kind that panics when asked cannot say (contract
                        // Part C, esc-11889-4, choice (c)). Its payload is
                        // dropped as `discard` drops a re-run, so that a
                        // panic while dropping it cannot escape the core.
                        let _ = catch_unwind(AssertUnwindSafe(move || drop(payload)));
                        Judged::in_part()
                    }
                }
            }
        }
    }

    /// Discards the re-run and tells in `told` what its end showed: how
    /// its first run's claim proved false, if it did, and whether its
    /// check was made only in part.
    fn end(self, judged: Judged, told: Told<'_>) {
        let (snapshot, path, kind) = (self.node.state.snapshot, self.path.clone(), self.kind);
        if judged.in_part {
            self.check.count_in_part(told.counters);
        }
        self.discard();
        if let Some(failure) = judged.failure {
            told.events.push(Event::ClaimFailed {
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

/// What the end of a claim's re-run that returned `claimed` shows, the
/// first run's `content` taken at `key`. `early`: after how many requests
/// it ended, where that is before making every request its first run made.
fn ended_by_claim(
    (outcome, claim): (Outcome<Erased>, Claim),
    early: Option<usize>,
    key: Hash128,
    content: &Content,
    kind: &dyn ErasedKind,
) -> Judged {
    if let Some(at) = early {
        return Judged::failed(ClaimFailure::EndedEarly { at });
    }
    if claim == Claim::NotDeterministic {
        return Judged::failed(ClaimFailure::OtherClaim);
    }
    let rerun = Content::of_deterministic(&outcome, kind, key);
    let requests_alone = matches!(
        &outcome,
        Outcome::Value(value) if kind.content(&**value).is_none()
    );
    Judged {
        failure: (rerun != *content).then_some(ClaimFailure::OtherContent),
        in_part: requests_alone,
    }
}

/// The plain reads among `exchanges`, each with the outcomes replied.
fn plain_reads(exchanges: &[(Asked, Replied)]) -> Vec<(&[Wanted], &[Outcome<Erased>])> {
    exchanges
        .iter()
        .filter_map(|exchange| match exchange {
            (Asked::Read(wanted), Replied::Outcomes(outcomes)) => {
                Some((wanted.as_slice(), outcomes.as_slice()))
            }
            _ => None,
        })
        .collect()
}

/// Where each check's sample stands, and the re-runs waiting.
impl Fingerprinted for Reruns {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Reruns {
            claims,
            returned_again,
            waiting,
        } = self;
        canon.item(claims)?;
        canon.item(returned_again)?;
        canon.quiet(waiting.is_empty())
    }
}

/// Which run offered next is drawn.
impl Fingerprinted for Sample {
    fn describe(&self, canon: &mut Canon) -> Described {
        let Sample { one_in, seen } = self;
        match one_in {
            Some(one_in) => canon.tag("sampled").number(seen % one_in.get()),
            None => canon.tag("unsampled"),
        };
        Ok(())
    }
}
