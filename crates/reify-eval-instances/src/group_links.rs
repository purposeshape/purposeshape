//! What ties a group's unknowns into parts (docs/prds/solve-on-the-core.md
//! section 5.5 step 2; specification 1, "Link" and "Part"), read before
//! the solve's first trial. The one place that says it: a solve's body
//! takes the links from here and splits its group by them, and composes
//! none of its own.
//!
//! The links are composed by the relation's one composition for a part
//! ([`PartReach`]), one unknown of the group at a time, so they agree by
//! construction with what the walk under a trial reads and judges. At the
//! owner, an unknown is tied to a link for each verdict that counts for it,
//! a constraint's or a block's element's ([`PartReach::counting`]), and for
//! each term of the owner's objectives it uses ([`PartReach::uses`]).
//!
//! An instance one level below that unknowns of the group reach
//! ([`PartReach::below`]) is EXPANDED into the links inside it where all of
//! these hold: every unknown reaching it reaches it through inputs, never
//! whole, so that no unknown can affect whether it exists; the owner's
//! problem declares it once, a sub or a typed connect's connector; and its
//! problem, which is read from source alone, reads a value before the first
//! trial. There each reaching unknown is tied, by the same composition at
//! what it reaches of the instance, to a link for each of the instance's
//! constraints that counts for it, each term of the instance's objectives
//! it uses, and each instance one level further down that it reaches, which
//! is one link whole. Every other instance below is one link whole, tying
//! every unknown that reaches it, whatever is inside it: one reached whole,
//! a keyed entry, a list collection's element, a made instance (whose
//! existence is read only from its maker cell, which can read the group's
//! unknowns), and one whose problem does not read a value. So expansion is
//! one level deep, and where it cannot tell, a link ties.
//!
//! Absence is judged before the first trial (specification 1, "Link",
//! PROPOSED), so only a link whose guards no unknown of the group can
//! affect is read, by one mechanism ([`before_trial::guards_presence`]):
//! a constraint of the owner listed under such guards
//! ([`before_trial::link_presence`]), and an objective listed under such
//! guards, the owner's or an expanded instance's, whose presence each of
//! its terms takes. An expanded instance's objective is read only where
//! what can affect its guards names no unknown of that instance and no
//! input a reaching unknown moves. A link read absent ties nothing, one
//! read undetermined ties, and a guard that fails blocks the solve, naming
//! it. Every other link is present, and ties: one whose guards an unknown
//! can affect, one whose guards' sources the second output does not
//! record, and every constraint of an expanded instance, which is never
//! read for presence.

use std::collections::HashSet;
use std::hash::Hash;
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use reify_core::PathStep;
use reify_eval_core::{Cx, Ref, Step};

use crate::affect::{Affectors, ProblemRelation};
use crate::before_trial::{self, LinkPresence, OwnProblem, ReadFailed};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::core_seam::{self, Read};
use crate::part_reach::PartReach;
use crate::problem::{ChildInstances, GuardAt, GuardedLink, Problem};
use crate::relation_index::RelationIndex;
use crate::relation_steps::step;
use crate::step_map;

/// A link among a group's unknowns: the unknowns of the group it ties, in
/// the group's order, and whether it is there, read before the first
/// trial. Only an absent one ties nothing.
// G-allow: reify-eval-solve's solve splits its group into parts by the links, leaving out an absent one
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupLink {
    pub tied: Vec<UnknownName>,
    pub presence: LinkPresence,
}

/// What a link is at one level, in the vocabulary of the relation of the
/// instance holding it, the owner or an expanded instance below it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum LevelKey {
    /// A verdict of the instance, of a constraint of its own or of its
    /// braces'.
    Constraint(ConstraintName),
    /// A term of an objective of the instance, by the objective's position
    /// and its own.
    Term { objective: usize, term: usize },
    /// An instance one level below, by typed steps, tying every unknown
    /// that reaches it.
    Below(Vec<PathStep>),
}

/// What a link of the group is, so that each is found once: one at the
/// owner, or one inside the expanded instance one level below the owner at
/// these typed steps. Expansion is one level deep, so an inside link is
/// never nested in another.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Owner(LevelKey),
    Inside(Vec<PathStep>, LevelKey),
}

/// Links, in the order first tied, each with the unknowns of the group it
/// ties, in the order tied.
type Tied<K> = IndexMap<K, IndexSet<UnknownName>>;

/// The links of one level.
type Links = Tied<LevelKey>;

/// What each unknown of the group that reaches one instance reaches of it.
type Reaching = Vec<(UnknownName, PartReach)>;

/// An objective, by the typed steps below the owner of the instance
/// holding it (none for the owner's own) and its position there.
type ObjectiveAt = (Vec<PathStep>, usize);

/// The links among the group of `unknowns`, an ordered list of
/// `problem`'s unknowns; failed where a guard read before the first trial
/// failed, naming it, which blocks the solve.
// G-allow: reify-eval-solve's before_first_trial reads a group's links through it
pub async fn read(
    cx: &Cx,
    problem: &OwnProblem,
    unknowns: &[UnknownName],
) -> Result<Vec<GroupLink>, ReadFailed> {
    let owner = problem.as_problem();
    let constraints = before_trial::link_presence(cx, problem, unknowns).await?;
    let (own, below) = level(&owner.relation, &each_alone(unknowns));
    let in_group: HashSet<&UnknownName> = unknowns.iter().collect();
    let unaffected = |affectors: &Affectors| affectors.names_none_of(&in_group);
    let mut objectives: Vec<(ObjectiveAt, LinkPresence)> =
        objectives_read(cx, owner, &[], &own, unaffected)
            .await?
            .into_iter()
            .map(|(objective, presence)| ((Vec::new(), objective), presence))
            .collect();
    let mut links: Tied<Key> = own
        .into_iter()
        .map(|(key, tied)| (Key::Owner(key), tied))
        .collect();
    let children = expanded(cx, owner, &below).await;
    for ((at, reaching), child) in below.into_iter().zip(children) {
        let Some((step, child)) = child else {
            tie_each(
                &mut links,
                &Key::Owner(LevelKey::Below(at.clone())),
                reaching.iter().map(|(u, _)| u),
            );
            continue;
        };
        let (inside, read) = child_links(cx, &step, &child, &reaching).await?;
        objectives.extend(
            read.into_iter()
                .map(|(objective, presence)| ((at.clone(), objective), presence)),
        );
        for (key, tied) in inside {
            tie_each(&mut links, &Key::Inside(at.clone(), key), &tied);
        }
    }
    Ok(links
        .into_iter()
        .map(|(key, tied)| GroupLink {
            presence: presence_of(&key, &constraints, &objectives),
            tied: tied.into_iter().collect(),
        })
        .collect())
}

/// Each of `unknowns` as a part of its own at the owner.
fn each_alone(unknowns: &[UnknownName]) -> Reaching {
    unknowns
        .iter()
        .map(|unknown| {
            let reach = PartReach::of_part(std::slice::from_ref(unknown));
            (unknown.clone(), reach)
        })
        .collect()
}

/// The links inside the expanded instance at the core step `step` below
/// the owner, whose problem is `child`, among the unknowns `reaching`
/// names, each reaching it as it says; and whether each objective of it
/// they use is there, read before the first trial where what can affect
/// its guards names no unknown of the instance and no input one of them
/// moves. Failed where a guard failed, naming it.
async fn child_links(
    cx: &Cx,
    step: &Step,
    child: &Problem,
    reaching: &Reaching,
) -> Result<(Links, Vec<(usize, LinkPresence)>), ReadFailed> {
    let links = inside(&child.relation, reaching);
    let unaffected = |affectors: &Affectors| {
        affectors.unknowns.is_empty() && !reaching.iter().any(|(_, r)| r.meets(affectors))
    };
    let read = objectives_read(cx, child, std::slice::from_ref(step), &links, unaffected).await?;
    Ok((links, read))
}

/// The links at the instance whose relation is `relation` among the
/// unknowns `reaching` names, each reaching it as it says: a constraint
/// that counts for one, a term it uses; and each instance one level below
/// that they reach, with what each reaches of it.
fn level(
    relation: &ProblemRelation,
    reaching: &Reaching,
) -> (Links, Vec<(Vec<PathStep>, Reaching)>) {
    let mut links = Links::new();
    let mut below: Vec<(Vec<PathStep>, Reaching)> = Vec::new();
    let index = RelationIndex::of(relation);
    for (unknown, reach) in reaching {
        for name in reach.counting(relation) {
            tie(&mut links, LevelKey::Constraint(name), unknown);
        }
        for (objective, term) in reach.uses(&index) {
            tie(&mut links, LevelKey::Term { objective, term }, unknown);
        }
        for (steps, there) in reach.below(&index) {
            match below
                .iter_mut()
                .inspect(|_| step())
                .find(|(listed, _)| *listed == steps)
            {
                Some((_, held)) => held.push((unknown.clone(), there)),
                None => below.push((steps, vec![(unknown.clone(), there)])),
            }
        }
    }
    (links, below)
}

/// The links inside an expanded instance whose relation is `relation`
/// among the unknowns `reaching` names: its own level's, each instance one
/// level further down one link whole.
fn inside(relation: &ProblemRelation, reaching: &Reaching) -> Links {
    let (mut links, below) = level(relation, reaching);
    for (steps, reaching) in below {
        tie_each(
            &mut links,
            &LevelKey::Below(steps),
            reaching.iter().map(|(u, _)| u),
        );
    }
    links
}

/// Each instance one level below the owner, whose problem is `owner`,
/// that `below` lists with what reaches it, in `below`'s order, where it
/// is expanded: its core step and its problem. The problems are read
/// before the first trial, all in one request, since such a read is from
/// source alone and blocks nothing. None where an unknown reaches it
/// whole, where the owner's problem does not declare it once, or where
/// its problem reads no value.
async fn expanded(
    cx: &Cx,
    owner: &Problem,
    below: &[(Vec<PathStep>, Reaching)],
) -> Vec<Option<(Step, Arc<Problem>)>> {
    let steps: Vec<Option<Step>> = below
        .iter()
        .map(|(at, reaching)| declared_once(owner, at, reaching))
        .collect();
    let wanted: Vec<Ref> = steps
        .iter()
        .flatten()
        .map(|step| before_trial::below_instance([step, &step_map::problem()]))
        .collect();
    let read = if wanted.is_empty() {
        Vec::new()
    } else {
        core_seam::read_each::<Problem>(cx, &wanted).await
    };
    expansions(steps, read)
}

/// Each of `steps`, an instance's core step where it can be expanded, with
/// its problem where `read`, the reads of the problems of those that can,
/// in order, gives a value. A step that cannot be expanded wants no read
/// and consumes none, so the reads stay aligned with the steps that wanted
/// one; none where it cannot, or where its read gives no value, which
/// leaves its instance to one coarse tie.
fn expansions(
    steps: Vec<Option<Step>>,
    read: Vec<Read<Problem>>,
) -> Vec<Option<(Step, Arc<Problem>)>> {
    let mut read = read.into_iter();
    steps
        .into_iter()
        .map(|step| {
            let step = step?;
            match read.next() {
                Some(Read::Value(problem)) => Some((step, problem)),
                _ => None,
            }
        })
        .collect()
}

/// The core step of the instance one level below the owner, whose problem
/// is `owner`, at the typed steps `at`, which `reaching` reaches, where it
/// can be expanded; none where an unknown reaches it whole, or where the
/// owner's problem does not declare it once.
fn declared_once(owner: &Problem, at: &[PathStep], reaching: &Reaching) -> Option<Step> {
    if reaching.iter().any(|(_, reach)| *reach == PartReach::Whole) {
        return None;
    }
    let child = owner.children.iter().find(|child| {
        matches!(child.instances, ChildInstances::One { .. }) && step_map::typed(&child.at) == at
    })?;
    Some(child.at.clone())
}

/// Each objective a term link among `links` uses, once, in the order the
/// links first reach them.
fn used(links: &Links) -> Vec<usize> {
    let mut used: Vec<usize> = Vec::new();
    for key in links.keys() {
        if let LevelKey::Term { objective, .. } = key
            && !used.contains(objective)
        {
            used.push(*objective);
        }
    }
    used
}

/// Whether each objective of `problem`, the problem of the instance at
/// the core steps `prefix` below the owner, that a term link among `links`
/// uses is there, by its position, as [`objective_read`] reads it; each
/// not read is not listed.
async fn objectives_read(
    cx: &Cx,
    problem: &Problem,
    prefix: &[Step],
    links: &Links,
    unaffected: impl Fn(&Affectors) -> bool,
) -> Result<Vec<(usize, LinkPresence)>, ReadFailed> {
    let mut read = Vec::new();
    for objective in used(links) {
        if let Some(presence) = objective_read(cx, problem, prefix, objective, &unaffected).await? {
            read.push((objective, presence));
        }
    }
    Ok(read)
}

/// Whether the objective at `objective` of `problem`, the problem of the
/// instance at the core steps `prefix` below the owner, is there: its
/// guards read before the first trial at those steps, where it is listed
/// under guards whose sources are recorded and `unaffected` says nothing of
/// the group can affect them; none where it is not read. Failed where a
/// guard failed, naming it.
async fn objective_read(
    cx: &Cx,
    problem: &Problem,
    prefix: &[Step],
    objective: usize,
    unaffected: impl Fn(&Affectors) -> bool,
) -> Result<Option<LinkPresence>, ReadFailed> {
    let Some(link) = problem
        .links
        .iter()
        .find(|link| link.link == GuardedLink::Objective(objective))
    else {
        return Ok(None);
    };
    if !link.affected_by.as_ref().is_some_and(unaffected) {
        return Ok(None);
    }
    let guards: Vec<GuardAt> = link
        .guards
        .iter()
        .map(|guard| GuardAt {
            steps: prefix.iter().chain(&guard.steps).cloned().collect(),
            condition: guard.condition.clone(),
        })
        .collect();
    before_trial::guards_presence(cx, &guards).await.map(Some)
}

/// The presence of the link `key`: a verdict of the owner's as `constraints`
/// read the constraint it is of, a term, the owner's or an expanded
/// instance's, as its objective's in `objectives`; present where neither
/// lists it. An expanded instance's constraint and an instance below, one
/// link whole, are never read for presence, so are present.
fn presence_of(
    key: &Key,
    constraints: &[(ConstraintName, LinkPresence)],
    objectives: &[(ObjectiveAt, LinkPresence)],
) -> LinkPresence {
    match key {
        Key::Owner(LevelKey::Constraint(name)) => found(constraints, &*name.constraint()),
        Key::Owner(LevelKey::Term { objective, .. }) => {
            found(objectives, &(Vec::new(), *objective))
        }
        Key::Inside(at, LevelKey::Term { objective, .. }) => {
            found(objectives, &(at.clone(), *objective))
        }
        Key::Inside(_, LevelKey::Constraint(_))
        | Key::Owner(LevelKey::Below(_))
        | Key::Inside(_, LevelKey::Below(_)) => LinkPresence::Present,
    }
}

/// The presence `read` lists for `link`; present where it lists none.
fn found<L: PartialEq>(read: &[(L, LinkPresence)], link: &L) -> LinkPresence {
    read.iter()
        .find(|(listed, _)| listed == link)
        .map_or(LinkPresence::Present, |(_, presence)| *presence)
}

/// Ties each of `unknowns` to the link `key`.
fn tie_each<'u, K: Eq + Hash + Clone>(
    links: &mut Tied<K>,
    key: &K,
    unknowns: impl IntoIterator<Item = &'u UnknownName>,
) {
    for unknown in unknowns {
        tie(links, key.clone(), unknown);
    }
}

/// Ties `unknown` to the link `key`, found once.
fn tie<K: Eq + Hash>(links: &mut Tied<K>, key: K, unknown: &UnknownName) {
    step();
    links.entry(key).or_default().insert(unknown.clone());
}

#[cfg(test)]
mod tests;
