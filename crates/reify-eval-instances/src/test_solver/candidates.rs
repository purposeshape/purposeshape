//! The values the test solver tries (decision D8): an entry's candidate
//! lists, one per unknown, grouped by the instance that owns the unknown.
//!
//! A list is given at an unknown's path, and kept at the core step of the
//! path's last step below its owner, the path without that step: a member
//! for a named unknown, `/auto[site]` for one with no name of its own. A
//! solve cannot learn its own path, and the core shares a node between
//! places whose reads give equal contents, so it asks by content: by the
//! set of its present unknowns' steps. It is given the tuples of every
//! owner whose steps are that set, in the order the lists were given, each
//! owner's lists taken together by position.
//!
//! The candidates are a snapshot input, under [`TestCandidates::input`]'s
//! key, so a solve that reads them is stored under them.

use std::hash::{Hash, Hasher};

use reify_core::{InstancePath, PathStep};
use reify_eval_core::{Hash128, Input, InputKey, Step};
use reify_ir::Value;

use crate::content::content_of;
use crate::step_map;

/// An entry's candidate lists, grouped by owner, in first-appearance order.
#[derive(Debug, Clone, PartialEq)]
pub struct TestCandidates {
    groups: Vec<Group>,
}

/// One owner's lists, each at its unknown's step, in the order given.
#[derive(Debug, Clone, PartialEq)]
struct Group {
    owner: InstancePath,
    lists: Vec<(Step, Vec<Value>)>,
}

/// Why candidate lists are refused.
// G-allow: what TestCandidates::new refuses; the corpus runner reports it
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidatesRefusal {
    /// The path's last step is no member and no `/auto[...]`, so it names
    /// no unknown.
    NotAnUnknown(InstancePath),
    ListedTwice(InstancePath),
    /// The owner's lists are not all of one length, so its tuples cannot
    /// be taken by position.
    UnequalLengths {
        owner: InstancePath,
    },
}

impl TestCandidates {
    /// The candidates `lists` give, each a path and its values in order.
    // G-allow: the test solver's candidates; the corpus runner builds them from an entry's `[candidates]`
    pub fn new(
        lists: impl IntoIterator<Item = (InstancePath, Vec<Value>)>,
    ) -> Result<Self, CandidatesRefusal> {
        let mut groups: Vec<Group> = Vec::new();
        for (path, values) in lists {
            let Some((owner, step)) = owner_and_step(&path) else {
                return Err(CandidatesRefusal::NotAnUnknown(path));
            };
            let at = match groups.iter().position(|group| group.owner == owner) {
                Some(at) => at,
                None => {
                    groups.push(Group {
                        owner,
                        lists: Vec::new(),
                    });
                    groups.len() - 1
                }
            };
            let group = &mut groups[at];
            if group.lists.iter().any(|(listed, _)| *listed == step) {
                return Err(CandidatesRefusal::ListedTwice(path));
            }
            group.lists.push((step, values));
        }
        if let Some(group) = groups.iter().find(|group| !group.of_one_length()) {
            return Err(CandidatesRefusal::UnequalLengths {
                owner: group.owner.clone(),
            });
        }
        Ok(Self { groups })
    }

    /// The tuples of every owner whose unknowns' steps are the set `asked`
    /// holds, in the order the owners were given, each tuple's values in
    /// `asked`'s order.
    pub(crate) fn matching(&self, asked: &[Step]) -> Vec<Vec<Value>> {
        self.groups
            .iter()
            .filter_map(|group| group.tuples(asked))
            .flatten()
            .collect()
    }

    /// The snapshot input the candidates are loaded as.
    pub(crate) fn input(&self) -> (InputKey, Input) {
        (input_key(), Input::of(self.clone(), self.content()))
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(&self.groups)
    }
}

/// The binding of the node that holds the candidates, to their input.
pub(super) const CANDIDATES: &str = "candidates";

/// The key the candidates are a snapshot input under.
pub(crate) fn input_key() -> InputKey {
    InputKey::named("instances.test.candidates")
}

/// The owner of the unknown `path` names, and the unknown's core step
/// below it; none where its last step names no unknown.
fn owner_and_step(path: &InstancePath) -> Option<(InstancePath, Step)> {
    let (last, owner) = path.steps().split_last()?;
    let step = match last {
        PathStep::Member(name) => step_map::member(name),
        PathStep::Auto(site) => step_map::auto(site),
        _ => return None,
    };
    let owner = InstancePath::from_steps(path.root().clone(), owner.to_vec())
        .expect("the steps before a path's last are a path");
    Some((owner, step))
}

impl Group {
    fn of_one_length(&self) -> bool {
        let mut lengths = self.lists.iter().map(|(_, values)| values.len());
        let first = lengths.next();
        lengths.all(|length| Some(length) == first)
    }

    /// Its tuples, each value in the place `asked` has its step; none
    /// where its steps are not the set `asked` holds.
    fn tuples(&self, asked: &[Step]) -> Option<Vec<Vec<Value>>> {
        if asked.len() != self.lists.len() {
            return None;
        }
        let lists = asked
            .iter()
            .map(|step| {
                self.lists
                    .iter()
                    .find(|(listed, _)| listed == step)
                    .map(|(_, values)| values)
            })
            .collect::<Option<Vec<_>>>()?;
        let count = lists.first().map_or(0, |values| values.len());
        Some(
            (0..count)
                .map(|position| {
                    lists
                        .iter()
                        .map(|values| values[position].clone())
                        .collect()
                })
                .collect(),
        )
    }
}

impl Hash for Group {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.owner.hash(state);
        state.write_usize(self.lists.len());
        for (step, values) in &self.lists {
            step.hash(state);
            state.write_usize(values.len());
            for value in values {
                value.content_hash().hash(state);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{InstancePath, PathName};
    use reify_ir::Value;

    use super::{CandidatesRefusal, TestCandidates};
    use crate::step_map;

    fn path(text: &str) -> InstancePath {
        text.parse()
            .unwrap_or_else(|error| panic!("`{text}` is a path: {error}"))
    }

    fn ints(values: &[i64]) -> Vec<Value> {
        values.iter().copied().map(Value::Int).collect()
    }

    fn member(name: &str) -> reify_eval_core::Step {
        step_map::member(&PathName::new(name).expect("an identifier"))
    }

    fn taken(lists: &[(&str, &[i64])]) -> TestCandidates {
        TestCandidates::new(lists.iter().map(|(at, values)| (path(at), ints(values))))
            .unwrap_or_else(|refusal| panic!("{lists:?} are taken: {refusal:?}"))
    }

    fn tuples(rows: &[&[i64]]) -> Vec<Vec<Value>> {
        rows.iter().map(|row| ints(row)).collect()
    }

    #[test]
    fn lists_are_grouped_by_owner_path() {
        let candidates = taken(&[("A.s.p", &[1, 2]), ("A.t.p", &[5]), ("A.s.q", &[10, 20])]);
        assert_eq!(
            candidates.matching(&[member("p"), member("q")]),
            tuples(&[&[1, 10], &[2, 20]])
        );
        assert_eq!(candidates.matching(&[member("p")]), tuples(&[&[5]]));
        assert_eq!(candidates.matching(&[member("q")]), tuples(&[]));
    }

    #[test]
    fn an_unknown_with_no_name_of_its_own_is_listed_at_its_auto_step() {
        let at = path("A/auto[s.len]");
        let Some(reify_core::PathStep::Auto(site)) = at.steps().last().cloned() else {
            panic!("`{at}` ends in an auto step");
        };
        let candidates = TestCandidates::new([(at, ints(&[7]))]).expect("an auto step is taken");
        assert_eq!(
            candidates.matching(&[step_map::auto(&site)]),
            tuples(&[&[7]])
        );
    }

    #[test]
    fn a_path_whose_last_step_is_no_member_or_auto_is_refused_naming_it() {
        for text in ["A/summary", "A.s/constraint[0]", "A"] {
            let refused = TestCandidates::new([(path(text), ints(&[1]))]);
            assert_eq!(
                refused.err(),
                Some(CandidatesRefusal::NotAnUnknown(path(text))),
                "`{text}`"
            );
        }
    }

    #[test]
    fn unequal_lengths_within_one_owner_are_refused() {
        let refused =
            TestCandidates::new([(path("A.s.p"), ints(&[1, 2])), (path("A.s.q"), ints(&[10]))]);
        assert_eq!(
            refused.err(),
            Some(CandidatesRefusal::UnequalLengths { owner: path("A.s") })
        );
    }

    #[test]
    fn a_path_listed_twice_is_refused_naming_it() {
        let refused =
            TestCandidates::new([(path("A.s.p"), ints(&[1])), (path("A.s.p"), ints(&[2]))]);
        assert_eq!(
            refused.err(),
            Some(CandidatesRefusal::ListedTwice(path("A.s.p")))
        );
    }

    #[test]
    fn matching_concatenates_every_group_of_the_asked_set_in_input_order_in_the_askers_order() {
        let candidates = taken(&[
            ("A.s.p", &[1, 2]),
            ("A.s.q", &[10, 20]),
            ("A.u.p", &[99]),
            ("A.t.q", &[30]),
            ("A.t.p", &[3]),
        ]);
        assert_eq!(
            candidates.matching(&[member("q"), member("p")]),
            tuples(&[&[10, 1], &[20, 2], &[30, 3]])
        );
        assert_eq!(
            candidates.matching(&[member("p"), member("q")]),
            tuples(&[&[1, 10], &[2, 20], &[3, 30]])
        );
    }

    #[test]
    fn candidates_content_covers_their_values() {
        let one = taken(&[("A.s.p", &[1, 2])]);
        assert_eq!(one.content(), taken(&[("A.s.p", &[1, 2])]).content());
        assert_ne!(one.content(), taken(&[("A.s.p", &[2, 1])]).content());
    }
}
