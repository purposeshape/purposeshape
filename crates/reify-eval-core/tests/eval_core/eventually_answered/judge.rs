//! What a run is held to: every request is told exactly one answer at each
//! path it demands, final or, where a failure outside the inputs leaves the
//! path without one, pending; and each answer is the one a fresh core built
//! without a schedule, on an empty store, gives where it is asked for that
//! path alone.

use std::fmt;
use std::ops::BitOrAssign;

use reify_eval_core::{
    Answer, Budget, Event, Failure, OutsideFailure, RequestError, ResourceDeath,
};

use super::choices::Plan;
use super::drive::{Asked, Bounds, Broken, core_for, run};
use super::family::{Family, shown};
use super::kinds::with_the_walks_kinds;
use crate::toy::{self, Got};

/// How a run broke what it is held to.
#[derive(Debug)]
pub enum Breach {
    /// It panicked: past its bounds, in the core, or because something
    /// other than its choices decided it.
    Stopped(String),
    /// A path a request demands was told another number of times than once.
    NotToldOnce { path: String, told: Vec<Got> },
    ToldOtherwise {
        path: String,
        told: Box<Got>,
        asked_alone: Box<Got>,
    },
    /// A request was told of a path it does not demand.
    NotDemanded(String),
    /// The core ended a request that nothing should end, or ended one twice.
    Ended(Vec<RequestError>),
    /// The core told something no walk's design gives it to tell.
    Stray(String),
}

impl fmt::Display for Breach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Breach::Stopped(message) => write!(f, "the run stopped: {message}"),
            Breach::NotToldOnce { path, told } => write!(
                f,
                "at rest, {path} has been told {} answers where one is due: {told:?}",
                told.len()
            ),
            Breach::ToldOtherwise {
                path,
                told,
                asked_alone,
            } => write!(
                f,
                "{path} is told {told:?}, where a fresh core built without a schedule and asked \
                 for it alone answers {asked_alone:?}"
            ),
            Breach::NotDemanded(path) => write!(f, "a request is told of {path}, not demanded"),
            Breach::Ended(errors) => write!(f, "the core ended a request with {errors:?}"),
            Breach::Stray(event) => write!(f, "the core told {event}"),
        }
    }
}

/// The answer at each path of a family to a request for it alone, on a
/// fresh core built without a schedule.
pub struct Judge<'a> {
    family: &'a Family,
    asked_alone: Vec<Got>,
}

impl<'a> Judge<'a> {
    /// Asks a fresh core for each path of `family`. Each is first asked of
    /// a core on the walk's schedule in its own order, which is bounded, so
    /// that a request that never rests fails here and does not hang; such
    /// a failure is given with the place of its path in `Family::asked`.
    ///
    /// # Panics
    ///
    /// If the paths that answer "cycle" are not those the family says are on
    /// a ring, or those that are pending not those it says are.
    pub fn of(family: &'a Family) -> Result<Self, (usize, Broken)> {
        let mut asked_alone = Vec::new();
        for at in 0..family.asked.len() {
            run(family, Plan::OWN_ORDER, Bounds::OWN_ORDER, |drive| {
                drive.ask(&[at], Budget::unlimited());
                drive.rest();
                Ok(())
            })
            .map_err(|broken| (at, broken))?;
            asked_alone.push(asked_of_a_fresh_core(family, at));
        }
        let judge = Self {
            family,
            asked_alone,
        };
        judge.assert_the_family_says_so();
        Ok(judge)
    }

    fn assert_the_family_says_so(&self) {
        let answers = self.family.asked.iter().zip(&self.asked_alone);
        for (path, answer) in answers {
            assert_eq!(
                is_cycle(answer),
                self.family.on_a_ring.contains(path),
                "{}: whether {} answers \"cycle\" asked alone, and whether the design puts it on \
                 a ring; it answers {answer:?}",
                self.family.name,
                shown(path)
            );
            assert_eq!(
                is_pending(answer),
                self.family.pending.contains(path),
                "{}: whether {} is pending asked alone, and whether the design leaves it so; it \
                 answers {answer:?}",
                self.family.name,
                shown(path)
            );
        }
    }

    /// What `events` told `asked` at each path it demands, in the order it
    /// demands them.
    fn told(&self, events: &[Event], asked: &Asked) -> Result<Vec<Vec<Got>>, Breach> {
        let mut told = vec![Vec::new(); asked.places.len()];
        for (path, answer) in toy::answers(events, asked.request.id()) {
            let mut places = asked.places.iter();
            let Some(at) = places.position(|at| self.family.asked[*at] == path) else {
                return Err(Breach::NotDemanded(shown(&path)));
            };
            told[at].push(toy::got(answer));
        }
        Ok(told)
    }

    /// Holds that `events` tell `asked`, which nothing ends, one answer at
    /// each path it demands, that of a core asked for the path alone; what
    /// it was told of.
    pub fn told_everything(&self, events: &[Event], asked: &Asked) -> Result<Told, Breach> {
        no_stray(events)?;
        let endings = toy::endings(events, asked.request.id());
        if !endings.is_empty() {
            return Err(Breach::Ended(endings));
        }
        let told = self.told(events, asked)?;
        for (at, told) in asked.places.iter().zip(&told) {
            let [told] = told.as_slice() else {
                return Err(self.not_told_once(*at, told));
            };
            self.is_as_asked_alone(*at, told)?;
        }
        let told = || told.iter().flatten();
        Ok(Told {
            cycle: told().any(is_cycle),
            pending: told().any(is_pending),
        })
    }

    /// Holds that `events` either tell `asked`, which has a time budget,
    /// everything, or tell it once that its time ran out, and before that
    /// at most one answer at each path, that of a core asked for the path
    /// alone; whether its time ran out.
    pub fn told_everything_or_ended(
        &self,
        events: &[Event],
        asked: &Asked,
    ) -> Result<bool, Breach> {
        let endings = toy::endings(events, asked.request.id());
        if endings.is_empty() {
            return self.told_everything(events, asked).map(|_| false);
        }
        if !matches!(*endings, [RequestError::TimeBudgetExhausted { .. }]) {
            return Err(Breach::Ended(endings));
        }
        let told = self.told(events, asked)?;
        for (at, told) in asked.places.iter().zip(&told) {
            match told.as_slice() {
                [] => {}
                [told] => self.is_as_asked_alone(*at, told)?,
                _ => return Err(self.not_told_once(*at, told)),
            }
        }
        Ok(true)
    }

    fn not_told_once(&self, at: usize, told: &[Got]) -> Breach {
        Breach::NotToldOnce {
            path: self.family.shown(&[at]),
            told: told.to_vec(),
        }
    }

    fn is_as_asked_alone(&self, at: usize, told: &Got) -> Result<(), Breach> {
        let asked_alone = &self.asked_alone[at];
        if alike(told, asked_alone) {
            return Ok(());
        }
        Err(Breach::ToldOtherwise {
            path: self.family.shown(&[at]),
            told: Box::new(told.clone()),
            asked_alone: Box::new(asked_alone.clone()),
        })
    }
}

/// What some request was told of.
#[derive(Debug, Clone, Copy, Default)]
pub struct Told {
    pub cycle: bool,
    pub pending: bool,
}

impl BitOrAssign for Told {
    fn bitor_assign(&mut self, other: Self) {
        self.cycle |= other.cycle;
        self.pending |= other.pending;
    }
}

/// Whether `told` is the answer `asked_alone` is. Two pending answers are
/// alike where one death of one resource left the path so: the body whose
/// section killed it is told that the section panicked, and one that asks
/// for a section later that the resource is dead.
fn alike(told: &Got, asked_alone: &Got) -> bool {
    let death = death_told_of(told);
    told == asked_alone || (death.is_some() && death == death_told_of(asked_alone))
}

/// The resource a section's panic killed, and the panic's message, where
/// that left the path `got` is told of pending.
fn death_told_of(got: &Got) -> Option<(&str, &str)> {
    match got {
        Got::Pending(
            OutsideFailure::SectionPanicked { resource, message }
            | OutsideFailure::ResourceDead {
                resource,
                death: ResourceDeath::SectionPanicked { message },
            },
        ) => Some((resource, message)),
        _ => None,
    }
}

fn is_pending(got: &Got) -> bool {
    matches!(got, Got::Pending(_))
}

fn is_cycle(got: &Got) -> bool {
    *got == Got::Failed(Failure::Cycle)
}

/// Holds that `events` are final and pending answers and endings alone: no kind of
/// the walks publishes a partial or a note, and no core of them is in the
/// debug mode.
fn no_stray(events: &[Event]) -> Result<(), Breach> {
    let is_stray = |event: &&Event| match event {
        Event::Answered { answer, .. } => matches!(answer, Answer::Intermediate(_)),
        Event::Ended { .. } => false,
        _ => true,
    };
    let stray = events.iter().find(is_stray);
    stray.map_or(Ok(()), |event| Err(Breach::Stray(format!("{event:?}"))))
}

/// The answer to a request for the asked path at `at` alone, on a fresh
/// core built without a schedule whose sections wait for nothing.
fn asked_of_a_fresh_core(family: &Family, at: usize) -> Got {
    let (held, mut core, snapshot) = core_for(family, with_the_walks_kinds());
    drop(held);
    let path = &family.asked[at];
    let (request, events) = toy::evaluate_to_rest(&mut core, &snapshot, &[path]);
    toy::got(toy::the_answer(&events, &request, path))
}
