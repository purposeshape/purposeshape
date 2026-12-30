//! The walk of a family's cases: every way to ask for its paths, each under
//! every order its extent covers.

use std::fmt;

use reify_eval_core::Budget;

use super::choices::{Choice, Extent, Plan, departures, each_order};
use super::drive::{Asked, Bounds, Broken, Drive, Ran, run};
use super::family::{Case, Entry, Family};
use super::judge::{Breach, Judge};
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

/// Runs `run` under each order of `extent`. Where one fails, gives the
/// failure with the fewest departures from the first option, up to
/// `FEWEST_LOOKED_FOR`, or the one found.
pub fn walk_orders(
    extent: Extent,
    mut run: impl FnMut(Plan) -> Result<Vec<Choice>, Broken>,
) -> Result<(), Broken> {
    let Err(found) = each_order(extent, &mut run) else {
        return Ok(());
    };
    let fewer = departures(&found.made).min(FEWEST_LOOKED_FOR + 1);
    let mut least = (0..fewer).map(|most| each_order(Extent::DepartingAtMost(most), &mut run));
    Err(least.find_map(Result::err).unwrap_or(found))
}

/// Asks for the paths of `case` and comes to rest, as its entry says, each
/// request held at each rest to what it must be told; whether one was told
/// "cycle".
fn host(drive: &mut Drive, case: &Case, judge: &Judge) -> Result<bool, Breach> {
    let mut asked: Vec<Asked> = Vec::new();
    let mut events = Vec::new();
    let mut told_cycle = false;
    let requests: Vec<&[usize]> = match case.entry {
        Entry::Together => vec![&case.order],
        Entry::Apart | Entry::InTurn => case.order.chunks(1).collect(),
    };
    let last = requests.len() - 1;
    for (nth, places) in requests.into_iter().enumerate() {
        asked.push(drive.ask(places, Budget::unlimited()));
        if case.entry == Entry::InTurn || nth == last {
            drive.rest();
            events.extend(drive.take_events());
            for asked in &asked {
                told_cycle |= judge.told_everything(&events, asked)?;
            }
        }
    }
    Ok(told_cycle)
}

/// Walks `case` under each order of `extent`, counting in `reached`.
fn walk_case(
    family: &Family,
    case: &Case,
    judge: &Judge,
    extent: Extent,
    reached: &mut Reached,
) -> Result<(), Broken> {
    let run_by = |plan, bounds| run(family, plan, bounds, |drive| host(drive, case, judge));
    let (own, _) = run_by(Plan::OWN_ORDER, Bounds::OWN_ORDER)?;
    let bounds = Bounds::for_a_case_that_took(&own);
    walk_orders(extent, |plan| {
        let (ran, told_cycle) = run_by(plan, bounds)?;
        reached.ran(&ran, told_cycle);
        let Ran { made, .. } = ran;
        Ok(made)
    })
}

/// The judge of `family`, or the run of a request for one path that broke.
pub fn judge_of(family: &Family) -> Result<Judge<'_>, Box<Failed>> {
    Judge::of(family).map_err(|(at, broken)| {
        Box::new(Failed {
            family: family.name,
            asked: format!("{} alone, in the core's own order", family.shown(&[at])),
            broken,
        })
    })
}

/// Walks every case of `family` under each order of `extent`; what the
/// walk reached, or the first failure.
pub fn walk(family: &Family, extent: Extent) -> Result<Reached, Box<Failed>> {
    let judge = judge_of(family)?;
    let mut reached = Reached::default();
    for case in family.cases() {
        walk_case(family, &case, &judge, extent, &mut reached).map_err(|broken| {
            Box::new(Failed {
                family: family.name,
                asked: format!("{}, {}", family.shown(&case.order), case.entry),
                broken,
            })
        })?;
    }
    Ok(reached)
}
