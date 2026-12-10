//! What the gate's walks share, and nothing else: `GateWalk`, a walk with
//! the counts it must reach and the rules it must see fail, and the first
//! snapshot, the first request and the moves and demands both gate files
//! (`gate`, `gate_runs`) build their walks from.

use super::family::{DemandId, Family, Rule, SnapshotNo};
use super::moves::{Move, On, RequestNo, Step, in_words};
use super::reached::Count;
use super::sessions::{Walk, walk_judging_runs};

/// A walk, the counts it must reach above zero, the rules counted on its
/// family that it must see fail, and the most moves after the setup of a
/// session whose runs are logged and judged, which is the walk's longest
/// unless the walk says otherwise.
pub(crate) struct GateWalk {
    pub(crate) walk: Walk,
    required: Vec<Count>,
    failing: Vec<Rule>,
    runs_judged: usize,
}

/// The counts every walk reaches.
const EVERY_WALK: [Count; 3] = [Count::Sessions, Count::Moves, Count::AnswersCompared];

impl GateWalk {
    /// `walk`, which must reach the counts every walk reaches and `required`.
    pub(crate) fn new(walk: Walk, required: &[Count]) -> Self {
        Self {
            runs_judged: walk.longest,
            walk,
            required: [&EVERY_WALK[..], required].concat(),
            failing: Vec::new(),
        }
    }

    /// The same walk, which must also see each of `rules` fail.
    pub(crate) fn failing(self, rules: &[Rule]) -> Self {
        Self {
            failing: rules.to_vec(),
            ..self
        }
    }

    /// The same walk, the runs of its longest sessions not judged: those
    /// sessions are played on cores whose runs are not logged, and the
    /// checks of `eval-core-snapshot-function` judge them as before.
    pub(crate) fn runs_judged_one_move_shorter(self) -> Self {
        Self {
            runs_judged: self.walk.longest - 1,
            ..self
        }
    }

    /// The same walk with sessions one move longer, its runs judged one
    /// move further, and the same counts.
    pub(crate) fn one_longer(self) -> Self {
        let walk = Walk {
            longest: self.walk.longest + 1,
            ..self.walk
        };
        Self {
            walk,
            runs_judged: self.runs_judged + 1,
            ..self
        }
    }

    /// Walks it, failing on a mismatch, or where a required count is zero.
    pub(crate) fn walked(&self) {
        let label = self.label();
        let reached = walk_judging_runs(&self.walk, self.runs_judged);
        let reached = reached.unwrap_or_else(|mismatch| panic!("{mismatch}"));
        println!("{label}: {reached}");
        let unreached = reached.unreached().into_iter();
        let missed: Vec<Count> = unreached
            .filter(|count| self.required.contains(count))
            .collect();
        assert!(
            missed.is_empty(),
            "{label}: the walk left these counts at zero: {missed:?}"
        );
        let failing = self.failing.iter().copied();
        let never: Vec<Rule> = failing.filter(|rule| reached.failed(*rule) == 0).collect();
        assert!(
            never.is_empty(),
            "{label}: the walk never saw these rules fail: {never:?}"
        );
    }

    /// The walk's family and alphabet, and its setup in words where it has
    /// one, which tells apart two walks of one family and alphabet; and how
    /// far its runs were judged, where not as far as its longest sessions.
    fn label(&self) -> String {
        let Walk {
            family,
            alphabet,
            setup,
            longest,
        } = &self.walk;
        let mut label = format!("{}, {}", family.name, alphabet.name);
        if !setup.is_empty() {
            let steps: Vec<Step> = setup.iter().copied().map(Step::Move).collect();
            let words = in_words(family, &steps);
            label = format!("{label} (after {})", words.steps.join("; "));
        }
        if self.runs_judged < *longest {
            let judged = self.runs_judged;
            label = format!("{label} (the runs judged up to {judged} moves of {longest})");
        }
        label
    }
}

pub(crate) const FIRST: SnapshotNo = SnapshotNo(0);
pub(crate) const FIRST_REQUEST: RequestNo = RequestNo(0);

/// A request for `demand` on `on`, with no budget.
pub(crate) fn open(on: On, demand: DemandId) -> Move {
    Move::Open {
        on,
        demand,
        budget: None,
    }
}

/// `family`'s demands under `labels`.
pub(crate) fn demands(family: &Family, labels: &[&str]) -> Vec<DemandId> {
    let each = labels.iter().map(|label| family.demand_labelled(label));
    each.collect()
}
