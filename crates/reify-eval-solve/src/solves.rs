//! The kind at an instance's `solves` (docs/prds/solve-on-the-core.md
//! section 5.4): the planning node, which will read its instance's
//! `problem` and answer its groups once leaf δ (#11839) builds it. As leaf
//! β (#11835) supplies it, it reads nothing and answers that the solve is
//! not built yet, naming leaf ε₂ (#11840), so the solve and its unknowns
//! answer that failure, and what reads an unknown is blocked by it.

use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced};
use reify_eval_instances::{Planning, UnbuiltSolve};

use crate::core_seam;

pub(crate) struct SolvesKind;

impl Kind for SolvesKind {
    type Out = Planning;
    const ID: KindId = KindId("solve.solves");
    const VERSION: u32 = 1;

    async fn run(_cx: &Cx) -> Produced<Planning> {
        core_seam::not_built_yet(Self::ID, UnbuiltSolve::Solve)
    }

    fn content(out: &Planning) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &Planning) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.groups.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}
