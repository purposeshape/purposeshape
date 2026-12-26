//! What ties a group's unknowns into parts (docs/prds/solve-on-the-core.md
//! section 5.5 step 2; specification 1, "Link" and "Part"), read before
//! the solve's first trial. The one place that says it: a solve's body
//! takes the links from here and splits its group by them, and composes
//! none of its own.
//!
//! The links are composed by the relation's one composition for a part
//! ([`PartReach`]), one unknown of the group at a time, so they agree by
//! construction with what the walk under a trial reads and judges. An
//! unknown is tied to a link for each constraint of the owner that counts
//! for it ([`PartReach::counting`]), for each term of the owner's
//! objectives it uses ([`PartReach::uses`]), and for each instance one
//! level below that it reaches ([`PartReach::below`]), which ties every
//! unknown reaching it, whatever is inside it.
//!
//! Absence is judged before the first trial (specification 1, "Link",
//! PROPOSED), so only a link whose guards no unknown of the group can
//! affect is read: a constraint of the owner listed under such guards
//! ([`before_trial::link_presence`]), and an objective of the owner listed
//! under such guards, whose presence each of its terms takes. Both are
//! read by one mechanism ([`before_trial::guards_presence`]): a link read
//! absent ties nothing, one read undetermined ties, and a guard that fails
//! blocks the solve, naming it. Every other link is present, and ties: one
//! whose guards an unknown of the group can affect, or whose guards'
//! sources the second output does not record.

use reify_core::PathStep;
use reify_eval_core::Cx;

use crate::affect::Affectors;
use crate::before_trial::{self, LinkPresence, OwnProblem, ReadFailed};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::part_reach::PartReach;
use crate::problem::{GuardAt, GuardedLink, Problem};

/// A link among a group's unknowns: the unknowns of the group it ties, in
/// the group's order, and whether it is there, read before the first
/// trial. Only an absent one ties nothing.
// G-allow: reify-eval-solve's solve splits its group into parts by the links, leaving out an absent one
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupLink {
    pub tied: Vec<UnknownName>,
    pub presence: LinkPresence,
}

/// What a link is, in the relation's own vocabulary, so that each is
/// found once.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    /// A constraint of the owner, its own or its braces'.
    Constraint(ConstraintName),
    /// A term of an objective of the owner, by the objective's position
    /// and its own.
    Term { objective: usize, term: usize },
    /// An instance one level below, by typed steps, tying every unknown
    /// that reaches it.
    Below(Vec<PathStep>),
}

/// The links among the group of `unknowns`, an ordered list of
/// `problem`'s unknowns, each in the order it was first reached; failed
/// where a guard read before the first trial failed, naming it, which
/// blocks the solve.
// G-allow: reify-eval-solve's before_first_trial reads a group's links through it
pub async fn read(
    cx: &Cx,
    problem: &OwnProblem,
    unknowns: &[UnknownName],
) -> Result<Vec<GroupLink>, ReadFailed> {
    let constraints = before_trial::link_presence(cx, problem, unknowns).await?;
    let links = composed(problem, unknowns);
    let objectives = objectives_read(cx, problem.as_problem(), unknowns, &links).await?;
    Ok(links
        .into_iter()
        .map(|(key, tied)| {
            let presence = match &key {
                Key::Constraint(name) => found(&constraints, name),
                Key::Term { objective, .. } => found(&objectives, objective),
                Key::Below(_) => LinkPresence::Present,
            };
            GroupLink { tied, presence }
        })
        .collect())
}

/// The presence `read` lists for `link`; present where it lists none.
fn found<L: PartialEq>(read: &[(L, LinkPresence)], link: &L) -> LinkPresence {
    read.iter()
        .find(|(listed, _)| listed == link)
        .map_or(LinkPresence::Present, |(_, presence)| *presence)
}

/// Whether each objective of the owner, whose problem is `problem`, that a
/// term link among `links` uses is there, by its position: read before
/// the first trial, in the order the links first reach them, where no
/// unknown of the group of `unknowns` can affect its guards; failed where
/// a guard failed, naming it.
async fn objectives_read(
    cx: &Cx,
    problem: &Problem,
    unknowns: &[UnknownName],
    links: &[(Key, Vec<UnknownName>)],
) -> Result<Vec<(usize, LinkPresence)>, ReadFailed> {
    let mut read: Vec<(usize, LinkPresence)> = Vec::new();
    for (key, _) in links {
        let Key::Term { objective, .. } = key else {
            continue;
        };
        if read.iter().any(|(listed, _)| listed == objective) {
            continue;
        }
        let Some((guards, affectors)) = objective_guards(problem, *objective) else {
            continue;
        };
        if affectors
            .unknowns
            .iter()
            .any(|unknown| unknowns.contains(unknown))
        {
            continue;
        }
        read.push((*objective, before_trial::guards_presence(cx, guards).await?));
    }
    Ok(read)
}

/// The guards the objective at `objective` of `problem` is listed under,
/// and what can affect them; none where it is listed under no guard, or
/// where the second output does not record what can affect them, so that
/// it is never read.
fn objective_guards(problem: &Problem, objective: usize) -> Option<(&[GuardAt], &Affectors)> {
    problem
        .links
        .iter()
        .find(|link| link.link == GuardedLink::Objective(objective))
        .and_then(|link| Some((link.guards.as_slice(), link.affected_by.as_ref()?)))
}

/// Each link among `unknowns` at the owner, with the unknowns it ties.
fn composed(problem: &OwnProblem, unknowns: &[UnknownName]) -> Vec<(Key, Vec<UnknownName>)> {
    let relation = problem.relation();
    let mut links: Vec<(Key, Vec<UnknownName>)> = Vec::new();
    for unknown in unknowns {
        let reach = PartReach::of_part(std::slice::from_ref(unknown));
        for name in reach.counting(relation) {
            tie(&mut links, Key::Constraint(name), unknown);
        }
        for (objective, term) in reach.uses(relation) {
            tie(&mut links, Key::Term { objective, term }, unknown);
        }
        for (steps, _) in reach.below(relation) {
            tie(&mut links, Key::Below(steps), unknown);
        }
    }
    links
}

/// Ties `unknown` to the link `key`, found once.
fn tie(links: &mut Vec<(Key, Vec<UnknownName>)>, key: Key, unknown: &UnknownName) {
    match links.iter_mut().find(|(listed, _)| *listed == key) {
        Some((_, tied)) => {
            if !tied.contains(unknown) {
                tied.push(unknown.clone());
            }
        }
        None => links.push((key, vec![unknown.clone()])),
    }
}
