//! What goes with the choices as a case is walked in its orders: a run held
//! to its plan, the walk that gives the failure with the fewest departures,
//! and the choices of a failing run as text, so that it can be run again.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::choices::{Choice, Choices, Extent, Plan, departures, each_order};

/// A run that broke what it is held to, and the choices it had made.
#[derive(Debug)]
pub struct Broken<B> {
    pub made: Vec<Choice>,
    pub breach: B,
}

/// The message of the panic that stopped a run: the core's own, a bound's,
/// or that of a run that did not follow its plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped(pub String);

/// Runs `host`, whose core's schedule is `choices`, and holds that it made
/// every choice of the run it follows; what it gave, or how it broke. A
/// panic is a breach like any other.
pub fn run_held_to_plan<T, B: From<Stopped>>(
    choices: &Choices,
    host: impl FnOnce() -> Result<T, B>,
) -> Result<T, Broken<B>> {
    let hosted = || {
        let given = host()?;
        choices.assert_followed_to_the_end();
        Ok(given)
    };
    let ended = catch_unwind(AssertUnwindSafe(hosted));
    let ended = ended.unwrap_or_else(|payload| Err(Stopped(panic_message(&*payload)).into()));
    ended.map_err(|breach| Broken {
        made: choices.made(),
        breach,
    })
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    let literal = payload.downcast_ref::<&str>().map(ToString::to_string);
    let formatted = payload.downcast_ref::<String>().cloned();
    let message = literal.or(formatted);
    message.unwrap_or_else(|| String::from("a panic that is no text"))
}

/// The most departures a failure is looked for with, once one is found.
const FEWEST_LOOKED_FOR: usize = 2;

/// Runs `run` under each order of `extent`; how many distinct orders it
/// ran. Where one fails, gives the failure with the fewest departures from
/// the first option, up to `FEWEST_LOOKED_FOR`, or the one found.
pub fn walk_orders<B>(
    extent: Extent,
    mut run: impl FnMut(Plan) -> Result<Vec<Choice>, Broken<B>>,
) -> Result<u64, Broken<B>> {
    each_order(extent, &mut run).map_err(|found| {
        let fewer = departures(&found.made).min(FEWEST_LOOKED_FOR + 1);
        let mut least = (0..fewer).map(|most| each_order(Extent::DepartingAtMost(most), &mut run));
        least.find_map(Result::err).unwrap_or(found)
    })
}

/// `made` up to its last departure: from there on a run takes the first
/// option each time.
pub fn shown_choices(made: &[Choice]) -> String {
    let departing = made.iter().rposition(|choice| choice.departs());
    let (told, rest) = made.split_at(departing.map_or(0, |last| last + 1));
    let mut told: Vec<_> = told.iter().map(ToString::to_string).collect();
    told.push(format!("then the first option {} times", rest.len()));
    told.join(", ")
}

#[cfg(test)]
mod tests {
    use reify_eval_core::Schedule;

    use super::{Broken, Stopped, run_held_to_plan, shown_choices, walk_orders};
    use crate::choices::{Among, Bound, Choice, Choices, Extent, Offered, Plan, departures};

    /// How a run of these tests breaks.
    #[derive(Debug, PartialEq)]
    enum Breach {
        Stopped(String),
        /// The options it took, where a test holds they are not all right.
        Took(Vec<usize>),
    }

    impl From<Stopped> for Breach {
        fn from(Stopped(message): Stopped) -> Self {
            Breach::Stopped(message)
        }
    }

    /// The choices of a run by `plan`, which may take `most_rounds` rounds.
    fn choices(plan: Plan, most_rounds: u64) -> Choices {
        let bound = Bound {
            most: most_rounds,
            fixed_as: "a number of the test's",
        };
        Choices::new(plan, Offered::HighestRank, bound)
    }

    /// The option taken at each choice of `made`.
    fn taken(made: &[Choice]) -> Vec<usize> {
        made.iter().map(|choice| choice.taken).collect()
    }

    #[test]
    fn a_run_that_panics_breaks_with_the_choices_it_had_made() {
        let choices = choices(Plan::OWN_ORDER, 0);
        let host = || -> Result<(), Breach> {
            choices.choose(Among::ReadyEntries, 2);
            choices.choose(Among::Sections, 3);
            panic!("the host met {}", "a fault");
        };
        let Broken { made, breach } =
            run_held_to_plan(&choices, host).expect_err("the host panics");
        assert_eq!(breach, Breach::Stopped("the host met a fault".to_owned()));
        let options: Vec<_> = made.iter().map(|choice| choice.options).collect();
        assert_eq!(options, [2, 3]);
    }

    #[test]
    fn a_run_past_its_bound_breaks_and_does_not_go_on() {
        let choices = choices(Plan::OWN_ORDER, 3);
        let mut schedule = choices.clone();
        let host = || -> Result<(), Breach> {
            loop {
                schedule.nothing_ready();
            }
        };
        let broken = run_held_to_plan(&choices, host).expect_err("the host never comes to an end");
        let Breach::Stopped(message) = broken.breach else {
            panic!("the bound stops the run: {:?}", broken.breach)
        };
        assert!(message.contains("not at rest after 3 rounds"), "{message}");
        assert_eq!(choices.rounds(), 4);
    }

    #[test]
    fn a_run_that_makes_fewer_choices_than_it_follows_is_broken() {
        let earlier = choices(Plan::OWN_ORDER, 0);
        earlier.choose(Among::ReadyEntries, 2);
        let later = choices(Plan::Following(earlier.made()), 0);
        let broken =
            run_held_to_plan(&later, || Ok::<_, Breach>(())).expect_err("it makes no choice");
        let Breach::Stopped(message) = broken.breach else {
            panic!("the plan stops the run: {:?}", broken.breach)
        };
        assert!(message.contains("before the 1 it follows"), "{message}");
        assert_eq!(broken.made, []);
    }

    /// Walks a case of three choices, each among two, whose run breaks where
    /// `breaks` says of the options it took; how it broke.
    fn first_told(extent: Extent, breaks: impl Fn(&[usize]) -> bool) -> Broken<Breach> {
        let walked = walk_orders(extent, |plan| {
            let choices = choices(plan, 0);
            run_held_to_plan(&choices, || {
                for _ in 0..3 {
                    choices.choose(Among::ReadyEntries, 2);
                }
                let took = taken(&choices.made());
                if breaks(&took) {
                    return Err(Breach::Took(took));
                }
                Ok(())
            })?;
            Ok(choices.made())
        });
        walked.expect_err("some order of the case breaks")
    }

    #[test]
    fn a_failing_walk_gives_the_failure_with_the_fewest_departures() {
        let breaks = |took: &[usize]| matches!(took, [1, 1, 1] | [0, 1, 0]);
        // Drawn from this seed on, the order met first departs three times.
        let seed = (0..)
            .find(|seed| {
                let choices = choices(Plan::Drawn(*seed), 0);
                (0..3).all(|_| choices.choose(Among::ReadyEntries, 2) == 1)
            })
            .expect("some seed draws the second option three times");
        let extent = Extent::Drawn { orders: 1, seed };
        let Broken { made, breach } = first_told(extent, breaks);
        assert_eq!(breach, Breach::Took(vec![0, 1, 0]));
        assert_eq!((taken(&made), departures(&made)), (vec![0, 1, 0], 1));
    }

    #[test]
    fn a_failure_with_no_simpler_one_is_told_as_it_was_found() {
        let broken = first_told(Extent::EveryOrder, |took| took == [1, 1, 1]);
        assert_eq!(broken.breach, Breach::Took(vec![1, 1, 1]));
    }

    #[test]
    fn a_walk_that_holds_gives_how_many_orders_it_ran() {
        let distinct = walk_orders::<Breach>(Extent::EveryOrder, |plan| {
            let choices = choices(plan, 0);
            choices.choose(Among::ReadyEntries, 3);
            choices.choose(Among::ReadyEntries, 2);
            Ok(choices.made())
        });
        assert!(matches!(distinct, Ok(6)));
    }

    #[test]
    fn the_choices_are_told_up_to_the_last_departure() {
        let ran = |choices_of_it: &[(Among, usize)]| {
            let choices = choices(Plan::OWN_ORDER, 0);
            for (among, options) in choices_of_it {
                choices.choose(*among, *options);
            }
            choices.made()
        };
        let (ready, sections) = (Among::ReadyEntries, Among::Sections);
        let mut made = ran(&[
            (ready, 1),
            (ready, 3),
            (sections, 2),
            (ready, 2),
            (ready, 4),
        ]);
        made[1].taken = 2;
        made[2].taken = 1;
        assert_eq!(
            shown_choices(&made),
            "ready 0 of 1, ready 2 of 3, section 1 of 2, then the first option 2 times"
        );
        let own_order = ran(&[(ready, 1), (ready, 2)]);
        assert_eq!(shown_choices(&own_order), "then the first option 2 times");
    }
}
