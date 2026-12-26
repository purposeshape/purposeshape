//! The unit kind (solve-on-the-core κ₁ #11846, PRD 15 point 7): a node that
//! passes on the unit of source bound to it as a snapshot input. A problem
//! carries each formula by its unit's key, not its content
//! ([`crate::formulas`]), so only a solve that builds a flat problem reads
//! a unit: it declares one of these below itself per key, bound to that
//! key's input (`declarations::unit_input`, `step_map::unit`), and reads
//! them all in one request ([`crate::core_seam::read_children`]).

use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};
use reify_eval_source::Unit;

use crate::content::content_of;
use crate::core_seam;
use crate::declarations::UNIT;
use crate::kind_ids;

pub(crate) struct UnitKind;

impl Kind for UnitKind {
    type Out = Unit;
    const ID: KindId = kind_ids::UNIT;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Unit> {
        match core_seam::need::<Unit, _>(cx, &Ref::binding(UNIT)).await {
            Ok(unit) => core_seam::passed_on(unit),
            Err(answered) => answered,
        }
    }

    fn content(out: &Unit) -> Option<Hash128> {
        Some(content_of(&out.content))
    }

    fn size(out: &Unit) -> u64 {
        u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
    }
}
