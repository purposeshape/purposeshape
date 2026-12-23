//! What the store charges, in bytes (contract 5.5, 7.6; Leo's ruling of
//! esc-10573-3): a value at its kind's size, once per allocation however
//! many entries share it; the state a kind keeps beside a result at the
//! bytes it states, with the result; a failure or an absent outcome at the
//! bytes the store holds for it; and nothing for the store's own lookup
//! steps and records. A host reads the total through `Core::store_size`.

use reify_eval_core::{
    BesideBody, Budget, Builder, Core, Cx, Declaration, Event, Failure, Input, InputKey, Kind,
    KindId, Outcome, Path, Produced, Ref,
};

use crate::toy::{self, Cell, Got, Members, Part, Scope, Solution, Solve, Solved};
use crate::trim_kinds::{self, Keeping, Passing, Weighed};
use crate::warm::{self, Warm};

/// Every kind `warm::with_warm` has, and the kinds whose results state
/// their bytes.
fn with_charged() -> Builder {
    warm::with_warm()
        .kind::<Weighed>()
        .and_then(|builder| builder.kind::<Passing>())
        .and_then(|builder| builder.kind::<Keeping>())
        .expect("distinct kinds")
}

/// Roots "w0", "w1", …, a `Weighed` over the input "n0", "n1", … set to
/// each of `weights` in turn; and the paths of the roots, in that order.
fn weighed_roots(weights: &[i64]) -> (Vec<(InputKey, Input)>, Vec<Path>) {
    let mut inputs = Vec::new();
    let mut paths = Vec::new();
    for (index, weight) in weights.iter().enumerate() {
        let (root, n) = (format!("w{index}"), format!("n{index}"));
        inputs.push(toy::named(&n, *weight));
        inputs.push(toy::root(&root, trim_kinds::weighed(toy::input(&n))));
        paths.push(toy::at(&root));
    }
    (inputs, paths)
}

/// What the stated sizes of the results `core`'s store holds sum to, each
/// result of a kind at the size `sizes` gives for it. A kind it does not
/// name fails the test.
fn stated(core: &Core, sizes: &[(KindId, u64)]) -> u64 {
    let mut total = 0;
    let _ = core.selected_store(|result| {
        let sized = sizes.iter().find(|(kind, _)| *kind == result.kind());
        let (_, size) = sized.unwrap_or_else(|| panic!("no size for {:?}", result.kind()));
        total += size;
        false
    });
    total
}

/// Whether a request has been ended among `events`.
fn any_ended(events: &[Event]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, Event::Ended { .. }))
}

#[test]
fn a_host_reads_the_store_s_size() {
    let mut core = with_charged().build();
    assert_eq!(core.store_size(), 0, "an empty store costs nothing");
    let weights = [30, 200, 4000];
    let (inputs, paths) = weighed_roots(&weights);
    let snapshot = core.snapshot(inputs);
    let demanded: Vec<&Path> = paths.iter().collect();
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &demanded);
    assert_eq!(toy::told_i64(&events, &request, &paths), weights);
    assert_eq!(
        core.store_size(),
        4230,
        "each result at the bytes its kind states"
    );

    core.end(request);
    drop((events, snapshot));
    core.trim();
    assert_eq!(
        core.store_size(),
        0,
        "nothing is charged once every result is trimmed"
    );
}

/// The bytes k states its value costs in `passed_along`.
const K_BYTES: i64 = 300;

/// The bytes z states its value costs in `passed_along`.
const Z_BYTES: i64 = 20;

/// Root scope "r": k, a `Weighed` over the input "n", which is
/// `K_BYTES`; b, a `Passing` of k; and z, a `Weighed` over the input "z",
/// which is `Z_BYTES`.
fn passed_along() -> Vec<(InputKey, Input)> {
    let mut inputs = toy::root_scope(
        "r",
        toy::members([
            ("k", trim_kinds::weighed(toy::input("n"))),
            ("b", trim_kinds::passing(toy::sibling(&["k"]))),
            ("z", trim_kinds::weighed(toy::input("z"))),
        ]),
    )
    .to_vec();
    inputs.push(toy::named("n", K_BYTES));
    inputs.push(toy::named("z", Z_BYTES));
    inputs
}

#[test]
fn a_value_two_store_entries_share_is_charged_once() {
    let mut core = with_charged().build();
    let inputs = passed_along();
    let [k, b, z] = ["k", "b", "z"].map(|member| toy::below("r", &[member]));
    let shared = core.snapshot(inputs.clone());
    let (request, events) = toy::evaluate_to_idle(&mut core, &shared, &[&k]);
    let with_k = core.store_size();
    core.end(request);
    drop(events);
    let (request, events) = toy::evaluate_to_idle(&mut core, &shared, &[&b]);
    assert_eq!(toy::told_i64(&events, &request, &[b]), [K_BYTES]);
    assert_eq!(trim_kinds::stored(&core, &[Passing::ID]), 1);
    assert_eq!(
        core.store_size(),
        with_k,
        "b passed on the allocation it read from k, which is charged once"
    );
    core.end(request);
    drop((events, shared));

    let live = core.snapshot(toy::with_changed(
        &inputs,
        &[toy::named("unrelated", 1_i64)],
    ));
    let (_keeper, events) = toy::evaluate_to_idle(&mut core, &live, &[&z]);
    drop(events);
    let before = core.store_size();
    let trimmed = core.counters().results_trimmed();
    let nothing: [&Path; 0] = [];
    let budget = Budget::unlimited().with_store_memory(before - 1);
    let request = core.evaluate(&live, toy::demand(nothing), budget);
    core.end(request);
    assert!(
        !any_ended(&core.take_events()),
        "the budget is met by trimming k and b, which nothing live holds"
    );
    assert_eq!(
        core.counters().results_trimmed() - trimmed,
        2,
        "trimming either of k and b frees nothing while the other is stored, so both go"
    );
    assert_eq!(
        core.store_size(),
        before - K_BYTES.unsigned_abs(),
        "the allocation they shared is freed once"
    );

    let mut core = with_charged().build();
    let w = toy::at("w");
    let cold = core.snapshot([
        toy::root("w", warm::warm(toy::input("target"), 2)),
        toy::named("target", 10_i64),
    ]);
    assert_eq!(
        toy::value_of::<i64>(toy::answer_alone_and_end(&mut core, &cold, &w)),
        10
    );
    let after_cold = core.store_size();
    let within = toy::edited(&cold, [toy::named("target", 11_i64)]);
    assert_eq!(
        toy::value_of::<i64>(toy::answer_alone_and_end(&mut core, &within, &w)),
        10,
        "within its tolerance, the warm kind returns the value it was handed"
    );
    assert_eq!(trim_kinds::stored(&core, &[Warm::ID]), 2);
    assert_eq!(
        core.store_size() - after_cold,
        warm::KEPT_I64_BYTES,
        "the value returned again is charged once: only the state kept beside it is new"
    );
}

#[test]
fn the_state_a_kind_keeps_is_charged_with_its_result() {
    let mut core = with_charged().build();
    let at = toy::at("keep");
    let n: i64 = 70;
    let first = core.snapshot([
        toy::root(
            "keep",
            trim_kinds::keeping(toy::input("n"), toy::input("salt")),
        ),
        toy::named("n", n),
        toy::named("salt", 0_i64),
    ]);
    assert_eq!(
        toy::value_of::<i64>(toy::answer_alone_and_end(&mut core, &first, &at)),
        n
    );
    let charged = n.unsigned_abs() + trim_kinds::KEPT_BYTES;
    assert_eq!(
        core.store_size(),
        charged,
        "the value's bytes, and the bytes the kind stated for the state it kept"
    );

    let salted = toy::edited(&first, [toy::named("salt", 1_i64)]);
    let runs = core.counters().body_runs(Keeping::ID);
    assert_eq!(
        toy::value_of::<i64>(toy::answer_alone_and_end(&mut core, &salted, &at)),
        n
    );
    assert_eq!(core.counters().body_runs(Keeping::ID) - runs, 1);
    assert_eq!(trim_kinds::stored(&core, &[Keeping::ID]), 2);
    assert_eq!(
        core.store_size(),
        charged,
        "the result returned again carries the state it was handed: each is charged once"
    );

    drop((first, salted));
    core.trim();
    assert_eq!(
        core.store_size(),
        0,
        "trimming the results frees the value and the state"
    );
}

#[test]
fn a_failure_or_an_absent_outcome_is_charged_the_bytes_the_store_holds_for_it() {
    let mut core = with_charged().build();
    let (q, a) = (toy::at("q"), toy::at("a"));
    let failing = core.snapshot([
        toy::root("q", toy::divided(toy::cell(&["x"]), toy::input("zero"))),
        toy::named("x", 5_i64),
        toy::named("zero", 0_i64),
    ]);
    assert_eq!(
        toy::failed(toy::answer_alone_and_end(&mut core, &failing, &q)),
        Failure::OfKind {
            kind: Cell::ID,
            code: toy::DIVISION_BY_ZERO,
        }
    );
    let failure = core.store_size();
    assert!(failure > 0, "a stored failure is charged");

    let absent_at = core.snapshot([toy::root("a", trim_kinds::weighed(toy::input("unset")))]);
    let (request, events) = toy::evaluate_to_idle(&mut core, &absent_at, &[&a]);
    assert_eq!(
        toy::got(toy::the_answer(&events, &request, &a)),
        Got::Absent
    );
    let absent = core.store_size() - failure;
    assert!(absent > 0, "a stored absent outcome is charged");

    drop(failing);
    core.trim();
    assert_eq!(
        core.store_size(),
        absent,
        "trimming the failure frees what filing it charged"
    );
    core.end(request);
    drop((events, absent_at));
    core.trim();
    assert_eq!(
        core.store_size(),
        0,
        "trimming the absent outcome frees what filing it charged"
    );
}

/// Reads the text at binding "message" and answers, as its own outcome,
/// the failure a panic in a kind's `content` on a stored result gives,
/// carrying that text: a body may answer a failure it read, and so the
/// store files one.
struct FailsNamingAPanic;

impl Kind for FailsNamingAPanic {
    type Out = i64;
    const ID: KindId = KindId("test.fails_naming_a_panic");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let at = Ref::binding("message");
        Produced::Deterministic(match cx.read::<String>(&at).await {
            Outcome::Value(message) => Outcome::Failure(Failure::FunctionPanicked {
                function: BesideBody::Content,
                message: (*message).clone(),
            }),
            Outcome::Absent => Outcome::Absent,
            Outcome::Failure(_) => Outcome::Failure(Failure::BlockedBy { at }),
        })
    }

    fn size(_out: &i64) -> u64 {
        8
    }
}

#[test]
fn a_failure_naming_a_panic_is_charged_its_message() {
    let charged = |message: String| {
        let mut core = with_charged()
            .kind::<FailsNamingAPanic>()
            .expect("distinct kinds")
            .build();
        let q = toy::at("q");
        let snapshot = core.snapshot([
            toy::named("m", message.clone()),
            toy::root(
                "q",
                Declaration::new(FailsNamingAPanic::ID).bind("message", toy::input("m")),
            ),
        ]);
        assert_eq!(
            toy::failed(toy::answer_alone_and_end(&mut core, &snapshot, &q)),
            Failure::FunctionPanicked {
                function: BesideBody::Content,
                message,
            }
        );
        core.store_size()
    };
    let short = charged("x".to_owned());
    let long = charged("x".repeat(101));
    assert_eq!(
        long.checked_sub(short),
        Some(100),
        "the failure is charged the bytes of its message, {short} and {long}"
    );
}

/// Root scope "r": s, a toy solve of the problem at "problem" over t,
/// whose one constraint is k; t, s's solved part; and k, a cell over t and
/// the input "offset". Its candidates are 1 to 8: with offset o, the
/// trials at 1 to -o - 1 fail and the one at -o holds.
fn solve_over_cells(offset: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = toy::root_scope(
        "r",
        toy::members([
            (
                "s",
                toy::solve(
                    toy::input("problem"),
                    [toy::sibling(&["t"])],
                    [toy::sibling(&["k"])],
                ),
            ),
            ("t", toy::solved_int(toy::sibling(&["s"]), 0)),
            (
                "k",
                toy::cell_over([toy::sibling(&["t"]), toy::input("offset")]),
            ),
        ]),
    )
    .to_vec();
    inputs.push(toy::named("problem", toy::ints(1..=8, 1)));
    inputs.push(toy::named("offset", offset));
    inputs
}

#[test]
fn the_store_s_lookup_steps_and_records_are_not_charged() {
    let mut core = with_charged().build();
    let sum = toy::at("sum");
    let t = toy::below("r", &["t"]);
    let mut inputs = solve_over_cells(-7);
    inputs.extend([
        toy::root("sum", toy::cell(&["a", "b", "c"])),
        toy::named("a", 1_i64),
        toy::named("b", 2_i64),
        toy::named("c", 3_i64),
    ]);
    let snapshot = core.snapshot(inputs);
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&sum, &t]);
    assert_eq!(toy::told_i64(&events, &request, &[sum, t]), [6, 7]);
    let sizes = [
        (Cell::ID, <Cell as Kind>::size(&0)),
        (Scope::ID, <Scope as Kind>::size(&Members::default())),
        (
            Solve::ID,
            <Solve as Kind>::size(&Solution(vec![Part::Int(7)])),
        ),
        (Solved::<i64>::ID, <Solved<i64> as Kind>::size(&7)),
    ];
    assert_eq!(
        trim_kinds::stored(&core, &[Cell::ID]),
        8,
        "the sum, and the cell k at each of the seven trials"
    );
    assert_eq!(
        core.store_size(),
        stated(&core, &sizes),
        "only the results are charged: not the sum's chain of read requests, nor the record \
         of what the solve's trials rested on"
    );
}

/// Asserts that a core built on every result of `core`'s store, shared
/// with it, reports the size `core` does: the running total is a recount.
fn assert_recounted(core: &Core) {
    let rebuilt = with_charged()
        .on_store(core.selected_store(|_| true))
        .build();
    assert_eq!(rebuilt.store_size(), core.store_size());
}

#[test]
fn a_core_built_on_a_store_reports_the_size_the_store_had() {
    let mut core = with_charged().build();
    let passed = passed_along();
    let [k, b, z] = ["k", "b", "z"].map(|member| toy::below("r", &[member]));
    let snapshot = core.snapshot(passed.clone());
    let (request, events) = toy::evaluate_to_idle(&mut core, &snapshot, &[&k, &b, &z]);
    drop(events);
    assert_recounted(&core);
    let only_b = with_charged()
        .on_store(core.selected_store(|result| result.kind() == Passing::ID))
        .build();
    assert_eq!(
        only_b.store_size(),
        K_BYTES.unsigned_abs(),
        "a store of b alone charges b's allocation, which it no longer shares with k"
    );

    core.end(request);
    drop((snapshot, only_b));
    let live = core.snapshot(toy::with_changed(
        &passed,
        &[toy::named("unrelated", 1_i64)],
    ));
    let (_keeper, events) = toy::evaluate_to_idle(&mut core, &live, &[&z]);
    drop(events);
    core.trim();
    assert_eq!(trim_kinds::stored(&core, &[Weighed::ID, Passing::ID]), 1);
    assert_recounted(&core);

    let t = toy::below("r", &["t"]);
    let runs = core.counters().body_runs(Solve::ID);
    let [first, second] = [-7, -5].map(|offset| {
        let solving = core.snapshot(solve_over_cells(offset));
        assert_eq!(
            toy::value_of::<i64>(toy::answer_alone_and_end(&mut core, &solving, &t)),
            -offset
        );
        solving
    });
    assert_eq!(core.counters().body_runs(Solve::ID) - runs, 2);
    assert_eq!(
        trim_kinds::stored(&core, &[Solve::ID]),
        2,
        "each solve's record is kept, with its result"
    );
    assert_recounted(&core);
    drop(first);
    core.trim();
    assert_eq!(
        trim_kinds::stored(&core, &[Solve::ID]),
        1,
        "once the first solving snapshot is let go, the trim removes its solve's result, and \
         the record with it"
    );
    assert_recounted(&core);
    drop(second);

    let size = core.store_size();
    let rebuilt = with_charged().on_store(core.into_store()).build();
    assert_eq!(rebuilt.store_size(), size);
}
