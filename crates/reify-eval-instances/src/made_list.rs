//! The made-list kind (design 15.1, rule B; PRD 5.4): the list of what a
//! node's unit made, `/made`, each made instance by its step below that
//! node, in the order made. A node whose rounds made anything declares it
//! once they end, however they end; one that made nothing declares none.
//! Its declaration holds the list as a constant, and its result is that
//! list: it reads nothing evaluated and declares no children. The summary
//! of the instance the node belongs to reads it, and only that summary, so
//! each made instance is counted once.

use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};

use crate::core_seam;
use crate::declarations::{MADE, MadeList};
use crate::kind_ids;

pub(crate) struct MadeListKind;

impl Kind for MadeListKind {
    type Out = MadeList;
    const ID: KindId = kind_ids::MADE_LIST;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<MadeList> {
        match core_seam::need::<MadeList, _>(cx, &Ref::binding(MADE)).await {
            Ok(list) => core_seam::passed_on(list),
            Err(answered) => answered,
        }
    }

    fn content(out: &MadeList) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &MadeList) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.0.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}
