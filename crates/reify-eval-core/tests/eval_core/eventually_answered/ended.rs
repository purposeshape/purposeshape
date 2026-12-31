//! The walk of a request that its budget ends: alone, where what it needed
//! is dropped with its last waiter, and beside a request that is not ended.
//! With a time budget, the core reads the time before each step, and here
//! each reading is one tick after the last, so a budget of each number of
//! ticks ends the request at each round in turn; a paths budget of each
//! number of paths ends it as it comes to work out each path in turn. What
//! its end drops must strand neither the other request nor a later one.

use reify_eval_kind_checks::choices::{Extent, Plan};
use reify_eval_kind_checks::orders::walk_orders;

use super::allowance::{Allowance, ENDLESS};
use super::drive::{Bounds, Drive, run};
use super::family::{Family, Sections};
use super::judge::{Breach, Broken};
use super::reached::Reached;
use super::walk::{Failed, hold_each_asked_alone};

/// The sorts of budget, each by how much a request may spend.
const BUDGETS: [fn(u32) -> Allowance; 2] = [Allowance::Ticks, Allowance::Paths];

/// When the paths of the request with a budget are asked for again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Again {
    AtRest,
    /// As soon as the core has ended the request, before a section in
    /// flight is let through, or at rest where it ends it in no turn.
    AtOnce,
}

/// A request with a budget and those beside it, by the places in
/// `Family::asked` they demand.
struct Race {
    budgeted: Vec<usize>,
    /// The path of a request without a budget, if one is opened.
    beside: Option<usize>,
    /// Whether the one with a budget is opened first.
    budgeted_first: bool,
    again: Again,
}

/// Every race of `family`: each one path and every path with a budget,
/// alone and beside each one path without, opened in either order. Without
/// sections a turn comes to rest, so there is no asking again before that.
fn races(family: &Family) -> Vec<Race> {
    let places = family.places();
    let one_path = places.iter().map(|at| vec![*at]);
    let beside = places
        .iter()
        .flat_map(|at| [(Some(*at), true), (Some(*at), false)]);
    let opened: Vec<_> = [(None, true)].into_iter().chain(beside).collect();
    let agains = match family.sections {
        Sections::None => vec![Again::AtRest],
        Sections::OneAtATime | Sections::TwoAtOnce => vec![Again::AtRest, Again::AtOnce],
    };
    let mut races = Vec::new();
    for budgeted in one_path.chain([places.clone()]) {
        for (beside, budgeted_first) in &opened {
            races.extend(agains.iter().map(|again| Race {
                budgeted: budgeted.clone(),
                beside: *beside,
                budgeted_first: *budgeted_first,
                again: *again,
            }));
        }
    }
    races
}

impl Race {
    fn shown(&self, family: &Family, allowance: Allowance) -> String {
        let budgeted = family.shown(&self.budgeted);
        let opened = match self.beside {
            None => format!("{budgeted} with {allowance}, alone"),
            Some(beside) => {
                let beside = family.shown(&[beside]);
                let order = match self.budgeted_first {
                    true => "opened before",
                    false => "opened after",
                };
                format!("{budgeted} with {allowance}, {order} {beside} with no budget")
            }
        };
        let again = match self.again {
            Again::AtRest => "at rest",
            Again::AtOnce => "as soon as that is ended",
        };
        format!("{opened}; {again}, {budgeted} again with no budget")
    }
}

/// Runs `race` with a budget of `allowance`, asking again for what its
/// request demanded.
fn host(drive: &mut Drive, race: &Race, allowance: Allowance) -> Result<(), Breach> {
    let ask_beside = |drive: &mut Drive| {
        race.beside.map_or(Ok(()), |at| {
            drive.ask(&[at], Allowance::Unlimited).map(drop)
        })
    };
    if !race.budgeted_first {
        ask_beside(drive)?;
    }
    let budgeted = drive.ask(&race.budgeted, allowance)?;
    if race.budgeted_first {
        ask_beside(drive)?;
    }
    match race.again {
        Again::AtRest => drive.rest()?,
        Again::AtOnce => drive.go_on_until_ended(budgeted)?,
    }
    drive.ask(&race.budgeted, Allowance::Unlimited)?;
    drive.rest()
}

/// Walks `race` with a budget of `allowance` under each order of `extent`;
/// whether some order let the budget end its request.
fn walk_budget(
    family: &Family,
    (race, allowance, bounds): (&Race, Allowance, Bounds),
    extent: Extent,
    reached: &mut Reached,
) -> Result<bool, Broken> {
    let mut some_ended = false;
    let distinct = walk_orders(extent, |plan| {
        let (ran, ()) = run(family, plan, bounds, |drive| host(drive, race, allowance))?;
        some_ended |= ran.told.ended;
        reached.ran(&ran);
        reached.raced(allowance, ran.told);
        Ok(ran.made)
    })?;
    reached.walked(distinct);
    Ok(some_ended)
}

/// Walks `race` under each order of `extent`, with a budget of 0 of the
/// sort `budget`, 1, and so on up to the first that ends the request in no
/// order: it then outlasts the longest of the runs, and so does any larger
/// one. The most rounds a run may take is far above what a run spends of
/// either sort, so a budget of so much must end no request.
fn walk_budgets(
    family: &Family,
    race: &Race,
    budget: fn(u32) -> Allowance,
    extent: Extent,
    reached: &mut Reached,
) -> Result<(), (Allowance, Broken)> {
    let endless = budget(ENDLESS);
    let own = run(family, Plan::OWN_ORDER, Bounds::OWN_ORDER, |drive| {
        host(drive, race, endless)
    });
    let (own, ()) = own.map_err(|broken| (endless, broken))?;
    let bounds = Bounds::for_a_case_that_took(&own);
    let most = u32::try_from(bounds.rounds.most).expect("a run takes few rounds");
    for allowance in (0..=most).map(budget) {
        let some_ended = walk_budget(family, (race, allowance, bounds), extent, reached)
            .map_err(|broken| (allowance, broken))?;
        if !some_ended {
            return Ok(());
        }
    }
    let made = Vec::new();
    let breach = Breach::EndedByAnyBudget(most);
    Err((budget(most), Broken { made, breach }))
}

/// Walks every race of `family` under each order of `extent`, with each
/// sort of budget.
pub fn walk(family: &Family, extent: Extent) -> Result<Reached, Box<Failed>> {
    hold_each_asked_alone(family)?;
    let mut reached = Reached::default();
    for race in races(family) {
        for budget in BUDGETS {
            walk_budgets(family, &race, budget, extent, &mut reached).map_err(
                |(allowance, broken)| {
                    Box::new(Failed {
                        family: family.name,
                        asked: race.shown(family, allowance),
                        broken,
                    })
                },
            )?;
        }
    }
    Ok(reached)
}
