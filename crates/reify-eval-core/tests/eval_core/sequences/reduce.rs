//! How a case shrinks: the candidates one step smaller than it, largest
//! reductions first, and a size each candidate strictly lowers. Every
//! candidate still names only snapshots made before each event, and each
//! Replace in it names a request an event before it opened.

use super::case::{Case, HostEvent, Then};
use super::design::{Bind, Decl, ModelPath, ModelRef, Part, ToyKind, Val, decl};

/// The cases one step smaller than `case`, largest reductions first: an
/// event dropped, with each Replace naming it, a demanded or replacing
/// path dropped or shortened, a Drive made an
/// Evaluate, a request ended rather than left, an Evaluate's budget
/// dropped, an edit's change dropped, an initial input dropped, then one
/// value made smaller.
pub fn candidates(case: &Case) -> Vec<Case> {
    let mut all: Vec<_> = (0..case.events.len())
        .map(|at| without_event(case, at))
        .collect();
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

/// A measure each candidate of a case strictly lowers: a count of its
/// events, paths, steps, inputs, changes, budgets and bindings, a Drive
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
                HostEvent::Edit { from, .. } => from,
                HostEvent::Evaluate { on, .. } | HostEvent::Drive { on, .. } => on,
                HostEvent::Replace { .. } | HostEvent::Trim | HostEvent::Fault { .. } => continue,
            };
            if *named == made {
                *named = from;
            } else if *named > made {
                *named -= 1;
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

fn demanded(event: &HostEvent) -> Option<&Vec<ModelPath>> {
    match event {
        HostEvent::Evaluate { paths, .. }
        | HostEvent::Drive { paths, .. }
        | HostEvent::Replace { paths, .. } => Some(paths),
        HostEvent::Edit { .. } | HostEvent::Trim | HostEvent::Fault { .. } => None,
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
        HostEvent::Edit { .. } | HostEvent::Trim | HostEvent::Fault { .. } => {
            unreachable!("only a request demands paths")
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
    use super::super::case::{Case, HostEvent, Then};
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

    /// One test per listed shard of the gate's seeds, so the shards run
    /// side by side: shard i holds the seeds congruent to i modulo the
    /// number of shards listed. As many shards are listed as the gate has
    /// seeds, one seed each, so each shard stays well inside its nextest
    /// ceiling on a loaded verify host (docs/prds/offline-deep-test-lane.md,
    /// DA6: add arms here rather than raise the ceiling).
    macro_rules! gate_shards {
        ($($shard:literal => $test:ident),+ $(,)?) => {
            const SHARDS: u64 = [$($shard),+].len() as u64;
            $(
                #[test]
                fn $test() {
                    every_candidate_is_smaller_and_well_formed(
                        GATE_SEEDS.filter(|seed| seed % SHARDS == $shard),
                    );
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
    }

    /// Every candidate the gate case of each of `seeds` shrinks to is
    /// smaller than the case, names only snapshots it makes and requests
    /// it opens, and is valid.
    fn every_candidate_is_smaller_and_well_formed(seeds: impl Iterator<Item = u64>) {
        for seed in seeds {
            let case = gate_case(seed);
            let smaller = candidates(&case);
            assert!(!smaller.is_empty(), "seed {seed} has no candidate");
            for candidate in smaller {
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

    /// Whether an Evaluate demands a path below a guard on its snapshot.
    fn evaluates_below_a_guard(case: &Case) -> bool {
        let snapshots = case.snapshots();
        case.events.iter().any(|event| match event {
            HostEvent::Evaluate { on, paths, .. } => {
                let mut reference = Reference::new(snapshots[*on].clone());
                paths.iter().any(|path| below_a_guard(&mut reference, path))
            }
            HostEvent::Edit { .. }
            | HostEvent::Drive { .. }
            | HostEvent::Replace { .. }
            | HostEvent::Trim
            | HostEvent::Fault { .. } => false,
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
