//! The test solver's two small kinds: the node that holds its candidates,
//! which the solve declares as a child of its body, bound to the snapshot
//! input; and the node at each unknown's step below the solve, which holds
//! the decision the solve made for it as a constant and answers it. The
//! solve declares both by their ids, importing neither.

use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};

use super::candidates::{CANDIDATES, TestCandidates};
use crate::core_seam;
use crate::decision::Decision;
use crate::declarations::DECISION;
use crate::kind_ids;

/// The candidates the snapshot holds, passed on; absent where it holds
/// none.
pub(crate) struct CandidatesKind;

impl Kind for CandidatesKind {
    type Out = TestCandidates;
    const ID: KindId = kind_ids::TEST_CANDIDATES;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<TestCandidates> {
        match core_seam::optional::<TestCandidates, _>(cx, &Ref::binding(CANDIDATES)).await {
            Ok(Some(candidates)) => core_seam::passed_on(candidates),
            Ok(None) => core_seam::absent(),
            Err(answered) => answered,
        }
    }

    fn content(out: &TestCandidates) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &TestCandidates) -> u64 {
        u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
    }
}

/// The decision its declaration holds.
pub(crate) struct DecisionKind;

impl Kind for DecisionKind {
    type Out = Decision;
    const ID: KindId = kind_ids::TEST_DECISION;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Decision> {
        match core_seam::need::<Decision, _>(cx, &Ref::binding(DECISION)).await {
            Ok(decision) => core_seam::passed_on(decision),
            Err(answered) => answered,
        }
    }

    fn content(out: &Decision) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &Decision) -> u64 {
        u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
    }
}
