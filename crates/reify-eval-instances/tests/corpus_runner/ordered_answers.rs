//! What a member-form scenario asks a fresh host: the answers at a list of
//! paths of one source loaded at one root, asked in order and in reverse,
//! with the test solver over candidates where the scenario gives them, or
//! on a host the scenario builds, with the candidates of the solver it
//! evaluates, the test solver's or the reference's ([`Candidates`])
//! (docs/prds/instances-on-the-core.md section 10, the both-orders rule).

use reify_core::DimensionVector;
use reify_eval_instances::{
    Host, HostAnswer, MemberKinds, Settings, TestCandidates, Totals, VerdictAnswer,
};
use reify_ir::Value;

use crate::debug_mode::assert_quiet;
use crate::scenario_builders::{compiled, in_entry, path};
use crate::solving::{Candidates, load_given};

/// What a fresh host, loaded with `source` and `member_kinds` at `root`,
/// answers at each of `paths`, asked in that order: with no solve, or,
/// where `solving` gives candidates, with the test solver over them.
pub fn answers(
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    solving: Option<&TestCandidates>,
    paths: &[&str],
) -> Vec<HostAnswer> {
    let given = solving.cloned().map(Candidates::Test);
    answers_on(
        host_for(solving),
        source,
        root,
        member_kinds,
        given.as_ref(),
        paths,
    )
}

/// The host a scenario builds where it names none: with no solve, or,
/// where `solving` gives candidates, with the test solver.
fn host_for(solving: Option<&TestCandidates>) -> Host {
    match solving {
        None => Host::debugging(),
        Some(_) => Host::debugging_with_test_solver(),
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
    solving: Option<&Candidates>,
    paths: &[&str],
) -> Vec<HostAnswer> {
    let definitions = compiled(source);
    let loaded = load_given(
        &mut host,
        &definitions,
        member_kinds,
        &[in_entry(root)],
        &Settings::default(),
        solving,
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
    solving: Option<&TestCandidates>,
    expected: &[(&str, HostAnswer)],
) {
    let given = solving.cloned().map(Candidates::Test);
    assert_in_both_orders_on(
        || host_for(solving),
        source,
        root,
        member_kinds,
        given.as_ref(),
        expected,
    );
}

/// As [`assert_in_both_orders`], each fresh host built by `host`, loaded
/// with the candidates `solving` gives its solver.
pub fn assert_in_both_orders_on(
    host: impl Fn() -> Host,
    source: &str,
    root: &str,
    member_kinds: &MemberKinds,
    solving: Option<&Candidates>,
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

/// The test solver's candidates: each path's list, in order.
pub fn candidates(lists: &[(&str, &[Value])]) -> TestCandidates {
    TestCandidates::new(
        lists
            .iter()
            .map(|(at, values)| (path(at), values.to_vec()))
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|refusal| panic!("the candidates {lists:?} are taken: {refusal:?}"))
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
