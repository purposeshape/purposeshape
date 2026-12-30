//! The walk of a request that runs out of time beside one that does not:
//! the core reads the time before each step, and here each reading is one
//! tick after the last, so a budget of each number of ticks ends the
//! request at each round in turn. What its end drops must strand neither
//! the other request nor a later one.

use reify_eval_core::Budget;

use super::choices::{Extent, Plan};
use super::drive::{Bounds, Broken, Drive, Ran, run};
use super::family::Family;
use super::judge::{Breach, Judge};
use super::reached::Reached;
use super::walk::{Failed, judge_of, walk_orders};
use crate::ticking::Ticking;

/// Two requests, by the places in `Family::asked` they demand.
struct Race {
    unbounded: usize,
    timed: Vec<usize>,
    /// Whether the one with a time budget is opened first.
    timed_first: bool,
}

/// Every race of `family`: one path without a budget, beside each one path
/// and beside every path with one, opened in either order.
fn races(family: &Family) -> Vec<Race> {
    let places = 0..family.asked.len();
    let timed: Vec<Vec<usize>> = places
        .clone()
        .map(|at| vec![at])
        .chain([places.clone().collect()])
        .collect();
    let mut races = Vec::new();
    for unbounded in places {
        for timed in &timed {
            for timed_first in [true, false] {
                races.push(Race {
                    unbounded,
                    timed: timed.clone(),
                    timed_first,
                });
            }
        }
    }
    races
}

impl Race {
    fn shown(&self, family: &Family, ticks: u32) -> String {
        let unbounded = family.shown(&[self.unbounded]);
        let timed = family.shown(&self.timed);
        let first = match self.timed_first {
            true => "the second opened first",
            false => "in that order",
        };
        let budget = match ticks {
            ENDLESS => String::from("a time budget that never runs out"),
            _ => format!("a time budget of {ticks} ticks"),
        };
        format!(
            "{unbounded} with no budget and {timed} with {budget}, {first}; \
             at rest, {timed} again with no budget"
        )
    }
}

/// What a race that broke nothing came to.
struct Raced {
    /// Whether the time budget ended its request.
    ended: bool,
    told_cycle: bool,
}

/// Runs `race` with a time budget of `ticks` ticks, and then asks again
/// for what the timed request demanded.
fn host(drive: &mut Drive, race: &Race, ticks: u32, judge: &Judge) -> Result<Raced, Breach> {
    let budget = Ticking::per_reading().budget(ticks);
    let (unbounded, timed) = if race.timed_first {
        let timed = drive.ask(&race.timed, budget);
        (drive.ask(&[race.unbounded], Budget::unlimited()), timed)
    } else {
        let unbounded = drive.ask(&[race.unbounded], Budget::unlimited());
        (unbounded, drive.ask(&race.timed, budget))
    };
    drive.rest();
    let mut events = drive.take_events();
    judge.told_everything(&events, &unbounded)?;
    judge.told_everything_or_ended(&events, &timed)?;

    let again = drive.ask(&race.timed, Budget::unlimited());
    drive.rest();
    events.extend(drive.take_events());
    let told_cycle = judge.told_everything(&events, &unbounded)?;
    let ended = judge.told_everything_or_ended(&events, &timed)?;
    let told_cycle = judge.told_everything(&events, &again)? || told_cycle;
    Ok(Raced { ended, told_cycle })
}

/// The time budget that ends no request: more ticks than any run reads.
const ENDLESS: u32 = u32::MAX;

/// The bounds of `race`, from a run whose timed request is not ended.
fn bounds_of(family: &Family, race: &Race, judge: &Judge) -> Result<Bounds, Broken> {
    let (own, _) = run(family, Plan::OWN_ORDER, Bounds::OWN_ORDER, |drive| {
        host(drive, race, ENDLESS, judge)
    })?;
    Ok(Bounds::for_a_case_that_took(&own))
}

/// Walks `race` with a time budget of `ticks` ticks under each order of
/// `extent`; whether some order let the budget end its request.
fn walk_budget(
    family: &Family,
    (race, ticks, bounds): (&Race, u32, Bounds),
    judge: &Judge,
    extent: Extent,
    reached: &mut Reached,
) -> Result<bool, Broken> {
    let mut some_ended = false;
    walk_orders(extent, |plan| {
        let (ran, raced) = run(family, plan, bounds, |drive| {
            host(drive, race, ticks, judge)
        })?;
        some_ended |= raced.ended;
        reached.ran(&ran, raced.told_cycle);
        reached.raced(raced.ended);
        let Ran { made, .. } = ran;
        Ok(made)
    })?;
    Ok(some_ended)
}

/// Walks every race of `family` under each order of `extent`, with a time
/// budget of 0 ticks, 1, and so on up to the first that ends the request
/// in no order: it then outlasts the longest of the runs, and so does any
/// longer one.
pub fn walk(family: &Family, extent: Extent) -> Result<Reached, Box<Failed>> {
    let judge = judge_of(family)?;
    let mut reached = Reached::default();
    for race in races(family) {
        let failed = |ticks| {
            let asked = race.shown(family, ticks);
            move |broken| {
                Box::new(Failed {
                    family: family.name,
                    asked,
                    broken,
                })
            }
        };
        let bounds = bounds_of(family, &race, &judge).map_err(failed(ENDLESS))?;
        for ticks in 0.. {
            let raced = (&race, ticks, bounds);
            let some_ended =
                walk_budget(family, raced, &judge, extent, &mut reached).map_err(failed(ticks))?;
            if !some_ended {
                break;
            }
        }
    }
    Ok(reached)
}
