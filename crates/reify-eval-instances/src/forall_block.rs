//! The forall-block kind (PRD 5.4): a forall block over a collection gives
//! one verdict per element, each its own constraint, about that element,
//! at the element's step below the block, and declares its `summary`,
//! which reads them as constraints. A guarded block reads its guards first
//! ([`declaration_choice::choose`]). It then reads its collection's elements: an absent
//! collection makes the block absent, one of undetermined presence leaves
//! the block's undetermined too, naming the collection, and a failed one
//! blocks it. In a purpose instance it is passed the subjects, and passes
//! them on to each constraint ([`crate::subject_bindings`]).

use reify_eval_core::{Cx, Declaration, Hash128, Kind, KindId, Produced, Ref, Step};

use crate::content::content_of;
use crate::core_seam::{self, Read};
use crate::declaration_choice;
use crate::declarations::{self, COLLECTION, SummaryReads};
use crate::elements::Elements;
use crate::kind_ids;
use crate::presence::PresenceUndetermined;
use crate::step_map;
use crate::subject_bindings::{SUBJECT_NAMES, SubjectNames};

pub(crate) struct ForallBlockKind;

/// The step of each element of the collection a forall block ranges over,
/// in order, at each of which it declares a constraint, and the subjects
/// it passes on to them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct BlockElements {
    steps: Vec<Step>,
    subjects: SubjectNames,
}

impl BlockElements {
    pub(crate) fn of(elements: &Elements, subjects: SubjectNames) -> Self {
        Self {
            steps: elements.steps().collect(),
            subjects,
        }
    }
}

impl Kind for ForallBlockKind {
    type Out = BlockElements;
    const ID: KindId = kind_ids::FORALL_BLOCK;
    const VERSION: u32 = 5;

    async fn run(cx: &Cx) -> Produced<BlockElements> {
        if let Err(answered) = declaration_choice::choose(cx, Self::ID).await {
            return answered;
        }
        let subjects =
            match core_seam::optional::<SubjectNames, _>(cx, &Ref::binding(SUBJECT_NAMES)).await {
                Ok(subjects) => subjects.as_deref().cloned().unwrap_or_default(),
                Err(answered) => return answered,
            };
        let at = Ref::binding(COLLECTION);
        let read = core_seam::read_each::<Elements>(cx, std::slice::from_ref(&at))
            .await
            .pop()
            .expect("one read gives one answer");
        match read {
            Read::Value(elements) => core_seam::value(BlockElements::of(&elements, subjects)),
            Read::Absent => core_seam::absent(),
            Read::PresenceUndetermined(class) => {
                let undetermined = PresenceUndetermined {
                    undefined_at: at,
                    class,
                };
                core_seam::presence_undetermined(Self::ID, &undetermined)
            }
            Read::Failed => core_seam::blocked_by(at),
        }
    }

    fn content(out: &BlockElements) -> Option<Hash128> {
        Some(content_of(out))
    }

    fn declares(out: &BlockElements, step: &Step) -> Option<Declaration> {
        if *step == step_map::summary() {
            return Some(declarations::summary(&SummaryReads {
                constraints: out.steps.clone(),
                ..SummaryReads::default()
            }));
        }
        out.steps
            .contains(step)
            .then(|| declarations::element_constraint(step, &out.subjects))
    }

    fn steps(out: &BlockElements) -> impl Iterator<Item = Step> {
        out.steps.iter().cloned().chain([step_map::summary()])
    }

    fn size(out: &BlockElements) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.steps.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{PathElement, PathKey};
    use reify_eval_core::{Kind, Step};

    use super::{BlockElements, ForallBlockKind};
    use crate::declarations::{self, SummaryReads, WrittenEntry};
    use crate::elements::{Elements, ElementsBy};
    use crate::kind_ids;
    use crate::step_map;
    use crate::subject_bindings::SubjectNames;
    use crate::test_support::{declared_steps, in_entry, written_for};
    use crate::written_arguments::WrittenArguments;

    fn at(position: u64) -> Step {
        step_map::element(&PathElement::Index(position))
    }

    fn keyed(key: &str) -> Step {
        step_map::element(&PathElement::Key(PathKey::new(key)))
    }

    fn over(by: ElementsBy) -> BlockElements {
        BlockElements::of(
            &Elements {
                definition: in_entry("Vent"),
                by,
            },
            SubjectNames::default(),
        )
    }

    #[test]
    fn a_block_over_a_list_declares_one_constraint_per_element_then_its_summary() {
        let block = over(ElementsBy::Positions(4));
        assert_eq!(
            declared_steps::<ForallBlockKind>(&block),
            [at(0), at(1), at(2), at(3), step_map::summary()]
        );
        let third = ForallBlockKind::declares(&block, &at(2)).expect("element 2 is declared");
        assert_eq!(third.kind(), kind_ids::CONSTRAINT);
        assert_eq!(
            third,
            declarations::element_constraint(&at(2), SubjectNames::NONE)
        );
        assert!(ForallBlockKind::declares(&block, &at(4)).is_none());
        assert_eq!(
            ForallBlockKind::declares(&block, &step_map::summary()),
            Some(declarations::summary(&SummaryReads {
                constraints: vec![at(0), at(1), at(2), at(3)],
                ..SummaryReads::default()
            }))
        );
    }

    #[test]
    fn a_block_over_keys_steps_by_key_in_order() {
        let entry = |key: &str| WrittenEntry {
            key: PathKey::new(key),
            arguments: WrittenArguments::new(
                in_entry("Manifold"),
                written_for("vents"),
                Vec::new(),
                Vec::new(),
            ),
            braces: None,
        };
        let block = over(ElementsBy::keys(vec![entry("intake"), entry("exhaust")]));
        assert_eq!(
            declared_steps::<ForallBlockKind>(&block),
            [keyed("intake"), keyed("exhaust"), step_map::summary()]
        );
        assert!(ForallBlockKind::declares(&block, &keyed("other")).is_none());
    }
}
