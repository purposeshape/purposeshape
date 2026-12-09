//! The oracle for what fresh evaluations do: given demands held on
//! snapshots, in order, what a core that answers each on a snapshot made
//! whole, runs to rest and ends files of each kind, and the bodies it
//! starts. Cold, memoised per list of demands; or on a given store.
//! What it is for: .claude/skills/eval-core-no-extra-work/SKILL.md.

use std::collections::BTreeMap;

use reify_eval_core::{Budget, Demand, Store};

use super::driver::{Driver, HeldDemand, kinds_counted, with_probe};
use crate::sequences::design::{Inputs, ModelPath, to_core};
use crate::toy::{self, Filed, Plain};

/// A demand held on a snapshot: the snapshot's inputs, and the paths.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct HeldPair {
    pub inputs: Inputs,
    pub demand: Vec<ModelPath>,
}

/// Each demand `driver`'s session held before its closing probe, in the
/// order first held.
pub fn held_by(driver: &Driver) -> Vec<HeldPair> {
    let held = driver.held_demands().iter();
    held.map(|held| pair_of(driver, *held)).collect()
}

/// `held`, a demand of `driver`'s session, as its snapshot's inputs and
/// its paths.
pub fn pair_of(driver: &Driver, held: HeldDemand) -> HeldPair {
    HeldPair {
        inputs: driver.inputs(held.on).clone(),
        demand: driver.family().paths(held.asks).to_vec(),
    }
}

/// What a core did answering a list of held demands: the results of each
/// kind its store holds, and its work, with the body runs of each kind
/// `kinds_counted` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    pub filed: Filed,
    pub started: toy::Work,
}

/// What cold cores do, by the list of held demands they answered.
#[derive(Default)]
pub struct Fresh {
    cold: BTreeMap<Vec<HeldPair>, Answered>,
}

impl Fresh {
    /// What a core on an empty store does answering `held`.
    pub fn cold(&mut self, held: &[HeldPair]) -> &Answered {
        if !self.cold.contains_key(held) {
            self.cold
                .insert(held.to_vec(), on_store(Store::default(), held));
        }
        &self.cold[held]
    }
}

/// What a core on `store` does answering `held`: each in order, on a
/// snapshot of its inputs made whole, asked without a budget, run to rest
/// and ended. The core has the plain toy kinds and the probe, a toy kernel
/// that makes boxes without waiting, and no debug mode.
pub fn on_store(store: Store, held: &[HeldPair]) -> Answered {
    let builder = with_probe::<Plain>(toy::with_every_kind()).on_store(store);
    let mut core = toy::ungated(builder, &toy::Watch::default());
    for HeldPair { inputs, demand } in held {
        let snapshot = core.snapshot(to_core(inputs));
        let paths = demand.iter().map(ModelPath::to_core);
        let request = core.evaluate(&snapshot, Demand::of(paths), Budget::unlimited());
        core.run();
        let _ = core.take_events();
        core.end(request);
    }
    Answered {
        filed: Filed::in_store(&core),
        started: toy::Work::of(&core, &kinds_counted()),
    }
}

mod tests {
    use reify_eval_core::Kind;

    use super::{Fresh, HeldPair, held_by, on_store};
    use crate::sequences::design::{Inputs, int, named};
    use crate::snapshot_function::driver::Driver;
    use crate::snapshot_function::families::two_cells_one_reading_the_other;
    use crate::snapshot_function::family::{Asks, Family, SnapshotNo};
    use crate::snapshot_function::moves::{Move, On, Step};
    use crate::toy::{self, Cell, Scope};

    /// The family's initial inputs, with a set to `a`.
    fn with_a(family: &Family, a: i64) -> Inputs {
        let mut inputs = family.inputs.clone();
        inputs.insert(named("a"), int(a));
        inputs
    }

    fn y_on(family: &Family, a: i64) -> HeldPair {
        let y = family.demand_labelled("[y]");
        HeldPair {
            inputs: with_a(family, a),
            demand: family.paths(Asks::Demand(y)).to_vec(),
        }
    }

    #[test]
    fn a_cold_core_asked_y_files_and_starts_the_root_x_and_y() {
        let family = two_cells_one_reading_the_other();
        let mut fresh = Fresh::default();
        let answered = fresh.cold(&[y_on(&family, 1)]);
        let filed = (answered.filed.of(Scope::ID), answered.filed.of(Cell::ID));
        assert_eq!(filed, (1, 2), "{answered:?}");
        let started = &answered.started;
        assert_eq!(
            (started.runs_of(Scope::ID), started.runs_of(Cell::ID)),
            (1, 2)
        );
        assert_eq!(started.runs(), 3, "{answered:?}");
    }

    #[test]
    fn two_demands_on_two_snapshots_file_the_union_of_what_each_files() {
        let family = two_cells_one_reading_the_other();
        let mut fresh = Fresh::default();
        let (on_1, on_2) = (y_on(&family, 1), y_on(&family, 2));
        let each = [&on_1, &on_2].map(|pair| fresh.cold(std::slice::from_ref(pair)).clone());
        assert_eq!(each[0].filed, each[1].filed, "a root, an x and a y each");
        let both = fresh.cold(&[on_1, on_2]);
        let filed = (both.filed.of(Scope::ID), both.filed.of(Cell::ID));
        assert_eq!(filed, (1, 4), "one root, which reads no a: {both:?}");
    }

    #[test]
    fn on_a_store_that_holds_everything_no_body_starts_and_nothing_more_is_filed() {
        let family = two_cells_one_reading_the_other();
        let mut driver = Driver::new(&family, toy::with_every_kind());
        let y = Move::Open {
            on: On::Held(SnapshotNo(0)),
            demand: family.demand_labelled("[y]"),
            budget: None,
        };
        driver.play(Step::Move(y));
        driver.play(Step::Move(Move::Run));
        let held = held_by(&driver);
        assert_eq!(held, [y_on(&family, 1)]);
        let on_the_session = on_store(driver.store_without_shapes(), &held);
        assert_eq!(on_the_session.started.runs(), 0, "{on_the_session:?}");
        assert_eq!(on_the_session.filed, Fresh::default().cold(&held).filed);
        assert_eq!(on_the_session.filed, driver.filed());
    }
}
