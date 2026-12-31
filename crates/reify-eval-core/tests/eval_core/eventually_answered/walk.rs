//! The walk of a family's cases: every way to ask for its paths, each under
//! every order its extent covers.

use std::fmt;

use reify_eval_kind_checks::choices::{Choice, Extent, Plan, departures, each_order};

use super::allowance::Allowance;
use super::drive::{Bounds, Broken, Drive, run};
use super::family::{Case, Entry, Family};
use super::judge::{Breach, hold_asked_alone};
use super::reached::Reached;

/// A run that broke what it is held to, told so that it can be run again.
pub struct Failed {
    pub family: &'static str,
    /// What the host asked, in words.
    pub asked: String,
    pub broken: Broken,
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Broken { made, breach } = &self.broken;
        writeln!(f, "a demanded path is not answered as it must be")?;
        writeln!(f, "design family: {}", self.family)?;
        writeln!(f, "asked: {}", self.asked)?;
        writeln!(f, "choices, each the option taken, from 0, of how many:")?;
        writeln!(f, "  {}", shown_choices(made))?;
        write!(f, "{breach}")
    }
}

/// `made` up to its last departure: from there on a run takes the first
/// option each time.
fn shown_choices(made: &[Choice]) -> String {
    let departing = made.iter().rposition(|choice| choice.departs());
    let (told, rest) = made.split_at(departing.map_or(0, |last| last + 1));
    let mut told: Vec<_> = told.iter().map(ToString::to_string).collect();
    told.push(format!("then the first option {} times", rest.len()));
    told.join(", ")
}

/// The most departures a failure is looked for with, once one is found.
const FEWEST_LOOKED_FOR: usize = 2;

/// Runs `run` under each order of `extent`; how many distinct orders it
/// ran. Where one fails, gives the failure with the fewest departures from
/// the first option, up to `FEWEST_LOOKED_FOR`, or the one found.
pub fn walk_orders(
    extent: Extent,
    mut run: impl FnMut(Plan) -> Result<Vec<Choice>, Broken>,
) -> Result<u64, Broken> {
    each_order(extent, &mut run).map_err(|found| {
        let fewer = departures(&found.made).min(FEWEST_LOOKED_FOR + 1);
        let mut least = (0..fewer).map(|most| each_order(Extent::DepartingAtMost(most), &mut run));
        least.find_map(Result::err).unwrap_or(found)
    })
}

/// Asks for the paths of `case` as its entry says, leaves the snapshot
/// edited from as it says once the first request is opened, and comes to
/// rest; then asks for every one of them once more.
fn host(drive: &mut Drive, case: &Case) -> Result<(), Breach> {
    for (opened, places) in case.requests().enumerate() {
        drive.ask(places, Allowance::Unlimited)?;
        if opened == 0 {
            drive.leave_the_source(case.source)?;
        }
        match case.entry {
            Entry::Together | Entry::Apart => {}
            Entry::InTurn => drive.rest()?,
            Entry::AtTheNextTurn | Entry::OneLast => drive.turn()?,
        }
    }
    drive.rest()?;
    drive.ask(&case.order, Allowance::Unlimited)?;
    drive.rest()
}

/// Walks `case` under each order of `extent`, counting in `reached`.
fn walk_case(
    family: &Family,
    case: &Case,
    extent: Extent,
    reached: &mut Reached,
) -> Result<(), Broken> {
    let run_by = |plan, bounds| run(family, plan, bounds, |drive| host(drive, case));
    let (own, ()) = run_by(Plan::OWN_ORDER, Bounds::OWN_ORDER)?;
    let bounds = Bounds::for_a_case_that_took(&own);
    let distinct = walk_orders(extent, |plan| {
        let (ran, ()) = run_by(plan, bounds)?;
        reached.ran(&ran);
        Ok(ran.made)
    })?;
    reached.walked(distinct);
    Ok(())
}

/// Holds each asked path of `family`, and each asked before its edit, to
/// what the family states there, asked for alone.
pub fn hold_each_asked_alone(family: &Family) -> Result<(), Box<Failed>> {
    if let Some(before) = family.before_the_edit() {
        hold_each_asked_alone(&before)?;
    }
    family.places().into_iter().try_for_each(|at| {
        hold_asked_alone(family, at).map_err(|broken| {
            Box::new(Failed {
                family: family.name,
                asked: format!("{} alone, in the core's own order", family.shown(&[at])),
                broken,
            })
        })
    })
}

/// Walks every case of `family` under each order of `extent`; what the
/// walk reached, or the first failure.
pub fn walk(family: &Family, extent: Extent) -> Result<Reached, Box<Failed>> {
    hold_each_asked_alone(family)?;
    let mut reached = Reached::default();
    for case in family.cases() {
        walk_case(family, &case, extent, &mut reached).map_err(|broken| {
            let asked = case.shown(family);
            Box::new(Failed {
                family: family.name,
                asked: format!("{asked}; at rest, each once more"),
                broken,
            })
        })?;
    }
    Ok(reached)
}
