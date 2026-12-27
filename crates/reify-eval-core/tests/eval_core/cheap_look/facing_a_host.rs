//! Facing a host: scenarios 7 to 11 of the PRD's section 10. What the
//! host does while entries wait for a demanded path: it ends a request,
//! replaces a demand, opens a newer snapshot, or bounds a request's paths.

use reify_eval_core::{Budget, Core, Event, Input, InputKey, Kind, Request, RequestError, Turn};

use super::{
    branch_over_a_shape, edit_under_r, last_told, leaving_the_shape, m2, r, run_through,
    two_branches_change, two_branches_edited, two_branches_fresh,
};
use crate::toy::{self, Filed, Measure, Shape, Watch, Work};

/// Takes one turn, which must leave exactly one section held at the gate:
/// the box a demanded path waits on, and no other. The work since
/// `before`, which counted the kinds of `super::COUNTED`.
fn held_with_one_section(core: &mut Core, before: &Work) -> Work {
    assert_eq!(core.turn(), Turn::SectionsRunning(1), "one box is held");
    let work = Work::of(core, &super::COUNTED).since(before);
    assert_eq!(work.sections, 1, "one section has started: {work:?}");
    work
}

/// Scenario 7, two requests on one snapshot, of which one ends while a
/// node it pulled is past its costly step. Request A asks the edited
/// snapshot for c and p, so that the branch over box2 is inherited under
/// p; request B asks for m2 alone. box2's section starts for B, which
/// wants m2, and is held at the gate when B ends. From then on no
/// demanded path waits on box2: its body is dropped and its section told
/// it is cancelled, and no section and no costly body starts for the walk
/// after. A's answers are a fresh core's. box2's first body was the walk's
/// turn, set aside at its section before B's demand reached it; B's demand
/// then starts it again, a cheap part run twice, the host having taken no
/// demand away yet. The body B's end drops is work a request started and
/// stopped needing, which neither counter counts (Q7).
#[test]
fn a_request_that_ends_past_a_costly_step_leaves_no_costly_work_for_the_walk() {
    let watch = Watch::default();
    let (mut core, keeper, first, s2) = two_branches_edited(&watch);
    let before = Work::of(&core, &super::COUNTED);
    let kept = [r("c"), r("p")];
    let a = core.evaluate(&s2, toy::demand(&kept), Budget::unlimited());
    let b = core.evaluate(&s2, toy::demand([&m2()]), Budget::unlimited());
    held_with_one_section(&mut core, &before);
    let mut events = core.take_events();
    let at_the_end = Work::of(&core, &super::COUNTED);
    core.end(b);
    events.extend(run_through(&mut core, &keeper, 6));
    let told_a = toy::told_i64(&events, &a, &kept);
    let fresh = two_branches_fresh(&[&two_branches_change()], &kept);
    let after = Work::of(&core, &super::COUNTED).since(&at_the_end);
    let whole = Work::of(&core, &super::COUNTED).since(&before);
    core.end(first);
    core.end(a);
    core.drain();
    assert_eq!(told_a, fresh);
    super::cheap_parts(&whole, 1, 0, 1, "scenario 7");
    assert_eq!(after.sections, 0, "no section after B ends: {after:?}");
    let costly = after.runs_of(Shape::ID) + after.runs_of(Measure::ID);
    assert_eq!(costly, 0, "no costly body starts after B ends: {after:?}");
    assert!(
        watch.saw_cancelled(),
        "the held section is told it is cancelled"
    );
}

/// Scenario 8, a demand replaced while entries wait. The edited snapshot
/// is asked for top, c and p. With box's section held at the gate for
/// top, and box2, under the branch p leaves, waiting, the demand is
/// narrowed to c and p, restored to top, c and p, then widened to those
/// and m2, the path under the branch that waited. Every answer is a fresh
/// core's, and no section starts while no demanded path waits on a box.
/// box's first body, the walk's turn, is set aside at its section and run
/// twice when top comes for it. box2's cheap part, set aside, and x's, run
/// to its end, are cheap parts nobody came for: the walk ends while the
/// demand is narrowed, which settles them, before top and m2 are asked for
/// again.
#[test]
fn a_demand_replaced_while_entries_wait_is_answered_as_fresh() {
    let watch = Watch::default();
    let (mut core, keeper, first, s2) = two_branches_edited(&watch);
    let before = Work::of(&core, &super::COUNTED);
    let paths = [r("top"), r("c"), r("p")];
    let second = core.evaluate(&s2, toy::demand(&paths), Budget::unlimited());
    held_with_one_section(&mut core, &before);
    let mut events = core.take_events();
    core.replace_demand(&second, toy::demand(&[r("c"), r("p")]));
    let narrowed = Work::of(&core, &super::COUNTED);
    events.extend(run_through(&mut core, &keeper, 6));
    let while_narrowed = Work::of(&core, &super::COUNTED).since(&narrowed);
    core.replace_demand(&second, toy::demand(&paths));
    events.extend(run_through(&mut core, &keeper, 6));
    let all = [r("top"), r("c"), r("p"), m2()];
    core.replace_demand(&second, toy::demand(&all));
    events.extend(run_through(&mut core, &keeper, 6));
    let told_all = last_told(&events, &second, &all);
    let fresh = two_branches_fresh(&[&two_branches_change()], &all);
    let whole = Work::of(&core, &super::COUNTED).since(&before);
    super::cheap_parts(&whole, 1, 2, 2, "scenario 8");
    core.end(first);
    core.end(second);
    core.drain();
    assert_eq!(told_all, fresh);
    let w = &while_narrowed;
    assert_eq!(w.sections, 0, "no section while narrowed: {w:?}");
    assert_eq!(
        w.runs_of(Measure::ID),
        0,
        "no measure while narrowed: {w:?}"
    );
}

/// Scenario 9, a walk taken over from an unfinished one. The edited
/// snapshot is asked for top, c and p. Its walk is left with box's section
/// held at the gate for top, with box2, which no demanded path waits on,
/// waiting, and with m2 and p not decided yet. A third snapshot edited
/// from it changes a and turns p back to the branch over box2, and asks
/// for the same three: its walk takes over the entries that waited, as
/// changed again, and this time a demanded path comes for them. Both
/// snapshots' answers are a fresh core's. Each snapshot keeps its own
/// record: box runs its cheap part twice on the second snapshot, as in
/// scenario 8, and box2 on the third, where p comes for it; box2's cheap
/// part on the second is one nobody came for.
#[test]
fn a_walk_taken_over_with_entries_that_wait_is_answered_as_fresh() {
    let watch = Watch::default();
    let (mut core, keeper, first, s2) = two_branches_edited(&watch);
    let before = Work::of(&core, &super::COUNTED);
    let paths = [r("top"), r("c"), r("p")];
    let second = core.evaluate(&s2, toy::demand(&paths), Budget::unlimited());
    held_with_one_section(&mut core, &before);
    let mut events = core.take_events();
    let third_change = vec![toy::named("a", 7_i64), toy::named("d", 0_i64)];
    let s3 = toy::edited(&s2, third_change.clone());
    let third = core.evaluate(&s3, toy::demand(&paths), Budget::unlimited());
    events.extend(run_through(&mut core, &keeper, 6));
    let told_second = toy::told_i64(&events, &second, &paths);
    let told_third = toy::told_i64(&events, &third, &paths);
    let fresh_second = two_branches_fresh(&[&two_branches_change()], &paths);
    let fresh_third = two_branches_fresh(&[&two_branches_change(), &third_change], &paths);
    let whole = Work::of(&core, &super::COUNTED).since(&before);
    super::cheap_parts(&whole, 2, 1, 3, "scenario 9");
    core.end(first);
    core.end(second);
    core.end(third);
    core.drain();
    assert_eq!(told_second, fresh_second, "the snapshot taken over from");
    assert_eq!(told_third, fresh_third, "the snapshot that took over");
}

/// A new snapshot's first request reports nothing to either cheap-part
/// counter, in whichever way it works out what stays (contract 4.4, task
/// #12070): no walk is on the new snapshot before it, so no record is. The
/// source S is scenario 9's edited snapshot, asked for top, c and p and
/// left with box held at the gate for top and box2 waiting on its walk,
/// unsettled. Siblings edited from S (a := 9) each open a first request and
/// end it at once, so that no turn takes S's walk on, demanding in turn:
/// c, which races and collects the smaller part, whose result S
/// remembers; top, c and p, which covers S's demand and takes S's kept set
/// whole, twice; c again, which takes the remembered result; and top and
/// c, which races and removes the smaller part (the sequences of
/// narrowing.rs (1) and (3)). Across each opening, neither counter moves.
#[test]
fn a_first_request_reports_nothing_to_the_cheap_part_counters_whatever_way_it_takes() {
    let watch = Watch::default();
    let (mut core, keeper, first, s2) = two_branches_edited(&watch);
    let before = Work::of(&core, &super::COUNTED);
    let paths = [r("top"), r("c"), r("p")];
    let second = core.evaluate(&s2, toy::demand(&paths), Budget::unlimited());
    held_with_one_section(&mut core, &before);
    core.take_events();
    let waits = Work::of(&core, &super::COUNTED).since(&before);
    assert_eq!(waits.set_aside_of(Shape::ID), 2, "box2 waits: {waits:?}");
    let firsts: [&[_]; 5] = [&[r("c")], &paths, &paths, &[r("c")], &[r("top"), r("c")]];
    for demand in firsts {
        let sibling = toy::edited(&s2, [toy::named("a", 9_i64)]);
        let opened = Work::of(&core, &super::COUNTED);
        let request = core.evaluate(&sibling, toy::demand(demand), Budget::unlimited());
        core.end(request);
        let work = Work::of(&core, &super::COUNTED).since(&opened);
        let at = format!("a first request for {demand:?}");
        super::cheap_parts(&work, 0, 0, 0, &at);
    }
    run_through(&mut core, &keeper, 6);
    core.end(first);
    core.end(second);
    core.drain();
}

/// Whether `events` end a request because its paths budget ran out.
fn ended_on_its_budget(events: &[Event]) -> bool {
    events.iter().any(|event| {
        matches!(
            event,
            Event::Ended {
                error: RequestError::PathsBudgetExhausted { .. },
                ..
            }
        )
    })
}

/// The least paths budget under which the edited snapshot's request for r
/// is answered, on the session of `edit_under_r`, searched upward from 1
/// to `most`.
fn least_budget(inputs: &[(InputKey, Input)], change: &[(InputKey, Input)], most: u64) -> u64 {
    (1..=most)
        .find(|paths| {
            let edited = edit_under_r(super::builder, inputs, change, Budget::paths(*paths));
            !ended_on_its_budget(&edited.events)
        })
        .unwrap_or_else(|| panic!("no budget up to {most} paths answers r"))
}

/// Scenario 10, budgets. B1: a path resolved for a node no demanded path
/// waits on counts against no request. Where r leaves the branch over a
/// shape, the request is charged for r and for arms/[1], the two paths on
/// its demanded path; the cheap parts of the nodes the edit changed
/// resolve paths and charge nobody. So a budget of two paths answers r as
/// a fresh core does, though more than two paths are resolved for the
/// snapshot, and a budget of one ends the request. B2: a request that
/// comes for a waiting node is charged for its second resolution. Where r
/// stays, the shape's cheap part resolves its path for nobody, and when r
/// comes for it down the chain its path is resolved again, charged to the
/// request: every path resolved but that first one is charged, so the
/// least budget that answers r is one less than the paths resolved.
#[test]
fn a_cheap_part_is_charged_to_no_request_and_a_second_resolution_is() {
    let inputs = branch_over_a_shape(3);
    let leaves = edit_under_r(
        super::builder,
        &inputs,
        &leaving_the_shape(),
        Budget::paths(2),
    );
    assert!(
        !ended_on_its_budget(&leaves.events),
        "B1: two paths answer r"
    );
    assert_eq!(leaves.told, leaves.fresh, "B1");
    super::cheap_parts(&leaves.work, 0, 1, 1, "B1");
    let resolved = leaves.work.resolved;
    assert!(
        resolved > 2,
        "B1: more than two paths resolved: {:?}",
        leaves.work
    );
    let short = edit_under_r(
        super::builder,
        &inputs,
        &leaving_the_shape(),
        Budget::paths(1),
    );
    assert!(
        ended_on_its_budget(&short.events),
        "B1: one path ends the request"
    );
    let stays = [toy::named("side", 3_i64)];
    let unbounded = edit_under_r(super::builder, &inputs, &stays, Budget::unlimited());
    super::cheap_parts(&unbounded.work, 1, 0, 1, "B2");
    let resolved = unbounded.work.resolved;
    let least = least_budget(&inputs, &stays, resolved);
    assert_eq!(
        least,
        resolved - 1,
        "B2: every path resolved but the shape's first is charged: {:?}",
        unbounded.work
    );
}

/// The member s1 and s2 of R, each a shape of the side the input side
/// holds, side = 1: the family "two shapes of one side" of the
/// snapshot-function check.
fn two_shapes_of_one_side() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![toy::named("side", 1_i64)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([("s1", toy::shape("side")), ("s2", toy::shape("side"))]),
    ));
    inputs
}

/// Scenario 11, case A of the cheap-look report (D5): a budget ends a
/// snapshot's last request while the walk works. Snapshot 1 is asked for
/// s2 and left live; snapshot 2 sets side := 2 and asks for s1 and s2
/// under a paths budget of 1, which the turn spends. The one box of side
/// 2 is made by the section started for s1 while the request was live; it
/// runs with no body waiting, and what it made is not filed. Once the
/// request has ended no section starts and no shape body completes, so no
/// shape result is filed for snapshot 2. What remains, until task #11941
/// lands its part 5 (`Executor::unwanted` resting on the rule's test): s2's
/// path is resolved and two store lookups made after the request ended,
/// and s2's cheap part starts and stops at its section; with the path and
/// the lookup done while the request was live, two paths and four lookups
/// in all. Neither counter counts that cheap part: it starts while the
/// walk is paused, so no confirmation started it, and once the snapshot
/// is let go nothing else is left to settle.
#[test]
fn a_budget_that_ends_the_last_request_while_the_walk_works_leaves_no_costly_work() {
    let watch = Watch::default();
    let (mut core, _) = super::ungated(super::builder(), &watch);
    let s1 = core.snapshot(two_shapes_of_one_side());
    let first = core.evaluate(&s1, toy::demand(&[r("s2")]), Budget::unlimited());
    core.run();
    core.take_events();
    let before = Work::of(&core, &super::COUNTED);
    let filed = Filed::in_store(&core);
    let s2 = toy::edited(&s1, [toy::named("side", 2_i64)]);
    let both = [r("s1"), r("s2")];
    let second = core.evaluate(&s2, toy::demand(&both), Budget::paths(1));
    core.turn();
    core.run();
    let events = core.take_events();
    let work = Work::of(&core, &super::COUNTED).since(&before);
    let shapes_filed = Filed::in_store(&core)
        .of(Shape::ID)
        .saturating_sub(filed.of(Shape::ID));
    assert!(ended_on_its_budget(&events), "the budget ends the request");
    assert_eq!(work.sections, 1, "s1's section alone: {work:?}");
    assert_eq!(watch.sides_in_order(), [1, 2], "one box of side 2");
    assert_eq!(shapes_filed, 0, "no shape filed for snapshot 2: {work:?}");
    assert_eq!(
        work.resolved, 2,
        "what #11941 leaves: one path after the end: {work:?}"
    );
    assert_eq!(
        work.lookups, 4,
        "what #11941 leaves: two lookups after the end: {work:?}"
    );
    stop(&mut core, [first, second]);
    let settled = Work::of(&core, &super::COUNTED).since(&before);
    super::cheap_parts(&settled, 0, 0, 0, "scenario 11");
}

/// Ends each of `requests` and drains `core`.
fn stop(core: &mut Core, requests: impl IntoIterator<Item = Request>) {
    requests.into_iter().for_each(|request| core.end(request));
    core.drain();
}
