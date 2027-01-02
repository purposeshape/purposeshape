//! The groups a problem's unknowns fall into, and the presence mark (PRD
//! solve-on-the-core 5.3 item 3; specification 1, "Group", "Link"), from
//! the relation already built for each unknown.
//!
//! The links are those the second output's pass groups a definition's
//! sources by (`AffectClosures::links` in reify-eval-source), taken here
//! from what each unknown reaches for the arguments and braces the instance
//! was given: each verdict named, own or one level below, a constraint's or a
//! forall block's on one entry, links every unknown it counts for; an instance below reached whole links every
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
//! the sources the second output records for that guard, named as the
//! problem names them. A guard of the definition's own table is read from
//! that table's record (`TableAffects::guard`), and so is each guard of an
//! `auto` the definition writes for an instance below: the guard written on
//! it in the braces (`TableAffects::braces_guards`), and, for a claim, the
//! guard of a hop, a cell of an instance on its path
//! (`TableAffects::claims`, leaf ψ₄ #12087). A guard of the braces the
//! instance's declarer wrote is read from the record of those braces, which
//! is in the instance's own terms too.

use std::collections::{HashMap, HashSet};

use reify_core::PathStep;
use reify_eval_core::Step;
use reify_eval_source::{BelowTies, Source, TableAffects, TieClass, link_groups};

use super::by_source::BySource;
use crate::affect::{
    BelowReach, Input, InstanceBelow, ObjectiveRelation, Reach, Reached, UnknownAffects,
    UnknownGroup,
};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::problem::{GuardAt, Problem};
use crate::relation_steps::step;
use crate::step_map;

/// What the groups are found from.
pub(super) struct Listed<'a> {
    pub(super) problem: &'a Problem,
    /// Each unknown the problem lists, as a source of its tables, in the
    /// problem's order.
    pub(super) sources: &'a BySource<UnknownName>,
    /// What each of them reaches, in the same order.
    pub(super) unknowns: &'a [UnknownAffects],
    pub(super) objectives: &'a [ObjectiveRelation],
    /// The instances below, each with what can affect each term of an
    /// objective the instance writes in its braces.
    pub(super) instances_below: &'a [InstanceBelow],
    /// The relation of the definition's own table.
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
    let mut positions: HashMap<&UnknownName, usize> = HashMap::with_capacity(count);
    for (at, listed) in listed.unknowns.iter().enumerate() {
        positions.entry(&listed.unknown).or_insert(at);
    }
    let terms = listed
        .objectives
        .iter()
        .flat_map(|objective| &objective.terms)
        .map(|term| &term.affected_by)
        .chain(
            listed
                .instances_below
                .iter()
                .flat_map(|below| &below.braces_terms),
        )
        .map(|affected_by| {
            affected_by
                .unknowns
                .iter()
                .inspect(|_| step())
                .filter_map(|unknown| positions.get(unknown).copied())
                .collect()
        });
    // A link of one unknown joins nothing, and `link_groups` walks every
    // group for each link it is given.
    let joining = links(&reaches, &listed.own.below_ties)
        .into_iter()
        .chain(terms)
        .filter(|link| link.len() > 1);
    let alone = (0..count).map(|at| HashSet::from([at]));
    let found = link_groups(joining.chain(alone));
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
/// positions: each verdict named, each instance below reached whole,
/// and each tie class of an instance below, with the unknowns it links.
fn links(reaches: &[&Reach], ties: &[BelowTies]) -> Vec<HashSet<usize>> {
    let mut by_verdict: HashMap<&ConstraintName, HashSet<usize>> = HashMap::new();
    for (at, reach) in reaches.iter().enumerate() {
        for verdict in &reach.constraints {
            step();
            by_verdict.entry(verdict).or_default().insert(at);
        }
    }
    let mut links: Vec<HashSet<usize>> = by_verdict.into_values().collect();
    // One link for each instance reached whole, however many unknowns reach
    // it so.
    let whole: HashSet<&[PathStep]> = reaches
        .iter()
        .flat_map(|reach| &reach.below)
        .inspect(|_| step())
        .filter(|below| below.reached == Reached::Whole)
        .map(|below| below.steps.as_slice())
        .collect();
    for steps in whole {
        links.push(
            (0..reaches.len())
                .filter(|&at| reaches_inside(reaches[at], steps))
                .collect(),
        );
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
            .inspect(|_| step())
            .any(|constraint| constraint.typed().starts_with(&below.steps));
        let tied = ties
            .iter()
            .inspect(|_| step())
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
        .inspect(|_| step())
        .any(|constraint| constraint.typed().starts_with(steps))
        || reach
            .below
            .iter()
            .inspect(|_| step())
            .any(|reached| reached.steps.starts_with(steps) || steps.starts_with(&reached.steps))
}

/// The inputs of the instance below at `steps` that `reach` reaches.
fn inputs_at(reach: &Reach, steps: &[PathStep]) -> Vec<Input> {
    reach
        .below
        .iter()
        .inspect(|_| step())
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
        .filter_map(|source| listed.sources.position(&source))
        .collect()
}

/// The sources, in the problem's own terms, that can affect `guard`: an
/// own guard cell's; a guard of the braces the declarer wrote, whatever it
/// reads: an unknown the instance decides, a value it is given, by name or by
/// path, or what it reads of the writer; a guard of an argument the instance writes
/// in the braces of a sub or a keyed entry; or a guard test of a hop of a
/// claim the instance writes, a guard cell of an instance on the claim's
/// path. None for a guard the second output records nothing of.
fn guard_sources(listed: &Listed<'_>, guard: &GuardAt) -> Vec<Source> {
    recorded_sources(listed.own, listed.braced, guard).unwrap_or_default()
}

/// The sources [`guard_sources`] names for `guard`, or `None` where the
/// second output records nothing of it, so that a reader that must know
/// nothing can affect a guard tells "nothing" from "not recorded".
pub(super) fn recorded_sources(
    own: &TableAffects,
    braced: Option<&TableAffects>,
    guard: &GuardAt,
) -> Option<Vec<Source>> {
    let (last, instance) = guard.steps.split_last()?;
    let own_guard = step_map::guard_index(last);
    let braces_guard = step_map::braces_guard_index(last);
    match (instance, own_guard, braces_guard) {
        ([], Some(k), _) => own.guard(k).map(<[Source]>::to_vec),
        ([], None, Some(k)) => braced?.guard(k).map(<[Source]>::to_vec),
        (at, Some(k), _) => hop_guard_sources(own, at, k, guard),
        (at, None, Some(k)) => argument_guard_sources(own, at, k),
        (_, None, None) => None,
    }
}

/// The sources the claim record of `own` holds for the guard numbered `k`
/// of the instance at `at` below, read as `guard` reads it: a hop guard
/// test of a claim whose hop is declared in that instance. The sources are
/// in the claimer's terms already, lifted through each instance on the
/// path. None where no claim records it.
fn hop_guard_sources(
    own: &TableAffects,
    at: &[Step],
    k: u64,
    guard: &GuardAt,
) -> Option<Vec<Source>> {
    own.claims
        .iter()
        .flat_map(|claim| &claim.hops)
        .filter(|hop| stands_at(&hop.steps, at))
        .flat_map(|hop| hop.declarations.iter().flatten())
        .find(|test| test.index == k && test.condition == guard.condition)
        .map(|test| test.sources.clone())
}

/// The sources `own` records for the guard numbered `k` of the braces its
/// table writes on the instance at `at` below, where an argument is written
/// under it. They are in the writer's terms already, lifted through that
/// instance. None where no argument of those braces is under it.
fn argument_guard_sources(own: &TableAffects, at: &[Step], k: u64) -> Option<Vec<Source>> {
    own.braces_guards
        .iter()
        .filter(|below| stands_at(&below.steps, at))
        .flat_map(|below| &below.guards)
        .find(|guard| guard.index == k)
        .map(|guard| guard.sources.clone())
}

/// Whether the instance below that the second output names by the typed
/// steps `steps` is the one at `at`.
fn stands_at(steps: &[PathStep], at: &[Step]) -> bool {
    step_map::core_steps(steps).is_ok_and(|steps| steps == at)
}
