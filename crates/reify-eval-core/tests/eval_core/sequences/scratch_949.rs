//! A case shrunk from seed 949 of the random sequences and printed by
//! sequences::print. To regenerate it, run the test that printed it and paste
//! the text its failure message shows.

use super::case::*;
use super::design::*;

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
    if let Err(mismatch) = super::session::check(&case, &super::session::toy_core) { panic!("{mismatch}") }
}

fn variant(first: bool, budget: u64, paths: Vec<ModelPath>) -> String {
    let mut events = Vec::new();
    if first {
        events.push(HostEvent::Evaluate { on: 0, paths: vec![path("children", [step("reader")])], budget: None, then: Then::End });
    }
    events.push(HostEvent::Evaluate { on: 0, paths, budget: Some(budget), then: Then::End });
    let case = Case {
        inputs: inputs([
            (root("children"), declaration(scope("children.members"))),
            (root("r0"), declaration(guard(input("f4"), "s6"))),
            (named("children.members"), members([(step("k"), decl(ToyKind::Call, [])), (step("reader"), cell([declarer([step("k")])]))])),
            (named("f4"), flag(true)),
            (named("s6"), members([(step("m0"), decl(ToyKind::Call, [("0", declarer([step("m1")]))])), (step("m1"), cell([declarer([step("m0")])]))])),
        ]),
        events,
    };
    match super::session::check(&case, &super::session::toy_core) { Ok(_) => "ok".into(), Err(m) => format!("{m}") }
}

#[test]
fn scratch_variants() {
    let child = path("r0", [step("m0"), call_step(&[1, 7], Some(2))]);
    let group = path("r0", [reify_eval_core::Step::new(reify_eval_core::Space::Named("toy.solve"), reify_eval_core::StepKey::Name("group".into())), step("solve")]);
    let nest = path("r0", [reify_eval_core::Step::new(reify_eval_core::Space::Named("toy.solve"), reify_eval_core::StepKey::Name("nest".into())), step("pair"), step("a")]);
    let all = vec![child.clone(), group.clone(), nest.clone()];
    for first in [true, false] {
        for budget in 1..=12 {
            eprintln!("V first={first} budget={budget} all: {}", variant(first, budget, all.clone()));
        }
    }
    for budget in 1..=8 {
        eprintln!("V child only budget={budget}: {}", variant(true, budget, vec![child.clone()]));
        eprintln!("V child only nofirst budget={budget}: {}", variant(false, budget, vec![child.clone()]));
        eprintln!("V m0 only budget={budget}: {}", variant(true, budget, vec![path("r0", [step("m0")])]));
        eprintln!("V group+nest budget={budget}: {}", variant(true, budget, vec![group.clone(), nest.clone()]));
    }
}

fn variant2(k: Decl, first: Vec<ModelPath>, then: Then, r0: Decl, m0: Decl, m1: Decl, budget: u64, demand: Vec<ModelPath>) -> String {
    let case = Case {
        inputs: inputs([
            (root("children"), declaration(scope("children.members"))),
            (root("r0"), declaration(r0)),
            (named("children.members"), members([(step("k"), k), (step("reader"), cell([declarer([step("k")])]))])),
            (named("f4"), flag(true)),
            (named("s6"), members([(step("m0"), m0), (step("m1"), m1)])),
        ]),
        events: vec![
            HostEvent::Evaluate { on: 0, paths: first, budget: None, then },
            HostEvent::Evaluate { on: 0, paths: demand, budget: Some(budget), then: Then::End },
        ],
    };
    match super::session::check(&case, &super::session::toy_core) { Ok(_) => "ok".into(), Err(m) => format!("{m}") }
}

#[test]
fn scratch_variants2() {
    let call0 = || decl(ToyKind::Call, []);
    let ringm0 = || decl(ToyKind::Call, [("0", declarer([step("m1")]))]);
    let ringm1 = || cell([declarer([step("m0")])]);
    let reader = vec![path("children", [step("reader")])];
    let m0 = vec![path("r0", [step("m0")])];
    let g = || guard(input("f4"), "s6");
    for budget in 2..=4 {
        eprintln!("W base b={budget}: {}", variant2(call0(), reader.clone(), Then::End, g(), ringm0(), ringm1(), budget, m0.clone()));
        eprintln!("W first=k b={budget}: {}", variant2(call0(), vec![path("children", [step("k")])], Then::End, g(), ringm0(), ringm1(), budget, m0.clone()));
        eprintln!("W first=children b={budget}: {}", variant2(call0(), vec![path("children", [])], Then::End, g(), ringm0(), ringm1(), budget, m0.clone()));
        eprintln!("W leave b={budget}: {}", variant2(call0(), reader.clone(), Then::Leave, g(), ringm0(), ringm1(), budget, m0.clone()));
        eprintln!("W noring b={budget}: {}", variant2(call0(), reader.clone(), Then::End, g(), ringm0(), cell([]), budget, m0.clone()));
        eprintln!("W scope b={budget}: {}", variant2(call0(), reader.clone(), Then::End, scope("s6"), ringm0(), ringm1(), budget, m0.clone()));
        eprintln!("W kcell b={budget}: {}", variant2(cell([]), reader.clone(), Then::End, g(), ringm0(), ringm1(), budget, m0.clone()));
        eprintln!("W m0cell b={budget}: {}", variant2(call0(), reader.clone(), Then::End, g(), cell([declarer([step("m1")])]), ringm1(), budget, m0.clone()));
    }
}

#[test]
fn scratch_trace() {
    let call0 = || decl(ToyKind::Call, []);
    let ringm0 = || cell([declarer([step("m1")])]);
    let ringm1 = || cell([declarer([step("m0")])]);
    eprintln!("RESULT {}", variant2(call0(), vec![path("children", [step("k")])], Then::End, scope("s6"), ringm0(), ringm1(), 3, vec![path("r0", [step("m0")])]));
}
