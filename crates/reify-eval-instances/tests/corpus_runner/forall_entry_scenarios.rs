//! A `forall` block over a keyed collection gives one verdict per entry, and
//! each counts for the unknowns that can reach that entry
//! (docs/prds/solve-on-the-core.md 5.3, "As built (#13237)"): a verdict on
//! another entry neither turns down a value of an unknown nor is waited for
//! by its solve. The block answers as its constraints written apart, one for
//! each entry, do.

use reify_core::PathStep;
use reify_eval_instances::{AnswerFailure, BlockedAt, HostAnswer, Settings, SolveFailure};
use reify_eval_solve::ReferenceCandidates;
use reify_ir::Value;

use crate::debug_mode::assert_quiet;
use crate::ordered_answers::{assert_in_both_orders, candidates, mm, satisfied, violated};
use crate::scenario_builders::{compiled, in_entry, path};
use crate::solving::{Solving, load, solve_host, solve_kinds};

const DEFINITIONS: &str = "structure def LeafD { param t : Length = 1mm }\n\
                           structure def LeafA { param t : Length = 1mm  param w : Length = auto \
                           }\n";

/// An unknown of its instance that its own lines hold between 5 and 8 mm.
const U: &str = "param u : Length = auto  constraint u >= 5mm  constraint u <= 8mm  maximize u";

/// A keyed collection whose entry "a" is given `u` and whose entry "b" is
/// given 9 mm.
const XS: &str = "sub xs : Keyed<LeafD> { \"a\" => { t = self.u }  \"b\" => { t = 9mm } }";

/// A sub whose unknown `w` fails: `w` is given from itself, a cycle.
const BAD: &str = "sub bad : LeafA { t = self.bad.w  constraint w <= t  maximize w }";

/// The lengths, in millimetres, every unknown is tried at.
const TRIED: [f64; 5] = [5.0, 6.0, 7.0, 8.0, 9.0];

fn source(written: &str) -> String {
    format!("{DEFINITIONS}{written}\n")
}

/// The candidates of each of `unknowns`, by path: [`TRIED`].
fn tried(unknowns: &[&str]) -> ReferenceCandidates {
    let values: Vec<Value> = TRIED.iter().copied().map(mm).collect();
    let lists: Vec<(&str, &[Value])> = unknowns.iter().map(|at| (*at, values.as_slice())).collect();
    candidates(&lists)
}

/// Asserts that what [`DEFINITIONS`] and `written`, which defines `Top`,
/// answer at each of `expected` is that, the unknowns at `unknowns` each tried
/// at [`TRIED`]; asked in order and in reverse, each on a fresh host.
fn assert_answers(written: &str, unknowns: &[&str], expected: &[(&str, HostAnswer)]) {
    // Shown where an assertion below fails: which source it is of.
    println!("{written}");
    assert_in_both_orders(
        &source(written),
        "Top",
        &solve_kinds(),
        Some(&tried(unknowns)),
        expected,
    );
}

fn millimetres(value: f64) -> HostAnswer {
    HostAnswer::Value(mm(value))
}

/// A block over a keyed collection one entry of which is given `u` holds `u`
/// by that entry's verdict alone. `u` is 7 mm, the greatest value that
/// verdict allows, and the verdict on the other entry, which no value of `u`
/// can change, is violated. So it is wherever the block stands: in the
/// instance's own body, in the braces of a sub over the collection of the
/// instance that wrote them, there beside an unknown of the sub's own, in
/// the braces of a sub over the sub's own collection, and in the body of an
/// instance below.
///
/// Reproduces followup:13156:forall-block-counts-per-element.
#[test]
fn a_verdict_on_one_entry_turns_down_no_value_of_an_unknown_given_to_another() {
    let mid = |own: &str| {
        format!(
            "structure def Mid {{ param p : Length = 1mm  sub ys : Keyed<LeafD> {{ \"a\" => {{ t \
             = self.p }}  \"b\" => {{ t = 9mm }} }}  {own} }}\n"
        )
    };
    for (written, block, own) in [
        (
            format!(
                "structure def Top {{ {U}  {XS}  forall e in self.xs: constraint e.t <= 7mm }}"
            ),
            "Top/constraint[2]",
            None,
        ),
        (
            format!(
                "structure def Top {{ {U}  {XS}  sub o : LeafD {{ forall e in self.xs: \
                 constraint e.t <= 7mm }} }}"
            ),
            "Top.o/braces/constraint[0]",
            None,
        ),
        (
            format!(
                "structure def Top {{ {U}  {XS}  sub o : LeafA {{ forall e in self.xs: \
                 constraint e.t <= 7mm  constraint w <= 9mm  maximize w }} }}"
            ),
            "Top.o/braces/constraint[0]",
            Some("Top.o.w"),
        ),
        (
            format!(
                "{}structure def Top {{ {U}  sub m : Mid {{ p = self.u  forall e in ys: \
                 constraint e.t <= 7mm }} }}",
                mid("")
            ),
            "Top.m/braces/constraint[0]",
            None,
        ),
        (
            format!(
                "{}structure def Top {{ {U}  sub m : Mid {{ p = self.u }} }}",
                mid("forall e in self.ys: constraint e.t <= 7mm")
            ),
            "Top.m/constraint[0]",
            None,
        ),
    ] {
        let [on_a, on_b] = ["a", "b"].map(|key| format!("{block}[\"{key}\"]"));
        let mut unknowns = vec!["Top.u"];
        let mut expected = vec![
            ("Top.u", millimetres(7.0)),
            (on_a.as_str(), satisfied()),
            (on_b.as_str(), violated()),
        ];
        if let Some(own) = own {
            unknowns.push(own);
            expected.push((own, millimetres(9.0)));
        }
        assert_answers(&written, &unknowns, &expected);
    }
}

/// A block in the braces of one entry, over the collection the entry is in,
/// holds that entry's own unknown by its verdict on that entry alone, where
/// the path the block reads comes back to the entry itself.
#[test]
fn a_block_in_an_entrys_braces_over_its_own_collection_holds_it_by_its_own_verdict() {
    let [a, b] = ["a", "b"].map(|key| format!("Top.xs[\"{key}\"].w"));
    let on = |key: &str| format!("Top.xs[\"a\"]/braces/constraint[0][\"{key}\"]");
    assert_answers(
        "structure def Top { sub xs : Keyed<LeafA> { \"a\" => { forall e in self.xs: constraint \
         e.w <= 7mm  maximize w }  \"b\" => { constraint w == 9mm } } }",
        &[&a, &b],
        &[
            (&a, millimetres(7.0)),
            (&b, millimetres(9.0)),
            (&on("a"), satisfied()),
            (&on("b"), violated()),
        ],
    );
}

/// A solve is given, before its first trial, only what an entry its unknown
/// reaches is given: `p`, which only the entry "b" reads, comes from `x`'s own
/// answer, so a solve of `x` that waited for it would wait for itself.
#[test]
fn a_solve_does_not_wait_for_what_only_another_entry_is_given() {
    assert_answers(
        "structure def Mid { param p : Length = 1mm  param x : Length = auto  constraint x >= 5mm  \
         maximize x  sub ys : Keyed<LeafD> { \"a\" => { t = self.x }  \"b\" => { t = self.p } }  \
         forall e in self.ys: constraint e.t <= 7mm }\n\
         structure def Top { sub m : Mid { p = self.o.t }  sub o : LeafD { t = self.m.x } }",
        &["Top.m.x"],
        &[("Top.m.x", millimetres(7.0))],
    );
}

/// What a block in the braces reads of the instance that wrote them is given
/// to the solves the block counts for and to no other: `z` reaches no entry,
/// and `o.t`, which the block reads, comes from `z`'s own answer. So `z` is
/// decided, and `x`, which waits for it, after it.
#[test]
fn a_braces_block_on_a_siblings_answer_makes_no_cycle_with_an_unknown_it_does_not_count_for() {
    assert_answers(
        "structure def Mid { param x : Length = auto  param z : Length = auto  constraint x >= \
         5mm  constraint z <= 8mm  maximize x  maximize z  sub ys : Keyed<LeafD> { \"a\" => { t = \
         self.x }  \"b\" => { t = 5mm } } }\n\
         structure def Top { sub m : Mid { forall e in ys: constraint e.t <= self.o.t }  sub o : \
         LeafD { t = self.m.z } }",
        &["Top.m.x", "Top.m.z"],
        &[("Top.m.x", millimetres(8.0)), ("Top.m.z", millimetres(8.0))],
    );
}

/// The verdict of the constraint at position 0 of the braces of a solve's
/// instance, a block, on the entry `key`.
fn on(key: &str) -> Vec<PathStep> {
    steps(&format!("Top/braces/constraint[0][\"{key}\"]"))
}

/// The typed steps of the place `at` below its root.
fn steps(at: &str) -> Vec<PathStep> {
    path(at).steps().to_vec()
}

/// The solve blocked at `by`, which its braces read of the instance that
/// wrote them, naming `constraints`.
fn blocked_at_writer(by: &str, constraints: Vec<Vec<PathStep>>) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::Blocked {
        by: BlockedAt::AtWriter(steps(by)),
        constraints,
    }))
}

/// A solve blocked by what a block in its braces reads names the verdict on
/// each entry that reads it, not the block: where one entry is given what
/// failed, the verdict on that entry; where the body reads it, each verdict
/// that counts for the solve's unknown or for no unknown, as it names
/// constraints written apart (#13245).
#[test]
fn a_blocked_solve_names_the_verdict_of_each_entry_that_reads_what_failed() {
    assert_answers(
        &given_what_failed(),
        &["Top.bad.w", "Top.other.w"],
        &[(
            "Top.other.w",
            blocked_at_writer("Top.xs[\"a\"].t", vec![on("a")]),
        )],
    );
    assert_answers(
        &format!(
            "structure def Two {{ param x : Length = auto  param z : Length = auto  constraint x \
             >= 5mm  constraint z >= 5mm  maximize x  maximize z  sub ys : Keyed<LeafD> {{ \"a\" \
             => {{ t = self.x }}  \"b\" => {{ t = self.z }}  \"c\" => {{ t = 5mm }} }} }}\n\
             structure def Top {{ {BAD}  sub m : Two {{ forall e in ys: constraint e.t <= \
             self.bad.w }} }}"
        ),
        &["Top.bad.w", "Top.m.x", "Top.m.z"],
        &[
            (
                "Top.m.x",
                blocked_at_writer("Top.bad.w", vec![on("a"), on("c")]),
            ),
            (
                "Top.m.z",
                blocked_at_writer("Top.bad.w", vec![on("b"), on("c")]),
            ),
        ],
    );
}

/// The verdict such a solve names is blocked where the solve is, at the cell
/// its entry is given; every other one is blocked at the solve's unknown.
#[test]
fn the_verdict_a_blocked_solve_names_is_blocked_where_the_solve_is() {
    let definitions = compiled(&source(&given_what_failed()));
    let expected = [
        ("Top.other/braces/constraint[0][\"a\"]", "Top.xs[\"a\"].t"),
        ("Top.other/braces/constraint[0][\"b\"]", "Top.other.w"),
        ("Top.other/braces/constraint[1]", "Top.other.w"),
    ];
    for reversed in [false, true] {
        let mut asked = expected.to_vec();
        if reversed {
            asked.reverse();
        }
        let mut host = solve_host();
        let loaded = load(
            &mut host,
            &definitions,
            &solve_kinds(),
            &[in_entry("Top")],
            &Settings::default(),
            &Solving::listing(tried(&["Top.bad.w", "Top.other.w"])),
        );
        for (at, place) in asked {
            let answer = host
                .answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"));
            assert!(
                matches!(answer, HostAnswer::Failed(_)),
                "`{at}` is blocked, not {answer:?}, reversed: {reversed}"
            );
            assert_eq!(
                host.blocked_by(&loaded, &path(at)),
                Ok(Some(vec![steps(place)])),
                "`{at}` is blocked at `{place}`, reversed: {reversed}"
            );
        }
        assert_quiet(&mut host);
    }
}

/// A `Top` whose `other` bounds its unknown by every entry of a keyed
/// collection, the entry "a" of which is given what failed.
fn given_what_failed() -> String {
    format!(
        "structure def Top {{ {BAD}  sub xs : Keyed<LeafD> {{ \"a\" => {{ t = self.bad.w }}  \
         \"b\" => {{ t = 9mm }} }}  sub other : LeafA {{ forall e in self.xs: constraint w <= e.t  \
         constraint w <= 7mm  maximize w }} }}"
    )
}
