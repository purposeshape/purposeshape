//! Scenario S1 (PRD section 10), as a host sees it: an instance's `problem`
//! gives its unknowns with their guards, its constraints, its objectives,
//! what its constraints read from outside and its children as data, the
//! collection's count among them, and the core's counters show that no
//! cell, guard, count, collection or constraint was evaluated to give it.

use std::path::Path;

use reify_core::{
    AutoAnchor, AutoSite, AutoSiteSegment, DefinitionName, InstancePath, PathName, PathStep,
};
use reify_eval_instances::{
    ChildInstancesAnswer, Host, HostAnswer, MemberKinds, ProblemAnswer, Settings, UnknownAnswer,
};
use reify_eval_source::{Sense, compile_entry};

use crate::debug_mode::assert_quiet;

const SOURCE: &str = "structure def Vent { param w : Length   constraint w >= 2mm }\n\
     structure def Beam { param len : Length   param k : Length = auto   constraint len + k == \
     50mm }\n\
     structure def Asm {\n    param thick : Bool = true   param n : Int = 2   param span : Length \
     = 40mm\n    param note : Length = 1mm   param gap : Length = auto\n    let base : Length = \
     auto\n    sub b : Beam where thick { len = auto }\n    sub vents : List<Vent>\n    \
     constraint vents.count == n\n    constraint base >= span\n    constraint gap >= 1mm\n    \
     minimize base\n}\n\
     structure def Top {\n    param s : Length = 30mm\n    sub asm : Asm { span = self.s   note = \
     self.s   gap = 3mm where self.s > 10mm   constraint base <= self.s * 2 }\n}\n";

fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

fn path(text: &str) -> InstancePath {
    text.parse()
        .unwrap_or_else(|error| panic!("`{text}` is a path: {error}"))
}

fn unknown_at<'p>(problem: &'p ProblemAnswer, at: &[PathStep]) -> &'p UnknownAnswer {
    problem
        .unknowns
        .iter()
        .find(|unknown| unknown.at == at)
        .unwrap_or_else(|| panic!("an unknown at {at:?} is listed: {:?}", problem.unknowns))
}

#[test]
fn scenario_s1() {
    let definitions = compile_entry(Path::new("/nonexistent/scenario-s1.ri"), SOURCE)
        .unwrap_or_else(|refusal| panic!("the second output lowers S1: {refusal:?}"))
        .definitions;
    let top = DefinitionName::new(None, name("Top"));
    let mut host = Host::debugging();
    let loaded = host.load(
        &definitions,
        &MemberKinds::built(),
        &[top],
        &Settings::default(),
    );
    let before = host.body_runs();

    let Ok(HostAnswer::Problem(problem)) = host.answer(&loaded, &path("Top.asm/problem")) else {
        panic!("Top.asm's problem is answered");
    };

    let guard_of_thick = vec![PathStep::Guard(0)];
    let base = unknown_at(&problem, &[PathStep::Member(name("base"))]);
    assert!(base.guards.is_empty());
    assert_eq!(base.given_under, None);
    let gap = unknown_at(&problem, &[PathStep::Member(name("gap"))]);
    assert_eq!(
        gap.given_under,
        Some(vec![PathStep::Braces, PathStep::Guard(0)])
    );
    let len_site = AutoSite::new(
        AutoAnchor::Member {
            name: name("b"),
            key: None,
        },
        vec![AutoSiteSegment::Argument(name("len"))],
    )
    .expect("one segment");
    let len = unknown_at(&problem, &[PathStep::Auto(len_site)]);
    assert_eq!(len.guards, std::slice::from_ref(&guard_of_thick));
    assert_eq!(
        problem.unknowns.len(),
        3,
        "Beam's `k` is `b`'s own: {:?}",
        problem.unknowns
    );

    let constraints: Vec<&[PathStep]> = problem
        .constraints
        .iter()
        .map(|constraint| constraint.at.as_slice())
        .collect();
    assert_eq!(
        constraints,
        [
            &[PathStep::Constraint(0)][..],
            &[PathStep::Constraint(1)][..],
            &[PathStep::Braces, PathStep::Constraint(0)][..],
        ],
        "the count constraint takes no `k`, and `/arguments` is never listed"
    );

    assert_eq!(problem.objectives.len(), 1);
    assert_eq!(problem.objectives[0].sense, Sense::Minimize);

    assert_eq!(problem.outside.arguments, [name("span"), name("gap")]);
    assert_eq!(problem.outside.writer, [name("s")]);

    let children: Vec<&[PathStep]> = problem
        .children
        .iter()
        .map(|child| child.at.as_slice())
        .collect();
    assert_eq!(
        children,
        [
            &[PathStep::Member(name("b"))][..],
            &[PathStep::Member(name("vents"))][..],
        ]
    );
    let b = &problem.children[0];
    assert_eq!(b.definition, DefinitionName::new(None, name("Beam")));
    assert_eq!(b.guards, [guard_of_thick]);
    let ChildInstancesAnswer::One { arguments, .. } = &b.instances else {
        panic!("`b` is one instance: {:?}", b.instances);
    };
    assert!(
        arguments
            .iter()
            .any(|argument| argument.parameter == name("len") && argument.unknown)
    );
    let vents = &problem.children[1];
    assert_eq!(vents.definition, DefinitionName::new(None, name("Vent")));
    assert_eq!(
        vents.instances,
        ChildInstancesAnswer::Counted {
            count: vec![PathStep::Count(name("vents"))]
        }
    );

    let runs = host.body_runs().since(&before);
    assert_eq!(
        runs.of_kind("instances.problem"),
        1,
        "the problem's own body ran once"
    );
    for kind in [
        "instances.cell",
        "instances.collection",
        "instances.constraint",
    ] {
        assert_eq!(runs.of_kind(kind), 0, "no {kind} body ran for the problem");
    }
    assert_quiet(&mut host);
}
