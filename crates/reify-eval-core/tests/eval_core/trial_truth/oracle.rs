//! What the judge holds a log against (design 3, 4): the reference once
//! it has answered the opener, for the structure of each trial and what
//! each trial's working-out reached; `Fresh(S, q)`, what an oracle core
//! answers on the snapshot itself; and per trial the edited snapshot, the
//! reads it speaks for and `Fresh(Edited(S, σ), q)`. An oracle core is a
//! fresh core on an empty store that the kind of family builds; it is
//! asked as a host asks, and opens no view at the reads compared.
//!
//! What an oracle core answers at a family's read depends only on the
//! filling, and on an edited snapshot only on the slots on trial and the
//! substitution as well, never on the problem, the order of reads or the
//! route (design 5.5, "Cost"): so `Oracles`, one per filling, asks each
//! once and shares it.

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

/// What an oracle core answered at each of a family's reads.
pub type Sights = BTreeMap<ModelPath, Sight>;

/// A substitution: the part supposed at each place on trial.
type Substitution = Vec<(ModelPath, Part)>;

/// The oracle cores' answers for the cases of one filling, each asked
/// once.
pub struct Oracles {
    oracle_core: fn() -> Core,
    reads: Vec<ModelPath>,
    surrounding: Option<Rc<Sights>>,
    edited: BTreeMap<Substitution, Rc<Sights>>,
    runs: u64,
}

/// One trial's edited snapshot: the reads of the trial it speaks for, and
/// what an oracle core answers on it at each of the family's reads.
pub struct Edited {
    pub compared: Vec<Read>,
    pub sights: Rc<Sights>,
}

/// What the judge holds the log of one case against.
pub struct Truth {
    reference: Reference,
    opener: ModelPath,
    /// `Fresh(S, q)` at each of the family's reads.
    pub surrounding: Rc<Sights>,
    /// Per trial: its edited snapshot, none where it is not built.
    pub edited: Vec<Option<Edited>>,
    /// Per trial: each path whose working-out reached a place the trial
    /// supposed, by the reference's trace from the trial's own seeds.
    pub depended: Vec<BTreeSet<ModelPath>>,
}

impl Truth {
    /// The trials the reference ran for the opener, in order.
    pub fn trials(&self) -> &[Trial] {
        self.reference.trials(&self.opener)
    }
}

impl Oracles {
    /// The oracles of one filling whose family reads `reads`, each oracle
    /// core built by `oracle_core`.
    pub fn new(oracle_core: fn() -> Core, reads: &[ModelPath]) -> Self {
        Oracles {
            oracle_core,
            reads: reads.to_vec(),
            surrounding: None,
            edited: BTreeMap::new(),
            runs: 0,
        }
    }

    /// How many oracle cores have run.
    pub fn runs(&self) -> u64 {
        self.runs
    }

    /// The truth of the design `design`, whose opener at `opener` supposes
    /// `unknowns` to be each of `candidates` in turn.
    ///
    /// # Panics
    ///
    /// Where the reference ran another number of trials than there are
    /// candidates: every candidate opens a trial with a read.
    pub fn truth(
        &mut self,
        design: &Inputs,
        opener: &ModelPath,
        unknowns: &[ModelPath],
        candidates: &[Vec<Part>],
    ) -> Truth {
        let reference = probed(design, opener);
        let trials = reference.trials(opener);
        assert_eq!(
            trials.len(),
            candidates.len(),
            "the reference ran a trial for each candidate"
        );
        let surrounding = self.surrounding(design);
        let mut edited = Vec::new();
        let mut trace_depended = Vec::new();
        for (trial, candidate) in trials.iter().zip(candidates) {
            let substitution = unknowns.iter().cloned().zip(candidate.iter().copied());
            edited.push(self.edited(design, opener, trial, substitution.collect()));
            trace_depended.push(depended(trial.reference(), &trial.own_seeds()));
        }
        Truth {
            reference,
            opener: opener.clone(),
            surrounding,
            edited,
            depended: trace_depended,
        }
    }

    fn surrounding(&mut self, design: &Inputs) -> Rc<Sights> {
        if let Some(sights) = &self.surrounding {
            return Rc::clone(sights);
        }
        let sights = Rc::new(self.fresh(to_core(design)));
        self.surrounding = Some(Rc::clone(&sights));
        sights
    }

    fn edited(
        &mut self,
        design: &Inputs,
        opener: &ModelPath,
        trial: &Trial,
        substitution: Substitution,
    ) -> Option<Edited> {
        let edit = EditedSnapshot::of(design, trial)?;
        let compared = compared(trial, opener, &edit).reads;
        let sights = match self.edited.get(&substitution) {
            Some(sights) => Rc::clone(sights),
            None => {
                let sights = Rc::new(self.fresh(edit.inputs().to_vec()));
                self.edited.insert(substitution, Rc::clone(&sights));
                sights
            }
        };
        Some(Edited { compared, sights })
    }

    /// What a fresh oracle core answers at each of the family's reads on
    /// the snapshot of `inputs`, asked in one request.
    ///
    /// # Panics
    ///
    /// Where the request is told nothing final at a read: an oracle core on
    /// an ungated kernel answers every path.
    fn fresh(&mut self, inputs: Vec<(InputKey, Input)>) -> Sights {
        self.runs += 1;
        let mut core = (self.oracle_core)();
        let snapshot = core.snapshot(inputs);
        let paths: Vec<Path> = self.reads.iter().map(ModelPath::to_core).collect();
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
        self.reads.iter().map(sight_at).collect()
    }
}
