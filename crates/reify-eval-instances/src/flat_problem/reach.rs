//! What a part reaches below its owner, composed instance by instance as
//! the walk composes it (`part_reach`), each instance below read plainly
//! before the first trial: the constraints that count for the part, and
//! which of them count for an unknown of the owner outside the part too
//! (composed alike, along the instances the part enters); the instances it
//! reaches that cannot be entered; and whether it can affect a place of an
//! instance it entered.

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use reify_core::{PathElement, PathStep};
use reify_eval_core::{Cx, Step};

use super::outcome::{FlatFailed, NotPlainBecause};
use crate::affect::Place;
use crate::before_trial::{self, OwnProblem, ReadFailed};
use crate::constraint_name::{ConstraintName, Located, PlaceName, UnknownName};
use crate::core_seam::{self, Read};
use crate::part_reach::{self, Affects, PartReach};
use crate::problem::{ChildInstances, Problem};
use crate::relation_index::RelationIndex;
use crate::step_map;

/// A future the flat problem's recursion boxes.
pub(super) type Boxed<'f, T> = Pin<Box<dyn Future<Output = Result<T, FlatFailed>> + Send + 'f>>;

/// What the reach knows of an instance below the owner: entered, or every
/// place in it resolved alike.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Reached {
    /// Entered: its problem is read and what the part reaches there kept.
    Entered,
    /// The part does not reach it, or cannot affect what makes it or
    /// whether it is there: every place in it is a value.
    Value,
    /// Reached other than through plain subs.
    NotPlain(NotPlainBecause, PlaceName),
}

/// What some unknowns reach one level below an instance, by typed steps
/// below it ([`PartReach::below`]).
type Below = Vec<(Vec<PathStep>, PartReach)>;

/// An instance the part reaches, entered: its problem, what the part
/// reaches there, and one level below; and what the owner's other unknowns
/// reach there and one level below, where they reach it.
struct Entered {
    problem: Arc<Problem>,
    reach: PartReach,
    below: Below,
    others: Option<(PartReach, Below)>,
}

enum Instance {
    Entered(Entered),
    Resolved(Reached),
}

/// The constraints that count for a part, and the instances it reaches
/// that could not be entered.
pub(super) struct Counting {
    /// Each constraint that counts for the part, a block once whichever of
    /// its verdicts do, by its instance and its step there.
    pub(super) constraints: Vec<(Vec<Step>, Step)>,
    /// Those of them that count for an unknown of the owner outside the
    /// part too.
    pub(super) shared: Vec<(Vec<Step>, Step)>,
    /// Each instance the part reaches whose constraints cannot be listed.
    pub(super) unentered: Vec<PlaceName>,
}

pub(super) struct Reach<'a> {
    cx: &'a Cx,
    instances: HashMap<Vec<Step>, Instance>,
}

impl<'a> Reach<'a> {
    /// The reach of the part of the owner's unknowns `names`, whose problem
    /// is `owner`: the owner entered.
    pub(super) fn new(cx: &'a Cx, owner: &OwnProblem, names: &[UnknownName]) -> Self {
        let problem = owner.shared();
        let index = RelationIndex::of(&problem.relation);
        let reach = PartReach::of_part(names);
        let below = reach.below(&index);
        let others: Vec<UnknownName> = owner
            .unknowns()
            .map(|unknown| unknown.name())
            .filter(|name| !names.contains(name))
            .collect();
        let others = PartReach::of_part(&others);
        let others_below = others.below(&index);
        let entered = Entered {
            problem,
            reach,
            below,
            others: Some((others, others_below)),
        };
        Self {
            cx,
            instances: HashMap::from([(Vec::new(), Instance::Entered(entered))]),
        }
    }

    /// The problem of the entered instance at `at`.
    pub(super) fn problem(&self, at: &[Step]) -> Option<Arc<Problem>> {
        match self.instances.get(at) {
            Some(Instance::Entered(entered)) => Some(Arc::clone(&entered.problem)),
            _ => None,
        }
    }

    /// The constraints that count for the part, the owner's first, then
    /// each instance's below it in the order entered, and which of them
    /// count for an unknown of the owner outside the part too; and each
    /// instance the part reaches whose constraints cannot be listed (a
    /// collection, a made instance, a guarded sub).
    pub(super) async fn counting(&mut self) -> Result<Counting, FlatFailed> {
        let mut counting = Vec::new();
        let mut shared = Vec::new();
        let mut unentered: Vec<PlaceName> = Vec::new();
        let mut pending: VecDeque<Vec<Step>> = VecDeque::from([Vec::new()]);
        while let Some(at) = pending.pop_front() {
            let Some(Instance::Entered(entered)) = self.instances.get(&at) else {
                continue;
            };
            let relation = &entered.problem.relation;
            let counts = entered.reach.counted(relation);
            let others_count = entered
                .others
                .as_ref()
                .map(|(others, _)| others.counted(relation));
            for constraint in &entered.problem.constraints {
                let name = ConstraintName::below_owner(vec![constraint.at.clone()]);
                if counts.any_of(&name) {
                    counting.push((at.clone(), constraint.at.clone()));
                    if others_count.as_ref().is_some_and(|c| c.any_of(&name)) {
                        shared.push((at.clone(), constraint.at.clone()));
                    }
                }
            }
            let problem = Arc::clone(&entered.problem);
            let below: Vec<Vec<PathStep>> = entered
                .below
                .iter()
                .map(|(steps, _)| steps.clone())
                .collect();
            let mut subs = HashSet::new();
            for child in &problem.children {
                if let ChildInstances::One { .. } = child.instances {
                    subs.insert(child.at.clone());
                    let child_at = joined(&at, [&child.at]);
                    if !self.reaches(&at, &child_at) {
                        continue;
                    }
                    match self.instance(&child_at).await? {
                        Reached::Entered => pending.push_back(child_at),
                        Reached::Value => {}
                        Reached::NotPlain(..) => {
                            unentered.push(PlaceName::new(child_at, Located::Below));
                        }
                    }
                }
            }
            for steps in below {
                let reached = step_map::core_steps(&steps).unwrap_or_else(|step| {
                    panic!(
                        "the second output names an instance below by steps the instance \
                         declares: {step:?}"
                    )
                });
                if let [only] = reached.as_slice()
                    && subs.contains(only)
                {
                    continue;
                }
                let place = PlaceName::new(joined(&at, &reached), Located::Below);
                if !unentered.contains(&place) {
                    unentered.push(place);
                }
            }
        }
        Ok(Counting {
            constraints: counting,
            shared,
            unentered,
        })
    }

    /// Whether the part reaches the instance at `at`, one level below the
    /// entered instance at `from`.
    fn reaches(&self, from: &[Step], at: &[Step]) -> bool {
        match self.instances.get(from) {
            Some(Instance::Entered(entered)) => {
                part_reach::reach_at(&entered.reach, &entered.below, &typed(&at[from.len()..]))
                    .is_some()
            }
            _ => false,
        }
    }

    /// Whether the part can affect `place` of the instance at `holder`, as
    /// it reaches it there; or, where that instance is not entered, what
    /// every place in it resolves to.
    pub(super) async fn affects_at(
        &mut self,
        holder: &[Step],
        place: &Place,
    ) -> Result<Result<Affects, Reached>, FlatFailed> {
        match self.instance(holder).await? {
            Reached::Entered => {}
            reached => return Ok(Err(reached)),
        }
        let Some(Instance::Entered(entered)) = self.instances.get(holder) else {
            unreachable!("an instance reached as entered is entered")
        };
        Ok(Ok(entered.reach.affects(&entered.problem.relation, place)))
    }

    /// The instance at `at` below the owner, entered where the part reaches
    /// it through plain subs and elements whose count it cannot affect.
    fn instance<'f>(&'f mut self, at: &'f [Step]) -> Boxed<'f, Reached> {
        Box::pin(async move {
            match self.instances.get(at) {
                Some(Instance::Entered(_)) => return Ok(Reached::Entered),
                Some(Instance::Resolved(reached)) => return Ok(reached.clone()),
                None => {}
            }
            let instance = self.enter(at).await?;
            let reached = match &instance {
                Instance::Entered(_) => Reached::Entered,
                Instance::Resolved(reached) => reached.clone(),
            };
            self.instances.insert(at.to_vec(), instance);
            Ok(reached)
        })
    }

    /// The instance at `at`, which is not the owner, entered or resolved:
    /// one a formula made or opened is a value where the part cannot affect
    /// its maker, else not plain; an entry read by key is entered as a sub
    /// is, below the instance that declares its keyed collection, and is
    /// not plain where no entered instance declares one there
    /// ([`Reach::keyed_holder`]); an element is not plain where the part can
    /// affect its collection's count; a sub, or an entry, under a guard is
    /// not plain; one the part does not reach, or that is absent, is a
    /// value.
    async fn enter(&mut self, at: &[Step]) -> Result<Instance, FlatFailed> {
        let here = PlaceName::new(at.to_vec(), Located::Below);
        let not_plain = |because| Ok(Instance::Resolved(Reached::NotPlain(because, here.clone())));
        let (last, parent) = at.split_last().expect("the owner is always entered");
        if step_map::is_made_or_opened(last) {
            let Some((maker_holder, maker)) = part_reach::held(parent) else {
                return not_plain(NotPlainBecause::MadeInstance);
            };
            return match self.affects_at(&maker_holder, &maker).await? {
                Err(reached) => Ok(Instance::Resolved(reached)),
                Ok(Affects::No) => Ok(Instance::Resolved(Reached::Value)),
                Ok(Affects::Yes | Affects::Unlisted) => not_plain(NotPlainBecause::MadeInstance),
            };
        }
        let holder: Vec<Step> = if let Some(PathElement::Key(_)) = step_map::element_of(last) {
            match self.keyed_holder(at).await? {
                Ok(holder) => holder,
                Err(reached) => return Ok(Instance::Resolved(reached)),
            }
        } else if step_map::element_of(last).is_some() {
            let Some((collection_holder, collection)) = part_reach::held(at) else {
                return not_plain(NotPlainBecause::Count);
            };
            match self.affects_at(&collection_holder, &collection).await? {
                Err(reached) => return Ok(Instance::Resolved(reached)),
                Ok(Affects::Yes | Affects::Unlisted) => return not_plain(NotPlainBecause::Count),
                Ok(Affects::No) => collection_holder,
            }
        } else if step_map::member_name(last).is_some() {
            match self.instance(parent).await? {
                Reached::Entered => parent.to_vec(),
                reached => return Ok(Instance::Resolved(reached)),
            }
        } else {
            return not_plain(NotPlainBecause::NotAnExpression);
        };
        let Some(Instance::Entered(above)) = self.instances.get(&holder) else {
            unreachable!("the holder of an instance reached as entered is entered")
        };
        let below = typed(&at[holder.len()..]);
        let Some(reach) = part_reach::reach_at(&above.reach, &above.below, &below) else {
            return Ok(Instance::Resolved(Reached::Value));
        };
        let others = above
            .others
            .as_ref()
            .and_then(|(others, others_below)| part_reach::reach_at(others, others_below, &below));
        let guarded = above
            .problem
            .children
            .iter()
            .any(|child| child.at == at[holder.len()] && !child.guards.is_empty());
        if guarded {
            return not_plain(NotPlainBecause::Guarded);
        }
        let problem_at = before_trial::below_instance(at.iter().chain([&step_map::problem()]));
        match core_seam::read_each::<Problem>(self.cx, std::slice::from_ref(&problem_at))
            .await
            .pop()
            .expect("one read gives one answer")
        {
            Read::Value(problem) => {
                let index = RelationIndex::of(&problem.relation);
                let below = reach.below(&index);
                let others = others.map(|others| {
                    let others_below = others.below(&index);
                    (others, others_below)
                });
                Ok(Instance::Entered(Entered {
                    problem,
                    reach,
                    below,
                    others,
                }))
            }
            Read::Absent => Ok(Instance::Resolved(Reached::Value)),
            Read::PresenceUndetermined(_) => not_plain(NotPlainBecause::Guarded),
            Read::Failed => Err(FlatFailed::Read(ReadFailed::below(at))),
        }
    }

    /// The instance that declares the keyed collection whose entry, read by
    /// key, is at `at`: the instance above the collection's member step,
    /// where the reach enters it and its problem declares a keyed
    /// collection at that step. Else what the entry resolves to: the
    /// holder's own resolution where it is not entered, and `Count` where
    /// the step before the key is no member or the holder declares no keyed
    /// collection there, since the reach cannot tell what the key names.
    async fn keyed_holder(
        &mut self,
        at: &[Step],
    ) -> Result<Result<Vec<Step>, Reached>, FlatFailed> {
        let count = Reached::NotPlain(
            NotPlainBecause::Count,
            PlaceName::new(at.to_vec(), Located::Below),
        );
        let Some((collection, holder)) = at
            .split_last()
            .and_then(|(_, collection_at)| collection_at.split_last())
        else {
            return Ok(Err(count));
        };
        if step_map::member_name(collection).is_none() {
            return Ok(Err(count));
        }
        match self.instance(holder).await? {
            Reached::Entered => {}
            reached => return Ok(Err(reached)),
        }
        let Some(Instance::Entered(entered)) = self.instances.get(holder) else {
            unreachable!("an instance reached as entered is entered")
        };
        let keyed = entered.problem.children.iter().any(|child| {
            child.at == *collection && matches!(child.instances, ChildInstances::Keyed(_))
        });
        Ok(if keyed {
            Ok(holder.to_vec())
        } else {
            Err(count)
        })
    }
}

/// The typed steps of `steps`.
fn typed(steps: &[Step]) -> Vec<PathStep> {
    steps.iter().flat_map(step_map::typed).collect()
}

/// `at` followed by `then`.
pub(super) fn joined<'s>(at: &'s [Step], then: impl IntoIterator<Item = &'s Step>) -> Vec<Step> {
    at.iter().chain(then).cloned().collect()
}
