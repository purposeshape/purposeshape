//! A group's report node (docs/prds/solve-on-the-core.md sections 5.4 and
//! 5.8), declared by the planning node. It reads its group's solve with a
//! plain read, so it is never on a ring its solve is on (PRD 8): where the
//! solve answers a result, there is no loop to report; where it answers
//! "cycle", the report for the loop is not built yet, naming leaf η
//! (#11843), which builds it; a solve's other own failure it answers as
//! its own; any other failure blocks it.

use reify_eval_core::{Binding, Cx, Declaration, Hash128, Kind, KindId, Produced, Ref, Step};
use reify_eval_instances::{SolveReport, SolveResult, UnbuiltSolve};

use crate::core_seam::{self, Read};
use crate::kind_ids;

/// The binding naming the node's group's solve.
const SOLVE: &str = "solve";

/// The report node of the group whose solve is at `solve` below the
/// planning node, as the planning node declares it.
pub(crate) fn declared(solve: Step) -> Declaration {
    Declaration::new(kind_ids::REPORT).bind(SOLVE, Binding::Declarer(vec![solve]))
}

pub(crate) struct ReportKind;

impl Kind for ReportKind {
    type Out = SolveReport;
    const ID: KindId = kind_ids::REPORT;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<SolveReport> {
        let solve = Ref::binding(SOLVE);
        match core_seam::read::<SolveResult>(cx, &solve).await {
            Read::Value(_) => core_seam::value(SolveReport { for_loop: None }),
            Read::Cycle => core_seam::not_built_yet(Self::ID, UnbuiltSolve::LoopReport),
            Read::SolvesOwn(failure) => core_seam::shared(failure),
            Read::Absent | Read::Failed => core_seam::blocked_by(solve),
        }
    }

    fn content(out: &SolveReport) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &SolveReport) -> u64 {
        u64::try_from(std::mem::size_of_val(out)).unwrap_or(u64::MAX)
    }
}
