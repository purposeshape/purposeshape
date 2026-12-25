//! What a body claims about determinism (contract 5.6, O8), and what
//! follows from the claim: a store shows whether each result was claimed
//! deterministic, and the answers downstream of a result not claimed
//! deterministic are those of a fresh evaluation handed that result
//! (contract 11, G0; PRD 5.5 check 2).

use std::cell::Cell as Counted;
use std::collections::BTreeSet;
use std::num::NonZeroU64;
use std::thread::LocalKey;

use reify_eval_core::{
    Answer, Binding, Builder, ClaimFailure, Core, Cx, Declaration, Erased, Event, Failure, Hash128,
    Input, InputKey, Kind, KindId, Outcome, Path, Produced, Ref, SnapshotId,
};

use crate::probe::{self, Log, Probe, Saw, Sight};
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

    fn size(_out: &Self::Out) -> u64 {
        1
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

    fn size(_out: &Self::Out) -> u64 {
        1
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

    fn size(_out: &Self::Out) -> u64 {
        1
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
    /// How many runs of a numbered solve have ended on this test's thread.
    static NUMBERED: Counted<i64> = const { Counted::new(0) };
}

/// A toy solve that first reads the i64 at "given", and is blocked by it
/// where that read fails; then solves as the toy solve does, and answers
/// the first candidate that holds with one more part, the number of its
/// run on this thread, with the claim `DETERMINISTIC`. `NumberedSolve`
/// says its result is not deterministic; `FalselyDeterministicSolve`
/// claims it is, breaking O8 on purpose.
struct NumberedSolveIn<const DETERMINISTIC: bool>;

type NumberedSolve = NumberedSolveIn<false>;
type FalselyDeterministicSolve = NumberedSolveIn<true>;

impl<const DETERMINISTIC: bool> NumberedSolveIn<DETERMINISTIC> {
    fn claimed(outcome: Outcome<Solution>) -> Produced<Solution> {
        if DETERMINISTIC {
            Produced::Deterministic(outcome)
        } else {
            Produced::NotDeterministic(outcome)
        }
    }
}

impl<const DETERMINISTIC: bool> Kind for NumberedSolveIn<DETERMINISTIC> {
    type Out = Solution;
    const ID: KindId = if DETERMINISTIC {
        KindId("test.numbered_solve.claimed_deterministic")
    } else {
        KindId("test.numbered_solve")
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Solution> {
        let given = Ref::binding("given");
        if let Outcome::Failure(_) = cx.read::<i64>(&given).await {
            return Self::claimed(Outcome::Failure(Failure::BlockedBy { at: given }));
        }
        let problem = match cx.read::<Problem>(&Ref::binding("problem")).await {
            Outcome::Value(problem) => problem,
            Outcome::Absent => return Self::claimed(Outcome::Absent),
            Outcome::Failure(failure) => return Self::claimed(Outcome::Failure(failure)),
        };
        for candidate in &problem.candidates {
            if toy::holds(cx, candidate, problem.constraints).await {
                let run = next_run(&NUMBERED);
                let numbered = candidate.iter().cloned().chain([Part::Int(run)]);
                return Self::claimed(Outcome::of(Solution(numbered.collect())));
            }
        }
        Self::claimed(Outcome::Failure(Failure::OfKind {
            kind: Self::ID,
            code: toy::NO_CANDIDATE_HOLDS,
        }))
    }

    fn content(out: &Solution) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

fn numbered_builder() -> Builder {
    toy::with_solve()
        .kind::<NumberedSolve>()
        .and_then(|builder| builder.kind::<FalselyDeterministicSolve>())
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
fn tried_twice(numbered: KindId) -> Vec<(InputKey, Input)> {
    let sib = toy::sibling;
    let slot = toy::members([
        ("depth", toy::solved_int(sib(&["s"]), 0)),
        ("run", toy::solved_int(sib(&["s"]), 1)),
        (
            "s",
            toy::solve_shaped(
                numbered,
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

/// What a probe over the numbered solve logged, on a snapshot of
/// `tried_twice`.
struct Logged {
    log: Log,
    /// The events of the turn its request ran in.
    events: Vec<Event>,
    snapshot: SnapshotId,
}

/// The probe's log on `core`, over the numbered solve `numbered`.
fn logged(core: &mut Core, numbered: KindId) -> Logged {
    let snapshot = core.snapshot(tried_twice(numbered));
    let log = toy::member("log");
    let (request, events) = toy::evaluate_to_idle(core, &snapshot, &[&log]);
    let told = toy::the_value::<Log>(&events, &request, &log);
    Logged {
        log: Log(told.0.clone()),
        events,
        snapshot: snapshot.id(),
    }
}

/// The path of the numbered solve in `tried_twice`.
fn numbered_solve() -> Path {
    toy::below("root", &["slot", "s"])
}

#[test]
fn a_second_run_at_a_filled_key_answers_the_result_already_held() {
    NUMBERED.with(|runs| runs.set(0));
    let mut session = numbered_builder().debug_mode().build();
    let Logged { log, events, .. } = logged(&mut session, NumberedSolve::ID);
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
    let claims_failed = claims_failed(&events);
    assert!(
        claims_failed.is_empty(),
        "a run that makes no claim is never reported for differing from the held result: \
         {claims_failed:?}"
    );

    let mut fresh = numbered_builder()
        .on_store(session.selected_store(|_| true))
        .build();
    assert_eq!(
        logged(&mut fresh, NumberedSolve::ID).log,
        log,
        "a core on the session's store"
    );
}

/// The next number of `runs`, counted from 1.
fn next_run(runs: &'static LocalKey<Counted<i64>>) -> i64 {
    runs.with(|runs| {
        runs.set(runs.get() + 1);
        runs.get()
    })
}

/// Each false claim of determinism told among `events`: in which snapshot,
/// where, of which kind, and how it was found false.
fn claims_failed(events: &[Event]) -> Vec<(SnapshotId, Path, KindId, ClaimFailure)> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::ClaimFailed {
                snapshot,
                path,
                kind,
                failure,
            } => Some((*snapshot, path.clone(), *kind, failure.clone())),
            _ => None,
        })
        .collect()
}

/// The failures of determinism claims of kind `kind` among `events`.
fn claims_of_kind_failed(events: &[Event], kind: KindId) -> Vec<ClaimFailure> {
    claims_failed(events)
        .into_iter()
        .filter(|(_, _, of, _)| *of == kind)
        .map(|(_, _, _, failure)| failure)
        .collect()
}

/// Q-C2, what is left of it (catalogue section 6), as Leo ruled it
/// (2026-12-09, esc-10571-3): a run that claimed its result deterministic,
/// and finished at a key where another result is held, is reported where
/// the two differ. Step-5's model, with the numbered solve claiming its
/// result deterministic, falsely: under the second trial it runs again at
/// the key the run under the first filed, and returns a result other than
/// the one held there. Contract 5.6 settles the answer: at most one result
/// per key is live, so the second run answers the held result. The core
/// reports the claim false there, with the debug mode's re-runs off; with
/// every claim re-run, the re-run of a run, numbered on, reports another
/// content too.
#[test]
fn a_false_determinism_claim_at_a_filled_key_is_reported_and_answers_the_result_already_held() {
    let held = vec![Saw::int(1, true)];

    NUMBERED.with(|runs| runs.set(0));
    let mut session = numbered_builder().debug_mode().build();
    let Logged {
        log,
        events,
        snapshot,
    } = logged(&mut session, FalselyDeterministicSolve::ID);
    assert_eq!(
        session.counters().body_runs(FalselyDeterministicSolve::ID),
        2,
        "the solve runs under each trial, the second time at a key where a result is filed"
    );
    assert_eq!(
        log,
        Log(vec![held.clone(), held.clone()]),
        "the second run, numbered 2, answers with the result held at its key, numbered 1"
    );
    let disagreed = toy::disagreements(&events);
    assert!(disagreed.is_empty(), "{disagreed:?}");
    assert_eq!(
        claims_failed(&events),
        [(
            snapshot,
            numbered_solve(),
            FalselyDeterministicSolve::ID,
            ClaimFailure::OtherContentThanHeld
        )],
        "the second run's dropped result differs from the one held at its key"
    );

    NUMBERED.with(|runs| runs.set(0));
    let mut rerunning = numbered_builder().rerun_claims(NonZeroU64::MIN).build();
    let Logged { log, events, .. } = logged(&mut rerunning, FalselyDeterministicSolve::ID);
    assert_eq!(log, Log(vec![held.clone(), held]));
    let failed = claims_of_kind_failed(&events, FalselyDeterministicSolve::ID);
    assert!(
        failed.contains(&ClaimFailure::OtherContentThanHeld),
        "the second run's result differs from the held one: {failed:?}"
    );
    assert!(
        failed.contains(&ClaimFailure::OtherContent),
        "a re-run is numbered on, so its content differs: {failed:?}"
    );
}

thread_local! {
    /// How many times `HeldContentPanics::content` panicked on this
    /// thread.
    static HELD_CONTENT_PANICS: Counted<u64> = const { Counted::new(0) };
}

/// `FalselyDeterministicSolve`'s body under an id of its own, whose
/// `content` panics on a result numbered below the runs ended so far on
/// this thread: on the result held at a key once a later run there has
/// ended, never on the result a run has just produced. It breaks O15 and
/// O17 on purpose.
struct HeldContentPanics;

impl Kind for HeldContentPanics {
    type Out = Solution;
    const ID: KindId = KindId("test.numbered_solve.held_content_panics");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Solution> {
        <FalselyDeterministicSolve as Kind>::run(cx).await
    }

    fn content(out: &Solution) -> Option<Hash128> {
        let ended = NUMBERED.with(Counted::get);
        if matches!(out.0.last(), Some(Part::Int(run)) if *run < ended) {
            HELD_CONTENT_PANICS.with(|panics| panics.set(panics.get() + 1));
            panic!("toy content broke on the held result");
        }
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The model of the test above, with a kind whose `content` panics on the
/// result held at the key once the second run there has ended: comparing
/// the held result with the second run's meets the panic. As Leo ruled
/// (2026-12-20, esc-12076-3, Q1 = B), a panic in a function beside the body
/// on a result already stored is a failure at the path that needed it,
/// given in the snapshot's index only: the second run's node answers the
/// failure naming `content` in place of the held result, so slot/run, which
/// reads it, is blocked under the second trial, and no claim is shown
/// false. The host call returns.
#[test]
fn a_held_result_whose_content_panics_when_compared_with_a_later_run_gives_that_run_s_node_a_failure_naming_content()
 {
    let held = vec![Saw::int(1, true)];
    let blocked = vec![Saw::of(
        Sight::Failed(Failure::BlockedBy {
            at: Ref::binding("solve"),
        }),
        true,
    )];

    NUMBERED.with(|runs| runs.set(0));
    HELD_CONTENT_PANICS.with(|panics| panics.set(0));
    let mut session = numbered_builder()
        .kind::<HeldContentPanics>()
        .expect("distinct kinds")
        .build();
    let Logged { log, events, .. } = logged(&mut session, HeldContentPanics::ID);
    assert_eq!(
        session.counters().body_runs(HeldContentPanics::ID),
        2,
        "the solve runs under each trial, the second time at a key where a result is filed"
    );
    assert_eq!(
        log,
        Log(vec![held, blocked]),
        "under the second trial the solve's node answers the failure naming content, so slot/run is blocked by it"
    );
    assert_eq!(
        claims_of_kind_failed(&events, HeldContentPanics::ID),
        [],
        "no claim is shown false where the held result's content panicked"
    );
    assert!(
        HELD_CONTENT_PANICS.with(Counted::get) >= 1,
        "comparing the held result with the second run's met the panic"
    );
}

thread_local! {
    /// How many runs of `Jitter` have ended on this test's thread.
    static JITTERS: Counted<i64> = const { Counted::new(0) };
    /// How many runs of `Ticket` have ended on this test's thread.
    static TICKETS: Counted<i64> = const { Counted::new(0) };
    /// How many runs of `OpaqueTicket` have ended on this test's thread.
    static OPAQUE_TICKETS: Counted<i64> = const { Counted::new(0) };
}

/// Reads the i64 at "u" and answers it less the number of its run on this
/// thread: a result that differs from run to run and, under a trial,
/// depends on what the trial supposes. It says its result is not
/// deterministic, and hashes it by value.
struct Jitter;

impl Kind for Jitter {
    type Out = i64;
    const ID: KindId = KindId("test.jitter");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        Produced::NotDeterministic(match toy::read_int(cx, "u").await {
            Ok(Some(u)) => Outcome::of(u - next_run(&JITTERS)),
            Ok(None) => Outcome::Absent,
            Err(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the i64 at "x" and answers the number of its run on this thread,
/// negated. It says its result is not deterministic, and hashes it by
/// value.
struct Ticket;

impl Kind for Ticket {
    type Out = i64;
    const ID: KindId = KindId("test.ticket");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        Produced::NotDeterministic(match toy::read_int(cx, "x").await {
            Ok(Some(_)) => Outcome::of(-next_run(&TICKETS)),
            Ok(None) => Outcome::Absent,
            Err(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

fn opener_builder() -> Builder {
    toy::with_solve()
        .kind::<Jitter>()
        .and_then(|builder| builder.kind::<Ticket>())
        .expect("distinct kinds")
}

/// Root scope "root": the toy solve "solve" over u, tried at 1, 2 and 3,
/// whose one constraint is "c", declared `constraint`, and the members of
/// `others`. The toy solve claims its result deterministic.
fn opener_over(
    constraint: Declaration,
    others: Vec<(&'static str, Declaration)>,
) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("x", 0_i64),
        toy::named(
            "problem",
            toy::problem([1, 2, 3].map(|u| vec![Part::Int(u)]), 1),
        ),
    ];
    let mut members = vec![
        (
            "solve",
            toy::solve(
                toy::input("problem"),
                [toy::sibling(&["u"])],
                [toy::sibling(&["c"])],
            ),
        ),
        ("u", toy::solved_int(toy::sibling(&["solve"]), 0)),
        ("c", constraint),
    ];
    members.extend(others);
    inputs.extend(toy::root_scope("root", toy::members(members)));
    inputs
}

/// What a session and a fresh core seeded from it told (PRD 5.5 check 2).
struct Told {
    /// The session's answer at each path asked, in order.
    session: Vec<Answer<Erased>>,
    /// The fresh core's answer at each path asked, in order.
    fresh: Vec<Answer<Erased>>,
    /// Each kind of result the session's `selected_store` showed `keep`,
    /// with whether it was claimed deterministic.
    kept: BTreeSet<(KindId, bool)>,
    /// How many toy-solve bodies the fresh core ran.
    fresh_solve_runs: u64,
}

impl Told {
    /// The answer of `answers` at `path`, one of `asked`.
    fn at(answers: &[Answer<Erased>], asked: &[Path], path: &Path) -> Answer<Erased> {
        let index = asked.iter().position(|of| of == path).expect("asked");
        answers[index].clone()
    }
}

/// Each answer at `asked` a session told, asked for in one request on a
/// snapshot of `inputs`, then each of them as a fresh core seeded with the
/// session's results not claimed deterministic tells it, asked one at a
/// time in the same order (PRD 5.5 check 2).
fn told_by_session_and_fresh(inputs: &dyn Fn() -> Vec<(InputKey, Input)>, asked: &[Path]) -> Told {
    JITTERS.with(|runs| runs.set(0));
    TICKETS.with(|runs| runs.set(0));
    let mut session = opener_builder().debug_mode().build();
    let snapshot = session.snapshot(inputs());
    let paths: Vec<&Path> = asked.iter().collect();
    let told = toy::answers_to(&mut session, &snapshot, &paths);
    let mut kept = BTreeSet::new();
    let seeded = session.selected_store(|result| {
        kept.insert((result.kind(), result.deterministic()));
        !result.deterministic()
    });
    let mut fresh = opener_builder().on_store(seeded).build();
    let snapshot = fresh.snapshot(inputs());
    let fresh_told = asked
        .iter()
        .map(|path| toy::answer_alone_and_end(&mut fresh, &snapshot, path))
        .collect();
    Told {
        session: told,
        fresh: fresh_told,
        kept,
        fresh_solve_runs: fresh.counters().body_runs(toy::Solve::ID),
    }
}

/// Q-C24 (catalogue section 6, property C22), as Leo ruled it (2026-12-09,
/// esc-10571-3): a view-opener whose trials took a result that is not
/// deterministic is itself not deterministic, whatever its body claims.
/// Here the toy solve, which claims its result deterministic, tries u at
/// 1, 2 and 3 under a constraint c that answers u less the number of its
/// run, so which candidate holds depends on which result each trial's c
/// gave: run 1 under u = 1 gives 0, which holds. The solve's result is
/// therefore not deterministic, and a fresh core handed the session's
/// results not claimed deterministic is handed it: it runs no solve body,
/// its record check finding the c the session's trial filed, and answers
/// as the session did. Run again instead, c would give -1, -1 and -1, and
/// no candidate would hold.
#[test]
fn a_view_opener_whose_trial_computed_a_nondeterministic_result_is_not_deterministic() {
    let jitter = Declaration::new(Jitter::ID).bind("u", toy::sibling(&["u"]));
    let inputs = || opener_over(jitter.clone(), Vec::new());
    let solve = toy::member("solve");
    let asked = std::slice::from_ref(&solve);
    let told = told_by_session_and_fresh(&inputs, asked);
    let solution =
        |answers: &[Answer<Erased>]| toy::value_of::<Solution>(Told::at(answers, asked, &solve));
    assert_eq!(
        solution(&told.session),
        Solution(vec![Part::Int(1)]),
        "u = 1 holds, as before the ruling"
    );
    assert!(
        told.kept.contains(&(toy::Solve::ID, false)),
        "the solve's trial computed c, which is not deterministic: {:?}",
        told.kept
    );
    assert!(
        !told.kept.contains(&(toy::Solve::ID, true)),
        "{:?}",
        told.kept
    );
    assert_eq!(solution(&told.fresh), solution(&told.session));
    assert_eq!(
        told.fresh_solve_runs, 0,
        "the fresh core is handed the solve's result"
    );
    assert_eq!(
        JITTERS.with(Counted::get),
        1,
        "c ran once, under the session's trial at u = 1; the fresh core's record check found it"
    );
}

/// Q-C24, the variant of task 10571's note of 2026-11-30, item 3, as Leo
/// ruled it (2026-12-09, esc-10571-3): a trial reads a node that does not
/// depend on its substitution, which the session's snapshot answers too. A
/// view's index starts empty, so the trial works that node out again
/// through the store, and finds the result filed there. Here n answers the
/// number of its run, negated, and the toy solve's constraint is the cell
/// c = u + n, so a trial that read another n than the snapshot shows would
/// make another candidate hold: n = -1 makes u = 1 hold, n = -2 makes
/// u = 2. In either order of the request's demand, the trial reads the n
/// the snapshot shows, which is not deterministic, so the solve is not
/// deterministic either: a fresh core handed the session's results not
/// claimed deterministic is handed it, runs no solve body, and answers as
/// the session did.
#[test]
fn a_view_opener_whose_trial_reads_a_nondeterministic_result_its_snapshot_shows_is_not_deterministic()
 {
    let over_n = toy::cell_over([toy::sibling(&["u"]), toy::sibling(&["n"])]);
    let ticket = Declaration::new(Ticket::ID).bind("x", toy::input("x"));
    let inputs = || opener_over(over_n.clone(), vec![("n", ticket.clone())]);
    let (solve, n) = (toy::member("solve"), toy::member("n"));
    for asked in [[n.clone(), solve.clone()], [solve.clone(), n.clone()]] {
        let told = told_by_session_and_fresh(&inputs, &asked);
        let at = |answers: &[Answer<Erased>], path: &Path| Told::at(answers, &asked, path);
        assert_eq!(toy::value_of::<i64>(at(&told.session, &n)), -1, "{asked:?}");
        assert_eq!(
            toy::value_of::<Solution>(at(&told.session, &solve)),
            Solution(vec![Part::Int(1)]),
            "the trial at u = 1 read n = -1, as the snapshot shows: {asked:?}"
        );
        assert!(
            told.kept.contains(&(toy::Solve::ID, false)),
            "the solve's trial took n, which is not deterministic: {asked:?}, {:?}",
            told.kept
        );
        assert!(
            !told.kept.contains(&(toy::Solve::ID, true)),
            "{asked:?}, {:?}",
            told.kept
        );
        assert_eq!(
            toy::value_of::<i64>(at(&told.fresh, &n)),
            toy::value_of::<i64>(at(&told.session, &n)),
            "{asked:?}"
        );
        assert_eq!(
            toy::value_of::<Solution>(at(&told.fresh, &solve)),
            toy::value_of::<Solution>(at(&told.session, &solve)),
            "{asked:?}"
        );
        assert_eq!(
            told.fresh_solve_runs, 0,
            "the fresh core is handed the solve's result: {asked:?}"
        );
        assert_eq!(
            TICKETS.with(Counted::get),
            1,
            "n ran once, for the session; the fresh core found it: {asked:?}"
        );
    }
}

/// The control of the two above: a view-opener whose trials took only
/// results claimed deterministic keeps its body's claim. The toy solve
/// over u tries 1, 2 and 3 under c = u - 1, a toy cell, so u = 1 holds. A
/// trial's supposed value, which no body produced, does not make the
/// opener not deterministic: the solve is not selected, and a fresh core
/// seeded with the session's results not claimed deterministic runs it.
#[test]
fn a_view_opener_whose_trials_took_only_deterministic_results_keeps_its_claim() {
    let less_one = toy::cell_over([toy::sibling(&["u"]), toy::constant(-1)]);
    let inputs = || opener_over(less_one.clone(), Vec::new());
    let solve = toy::member("solve");
    let asked = std::slice::from_ref(&solve);
    let told = told_by_session_and_fresh(&inputs, asked);
    let solution =
        |answers: &[Answer<Erased>]| toy::value_of::<Solution>(Told::at(answers, asked, &solve));
    assert_eq!(solution(&told.session), Solution(vec![Part::Int(1)]));
    assert!(
        told.kept.contains(&(toy::Solve::ID, true)),
        "every result the solve's trials took is deterministic: {:?}",
        told.kept
    );
    assert!(
        !told.kept.contains(&(toy::Solve::ID, false)),
        "{:?}",
        told.kept
    );
    assert_eq!(solution(&told.fresh), solution(&told.session));
    assert_eq!(
        told.fresh_solve_runs, 1,
        "the fresh core is handed no result for the solve, and runs it"
    );
}

/// A ticket opaque to the core: its kind gives it no content.
#[derive(Debug)]
struct Stub(i64);

/// Reads the i64 at "x" and answers a stub holding the number of its run
/// on this thread. It claims its result deterministic, falsely, and gives
/// no content, so its result is not hashed by value.
struct OpaqueTicket;

impl Kind for OpaqueTicket {
    type Out = Stub;
    const ID: KindId = KindId("test.opaque_ticket");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Stub> {
        Produced::Deterministic(match toy::read_int(cx, "x").await {
            Ok(Some(_)) => Outcome::of(Stub(next_run(&OPAQUE_TICKETS))),
            Ok(None) => Outcome::Absent,
            Err(failure) => Outcome::Failure(failure),
        })
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The reading of "compares the bits" (contract 5.6), as Leo ruled it
/// (2026-12-09, esc-10571-3): the re-run compares the content the kind
/// gives, and for a result not hashed by value its requests alone, since
/// the core holds no bits of it it can see; the core counts such re-runs.
/// Here the re-run of a run that claimed its stub deterministic makes the
/// same request and returns another stub: nothing is reported, and the
/// re-run is counted.
#[test]
fn a_rerun_of_a_result_not_hashed_by_value_compares_its_requests_alone() {
    OPAQUE_TICKETS.with(|runs| runs.set(0));
    let mut core = toy::with_scope()
        .kind::<OpaqueTicket>()
        .expect("a kind of the test's own")
        .rerun_claims(NonZeroU64::MIN)
        .build();
    let mut inputs = vec![toy::named("x", 0_i64)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([(
            "o",
            Declaration::new(OpaqueTicket::ID).bind("x", toy::input("x")),
        )]),
    ));
    let snapshot = core.snapshot(inputs);
    let o = toy::member("o");
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&o]);
    let told = toy::the_answer(&events, &request, &o).downcast::<Stub>();
    core.end(request);

    assert!(
        matches!(&told, Answer::Final(Outcome::Value(stub)) if stub.0 == 1),
        "{told:?}"
    );
    assert_eq!(
        OPAQUE_TICKETS.with(Counted::get),
        2,
        "the re-run ran and made another stub"
    );
    assert!(core.counters().determinism_reruns() >= 1);
    assert_eq!(claims_of_kind_failed(&events, OpaqueTicket::ID), []);
    assert_eq!(
        core.counters().reruns_not_compared_by_bits(),
        1,
        "o's re-run, of a stub with no content; the root scope's result is hashed by value"
    );
}

/// Reads the i64 at "x" and answers it, claiming it deterministic where
/// `CLAIMS` holds and not otherwise.
struct Echo<const CLAIMS: bool>;

impl<const CLAIMS: bool> Kind for Echo<CLAIMS> {
    type Out = i64;
    const ID: KindId = match CLAIMS {
        true => KindId("test.echo.claims"),
        false => KindId("test.echo.unclaimed"),
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let outcome = match toy::read_int(cx, "x").await {
            Ok(Some(x)) => Outcome::of(x),
            Ok(None) => Outcome::Absent,
            Err(failure) => Outcome::Failure(failure),
        };
        match CLAIMS {
            true => Produced::Deterministic(outcome),
            false => Produced::NotDeterministic(outcome),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The sample of claims is drawn among the runs that ended claiming their
/// result deterministic (contract 7.6, "how many of the bodies that claimed
/// determinism"): the first, then one in every n. Six roots, each over an
/// input of its own, are asked one request each, alternating a run that
/// claims nothing with one that claims determinism, so a draw among every
/// body started would sample only the runs that claim nothing.
#[test]
fn one_in_every_n_of_the_runs_that_claimed_determinism_is_rerun() {
    let mut core = Builder::new()
        .kind::<Echo<true>>()
        .and_then(|builder| builder.kind::<Echo<false>>())
        .expect("distinct kinds")
        .rerun_claims(NonZeroU64::new(2).expect("two is not zero"))
        .build();
    let roots: Vec<String> = (0..6).map(|at| format!("r{at}")).collect();
    let mut inputs = Vec::new();
    for (at, root) in (0_i64..).zip(&roots) {
        let kind = match at % 2 {
            0 => Echo::<false>::ID,
            _ => Echo::<true>::ID,
        };
        let x = format!("x{at}");
        let echo = Declaration::new(kind).bind("x", toy::input(&x));
        inputs.push(toy::root(root, echo));
        inputs.push(toy::named(&x, at));
    }
    let snapshot = core.snapshot(inputs);
    for root in &roots {
        let at = toy::at(root);
        let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&at]);
        assert_eq!(claims_failed(&events), [], "every claim is true");
        core.end(request);
    }
    let counters = core.counters();
    assert_eq!(
        (
            counters.body_runs(Echo::<false>::ID),
            counters.body_runs(Echo::<true>::ID)
        ),
        (3, 3),
        "each request ran one body"
    );
    assert_eq!(
        counters.determinism_reruns(),
        2,
        "the first and the third of the three runs that claimed determinism"
    );
}
