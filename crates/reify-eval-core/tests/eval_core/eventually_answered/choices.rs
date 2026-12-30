//! The choices of one run, and the walk of every order. A run chooses
//! which ready entry a turn takes, as the core's schedule, and which
//! section finishes next. The walk runs a case again and again: each run
//! follows a run before it up to one choice, takes the next option there,
//! and the first option from then on.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use reify_eval_core::{Hash128, Priority, Schedule};

/// What a choice is made among.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Among {
    /// The ready entries offered, in the order the core takes them.
    ReadyEntries,
    /// The resources that have a section in flight, the one whose section
    /// started first first.
    Sections,
}

/// One choice a run made: of how many options, and which it took, counted
/// from 0. Option 0 is what a core and a host left to themselves take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    among: Among,
    pub options: usize,
    pub taken: usize,
}

impl Choice {
    pub fn among(self) -> Among {
        self.among
    }

    /// Whether it took another option than the first.
    pub fn departs(self) -> bool {
        self.taken > 0
    }
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let among = match self.among {
            Among::ReadyEntries => "ready",
            Among::Sections => "section",
        };
        write!(f, "{among} {} of {}", self.taken, self.options)
    }
}

/// How many of `made` took another option than the first.
pub fn departures(made: &[Choice]) -> usize {
    made.iter().filter(|choice| choice.departs()).count()
}

/// How a run chooses.
#[derive(Debug, Clone)]
pub enum Plan {
    /// Makes these choices, then takes the first option each time.
    Following(Vec<Choice>),
    /// Draws each choice from this seed.
    Drawn(u64),
}

impl Plan {
    /// The order a core built without a schedule takes ready work in, with
    /// each section delivered in the order it started.
    pub const OWN_ORDER: Plan = Plan::Following(Vec::new());
}

/// The option drawn from `seed` for the choice at `at` among `options`.
fn drawn(seed: u64, at: usize, options: usize) -> usize {
    let drawn = Hash128::of_bytes(&[seed.to_le_bytes(), at.to_le_bytes()].concat());
    let option = drawn.as_u128() % options as u128;
    usize::try_from(option).expect("an option is below a usize")
}

/// Which of the ready entries a turn chooses among.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offered {
    /// Those of the highest rank ready: at one time what a higher priority
    /// needs starts first (contract 10), so no other order is one the core
    /// may take.
    HighestRank,
    /// Every one, whatever its rank. A priority changes no answer, so what
    /// a run is held to holds in these orders too.
    EveryEntry,
}

/// One run as it goes: its plan, the choices made and the rounds so far.
struct Script {
    plan: Plan,
    offered: Offered,
    /// Whether some choice was made while entries of two ranks were ready.
    met_two_ranks: bool,
    made: Vec<Choice>,
    /// How many times a turn came for ready work.
    rounds: u64,
    most_rounds: u64,
}

impl Script {
    /// The option to take now.
    ///
    /// # Panics
    ///
    /// If the run it follows met other options here: something other than
    /// the choices then decides what a run does.
    fn choose(&mut self, among: Among, options: usize) -> usize {
        let at = self.made.len();
        let taken = match &self.plan {
            Plan::Drawn(seed) => drawn(*seed, at, options),
            Plan::Following(earlier) => earlier.get(at).map_or(0, |earlier| {
                assert_eq!(
                    (among, options),
                    (earlier.among, earlier.options),
                    "choice {at} is among other options than in the run this one follows: \
                     something other than the schedule decided the run, most likely the timing \
                     of a thread"
                );
                earlier.taken
            }),
        };
        self.made.push(Choice {
            among,
            options,
            taken,
        });
        taken
    }

    /// Counts a round.
    ///
    /// # Panics
    ///
    /// If it is one more than the run may take.
    fn round(&mut self) {
        self.rounds += 1;
        assert!(
            self.rounds <= self.most_rounds,
            "the run is not at rest after {} rounds, the most it may take",
            self.most_rounds
        );
    }
}

/// The choices of one run, shared by the schedule its core owns and the
/// test that drives the core.
#[derive(Clone)]
pub struct Choices(Arc<Mutex<Script>>);

impl Choices {
    /// The choices of a run by `plan` among the entries `offered`, which
    /// may take `most_rounds` rounds.
    pub fn new(plan: Plan, offered: Offered, most_rounds: u64) -> Self {
        Self(Arc::new(Mutex::new(Script {
            plan,
            offered,
            met_two_ranks: false,
            made: Vec::new(),
            rounds: 0,
            most_rounds,
        })))
    }

    /// The run's script, readable too after a choice or a round panicked.
    fn script(&self) -> MutexGuard<'_, Script> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The option the run takes now, of `options` above zero.
    pub fn choose(&self, among: Among, options: usize) -> usize {
        self.script().choose(among, options)
    }

    /// The choices made so far.
    pub fn made(&self) -> Vec<Choice> {
        self.script().made.clone()
    }

    /// The rounds taken so far.
    pub fn rounds(&self) -> u64 {
        self.script().rounds
    }

    /// Whether entries of two ranks were ready at one time.
    pub fn met_two_ranks(&self) -> bool {
        self.script().met_two_ranks
    }

    /// # Panics
    ///
    /// If the run ended before it made every choice of the run it follows.
    pub fn assert_followed_to_the_end(&self) {
        let script = self.script();
        if let Plan::Following(earlier) = &script.plan {
            assert!(
                script.made.len() >= earlier.len(),
                "the run ended after {} choices, before the {} it follows: something other than \
                 the schedule decided the run",
                script.made.len(),
                earlier.len()
            );
        }
    }
}

impl Schedule for Choices {
    fn take(&mut self, ready: &[Priority]) -> usize {
        let highest = ready[0];
        let of_the_highest = ready.iter().take_while(|rank| **rank == highest).count();
        let mut script = self.script();
        script.round();
        script.met_two_ranks |= of_the_highest < ready.len();
        let options = match script.offered {
            Offered::HighestRank => of_the_highest,
            Offered::EveryEntry => ready.len(),
        };
        script.choose(Among::ReadyEntries, options)
    }

    fn nothing_ready(&mut self) {
        self.script().round();
    }
}

/// How many of a case's orders a walk runs.
#[derive(Debug, Clone, Copy)]
pub enum Extent {
    EveryOrder,
    /// Every order that takes another option than the first at most this
    /// many times.
    DepartingAtMost(usize),
    /// This many orders, each choice drawn, the first from `seed`, each
    /// next from the seed after.
    Drawn {
        orders: u64,
        seed: u64,
    },
}

/// Runs `run` once for each order of `extent`, stopping at the first that
/// fails. `run` runs the case by the plan it is given and gives back the
/// choices the run made.
pub fn each_order<E>(
    extent: Extent,
    mut run: impl FnMut(Plan) -> Result<Vec<Choice>, E>,
) -> Result<(), E> {
    match extent {
        Extent::EveryOrder => depth_first(usize::MAX, run),
        Extent::DepartingAtMost(most) => depth_first(most, run),
        Extent::Drawn { orders, seed } => {
            (seed..seed + orders).try_for_each(|seed| run(Plan::Drawn(seed)).map(drop))
        }
    }
}

/// Runs every order with at most `most` departures, depth first.
fn depth_first<E>(
    most: usize,
    mut run: impl FnMut(Plan) -> Result<Vec<Choice>, E>,
) -> Result<(), E> {
    let mut next = Some(Vec::new());
    while let Some(earlier) = next {
        next = following(run(Plan::Following(earlier))?, most);
    }
    Ok(())
}

/// The choices the run after the one that made `made` follows: `made` up to
/// the last choice with an option left that leaves at most `most`
/// departures, with that option taken; none where every order was run.
fn following(mut made: Vec<Choice>, most: usize) -> Option<Vec<Choice>> {
    while let Some(last) = made.pop() {
        let next = last.taken + 1;
        if next < last.options && departures(&made) < most {
            made.push(Choice {
                taken: next,
                ..last
            });
            return Some(made);
        }
    }
    None
}

mod tests {
    use std::collections::BTreeSet;
    use std::convert::Infallible;

    use reify_eval_core::{Priority, Schedule};

    use super::{Among, Choices, Extent, Offered, Plan, departures, each_order};

    /// The choices of a run in the core's own order, which may take
    /// `most_rounds` rounds.
    fn own_order(most_rounds: u64) -> Choices {
        Choices::new(Plan::OWN_ORDER, Offered::HighestRank, most_rounds)
    }

    /// The choices of a run that follows the one that made `earlier`.
    fn following(earlier: &Choices) -> Choices {
        Choices::new(Plan::Following(earlier.made()), Offered::HighestRank, 0)
    }

    /// The option each run of `extent` took at each choice, where a run
    /// chooses among 3, then among as many as it took before and 1 more,
    /// then among 2.
    fn orders_of(extent: Extent) -> Vec<Vec<usize>> {
        let mut orders = Vec::new();
        let Ok(()) = each_order::<Infallible>(extent, |plan| {
            let choices = Choices::new(plan, Offered::HighestRank, 0);
            let first = choices.choose(Among::ReadyEntries, 3);
            choices.choose(Among::Sections, first + 1);
            choices.choose(Among::ReadyEntries, 2);
            choices.assert_followed_to_the_end();
            let made = choices.made();
            orders.push(made.iter().map(|choice| choice.taken).collect());
            Ok(made)
        });
        orders
    }

    #[test]
    fn every_order_is_run_once() {
        let orders = orders_of(Extent::EveryOrder);
        assert_eq!(orders.len(), (1 + 2 + 3) * 2, "{orders:?}");
        let distinct: BTreeSet<_> = orders.iter().collect();
        assert_eq!(distinct.len(), orders.len(), "{orders:?}");
    }

    #[test]
    fn the_orders_departing_at_most_so_often_are_those_among_every_order() {
        for most in 0..=3 {
            let departing = |order: &Vec<usize>| order.iter().filter(|taken| **taken > 0).count();
            let mut among_every = orders_of(Extent::EveryOrder);
            among_every.retain(|order| departing(order) <= most);
            assert_eq!(orders_of(Extent::DepartingAtMost(most)), among_every);
        }
    }

    #[test]
    fn drawn_orders_are_as_many_as_asked_and_the_same_from_the_same_seed() {
        let extent = Extent::Drawn {
            orders: 40,
            seed: 7,
        };
        let orders = orders_of(extent);
        assert_eq!(orders.len(), 40);
        assert_eq!(orders, orders_of(extent));
        let distinct: BTreeSet<_> = orders.iter().collect();
        assert!(distinct.len() > 6, "{distinct:?}");
    }

    #[test]
    fn the_schedule_offers_the_entries_of_the_highest_rank_alone() {
        let (low, high) = (Priority::default(), Priority::new(1));
        let mut choices = own_order(9);
        assert_eq!(choices.take(&[high, high, low]), 0);
        choices.nothing_ready();
        let made = choices.made();
        assert_eq!((made.len(), made[0].options), (1, 2));
        assert_eq!((departures(&made), choices.rounds()), (0, 2));
    }

    #[test]
    fn a_schedule_told_to_offers_every_entry_whatever_its_rank() {
        let (low, high) = (Priority::default(), Priority::new(1));
        let mut choices = Choices::new(Plan::OWN_ORDER, Offered::EveryEntry, 9);
        choices.take(&[high, high]);
        assert!(!choices.met_two_ranks());
        choices.take(&[high, high, low]);
        assert!(choices.met_two_ranks());
        let options: Vec<_> = choices.made().iter().map(|choice| choice.options).collect();
        assert_eq!(options, [2, 3]);
    }

    #[test]
    #[should_panic(expected = "something other than the schedule decided the run")]
    fn a_run_that_meets_other_options_than_the_one_it_follows_is_refused() {
        let earlier = own_order(0);
        earlier.choose(Among::ReadyEntries, 2);
        let later = following(&earlier);
        later.choose(Among::ReadyEntries, 3);
    }

    #[test]
    #[should_panic(expected = "before the 1 it follows")]
    fn a_run_that_ends_before_the_one_it_follows_is_refused() {
        let earlier = own_order(0);
        earlier.choose(Among::ReadyEntries, 2);
        following(&earlier).assert_followed_to_the_end();
    }

    #[test]
    #[should_panic(expected = "not at rest after 2 rounds")]
    fn a_run_past_its_rounds_is_stopped() {
        let mut choices = own_order(2);
        for _ in 0..3 {
            choices.nothing_ready();
        }
    }
}
