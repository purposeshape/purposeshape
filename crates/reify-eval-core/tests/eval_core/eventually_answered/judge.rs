//! How a run breaks what it is held to, and the holding of each family to a
//! fresh core: asked for one path alone, it gives the answer the family
//! states there.

use std::fmt;

use reify_eval_core::{OutsideFailure, RequestError, ResourceDeath};
use reify_eval_kind_checks::choices::Plan;
use reify_eval_kind_checks::orders::{self, Stopped};

use super::allowance::Allowance;
use super::drive::{Bounds, core_for, run};
use super::family::Family;
use super::kinds::with_the_walks_kinds;
use super::transcript::is_due;
use crate::toy::{self, Got};

#[derive(Debug)]
pub enum Breach {
    /// It panicked: past its bounds, in the core, or because something
    /// other than its choices decided it.
    Stopped(String),
    /// At rest, a live request has been told nothing at a path it demands.
    Untold(String),
    ToldOtherwise {
        path: String,
        told: Box<Got>,
        due: Box<Got>,
    },
    /// A request was told at a path what may not follow what it was told
    /// there before.
    ToldAgain {
        path: String,
        before: Option<Box<Got>>,
        then: Box<Got>,
    },
    /// A request was told of a path it does not demand.
    NotDemanded(String),
    /// An event names a request the run did not open on that snapshot.
    NotOpened(String),
    /// An event names a request the core had ended.
    ToldOnceEnded(String),
    /// The core ended a request that no budget of it ends so.
    EndedWith(RequestError),
    /// The core ended a request it had told at every path it demands.
    EndedOwedNothing(RequestError),
    /// A budget as large as the most rounds a run may take still ended its
    /// request in some order.
    EndedByAnyBudget(u32),
    /// The core told something no walk's design gives it to tell: no kind
    /// of the walks publishes a partial or a note, and no core of them is
    /// in the debug mode.
    Stray(String),
}

/// A run that broke what it is held to, and the choices it had made.
pub type Broken = orders::Broken<Breach>;

impl From<Stopped> for Breach {
    fn from(Stopped(message): Stopped) -> Self {
        Breach::Stopped(message)
    }
}

impl fmt::Display for Breach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Breach::Stopped(message) => write!(f, "the run stopped: {message}"),
            Breach::Untold(path) => {
                write!(f, "at rest, a live request has been told nothing at {path}")
            }
            Breach::ToldOtherwise { path, told, due } => {
                write!(f, "{path} is told {told:?}, where the design gives {due:?}")
            }
            Breach::ToldAgain { path, before, then } => {
                write!(f, "a request is told {then:?} at {path}, after {before:?}")
            }
            Breach::NotDemanded(path) => write!(f, "a request is told of {path}, not demanded"),
            Breach::NotOpened(event) => write!(f, "no request of the run is one of {event}"),
            Breach::ToldOnceEnded(event) => write!(f, "a request already ended is told {event}"),
            Breach::EndedWith(error) => {
                write!(
                    f,
                    "the core ended a request with {error:?}, not by its budget"
                )
            }
            Breach::EndedOwedNothing(error) => write!(
                f,
                "the core ended a request with {error:?} that had been told at every path it demands"
            ),
            Breach::EndedByAnyBudget(most) => write!(
                f,
                "some order still ends the request at a budget of {most}, the most rounds a run \
                 may take"
            ),
            Breach::Stray(event) => write!(f, "the core told {event}"),
        }
    }
}

/// Whether `told` is the answer `due`. Two pending answers are alike where
/// one death of one resource left the path so: the body whose section
/// killed it is told that the section panicked, and one that asks for a
/// section later that the resource is dead.
pub fn alike(told: &Got, due: &Got) -> bool {
    let death = death_told_of(told);
    told == due || (death.is_some() && death == death_told_of(due))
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

/// Holds that a fresh core built without a schedule, on an empty store,
/// asked for the asked path at `at` alone on a snapshot made of the inputs
/// of `family`, not by an edit, gives what `family` states. The path is
/// first asked of a core on the walk's schedule in its own order,
/// which is bounded, so that a request that never rests fails and does not
/// hang.
pub fn hold_asked_alone(family: &Family, at: usize) -> Result<(), Broken> {
    let afresh = family.made_afresh();
    let (ran, ()) = run(&afresh, Plan::OWN_ORDER, Bounds::OWN_ORDER, |drive| {
        drive.ask(&[at], Allowance::Unlimited)?;
        drive.rest()
    })?;
    let answer = asked_of_a_fresh_core(family, at);
    is_due(&family.asked[at], &answer).map_err(|breach| Broken {
        made: ran.made,
        breach,
    })
}

/// The answer to a request for the asked path at `at` alone, on a fresh
/// core built without a schedule whose sections wait for nothing.
fn asked_of_a_fresh_core(family: &Family, at: usize) -> Got {
    let (held, mut core, snapshot) = core_for(family, with_the_walks_kinds());
    drop(held);
    let path = family.path(at);
    let (request, events) = toy::evaluate_to_rest(&mut core, &snapshot, &[path]);
    toy::got(toy::the_answer(&events, &request, path))
}
