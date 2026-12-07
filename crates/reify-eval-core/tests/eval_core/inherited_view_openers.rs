//! Inheriting a node that opened a view (contract 4.4, 6): a kept
//! view-opener comes across to a new snapshot with what its views read
//! outside them. Where none of that changed it is confirmed with no work;
//! where some of it did, it is answered as a fresh core answers it.

use std::collections::BTreeMap;

use reify_eval_core::{
    Answer, Binding, Builder, Core, Cx, Declaration, Erased, Event, Failure, Hash128, Input,
    InputKey, Kind, KindId, Outcome, OutsideFailure, Path, Produced, Ref, Step, Wanted,
};

use crate::toy::{
    self, Contented, Members, Part, Solution, Solve, Work, assert_same_at_every_size,
};

/// What a test-local kind's read of the i64 at `name` gives it: the value,
/// or none where it reads absent; a failure makes it blocked by the ref.
async fn read_int(cx: &Cx, name: &str) -> Result<Option<i64>, Failure> {
    let r = Ref::binding(name);
    match cx.read::<i64>(&r).await {
        Outcome::Value(value) => Ok(Some(*value)),
        Outcome::Absent => Ok(None),
        Outcome::Failure(_) => Err(Failure::BlockedBy { at: r }),
    }
}

/// An i64 answer as a kind gives it: none is absent.
fn produced(read: Result<Option<i64>, Failure>) -> Produced<i64> {
    Produced::Outcome(match read {
        Ok(Some(value)) => Outcome::of(value),
        Ok(None) => Outcome::Absent,
        Err(failure) => Outcome::Failure(failure),
    })
}

/// Reads the i64 at "x", then at "factor" and at "offset", and answers
/// x * factor + offset. Absent at any of them is its answer, and a failed
/// read makes it blocked by the ref it read.
struct Formula;

async fn formula(cx: &Cx) -> Result<Option<i64>, Failure> {
    let mut operands = Vec::new();
    for name in ["x", "factor", "offset"] {
        match read_int(cx, name).await? {
            Some(operand) => operands.push(operand),
            None => return Ok(None),
        }
    }
    Ok(Some(operands[0] * operands[1] + operands[2]))
}

impl Kind for Formula {
    type Out = i64;
    const ID: KindId = KindId("inherited_view_openers.formula");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        produced(formula(cx).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }
}

/// `x * factor + offset`.
fn formula_of(x: Binding, factor: i64, offset: Binding) -> Declaration {
    Declaration::new(Formula::ID)
        .bind("x", x)
        .bind("factor", toy::constant(factor))
        .bind("offset", offset)
}

/// Reads the bool at "flag", then the i64 at "then" where it holds and at
/// "else" where it does not, and answers what that read gave. Absent at
/// "flag" is its answer, and a failed read makes it blocked by its ref.
struct Choose;

async fn chosen(cx: &Cx) -> Result<Option<i64>, Failure> {
    let flag = Ref::binding("flag");
    let holds = match cx.read::<bool>(&flag).await {
        Outcome::Value(holds) => *holds,
        Outcome::Absent => return Ok(None),
        Outcome::Failure(_) => return Err(Failure::BlockedBy { at: flag }),
    };
    read_int(cx, if holds { "then" } else { "else" }).await
}

impl Kind for Choose {
    type Out = i64;
    const ID: KindId = KindId("inherited_view_openers.choose");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        produced(chosen(cx).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }
}

/// `if flag then then_ else else_`.
fn choose(flag: Binding, then_: Binding, else_: Binding) -> Declaration {
    Declaration::new(Choose::ID)
        .bind("flag", flag)
        .bind("then", then_)
        .bind("else", else_)
}

/// Reads the i64 at "u", then its run declares the toy cell "c" over the
/// constant twice u, and the toy scope "i" over the input "i.members",
/// whose binding "c" names c. It answers zero whatever its children
/// answer, so its answer stays the same while the children its run
/// declared do not (contract 7.1). Absent at "u" is its answer, and a
/// failed read makes it blocked by the ref.
struct Declarer;

async fn declaring(cx: &Cx) -> Result<Option<i64>, Failure> {
    let Some(u) = read_int(cx, "u").await? else {
        return Ok(None);
    };
    let c = toy::cell_over([toy::constant(2 * u)]);
    let _ = cx.child::<i64>(Step::named("c"), c).await;
    let i = toy::scope("i.members").bind("c", toy::sibling(&["c"]));
    let _ = cx.child::<Members>(Step::named("i"), i).await;
    Ok(Some(0))
}

impl Kind for Declarer {
    type Out = i64;
    const ID: KindId = KindId("inherited_view_openers.declarer");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        produced(declaring(cx).await)
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }
}

/// The names of the groups a planner plans.
#[derive(Debug, Clone, PartialEq)]
struct Groups(Vec<String>);

impl Contented for Groups {
    fn content(&self) -> Hash128 {
        let mut bytes = self.0.len().to_le_bytes().to_vec();
        for name in &self.0 {
            bytes.extend_from_slice(&name.len().to_le_bytes());
            bytes.extend_from_slice(name.as_bytes());
        }
        Hash128::of_bytes(&bytes)
    }
}

/// The name of group `group`'s lower bound: its binding on the planner,
/// its snapshot input and its constraint cell's step.
fn lo(group: &str) -> String {
    format!("{group}_lo")
}

/// As `lo`, for the upper bound.
fn hi(group: &str) -> String {
    format!("{group}_hi")
}

/// A planning node (the counter-example catalogue, leaf ν): reads the
/// names of its groups at "groups", then each group's bounds at
/// `lo(group)` and `hi(group)`, the sources of its constraint cells, and
/// nothing computed. A bound that fails makes it blocked by that bound.
/// Its result, not its body, declares each group as `declared` says.
struct Planner;

impl Kind for Planner {
    type Out = Members;
    const ID: KindId = KindId("inherited_view_openers.planner");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<Members> {
        let groups = match cx.read::<Groups>(&Ref::binding("groups")).await {
            Outcome::Value(groups) => groups,
            Outcome::Absent => return Produced::Outcome(Outcome::Absent),
            Outcome::Failure(failure) => return Produced::Outcome(Outcome::Failure(failure)),
        };
        let bounds: Vec<Ref> = groups
            .0
            .iter()
            .flat_map(|group| [lo(group), hi(group)])
            .map(Ref::binding)
            .collect();
        let wanted: Vec<Wanted> = bounds.iter().cloned().map(Wanted::from).collect();
        let reads = cx.read_all::<i64>(&wanted).await;
        let failed = bounds
            .into_iter()
            .zip(reads)
            .find(|(_, read)| matches!(read, Outcome::Failure(_)));
        Produced::Outcome(match failed {
            Some((at, _)) => Outcome::Failure(Failure::BlockedBy { at }),
            None => Outcome::of(declared(&groups.0)),
        })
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
}

/// What a planner's result declares for `groups`: for each group g, the
/// unknown g, solved by the toy solve `g_solve` of the input "problem",
/// under the constraint cells `lo(g)` = g - the bound and `hi(g)` = the
/// bound - g, each bound the snapshot input of the cell's name.
fn declared(groups: &[String]) -> Members {
    let mut members = BTreeMap::new();
    for group in groups {
        let (solve, low, high) = (format!("{group}_solve"), lo(group), hi(group));
        let unknown = toy::sibling(&[group]);
        let constraints = [toy::sibling(&[&low]), toy::sibling(&[&high])];
        let above = formula_of(toy::input(&low), -1, unknown.clone());
        let below = formula_of(unknown.clone(), -1, toy::input(&high));
        members.extend([
            (
                Step::named(group.as_str()),
                toy::solved_int(toy::sibling(&[&solve]), 0),
            ),
            (
                Step::named(solve),
                toy::solve(toy::input("problem"), [unknown], constraints),
            ),
            (Step::named(low), above),
            (Step::named(high), below),
        ]);
    }
    Members(members)
}

/// The toy kinds and this module's.
fn builder() -> Builder {
    toy::with_every_kind()
        .kind::<Formula>()
        .and_then(|builder| builder.kind::<Choose>())
        .and_then(|builder| builder.kind::<Planner>())
        .and_then(|builder| builder.kind::<Declarer>())
        .and_then(|builder| builder.kind::<toy::ScopeDeclaringByRun>())
        .expect("the kinds of this module have ids of their own")
}

/// As `builder`, in the debug mode.
fn debugged() -> Builder {
    builder().debug_mode()
}

/// A problem over one int unknown whose candidates are `values` in order.
fn ints(values: impl IntoIterator<Item = i64>, constraints: u64) -> toy::Problem {
    toy::problem(
        values.into_iter().map(|value| vec![Part::Int(value)]),
        constraints,
    )
}

/// An answer, rendered so that two cores' answers compare.
#[derive(Debug, Clone, PartialEq)]
enum Got {
    Int(i64),
    Solved(Vec<Part>),
    Absent,
    Failed(Failure),
    Pending(OutsideFailure),
}

fn got(answer: Answer<Erased>) -> Got {
    let value = match answer {
        Answer::Pending(failure) => return Got::Pending(failure),
        Answer::Final(Outcome::Absent) => return Got::Absent,
        Answer::Final(Outcome::Failure(failure)) => return Got::Failed(failure),
        Answer::Final(value) => value,
    };
    if let Outcome::Value(int) = value.clone().downcast::<i64>() {
        return Got::Int(*int);
    }
    match value.downcast::<Solution>() {
        Outcome::Value(solution) => Got::Solved(solution.0.clone()),
        other => panic!("an int or a solution, not {other:?}"),
    }
}

/// A solution of one int, `value`.
fn solved(value: i64) -> Got {
    Got::Solved(vec![Part::Int(value)])
}

/// What a request for `paths` is told on a fresh core built by `builder`,
/// on a snapshot of `inputs`, one per path in order.
fn fresh(builder: Builder, inputs: &[(InputKey, Input)], paths: &[&Path]) -> Vec<Got> {
    let mut core = builder.build();
    let snapshot = core.snapshot(inputs.iter().cloned());
    toy::answers_to(&mut core, &snapshot, paths)
        .into_iter()
        .map(got)
        .collect()
}

/// How S1's request stands when S2's is made.
#[derive(Debug, Clone, Copy)]
enum S1 {
    /// Still live: S2 inherits what it keeps.
    Live,
    /// Ended first: S2 inherits nothing, and finds what S1 filed in the
    /// store.
    Ended,
}

/// What a core's store holds when it is built.
#[derive(Debug, Clone, Copy)]
enum Stored {
    Nothing,
    /// What another core built alike filed answering the same request on
    /// S1, so that S1's view-openers are found by checking their records
    /// and none of their bodies runs.
    S1sAnswers,
}

/// A core built by `builder`, on a store holding what `stored` says, for
/// a request for `paths` on the snapshot of `inputs`.
fn built(
    builder: fn() -> Builder,
    stored: Stored,
    inputs: &[(InputKey, Input)],
    paths: &[&Path],
) -> Core {
    match stored {
        Stored::Nothing => builder().build(),
        Stored::S1sAnswers => {
            let mut first = builder().build();
            let snapshot = first.snapshot(inputs.iter().cloned());
            let (request, _) = toy::evaluate_to_idle(&mut first, &snapshot, paths);
            first.end(request);
            builder().on_store(first.into_store()).build()
        }
    }
}

/// What a request for `paths` on S2 is told, one per path in order, on a
/// core built by `builder` on an empty store that first answered `paths`
/// on S1, the snapshot of `inputs`; S2 is S1 with `changed` set. As
/// `across_an_edit_from`.
fn across_an_edit(
    builder: fn() -> Builder,
    inputs: &[(InputKey, Input)],
    changed: &[(InputKey, Input)],
    paths: &[&Path],
    s1: S1,
) -> Vec<Got> {
    across_an_edit_from(Stored::Nothing, builder, inputs, changed, paths, s1)
}

/// What a request for `paths` on S2 is told, one per path in order, on a
/// core built by `builder` on a store holding what `stored` says, that
/// first answered `paths` on S1, the snapshot of `inputs`; S2 is S1 with
/// `changed` set. Each turn leaves nothing running, no answer disagrees
/// with the debug mode's re-derivation where it is on, and S2's answers
/// are a fresh core's.
fn across_an_edit_from(
    stored: Stored,
    builder: fn() -> Builder,
    inputs: &[(InputKey, Input)],
    changed: &[(InputKey, Input)],
    paths: &[&Path],
    s1: S1,
) -> Vec<Got> {
    let mut core = built(builder, stored, inputs, paths);
    let first_snapshot = core.snapshot(inputs.iter().cloned());
    let (first, mut events) = toy::evaluate_to_idle(&mut core, &first_snapshot, paths);
    let first = match s1 {
        S1::Live => Some(first),
        S1::Ended => {
            core.end(first);
            None
        }
    };
    let second_snapshot = toy::edited(&first_snapshot, changed.iter().cloned());
    let (second, second_events) = toy::evaluate_to_idle(&mut core, &second_snapshot, paths);
    let told: Vec<Got> = paths
        .iter()
        .map(|path| got(toy::answer_at(&second_events, &second, path)))
        .collect();
    events.extend(second_events);
    core.end(second);
    if let Some(first) = first {
        core.end(first);
    }

    let disagreed: Vec<&Event> = events
        .iter()
        .filter(|event| matches!(event, Event::Disagreed { .. }))
        .collect();
    assert!(disagreed.is_empty(), "{stored:?}, {s1:?}: {disagreed:?}");
    let s2_inputs = toy::with_changed(inputs, changed);
    assert_eq!(
        told,
        fresh(builder(), &s2_inputs, paths),
        "{stored:?}, {s1:?}: S2's answers are a fresh core's"
    );
    told
}

/// R's members: a toy solve over u, trying 1 to 5, whose one constraint is
/// the sibling cell k = u + shift; u, a cell over the input "u0" (the
/// view-opener of inheritance.rs `not_inherited_here`).
fn solve_over_a_cell() -> Vec<(InputKey, Input)> {
    let mut inputs = vec![
        toy::named("u0", 0_i64),
        toy::named("shift", -3_i64),
        toy::named("problem", ints(1..=5, 1)),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            (
                "solve",
                toy::solve(
                    toy::input("problem"),
                    [toy::sibling(&["u"])],
                    [toy::sibling(&["k"])],
                ),
            ),
            ("u", toy::cell(&["u0"])),
            (
                "k",
                toy::cell_over([toy::sibling(&["u"]), toy::input("shift")]),
            ),
        ]),
    ));
    inputs
}

/// PRD 12.2, leaf ν: a solve kept on S1 comes across to S2, edited where
/// nothing it or its views read, and is confirmed with no work: nothing
/// is resolved, looked up or run.
#[test]
fn a_kept_solve_is_inherited_and_confirmed_without_work() {
    let paths = [toy::below("R", &["solve"]), toy::below("R", &["u"])];
    let kinds: Vec<KindId> = toy::TOY_KINDS.iter().map(|(kind, _)| *kind).collect();
    let (work, told) =
        toy::after_an_unrelated_edit(builder(), solve_over_a_cell(), &kinds, &paths, true);
    assert_eq!(
        (work.resolved, work.lookups, work.runs()),
        (0, 0, 0),
        "S2 confirms the kept solve with no work: {work:?}"
    );

    let mut s2_inputs = solve_over_a_cell();
    s2_inputs.push(toy::named("unrelated", 2_i64));
    let demanded: Vec<&Path> = paths.iter().collect();
    let told: Vec<Got> = told.into_iter().map(got).collect();
    assert_eq!(told, fresh(builder(), &s2_inputs, &demanded));
    assert_eq!(
        told,
        [solved(3), Got::Int(0)],
        "the first u with u - 3 >= 0"
    );
}

/// The inputs of root scope S, whose one member P plans `groups`, each a
/// name with its bounds [lo, hi], and of the problem each group's solve
/// tries: 0 to 10, under its two constraints.
fn planned(groups: &[(String, [i64; 2])]) -> Vec<(InputKey, Input)> {
    let names = Groups(groups.iter().map(|(name, _)| name.clone()).collect());
    let planner = groups.iter().fold(
        Declaration::new(Planner::ID).bind("groups", toy::input("S.groups")),
        |planner, (name, _)| {
            planner
                .bind(lo(name), toy::input(&lo(name)))
                .bind(hi(name), toy::input(&hi(name)))
        },
    );
    let mut inputs = vec![
        toy::named("S.groups", names),
        toy::named("problem", ints(0..=10, 2)),
    ];
    for (name, [low, high]) in groups {
        inputs.push(toy::named(&lo(name), *low));
        inputs.push(toy::named(&hi(name), *high));
    }
    inputs.extend(toy::root_scope("S", toy::members([("P", planner)])));
    inputs
}

/// The path of `step`, one of the members S's planner declares.
fn planned_at(step: &str) -> Path {
    toy::below("S", &["P", step])
}

/// The numbers of groups the growth model is asserted at. They stop short
/// of `toy::SIZES`: every view a group's solve opens files the planner
/// again, and filing it walks each step its result declares, so a fresh
/// evaluation of N groups takes time that grows as N squared, though no
/// counter shows it. Equal counters at three sizes show that S2's work
/// does not grow with N.
const GROUPS: [usize; 3] = [10, 100, 300];

/// The work for S2 when, of `count` groups each bounded by [0, 10], every
/// one demanded and S1's request live, the lower bound of the first, g0,
/// is raised to 1. Only g0's solve and the planner, which read that bound,
/// run, and the answers are a fresh core's: g0 is 1 and every other is 0.
fn one_group_edited(count: usize) -> Work {
    let groups: Vec<(String, [i64; 2])> =
        (0..count).map(|at| (format!("g{at}"), [0, 10])).collect();
    let inputs = planned(&groups);
    let changed = [toy::named(&lo("g0"), 1_i64)];
    let paths: Vec<Path> = groups.iter().map(|(name, _)| planned_at(name)).collect();
    let demanded: Vec<&Path> = paths.iter().collect();
    let counted = [Solve::ID, Planner::ID];

    let mut core = builder().build();
    let s1 = core.snapshot(inputs.iter().cloned());
    let (kept, _) = toy::evaluate_to_idle(&mut core, &s1, &demanded);
    let before = Work::of(&core, &counted);
    let s2 = toy::edited(&s1, changed.iter().cloned());
    let (request, events) = toy::evaluate_to_idle(&mut core, &s2, &demanded);
    let work = Work::of(&core, &counted).since(&before);
    let told = toy::told_i64(&events, &request, &paths);
    core.end(kept);
    core.end(request);

    assert_eq!(
        (work.runs_of(Solve::ID), work.runs_of(Planner::ID)),
        (1, 1),
        "at N = {count}, only g0's solve and the planner run: {work:?}"
    );
    let fresh = toy::fresh_i64(builder(), toy::with_changed(&inputs, &changed), &paths);
    assert_eq!(told, fresh, "at N = {count}");
    assert_eq!((told[0], told[count - 1]), (1, 0), "at N = {count}");
    work
}

/// The catalogue entry (leaf ν): a planner declares one solve per group,
/// so a group that fails blocks only its own unknown, and an edit to one
/// group's bound, with every group kept, costs work independent of the
/// number of groups (contract 11, G1's fourth case).
#[test]
fn independent_solve_groups_fail_and_resolve_independently() {
    let (a, a_solve, c) = (planned_at("a"), planned_at("a_solve"), planned_at("c"));
    let both = planned(&[("a".into(), [1, 5]), ("c".into(), [6, 5])]);
    let told = fresh(builder(), &both, &[&a, &a_solve, &c]);
    assert_eq!(told[0], Got::Int(1), "a is the first value in [1, 5]");
    assert_eq!(
        told[2],
        Got::Failed(Failure::BlockedBy {
            at: Ref::binding("solve")
        }),
        "no value meets c >= 6 and c <= 5, so c is blocked by its solve's failure"
    );
    let a_alone = planned(&[("a".into(), [1, 5])]);
    assert_eq!(
        told[..2],
        fresh(builder(), &a_alone, &[&a, &a_solve]),
        "c's failure affects nothing of a's"
    );

    let works: Vec<Work> = GROUPS.map(one_group_edited).into();
    assert_same_at_every_size(&GROUPS, &works, |work| work.lookups, "store lookups");
    assert_same_at_every_size(&GROUPS, &works, |work| work.touched, "entries touched");
    assert_same_at_every_size(&GROUPS, &works, |work| work.resolved, "paths resolved");
}

/// Cells c1 = x - 1, c2 = 8 - x and c = 10 - m, whose constants are the
/// snapshot inputs "c1.src", "c2.src" and "c.src"; m = if the input "flag"
/// then twice = x + x else 5; and a toy solve owning x, solved in x, that
/// tries 10, 9, 7, 6, 4, 3, 1 and 0 in order under c1, c2 and c.
fn routed(flag: bool) -> Vec<(InputKey, Input)> {
    let x = || toy::sibling(&["x"]);
    let [members, root] = toy::root_scope(
        "root",
        toy::members([
            (
                "solve",
                toy::solve(
                    toy::input("problem"),
                    [x()],
                    ["c1", "c2", "c"].map(|constraint| toy::sibling(&[constraint])),
                ),
            ),
            ("x", toy::solved_int(toy::sibling(&["solve"]), 0)),
            ("c1", toy::cell_over([x(), toy::input("c1.src")])),
            ("c2", formula_of(x(), -1, toy::input("c2.src"))),
            (
                "c",
                formula_of(toy::sibling(&["m"]), -1, toy::input("c.src")),
            ),
            ("twice", toy::cell_over([x(), x()])),
            (
                "m",
                choose(
                    toy::input("flag"),
                    toy::sibling(&["twice"]),
                    toy::constant(5),
                ),
            ),
        ]),
    );
    vec![
        members,
        root,
        toy::named("flag", flag),
        toy::named("c1.src", -1_i64),
        toy::named("c2.src", 8_i64),
        toy::named("c.src", 10_i64),
        toy::named("problem", ints([10, 9, 7, 6, 4, 3, 1, 0], 3)),
    ]
}

/// The catalogue entry (leaf ν; PRD 13.1 point 3): with the flag set, the
/// member m the solve's trials rested on comes to read x, the solve's own
/// unknown. Whether S2 inherits the kept solve or finds it in the store,
/// the solve's record does not hold, its body runs, and nothing waits on
/// a reader of its own unknown: no answer is "cycle", and the run ends.
#[test]
fn edit_that_routes_a_rested_on_member_through_the_unknown_is_a_miss_not_a_cycle() {
    let paths = ["solve", "x", "c", "m"].map(toy::member);
    let demanded: Vec<&Path> = paths.iter().collect();
    assert_eq!(
        fresh(debugged(), &routed(false), &demanded),
        [solved(7), Got::Int(7), Got::Int(5), Got::Int(5)],
        "S1: x is the first value in [1, 8], and m is 5"
    );
    let changed = [toy::named("flag", true)];
    for s1 in [S1::Live, S1::Ended] {
        let told = across_an_edit(debugged, &routed(false), &changed, &demanded, s1);
        assert_eq!(
            told,
            [solved(4), Got::Int(4), Got::Int(2), Got::Int(8)],
            "{s1:?}: x is the first value in [1, 5], m = 2x and c = 10 - m holds"
        );
        assert!(
            !told.contains(&Got::Failed(Failure::Cycle)),
            "{s1:?}: {told:?}"
        );
    }
}

/// Cells flag, m = if flag then x else the input "m.else", and c = 10 - m;
/// a toy solve over x, trying 1 to 5, solved in x, whose constraint is c
/// (rested_on.rs `else_literal`). Only m, read by the member c, reads
/// "m.else".
fn else_literal(otherwise: i64) -> Vec<(InputKey, Input)> {
    let [members, root] = toy::root_scope(
        "root",
        toy::members([
            (
                "solve",
                toy::solve(
                    toy::input("problem"),
                    [toy::sibling(&["x"])],
                    [toy::sibling(&["c"])],
                ),
            ),
            ("x", toy::solved_int(toy::sibling(&["solve"]), 0)),
            (
                "m",
                choose(
                    toy::input("flag"),
                    toy::sibling(&["x"]),
                    toy::input("m.else"),
                ),
            ),
            ("c", formula_of(toy::sibling(&["m"]), -1, toy::constant(10))),
        ]),
    );
    vec![
        members,
        root,
        toy::named("flag", false),
        toy::named("m.else", otherwise),
        toy::named("problem", ints(1..=5, 1)),
    ]
}

/// A kept solve is answered again after an edit to an input that only the
/// cone of a node its trials rested on read: m's else-literal, read by
/// m, which only the member c reads. With 15 no candidate holds.
#[test]
fn a_kept_solve_is_answered_again_after_an_edit_to_what_a_member_s_cone_read() {
    let paths = ["solve", "x"].map(toy::member);
    let demanded: Vec<&Path> = paths.iter().collect();
    let changed = [toy::named("m.else", 15_i64)];
    let told = across_an_edit(builder, &else_literal(5), &changed, &demanded, S1::Live);
    assert_eq!(
        told,
        [
            Got::Failed(Failure::OfKind {
                kind: Solve::ID,
                code: toy::NO_CANDIDATE_HOLDS
            }),
            Got::Failed(Failure::BlockedBy {
                at: Ref::binding("solve")
            }),
        ]
    );
}

/// Cell n over the input "n0" = 4, z = if the input "g" then 5 else n + 1,
/// and c = 3 - z; a toy solve tries n := 1 to 8 and answers the first for
/// which c holds (rested_on.rs `comes_to_depend`).
fn comes_to_depend(g: bool) -> Vec<(InputKey, Input)> {
    let [members, root] = toy::root_scope(
        "root",
        toy::members([
            (
                "solve",
                toy::solve(
                    toy::input("problem"),
                    [toy::sibling(&["n"])],
                    [toy::sibling(&["c"])],
                ),
            ),
            ("n", toy::cell(&["n0"])),
            (
                "n_plus_one",
                toy::cell_over([toy::sibling(&["n"]), toy::constant(1)]),
            ),
            (
                "z",
                choose(
                    toy::input("g"),
                    toy::constant(5),
                    toy::sibling(&["n_plus_one"]),
                ),
            ),
            ("c", formula_of(toy::sibling(&["z"]), -1, toy::constant(3))),
        ]),
    );
    vec![
        members,
        root,
        toy::named("n0", 4_i64),
        toy::named("g", g),
        toy::named("problem", ints(1..=8, 1)),
    ]
}

/// PRD 13.1 point 8: a member that keeps its content but comes to depend
/// on the trial. With g set, z is 5 under every trial and no candidate
/// holds; once g is cleared, z = n + 1 under each trial, and the kept
/// solve is not confirmed: it answers 1, the first n with 2 - n >= 0.
#[test]
fn a_kept_solve_is_answered_again_when_a_member_comes_to_depend_on_its_trial() {
    let solve = toy::member("solve");
    let changed = [toy::named("g", false)];
    let told = across_an_edit(
        builder,
        &comes_to_depend(true),
        &changed,
        &[&solve],
        S1::Live,
    );
    assert_eq!(told, [solved(1)]);
}

/// Root's members: the outer toy solve a owning n, trying 1 to 6, whose
/// one constraint is c = n + k - 7; and the inner toy solve s owning k,
/// trying 0 to 9, whose one constraint is d = k + the input "lo". s reads
/// only its problem before its view, so under a's trial it takes in
/// nothing of that trial and answers as at its path in the state a's view
/// was opened in. Only s's trials read "lo".
fn outer_over_a_deferring_inner(low: i64) -> Vec<(InputKey, Input)> {
    let [members, root] = toy::root_scope(
        "root",
        toy::members([
            (
                "a",
                toy::solve(
                    toy::input("a.problem"),
                    [toy::sibling(&["n"])],
                    [toy::sibling(&["c"])],
                ),
            ),
            ("n", toy::solved_int(toy::sibling(&["a"]), 0)),
            (
                "c",
                toy::cell_over([
                    toy::sibling(&["n"]),
                    toy::sibling(&["k"]),
                    toy::constant(-7),
                ]),
            ),
            (
                "s",
                toy::solve(
                    toy::input("s.problem"),
                    [toy::sibling(&["k"])],
                    [toy::sibling(&["d"])],
                ),
            ),
            ("k", toy::solved_int(toy::sibling(&["s"]), 0)),
            (
                "d",
                toy::cell_over([toy::sibling(&["k"]), toy::input("lo")]),
            ),
        ]),
    );
    vec![
        members,
        root,
        toy::named("lo", low),
        toy::named("a.problem", ints(1..=6, 1)),
        toy::named("s.problem", ints(0..=9, 1)),
    ]
}

/// A kept outer solve whose trials read an inner solve that defers to its
/// path in the state the outer view was opened in is answered again after
/// an edit only the inner solve's trials read: k goes from 2 to 4, so n
/// from 5 to 3.
#[test]
fn a_kept_outer_solve_is_answered_again_after_an_edit_only_a_deferring_inner_solve_read() {
    let paths = ["a", "n"].map(toy::member);
    let demanded: Vec<&Path> = paths.iter().collect();
    assert_eq!(
        fresh(builder(), &outer_over_a_deferring_inner(-2), &demanded),
        [solved(5), Got::Int(5)],
        "S1: k is 2, so n is the first value with n >= 5"
    );
    let changed = [toy::named("lo", -4_i64)];
    let told = across_an_edit(
        builder,
        &outer_over_a_deferring_inner(-2),
        &changed,
        &demanded,
        S1::Live,
    );
    assert_eq!(told, [solved(3), Got::Int(3)]);
}

/// Root "root", declared binding k to the input `source`, whose members
/// are a toy solve over u, trying 0 to 10, whose one constraint is the cell
/// u + k, k read through root's binding; and u, solved in u. Root's members
/// do not name the source, so its answer is the same whichever it binds.
fn root_binding_k(source: &str) -> Vec<(InputKey, Input)> {
    let members = toy::members([
        (
            "solve",
            toy::solve(
                toy::input("problem"),
                [toy::sibling(&["u"])],
                [toy::sibling(&["c"])],
            ),
        ),
        ("u", toy::solved_int(toy::sibling(&["solve"]), 0)),
        (
            "c",
            toy::cell_over([toy::sibling(&["u"]), Binding::Passed(Ref::binding("k"))]),
        ),
    ]);
    vec![
        toy::named("root.members", members),
        root_declared(source),
        toy::named("k1", -6_i64),
        toy::named("k2", -3_i64),
        toy::named("problem", ints(0..=10, 1)),
    ]
}

/// Root "root" as `root_binding_k` declares it.
fn root_declared(source: &str) -> (InputKey, Input) {
    toy::root(
        "root",
        toy::scope("root.members").bind("k", toy::input(source)),
    )
}

/// Found by the store-validity gate while leaf ν was built: a kept solve
/// whose trials read k through its root's binding is answered again once
/// the root binds k elsewhere, although the root's answer, its members,
/// is the same. A view reads the root's declaration as the solve's own
/// state holds it.
#[test]
fn a_kept_solve_is_answered_again_after_an_edit_to_the_declaration_of_a_root_its_trials_read_through()
 {
    let paths = ["solve", "u"].map(toy::member);
    let demanded: Vec<&Path> = paths.iter().collect();
    let changed = [root_declared("k2")];
    let told = across_an_edit(
        builder,
        &root_binding_k("k1"),
        &changed,
        &demanded,
        S1::Live,
    );
    assert_eq!(told, [solved(3), Got::Int(3)], "u + k2 >= 0 from u = 3");
}

/// The model of `a_kept_solve_is_inherited_and_confirmed_without_work`, on
/// a core whose store holds what another core filed answering it: S1 finds
/// the solve by checking its record, and runs no body. Kept, it comes
/// across to S2, edited where nothing it or its views read, and is
/// confirmed with no work.
#[test]
fn a_kept_solve_found_in_the_store_is_inherited_and_confirmed_without_work() {
    let paths = [toy::below("R", &["solve"]), toy::below("R", &["u"])];
    let demanded: Vec<&Path> = paths.iter().collect();
    let kinds: Vec<KindId> = toy::TOY_KINDS.iter().map(|(kind, _)| *kind).collect();
    let mut inputs = solve_over_a_cell();
    inputs.push(toy::named("unrelated", 1_i64));
    let mut core = built(builder, Stored::S1sAnswers, &inputs, &demanded);

    let s1 = core.snapshot(inputs.iter().cloned());
    let before = Work::of(&core, &kinds);
    let (first, _) = toy::evaluate_to_idle(&mut core, &s1, &demanded);
    let found = Work::of(&core, &kinds).since(&before);
    assert_eq!(
        found.runs(),
        0,
        "S1 finds every answer in the store: {found:?}"
    );

    let changed = [toy::named("unrelated", 2_i64)];
    let s2 = toy::edited(&s1, changed.iter().cloned());
    let before = Work::of(&core, &kinds);
    let (second, events) = toy::evaluate_to_idle(&mut core, &s2, &demanded);
    let work = Work::of(&core, &kinds).since(&before);
    let told: Vec<Got> = paths
        .iter()
        .map(|path| got(toy::answer_at(&events, &second, path)))
        .collect();
    core.end(first);
    core.end(second);

    assert_eq!(
        (work.resolved, work.lookups, work.runs()),
        (0, 0, 0),
        "S2 confirms the kept solve with no work: {work:?}"
    );
    let s2_inputs = toy::with_changed(&inputs, &changed);
    assert_eq!(told, fresh(builder(), &s2_inputs, &demanded));
}

/// The guards of a kept solve, each on a core whose store holds what
/// another core filed answering S1, so that S1's solve was found by
/// checking its record: an edit to an input only the cone of the member c
/// read, which is no member itself (m's else-literal); and a member that
/// comes to depend on the trial. Each solve is answered again as a fresh
/// core answers it.
#[test]
fn a_kept_solve_found_in_the_store_is_answered_again_where_what_its_trials_rested_on_changed() {
    let paths = ["solve", "x"].map(toy::member);
    let demanded: Vec<&Path> = paths.iter().collect();
    let changed = [toy::named("m.else", 15_i64)];
    let from = Stored::S1sAnswers;
    let told = across_an_edit_from(
        from,
        builder,
        &else_literal(5),
        &changed,
        &demanded,
        S1::Live,
    );
    assert_eq!(
        told[0],
        Got::Failed(Failure::OfKind {
            kind: Solve::ID,
            code: toy::NO_CANDIDATE_HOLDS
        }),
        "with 15 no candidate holds"
    );

    let solve = toy::member("solve");
    let changed = [toy::named("g", false)];
    let inputs = comes_to_depend(true);
    let told = across_an_edit_from(from, builder, &inputs, &changed, &[&solve], S1::Live);
    assert_eq!(told, [solved(1)], "c now depends on n under each trial");
}

/// How the node e above the solve declares the scope i that holds it.
#[derive(Debug, Clone, Copy)]
enum IDeclared {
    /// By its result: e is a `toy::ScopeDeclaringByRun`, whose members
    /// are i, so no run declared the way down to the solve.
    ByResult,
    /// By its run, beside c: e is a `Declarer`.
    ByRun,
}

/// Root's member e over the input "u", whose run declares the cell c = 2u,
/// and which declares the scope i as `declared` says. i's members: a toy
/// solve owning x, trying 0 to 10, solved in x, whose one constraint is
/// k = x + r - 10; and r, the cell over i's binding "c", which names e/c.
/// r reads nothing of the trial, so what the trials rested on holds r's
/// answer, and through it c's declaration, which e's run declared and e's
/// answer does not hold (the store-validity review's counter-case,
/// esc-10566-3).
fn under_a_run_declared_child(declared: IDeclared, u: i64) -> Vec<(InputKey, Input)> {
    let e = match declared {
        IDeclared::ByResult => toy::scope_declaring_by_run(toy::input("u"), "e.members"),
        IDeclared::ByRun => Declaration::new(Declarer::ID).bind("u", toy::input("u")),
    };
    let i = toy::scope("i.members").bind("c", toy::sibling(&["c"]));
    let [members, root] = toy::root_scope("root", toy::members([("e", e)]));
    let i_members = toy::members([
        (
            "solve",
            toy::solve(
                toy::input("problem"),
                [toy::sibling(&["x"])],
                [toy::sibling(&["k"])],
            ),
        ),
        ("x", toy::solved_int(toy::sibling(&["solve"]), 0)),
        ("r", toy::cell_over([Binding::Passed(Ref::binding("c"))])),
        (
            "k",
            toy::cell_over([
                toy::sibling(&["x"]),
                toy::sibling(&["r"]),
                toy::constant(-10),
            ]),
        ),
    ]);
    vec![
        members,
        root,
        toy::named("e.members", toy::members([("i", i)])),
        toy::named("i.members", i_members),
        toy::named("u", u),
        toy::named("problem", ints(0..=10, 1)),
    ]
}

/// What a request for `paths` on S2 is told, one per path in order, on a
/// core built by `builder` on an empty store that answered root's member
/// e alone on S1, the snapshot of `inputs`, and then `paths`, ending the
/// first request once the second was at rest, as the store-validity
/// inheriting walk's host does; S2 is S1 with `changed` set. So e's result
/// is filed before the solve's trials look e up under their views. S2's
/// answers are a fresh core's.
fn after_e_alone(
    inputs: &[(InputKey, Input)],
    changed: &[(InputKey, Input)],
    paths: &[&Path],
) -> Vec<Got> {
    let mut core = builder().build();
    let first_snapshot = core.snapshot(inputs.iter().cloned());
    let (e_alone, _) = toy::evaluate_to_idle(&mut core, &first_snapshot, &[&toy::member("e")]);
    let (first, _) = toy::evaluate_to_idle(&mut core, &first_snapshot, paths);
    core.end(e_alone);
    let second_snapshot = toy::edited(&first_snapshot, changed.iter().cloned());
    let (second, events) = toy::evaluate_to_idle(&mut core, &second_snapshot, paths);
    let told: Vec<Got> = paths
        .iter()
        .map(|path| got(toy::answer_at(&events, &second, path)))
        .collect();
    core.end(second);
    core.end(first);
    let s2_inputs = toy::with_changed(inputs, changed);
    assert_eq!(
        told,
        fresh(builder(), &s2_inputs, paths),
        "e answered first"
    );
    told
}

/// Leo's ruling on esc-10566-3 (2026-12-06), its second correction: a
/// kept solve under a node whose run declared a child its trials read is
/// answered again once that run declares the child otherwise, although
/// the node's answer stays the same. x is the first value with x + r >= 10,
/// r being 2u, or 0 where e declares no c. The edits: u from 2 to 3, c
/// declared otherwise; from 0 to 1, where e's result declares i, c newly
/// declared by e's run after the trials read it as absent; and from 2 to
/// 0, c no longer declared there. With i declared by e's result or by its
/// run; kept alone, or with e, which then comes across too; on an empty
/// store, or on one holding S1's answers, where S1 finds e and the solve in
/// the store and answers c only in the view the solve's record is checked
/// in; and with e answered alone first, so that the solve's trials find e
/// in the store under their views. Before the ruling's first correction,
/// each case with i declared by e's result and S1's request live answered
/// as on S1. With i declared by e's run, the review's own shape, every case
/// tried answered as a fresh core does: what the views read outside them
/// held the input u as well.
#[test]
fn a_kept_solve_is_answered_again_where_a_run_above_it_declares_a_child_its_trials_read_otherwise()
{
    let e = toy::member("e");
    let solve = toy::below("root", &["e", "i", "solve"]);
    let x = toy::below("root", &["e", "i", "x"]);
    let cases = [
        (IDeclared::ByResult, vec![&solve, &x]),
        (IDeclared::ByRun, vec![&solve, &x]),
        (IDeclared::ByRun, vec![&e, &solve, &x]),
    ];
    for (declared, paths) in cases {
        for (s1_u, s2_u, s2_x) in [(2_i64, 3_i64, 4), (0, 1, 8), (2, 0, 10)] {
            let inputs = under_a_run_declared_child(declared, s1_u);
            let changed = [toy::named("u", s2_u)];
            let expected: Vec<Got> = paths
                .iter()
                .map(|path| match path {
                    path if **path == e => Got::Int(0),
                    path if **path == solve => solved(s2_x),
                    _ => Got::Int(s2_x),
                })
                .collect();
            let case = format!("{declared:?}, u from {s1_u} to {s2_u}, {paths:?}");
            for stored in [Stored::Nothing, Stored::S1sAnswers] {
                for s1 in [S1::Live, S1::Ended] {
                    let told = across_an_edit_from(stored, builder, &inputs, &changed, &paths, s1);
                    assert_eq!(told, expected, "{case}, {stored:?}, {s1:?}");
                }
            }
            let told = after_e_alone(&inputs, &changed, &paths);
            assert_eq!(told, expected, "{case}, e answered first");
        }
    }
}
