//! Builders the tests of a probe's trials share for small designs under
//! one root scope, r over the members input "r.m": the design itself, paths
//! and bindings by named steps, and the reference once it has answered a
//! probe.

use super::case::{HostEvent, Then};
use super::design::{
    Bind, Decl, Inputs, Key, ModelPath, Part, Start, ToyKind, Val, cell, collection, constant,
    decl, declaration, declarer, index, input, inputs, int, members, named, passed, path, probe,
    problem, root, scope, solve, solved_int, started_solve, step, warm_solve,
};
use super::reference::Reference;

/// The root scope r over "r.m" holding `held`, beside `others`.
pub fn r<'a>(
    held: impl IntoIterator<Item = (&'a str, Decl)>,
    others: impl IntoIterator<Item = (Key, Val)>,
) -> Inputs {
    let held = members(held.into_iter().map(|(name, decl)| (step(name), decl)));
    let mut all = inputs([(root("r"), declaration(scope("r.m"))), (named("r.m"), held)]);
    all.extend(others);
    all
}

/// The path `steps` down from r, each step named.
pub fn at(steps: &[&str]) -> ModelPath {
    path("r", steps.iter().map(|name| step(name)))
}

/// A problem of one int unknown trying `ints` in order, with one
/// constraint.
pub fn counts(ints: &[i64]) -> Val {
    problem(ints.iter().map(|int| vec![Part::Int(*int)]), 1)
}

/// One evaluation demanding r/solve, on snapshot `on`.
pub fn evaluate_solve(on: usize) -> HostEvent {
    HostEvent::Evaluate {
        on,
        paths: vec![at(&["solve"])],
        budget: None,
        then: Then::End,
    }
}

/// A binding to the place `steps` down from the declarer, each named.
pub fn read(steps: &[&str]) -> Bind {
    declarer(steps.iter().map(|name| step(name)))
}

/// The reference of `design` once it has answered the probe at `probe`.
pub fn probed(design: &Inputs, probe: &ModelPath) -> Reference {
    let mut reference = Reference::new(design.clone());
    reference.answer(probe).expect("the design is valid");
    reference
}

/// The len/k pattern, its outer solve started as `start`: the outer solve
/// over len tries 3, 2, 1; each element of a collection counting len holds
/// the cold solve "inner" of k, trying 0 to 3, constrained by
/// q = k + count - 4; the outer constraint ck = elems/[0]/k - 2 holds only
/// where the element's solve chose 2 or more, under len = 2 first.
pub fn len_k(start: Start) -> Inputs {
    len_k_beside(start, [], [])
}

/// `len_k(start)` with the members `held` in r beside its own, and the
/// inputs `others` beside its own.
pub fn len_k_beside<'a>(
    start: Start,
    held: impl IntoIterator<Item = (&'a str, Decl)>,
    others: impl IntoIterator<Item = (Key, Val)>,
) -> Inputs {
    let mut element = scope("elem.m");
    element
        .bindings
        .insert(String::from("count"), passed("count", []));
    let first_k = declarer([step("elems"), index(0), step("k")]);
    let element_members = members([
        (
            step("inner"),
            solve(input("k.problem"), [read(&["k"])], [read(&["q"])]),
        ),
        (step("k"), solved_int(read(&["inner"]), 0)),
        (
            step("q"),
            cell([read(&["k"]), passed("count", []), constant(int(-4))]),
        ),
    ]);
    let outer = started_solve(
        start,
        input("len.problem"),
        [read(&["len"])],
        [read(&["ck"])],
    );
    let own = [
        ("solve", outer),
        ("len", solved_int(read(&["solve"]), 0)),
        ("elems", collection(read(&["len"]), input("elem"))),
        ("ck", cell([first_k, constant(int(-2))])),
    ];
    let own_inputs = [
        (named("len.problem"), counts(&[3, 2, 1])),
        (named("elem"), declaration(element)),
        (named("elem.m"), element_members),
        (named("k.problem"), counts(&[0, 1, 2, 3])),
    ];
    r(
        own.into_iter().chain(held),
        own_inputs.into_iter().chain(others),
    )
}

/// Root scope r: the warm-started solve over n, trying 8 then 6, with the
/// one constraint k = n - 6; its trials meet no view-opener.
pub fn warm_solve_meeting_no_view_opener() -> Inputs {
    r(
        [
            (
                "solve",
                warm_solve(input("problem"), [read(&["n"])], [read(&["k"])]),
            ),
            ("n", solved_int(read(&["solve"]), 0)),
            ("k", cell([read(&["n"]), constant(int(-6))])),
        ],
        [(named("problem"), counts(&[8, 6]))],
    )
}

/// One candidate of the probe r/p: n, f and g/x.
pub fn candidate(n: Part, f: bool, x: i64) -> Vec<Part> {
    vec![n, Part::Flag(f), Part::Int(x)]
}

/// Root scope r: the unknowns n and f, cells over the probe p, which read
/// their opener; over_input, a cell over "i0" = 7; over_n, a cell over n
/// and the constant 10; list, a collection of n cells over the constant
/// 1; the guard g on f over "g.m", passing p as "opener", holding m, a cell
/// over the constant 3, the unknown x, a cell over the opener, and y, a
/// cell over x; w, a cell over f; and the probe p over n, f and g/x,
/// trying `candidates`, reading `constraints`.
pub fn on_trial(candidates: &[Vec<Part>], constraints: &[Bind]) -> Inputs {
    let g = decl(
        ToyKind::Guard,
        [
            ("condition", read(&["f"])),
            ("members", input("g.m")),
            ("opener", read(&["p"])),
        ],
    );
    let g_members = members([
        (step("m"), cell([constant(int(3))])),
        (step("x"), cell([passed("opener", [])])),
        (step("y"), cell([read(&["x"])])),
    ]);
    let unknowns = [read(&["n"]), read(&["f"]), read(&["g", "x"])];
    let held = members([
        (step("n"), cell([read(&["p"])])),
        (step("f"), cell([read(&["p"])])),
        (step("over_input"), cell([input("i0")])),
        (step("over_n"), cell([read(&["n"]), constant(int(10))])),
        (step("list"), collection(read(&["n"]), input("elem"))),
        (step("g"), g),
        (step("w"), cell([read(&["f"])])),
        (
            step("p"),
            probe(input("problem"), unknowns, constraints.iter().cloned()),
        ),
    ]);
    let count = u64::try_from(constraints.len()).expect("a few constraints");
    inputs([
        (root("r"), declaration(scope("r.m"))),
        (named("r.m"), held),
        (named("i0"), int(7)),
        (named("elem"), declaration(cell([constant(int(1))]))),
        (named("g.m"), g_members),
        (named("problem"), problem(candidates.to_vec(), count)),
    ])
}
