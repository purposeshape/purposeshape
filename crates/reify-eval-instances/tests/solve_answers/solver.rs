//! The solver under test, run once: a program written with `auto` on a
//! fresh host, its lists in one order of candidates, its paths asked in
//! one order of requests, and everything it said recorded. This is the only
//! place that knows the solver under test is the reference: its kinds are
//! the ones `program.rs` loads.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::{
    BodyRuns, CoreReport, DecisionAnswer, DemandError, Host, HostAnswer, Loaded,
};

use crate::case::UnknownAt;
use crate::design::Design;
use crate::orders::Order;

/// A host's answer at a path, or why the path cannot be asked.
pub type Answered = Result<HostAnswer, DemandError>;

/// What a run asks after the decisions: the counting constraints, the
/// constraints that count for no unknown, and the owner's summary.
pub struct Asked<'a> {
    pub constraints: &'a [InstancePath],
    pub uncounted: &'a [InstancePath],
    pub summary: &'a InstancePath,
}

/// What the solver said of one unknown.
#[derive(Debug, Clone)]
pub struct UnknownSaid {
    pub unknown: UnknownAt,
    /// Its decision node's answer.
    pub decision: Answered,
    /// Its own cell.
    pub cell: Answered,
    /// `Host::solve`'s answer for its group.
    pub solve: Answered,
    /// Its entry in that answer, where it has one.
    pub entry: Option<DecisionAnswer>,
}

/// What one owner's planning node said.
#[derive(Debug, Clone)]
pub struct OwnerSaid {
    pub owner: InstancePath,
    pub planning: Answered,
}

/// Everything one run recorded.
#[derive(Debug, Clone)]
pub struct Said {
    pub order: String,
    pub unknowns: Vec<UnknownSaid>,
    pub owners: Vec<OwnerSaid>,
    /// The bodies run from loading until every decision was asked.
    pub solving: BodyRuns,
    /// Each constraint asked after the decisions, with its answer.
    pub verdicts: Vec<(InstancePath, Answered)>,
    pub summary: Answered,
    /// The bodies run while the counting constraints were asked, after the
    /// decisions; the summary is asked after this window closes.
    pub final_state: BodyRuns,
    pub reports: Vec<CoreReport>,
}

/// Runs `design` written with `auto` under `order`, asking each of
/// `unknowns`, then each of `uncounted`, which no trial reads, then each of
/// `constraints`, then the summary at `summary`; or why it cannot be
/// loaded.
pub fn run(
    design: &Design,
    unknowns: &[UnknownAt],
    asked: &Asked,
    order: &Order,
) -> Result<Said, String> {
    let Asked {
        constraints,
        uncounted,
        summary,
    } = asked;
    let (mut host, loaded) = order.candidates.applied(design).with_auto().loaded()?;
    let start = host.body_runs();
    for first in &order.requests.first {
        let _ = host.answer(&loaded, first);
    }
    let said: Vec<UnknownSaid> = unknowns
        .iter()
        .map(|unknown| unknown_said(&mut host, &loaded, unknown))
        .collect();
    let mut owners: Vec<OwnerSaid> = Vec::new();
    for unknown in unknowns {
        if owners.iter().any(|said| said.owner == unknown.owner) {
            continue;
        }
        let planning = host.answer(&loaded, &solves_of(&unknown.owner));
        owners.push(OwnerSaid {
            owner: unknown.owner.clone(),
            planning,
        });
    }
    let solving = host.body_runs().since(&start);
    for at in *uncounted {
        let _ = host.answer(&loaded, at);
    }
    let counted = host.body_runs();
    let verdicts = constraints
        .iter()
        .map(|at| (at.clone(), host.answer(&loaded, at)))
        .collect();
    let final_state = host.body_runs().since(&counted);
    let summary = host.answer(&loaded, summary);
    Ok(Said {
        order: order.name(),
        unknowns: said,
        owners,
        solving,
        verdicts,
        summary,
        final_state,
        reports: host.take_reports(),
    })
}

fn unknown_said(host: &mut Host, loaded: &Loaded, unknown: &UnknownAt) -> UnknownSaid {
    let decision = host.answer(loaded, &unknown.decision_node());
    let cell = host.answer(loaded, &unknown.at);
    let solve = host.solve(loaded, &unknown.at);
    let own = unknown.below_owner();
    let entry = match &solve {
        Ok(HostAnswer::Solve(answer)) => answer
            .decisions
            .iter()
            .find(|(at, _)| *at == own)
            .map(|(_, decision)| decision.clone()),
        _ => None,
    };
    UnknownSaid {
        unknown: unknown.clone(),
        decision,
        cell,
        solve,
        entry,
    }
}

/// The planning node of `owner`.
pub fn solves_of(owner: &InstancePath) -> InstancePath {
    owner
        .then(PathStep::Solves)
        .unwrap_or_else(|error| panic!("`{owner}` has a planning node: {error}"))
}

/// The summary of the instance at `instance`.
pub fn summary_of(instance: &InstancePath) -> InstancePath {
    instance
        .then(PathStep::Summary)
        .unwrap_or_else(|error| panic!("`{instance}` has a summary: {error}"))
}
