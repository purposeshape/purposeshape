//! The failure follower ([`FailureFollowing`]) driven by hand: where a
//! node that read an unknown whose solve is blocked starts (esc-11843-1).
//! A reader the solve names among the constraints that blocked it starts
//! where the solve's failure starts; every other reader starts at the
//! unknown.

use reify_core::{PathName, PathStep};
use reify_eval_core::{Description, Failure, KindId, Ref, Step};

use super::{FailureFollowing, FailureGot, FailureNext, FailureWanted, Placed};
use crate::constraint_name::{Located, PlaceName};
use crate::solve_failure::{BlockedAt, SolveFailure, UnbuiltSolve};
use crate::step_map;
use crate::test_support::member_step;

fn typed_member(name: &str) -> PathStep {
    PathStep::Member(PathName::new(name).expect("an identifier"))
}

/// `failure` as the core gives a solve's own: described by the solve.
fn described(failure: SolveFailure) -> Failure {
    Failure::Described {
        kind: KindId("test.solve"),
        code: failure.code(),
        description: Description::of(failure.clone(), failure.content()),
    }
}

/// A solve blocked at `blank`, naming `constraints`, by typed steps below
/// its instance.
fn blocked(constraints: Vec<Vec<PathStep>>) -> Failure {
    described(SolveFailure::Blocked {
        by: BlockedAt::Below(vec![typed_member("blank")]),
        constraints,
    })
}

/// How the follower ends for the node at `node`, blocked by the node at
/// `read` (its first hop, already placed), which fails with `found`: the
/// start, and the node whose failure was followed to it.
fn ended(node: Vec<Step>, read: Vec<Step>, found: Failure) -> (PlaceName, Vec<Step>, Failure) {
    let hop = Ref::binding("instance").step(member_step("x"));
    let mut following = FailureFollowing::new(
        node,
        Failure::BlockedBy { at: hop.clone() },
        Some((Placed::Below(read.clone()), hop)),
    );
    match following.next() {
        FailureNext::Read(FailureWanted::Failure(at)) => assert_eq!(at, read),
        FailureNext::Read(other) => panic!("the first hop is read, not {other:?}"),
        FailureNext::End { start, .. } => panic!("the first hop is read, not ended at {start:?}"),
    }
    following.answer(FailureGot::Failure(Some(found)));
    match following.next() {
        FailureNext::End { start, at, failure } => (start, at, failure),
        FailureNext::Read(wanted) => panic!("it ends after the unknown, not reading {wanted:?}"),
    }
}

fn below(steps: Vec<Step>) -> PlaceName {
    PlaceName::new(steps, Located::Below)
}

/// The constraint the solve names as blocking it starts where the solve's
/// failure starts, at `blank`; the node followed to it is still the
/// unknown, whose failure it is.
#[test]
fn a_constraint_the_blocked_solve_names_starts_where_the_solve_s_failure_starts() {
    let found = blocked(vec![vec![PathStep::Constraint(2)]]);
    let (start, at, failure) = ended(
        vec![step_map::constraint(2)],
        vec![member_step("x")],
        found.clone(),
    );
    assert_eq!(start, below(vec![member_step("blank")]));
    assert_eq!(at, vec![member_step("x")]);
    assert_eq!(failure, found);
}

/// A constraint the solve does not name, or a solve that names none,
/// starts at the unknown, as every reader of a failed unknown does.
#[test]
fn a_reader_the_blocked_solve_does_not_name_starts_at_the_unknown() {
    for constraints in [vec![vec![PathStep::Constraint(2)]], Vec::new()] {
        let (start, _, _) = ended(
            vec![step_map::constraint(0)],
            vec![member_step("x")],
            blocked(constraints.clone()),
        );
        assert_eq!(start, below(vec![member_step("x")]), "{constraints:?}");
    }
}

/// An inner solve names its constraints below its own instance: the
/// constraint `a/constraint[0]` it names starts at `a.blank`, below the
/// owner; the owner's own `constraint[0]`, which it does not name though
/// the index is the same, starts at the unknown `a.k`.
#[test]
fn an_inner_solve_s_named_constraint_is_matched_below_its_instance() {
    let read = vec![member_step("a"), member_step("k")];
    let found = || blocked(vec![vec![PathStep::Constraint(0)]]);
    let (inner, _, _) = ended(
        vec![member_step("a"), step_map::constraint(0)],
        read.clone(),
        found(),
    );
    assert_eq!(inner, below(vec![member_step("a"), member_step("blank")]));
    let (outer, _, _) = ended(vec![step_map::constraint(0)], read.clone(), found());
    assert_eq!(outer, below(read));
}

/// A solve blocked at what its braces read of their writer names that place
/// below the writer: the constraint it names starts there, below the owner
/// for an inner solve, whose writer is below it, and outside the owner for
/// the owner's own.
#[test]
fn a_constraint_a_solve_blocked_at_its_writer_names_starts_below_the_writer() {
    let bad = || vec![member_step("bad"), member_step("w")];
    let found = || {
        described(SolveFailure::Blocked {
            by: BlockedAt::AtWriter(vec![typed_member("bad"), typed_member("w")]),
            constraints: vec![vec![PathStep::Braces, PathStep::Constraint(0)]],
        })
    };
    let constraint = step_map::braces_constraint(0);
    let (inner, _, _) = ended(
        vec![member_step("m"), member_step("other"), constraint.clone()],
        vec![member_step("m"), member_step("other"), member_step("w")],
        found(),
    );
    assert_eq!(inner, below([vec![member_step("m")], bad()].concat()));
    let (own, _, _) = ended(vec![constraint], vec![member_step("w")], found());
    assert_eq!(own, PlaceName::new(bad(), Located::Outside));
}

/// A solve's own failure that is not "blocked" names no constraint: its
/// reader starts at the unknown.
#[test]
fn a_reader_of_an_unknown_whose_solve_is_not_built_starts_at_the_unknown() {
    let (start, _, _) = ended(
        vec![step_map::constraint(2)],
        vec![member_step("x")],
        described(SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::RealSearch,
        }),
    );
    assert_eq!(start, below(vec![member_step("x")]));
}
