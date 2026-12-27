//! Inheriting from a snapshot whose work was unfinished (contract 4.4,
//! third bullet; PRD 12.2, leaf ξ₁). A new snapshot inherits what is kept,
//! at its first request, on the snapshot it was edited from, whether or not
//! a live request there has been answered in full, and nothing that
//! snapshot answers afterwards. Each test pins the answers a fresh core
//! gives; a test of inheritance shows it by resolving fewer paths than a
//! fresh core does, since an inherited entry that is confirmed is not
//! resolved again.

use reify_eval_core::{
    Binding, Budget, Builder, Core, Cx, Declaration, Event, Hash128, Input, InputKey, Kind, KindId,
    Outcome, Path, Produced, Ref, Request, Snapshot, Turn,
};

use crate::toy::{
    self, BoxShape, Contented, GateKeeper, SIZES, Scope, Shape, ToyKernel, Work,
    assert_same_at_every_size, disagreements, edited, fresh_i64, fresh_on_kernel, told_i64,
    with_changed,
};

/// R's members: box, a shape of side "side"; c, a cell over the input a;
/// and e, a cell over the input b.
fn box_and_cells() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("side", 2_i64),
        toy::named("a", 1_i64),
        toy::named("b", 1_i64),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("box", toy::shape("side")),
            ("c", toy::cell(&["a"])),
            ("e", toy::cell(&["b"])),
        ]),
    ));
    inputs
}

fn with_box() -> Builder {
    toy::with_toys().kind::<Scope>().expect("distinct kinds")
}

/// S1's request is held on box's section once c and e are answered. S2 =
/// S1.edit(a := 2), whose first request demands {c, e} while S1's is live
/// and unfinished, inherits what S1 keeps then: e is confirmed, not
/// resolved again.
#[test]
fn a_new_snapshot_inherits_from_a_source_whose_request_is_unfinished() {
    let watch = toy::Watch::default();
    let (mut core, keeper) = toy::gated(with_box(), &watch);
    let paths = [
        toy::below("R", &["box"]),
        toy::below("R", &["c"]),
        toy::below("R", &["e"]),
    ];
    let s1 = core.snapshot(box_and_cells());
    let first = core.evaluate(&s1, toy::demand(&paths), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.entered();

    let before = core.counters().paths_resolved();
    let changed = vec![toy::named("a", 2_i64)];
    let s2 = edited(&s1, changed.clone());
    let cells = [paths[1].clone(), paths[2].clone()];
    let second = core.evaluate(&s2, toy::demand(&cells), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "S1's box is held");
    let told = told_i64(&core.take_events(), &second, &cells);
    let resolved = core.counters().paths_resolved() - before;
    core.end(first);
    core.end(second);
    keeper.open();
    core.drain();

    let s2_inputs = with_changed(&box_and_cells(), &changed);
    assert_eq!(told, fresh_i64(with_box(), s2_inputs.clone(), &cells));
    let fresh = toy::fresh_resolved(with_box(), s2_inputs, &cells);
    assert!(
        resolved < fresh,
        "S2 resolved {resolved} paths, a fresh core {fresh}: e is inherited and confirmed"
    );
}

/// R's members: s, a shape of side "side", 0; k, a measure of s, which
/// answers 0; and area = w * 10 + k, a cell of ten terms of the input w
/// and one of k.
fn area_over_a_held_shape(w: i64) -> Vec<(InputKey, Input)> {
    let terms = times("w", 10).chain([toy::sibling(&["k"])]);
    let mut inputs = vec![toy::named("w", w), toy::named("side", 0_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("s", toy::shape("side")),
            ("k", toy::measure(toy::sibling(&["s"]))),
            ("area", toy::cell_over(terms)),
        ]),
    ));
    inputs
}

/// When P's first request is made, against C's request, which waits on
/// s's section, held.
#[derive(Debug, Clone, Copy)]
enum FirstOnP {
    /// While C's request is live and area is unanswered in C.
    WhileUnanswered,
    /// Once C's request has run to rest, live.
    AfterRest,
    /// Once C's request has been ended, area unanswered in C.
    AfterEnd,
}

/// Opens P's first request, demanding `area`, as `when` says, and lets
/// every section through: dropping the keeper opens the gate for good.
fn first_on_p(
    core: &mut Core,
    keeper: GateKeeper,
    (c_request, p): (Request, &Snapshot),
    area: &Path,
    when: FirstOnP,
) -> (Option<Request>, Request) {
    let demand = || toy::demand([area]);
    match when {
        FirstOnP::WhileUnanswered => {
            let on_p = core.evaluate(p, demand(), Budget::unlimited());
            drop(keeper);
            core.run();
            (Some(c_request), on_p)
        }
        FirstOnP::AfterRest => {
            drop(keeper);
            core.run();
            let on_p = core.evaluate(p, demand(), Budget::unlimited());
            core.run();
            (Some(c_request), on_p)
        }
        FirstOnP::AfterEnd => {
            core.end(c_request);
            let on_p = core.evaluate(p, demand(), Budget::unlimited());
            drop(keeper);
            core.run();
            (None, on_p)
        }
    }
}

/// The catalogue's model (leaf ξ₁): C = snapshot(w = 10), its request
/// on area held at k's shape; P = C.edit(w := 12), its first request made
/// as `when` says. What P inherits is taken at its first request, and
/// nothing C answers afterwards is served in P. Where C's request was
/// ended unanswered, a later request on C asks again.
#[test]
fn edit_made_while_the_parent_is_still_evaluating_never_inherits_a_stale_answer() {
    for when in [
        FirstOnP::WhileUnanswered,
        FirstOnP::AfterRest,
        FirstOnP::AfterEnd,
    ] {
        let watch = toy::Watch::default();
        let (mut core, keeper) = toy::gated(with_box().debug_mode(), &watch);
        let area = toy::below("R", &["area"]);
        let c = core.snapshot(area_over_a_held_shape(10));
        let on_c = core.evaluate(&c, toy::demand([&area]), Budget::unlimited());
        assert_eq!(core.turn(), Turn::SectionsRunning(1), "{when:?}");
        keeper.entered();
        let p = edited(&c, [toy::named("w", 12_i64)]);

        let (on_c, on_p) = first_on_p(&mut core, keeper, (on_c, &p), &area, when);
        let on_c = on_c.unwrap_or_else(|| {
            let again = core.evaluate(&c, toy::demand([&area]), Budget::unlimited());
            core.run();
            again
        });
        let events = core.take_events();
        let area_in_c = told_i64(&events, &on_c, std::slice::from_ref(&area));
        let area_in_p = told_i64(&events, &on_p, std::slice::from_ref(&area));
        core.end(on_c);
        core.end(on_p);
        core.drain();

        let disagreed = disagreements(&events);
        assert!(disagreed.is_empty(), "{when:?}: {disagreed:?}");
        assert_eq!(area_in_c, [100], "{when:?}: C");
        assert_eq!(area_in_p, [120], "{when:?}: P");
        let area = std::slice::from_ref(&area);
        let (fresh_c, _) = fresh_on_kernel(with_box(), area_over_a_held_shape(10), area);
        let (fresh_p, _) = fresh_on_kernel(with_box(), area_over_a_held_shape(12), area);
        assert_eq!(area_in_c, fresh_c, "{when:?}: C");
        assert_eq!(area_in_p, fresh_p, "{when:?}: P");
    }
}

/// Reads the box at "shape" and measures it in a section on the toy
/// kernel, then answers 0 whatever the box measured: a variant of the toy
/// measure (PRD 5.4) whose answer an edit to the box leaves as it was.
struct ZeroMeasure;

impl Kind for ZeroMeasure {
    type Out = i64;
    const ID: KindId = KindId("inherited_unfinished.zero_measure");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let shape = match cx.read::<BoxShape>(&Ref::binding("shape")).await {
            Outcome::Value(shape) => shape,
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
            Outcome::Absent => return Produced::Deterministic(Outcome::Absent),
        };
        cx.exclusive(move |kernel: &mut ToyKernel, _| kernel.measure(shape.handle.0))
            .await;
        Produced::Deterministic(Outcome::of(0_i64))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A zero measure of the box `shape` names.
fn zero_measure(shape: Binding) -> Declaration {
    Declaration::new(ZeroMeasure::ID).bind("shape", shape)
}

/// A shape whose side is the sibling `side`.
fn shape_of(side: &str) -> Declaration {
    Declaration::new(Shape::ID).bind("side", toy::sibling(&[side]))
}

/// The toy kinds, scopes, the zero measure and the toy choose.
fn kinds() -> Builder {
    with_box()
        .kind::<ZeroMeasure>()
        .and_then(|builder| builder.kind::<toy::Choose>())
        .expect("the kinds of this module have ids of their own")
}

/// Every kind `kinds` registers, so that the bodies a session sets aside
/// are read whatever their kind.
const EVERY_KIND: [KindId; 6] = [
    toy::Cell::ID,
    Shape::ID,
    toy::Measure::ID,
    Scope::ID,
    ZeroMeasure::ID,
    toy::Choose::ID,
];

/// `count` terms of the input `name`, which a cell sums to count times it.
fn times(name: &str, count: usize) -> impl Iterator<Item = Binding> {
    (0..count).map(move |_| toy::input(name))
}

/// Model (1) of the catalogue: R's members: s, a shape of side h; m, the
/// zero measure of s; x = a * 10 + m, ten terms of a and one of m; and
/// y = b * 10, ten terms of b.
fn held_walk(a: i64, b: i64, h: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("a", a), toy::named("b", b), toy::named("h", h)];
    let x = times("a", 10).chain([toy::sibling(&["m"])]);
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("s", toy::shape("h")),
            ("m", zero_measure(toy::sibling(&["s"]))),
            ("x", toy::cell_over(x)),
            ("y", toy::cell_over(times("b", 10))),
        ]),
    ));
    inputs
}

/// Whether the request on S1 stays live until S2's is answered, or is
/// ended once S2's first request is made, so that every path resolved
/// after that is resolved for S2.
#[derive(Debug, Clone, Copy, PartialEq)]
enum S1Request {
    LiveThroughout,
    EndedAfterS2sFirst,
}

/// Model (1): S0 at rest, live; S1 = S0.edit(a := 2, h := 2), whose walk
/// waits on s's new section, held, with x not yet confirmed; S2 =
/// S1.edit(b := 2), its first request made while S1's is live. S2's
/// answers; where S1's request was ended once S2's first was made, the
/// paths resolved for S2 and the bodies set aside from S2's first request
/// on; and the events.
fn s2_after_a_held_walk(s1_request: S1Request) -> (Vec<i64>, Option<(u64, u64)>, Vec<Event>) {
    let watch = toy::Watch::default();
    let (mut core, keeper) = toy::gated(kinds().debug_mode(), &watch);
    let paths = [toy::below("R", &["x"]), toy::below("R", &["y"])];
    let s0 = core.snapshot(held_walk(1, 1, 1));
    let on_s0 = core.evaluate(&s0, toy::demand(&paths), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    core.run();

    let s1 = edited(&s0, [toy::named("a", 2_i64), toy::named("h", 2_i64)]);
    let on_s1 = core.evaluate(&s1, toy::demand(&paths), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "S1's walk waits on s"
    );
    keeper.entered();

    let before = core.counters().paths_resolved();
    let set_aside_before = Work::of(&core, &EVERY_KIND);
    let s2 = edited(&s1, [toy::named("b", 2_i64)]);
    let on_s2 = core.evaluate(&s2, toy::demand(&paths), Budget::unlimited());
    let on_s1 = match s1_request {
        S1Request::LiveThroughout => Some(on_s1),
        S1Request::EndedAfterS2sFirst => {
            core.end(on_s1);
            None
        }
    };
    drop(keeper);
    core.run();
    let set_aside = Work::of(&core, &EVERY_KIND).since(&set_aside_before);
    let resolved_for_s2 = core.counters().paths_resolved() - before;
    let resolved = (on_s1.is_none()).then_some((resolved_for_s2, set_aside.set_aside()));
    let events = core.take_events();
    let told = told_i64(&events, &on_s2, &paths);
    for request in [Some(on_s0), on_s1, Some(on_s2)].into_iter().flatten() {
        core.end(request);
    }
    core.drain();
    (told, resolved, events)
}

/// Model (2) of the catalogue: R's members: n = g * 2, two terms of g;
/// and r = if f then n else 0.
fn reader_of_n(f: bool, g: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("f", f), toy::named("g", g)];
    let r = toy::choose(toy::input("f"), toy::sibling(&["n"]), toy::constant(0));
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("n", toy::cell(&["g", "g"])), ("r", r)]),
    ));
    inputs
}

/// When the second request on S, demanding n, is made.
#[derive(Debug, Clone, Copy)]
enum SecondOnS {
    BeforeAnyTurn,
    AfterRest,
}

/// Model (2): P evaluates {r}, left live; S = P.edit(f := false, g := 5)
/// evaluates {r}, and a second request on S demands {n}, made as `when`
/// says. The answers at r and at n, and the events.
fn r_then_n(when: SecondOnS) -> (Vec<i64>, Vec<i64>, Vec<Event>) {
    let mut core = kinds().debug_mode().build();
    let (r, n) = ([toy::below("R", &["r"])], [toy::below("R", &["n"])]);
    let p = core.snapshot(reader_of_n(true, 1));
    let (on_p, mut events) = toy::evaluate_to_idle(&mut core, &p, &[&r[0]]);
    let s = edited(&p, [toy::named("f", false), toy::named("g", 5_i64)]);
    let first = core.evaluate(&s, toy::demand(&r), Budget::unlimited());
    if let SecondOnS::AfterRest = when {
        assert_eq!(core.turn(), Turn::Idle);
    }
    let second = core.evaluate(&s, toy::demand(&n), Budget::unlimited());
    assert_eq!(core.turn(), Turn::Idle);
    events.extend(core.take_events());
    let told = (
        told_i64(&events, &first, &r),
        told_i64(&events, &second, &n),
    );
    for request in [on_p, first, second] {
        core.end(request);
    }
    (told.0, told.1, events)
}

/// The catalogue's two models (leaf ξ₁). (1) S2 is edited from S1 while
/// S1's walk waits on s's held section, x not yet confirmed there: x is
/// confirmed again in S2 before it is served, and S2 inherited, resolving
/// fewer paths than a fresh core once the one path resolved a second time
/// is set apart: a node that waited, its cheap part having reached a
/// costly step no demanded path waited on, and was then wanted, is
/// resolved again (contract 4.4). The catalogue's "y is answered" after
/// S1's one turn is not asserted: a walk confirms the entries it did not
/// make dirty only at its end. (2) r, whose earlier read f changed, leaves
/// n, which a second request on S then demands, before any turn on S and
/// once S's first request is at rest.
#[test]
fn entry_inherited_from_an_unfinished_walk_is_reconfirmed_before_it_is_served() {
    let paths = [toy::below("R", &["x"]), toy::below("R", &["y"])];
    let (fresh, fresh_resolved) = fresh_on_kernel(kinds(), held_walk(2, 2, 2), &paths);
    assert_eq!(fresh, [20, 20]);
    for s1_request in [S1Request::LiveThroughout, S1Request::EndedAfterS2sFirst] {
        let (told, resolved, events) = s2_after_a_held_walk(s1_request);
        let disagreed = disagreements(&events);
        assert!(disagreed.is_empty(), "{s1_request:?}: {disagreed:?}");
        assert_eq!(told, fresh, "{s1_request:?}: x and y in S2");
        if let Some((resolved, set_aside)) = resolved {
            assert!(
                set_aside <= 1,
                "{s1_request:?}: at most one body waits for a demanded path and is then \
                 wanted: {set_aside}"
            );
            let resolved_again = set_aside;
            assert!(
                resolved - resolved_again < fresh_resolved,
                "S2 resolved {resolved} paths, {resolved_again} of them a second time, a fresh \
                 core {fresh_resolved}: it inherited from S1"
            );
        }
    }

    let (r, n) = ([toy::below("R", &["r"])], [toy::below("R", &["n"])]);
    let s_inputs = reader_of_n(false, 5);
    let (fresh_r, fresh_n) = (
        fresh_i64(kinds(), s_inputs.clone(), &r),
        fresh_i64(kinds(), s_inputs, &n),
    );
    assert_eq!(
        (fresh_r.as_slice(), fresh_n.as_slice()),
        ([0].as_slice(), [10].as_slice())
    );
    for when in [SecondOnS::BeforeAnyTurn, SecondOnS::AfterRest] {
        let (told_r, told_n, events) = r_then_n(when);
        let disagreed = disagreements(&events);
        assert!(disagreed.is_empty(), "{when:?}: {disagreed:?}");
        assert_eq!(told_r, fresh_r, "{when:?}: r");
        assert_eq!(told_n, fresh_n, "{when:?}: n");
    }
}

/// R's members: x = a; side_cell = side; s, a shape of side side_cell, so
/// it lies above x in the walk's order; m, the zero measure of s; and
/// r = x + m, which reads x first.
fn reader_of_a_re_answered_node(a: i64, side: i64) -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("a", a), toy::named("side", side)];
    let r = toy::cell_over([toy::sibling(&["x"]), toy::sibling(&["m"])]);
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("x", toy::cell(&["a"])),
            ("side_cell", toy::cell(&["side"])),
            ("s", shape_of("side_cell")),
            ("m", zero_measure(toy::sibling(&["s"]))),
            ("r", r),
        ]),
    ));
    inputs
}

/// What `s1_s_walk_held_after_answering_x_again` leaves: the core and its
/// keeper, the requests on S0 and S1, S1, and the events taken so far.
struct HeldAfterX {
    core: Core,
    keeper: GateKeeper,
    on_s0: Request,
    on_s1: Request,
    s1: Snapshot,
    events: Vec<Event>,
}

/// S0 = (a := 1, side := 1) on `reader_of_a_re_answered_node`, its request
/// on r at rest, live; S1 = S0.edit(a := 2, side := 2), its first request
/// on r and x made. After one turn S1's walk has answered x again, with
/// another content, told to that request, and waits on s's held section;
/// r, which reads x and then m, is still to be checked.
fn s1_s_walk_held_after_answering_x_again() -> HeldAfterX {
    let watch = toy::Watch::default();
    let (mut core, keeper) = toy::gated(kinds().debug_mode(), &watch);
    let (r, x) = (toy::below("R", &["r"]), toy::below("R", &["x"]));
    let s0 = core.snapshot(reader_of_a_re_answered_node(1, 1));
    let on_s0 = core.evaluate(&s0, toy::demand([&r]), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    core.run();
    let s1 = edited(&s0, [toy::named("a", 2_i64), toy::named("side", 2_i64)]);
    let on_s1 = core.evaluate(&s1, toy::demand([&r, &x]), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "S1's walk waits on s"
    );
    keeper.entered();
    let events = core.take_events();
    assert_eq!(
        told_i64(&events, &on_s1, &[x]),
        [2],
        "S1's walk answered x again before it waits on s"
    );
    HeldAfterX {
        core,
        keeper,
        on_s0,
        on_s1,
        s1,
        events,
    }
}

/// S1's walk has answered x again, with another content, while r, which
/// read x, is still to be checked, and the walk waits on s's held section
/// (`s1_s_walk_held_after_answering_x_again`). S2 = S1.edit(c := 1), c
/// read by nothing r reads. In S2, x is S1's new entry, whose re-check
/// finds nothing changed, so r is reached only from what S1's walk still
/// had to check (contract 4.4, second and third bullets).
#[test]
fn an_answer_the_parent_s_walk_changed_reaches_its_unconfirmed_reader() {
    let HeldAfterX {
        mut core,
        keeper,
        on_s0,
        on_s1,
        s1,
        mut events,
    } = s1_s_walk_held_after_answering_x_again();
    let r = [toy::below("R", &["r"])];
    let s2 = edited(&s1, [toy::named("c", 1_i64)]);
    let on_s2 = core.evaluate(&s2, toy::demand(&r), Budget::unlimited());
    drop(keeper);
    core.run();
    events.extend(core.take_events());
    let told = told_i64(&events, &on_s2, &r);
    for request in [on_s0, on_s1, on_s2] {
        core.end(request);
    }
    core.drain();

    let disagreed = disagreements(&events);
    assert!(disagreed.is_empty(), "{disagreed:?}");
    let mut s2_inputs = reader_of_a_re_answered_node(2, 2);
    s2_inputs.push(toy::named("c", 1_i64));
    let (fresh, _) = fresh_on_kernel(kinds(), s2_inputs, &r);
    assert_eq!(fresh, [2]);
    assert_eq!(told, fresh, "r in S2");
}

/// R's members: x, a cell over a; z, a cell over c; side_cell, a cell
/// over side; and s, a shape of side side_cell.
fn cells_and_a_shape() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("a", 1_i64),
        toy::named("c", 3_i64),
        toy::named("side", 1_i64),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            ("x", toy::cell(&["a"])),
            ("z", toy::cell(&["c"])),
            ("side_cell", toy::cell(&["side"])),
            ("s", shape_of("side_cell")),
        ]),
    ));
    inputs
}

/// S1 = S0.edit(a := 2, side := 2): after one turn its walk has answered
/// x again, told to S1's request, and waits on s's held section. That
/// request then ends, and the walk, with no live request on S1, pauses:
/// what it had answered again stays in S1's index, and what it had still
/// to check leaves it with the demand that kept it (contract 4.4). A
/// second request on S1 is made, and S2 = S1.edit(b := 3), its first
/// request made while that one is live, inherits from S1: x is confirmed,
/// not resolved again. S1's second request is ended once S2's first is
/// made, so that every path resolved after that is resolved for S2.
#[test]
fn a_snapshot_whose_confirmation_paused_can_still_be_inherited_from() {
    let watch = toy::Watch::default();
    let (mut core, keeper) = toy::gated(kinds().debug_mode(), &watch);
    let paths = [toy::below("R", &["x"]), toy::below("R", &["z"])];
    let with_s = [paths[0].clone(), paths[1].clone(), toy::below("R", &["s"])];
    let s0 = core.snapshot(cells_and_a_shape());
    let on_s0 = core.evaluate(&s0, toy::demand(&with_s), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    core.run();
    let s1 = edited(&s0, [toy::named("a", 2_i64), toy::named("side", 2_i64)]);
    let first_on_s1 = core.evaluate(&s1, toy::demand(&with_s), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "S1's walk waits on s"
    );
    keeper.entered();
    let mut events = core.take_events();
    assert_eq!(
        told_i64(&events, &first_on_s1, &paths[..1]),
        [2],
        "S1's walk answered x again before it waits on s"
    );
    core.end(first_on_s1);
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "with no request on S1, only s's held section runs"
    );
    let second_on_s1 = core.evaluate(&s1, toy::demand(&paths), Budget::unlimited());

    let before = core.counters().paths_resolved();
    let s2 = edited(&s1, [toy::named("b", 3_i64)]);
    let on_s2 = core.evaluate(&s2, toy::demand(&paths), Budget::unlimited());
    core.end(second_on_s1);
    drop(keeper);
    core.run();
    let resolved = core.counters().paths_resolved() - before;
    events.extend(core.take_events());
    let told = told_i64(&events, &on_s2, &paths);
    core.end(on_s0);
    core.end(on_s2);
    core.drain();

    let disagreed = disagreements(&events);
    assert!(disagreed.is_empty(), "{disagreed:?}");
    let changed = [
        toy::named("a", 2_i64),
        toy::named("side", 2_i64),
        toy::named("b", 3_i64),
    ];
    let s2_inputs = with_changed(&cells_and_a_shape(), &changed);
    assert_eq!(told, [2, 3]);
    assert_eq!(told, fresh_i64(kinds(), s2_inputs.clone(), &paths));
    let fresh = toy::fresh_resolved(kinds(), s2_inputs, &paths);
    assert!(
        resolved < fresh,
        "S2 resolved {resolved} paths, a fresh core {fresh}: it inherited from S1"
    );
}

/// S1's walk waits on s's held section, having answered x again
/// (`s1_s_walk_held_after_answering_x_again`). S1's only request then
/// ends, and its walk pauses. A second request on S1, demanding r again,
/// made once s's section has been let through, is answered as a fresh core
/// answers it, with no disagreement.
#[test]
fn a_request_that_comes_again_on_a_snapshot_whose_walk_paused_is_answered_as_a_fresh_core_answers()
{
    let HeldAfterX {
        mut core,
        keeper,
        on_s0,
        on_s1,
        s1,
        mut events,
    } = s1_s_walk_held_after_answering_x_again();
    let r = [toy::below("R", &["r"])];
    core.end(on_s1);
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "with no request on S1, only s's held section runs"
    );
    drop(keeper);
    let second_on_s1 = core.evaluate(&s1, toy::demand(&r), Budget::unlimited());
    core.run();
    events.extend(core.take_events());
    let told = told_i64(&events, &second_on_s1, &r);
    core.end(on_s0);
    core.end(second_on_s1);
    core.drain();

    let disagreed = disagreements(&events);
    assert!(disagreed.is_empty(), "{disagreed:?}");
    let (fresh, _) = fresh_on_kernel(kinds(), reader_of_a_re_answered_node(2, 2), &r);
    assert_eq!(fresh, [2]);
    assert_eq!(told, fresh, "r in S1");
}

/// R's members: p_i, a cell over its own input a_i, for each i below
/// `parts`; side_cell = side; s, a shape of side side_cell; and m, the
/// zero measure of s. With the path of each.
fn parts_beside_a_shape(parts: usize) -> (Vec<(InputKey, Input)>, Vec<Path>) {
    let names: Vec<String> = (0..parts).map(|i| format!("p{i}")).collect();
    let mut inputs: Vec<_> = (0..parts)
        .map(|i| toy::named(&format!("a{i}"), 1_i64))
        .collect();
    inputs.push(toy::named("side", 1_i64));
    let mut members: Vec<(&str, Declaration)> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let own = toy::input(&format!("a{i}"));
            (name.as_str(), toy::cell_over([own]))
        })
        .collect();
    members.push(("side_cell", toy::cell(&["side"])));
    members.push(("s", shape_of("side_cell")));
    members.push(("m", zero_measure(toy::sibling(&["s"]))));
    let paths = members
        .iter()
        .map(|(name, _)| toy::below("R", &[*name]))
        .collect();
    inputs.extend(toy::root_scope("R", toy::members(members)));
    (inputs, paths)
}

/// The work of S2's first request on `parts_beside_a_shape(parts)`, all
/// demanded throughout: S0 at rest, live; S1 = S0.edit(side := 2,
/// a0 := 7), whose walk waits on s's held section after one turn; S2 =
/// S1.edit(a1 := 9), evaluated while S1's request is live, which is then
/// ended before the section is let through and S2 is run to rest. The
/// work of S2's evaluate, and then that of the run: ending S1's request
/// between the two lets go of what only it kept in S1's index, the
/// host's cost of ending a request, which is not counted.
fn work_over_an_unfinished_walk(parts: usize) -> [Work; 2] {
    let watch = toy::Watch::default();
    let (mut core, keeper) = toy::gated(kinds(), &watch);
    let (inputs, paths) = parts_beside_a_shape(parts);
    let s0 = core.snapshot(inputs);
    let on_s0 = core.evaluate(&s0, toy::demand(&paths), Budget::unlimited());
    assert_eq!(core.turn(), Turn::SectionsRunning(1));
    keeper.let_one_through();
    core.run();
    let s1 = edited(&s0, [toy::named("side", 2_i64), toy::named("a0", 7_i64)]);
    let on_s1 = core.evaluate(&s1, toy::demand(&paths), Budget::unlimited());
    assert_eq!(
        core.turn(),
        Turn::SectionsRunning(1),
        "S1's walk waits on s"
    );
    keeper.entered();

    let kinds = [toy::Cell::ID, Scope::ID, Shape::ID, ZeroMeasure::ID];
    let before = Work::of(&core, &kinds);
    let s2 = edited(&s1, [toy::named("a1", 9_i64)]);
    let on_s2 = core.evaluate(&s2, toy::demand(&paths), Budget::unlimited());
    let evaluated = Work::of(&core, &kinds);
    core.end(on_s1);
    let ended = Work::of(&core, &kinds);
    drop(keeper);
    core.run();
    let work = [
        evaluated.since(&before),
        Work::of(&core, &kinds).since(&ended),
    ];
    let told = toy::answers(&core.take_events(), on_s2.id());
    assert_eq!(
        told.len(),
        paths.len(),
        "S2 is told every path at N = {parts}"
    );
    core.end(on_s0);
    core.end(on_s2);
    core.drain();
    work
}

/// G1 while edits outrun evaluation (contract 11, 4.4): an edit made while
/// the confirmation of the snapshot it is edited from is unfinished costs
/// work that does not grow with N.
#[test]
fn an_edit_while_the_parent_s_confirmation_is_unfinished_costs_work_independent_of_n() {
    let works: Vec<[Work; 2]> = SIZES
        .iter()
        .map(|parts| work_over_an_unfinished_walk(*parts))
        .collect();
    for (at, window) in ["S2's evaluate", "the run"].into_iter().enumerate() {
        let works: Vec<Work> = works.iter().map(|work| work[at].clone()).collect();
        let what = |part: &str| format!("{part} in {window}");
        assert_same_at_every_size(&SIZES, &works, Work::runs, &what("body runs"));
        let lookups = |work: &Work| work.lookups;
        assert_same_at_every_size(&SIZES, &works, lookups, &what("store lookups"));
        let touched = |work: &Work| work.touched;
        assert_same_at_every_size(&SIZES, &works, touched, &what("index entries touched"));
    }
}
