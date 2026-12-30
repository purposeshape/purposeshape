//! The groups a problem's unknowns fall into, and the presence mark (PRD
//! solve-on-the-core 5.3 item 3; specification 1, "Group", "Link"), from
//! the relation already built for each unknown.
//!
//! The links are those the second output's pass groups a definition's
//! sources by (`AffectClosures::links` in reify-eval-source), taken here
//! from what each unknown reaches for the arguments and braces the instance
//! was given: each constraint named, own or one level below, links every
//! unknown it counts for; an instance below reached whole links every
//! unknown reaching it whole with every unknown reaching anything inside
//! it; each tie class of an instance below, whose inputs some link inside
//! it reads together at any depth, links every unknown reaching one of
//! those inputs; and each term of an objective of the problem, or of one its
//! instance writes in the braces of an instance below (#13156), links every
//! unknown that can affect it. Every guard and count is taken as "present
//! if": a link under a guard links as any other. Both sides take their
//! groups from the one function, `reify_eval_source::link_groups`.
//!
//! An unknown is marked where a guard it is listed under, or the guard it
//! is given under, can be affected by another unknown of its own group:
//! the sources the second output records for that guard
//! (`TableAffects::guard`, from `can_affect::guards_record`; for a claim's
//! hop guard, a cell of an instance on its path, the claim record's
//! `TableAffects::claims`, leaf ψ₄ #12087), named as the problem names
//! them.

use std::collections::{HashMap, HashSet};

use reify_core::{PathKey, PathName, PathStep};
use reify_eval_source::{
    BelowTies, CollectionMember, MemberTable, Source, TableAffects, TieClass, link_groups,
};

use crate::affect::{
    Affectors, BelowReach, Input, ObjectiveRelation, Reach, Reached, UnknownAffects, UnknownGroup,
};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::problem::{GuardAt, Problem};
use crate::step_map;

/// What the groups are found from.
pub(super) struct Listed<'a> {
    pub(super) problem: &'a Problem,
    /// Each unknown the problem lists, as a source of its tables, in the
    /// problem's order.
    pub(super) sources: &'a [(Source, UnknownName)],
    /// What each of them reaches, in the same order.
    pub(super) unknowns: &'a [UnknownAffects],
    pub(super) objectives: &'a [ObjectiveRelation],
    /// What can affect each term of an objective the instance writes in the
    /// braces of an instance below.
    pub(super) braces_terms: &'a [Affectors],
    /// The definition's member table.
    pub(super) table: &'a MemberTable,
    pub(super) own: &'a TableAffects,
    /// The relation of the braces its declarer wrote, where it wrote them.
    pub(super) braced: Option<&'a TableAffects>,
}

/// The groups of `listed`'s unknowns, in the problem's order, each with its
/// marked unknowns.
pub(super) fn of(listed: &Listed<'_>) -> Vec<UnknownGroup> {
    let count = listed.unknowns.len();
    let reaches: Vec<&Reach> = listed
        .unknowns
        .iter()
        .map(|unknown| &unknown.reach)
        .collect();
    let terms = listed
        .objectives
        .iter()
        .flat_map(|objective| &objective.terms)
        .map(|term| &term.affected_by)
        .chain(listed.braces_terms)
        .map(|affected_by| {
            affected_by
                .unknowns
                .iter()
                .filter_map(|unknown| position(listed.sources, unknown))
                .collect()
        });
    let alone = (0..count).map(|at| HashSet::from([at]));
    let found = link_groups(
        links(&reaches, &listed.own.below_ties)
            .into_iter()
            .chain(terms)
            .chain(alone),
    );
    let mut groups: Vec<Vec<usize>> = found
        .into_iter()
        .map(|group| {
            let mut members: Vec<usize> = group.into_iter().collect();
            members.sort_unstable();
            members
        })
        .collect();
    groups.sort_unstable_by_key(|members| members[0]);
    let group_of: HashMap<usize, usize> = groups
        .iter()
        .enumerate()
        .flat_map(|(group, members)| members.iter().map(move |&at| (at, group)))
        .collect();
    groups
        .iter()
        .map(|members| UnknownGroup {
            unknowns: members
                .iter()
                .map(|&at| listed.unknowns[at].unknown.clone())
                .collect(),
            marked: members
                .iter()
                .filter(|&&at| {
                    presence_affected_by(listed, at)
                        .into_iter()
                        .any(|other| other != at && group_of[&other] == group_of[&at])
                })
                .map(|&at| listed.unknowns[at].unknown.clone())
                .collect(),
        })
        .collect()
}

/// The links among the unknowns whose reaches are `reaches`, by their
/// positions: each constraint named, each instance below reached whole,
/// and each tie class of an instance below, with the unknowns it links.
fn links(reaches: &[&Reach], ties: &[BelowTies]) -> Vec<HashSet<usize>> {
    let mut by_constraint: HashMap<&ConstraintName, HashSet<usize>> = HashMap::new();
    for (at, reach) in reaches.iter().enumerate() {
        for constraint in &reach.constraints {
            by_constraint.entry(constraint).or_default().insert(at);
        }
    }
    let mut links: Vec<HashSet<usize>> = by_constraint.into_values().collect();
    for reach in reaches {
        for below in reach
            .below
            .iter()
            .filter(|below| below.reached == Reached::Whole)
        {
            let steps = below.steps.as_slice();
            links.push(
                (0..reaches.len())
                    .filter(|&other| reaches_inside(reaches[other], steps))
                    .collect(),
            );
        }
    }
    for below in ties {
        for class in &below.classes {
            links.push(
                (0..reaches.len())
                    .filter(|&at| {
                        inputs_at(reaches[at], &below.steps)
                            .iter()
                            .any(|input| holds(class, input))
                    })
                    .collect(),
            );
        }
    }
    links
}

/// Whether `class`, a tie class of an instance's inputs, holds `input`.
fn holds(class: &TieClass, input: &Input) -> bool {
    match input {
        Input::Parameter(name) => class.inputs.contains(name.as_str()),
        Input::Handed(path) => class.handed.contains(path),
        Input::Writer(_) => false,
    }
}

/// Each instance below that `reach` reaches inside which a constraint or a
/// term of an objective reads what reaches it, at any depth: one reached
/// whole; one of whose constraints `reach` names, its braces' included; one
/// with a tie class, which holds every input a link inside it reads, that
/// holds an input it is reached through. One reached through named inputs
/// is one whose definition the second output knows, so one `ties` does not
/// list holds no link that reads an input. A sub declared several times has
/// an entry in `ties` for each declaration, and is read inside where any
/// of them reads.
pub(super) fn read_inside(reach: &Reach, ties: &[BelowTies]) -> Vec<Vec<PathStep>> {
    let read = |below: &BelowReach| {
        let Reached::Inputs(inputs) = &below.reached else {
            return true;
        };
        let named = reach
            .constraints
            .iter()
            .any(|constraint| constraint.typed().starts_with(&below.steps));
        let tied = ties
            .iter()
            .filter(|ties| ties.steps == below.steps)
            .flat_map(|ties| &ties.classes)
            .any(|class| inputs.iter().any(|input| holds(class, input)));
        named || tied
    };
    reach
        .below
        .iter()
        .filter(|below| read(below))
        .map(|below| below.steps.clone())
        .collect()
}

/// Whether `reach` reaches anything inside the instance below at `steps`:
/// a constraint of it, or an instance at, above or below it.
fn reaches_inside(reach: &Reach, steps: &[PathStep]) -> bool {
    reach
        .constraints
        .iter()
        .any(|constraint| constraint.typed().starts_with(steps))
        || reach
            .below
            .iter()
            .any(|reached| reached.steps.starts_with(steps) || steps.starts_with(&reached.steps))
}

/// The inputs of the instance below at `steps` that `reach` reaches.
fn inputs_at(reach: &Reach, steps: &[PathStep]) -> Vec<Input> {
    reach
        .below
        .iter()
        .filter(|below| below.steps == steps)
        .filter_map(|below| match &below.reached {
            Reached::Inputs(inputs) => Some(inputs.clone()),
            Reached::Whole => None,
        })
        .flatten()
        .collect()
}

/// The positions, among `listed`'s unknowns, of those that can affect a
/// guard the unknown at `at` is present under or given under.
fn presence_affected_by(listed: &Listed<'_>, at: usize) -> Vec<usize> {
    let unknown = &listed.problem.unknowns[at];
    unknown
        .guards
        .iter()
        .chain(&unknown.given_under)
        .flat_map(|guard| guard_sources(listed, guard))
        .filter_map(|source| {
            listed
                .sources
                .iter()
                .position(|(listed, _)| *listed == source)
        })
        .collect()
}

/// The sources, in the problem's own terms, that can affect `guard`: an
/// own guard cell's; a guard of the braces the declarer wrote, where it
/// reads the instance's own members; a guard of braces the instance
/// writes for a sub or a keyed entry, where it reads the instance's names;
/// or a guard test of a hop of a claim the instance writes, a guard cell of
/// an instance on the claim's path, by the claim record. None for a guard
/// the second output records nothing of.
fn guard_sources(listed: &Listed<'_>, guard: &GuardAt) -> Vec<Source> {
    recorded_sources(listed.table, listed.own, listed.braced, guard).unwrap_or_default()
}

/// The sources [`guard_sources`] names for `guard`, or `None` where the
/// second output records nothing of it, so that a reader that must know
/// nothing can affect a guard tells "nothing" from "not recorded".
pub(super) fn recorded_sources(
    table: &MemberTable,
    own: &TableAffects,
    braced: Option<&TableAffects>,
    guard: &GuardAt,
) -> Option<Vec<Source>> {
    match guard.steps.as_slice() {
        [step] => {
            if let Some(k) = step_map::guard_index(step) {
                own.guard(k).map(<[Source]>::to_vec)
            } else if let Some(k) = step_map::braces_guard_index(step) {
                braced.and_then(|braced| braced.guard(k)).map(|sources| {
                    sources
                        .iter()
                        .filter(|source| matches!(source, Source::Member(_)))
                        .cloned()
                        .collect()
                })
            } else {
                None
            }
        }
        [sub, rest @ .., last] => {
            if let Some(k) = step_map::guard_index(last) {
                return hop_guard_sources(own, &guard.steps[..guard.steps.len() - 1], k, guard);
            }
            let (Some(sub), Some(k)) = (
                step_map::member_name(sub),
                step_map::braces_guard_index(last),
            ) else {
                return None;
            };
            let key = match rest {
                [] => None,
                [element] => match step_map::element_of(element) {
                    Some(reify_core::PathElement::Key(key)) => Some(key),
                    _ => return None,
                },
                _ => return None,
            };
            braces_written(table, &sub, key.as_ref())
                .and_then(|braces| braces.affects().guard(k).map(<[Source]>::to_vec))
                .map(|sources| {
                    sources
                        .into_iter()
                        .filter_map(|source| match source {
                            Source::Writer(read) => read.own_member().cloned().map(Source::Member),
                            Source::Member(_) | Source::Auto(_) | Source::Handed(_) => None,
                        })
                        .collect()
                })
        }
        [] => None,
    }
}

/// The sources the claim record of `own` holds for the guard numbered `k`
/// of the instance at `at` below, read as `guard` reads it: a hop guard
/// test of a claim whose hop is declared in that instance. The sources are
/// in the claimer's terms already, lifted through each instance on the
/// path. None where no claim records it.
fn hop_guard_sources(
    own: &TableAffects,
    at: &[reify_eval_core::Step],
    k: u64,
    guard: &GuardAt,
) -> Option<Vec<Source>> {
    own.claims
        .iter()
        .flat_map(|claim| &claim.hops)
        .filter(|hop| step_map::core_steps(&hop.steps).is_ok_and(|steps| steps == at))
        .flat_map(|hop| hop.declarations.iter().flatten())
        .find(|test| test.index == k && test.condition == guard.condition)
        .map(|test| test.sources.clone())
}

/// The braces `table` writes for its sub `sub`, or for its keyed entry
/// `key` of the collection `sub`; the first declaration's that has them.
fn braces_written<'t>(
    table: &'t MemberTable,
    sub: &PathName,
    key: Option<&PathKey>,
) -> Option<&'t MemberTable> {
    for member in table {
        if member.name.as_ref() == Some(sub) {
            let braces = match (key, &member.collection) {
                (None, _) => member.braces.as_ref(),
                (Some(key), Some(CollectionMember::Keyed(entries))) => entries
                    .iter()
                    .find(|entry| &entry.key == key)
                    .and_then(|entry| entry.braces.as_ref()),
                (Some(_), _) => None,
            };
            if braces.is_some() {
                return braces;
            }
        }
        if let Some(found) = member
            .branches
            .iter()
            .find_map(|branch| braces_written(branch, sub, key))
        {
            return Some(found);
        }
    }
    None
}

fn position(sources: &[(Source, UnknownName)], unknown: &UnknownName) -> Option<usize> {
    sources.iter().position(|(_, held)| held == unknown)
}
