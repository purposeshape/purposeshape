//! What a node in progress shows is what its display run reaches against
//! what is answered and shown now (contract 9): a reader "gives up and its
//! node is shown nothing", and "The display is run again on each later
//! partial". So a reader shown an intermediate outcome from one partial
//! shows nothing once its display run on a later partial reaches nothing,
//! and its readers' displays run again against that. And "A partial is
//! shown at its run's node while the run lives": a run that has published
//! a partial of its own goes on showing it, whatever the nodes it reads
//! show, and no display run takes its place.

use reify_eval_core::{
    Answer, Budget, Builder, Core, Cx, Declaration, Event, Hash128, Input, InputKey, Kind, KindId,
    Outcome, Path, Produced, Request, Snapshot, Turn,
};

use crate::toy::{self, Contented, ToyKernel, Watch};

/// What a publishing node answers.
const FINAL: i64 = 40;

/// Below this, a small-or-then reader answers the value it read first.
const SMALL: i64 = 15;

/// The partial result an own-then-small-or-then reader publishes first.
const OWN: i64 = 1;

/// What the input "unrelated" holds, which `q` answers.
const UNRELATED: i64 = 2;

/// Reads the i64 at "partials", then works in one section on the toy
/// kernel: publishes 10 i for each i from 1 to that many, then waits at
/// the kernel's gate and answers `FINAL`.
struct Publishing;

impl Kind for Publishing {
    type Out = i64;
    const ID: KindId = KindId("shown_now.publishing");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let partials = match toy::read_int(cx, "partials").await {
            Ok(Some(partials)) => partials,
            other => return toy::produced_int(other),
        };
        let last = cx
            .exclusive(move |kernel: &mut ToyKernel, section| {
                for i in 1..=partials {
                    section.emit(10 * i);
                }
                kernel.pass_gate();
                FINAL
            })
            .await;
        Produced::Deterministic(Outcome::of(last))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the i64 at "value": below `SMALL` it answers it; otherwise it
/// reads the i64 at "then" and answers that. What it reads depends on what
/// it read.
async fn small_or_then(cx: &Cx) -> Produced<i64> {
    let value = match toy::read_int(cx, "value").await {
        Ok(Some(value)) => value,
        other => return toy::produced_int(other),
    };
    if value < SMALL {
        return Produced::Deterministic(Outcome::of(value));
    }
    toy::produced_int(toy::read_int(cx, "then").await)
}

/// Reads as `small_or_then` does.
struct SmallOrThen;

impl Kind for SmallOrThen {
    type Out = i64;
    const ID: KindId = KindId("shown_now.small_or_then");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        small_or_then(cx).await
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Publishes `OWN` as a partial result of its own, then reads as
/// `small_or_then` does.
struct OwnThenSmallOrThen;

impl Kind for OwnThenSmallOrThen {
    type Out = i64;
    const ID: KindId = KindId("shown_now.own_then_small_or_then");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        cx.emit(OWN);
        small_or_then(cx).await
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The toy kinds of root scopes and this module's three kinds.
fn builder() -> Builder {
    toy::with_scope()
        .kind::<Publishing>()
        .expect("publishing's id is its own")
        .kind::<SmallOrThen>()
        .expect("small-or-then's id is its own")
        .kind::<OwnThenSmallOrThen>()
        .expect("own-then-small-or-then's id is its own")
}

/// A publishing node with `partials` partial results.
fn publishing(partials: i64) -> Declaration {
    Declaration::new(Publishing::ID).bind("partials", toy::constant(partials))
}

/// A reader of `kind` whose "value" is R's member `value` and whose
/// "then" is R's member `then`.
fn reader(kind: KindId, value: &str, then: &str) -> Declaration {
    Declaration::new(kind)
        .bind("value", toy::sibling(&[value]))
        .bind("then", toy::sibling(&[then]))
}

/// The inputs of root scope R with `members`, and "unrelated" =
/// `UNRELATED`.
fn model<'a>(members: impl IntoIterator<Item = (&'a str, Declaration)>) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("unrelated", UNRELATED)];
    inputs.extend(toy::root_scope("R", toy::members(members)));
    inputs
}

/// The path of R's member `name`.
fn of_r(name: &str) -> Path {
    toy::below("R", &[name])
}

/// Every answer `request` was told among `events`, in order, with its
/// path, intermediate ones included.
fn told(events: &[Event], request: &Request) -> Vec<(Path, Answer<i64>)> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Answered {
                request: to,
                path,
                answer,
                ..
            } if *to == request.id() => Some((path.clone(), answer.clone().downcast::<i64>())),
            _ => None,
        })
        .collect()
}

/// A request for `paths` on the snapshot `on`, with no turn taken after
/// it: what it is told before the next turn, the core tells at once.
fn told_at_once(core: &mut Core, on: &Snapshot, paths: &[&Path]) -> Request {
    core.evaluate(on, toy::demand(paths.iter().copied()), Budget::unlimited())
}

/// R: `p` publishes 10, 20 and 30, held at the gate; `r`, small-or-then
/// over p then `q`; `rr`, a cell over r; `q`, a cell over "unrelated",
/// which nothing works out while p runs. Request A demands rr. On p's
/// partial 10, r's display reaches 10, and rr's reaches it from r. On 20,
/// r's display reads q, which is neither answered nor shown, and gives
/// up: r is shown nothing, and rr's display, run again, reads r showing
/// nothing and gives up too. A new request B demanding r and rr is told
/// nothing at once. Both are told the finals once p is.
#[test]
fn a_reader_whose_display_reaches_nothing_on_a_later_partial_shows_nothing_and_its_readers_too() {
    let (mut core, keeper) = toy::gated(builder(), &Watch::default());
    let [r, rr] = ["r", "rr"].map(of_r);
    let s = core.snapshot(model([
        ("p", publishing(3)),
        ("r", reader(SmallOrThen::ID, "p", "q")),
        ("rr", toy::cell_over([toy::sibling(&["r"])])),
        ("q", toy::cell(&["unrelated"])),
    ]));
    let a = core.evaluate(&s, toy::demand([&rr]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.entered();
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    assert_eq!(
        told(&core.take_events(), &a),
        vec![(rr.clone(), Answer::Intermediate(Outcome::of(10)))],
        "rr was shown 10 from r's display on p's partial 10"
    );
    let b = told_at_once(&mut core, &s, &[&r, &rr]);
    assert_eq!(
        told(&core.take_events(), &b),
        vec![],
        "r's display on p's latest partial reached nothing, and rr's read r showing nothing"
    );

    let ran = core.counters().display_runs(SmallOrThen::ID);
    assert_eq!(
        (ran.started, ran.ran_to_end),
        (3, 1),
        "r's display ran on each of p's partials, and reached an answer on 10 only"
    );
    assert_eq!(
        core.counters().display_runs(toy::Cell::ID).started,
        2,
        "rr's display ran again when r came to show nothing"
    );

    keeper.open();
    core.run();
    let events = core.take_events();
    let last = Answer::Final(Outcome::of(UNRELATED));
    assert_eq!(told(&events, &a), vec![(rr.clone(), last.clone())]);
    let mut finals = told(&events, &b);
    finals.sort_by(|one, other| one.0.cmp(&other.0));
    let mut expected = vec![(r, last.clone()), (rr, last)];
    expected.sort_by(|one, other| one.0.cmp(&other.0));
    assert_eq!(finals, expected);
    core.end(a);
    core.end(b);
}

/// R: `p` publishes 10, 20 and 30, held at the gate; `x` publishes `OWN`,
/// then reads as small-or-then over p then `h`; `h` publishes nothing and
/// is held at the gate. Request A demands x, which shows its own partial.
/// None of p's partials is shown at x: x's run has published its own, so
/// no display run of x takes its place. p becomes final, and x, reading
/// it, goes on to read h, which runs held: a new request B demanding x is
/// still told x's own partial at once.
#[test]
fn a_run_that_published_its_own_partial_goes_on_showing_it_whatever_it_reads_shows() {
    let (mut core, keeper) = toy::gated(builder(), &Watch::default());
    let x = of_r("x");
    let s = core.snapshot(model([
        ("p", publishing(3)),
        ("x", reader(OwnThenSmallOrThen::ID, "p", "h")),
        ("h", publishing(0)),
    ]));
    let own = Answer::Intermediate(Outcome::of(OWN));
    let a = core.evaluate(&s, toy::demand([&x]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    assert_eq!(told(&core.take_events(), &a), vec![(x.clone(), own.clone())]);
    keeper.entered();
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    assert_eq!(
        told(&core.take_events(), &a),
        vec![],
        "x shows its own partial, which p's partials do not replace"
    );
    assert_eq!(
        core.counters()
            .display_runs(OwnThenSmallOrThen::ID)
            .started,
        0,
        "no display run of x takes its own partial's place"
    );

    keeper.open();
    assert_eq!(core.wait(), Turn::SectionsRunning(1), "x reads h, held");
    let b = told_at_once(&mut core, &s, &[&x]);
    assert_eq!(
        told(&core.take_events(), &b),
        vec![(x.clone(), own)],
        "x's run lives, so x still shows its partial now that p is final"
    );

    keeper.let_one_through();
    core.run();
    let events = core.take_events();
    for request in [&a, &b] {
        assert_eq!(
            told(&events, request),
            vec![(x.clone(), Answer::Final(Outcome::of(FINAL)))]
        );
    }
    core.end(a);
    core.end(b);
}
