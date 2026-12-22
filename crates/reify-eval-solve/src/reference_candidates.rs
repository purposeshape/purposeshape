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
//! not be of one length.
//!
//! A path does not say its owner's definition, so lists at one step below
//! owners of different definitions are merged too. Where they hold values
//! of different kinds, a length and a count say, the merge would suppose a
//! value of the wrong type, so the lists are refused, naming both paths
//! ([`Refused::KindsDiffer`]), rather than quietly widened.
//!
//! The candidates are a snapshot input, under [`ReferenceCandidates::input`]'s
//! key, so a solve that reads them is stored under them.

use std::hash::{Hash, Hasher};

use reify_core::{DimensionVector, InstancePath};
use reify_eval_core::{Hash128, Input, InputKey, Step};
use reify_eval_instances::SnapshotInputs;
use reify_eval_instances::planning_layout::unknown_step;
use reify_ir::Value;

/// An entry's candidate lists, in the order given.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceCandidates {
    lists: Vec<Listed>,
}

/// One list: the path it was given at, its unknown's owner, the
/// unknown's step below it, and the values in order.
#[derive(Debug, Clone, PartialEq)]
struct Listed {
    path: InstancePath,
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
    /// Two lists at one step hold values of different kinds: the path
    /// listed first, then the other. A solve is given every list at its
    /// step, so it would suppose a value of the wrong type.
    KindsDiffer(Box<[InstancePath; 2]>),
}

/// A value's kind, as far as a merge of lists must keep it: a number with
/// no unit (an integer or a real, which a list may mix), a scalar of one
/// dimension, or any other variant.
#[derive(Debug, Clone, PartialEq)]
enum ValueKind {
    Number,
    Scalar(DimensionVector),
    Other(std::mem::Discriminant<Value>),
}

impl ValueKind {
    fn of(value: &Value) -> Self {
        match value {
            Value::Int(_) | Value::Real(_) => ValueKind::Number,
            Value::Scalar { dimension, .. } => ValueKind::Scalar(*dimension),
            other => ValueKind::Other(std::mem::discriminant(other)),
        }
    }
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
            let differing = taken
                .iter()
                .find(|listed| listed.step == step && kinds_differ(&listed.values, &values));
            if let Some(listed) = differing {
                return Err(Refused::KindsDiffer(Box::new([listed.path.clone(), path])));
            }
            taken.push(Listed {
                path,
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

    /// The snapshot inputs a host loads a program with so that the
    /// reference tries these candidates: [`Self::input`], and nothing else.
    // G-allow: the one recipe for loading candidates on a host; the corpus runner and the same-meaning check load through it
    pub fn snapshot_inputs(&self) -> SnapshotInputs {
        let (key, input) = self.input();
        SnapshotInputs::new().with(key, input)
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

/// Whether two lists hold values of different kinds: some value of one is
/// of a kind no value of the other is. An empty list holds none of a wrong
/// kind.
fn kinds_differ(one: &[Value], other: &[Value]) -> bool {
    if one.is_empty() || other.is_empty() {
        return false;
    }
    let kinds = |values: &[Value]| values.iter().map(ValueKind::of).collect::<Vec<_>>();
    let (one, other) = (kinds(one), kinds(other));
    one.iter().any(|kind| !other.contains(kind)) || other.iter().any(|kind| !one.contains(kind))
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
        let candidates = taken(&[("A.s.p", &[3, 1]), ("A.t.p", &[1, 5]), ("B.p", &[5, 7, 3])]);
        assert_eq!(
            candidates.values_at(&member("p")),
            Some(ints(&[3, 1, 5, 7]))
        );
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

    /// Lists at one step below owners of different definitions are merged,
    /// so lists whose values differ in kind are refused, naming the path
    /// listed first and then the other: a solve given both would suppose a
    /// value of the wrong type.
    #[test]
    fn lists_at_one_step_whose_values_differ_in_kind_are_refused_naming_both_paths() {
        let mm = |value: f64| Value::length(value / 1000.0);
        for (first, second) in [
            (vec![mm(4.0), mm(6.0)], ints(&[1, 2])),
            (ints(&[1, 2]), vec![Value::Bool(true)]),
            (vec![mm(4.0)], vec![Value::length(1.0), Value::Int(3)]),
            (vec![mm(4.0)], vec![Value::angle(1.0)]),
        ] {
            let refused = ReferenceCandidates::new([
                (path("A.x"), first.clone()),
                (path("A.y"), ints(&[1])),
                (path("B.s.x"), second.clone()),
            ]);
            assert_eq!(
                refused.err(),
                Some(Refused::KindsDiffer(Box::new([path("A.x"), path("B.s.x")]))),
                "{first:?} then {second:?}"
            );
        }
    }

    /// Integers and reals are one kind, numbers with no unit, which a list
    /// may mix; lengths are one kind whatever their values; an empty list
    /// holds none of a wrong kind.
    #[test]
    fn lists_at_one_step_whose_values_are_of_one_kind_are_merged() {
        let mm = |value: f64| Value::length(value / 1000.0);
        for (first, second) in [
            (ints(&[1, 2]), vec![Value::Real(1.5)]),
            (vec![mm(4.0)], vec![mm(5.0), mm(6.0)]),
            (ints(&[1]), Vec::new()),
        ] {
            let taken = ReferenceCandidates::new([
                (path("A.x"), first.clone()),
                (path("B.s.x"), second.clone()),
            ]);
            assert!(taken.is_ok(), "{first:?} then {second:?}: {taken:?}");
        }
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
