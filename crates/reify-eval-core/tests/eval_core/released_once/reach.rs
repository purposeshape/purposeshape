//! Another reach (design section 6, rule Q10): core A makes the box; core
//! B is built on A's store, turned into a store or selected while A lives,
//! with its kernel in A's world (A's reach) or in a world of its own; B
//! measures the box; A is dropped before or after; and A's and B's holders
//! let go in every order. Inside the reach, B's kernel uses the box and is
//! told its volume; outside it, the read is refused before any use, and
//! B's kernel answers later sections with its death. Two live cores that
//! share a store keep each other's results, so the box goes only once one
//! of them is gone. B's drain does not wait for a release on A's kernel
//! (finding F1), so wherever B lets go last the walk waits on the record.
//! And finding F1 itself, held in place by one test.

use std::thread::{self, ThreadId};

use reify_eval_core::{Budget, Builder, Core, Input, InputKey, Path, Request, Snapshot};

use crate::held_record::{Reading, Thing};
use crate::toy::{self, Watch, World};

use super::breached::{self, Breached, Broken, Place, When};
use super::held_by::Holder;
use super::reached::{Count, Reached};
use super::rules::{self, Rule, Told};

const WALK: &str = "the family of another reach";

/// How B gets A's store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handed {
    /// A turned into a store, so gone before B is built.
    IntoStore,
    /// Selected from A while A lives.
    Selected,
}

/// Where B's kernel is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worlds {
    /// In A's world, so in A's reach.
    Same,
    /// In a world of its own, outside A's reach.
    Other,
}

/// A step after B measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    DropA,
    /// B ends its requests, drops its snapshot's value, takes its events
    /// and drains.
    BForgets,
    /// B trims and drains.
    BTrims,
    DropB,
}

impl Step {
    fn words(self) -> &'static str {
        match self {
            Step::DropA => "drop core A",
            Step::BForgets => "B ends its requests, drops its snapshot's value and drains",
            Step::BTrims => "B trims and drains",
            Step::DropB => "drop core B",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub handed: Handed,
    pub worlds: Worlds,
    /// Whether A lives while B measures.
    pub a_lives: bool,
    pub steps: Vec<Step>,
}

impl Plan {
    fn words(&self) -> Vec<String> {
        let handed = match self.handed {
            Handed::IntoStore => "A answers the shape and is turned into a store",
            Handed::Selected => "A answers the shape and a store is selected from it",
        };
        let worlds = match self.worlds {
            Worlds::Same => "B is built on it, its kernel in A's world",
            Worlds::Other => "B is built on it, its kernel in a world of its own",
        };
        let mut words = vec![handed.to_string(), worlds.to_string()];
        if self.handed == Handed::Selected && !self.a_lives {
            words.push(Step::DropA.words().to_string());
        }
        words.push("B measures the box".to_string());
        words.extend(self.steps.iter().map(|step| step.words().to_string()));
        words
    }
}

/// B's orders of letting go: forgetting before or after a trim, or no
/// trim, or B dropped at once.
const B_LETTING_GO: [&[Step]; 4] = [
    &[Step::BForgets, Step::BTrims, Step::DropB],
    &[Step::BTrims, Step::BForgets, Step::DropB],
    &[Step::BForgets, Step::DropB],
    &[Step::DropB],
];

/// Every session: each handing over, each world, A living or not while B
/// measures, and A's drop, where A lives, at every place among B's steps.
pub fn every_order() -> Vec<Plan> {
    let mut plans = Vec::new();
    for worlds in [Worlds::Same, Worlds::Other] {
        let handings = [
            (Handed::IntoStore, false),
            (Handed::Selected, false),
            (Handed::Selected, true),
        ];
        for (handed, a_lives) in handings {
            for b_steps in B_LETTING_GO {
                let places = if a_lives { 0..=b_steps.len() } else { 0..=0 };
                for at in places {
                    let mut steps = b_steps.to_vec();
                    if a_lives {
                        steps.insert(at, Step::DropA);
                    }
                    plans.push(Plan {
                        handed,
                        worlds,
                        a_lives,
                        steps,
                    });
                }
            }
        }
    }
    plans
}

/// Root scope r: `sh = shape(side)`, `ms = measure(sh)`, and `late`, a
/// shape of another side, which only a session outside the reach asks for.
fn design() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("side", 2_i64), toy::named("side.late", 5_i64)];
    inputs.extend(toy::root_scope(
        "r",
        toy::members([
            ("sh", toy::shape("side")),
            ("ms", toy::measure(toy::sibling(&["sh"]))),
            ("late", toy::shape("side.late")),
        ]),
    ));
    inputs
}

fn path(member: &str) -> Path {
    toy::below("r", &[member])
}

fn kinds() -> Builder {
    toy::with_every_kind()
}

/// A's box, made and answered, every holder of it on A's side let go but
/// A's store.
fn made_on_a(a: &mut Core) {
    let snapshot = a.snapshot(design());
    let request = a.evaluate(&snapshot, toy::demand([&path("sh")]), Budget::unlimited());
    a.run();
    drop(a.take_events());
    a.end(request);
    drop(snapshot);
    a.drain();
}

/// What B was told at `at`, asked on `snapshot`, its events taken; the
/// request is B's to end.
fn asked(b: &mut Core, snapshot: &Snapshot, at: &Path) -> (Request, Told) {
    let request = b.evaluate(snapshot, toy::demand([at]), Budget::unlimited());
    b.run();
    let answer = toy::the_answer(&b.take_events(), &request, at);
    (request, Told::of(&answer))
}

/// Who holds the box, as contract 5.5 says: A while it lives; B's index
/// until B forgets; B's store until B trims with neither A nor B's index
/// holding it, or B is dropped.
#[derive(Clone, Copy, Debug)]
struct Holding {
    a: bool,
    b_index: bool,
    b_store: bool,
}

impl Holding {
    fn after(mut self, step: Step) -> Self {
        match step {
            Step::DropA => self.a = false,
            Step::BForgets => self.b_index = false,
            Step::BTrims => self.b_store &= self.a || self.b_index,
            Step::DropB => (self.b_index, self.b_store) = (false, false),
        }
        self
    }

    fn holders(self) -> Vec<Holder> {
        [
            (self.a, Holder::TheCore),
            (self.b_index, Holder::OtherCoresIndex),
            (self.b_store, Holder::OtherCoresStore),
        ]
        .into_iter()
        .filter(|(held, _)| *held)
        .map(|(_, holder)| holder)
        .collect()
    }
}

/// The two cores, their worlds and kernels, and what B's host holds.
struct Session {
    a: Option<Core>,
    b: Option<Core>,
    a_world: World,
    b_world: World,
    a_watch: Watch,
    b_watch: Watch,
    b_snapshot: Option<Snapshot>,
    b_requests: Vec<Request>,
    the_box: Thing,
}

impl Session {
    fn a_kernel(&self) -> Vec<ThreadId> {
        self.a_watch.home().into_iter().collect()
    }

    fn b_kernel(&self) -> Vec<ThreadId> {
        self.b_watch.home().into_iter().collect()
    }

    /// The record of A's world, and of B's if it is another.
    fn records(&self, worlds: Worlds) -> (Reading, Option<Reading>) {
        let b = (worlds == Worlds::Other).then(|| self.b_world.record());
        (self.a_world.record(), b)
    }

    fn play(&mut self, step: Step) {
        match step {
            Step::DropA => drop(self.a.take()),
            Step::BForgets => {
                let b = self.b.as_mut().expect("B lives while it forgets");
                for request in self.b_requests.drain(..) {
                    b.end(request);
                }
                drop(self.b_snapshot.take());
                drop(b.take_events());
                b.drain();
            }
            Step::BTrims => {
                let b = self.b.as_mut().expect("B lives while it trims");
                b.trim();
                b.drain();
            }
            Step::DropB => {
                self.b_requests.clear();
                drop(self.b_snapshot.take());
                drop(self.b.take());
            }
        }
    }
}

pub fn walk(plans: &[Plan]) -> Result<Reached, Box<Breached>> {
    let mut reached = Reached::default();
    for plan in plans {
        played(plan, &mut reached)?;
    }
    Ok(reached)
}

fn place(words: &[String], when: When) -> Place<'_> {
    Place {
        walk: WALK,
        moves: words,
        when,
    }
}

/// A makes the box, B is built on A's store and measures it, judged by
/// Q10.
fn set_up(plan: &Plan, words: &[String], reached: &mut Reached) -> Result<Session, Box<Breached>> {
    let (a_world, a_watch, b_watch) = (World::default(), Watch::default(), Watch::default());
    let mut a = toy::ungated_in(kinds(), &a_watch, &a_world);
    made_on_a(&mut a);
    let the_box = a_world.record().lives()[0].thing;
    let (a, store) = match plan.handed {
        Handed::IntoStore => (None, a.into_store()),
        Handed::Selected => {
            let store = a.selected_store(|_| true);
            (plan.a_lives.then_some(a), store)
        }
    };
    let b_world = match plan.worlds {
        Worlds::Same => a_world.clone(),
        Worlds::Other => World::default(),
    };
    let mut b = toy::ungated_in(kinds().on_store(store), &b_watch, &b_world);
    let snapshot = b.snapshot(design());
    let (measured, told) = asked(&mut b, &snapshot, &path("ms"));
    let mut session = Session {
        a,
        b: None,
        a_world,
        b_world,
        a_watch,
        b_watch,
        b_snapshot: None,
        b_requests: vec![measured],
        the_box,
    };
    let (record, b_record) = session.records(plan.worlds);
    let b_kernel = session.b_kernel();
    let broken = match &b_record {
        None => {
            reached.add(Count::UsedOnTheOtherCoresKernel, 1);
            let user = b_kernel.first().copied().expect("B's kernel measured");
            rules::used_inside_its_reach(&record, the_box, user, &told)
        }
        Some(b_record) => {
            reached.add(Count::RefusedOutsideItsReach, 1);
            let mut broken = rules::refused_outside_its_reach(&record, b_record, the_box, &told);
            let (late, told) = asked(&mut b, &snapshot, &path("late"));
            session.b_requests.push(late);
            broken.extend(rules::told_as(
                Rule::RefusedOutsideItsReach,
                &Told::ResourceDead,
                &told,
            ));
            reached.add(Count::EndedWithTheKernelsDeath, 1);
            broken
        }
    };
    place(words, When::AfterSetUp).judged_in_two_worlds(
        breached::broken(broken),
        &record,
        b_record.as_ref(),
    )?;
    session.b = Some(b);
    session.b_snapshot = Some(snapshot);
    Ok(session)
}

/// The rules of any step in both worlds' records, the box held exactly
/// while `holding` says, and, where B drained, the rules of B's drain.
fn after_the_step(session: &Session, plan: &Plan, step: Step, holding: Holding) -> Vec<Broken> {
    let host = thread::current().id();
    let (record, b_record) = session.records(plan.worlds);
    let b_drained = matches!(step, Step::BForgets | Step::BTrims);
    let mut broken = Vec::new();
    for record in std::iter::once(&record).chain(b_record.as_ref()) {
        broken.extend(breached::after_the_step(
            record,
            &session.b_kernel(),
            host,
            b_drained,
        ));
    }
    let a_kernel = session.a_kernel();
    broken.extend(breached::held_otherwise(
        &record,
        &a_kernel,
        session.the_box,
        &holding.holders(),
    ));
    broken
}

fn played(plan: &Plan, reached: &mut Reached) -> Result<(), Box<Breached>> {
    let words = plan.words();
    let before = words.len() - plan.steps.len();
    let mut session = set_up(plan, &words, reached)?;
    let mut holding = Holding {
        a: session.a.is_some(),
        b_index: true,
        b_store: true,
    };
    for (at, step) in plan.steps.iter().enumerate() {
        session.play(*step);
        let was_held = !holding.holders().is_empty();
        holding = holding.after(*step);
        let (record, b_record) = session.records(plan.worlds);
        let when = When::AfterMoveUndrained(before + at + 1);
        let broken = after_the_step(&session, plan, *step, holding);
        place(&words, when).judged_in_two_worlds(broken, &record, b_record.as_ref())?;
        reached.add(Count::MovesJudged, 1);
        let kept_by_two = *step == Step::BTrims && holding.a && !holding.b_index;
        reached.add(Count::KeptByTwoLiveCores, u64::from(kept_by_two));
        if *step == Step::DropB {
            b_dropped_clean(&session, plan, &words)?;
        }
        if was_held && holding.holders().is_empty() {
            last_let_go(&session, *step, &words, reached)?;
        }
    }
    reached.add(Count::Sessions, 1);
    Ok(())
}

/// Q11 for B, whose kernel made nothing: torn down when B's drop returns.
fn b_dropped_clean(session: &Session, plan: &Plan, words: &[String]) -> Result<(), Box<Breached>> {
    let (record, b_record) = session.records(plan.worlds);
    let record = b_record.unwrap_or(record);
    let broken = rules::when_the_drop_returned(&record, &session.b_kernel());
    place(words, When::Closing("B dropped")).judged(breached::broken(broken), &record)
}

/// The box's last holder let go at `step`: if it was A's drop, Q11 at once;
/// else the record is waited on for the release on A's kernel and its
/// teardown, which B's drain or drop does not wait for.
fn last_let_go(
    session: &Session,
    step: Step,
    words: &[String],
    reached: &mut Reached,
) -> Result<(), Box<Breached>> {
    let a_kernel = session.a_kernel();
    if step == Step::DropA {
        let record = session.a_world.record();
        let mut broken = breached::when_the_drop_returned(&record, &a_kernel);
        broken.extend(breached::broken(rules::once_every_holder_let_go(
            &record, &a_kernel,
        )));
        place(words, When::Closing("A dropped, B holding nothing")).judged(broken, &record)?;
        reached.add(Count::DroppedWithNoHolderOutside, 1);
        reached.released_where_made(&record);
        return Ok(());
    }
    let record = session
        .a_world
        .wait_until(|record| record.unreleased().is_empty() && record.torn_down(&a_kernel));
    let mut broken = rules::after_any_step(&record);
    broken.extend(rules::once_every_holder_let_go(&record, &a_kernel));
    place(
        words,
        When::WaitedFor("the box released and A's kernel torn down"),
    )
    .judged(breached::broken(broken), &record)?;
    reached.released_where_made(&record);
    let after = match step {
        Step::DropB => Count::ReleasedAfterTheOtherCoresDrop,
        _ => Count::ReleasedAfterTheOtherCoresDrain,
    };
    reached.add(after, 1);
    Ok(())
}

/// What a run of the F1 test that does not end means, printed before B's
/// drain, so that a runner that reports a timed-out test's output shows it.
const IF_THE_DRAIN_DOES_NOT_RETURN: &str = "If this test does not end, B's drain is waiting for \
     the release of a box A's kernel made, which the test holds until the drain returns: finding \
     F1 is fixed (decision #12205). Rule Q4 can now be judged for another core's boxes: give \
     rules::after_a_drain the boxes B let go wherever they were made, judge it after B's drain in \
     released_once/reach.rs's walk in place of its wait on the record, and turn this test into \
     that rule.";

/// Finding F1, held in place (introduced with decision #12205): B, built
/// on the store A was turned into, is the box's last holder, and its trim
/// lets the box go. The release goes to A's kernel, which the test holds
/// inside that release, and B's drain returns with the release not yet run.
/// On a core whose drain waits for that release, the test does not end.
#[test]
fn another_core_s_drain_returns_before_the_release_of_a_box_it_let_go_last() {
    let world = World::default();
    let (a_watch, b_watch) = (Watch::default(), Watch::default());
    let (mut a, releases) = toy::ungated_holding_releases_in(kinds(), &a_watch, &world);
    made_on_a(&mut a);
    let mut b = toy::ungated_in(kinds().on_store(a.into_store()), &b_watch, &world);
    let snapshot = b.snapshot(design());
    let (measured, told) = asked(&mut b, &snapshot, &path("ms"));
    assert_eq!(told, Told::Volume(8), "B measured A's box");
    b.end(measured);
    drop(snapshot);
    b.trim();
    releases.reached();

    println!("{IF_THE_DRAIN_DOES_NOT_RETURN}");
    b.drain();
    let at_the_drain = world.record();
    releases.open();

    let life = &at_the_drain.lives()[0];
    assert!(
        life.let_go.is_some() && life.released.is_empty(),
        "B's drain waited for the release of a box A's kernel made: finding F1 is fixed \
         (decision #12205). Rule Q4 can now be judged for another core's boxes: give \
         rules::after_a_drain the boxes B let go wherever they were made, judge it after B's \
         drain in released_once/reach.rs's walk in place of its wait on the record, and turn \
         this test into that rule. The record when B's drain returned:\n{at_the_drain}"
    );
    let a_kernel: Vec<ThreadId> = a_watch.home().into_iter().collect();
    let record =
        world.wait_until(|record| record.unreleased().is_empty() && record.torn_down(&a_kernel));
    let mut broken = rules::after_any_step(&record);
    broken.extend(rules::once_every_holder_let_go(&record, &a_kernel));
    assert_eq!(broken, [], "{record}");
    drop(b);
}
