//! The unknown kind (PRD 5.6): the cell of a value the source leaves for a
//! solve to choose, `auto`, named or written as an argument. Its result is
//! a cell's, so every reader, the summary and an instance's value read it
//! as a cell.
//!
//! It reads its guards first ([`declaration_choice::choose`]); an unknown written as an
//! argument under a guard of the braces that write it then reads that
//! guard by the same rule ([`guards::hold_at`]): false, it is absent;
//! undefined, its presence is undetermined; failed, it is blocked. Then it
//! reads its decision, below its instance's solve at its own step, and
//! answers what a reader of a decision reads ([`Decision::cell_result`]):
//! the decided value, or undefined with its solve's reason as its cause, of
//! the reason's class (leaf η #11843). With no decision there, it is
//! undefined, a read of nothing, of class other.
//! Its solve's own failure is the unknown's: where the solve is on a ring,
//! so is the unknown, whose value the ring leaves undecided, and it answers
//! cycle, as each unknown of two solves inside each other's trials does
//! whichever is asked first (contract section 8); where the solve answered
//! a solve's failure, blocked or not built yet, the unknown answers it
//! (PRD solve-on-the-core 5.8). Any other failure of the solve, such as no
//! kind supplied for it, blocks the unknown (scenario S7).
//!
//! An unknown holding a structure value declares the instance opened from
//! it at `/open`, as a cell does ([`open::declaration`]).

use reify_eval_core::{Cx, Declaration, Hash128, Kind, KindId, Produced, Ref, Step};
use reify_ir::Value;

use crate::adapter::open;
use crate::cause::{Class, Undefined};
use crate::cell_result::CellResult;
use crate::core_seam;
use crate::decision::Decision;
use crate::declaration_choice;
use crate::declarations::{DECISION, DECLARER, WRITTEN_UNDER};
use crate::guards;
use crate::kind_ids;
use crate::step_map;

pub(crate) struct UnknownKind;

impl Kind for UnknownKind {
    type Out = CellResult;
    const ID: KindId = kind_ids::UNKNOWN;
    const VERSION: u32 = 4;

    async fn run(cx: &Cx) -> Produced<CellResult> {
        if let Err(answered) = declaration_choice::choose(cx, Self::ID).await {
            return answered;
        }
        if let Err(answered) = written_under(cx).await {
            return answered;
        }
        let at = Ref::binding(DECISION);
        match core_seam::optional_sharing_solve_failure::<Decision, _>(cx, &at).await {
            Ok(Some(decision)) => core_seam::value(decision.cell_result()),
            Ok(None) => core_seam::value(CellResult::new(
                Value::Undef,
                Undefined::read(vec![(at, Class::Other)]),
                &[],
            )),
            Err(answered) => answered,
        }
    }

    fn content(out: &CellResult) -> Option<Hash128> {
        Some(out.content())
    }

    /// `/open`, the instance opened from the structure value `out` holds,
    /// as a cell declares it.
    fn declares(out: &CellResult, step: &Step) -> Option<Declaration> {
        if *step != step_map::open() {
            return None;
        }
        open::declaration(&out.value, out.made_with.unwrap_or(Class::Other))
    }

    fn steps(out: &CellResult) -> impl Iterator<Item = Step> {
        open::opens(&out.value).then(step_map::open).into_iter()
    }

    fn size(out: &CellResult) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.diagnostics.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// Whether the unknown is present under the braces guard it is written
/// under as an argument, where it is; `Err` is what the body answers
/// instead.
///
/// # Panics
///
/// If that guard is bound as no braces guard step, which no declaration
/// binds; or as [`guards::reading`] says.
async fn written_under(cx: &Cx) -> Result<(), Produced<CellResult>> {
    let Some(steps) = core_seam::optional::<Vec<Step>, _>(cx, &Ref::binding(WRITTEN_UNDER)).await?
    else {
        return Ok(());
    };
    let k = steps
        .last()
        .and_then(step_map::braces_guard_index)
        .expect("an argument's guard is bound as the steps to a braces guard cell");
    let at = steps
        .iter()
        .fold(Ref::binding(DECLARER), |at, step| at.step(step.clone()));
    guards::hold_at(cx, UnknownKind::ID, at, k).await
}
