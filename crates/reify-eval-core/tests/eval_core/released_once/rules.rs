//! The rules that judge one reading of a record, each a pure function of
//! the reading and, where a rule is about one core, of the resource threads
//! that core owns. A thing "of the core" is one a resource on those threads
//! made. A rule returns the breaches it finds; none is a pass.

use std::fmt;
use std::thread::ThreadId;

use crate::held_record::{Life, Moment, Reading, ResourceLife, Thing};

/// Every rule of the check, the one list a judgement names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    NeverReleasedWhileHeld,
    ReleasedAtMostOnce,
    ReleasedWhereItMustBe,
    NothingLetGoStays,
    NeverUsedAfter,
    EverythingLetGoInTheEnd,
    CleanWhenTheDropReturns,
}

impl Rule {
    pub fn says(self) -> &'static str {
        match self {
            Rule::NeverReleasedWhileHeld => {
                "Q1: every release of a thing comes after its last holder let it go"
            }
            Rule::ReleasedAtMostOnce => "Q2: no thing is released twice",
            Rule::ReleasedWhereItMustBe => {
                "Q3: a thing is released on the thread that made it, and a resource is torn \
                 down on its own thread, after every release of what it made and, unless it \
                 died, with all of it released"
            }
            Rule::NothingLetGoStays => {
                "Q4: after a drain, every thing of the core let go on the host's thread or \
                 on one of the core's has been released, unless its resource died"
            }
            Rule::NeverUsedAfter => {
                "Q5: no thing is used after its release, nor before it was made"
            }
            Rule::EverythingLetGoInTheEnd => {
                "Q6: once the host has let go of everything, trimmed and drained, no thing of \
                 the core is held, and every one whose resource did not die is released"
            }
            Rule::CleanWhenTheDropReturns => {
                "Q11: once the drop of a core no one outside holds from has returned, every \
                 thing of the core whose resource did not die is released, and every resource \
                 of the core is torn down"
            }
        }
    }
}

/// A rule broken, and what in the record shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Breach {
    pub rule: Rule,
    pub fault: Fault,
}

impl fmt::Display for Breach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}\n  broken: {}", self.rule.says(), self.fault)
    }
}

/// What in the record breaks a rule: the thing or resource, and the events
/// that show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    ReleasedBeforeLetGo {
        thing: Thing,
        released: Moment,
        let_go: Option<Moment>,
    },
    ReleasedAgain {
        thing: Thing,
        first: Moment,
        again: Moment,
    },
    ReleasedAway {
        thing: Thing,
        made: Moment,
        released: Moment,
    },
    TornDownAway {
        home: ThreadId,
        torn_down: Moment,
    },
    ReleasedAfterTeardown {
        thing: Thing,
        torn_down: Moment,
        released: Moment,
    },
    TornDownUnreleased {
        thing: Thing,
        made: Moment,
        torn_down: Moment,
    },
    LetGoUnreleased {
        thing: Thing,
        made: Moment,
        let_go: Moment,
    },
    UsedAfterRelease {
        thing: Thing,
        released: Moment,
        used: Moment,
    },
    UsedUnmade {
        thing: Thing,
        used: Moment,
    },
    StillHeld {
        thing: Thing,
        made: Moment,
    },
    Unreleased {
        thing: Thing,
        made: Moment,
    },
    NotTornDown {
        home: ThreadId,
    },
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::ReleasedBeforeLetGo {
                thing,
                released,
                let_go: Some(let_go),
            } => write!(f, "{thing} was released {released}, and let go {let_go}"),
            Fault::ReleasedBeforeLetGo {
                thing,
                released,
                let_go: None,
            } => write!(f, "{thing} was released {released}, and never let go"),
            Fault::ReleasedAgain {
                thing,
                first,
                again,
            } => write!(f, "{thing} was released {first}, and again {again}"),
            Fault::ReleasedAway {
                thing,
                made,
                released,
            } => write!(f, "{thing}, made {made}, was released {released}"),
            Fault::TornDownAway { home, torn_down } => {
                write!(f, "the resource of {home:?} was torn down {torn_down}")
            }
            Fault::ReleasedAfterTeardown {
                thing,
                torn_down,
                released,
            } => write!(
                f,
                "{thing} was released {released}, after its resource was torn down {torn_down}"
            ),
            Fault::TornDownUnreleased {
                thing,
                made,
                torn_down,
            } => write!(
                f,
                "{thing}, made {made}, was never released, and its resource was torn down \
                 {torn_down}"
            ),
            Fault::LetGoUnreleased {
                thing,
                made,
                let_go,
            } => write!(f, "{thing}, made {made}, let go {let_go}, is not released"),
            Fault::UsedAfterRelease {
                thing,
                released,
                used,
            } => write!(f, "{thing} was released {released}, and used {used}"),
            Fault::UsedUnmade { thing, used } => {
                write!(f, "{thing} was used {used}, and not made before")
            }
            Fault::StillHeld { thing, made } => write!(f, "{thing}, made {made}, is still held"),
            Fault::Unreleased { thing, made } => write!(f, "{thing}, made {made}, is not released"),
            Fault::NotTornDown { home } => {
                write!(f, "the resource of {home:?} is not torn down")
            }
        }
    }
}

/// What must hold after every step: Q1, Q2, Q3 and Q5.
pub fn after_any_step(reading: &Reading) -> Vec<Breach> {
    let lives = reading.lives();
    let resources = reading.resources();
    [
        never_released_while_held(&lives),
        released_at_most_once(&lives),
        released_where_it_must_be(&lives, &resources),
        never_used_after(&lives),
    ]
    .concat()
}

/// What must hold once `Core::drain` has returned on the core whose
/// resources run on `core`, driven from `host`: every rule of
/// `after_any_step`, and Q4.
pub fn after_a_drain(reading: &Reading, core: &[ThreadId], host: ThreadId) -> Vec<Breach> {
    let mut breaches = after_any_step(reading);
    breaches.extend(nothing_let_go_stays(reading, core, host));
    breaches
}

/// Q6: what must hold once the host has let go of everything it held of
/// the core, trimmed and drained.
pub fn in_the_end(reading: &Reading, core: &[ThreadId]) -> Vec<Breach> {
    let resources = reading.resources();
    let mut breaches = Vec::new();
    for life in of_the_core(reading, core) {
        let made = life.made.expect("a thing of the core was made");
        let fault = match life.let_go {
            None => Fault::StillHeld {
                thing: life.thing,
                made,
            },
            Some(let_go) if life.released.is_empty() && !died(&resources, made.on) => {
                Fault::LetGoUnreleased {
                    thing: life.thing,
                    made,
                    let_go,
                }
            }
            Some(_) => continue,
        };
        breaches.push(breach(Rule::EverythingLetGoInTheEnd, fault));
    }
    breaches
}

/// Q11: what must hold once the drop of the core has returned, nothing
/// outside it holding a thing of it.
pub fn when_the_drop_returned(reading: &Reading, core: &[ThreadId]) -> Vec<Breach> {
    let resources = reading.resources();
    let unreleased = of_the_core(reading, core)
        .filter(|life| life.released.is_empty())
        .map(|life| (life.thing, life.made.expect("a thing of the core was made")))
        .filter(|(_, made)| !died(&resources, made.on))
        .map(|(thing, made)| Fault::Unreleased { thing, made });
    let standing = core
        .iter()
        .filter(|home| {
            !resources
                .iter()
                .any(|resource| resource.home == **home && resource.torn_down.is_some())
        })
        .map(|home| Fault::NotTornDown { home: *home });
    unreleased
        .chain(standing)
        .map(|fault| breach(Rule::CleanWhenTheDropReturns, fault))
        .collect()
}

fn never_released_while_held(lives: &[Life]) -> Vec<Breach> {
    lives
        .iter()
        .flat_map(|life| {
            life.released
                .iter()
                .filter(|released| life.let_go.is_none_or(|let_go| let_go.at >= released.at))
                .map(|released| Fault::ReleasedBeforeLetGo {
                    thing: life.thing,
                    released: *released,
                    let_go: life.let_go,
                })
        })
        .map(|fault| breach(Rule::NeverReleasedWhileHeld, fault))
        .collect()
}

fn released_at_most_once(lives: &[Life]) -> Vec<Breach> {
    lives
        .iter()
        .flat_map(|life| {
            let first = life.released.first().copied();
            life.released
                .iter()
                .skip(1)
                .map(move |again| Fault::ReleasedAgain {
                    thing: life.thing,
                    first: first.expect("a thing released again was released first"),
                    again: *again,
                })
        })
        .map(|fault| breach(Rule::ReleasedAtMostOnce, fault))
        .collect()
}

fn released_where_it_must_be(lives: &[Life], resources: &[ResourceLife]) -> Vec<Breach> {
    let away = lives.iter().flat_map(|life| {
        life.made.into_iter().flat_map(move |made| {
            life.released
                .iter()
                .filter(move |released| released.on != made.on)
                .map(move |released| Fault::ReleasedAway {
                    thing: life.thing,
                    made,
                    released: *released,
                })
        })
    });
    let teardowns = resources.iter().flat_map(|resource| {
        resource
            .torn_down
            .into_iter()
            .flat_map(move |torn_down| teardown_faults(lives, resource, torn_down))
    });
    away.chain(teardowns)
        .map(|fault| breach(Rule::ReleasedWhereItMustBe, fault))
        .collect()
}

/// What is wrong with the teardown of `resource` at `torn_down`: its
/// thread, a release of a thing it made that came after, and, unless it
/// died, a thing it made never released.
fn teardown_faults(lives: &[Life], resource: &ResourceLife, torn_down: Moment) -> Vec<Fault> {
    let mut faults = Vec::new();
    if torn_down.on != resource.home {
        faults.push(Fault::TornDownAway {
            home: resource.home,
            torn_down,
        });
    }
    for life in lives {
        let Some(made) = life.made.filter(|made| made.on == resource.home) else {
            continue;
        };
        faults.extend(
            life.released
                .iter()
                .filter(|released| released.at > torn_down.at)
                .map(|released| Fault::ReleasedAfterTeardown {
                    thing: life.thing,
                    torn_down,
                    released: *released,
                }),
        );
        if life.released.is_empty() && resource.died.is_none() {
            faults.push(Fault::TornDownUnreleased {
                thing: life.thing,
                made,
                torn_down,
            });
        }
    }
    faults
}

fn nothing_let_go_stays(reading: &Reading, core: &[ThreadId], host: ThreadId) -> Vec<Breach> {
    let resources = reading.resources();
    of_the_core(reading, core)
        .filter(|life| life.released.is_empty())
        .filter_map(|life| {
            let made = life.made.expect("a thing of the core was made");
            let let_go = life
                .let_go
                .filter(|let_go| let_go.on == host || core.contains(&let_go.on))?;
            (!died(&resources, made.on)).then_some(Fault::LetGoUnreleased {
                thing: life.thing,
                made,
                let_go,
            })
        })
        .map(|fault| breach(Rule::NothingLetGoStays, fault))
        .collect()
}

fn never_used_after(lives: &[Life]) -> Vec<Breach> {
    lives
        .iter()
        .flat_map(|life| life.used.iter().filter_map(|used| use_fault(life, *used)))
        .map(|fault| breach(Rule::NeverUsedAfter, fault))
        .collect()
}

fn use_fault(life: &Life, used: Moment) -> Option<Fault> {
    let thing = life.thing;
    if life.made.is_none_or(|made| made.at >= used.at) {
        return Some(Fault::UsedUnmade { thing, used });
    }
    let released = life
        .released
        .first()
        .filter(|released| released.at < used.at)?;
    Some(Fault::UsedAfterRelease {
        thing,
        released: *released,
        used,
    })
}

/// The lives of the things a resource on one of `core`'s threads made.
fn of_the_core<'c>(reading: &Reading, core: &'c [ThreadId]) -> impl Iterator<Item = Life> + 'c {
    reading
        .lives()
        .into_iter()
        .filter(move |life| life.made.is_some_and(|made| core.contains(&made.on)))
}

fn died(resources: &[ResourceLife], home: ThreadId) -> bool {
    resources
        .iter()
        .any(|resource| resource.home == home && resource.died.is_some())
}

fn breach(rule: Rule, fault: Fault) -> Breach {
    Breach { rule, fault }
}

#[cfg(test)]
mod fed {
    use std::thread::{self, ThreadId};

    use super::*;
    use crate::held_record::{Event, Happened};

    /// The host, the core's one kernel, and a thread that is neither.
    struct Threads {
        host: ThreadId,
        kernel: ThreadId,
        other: ThreadId,
    }

    fn threads() -> Threads {
        let spawned = || {
            thread::spawn(|| thread::current().id())
                .join()
                .expect("joined")
        };
        Threads {
            host: thread::current().id(),
            kernel: spawned(),
            other: spawned(),
        }
    }

    const BOX: Thing = Thing(1);

    fn fed(events: &[(Happened, ThreadId)]) -> Reading {
        events
            .iter()
            .map(|&(happened, on)| Event { happened, on })
            .collect()
    }

    fn made() -> Happened {
        Happened::Made {
            thing: BOX,
            side: Some(2),
        }
    }

    fn let_go() -> Happened {
        Happened::LetGo { thing: BOX }
    }

    fn released() -> Happened {
        Happened::Released { thing: BOX }
    }

    fn used() -> Happened {
        Happened::Used { thing: BOX }
    }

    fn at(at: usize, on: ThreadId) -> Moment {
        Moment { at, on }
    }

    /// Every judgement of `reading` for the core of one kernel, in order.
    fn judged(reading: &Reading, t: &Threads) -> Vec<Breach> {
        let core = [t.kernel];
        [
            after_a_drain(reading, &core, t.host),
            in_the_end(reading, &core),
            when_the_drop_returned(reading, &core),
        ]
        .concat()
    }

    #[test]
    fn a_box_made_used_let_go_released_and_torn_down_in_order_breaks_no_rule() {
        let t = threads();
        let reading = fed(&[
            (made(), t.kernel),
            (used(), t.kernel),
            (let_go(), t.host),
            (released(), t.kernel),
            (Happened::TornDown { home: t.kernel }, t.kernel),
        ]);

        assert_eq!(judged(&reading, &t), []);
    }

    #[test]
    fn a_release_before_the_let_go_breaks_q1() {
        let t = threads();
        let reading = fed(&[
            (made(), t.kernel),
            (released(), t.kernel),
            (let_go(), t.host),
        ]);

        let fault = Fault::ReleasedBeforeLetGo {
            thing: BOX,
            released: at(1, t.kernel),
            let_go: Some(at(2, t.host)),
        };
        assert_eq!(
            after_any_step(&reading),
            [breach(Rule::NeverReleasedWhileHeld, fault)]
        );
    }

    #[test]
    fn two_releases_break_q2() {
        let t = threads();
        let reading = fed(&[
            (made(), t.kernel),
            (let_go(), t.host),
            (released(), t.kernel),
            (released(), t.kernel),
        ]);

        let fault = Fault::ReleasedAgain {
            thing: BOX,
            first: at(2, t.kernel),
            again: at(3, t.kernel),
        };
        assert_eq!(
            after_any_step(&reading),
            [breach(Rule::ReleasedAtMostOnce, fault)]
        );
    }

    #[test]
    fn a_release_on_another_thread_breaks_q3_and_says_so_in_words() {
        let t = threads();
        let reading = fed(&[
            (made(), t.kernel),
            (let_go(), t.host),
            (released(), t.other),
        ]);

        let breaches = after_any_step(&reading);

        let fault = Fault::ReleasedAway {
            thing: BOX,
            made: at(0, t.kernel),
            released: at(2, t.other),
        };
        assert_eq!(breaches, [breach(Rule::ReleasedWhereItMustBe, fault)]);
        assert_eq!(
            breaches[0].fault.to_string(),
            format!(
                "thing 1, made on {:?} at event 0, was released on {:?} at event 2",
                t.kernel, t.other
            )
        );
    }

    #[test]
    fn a_teardown_before_the_release_breaks_q3() {
        let t = threads();
        let reading = fed(&[
            (made(), t.kernel),
            (let_go(), t.host),
            (Happened::TornDown { home: t.kernel }, t.kernel),
            (released(), t.kernel),
        ]);

        let fault = Fault::ReleasedAfterTeardown {
            thing: BOX,
            torn_down: at(2, t.kernel),
            released: at(3, t.kernel),
        };
        assert_eq!(
            after_any_step(&reading),
            [breach(Rule::ReleasedWhereItMustBe, fault)]
        );
    }

    #[test]
    fn a_teardown_on_another_thread_breaks_q3() {
        let t = threads();
        let reading = fed(&[
            (made(), t.kernel),
            (let_go(), t.host),
            (released(), t.kernel),
            (Happened::TornDown { home: t.kernel }, t.other),
        ]);

        let fault = Fault::TornDownAway {
            home: t.kernel,
            torn_down: at(3, t.other),
        };
        assert_eq!(
            after_any_step(&reading),
            [breach(Rule::ReleasedWhereItMustBe, fault)]
        );
    }

    #[test]
    fn a_teardown_with_a_box_never_released_breaks_q3_unless_the_kernel_died() {
        let t = threads();
        let torn_down = (Happened::TornDown { home: t.kernel }, t.kernel);
        let alive = fed(&[(made(), t.kernel), (let_go(), t.host), torn_down]);
        let dead = fed(&[
            (made(), t.kernel),
            (Happened::Died { home: t.kernel }, t.kernel),
            (let_go(), t.host),
            torn_down,
        ]);

        let fault = Fault::TornDownUnreleased {
            thing: BOX,
            made: at(0, t.kernel),
            torn_down: at(2, t.kernel),
        };
        assert_eq!(
            after_any_step(&alive),
            [breach(Rule::ReleasedWhereItMustBe, fault)]
        );
        assert_eq!(after_any_step(&dead), []);
    }

    #[test]
    fn a_box_let_go_on_the_host_s_thread_and_not_released_breaks_q4_after_a_drain() {
        let t = threads();
        let reading = fed(&[(made(), t.kernel), (let_go(), t.host)]);

        let fault = Fault::LetGoUnreleased {
            thing: BOX,
            made: at(0, t.kernel),
            let_go: at(1, t.host),
        };
        assert_eq!(after_any_step(&reading), []);
        assert_eq!(
            after_a_drain(&reading, &[t.kernel], t.host),
            [breach(Rule::NothingLetGoStays, fault)]
        );
    }

    #[test]
    fn a_box_let_go_on_the_core_s_own_kernel_thread_and_not_released_breaks_q4() {
        let t = threads();
        let reading = fed(&[(made(), t.kernel), (let_go(), t.kernel)]);

        let breaches = after_a_drain(&reading, &[t.kernel], t.host);

        assert_eq!(
            breaches
                .iter()
                .map(|breach| breach.rule)
                .collect::<Vec<_>>(),
            [Rule::NothingLetGoStays]
        );
    }

    #[test]
    fn a_box_of_a_dead_kernel_let_go_and_not_released_breaks_no_rule_after_a_drain() {
        let t = threads();
        let reading = fed(&[
            (made(), t.kernel),
            (Happened::Died { home: t.kernel }, t.kernel),
            (let_go(), t.host),
        ]);

        assert_eq!(after_a_drain(&reading, &[t.kernel], t.host), []);
    }

    #[test]
    fn q4_does_not_judge_a_box_let_go_on_a_thread_neither_the_host_s_nor_the_core_s() {
        let t = threads();
        let reading = fed(&[(made(), t.kernel), (let_go(), t.other)]);

        assert_eq!(after_a_drain(&reading, &[t.kernel], t.host), []);
    }

    #[test]
    fn a_use_after_the_release_breaks_q5() {
        let t = threads();
        let reading = fed(&[
            (made(), t.kernel),
            (let_go(), t.host),
            (released(), t.kernel),
            (used(), t.kernel),
        ]);

        let fault = Fault::UsedAfterRelease {
            thing: BOX,
            released: at(2, t.kernel),
            used: at(3, t.kernel),
        };
        assert_eq!(
            after_any_step(&reading),
            [breach(Rule::NeverUsedAfter, fault)]
        );
    }

    #[test]
    fn a_use_of_a_handle_never_made_breaks_q5() {
        let t = threads();
        let reading = fed(&[(used(), t.kernel)]);

        let fault = Fault::UsedUnmade {
            thing: BOX,
            used: at(0, t.kernel),
        };
        assert_eq!(
            after_any_step(&reading),
            [breach(Rule::NeverUsedAfter, fault)]
        );
    }

    #[test]
    fn a_box_still_held_in_the_end_breaks_q6() {
        let t = threads();
        let reading = fed(&[(made(), t.kernel)]);

        let fault = Fault::StillHeld {
            thing: BOX,
            made: at(0, t.kernel),
        };
        assert_eq!(
            in_the_end(&reading, &[t.kernel]),
            [breach(Rule::EverythingLetGoInTheEnd, fault)]
        );
    }

    #[test]
    fn a_box_of_a_live_kernel_let_go_and_not_released_in_the_end_breaks_q6() {
        let t = threads();
        let reading = fed(&[(made(), t.kernel), (let_go(), t.other)]);

        let fault = Fault::LetGoUnreleased {
            thing: BOX,
            made: at(0, t.kernel),
            let_go: at(1, t.other),
        };
        assert_eq!(
            in_the_end(&reading, &[t.kernel]),
            [breach(Rule::EverythingLetGoInTheEnd, fault)]
        );
    }

    #[test]
    fn a_box_not_released_when_the_core_s_drop_returned_breaks_q11() {
        let t = threads();
        let reading = fed(&[
            (made(), t.kernel),
            (let_go(), t.host),
            (Happened::TornDown { home: t.kernel }, t.kernel),
        ]);

        let fault = Fault::Unreleased {
            thing: BOX,
            made: at(0, t.kernel),
        };
        assert_eq!(
            when_the_drop_returned(&reading, &[t.kernel]),
            [breach(Rule::CleanWhenTheDropReturns, fault)]
        );
    }

    #[test]
    fn a_kernel_not_torn_down_when_the_core_s_drop_returned_breaks_q11() {
        let t = threads();
        let reading = fed(&[
            (made(), t.kernel),
            (let_go(), t.host),
            (released(), t.kernel),
        ]);

        let fault = Fault::NotTornDown { home: t.kernel };
        assert_eq!(
            when_the_drop_returned(&reading, &[t.kernel]),
            [breach(Rule::CleanWhenTheDropReturns, fault)]
        );
    }
}
