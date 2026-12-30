//! One run: a fresh core on the walk's schedule, asked and driven to rest
//! as a host drives it, within bounds, so that a run that would never rest
//! fails instead.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use reify_eval_core::{Budget, Builder, Core, Counters, Event, Request, Snapshot, Turn};

use super::choices::{Among, Choice, Choices, Plan};
use super::family::{Family, Sections};
use super::held_sections::HeldSections;
use super::judge::Breach;
use super::kinds::with_the_walks_kinds;
use crate::toy;

/// The most a run may take before it is stopped as one that never rests.
#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    /// Times a turn comes for ready work.
    rounds: u64,
    /// Sections waited for.
    waits: u64,
}

impl Bounds {
    /// For a run in the core's own order, which sets the bounds of the
    /// others: far above what a design of a few nodes takes.
    pub const OWN_ORDER: Bounds = Bounds {
        rounds: 10_000,
        waits: 1_000,
    };

    /// For any order of a case that took `own` in the core's own order: ten
    /// times as much, and ten more. Another order can run a body again, or
    /// break a ring one rest later, but a few times each, not ten.
    pub fn for_a_case_that_took(own: &Ran) -> Self {
        Self {
            rounds: 10 * own.rounds + 10,
            waits: 10 * own.waits + 10,
        }
    }
}

/// What a run that came to its end took.
pub struct Ran {
    pub made: Vec<Choice>,
    pub rounds: u64,
    pub waits: u64,
    /// Whether work of two priorities was ready at one time.
    pub met_two_ranks: bool,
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

/// A request, and the places in `Family::asked` it demands.
pub struct Asked {
    pub request: Request,
    pub places: Vec<usize>,
}

/// A core of one family as a run drives it. The held sections come before
/// the core, so that they are let go first where the run fails: the core
/// waits for its sections as it is dropped.
pub struct Drive<'a> {
    family: &'a Family,
    choices: Choices,
    held: Option<HeldSections>,
    core: Core,
    snapshot: Snapshot,
    waits: u64,
    most_waits: u64,
}

/// A core built by `builder` for `family`, with its held sections and its
/// one snapshot.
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
    fn new(family: &'a Family, choices: Choices, most_waits: u64) -> Self {
        let builder = with_the_walks_kinds().schedule(choices.clone());
        let builder = on_the_earlier_store(family, builder);
        let (held, core, snapshot) = core_for(family, builder);
        Self {
            family,
            choices,
            held,
            core,
            snapshot,
            waits: 0,
            most_waits,
        }
    }

    /// Opens a request for the asked paths at `places`, in that order.
    pub fn ask(&mut self, places: &[usize], budget: Budget) -> Asked {
        let demand = self.family.demand(places);
        let request = self.core.evaluate(&self.snapshot, demand, budget);
        Asked {
            request,
            places: places.to_vec(),
        }
    }

    /// Turns and waits until the core is idle, choosing each time which
    /// section finishes.
    pub fn rest(&mut self) {
        let mut turn = self.core.turn();
        while let Turn::SectionsRunning(running) = turn {
            self.finish_one_of(running);
            turn = self.core.wait();
        }
    }

    /// Lets one of the `running` sections finish, so that the next wait
    /// delivers it and no other.
    fn finish_one_of(&mut self, running: usize) {
        self.waits += 1;
        assert!(
            self.waits <= self.most_waits,
            "the run is not at rest after {} waits, the most it may take",
            self.most_waits
        );
        let held = self.held.as_mut();
        let held = held.expect("a family whose nodes run sections says so");
        let resources = held.in_flight(&self.core, running);
        let taken = self.choices.choose(Among::Sections, resources.len());
        held.let_one_through(resources[taken]);
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        self.core.take_events()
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
        let mut drive = Drive::new(family, choices.clone(), bounds.waits);
        let given = host(&mut drive)?;
        choices.assert_followed_to_the_end();
        Ok((drive.waits, given))
    };
    let ended = catch_unwind(AssertUnwindSafe(hosted));
    let ended = ended.unwrap_or_else(|payload| Err(Breach::Stopped(panic_message(&*payload))));
    let made = choices.made();
    match ended {
        Ok((waits, given)) => {
            let ran = Ran {
                made,
                rounds: choices.rounds(),
                waits,
                met_two_ranks: choices.met_two_ranks(),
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
