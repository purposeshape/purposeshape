//! What the gate's walks share, and nothing else: `GateWalk`, a walk with
//! the counts it must reach and the rules it must see fail, and the first
//! snapshot, the first request and the moves and demands both gate files
//! (`gate`, `gate_runs`) build their walks from.

use super::family::{DemandId, Family, Rule, SnapshotNo};
use super::moves::{Move, On, RequestNo, Step, in_words};
use super::reached::Count;
use super::sessions::{Walk, walk};

/// A walk, the counts it must reach above zero, and the rules counted on
/// its family that it must see fail.
pub(crate) struct GateWalk {
    pub(crate) walk: Walk,
    required: Vec<Count>,
    failing: Vec<Rule>,
}

/// The counts every walk reaches.
const EVERY_WALK: [Count; 3] = [Count::Sessions, Count::Moves, Count::AnswersCompared];

impl GateWalk {
    /// `walk`, which must reach the counts every walk reaches and `required`.
    pub(crate) fn new(walk: Walk, required: &[Count]) -> Self {
        Self {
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

    /// The same walk with sessions one move longer, and the same counts.
    pub(crate) fn one_longer(self) -> Self {
        let walk = Walk {
            longest: self.walk.longest + 1,
            ..self.walk
        };
        Self { walk, ..self }
    }

    /// Walks it, failing on a mismatch, or where a required count is zero.
    pub(crate) fn walked(&self) {
        let label = self.label();
        let reached = walk(&self.walk).unwrap_or_else(|mismatch| panic!("{mismatch}"));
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
    /// one, which tells apart two walks of one family and alphabet.
    fn label(&self) -> String {
        let Walk {
            family,
            alphabet,
            setup,
            ..
        } = &self.walk;
        let named = format!("{}, {}", family.name, alphabet.name);
        if setup.is_empty() {
            return named;
        }
        let steps: Vec<Step> = setup.iter().copied().map(Step::Move).collect();
        let words = in_words(family, &steps);
        format!("{named} (after {})", words.steps.join("; "))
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
