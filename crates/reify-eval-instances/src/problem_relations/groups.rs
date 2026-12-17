//! The groups a problem's unknowns fall into, and the presence mark (PRD
//! solve-on-the-core 5.3 item 3; specification 1, "Group", "Link"), from
//! the relation already built for each unknown.
//!
//! Two unknowns share a link where a constraint counts for both: the same
//! constraint named, own or one level below; one of them reaching an
//! instance below whole while the other reaches anything inside it; or
//! both reaching inputs of one tie class of an instance below, which some
//! link inside it reads together, at any depth. A term of an objective of
//! the problem links every unknown that can affect it. Every guard and
//! count is taken as "present if": a link under a guard links as any other.
//! The groups are the connected components.
//!
//! An unknown is marked where a guard it is listed under, or the guard it
//! is given under, can be affected by another unknown of its own group:
//! the sources the second output records for that guard (step-10 of leaf
//! γ₁'s plan), named as the problem names them.

use reify_core::{PathKey, PathName, PathStep};
use reify_eval_source::{BelowTies, CollectionMember, MemberTable, Source, TableAffects};

use crate::affect::{ObjectiveRelation, Reach, Reached, UnknownAffects, UnknownGroup};
use crate::constraint_name::UnknownName;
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
    let mut roots = Components::new(count);
    for i in 0..count {
        for j in i + 1..count {
            let (a, b) = (&listed.unknowns[i].reach, &listed.unknowns[j].reach);
            if share_a_link(a, b, &listed.own.below_ties) {
                roots.join(i, j);
            }
        }
    }
    for term in listed
        .objectives
        .iter()
        .flat_map(|objective| &objective.terms)
    {
        let held: Vec<usize> = term
            .affected_by
            .unknowns
            .iter()
            .filter_map(|unknown| position(listed.sources, unknown))
            .collect();
        for pair in held.windows(2) {
            roots.join(pair[0], pair[1]);
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..count {
        let root = roots.root(i);
        match groups.iter_mut().find(|(held, _)| *held == root) {
            Some((_, members)) => members.push(i),
            None => groups.push((root, vec![i])),
        }
    }
    groups
        .into_iter()
        .map(|(root, members)| UnknownGroup {
            unknowns: members
                .iter()
                .map(|&i| listed.unknowns[i].unknown.clone())
                .collect(),
            marked: members
                .iter()
                .filter(|&&i| {
                    presence_affected_by(listed, i)
                        .into_iter()
                        .any(|j| j != i && roots.root(j) == root)
                })
                .map(|&i| listed.unknowns[i].unknown.clone())
                .collect(),
        })
        .collect()
}

/// Whether a constraint counts for both `a` and `b`, by what each reaches.
fn share_a_link(a: &Reach, b: &Reach, ties: &[BelowTies]) -> bool {
    a.constraints
        .iter()
        .any(|constraint| b.constraints.contains(constraint))
        || inside_whole(a, b)
        || inside_whole(b, a)
        || tied_below(a, b, ties)
}

/// Whether `whole` reaches an instance below whole that `other` reaches
/// anything inside.
fn inside_whole(whole: &Reach, other: &Reach) -> bool {
    whole
        .below
        .iter()
        .filter(|below| below.reached == Reached::Whole)
        .any(|below| {
            let steps = below.steps.as_slice();
            other
                .constraints
                .iter()
                .any(|constraint| constraint.typed().starts_with(steps))
                || other.below.iter().any(|reached| {
                    reached.steps.starts_with(steps) || steps.starts_with(&reached.steps)
                })
        })
}

/// Whether `a` and `b` reach inputs of one tie class of an instance below.
fn tied_below(a: &Reach, b: &Reach, ties: &[BelowTies]) -> bool {
    let inputs = |reach: &'_ Reach, steps: &[PathStep]| -> Vec<PathName> {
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
    };
    ties.iter().any(|below| {
        let (of_a, of_b) = (inputs(a, &below.steps), inputs(b, &below.steps));
        below.classes.iter().any(|class| {
            of_a.iter().any(|input| class.contains(input.as_str()))
                && of_b.iter().any(|input| class.contains(input.as_str()))
        })
    })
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
/// reads the instance's own members; or a guard of braces the instance
/// writes for a sub or a keyed entry, where it reads the instance's names.
/// None for a guard the second output records nothing of.
fn guard_sources(listed: &Listed<'_>, guard: &GuardAt) -> Vec<Source> {
    match guard.steps.as_slice() {
        [step] => {
            if let Some(k) = step_map::guard_index(step) {
                listed
                    .own
                    .guard(k)
                    .map(<[Source]>::to_vec)
                    .unwrap_or_default()
            } else if let Some(k) = step_map::braces_guard_index(step) {
                listed
                    .braced
                    .and_then(|braced| braced.guard(k))
                    .into_iter()
                    .flatten()
                    .filter(|source| matches!(source, Source::Member(_)))
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            }
        }
        [sub, rest @ .., last] => {
            let (Some(sub), Some(k)) = (
                step_map::member_name(sub),
                step_map::braces_guard_index(last),
            ) else {
                return Vec::new();
            };
            let key = match rest {
                [] => None,
                [element] => match step_map::element_of(element) {
                    Some(reify_core::PathElement::Key(key)) => Some(key),
                    _ => return Vec::new(),
                },
                _ => return Vec::new(),
            };
            braces_written(listed.table, &sub, key.as_ref())
                .and_then(|braces| braces.reads().affects.guard(k).map(<[Source]>::to_vec))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|source| match source {
                    Source::Writer(name) => Some(Source::Member(name)),
                    Source::Member(_) | Source::Auto(_) => None,
                })
                .collect()
        }
        [] => Vec::new(),
    }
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

/// Connected components over positions, by union of roots.
struct Components(Vec<usize>);

impl Components {
    fn new(count: usize) -> Self {
        Self((0..count).collect())
    }

    fn root(&self, mut at: usize) -> usize {
        while self.0[at] != at {
            at = self.0[at];
        }
        at
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        let (low, high) = if a < b { (a, b) } else { (b, a) };
        self.0[high] = low;
    }
}
