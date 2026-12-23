//! What is shown of a run's partial, and for how long (contract 9, as Leo
//! ruled Q-C22 on 2026-12-15, esc-10574-4, "Keep nothing, as built
//! (Recommended)"): "A partial is shown at its run's node while the run
//! lives, and at a lookup joined to the run while it is joined; what was
//! shown of it, there and to their readers, is forgotten when that ends.
//! What a host was told it may go on showing." Each test tells a new
//! request about a node whose partial's run it has left, or whose run has
//! ended: it is told nothing at once.

use reify_eval_core::{
    Answer, Budget, Builder, Core, Cx, Declaration, Event, Hash128, Input, InputKey, Kind, KindId,
    Outcome, Path, Produced, Request, Snapshot, Turn,
};

use crate::slow::{self, SPENT};
use crate::toy::{self, Contented, Pair, ToyKernel, Watch};

/// Reads the i64 at "n"; works in a section on the toy kernel, held at its
/// gate where it has one; publishes ten times n as a partial result; works
/// in a second section, held the same way, which fails outside the inputs
/// on a transient fault; then reads the i64 at "then" and answers n plus
/// it. Between its two sections its run stands with no request
/// outstanding, so a lookup may join it there; it makes its next request
/// only after its second.
struct Paused;

impl Kind for Paused {
    type Out = i64;
    const ID: KindId = KindId("shown_while_joined.paused");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let n = match toy::read_int(cx, "n").await {
            Ok(Some(n)) => n,
            other => return toy::produced_int(other),
        };
        cx.exclusive(|kernel: &mut ToyKernel, _section| kernel.pass_gate())
            .await;
        cx.emit(n * 10);
        let faulted = cx
            .exclusive(|kernel: &mut ToyKernel, _section| {
                kernel.pass_gate();
                kernel.transient_fault()
            })
            .await;
        if faulted {
            return Produced::Outside(SPENT);
        }
        match toy::read_int(cx, "then").await {
            Ok(Some(then)) => Produced::Deterministic(Outcome::of(n + then)),
            other => toy::produced_int(other),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the i64 at "n", publishes ten times it as a partial result, then
/// reads the i64 at "then" and answers n plus it.
struct EmitsThenReads;

impl Kind for EmitsThenReads {
    type Out = i64;
    const ID: KindId = KindId("shown_while_joined.emits_then_reads");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let n = match toy::read_int(cx, "n").await {
            Ok(Some(n)) => n,
            other => return toy::produced_int(other),
        };
        cx.emit(n * 10);
        match toy::read_int(cx, "then").await {
            Ok(Some(then)) => Produced::Deterministic(Outcome::of(n + then)),
            other => toy::produced_int(other),
        }
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// Reads the i64 at "n" and answers it from a section on the toy kernel,
/// held at its gate where it has one. It publishes nothing.
struct Quiet;

impl Kind for Quiet {
    type Out = i64;
    const ID: KindId = KindId("shown_while_joined.quiet");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let n = match toy::read_int(cx, "n").await {
            Ok(Some(n)) => n,
            other => return toy::produced_int(other),
        };
        let n = cx
            .exclusive(move |kernel: &mut ToyKernel, _section| {
                kernel.pass_gate();
                n
            })
            .await;
        Produced::Deterministic(Outcome::of(n))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The toy kinds of root scopes, slow, the pair, `Paused`,
/// `EmitsThenReads` and `Quiet`.
fn builder() -> Builder {
    slow::with_slow(toy::with_scope())
        .kind::<Pair>()
        .expect("the pair's id is its own")
        .kind::<Paused>()
        .expect("paused's id is its own")
        .kind::<EmitsThenReads>()
        .expect("emits-then-reads' id is its own")
        .kind::<Quiet>()
        .expect("quiet's id is its own")
}

/// The path of R's member `name`.
fn of_r(name: &str) -> Path {
    toy::below("R", &[name])
}

/// The inputs of root scope R: "n" = 42, "m" = 7 and "unrelated", which
/// nothing reads, set to `unrelated`. R's members: `x`, paused over "n"
/// then `s`; `s`, slow over "m"; `rx`, a cell over x.
fn paused_model(unrelated: i64) -> Vec<(InputKey, Input)> {
    let paused = Declaration::new(Paused::ID)
        .bind("n", toy::input("n"))
        .bind("then", toy::sibling(&["s"]));
    let mut inputs = vec![
        toy::named("n", 42_i64),
        toy::named("m", 7_i64),
        toy::named("unrelated", unrelated),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("x", paused),
            ("s", slow::slow(toy::input("m"))),
            ("rx", toy::cell_over([toy::sibling(&["x"])])),
        ]),
    ));
    inputs
}

/// As `paused_model`, with `s` quiet over "m" in place of slow: a node
/// whose run publishes nothing.
fn paused_over_a_quiet_node(unrelated: i64) -> Vec<(InputKey, Input)> {
    let paused = Declaration::new(Paused::ID)
        .bind("n", toy::input("n"))
        .bind("then", toy::sibling(&["s"]));
    let quiet = Declaration::new(Quiet::ID).bind("n", toy::input("m"));
    let mut inputs = vec![
        toy::named("n", 42_i64),
        toy::named("m", 7_i64),
        toy::named("unrelated", unrelated),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("x", paused),
            ("s", quiet),
            ("rx", toy::cell_over([toy::sibling(&["x"])])),
        ]),
    ));
    inputs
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

/// A request on `s1` for `rx`, the cell over x, then for x too. rx' reads
/// X', so it waits on X' before X''s lookup joins the run of X, which
/// stands held in its second section having published 420: rx' is shown
/// 420 from X''s partial, and X' is shown it at once when it is demanded.
fn joined_through_a_reader(core: &mut Core, s1: &Snapshot, x: &Path, rx: &Path) -> Request {
    let b = core.evaluate(s1, toy::demand([rx]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    core.replace_demand(&b, toy::demand([x, rx]));
    let partial = Answer::Intermediate(Outcome::of(420));
    assert_eq!(
        told(&core.take_events(), &b),
        vec![(rx.clone(), partial.clone()), (x.clone(), partial)],
        "X' joined X's run, which shows 420, and rx' read it"
    );
    b
}

/// X runs on S0, passes its first section and publishes 420, then is held
/// in its second; on S1 = S0 with "unrelated" changed, X's lookup X' joins
/// X's run and is shown its partial, and so is rx', a cell over X'. X's
/// second section is let through and X makes its next read request, of s,
/// whose section is then held: X' is released at that request and is
/// joined to X's run no more. A new request on S1 demanding X' and rx' is
/// told nothing at once.
#[test]
fn a_lookup_shows_a_run_s_partial_only_while_it_is_joined() {
    let [x, rx] = ["x", "rx"].map(of_r);
    let (mut core, keeper) = toy::gated(builder(), &Watch::default());
    let s0 = core.snapshot(paused_model(1));
    let a = core.evaluate(&s0, toy::demand([&x]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    core.wait();
    let partial = Answer::Intermediate(Outcome::of(420));
    assert_eq!(told(&core.take_events(), &a), vec![(x.clone(), partial)]);

    let s1 = toy::edited(&s0, [toy::named("unrelated", 2_i64)]);
    let b = joined_through_a_reader(&mut core, &s1, &x, &rx);

    keeper.let_one_through();
    assert_eq!(core.wait(), Turn::SectionsRunning(1), "s's section is held");
    core.take_events();
    let c = told_at_once(&mut core, &s1, &[&x, &rx]);
    assert_eq!(
        told(&core.take_events(), &c),
        vec![],
        "X' left X's run at its request: nothing of its partial is shown"
    );
    drop(keeper);
    core.run();
    for request in [a, b, c] {
        core.end(request);
    }
}

/// As `a_lookup_shows_a_run_s_partial_only_while_it_is_joined`, but the
/// read X makes after its second section, at which X' is released, is of
/// s quiet, whose run publishes nothing. X' follows that read to s', which
/// joins s's run, held in its section: no partial of s is shown, so no
/// run of X''s body for display takes place, and nothing but X''s release
/// stops it showing X's partial. A new request on S1 demanding X' and rx'
/// is told nothing at once.
#[test]
fn a_lookup_released_at_its_run_s_request_shows_nothing_while_it_waits_on_that_read() {
    let [x, rx] = ["x", "rx"].map(of_r);
    let (mut core, keeper) = toy::gated(builder(), &Watch::default());
    let s0 = core.snapshot(paused_over_a_quiet_node(1));
    let a = core.evaluate(&s0, toy::demand([&x]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    core.wait();
    let partial = Answer::Intermediate(Outcome::of(420));
    assert_eq!(told(&core.take_events(), &a), vec![(x.clone(), partial)]);

    let s1 = toy::edited(&s0, [toy::named("unrelated", 2_i64)]);
    let b = joined_through_a_reader(&mut core, &s1, &x, &rx);

    keeper.let_one_through();
    assert_eq!(core.wait(), Turn::SectionsRunning(1), "s's section is held");
    core.take_events();
    let c = told_at_once(&mut core, &s1, &[&x, &rx]);
    assert_eq!(
        told(&core.take_events(), &c),
        vec![],
        "X' left X's run at its request: nothing of its partial is shown"
    );
    drop(keeper);
    core.run();
    for request in [a, b, c] {
        core.end(request);
    }
}

/// X runs on S0, publishes 420 and is held in its second section; X' on
/// S1 joins it and is shown its partial, and so is rx'. X's second section
/// meets a transient fault: X fails outside the inputs, and X' resumes its
/// own lookup and runs its own body, held in its first section, before its
/// emit. A new request on S1 demanding X' and rx' is told nothing at once.
#[test]
fn a_lookup_released_by_its_run_s_failure_outside_the_inputs_forgets_the_partial() {
    let [x, rx] = ["x", "rx"].map(of_r);
    let (mut core, keeper, faults) = toy::gated_with_faults(builder(), &Watch::default());
    let s0 = core.snapshot(paused_model(1));
    let a = core.evaluate(&s0, toy::demand([&x]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    core.wait();
    let s1 = toy::edited(&s0, [toy::named("unrelated", 2_i64)]);
    let b = joined_through_a_reader(&mut core, &s1, &x, &rx);

    faults.arm(1);
    keeper.let_one_through();
    assert_eq!(
        core.wait(),
        Turn::SectionsRunning(1),
        "X' runs its own body, held in its first section"
    );
    let events = core.take_events();
    let spent = Answer::Pending {
        last: None,
        failure: SPENT,
    };
    assert_eq!(told(&events, &a).last(), Some(&(x.clone(), spent)));
    let c = told_at_once(&mut core, &s1, &[&x, &rx]);
    assert_eq!(
        told(&core.take_events(), &c),
        vec![],
        "X's run failed: nothing of its partial is shown"
    );
    drop(keeper);
    core.run();
    for request in [a, b, c] {
        core.end(request);
    }
}

/// R, a pair over p and q read in one read: p is slow over "n" = 42; q
/// publishes 70 and then reads w, slow over "k" = 3. Both publish before
/// their sections, so R is shown an intermediate answer from p's partial
/// and q's; then p's section is let through and p is final, while R still
/// waits on q, through w's held section. A new request demanding R is told
/// nothing at once: p's run, whose partial R was shown, has ended.
#[test]
fn a_reader_s_intermediate_from_a_run_that_has_ended_is_not_told_to_a_later_request() {
    let [p, r] = ["p", "r"].map(of_r);
    let emits_then_reads = Declaration::new(EmitsThenReads::ID)
        .bind("n", toy::input("m"))
        .bind("then", toy::sibling(&["w"]));
    let pair = Declaration::new(Pair::ID)
        .bind("0", toy::sibling(&["p"]))
        .bind("1", toy::sibling(&["q"]));
    let mut inputs = vec![
        toy::named("n", 42_i64),
        toy::named("m", 7_i64),
        toy::named("k", 3_i64),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("p", slow::slow(toy::input("n"))),
            ("q", emits_then_reads),
            ("w", slow::slow(toy::input("k"))),
            ("r", pair),
        ]),
    ));
    let (mut core, keeper) = toy::gated(builder(), &Watch::default());
    let snapshot = core.snapshot(inputs);
    let a = core.evaluate(&snapshot, toy::demand([&p, &r]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(2));
    let shown_r = told(&core.take_events(), &a)
        .into_iter()
        .filter(|(path, answer)| *path == r && matches!(answer, Answer::Intermediate(_)))
        .count();
    assert!(shown_r > 0, "R is shown an intermediate answer");

    keeper.let_one_through();
    assert_eq!(core.wait(), Turn::SectionsRunning(1), "w's section is held");
    assert_eq!(
        told(&core.take_events(), &a).last(),
        Some(&(p.clone(), Answer::Final(Outcome::of(42)))),
        "p's section was the first at the gate"
    );
    let b = told_at_once(&mut core, &snapshot, &[&r]);
    assert_eq!(
        told(&core.take_events(), &b),
        vec![],
        "p's run has ended: nothing of its partial is shown"
    );
    drop(keeper);
    core.run();
    core.end(a);
    core.end(b);
}
