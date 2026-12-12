//! Builders the tests of views inside views share: a probe outermost, over
//! a count whose element is a nested group of solves shaped as lambda's
//! (`nested_draws`), with fixed problems and offsets, and the paths of
//! interest in it. The group is also given alone, for designs that hold
//! it under r directly (`under_r`).
//!
//! The numbers make the outer solve's answer depend on what an element's
//! solve reads (the len/k pattern of #10893's nesting tests). The outer
//! solve S2 tries n2 = 3, 2, 1; an element's solve S3, counting n2, tries
//! m = 0 to 3 and holds where q = m + n2 - 4 is zero or more; S2's
//! constraint follow = m - 3 holds only where S3 chose 3, which it does
//! only under n2 = 1, so S2 answers 1. Worked out again with m held at 3,
//! follow holds under n2 = 3, and S2 would choose 3 instead.

use super::design::{
    Bind, Decl, Inputs, Key, ModelPath, Part, Val, cell, collection, constant, declaration,
    declarer, index, input, int, members, named, passed, probe, problem, scope, solve, solved_int,
    step,
};
use super::under_r::{at, r, read};

/// The members of the group, by name: the outer solve "solve" of n, its
/// solved part; "elems", a collection counting n whose elements each hold
/// the solve "inner" of m with q = m + count - 4; "d", a scope holding the
/// solve "inner" of k with c = k, which reads nothing of n; follow =
/// elems/[0]/m - 3 and defer = n + d/k - 1, the outer solve's constraints
/// in that order; and with `pair`, "pair", a scope holding the solves a
/// and b of au and bu, each constrained by a cell over the other's
/// unknown.
pub fn group_members(pair: bool) -> Vec<(&'static str, Decl)> {
    let constraints = [read(&["follow"]), read(&["defer"])];
    let mut held = vec![
        (
            "solve",
            solve(input("s2.problem"), [read(&["n"])], constraints),
        ),
        ("n", solved_int(read(&["solve"]), 0)),
        ("elems", collection(read(&["n"]), input("inner.elem"))),
        ("d", scope("d.m")),
        (
            "follow",
            cell([
                declarer([step("elems"), index(0), step("m")]),
                constant_int(-3),
            ]),
        ),
        (
            "defer",
            cell([read(&["n"]), read(&["d", "k"]), constant_int(-1)]),
        ),
    ];
    if pair {
        held.push(("pair", scope("pair.m")));
    }
    held
}

/// The inputs the group's members read.
pub fn group_inputs(pair: bool) -> Vec<(Key, Val)> {
    let mut element = scope("inner.m");
    element
        .bindings
        .insert(String::from("count"), passed("count", []));
    let mut needed = vec![
        (named("s2.problem"), counts(&[3, 2, 1], 2)),
        (named("inner.elem"), declaration(element)),
        (
            named("inner.m"),
            held_solve("m", "q", [passed("count", []), constant_int(-4)]),
        ),
        (named("inner.problem.m"), counts(&[0, 1, 2, 3], 1)),
        (named("d.m"), held_solve("k", "c", [])),
        (named("inner.problem.k"), counts(&[0, 1], 1)),
    ];
    if pair {
        let mut sides = Vec::new();
        for (own, other) in [("a", "bu"), ("b", "au")] {
            let unknown = format!("{own}u");
            let constraint = format!("k{own}");
            let problem = format!("{own}.problem");
            let over_other = cell([read(&[other]), constant_int(-2)]);
            let pair_solve = solve(input(&problem), [read(&[&unknown])], [read(&[&constraint])]);
            sides.extend([
                (step(own), pair_solve),
                (step(&unknown), solved_int(read(&[own]), 0)),
                (step(&constraint), over_other),
            ]);
            needed.push((named(&problem), counts(&[1, 2], 1)));
        }
        needed.push((named("pair.m"), members(sides)));
    }
    needed
}

/// The root scope r: the probe p over n, trying n = 1 and reading, in
/// order, elems/[0]/n, elems/[0]/elems/[0]/m, elems/[0]/d/k and, with
/// `pair`, elems/[0]/pair/au; n, a cell over p, which reads its opener;
/// and elems, a collection counting n whose element is a scope over the
/// group's members.
pub fn three_views(pair: bool) -> Inputs {
    let mut constraints = vec![
        in_group(&n2()),
        in_group(&m()),
        in_group(&k()),
    ];
    if pair {
        constraints.push(in_group(&au()));
    }
    let reads = u64::try_from(constraints.len()).expect("a handful of constraints");
    let mut others = vec![
        (named("problem"), counts(&[1], reads)),
        (named("group"), declaration(scope("group.m"))),
        (
            named("group.m"),
            members(
                group_members(pair)
                    .into_iter()
                    .map(|(name, decl)| (step(name), decl)),
            ),
        ),
    ];
    others.extend(group_inputs(pair));
    r(
        [
            ("p", probe(input("problem"), [read(&["n"])], constraints)),
            ("n", cell([read(&["p"])])),
            ("elems", collection(read(&["n"]), input("group"))),
        ],
        others,
    )
}

/// The probe, outermost.
pub fn p() -> ModelPath {
    at(&["p"])
}

/// The probe's unknown.
pub fn n() -> ModelPath {
    at(&["n"])
}

/// The group of the probe's first element.
fn group() -> ModelPath {
    at(&["elems"]).child(index(0))
}

/// The outer solve S2, of the group of the probe's first element.
pub fn s2() -> ModelPath {
    group().child(step("solve"))
}

/// S2's unknown, n2.
pub fn n2() -> ModelPath {
    group().child(step("n"))
}

/// The first element of the group's collection.
fn element() -> ModelPath {
    group().child(step("elems")).child(index(0))
}

/// The solve S3 of the first element of the group's collection.
pub fn s3() -> ModelPath {
    element().child(step("inner"))
}

/// S3's unknown, m.
pub fn m() -> ModelPath {
    element().child(step("m"))
}

/// S3's constraint, q.
pub fn q() -> ModelPath {
    element().child(step("q"))
}

/// The solve of the group's scope d, which reads nothing of n2.
pub fn d_solve() -> ModelPath {
    group().child(step("d")).child(step("inner"))
}

/// d's solve's unknown, k.
pub fn k() -> ModelPath {
    group().child(step("d")).child(step("k"))
}

/// S2's first constraint, follow.
pub fn follow() -> ModelPath {
    group().child(step("follow"))
}

/// S2's second constraint, defer.
pub fn defer() -> ModelPath {
    group().child(step("defer"))
}

/// The pair's member `name`: a, b, au, bu, ka or kb.
pub fn in_pair(name: &str) -> ModelPath {
    group().child(step("pair")).child(step(name))
}

/// The pair's solve a's unknown.
pub fn au() -> ModelPath {
    in_pair("au")
}

/// A binding, from r, to `place`, a path below r.
fn in_group(place: &ModelPath) -> Bind {
    declarer(place.steps.iter().cloned())
}

/// The members of a scope holding the solve "inner" of the int unknown
/// `unknown`, whose problem is at "inner.problem.<unknown>", constrained by
/// the cell `constraint` over the unknown and `more`.
fn held_solve<const N: usize>(
    unknown: &str,
    constraint: &str,
    more: [Bind; N],
) -> Val {
    let mut terms = vec![read(&[unknown])];
    terms.extend(more);
    let problem = format!("inner.problem.{unknown}");
    members([
        (
            step("inner"),
            solve(input(&problem), [read(&[unknown])], [read(&[constraint])]),
        ),
        (step(unknown), solved_int(read(&["inner"]), 0)),
        (step(constraint), cell(terms)),
    ])
}

/// A problem of one int unknown trying `ints` in order, with
/// `constraints` constraints.
fn counts(ints: &[i64], constraints: u64) -> Val {
    problem(ints.iter().map(|int| vec![Part::Int(*int)]), constraints)
}

/// A binding to the int `value`, held in the declaration itself.
fn constant_int(value: i64) -> Bind {
    constant(int(value))
}
