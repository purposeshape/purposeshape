//! The duties one run must keep with itself:
//!
//! - 3, tried whole (catalogue S2, the measure of scenario K7): asking the
//!   constraints that count for the level's parts after the decisions runs
//!   no body of a kind `instances.*` that ran while the decisions were
//!   asked. Only those constraints are asked inside the measured window.
//!   The reference's last trial reads the constraints that count and no
//!   term (`reify-eval-solve`'s `last_trial.rs` judges with
//!   `Terms::Skipped`), while the owner's summary reads every member of
//!   the owner, so a member that only an objective reads (a term's cell, a
//!   `let` a `minimize` names) or that nothing reads is first worked out
//!   when the summary asks for it, which counted by kind looks like a body
//!   run again. So the owner's summary is asked after the window closes,
//!   and duty 8 and the rest still see it. Two narrowings, each for a body
//!   no trial runs:
//!   - the owner's constraints that count for no present unknown are asked
//!     after the decisions and before the measure starts, outside both
//!     windows: no trial reads them, so their bodies run first in the final
//!     state whatever the solve does;
//!   - where any solve of the run, the owner's or one below it, answers its
//!     own failure, the measure is not taken: such a solve runs no last
//!     trial (the plan's 5.5, step 6), so its final state holds nothing a
//!     trial worked out.
//! - 4, one decider (catalogue S4): the owner's planning node holds each
//!   present unknown in exactly one group; its decision node, its entry in
//!   the solve's answer and its cell agree; an absent unknown's cell is
//!   absent and it has no decision.
//! - 7, parts: the judge's parts are those the solve's answer records.
//! - 8, quiet: the host's core reported nothing of itself.

use reify_core::PathStep;
use reify_eval_instances::{AnswerFailure, DecisionAnswer, HostAnswer};

use crate::duties::Scene;
use crate::program::path;
use crate::solver::{Said, UnknownSaid};
use crate::words;

pub fn tried_whole(scene: &Scene, said: &Said) -> Vec<String> {
    let mut broken = Vec::new();
    if !matches!(said.summary, Ok(HostAnswer::Summary(_))) {
        broken.push(scene.broke(
            "tried whole",
            &said.order,
            "the owner's summary",
            &words::answered(&said.summary),
            "a summary",
        ));
    }
    let failed = said.unknowns.iter().any(|unknown| {
        matches!(
            unknown.decision,
            Ok(HostAnswer::Failed(AnswerFailure::Solve(_)))
        )
    });
    if failed {
        return broken;
    }
    let ran_again: Vec<(&str, u64)> = said
        .final_state
        .by_kind()
        .filter(|(kind, runs)| {
            kind.starts_with("instances.") && *runs > 0 && said.solving.of_kind(kind) > 0
        })
        .collect();
    if !ran_again.is_empty() {
        broken.push(scene.broke(
            "tried whole",
            &said.order,
            "the counting constraints",
            &format!("ran again after the decisions: {}", runs_words(&ran_again)),
            "no body of a kind the solve ran",
        ));
    }
    broken
}

pub fn one_decider(scene: &Scene, said: &Said, present: &[usize], absent: &[usize]) -> Vec<String> {
    let mut broken = Vec::new();
    let grouped = grouped(scene, said);
    for &u in present {
        let own = below_owner(scene, u);
        let times = grouped.iter().filter(|steps| **steps == own).count();
        if times != 1 {
            broken.push(scene.broke(
                "one decider",
                &said.order,
                scene.slot(u),
                &format!("{times} groups of the planning node holding it"),
                "exactly one",
            ));
        }
        if let Some(disagreement) = disagreement(scene.of(said, u)) {
            broken.push(scene.broke(
                "one decider",
                &said.order,
                scene.slot(u),
                &disagreement,
                "its decision node, its entry in the solve's answer and its cell agreeing",
            ));
        }
    }
    for &u in absent {
        let unknown = scene.of(said, u);
        let has_decision = matches!(unknown.decision, Ok(HostAnswer::Decision(_)));
        if has_decision || !matches!(unknown.cell, Ok(HostAnswer::Absent)) {
            broken.push(scene.broke(
                "one decider",
                &said.order,
                scene.slot(u),
                &format!(
                    "decision {} and cell {}",
                    words::answered(&unknown.decision),
                    words::answered(&unknown.cell)
                ),
                "an absent cell and no decision, for an absent unknown",
            ));
        }
    }
    broken
}

/// Where the decision node, the entry and the cell of one unknown
/// disagree, in words.
fn disagreement(unknown: &UnknownSaid) -> Option<String> {
    let agree = match &unknown.decision {
        Ok(HostAnswer::Decision(decision)) => {
            let cell_agrees = match (decision, &unknown.cell) {
                (DecisionAnswer::Decided { value, .. }, Ok(HostAnswer::Value(cell))) => {
                    cell == value
                }
                (DecisionAnswer::NotDecided(_), Ok(HostAnswer::Value(cell))) => cell.is_undef(),
                _ => false,
            };
            cell_agrees && unknown.entry.as_ref() == Some(decision)
        }
        Ok(HostAnswer::Failed(failure)) => {
            unknown.cell == Ok(HostAnswer::Failed(failure.clone())) && unknown.entry.is_none()
        }
        _ => false,
    };
    (!agree).then(|| {
        format!(
            "decision {}, entry {}, cell {}",
            words::answered(&unknown.decision),
            unknown
                .entry
                .as_ref()
                .map_or("none".to_owned(), words::decision),
            words::answered(&unknown.cell)
        )
    })
}

/// Every unknown the owner's planning node groups, each as its steps
/// below the owner.
fn grouped(scene: &Scene, said: &Said) -> Vec<Vec<PathStep>> {
    let owner = scene.design.owner_path();
    said.owners
        .iter()
        .filter(|planning| planning.owner == owner)
        .flat_map(|planning| match &planning.planning {
            Ok(HostAnswer::Planning(answer)) => answer.groups.clone(),
            _ => Vec::new(),
        })
        .flat_map(|group| group.unknowns)
        .collect()
}

fn below_owner(scene: &Scene, u: usize) -> Vec<PathStep> {
    let owner = scene.design.owner_path().steps().len();
    path(scene.design.unknowns[u].at).steps()[owner..].to_vec()
}

/// Duty 7: `parts`, each as the design's unknowns by index, against the
/// parts the solve's answers record for `present`, as sets of sets. A
/// present unknown whose solve answered no result records none.
pub fn parts(scene: &Scene, said: &Said, present: &[usize], parts: &[Vec<usize>]) -> Vec<String> {
    let mut recorded: Vec<Vec<usize>> = Vec::new();
    for &u in present {
        let Ok(HostAnswer::Solve(answer)) = &scene.of(said, u).solve else {
            return Vec::new();
        };
        for part in &answer.parts {
            let mut indices: Vec<usize> = part
                .unknowns
                .iter()
                .filter_map(|steps| {
                    present
                        .iter()
                        .copied()
                        .find(|&v| below_owner(scene, v) == *steps)
                })
                .collect();
            indices.sort_unstable();
            if !recorded.contains(&indices) {
                recorded.push(indices);
            }
        }
    }
    let mut expected: Vec<Vec<usize>> = parts
        .iter()
        .map(|part| {
            let mut part = part.clone();
            part.sort_unstable();
            part
        })
        .collect();
    expected.sort();
    recorded.sort();
    if expected == recorded {
        return Vec::new();
    }
    let named = |sets: &[Vec<usize>]| -> String {
        let sets: Vec<Vec<&str>> = sets
            .iter()
            .map(|set| set.iter().map(|&u| scene.slot(u)).collect())
            .collect();
        format!("{sets:?}")
    };
    vec![scene.broke(
        "parts",
        &said.order,
        "the level's unknowns",
        &format!("parts {}", named(&recorded)),
        &format!("parts {}", named(&expected)),
    )]
}

pub fn quiet(scene: &Scene, said: &Said) -> Vec<String> {
    if said.reports.is_empty() {
        return Vec::new();
    }
    vec![scene.broke(
        "quiet",
        &said.order,
        "the host's core",
        &format!("reports of itself {:?}", said.reports),
        "none",
    )]
}

/// Each kind with its count of runs, `instances.cell × 2`.
fn runs_words(runs: &[(&str, u64)]) -> String {
    runs.iter()
        .map(|(kind, count)| format!("{kind} × {count}"))
        .collect::<Vec<_>>()
        .join(", ")
}
