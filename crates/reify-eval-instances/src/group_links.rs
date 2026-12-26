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
//! A constraint of the owner listed under guards that no unknown of the
//! group can affect is read before the first trial
//! ([`before_trial::link_presence`]): one read absent ties nothing. Every
//! other link is present, and ties.

use reify_core::PathStep;
use reify_eval_core::Cx;

use crate::before_trial::{self, LinkPresence, OwnProblem, ReadFailed};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::part_reach::PartReach;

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
    let read = before_trial::link_presence(cx, problem, unknowns).await?;
    Ok(composed(problem, unknowns)
        .into_iter()
        .map(|(key, tied)| {
            let presence = match &key {
                Key::Constraint(name) => read
                    .iter()
                    .find(|(listed, _)| listed == name)
                    .map_or(LinkPresence::Present, |(_, presence)| *presence),
                Key::Term { .. } | Key::Below(_) => LinkPresence::Present,
            };
            GroupLink { tied, presence }
        })
        .collect())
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
