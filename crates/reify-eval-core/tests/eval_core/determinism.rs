//! What a body claims about determinism (contract 5.6, O8), and what
//! follows from the claim: a store shows whether each result was claimed
//! deterministic, and the answers downstream of a result not claimed
//! deterministic are those of a fresh evaluation handed that result
//! (contract 11, G0; PRD 5.5 check 2).

use std::cell::Cell as Counted;
use std::collections::BTreeSet;

use reify_eval_core::{
    Answer, Binding, Builder, Core, Cx, Declaration, Erased, Event, Failure, Hash128, Input,
    InputKey, Kind, KindId, Outcome, Path, Produced, Ref,
};

use crate::probe::{self, Log, Probe, Saw};
use crate::toy::{self, Cell, Collection, Contented, Elements, Part, Problem, Solution};

/// A test-local stand-in for a tolerant computation (catalogue, leaf ο):
/// reads the i64 at "choice" and answers 70.00000000000006 where it is 0
/// and 69.99999999999951 otherwise, each within its tolerance of 1e-9
/// around 70. It says its result is not deterministic, and hashes it by
/// value.
struct NearlySeventy;

impl Kind for NearlySeventy {
    type Out = f64;
    const ID: KindId = KindId("test.nearly_seventy");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<f64> {
        Produced::NotDeterministic(match toy::read_int(cx, "choice").await {
            Ok(Some(0)) => Outcome::of(70.000_000_000_000_06),
            Ok(Some(_)) => Outcome::of(69.999_999_999_999_51),
            Ok(None) => Outcome::Absent,
            Err(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &f64) -> Option<Hash128> {
        Some(Hash128::of_bytes(&out.to_bits().to_le_bytes()))
    }
}

/// Where the f64 at "n" is read: its value, or the outcome its reader
/// answers where there is none.
async fn read_n<T>(cx: &Cx) -> Result<f64, Outcome<T>> {
    match cx.read::<f64>(&Ref::binding("n")).await {
        Outcome::Value(n) => Ok(*n),
        Outcome::Absent => Err(Outcome::Absent),
        Outcome::Failure(failure) => Err(Outcome::Failure(failure)),
    }
}

/// Whether the f64 at "n" is at most 70: an exact verdict.
struct AtMostSeventy;

impl Kind for AtMostSeventy {
    type Out = bool;
    const ID: KindId = KindId("test.at_most_seventy");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<bool> {
        Produced::Deterministic(match read_n(cx).await {
            Ok(n) => Outcome::of(n <= 70.0),
            Err(outcome) => outcome,
        })
    }

    fn content(out: &bool) -> Option<Hash128> {
        Some(out.content())
    }
}

/// The floor of a tenth of the f64 at "n": an exact count.
struct Tens;

impl Kind for Tens {
    type Out = i64;
    const ID: KindId = KindId("test.tens");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        Produced::Deterministic(match read_n(cx).await {
            Ok(n) => Outcome::of((n / 10.0).floor() as i64),
            Err(outcome) => outcome,
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }
}

fn builder() -> Builder {
    toy::with_scope()
        .kind::<Collection>()
        .and_then(|builder| builder.kind::<NearlySeventy>())
        .and_then(|builder| builder.kind::<AtMostSeventy>())
        .and_then(|builder| builder.kind::<Tens>())
        .expect("distinct kinds")
}

/// Root scope "root": n, the stand-in over the input "choice"; v = n <= 70;
/// tens = floor(n / 10); and holes, a collection of `tens` elements.
fn tolerant(choice: i64) -> Vec<(InputKey, Input)> {
    let over_n = |kind| Declaration::new(kind).bind("n", toy::sibling(&["n"]));
    let mut inputs = vec![
        toy::named("choice", choice),
        toy::named("hole", toy::cell_over([toy::constant(1)])),
    ];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            (
                "n",
                Declaration::new(NearlySeventy::ID).bind("choice", toy::input("choice")),
            ),
            ("v", over_n(AtMostSeventy::ID)),
            ("tens", over_n(Tens::ID)),
            (
                "holes",
                toy::collection(toy::sibling(&["tens"]), toy::input("hole")),
            ),
        ]),
    ));
    inputs
}

/// What is compared downstream of n: the verdict v and how many elements
/// the collection has.
#[derive(Debug, PartialEq)]
struct Downstream {
    v: bool,
    holes: u64,
}

impl Downstream {
    fn paths() -> [Path; 2] {
        [toy::member("v"), toy::member("holes")]
    }

    fn of(answers: Vec<Answer<Erased>>) -> Self {
        let [v, holes] = <[_; 2]>::try_from(answers).expect("an answer per path");
        let holes = match holes.downcast::<Elements>() {
            Answer::Final(Outcome::Value(elements)) => elements.count,
            other => panic!("expected the collection's elements, got {other:?}"),
        };
        Self {
            v: toy::value_of(v),
            holes,
        }
    }

    /// What `core` tells downstream of n on a snapshot of `inputs`.
    fn told(core: &mut Core, inputs: Vec<(InputKey, Input)>) -> Self {
        let snapshot = core.snapshot(inputs);
        let [v, holes] = Self::paths();
        Self::of(toy::answers_to(core, &snapshot, &[&v, &holes]))
    }
}

#[test]
fn answers_downstream_of_a_nondeterministic_result_equal_a_fresh_evaluation_seeded_with_it() {
    let mut session = builder().build();
    let s1 = session.snapshot(tolerant(0));
    let s2 = toy::edited(&s1, [toy::named("choice", 1_i64)]);
    let [v, holes] = Downstream::paths();
    let told: Vec<Downstream> = [&s1, &s2]
        .into_iter()
        .map(|snapshot| {
            let answers = toy::answers_to(&mut session, snapshot, &[&v, &holes]);
            Downstream::of(answers)
        })
        .collect();
    for (snapshot, near) in [(&s1, 70.000_000_000_000_06), (&s2, 69.999_999_999_999_51)] {
        let n: f64 = toy::value_of(toy::answer_alone(&mut session, snapshot, &toy::member("n")));
        assert_eq!(n, near);
        assert!((n - 70.0).abs() <= 1e-9, "{n} is within its tolerance");
    }
    assert_eq!(
        told,
        [
            Downstream { v: false, holes: 7 },
            Downstream { v: true, holes: 6 }
        ],
        "the two snapshots legitimately differ downstream"
    );

    for (choice, told) in [0, 1].into_iter().zip(&told) {
        let seeded = session.selected_store(|result| !result.deterministic());
        let mut fresh = builder().on_store(seeded).build();
        assert_eq!(Downstream::told(&mut fresh, tolerant(choice)), *told);
        assert_eq!(
            fresh.counters().body_runs(NearlySeventy::ID),
            0,
            "the fresh core is handed n's result for choice {choice}"
        );
    }
}

#[test]
fn a_store_shows_keep_whether_each_result_was_claimed_deterministic() {
    let mut inputs = vec![toy::named("choice", 0_i64), toy::named("one", 1_i64)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            (
                "n",
                Declaration::new(NearlySeventy::ID).bind("choice", toy::input("choice")),
            ),
            ("c", toy::cell(&["one"])),
        ]),
    ));
    let mut core = builder().build();
    let snapshot = core.snapshot(inputs);
    toy::answers_to(
        &mut core,
        &snapshot,
        &[&toy::member("n"), &toy::member("c")],
    );

    let mut seen = BTreeSet::new();
    let _ = core.selected_store(|result| {
        seen.insert((result.kind(), result.deterministic()));
        false
    });

    assert!(seen.contains(&(Cell::ID, true)), "{seen:?}");
    assert!(seen.contains(&(NearlySeventy::ID, false)), "{seen:?}");
    assert!(!seen.contains(&(Cell::ID, false)), "{seen:?}");
    assert!(!seen.contains(&(NearlySeventy::ID, true)), "{seen:?}");
}

thread_local! {
    /// How many runs of `NumberedSolve` have ended on this test's thread.
    static NUMBERED: Counted<i64> = const { Counted::new(0) };
}

/// A toy solve that first reads the i64 at "given", and is blocked by it
/// where that read fails; then solves as the toy solve does, and answers
/// the first candidate that holds with one more part, the number of its
/// run on this thread. It says its result is not deterministic.
struct NumberedSolve;

impl Kind for NumberedSolve {
    type Out = Solution;
    const ID: KindId = KindId("test.numbered_solve");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Solution> {
        let given = Ref::binding("given");
        if let Outcome::Failure(_) = cx.read::<i64>(&given).await {
            return Produced::NotDeterministic(Outcome::Failure(Failure::BlockedBy { at: given }));
        }
        let problem = match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => problem,
            Outcome::Absent => return Produced::NotDeterministic(Outcome::Absent),
            Outcome::Failure(failure) => {
                return Produced::NotDeterministic(Outcome::Failure(failure));
            }
        };
        for candidate in &problem.candidates {
            if toy::holds(cx, candidate, problem.constraints).await {
                let run = NUMBERED.with(|runs| {
                    runs.set(runs.get() + 1);
                    runs.get()
                });
                let numbered = candidate.iter().cloned().chain([Part::Int(run)]);
                return Produced::NotDeterministic(Outcome::of(Solution(numbered.collect())));
            }
        }
        Produced::NotDeterministic(Outcome::Failure(Failure::OfKind {
            kind: Self::ID,
            code: toy::NO_CANDIDATE_HOLDS,
        }))
    }

    fn content(out: &Solution) -> Option<Hash128> {
        Some(out.content())
    }
}

fn numbered_builder() -> Builder {
    toy::with_solve()
        .kind::<NumberedSolve>()
        .and_then(|builder| builder.kind::<Probe>())
        .expect("distinct kinds")
}

/// Root scope "root": w, a cell over the input "w0"; a scope slot passed
/// width = w, whose numbered solve s reads its width first, then owns
/// depth over 0 to 10 under the constraint depth >= 0, with run, the
/// number its run gave it; and a probe over w, tried at 3 and at 3 again,
/// that logs slot/run under each trial. Under the second trial the solve's
/// lookup reaches the record filed under the first, at the same key, and
/// misses, since what it took in depended on the probe's view: its body
/// runs again and finishes where a result is filed.
fn tried_twice() -> Vec<(InputKey, Input)> {
    let sib = toy::sibling;
    let slot = toy::members([
        ("depth", toy::solved_int(sib(&["s"]), 0)),
        ("run", toy::solved_int(sib(&["s"]), 1)),
        (
            "s",
            toy::solve_shaped(
                NumberedSolve::ID,
                toy::input("depth.problem"),
                [sib(&["depth"])],
                [sib(&["c"])],
            )
            .bind("given", Binding::Passed(Ref::binding("width"))),
        ),
        ("c", toy::cell_over([sib(&["depth"])])),
    ]);
    let mut inputs = vec![
        toy::named("slot.members", slot),
        toy::named("w0", 1_i64),
        toy::named("w.problem", toy::ints([3, 3], 1)),
        toy::named("depth.problem", toy::ints(0..=10, 1)),
    ];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("w", toy::cell(&["w0"])),
            (
                "slot",
                toy::scope("slot.members").bind("width", sib(&["w"])),
            ),
            (
                "log",
                probe::probe(
                    toy::input("w.problem"),
                    [sib(&["w"])],
                    [sib(&["slot", "run"])],
                ),
            ),
        ]),
    ));
    inputs
}

/// The probe's log on `core`, with the events its request was told.
fn logged(core: &mut Core) -> (Log, Vec<Event>) {
    let snapshot = core.snapshot(tried_twice());
    let log = toy::member("log");
    let (request, events) = toy::evaluate_to_idle(core, &snapshot, &[&log]);
    let told = toy::the_value::<Log>(&events, &request, &log);
    (Log(told.0.clone()), events)
}

#[test]
fn a_second_run_at_a_filled_key_answers_the_result_already_held() {
    NUMBERED.with(|runs| runs.set(0));
    let mut session = numbered_builder().debug_mode().build();
    let (log, events) = logged(&mut session);
    assert_eq!(
        session.counters().body_runs(NumberedSolve::ID),
        2,
        "the solve runs under each trial, the second time at a key where a result is filed"
    );
    let first = vec![Saw::int(1, true)];
    assert_eq!(
        log,
        Log(vec![first.clone(), first]),
        "the second run answers with the result held at its key, the first run's"
    );
    let disagreed = toy::disagreements(&events);
    assert!(disagreed.is_empty(), "{disagreed:?}");

    let mut fresh = numbered_builder()
        .on_store(session.selected_store(|_| true))
        .build();
    assert_eq!(logged(&mut fresh).0, log, "a core on the session's store");
}
