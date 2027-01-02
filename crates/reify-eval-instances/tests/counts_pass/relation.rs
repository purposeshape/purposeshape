//! What the pass says, as the host answers it: each instance's
//! `ProblemRelation` (`reify_eval_instances::affect`), read from the design
//! written with `auto`, and read down the tree for one unknown at a time.
//!
//! The relation is per level (affect.rs): an instance's problem names what
//! each of its unknowns and inputs reaches there, its own constraints and
//! places, and the instances one level below, each reached whole or
//! through some of its inputs. This module reads it so, and no further: a
//! constraint counts for an unknown when the unknown reaches the instance
//! holding it whole, or through an unknown or input whose reach names it;
//! a place likewise, a place the relation does not list counting as
//! affected ("where it cannot tell, the constraint counts"); a term
//! likewise, and also through the answer of an unknown of its instance
//! whose place an input the unknown reaches can affect, as `part_reach`'s
//! `PartReach::uses` reads it (specification 2.2, "Used": "the answer of a
//! solve below included"). It is how the instance crate's `part_reach`
//! reads the relation, which is crate-private and so cannot be called from
//! here; the check of the harm (`judge::harm`) judges that reading itself,
//! through the reference.

use std::collections::{HashMap, VecDeque};

use reify_core::{InstancePath, PathElement, PathName, PathStep};
use reify_eval_instances::affect::{Affectors, Input, Place, ProblemRelation, Reached};
use reify_eval_instances::{Host, HostAnswer, Loaded, UnknownName};

use crate::trials::{TermAt, joined};

/// What one unknown reaches at an instance.
#[derive(Debug, Clone, PartialEq)]
enum Reach {
    Whole,
    Moving {
        unknowns: Vec<UnknownName>,
        inputs: Vec<Input>,
    },
}

impl Reach {
    fn meets(&self, affectors: &Affectors) -> bool {
        match self {
            Reach::Whole => true,
            Reach::Moving { unknowns, inputs } => {
                affectors
                    .unknowns
                    .iter()
                    .any(|name| unknowns.contains(name))
                    || affectors.inputs.iter().any(|input| inputs.contains(input))
            }
        }
    }

    /// Whether an input this reach moves can affect the answer of an
    /// unknown of the instance whose relation is `relation` that
    /// `affectors` names, as `part_reach`'s `PartReach::moves_an_answer`
    /// reads it: where the relation lists that unknown's own place, which
    /// follows it through its solve, the place names such an input; an
    /// unknown whose place it does not list, or held deeper, counts, for
    /// where it cannot tell, it counts. Never at the owner, where a reach
    /// moves no input.
    fn moves_an_answer(&self, relation: &ProblemRelation, affectors: &Affectors) -> bool {
        let inputs = match self {
            Reach::Whole => return true,
            Reach::Moving { inputs, .. } if inputs.is_empty() => return false,
            Reach::Moving { inputs, .. } => inputs,
        };
        affectors.unknowns.iter().any(|unknown| {
            let listed = place_in(&unknown.typed())
                .filter(|(holder_len, _)| *holder_len == 0)
                .and_then(|(_, matches)| relation.places.iter().find(|held| matches(&held.place)));
            listed.is_none_or(|held| {
                held.affected_by
                    .inputs
                    .iter()
                    .any(|input| inputs.contains(input))
            })
        })
    }

    /// Adds `other`; whether that grew it.
    fn absorb(&mut self, other: Reach) -> bool {
        match (&mut *self, other) {
            (Reach::Whole, _) => false,
            (_, Reach::Whole) => {
                *self = Reach::Whole;
                true
            }
            (
                Reach::Moving { unknowns, inputs },
                Reach::Moving {
                    unknowns: more_unknowns,
                    inputs: more_inputs,
                },
            ) => {
                let before = unknowns.len() + inputs.len();
                for name in more_unknowns {
                    if !unknowns.contains(&name) {
                        unknowns.push(name);
                    }
                }
                for input in more_inputs {
                    if !inputs.contains(&input) {
                        inputs.push(input);
                    }
                }
                unknowns.len() + inputs.len() > before
            }
        }
    }
}

/// The relations of a design's owner and of the instances below it that
/// its unknowns reach.
pub struct Relations {
    owner: InstancePath,
    problems: HashMap<InstancePath, ProblemRelation>,
    /// Instances whose problem could not be read, with the answer given.
    pub unread: Vec<String>,
    host: Host,
    loaded: Loaded,
}

/// What one unknown reaches: at each instance, and every instance at or
/// below a prefix, whole.
pub struct Reaches {
    at: HashMap<InstancePath, Reach>,
    whole: Vec<InstancePath>,
}

impl Relations {
    pub fn read(host: Host, loaded: Loaded, owner: InstancePath) -> Self {
        Self {
            owner,
            problems: HashMap::new(),
            unread: Vec::new(),
            host,
            loaded,
        }
    }

    pub fn host(&mut self) -> (&mut Host, &Loaded) {
        (&mut self.host, &self.loaded)
    }

    pub fn owner_relation(&mut self) -> Option<ProblemRelation> {
        let owner = self.owner.clone();
        self.relation_at(&owner).cloned()
    }

    fn relation_at(&mut self, instance: &InstancePath) -> Option<&ProblemRelation> {
        if !self.problems.contains_key(instance) {
            let problem = instance
                .then(PathStep::Problem)
                .unwrap_or_else(|error| panic!("`{instance}` has a problem: {error}"));
            match self.host.answer(&self.loaded, &problem) {
                Ok(HostAnswer::Problem(answer)) => {
                    self.problems.insert(instance.clone(), answer.relation);
                }
                other => {
                    self.unread.push(format!("`{problem}` answered {other:?}"));
                    return None;
                }
            }
        }
        self.problems.get(instance)
    }

    /// The owner's unknown at `unknown`, as its problem names it.
    pub fn unknown_named(&mut self, unknown: &InstancePath) -> Option<UnknownName> {
        let below: Vec<PathStep> = unknown.steps()[self.owner.steps().len()..].to_vec();
        self.owner_relation()?
            .unknowns
            .into_iter()
            .map(|listed| listed.unknown)
            .find(|name| name.typed() == below)
    }

    /// What `unknowns` of the owner reach, read down the tree.
    pub fn reached(&mut self, unknowns: &[UnknownName]) -> Reaches {
        let mut reached = Reaches {
            at: HashMap::new(),
            whole: Vec::new(),
        };
        let start = Reach::Moving {
            unknowns: unknowns.to_vec(),
            inputs: Vec::new(),
        };
        reached.at.insert(self.owner.clone(), start);
        let mut queue = VecDeque::from([self.owner.clone()]);
        while let Some(instance) = queue.pop_front() {
            let reach = reached.at[&instance].clone();
            let Some(relation) = self.relation_at(&instance).cloned() else {
                continue;
            };
            for (steps, below) in below(&reach, &relation) {
                let child = joined(&instance, &steps);
                if below == Reach::Whole {
                    if !reached.whole.contains(&child) {
                        reached.whole.push(child);
                    }
                    continue;
                }
                let grew = match reached.at.get_mut(&child) {
                    Some(held) => held.absorb(below),
                    None => {
                        reached.at.insert(child.clone(), below);
                        true
                    }
                };
                if grew {
                    queue.push_back(child);
                }
            }
        }
        reached
    }

    /// Whether the constraint at `constraint` counts for what `reached`
    /// records.
    pub fn counts(&mut self, reached: &Reaches, constraint: &InstancePath) -> bool {
        let Some((holder, own)) = constraint_holder(constraint) else {
            return true;
        };
        if reached.whole_at(&holder) {
            return true;
        }
        let Some(reach) = reached.at.get(&holder).cloned() else {
            return false;
        };
        let Reach::Moving { unknowns, inputs } = &reach else {
            return true;
        };
        let Some(relation) = self.relation_at(&holder) else {
            return true;
        };
        relation
            .unknowns
            .iter()
            .filter(|listed| unknowns.contains(&listed.unknown))
            .map(|listed| &listed.reach)
            .chain(
                relation
                    .inputs
                    .iter()
                    .filter(|given| inputs.contains(&given.input))
                    .map(|given| &given.reach),
            )
            .flat_map(|reach| &reach.constraints)
            .any(|name| name.typed() == own)
    }

    /// Whether what `reached` records can affect the place at `place`: a
    /// place the holder's relation does not list can.
    pub fn affects_place(&mut self, reached: &Reaches, place: &InstancePath) -> bool {
        let Some((holder, matches)) = place_holder(place) else {
            return true;
        };
        if reached.whole_at(&holder) {
            return true;
        }
        let Some(reach) = reached.at.get(&holder).cloned() else {
            return false;
        };
        let Some(relation) = self.relation_at(&holder) else {
            return true;
        };
        match relation.places.iter().find(|held| matches(&held.place)) {
            Some(held) => reach.meets(&held.affected_by),
            None => true,
        }
    }

    /// Whether the term `term` is used for what `reached` records: at an
    /// instance it reaches whole, or whose relation's term it meets, or
    /// whose term reads an unknown of that instance whose answer an input
    /// it reaches there can affect (`Reach::moves_an_answer`: the term is
    /// used through the answer of the instance's own solve, specification
    /// 2.2, "Used"); a term the relation does not list is used.
    pub fn uses_term(&mut self, reached: &Reaches, term: &TermAt) -> bool {
        if reached.whole_at(&term.instance) {
            return true;
        }
        let Some(reach) = reached.at.get(&term.instance).cloned() else {
            return false;
        };
        let Some(relation) = self.relation_at(&term.instance) else {
            return true;
        };
        relation
            .objectives
            .get(term.objective)
            .and_then(|written| written.terms.get(term.term))
            .is_none_or(|listed| {
                reach.meets(&listed.affected_by)
                    || reach.moves_an_answer(relation, &listed.affected_by)
            })
    }
}

impl Reaches {
    fn whole_at(&self, instance: &InstancePath) -> bool {
        matches!(self.at.get(instance), Some(Reach::Whole))
            || self.whole.iter().any(|prefix| {
                instance.root() == prefix.root() && instance.steps().starts_with(prefix.steps())
            })
    }
}

/// Each instance one level below that `reach` reaches at an instance whose
/// relation is `relation`, with what it reaches there.
fn below(reach: &Reach, relation: &ProblemRelation) -> Vec<(Vec<PathStep>, Reach)> {
    let Reach::Moving { unknowns, inputs } = reach else {
        return relation
            .instances_below
            .iter()
            .map(|below| (below.steps.clone(), Reach::Whole))
            .collect();
    };
    let reaches = relation
        .unknowns
        .iter()
        .filter(|listed| unknowns.contains(&listed.unknown))
        .map(|listed| &listed.reach)
        .chain(
            relation
                .inputs
                .iter()
                .filter(|given| inputs.contains(&given.input))
                .map(|given| &given.reach),
        );
    let mut found: Vec<(Vec<PathStep>, Reach)> = Vec::new();
    for listed in reaches.flat_map(|reach| &reach.below) {
        let next = match &listed.reached {
            Reached::Whole => Reach::Whole,
            Reached::Inputs(inputs) => Reach::Moving {
                unknowns: Vec::new(),
                inputs: inputs.clone(),
            },
        };
        match found.iter_mut().find(|(steps, _)| steps == &listed.steps) {
            Some((_, held)) => {
                held.absorb(next);
            }
            None => found.push((listed.steps.clone(), next)),
        }
    }
    found
}

/// The instance holding the verdict at `constraint`, and the verdict's name
/// there: its own `/constraint[k]` or its braces' `/braces/constraint[k]`,
/// with the key of the entry it is about where it is a forall block's over a
/// keyed collection; one on any other element is its block's.
fn constraint_holder(constraint: &InstancePath) -> Option<(InstancePath, Vec<PathStep>)> {
    let mut steps = constraint.steps().to_vec();
    let mut entry = None;
    if matches!(steps.last(), Some(PathStep::Element(_))) {
        entry = steps.pop().filter(names_an_entry);
    }
    let last = steps.pop()?;
    if !matches!(last, PathStep::Constraint(_)) {
        return None;
    }
    let mut own: Vec<PathStep> = [last].into_iter().chain(entry).collect();
    if steps.last() == Some(&PathStep::Braces) {
        steps.pop();
        own.insert(0, PathStep::Braces);
    }
    let holder = InstancePath::from_steps(constraint.root().clone(), steps).ok()?;
    Some((holder, own))
}

/// Whether `element`, of what a forall block ranges over, is a keyed entry,
/// which the relation names the block's verdict on.
fn names_an_entry(element: &PathStep) -> bool {
    matches!(element, PathStep::Element(PathElement::Key(_)))
}

type PlaceMatch = Box<dyn Fn(&Place) -> bool>;

/// The instance holding the place at `place`, and which of its relation's
/// places it is, as [`place_in`] reads its steps.
fn place_holder(place: &InstancePath) -> Option<(InstancePath, PlaceMatch)> {
    let steps = place.steps();
    let (holder_len, matches) = place_in(steps)?;
    let holder =
        InstancePath::from_steps(place.root().clone(), steps[..holder_len].to_vec()).ok()?;
    Some((holder, matches))
}

/// How many leading steps of `steps` name the instance holding the place
/// at `steps`, and which of that instance's relation's places it is: a
/// member by name, an element of a list read by index as the list's, a
/// constraint, a forall block's verdict on a keyed entry as that entry's and
/// on an element read by index as the block's, or an `auto` site. None for a
/// place of any other kind.
fn place_in(steps: &[PathStep]) -> Option<(usize, PlaceMatch)> {
    let (last, before) = steps.split_last()?;
    match last {
        PathStep::Member(name) => {
            let name: PathName = name.clone();
            Some((
                before.len(),
                Box::new(move |held| held == &Place::Member(name.clone())),
            ))
        }
        PathStep::Auto(site) => {
            let site = site.clone();
            Some((
                before.len(),
                Box::new(move |held| held == &Place::Auto(site.clone())),
            ))
        }
        PathStep::Constraint(_) => {
            let own = vec![last.clone()];
            Some((
                before.len(),
                Box::new(
                    move |held| matches!(held, Place::Constraint(name) if name.typed() == own),
                ),
            ))
        }
        PathStep::Element(element) => match before.last()? {
            PathStep::Member(collection) if matches!(element, PathElement::Index(_)) => {
                let collection = collection.clone();
                Some((
                    before.len() - 1,
                    Box::new(move |held| held == &Place::Element(collection.clone())),
                ))
            }
            PathStep::Constraint(_) if !matches!(element, PathElement::SetMember(_)) => {
                let entry = Some(last).filter(|last| names_an_entry(last));
                let own: Vec<PathStep> = before.last().into_iter().chain(entry).cloned().collect();
                Some((
                    before.len() - 1,
                    Box::new(
                        move |held| matches!(held, Place::Constraint(name) if name.typed() == own),
                    ),
                ))
            }
            _ => None,
        },
        _ => None,
    }
}

/// `Reach::moves_an_answer` in each case of `part_reach`'s
/// `PartReach::moves_an_answer`, on relations read from a host and then
/// edited, for no design's relation has a term read an unknown whose place
/// it does not list. A term reading Beam's own `k` is used through `k`'s
/// answer by a reach moving `len` while `k`'s listed place names `len`, and
/// not once that place names no input. Where it cannot tell, it counts: a
/// term reading `k` whose place the relation does not list, or reading
/// `a.k`, an unknown held one instance deeper, whatever `k`'s own place
/// names. A reach moving no input, the owner's, never uses a term so; a
/// whole reach always does.
#[test]
fn a_term_is_used_through_an_answer_a_moved_input_can_affect_or_where_it_cannot_tell() {
    use crate::program::{Program, path};
    let name = |text: &str| PathName::new(text).unwrap_or_else(|error| panic!("{error:?}"));
    let program = Program::new(
        "structure def Beam { param len : Length   param k : Length = auto   \
         constraint k >= 0mm   constraint k >= len - 40mm   constraint k <= len   minimize k }\n\
         structure def Probe { param x : Length }\n\
         structure def Asm { sub a : Beam { len = 30mm }   sub c : Probe { x = self.a.k } }",
        "Asm",
    );
    let (host, loaded) = program
        .loaded()
        .unwrap_or_else(|why| panic!("the source loads: {why}"));
    let mut relations = Relations::read(host, loaded, path("Asm"));
    let beam = relations
        .relation_at(&path("Asm.a"))
        .cloned()
        .unwrap_or_else(|| panic!("Beam's problem is read: {:?}", relations.unread));
    let owner = relations
        .owner_relation()
        .unwrap_or_else(|| panic!("the owner's problem is read: {:?}", relations.unread));

    let reads_k = beam.objectives[0].terms[0].affected_by.clone();
    assert_eq!(
        reads_k
            .unknowns
            .iter()
            .map(UnknownName::typed)
            .collect::<Vec<_>>(),
        [vec![PathStep::Member(name("k"))]],
        "Beam's term reads its own `k`"
    );
    let moving_len = Reach::Moving {
        unknowns: Vec::new(),
        inputs: beam
            .inputs
            .iter()
            .map(|given| given.input.clone())
            .collect(),
    };
    assert_eq!(
        moving_len,
        Reach::Moving {
            unknowns: Vec::new(),
            inputs: vec![Input::Parameter(name("len"))],
        },
        "Beam is given `len`"
    );
    let k_place = Place::Member(name("k"));
    assert!(
        beam.places.iter().any(|held| held.place == k_place
            && held
                .affected_by
                .inputs
                .contains(&Input::Parameter(name("len")))),
        "`k`'s listed place names `len`, which `k`'s solve is given: {:?}",
        beam.places
    );
    let reads_a_k = Affectors {
        unknowns: owner
            .arguments
            .iter()
            .flat_map(|argument| &argument.below)
            .flat_map(|below| below.unknowns.iter().cloned())
            .collect(),
        inputs: Vec::new(),
    };
    assert_eq!(
        reads_a_k
            .unknowns
            .iter()
            .map(UnknownName::typed)
            .collect::<Vec<_>>(),
        [vec![
            PathStep::Member(name("a")),
            PathStep::Member(name("k"))
        ]],
        "the owner's argument for `c.x` reads `a.k`, held one instance deeper"
    );

    let mut affected_by_nothing = beam.clone();
    for held in &mut affected_by_nothing.places {
        if held.place == k_place {
            held.affected_by.inputs.clear();
        }
    }
    let mut unlisted = beam.clone();
    unlisted.places.retain(|held| held.place != k_place);

    assert!(
        moving_len.moves_an_answer(&beam, &reads_k),
        "`k`'s listed place names `len`: the term is used"
    );
    assert!(
        !moving_len.moves_an_answer(&affected_by_nothing, &reads_k),
        "`k`'s listed place names no input moved: the term is not used"
    );
    assert!(
        moving_len.moves_an_answer(&unlisted, &reads_k),
        "`k`'s place is not listed: where it cannot tell, it counts"
    );
    assert!(
        moving_len.moves_an_answer(&affected_by_nothing, &reads_a_k),
        "`a.k` is held deeper, and `k`'s own place is not its: where it cannot tell, it counts"
    );
    let moving_no_input = Reach::Moving {
        unknowns: reads_k.unknowns.clone(),
        inputs: Vec::new(),
    };
    assert!(
        !moving_no_input.moves_an_answer(&unlisted, &reads_k),
        "a reach moving no input moves no answer, even where the relation cannot tell"
    );
    assert!(
        Reach::Whole.moves_an_answer(&affected_by_nothing, &reads_k),
        "a whole reach moves every answer"
    );
}
