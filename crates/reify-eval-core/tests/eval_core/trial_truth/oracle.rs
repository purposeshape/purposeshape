//! What the judges hold a case against: the reference once it has answered
//! the opener, for the structure of each trial and what each trial's
//! working-out reached; `Fresh(S, q)`, what an oracle core answers on the
//! snapshot itself; and per trial the edited snapshot, the reads it speaks
//! for and `Fresh(Edited(S, σ), q)`. An oracle core is a fresh core on an
//! empty store with the same kinds under the toy ids as the core under
//! test; it is asked as a host asks, and opens no view at the reads K1
//! compares.
//!
//! What an oracle core answers on an edited snapshot that holds every
//! place its trial supposes depends only on the filling, the snapshot a
//! route has edited it to, the slots on trial and the substitution, never
//! on the problem, the order of reads or the rest of the route. An edit
//! that leaves a supposed place as it is, its parent worked out by no read
//! of the trial, leaves there a node that may read the opener, so what it
//! answers depends on the whole design (`EditedKey`). What an oracle core
//! answers on the snapshot itself depends on the filling and the route's
//! edit, and where a place reads the opener on the opener's decision as
//! well (`Surrounding`). So `Oracles`, one per filling and opener, asks
//! each once and shares it.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use reify_eval_core::{Budget, Core, Demand, Event, Input, InputKey, Path};

use crate::probe::Sight;
use crate::sequences::dependence::depended;
use crate::sequences::design::{Inputs, ModelPath, Part, to_core};
use crate::sequences::edited_snapshot::EditedSnapshot;
use crate::sequences::edited_trials::sight;
use crate::sequences::reference::{Reference, Trial};
use crate::sequences::single_view_reads::{Read, compared};
use crate::sequences::under_r::probed;

use super::problem::Candidate;
use super::route::OnSnapshot;

/// What an oracle core answered at each of a family's reads.
pub type Sights = BTreeMap<ModelPath, Sight>;

/// A substitution: the part supposed at each place on trial.
type Substitution = Vec<(ModelPath, Part)>;

/// What an oracle core's answers on an edited snapshot depend on: the
/// snapshot a route edited the design to, the substitution, and where the
/// edit leaves a place the trial supposes as it is, the design.
type EditedKey = (OnSnapshot, Substitution, Option<Inputs>);

/// What `Fresh(S, q)` at a family's reads depends on beside the filling.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Surrounding {
    /// Nothing more: no place reads the opener.
    TheFilling,
    /// The opener's decision, which its parts read: the places it
    /// supposes, its candidates and the reads that decide.
    TheDecision {
        unknowns: Vec<ModelPath>,
        candidates: Vec<Candidate>,
        deciding: Vec<ModelPath>,
    },
}

/// The oracle cores' answers for the cases of one filling and opener,
/// each asked once.
pub struct Oracles {
    oracle_core: fn() -> Core,
    reads: Vec<ModelPath>,
    surrounding: BTreeMap<(OnSnapshot, Surrounding), Rc<Sights>>,
    edited: BTreeMap<EditedKey, Rc<Sights>>,
    runs: u64,
}

/// One trial's edited snapshot: the reads of the trial it speaks for, and
/// what an oracle core answers on it at each of the family's reads.
pub struct Edited {
    pub compared: Vec<Read>,
    pub sights: Rc<Sights>,
}

/// What the judges hold one case against.
pub struct Truth {
    reference: Reference,
    opener: ModelPath,
    /// `Fresh(S, q)` at each of the family's reads.
    pub surrounding: Rc<Sights>,
    /// Per trial: its edited snapshot, none where it is not built.
    pub edited: Vec<Option<Edited>>,
    /// Per trial: each path that depended on the trial's substitution, by
    /// the reference's trace from the trial's own seeds (the rule of
    /// contract 6, "What "depended" means").
    pub depended: Vec<BTreeSet<ModelPath>>,
}

impl Truth {
    /// The trials the reference ran for the opener, in order.
    pub fn trials(&self) -> &[Trial] {
        self.reference.trials(&self.opener)
    }
}

/// One answer of the opener in a case, as the oracles see it.
pub struct Asked<'a> {
    /// The snapshot S of the case.
    pub design: &'a Inputs,
    /// The design the reference interprets for the trials: S, or S with
    /// its opener declared a probe, whose trials read every constraint of
    /// every candidate.
    pub interpreted: &'a Inputs,
    /// The snapshot of S the opener answered on.
    pub on: &'a OnSnapshot,
    pub opener: &'a ModelPath,
    /// The places the opener supposes, in order.
    pub unknowns: &'a [ModelPath],
    pub candidates: &'a [Candidate],
    pub surrounding: Surrounding,
}

impl Oracles {
    /// The oracles of one filling whose family reads `reads`, each oracle
    /// core built by `oracle_core`.
    pub fn new(oracle_core: fn() -> Core, reads: &[ModelPath]) -> Self {
        Oracles {
            oracle_core,
            reads: reads.to_vec(),
            surrounding: BTreeMap::new(),
            edited: BTreeMap::new(),
            runs: 0,
        }
    }

    /// How many oracle cores have run.
    pub fn runs(&self) -> u64 {
        self.runs
    }

    /// The truth of the case `asked`: each trial the reference ran for its
    /// opener stands for the candidate of its number, since the opener
    /// tries its candidates in order, each in a trial of its own.
    ///
    /// # Panics
    ///
    /// Where the reference ran more trials than there are candidates.
    pub fn truth(&mut self, asked: Asked) -> Truth {
        let design = asked.on.of(asked.design);
        let reference = probed(&asked.on.of(asked.interpreted), asked.opener);
        let trials = reference.trials(asked.opener);
        assert!(
            trials.len() <= asked.candidates.len(),
            "the reference ran a trial for each candidate at most"
        );
        let on = asked.on;
        let surrounding = self.surrounding(&design, (on.clone(), asked.surrounding));
        let mut edited = Vec::new();
        let mut trace_depended = Vec::new();
        for (trial, candidate) in trials.iter().zip(asked.candidates) {
            let substitution = asked
                .unknowns
                .iter()
                .cloned()
                .zip(candidate.iter().copied());
            let substitution = substitution.collect();
            let key = (on.clone(), substitution);
            edited.push(self.edited(&design, asked.opener, trial, key));
            trace_depended.push(depended(trial.reference(), &trial.own_seeds()));
        }
        Truth {
            reference,
            opener: asked.opener.clone(),
            surrounding,
            edited,
            depended: trace_depended,
        }
    }

    fn surrounding(&mut self, design: &Inputs, key: (OnSnapshot, Surrounding)) -> Rc<Sights> {
        if let Some(sights) = self.surrounding.get(&key) {
            return Rc::clone(sights);
        }
        let sights = Rc::new(self.fresh(to_core(design)));
        self.surrounding.insert(key, Rc::clone(&sights));
        sights
    }

    fn edited(
        &mut self,
        design: &Inputs,
        opener: &ModelPath,
        trial: &Trial,
        key: (OnSnapshot, Substitution),
    ) -> Option<Edited> {
        let edit = EditedSnapshot::of(design, trial)?;
        let compared = compared(trial, opener, &edit).reads;
        let replaced: usize = edit.replaced().values().map(BTreeSet::len).sum();
        let leaves_one = replaced < trial.supposed().count();
        let key = (key.0, key.1, leaves_one.then(|| design.clone()));
        let sights = match self.edited.get(&key) {
            Some(sights) => Rc::clone(sights),
            None => {
                let sights = Rc::new(self.fresh(edit.inputs().to_vec()));
                self.edited.insert(key, Rc::clone(&sights));
                sights
            }
        };
        Some(Edited { compared, sights })
    }

    /// What a fresh oracle core answers at each of the family's reads on
    /// the snapshot of `inputs`.
    fn fresh(&mut self, inputs: Vec<(InputKey, Input)>) -> Sights {
        self.runs += 1;
        fresh(self.oracle_core, inputs, &self.reads)
    }
}

/// What a fresh core `oracle_core` builds answers at each of `reads` on the
/// snapshot of `inputs`, asked in one request.
///
/// # Panics
///
/// Where the request is told nothing final at a read: an oracle core on an
/// ungated kernel answers every path.
pub fn fresh(
    oracle_core: fn() -> Core,
    inputs: Vec<(InputKey, Input)>,
    reads: &[ModelPath],
) -> Sights {
    let mut core = oracle_core();
    let snapshot = core.snapshot(inputs);
    let paths: Vec<Path> = reads.iter().map(ModelPath::to_core).collect();
    let request = core.evaluate(&snapshot, Demand::of(paths), Budget::unlimited());
    core.run();
    let mut answers = BTreeMap::new();
    for event in core.take_events() {
        if let Event::Answered {
            request: to,
            path,
            answer,
            ..
        } = event
            && to == request.id()
        {
            answers.insert(path, sight(answer));
        }
    }
    let sight_at = |read: &ModelPath| {
        let sight = answers.get(&read.to_core());
        let sight = sight.unwrap_or_else(|| panic!("an oracle core told nothing at {read:?}"));
        (read.clone(), sight.clone())
    };
    reads.iter().map(sight_at).collect()
}

mod tests {
    use super::{Asked, Oracles, Surrounding};
    use crate::probe::Sight;
    use crate::sequences::design::Part;
    use crate::sequences::edited_snapshot::fresh_core;
    use crate::sequences::under_r::at;
    use crate::trial_truth::families::opener_inside_an_instance::an_opener_inside_an_instance;
    use crate::trial_truth::route::OnSnapshot;
    use crate::trial_truth::template::{Designed, Filling, KindOfFamily, OpenerDeclared};

    /// The toy solve of "an opener inside an instance", Tw = [a], deciding
    /// by [a, inst/w] and then by [inst/u], with a = -40 and u = 8 supposed:
    /// the first trial reads only a, so no read of it works inst out and
    /// its edit leaves u as it is, a part of the solve, which no candidate
    /// satisfies there. The second trial's edit holds u at 8, whatever the
    /// oracles answered for the first.
    #[test]
    fn an_edit_that_leaves_a_supposed_place_as_it_is_is_answered_apart_from_one_that_holds_it() {
        let family = an_opener_inside_an_instance();
        let filling = Filling(vec![0]);
        let candidates = [vec![Part::Int(-40), Part::Int(8)]];
        let opener = family.opener(KindOfFamily::Solve);
        let unknowns = family.unknowns(&[0, 1]);
        let mut oracles = Oracles::new(fresh_core, &family.reads);
        let u = at(&["inst", "u"]);
        let mut at_u = |deciding: &[_]| {
            let designed = Designed {
                filling: &filling,
                on_trial: &[0, 1],
                candidates: &candidates,
                reads: deciding,
                deciding,
                declared: OpenerDeclared::AsItsKind,
            };
            let design = family.design(KindOfFamily::Solve, &designed);
            let truth = oracles.truth(Asked {
                design: &design,
                interpreted: &design,
                on: &OnSnapshot::default(),
                opener: &opener,
                unknowns: &unknowns,
                candidates: &candidates,
                surrounding: Surrounding::TheFilling,
            });
            let edited = truth.edited[0].as_ref().expect("an edited snapshot");
            edited.sights[&u].clone()
        };
        assert_ne!(at_u(&[at(&["a"]), at(&["inst", "w"])]), Sight::Int(8));
        assert_eq!(at_u(std::slice::from_ref(&u)), Sight::Int(8));
    }
}
