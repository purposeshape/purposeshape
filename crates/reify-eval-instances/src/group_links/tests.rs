//! The links among a group's unknowns (docs/prds/solve-on-the-core.md
//! section 5.5 step 2; specification 1, "Link" and "Part"), driven through
//! `group_links`' pure functions. `read`, which needs a core context, is
//! covered end to end by reify-eval-solve's solve tests.

use std::sync::Arc;

use reify_core::{PathName, PathStep};

use super::{Key, LevelKey, expansions, presence_of, tie, tie_each};
use crate::before_trial::LinkPresence;
use crate::cause::Class;
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::core_seam::Read;
use crate::problem::Problem;
use crate::step_map;
use crate::test_support::member_step;

fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

fn unknown(member: &str) -> UnknownName {
    UnknownName::below_owner(vec![step_map::member(&name(member))])
}

fn constraint(k: u64) -> ConstraintName {
    ConstraintName::below_owner(vec![step_map::constraint(k)])
}

fn member(text: &str) -> PathStep {
    PathStep::Member(name(text))
}

/// A link's presence is what was read for it before the first trial: an
/// owner's constraint as the constraints read, a term as its objective's,
/// the owner's or the expanded instance's at its steps. Every link nothing
/// was read for is present: an expanded instance's constraint, which is
/// never read for presence even where the owner's of the same name is read
/// absent, and an instance below, one link whole.
#[test]
fn a_link_s_presence_is_what_was_read_for_it_and_present_where_nothing_was() {
    let (c0, c1) = (constraint(0), constraint(1));
    let (p, q) = (member("p"), member("q"));
    let constraints = [(c0.clone(), LinkPresence::Absent)];
    let objectives = [
        ((Vec::new(), 0), LinkPresence::Absent),
        ((vec![p.clone()], 0), LinkPresence::Undetermined),
    ];
    let presence = |key: Key| presence_of(&key, &constraints, &objectives);
    let term = |objective, term| LevelKey::Term { objective, term };
    assert_eq!(
        presence(Key::Owner(LevelKey::Constraint(c0.clone()))),
        LinkPresence::Absent
    );
    assert_eq!(
        presence(Key::Owner(LevelKey::Constraint(c1))),
        LinkPresence::Present
    );
    assert_eq!(presence(Key::Owner(term(0, 1))), LinkPresence::Absent);
    assert_eq!(presence(Key::Owner(term(1, 0))), LinkPresence::Present);
    assert_eq!(
        presence(Key::Inside(vec![p.clone()], term(0, 0))),
        LinkPresence::Undetermined
    );
    assert_eq!(
        presence(Key::Inside(vec![q.clone()], term(0, 0))),
        LinkPresence::Present
    );
    assert_eq!(
        presence(Key::Inside(vec![p.clone()], LevelKey::Constraint(c0))),
        LinkPresence::Present
    );
    assert_eq!(
        presence(Key::Owner(LevelKey::Below(vec![p.clone()]))),
        LinkPresence::Present
    );
    assert_eq!(
        presence(Key::Inside(vec![p], LevelKey::Below(vec![q]))),
        LinkPresence::Present
    );
}

/// A link is found once, and ties each unknown of the group once, in the
/// order they are tied; a link of another key is a new one.
#[test]
fn a_link_is_found_once_and_ties_each_unknown_once() {
    let [a, b, c] = ["a", "b", "c"].map(unknown);
    let c0 = Key::Owner(LevelKey::Constraint(constraint(0)));
    let inside = Key::Inside(vec![member("p")], LevelKey::Constraint(constraint(0)));
    let mut links: Vec<(Key, Vec<UnknownName>)> = Vec::new();
    tie(&mut links, c0.clone(), &a);
    tie(&mut links, c0.clone(), &a);
    assert_eq!(links, [(c0.clone(), vec![a.clone()])]);
    tie(&mut links, c0.clone(), &b);
    assert_eq!(links, [(c0.clone(), vec![a.clone(), b.clone()])]);
    tie(&mut links, inside.clone(), &b);
    assert_eq!(
        links,
        [
            (c0.clone(), vec![a.clone(), b.clone()]),
            (inside.clone(), vec![b.clone()]),
        ]
    );
    tie_each(&mut links, &inside, [&a, &b, &c]);
    assert_eq!(
        links,
        [(c0, vec![a.clone(), b.clone()]), (inside, vec![b, a, c])]
    );
}

/// An instance is expanded only where its problem reads a value before the
/// first trial; one whose read gives none (failed, absent, or of
/// undetermined presence) is left to one coarse tie. A step that cannot be
/// expanded wants no read and consumes none, so the reads stay aligned
/// with the steps that wanted one.
#[test]
fn an_instance_whose_problem_read_gives_no_value_is_not_expanded() {
    let [s1, s2, s3, s4] = ["p", "q", "r", "s"].map(member_step);
    let problem = Arc::new(Problem::default());
    let steps = vec![None, Some(s1), Some(s2), Some(s3), Some(s4.clone())];
    let read = vec![
        Read::Failed,
        Read::Absent,
        Read::PresenceUndetermined(Class::Other),
        Read::Value(problem.clone()),
    ];
    assert_eq!(
        expansions(steps, read),
        [None, None, None, None, Some((s4, problem))]
    );
}
