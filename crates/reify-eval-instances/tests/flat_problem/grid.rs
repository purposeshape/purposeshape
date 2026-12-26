//! The grid as the probe is given it: a snapshot input listing, at each of
//! the owner's unknowns' steps, the values the design lists for it, as the
//! reference is given its candidates; and the kind through which a body
//! reads it, since the probe's own declaration binds no input.

use reify_eval_core::{
    Binding, Cx, Declaration, Failure, Hash128, Input, InputKey, Kind, KindId, Outcome, Produced,
    Ref, Step,
};
use reify_eval_instances::planning_layout::unknown_step;
use reify_ir::Value;

use crate::design::Design;

/// The values listed at each of the owner's unknowns' steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    lists: Vec<(Step, Vec<Value>)>,
}

impl Grid {
    /// The grid of `design`'s owner's unknowns.
    pub fn of(design: &Design) -> Self {
        let lists = (0..design.unknowns.len())
            .map(|index| {
                let path = design.unknown_path(index);
                let last = path.steps().last().expect("an unknown's path has a step");
                let step = unknown_step(last)
                    .unwrap_or_else(|| panic!("`{path}` names an unknown by its last step"));
                let values = design.unknowns[index]
                    .values
                    .iter()
                    .map(|value| value.value());
                (step, values.collect())
            })
            .collect();
        Self { lists }
    }

    /// The values listed at `step`; none where it lists none.
    pub fn at(&self, step: &Step) -> Option<&[Value]> {
        self.lists
            .iter()
            .find(|(listed, _)| listed == step)
            .map(|(_, values)| values.as_slice())
    }

    /// The snapshot input the grid is loaded as.
    pub fn input(&self) -> (InputKey, Input) {
        let content = Hash128::of_bytes(format!("{self:?}").as_bytes());
        (key(), Input::of(self.clone(), content))
    }
}

fn key() -> InputKey {
    InputKey::named("flat-problem-check.grid")
}

const BOUND: &str = "grid";

/// The grid as a body reads it: through a child of its own whose
/// declaration binds the input; none where no grid is loaded.
pub async fn read(cx: &Cx) -> Option<std::sync::Arc<Grid>> {
    let declaration = Declaration::new(GridReader::ID).bind(BOUND, Binding::Input(key()));
    match cx
        .child::<Grid>(Step::named("flat-problem-check.grid"), declaration)
        .await
    {
        Outcome::Value(grid) => Some(grid),
        Outcome::Absent | Outcome::Failure(_) => None,
    }
}

/// The kind that answers the grid its declaration binds.
pub struct GridReader;

impl Kind for GridReader {
    type Out = Grid;
    const ID: KindId = KindId("flat-problem-check.grid");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Grid> {
        let at = Ref::binding(BOUND);
        Produced::Deterministic(match cx.read::<Grid>(&at).await {
            Outcome::Value(grid) => Outcome::of((*grid).clone()),
            Outcome::Absent => Outcome::Absent,
            Outcome::Failure(_) => Outcome::Failure(Failure::BlockedBy { at }),
        })
    }

    fn content(out: &Grid) -> Option<Hash128> {
        Some(Hash128::of_bytes(format!("{out:?}").as_bytes()))
    }

    fn size(out: &Grid) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.lists.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}
