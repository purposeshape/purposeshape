//! Builders the tests of a probe's trials share for small designs under
//! one root scope, r over the members input "r.m": the design itself, paths
//! and bindings by named steps, and the reference once it has answered a
//! probe.

use super::design::{
    Bind, Decl, Inputs, Key, ModelPath, Part, Start, Val, cell, collection, constant, declaration,
    declarer, index, input, inputs, int, members, named, passed, path, problem, root, scope, solve,
    solved_int, started_solve, step,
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
    let counts = |ints: &[i64]| problem(ints.iter().map(|int| vec![Part::Int(*int)]), 1);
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
    r(
        [
            ("solve", outer),
            ("len", solved_int(read(&["solve"]), 0)),
            ("elems", collection(read(&["len"]), input("elem"))),
            ("ck", cell([first_k, constant(int(-2))])),
        ],
        [
            (named("len.problem"), counts(&[3, 2, 1])),
            (named("elem"), declaration(element)),
            (named("elem.m"), element_members),
            (named("k.problem"), counts(&[0, 1, 2, 3])),
        ],
    )
}
