//! What the engine shows the judge of each seed, and what the solver says
//! of it under each order, printed under `--nocapture`. It judges nothing:
//! it fails only where the evidence or a run cannot be had at all.

use std::time::Instant;

use reify_core::InstancePath;
use reify_eval_instances::{DecisionAnswer, HostAnswer, ReasonAnswer};

use crate::case::{Case, Context};
use crate::evidence::LevelEvidence;
use crate::families::seeds;
use crate::orders::{gate_candidates, paired, requests};
use crate::solver::{Answered, Said, run, summary_of};

#[test]
fn each_seed_as_the_engine_shows_it_and_as_the_solver_answers_it() {
    let started = Instant::now();
    let mut hosts = 0;
    for case in seeds::cases() {
        println!(
            "=== {} ===\n{}",
            case.name,
            case.all_auto().with_auto().text
        );
        let mut constraints = Vec::new();
        for owner in case.levels() {
            for context in case.contexts(owner) {
                let mut evidence = LevelEvidence::read(&case, &context).unwrap_or_else(|why| {
                    panic!("{}: could not be judged: {why}", case.describe(&context))
                });
                hosts += 2 * evidence.readings.len() + 1;
                print_evidence(&case, &context, &mut evidence);
                let own: Vec<InstancePath> = evidence
                    .constraints
                    .iter()
                    .map(|(at, _)| at.clone())
                    .collect();
                if !context.held.is_empty() {
                    hosts += 1;
                    print_level_run(&case, &context, &own);
                }
                for at in own {
                    if !constraints.contains(&at) {
                        constraints.push(at);
                    }
                }
            }
        }
        hosts += print_all_auto_runs(&case, &constraints);
    }
    let wall = started.elapsed();
    println!(
        "hosts made: {hosts}; wall {:.2} s, {:.1} ms a host",
        wall.as_secs_f64(),
        wall.as_secs_f64() * 1000.0 / hosts as f64
    );
}

fn print_evidence(case: &Case, context: &Context, evidence: &mut LevelEvidence) {
    println!("--- evidence: {} ---", case.describe(context));
    let slot = |u: usize| evidence.design.unknowns[u].slot;
    println!(
        "present {:?}, absent {:?}",
        evidence
            .present
            .iter()
            .map(|&u| slot(u))
            .collect::<Vec<_>>(),
        evidence.absent.iter().map(|&u| slot(u)).collect::<Vec<_>>()
    );
    for (at, by) in &evidence.constraints {
        println!("counting `{at}` for present unknowns {by:?}");
    }
    for (term, by) in &evidence.terms {
        println!("used term {term:?} for present unknowns {by:?}");
    }
    println!("links {:?}", evidence.links());
    let all: Vec<usize> = (0..evidence.present.len()).collect();
    println!("(all present unknowns as one part; the parts are the definition's, in Phase B)");
    let part = evidence.part(&all);
    println!(
        "part of design unknowns {:?}: constraints {:?}, terms {:?}",
        part.unknowns,
        part.constraints
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        part.terms
    );
    println!("problem {:?}", part.problem);
    for (candidate, trial) in &part.candidates {
        println!("  candidate {candidate:?}: {trial:?}");
    }
    println!(
        "unjudged {:?}; a link reaching two parts {:?}",
        part.unjudged, part.reaches_two_parts
    );
}

fn print_level_run(case: &Case, context: &Context, constraints: &[InstancePath]) {
    let design = case.level(context);
    let unknowns = case.unknowns_in(context);
    let order = paired(
        &gate_candidates(&design)[..1],
        &requests(&unknowns, &summary_of(case.root), constraints)[..1],
    );
    let said = run(&design, &unknowns, constraints, &order[0])
        .unwrap_or_else(|why| panic!("{}: {why}", case.describe(context)));
    println!("solver, {} with `auto`:", case.describe(context));
    print_said(&said);
}

/// Runs the all-`auto` program under every gate order and prints what was
/// said; how many hosts that made.
fn print_all_auto_runs(case: &Case, constraints: &[InstancePath]) -> usize {
    let design = case.all_auto();
    let context = Context {
        owner: case.levels()[0],
        held: Vec::new(),
    };
    let unknowns = case.unknowns_in(&context);
    let orders = paired(
        &gate_candidates(&design),
        &requests(&unknowns, &summary_of(case.root), constraints),
    );
    println!("--- solver, all `auto`, {} orders ---", orders.len());
    for order in &orders {
        let said = run(&design, &unknowns, constraints, order)
            .unwrap_or_else(|why| panic!("{}: {why}", case.name));
        print_said(&said);
    }
    orders.len()
}

fn print_said(said: &Said) {
    println!("  [{}]", said.order);
    for unknown in &said.unknowns {
        println!(
            "    {}: decision {}; cell {}; entry {}",
            unknown.unknown.slot,
            compact(&unknown.decision),
            compact(&unknown.cell),
            unknown.entry.as_ref().map_or("none".to_owned(), decision)
        );
        if let Ok(HostAnswer::Solve(solve)) = &unknown.solve {
            let parts: Vec<_> = solve.parts.iter().map(|part| &part.unknowns).collect();
            println!("      its solve's parts {parts:?}");
        }
    }
    for owner in &said.owners {
        println!(
            "    `{}` planning {}",
            owner.owner,
            compact(&owner.planning)
        );
    }
    let ran_again: Vec<(&str, u64)> = said
        .final_state
        .by_kind()
        .filter(|(kind, runs)| {
            kind.starts_with("instances.") && *runs > 0 && said.solving.of_kind(kind) > 0
        })
        .collect();
    let verdicts: Vec<String> = said
        .verdicts
        .iter()
        .map(|(at, answer)| format!("`{at}` {}", compact(answer)))
        .collect();
    println!(
        "    after: {}; summary {}; ran again {ran_again:?}; reports {}",
        verdicts.join(", "),
        compact(&said.summary),
        said.reports.len()
    );
}

fn compact(answer: &Answered) -> String {
    match answer {
        Ok(HostAnswer::Decision(decided)) => decision(decided),
        Ok(HostAnswer::Value(value)) => format!("{value:?}"),
        Ok(HostAnswer::Summary(summary)) => format!("{:?}", summary.totals()),
        other => format!("{other:?}"),
    }
}

fn decision(answer: &DecisionAnswer) -> String {
    match answer {
        DecisionAnswer::Decided { value, .. } => format!("decided {value:?}"),
        DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits { .. }) => "no value fits".to_owned(),
        DecisionAnswer::NotDecided(ReasonAnswer::NotUnique { shown }) => {
            format!("not unique {shown:?}")
        }
        DecisionAnswer::NotDecided(ReasonAnswer::NoneFound { stopped_by, .. }) => {
            format!("none found ({stopped_by:?})")
        }
        DecisionAnswer::NotDecided(other) => format!("{other:?}"),
    }
}
