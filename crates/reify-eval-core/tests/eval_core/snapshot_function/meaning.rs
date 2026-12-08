//! The reference meaning of the snapshots a walk reaches: `Ref(S, p)`,
//! what the reference interpreter of `sequences` answers at path p for the
//! inputs of snapshot S, with one reference kept for each distinct inputs;
//! and what a fresh reference resolves and answers for a demand. Each
//! purpose has references of its own, since asking a reference one thing
//! answers more paths in it.

use std::collections::{BTreeMap, BTreeSet};

use crate::sequences::design::{Inputs, ModelPath};
use crate::sequences::expected::Expected;
use crate::sequences::reference::Reference;
use crate::sequences::seen::Seen;

#[derive(Default)]
pub struct Meaning {
    answering: BTreeMap<Inputs, Reference>,
    resolved: BTreeMap<(Inputs, BTreeSet<ModelPath>), u64>,
    answered: BTreeMap<(Inputs, BTreeSet<ModelPath>), BTreeSet<ModelPath>>,
}

impl Meaning {
    /// `Ref(S, p)`: what the reference interpreter answers at `path` for
    /// `inputs`, as an answer is seen.
    pub fn answer(&mut self, inputs: &Inputs, path: &ModelPath) -> Seen {
        if !self.answering.contains_key(inputs) {
            let reference = Reference::new(inputs.clone());
            self.answering.insert(inputs.clone(), reference);
        }
        let reference = self.answering.get_mut(inputs).expect("kept above");
        Seen::of_expected(&answered(reference, path).outcome)
    }

    /// How many paths a fresh reference resolves answering `demand` for
    /// `inputs` (`Reference::paths_resolved`).
    pub fn resolved_answering(&mut self, inputs: &Inputs, demand: &[ModelPath]) -> u64 {
        let key = (inputs.clone(), demand.iter().cloned().collect());
        let resolved = self
            .resolved
            .entry(key)
            .or_insert_with_key(|(inputs, demand)| {
                let resolved = fresh(inputs, demand).paths_resolved();
                u64::try_from(resolved).expect("a count fits u64")
            });
        *resolved
    }

    /// The paths a fresh reference answers for `inputs` answering each of
    /// `demanded` (`Reference::paths_answered`).
    pub fn answered_for<'a>(
        &mut self,
        inputs: &Inputs,
        demanded: impl IntoIterator<Item = &'a ModelPath>,
    ) -> &BTreeSet<ModelPath> {
        let key = (inputs.clone(), demanded.into_iter().cloned().collect());
        self.answered
            .entry(key)
            .or_insert_with_key(|(inputs, demand)| {
                let reference = fresh(inputs, demand);
                reference.paths_answered().cloned().collect()
            })
    }
}

/// A reference for `inputs` that has answered each of `demand`.
fn fresh<'a>(inputs: &Inputs, demand: impl IntoIterator<Item = &'a ModelPath>) -> Reference {
    let mut reference = Reference::new(inputs.clone());
    for path in demand {
        answered(&mut reference, path);
    }
    reference
}

/// What `reference` answers at `path`.
///
/// # Panics
///
/// Where the answer is past i64: a family's design keeps every answer
/// within it.
fn answered(reference: &mut Reference, path: &ModelPath) -> Expected {
    reference
        .answer(path)
        .unwrap_or_else(|invalid| panic!("a family's design answers within i64, but {invalid:?}"))
}

mod tests {
    use super::Meaning;
    use crate::sequences::design::{int, named, path, step};
    use crate::sequences::seen::Seen;
    use crate::snapshot_function::families::two_cells_one_reading_the_other;

    #[test]
    fn the_meaning_of_a_path_is_the_reference_s_answer_for_the_snapshot_s_inputs() {
        let family = two_cells_one_reading_the_other();
        let mut meaning = Meaning::default();
        let y = path("top", [step("y")]);
        let a = int(1);
        assert_eq!(family.inputs.get(&named("a")), Some(&a));
        assert_eq!(meaning.answer(&family.inputs, &y), Seen::Int(11));
        let edited = family.edited(&family.inputs, family.edit_ids().next().expect("an edit"));
        assert_eq!(meaning.answer(&edited, &y), Seen::Int(12));
    }

    #[test]
    fn a_fresh_reference_resolves_the_root_and_each_path_a_demand_reads() {
        let family = two_cells_one_reading_the_other();
        let mut meaning = Meaning::default();
        let (x, y) = (path("top", [step("x")]), path("top", [step("y")]));
        assert_eq!(meaning.resolved_answering(&family.inputs, &[]), 0);
        assert_eq!(
            meaning.resolved_answering(&family.inputs, std::slice::from_ref(&x)),
            2
        );
        assert_eq!(
            meaning.resolved_answering(&family.inputs, std::slice::from_ref(&y)),
            3
        );
        let answered = meaning.answered_for(&family.inputs, [&y]);
        assert!(
            answered.contains(&x) && answered.contains(&y),
            "{answered:?}"
        );
    }
}
