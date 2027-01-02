//! What a member-form scenario asks a fresh host: the answers at a list of
//! paths of one source loaded at one root, asked in order and in reverse,
//! with the reference over candidates where the scenario gives them, or on
//! a host the scenario builds, with the reference's candidates where it
//! gives them (docs/prds/instances-on-the-core.md section 10, the
//! both-orders rule).

use reify_core::DimensionVector;
use reify_eval_instances::{
    DecisionAnswer, Host, HostAnswer, MemberKinds, Settings, Totals, VerdictAnswer,
};
use reify_eval_solve::ReferenceCandidates;
use reify_ir::Value;

use crate::debug_mode::assert_quiet;
use crate::scenario_builders::{compiled, in_entry, path};
use crate::solving::{Solving, load, solve_host, solve_kinds};

/// What a fresh host, loaded with `source` and `member_kinds` at `root`,
/// answers at each of `paths`, asked in that order: with no solve, or,
/// where `solving` gives candidates, with the reference over them.
pub fn answers(
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    solving: Option<&ReferenceCandidates>,
    paths: &[&str],
) -> Vec<HostAnswer> {
    answers_on(
        host_for(solving),
        source,
        root,
        member_kinds,
        solving,
        paths,
    )
}

/// The host a scenario builds where it names none: with no solve, or,
/// where `solving` gives candidates, with the solve crate's kinds, whose
/// reference tries them.
fn host_for(solving: Option<&ReferenceCandidates>) -> Host {
    match solving {
        None => Host::debugging(),
        Some(_) => solve_host(),
    }
}

/// What `host`, fresh, loaded with `source` and `member_kinds` at `root`
/// and `solving`'s candidates where it gives them, answers at each of
/// `paths`, asked in that order; no fault of its core is reported.
pub fn answers_on(
    mut host: Host,
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    solving: Option<&ReferenceCandidates>,
    paths: &[&str],
) -> Vec<HostAnswer> {
    let definitions = compiled(source);
    let loaded = load(
        &mut host,
        &definitions,
        member_kinds,
        &[in_entry(root)],
        &Settings::default(),
        &Solving::listing_any(solving),
    );
    let answers = paths
        .iter()
        .map(|at| {
            host.answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        })
        .collect();
    assert_quiet(&mut host);
    answers
}

/// Asserts that `expected[i]` is what `paths[i]` answers, asked in order and
/// asked in reverse, each on a fresh host.
pub fn assert_in_both_orders(
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    solving: Option<&ReferenceCandidates>,
    expected: &[(&str, HostAnswer)],
) {
    assert_in_both_orders_on(
        || host_for(solving),
        source,
        root,
        member_kinds,
        solving,
        expected,
    );
}

/// As [`assert_in_both_orders`], each fresh host built by `host`, loaded
/// with the candidates `solving` gives the reference.
pub fn assert_in_both_orders_on(
    host: impl Fn() -> Host,
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    solving: Option<&ReferenceCandidates>,
    expected: &[(&str, HostAnswer)],
) {
    let in_order: Vec<&str> = expected.iter().map(|(at, _)| *at).collect();
    let reversed: Vec<&str> = in_order.iter().rev().copied().collect();
    let forward = answers_on(host(), source, root, member_kinds, solving, &in_order);
    let backward = answers_on(host(), source, root, member_kinds, solving, &reversed);
    for ((at, answer), (forward, backward)) in expected
        .iter()
        .zip(forward.iter().zip(backward.iter().rev()))
    {
        assert_eq!(forward, answer, "`{at}` asked in order");
        assert_eq!(backward, answer, "`{at}` asked in reverse");
    }
}

/// What the solve of the unknown at `unknown`, a member of the root, answers of
/// `source` with the reference trying `lists`; it is the same asked before the
/// unknown's cell and after it, each on a fresh host.
pub fn decision_in_either_order(
    source: &str,
    lists: &[(&str, &[Value])],
    unknown: &str,
) -> DecisionAnswer {
    let (root, name) = unknown
        .rsplit_once('.')
        .unwrap_or_else(|| panic!("`{unknown}` is a member of the root"));
    let solve = format!("{root}/solves.{name}");
    let listed = candidates(lists);
    let asked = |paths: &[&str]| answers(source, root, &solve_kinds(), Some(&listed), paths);
    let first = asked(&[&solve, unknown]).swap_remove(0);
    let last = asked(&[unknown, &solve]).swap_remove(1);
    assert_eq!(first, last, "`{solve}` asked in either order of\n{source}");
    match first {
        HostAnswer::Decision(decision) => decision,
        other => panic!("`{solve}` is a decision, not {other:?}, in\n{source}"),
    }
}

/// The reference's candidates: each path's list, in order.
pub fn candidates(lists: &[(&str, &[Value])]) -> ReferenceCandidates {
    ReferenceCandidates::new(
        lists
            .iter()
            .map(|(at, values)| (path(at), values.to_vec()))
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|refused| panic!("the reference takes the candidates {lists:?}: {refused:?}"))
}

pub fn mm(millimetres: f64) -> Value {
    Value::Scalar {
        si_value: millimetres / 1000.0,
        dimension: DimensionVector::LENGTH,
    }
}

pub fn satisfied() -> HostAnswer {
    HostAnswer::Verdict(VerdictAnswer::Satisfied)
}

pub fn violated() -> HostAnswer {
    HostAnswer::Verdict(VerdictAnswer::Violated)
}

pub fn summary_totals(answer: &HostAnswer) -> Totals {
    match answer {
        HostAnswer::Summary(summary) => summary.totals(),
        other => panic!("a summary is asked, not {other:?}"),
    }
}
