//! The three rules of contract section 8, "How groups are formed" (record
//! rows R64 to R66 of docs/evaluation-core-contract.requirements.md),
//! broken by toy kinds: a planning kind that reads a value (R64), a scope
//! whose result reads its planning node (R65), and one group across two
//! owners (R66). The answers stay the same in every order and equal a
//! fresh evaluation, on an empty store, on a store seeded by another
//! session and after an edit, so order-independence does not rest on these
//! rules.

use reify_eval_core::{
    Answer, Binding, Builder, Core, Cx, Declaration, Erased, Failure, Hash128, Input, InputKey,
    Kind, KindId, Outcome, Path, Produced, Ref, Snapshot, Step,
};

use crate::every_order::orders;
use crate::toy::{
    self, Cell, Collection, Contented, Got, Guard, Members, Part, Problem, Scope, Solve, Solved,
    Work,
};

/// The bool at `name`: absent counts as false, and a failed read makes the
/// reader blocked by the ref.
async fn flag(cx: &Cx, name: &str) -> Result<bool, Failure> {
    let r = Ref::binding(name);
    match cx.read::<bool>(&r).await {
        Outcome::Value(holds) => Ok(*holds),
        Outcome::Absent => Ok(false),
        Outcome::Failure(_) => Err(Failure::BlockedBy { at: r }),
    }
}

/// A planning kind: answers the problem it reads at "problem", source as
/// data, for a toy solve to solve. Then it reads the bool at
/// "reads_value", absent counting as false. Where that holds it reads the
/// i64 at "value", breaking R64 (planning reads declarations only, never
/// values), and keeps the problem's constraints where the value is absent
/// or 0 or more, and none otherwise. Absent or a failure at "problem" is
/// its answer; a failed read elsewhere makes it blocked by the ref.
struct Planner;

/// What the planning kind answers, or the failure that is its answer.
async fn planned(cx: &Cx) -> Result<Option<Problem>, Failure> {
    let problem = match cx.read::<Problem>(&Ref::binding("problem")).await {
        Outcome::Value(problem) => (*problem).clone(),
        Outcome::Absent => return Ok(None),
        Outcome::Failure(failure) => return Err(failure),
    };
    if !flag(cx, "reads_value").await? {
        return Ok(Some(problem));
    }
    let keeps = toy::read_int(cx, "value")
        .await?
        .is_none_or(|value| value >= 0);
    let constraints = if keeps { problem.constraints } else { 0 };
    Ok(Some(Problem {
        constraints,
        ..problem
    }))
}

impl Kind for Planner {
    type Out = Problem;
    const ID: KindId = KindId("how_groups_are_formed.planner");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Problem> {
        Produced::Deterministic(match planned(cx).await {
            Ok(Some(problem)) => Outcome::of(problem),
            Ok(None) => Outcome::Absent,
            Err(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &Problem) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A planning kind over the problem `problem` names, reading no value.
fn plan_of(problem: Binding) -> Declaration {
    Declaration::new(Planner::ID).bind("problem", problem)
}

/// A scope that may read its own planning node: where the bool at
/// "reads_plan" holds (absent counts as false) it first reads the problem
/// at "plan", breaking R65 (a scope's own result does not read its
/// planning nodes), a failure there making it blocked by "plan". Then it
/// answers the members it reads at "members", which it declares as the toy
/// scope does.
struct PlanScope;

/// What the plan-reading scope answers.
async fn scoped(cx: &Cx) -> Result<Outcome<Members>, Failure> {
    if flag(cx, "reads_plan").await? {
        let plan = Ref::binding("plan");
        if let Outcome::Failure(_) = cx.read::<Problem>(&plan).await {
            return Err(Failure::BlockedBy { at: plan });
        }
    }
    Ok(cx.read::<Members>(&Ref::binding("members")).await)
}

impl Kind for PlanScope {
    type Out = Members;
    const ID: KindId = KindId("how_groups_are_formed.plan_scope");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        Produced::Deterministic(scoped(cx).await.unwrap_or_else(Outcome::Failure))
    }

    fn content(out: &Members) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &Members, step: &Step) -> Option<Declaration> {
        out.0.get(step).cloned()
    }

    fn steps(out: &Members) -> impl Iterator<Item = Step> {
        out.0.keys().cloned()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// The toy kinds of structure, the toy solve and both solved kinds, the
/// planning kind and the plan-reading scope.
fn builder() -> Builder {
    toy::with_solve()
        .kind::<Planner>()
        .and_then(|builder| builder.kind::<PlanScope>())
        .expect("the test's kind ids are distinct")
}

/// Every kind `builder` registers, whose body runs the reach controls count.
const KINDS: [KindId; 9] = [
    Cell::ID,
    Scope::ID,
    Guard::ID,
    Collection::ID,
    Solve::ID,
    <Solved<i64> as Kind>::ID,
    <Solved<bool> as Kind>::ID,
    Planner::ID,
    PlanScope::ID,
];

/// An answer rendered so that two cores' answers compare: a toy problem,
/// a scope's members, or what `toy::got` renders.
#[derive(Debug, Clone, PartialEq)]
enum Told {
    Problem(Problem),
    Members(Members),
    Got(Got),
}

/// `answer` rendered as a `Told`.
fn told(answer: Answer<Erased>) -> Told {
    if let Answer::Final(Outcome::Value(problem)) = answer.clone().downcast::<Problem>() {
        return Told::Problem((*problem).clone());
    }
    if let Answer::Final(Outcome::Value(members)) = answer.clone().downcast::<Members>() {
        return Told::Members((*members).clone());
    }
    Told::Got(toy::got(answer))
}

/// The answer "cycle" (contract 7.7).
fn cycle() -> Told {
    Told::Got(Got::Failed(Failure::Cycle))
}

/// An i64 answer.
fn int(value: i64) -> Told {
    Told::Got(Got::Int(value))
}

/// The name of the input every family holds and nothing reads.
const UNREAD: &str = "unread";

/// One design broken on purpose, asked in every order and mode: its nodes,
/// the inputs of S0 (with the input `UNREAD`), the edit that makes S1 from
/// S0, what a live request keeps on S0, and the answers expected at each
/// node on S0 and on S1.
struct Family {
    nodes: Vec<Path>,
    s0: Vec<(InputKey, Input)>,
    edit: Vec<(InputKey, Input)>,
    kept: Vec<Path>,
    expected_s0: Vec<Told>,
    expected_s1: Vec<Told>,
}

impl Family {
    /// The inputs of S1.
    fn s1(&self) -> Vec<(InputKey, Input)> {
        toy::with_changed(&self.s0, &self.edit)
    }
}

/// What a new core on an empty store answers at each of `nodes`, each
/// asked alone on a snapshot of `inputs`, a new core for each.
fn fresh(nodes: &[Path], inputs: &[(InputKey, Input)]) -> Vec<Told> {
    nodes
        .iter()
        .map(|at| {
            let mut core = builder().build();
            let snapshot = core.snapshot(inputs.iter().cloned());
            told(toy::answer_alone_and_end(&mut core, &snapshot, at))
        })
        .collect()
}

/// Asks each of `nodes` on `snapshot` in `order`, each in a request of its
/// own ended once at rest, and checks each answer against `fresh`.
fn ask_in_order(
    core: &mut Core,
    snapshot: &Snapshot,
    nodes: &[Path],
    order: &[usize],
    fresh: &[Told],
    mode: &str,
) {
    for &at in order {
        let path = &nodes[at];
        let answer = told(toy::answer_alone_and_end(core, snapshot, path));
        assert_eq!(
            answer, fresh[at],
            "{mode}: {path:?} in the order {order:?} answers as a fresh evaluation"
        );
    }
}

/// A core that answered every node of `family` on S0 and then on S1, each
/// in a request of its own: the store the SEEDED mode builds on.
fn seed(family: &Family) -> Core {
    let mut seed = builder().build();
    for inputs in [family.s0.clone(), family.s1()] {
        let snapshot = seed.snapshot(inputs);
        for at in &family.nodes {
            toy::answer_alone_and_end(&mut seed, &snapshot, at);
        }
    }
    seed
}

/// The reach controls, once per family. (r1) A core built on the seed's
/// store answers every node on S0 with no body run. (r2) With a live
/// request on S0 keeping `family.kept`, a snapshot edited from S0 that
/// changes only the input nothing reads answers the kept paths with no
/// body run: they were kept and inherited.
fn assert_reach(family: &Family, seed: &Core, fresh_s0: &[Told]) {
    let mut core = builder().on_store(seed.selected_store(|_| true)).build();
    let snapshot = core.snapshot(family.s0.iter().cloned());
    let order: Vec<usize> = (0..family.nodes.len()).collect();
    ask_in_order(&mut core, &snapshot, &family.nodes, &order, fresh_s0, "r1");
    let runs = Work::of(&core, &KINDS).runs();
    assert_eq!(
        runs, 0,
        "r1: the seed's own snapshot is answered from its store"
    );

    let mut core = builder().build();
    let s0 = core.snapshot(family.s0.iter().cloned());
    let kept: Vec<&Path> = family.kept.iter().collect();
    let (live, _) = toy::evaluate_to_idle(&mut core, &s0, &kept);
    let before = Work::of(&core, &KINDS);
    let unrelated = toy::edited(&s0, [toy::named(UNREAD, 2_i64)]);
    for at in &family.kept {
        let index = family.nodes.iter().position(|node| node == at);
        let expected = &fresh_s0[index.expect("a kept path is a node of the family")];
        let answer = told(toy::answer_alone_and_end(&mut core, &unrelated, at));
        assert_eq!(
            answer, *expected,
            "r2: {at:?} after an edit of an input nothing reads"
        );
    }
    let work = Work::of(&core, &KINDS).since(&before);
    assert_eq!(
        work.runs(),
        0,
        "r2: what the live request kept is inherited and confirmed without running"
    );
    core.end(live);
}

/// Asks `family`'s nodes in every order, one request per node and a new
/// core per order, in three modes: FRESH, a core on an empty store asked on
/// S1, and another asked on S0; SEEDED, a core built on the store of a
/// session that answered every node on S0 and then on S1, asked on S1; and
/// EDITED, a core with a live request on S0 for `family.kept`, asked on S1
/// made from S0 by `Snapshot::edit`, the live request ended afterwards.
/// Every answer must equal the fresh answer there, which must be the one
/// expected. Gives, for each order, the work of the EDITED core from the
/// edit on.
fn in_every_order_and_mode(family: &Family) -> Vec<Work> {
    let s1 = family.s1();
    let fresh_s0 = fresh(&family.nodes, &family.s0);
    let fresh_s1 = fresh(&family.nodes, &s1);
    assert_eq!(fresh_s0, family.expected_s0, "a fresh evaluation of S0");
    assert_eq!(fresh_s1, family.expected_s1, "a fresh evaluation of S1");
    let seed = seed(family);
    assert_reach(family, &seed, &fresh_s0);

    let kept: Vec<&Path> = family.kept.iter().collect();
    let mut edited_work = Vec::new();
    for order in orders(family.nodes.len()) {
        for (inputs, fresh, mode) in [
            (&s1, &fresh_s1, "FRESH on S1"),
            (&family.s0, &fresh_s0, "FRESH on S0"),
        ] {
            let mut core = builder().build();
            let snapshot = core.snapshot(inputs.iter().cloned());
            ask_in_order(&mut core, &snapshot, &family.nodes, &order, fresh, mode);
        }

        let mut core = builder().on_store(seed.selected_store(|_| true)).build();
        let snapshot = core.snapshot(s1.iter().cloned());
        ask_in_order(
            &mut core,
            &snapshot,
            &family.nodes,
            &order,
            &fresh_s1,
            "SEEDED",
        );

        let mut core = builder().build();
        let s0 = core.snapshot(family.s0.iter().cloned());
        let (live, _) = toy::evaluate_to_idle(&mut core, &s0, &kept);
        let before = Work::of(&core, &KINDS);
        let edited = toy::edited(&s0, family.edit.iter().cloned());
        ask_in_order(
            &mut core,
            &edited,
            &family.nodes,
            &order,
            &fresh_s1,
            "EDITED",
        );
        edited_work.push(Work::of(&core, &KINDS).since(&before));
        core.end(live);
    }
    edited_work
}

/// F1, a plan reading a value on a ring (R64). Root scope R: P, the
/// planning kind over the input problem (the ints 1 and 2, one
/// constraint), reading the input breach and, where it holds, the value g;
/// g = cell[u]; u = part 0 of S; S, a toy solve of P over the unknown u
/// with the constraint c; and c = cell[u, -2]. S0 has breach false: S =
/// [2], u = 2, g = 2, c = 0 and P the problem. S1 has breach true, which
/// makes the ring P → g → u → S → P: P, g, u and S answer "cycle", and c is
/// blocked by its term "0". The live request on S0 keeps R/u, which keeps
/// P, S and u, so in the EDITED mode the chain of waits passes through
/// lookups and re-checks (contract 7.7).
fn f1() -> Family {
    let p = plan_of(toy::input("problem"))
        .bind("reads_value", toy::input("breach"))
        .bind("value", toy::sibling(&["g"]));
    let members = toy::members([
        ("P", p),
        ("g", toy::cell_over([toy::sibling(&["u"])])),
        ("u", toy::solved_int(toy::sibling(&["S"]), 0)),
        (
            "S",
            toy::solve(
                toy::sibling(&["P"]),
                [toy::sibling(&["u"])],
                [toy::sibling(&["c"])],
            ),
        ),
        (
            "c",
            toy::cell_over([toy::sibling(&["u"]), toy::constant(-2)]),
        ),
    ]);
    let mut s0 = vec![
        toy::named("problem", toy::ints([1, 2], 1)),
        toy::named("breach", false),
        toy::named(UNREAD, 1_i64),
    ];
    s0.extend(toy::root_scope("R", members));
    Family {
        nodes: ["P", "g", "u", "S", "c"]
            .map(|node| toy::below("R", &[node]))
            .to_vec(),
        s0,
        edit: vec![toy::named("breach", true)],
        kept: vec![toy::below("R", &["u"])],
        expected_s0: vec![
            Told::Problem(toy::ints([1, 2], 1)),
            int(2),
            int(2),
            Told::Got(Got::solution(2)),
            int(0),
        ],
        expected_s1: vec![
            cycle(),
            cycle(),
            cycle(),
            cycle(),
            Told::Got(Got::Failed(Failure::BlockedBy {
                at: Ref::binding("0"),
            })),
        ],
    }
}

#[test]
fn a_plan_reading_a_value_on_a_ring_answers_cycle_on_the_ring_in_every_order_and_mode() {
    in_every_order_and_mode(&f1());
}

/// F2, a plan reading a value outside any ring (R64). As F1 without g: P
/// reads the value h = cell[k] wherever the input breach holds, which it
/// does on both snapshots. S0 has k = 0, so P keeps its constraint: S =
/// [2], u = 2, c = 0. S1 has k = -1, so P keeps none: S = [1], u = 1, c =
/// -1. The live request on S0 keeps R/u, which keeps P, S and u.
fn f2() -> Family {
    let p = plan_of(toy::input("problem"))
        .bind("reads_value", toy::input("breach"))
        .bind("value", toy::sibling(&["h"]));
    let members = toy::members([
        ("P", p),
        ("h", toy::cell(&["k"])),
        ("u", toy::solved_int(toy::sibling(&["S"]), 0)),
        (
            "S",
            toy::solve(
                toy::sibling(&["P"]),
                [toy::sibling(&["u"])],
                [toy::sibling(&["c"])],
            ),
        ),
        (
            "c",
            toy::cell_over([toy::sibling(&["u"]), toy::constant(-2)]),
        ),
    ]);
    let mut s0 = vec![
        toy::named("problem", toy::ints([1, 2], 1)),
        toy::named("breach", true),
        toy::named("k", 0_i64),
        toy::named(UNREAD, 1_i64),
    ];
    s0.extend(toy::root_scope("R", members));
    Family {
        nodes: ["P", "h", "S", "u", "c"]
            .map(|node| toy::below("R", &[node]))
            .to_vec(),
        s0,
        edit: vec![toy::named("k", -1_i64)],
        kept: vec![toy::below("R", &["u"])],
        expected_s0: vec![
            Told::Problem(toy::ints([1, 2], 1)),
            int(0),
            Told::Got(Got::solution(2)),
            int(2),
            int(0),
        ],
        expected_s1: vec![
            Told::Problem(toy::ints([1, 2], 0)),
            int(-1),
            Told::Got(Got::solution(1)),
            int(1),
            int(-1),
        ],
    }
}

#[test]
fn a_plan_reading_a_value_outside_any_ring_answers_as_an_ordinary_reader_in_every_order_and_mode() {
    let edited = in_every_order_and_mode(&f2());
    for work in &edited {
        assert_eq!(
            work.runs_of(Planner::ID),
            1,
            "the plan runs again when the value it reads changes (contract 11, G1's fourth case): \
             {work:?}"
        );
    }
}

/// F3, a scope whose result reads its planning node (R65). Root scope R's
/// one member e is the plan-reading scope over the input "e.members",
/// reading the input breach and, where it holds, its own member e/plan.
/// e's members: plan, the planning kind over the input problem, reading no
/// value; S, a toy solve of plan over u with the constraint c; u = part 0
/// of S; and c = cell[u, -2]. S0 has breach false: e/S = [2]. S1 has
/// breach true, a ring at e: e answers "cycle", and so does every path
/// below it (contract 4.3). The live request on S0 keeps R/e/u.
fn f3() -> Family {
    let e_members = toy::members([
        ("plan", plan_of(toy::input("problem"))),
        (
            "S",
            toy::solve(
                toy::sibling(&["plan"]),
                [toy::sibling(&["u"])],
                [toy::sibling(&["c"])],
            ),
        ),
        ("u", toy::solved_int(toy::sibling(&["S"]), 0)),
        (
            "c",
            toy::cell_over([toy::sibling(&["u"]), toy::constant(-2)]),
        ),
    ]);
    let e = Declaration::new(PlanScope::ID)
        .bind("reads_plan", toy::input("breach"))
        .bind("plan", toy::sibling(&["e", "plan"]))
        .bind("members", toy::input("e.members"));
    let mut s0 = vec![
        toy::named("problem", toy::ints([1, 2], 1)),
        toy::named("breach", false),
        toy::named("e.members", e_members.clone()),
        toy::named(UNREAD, 1_i64),
    ];
    s0.extend(toy::root_scope("R", toy::members([("e", e)])));
    let mut nodes = vec![toy::below("R", &["e"])];
    nodes.extend(["plan", "S", "u", "c"].map(|node| toy::below("R", &["e", node])));
    Family {
        nodes,
        s0,
        edit: vec![toy::named("breach", true)],
        kept: vec![toy::below("R", &["e", "u"])],
        expected_s0: vec![
            Told::Members(e_members),
            Told::Problem(toy::ints([1, 2], 1)),
            Told::Got(Got::solution(2)),
            int(2),
            int(0),
        ],
        expected_s1: vec![cycle(), cycle(), cycle(), cycle(), cycle()],
    }
}

#[test]
fn a_scope_whose_result_reads_its_planning_node_answers_cycle_at_it_and_below_it_in_every_order_and_mode()
 {
    in_every_order_and_mode(&f3());
}

/// The parts of a candidate of two ints.
fn two(first: i64, second: i64) -> Vec<Part> {
    vec![Part::Int(first), Part::Int(second)]
}

/// F4, a group across two owners (R66), written straight into a toy
/// solve's declaration as a planning kind that broke R66 would form it.
/// Root scope R: S, a toy solve of the input problem (the candidates
/// [1, 1], [1, 2], [2, 1] and [2, 2], two constraints) over the unknowns u
/// and sub/v, with the constraints c and sub/c2; u = part 0 of S; c =
/// cell[u, sub/v, need]; and sub, a scope over the input "sub.members"
/// whose binding "solve" is S. sub's members: v = part 1 of the solve
/// passed down at "solve", so v takes the parent solve's answer and R46 is
/// kept; and c2 = cell[v, -1]. S0 has need = -3: S = [1, 2]. S1 has need =
/// -4: S = [2, 2]. The live request on S0 keeps R/u and R/sub/v.
fn f4() -> Family {
    let problem = toy::problem([two(1, 1), two(1, 2), two(2, 1), two(2, 2)], 2);
    let sub_members = toy::members([
        (
            "v",
            toy::solved_int(Binding::Passed(Ref::binding("solve")), 1),
        ),
        (
            "c2",
            toy::cell_over([toy::sibling(&["v"]), toy::constant(-1)]),
        ),
    ]);
    let members = toy::members([
        (
            "S",
            toy::solve(
                toy::input("problem"),
                [toy::sibling(&["u"]), toy::sibling(&["sub", "v"])],
                [toy::sibling(&["c"]), toy::sibling(&["sub", "c2"])],
            ),
        ),
        ("u", toy::solved_int(toy::sibling(&["S"]), 0)),
        (
            "c",
            toy::cell_over([
                toy::sibling(&["u"]),
                toy::sibling(&["sub", "v"]),
                toy::input("need"),
            ]),
        ),
        (
            "sub",
            toy::scope("sub.members").bind("solve", toy::sibling(&["S"])),
        ),
    ]);
    let mut s0 = vec![
        toy::named("problem", problem),
        toy::named("need", -3_i64),
        toy::named("sub.members", sub_members),
        toy::named(UNREAD, 1_i64),
    ];
    s0.extend(toy::root_scope("R", members));
    let nodes = [&["S"][..], &["u"], &["c"], &["sub", "v"], &["sub", "c2"]]
        .map(|steps| toy::below("R", steps))
        .to_vec();
    Family {
        nodes,
        s0,
        edit: vec![toy::named("need", -4_i64)],
        kept: vec![toy::below("R", &["u"]), toy::below("R", &["sub", "v"])],
        expected_s0: vec![
            Told::Got(Got::Solved(two(1, 2))),
            int(1),
            int(0),
            int(2),
            int(1),
        ],
        expected_s1: vec![
            Told::Got(Got::Solved(two(2, 2))),
            int(2),
            int(0),
            int(2),
            int(1),
        ],
    }
}

#[test]
fn one_group_across_two_owners_answers_the_same_in_every_order_and_mode() {
    in_every_order_and_mode(&f4());
}
