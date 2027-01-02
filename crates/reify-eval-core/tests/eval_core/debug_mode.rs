//! The debug mode (contract 4.4, PRD 5.5 check 3): every final answer the
//! core tells is re-derived from the snapshot's index by following the
//! stored chain, and a disagreement is told as an event; and, where it is
//! set to, a sample of the bodies that claimed determinism is run again on
//! the answers their first run was given, and a false claim is told as an
//! event (contract 5.6). It costs nothing the counters G1 asserts on can
//! see.

use std::cell::Cell as Counted;
use std::num::NonZeroU64;

use reify_eval_core::{
    Answer, Binding, Budget, Builder, ClaimFailure, Core, Cx, Declaration, Event, Failure, Hash128,
    Input, InputKey, Kind, KindId, Limit, Outcome, OutsideEngine, Path, Produced, Rederived, Ref,
    Request, Snapshot, Space, Step, StepKey, Substitution, Wanted,
};

use crate::toy::{self, Contented, Part, Solution, Watch};
use crate::versioned::{self, EngineCell};

/// Members of root scope "root" of every structural kind: cells, one
/// reading another; a scope; a guard that is absent and one that is
/// present; a collection; a picker; and a divided cell.
fn every_structure() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("one", 1_i64),
        toy::named("two", 2_i64),
        toy::named("three", 3_i64),
        toy::named("six", 6_i64),
        toy::named("no", false),
        toy::named("yes", true),
        toy::named("element", toy::cell(&["one"])),
        toy::named("sc.members", toy::members([("m", toy::cell(&["one"]))])),
        toy::named("g.members", toy::members([("x", toy::cell(&["two"]))])),
    ];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("c1", toy::cell(&["one"])),
            (
                "c2",
                toy::cell_over([toy::sibling(&["c1"]), toy::input("two")]),
            ),
            ("sc", toy::scope("sc.members")),
            ("g_absent", toy::guard(toy::input("no"), "g.members")),
            ("g_present", toy::guard(toy::input("yes"), "g.members")),
            ("n", toy::cell(&["three"])),
            (
                "coll",
                toy::collection(toy::sibling(&["n"]), toy::input("element")),
            ),
            (
                "pick",
                toy::picker(toy::sibling(&["c1"]), toy::sibling(&["coll"])),
            ),
            ("div", toy::divided(toy::cell(&["six"]), toy::input("two"))),
        ]),
    ));
    inputs
}

/// The paths demanded of `every_structure`: each stored answer, and the
/// absent member of the absent guard, settled from its declaration.
fn demanded() -> Vec<Path> {
    let element = |i: u64| toy::member("coll").child(Step::index(i));
    vec![
        toy::member("c1"),
        toy::member("c2"),
        toy::below("root", &["sc", "m"]),
        toy::member("g_absent"),
        toy::below("root", &["g_absent", "x"]),
        toy::below("root", &["g_present", "x"]),
        toy::member("coll"),
        element(0),
        element(2),
        toy::member("pick"),
        toy::member("div"),
    ]
}

/// What a run of `sequence` shows: how many final answers were told, the
/// disagreements and false claims told, and the counters.
#[derive(Debug, PartialEq)]
struct Seen {
    finals: u64,
    disagreed: Vec<String>,
    claims_failed: Vec<String>,
    body_runs: Vec<(KindId, u64)>,
    sections: u64,
    store_lookups: u64,
    paths_resolved: u64,
    index_entries_touched: u64,
    answers_rederived: u64,
    determinism_reruns: u64,
    reruns_not_compared_by_bits: u64,
}

impl Seen {
    fn of(core: &Core, events: &[Event], requests: &[&Request]) -> Self {
        let finals = requests
            .iter()
            .flat_map(|request| toy::answers(events, request.id()))
            .filter(|(_, answer)| matches!(answer, Answer::Final(_)))
            .count();
        let printed = |wanted: fn(&Event) -> bool| {
            events
                .iter()
                .filter(|event| wanted(event))
                .map(|event| format!("{event:?}"))
                .collect()
        };
        let counters = core.counters();
        Self {
            finals: u64::try_from(finals).expect("few answers"),
            disagreed: printed(|event| matches!(event, Event::Disagreed { .. })),
            claims_failed: printed(|event| matches!(event, Event::ClaimFailed { .. })),
            body_runs: toy::TOY_KINDS
                .iter()
                .map(|(kind, _)| (*kind, counters.body_runs(*kind)))
                .collect(),
            sections: counters.sections(),
            store_lookups: counters.store_lookups(),
            paths_resolved: counters.paths_resolved(),
            index_entries_touched: counters.index_entries_touched(),
            answers_rederived: counters.answers_rederived(),
            determinism_reruns: counters.determinism_reruns(),
            reruns_not_compared_by_bits: counters.reruns_not_compared_by_bits(),
        }
    }
}

/// S1 of `every_structure` with every demanded path, left live; then S2,
/// with "two" edited, evaluated with the same demand while S1's request is
/// live, so that S2 inherits.
fn sequence(builder: Builder) -> Seen {
    let mut core = builder.build();
    let paths = demanded();
    let paths: Vec<&Path> = paths.iter().collect();
    let s1: Snapshot = core.snapshot(every_structure());
    let (first, mut events) = toy::evaluate_to_idle(&mut core, &s1, &paths);
    let s2 = s1.edit([(InputKey::named("two"), Some(toy::input_of(4_i64)))]);
    let (second, more) = toy::evaluate_to_idle(&mut core, &s2, &paths);
    events.extend(more);
    let seen = Seen::of(&core, &events, &[&first, &second]);
    core.end(first);
    core.end(second);
    seen
}

#[test]
fn the_debug_mode_rederives_every_stored_answer_it_gives_and_agrees() {
    let debugged = sequence(toy::with_every_kind().debug_mode());
    assert_eq!(debugged.disagreed, Vec::<String>::new(), "no disagreement");
    let told = u64::try_from(2 * demanded().len()).expect("few paths");
    assert_eq!(debugged.finals, told, "every demanded path is told, twice");
    assert_eq!(
        debugged.answers_rederived, told,
        "each answer told is stored or settled from its declaration, and re-derived"
    );

    let plain = sequence(toy::with_every_kind());
    assert_eq!(plain.answers_rederived, 0, "off, nothing is re-derived");
    assert_eq!(
        Seen {
            answers_rederived: 0,
            ..debugged
        },
        plain,
        "the debug mode moves no other counter"
    );
}

/// A ring ringa, ringb; a member deeper than the depth setting allows; and
/// a solve, whose run opens a view.
fn facts_about_paths() -> (Vec<(InputKey, Input)>, Vec<Path>) {
    let over_ring = |other: &str| toy::cell_over([toy::sibling(&[other]), toy::input("one")]);
    let problem = toy::problem((1..=5).map(|value| vec![toy::Part::Int(value)]), 1);
    let mut inputs = vec![
        toy::named("one", 1_i64),
        toy::named("u0", 0_i64),
        toy::named("shift", -3_i64),
        toy::named("problem", problem),
        toy::named("deep.members", toy::members([("m", toy::cell(&["one"]))])),
        toy::limit(Limit::Depth, 1),
    ];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("ringa", over_ring("ringb")),
            ("ringb", over_ring("ringa")),
            ("deep", toy::scope("deep.members")),
            (
                "solve",
                toy::solve(
                    toy::input("problem"),
                    [toy::sibling(&["u"])],
                    [toy::sibling(&["k"])],
                ),
            ),
            ("u", toy::cell(&["u0"])),
            (
                "k",
                toy::cell_over([toy::sibling(&["u"]), toy::input("shift")]),
            ),
        ]),
    ));
    let paths = vec![
        toy::member("ringa"),
        toy::below("root", &["deep", "m"]),
        toy::member("solve"),
    ];
    (inputs, paths)
}

#[test]
fn the_debug_mode_gives_no_verdict_on_answers_that_are_facts_about_paths() {
    let mut core = toy::with_every_kind().debug_mode().build();
    let (inputs, paths) = facts_about_paths();
    let snapshot = core.snapshot(inputs);
    let paths: Vec<&Path> = paths.iter().collect();
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &paths);
    let seen = Seen::of(&core, &events, &[&request]);
    assert_eq!(seen.disagreed, Vec::<String>::new());
    assert_eq!(seen.finals, 3, "a cycle, a failure too deep and a solution");
    assert_eq!(seen.answers_rederived, 0, "none is re-derived");
    core.end(request);
}

/// R's member call, whose run declares a cell child at a call site and
/// awaits it: the child is answered, and told, while the call's run still
/// goes on, so its declaration is re-derived from that run's, not from an
/// answer of its parent's.
#[test]
fn the_debug_mode_rederives_a_child_a_running_body_declared() {
    let mut core = toy::with_every_kind().debug_mode().build();
    let calls = toy::Calls(vec![toy::site(&[1], false, 0, toy::cell(&["a"]))]);
    let mut inputs = vec![toy::named("a", 1_i64), toy::named("calls", calls)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("call", toy::call([toy::input("a")], toy::input("calls")))]),
    ));
    let snapshot = core.snapshot(inputs);
    let call = toy::below("R", &["call"]);
    let paths = [call.child(toy::call_step(&[1], None)), call];
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&paths[0], &paths[1]]);
    let seen = Seen::of(&core, &events, &[&request]);
    assert_eq!(seen.disagreed, Vec::<String>::new());
    assert_eq!((seen.finals, seen.answers_rederived), (2, 2));
    core.end(request);
}

/// The step `ChildAndX` declares its child at.
fn child_step() -> Step {
    Step::new(Space::Named("test.debug_mode"), StepKey::Name("c".into()))
}

/// Declares, at `child_step`, a cell over the constant 2, and reads the
/// i64 at "x": both in one read where the bool at "together" is true, the
/// child first otherwise. Answers their sum, or the first failure or
/// absence.
struct ChildAndX;

impl Kind for ChildAndX {
    type Out = i64;
    const ID: KindId = KindId("test.child_and_x");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let child = toy::cell_over([toy::constant(2)]);
        let x = Ref::binding("x");
        let reads = match cx.read::<bool>(&Ref::binding("together")).await {
            Outcome::Value(together) if *together => {
                let both = [Wanted::child(child_step(), child), Wanted::Ref(x)];
                cx.read_all::<i64>(&both).await
            }
            Outcome::Value(_) => vec![
                cx.child::<i64>(child_step(), child).await,
                cx.read::<i64>(&x).await,
            ],
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
        };
        let mut sum = 0;
        for read in reads {
            match read {
                Outcome::Value(value) => sum += *value,
                other => return Produced::Deterministic(other),
            }
        }
        Produced::Deterministic(Outcome::of(sum))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// What a debug-mode core told, with R/P a `ChildAndX` whose "x" is its
/// sibling X, declared `x`, beside `others`, and whose "together" is
/// `together`: P's answer to a request for it, then its child's to a
/// request for that, and what the two requests saw.
fn told_after_its_declarer(
    together: bool,
    x: Declaration,
    others: Vec<(InputKey, Input)>,
) -> (Answer<i64>, Answer<i64>, Seen) {
    let mut core = toy::with_every_kind()
        .kind::<ChildAndX>()
        .expect("a kind of the test's own")
        .debug_mode()
        .build();
    let p = Declaration::new(ChildAndX::ID)
        .bind("x", toy::sibling(&["X"]))
        .bind("together", Binding::Constant(toy::input_of(together)));
    let mut inputs = others;
    inputs.extend(toy::root_scope("R", toy::members([("P", p), ("X", x)])));
    let snapshot = core.snapshot(inputs);
    let p = toy::below("R", &["P"]);
    let c = p.child(child_step());
    let (first, mut events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&p]);
    let (second, more) = toy::evaluate_to_idle(&mut core, &snapshot, &[&c]);
    events.extend(more);
    let told = (
        toy::answer_at(&events, &first, &p).downcast::<i64>(),
        toy::answer_at(&events, &second, &c).downcast::<i64>(),
        Seen::of(&core, &events, &[&first, &second]),
    );
    core.end(first);
    core.end(second);
    told
}

/// P's "cycle" is a fact about paths and gets no verdict, so only the
/// child is re-derived.
#[test]
fn the_debug_mode_rederives_a_body_declared_child_told_after_its_declarer_ends_on_a_ring() {
    for together in [false, true] {
        let ring = toy::cell_over([toy::sibling(&["P"])]);
        let (p, c, seen) = told_after_its_declarer(together, ring, Vec::new());
        assert_eq!(
            (p, c),
            (
                Answer::Final(Outcome::Failure(Failure::Cycle)),
                Answer::Final(Outcome::of(2_i64)),
            ),
            "together: {together}"
        );
        assert_eq!(seen.disagreed, Vec::<String>::new(), "together: {together}");
        assert_eq!(seen.answers_rederived, 1, "together: {together}");
    }
}

/// P's failure is its body's, stored, so it is re-derived too.
#[test]
fn the_debug_mode_rederives_a_body_declared_child_told_after_its_declarer_fails() {
    let dividing = toy::divided(toy::cell(&["one"]), toy::input("zero"));
    let inputs = vec![toy::named("one", 1_i64), toy::named("zero", 0_i64)];
    let (p, c, seen) = told_after_its_declarer(false, dividing, inputs);
    let division_by_zero = Failure::OfKind {
        kind: toy::Cell::ID,
        code: toy::DIVISION_BY_ZERO,
    };
    assert_eq!(
        (p, c),
        (
            Answer::Final(Outcome::Failure(division_by_zero)),
            Answer::Final(Outcome::of(2_i64)),
        )
    );
    assert_eq!(seen.disagreed, Vec::<String>::new());
    assert_eq!(seen.answers_rederived, 2);
}

/// R's member call, whose run declares five cell children, at sites 1 to
/// 5, under a children setting of 4: it answers `TooManyChildren`, which
/// re-deriving the stored value gives only with the children the stored
/// requests declared, counted against the setting.
#[test]
fn the_debug_mode_rederives_a_call_with_more_children_than_the_setting_as_agreeing() {
    let mut core = toy::with_every_kind().debug_mode().build();
    let site = |at| toy::site(&[at], false, 0, toy::cell(&["a"]));
    let calls = toy::Calls((1..=5).map(site).collect());
    let mut inputs = vec![
        toy::named("a", 1_i64),
        toy::named("calls", calls),
        toy::limit(Limit::ChildrenPerNode, 4),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("call", toy::call([toy::input("a")], toy::input("calls")))]),
    ));
    let snapshot = core.snapshot(inputs);
    let call = toy::below("R", &["call"]);
    let first_child = call.child(toy::call_step(&[1], None));
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&first_child, &call]);
    assert_eq!(
        toy::failed(toy::answer_at(&events, &request, &call)),
        Failure::TooManyChildren { limit: 4 }
    );
    let seen = Seen::of(&core, &events, &[&request]);
    assert_eq!(seen.disagreed, Vec::<String>::new());
    assert_eq!(
        (seen.finals, seen.answers_rederived),
        (2, 2),
        "the call's failure is re-derived as well as its child"
    );
    core.end(request);
}

/// The debug mode set to re-run every body that claims determinism.
fn rerunning_every_claim(builder: Builder) -> Builder {
    builder.rerun_claims(NonZeroU64::MIN)
}

/// Each false claim of determinism told among `events`: where, of which
/// kind, and how the re-run found it false.
fn claims_failed(events: &[Event]) -> Vec<(Path, KindId, ClaimFailure)> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::ClaimFailed {
                path,
                kind,
                failure,
                ..
            } => Some((path.clone(), *kind, failure.clone())),
            _ => None,
        })
        .collect()
}

thread_local! {
    /// How many runs of `Growing` have read their input on this thread.
    static GROWING: Counted<i64> = const { Counted::new(0) };
    /// How many runs of `Wavering` have started on this thread.
    static WAVERING: Counted<i64> = const { Counted::new(0) };
    /// How many runs of `WaveringTrials` have started on this thread.
    static WAVERING_TRIALS: Counted<i64> = const { Counted::new(0) };
    /// How many runs of `DeclaresOtherwise` have started on this thread.
    static DECLARING: Counted<i64> = const { Counted::new(0) };
}

/// The next number of `runs`, counted from 1.
fn next_run(runs: &'static std::thread::LocalKey<Counted<i64>>) -> i64 {
    runs.with(|runs| {
        runs.set(runs.get() + 1);
        runs.get()
    })
}

/// Reads the i64 at "x", which only this kind reads, so that its result is
/// filed at a key of its own; then answers the number of its run on this
/// thread. It claims determinism falsely, breaking O1 and O8 on purpose.
struct Growing;

impl Kind for Growing {
    type Out = i64;
    const ID: KindId = KindId("test.growing");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        if let Err(failure) = toy::read_int(cx, "x").await {
            return Produced::Deterministic(Outcome::Failure(failure));
        }
        Produced::Deterministic(Outcome::of(next_run(&GROWING)))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Root scope "root": d, a `Growing` over the input "d0", and f, a cell
/// over d.
fn growing_read_by_a_cell() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("d0", 0_i64)];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            (
                "d",
                Declaration::new(Growing::ID).bind("x", toy::input("d0")),
            ),
            ("f", toy::cell_over([toy::sibling(&["d"])])),
        ]),
    ));
    inputs
}

/// How many runs a core's debug mode ran again, and how many of those
/// compared their requests alone.
#[derive(Debug, PartialEq)]
struct Reran {
    all: u64,
    requests_alone: u64,
}

/// What `builder`, with `Growing` added, tells a request for f on
/// `growing_read_by_a_cell`, with what it re-ran.
fn f_over_growing(builder: Builder) -> (Answer<i64>, Vec<Event>, Reran) {
    let mut core = builder
        .kind::<Growing>()
        .expect("a kind of the test's own")
        .build();
    let snapshot = core.snapshot(growing_read_by_a_cell());
    let f = toy::member("f");
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&f]);
    let answer = toy::the_answer(&events, &request, &f).downcast::<i64>();
    core.end(request);
    let counters = core.counters();
    let reran = Reran {
        all: counters.determinism_reruns(),
        requests_alone: counters.reruns_not_compared_by_bits(),
    };
    (answer, events, reran)
}

#[test]
fn debug_mode_catches_a_false_determinism_claim() {
    GROWING.with(|runs| runs.set(0));
    let (f, events, reran) = f_over_growing(rerunning_every_claim(toy::with_scope()));
    assert_eq!(
        claims_failed(&events),
        [(toy::member("d"), Growing::ID, ClaimFailure::OtherContent)],
        "d's re-run answers 2; f's re-run is given d's first answer, 1, and agrees"
    );
    assert_eq!(
        f,
        Answer::Final(Outcome::of(1_i64)),
        "the first run's answers"
    );
    assert!(reran.all >= 2, "d and f are re-run: {reran:?}");
    assert_eq!(
        reran.requests_alone, 0,
        "every result here is hashed by value, so every re-run compared its content"
    );

    let (f, events, reran) = f_over_growing(toy::with_scope());
    assert_eq!(claims_failed(&events), [], "off, nothing is re-run");
    assert_eq!(
        reran,
        Reran {
            all: 0,
            requests_alone: 0
        }
    );
    assert_eq!(f, Answer::Final(Outcome::of(3_i64)), "d's third run");
}

/// Reads the i64 at "a", then the i64 at "b" on its odd runs on this thread
/// and at "c" on its even ones, and answers their sum. It claims
/// determinism falsely: what it asks depends on how often it ran.
struct Wavering;

impl Kind for Wavering {
    type Out = i64;
    const ID: KindId = KindId("test.wavering");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let run = next_run(&WAVERING);
        let second = if run % 2 == 1 { "b" } else { "c" };
        let mut sum = 0;
        for name in ["a", second] {
            match toy::read_int(cx, name).await {
                Ok(Some(value)) => sum += value,
                Ok(None) => return Produced::Deterministic(Outcome::Absent),
                Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
            }
        }
        Produced::Deterministic(Outcome::of(sum))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_rerun_that_asks_otherwise_than_its_first_run_is_reported() {
    WAVERING.with(|runs| runs.set(0));
    let mut core = rerunning_every_claim(toy::with_scope())
        .kind::<Wavering>()
        .expect("a kind of the test's own")
        .build();
    let mut inputs = vec![
        toy::named("a", 1_i64),
        toy::named("b", 10_i64),
        toy::named("c", 100_i64),
    ];
    let wavering = Declaration::new(Wavering::ID)
        .bind("a", toy::input("a"))
        .bind("b", toy::input("b"))
        .bind("c", toy::input("c"));
    inputs.extend(toy::root_scope("root", toy::members([("w", wavering)])));
    let snapshot = core.snapshot(inputs);
    let w = toy::member("w");
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&w]);
    assert_eq!(
        toy::the_answer(&events, &request, &w).downcast::<i64>(),
        Answer::Final(Outcome::of(11_i64)),
        "the first run's answer"
    );
    assert_eq!(
        claims_failed(&events),
        [(w, Wavering::ID, ClaimFailure::OtherRequest { at: 1 })],
        "the re-run asks for c where its first run asked for b, at its second request"
    );
    core.end(request);
}

#[test]
fn honest_reruns_report_nothing_and_move_no_counter_g1_reads() {
    let rerun = sequence(rerunning_every_claim(toy::with_every_kind()));
    assert_eq!(rerun.claims_failed, Vec::<String>::new(), "no false claim");
    assert_eq!(rerun.disagreed, Vec::<String>::new(), "no disagreement");
    assert!(rerun.determinism_reruns > 0, "bodies are re-run");

    let debugged = sequence(toy::with_every_kind().debug_mode());
    assert_eq!(debugged.determinism_reruns, 0, "unset, nothing is re-run");
    assert_eq!(
        Seen {
            determinism_reruns: 0,
            reruns_not_compared_by_bits: 0,
            ..rerun
        },
        debugged,
        "a re-run moves no counter but the debug mode's own"
    );
}

/// The i64 a core told at `at` on a fresh request on `snapshot`, run until
/// no section is, and every event told.
fn told_running_sections(core: &mut Core, snapshot: &Snapshot, at: &Path) -> (i64, Vec<Event>) {
    let request = core.evaluate(snapshot, toy::demand([at]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    let value = toy::value_of(toy::the_answer(&events, &request, at));
    core.end(request);
    (value, events)
}

/// What a core shows for root/m, a measure of root/s, a shape of side 2:
/// the volume told, the false claims told, the sides the kernel saw, the
/// sections counted, and the boxes live once drained.
struct Measured {
    volume: i64,
    failed: Vec<(Path, KindId, ClaimFailure)>,
    sides: Vec<i64>,
    sections: u64,
    live: usize,
}

impl Measured {
    /// What a core from `builder`, on an ungated toy kernel, shows.
    fn by(builder: Builder) -> Self {
        let watch = Watch::default();
        let mut core = toy::ungated(builder, &watch);
        let mut inputs = vec![toy::named("side", 2_i64)];
        inputs.extend(toy::root_scope(
            "root",
            toy::members([
                ("s", toy::shape("side")),
                ("m", toy::measure(toy::sibling(&["s"]))),
            ]),
        ));
        let snapshot = core.snapshot(inputs);
        let (volume, events) = told_running_sections(&mut core, &snapshot, &toy::member("m"));
        core.drain();
        Self {
            volume,
            failed: claims_failed(&events),
            sides: watch.sides_in_order(),
            sections: core.counters().sections(),
            live: watch.live_boxes(),
        }
    }
}

#[test]
fn a_rerun_of_shapes_and_measures_runs_their_sections_again_and_reports_nothing() {
    let rerun = Measured::by(rerunning_every_claim(toy::with_every_kind()));
    assert_eq!(rerun.volume, 8);
    assert_eq!(rerun.failed, [], "the shape and the measure claim truly");
    assert_eq!(
        rerun.sides,
        [2, 2],
        "the shape's re-run makes its box again; the measure's measures the first box"
    );
    let plain = Measured::by(toy::with_every_kind().debug_mode());
    assert_eq!(plain.sides, [2]);
    assert_eq!(
        rerun.sections, plain.sections,
        "a re-run's section is not counted"
    );
    assert_eq!(
        (rerun.live, plain.live),
        (1, 1),
        "the store holds the first box; the re-run's is released"
    );
}

/// How many sections it has run: what each section on it returns.
struct Ticker(i64);

/// Reads the i64 at "x", then answers what a section on the `Ticker`
/// returns, how many sections it has run. It claims determinism falsely.
struct Ticking;

impl Kind for Ticking {
    type Out = i64;
    const ID: KindId = KindId("test.ticking");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        if let Err(failure) = toy::read_int(cx, "x").await {
            return Produced::Deterministic(Outcome::Failure(failure));
        }
        let ticks = cx
            .exclusive(|ticker: &mut Ticker, _| {
                ticker.0 += 1;
                ticker.0
            })
            .await;
        Produced::Deterministic(Outcome::of(ticks))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_rerun_whose_section_returns_otherwise_is_reported() {
    let mut core = rerunning_every_claim(toy::with_scope())
        .kind::<Ticking>()
        .expect("a kind of the test's own")
        .build();
    core.add_resource(|| (Ticker(0), OutsideEngine::none()));
    let mut inputs = vec![toy::named("x", 0_i64)];
    let ticking = Declaration::new(Ticking::ID).bind("x", toy::input("x"));
    inputs.extend(toy::root_scope("root", toy::members([("t", ticking)])));
    let snapshot = core.snapshot(inputs);
    let t = toy::member("t");
    let (ticks, events) = told_running_sections(&mut core, &snapshot, &t);
    assert_eq!(ticks, 1, "the first run's answer");
    assert_eq!(
        claims_failed(&events),
        [(t, Ticking::ID, ClaimFailure::OtherContent)],
        "the re-run's section returns 2"
    );
    core.drain();
}

/// Root scope "root" with e, an engine cell over the input "x" = 3, which
/// runs a section on its `Versioned`, beside the input "unrelated", which
/// nothing reads: a snapshot is named by its inputs.
fn an_engine_cell_beside(unrelated: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("x", 3_i64), toy::named("unrelated", unrelated)];
    let e = versioned::engine_cell_over([toy::input("x")]);
    inputs.extend(toy::root_scope("root", toy::members([("e", e)])));
    inputs
}

/// `builder` with the engine cell, built, its `Versioned` at version "1".
fn with_an_engine_cell(builder: Builder) -> Core {
    let builder = builder.kind::<EngineCell>();
    let mut core = builder.expect("the engine cell's id is its own").build();
    versioned::add_versioned(&mut core, "1");
    core
}

/// The chain of an engine cell holds a section step (contract 5.1):
/// re-deriving its answer follows that step with the engine this core's
/// resource states, whether the answer was run or found.
#[test]
fn the_debug_mode_rederives_an_answer_whose_chain_holds_a_section_step_and_agrees() {
    let mut core = with_an_engine_cell(toy::with_scope().debug_mode());
    let e = toy::member("e");
    let (mut finals, mut disagreed) = (0, Vec::new());
    for unrelated in [0, 1] {
        let snapshot = core.snapshot(an_engine_cell_beside(unrelated));
        let (request, told) = toy::evaluate_to_rest(&mut core, &snapshot, &[&e]);
        let answers = toy::answers(&told, request.id());
        finals += answers
            .iter()
            .filter(|(_, answer)| matches!(answer, Answer::Final(_)))
            .count();
        let disagreements = told
            .iter()
            .filter(|event| matches!(event, Event::Disagreed { .. }));
        disagreed.extend(disagreements.map(|event| format!("{event:?}")));
        core.end(request);
    }
    assert_eq!(disagreed, Vec::<String>::new(), "no disagreement");
    assert_eq!(finals, 2, "e is told on each snapshot");
    assert_eq!(
        core.counters().body_runs(EngineCell::ID),
        1,
        "the second snapshot finds e in the store"
    );
    assert_eq!(
        core.counters().answers_rederived(),
        2,
        "each answer told is re-derived, through its section step"
    );
}

/// Task 12077 item 7: the debug mode's re-run of a body that ran a section
/// still agrees with its first run.
#[test]
fn the_debug_mode_reruns_a_body_that_ran_a_section_and_agrees() {
    let mut core = with_an_engine_cell(rerunning_every_claim(toy::with_scope()));
    let snapshot = core.snapshot(an_engine_cell_beside(0));
    let e = toy::member("e");
    let (value, events) = told_running_sections(&mut core, &snapshot, &e);
    assert_eq!(value, 3, "version 1 gives the value");
    assert!(claims_failed(&events).is_empty(), "{events:?}");
    assert!(
        core.counters().determinism_reruns() >= 1,
        "the engine cell's run is re-run"
    );
    core.drain();
}

/// Root scope "root": u over the input "u0", k = u + "shift", and `opener`.
fn over_u_and_k(opener: (&str, Declaration)) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("u0", 0_i64),
        toy::named("shift", -3_i64),
        toy::named("problem", toy::ints(1..=5, 1)),
    ];
    inputs.extend(toy::root_scope(
        "root",
        toy::members([
            ("u", toy::cell(&["u0"])),
            (
                "k",
                toy::cell_over([toy::sibling(&["u"]), toy::input("shift")]),
            ),
            opener,
        ]),
    ));
    inputs
}

#[test]
fn a_rerun_of_a_toy_solve_replays_its_view_reads_and_reports_nothing() {
    let mut core = rerunning_every_claim(toy::with_every_kind()).build();
    let solve = toy::solve(
        toy::input("problem"),
        [toy::sibling(&["u"])],
        [toy::sibling(&["k"])],
    );
    let snapshot = core.snapshot(over_u_and_k(("solve", solve)));
    let at = toy::member("solve");
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&at]);
    assert_eq!(
        toy::value_of::<Solution>(toy::the_answer(&events, &request, &at)),
        Solution(vec![Part::Int(3)]),
        "the first candidate under which k = u - 3 is not negative"
    );
    assert_eq!(claims_failed(&events), [], "the solve claims truly");
    assert_eq!(toy::disagreements(&events).len(), 0);
    core.end(request);
}

/// Reads k through a view supposing u to be 1, then through one supposing
/// u to be 2 on its odd runs on this thread and 3 on its even ones, and
/// answers the sum of what it read. It claims determinism falsely: its
/// second trial depends on how often it ran.
struct WaveringTrials;

impl Kind for WaveringTrials {
    type Out = i64;
    const ID: KindId = KindId("test.wavering_trials");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let run = next_run(&WAVERING_TRIALS);
        let second = if run % 2 == 1 { 2 } else { 3 };
        let mut sum = 0;
        for supposed in [1, second] {
            let view = cx.suppose(Substitution::of([(
                Ref::binding("u"),
                toy::supposed(supposed),
            )]));
            if let Outcome::Value(k) = view.read::<i64>(&Ref::binding("k")).await.outcome {
                sum += *k;
            }
        }
        Produced::Deterministic(Outcome::of(sum))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

#[test]
fn a_rerun_of_a_view_opener_whose_trial_asks_otherwise_is_reported() {
    WAVERING_TRIALS.with(|runs| runs.set(0));
    let mut core = rerunning_every_claim(toy::with_scope())
        .kind::<WaveringTrials>()
        .expect("a kind of the test's own")
        .build();
    let opener = Declaration::new(WaveringTrials::ID)
        .bind("u", toy::sibling(&["u"]))
        .bind("k", toy::sibling(&["k"]));
    let snapshot = core.snapshot(over_u_and_k(("w", opener)));
    let w = toy::member("w");
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&w]);
    assert_eq!(
        toy::the_answer(&events, &request, &w).downcast::<i64>(),
        Answer::Final(Outcome::of(-3_i64)),
        "the first run's trials: k is -2 under u = 1 and -1 under u = 2"
    );
    assert_eq!(
        claims_failed(&events),
        [(w, WaveringTrials::ID, ClaimFailure::OtherRequest { at: 1 })],
        "the re-run's second trial supposes u = 3 where its first run's supposed u = 2"
    );
    core.end(request);
}

/// Declares its child at the step "c" as a cell over the number of its run
/// on this thread, and answers what the child does. Where `CLAIMS` it
/// claims determinism, falsely: what it declares depends on how often it
/// ran. Each of the two is a kind of its own, with one body.
struct DeclaresOtherwise<const CLAIMS: bool>;

impl<const CLAIMS: bool> Kind for DeclaresOtherwise<CLAIMS> {
    type Out = i64;
    const ID: KindId = if CLAIMS {
        KindId("test.declares_otherwise")
    } else {
        KindId("test.declares_otherwise.unclaimed")
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let run = next_run(&DECLARING);
        let child = toy::cell_over([toy::constant(run)]);
        let answered = cx.child::<i64>(Step::named("c"), child).await;
        if CLAIMS {
            Produced::Deterministic(answered)
        } else {
            Produced::NotDeterministic(answered)
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// On one snapshot of a root of `DeclaresOtherwise<CLAIMS>`, the child asked
/// for alone, which drops the root's run once it has declared it (contract
/// 10), and then the root, whose body runs a second time, declares the
/// child otherwise and is given the answer the child already has. What the
/// debug mode then tells of the root's answer, and where.
fn told_of_a_child_declared_otherwise<const CLAIMS: bool>() -> Vec<(Path, Rederived)> {
    DECLARING.with(|runs| runs.set(0));
    let mut core = toy::with_cell()
        .kind::<DeclaresOtherwise<CLAIMS>>()
        .expect("a kind of the test's own")
        .debug_mode()
        .build();
    let declared = Declaration::new(DeclaresOtherwise::<CLAIMS>::ID);
    let snapshot = core.snapshot([toy::root("root", declared)]);
    let root = toy::at("root");
    let child = root.child(Step::named("c"));
    let (alone, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&child]);
    assert_eq!(toy::disagreements(&events).len(), 0, "{events:?}");
    let settled = toy::told_i64(&events, &alone, &[child]);
    assert_eq!(settled, [1], "the child the first run declared");

    let (whole, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&root]);
    let told = toy::told_i64(&events, &whole, &[root]);
    assert_eq!(
        told,
        [1],
        "the child keeps its answer, and the root gives it"
    );
    assert_eq!(DECLARING.with(Counted::get), 2, "the root's body ran twice");
    for request in [alone, whole] {
        core.end(request);
    }
    events
        .into_iter()
        .filter_map(|event| match event {
            Event::Disagreed {
                path, rederived, ..
            } => Some((path, rederived)),
            _ => None,
        })
        .collect()
}

/// Contract 4.4, 7.1: within a snapshot a child keeps the answer worked out
/// as it was first declared. An answer claimed deterministic whose run
/// declared the child otherwise rests on another child's answer than its
/// own, and the debug mode tells so; the answer told stands.
#[test]
fn a_child_settled_as_another_run_of_its_declarer_declared_it_is_told_as_a_disagreement() {
    let told = told_of_a_child_declared_otherwise::<true>();
    let [(path, Rederived::ChildDeclaredOtherwise { step })] = &told[..] else {
        panic!("one disagreement, over a child declared otherwise, not {told:?}");
    };
    assert_eq!((path, step), (&toy::at("root"), &Step::named("c")));
}

/// Contract 7.1: a run that claims no determinism may declare its child
/// otherwise than one before it, and the child keeps its answer, so the
/// debug mode has nothing to tell.
#[test]
fn a_child_declared_otherwise_by_a_run_that_claims_nothing_is_no_disagreement() {
    let told = told_of_a_child_declared_otherwise::<false>();
    assert!(told.is_empty(), "{told:?}");
}
