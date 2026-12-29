//! How many resolutions a correct core charges to a request's paths budget
//! (contract 7.6): a range, within which the order of the core's work
//! moves the charge.
//!
//! Nothing runs that nothing waits on: a body whose last waiter goes is
//! dropped then (contract 10; Leo's ruling of 2026-11-28, esc-10729-2). So
//! every resolution on the first request's snapshot is charged to it, and
//! it is charged at least every path a fresh reference resolves answering
//! the demand, its trials included.
//!
//! The order moves the charge through a call dropped and needed again in
//! the same request, and through a ring broken where it holds a lookup. A
//! call dropped and needed again is resolved again, and its body runs again
//! from its start. A call is dropped only as it takes over a path that waited on
//! it, by declaring the child at that path. It then holds nothing but that
//! child, since toy calls await one thing at a time, so a drop cascades
//! nowhere. Each later start of a call needs an arrival the earlier starts
//! did not serve, and each costs one resolution of the call. An arrival is
//! a needed place at or below the call: a demanded path, or a place some
//! read named. For a call its parent's run declared, it is also that run,
//! declaring the call again, unless the call is itself a needed place: a
//! demand or read of the call and its parent's run declaring it each start
//! a run that its starter awaits to its answer, so whichever comes first
//! answers the call and the other starts nothing. So the core charges at
//! most the least plus, over every call whose run declared a child, one
//! fewer than its distinct arrivals, whatever its order.
//!
//! A ring of waits that holds a lookup is broken by that lookup missing
//! (contract 7.7): it forgets what it waited on, so the nodes after it on
//! the ring, up to the next one a live request still wants, are dropped
//! (contract 10), and its body, reading them again, resolves each again.
//! Each then starts a lookup that may miss on the ring again, dropping
//! those after it once more, so a ring with k such nodes costs at most
//! k + (k - 1) + ... + 1 more resolutions. Whether a node on a ring is a
//! lookup turns on the records the store holds, which the reference does
//! not model, so k is bounded by the paths the reference answered "cycle"
//! on that ring. The rings of a reference share no path, and a node on one
//! waits on the next node of its own, so breaking one drops nothing on
//! another, and each ring is charged apart.
//!
//! All of that is of a request alone on its snapshot. Beside another live
//! one a request may be charged less, for what the other caused before it
//! waited; it is never charged more than the most above. A resolution is
//! charged to a request only where one of its own needs waits on the path
//! as the resolution starts. For a path but a dropped call or one on a
//! ring there is one resolution on the snapshot, whoever caused it. A
//! call: each start charged to the request serves an arrival of its own
//! that no earlier start served, for a start that serves one is not dropped
//! while that arrival waits for the call, and answers a need for the child
//! as it declares it. So the request is charged for a call no more often
//! than it has arrivals there, whatever arrivals the other request adds.
//! The other's end drops only what no need of this one waits on. A ring:
//! the bound counts every path on it, whoever wants them, and a path the
//! other request wants is one fewer dropped.
//!
//! A trial of a solve is charged to the request the solve's resolution is,
//! by the same rule, its demand being the places the solve read through
//! its view; so is a trial opened inside it, through its own reference. A
//! solve a trial deferred is resolved in the reference the trial's solve
//! runs in, as the core resolves it in the state the view was opened in,
//! and counted there.

use std::collections::BTreeSet;

use super::design::ModelPath;
use super::reference::Reference;

/// The least and the most resolutions a correct core charges a request
/// alone on its snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Charged {
    pub least: usize,
    pub most: usize,
}

impl Charged {
    /// Whether a correct core may have ended a request within `budget`,
    /// where `ended`, or answered it, where not. It ends none whose budget
    /// covers the most. Of a budget below the least it is sure to end only
    /// a request that shares nothing: the first on a snapshot that
    /// inherited nothing, with no other ever live beside it there (contract
    /// 7.6; Leo's ruling R1 of 2026-12-14).
    pub fn allows(self, budget: u64, ended: bool, shares_nothing: bool) -> bool {
        let count = |count: usize| u64::try_from(count).expect("a count fits u64");
        match ended {
            true => budget < count(self.most),
            false => !shares_nothing || budget >= count(self.least),
        }
    }
}

/// What a correct core charges the first request on a snapshot whose
/// demand is `demanded`, which `reference` answered; and the most it
/// charges any other.
pub fn charged(reference: &Reference, demanded: &[ModelPath]) -> Charged {
    let least = reference.paths_resolved();
    Charged {
        least,
        most: least + reruns(reference, demanded),
    }
}

/// How many more resolutions than one some order of a correct core's work
/// gives the calls `reference` and its trials ran answering `demanded`.
fn reruns(reference: &Reference, demanded: &[ModelPath]) -> usize {
    let needed: BTreeSet<&ModelPath> = demanded.iter().chain(reference.places_read()).collect();
    let here: usize = reference
        .calls_that_declared()
        .map(|call| arrivals(reference, &needed, call).saturating_sub(1))
        .sum();
    let in_trials: usize = reference
        .every_trial()
        .map(|trial| reruns(trial.reference(), trial.demand()))
        .sum();
    here + ring_reruns(reference) + in_trials
}

/// How many more resolutions than one breaking the rings `reference`
/// answered "cycle" on may give their paths, its trials' not counted: for
/// a ring of k paths, k + (k - 1) + ... + 1.
fn ring_reruns(reference: &Reference) -> usize {
    reference
        .paths_on_each_ring()
        .map(|on_ring| on_ring * (on_ring + 1) / 2)
        .sum()
}

/// How many distinct arrivals may start the call at `call`: each of the
/// `needed` places at or below it and, where its parent's run declared it,
/// that run, unless `call` is itself needed: a demand or read of it and
/// that run each start a run awaited to its answer, so they start the call
/// once.
fn arrivals(reference: &Reference, needed: &BTreeSet<&ModelPath>, call: &ModelPath) -> usize {
    let at_or_below = needed
        .iter()
        .filter(|path| **path == call || is_below(path, call))
        .count();
    let by_its_parent = reference.declared_by_run(call) && !needed.contains(call);
    at_or_below + usize::from(by_its_parent)
}

/// Whether `path` is strictly below `above`.
fn is_below(path: &ModelPath, above: &ModelPath) -> bool {
    path.root == above.root
        && path.steps.len() > above.steps.len()
        && path.steps.starts_with(&above.steps)
}

#[cfg(test)]
mod tests {
    use reify_eval_core::Step;

    use super::super::case::*;
    use super::super::design::*;
    use super::super::reference::Reference;
    use super::super::session::{check, toy_core};
    use super::{Charged, charged};

    /// Of a need of 3 to 4: a request alone is ended below 3, may be either
    /// at 3, and is answered from 4 on; one that shares may be answered
    /// within any budget, and is never ended within 4.
    #[test]
    fn a_request_that_shares_may_be_answered_below_the_least_and_none_is_ended_within_the_most() {
        let need = Charged { least: 3, most: 4 };
        let allowed = |ended, shares_nothing| -> Vec<u64> {
            let budgets = 1..=6;
            budgets
                .filter(|budget| need.allows(*budget, ended, shares_nothing))
                .collect()
        };
        assert_eq!(allowed(true, true), [1, 2, 3]);
        assert_eq!(allowed(false, true), [3, 4, 5, 6]);
        assert_eq!(allowed(true, false), [1, 2, 3]);
        assert_eq!(allowed(false, false), [1, 2, 3, 4, 5, 6]);
    }

    /// Root scope "r": a call "m0" whose term reads its sibling cell "m1",
    /// with two sites of one child each; a cell "m2" reading the call; a
    /// cell "m3" reading the call's first child.
    fn design() -> Inputs {
        let sites = calls_value([
            site(&[1], false, 0, cell([])),
            site(&[2], false, 0, cell([])),
        ]);
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("m0"), call([declarer([step("m1")])], input("k"))),
                    (step("m1"), cell([input("x")])),
                    (step("m2"), cell([declarer([step("m0")])])),
                    (
                        step("m3"),
                        cell([declarer([step("m0"), call_step(&[1], None)])]),
                    ),
                ]),
            ),
            (named("k"), sites),
            (named("x"), int(1)),
        ])
    }

    /// The least and the most resolutions a correct core charges answering
    /// `demanded` on `design`, from a fresh reference answering it in order.
    fn bounds_on(design: Inputs, demanded: &[ModelPath]) -> (usize, usize) {
        let mut reference = Reference::new(design);
        for path in demanded {
            reference.answer(path).expect("the design is valid");
        }
        let charged = charged(&reference, demanded);
        (charged.least, charged.most)
    }

    fn bounds(demanded: &[ModelPath]) -> (usize, usize) {
        bounds_on(design(), demanded)
    }

    fn at(steps: impl IntoIterator<Item = Step>) -> ModelPath {
        path("r", steps)
    }

    #[test]
    fn a_call_stops_at_its_demanded_child_and_what_it_read_before_is_charged() {
        let child = at([step("m0"), call_step(&[1], None)]);
        assert_eq!(
            bounds(&[child]),
            (4, 4),
            "r, m0, m1 and the child; the second child is never resolved"
        );
    }

    #[test]
    fn a_call_whose_value_is_read_is_charged_with_its_whole_run() {
        assert_eq!(bounds(&[at([step("m2")])]), (6, 6));
    }

    #[test]
    fn a_cell_reading_a_child_of_a_call_is_charged_with_the_call_up_to_that_child() {
        assert_eq!(bounds(&[at([step("m3")])]), (5, 5));
    }

    #[test]
    fn a_call_whose_demanded_child_is_declared_last_is_charged_with_every_child() {
        let second = at([step("m0"), call_step(&[2], None)]);
        assert_eq!(bounds(&[second]), (5, 5));
    }

    #[test]
    fn a_call_reached_through_its_child_and_through_its_value_may_be_resolved_twice() {
        let child = at([step("m0"), call_step(&[1], None)]);
        assert_eq!(
            bounds(&[child, at([step("m2")])]),
            (6, 7),
            "the call is dropped at its child if m2 reads it only after that"
        );
    }

    /// Root scope "r": a call "c" whose one site [1] declares a call, whose
    /// own one site [1] declares a plain cell; and a cell "m" reading the
    /// place `read`.
    fn a_call_declaring_a_call(read: Bind) -> Inputs {
        let inner = calls_value([site(&[1], false, 0, cell([]))]);
        let outer = calls_value([site(&[1], false, 0, call([], input("inner")))]);
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("c"), call([input("x")], input("outer"))),
                    (step("m"), cell([read])),
                ]),
            ),
            (named("inner"), inner),
            (named("outer"), outer),
            (named("x"), int(1)),
        ])
    }

    #[test]
    fn a_call_child_whose_child_is_demanded_and_whose_value_is_read_may_be_resolved_again() {
        let inner = call_step(&[1], None);
        let design = a_call_declaring_a_call(declarer([step("c"), inner.clone()]));
        let demanded = [at([step("c"), inner.clone(), inner]), at([step("m")])];
        assert_eq!(
            bounds_on(design, &demanded),
            (5, 7),
            "r, c, its child, that child's child and m; each call may be dropped and \
             resolved again for m"
        );
    }

    #[test]
    fn a_call_child_dropped_with_its_call_is_resolved_again_when_its_call_runs_again() {
        let inner = call_step(&[1], None);
        let design = a_call_declaring_a_call(declarer([step("c")]));
        let demanded = [at([step("c"), inner.clone(), inner]), at([step("m")])];
        assert_eq!(
            bounds_on(design, &demanded),
            (5, 7),
            "c's second run, for m, declares its child again, which was dropped with it"
        );
    }

    /// Root scope "r": the solve "s" of the int unknown "n", whose one
    /// constraint is the first child of the call "c" over n, which has two
    /// sites of one child each.
    fn solve_over_a_call_s_child() -> Inputs {
        let sites = calls_value([
            site(&[1], false, 0, cell([])),
            site(&[2], false, 0, cell([])),
        ]);
        let first_child = declarer([step("c"), call_step(&[1], None)]);
        let held = members([
            (
                step("s"),
                solve(input("problem"), [declarer([step("n")])], [first_child]),
            ),
            (step("n"), solved_int(declarer([step("s")]), 0)),
            (step("c"), call([declarer([step("n")])], input("k"))),
        ]);
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (named("r.m"), held),
            (named("k"), sites),
            (named("problem"), problem([vec![Part::Int(1)]], 1)),
        ])
    }

    #[test]
    fn a_call_in_a_trial_stops_at_the_child_read_and_is_charged_up_to_it() {
        assert_eq!(
            bounds_on(solve_over_a_call_s_child(), &[at([step("s")])]),
            (6, 6),
            "r and s; in the trial r, c, n and the child read; the second child is never resolved"
        );
    }

    /// Root scope "r": a call "m0" whose one term reads its sibling cell
    /// "m1", which reads the call: a ring.
    fn a_call_on_a_ring() -> Inputs {
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("m0"), call([declarer([step("m1")])], input("k"))),
                    (step("m1"), cell([declarer([step("m0")])])),
                ]),
            ),
            (named("k"), calls_value([])),
        ])
    }

    #[test]
    fn a_ring_s_paths_may_be_resolved_again_as_it_breaks() {
        assert_eq!(
            bounds_on(a_call_on_a_ring(), &[at([step("m0")])]),
            (3, 6),
            "r, m0 and m1; m0's lookup may miss on the ring, dropping m1, which \
             its body resolves again, and m1's lookup may then miss once more"
        );
    }

    /// Root scope "r": the cells "m0" and "m1", reading each other, and the
    /// cells "m2" and "m3", reading each other: two rings.
    fn two_rings() -> Inputs {
        inputs([
            (root("r"), declaration(scope("r.m"))),
            (
                named("r.m"),
                members([
                    (step("m0"), cell([declarer([step("m1")])])),
                    (step("m1"), cell([declarer([step("m0")])])),
                    (step("m2"), cell([declarer([step("m3")])])),
                    (step("m3"), cell([declarer([step("m2")])])),
                ]),
            ),
        ])
    }

    #[test]
    fn each_ring_s_paths_are_charged_their_own_re_resolutions() {
        assert_eq!(
            bounds_on(two_rings(), &[at([step("m0")]), at([step("m2")])]),
            (5, 11),
            "r and the four cells; each ring of two may resolve its paths 2 + 1 \
             more times, not the 4 + 3 + 2 + 1 of one ring of four"
        );
    }

    /// G0 at seed 949 of REIFY_EVAL_CORE_SEQUENCES=1000, shrunk. The first
    /// request runs the call at children/k, so the store holds a call's
    /// record. The second meets the ring r0/m0, r0/m1 through m0's lookup,
    /// which reads m1 on its way along that record's key. Breaking the ring
    /// misses the lookup, m1 is dropped, and m0's body resolves it again:
    /// one resolution past what the reference resolves, so a correct core
    /// ends the request at a budget of 9. The budget check must allow that.
    #[rustfmt::skip]
    #[test]
    fn g0_case_from_seed_949() {
        let case = Case {
            inputs: inputs([
                (root("children"), declaration(scope("children.members"))),
                (root("r0"), declaration(guard(input("f4"), "s6"))),
                (named("children.members"), members([(step("k"), decl(ToyKind::Call, [])), (step("reader"), cell([declarer([step("k")])]))])),
                (named("f4"), flag(true)),
                (named("s6"), members([(step("m0"), decl(ToyKind::Call, [("0", declarer([step("m1")]))])), (step("m1"), cell([declarer([step("m0")])]))])),
            ]),
            events: vec![
                HostEvent::Evaluate { on: 0, paths: vec![path("children", [step("reader")])], budget: None, then: Then::End },
                HostEvent::Evaluate { on: 0, paths: vec![path("r0", [step("m0"), call_step(&[1, 7], Some(2))]), path("r0", [reify_eval_core::Step::new(reify_eval_core::Space::Named("toy.solve"), reify_eval_core::StepKey::Name("group".into())), step("solve")]), path("r0", [reify_eval_core::Step::new(reify_eval_core::Space::Named("toy.solve"), reify_eval_core::StepKey::Name("nest".into())), step("pair"), step("a")])], budget: Some(9), then: Then::End },
            ],
        };
        if let Err(mismatch) = check(&case, &toy_core) { panic!("{mismatch}") }
    }
}
