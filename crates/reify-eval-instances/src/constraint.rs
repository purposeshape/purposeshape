//! The constraint kind (PRD 5.4 and 5.5): a constraint's Bool unit,
//! evaluated in rounds as a cell's is, answers a verdict about what it
//! read; blocked by the first failed read, or this crate's failure naming
//! what the unit asks that no kind evaluates yet. A guarded constraint
//! chooses its declaration by its guards first ([`declaration_choice::choose`]).
//!
//! A constraint that gave a verdict declares its measure at the fixed word
//! `measure` (PRD solve-on-the-core 5.6, leaf ε₁ #11838;
//! [`crate::measure`]): a child it has because of its result, so its
//! verdict never waits on it. The measure is bound everything the
//! constraint reads through, its subjects too, which the verdict holds for
//! that alone.

use reify_eval_core::{Cx, Declaration, Hash128, Kind, KindId, Produced, Ref, Step};
use reify_eval_source::Unit;

use crate::adapter::drive::{self, Ended};
use crate::core_seam;
use crate::declaration_choice;
use crate::declarations::{self, UNIT};
use crate::failure::InstanceFailure;
use crate::kind_ids;
use crate::step_map;
use crate::subject_bindings::{SUBJECT_NAMES, SubjectNames};
use crate::verdict::Verdict;

pub(crate) struct ConstraintKind;

impl Kind for ConstraintKind {
    type Out = Verdict;
    const ID: KindId = kind_ids::CONSTRAINT;
    const VERSION: u32 = 6;

    async fn run(cx: &Cx) -> Produced<Verdict> {
        if let Err(answered) = declaration_choice::choose(cx, Self::ID).await {
            return answered;
        }
        let unit = match core_seam::need::<Unit, _>(cx, &Ref::binding(UNIT)).await {
            Ok(unit) => unit,
            Err(answered) => return answered,
        };
        let subjects =
            match core_seam::optional::<SubjectNames, _>(cx, &Ref::binding(SUBJECT_NAMES)).await {
                Ok(subjects) => subjects.as_deref().cloned().unwrap_or_default(),
                Err(answered) => return answered,
            };
        match drive::run(cx, &unit, None).await {
            Ended::Finished(end) => {
                core_seam::value(Verdict::of(&end.value, end.undefined, end.read, subjects))
            }
            Ended::Blocked(at) => core_seam::blocked_by(at),
            Ended::Unsupplied(unbuilt) => {
                core_seam::failed(kind_ids::CONSTRAINT, &InstanceFailure::NotBuilt(unbuilt))
            }
        }
    }

    fn content(out: &Verdict) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Verdict, step: &Step) -> Option<Declaration> {
        (*step == step_map::measure()).then(|| declarations::measure(&out.subjects))
    }

    fn steps(_out: &Verdict) -> impl Iterator<Item = Step> {
        [step_map::measure()].into_iter()
    }

    fn size(out: &Verdict) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.about.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}
