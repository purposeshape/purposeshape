//! What was there last time (contract 5.7, 5.6): `cx.previous` gives the
//! last final answer at a node's path in any snapshot, outside any view,
//! with the state kept beside it by `cx.keep`; the pointer that finds it
//! keeps no result alive; and a warm start never changes whether a body
//! succeeds. Each test is built from its entry under "Leaf π" in
//! docs/prds/evaluation-core.counter-examples.md.

use std::collections::BTreeSet;
use std::num::NonZeroU64;
use std::sync::Arc;
use std::thread::ThreadId;

use reify_eval_core::{
    Answer, Binding, Budget, Builder, Core, Cx, Declaration, Erased, Event, Failure, Hash128,
    Input, InputKey, Kind, KindId, Outcome, Path, Previous, Produced, Ref, Snapshot, Step, Wanted,
};

use crate::toy::{
    self, BoxShape, CallSite, Calls, Contented, Got, HeldBox, Part, ToyKernel, Watch, Work,
};
use crate::trim_kinds;
use crate::warm::{self, WarmSolve, not_deterministic, told};

/// The base of the fields a `Seen` result packs into one i64.
const SHIFT: i64 = 10_000;

/// Reads the i64 at "target", x, below `SHIFT`: absent is its answer, and
/// a failure makes it blocked by the ref. Then asks `previous`, asks
/// whether its read of "target" changed, and keeps x. Its result shows what
/// it was given: x, the state kept beside its last result, the target that
/// result was made for, and what `changed` reported, packed into one i64
/// (`Sight::of`), none counting 0. It claims its result deterministic only
/// where `previous` gave nothing.
struct Seen;

/// What a `Seen` run read and was given, or its answer where its read of
/// "target" ended it.
struct Asked {
    target: i64,
    given: Option<Previous<i64, i64>>,
    changed: Option<bool>,
}

impl Asked {
    /// Reads "target", asks `previous` and `changed`, and keeps the target.
    async fn of(cx: &Cx) -> Result<Asked, Outcome<i64>> {
        let asked = Asked::unkept(cx).await?;
        cx.keep(asked.target, warm::KEPT_I64_BYTES);
        Ok(asked)
    }

    /// Reads "target" and asks `previous` and `changed`, keeping nothing.
    async fn unkept(cx: &Cx) -> Result<Asked, Outcome<i64>> {
        let target = match toy::read_int(cx, "target").await {
            Ok(Some(target)) => target,
            Ok(None) => return Err(Outcome::Absent),
            Err(failure) => return Err(Outcome::Failure(failure)),
        };
        let given = cx.previous::<i64, i64>();
        let changed = cx.changed(&Wanted::from(Ref::binding("target")));
        Ok(Asked {
            target,
            given,
            changed,
        })
    }

    /// The `Seen` result of what it read and was given.
    fn seen(self) -> Produced<i64> {
        let Some(Previous { outcome, state }) = self.given else {
            return Produced::Deterministic(Outcome::of(Sight::cold(self.target).packed()));
        };
        let last = match outcome {
            Outcome::Value(last) => Sight::of(*last).target,
            Outcome::Failure(_) | Outcome::Absent => 0,
        };
        let sight = Sight {
            target: self.target,
            kept: state.map_or(0, |kept| *kept),
            last,
            changed: self.changed,
        };
        Produced::NotDeterministic(Outcome::of(sight.packed()))
    }
}

impl Kind for Seen {
    type Out = i64;
    const ID: KindId = KindId("test.previous.seen");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        match Asked::of(cx).await {
            Ok(asked) => asked.seen(),
            Err(outcome) => Produced::Deterministic(outcome),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// What a `Seen` run was given: its target, the state kept beside the last
/// result at its path, the target that result was made for, 0 where it was
/// given none, and what `changed` reported of its read of "target".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sight {
    target: i64,
    kept: i64,
    last: i64,
    changed: Option<bool>,
}

impl Sight {
    /// A run at `target` given nothing from last time.
    fn cold(target: i64) -> Self {
        Sight {
            target,
            kept: 0,
            last: 0,
            changed: None,
        }
    }

    /// The sight a `Seen` result packs.
    fn of(packed: i64) -> Self {
        let fields = packed / 10;
        Sight {
            target: fields / (SHIFT * SHIFT),
            kept: fields / SHIFT % SHIFT,
            last: fields % SHIFT,
            changed: [None, Some(false), Some(true)][usize::try_from(packed % 10).unwrap_or(0)],
        }
    }

    fn packed(self) -> i64 {
        let changed = match self.changed {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        };
        ((self.target * SHIFT + self.kept) * SHIFT + self.last) * 10 + changed
    }
}

fn seen(target: Binding) -> Declaration {
    Declaration::new(Seen::ID).bind("target", target)
}

/// The code of the minimiser's failure where its bounds do not decide one
/// minimum.
const NOT_UNIQUE: &str = "not uniquely determined";

/// f(x) = (x - 20)^2 (x - 80)^2, which has two minima of equal value.
fn f(x: i64) -> i64 {
    (x - 20).pow(2) * (x - 80).pow(2)
}

/// Where a descent of `f` from `start` stops in [low, high]: at each point
/// it steps to the lower of its neighbours, the left on a tie, while that
/// is lower.
fn descend(start: i64, low: i64, high: i64) -> i64 {
    let mut at = start.clamp(low, high);
    loop {
        let neighbours = [at - 1, at + 1];
        let next = neighbours
            .into_iter()
            .filter(|next| (low..=high).contains(next))
            .min_by_key(|next| f(*next));
        match next {
            Some(next) if f(next) < f(at) => at = next,
            _ => return at,
        }
    }
}

/// A minimiser of `f` over the integers in [the i64 at "low", the i64 at
/// "high"], conforming to contract 5.6's class rule: it decides whether its
/// minimum is unique only from starts derived from its bounds (the lower,
/// the upper and the middle), answering its own failure `NOT_UNIQUE` where
/// two of them reach different minima of equal value; otherwise it answers
/// where a descent from its start stops, the start being last time's point
/// where `previous` gives one, else the lower bound. Absent at a bound is
/// its answer, and a failure there makes it blocked by the ref. It claims
/// its result deterministic only where `previous` gave nothing.
struct Minimise;

impl Kind for Minimise {
    type Out = i64;
    const ID: KindId = KindId("test.previous.minimise");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let bounds = match (
            toy::read_int(cx, "low").await,
            toy::read_int(cx, "high").await,
        ) {
            (Ok(Some(low)), Ok(Some(high))) => (low, high),
            (Err(failure), _) | (_, Err(failure)) => {
                return Produced::Deterministic(Outcome::Failure(failure));
            }
            _ => return Produced::Deterministic(Outcome::Absent),
        };
        let given = cx.previous::<i64, ()>();
        let last = match &given {
            Some(Previous {
                outcome: Outcome::Value(last),
                ..
            }) => Some(**last),
            _ => None,
        };
        let outcome = minimised(bounds, last);
        match given {
            None => Produced::Deterministic(outcome),
            Some(_) => Produced::NotDeterministic(outcome),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The minimiser's answer over `bounds`, started from `last` where given.
fn minimised((low, high): (i64, i64), last: Option<i64>) -> Outcome<i64> {
    let reached: BTreeSet<i64> = [low, high, low + (high - low) / 2]
        .into_iter()
        .map(|start| descend(start, low, high))
        .collect();
    let least = reached.iter().map(|at| f(*at)).min();
    let minima = reached.iter().filter(|at| Some(f(**at)) == least).count();
    if minima > 1 {
        return Outcome::Failure(not_unique());
    }
    Outcome::of(descend(last.unwrap_or(low), low, high))
}

fn not_unique() -> Failure {
    Failure::OfKind {
        kind: Minimise::ID,
        code: NOT_UNIQUE,
    }
}

fn minimise() -> Declaration {
    Declaration::new(Minimise::ID)
        .bind("low", toy::input("low"))
        .bind("high", toy::input("high"))
}

/// A box a `BoxOpener` made, and whether `previous` gave its run anything.
#[derive(Debug)]
struct Opened {
    _handle: HeldBox,
    _built_on: ThreadId,
    given: bool,
}

/// Reads the i64 at "side", asks `previous`, makes a box of that side on
/// the toy kernel in a section, then opens a view supposing "u0" to be 1
/// and reads "c0" through it. Its result holds the box, and shows whether
/// `previous` gave it something. It is not hashed by value and makes no
/// claim of determinism. Absent or a failure at "side" is its answer.
struct BoxOpener;

impl Kind for BoxOpener {
    type Out = Opened;
    const ID: KindId = KindId("test.previous.box_opener");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Opened> {
        let side = match cx.read::<i64>(&Ref::binding("side")).await {
            Outcome::Value(side) => *side,
            Outcome::Failure(failure) => {
                return Produced::NotDeterministic(Outcome::Failure(failure));
            }
            Outcome::Absent => return Produced::NotDeterministic(Outcome::Absent),
        };
        let given = cx.previous::<Opened, ()>().is_some();
        let (handle, built_on) = cx
            .exclusive(move |kernel: &mut ToyKernel, section| kernel.make_box(side, section))
            .await;
        let view = cx.suppose(toy::supposing(&[Part::Int(1)]));
        let _ = view.read::<i64>(&Ref::binding("c0")).await;
        Produced::NotDeterministic(Outcome::of(Opened {
            _handle: handle,
            _built_on: built_on,
            given,
        }))
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the i64 at "target", x: absent is its answer, and a failure makes
/// it blocked by the ref. Then asks `previous`, and answers x plus last
/// time's value, if it was given one. It always claims its result
/// deterministic, though what it answers depends on what it was given; its
/// result is hashed by value only where `BY_VALUE`.
struct ClaimingIn<const BY_VALUE: bool>;

type Claiming = ClaimingIn<true>;
type OpaqueClaiming = ClaimingIn<false>;

impl<const BY_VALUE: bool> Kind for ClaimingIn<BY_VALUE> {
    type Out = i64;
    const ID: KindId = if BY_VALUE {
        KindId("test.previous.claiming")
    } else {
        KindId("test.previous.claiming.opaque")
    };
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let target = match toy::read_int(cx, "target").await {
            Ok(Some(target)) => target,
            Ok(None) => return Produced::Deterministic(Outcome::Absent),
            Err(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        let last = match cx.previous::<i64, ()>() {
            Some(Previous {
                outcome: Outcome::Value(last),
                ..
            }) => *last,
            _ => 0,
        };
        Produced::Deterministic(Outcome::of(target + last))
    }

    fn content(out: &i64) -> Option<Hash128> {
        BY_VALUE.then(|| out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Every toy kind `warm::with_warm` has, the toy call, pair, shape and
/// measure, and the kinds of this module.
fn builder() -> Builder {
    warm::with_warm()
        .kind::<toy::Call>()
        .and_then(|builder| builder.kind::<toy::Pair>())
        .and_then(|builder| builder.kind::<toy::Shape>())
        .and_then(|builder| builder.kind::<toy::Measure>())
        .and_then(|builder| builder.kind::<Seen>())
        .and_then(|builder| builder.kind::<Minimise>())
        .and_then(|builder| builder.kind::<BoxOpener>())
        .and_then(|builder| builder.kind::<Claiming>())
        .and_then(|builder| builder.kind::<OpaqueClaiming>())
        .and_then(|builder| builder.kind::<Dragger>())
        .and_then(|builder| builder.kind::<Reshape>())
        .and_then(|builder| builder.kind::<Again>())
        .and_then(|builder| builder.kind::<Carry>())
        .expect("toy kind ids are distinct")
}

/// What the `Seen` run that answered `at` on `snapshot` was given, the
/// request ended once at rest.
fn sight(core: &mut Core, snapshot: &Snapshot, at: &Path) -> Sight {
    match told(core, snapshot, &[at]).remove(0) {
        Got::Int(packed) => Sight::of(packed),
        other => panic!("a seen result, not {other:?}"),
    }
}

/// The answers at `paths` of a fresh core built on the results `core`'s
/// store holds that are not claimed deterministic, on a snapshot of
/// `inputs`: a fresh evaluation handed the same non-deterministic results.
fn handed_the_same(core: &Core, inputs: Vec<(InputKey, Input)>, paths: &[&Path]) -> Vec<Got> {
    let store = core.selected_store(|result| !result.deterministic());
    let mut fresh = builder().on_store(store).build();
    let snapshot = fresh.snapshot(inputs);
    told(&mut fresh, &snapshot, paths)
}

#[test]
fn kept_state_reaches_next_run_at_same_path_after_input_change() {
    let mut core = builder().build();
    let site = CallSite {
        argument: String::from("target"),
        ..toy::site(&[0], false, 0, Declaration::new(Seen::ID))
    };
    let s1 = core.snapshot([
        toy::root("a", toy::call([toy::input("L")], toy::input("calls"))),
        toy::named("calls", Calls(vec![site])),
        toy::named("L", 1000_i64),
    ]);
    let n = toy::at("a").child(toy::call_step(&[0], None));
    assert_eq!(sight(&mut core, &s1, &n), Sight::cold(1000));
    assert_eq!(not_deterministic(&core, Seen::ID), 0);

    let s2 = toy::edited(&s1, [toy::named("L", 1010_i64)]);
    let before = core.counters().body_runs(Seen::ID);
    assert_eq!(
        sight(&mut core, &s2, &n),
        Sight {
            target: 1010,
            kept: 1000,
            last: 1000,
            changed: None,
        },
        "previous gives N's 1000 result and the state kept beside it"
    );
    assert_eq!(
        core.counters().body_runs(Seen::ID) - before,
        1,
        "N's lookup misses and its body runs"
    );
    assert_eq!(
        not_deterministic(&core, Seen::ID),
        1,
        "the S2 result is not claimed deterministic"
    );

    let s3 = toy::edited(&s2, [toy::named("L", 1020_i64)]);
    assert_eq!(
        sight(&mut core, &s3, &n),
        Sight {
            target: 1020,
            kept: 1010,
            last: 1010,
            changed: None,
        },
        "the state kept beside the S2 result is S2's"
    );
}

#[test]
fn equal_roots_share_results_but_not_place() {
    let mut core = builder().build();
    let kinds = [Seen::ID, toy::Scope::ID];
    let (left, right) = (toy::below("left", &["w"]), toy::below("right", &["w"]));
    let s1 = core.snapshot([
        toy::root("left", toy::scope("members")),
        toy::root("right", toy::scope("members")),
        toy::named("members", toy::members([("w", seen(toy::input("v")))])),
        toy::named("v", 10_i64),
        toy::named("others", toy::members([("w", seen(toy::input("v2")))])),
        toy::named("v2", 12_i64),
    ]);
    assert_eq!(sight(&mut core, &s1, &left), Sight::cold(10));
    let before = Work::of(&core, &kinds);
    let first = sight(&mut core, &s1, &right);
    assert_eq!(first, Sight::cold(10));
    assert_eq!(
        Work::of(&core, &kinds).since(&before).runs(),
        0,
        "right, declared as left is, runs no bodies after left"
    );

    let s2 = toy::edited(&s1, [toy::root("left", toy::scope("others"))]);
    assert_eq!(
        sight(&mut core, &s2, &left),
        Sight {
            target: 12,
            kept: 10,
            last: 10,
            changed: Some(true),
        }
    );
    let before = Work::of(&core, &kinds);
    assert_eq!(sight(&mut core, &s2, &right), first);
    assert_eq!(
        Work::of(&core, &kinds).since(&before).runs(),
        0,
        "replacing left's declaration leaves right's answer and work as they were"
    );

    let s3 = toy::edited(&s2, [toy::named("v", 11_i64)]);
    assert_eq!(
        sight(&mut core, &s3, &right),
        Sight {
            target: 11,
            kept: 10,
            last: 10,
            changed: Some(true),
        },
        "previous at right/w is right's own last answer, not left's"
    );
}

/// A root scope of two identical scopes, "a" and "b", each holding a warm
/// solve of one unknown x over the constraint c = x + offset, whose
/// problem tries 1, 3, 2 in that order.
fn twin_solves(offset: i64) -> Vec<(InputKey, Input)> {
    let inner = toy::members([
        ("x", toy::solved_int(toy::sibling(&["solve"]), 0)),
        (
            "c",
            toy::cell_over([toy::sibling(&["x"]), toy::input("offset")]),
        ),
        (
            "solve",
            warm::warm_solve(
                toy::input("problem"),
                [toy::sibling(&["x"])],
                [toy::sibling(&["c"])],
            ),
        ),
    ]);
    vec![
        toy::root("root", toy::scope("members")),
        toy::named(
            "members",
            toy::members([("a", toy::scope("inner")), ("b", toy::scope("inner"))]),
        ),
        toy::named("inner", inner),
        toy::named("problem", toy::ints([1, 3, 2], 1)),
        toy::named("offset", offset),
    ]
}

#[test]
fn identical_lookups_in_flight_run_the_body_once() {
    let mut core = builder().build();
    let a = toy::below("root", &["a", "solve"]);
    let b = toy::below("root", &["b", "solve"]);
    let s1 = core.snapshot(twin_solves(-3));
    let s2 = toy::edited(&s1, [toy::named("offset", -1_i64)]);
    for (snapshot, offset) in [(&s1, -3), (&s2, -1)] {
        let before = core.counters().body_runs(WarmSolve::ID);
        let answers = told(&mut core, snapshot, &[&a, &b]);
        assert_eq!(
            core.counters().body_runs(WarmSolve::ID) - before,
            1,
            "the two identical solves run one body at offset {offset}"
        );
        assert_eq!(
            answers,
            [Got::solution(3), Got::solution(3)],
            "at offset {offset} both answer the one result: cold, 3 is the first that \
             holds; warm, last time's 3 is tried first"
        );
        assert_eq!(
            handed_the_same(&core, twin_solves(offset), &[&a, &b]),
            answers,
            "a fresh evaluation handed the same non-deterministic result agrees"
        );
    }
    assert_eq!(not_deterministic(&core, WarmSolve::ID), 1);
}

/// Contract 5.6's class rule is an obligation on the kind, which the core
/// cannot check (PRD 13.2 point 17): it is tested per kind, by solving cold
/// and warm. Four cores, each answering the minimiser over [0, 100]: cold;
/// after [0, 40], so that last time's point is near 20; after [60, 100],
/// near 80; and an identical instance at another path, cold. All four
/// answer the same outcome variant, here the failure "not uniquely
/// determined".
#[test]
fn warm_start_never_changes_whether_a_solve_succeeds() {
    let bounds = |low: i64, high: i64| {
        vec![
            toy::root("a", minimise()),
            toy::root("b", minimise()),
            toy::named("low", low),
            toy::named("high", high),
        ]
    };
    let a = toy::at("a");
    let answer = |warmed_by: Option<(i64, i64)>, at: &Path| {
        let mut core = builder().build();
        let snapshot = match warmed_by {
            None => core.snapshot(bounds(0, 100)),
            Some((low, high)) => {
                let narrowed = core.snapshot(bounds(low, high));
                let near = told(&mut core, &narrowed, &[at]).remove(0);
                assert!(
                    matches!(near, Got::Int(point) if point == 20 || point == 80),
                    "[{low}, {high}] decides one minimum: {near:?}"
                );
                let widened = [toy::named("low", 0_i64), toy::named("high", 100_i64)];
                toy::edited(&narrowed, widened)
            }
        };
        let before = core.counters().body_runs(Minimise::ID);
        let got = told(&mut core, &snapshot, &[at]).remove(0);
        assert_eq!(
            core.counters().body_runs(Minimise::ID) - before,
            1,
            "the store holds no result for [0, 100], so the minimiser runs"
        );
        got
    };
    let answers = [
        answer(None, &a),
        answer(Some((0, 40)), &a),
        answer(Some((60, 100)), &a),
        answer(None, &toy::at("b")),
    ];
    let failed = Got::Failed(not_unique());
    assert!(
        answers.iter().all(|answer| *answer == failed),
        "every core answers {failed:?}: {answers:?}"
    );
}

/// A root scope, "first", and an identical one, "second", each holding a
/// warm solve of one unknown x tried at 1 then 2, over four constraints:
/// c0 = x - 2, which fails at 1, so that trial reads c0 alone, while a
/// trial at 2 reads them all; c1, c2 and c3, the inputs k1, k2 and k3.
fn guarded(k3: i64) -> Vec<(InputKey, Input)> {
    let constraint = |name: &str| toy::cell(&[name]);
    let members = toy::members([
        ("x", toy::solved_int(toy::sibling(&["solve"]), 0)),
        (
            "c0",
            toy::cell_over([toy::sibling(&["x"]), toy::constant(-2)]),
        ),
        ("c1", constraint("k1")),
        ("c2", constraint("k2")),
        ("c3", constraint("k3")),
        (
            "solve",
            warm::warm_solve(
                toy::input("problem"),
                [toy::sibling(&["x"])],
                ["c0", "c1", "c2", "c3"].map(|c| toy::sibling(&[c])),
            ),
        ),
    ]);
    vec![
        toy::root("first", toy::scope("members")),
        toy::root("second", toy::scope("members")),
        toy::named("members", members),
        toy::named("problem", toy::ints([1, 2], 4)),
        toy::named("k1", 0_i64),
        toy::named("k2", 0_i64),
        toy::named("k3", k3),
    ]
}

/// S1 solves cold, trying 1 then 2. S2 edits c3's source: the record of
/// S1's trials misses, and the body runs warm, trying 2 first, and files
/// its record beside S1's. S3 reverts the edit: S1's record applies again,
/// so no body runs. An identical solve with no previous, demanded in S2,
/// finds S2's record. Which record applies where two do is not determined
/// by the text (contract 6 tries the oldest first), and this model gives no
/// place where two do.
#[test]
fn warm_started_trials_file_an_alternative_rested_on_set_beside_the_cold_one() {
    let mut core = builder().build();
    let (first, second) = (
        toy::below("first", &["solve"]),
        toy::below("second", &["solve"]),
    );
    let runs = |core: &Core| core.counters().body_runs(WarmSolve::ID);
    let s1 = core.snapshot(guarded(5));
    assert_eq!(told(&mut core, &s1, &[&first]), [Got::solution(2)]);
    assert_eq!(runs(&core), 1);
    assert_eq!(
        handed_the_same(&core, guarded(5), &[&first]),
        [Got::solution(2)]
    );

    let s2 = toy::edited(&s1, [toy::named("k3", 6_i64)]);
    assert_eq!(told(&mut core, &s2, &[&first]), [Got::solution(2)]);
    assert_eq!(runs(&core), 2, "S2's solve runs once, warm");
    assert_eq!(not_deterministic(&core, WarmSolve::ID), 1);
    assert_eq!(told(&mut core, &s2, &[&second]), [Got::solution(2)]);
    assert_eq!(
        runs(&core),
        2,
        "an identical solve with no previous finds the warm run's record"
    );
    assert_eq!(
        handed_the_same(&core, guarded(6), &[&first, &second]),
        [Got::solution(2), Got::solution(2)]
    );

    let s3 = toy::edited(&s2, [toy::named("k3", 5_i64)]);
    assert_eq!(told(&mut core, &s3, &[&first]), [Got::solution(2)]);
    assert_eq!(
        runs(&core),
        2,
        "the record of S1's trials was kept beside S2's, and applies again"
    );
    assert_eq!(
        handed_the_same(&core, guarded(5), &[&first]),
        [Got::solution(2)]
    );
}

/// A root scope holding a warm solve of one unknown u, tried at 5 then 7,
/// over the constraint c0 = u + k, and a reader of u, the toy pair of u and
/// 1.
fn warm_solved(k: i64) -> Vec<(InputKey, Input)> {
    let reader = Declaration::new(toy::Pair::ID)
        .bind("0", toy::sibling(&["u"]))
        .bind("1", toy::constant(1));
    let members = toy::members([
        ("u", toy::solved_int(toy::sibling(&["solve"]), 0)),
        (
            "c0",
            toy::cell_over([toy::sibling(&["u"]), toy::input("k")]),
        ),
        ("reader", reader),
        (
            "solve",
            warm::warm_solve(
                toy::input("problem"),
                [toy::sibling(&["u"])],
                [toy::sibling(&["c0"])],
            ),
        ),
    ]);
    vec![
        toy::root("root", toy::scope("members")),
        toy::named("members", members),
        toy::named("problem", toy::ints([5, 7], 1)),
        toy::named("k", k),
    ]
}

#[test]
fn warm_started_hashable_result_with_unchanged_value_keeps_content() {
    let mut core = builder().build();
    let (u, reader) = (toy::member("u"), toy::member("reader"));
    let kinds = [WarmSolve::ID, toy::Solved::<i64>::ID, toy::Pair::ID];
    let s0 = core.snapshot(warm_solved(0));
    assert_eq!(
        told(&mut core, &s0, &[&u, &reader]),
        [Got::Int(5), Got::Int(6)]
    );

    let s1 = toy::edited(&s0, [toy::named("k", -1_i64)]);
    let before = Work::of(&core, &kinds);
    assert_eq!(
        told(&mut core, &s1, &[&u, &reader]),
        [Got::Int(5), Got::Int(6)]
    );
    let work = Work::of(&core, &kinds).since(&before);
    assert_eq!(work.runs_of(WarmSolve::ID), 1, "the solve runs warm");
    assert_eq!(
        work.runs_of(toy::Solved::<i64>::ID) + work.runs_of(toy::Pair::ID),
        0,
        "u keeps its content, so its readers run no bodies"
    );
    assert_eq!(not_deterministic(&core, WarmSolve::ID), 1);
}

/// A root scope whose member v is of `kind`, its target the input x, and
/// whose member r is a toy cell reading v.
fn claimed_at(kind: KindId, x: i64) -> Vec<(InputKey, Input)> {
    vec![
        toy::root("root", toy::scope("members")),
        toy::named(
            "members",
            toy::members([
                ("v", Declaration::new(kind).bind("target", toy::input("x"))),
                ("r", toy::cell_over([toy::sibling(&["v"])])),
            ]),
        ),
        toy::named("x", x),
    ]
}

/// How many results of `kind` `core`'s store holds that are claimed
/// deterministic, and how many that are not.
fn claims(core: &Core, kind: KindId) -> (usize, usize) {
    let total = {
        let mut total = 0;
        let _ = core.selected_store(|result| {
            total += usize::from(result.kind() == kind);
            false
        });
        total
    };
    let not = not_deterministic(core, kind);
    (total - not, not)
}

/// Contract 5.6: a result is treated as not deterministic "never when the
/// body used `previous`", and 5.7: "A body that used `previous` returns a
/// result that is not deterministic", whatever its body claims. A run that
/// was given nothing ran cold, and keeps its own claim.
#[test]
fn a_body_that_used_previous_files_a_result_not_claimed_deterministic() {
    let v = toy::member("v");
    let mut core = builder().build();
    let s1 = core.snapshot(claimed_at(Claiming::ID, 1));
    assert_eq!(told(&mut core, &s1, &[&v]), [Got::Int(1)]);
    assert_eq!(
        claims(&core, Claiming::ID),
        (1, 0),
        "a cold run keeps its claim"
    );
    let s2 = toy::edited(&s1, [toy::named("x", 2_i64)]);
    assert_eq!(told(&mut core, &s2, &[&v]), [Got::Int(3)]);
    assert_eq!(
        claims(&core, Claiming::ID),
        (1, 1),
        "the run that used previous files a result not claimed deterministic"
    );

    let mut sampled = builder().rerun_claims(NonZeroU64::MIN).build();
    let s1 = sampled.snapshot(claimed_at(Claiming::ID, 1));
    let s2 = toy::edited(&s1, [toy::named("x", 2_i64)]);
    let reruns = [&s1, &s2].map(|snapshot| {
        let (request, events) = toy::evaluate_to_idle(&mut sampled, snapshot, &[&v]);
        let failed = |event: &&Event| matches!(event, Event::ClaimFailed { .. });
        assert_eq!(events.iter().filter(failed).count(), 0, "{events:?}");
        sampled.end(request);
        sampled.counters().determinism_reruns()
    });
    assert_eq!(
        reruns,
        [2, 2],
        "S1 re-runs the root scope and v's cold run; S2's run of v used previous, so it stands \
         by no claim of determinism and is not re-run: a re-run is given nothing from last time"
    );

    let r = toy::member("r");
    let mut first = builder().build();
    let s1 = first.snapshot(claimed_at(OpaqueClaiming::ID, 1));
    assert_eq!(told(&mut first, &s1, &[&r]), [Got::Int(1)]);
    let s2 = toy::edited(&s1, [toy::named("x", 2_i64)]);
    assert_eq!(told(&mut first, &s2, &[&r]), [Got::Int(3)]);
    let readers = first.selected_store(|result| result.kind() == toy::Cell::ID);
    let mut second = builder().on_store(readers).build();
    let on_second = second.snapshot(claimed_at(OpaqueClaiming::ID, 2));
    assert_eq!(
        told(&mut second, &on_second, &[&r]),
        [Got::Int(2)],
        "v made again cold, and r read it"
    );
    assert_eq!(
        second.counters().body_runs(toy::Cell::ID),
        1,
        "the result that used previous carried a nonce, so r, stored under its content, is \
         not found under the content of v made again"
    );
}

#[test]
fn previous_found_at_body_declared_child_after_argument_change() {
    let mut core = builder().build();
    let site = CallSite {
        argument: String::from("argument"),
        ..toy::site(&[0], false, 0, seen(toy::input("L")))
    };
    let s1 = core.snapshot([
        toy::root("result", toy::call([toy::input("L")], toy::input("calls"))),
        toy::named("calls", Calls(vec![site])),
        toy::named("L", 100_i64),
    ]);
    let n = toy::at("result").child(toy::call_step(&[0], None));
    let cold = sight(&mut core, &s1, &n);
    assert_eq!(cold, Sight::cold(100));

    let s2 = toy::edited(&s1, [toy::named("L", 101_i64)]);
    let before = core.counters().body_runs(Seen::ID);
    assert_eq!(
        sight(&mut core, &s2, &n),
        Sight {
            target: 101,
            kept: 100,
            last: 100,
            changed: Some(true),
        },
        "N, declared with the argument 101, runs at its own path, given the result for \
         L = 100 with its kept state, and its read of L changed"
    );
    assert_eq!(core.counters().body_runs(Seen::ID) - before, 1);
    assert_eq!(not_deterministic(&core, Seen::ID), 1);

    let s3 = toy::edited(&s2, [toy::named("L", 100_i64)]);
    let before = core.counters().body_runs(Seen::ID);
    assert_eq!(sight(&mut core, &s3, &n), cold);
    assert_eq!(
        core.counters().body_runs(Seen::ID) - before,
        0,
        "reverting to L = 100 is a store hit"
    );
}

/// What a `Dragger` run was given and saw: the t it read, the t of last
/// time's result, what `changed` reported for each read it could make, and
/// what its trial read of c gave.
#[derive(Debug, Clone, PartialEq)]
struct Dragged {
    t: i64,
    last: Option<i64>,
    changed_t: Option<bool>,
    changed_a: Option<bool>,
    changed_b: Option<bool>,
    trial: Option<Sight>,
}

/// Reads the i64 at "t" and the bool at "g", then the i64 at "va" where g
/// holds and at "vb" where it does not: it never makes the other read.
/// Then opens a view supposing "u0" to be t and reads "c0" through it. Its
/// result shows what `previous` gave and what `changed` reported for each
/// of t, va and vb after those reads, and what the trial read gave. A read
/// that fails or reads absent before the trial is its answer.
struct Dragger;

impl Kind for Dragger {
    type Out = Dragged;
    const ID: KindId = KindId("test.previous.dragger");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Dragged> {
        match dragged(cx).await {
            Ok(dragged) => Produced::NotDeterministic(Outcome::of(dragged)),
            Err(outcome) => Produced::NotDeterministic(outcome),
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

async fn dragged(cx: &Cx) -> Result<Dragged, Outcome<Dragged>> {
    let given = cx.previous::<Dragged, ()>();
    let t = read_present(cx, "t").await?;
    let g = match cx.read::<bool>(&Ref::binding("g")).await {
        Outcome::Value(g) => *g,
        Outcome::Absent => return Err(Outcome::Absent),
        Outcome::Failure(failure) => return Err(Outcome::Failure(failure)),
    };
    read_present(cx, if g { "va" } else { "vb" }).await?;
    let changed = |name: &str| cx.changed(&Wanted::from(Ref::binding(name)));
    let (changed_t, changed_a, changed_b) = (changed("t"), changed("va"), changed("vb"));
    let view = cx.suppose(toy::supposing(&[Part::Int(t)]));
    let trial = match view.read::<i64>(&Ref::binding("c0")).await.outcome {
        Outcome::Value(packed) => Some(Sight::of(*packed)),
        Outcome::Failure(_) | Outcome::Absent => None,
    };
    let last = match given.map(|given| given.outcome) {
        Some(Outcome::Value(last)) => Some(last.t),
        _ => None,
    };
    Ok(Dragged {
        t,
        last,
        changed_t,
        changed_a,
        changed_b,
        trial,
    })
}

/// The i64 at `name`; absent or a failure there is the reader's answer.
async fn read_present<T>(cx: &Cx, name: &str) -> Result<i64, Outcome<T>> {
    match toy::read_int(cx, name).await {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(Outcome::Absent),
        Err(failure) => Err(Outcome::Failure(failure)),
    }
}

/// The drag of contract 5.7's model: shapes A and B with a measure each, a
/// guard on g whose cell reads A's measure and one on not g whose cell
/// reads B's; p, a dragger reading t and the cell of the guard that holds,
/// whose trial supposes x := t and reads c, a `Seen` of x.
fn dragging(t: i64, g: bool, side_a: i64, xv: i64) -> Vec<(InputKey, Input)> {
    let guarded = toy::members([("v", toy::cell_over([Binding::Passed(Ref::binding("m"))]))]);
    let p = Declaration::new(Dragger::ID)
        .bind("t", toy::input("t"))
        .bind("g", toy::input("g"))
        .bind("va", toy::sibling(&["ga", "v"]))
        .bind("vb", toy::sibling(&["gb", "v"]))
        .bind("u0", toy::sibling(&["x"]))
        .bind("c0", toy::sibling(&["c"]));
    vec![
        toy::root("root", toy::scope("members")),
        toy::named(
            "members",
            toy::members([
                ("a", toy::shape("side a")),
                ("b", toy::shape("side b")),
                ("ma", toy::measure(toy::sibling(&["a"]))),
                ("mb", toy::measure(toy::sibling(&["b"]))),
                (
                    "ga",
                    toy::guard(toy::input("g"), "guarded").bind("m", toy::sibling(&["ma"])),
                ),
                (
                    "gb",
                    toy::guard(toy::input("not g"), "guarded").bind("m", toy::sibling(&["mb"])),
                ),
                ("x", toy::cell(&["xv"])),
                ("c", seen(toy::sibling(&["x"]))),
                ("p", p),
            ]),
        ),
        toy::named("guarded", guarded),
        toy::named("t", t),
        toy::named("g", g),
        toy::named("not g", !g),
        toy::named("side a", side_a),
        toy::named("side b", 3_i64),
        toy::named("xv", xv),
    ]
}

/// The answer at `at` to a fresh request on `snapshot`, run until no
/// section is, the request then ended.
fn ran(core: &mut Core, snapshot: &Snapshot, at: &Path) -> Answer<Erased> {
    let request = core.evaluate(snapshot, toy::demand([at]), Budget::unlimited());
    core.run();
    let answer = toy::the_answer(&core.take_events(), &request, at);
    core.end(request);
    answer
}

#[test]
fn previous_is_last_final_answer_outside_views_and_changed_covers_only_reads_made() {
    let watch = Watch::default();
    let mut core = toy::ungated(builder(), &watch);
    let (p, c) = (toy::member("p"), toy::member("c"));
    let drag =
        |core: &mut Core, snapshot: &Snapshot| toy::value_of::<Dragged>(ran(core, snapshot, &p));
    let seen_at = |core: &mut Core, snapshot: &Snapshot| match toy::got(ran(core, snapshot, &c)) {
        Got::Int(packed) => Sight::of(packed),
        other => panic!("a seen result, not {other:?}"),
    };
    let s0 = core.snapshot(dragging(10, true, 2, 7));
    assert_eq!(seen_at(&mut core, &s0), Sight::cold(7));
    let first = drag(&mut core, &s0);
    assert_eq!(
        (first.last, first.trial),
        (None, Some(Sight::cold(10))),
        "a node answered under p's view is handed nothing and runs cold"
    );

    let mut snapshot = s0;
    for tick in [11, 12] {
        snapshot = toy::edited(&snapshot, [toy::named("t", tick)]);
        let dragged = drag(&mut core, &snapshot);
        assert_eq!(
            (
                dragged.last,
                dragged.changed_t,
                dragged.changed_a,
                dragged.changed_b
            ),
            (Some(tick - 1), Some(true), Some(false), None),
            "tick {tick}'s previous is tick {}'s final result",
            tick - 1
        );
    }
    assert_eq!(watch.sides_in_order(), [2], "only A was made while g held");

    let flipped = toy::edited(
        &snapshot,
        [
            toy::named("g", false),
            toy::named("not g", true),
            toy::named("side a", 4_i64),
        ],
    );
    let dragged = drag(&mut core, &flipped);
    assert_eq!(
        (
            dragged.last,
            dragged.changed_t,
            dragged.changed_a,
            dragged.changed_b
        ),
        (Some(12), Some(false), None, Some(true)),
        "after the flip, changed reports only the reads the new run makes"
    );
    assert_eq!(
        watch.sides_in_order(),
        [2, 3],
        "B is made for the new run's read, and A's body does not run though its side changed"
    );

    let edited = toy::edited(&flipped, [toy::named("xv", 8_i64)]);
    assert_eq!(
        seen_at(&mut core, &edited),
        Sight {
            target: 8,
            kept: 7,
            last: 7,
            changed: Some(true),
        },
        "answers under a view never become last: c's previous is its last snapshot answer, \
         never a trial's"
    );
}

/// PRD 12.2: one pointer per path that does not keep a result alive (13.2
/// point 23). A view-opener's run is filed nowhere where a view-opener under
/// one of its views opened a view of its own (contract 6, "When nothing is
/// filed"): the `BoxOpener`'s view supposes x to be 1 and reads c, a cell
/// over x and e/0/v, where e is a collection of x elements, each a scope
/// holding a toy solve t over its own v. Element 0 is declared by e's
/// answer, which depends on x, so under the opener's view its solve t opens
/// a view inside the opener's. So once the opener's snapshot, its request
/// and the host's events are gone, only the pointer for `previous` could
/// still hold its box.
#[test]
fn the_pointer_kept_for_previous_keeps_no_result_alive() {
    let watch = Watch::default();
    let mut core = toy::ungated(builder(), &watch);
    let opener = Declaration::new(BoxOpener::ID)
        .bind("side", toy::input("side"))
        .bind("u0", toy::sibling(&["x"]))
        .bind("c0", toy::sibling(&["c"]));
    let element_v = Binding::Declarer(vec![Step::named("e"), Step::index(0), Step::named("v")]);
    let element_members = toy::members([
        ("v", toy::solved_int(toy::sibling(&["t"]), 0)),
        (
            "t",
            toy::solve(
                toy::input("v.problem"),
                [toy::sibling(&["v"])],
                [toy::sibling(&["d"])],
            ),
        ),
        ("d", toy::cell_over([toy::sibling(&["v"])])),
    ]);
    let s1 = core.snapshot([
        toy::root("root", toy::scope("members")),
        toy::named(
            "members",
            toy::members([
                ("x", toy::cell(&["xv"])),
                ("c", toy::cell_over([toy::sibling(&["x"]), element_v])),
                (
                    "e",
                    toy::collection(toy::sibling(&["x"]), toy::input("element")),
                ),
                ("opener", opener),
            ]),
        ),
        toy::named("xv", 4_i64),
        toy::named("side", 2_i64),
        toy::named("element", toy::scope("element.members")),
        toy::named("element.members", element_members),
        toy::named("v.problem", toy::ints([0], 1)),
    ]);
    let at = toy::member("opener");
    let given = |answer: Answer<Erased>| match answer.downcast::<Opened>() {
        Answer::Final(Outcome::Value(opened)) => opened.given,
        other => panic!("a box, not {other:?}"),
    };

    let request = core.evaluate(&s1, toy::demand([&at]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert!(!given(toy::the_answer(&events, &request, &at)));
    assert_eq!(watch.live_boxes(), 1);
    assert_eq!(
        trim_kinds::stored(&core, &[BoxOpener::ID]),
        0,
        "the opener's run is filed nowhere"
    );

    let s2 = toy::edited(&s1, [toy::named("side", 3_i64)]);
    drop(events);
    core.end(request);
    drop(s1);
    core.drain();
    assert_eq!(
        watch.live_boxes(),
        0,
        "the path's last answer holds no box once nothing else holds it"
    );

    let request = core.evaluate(&s2, toy::demand([&at]), Budget::unlimited());
    core.run();
    let events = core.take_events();
    assert!(
        !given(toy::the_answer(&events, &request, &at)),
        "previous gives nothing once the last result is gone"
    );
    assert_eq!(core.counters().body_runs(BoxOpener::ID), 2);
    drop(events);
    core.end(request);
    drop(s2);
    core.drain();
}

/// How far the side a `Reshape` reads may be from the side last time's box
/// was made at for that box to be returned again.
const RESHAPE_TOLERANCE: u64 = 1;

/// A toy shape that starts from what was there last time: reads the i64 at
/// "side", asks `previous`, then asks for its section on the toy kernel,
/// given a box or not, so what it asks never depends on what it was given
/// (contract O2). In the section, last time's box is given back, the same
/// result (contract 5.6), where it was made at a side within
/// `RESHAPE_TOLERANCE` of this one; otherwise a box of this side is made.
/// It keeps a side only when it makes a box, so the side beside a box
/// returned again stays the one it was made at (contract 5.7), and a chain
/// of small edits carries it no further than the tolerance. It is not
/// hashed by value, and claims its result deterministic only where
/// `previous` gave nothing. Absent or a failure at "side" is its answer.
struct Reshape;

impl Kind for Reshape {
    type Out = BoxShape;
    const ID: KindId = KindId("test.previous.reshape");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<BoxShape> {
        let side = match cx.read::<i64>(&Ref::binding("side")).await {
            Outcome::Value(side) => *side,
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
        };
        let given = cx.previous::<BoxShape, i64>();
        let warm = given.is_some();
        let close = match given {
            Some(Previous {
                outcome: Outcome::Value(last),
                state: Some(made_at),
            }) if side.abs_diff(*made_at) <= RESHAPE_TOLERANCE => Some(last),
            _ => None,
        };
        if close.is_none() {
            cx.keep(side, warm::KEPT_I64_BYTES);
        }
        let shape = cx
            .exclusive(move |kernel: &mut ToyKernel, section| match close {
                Some(last) => Outcome::Value(last),
                None => {
                    let (handle, built_on) = kernel.make_box(side, section);
                    Outcome::of(BoxShape {
                        handle,
                        volume: side * side * side,
                        built_on,
                    })
                }
            })
            .await;
        if warm {
            Produced::NotDeterministic(shape)
        } else {
            Produced::Deterministic(shape)
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A root scope whose member f is a `Reshape` of the input side, m a toy
/// measure of f, and r a toy cell reading m.
fn reshaped(side: i64) -> Vec<(InputKey, Input)> {
    vec![
        toy::root("root", toy::scope("members")),
        toy::named(
            "members",
            toy::members([
                (
                    "f",
                    Declaration::new(Reshape::ID).bind("side", toy::input("side")),
                ),
                ("m", toy::measure(toy::sibling(&["f"]))),
                ("r", toy::cell_over([toy::sibling(&["m"])])),
            ]),
        ),
        toy::named("side", side),
    ]
}

/// Contract 5.6's last bullet: a result that is the previous result
/// returned again keeps its content, so its readers' lookups find what
/// they found before. S2 inherits from S1 where S1's request is left live
/// (contract 4.4), and starts empty, finding its readers in the store,
/// where it was ended first. f asks for its section on S2 too (contract
/// O2), so where S2 inherits it, 4.4 drops its body there once.
#[test]
fn returning_the_previous_result_keeps_its_content_and_spares_its_readers() {
    for s1_live in [true, false] {
        let watch = Watch::default();
        let mut core = toy::ungated(builder(), &watch);
        let r = toy::member("r");
        let kinds = [Reshape::ID, toy::Measure::ID, toy::Cell::ID];
        let s1 = core.snapshot(reshaped(2));
        let first = core.evaluate(&s1, toy::demand([&r]), Budget::unlimited());
        core.run();
        let answer = toy::the_answer(&core.take_events(), &first, &r);
        assert_eq!(toy::got(answer), Got::Int(8));
        let live = if s1_live {
            Some(first)
        } else {
            core.end(first);
            None
        };

        let s2 = toy::edited(&s1, [toy::named("side", 3_i64)]);
        let before = Work::of(&core, &kinds);
        let answer = ran(&mut core, &s2, &r);
        let work = Work::of(&core, &kinds).since(&before);
        assert_eq!(
            toy::got(answer),
            Got::Int(8),
            "r's answer is unchanged (S1's request live: {s1_live})"
        );
        let dropped = work.set_aside_of(Reshape::ID);
        assert_eq!(
            (work.runs_of(Reshape::ID) - dropped, dropped),
            (1, u64::from(s1_live)),
            "f's body runs to its end once; where S2 inherits it, it is first dropped at its \
             section, until r waits on it (S1's request live: {s1_live})"
        );
        assert_eq!(
            work.sections, 1,
            "f asks for its section given its last box, as it does cold (S1's request live: \
             {s1_live})"
        );
        assert_eq!(
            work.runs_of(toy::Measure::ID) + work.runs_of(toy::Cell::ID),
            0,
            "f returned S1's box again, which keeps its content, so neither its measure nor r \
             runs (S1's request live: {s1_live})"
        );
        assert_eq!(
            not_deterministic(&core, Reshape::ID),
            1,
            "f's S2 result is not claimed deterministic (S1's request live: {s1_live})"
        );
        assert_eq!(watch.sides_in_order(), [2], "S2 made no box");
        if let Some(first) = live {
            core.end(first);
        }
    }
}

/// Contract 5.6 (ruled on Q-C12): along a chain of edits each within the
/// tolerance, a box returned again stays within it of the box a cold run
/// makes, since its distance is taken from the side it was made at. Sides
/// 2, 3, 4: the box of side 2 answers at 3, and a new one at 4.
#[test]
fn a_box_returned_again_stays_within_tolerance_of_a_cold_one_along_a_chain_of_edits() {
    let watch = Watch::default();
    let mut core = toy::ungated(builder(), &watch);
    let m = toy::member("m");
    let mut snapshot = core.snapshot(reshaped(2));
    let mut told = Vec::new();
    for side in [2_i64, 3, 4] {
        snapshot = toy::edited(&snapshot, [toy::named("side", side)]);
        told.push(toy::got(ran(&mut core, &snapshot, &m)));
    }
    assert_eq!(told, [8, 8, 64].map(Got::Int));
    assert_eq!(watch.sides_in_order(), [2, 4]);
}

/// How far the target of an `Again` may move from the target it kept
/// before it answers anew.
const AGAIN_TOLERANCE: u64 = 1;

/// Reads, asks and keeps what a `Seen` does. Given last time's result and,
/// kept beside it, a target within `AGAIN_TOLERANCE` of this one, it
/// returns that result again (contract 5.6); otherwise it answers what it
/// was given, as a `Seen` does. It is not hashed by value, and claims its
/// result deterministic only where `previous` gave nothing.
struct Again;

impl Kind for Again {
    type Out = i64;
    const ID: KindId = KindId("test.previous.again");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        match Asked::of(cx).await {
            Ok(asked) => asked.again(),
            Err(outcome) => Produced::Deterministic(outcome),
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

impl Asked {
    /// Last time's value, where it was given one with, kept beside it, a
    /// target within `AGAIN_TOLERANCE` of this one.
    fn close_last(&self) -> Option<Arc<i64>> {
        match &self.given {
            Some(Previous {
                outcome: Outcome::Value(last),
                state: Some(kept),
            }) if self.target.abs_diff(**kept) <= AGAIN_TOLERANCE => Some(Arc::clone(last)),
            _ => None,
        }
    }

    /// The `Again` result of what it read and was given.
    fn again(self) -> Produced<i64> {
        match self.close_last() {
            Some(last) => Produced::NotDeterministic(Outcome::Value(last)),
            None => self.seen(),
        }
    }
}

/// Contract 5.7: the state kept beside a result returned again is the
/// returning run's. S2 returns S1's result again and keeps its own target;
/// S3, beyond the tolerance of S2's target, is given S1's value with S2's
/// kept state.
#[test]
fn the_state_kept_beside_a_result_returned_again_is_the_returning_runs() {
    let mut core = builder().build();
    let a = toy::at("a");
    let s1 = core.snapshot([
        toy::root(
            "a",
            Declaration::new(Again::ID).bind("target", toy::input("x")),
        ),
        toy::named("x", 100_i64),
    ]);
    assert_eq!(sight(&mut core, &s1, &a), Sight::cold(100));

    let s2 = toy::edited(&s1, [toy::named("x", 101_i64)]);
    let before = core.counters().body_runs(Again::ID);
    assert_eq!(
        sight(&mut core, &s2, &a),
        Sight::cold(100),
        "S2 returns S1's result again"
    );
    assert_eq!(core.counters().body_runs(Again::ID) - before, 1);

    let s3 = toy::edited(&s2, [toy::named("x", 103_i64)]);
    assert_eq!(
        sight(&mut core, &s3, &a),
        Sight {
            target: 103,
            kept: 101,
            last: 100,
            changed: Some(true),
        },
        "S3 is given S1's value, returned again in S2, with the state S2 kept beside it"
    );
}

/// Reads and asks what a `Seen` does, and returns last time's result again
/// where an `Again` would, but keeps its target only where it answers
/// anew: a run returning last time's result keeps nothing.
struct Carry;

impl Kind for Carry {
    type Out = i64;
    const ID: KindId = KindId("test.previous.carry");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        match Asked::unkept(cx).await {
            Ok(asked) => {
                if asked.close_last().is_none() {
                    cx.keep(asked.target, warm::KEPT_I64_BYTES);
                }
                asked.again()
            }
            Err(outcome) => Produced::Deterministic(outcome),
        }
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Contract 5.7 (ruled, Leo, 2026-12-13, esc-10572-4): a run that returns
/// the result it was handed and keeps nothing carries forward the state it
/// was handed. S2 returns S1's result again and keeps nothing; S3, beyond
/// the tolerance of its own target, is given S1's value with S1's state.
#[test]
fn a_result_returned_again_by_a_run_that_kept_nothing_carries_the_state_it_was_handed() {
    let mut core = builder().build();
    let a = toy::at("a");
    let s1 = core.snapshot([
        toy::root(
            "a",
            Declaration::new(Carry::ID).bind("target", toy::input("x")),
        ),
        toy::named("x", 100_i64),
    ]);
    assert_eq!(sight(&mut core, &s1, &a), Sight::cold(100));

    let s2 = toy::edited(&s1, [toy::named("x", 101_i64)]);
    let before = core.counters().body_runs(Carry::ID);
    assert_eq!(
        sight(&mut core, &s2, &a),
        Sight::cold(100),
        "S2 returns S1's result again"
    );
    assert_eq!(core.counters().body_runs(Carry::ID) - before, 1);

    let s3 = toy::edited(&s2, [toy::named("x", 103_i64)]);
    assert_eq!(
        sight(&mut core, &s3, &a),
        Sight {
            target: 103,
            kept: 100,
            last: 100,
            changed: Some(true),
        },
        "S3 is given S1's value with the state S2 was handed and carried"
    );
}
