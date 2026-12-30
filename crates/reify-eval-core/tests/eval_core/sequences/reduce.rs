//! How a case shrinks: the candidates one step smaller than it, largest
//! reductions first, and a size each candidate strictly lowers. Every
//! candidate still names only snapshots made before each event, and each
//! Replace in it names a request an event before it opened.

use super::case::{Case, HostEvent, Opening, Then};
use super::design::{Bind, Decl, ModelPath, ModelRef, Part, ToyKind, Val, decl};

/// The cases one step smaller than `case`, largest reductions first: an
/// event dropped, with each Replace naming it, a Together made smaller
/// (`smaller_together`), a demanded or replacing
/// path dropped or shortened, a Drive made an
/// Evaluate, a request ended rather than left, an Evaluate's budget
/// dropped, an edit's change dropped, an initial input dropped, then one
/// value made smaller.
pub fn candidates(case: &Case) -> Vec<Case> {
    let mut all: Vec<_> = (0..case.events.len())
        .map(|at| without_event(case, at))
        .collect();
    all.extend(each_event(case, smaller_together));
    all.extend(each_event(case, |event| {
        let Some(paths) = demanded(event) else {
            return Vec::new();
        };
        let dropped = (0..paths.len()).filter(|_| paths.len() > 1).map(|at| {
            let mut fewer = paths.clone();
            fewer.remove(at);
            fewer
        });
        dropped.map(|paths| with_paths(event, paths)).collect()
    }));
    all.extend(each_event(case, |event| {
        let Some(paths) = demanded(event) else {
            return Vec::new();
        };
        let shortened = paths.iter().enumerate().filter_map(|(at, path)| {
            let (parent, _) = path.parent()?;
            let mut shorter = paths.clone();
            shorter[at] = parent;
            Some(shorter)
        });
        shortened.map(|paths| with_paths(event, paths)).collect()
    }));
    all.extend(each_event(case, |event| match event {
        HostEvent::Drive {
            on, paths, then, ..
        } => vec![HostEvent::Evaluate {
            on: *on,
            paths: paths.clone(),
            budget: None,
            then: *then,
        }],
        _ => Vec::new(),
    }));
    all.extend(each_event(case, |event| match event {
        HostEvent::Evaluate {
            on,
            paths,
            budget,
            then: Then::Leave,
        } => vec![HostEvent::Evaluate {
            on: *on,
            paths: paths.clone(),
            budget: *budget,
            then: Then::End,
        }],
        HostEvent::Drive {
            on,
            paths,
            turns,
            then: Then::Leave,
        } => vec![HostEvent::Drive {
            on: *on,
            paths: paths.clone(),
            turns: *turns,
            then: Then::End,
        }],
        _ => Vec::new(),
    }));
    all.extend(each_event(case, |event| match event {
        HostEvent::Evaluate {
            on,
            paths,
            budget: Some(_),
            then,
        } => vec![HostEvent::Evaluate {
            on: *on,
            paths: paths.clone(),
            budget: None,
            then: *then,
        }],
        _ => Vec::new(),
    }));
    all.extend(each_event(case, |event| match event {
        HostEvent::Edit { from, changes } => (0..changes.len())
            .map(|at| {
                let mut fewer = changes.clone();
                fewer.remove(at);
                HostEvent::Edit {
                    from: *from,
                    changes: fewer,
                }
            })
            .collect(),
        _ => Vec::new(),
    }));
    for key in case.inputs.keys() {
        let mut fewer = case.clone();
        fewer.inputs.remove(key);
        all.push(fewer);
    }
    for (key, value) in &case.inputs {
        for smaller in smaller_values(value) {
            let mut candidate = case.clone();
            candidate.inputs.insert(key.clone(), smaller);
            all.push(candidate);
        }
    }
    all.extend(each_event(case, |event| match event {
        HostEvent::Edit { from, changes } => (0..changes.len())
            .flat_map(|at| {
                let value = changes[at].1.iter();
                value.flat_map(smaller_values).map(move |smaller| {
                    let mut changes = changes.clone();
                    changes[at].1 = Some(smaller);
                    HostEvent::Edit {
                        from: *from,
                        changes,
                    }
                })
            })
            .collect(),
        _ => Vec::new(),
    }));
    all
}

/// The events one step smaller than `event`, where it is a Together: either
/// of its requests left out, so that the other is an Evaluate's; then, in
/// either, a demanded path dropped, one shortened, the budget dropped, a
/// path demanded at the lowest priority; and both requests ended rather
/// than left.
fn smaller_together(event: &HostEvent) -> Vec<HostEvent> {
    let HostEvent::Together {
        first,
        second,
        then,
    } = event
    else {
        return Vec::new();
    };
    let alone = |opening: &Opening| HostEvent::Evaluate {
        on: opening.on,
        paths: opening.demanded(),
        budget: opening.budget,
        then: *then,
    };
    let together = |first: &Opening, second: &Opening, then| HostEvent::Together {
        first: first.clone(),
        second: second.clone(),
        then,
    };
    let mut all = vec![alone(first), alone(second)];
    let firsts = smaller_openings(first).into_iter();
    all.extend(firsts.map(|smaller| together(&smaller, second, *then)));
    let seconds = smaller_openings(second).into_iter();
    all.extend(seconds.map(|smaller| together(first, &smaller, *then)));
    if *then == Then::Leave {
        all.push(together(first, second, Then::End));
    }
    all
}

/// `opening` with a path fewer, a path shorter, no budget, or a path at the
/// lowest priority.
fn smaller_openings(opening: &Opening) -> Vec<Opening> {
    let with = |change: &dyn Fn(&mut Opening)| {
        let mut smaller = opening.clone();
        change(&mut smaller);
        smaller
    };
    let paths = || opening.paths.iter().enumerate();
    let mut all = Vec::new();
    if opening.paths.len() > 1 {
        all.extend(paths().map(|(at, _)| {
            with(&|smaller| {
                smaller.paths.remove(at);
            })
        }));
    }
    all.extend(paths().filter_map(|(at, (path, _))| {
        let (parent, _) = path.parent()?;
        Some(with(&|smaller| smaller.paths[at].0 = parent.clone()))
    }));
    if opening.budget.is_some() {
        all.push(with(&|smaller| smaller.budget = None));
    }
    let raised = paths().filter(|(_, (_, priority))| *priority > 0);
    all.extend(raised.map(|(at, _)| with(&|smaller| smaller.paths[at].1 = 0)));
    all
}

/// A measure each candidate of a case strictly lowers: a count of its
/// events, paths, steps, inputs, changes, budgets, raised priorities and
/// bindings, a Together above the two Evaluates it holds, a Drive
/// above an Evaluate, a request left above one ended, any other kind above
/// a cell, and an int by its distance from zero.
pub fn size(case: &Case) -> u64 {
    let inputs: u64 = case
        .inputs
        .values()
        .map(|value| 1 + value_size(value))
        .sum();
    inputs + case.events.iter().map(event_size).sum::<u64>()
}

fn event_size(event: &HostEvent) -> u64 {
    let paths_size =
        |paths: &[ModelPath]| -> u64 { paths.iter().map(|path| 1 + path.steps.len() as u64).sum() };
    let request =
        |paths: &[ModelPath], then: &Then| paths_size(paths) + u64::from(*then == Then::Leave);
    match event {
        HostEvent::Edit { changes, .. } => {
            let change = |value: &Option<Val>| 1 + value.as_ref().map_or(0, value_size);
            1 + changes.iter().map(|(_, value)| change(value)).sum::<u64>()
        }
        HostEvent::Evaluate {
            paths,
            budget,
            then,
            ..
        } => 2 + u64::from(budget.is_some()) + request(paths, then),
        HostEvent::Together {
            first,
            second,
            then,
        } => {
            let opening = |opening: &Opening| {
                let raised = opening.paths.iter().filter(|(_, priority)| *priority > 0);
                let budget = u64::from(opening.budget.is_some());
                2 + budget + paths_size(&opening.demanded()) + raised.count() as u64
            };
            1 + opening(first) + opening(second) + u64::from(*then == Then::Leave)
        }
        HostEvent::Drive { paths, then, .. } => 3 + request(paths, then),
        HostEvent::Replace { paths, .. } => 1 + paths_size(paths),
        HostEvent::Trim => 1,
        HostEvent::Fault { runs } => 1 + u64::from(*runs),
    }
}

fn value_size(value: &Val) -> u64 {
    match value {
        Val::Int(value) => value.unsigned_abs(),
        Val::Bool(value) => u64::from(*value),
        Val::Members(members) => members.values().map(|decl| 1 + decl_size(decl)).sum(),
        Val::Decl(decl) => decl_size(decl),
        Val::Bound(bound) => *bound,
        Val::Calls(sites) => sites
            .iter()
            .map(|site| {
                1 + site.sites.len() as u64 + site.offset.unsigned_abs() + decl_size(&site.callee)
            })
            .sum(),
        Val::Problem(problem) => {
            let part_size = |part: &Part| match part {
                Part::Int(value) => 1 + value.unsigned_abs(),
                Part::Flag(value) => 1 + u64::from(*value),
                Part::Absent | Part::Unassigned => 1,
            };
            let candidates: u64 = problem
                .candidates
                .iter()
                .map(|candidate| 1 + candidate.iter().map(part_size).sum::<u64>())
                .sum();
            candidates + problem.constraints
        }
    }
}

fn decl_size(decl: &Decl) -> u64 {
    let bindings: u64 = decl
        .bindings
        .values()
        .map(|bind| 1 + bind_steps(bind))
        .sum();
    u64::from(decl.kind != ToyKind::Cell) + bindings
}

fn bind_steps(bind: &Bind) -> u64 {
    match bind {
        Bind::Declarer(place) => place.len() as u64,
        Bind::Passed(r) => r.steps.len() as u64,
        Bind::Input(_) => 0,
        Bind::Constant(value) => value_size(value),
    }
}

/// `case` without event `at`. Dropping an Edit drops the snapshot it
/// made: later events on that snapshot act on the one it came from, and
/// later snapshots move down one. Dropping the event that opened a request
/// drops each Replace naming it, and every Replace left names the event it
/// named where that event now stands.
fn without_event(case: &Case, at: usize) -> Case {
    let mut events = case.events.clone();
    if let &HostEvent::Edit { from, .. } = &events[at] {
        let made = 1 + case.events[..at]
            .iter()
            .filter(|event| matches!(event, HostEvent::Edit { .. }))
            .count();
        for event in &mut events[at + 1..] {
            let named = match event {
                HostEvent::Edit { from, .. } => vec![from],
                HostEvent::Evaluate { on, .. } | HostEvent::Drive { on, .. } => vec![on],
                HostEvent::Together { first, second, .. } => vec![&mut first.on, &mut second.on],
                HostEvent::Replace { .. } | HostEvent::Trim | HostEvent::Fault { .. } => continue,
            };
            for named in named {
                if *named == made {
                    *named = from;
                } else if *named > made {
                    *named -= 1;
                }
            }
        }
    }
    Case {
        inputs: case.inputs.clone(),
        events: without_event_and_its_replaces(events, at),
    }
}

/// `events` without event `at` and each Replace naming it, each Replace
/// left renamed to where the event it names now stands.
fn without_event_and_its_replaces(events: Vec<HostEvent>, at: usize) -> Vec<HostEvent> {
    let mut now_at = Vec::with_capacity(events.len());
    let mut kept = Vec::with_capacity(events.len());
    for (index, event) in events.into_iter().enumerate() {
        let names_dropped = matches!(event, HostEvent::Replace { of, .. } if of == at);
        if index == at || names_dropped {
            now_at.push(None);
        } else {
            now_at.push(Some(kept.len()));
            kept.push(event);
        }
    }
    for event in &mut kept {
        if let HostEvent::Replace { of, .. } = event {
            *of = now_at[*of].expect("a Replace names an event that opened a request, kept");
        }
    }
    kept
}

/// `case` with one event replaced by each smaller form `smaller` gives.
fn each_event(case: &Case, smaller: impl Fn(&HostEvent) -> Vec<HostEvent>) -> Vec<Case> {
    let mut all = Vec::new();
    for (at, event) in case.events.iter().enumerate() {
        for replaced in smaller(event) {
            let mut candidate = case.clone();
            candidate.events[at] = replaced;
            all.push(candidate);
        }
    }
    all
}

/// The paths `event` demands, where it is of one demand: a Together is
/// made smaller apart (`smaller_together`).
fn demanded(event: &HostEvent) -> Option<&Vec<ModelPath>> {
    match event {
        HostEvent::Evaluate { paths, .. }
        | HostEvent::Drive { paths, .. }
        | HostEvent::Replace { paths, .. } => Some(paths),
        HostEvent::Edit { .. }
        | HostEvent::Together { .. }
        | HostEvent::Trim
        | HostEvent::Fault { .. } => None,
    }
}

fn with_paths(event: &HostEvent, paths: Vec<ModelPath>) -> HostEvent {
    match event {
        HostEvent::Evaluate {
            on, budget, then, ..
        } => HostEvent::Evaluate {
            on: *on,
            paths,
            budget: *budget,
            then: *then,
        },
        HostEvent::Drive {
            on, turns, then, ..
        } => HostEvent::Drive {
            on: *on,
            paths,
            turns: *turns,
            then: *then,
        },
        HostEvent::Replace { of, .. } => HostEvent::Replace { of: *of, paths },
        HostEvent::Edit { .. }
        | HostEvent::Together { .. }
        | HostEvent::Trim
        | HostEvent::Fault { .. } => {
            unreachable!("only an event of one demand has its paths replaced")
        }
    }
}

/// The values one step smaller than `value`: an int or a bound toward
/// zero, true made false, a member or a call's site dropped, or a member's
/// declaration made smaller, a declaration made smaller, a problem's
/// candidate dropped or one constraint fewer.
fn smaller_values(value: &Val) -> Vec<Val> {
    match value {
        Val::Int(value) => {
            let mut smaller = Vec::new();
            for toward in [0, value / 2, value - value.signum()] {
                if toward != *value && !smaller.contains(&toward) {
                    smaller.push(toward);
                }
            }
            smaller.into_iter().map(Val::Int).collect()
        }
        Val::Bool(true) => vec![Val::Bool(false)],
        Val::Bool(false) => Vec::new(),
        Val::Members(members) => {
            let dropped = members.keys().map(|step| {
                let mut fewer = members.clone();
                fewer.remove(step);
                fewer
            });
            let shrunk = members.iter().flat_map(|(step, decl)| {
                smaller_decls(decl).into_iter().map(move |smaller| {
                    let mut members = members.clone();
                    members.insert(step.clone(), smaller);
                    members
                })
            });
            dropped.chain(shrunk).map(Val::Members).collect()
        }
        Val::Decl(decl) => smaller_decls(decl).into_iter().map(Val::Decl).collect(),
        Val::Bound(bound) => {
            let mut smaller = Vec::new();
            for toward in [0, bound / 2, bound.saturating_sub(1)] {
                if toward != *bound && !smaller.contains(&toward) {
                    smaller.push(toward);
                }
            }
            smaller.into_iter().map(Val::Bound).collect()
        }
        Val::Calls(sites) => (0..sites.len())
            .map(|dropped| {
                let mut fewer = sites.clone();
                fewer.remove(dropped);
                Val::Calls(fewer)
            })
            .collect(),
        Val::Problem(problem) => {
            let dropped = (0..problem.candidates.len()).map(|dropped| {
                let mut fewer = problem.clone();
                fewer.candidates.remove(dropped);
                fewer
            });
            let constrained = problem.constraints.checked_sub(1).map(|constraints| {
                let mut fewer = problem.clone();
                fewer.constraints = constraints;
                fewer
            });
            dropped.chain(constrained).map(Val::Problem).collect()
        }
    }
}

/// A declaration of any other kind made a cell with no terms, a binding
/// dropped, a binding's steps shortened by one, or a constant's value
/// made smaller.
fn smaller_decls(of: &Decl) -> Vec<Decl> {
    let mut smaller = Vec::new();
    if of.kind != ToyKind::Cell {
        smaller.push(decl(ToyKind::Cell, []));
    }
    for name in of.bindings.keys() {
        let mut fewer = of.clone();
        fewer.bindings.remove(name);
        smaller.push(fewer);
    }
    for (name, bind) in &of.bindings {
        let shorter = match bind {
            Bind::Declarer(place) if !place.is_empty() => {
                Bind::Declarer(place[..place.len() - 1].to_vec())
            }
            Bind::Passed(r) if !r.steps.is_empty() => Bind::Passed(ModelRef {
                binding: r.binding.clone(),
                steps: r.steps[..r.steps.len() - 1].to_vec(),
            }),
            _ => continue,
        };
        let mut shortened = of.clone();
        shortened.bindings.insert(name.clone(), shorter);
        smaller.push(shortened);
    }
    for (name, bind) in &of.bindings {
        let Bind::Constant(value) = bind else {
            continue;
        };
        for value in smaller_values(value) {
            let mut shrunk = of.clone();
            shrunk.bindings.insert(name.clone(), Bind::Constant(value));
            smaller.push(shrunk);
        }
    }
    smaller
}

mod tests {
    use super::super::case::{Case, HostEvent, Opening, Then};
    use super::super::design::{
        Inputs, ModelPath, Part, ToyKind, inputs, int, named, path, problem,
    };
    use super::super::generator::{GATE_SEEDS, gate_case, gate_cases};
    use super::super::reference::{Reference, first_invalid};
    use super::super::shrink::shrink;
    use super::{candidates, size, without_event};

    #[test]
    fn dropping_an_edit_moves_later_events_onto_the_snapshot_it_came_from() {
        let edit = |from| HostEvent::Edit {
            from,
            changes: vec![(named("x"), Some(int(1)))],
        };
        let evaluate = |on| HostEvent::Evaluate {
            on,
            paths: vec![path("c", [])],
            budget: None,
            then: Then::End,
        };
        let case = Case {
            inputs: Inputs::new(),
            events: vec![
                edit(0),
                edit(1),
                evaluate(2),
                evaluate(1),
                edit(2),
                evaluate(3),
            ],
        };
        let without_second_edit = Case {
            inputs: Inputs::new(),
            events: vec![edit(0), evaluate(1), evaluate(1), edit(1), evaluate(2)],
        };
        assert!(candidates(&case).contains(&without_second_edit));
        assert!(without_second_edit.names_made_snapshots());
    }

    fn left(on: usize, paths: &[&str]) -> HostEvent {
        HostEvent::Evaluate {
            on,
            paths: paths.iter().map(|name| path(name, [])).collect(),
            budget: None,
            then: Then::Leave,
        }
    }

    fn replace(of: usize, paths: &[&str]) -> HostEvent {
        HostEvent::Replace {
            of,
            paths: paths.iter().map(|name| path(name, [])).collect(),
        }
    }

    fn edit_x(from: usize) -> HostEvent {
        HostEvent::Edit {
            from,
            changes: vec![(named("x"), Some(int(1)))],
        }
    }

    fn of_events(events: Vec<HostEvent>) -> Case {
        Case {
            inputs: Inputs::new(),
            events,
        }
    }

    /// A request for c at priority 2 and d within 3 paths, opened together
    /// with one for e, on snapshots `on` and `beside`.
    fn together(on: usize, beside: usize) -> HostEvent {
        HostEvent::Together {
            first: Opening {
                on,
                paths: vec![(path("c", []), 2), (path("d", []), 0)],
                budget: Some(3),
            },
            second: Opening::at_the_lowest(beside, &[path("e", [])], None),
            then: Then::Leave,
        }
    }

    #[test]
    fn a_together_shrinks_to_either_of_its_requests_alone_and_each_step_is_smaller() {
        let case = of_events(vec![together(0, 0), replace(0, &["c"])]);
        let all = candidates(&case);
        let first_alone = HostEvent::Evaluate {
            on: 0,
            paths: vec![path("c", []), path("d", [])],
            budget: Some(3),
            then: Then::Leave,
        };
        for alone in [first_alone, left(0, &["e"])] {
            assert!(all.contains(&of_events(vec![alone, replace(0, &["c"])])));
        }
        for smaller in &all {
            assert!(size(smaller) < size(&case), "{smaller:?}");
        }
        let to_the_bottom = shrink(case, candidates, size, |case| {
            matches!(case.events.as_slice(), [HostEvent::Together { .. }, ..])
        });
        let alone = |name| Opening::at_the_lowest(0, &[path(name, [])], None);
        let bare = HostEvent::Together {
            first: alone("d"),
            second: alone("e"),
            then: Then::End,
        };
        assert_eq!(to_the_bottom, of_events(vec![bare]));
    }

    #[test]
    fn dropping_an_edit_moves_both_requests_of_a_together_onto_the_snapshot_it_came_from() {
        let case = of_events(vec![edit_x(0), edit_x(1), together(1, 2)]);
        let without_first = of_events(vec![edit_x(0), together(0, 1)]);
        assert_eq!(without_event(&case, 0), without_first);
    }

    #[test]
    fn dropping_the_request_a_replace_names_drops_the_replace() {
        let case = of_events(vec![
            left(0, &["c"]),
            edit_x(0),
            replace(0, &["c", "d"]),
            left(1, &["c"]),
        ]);
        let without_request = of_events(vec![edit_x(0), left(1, &["c"])]);
        assert_eq!(without_event(&case, 0), without_request);
    }

    #[test]
    fn dropping_an_earlier_event_moves_a_later_replace_down_one() {
        let case = of_events(vec![
            edit_x(0),
            left(1, &["c"]),
            left(0, &["d"]),
            replace(2, &["c"]),
            replace(1, &["d"]),
        ]);
        let without_edit = of_events(vec![
            left(0, &["c"]),
            left(0, &["d"]),
            replace(1, &["c"]),
            replace(0, &["d"]),
        ]);
        assert_eq!(without_event(&case, 0), without_edit);
    }

    #[test]
    fn every_candidate_of_a_case_holding_a_replace_is_smaller_and_names_what_it_made() {
        let case = of_events(vec![
            left(0, &["c", "d"]),
            edit_x(0),
            HostEvent::Drive {
                on: 1,
                paths: vec![path("c", [])],
                turns: 1,
                then: Then::Leave,
            },
            replace(0, &["d", "e"]),
            replace(2, &["c", "e"]),
        ]);
        for candidate in candidates(&case) {
            assert!(size(&candidate) < size(&case), "{candidate:?}");
            assert!(candidate.names_made_snapshots(), "{candidate:?}");
            assert!(candidate.names_opened_requests(), "{candidate:?}");
        }
    }

    #[test]
    fn dropping_one_of_a_replace_s_paths_is_a_candidate() {
        let case = of_events(vec![left(0, &["c"]), replace(0, &["d", "e"])]);
        let smaller = candidates(&case);
        for kept in ["d", "e"] {
            let fewer = of_events(vec![left(0, &["c"]), replace(0, &[kept])]);
            assert!(smaller.contains(&fewer), "{kept}: {smaller:?}");
        }
    }

    #[test]
    fn a_problem_shrinks_by_a_candidate_or_a_constraint() {
        let with = |problem| Case {
            inputs: inputs([(named("problem"), problem)]),
            events: Vec::new(),
        };
        let part = |n| vec![Part::Int(n)];
        let smaller = candidates(&with(problem([part(1), part(2)], 2)));
        let fewer = [
            problem([part(2)], 2),
            problem([part(1)], 2),
            problem([part(1), part(2)], 1),
        ];
        for problem in fewer {
            assert!(smaller.contains(&with(problem.clone())), "{problem:?}");
        }
    }

    /// One test per listed arm of the gate's candidates, so the arms run
    /// side by side. The arms are listed in parts of as many arms as the
    /// gate has seeds: arm i judges the gate case of the seeds congruent to
    /// i modulo that count, and of its candidates those whose index is
    /// congruent to the part i is in modulo the number of parts. Three
    /// parts are listed, so each seed's candidates are split over three
    /// arms and each arm stays well inside its nextest ceiling on a loaded
    /// verify host (docs/prds/offline-deep-test-lane.md, DA6: add arms here
    /// rather than raise the ceiling). The listed arms must be 0 up to their
    /// count, each once: a repeated arm in place of a skipped one keeps the
    /// count, and would leave the skipped arm's candidates unjudged with
    /// every arm green, so the build stops on it instead.
    macro_rules! gate_shards {
        ($($shard:literal => $test:ident),+ $(,)?) => {
            const SHARDS: u64 = [$($shard),+].len() as u64;
            const _: () = {
                let listed: [u64; SHARDS as usize] = [$($shard),+];
                let mut seen = [false; SHARDS as usize];
                let mut at = 0;
                while at < listed.len() {
                    let shard = listed[at] as usize;
                    assert!(
                        shard < listed.len() && !seen[shard],
                        "gate_shards! lists each arm from 0 up to its count once"
                    );
                    seen[shard] = true;
                    at += 1;
                }
            };
            $(
                #[test]
                fn $test() {
                    every_candidate_is_smaller_and_well_formed($shard, SHARDS);
                }
            )+
        };
    }

    gate_shards! {
        0 => every_candidate_of_gate_shard_0_is_smaller_and_well_formed,
        1 => every_candidate_of_gate_shard_1_is_smaller_and_well_formed,
        2 => every_candidate_of_gate_shard_2_is_smaller_and_well_formed,
        3 => every_candidate_of_gate_shard_3_is_smaller_and_well_formed,
        4 => every_candidate_of_gate_shard_4_is_smaller_and_well_formed,
        5 => every_candidate_of_gate_shard_5_is_smaller_and_well_formed,
        6 => every_candidate_of_gate_shard_6_is_smaller_and_well_formed,
        7 => every_candidate_of_gate_shard_7_is_smaller_and_well_formed,
        8 => every_candidate_of_gate_shard_8_is_smaller_and_well_formed,
        9 => every_candidate_of_gate_shard_9_is_smaller_and_well_formed,
        10 => every_candidate_of_gate_shard_10_is_smaller_and_well_formed,
        11 => every_candidate_of_gate_shard_11_is_smaller_and_well_formed,
        12 => every_candidate_of_gate_shard_12_is_smaller_and_well_formed,
        13 => every_candidate_of_gate_shard_13_is_smaller_and_well_formed,
        14 => every_candidate_of_gate_shard_14_is_smaller_and_well_formed,
        15 => every_candidate_of_gate_shard_15_is_smaller_and_well_formed,
        16 => every_candidate_of_gate_shard_16_is_smaller_and_well_formed,
        17 => every_candidate_of_gate_shard_17_is_smaller_and_well_formed,
        18 => every_candidate_of_gate_shard_18_is_smaller_and_well_formed,
        19 => every_candidate_of_gate_shard_19_is_smaller_and_well_formed,
        20 => every_candidate_of_gate_shard_20_is_smaller_and_well_formed,
        21 => every_candidate_of_gate_shard_21_is_smaller_and_well_formed,
        22 => every_candidate_of_gate_shard_22_is_smaller_and_well_formed,
        23 => every_candidate_of_gate_shard_23_is_smaller_and_well_formed,
        24 => every_candidate_of_gate_shard_24_is_smaller_and_well_formed,
        25 => every_candidate_of_gate_shard_25_is_smaller_and_well_formed,
        26 => every_candidate_of_gate_shard_26_is_smaller_and_well_formed,
        27 => every_candidate_of_gate_shard_27_is_smaller_and_well_formed,
        28 => every_candidate_of_gate_shard_28_is_smaller_and_well_formed,
        29 => every_candidate_of_gate_shard_29_is_smaller_and_well_formed,
        30 => every_candidate_of_gate_shard_30_is_smaller_and_well_formed,
        31 => every_candidate_of_gate_shard_31_is_smaller_and_well_formed,
        32 => every_candidate_of_gate_shard_32_is_smaller_and_well_formed,
        33 => every_candidate_of_gate_shard_33_is_smaller_and_well_formed,
        34 => every_candidate_of_gate_shard_34_is_smaller_and_well_formed,
        35 => every_candidate_of_gate_shard_35_is_smaller_and_well_formed,
        36 => every_candidate_of_gate_shard_36_is_smaller_and_well_formed,
        37 => every_candidate_of_gate_shard_37_is_smaller_and_well_formed,
        38 => every_candidate_of_gate_shard_38_is_smaller_and_well_formed,
        39 => every_candidate_of_gate_shard_39_is_smaller_and_well_formed,
        40 => every_candidate_of_gate_shard_40_is_smaller_and_well_formed,
        41 => every_candidate_of_gate_shard_41_is_smaller_and_well_formed,
        42 => every_candidate_of_gate_shard_42_is_smaller_and_well_formed,
        43 => every_candidate_of_gate_shard_43_is_smaller_and_well_formed,
        44 => every_candidate_of_gate_shard_44_is_smaller_and_well_formed,
        45 => every_candidate_of_gate_shard_45_is_smaller_and_well_formed,
        46 => every_candidate_of_gate_shard_46_is_smaller_and_well_formed,
        47 => every_candidate_of_gate_shard_47_is_smaller_and_well_formed,
        48 => every_candidate_of_gate_shard_48_is_smaller_and_well_formed,
        49 => every_candidate_of_gate_shard_49_is_smaller_and_well_formed,
        50 => every_candidate_of_gate_shard_50_is_smaller_and_well_formed,
        51 => every_candidate_of_gate_shard_51_is_smaller_and_well_formed,
        52 => every_candidate_of_gate_shard_52_is_smaller_and_well_formed,
        53 => every_candidate_of_gate_shard_53_is_smaller_and_well_formed,
        54 => every_candidate_of_gate_shard_54_is_smaller_and_well_formed,
        55 => every_candidate_of_gate_shard_55_is_smaller_and_well_formed,
        56 => every_candidate_of_gate_shard_56_is_smaller_and_well_formed,
        57 => every_candidate_of_gate_shard_57_is_smaller_and_well_formed,
        58 => every_candidate_of_gate_shard_58_is_smaller_and_well_formed,
        59 => every_candidate_of_gate_shard_59_is_smaller_and_well_formed,
        60 => every_candidate_of_gate_shard_60_is_smaller_and_well_formed,
        61 => every_candidate_of_gate_shard_61_is_smaller_and_well_formed,
        62 => every_candidate_of_gate_shard_62_is_smaller_and_well_formed,
        63 => every_candidate_of_gate_shard_63_is_smaller_and_well_formed,
        64 => every_candidate_of_gate_shard_64_is_smaller_and_well_formed,
        65 => every_candidate_of_gate_shard_65_is_smaller_and_well_formed,
        66 => every_candidate_of_gate_shard_66_is_smaller_and_well_formed,
        67 => every_candidate_of_gate_shard_67_is_smaller_and_well_formed,
        68 => every_candidate_of_gate_shard_68_is_smaller_and_well_formed,
        69 => every_candidate_of_gate_shard_69_is_smaller_and_well_formed,
        70 => every_candidate_of_gate_shard_70_is_smaller_and_well_formed,
        71 => every_candidate_of_gate_shard_71_is_smaller_and_well_formed,
        72 => every_candidate_of_gate_shard_72_is_smaller_and_well_formed,
        73 => every_candidate_of_gate_shard_73_is_smaller_and_well_formed,
        74 => every_candidate_of_gate_shard_74_is_smaller_and_well_formed,
        75 => every_candidate_of_gate_shard_75_is_smaller_and_well_formed,
        76 => every_candidate_of_gate_shard_76_is_smaller_and_well_formed,
        77 => every_candidate_of_gate_shard_77_is_smaller_and_well_formed,
        78 => every_candidate_of_gate_shard_78_is_smaller_and_well_formed,
        79 => every_candidate_of_gate_shard_79_is_smaller_and_well_formed,
        80 => every_candidate_of_gate_shard_80_is_smaller_and_well_formed,
        81 => every_candidate_of_gate_shard_81_is_smaller_and_well_formed,
        82 => every_candidate_of_gate_shard_82_is_smaller_and_well_formed,
        83 => every_candidate_of_gate_shard_83_is_smaller_and_well_formed,
        84 => every_candidate_of_gate_shard_84_is_smaller_and_well_formed,
        85 => every_candidate_of_gate_shard_85_is_smaller_and_well_formed,
        86 => every_candidate_of_gate_shard_86_is_smaller_and_well_formed,
        87 => every_candidate_of_gate_shard_87_is_smaller_and_well_formed,
        88 => every_candidate_of_gate_shard_88_is_smaller_and_well_formed,
        89 => every_candidate_of_gate_shard_89_is_smaller_and_well_formed,
        90 => every_candidate_of_gate_shard_90_is_smaller_and_well_formed,
        91 => every_candidate_of_gate_shard_91_is_smaller_and_well_formed,
        92 => every_candidate_of_gate_shard_92_is_smaller_and_well_formed,
        93 => every_candidate_of_gate_shard_93_is_smaller_and_well_formed,
        94 => every_candidate_of_gate_shard_94_is_smaller_and_well_formed,
        95 => every_candidate_of_gate_shard_95_is_smaller_and_well_formed,
        96 => every_candidate_of_gate_shard_96_is_smaller_and_well_formed,
        97 => every_candidate_of_gate_shard_97_is_smaller_and_well_formed,
        98 => every_candidate_of_gate_shard_98_is_smaller_and_well_formed,
        99 => every_candidate_of_gate_shard_99_is_smaller_and_well_formed,
        100 => every_candidate_of_gate_shard_100_is_smaller_and_well_formed,
        101 => every_candidate_of_gate_shard_101_is_smaller_and_well_formed,
        102 => every_candidate_of_gate_shard_102_is_smaller_and_well_formed,
        103 => every_candidate_of_gate_shard_103_is_smaller_and_well_formed,
        104 => every_candidate_of_gate_shard_104_is_smaller_and_well_formed,
        105 => every_candidate_of_gate_shard_105_is_smaller_and_well_formed,
        106 => every_candidate_of_gate_shard_106_is_smaller_and_well_formed,
        107 => every_candidate_of_gate_shard_107_is_smaller_and_well_formed,
        108 => every_candidate_of_gate_shard_108_is_smaller_and_well_formed,
        109 => every_candidate_of_gate_shard_109_is_smaller_and_well_formed,
        110 => every_candidate_of_gate_shard_110_is_smaller_and_well_formed,
        111 => every_candidate_of_gate_shard_111_is_smaller_and_well_formed,
        112 => every_candidate_of_gate_shard_112_is_smaller_and_well_formed,
        113 => every_candidate_of_gate_shard_113_is_smaller_and_well_formed,
        114 => every_candidate_of_gate_shard_114_is_smaller_and_well_formed,
        115 => every_candidate_of_gate_shard_115_is_smaller_and_well_formed,
        116 => every_candidate_of_gate_shard_116_is_smaller_and_well_formed,
        117 => every_candidate_of_gate_shard_117_is_smaller_and_well_formed,
        118 => every_candidate_of_gate_shard_118_is_smaller_and_well_formed,
        119 => every_candidate_of_gate_shard_119_is_smaller_and_well_formed,
        120 => every_candidate_of_gate_shard_120_is_smaller_and_well_formed,
        121 => every_candidate_of_gate_shard_121_is_smaller_and_well_formed,
        122 => every_candidate_of_gate_shard_122_is_smaller_and_well_formed,
        123 => every_candidate_of_gate_shard_123_is_smaller_and_well_formed,
        124 => every_candidate_of_gate_shard_124_is_smaller_and_well_formed,
        125 => every_candidate_of_gate_shard_125_is_smaller_and_well_formed,
        126 => every_candidate_of_gate_shard_126_is_smaller_and_well_formed,
        127 => every_candidate_of_gate_shard_127_is_smaller_and_well_formed,
        128 => every_candidate_of_gate_shard_128_is_smaller_and_well_formed,
        129 => every_candidate_of_gate_shard_129_is_smaller_and_well_formed,
        130 => every_candidate_of_gate_shard_130_is_smaller_and_well_formed,
        131 => every_candidate_of_gate_shard_131_is_smaller_and_well_formed,
        132 => every_candidate_of_gate_shard_132_is_smaller_and_well_formed,
        133 => every_candidate_of_gate_shard_133_is_smaller_and_well_formed,
        134 => every_candidate_of_gate_shard_134_is_smaller_and_well_formed,
        135 => every_candidate_of_gate_shard_135_is_smaller_and_well_formed,
        136 => every_candidate_of_gate_shard_136_is_smaller_and_well_formed,
        137 => every_candidate_of_gate_shard_137_is_smaller_and_well_formed,
        138 => every_candidate_of_gate_shard_138_is_smaller_and_well_formed,
        139 => every_candidate_of_gate_shard_139_is_smaller_and_well_formed,
        140 => every_candidate_of_gate_shard_140_is_smaller_and_well_formed,
        141 => every_candidate_of_gate_shard_141_is_smaller_and_well_formed,
        142 => every_candidate_of_gate_shard_142_is_smaller_and_well_formed,
        143 => every_candidate_of_gate_shard_143_is_smaller_and_well_formed,
        144 => every_candidate_of_gate_shard_144_is_smaller_and_well_formed,
        145 => every_candidate_of_gate_shard_145_is_smaller_and_well_formed,
        146 => every_candidate_of_gate_shard_146_is_smaller_and_well_formed,
        147 => every_candidate_of_gate_shard_147_is_smaller_and_well_formed,
        148 => every_candidate_of_gate_shard_148_is_smaller_and_well_formed,
        149 => every_candidate_of_gate_shard_149_is_smaller_and_well_formed,
        150 => every_candidate_of_gate_shard_150_is_smaller_and_well_formed,
        151 => every_candidate_of_gate_shard_151_is_smaller_and_well_formed,
        152 => every_candidate_of_gate_shard_152_is_smaller_and_well_formed,
        153 => every_candidate_of_gate_shard_153_is_smaller_and_well_formed,
        154 => every_candidate_of_gate_shard_154_is_smaller_and_well_formed,
        155 => every_candidate_of_gate_shard_155_is_smaller_and_well_formed,
        156 => every_candidate_of_gate_shard_156_is_smaller_and_well_formed,
        157 => every_candidate_of_gate_shard_157_is_smaller_and_well_formed,
        158 => every_candidate_of_gate_shard_158_is_smaller_and_well_formed,
        159 => every_candidate_of_gate_shard_159_is_smaller_and_well_formed,
        160 => every_candidate_of_gate_shard_160_is_smaller_and_well_formed,
        161 => every_candidate_of_gate_shard_161_is_smaller_and_well_formed,
        162 => every_candidate_of_gate_shard_162_is_smaller_and_well_formed,
        163 => every_candidate_of_gate_shard_163_is_smaller_and_well_formed,
        164 => every_candidate_of_gate_shard_164_is_smaller_and_well_formed,
        165 => every_candidate_of_gate_shard_165_is_smaller_and_well_formed,
        166 => every_candidate_of_gate_shard_166_is_smaller_and_well_formed,
        167 => every_candidate_of_gate_shard_167_is_smaller_and_well_formed,
        168 => every_candidate_of_gate_shard_168_is_smaller_and_well_formed,
        169 => every_candidate_of_gate_shard_169_is_smaller_and_well_formed,
        170 => every_candidate_of_gate_shard_170_is_smaller_and_well_formed,
        171 => every_candidate_of_gate_shard_171_is_smaller_and_well_formed,
        172 => every_candidate_of_gate_shard_172_is_smaller_and_well_formed,
        173 => every_candidate_of_gate_shard_173_is_smaller_and_well_formed,
        174 => every_candidate_of_gate_shard_174_is_smaller_and_well_formed,
        175 => every_candidate_of_gate_shard_175_is_smaller_and_well_formed,
        176 => every_candidate_of_gate_shard_176_is_smaller_and_well_formed,
        177 => every_candidate_of_gate_shard_177_is_smaller_and_well_formed,
        178 => every_candidate_of_gate_shard_178_is_smaller_and_well_formed,
        179 => every_candidate_of_gate_shard_179_is_smaller_and_well_formed,
        180 => every_candidate_of_gate_shard_180_is_smaller_and_well_formed,
        181 => every_candidate_of_gate_shard_181_is_smaller_and_well_formed,
        182 => every_candidate_of_gate_shard_182_is_smaller_and_well_formed,
        183 => every_candidate_of_gate_shard_183_is_smaller_and_well_formed,
        184 => every_candidate_of_gate_shard_184_is_smaller_and_well_formed,
        185 => every_candidate_of_gate_shard_185_is_smaller_and_well_formed,
        186 => every_candidate_of_gate_shard_186_is_smaller_and_well_formed,
        187 => every_candidate_of_gate_shard_187_is_smaller_and_well_formed,
        188 => every_candidate_of_gate_shard_188_is_smaller_and_well_formed,
        189 => every_candidate_of_gate_shard_189_is_smaller_and_well_formed,
        190 => every_candidate_of_gate_shard_190_is_smaller_and_well_formed,
        191 => every_candidate_of_gate_shard_191_is_smaller_and_well_formed,
    }

    /// Every candidate in arm `shard` of `shards` that the gate case of its
    /// seeds shrinks to is smaller than the case, names only snapshots it
    /// makes and requests it opens, and is valid. `shards` is a whole
    /// number of parts of as many arms as the gate has seeds.
    fn every_candidate_is_smaller_and_well_formed(shard: u64, shards: u64) {
        let seeds = GATE_SEEDS.count() as u64;
        assert_eq!(shards % seeds, 0, "{shards} arms over {seeds} seeds");
        let parts = shards / seeds;
        let part = shard / seeds;
        for seed in GATE_SEEDS.filter(|seed| seed % seeds == shard % seeds) {
            let case = gate_case(seed);
            let smaller = candidates(&case);
            assert!(!smaller.is_empty(), "seed {seed} has no candidate");
            for (index, candidate) in (0..).zip(smaller) {
                if index % parts != part {
                    continue;
                }
                assert!(size(&candidate) < size(&case), "seed {seed}: {candidate:?}");
                assert!(
                    candidate.names_made_snapshots(),
                    "seed {seed}: {candidate:?}"
                );
                assert!(
                    candidate.names_opened_requests(),
                    "seed {seed}: {candidate:?}"
                );
                assert_eq!(
                    first_invalid(&candidate),
                    None,
                    "seed {seed}: {candidate:?}"
                );
            }
        }
    }

    /// Whether some strict prefix of `path` is declared a guard.
    fn below_a_guard(reference: &mut Reference, path: &ModelPath) -> bool {
        let mut at = path.clone();
        while let Some((parent, _)) = at.parent() {
            let declared = reference.declaration_at(&parent).ok().flatten();
            if declared.is_some_and(|decl| decl.kind == ToyKind::Guard) {
                return true;
            }
            at = parent;
        }
        false
    }

    /// Whether an Evaluate or a request of a Together demands a path below
    /// a guard on its snapshot.
    fn evaluates_below_a_guard(case: &Case) -> bool {
        let snapshots = case.snapshots();
        let mut evaluated = case.events.iter().flat_map(HostEvent::evaluated);
        evaluated.any(|opening| {
            let mut reference = Reference::new(snapshots[opening.on].clone());
            let demanded = opening.demanded();
            demanded
                .iter()
                .any(|path| below_a_guard(&mut reference, path))
        })
    }

    #[test]
    fn a_case_shrinks_to_what_its_predicate_needs() {
        let (seed, case) = gate_cases()
            .find(|(_, case)| evaluates_below_a_guard(case))
            .expect("a gate case evaluates a path below a guard");
        let shrunk = shrink(case, candidates, size, evaluates_below_a_guard);
        assert!(evaluates_below_a_guard(&shrunk), "seed {seed}");
        let still: Vec<_> = candidates(&shrunk)
            .into_iter()
            .filter(evaluates_below_a_guard)
            .collect();
        assert!(
            still.is_empty(),
            "seed {seed}: {shrunk:?} shrinks further to {still:?}"
        );
        let [HostEvent::Evaluate { paths, .. }] = shrunk.events.as_slice() else {
            panic!("seed {seed}: one Evaluate is all the predicate needs: {shrunk:?}");
        };
        assert_eq!(paths.len(), 1, "seed {seed}: {shrunk:?}");
    }
}
