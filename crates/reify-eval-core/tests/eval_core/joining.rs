//! The same computation is not run twice at once (contract 10, fifth
//! bullet): a lookup that meets a run in flight whose reads so far have
//! the same contents as its own waits for that run, then resumes its own
//! lookup. So identical instances share their body runs whether they are
//! asked for one after another or together (G2).

use reify_eval_core::{
    Answer, Cx, Declaration, Hash128, Kind, KindId, Outcome, Path, Produced, Ref, Step, Wanted,
};

use crate::toy::{self, Cell, Collection, Contented, Scope, Solve};

fn final_int(value: i64) -> Answer<i64> {
    Answer::Final(Outcome::of(value))
}

/// How the instances' cells are asked for: each in a request of its own,
/// one after another, or all in one request.
#[derive(Clone, Copy)]
enum Asked {
    OneAfterAnother,
    Together,
}

/// The body runs of cells and of scopes when `n` equal instances, each a
/// scope of two cells the second of which reads the first, have their
/// second cells evaluated as `asked`. Each such cell answers 8.
fn runs_of_identical_instances(n: usize, asked: Asked) -> (u64, u64) {
    let mut core = toy::with_scope().build();
    let instance = toy::members([
        ("x", toy::cell(&["v"])),
        ("y", toy::cell_over([toy::sibling(&["x"]), toy::input("v")])),
    ]);
    let names: Vec<String> = (0..n).map(|index| format!("i{index}")).collect();
    let mut inputs = vec![toy::named("v", 4_i64), toy::named("instance", instance)];
    inputs.extend(toy::root_scope(
        "R",
        toy::members(
            names
                .iter()
                .map(|name| (name.as_str(), toy::scope("instance"))),
        ),
    ));
    let snapshot = core.snapshot(inputs);
    let ys: Vec<Path> = names
        .iter()
        .map(|name| toy::below("R", &[name, "y"]))
        .collect();
    let answers = match asked {
        Asked::OneAfterAnother => ys
            .iter()
            .map(|y| toy::answer_alone(&mut core, &snapshot, y))
            .collect(),
        Asked::Together => toy::answers_to(&mut core, &snapshot, &ys.iter().collect::<Vec<_>>()),
    };
    for answer in answers {
        assert_eq!(answer.downcast::<i64>(), final_int(8));
    }
    (
        core.counters().body_runs(Cell::ID),
        core.counters().body_runs(Scope::ID),
    )
}

#[test]
fn n_identical_instances_evaluated_one_after_another_cost_the_body_runs_of_one() {
    let one = runs_of_identical_instances(1, Asked::OneAfterAnother);
    assert_eq!(one, (2, 2));
    for n in [100, 1_000, 10_000] {
        assert_eq!(
            runs_of_identical_instances(n, Asked::OneAfterAnother),
            one,
            "N = {n}"
        );
    }
}

#[test]
fn n_identical_cells_demanded_together_cost_the_body_runs_of_one() {
    let one = runs_of_identical_instances(1, Asked::Together);
    assert_eq!(one, (2, 2));
    for n in [10, 100] {
        assert_eq!(
            runs_of_identical_instances(n, Asked::Together),
            one,
            "N = {n}"
        );
    }
}

/// Reads the i64 count at "count", then, in ONE read, the i64 at
/// "holes"/[i]/"area" for each i below it, and answers their sum: the
/// first outcome that is not a value is its answer.
struct Total;

impl Kind for Total {
    type Out = i64;
    const ID: KindId = KindId("joining.total");
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<i64> {
        let count = match cx.read::<i64>(&Ref::binding("count")).await {
            Outcome::Value(count) => u64::try_from(*count).unwrap_or(0),
            other => return Produced::Outcome(other),
        };
        let areas: Vec<Wanted> = (0..count)
            .map(|index| {
                let area = Ref::binding("holes")
                    .step(Step::index(index))
                    .step(Step::named("area"));
                Wanted::from(area)
            })
            .collect();
        let mut sum = 0;
        for read in cx.read_all::<i64>(&areas).await {
            match read {
                Outcome::Value(area) => sum += *area,
                other => return Produced::Outcome(other),
            }
        }
        Produced::Outcome(Outcome::of(sum))
    }

    fn content(out: &i64) -> Option<Hash128> {
        Some(out.content())
    }
}

/// What the first evaluation of `total` costs on a fresh core, `n` being
/// the count of the collection `holes` it folds over: each element a
/// scope with the cell `area` over the input a = 3. The body runs of the
/// fold, the collection, scopes (the root's and the elements') and cells,
/// then the paths resolved and the store lookups.
fn first_fold_over(n: i64) -> ([u64; 4], u64, u64) {
    let mut core = toy::with_structure()
        .kind::<Total>()
        .expect("the fold's id is its own")
        .build();
    let hole = toy::scope("hole.members");
    let total = Declaration::new(Total::ID)
        .bind("count", toy::input("n"))
        .bind("holes", toy::sibling(&["holes"]));
    let mut inputs = vec![
        toy::named("n", n),
        toy::named("a", 3_i64),
        toy::named("hole", hole),
        toy::named("hole.members", toy::members([("area", toy::cell(&["a"]))])),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members([
            (
                "holes",
                toy::collection(toy::input("n"), toy::input("hole")),
            ),
            ("total", total),
        ]),
    ));
    let snapshot = core.snapshot(inputs);
    let at = toy::below("R", &["total"]);
    let answer = toy::answer_alone(&mut core, &snapshot, &at);
    assert_eq!(answer.downcast::<i64>(), final_int(3 * n), "n = {n}");
    let counters = core.counters();
    let runs =
        [Total::ID, Collection::ID, Scope::ID, Cell::ID].map(|kind| counters.body_runs(kind));
    (runs, counters.paths_resolved(), counters.store_lookups())
}

#[test]
fn first_evaluation_of_a_fold_over_n_elements_runs_its_body_once() {
    let (_, resolved_100, lookups_100) = first_fold_over(100);
    for n in [100, 1_000, 10_000] {
        let (runs, _, _) = first_fold_over(n);
        assert_eq!(
            runs,
            [1, 1, 2, 1],
            "n = {n}: the fold, the collection, the root scope and one element, one area"
        );
    }
    let (_, resolved, lookups) = first_fold_over(10_000);
    assert!(
        resolved <= 100 * resolved_100,
        "paths resolved grow linearly: {resolved} at 10,000 against {resolved_100} at 100"
    );
    assert!(
        lookups <= 100 * lookups_100,
        "store lookups grow linearly: {lookups} at 10,000 against {lookups_100} at 100"
    );
}

/// N equal instances, each a scope holding a toy solve s over its unknown
/// u, tried 0, 1, … 10, under the constraint c0 = u - 3, with u the solved
/// part 0 of s. Every instance's u and c0 are asked for in one request,
/// and each u answers 3 and each c0 0. The body runs of the toy solve.
fn solve_runs_of_identical_instances(n: usize) -> u64 {
    let mut core = toy::with_solve().build();
    let instance = toy::members([
        ("u", toy::solved_int(toy::sibling(&["s"]), 0)),
        ("s", toy::solve_over(&["u"], &[&["c0"]])),
        (
            "c0",
            toy::cell_over([toy::sibling(&["u"]), toy::constant(-3)]),
        ),
    ]);
    let names: Vec<String> = (0..n).map(|index| format!("i{index}")).collect();
    let mut inputs = vec![
        toy::named("problem", toy::ints(0..=10, 1)),
        toy::named("instance", instance),
    ];
    inputs.extend(toy::root_scope(
        "R",
        toy::members(
            names
                .iter()
                .map(|name| (name.as_str(), toy::scope("instance"))),
        ),
    ));
    let snapshot = core.snapshot(inputs);
    let parts: Vec<(Path, i64)> = names
        .iter()
        .flat_map(|name| {
            [("u", 3), ("c0", 0)].map(|(part, value)| (toy::below("R", &[name, part]), value))
        })
        .collect();
    let paths: Vec<&Path> = parts.iter().map(|(path, _)| path).collect();
    let answers = toy::answers_to(&mut core, &snapshot, &paths);
    for ((path, value), answer) in parts.iter().zip(answers) {
        assert_eq!(answer.downcast::<i64>(), final_int(*value), "{path:?}");
    }
    core.counters().body_runs(Solve::ID)
}

#[test]
fn n_identical_solves_demanded_together_cost_the_body_runs_of_one() {
    let one = solve_runs_of_identical_instances(1);
    assert_eq!(one, 1);
    for n in [10, 50] {
        assert_eq!(solve_runs_of_identical_instances(n), one, "N = {n}");
    }
}
