//! The values the reference tries (docs/prds/solve-on-the-core.md section
//! 5.5 step 3; decision D8): an entry's candidate lists, one per unknown.
//!
//! A list is given at an unknown's path and kept at the step of the path's
//! last step below its owner, the path without that step: a member for a
//! named unknown, `/auto[site]` for one with no name of its own, as the
//! instance crate's `planning_layout::unknown_step` maps it (this crate
//! never builds a step itself). A solve cannot learn its own path, and the
//! core shares a node between places whose reads give equal contents, so a
//! solve asks by step: it is given the values every owner lists at that
//! step, first-listed first, a value listed again dropped. The reference
//! tries every combination of its part's lists, so one owner's lists need
//! not be of one length, as the test solver's tuples must.
//!
//! The candidates are a snapshot input, under [`ReferenceCandidates::input`]'s
//! key, so a solve that reads them is stored under them.

use std::hash::{Hash, Hasher};

use reify_core::InstancePath;
use reify_eval_core::{Hash128, Input, InputKey, Step};
use reify_eval_instances::planning_layout::unknown_step;
use reify_ir::Value;

/// An entry's candidate lists, in the order given.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceCandidates {
    lists: Vec<Listed>,
}

/// One list: its unknown's owner, the unknown's step below it, and the
/// values in order.
#[derive(Debug, Clone, PartialEq)]
struct Listed {
    owner: InstancePath,
    step: Step,
    values: Vec<Value>,
}

/// Why candidate lists are refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The path's last step is no member and no `/auto[...]`, so it names
    /// no unknown.
    NotAnUnknown(InstancePath),
    ListedTwice(InstancePath),
}

impl ReferenceCandidates {
    /// The candidates `lists` give, each a path and its values in order.
    pub fn new(
        lists: impl IntoIterator<Item = (InstancePath, Vec<Value>)>,
    ) -> Result<Self, Refused> {
        let mut taken: Vec<Listed> = Vec::new();
        for (path, values) in lists {
            let Some((owner, step)) = owner_and_step(&path) else {
                return Err(Refused::NotAnUnknown(path));
            };
            if taken
                .iter()
                .any(|listed| listed.owner == owner && listed.step == step)
            {
                return Err(Refused::ListedTwice(path));
            }
            taken.push(Listed {
                owner,
                step,
                values,
            });
        }
        Ok(Self { lists: taken })
    }

    /// The values listed at `step` below any owner, merged in first-listed
    /// order, a value equal by content to one before it dropped; none where
    /// no owner lists `step`.
    pub(crate) fn values_at(&self, step: &Step) -> Option<Vec<Value>> {
        let mut found = false;
        let mut values: Vec<Value> = Vec::new();
        let mut seen = Vec::new();
        for listed in self.lists.iter().filter(|listed| listed.step == *step) {
            found = true;
            for value in &listed.values {
                let content = value.content_hash();
                if !seen.contains(&content) {
                    seen.push(content);
                    values.push(value.clone());
                }
            }
        }
        found.then_some(values)
    }

    /// The snapshot input the candidates are loaded as.
    pub fn input(&self) -> (InputKey, Input) {
        (input_key(), Input::of(self.clone(), self.content()))
    }

    fn content(&self) -> Hash128 {
        let mut bytes = Bytes::default();
        bytes.write_usize(self.lists.len());
        for listed in &self.lists {
            listed.owner.hash(&mut bytes);
            listed.step.hash(&mut bytes);
            bytes.write_usize(listed.values.len());
            for value in &listed.values {
                value.content_hash().hash(&mut bytes);
            }
        }
        Hash128::of_bytes(&bytes.0)
    }
}

/// The key the candidates are a snapshot input under.
pub(crate) fn input_key() -> InputKey {
    InputKey::named("solve.reference.candidates")
}

/// The owner of the unknown `path` names, and the unknown's step below it;
/// none where its last step names no unknown.
fn owner_and_step(path: &InstancePath) -> Option<(InstancePath, Step)> {
    let (last, owner) = path.steps().split_last()?;
    let step = unknown_step(last)?;
    let owner = InstancePath::from_steps(path.root().clone(), owner.to_vec())
        .expect("the steps before a path's last are a path");
    Some((owner, step))
}

/// The bytes std `Hash` writes, hashed whole by the core's hash.
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Hasher for Bytes {
    fn write(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    fn finish(&self) -> u64 {
        let bits = Hash128::of_bytes(&self.0).as_u128();
        u64::try_from(bits & u128::from(u64::MAX)).expect("masked to 64 bits")
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{InstancePath, PathName, PathStep};
    use reify_eval_core::Step;
    use reify_eval_instances::planning_layout::unknown_step;
    use reify_ir::Value;

    use super::{ReferenceCandidates, Refused};

    fn path(text: &str) -> InstancePath {
        text.parse()
            .unwrap_or_else(|error| panic!("`{text}` is a path: {error}"))
    }

    fn ints(values: &[i64]) -> Vec<Value> {
        values.iter().copied().map(Value::Int).collect()
    }

    fn member(name: &str) -> Step {
        unknown_step(&PathStep::Member(
            PathName::new(name).expect("a test name is an identifier"),
        ))
        .expect("a member names an unknown")
    }

    fn taken(lists: &[(&str, &[i64])]) -> ReferenceCandidates {
        ReferenceCandidates::new(lists.iter().map(|(at, values)| (path(at), ints(values))))
            .unwrap_or_else(|refused| panic!("{lists:?} are taken: {refused:?}"))
    }

    #[test]
    fn a_step_s_values_are_those_listed_at_it_below_its_owner() {
        let candidates = taken(&[("A.s.p", &[1, 2]), ("A.s.q", &[10])]);
        assert_eq!(candidates.values_at(&member("p")), Some(ints(&[1, 2])));
        assert_eq!(candidates.values_at(&member("q")), Some(ints(&[10])));
        assert_eq!(candidates.values_at(&member("r")), None);
    }

    /// A solve cannot learn its own path, so every owner listing a step
    /// gives it values: first-listed first, a value listed again dropped.
    #[test]
    fn every_owner_listing_a_step_is_merged_in_first_listed_order_without_repeats() {
        let candidates = taken(&[
            ("A.s.p", &[3, 1]),
            ("A.t.p", &[1, 5]),
            ("B.p", &[5, 7, 3]),
        ]);
        assert_eq!(candidates.values_at(&member("p")), Some(ints(&[3, 1, 5, 7])));
    }

    /// Lists of unequal lengths are taken: the reference tries every
    /// combination, not tuples by position.
    #[test]
    fn lists_of_one_owner_may_differ_in_length() {
        let candidates = taken(&[("A.p", &[1, 2, 3]), ("A.q", &[10])]);
        assert_eq!(candidates.values_at(&member("p")), Some(ints(&[1, 2, 3])));
        assert_eq!(candidates.values_at(&member("q")), Some(ints(&[10])));
    }

    #[test]
    fn an_unknown_with_no_name_of_its_own_is_listed_at_its_auto_step() {
        let at = path("A/auto[s.len]");
        let last = at.steps().last().cloned().expect("a path with steps");
        let candidates =
            ReferenceCandidates::new([(at, ints(&[7]))]).expect("an auto step is taken");
        let step = unknown_step(&last).expect("an auto step names an unknown");
        assert_eq!(candidates.values_at(&step), Some(ints(&[7])));
    }

    #[test]
    fn a_path_whose_last_step_names_no_unknown_is_refused_naming_it() {
        for text in ["A/summary", "A.s/constraint[0]", "A"] {
            let refused = ReferenceCandidates::new([(path(text), ints(&[1]))]);
            assert_eq!(
                refused.err(),
                Some(Refused::NotAnUnknown(path(text))),
                "`{text}`"
            );
        }
    }

    #[test]
    fn a_path_listed_twice_is_refused_naming_it() {
        let refused = ReferenceCandidates::new([
            (path("A.s.p"), ints(&[1])),
            (path("A.t.p"), ints(&[1])),
            (path("A.s.p"), ints(&[2])),
        ]);
        assert_eq!(refused.err(), Some(Refused::ListedTwice(path("A.s.p"))));
    }

    #[test]
    fn the_input_s_content_changes_with_any_list() {
        let (key, one) = taken(&[("A.s.p", &[1, 2])]).input();
        let (same_key, same) = taken(&[("A.s.p", &[1, 2])]).input();
        assert_eq!(key, same_key);
        assert_eq!(one, same);
        for other in [
            taken(&[("A.s.p", &[2, 1])]),
            taken(&[("A.s.p", &[1, 2, 3])]),
            taken(&[("A.t.p", &[1, 2])]),
            taken(&[("A.s.q", &[1, 2])]),
            taken(&[("A.s.p", &[1, 2]), ("A.s.q", &[1])]),
        ] {
            assert_ne!(one, other.input().1, "{other:?}");
        }
    }
}
