use std::collections::{BTreeMap, BTreeSet};

use reify_eval_core::Failure;

use super::super::case::{Case, HostEvent, Then};
use super::super::child_draws::ChildDraws;
use super::super::design::{Bind, Claim, Decl, Key, ModelPath, PartType, Start, ToyKind, Val};
use super::super::expected::{Expect, Invalid};
use super::super::reference::{Reference, first_invalid};
use super::super::three_level_draws::{drew, is_three_level_root};
use super::super::trials_rested_on::at_sibling_instances;
use super::super::warm_solve_draws::without_revert_tail;
use super::{
    BLOCKED_PAIR_ZERO, DEMAND_EVENTS, Features, GATE_EVENTS, GATE_SEEDS, INHERITING_EVENTS,
    LIMIT_EVENTS, UNFINISHED_EVENTS, gate_case, gate_cases, generate, is_group_step,
    is_instances_root,
};

/// Every input value a case sets, initially or by an edit.
fn values(case: &Case) -> Vec<(&Key, &Val)> {
    let edited = case.events.iter().flat_map(|event| match event {
        HostEvent::Edit { changes, .. } => changes
            .iter()
            .filter_map(|(key, value)| value.as_ref().map(|value| (key, value)))
            .collect(),
        _ => Vec::new(),
    });
    case.inputs.iter().chain(edited).collect()
}

/// The declarations `value` holds directly.
fn within(value: &Val) -> Vec<&Decl> {
    match value {
        Val::Decl(decl) => vec![decl],
        Val::Members(members) => members.values().collect(),
        Val::Calls(sites) => sites.iter().map(|site| &site.callee).collect(),
        Val::Int(_) | Val::Bool(_) | Val::Bound(_) | Val::Problem(_) => Vec::new(),
    }
}

/// Every declaration a case holds, members' members included.
fn decls(case: &Case) -> Vec<&Decl> {
    values(case)
        .into_iter()
        .flat_map(|(_, value)| within(value))
        .collect()
}

#[test]
fn a_seed_gives_one_case_and_another_seed_another() {
    let features = Features::structure();
    assert_eq!(
        generate(7, features, GATE_EVENTS),
        generate(7, features, GATE_EVENTS)
    );
    assert_ne!(
        generate(7, features, GATE_EVENTS),
        generate(8, features, GATE_EVENTS)
    );
}

/// `case` without its Fault events, each Replace naming the request it
/// named: the faults feature draws them from a stream of its own between
/// the other events, so a case drawn with another feature off lines up
/// with the gate's once both are without them.
fn without_faults(case: Case) -> Case {
    let mut renumbered = Vec::with_capacity(case.events.len());
    let mut events = Vec::new();
    for event in case.events {
        renumbered.push(events.len());
        if !matches!(event, HostEvent::Fault { .. }) {
            events.push(event);
        }
    }
    for event in &mut events {
        if let HostEvent::Replace { of, .. } = event {
            *of = renumbered[*of];
        }
    }
    Case {
        inputs: case.inputs,
        events,
    }
}

/// The gate's case for each of its seeds, without its Fault events.
fn faultless_gate_cases() -> impl Iterator<Item = (u64, Case)> {
    gate_cases().map(|(seed, case)| (seed, without_faults(case)))
}

#[test]
fn gate_cases_name_made_snapshots_edit_after_each_drive_and_are_valid() {
    for (seed, case) in gate_cases() {
        let tail =
            GATE_EVENTS + INHERITING_EVENTS + UNFINISHED_EVENTS + DEMAND_EVENTS + LIMIT_EVENTS;
        let reverts = case.events.len() - without_revert_tail(case.clone()).events.len();
        let trims_and_faults = case
            .events
            .iter()
            .filter(|event| matches!(event, HostEvent::Trim | HostEvent::Fault { .. }));
        assert!(
            (tail..=tail + 3).contains(&(case.events.len() - reverts - trims_and_faults.count())),
            "seed {seed}: {} events",
            case.events.len()
        );
        assert!(case.names_made_snapshots(), "seed {seed}: {case:?}");
        assert!(case.names_opened_requests(), "seed {seed}: {case:?}");
        let mut made = 1;
        for (at, event) in case.events.iter().enumerate() {
            if let HostEvent::Drive { on, .. } = event
                && at + 1 < case.events.len()
            {
                let next = &case.events[at + 1];
                let edits_driven = matches!(next, HostEvent::Edit { from, .. } if from == on);
                assert!(
                    edits_driven,
                    "seed {seed}: event {at} is a Drive on {on}, then {next:?}"
                );
            }
            if let HostEvent::Edit { .. } = event {
                made += 1;
            }
        }
        assert!(made > 1, "seed {seed} edits nothing");
        assert_eq!(first_invalid(&case), None, "seed {seed}");
    }
}

#[test]
fn the_gate_runs_every_feature() {
    let every = Features {
        scope: true,
        guard: true,
        collection: true,
        divide: true,
        kernel: true,
        nondeterministic_shapes: true,
        cycles: true,
        limits: true,
        budgets: true,
        call: true,
        solve: true,
        nested: true,
        toggled_child: true,
        inherit: true,
        unfinished: true,
        probe: true,
        on_trial: true,
        three_levels: true,
        demand_changes: true,
        limit_changes: true,
        warm: true,
        warm_solve: true,
        trim: true,
        slow: true,
        faults: true,
        together: true,
    };
    assert_eq!(Features::every(), every);
    assert!(!Features::structure().cycles);
    assert!(!Features::structure().limits);
    assert!(!Features::structure().budgets);
    assert!(!Features::structure().call);
    assert!(!Features::structure().solve);
    assert!(!Features::structure().toggled_child);
    assert!(!Features::structure().inherit);
    assert!(!Features::structure().unfinished);
    assert!(!Features::structure().probe);
    assert!(!Features::structure().on_trial);
    assert!(!Features::structure().three_levels);
    assert!(!Features::structure().demand_changes);
    assert!(!Features::structure().limit_changes);
    assert!(!Features::structure().warm);
    assert!(!Features::structure().warm_solve);
    for seed in GATE_SEEDS {
        let case = generate(seed, every, GATE_EVENTS);
        assert_eq!(gate_case(seed), case, "seed {seed}");
    }
}

/// Whether `features` lets a design hold a declaration of `kind`: the
/// toggled child declares a call.
fn allows(features: Features, kind: ToyKind) -> bool {
    match kind {
        ToyKind::Cell => true,
        ToyKind::Scope => features.scope,
        ToyKind::Guard => features.guard,
        ToyKind::Collection => features.collection,
        ToyKind::Shape(Claim::Deterministic) | ToyKind::Measure => features.kernel,
        ToyKind::Shape(Claim::NotDeterministic) => {
            features.kernel && features.nondeterministic_shapes
        }
        ToyKind::Call => features.call || features.toggled_child,
        ToyKind::Solve(Start::Cold) | ToyKind::Solved(_) => features.solve,
        ToyKind::Solve(Start::Warm) => features.solve && features.warm_solve,
        ToyKind::Probe => features.probe || features.on_trial || features.three_levels,
        ToyKind::Warm => features.warm,
        ToyKind::Slow => features.slow,
    }
}

#[test]
fn a_feature_that_is_off_puts_no_declaration_of_its_kind_in_a_case() {
    let cells_only = Features {
        scope: false,
        guard: false,
        collection: false,
        divide: false,
        kernel: false,
        nondeterministic_shapes: false,
        cycles: false,
        limits: false,
        budgets: false,
        call: false,
        solve: false,
        nested: false,
        toggled_child: false,
        inherit: false,
        unfinished: false,
        probe: false,
        on_trial: false,
        three_levels: false,
        demand_changes: false,
        limit_changes: false,
        warm: false,
        warm_solve: false,
        trim: false,
        slow: false,
        faults: false,
        together: false,
    };
    let every = Features::every();
    let some_off = [
        cells_only,
        Features::structure(),
        Features {
            divide: false,
            toggled_child: false,
            ..every
        },
        Features {
            kernel: false,
            ..every
        },
        Features {
            nondeterministic_shapes: false,
            ..every
        },
        Features {
            call: false,
            toggled_child: false,
            ..every
        },
        Features {
            solve: false,
            ..every
        },
        Features {
            toggled_child: false,
            ..every
        },
        Features {
            probe: false,
            ..every
        },
        Features {
            on_trial: false,
            ..every
        },
        Features {
            three_levels: false,
            ..every
        },
        Features {
            warm: false,
            ..every
        },
        Features {
            warm_solve: false,
            ..every
        },
    ];
    for features in some_off {
        for seed in GATE_SEEDS {
            let case = generate(seed, features, GATE_EVENTS);
            assert!(!case.events.is_empty(), "seed {seed}");
            let problems = values(&case)
                .into_iter()
                .any(|(_, value)| matches!(value, Val::Problem(_)));
            assert!(
                features.solve || features.probe || features.on_trial || !problems,
                "seed {seed}, {features:?}: a problem"
            );
            let child_root = case
                .inputs
                .keys()
                .any(|key| matches!(key, Key::Root(name) if ChildDraws::is_root(name)));
            assert!(
                features.toggled_child || !child_root,
                "seed {seed}, {features:?}: the toggled child's root"
            );
            for decl in decls(&case) {
                assert!(
                    allows(features, decl.kind),
                    "seed {seed}, {features:?}: {decl:?}"
                );
                let divides = decl.bindings.contains_key("divisor");
                assert!(
                    features.divide || features.toggled_child || !divides,
                    "seed {seed}, {features:?}: {decl:?}"
                );
            }
        }
    }
}

/// With inherit off a case is the gate's without what follows its drawn
/// events, and with unfinished off, without its unfinished chain: each
/// draws nothing until the events before it are drawn. The triple
/// follows the drawn events, after the edit a trailing Drive is owed.
/// Demand and limit changes are off in both, as their chains follow
/// everything but the revert tail, which is taken out of each.
#[test]
fn with_inherit_or_unfinished_off_a_case_is_the_gate_case_without_what_it_draws() {
    let inherit_off = Features {
        inherit: false,
        demand_changes: false,
        limit_changes: false,
        ..Features::every()
    };
    let unfinished_off = Features {
        unfinished: false,
        demand_changes: false,
        limit_changes: false,
        ..Features::every()
    };
    for (seed, case) in faultless_gate_cases() {
        let drawn = without_faults(generate(seed, inherit_off, GATE_EVENTS));
        let drawn = without_revert_tail(drawn);
        assert_eq!(drawn.inputs, case.inputs, "seed {seed}");
        assert_eq!(
            drawn.events,
            case.events[..drawn.events.len()],
            "seed {seed}"
        );
        let triple_last = without_faults(generate(seed, unfinished_off, GATE_EVENTS));
        let triple_last = without_revert_tail(triple_last).events;
        assert_eq!(triple_last, case.events[..triple_last.len()], "seed {seed}");
        let triple = &triple_last[triple_last.len() - INHERITING_EVENTS..];
        let (kept_on, edit) = match triple {
            [
                HostEvent::Evaluate {
                    on,
                    budget: None,
                    then: Then::Leave,
                    ..
                },
                HostEvent::Edit { from, .. },
                HostEvent::Evaluate { on: later, .. } | HostEvent::Drive { on: later, .. },
            ] if from == on => (*on, *later),
            _ => panic!("seed {seed}: {triple:?} is not the inheriting triple"),
        };
        assert_eq!(edit, kept_on + 1, "seed {seed}: {triple:?}");
    }
}

/// The gate case at `seed` drawn with demand and limit changes off, its
/// revert tail taken out: what precedes its demand chain.
fn without_demand_chain(seed: u64) -> Case {
    let demand_off = Features {
        demand_changes: false,
        limit_changes: false,
        ..Features::every()
    };
    without_revert_tail(without_faults(generate(seed, demand_off, GATE_EVENTS)))
}

/// Where the demand chain of a gate case starts, if it holds one: at the
/// request its Replace names, the case's last.
fn demand_chain_start(case: &Case) -> Option<usize> {
    case.events.iter().rev().find_map(|event| match event {
        HostEvent::Replace { of, .. } => Some(*of),
        _ => None,
    })
}

/// With demand changes off a case is the gate's without its demand chain,
/// which draws nothing until every other event but the limit chain's is
/// drawn. The chain opens a
/// request left live on the latest snapshot, replaces its demand with one
/// that drops a path, edits from that snapshot, and evaluates on the edit
/// a demand holding the dropped path, left live.
#[test]
fn with_demand_changes_off_a_case_is_the_gate_case_without_its_demand_chain() {
    for (seed, case) in faultless_gate_cases() {
        let before = without_demand_chain(seed);
        assert_eq!(before.inputs, case.inputs, "seed {seed}");
        let drawn = before.events.len();
        assert_eq!(before.events, case.events[..drawn], "seed {seed}");
        let latest = before.snapshots().len() - 1;
        let chain = &case.events[drawn..drawn + DEMAND_EVENTS];
        let (kept, dropped_with, edited, demanded_again) = match chain {
            [
                HostEvent::Evaluate {
                    on,
                    paths,
                    budget: None,
                    then: Then::Leave,
                },
                HostEvent::Replace { of, paths: kept },
                HostEvent::Edit { from, .. },
                HostEvent::Evaluate {
                    on: edited,
                    paths: again,
                    budget: None,
                    then: Then::Leave,
                },
            ] if *on == latest && *of == drawn && *from == latest => (kept, paths, *edited, again),
            _ => panic!("seed {seed}: {chain:?} is not the demand chain"),
        };
        assert_eq!(edited, latest + 1, "seed {seed}: {chain:?}");
        let dropped: Vec<&ModelPath> = dropped_with
            .iter()
            .filter(|path| !kept.contains(path))
            .collect();
        assert!(!dropped.is_empty(), "seed {seed}: {chain:?} drops nothing");
        let again = dropped.iter().any(|path| demanded_again.contains(path));
        assert!(again, "seed {seed}: {chain:?}");
        assert_eq!(chain.len(), DEMAND_EVENTS, "seed {seed}");
    }
}

/// With limit changes off a case is the gate's without its limit chain,
/// which draws nothing until every other event is drawn. The chain opens a
/// request left live on the latest snapshot, lowers one limit setting
/// from it, evaluates on that edit left live, raises the same setting
/// from it to a value above the lowered one and other than the latest
/// snapshot's, and evaluates on that.
#[test]
fn with_limit_changes_off_a_case_is_the_gate_case_without_its_limit_chain() {
    let limit_off = Features {
        limit_changes: false,
        ..Features::every()
    };
    for (seed, case) in faultless_gate_cases() {
        let case = without_revert_tail(case);
        let before = without_faults(generate(seed, limit_off, GATE_EVENTS));
        let before = without_revert_tail(before);
        assert_eq!(before.inputs, case.inputs, "seed {seed}");
        let drawn = before.events.len();
        assert_eq!(before.events, case.events[..drawn], "seed {seed}");
        let snapshots = before.snapshots();
        let latest = snapshots.len() - 1;
        let chain = &case.events[drawn..];
        assert_eq!(chain.len(), LIMIT_EVENTS, "seed {seed}: {chain:?}");
        let (lowered, raised) = match chain {
            [
                HostEvent::Evaluate {
                    on,
                    budget: None,
                    then: Then::Leave,
                    ..
                },
                HostEvent::Edit {
                    from,
                    changes: lowered,
                },
                HostEvent::Evaluate {
                    on: lowered_on,
                    budget: None,
                    then: Then::Leave,
                    ..
                },
                HostEvent::Edit {
                    from: lowered_from,
                    changes: raised,
                },
                HostEvent::Evaluate {
                    on: raised_on,
                    budget: None,
                    ..
                },
            ] if [*on, *from] == [latest; 2]
                && [*lowered_on, *lowered_from] == [latest + 1; 2]
                && *raised_on == latest + 2 =>
            {
                (lowered, raised)
            }
            _ => panic!("seed {seed}: {chain:?} is not the limit chain"),
        };
        let (key, low) = match lowered.as_slice() {
            [(key @ Key::Limit(_), Some(Val::Bound(low)))] => (key, *low),
            _ => panic!("seed {seed}: {lowered:?} sets no one limit setting"),
        };
        let source = snapshots[latest].get(key);
        if let Some(was) = source {
            assert!(
                matches!(was, Val::Bound(was) if low < *was),
                "seed {seed}: {lowered:?} lowers no setting of {was:?}"
            );
        }
        let high = match raised.as_slice() {
            [(same, Some(Val::Bound(high)))] if same == key => *high,
            _ => panic!("seed {seed}: {raised:?} raises no {key:?}"),
        };
        assert!(high > low, "seed {seed}: {raised:?} after {lowered:?}");
        let raised_to = Val::Bound(high);
        assert_ne!(source, Some(&raised_to), "seed {seed}: {raised:?}");
    }
}

/// The solve group each members value of `case` holds.
fn groups(case: &Case) -> Vec<&Decl> {
    values(case)
        .into_iter()
        .flat_map(|(_, value)| match value {
            Val::Members(members) => members
                .iter()
                .filter(|(at, _)| is_group_step(at))
                .map(|(_, group)| group)
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// The names of the inputs the solve groups of `case` and the root of
/// its sibling instances reach, through their bindings and the values
/// of the inputs those name: the inputs the solve feature drew.
fn solve_inputs(case: &Case) -> BTreeSet<String> {
    let mut named: BTreeMap<&str, Vec<&Val>> = BTreeMap::new();
    for (key, value) in values(case) {
        if let Key::Named(name) = key {
            named.entry(name).or_default().push(value);
        }
    }
    let mut unvisited = groups(case);
    for (key, value) in values(case) {
        if matches!(key, Key::Root(name) if is_instances_root(name)) {
            unvisited.extend(within(value));
        }
    }
    let mut reached = BTreeSet::new();
    while let Some(decl) = unvisited.pop() {
        for bind in decl.bindings.values() {
            match bind {
                Bind::Input(name) if reached.insert(name.clone()) => {
                    let held = named.get(name.as_str()).into_iter().flatten();
                    unvisited.extend(held.flat_map(|value| within(value)));
                }
                Bind::Constant(value) => unvisited.extend(within(value)),
                _ => {}
            }
        }
    }
    reached
}

/// `case` with what the solve feature drew taken out: each solve group,
/// a member at its own step of a members value; the root of the
/// sibling instances; the inputs the groups and that root reach, and
/// every change to one; each demanded path at or below a group or that
/// root; and what the three-level feature drew, which it draws only with
/// solve on.
fn without_solve(case: &Case) -> Case {
    let drawn = solve_inputs(case);
    let kept = |key: &Key| match key {
        Key::Named(name) => !drawn.contains(name),
        Key::Root(name) => !is_instances_root(name),
        Key::Limit(_) => true,
    };
    let strip = |value: &Val| match value {
        Val::Members(members) => {
            let outside = members.iter().filter(|(at, _)| !is_group_step(at));
            let outside = outside.map(|(at, decl)| (at.clone(), decl.clone()));
            Val::Members(outside.collect())
        }
        other => other.clone(),
    };
    let is_outside =
        |path: &ModelPath| !is_instances_root(&path.root) && !path.steps.iter().any(is_group_step);
    let outside = |paths: &[ModelPath]| -> Vec<ModelPath> {
        let kept = paths.iter().filter(|path| is_outside(path));
        kept.cloned().collect()
    };
    let inputs = case
        .inputs
        .iter()
        .filter(|(key, _)| kept(key))
        .map(|(key, value)| (key.clone(), strip(value)))
        .collect();
    let events = case
        .events
        .iter()
        .map(|event| match event {
            HostEvent::Edit { from, changes } => HostEvent::Edit {
                from: *from,
                changes: changes
                    .iter()
                    .filter(|(key, _)| kept(key))
                    .map(|(key, value)| (key.clone(), value.as_ref().map(strip)))
                    .collect(),
            },
            HostEvent::Evaluate {
                on,
                paths,
                budget,
                then,
            } => HostEvent::Evaluate {
                on: *on,
                paths: outside(paths),
                budget: *budget,
                then: *then,
            },
            HostEvent::Together {
                first,
                second,
                then,
            } => HostEvent::Together {
                first: first.keeping(is_outside),
                second: second.keeping(is_outside),
                then: *then,
            },
            HostEvent::Drive {
                on,
                paths,
                turns,
                then,
            } => HostEvent::Drive {
                on: *on,
                paths: outside(paths),
                turns: *turns,
                then: *then,
            },
            HostEvent::Replace { of, paths } => HostEvent::Replace {
                of: *of,
                paths: outside(paths),
            },
            HostEvent::Trim => HostEvent::Trim,
            HostEvent::Fault { runs } => HostEvent::Fault { runs: *runs },
        })
        .collect();
    let under_three_levels = |path: &ModelPath| is_three_level_root(&path.root);
    Case { inputs, events }.without(drew, under_three_levels)
}

/// The solve feature draws from a stream of its own and names its
/// inputs apart, so a case drawn with it on, its draws taken out, is
/// the case drawn with it off: turning it on shifts no other feature's
/// draws, which would lose a shape the gate reached.
#[test]
fn with_solve_on_the_other_features_draw_as_they_do_with_it_off() {
    let solve_off = Features {
        solve: false,
        ..Features::every()
    };
    let mut with_a_group = 0;
    for seed in GATE_SEEDS {
        let case = without_faults(generate(seed, Features::every(), GATE_EVENTS));
        let case = without_revert_tail(case);
        with_a_group += usize::from(!groups(&case).is_empty());
        assert_eq!(
            without_solve(&case),
            without_faults(generate(seed, solve_off, GATE_EVENTS)),
            "seed {seed}"
        );
    }
    assert!(with_a_group > 0, "no gate case draws a solve group");
}

/// Whether the instances declared `a` and `b` bind the same members.
fn same_members(a: &Option<Decl>, b: &Option<Decl>) -> bool {
    let members = |instance: &Option<Decl>| {
        let decl = instance.as_ref()?;
        decl.bindings.get("members").cloned()
    };
    members(a).is_some() && members(a) == members(b)
}

/// The route the sibling-instance census needs, core-free: a solve
/// demanded by an unbudgeted Evaluate at a sibling instance of one an
/// earlier unbudgeted Evaluate demanded, the instances binding the same
/// members but declared otherwise; an Evaluate made one of a Together
/// counts, and the request opened with it, which demands no instance, does
/// not. The route is there by construction,
/// so every gate case reaches it but one with fewer than two
/// unbudgeted Evaluates, or one whose depth setting of 1 cuts an
/// instance's solve, two steps below its root, where it answers "too
/// deep" and runs no trial.
#[test]
fn the_gate_cases_demand_the_solves_of_sibling_instances_declared_otherwise_in_evaluations_of_their_own()
 {
    let mut counted = 0;
    let (mut too_few, mut cut, mut missed) = (Vec::new(), Vec::new(), Vec::new());
    for (seed, case) in gate_cases() {
        let snapshots = case.snapshots();
        let mut earlier: Vec<(ModelPath, Option<Decl>)> = Vec::new();
        let (mut reached, mut unbudgeted, mut too_deep) = (false, 0, false);
        for opening in case.events.iter().flat_map(HostEvent::evaluated) {
            let paths = opening.demanded();
            let demands_an_instance = paths.iter().any(|path| is_instances_root(&path.root));
            if opening.budget.is_some() || !demands_an_instance {
                continue;
            }
            unbudgeted += 1;
            let mut reference = Reference::new(snapshots[opening.on].clone());
            let mut solves = Vec::new();
            for path in &paths {
                let answer = reference.answer(path).expect("the case is valid");
                too_deep |= is_instances_root(&path.root)
                    && matches!(answer.outcome, Expect::Failure(Failure::TooDeep { .. }));
                let Some((instance, _)) = path.parent() else {
                    continue;
                };
                if matches!(answer.node, Some(ToyKind::Solve(_))) {
                    let declared = reference.declaration_at(&instance);
                    solves.push((path.clone(), declared.expect("the case is valid")));
                }
            }
            reached |= solves.iter().any(|(later, later_instance)| {
                earlier.iter().any(|(earlier, earlier_instance)| {
                    at_sibling_instances(earlier, later)
                        && earlier_instance != later_instance
                        && same_members(earlier_instance, later_instance)
                })
            });
            earlier.extend(solves);
        }
        match (reached, unbudgeted, too_deep) {
            (true, _, _) => counted += 1,
            (false, 0 | 1, _) => too_few.push(seed),
            (false, _, true) => cut.push(seed),
            (false, _, false) => missed.push(seed),
        }
    }
    assert!(
        counted > 0 && missed.is_empty(),
        "the gate cases at seeds {missed:?} hold two unbudgeted Evaluates, but none demands, \
         after another's, the solve of a sibling instance over one members source declared \
         otherwise, and no depth setting cuts them: the sibling-instance route is lost \
         ({counted} cases counted; excused: fewer than two unbudgeted Evaluates at {too_few:?}, \
         an instance's solve too deep at {cut:?})"
    );
}

#[test]
fn with_nested_off_every_view_opener_the_gate_seeds_draw_is_one_view_deep() {
    let nested_off = Features {
        nested: false,
        ..Features::every()
    };
    let mut trials = 0;
    for seed in GATE_SEEDS {
        let case = generate(seed, nested_off, GATE_EVENTS);
        assert_eq!(first_invalid(&case), None, "seed {seed}");
        let demanded: BTreeSet<_> = case.demanded().collect();
        for (snapshot, inputs) in case.snapshots().into_iter().enumerate() {
            let mut reference = Reference::new(inputs);
            for path in &demanded {
                reference.answer(path).expect("the case is valid");
            }
            for trial in reference.every_trial() {
                trials += 1;
                let opener = trial.answers().find(|(_, answer)| {
                    matches!(answer.node, Some(ToyKind::Solve(_) | ToyKind::Probe))
                });
                assert!(
                    opener.is_none(),
                    "seed {seed}, snapshot {snapshot}: a trial answered {opener:?}"
                );
            }
        }
    }
    assert!(trials > 0, "no gate case runs a trial");
}

#[test]
fn with_cycles_off_no_case_answers_cycle() {
    let cycles_off = [
        Features::structure(),
        Features {
            cycles: false,
            ..Features::every()
        },
    ];
    for features in cycles_off {
        for seed in GATE_SEEDS {
            let case = generate(seed, features, GATE_EVENTS);
            let demanded: BTreeSet<_> = case.demanded().collect();
            for inputs in case.snapshots() {
                let mut reference = Reference::new(inputs);
                for path in &demanded {
                    let outcome = reference.answer(path).map(|answer| answer.outcome);
                    assert_ne!(
                        outcome,
                        Ok(Expect::Failure(Failure::Cycle)),
                        "seed {seed}, {features:?}: {path:?}"
                    );
                }
            }
        }
    }
}

/// Every key an edit of `case` sets or removes.
fn edited_keys(case: &Case) -> impl Iterator<Item = &Key> {
    case.events.iter().flat_map(|event| match event {
        HostEvent::Edit { changes, .. } => changes.iter().map(|(key, _)| key).collect(),
        _ => Vec::new(),
    })
}

fn is_limit(key: &&Key) -> bool {
    matches!(key, Key::Limit(_))
}

fn is_limit_failure(outcome: &Result<Expect, Invalid>) -> bool {
    matches!(
        outcome,
        Ok(Expect::Failure(
            Failure::TooDeep { .. } | Failure::TooManyChildren { .. }
        ))
    )
}

#[test]
fn with_limits_off_no_case_holds_a_limit_key_or_answers_a_limit_failure() {
    let limits_off = [
        Features::structure(),
        Features {
            limits: false,
            ..Features::every()
        },
    ];
    for features in limits_off {
        for seed in GATE_SEEDS {
            let case = generate(seed, features, GATE_EVENTS);
            let mut keys = case.inputs.keys().chain(edited_keys(&case));
            let limit = keys.find(is_limit);
            assert_eq!(limit, None, "seed {seed}, {features:?}");
            let demanded: BTreeSet<_> = case.demanded().collect();
            for inputs in case.snapshots() {
                let mut reference = Reference::new(inputs);
                for path in &demanded {
                    let outcome = reference.answer(path).map(|answer| answer.outcome);
                    assert!(
                        !is_limit_failure(&outcome),
                        "seed {seed}, {features:?}: {path:?} answers {outcome:?}"
                    );
                }
            }
        }
    }
}

/// The budget of each request an Evaluate or a Together of `case` opens.
fn budgets(case: &Case) -> impl Iterator<Item = Option<u64>> {
    let evaluated = case.events.iter().flat_map(HostEvent::evaluated);
    evaluated.map(|opening| opening.budget)
}

#[test]
fn with_budgets_off_no_evaluate_has_a_budget() {
    let budgets_off = [
        Features::structure(),
        Features {
            budgets: false,
            ..Features::every()
        },
    ];
    for features in budgets_off {
        for seed in GATE_SEEDS {
            let case = generate(seed, features, GATE_EVENTS);
            let budgeted = budgets(&case).find(Option::is_some);
            assert_eq!(budgeted, None, "seed {seed}, {features:?}");
        }
    }
}

#[test]
fn the_gate_cases_set_limits_initially_and_by_edits() {
    let (mut initial, mut edited) = (0, 0);
    for (_, case) in gate_cases() {
        initial += case.inputs.keys().filter(is_limit).count();
        edited += edited_keys(&case).filter(is_limit).count();
    }
    assert!(initial > 0, "no gate case starts with a limit setting");
    assert!(edited > 0, "no gate case edits a limit setting");
}

#[test]
fn the_gate_cases_reach_every_kind_binding_and_event_shape() {
    let mut kinds = BTreeSet::new();
    let (mut pickers, mut passed) = (0, 0);
    let (mut drawn_divisors, mut blocked_pairs) = (0, 0);
    let (mut edits_off_latest, mut evaluations_off_latest) = (0, 0);
    let (mut zero_left, mut zero_ended) = (0, 0);
    let (mut budgeted, mut unfinished_chains) = (0, 0);
    let mut replaced = 0;
    for (seed, case) in gate_cases() {
        budgeted += budgets(&case).filter(Option::is_some).count();
        for decl in decls(&case) {
            kinds.insert(decl.kind);
            pickers +=
                usize::from(decl.kind == ToyKind::Cell && decl.bindings.contains_key("pick"));
            match (decl.kind, decl.bindings.get("divisor")) {
                (ToyKind::Cell, Some(Bind::Input(name))) if name.starts_with(BLOCKED_PAIR_ZERO) => {
                    blocked_pairs += 1
                }
                (ToyKind::Cell, Some(_)) => drawn_divisors += 1,
                _ => {}
            }
            passed += decl
                .bindings
                .values()
                .filter(|bind| matches!(bind, Bind::Passed(_)))
                .count();
        }
        let (mut latest, mut made_from) = (0, vec![None]);
        for event in &case.events {
            match event {
                HostEvent::Edit { from, .. } => {
                    edits_off_latest += usize::from(*from != latest);
                    latest += 1;
                    made_from.push(Some(*from));
                }
                HostEvent::Evaluate { .. } | HostEvent::Together { .. } => {
                    let evaluated = event.evaluated().into_iter();
                    let off_latest = evaluated.filter(|opening| opening.on != latest);
                    evaluations_off_latest += off_latest.count();
                }
                HostEvent::Drive {
                    turns: 0,
                    then: Then::Leave,
                    ..
                } => zero_left += 1,
                HostEvent::Drive {
                    turns: 0,
                    then: Then::End,
                    ..
                } => zero_ended += 1,
                HostEvent::Drive { .. } | HostEvent::Trim | HostEvent::Fault { .. } => {}
                HostEvent::Replace { .. } => replaced += 1,
            }
        }
        let before_demand_chain = demand_chain_start(&case)
            .unwrap_or_else(|| panic!("seed {seed}: the case holds no demand chain"));
        if let Some(HostEvent::Evaluate { on, .. }) = case.events[..before_demand_chain].last() {
            let from = made_from[*on];
            let left_live = |event: &HostEvent| {
                matches!(event, HostEvent::Drive { on: driven, then: Then::Leave, .. }
                    if Some(*driven) == from)
            };
            unfinished_chains += usize::from(case.events.iter().any(left_live));
        }
    }
    let all = [
        ToyKind::Cell,
        ToyKind::Scope,
        ToyKind::Guard,
        ToyKind::Collection,
        ToyKind::Shape(Claim::Deterministic),
        ToyKind::Shape(Claim::NotDeterministic),
        ToyKind::Measure,
        ToyKind::Call,
        ToyKind::Solve(Start::Cold),
        ToyKind::Solve(Start::Warm),
        ToyKind::Solved(PartType::Int),
        ToyKind::Solved(PartType::Flag),
        ToyKind::Probe,
        ToyKind::Warm,
        ToyKind::Slow,
    ];
    assert_eq!(kinds, BTreeSet::from(all));
    let counts = [
        ("pickers", pickers),
        ("drawn divisors", drawn_divisors),
        ("blocked pairs", blocked_pairs),
        ("passed bindings", passed),
        ("edits off the latest snapshot", edits_off_latest),
        (
            "evaluations off the latest snapshot",
            evaluations_off_latest,
        ),
        ("drives of no turns left live", zero_left),
        ("drives of no turns ended", zero_ended),
        ("evaluations with a budget", budgeted),
        ("unfinished chains", unfinished_chains),
        ("demand replacements", replaced),
    ];
    for (shape, count) in counts {
        assert!(count > 0, "the gate cases hold no {shape}");
    }
}
