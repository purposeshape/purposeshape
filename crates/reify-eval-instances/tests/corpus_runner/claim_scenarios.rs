//! A claim on the new engine (docs/prds/solve-on-the-core.md leaf ψ₄,
//! #12087): an `auto` a container writes by path (`sub m : Mid { leaf.t =
//! auto }`) is the container's unknown, so its writer's `problem` lists it
//! at its site and no problem below lists an unknown for the parameter it
//! claims (scenario P2). A claim written on a sub that is declared several
//! times is not built, as a one-name `auto` there is not. A claim whose own
//! guard its group can affect is not built yet, as that `auto` is not,
//! whether the guard reads the unknown itself or reads it through another
//! `auto` of the braces, a `let` or a sub.

use reify_core::InstancePath;
use reify_eval_instances::{
    AnswerFailure, BlockedAt, HostAnswer, InstanceFailure, SolveFailure, Unbuilt, UnbuiltSolve,
};

use crate::answer_check::listed_unknowns;
use crate::ordered_answers::{answers_on, assert_in_both_orders, candidates, mm, satisfied};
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
/// waits on a guard its own answer decides. So it is however the guard reads
/// the unknown: itself, through a `let`, or through a member of another sub
/// it is given to. The same claim under a guard that is false is no unknown,
/// and `u` is decided without it; and a guard that reads another member of
/// that sub, which `u` is not given to, leaves `u` decided too.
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
                 structure def Q {{ param w : Length = 1mm  param z : Length = 8mm }}\n\
                 structure def Top {{ param on : Bool = false  let u : Length = auto  \
                 constraint u >= 6mm  constraint u <= 9mm  let big : Bool = u > 5mm  \
                 sub q : Q {{ w = self.u }}  {}  constraint {read} <= self.u }}\n",
                sub.replace("GUARD", guard),
            )
        };
        let tried = candidates(&[("Top.u", &[mm(4.0), mm(7.0)]), (site, &[mm(4.0), mm(7.0)])]);
        for guard in ["self.u > 5mm", "self.big", "self.q.w > 5mm"] {
            assert_in_both_orders(
                &source(guard),
                "Top",
                &solve_kinds(),
                Some(&tried),
                &[("Top.u", refused()), (site, blocked())],
            );
        }
        assert_in_both_orders(
            &source("self.q.z > 5mm"),
            "Top",
            &solve_kinds(),
            Some(&tried),
            &[("Top.u", HostAnswer::Value(mm(7.0)))],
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

/// An `auto` guarded by a parameter the same braces write `auto` is not
/// built yet either, and neither is that other `auto`: the two share a
/// constraint inside the sub, so one solve would decide `x` and, through it,
/// whether `t` is an unknown at all. By name and by path, on a sub and on a
/// keyed entry, the guard reading `x` bare or through the writer's name for
/// the sub. With `x` given a value, the guarded `auto` is decided.
///
/// Reproducer for defect `followup:12087:braces-guard-reads-sibling-auto`.
#[test]
fn an_auto_guarded_by_another_auto_of_its_braces_is_not_built_yet() {
    let blocked = || HostAnswer::Failed(AnswerFailure::Blocked);
    let bare = "x > 5mm";
    for (sub, guards, x, t) in [
        (
            "sub m : L2 { x = GIVEN  t = auto where GUARD }",
            &[bare, "self.m.x > 5mm"][..],
            "Top/auto[m.x]",
            "Top/auto[m.t]",
        ),
        (
            "sub m : M2 { x = GIVEN  leaf.t = auto where GUARD }",
            &[bare, "self.m.x > 5mm"][..],
            "Top/auto[m.x]",
            "Top/auto[m.leaf.t]",
        ),
        (
            "sub ms : Keyed<L2> { \"a\" => { x = GIVEN  t = auto where GUARD } }",
            &[bare][..],
            "Top/auto[ms[\"a\"].x]",
            "Top/auto[ms[\"a\"].t]",
        ),
        (
            "sub ms : Keyed<M2> { \"a\" => { x = GIVEN  leaf.t = auto where GUARD } }",
            &[bare][..],
            "Top/auto[ms[\"a\"].x]",
            "Top/auto[ms[\"a\"].leaf.t]",
        ),
    ] {
        let source = |given: &str, guard: &str| {
            format!(
                "structure def LeafD {{ param t : Length = 1mm }}\n\
                 structure def L2 {{ param t : Length = 1mm  param x : Length = 2mm  \
                 constraint t <= x  constraint x >= 6mm }}\n\
                 structure def M2 {{ sub leaf : LeafD  param x : Length = 2mm  \
                 constraint self.leaf.t <= x  constraint x >= 6mm }}\n\
                 structure def Top {{ {} }}\n",
                sub.replace("GIVEN", given).replace("GUARD", guard),
            )
        };
        let tried = [mm(4.0), mm(7.0)];
        for guard in guards {
            assert_in_both_orders(
                &source("auto", guard),
                "Top",
                &solve_kinds(),
                Some(&candidates(&[(x, &tried), (t, &tried)])),
                &[
                    (
                        x,
                        not_built_yet(UnbuiltSolve::StructureControlledBySameSolve),
                    ),
                    (t, blocked()),
                ],
            );
        }
        assert_in_both_orders(
            &source("6mm", bare),
            "Top",
            &solve_kinds(),
            Some(&candidates(&[(t, &tried)])),
            &[(t, HostAnswer::Value(mm(4.0)))],
        );
    }
}

/// An `auto` guarded by an unknown its own sub decides, whose solve reads the
/// guarded parameter, answers `cycle` (ruled 2026-12-08, "Reported Cycle"),
/// not "not built yet": the ring runs through two solves, the writer's of `t`
/// and the sub's of `y`, and no unknown of the writer's own group but `t`
/// itself can affect the guard. `u`, another unknown of that group, is
/// blocked by the guard; were `t` marked, `u` would answer "not built yet".
/// By name and by path. Where no constraint ties the parameter to `y` there
/// is no ring, and all three are decided.
#[test]
fn an_auto_guarded_by_what_its_sub_decides_from_it_is_a_cycle() {
    let tried = [mm(4.0), mm(7.0)];
    let value = |millimetres: f64| HostAnswer::Value(mm(millimetres));
    let guard = path("Top.m/braces/guard[0]").steps().to_vec();
    let blocked_by_guard = SolveFailure::Blocked {
        by: BlockedAt::Below(guard),
        constraints: Vec::new(),
    };
    for (sub, read, t) in [
        ("L3 { t = auto where y > 5mm }", "self.m.t", "Top/auto[m.t]"),
        (
            "M3 { leaf.t = auto where y > 5mm }",
            "self.m.leaf.t",
            "Top/auto[m.leaf.t]",
        ),
    ] {
        let source = |bound: &str| {
            format!(
                "structure def LeafD {{ param t : Length = 1mm }}\n\
                 structure def L3 {{ param t : Length = 1mm  param y : Length = auto  \
                 constraint y >= 6mm  constraint t <= {bound} }}\n\
                 structure def M3 {{ sub leaf : LeafD  param y : Length = auto  \
                 constraint y >= 6mm  constraint self.leaf.t <= {bound} }}\n\
                 structure def Top {{ let u : Length = auto  constraint u >= 6mm  \
                 sub m : {sub}  constraint {read} <= self.u }}\n"
            )
        };
        let lists = candidates(&[("Top.u", &tried), ("Top.m.y", &tried), (t, &tried)]);
        let answers = |source: &str, expected: &[(&str, HostAnswer)]| {
            assert_in_both_orders(source, "Top", &solve_kinds(), Some(&lists), expected);
        };
        answers(
            &source("y"),
            &[
                ("Top.m.y", HostAnswer::Failed(AnswerFailure::Cycle)),
                (
                    "Top.u",
                    HostAnswer::Failed(AnswerFailure::Solve(blocked_by_guard.clone())),
                ),
                (t, HostAnswer::Failed(AnswerFailure::Blocked)),
            ],
        );
        answers(
            &source("5mm"),
            &[
                ("Top.u", value(7.0)),
                ("Top.m.y", value(7.0)),
                (t, value(4.0)),
            ],
        );
    }
}

/// `Top`, writing `line` in the braces of a `Bar`, whose `t` is tied to the
/// `auto` it writes for its own sub `leaf`.
fn bar_with(line: &str) -> String {
    format!(
        "structure def LeafD {{ param t : Length = 1mm }}\n\
         structure def Bar {{ param t : Length = auto  sub leaf : LeafD {{ t = auto }}  \
         constraint t <= self.leaf.t  constraint self.leaf.t >= 6mm }}\n\
         structure def Top {{ sub m : Bar {{ {line} }} }}\n"
    )
}

/// A value given to a receiver's `auto` parameter under a guard is not
/// built yet where the receiver's own group decides the guard: `Bar`'s
/// solve decides `leaf.t`, and with it whether `t` is an unknown of that
/// solve or the value given.
#[test]
fn a_value_given_under_a_guard_its_receiver_s_group_decides_is_not_built_yet() {
    let tried = [mm(4.0), mm(7.0)];
    assert_in_both_orders(
        &bar_with("t = 3mm where leaf.t > 5mm"),
        "Top",
        &solve_kinds(),
        Some(&candidates(&[
            ("Top.m.t", &tried),
            ("Top.m/auto[leaf.t]", &tried),
        ])),
        &[
            (
                "Top.m/auto[leaf.t]",
                not_built_yet(UnbuiltSolve::StructureControlledBySameSolve),
            ),
            ("Top.m.t", HostAnswer::Failed(AnswerFailure::Blocked)),
        ],
    );
}

/// A constraint or an objective in a receiver's braces, under a guard the
/// receiver's own group can affect, is used as the same line in the
/// receiver's body is: it ties while its guard holds, and no solve reads the
/// guard before its first trial. So it is where the guard reads a value the
/// writer hands the receiver by path, and where it reads a name of the
/// writer that a constraint of the same braces reads too.
#[test]
fn a_braces_line_under_a_guard_its_group_decides_is_used_as_one_in_the_body() {
    let tried = [mm(4.0), mm(7.0)];
    let value = |millimetres: f64| HostAnswer::Value(mm(millimetres));
    let decided = |source: &str, expected: &[(&str, HostAnswer)]| {
        let lists: Vec<(&str, &[reify_ir::Value])> = expected
            .iter()
            .filter(|(_, answer)| matches!(answer, HostAnswer::Value(_)))
            .map(|(at, _)| (*at, &tried[..]))
            .collect();
        assert_in_both_orders(
            source,
            "Top",
            &solve_kinds(),
            Some(&candidates(&lists)),
            expected,
        );
    };
    decided(
        &bar_with("constraint t <= 5mm where leaf.t > 5mm"),
        &[
            ("Top.m.t", value(4.0)),
            ("Top.m/auto[leaf.t]", value(7.0)),
            ("Top.m/braces/constraint[0]", satisfied()),
        ],
    );
    decided(
        &bar_with("minimize t where leaf.t > 5mm"),
        &[("Top.m.t", value(4.0)), ("Top.m/auto[leaf.t]", value(7.0))],
    );
    decided(
        "structure def LeafD { param t : Length = 1mm }\n\
         structure def Bar2 { param t : Length = auto  sub leaf : LeafD { t = auto }  \
         constraint t <= self.leaf.t }\n\
         structure def Top { let u : Length = auto  constraint u >= 6mm  \
         sub m : Bar2 { leaf.t = self.u  minimize t where leaf.t > 5mm } }\n",
        &[("Top.u", value(7.0)), ("Top.m.t", value(4.0))],
    );
    decided(
        "structure def LeafX { param x : Length = 1mm }\n\
         structure def Top { let u : Length = auto  constraint u >= 6mm  \
         sub m : LeafX { x = auto  constraint x <= self.u  minimize x where self.u > 5mm } }\n",
        &[("Top.u", value(7.0)), ("Top/auto[m.x]", value(4.0))],
    );
}

/// A claim is solved as the type its parameter is declared with, however
/// each sub on its path is declared: plainly, in a `where` block, by a
/// trait, or of a generic definition. With candidates it is the value the
/// same `auto` is by name, the middle of the range; with none, the search
/// that is not built yet is the real one.
#[test]
fn a_claim_is_solved_as_its_parameter_s_type_through_any_hop() {
    const LEAVES: &str = "trait Stuff {}\n\
                          structure def Graphite : Stuff {}\n\
                          structure def Plain { param t : Length = auto  constraint t >= 3mm  \
                          constraint t <= 9mm }\n\
                          structure def Lead<M: Stuff> { param t : Length = auto  constraint t >= \
                          3mm  constraint t <= 9mm }\n\
                          structure def Least { param t : Length = auto  constraint t >= 3mm  \
                          minimize t }\n\
                          structure def LeadLeast<M: Stuff> { param t : Length = auto  constraint \
                          t >= 3mm  minimize t }\n\
                          trait HoldsPlain { sub leaf : Plain }\n\
                          trait HoldsLeast { sub leaf : Least }\n";
    let value = |top: &str, site: &str, tried: Option<&[reify_ir::Value]>| {
        let lists = tried.map(|tried| candidates(&[(site, tried)]));
        let answers = answers_on(
            solve_host(),
            &format!("{LEAVES}{top}\n"),
            "Top",
            &solve_kinds(),
            lists.as_ref(),
            &[site],
        );
        answers.into_iter().next().expect("one answer per path")
    };
    let tried = [mm(2.0), mm(4.0), mm(10.0)];
    let by_name = value(
        "structure def Top { sub leaf : Plain { t = auto } }",
        "Top/auto[leaf.t]",
        Some(&tried),
    );
    assert!(
        matches!(&by_name, HostAnswer::Value(value) if *value != mm(4.0)),
        "a length is decided between the candidates: {by_name:?}"
    );
    for (hop, least) in [
        (
            "structure def Mid { sub leaf : Plain }",
            "structure def Mid { sub leaf : Least }",
        ),
        (
            "structure def Mid { param on : Bool = true  where on { sub leaf : Plain } }",
            "structure def Mid { param on : Bool = true  where on { sub leaf : Least } }",
        ),
        (
            "structure def Mid : HoldsPlain {}",
            "structure def Mid : HoldsLeast {}",
        ),
        (
            "structure def Mid { sub leaf : Lead<Graphite> }",
            "structure def Mid { sub leaf : LeadLeast<Graphite> }",
        ),
    ] {
        let top = "structure def Top { sub m : Mid { leaf.t = auto } }";
        let site = "Top/auto[m.leaf.t]";
        assert_eq!(
            value(&format!("{hop}\n{top}"), site, Some(&tried)),
            by_name,
            "{hop}"
        );
        assert_eq!(
            value(&format!("{least}\n{top}"), site, None),
            not_built_yet(UnbuiltSolve::RealSearch),
            "{least}"
        );
    }
}

/// An `auto` written in a constructor call that is a sub's argument is no
/// unknown where an argument from further out replaces the whole argument
/// ("The outermost line holds", ruled 2026-12-15): no problem lists it and
/// the summary counts nothing undecided. Written nothing, it is one.
#[test]
fn a_constructor_s_auto_in_a_replaced_argument_is_no_unknown() {
    let source = |argument: &str| {
        format!(
            "structure def Dims {{ param w : Length = 1mm }}\n\
             structure def Leaf {{ param d : Dims = Dims(w: 2mm)  constraint d.w <= 9mm }}\n\
             structure def Mid {{ sub leaf = Leaf(d: Dims(w: auto)) }}\n\
             structure def Top {{ sub m : Mid {{ {argument} }} }}\n"
        )
    };
    let replaced = source("leaf.d = Dims(w: 4mm)");
    assert_eq!(
        listings(&replaced, "Top", &["Top", "Top.m", "Top.m.leaf"]),
        [vec![], vec![], vec![]]
    );
    let answers = answers_on(
        solve_host(),
        &replaced,
        "Top",
        &solve_kinds(),
        None,
        &["Top/summary", "Top.m/auto[leaf.d#0.w]"],
    );
    let [HostAnswer::Summary(summary), HostAnswer::Absent] = answers.as_slice() else {
        panic!("a summary, and no unknown at the site: {answers:?}");
    };
    assert_eq!(summary.undecided, vec![], "{summary:?}");
    assert_eq!(
        listings(&source(""), "Top", &["Top.m"]),
        [vec![path("Top.m/auto[leaf.d#0.w]")]],
        "nothing written further out replaces it"
    );
}
