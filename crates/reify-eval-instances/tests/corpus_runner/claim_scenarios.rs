//! A claim on the new engine (docs/prds/solve-on-the-core.md leaf ψ₄,
//! #12087): an `auto` a container writes by path (`sub m : Mid { leaf.t =
//! auto }`) is the container's unknown, so its writer's `problem` lists it
//! at its site and no problem below lists an unknown for the parameter it
//! claims (scenario P2). A claim written on a sub that is declared several
//! times is not built, as a one-name `auto` there is not. A claim whose own
//! guard its group can affect is not built yet, as that `auto` is not.

use reify_core::InstancePath;
use reify_eval_instances::{AnswerFailure, HostAnswer, InstanceFailure, Unbuilt, UnbuiltSolve};

use crate::answer_check::listed_unknowns;
use crate::ordered_answers::{answers_on, assert_in_both_orders, candidates, mm};
use crate::planning_scenarios::not_built_yet;
use crate::scenario_builders::path;
use crate::solving::{solve_host, solve_kinds};

/// solve-claims/claim-by-path-lets-a-container-decide-at-any-depth: `Top`
/// claims `Leaf`'s `t` through `Mid`.
const CLAIM_BY_PATH: &str =
    include_str!("../corpus/solve-claims/claim-by-path-lets-a-container-decide-at-any-depth.ri");

/// solve-claims/two-definitions-write-one-parameter-the-outermost-holds-root:
/// `TopD` claims `m.leaf.t`, and `Root` claims it again from further out.
const OUTERMOST: &str = include_str!(
    "../corpus/solve-claims/two-definitions-write-one-parameter-the-outermost-holds-root.ri"
);

/// The unknowns the problem of each instance `instances` names lists, on a
/// host with the solve crate's kinds loaded with `source` and the root
/// `root`, each by its path, as the runner compares a `problem` row.
fn listings(source: &str, root: &str, instances: &[&str]) -> Vec<Vec<InstancePath>> {
    let asked: Vec<String> = instances
        .iter()
        .map(|instance| format!("{instance}/problem"))
        .collect();
    let asked: Vec<&str> = asked.iter().map(String::as_str).collect();
    let answers = answers_on(solve_host(), source, root, &solve_kinds(), None, &asked);
    instances
        .iter()
        .zip(answers)
        .map(|(instance, answer)| match answer {
            HostAnswer::Problem(problem) => listed_unknowns(&path(instance), &problem),
            other => panic!("`{instance}/problem` answers a problem, not {other:?}"),
        })
        .collect()
}

/// Scenario P2: the problem of the instance that writes a claim lists it,
/// and no problem on the path below lists an unknown for the parameter it
/// claims: neither the instance the path passes through nor the leaf, and,
/// where a claim from further out holds, not the inner writer whose own
/// claim it replaces.
#[test]
fn scenario_p2_claimed_leaf_problem() {
    let claimed = listings(CLAIM_BY_PATH, "Top", &["Top", "Top.m", "Top.m.leaf"]);
    assert_eq!(
        claimed,
        [vec![path("Top/auto[m.leaf.t]")], vec![], vec![]],
        "`Top`, `Top.m`, `Top.m.leaf`"
    );
    let outermost = listings(
        OUTERMOST,
        "Root",
        &["Root", "Root.top", "Root.top.m", "Root.top.m.leaf"],
    );
    assert_eq!(
        outermost,
        [
            vec![path("Root/auto[top.m.leaf.t]")],
            vec![],
            vec![],
            vec![]
        ],
        "`Root`, `Root.top`, `Root.top.m`, `Root.top.m.leaf`: no problem lists an unknown an \
         outer claim took"
    );
}

/// `TopB` and `TopBoff` claim `Leaf`'s `t` in both arms of a `where` block
/// that declares `m` in each; `OneName` writes the parameter's `auto` by
/// name the same way.
const DECLARED_TWICE: &str = "structure def Leaf { param t : Length = auto  constraint t >= 3mm  \
                              constraint t <= 9mm }\n\
                              structure def Mid { sub leaf : Leaf }\n\
                              structure def TopB { param wide : Bool = true  where wide { sub m \
                              : Mid { leaf.t = auto } } else { sub m : Mid { leaf.t = auto } } }\n\
                              structure def TopBoff { param wide : Bool = false  where wide { \
                              sub m : Mid { leaf.t = auto } } else { sub m : Mid { leaf.t = auto \
                              } } }\n\
                              structure def OneName { param wide : Bool = true  where wide { sub \
                              p : Leaf { t = auto } } else { sub p : Leaf { t = auto } } }\n";

/// A claim written on a sub that is declared several times is not built,
/// whichever declaration holds: every declaration's claim would be a node
/// at the one step `/auto[m.leaf.t]`, which the choice among them does not
/// reach. Its writer's problem is refused, the instance on its path answers
/// it is not built, and no unknown is at its site, as for an `auto` written
/// there by name.
#[test]
fn a_claim_on_a_sub_declared_several_times_is_not_built() {
    let refused = || {
        HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(
            Unbuilt::SeveralDeclarations,
        )))
    };
    for root in ["TopB", "TopBoff", "OneName"] {
        let (site, parameter) = match root {
            "OneName" => ("OneName/auto[p.t]".to_owned(), "OneName.p.t".to_owned()),
            _ => (format!("{root}/auto[m.leaf.t]"), format!("{root}.m.leaf.t")),
        };
        assert_in_both_orders(
            DECLARED_TWICE,
            root,
            &solve_kinds(),
            Some(&candidates(&[(site.as_str(), &[mm(4.0), mm(7.0)])])),
            &[
                (&format!("{root}/problem"), refused()),
                (&site, HostAnswer::Absent),
                (&parameter, refused()),
            ],
        );
    }
}

/// What is not built for a sub declared several times is a claim alone: a
/// plain value written by path in each declaration's braces is the chosen
/// declaration's.
#[test]
fn a_plain_value_by_path_on_a_sub_declared_several_times_is_the_chosen_one_s() {
    const SOURCE: &str = "structure def LeafP { param t : Length = 3mm }\n\
                          structure def MidP { sub leaf : LeafP }\n\
                          structure def TopP { param wide : Bool = false  where wide { sub m : \
                          MidP { leaf.t = 4mm } } else { sub m : MidP { leaf.t = 5mm } } }\n";
    assert_in_both_orders(
        SOURCE,
        "TopP",
        &solve_kinds(),
        None,
        &[("TopP.m.leaf.t", HostAnswer::Value(mm(5.0)))],
    );
}

/// A claim whose own guard an unknown of its group can affect is not built
/// yet, naming the task that is to build it, as an `auto` written by name
/// under that guard is, on a sub and on a keyed entry: the solve never
/// waits on a guard its own answer decides. The same claim under a guard
/// that is false is no unknown, and `u` is decided without it.
#[test]
fn a_claim_whose_own_guard_its_group_decides_is_not_built_yet() {
    let refused = || not_built_yet(UnbuiltSolve::StructureControlledBySameSolve);
    // The claim's own cell reads its guard first, which reads `u`.
    let blocked = || HostAnswer::Failed(AnswerFailure::Blocked);
    for (sub, read, site) in [
        (
            "sub m : LeafD { t = auto where GUARD }",
            "self.m.t",
            "Top/auto[m.t]",
        ),
        (
            "sub m : Mid { leaf.t = auto where GUARD }",
            "self.m.leaf.t",
            "Top/auto[m.leaf.t]",
        ),
        (
            "sub ms : Keyed<LeafD> { \"a\" => { t = auto where GUARD } }",
            "ms[\"a\"].t",
            "Top/auto[ms[\"a\"].t]",
        ),
        (
            "sub ms : Keyed<Mid> { \"a\" => { leaf.t = auto where GUARD } }",
            "ms[\"a\"].leaf.t",
            "Top/auto[ms[\"a\"].leaf.t]",
        ),
    ] {
        let source = |guard: &str| {
            format!(
                "structure def LeafD {{ param t : Length = 1mm }}\n\
                 structure def Mid {{ sub leaf : LeafD }}\n\
                 structure def Top {{ param on : Bool = false  let u : Length = auto  \
                 constraint u >= 6mm  constraint u <= 9mm  {}  constraint {read} <= self.u }}\n",
                sub.replace("GUARD", guard),
            )
        };
        let tried = candidates(&[
            ("Top.u", &[mm(4.0), mm(7.0)]),
            (site, &[mm(4.0), mm(7.0)]),
        ]);
        assert_in_both_orders(
            &source("self.u > 5mm"),
            "Top",
            &solve_kinds(),
            Some(&tried),
            &[("Top.u", refused()), (site, blocked())],
        );
        assert_in_both_orders(
            &source("self.on"),
            "Top",
            &solve_kinds(),
            Some(&tried),
            &[
                ("Top.u", HostAnswer::Value(mm(7.0))),
                (site, HostAnswer::Absent),
            ],
        );
    }
}
