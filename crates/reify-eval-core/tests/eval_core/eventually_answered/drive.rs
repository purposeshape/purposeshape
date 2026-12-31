//! One run: a fresh core on the walk's schedule, its snapshot made of the
//! family's inputs, or edited from one asked before it, and driven to rest
//! as a host drives it, within bounds, so that a run that would never rest
//! fails instead. Whatever the core tells is held to what may be told there
//! as it is heard, and at each rest to what the family states.

use std::any::Any;
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};

use reify_eval_core::{Builder, Core, Counters, Request, Snapshot, Turn};
use reify_eval_kind_checks::choices::{Among, Bound, Choice, Choices, Plan};

use super::allowance::Allowance;
use super::family::{Family, Sections, Source};
use super::held_sections::HeldSections;
use super::judge::Breach;
use super::kinds::with_the_walks_kinds;
use super::transcript::{Asked, Progress, Told, Transcript};
use crate::toy;

/// The most a run may take before it is stopped as one that never rests.
#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    /// Times a turn comes for ready work.
    pub rounds: Bound,
    /// Sections waited for.
    waits: Bound,
}

impl Bounds {
    /// For a run in the core's own order, which sets the bounds of the
    /// others: far above what a design of a few nodes takes.
    pub const OWN_ORDER: Bounds = Bounds {
        rounds: Self::far_above(10_000),
        waits: Self::far_above(1_000),
    };

    const fn far_above(most: u64) -> Bound {
        let fixed_as = "a number far above what a design of a few nodes takes in the core's own \
                        order";
        Bound { most, fixed_as }
    }

    /// For any order of a case that took `own` in the core's own order: ten
    /// times as much, and ten more. Another order can run a body again, or
    /// break a ring one rest later, but a few times each, not ten.
    pub fn for_a_case_that_took(own: &Ran) -> Self {
        let bound = |own: u64| Bound {
            most: 10 * own + 10,
            fixed_as: "ten times what the case took in the core's own order, and ten more",
        };
        Self {
            rounds: bound(own.rounds),
            waits: bound(own.waits),
        }
    }
}

/// What a run that came to its end took, and what it reached.
pub struct Ran {
    pub made: Vec<Choice>,
    pub rounds: u64,
    pub waits: u64,
    /// Whether work of two priorities was ready at one time.
    pub met_two_ranks: bool,
    /// Whether a request waited for a confirmation (`Drive::waited_for_a_confirmation`).
    pub waited_for_a_confirmation: bool,
    pub told: Told,
}

impl Ran {
    /// Whether a section was let finish ahead of one that started before
    /// it.
    pub fn delivered_out_of_turn(&self) -> bool {
        let mut made = self.made.iter();
        made.any(|choice| choice.among() == Among::Sections && choice.departs())
    }
}

/// A run that broke what it is held to, and the choices it had made.
pub struct Broken {
    pub made: Vec<Choice>,
    pub breach: Breach,
}

/// A core of one family as a run drives it. The held sections come before
/// the core, so that they are let go first where the run fails: the core
/// waits for its sections as it is dropped.
pub struct Drive<'a> {
    family: &'a Family,
    choices: Choices,
    held: Option<HeldSections>,
    core: Core,
    /// The snapshot asked on: the family's own, once it is made.
    snapshot: Snapshot,
    /// What the snapshot was edited from, where an edit made it.
    edited_from: Option<LiveSource>,
    transcript: Transcript,
    /// The round that came next as each request without a budget, on a
    /// snapshot an edit made, was left waiting for an answer with no section
    /// in flight.
    left_waiting_before: Vec<u64>,
    /// The sections in flight, as the core last said.
    running: usize,
    waits: u64,
    most_waits: Bound,
}

/// The snapshot a run's own was edited from, while the host holds it, and
/// the request it asked there, until the host ends it.
struct LiveSource {
    snapshot: Option<Snapshot>,
    request: Option<Request>,
    asked: Asked,
}

/// A core built by `builder` for `family`, with its held sections and its
/// snapshot, made of its inputs.
pub fn core_for(family: &Family, builder: Builder) -> (Option<HeldSections>, Core, Snapshot) {
    let mut core = builder.build();
    let held = match family.sections {
        Sections::None => None,
        Sections::OneAtATime | Sections::TwoAtOnce => Some(HeldSections::add_to(&mut core)),
    };
    let ledger = held.iter().map(HeldSections::input);
    let snapshot = core.snapshot(family.inputs.iter().cloned().chain(ledger));
    (held, core, snapshot)
}

/// `builder`, on the store left by the earlier core of `family`, if any.
fn on_the_earlier_store(family: &Family, builder: Builder) -> Builder {
    let Some(earlier) = &family.earlier else {
        return builder;
    };
    let mut core = with_the_walks_kinds().build();
    let snapshot = core.snapshot(earlier.inputs.iter().cloned());
    let asked: Vec<_> = earlier.asked.iter().collect();
    let (request, _) = toy::evaluate_to_idle(&mut core, &snapshot, &asked);
    core.end(request);
    builder.on_store(core.into_store())
}

impl<'a> Drive<'a> {
    /// A core with the snapshot of `family`; where an edit makes that one,
    /// it is asked for what is asked before the edit, and comes to rest,
    /// first.
    fn on_the_snapshot_of(
        family: &'a Family,
        choices: Choices,
        most_waits: Bound,
    ) -> Result<Self, Breach> {
        let before = family.before_the_edit();
        let builder = with_the_walks_kinds().schedule(choices.clone());
        let builder = on_the_earlier_store(family, builder);
        let (held, core, snapshot) = core_for(before.as_ref().unwrap_or(family), builder);
        let mut drive = Self {
            family,
            choices,
            held,
            core,
            snapshot,
            edited_from: None,
            transcript: Transcript::default(),
            left_waiting_before: Vec::new(),
            running: 0,
            waits: 0,
            most_waits,
        };
        if let Some(before) = before {
            drive.edit(&before)?;
        }
        Ok(drive)
    }

    /// Asks for every path of `before`, whose snapshot this is so far, comes
    /// to rest, and makes the family's snapshot by its edit, the request
    /// left live.
    fn edit(&mut self, before: &Family) -> Result<(), Breach> {
        let (request, asked) = self.open(before, &before.places(), Allowance::Unlimited)?;
        self.rest()?;
        let edited = toy::edited(&self.snapshot, self.family.the_edit());
        self.edited_from = Some(LiveSource {
            snapshot: Some(mem::replace(&mut self.snapshot, edited)),
            request: Some(request),
            asked,
        });
        Ok(())
    }

    /// Does with the snapshot edited from, if any, and its request what
    /// `source` says.
    pub fn leave_the_source(&mut self, source: Source) -> Result<(), Breach> {
        let Some(from) = &mut self.edited_from else {
            return Ok(());
        };
        if source.lets_the_snapshot_go() {
            from.snapshot = None;
        }
        if source.ends_the_request()
            && let Some(request) = from.request.take()
        {
            self.transcript.ended_by_the_host(from.asked);
            self.core.end(request);
        }
        self.hear()
    }

    /// Opens a request for the asked paths at `places`, which may spend
    /// `allowance`.
    pub fn ask(&mut self, places: &[usize], allowance: Allowance) -> Result<Asked, Breach> {
        let (_, asked) = self.open(self.family, places, allowance)?;
        Ok(asked)
    }

    /// Opens a request as `ask` does, for the paths `of` is asked for.
    fn open(
        &mut self,
        of: &Family,
        places: &[usize],
        allowance: Allowance,
    ) -> Result<(Request, Asked), Breach> {
        let demand = of.demand(places);
        let request = self
            .core
            .evaluate(&self.snapshot, demand, allowance.budget());
        let on = (request.id(), self.snapshot.id());
        let (due, at) = (of.due_at(places), self.progress());
        let asked = self.transcript.opened(on, due, allowance.ending(), at);
        self.hear()?;
        let waits_alone = self.running == 0 && self.transcript.is_owed(asked);
        let unlimited = allowance == Allowance::Unlimited;
        if self.edited_from.is_some() && waits_alone && unlimited {
            self.left_waiting_before.push(at.rounds + 1);
        }
        Ok((request, asked))
    }

    /// Whether a request that waited for an answer waited for the
    /// confirmation of what its snapshot inherited (contract 4.4): the round
    /// after it was opened found nothing ready, though no section ran. A
    /// request that waits for anything else to be worked out has made that
    /// ready, but for one that comes for a node ring-breaking started again
    /// and left on a ring as nothing demanded waited on it any more. That
    /// one waits so on any snapshot, so only an edited one is counted.
    fn waited_for_a_confirmation(&self) -> bool {
        let mut rounds = self.left_waiting_before.iter();
        rounds.any(|round| self.choices.found_nothing_ready(*round))
    }

    /// Takes one turn, which comes to rest only where no section runs.
    pub fn turn(&mut self) -> Result<(), Breach> {
        let turn = self.core.turn();
        self.came_to(turn)
    }

    /// Turns and waits until the core is idle, choosing each time which
    /// section finishes; there each request has been told what the family
    /// states.
    pub fn rest(&mut self) -> Result<(), Breach> {
        self.go_on_until(|_| false)?;
        self.transcript.at_rest()
    }

    /// Turns and waits until the core has ended `asked`, or is idle.
    pub fn go_on_until_ended(&mut self, asked: Asked) -> Result<(), Breach> {
        self.go_on_until(|transcript| transcript.has_ended(asked))
    }

    fn go_on_until(&mut self, done: impl Fn(&Transcript) -> bool) -> Result<(), Breach> {
        self.turn()?;
        while self.running > 0 && !done(&self.transcript) {
            self.finish_one();
            let turn = self.core.wait();
            self.came_to(turn)?;
        }
        Ok(())
    }

    /// Holds that the core, which answered `turn`, has the sections in
    /// flight that the bodies started, none where it is idle, and hears
    /// what it told.
    fn came_to(&mut self, turn: Turn) -> Result<(), Breach> {
        self.running = match turn {
            Turn::Idle => 0,
            Turn::SectionsRunning(running) => running,
        };
        if let Some(held) = &self.held {
            held.assert_in_step_with(&self.core, self.running);
        }
        self.hear()
    }

    /// Lets one of the running sections finish, so that the next wait
    /// delivers it and no other.
    fn finish_one(&mut self) {
        self.waits += 1;
        self.most_waits.hold(self.waits, "waits");
        let held = self.held.as_mut();
        let held = held.expect("a family whose nodes run sections says so");
        let resources = held.in_flight();
        let taken = self.choices.choose(Among::Sections, resources.len());
        held.let_one_through(resources[taken]);
    }

    fn hear(&mut self) -> Result<(), Breach> {
        let now = self.progress();
        let mut events = self.core.take_events().into_iter();
        events.try_for_each(|event| self.transcript.hear(event, now))
    }

    fn progress(&self) -> Progress {
        Progress {
            rounds: self.choices.rounds(),
            waits: self.waits,
            in_flight: self.running,
        }
    }

    pub fn counters(&self) -> &Counters {
        self.core.counters()
    }
}

/// Runs `host` on a fresh core of `family` that chooses by `plan`; what it
/// took and what `host` gave, or how it broke. A panic, the core's own or
/// that of a bound, is a breach like any other.
pub fn run<T>(
    family: &Family,
    plan: Plan,
    bounds: Bounds,
    host: impl FnOnce(&mut Drive) -> Result<T, Breach>,
) -> Result<(Ran, T), Broken> {
    let choices = Choices::new(plan, family.offered, bounds.rounds);
    let hosted = || {
        let mut drive = Drive::on_the_snapshot_of(family, choices.clone(), bounds.waits)?;
        let given = host(&mut drive)?;
        choices.assert_followed_to_the_end();
        let waited = drive.waited_for_a_confirmation();
        Ok((drive.waits, waited, drive.transcript.told(), given))
    };
    let ended = catch_unwind(AssertUnwindSafe(hosted));
    let ended = ended.unwrap_or_else(|payload| Err(Breach::Stopped(panic_message(&*payload))));
    let made = choices.made();
    match ended {
        Ok((waits, waited_for_a_confirmation, told, given)) => {
            let ran = Ran {
                made,
                rounds: choices.rounds(),
                waits,
                met_two_ranks: choices.met_two_ranks(),
                waited_for_a_confirmation,
                told,
            };
            Ok((ran, given))
        }
        Err(breach) => Err(Broken { made, breach }),
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    let literal = payload.downcast_ref::<&str>().map(ToString::to_string);
    let formatted = payload.downcast_ref::<String>().cloned();
    let message = literal.or(formatted);
    message.unwrap_or_else(|| String::from("a panic that is no text"))
}
