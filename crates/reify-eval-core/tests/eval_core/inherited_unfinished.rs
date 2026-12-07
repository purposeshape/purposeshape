//! Inheriting from a snapshot whose work was unfinished (contract 4.4,
//! third bullet; PRD 12.2, leaf ξ₁). A new snapshot inherits what is kept,
//! at its first request, on the snapshot it was edited from, whether or not
//! a live request there has been answered in full, and nothing that
//! snapshot answers afterwards. Each test pins the answers a fresh core
//! gives; a test of inheritance shows it by resolving fewer paths than a
//! fresh core does, since an inherited entry that is confirmed is not
//! resolved again.

use reify_eval_core::{
    Binding, Budget, Builder, Core, Event, Input, InputKey, Path, Request, Snapshot, Turn,
};

use crate::toy::{self, GateKeeper, Scope, edited, fresh_i64, told_i64, with_changed};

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

/// The i64 answers a fresh core built by `builder`, on an ungated toy
/// kernel, gives at `paths` on a snapshot of `inputs`, and how many paths
/// it resolved.
fn fresh_on_kernel(
    builder: Builder,
    inputs: Vec<(InputKey, Input)>,
    paths: &[Path],
) -> (Vec<i64>, u64) {
    let mut fresh = toy::ungated(builder, &toy::Watch::default());
    let snapshot = fresh.snapshot(inputs);
    let request = fresh.evaluate(&snapshot, toy::demand(paths), Budget::unlimited());
    fresh.run();
    let told = told_i64(&fresh.take_events(), &request, paths);
    fresh.end(request);
    fresh.drain();
    (told, fresh.counters().paths_resolved())
}

/// Every disagreement the debug mode found among `events`.
fn disagreements(events: &[Event]) -> Vec<&Event> {
    let disagreed = |event: &&Event| matches!(event, Event::Disagreed { .. });
    events.iter().filter(disagreed).collect()
}

/// R's members: s, a shape of side "side", 0; k, a measure of s, which
/// answers 0; and area = w * 10 + k, a cell of ten terms of the input w
/// and one of k.
fn area_over_a_held_shape(w: i64) -> Vec<(InputKey, Input)> {
    let mut terms: Vec<Binding> = (0..10).map(|_| toy::input("w")).collect();
    terms.push(toy::sibling(&["k"]));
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
