//! A claim on the new engine (docs/prds/solve-on-the-core.md leaf ψ₄,
//! #12087): an `auto` a container writes by path (`sub m : Mid { leaf.t =
//! auto }`) is the container's unknown, so its writer's `problem` lists it
//! at its site and no problem below lists an unknown for the parameter it
//! claims (scenario P2).

use reify_core::InstancePath;
use reify_eval_instances::HostAnswer;

use crate::answer_check::listed_unknowns;
use crate::ordered_answers::answers_on;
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
