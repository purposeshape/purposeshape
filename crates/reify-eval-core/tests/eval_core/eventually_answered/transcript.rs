//! What the requests of one run are told, read in the order the core tells
//! it. At one path a request is told its final answer; or that the path is
//! pending; or that, and then the final answer; and nothing more (contract
//! 9, `Event::Answered`). A run that is told anything else has broken what
//! it is held to, whether or not its request is ended later.

use reify_eval_core::{Answer, Event, Failure, Request, RequestError, RequestId, SnapshotId};

use super::family::{Family, shown};
use super::judge::{Breach, alike};
use crate::toy::{self, Got};

/// How far a run has come.
#[derive(Debug, Clone, Copy, Default)]
pub struct Progress {
    pub rounds: u64,
    pub waits: u64,
    pub in_flight: usize,
}

/// A request of a run, by its place among those the run opened.
#[derive(Debug, Clone, Copy)]
pub struct Asked(usize);

/// What a request has been told at one path it demands.
#[derive(Debug, Clone, PartialEq)]
enum Telling {
    Nothing,
    Pending(Got),
    Final(Got),
}

impl Telling {
    /// What was told last.
    fn last(&self) -> Option<&Got> {
        match self {
            Telling::Nothing => None,
            Telling::Pending(told) | Telling::Final(told) => Some(told),
        }
    }

    /// This, and then `answer`; none where it may not follow.
    fn then(&self, answer: Got) -> Option<Telling> {
        match (self, answer) {
            (Telling::Nothing, pending @ Got::Pending(_)) => Some(Telling::Pending(pending)),
            (Telling::Final(_), _) | (Telling::Pending(_), Got::Pending(_)) => None,
            (Telling::Nothing | Telling::Pending(_), answer) => Some(Telling::Final(answer)),
        }
    }
}

struct Opened {
    request: Request,
    snapshot: SnapshotId,
    /// The places in `Family::asked` it demands.
    places: Vec<usize>,
    /// What it was told at each of `places`.
    told: Vec<Telling>,
    may_end_with: Option<RequestError>,
    opened_at: Progress,
    ended: bool,
}

/// What the requests of a run were told of, together.
#[derive(Debug, Clone, Copy, Default)]
pub struct Told {
    pub cycle: bool,
    /// Whether a request was told "cycle" that had waited for a section.
    pub cycle_after_a_wait: bool,
    pub pending: bool,
    /// Whether a request was told that its budget ran out.
    pub ended: bool,
    /// Whether one was, a round having been taken since it was opened.
    pub ended_after_a_round: bool,
    /// Whether one was as a section it had waited for was in flight.
    pub ended_in_a_section: bool,
}

pub struct Transcript<'a> {
    family: &'a Family,
    opened: Vec<Opened>,
    told: Told,
}

impl<'a> Transcript<'a> {
    pub fn new(family: &'a Family) -> Self {
        Self {
            family,
            opened: Vec::new(),
            told: Told::default(),
        }
    }

    /// Notes that `request`, for the asked paths at `places` on `snapshot`,
    /// was opened with the run as far as `at`. The core may end it with
    /// `may_end_with` alone.
    pub fn opened(
        &mut self,
        (request, snapshot): (Request, SnapshotId),
        places: &[usize],
        may_end_with: Option<RequestError>,
        at: Progress,
    ) -> Asked {
        self.opened.push(Opened {
            request,
            snapshot,
            places: places.to_vec(),
            told: vec![Telling::Nothing; places.len()],
            may_end_with,
            opened_at: at,
            ended: false,
        });
        Asked(self.opened.len() - 1)
    }

    pub fn has_ended(&self, asked: Asked) -> bool {
        self.opened[asked.0].ended
    }

    pub fn told(&self) -> Told {
        self.told
    }

    /// Holds `event`, heard with the run as far as `now`, to what its
    /// request was told before it.
    pub fn hear(&mut self, event: Event, now: Progress) -> Result<(), Breach> {
        let stray = format!("{event:?}");
        match event {
            Event::Answered {
                answer: Answer::Intermediate(_),
                ..
            } => Err(Breach::Stray(stray)),
            Event::Answered {
                request,
                snapshot,
                path,
                answer,
            } => {
                let asked = self.live(request, snapshot, stray)?;
                let mut places = self.opened[asked].places.iter();
                let place = places.position(|at| *self.family.path(*at) == path);
                let place = place.ok_or_else(|| Breach::NotDemanded(shown(&path)))?;
                self.answered(asked, place, toy::got(answer), now)
            }
            Event::Ended {
                request,
                snapshot,
                error,
            } => {
                let asked = self.live(request, snapshot, stray)?;
                self.ended(asked, error, now)
            }
            _ => Err(Breach::Stray(stray)),
        }
    }

    /// The place of `request`, which an event, `shown` so, names on
    /// `snapshot`: one this run opened there and the core has not ended.
    fn live(
        &self,
        request: RequestId,
        snapshot: SnapshotId,
        shown: String,
    ) -> Result<usize, Breach> {
        let mut opened = self.opened.iter();
        let asked = opened.position(|one| (one.request.id(), one.snapshot) == (request, snapshot));
        match asked {
            None => Err(Breach::NotOpened(shown)),
            Some(asked) if self.opened[asked].ended => Err(Breach::ToldOnceEnded(shown)),
            Some(asked) => Ok(asked),
        }
    }

    fn answered(
        &mut self,
        asked: usize,
        place: usize,
        answer: Got,
        now: Progress,
    ) -> Result<(), Breach> {
        let opened = &mut self.opened[asked];
        let is_cycle = answer == Got::Failed(Failure::Cycle);
        self.told.cycle |= is_cycle;
        self.told.cycle_after_a_wait |= is_cycle && now.waits > opened.opened_at.waits;
        self.told.pending |= matches!(answer, Got::Pending(_));
        let before = &opened.told[place];
        let Some(told) = before.then(answer.clone()) else {
            return Err(Breach::ToldAgain {
                path: self.family.shown(&[opened.places[place]]),
                before: before.last().cloned().map(Box::new),
                then: Box::new(answer),
            });
        };
        opened.told[place] = told;
        Ok(())
    }

    /// Holds that the request at `asked` may be ended with `error`: by the
    /// budget it was given, and while it is owed an answer. One told at
    /// every path it demands, final or pending, is owed none and spends
    /// nothing (contract 7.6 and 9).
    fn ended(&mut self, asked: usize, error: RequestError, now: Progress) -> Result<(), Breach> {
        let opened = &mut self.opened[asked];
        if opened.may_end_with.as_ref() != Some(&error) {
            return Err(Breach::EndedWith(error));
        }
        if !opened.told.contains(&Telling::Nothing) {
            return Err(Breach::EndedOwedNothing(error));
        }
        opened.ended = true;
        let took_a_round = now.rounds > opened.opened_at.rounds;
        let none_is_live = self.opened.iter().all(|opened| opened.ended);
        self.told.ended = true;
        self.told.ended_after_a_round |= took_a_round;
        self.told.ended_in_a_section |= none_is_live && now.in_flight > 0;
        Ok(())
    }

    /// Holds, with the core at rest, that each request was told last at each
    /// path what the family states; one the core ended may have been told
    /// nothing there.
    pub fn at_rest(&self) -> Result<(), Breach> {
        self.opened.iter().try_for_each(|opened| {
            let mut told = opened.places.iter().zip(&opened.told);
            told.try_for_each(|(at, told)| match told.last() {
                Some(told) => is_due(self.family, *at, told),
                None if opened.ended => Ok(()),
                None => Err(Breach::Untold(self.family.shown(&[*at]))),
            })
        })
    }
}

/// Holds that `told` is what the family states at the asked path at `at`.
pub fn is_due(family: &Family, at: usize, told: &Got) -> Result<(), Breach> {
    let due = family.due(at);
    if alike(told, due) {
        return Ok(());
    }
    Err(Breach::ToldOtherwise {
        path: family.shown(&[at]),
        told: Box::new(told.clone()),
        due: Box::new(due.clone()),
    })
}

mod tests {
    use reify_eval_core::{
        Answer, Budget, Core, Event, Outcome, OutsideFailure, Path, RequestError, RequestId,
        Snapshot, SnapshotId,
    };

    use super::super::family::Family;
    use super::super::judge::Breach;
    use super::{Progress, Transcript};
    use crate::toy::{self, Got};

    const TIME_UP: RequestError = RequestError::PathsBudgetExhausted { budget: 1 };

    /// A family that is asked for a, which answers 1, and b, which is
    /// pending.
    fn family() -> Family {
        let pending = Got::Pending(OutsideFailure::WaitedOutsideCore);
        let asked = [(toy::at("a"), Got::Int(1)), (toy::at("b"), pending)];
        Family::of("two paths", Vec::new(), asked)
    }

    /// One request for a and b, which its budget may end, and the events a
    /// test makes for it.
    struct Script<'a> {
        core: Core,
        snapshot: Snapshot,
        request: RequestId,
        transcript: Transcript<'a>,
    }

    impl<'a> Script<'a> {
        fn of(family: &'a Family) -> Self {
            let mut core = toy::with_cell().build();
            let snapshot = core.snapshot([]);
            let demand = family.demand(&[0, 1]);
            let request = core.evaluate(&snapshot, demand, Budget::unlimited());
            let id = request.id();
            let mut transcript = Transcript::new(family);
            let on = (request, snapshot.id());
            transcript.opened(on, &[0, 1], Some(TIME_UP), Progress::default());
            Self {
                core,
                snapshot,
                request: id,
                transcript,
            }
        }

        fn hear(&mut self, event: Event) -> Result<(), Breach> {
            self.transcript.hear(event, Progress::default())
        }

        fn answered_on(&self, snapshot: SnapshotId, path: Path, answer: Got) -> Event {
            let answer = match answer {
                Got::Int(value) => Answer::Final(Outcome::of(value).erase()),
                Got::Pending(failure) => Answer::Pending {
                    last: None,
                    failure,
                },
                other => panic!("no script tells {other:?}"),
            };
            Event::Answered {
                request: self.request,
                snapshot,
                path,
                answer,
            }
        }

        fn tell(&mut self, path: &str, answer: Got) -> Result<(), Breach> {
            let event = self.answered_on(self.snapshot.id(), toy::at(path), answer);
            self.hear(event)
        }

        fn end(&mut self, error: RequestError) -> Result<(), Breach> {
            self.hear(Event::Ended {
                request: self.request,
                snapshot: self.snapshot.id(),
                error,
            })
        }
    }

    fn pending() -> Got {
        Got::Pending(OutsideFailure::WaitedOutsideCore)
    }

    #[test]
    fn a_request_told_what_is_due_at_each_path_is_as_it_must_be_at_rest() {
        let family = family();
        let mut script = Script::of(&family);
        script.tell("a", pending()).expect("a may be pending first");
        script.tell("a", Got::Int(1)).expect("then final");
        script.tell("b", pending()).expect("b is pending");
        script.transcript.at_rest().expect("each is as stated");
    }

    #[test]
    fn a_live_request_told_nothing_at_a_path_is_not_as_it_must_be_at_rest() {
        let family = family();
        let mut script = Script::of(&family);
        script.tell("a", Got::Int(1)).expect("a is final");
        let untold = script.transcript.at_rest();
        assert!(matches!(untold, Err(Breach::Untold(_))), "{untold:?}");
        script.end(TIME_UP).expect("it is owed an answer at b");
        script.transcript.at_rest().expect("it is ended");
    }

    #[test]
    fn a_request_told_another_answer_than_is_due_breaks_at_rest_though_it_is_ended() {
        let family = family();
        let mut script = Script::of(&family);
        script.tell("a", Got::Int(2)).expect("one final answer");
        script.end(TIME_UP).expect("it is owed an answer at b");
        let told = script.transcript.at_rest();
        assert!(
            matches!(told, Err(Breach::ToldOtherwise { .. })),
            "{told:?}"
        );
    }

    #[test]
    fn nothing_is_told_after_a_final_answer_nor_pending_twice() {
        let family = family();
        for (first, then) in [
            (Got::Int(1), Got::Int(1)),
            (Got::Int(1), pending()),
            (pending(), pending()),
        ] {
            let mut script = Script::of(&family);
            script.tell("a", first).expect("the first may be told");
            let again = script.tell("a", then);
            assert!(matches!(again, Err(Breach::ToldAgain { .. })), "{again:?}");
        }
    }

    #[test]
    fn nothing_is_told_to_a_request_the_core_has_ended() {
        let family = family();
        let mut script = Script::of(&family);
        script.end(TIME_UP).expect("it is owed both answers");
        let told = script.tell("a", Got::Int(1));
        assert!(matches!(told, Err(Breach::ToldOnceEnded(_))), "{told:?}");
        let ended = script.end(TIME_UP);
        assert!(matches!(ended, Err(Breach::ToldOnceEnded(_))), "{ended:?}");
    }

    #[test]
    fn a_request_is_ended_by_its_own_budget_alone_and_only_while_owed_an_answer() {
        let family = family();
        let another = RequestError::PathsBudgetExhausted { budget: 2 };
        let other = Script::of(&family).end(another);
        assert!(matches!(other, Err(Breach::EndedWith(_))), "{other:?}");
        for at_b in [Got::Int(1), pending()] {
            let mut script = Script::of(&family);
            script.tell("a", Got::Int(1)).expect("a is final");
            script.tell("b", at_b).expect("b is told");
            let ended = script.end(TIME_UP);
            assert!(
                matches!(ended, Err(Breach::EndedOwedNothing(_))),
                "{ended:?}"
            );
        }
    }

    #[test]
    fn an_event_names_a_request_of_the_run_its_snapshot_and_a_path_it_demands() {
        let family = family();
        let mut script = Script::of(&family);
        let undemanded = script.tell("c", Got::Int(1));
        assert!(
            matches!(undemanded, Err(Breach::NotDemanded(_))),
            "{undemanded:?}"
        );
        let other = script.core.snapshot([toy::named("one", 1_i64)]);
        let event = script.answered_on(other.id(), toy::at("a"), Got::Int(1));
        let elsewhere = script.hear(event);
        assert!(
            matches!(elsewhere, Err(Breach::NotOpened(_))),
            "{elsewhere:?}"
        );
        let event = script.answered_on(script.snapshot.id(), toy::at("a"), Got::Int(1));
        let unopened = Transcript::new(&family).hear(event, Progress::default());
        assert!(
            matches!(unopened, Err(Breach::NotOpened(_))),
            "{unopened:?}"
        );
    }

    #[test]
    fn an_intermediate_answer_is_refused() {
        let family = family();
        let mut script = Script::of(&family);
        let stray = script.hear(Event::Answered {
            request: script.request,
            snapshot: script.snapshot.id(),
            path: toy::at("a"),
            answer: Answer::Intermediate(Outcome::of(1_i64).erase()),
        });
        assert!(matches!(stray, Err(Breach::Stray(_))), "{stray:?}");
    }
}
