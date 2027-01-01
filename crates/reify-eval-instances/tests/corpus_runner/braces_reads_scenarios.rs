//! What a solve makes of what the braces of a sub read, through `self`, of
//! the instance that wrote them (docs/prds/solve-on-the-core.md 5.3, #13156):
//! a member of that instance, or of another sub of it, named by its path. A
//! constraint and an objective that read it count for whatever can affect it,
//! and for nothing else; and the sub's own solve is given it before its
//! first trial, as it is given an argument (decision D6).

use reify_eval_instances::{AnswerFailure, DecisionAnswer, HostAnswer, ReasonAnswer};
use reify_ir::Value;

use crate::ordered_answers::{
    answers, assert_in_both_orders, candidates, mm, satisfied, violated,
};
use crate::solving::solve_kinds;

const DEFINITIONS: &str = "structure def LeafD { param t : Length = 1mm }\n\
                           structure def LeafW { param t : Length = 1mm  param w : Length = 1mm }\n\
                           structure def Two { param t : Length = 1mm  param v : Length = 9mm }\n\
                           structure def LeafA { param t : Length = 1mm  param w : Length = auto \
                           }\n\
                           structure def Box { param p : Length = 1mm  sub leaf : LeafD { t = \
                           self.p } }\n\
                           fn t_of(leaf : LeafD) -> Length { leaf.t }\n\
                           fn w_of(leaf : LeafA) -> Length { leaf.w }\n\
                           fn mk(v : Length) -> LeafW { LeafW(t: v, w: 8mm) }\n";

/// The lengths, in millimetres, every unknown is tried at unless a scenario
/// says otherwise.
const TRIED: &[f64] = &[5.0, 6.0, 7.0, 8.0, 9.0];

/// Asserts what [`DEFINITIONS`] and `written`, which defines `Top`, answer
/// with the reference trying each of `solved`, by path, at its lengths, each
/// of `expected` asked in order and in reverse on a fresh host.
fn assert_answers(written: &str, solved: &[(&str, &[f64])], expected: &[(&str, HostAnswer)]) {
    let tried: Vec<(&str, Vec<Value>)> = solved
        .iter()
        .map(|(at, tried)| (*at, tried.iter().copied().map(mm).collect()))
        .collect();
    let lists: Vec<(&str, &[Value])> = tried
        .iter()
        .map(|(at, values)| (*at, values.as_slice()))
        .collect();
    // Shown where an assertion below fails: which source it is of.
    println!("{written}");
    assert_in_both_orders(
        &format!("{DEFINITIONS}{written}\n"),
        "Top",
        &solve_kinds(),
        Some(&candidates(&lists)),
        expected,
    );
}

fn millimetres(value: f64) -> HostAnswer {
    HostAnswer::Value(mm(value))
}

/// A constraint in the braces of `other` that reads a member of its sibling
/// counts for the unknown the sibling is given, which stays within it: in the
/// writer's own terms, and one instance down, where the value comes from
/// above by name or by path.
#[test]
fn a_braces_constraint_on_a_siblings_member_holds_the_unknown_it_is_given() {
    let down = "sub other : LeafD { constraint self.leaf.t <= 6mm }";
    for (written, other) in [
        (
            format!(
                "structure def Top {{ param u : Length = auto  sub leaf : LeafD {{ t = self.u }}  \
                 {down}  maximize u }}"
            ),
            "Top.other",
        ),
        (
            format!(
                "structure def Mid {{ param p : Length = 1mm  sub leaf : LeafD {{ t = self.p }}  \
                 {down} }}\n\
                 structure def Top {{ param u : Length = auto  sub m : Mid {{ p = self.u }}  \
                 maximize u }}"
            ),
            "Top.m.other",
        ),
        (
            format!(
                "structure def Mid {{ sub leaf : LeafD  {down} }}\n\
                 structure def Top {{ param u : Length = auto  sub m : Mid {{ leaf.t = self.u }}  \
                 maximize u }}"
            ),
            "Top.m.other",
        ),
    ] {
        assert_answers(
            &written,
            &[("Top.u", TRIED)],
            &[
                ("Top.u", millimetres(6.0)),
                (&format!("{other}/braces/constraint[0]"), satisfied()),
            ],
        );
    }
}

/// A forall block reads every entry of its collection at the member it names:
/// it counts for the unknown any entry is given for that member, in the braces
/// of a sub and in the instance's own body alike.
#[test]
fn a_forall_block_over_a_keyed_collection_holds_the_unknown_an_entry_is_given() {
    let block = "forall e in self.xs: constraint e.t <= 7mm";
    for written in [format!("sub other : LeafD {{ {block} }}"), block.to_owned()] {
        assert_answers(
            &format!(
                "structure def Top {{ param u : Length = auto  sub xs : Keyed<LeafD> {{ \"a\" => \
                 {{ t = self.u }}  \"b\" => {{ t = 5mm }} }}  {written}  maximize u }}"
            ),
            &[("Top.u", TRIED)],
            &[("Top.u", millimetres(7.0))],
        );
    }
}

/// A constraint that reads another member of the sibling does not count for
/// the unknown (specification 5.3, "precise to a member of a written
/// instance"): it is violated whatever `u` is, and turns down no value of it.
#[test]
fn a_braces_constraint_on_another_member_of_the_sibling_does_not_bear() {
    assert_answers(
        "structure def Top { param u : Length = auto  constraint u <= 8mm  sub leaf : Two { t = \
         self.u }  sub other : LeafD { constraint self.leaf.v <= 6mm }  maximize u }",
        &[("Top.u", TRIED)],
        &[
            ("Top.u", millimetres(8.0)),
            ("Top.other/braces/constraint[0]", violated()),
        ],
    );
}

/// An objective in the braces of a sub that reads the sub's own unknown
/// beside a value of an outer trial: the sub's solve takes that value in
/// before its first trial, so it nests in the outer solve's, and both are
/// decided. The value is a sibling's member, a keyed sibling's, a name of the
/// writer given from above, or the writer's own unknown.
#[test]
fn a_braces_objective_nests_the_subs_own_solve_in_the_trials_of_what_it_reads() {
    let other =
        |read: &str| format!("sub other : LeafA {{ constraint w <= 9mm  maximize {read} * w }}");
    let top = |body: String| {
        format!("structure def Top {{ param u : Length = auto  constraint u <= 6mm  {body} }}")
    };
    for (written, w) in [
        (
            top(format!(
                "sub leaf : LeafD {{ t = self.u }}  {}",
                other("self.leaf.t")
            )),
            "Top.other.w",
        ),
        (
            top(format!(
                "sub xs : Keyed<LeafD> {{ \"a\" => {{ t = self.u }}  \"b\" => {{ }} }}  {}",
                other("self.xs[\"a\"].t")
            )),
            "Top.other.w",
        ),
        (
            format!(
                "structure def Mid {{ param p : Length = 1mm  {} }}\n{}",
                other("self.p"),
                top("sub m : Mid { p = self.u }".to_owned())
            ),
            "Top.m.other.w",
        ),
        (top(other("self.u")), "Top.other.w"),
    ] {
        assert_answers(
            &written,
            &[("Top.u", TRIED), (w, TRIED)],
            &[("Top.u", millimetres(6.0)), (w, millimetres(9.0))],
        );
    }
}

/// An objective in the braces of a sub that reads the writer's unknown alone
/// decides it.
#[test]
fn a_braces_objective_on_the_writers_unknown_alone_decides_it() {
    assert_answers(
        "structure def Top { param u : Length = auto  constraint u <= 6mm  sub other : LeafD { \
         maximize self.u } }",
        &[("Top.u", TRIED)],
        &[("Top.u", millimetres(6.0))],
    );
}

/// A sub that both an argument and a read of its braces come to ties them
/// only where one line of it meets both. Here `p` is given from the answer of
/// `x` itself, and no line reads both, so `x`'s solve does not take `p` in
/// and wait for itself: `other` is given `p` while its objective reads `x`;
/// and `other` is given `x` and `y` while its objective reads `p` and `y`.
#[test]
fn a_sub_two_values_come_to_apart_makes_no_cycle() {
    assert_answers(
        "structure def Mid { param p : Length = 1mm  param x : Length = auto  constraint x <= \
         7mm  sub other : LeafW { t = self.p  maximize self.x } }\n\
         structure def Top { sub m : Mid { p = self.m.x } }",
        &[("Top.m.x", TRIED)],
        &[("Top.m.x", millimetres(7.0))],
    );
    assert_answers(
        "structure def Mid { param p : Length = 1mm  param x : Length = auto  constraint x >= \
         6mm  constraint x <= 8mm  param y : Length = auto  sub other : LeafW { w = self.x  t = \
         self.y  maximize self.p * t } }\n\
         structure def Top { sub m : Mid { p = self.m.x } }",
        &[("Top.m.x", TRIED), ("Top.m.y", TRIED)],
        &[("Top.m.x", millimetres(7.0)), ("Top.m.y", millimetres(9.0))],
    );
}

/// A value that depends on the sub's own unknown is a cycle for that unknown,
/// however it comes to the sub's solve: as an argument, as a name of the
/// writer a braces constraint reads, or as one a braces objective reads.
/// "Everything a sub's solve is given, arguments and the writer's names
/// alike, is read before its first trial" (ruled 2026-12-08; decision D6).
/// An instance read as a value holds every parameter of it, and a keyed
/// collection's count reads the value of each entry, so one parameter given
/// from the sub's own answer makes the read depend on it, whichever parameter
/// the line goes on to use; the same value written as an argument does too.
#[test]
fn a_value_that_depends_on_the_subs_own_answer_is_a_cycle_however_it_is_read() {
    for body in [
        "sub other : LeafA { t = self.other.w + 1mm  minimize t * w }",
        "let q = self.other.w + 1mm  sub other : LeafA { constraint w <= self.q  minimize w }",
        "let q = self.other.w + 1mm  sub other : LeafA { minimize self.q * w }",
        "sub leaf : LeafA { t = self.other.w  w = 5mm }  sub other : LeafA { constraint w >= \
         w_of(self.leaf)  minimize w }",
        "sub xs : Keyed<LeafD> { \"a\" => { t = self.other.w } }  sub other : LeafA { constraint w \
         <= self.xs.count * 7mm  maximize w }",
    ] {
        assert_answers(
            &format!("structure def Top {{ {body} }}"),
            &[("Top.other.w", TRIED)],
            &[("Top.other.w", HostAnswer::Failed(AnswerFailure::Cycle))],
        );
    }
}

/// Two unknowns of one instance that meet only in a term of an objective
/// written in a sub's braces are one group, decided together: each as near the
/// other as its own bound lets it be. The term reads them through `self`, or
/// as the arguments the sub is given for them.
#[test]
fn two_unknowns_that_meet_only_in_a_braces_objective_are_decided_together() {
    for other in [
        "sub other : LeafD { minimize abs(self.u - self.x) }",
        "sub other : LeafW { t = self.u  w = self.x  minimize abs(t - w) }",
    ] {
        assert_answers(
            &format!(
                "structure def Top {{ let u : Length = auto  constraint u <= 6mm  let x : Length \
                 = auto  constraint x >= 7mm  {other} }}"
            ),
            &[("Top.u", TRIED), ("Top.x", TRIED)],
            &[("Top.u", millimetres(6.0)), ("Top.x", millimetres(7.0))],
        );
    }
}

/// An objective in braces that reaches an unknown only through the answer of
/// another solve does not read it directly (specification 1, "Reads
/// directly"), so the default still chooses that unknown (2.2, "Third"): the
/// middle of what `u` may be, 7 mm. `a`'s `k`, which the objective reads as
/// `self.a.k` or through a `let` of the writer, is 0 mm whatever `len` is.
/// One that reads `u` itself, or through a `let`, ranks it: 6 mm.
#[test]
fn a_braces_objective_on_another_solves_answer_leaves_the_unknown_to_the_default() {
    for (body, u) in [
        ("sub f : LeafD { minimize self.a.k }", 7.0),
        (
            "let q = self.a.k + 1mm  sub f : LeafD { minimize self.q }",
            7.0,
        ),
        ("sub f : LeafD { minimize self.u }", 6.0),
        (
            "let q = self.u + 1mm  sub f : LeafD { minimize self.q }",
            6.0,
        ),
    ] {
        assert_answers(
            &format!(
                "structure def Beam {{ param len : Length  param k : Length = auto  constraint k \
                 >= 0mm  constraint k <= len  minimize k }}\n\
                 structure def Top {{ param u : Length = auto  constraint u >= 6mm  constraint \
                 u <= 8mm  sub a : Beam {{ len = self.u }}  {body} }}"
            ),
            &[("Top.u", TRIED), ("Top.a.k", &[0.0, 5.0])],
            &[("Top.u", millimetres(u)), ("Top.a.k", millimetres(0.0))],
        );
    }
}

/// An objective in braces under a guard that reads the owner's unknown: the
/// unknown can affect the guard, so the guard is not read before the first
/// trial, where it would wait on the solve itself. The guard reads the
/// unknown, or a member of a sibling that is given it.
#[test]
fn a_braces_objective_under_a_guard_on_the_unknown_it_ranks_decides_it() {
    for body in [
        "sub other : LeafD { maximize self.u where self.u > 5mm }",
        "sub b : On { on = self.u > 5mm }  sub other : LeafD { maximize self.u where self.b.on }",
    ] {
        assert_answers(
            &format!(
                "structure def On {{ param on : Bool = false }}\n\
                 structure def Top {{ param u : Length = auto  constraint u <= 6mm  {body} }}"
            ),
            &[("Top.u", TRIED)],
            &[("Top.u", millimetres(6.0))],
        );
    }
}

/// The same where the objective ranks another unknown of the group, an `auto`
/// the braces give (the model of #13187): `u` is 7 mm, the one length that
/// fits, and `x`, which the guarded objective ranks, the least tried. The
/// guard reads `u` itself or through a `let`, on a sub and on a keyed entry.
#[test]
fn a_braces_objective_under_a_guard_on_another_unknown_of_its_group_decides_both() {
    for guard in ["self.u > 5mm", "self.big"] {
        for (sub, of, x) in [
            (
                format!("sub m : L2 {{ x = auto  minimize x where {guard} }}"),
                "self.m.x",
                "Top/auto[m.x]",
            ),
            (
                format!(
                    "sub ms : Keyed<L2> {{ \"a\" => {{ x = auto  minimize x where {guard} }} }}"
                ),
                "self.ms[\"a\"].x",
                "Top/auto[ms[\"a\"].x]",
            ),
        ] {
            assert_answers(
                &format!(
                    "structure def L2 {{ param t : Length = 1mm  param x : Length = 2mm  \
                     constraint t <= x }}\n\
                     structure def Top {{ let u : Length = auto  constraint u >= 6mm  constraint \
                     u <= 9mm  let big : Bool = u > 5mm  {sub}  constraint {of} <= self.u }}"
                ),
                &[("Top.u", &[4.0, 7.0]), (x, &[4.0, 7.0])],
                &[("Top.u", millimetres(7.0)), (x, millimetres(4.0))],
            );
        }
    }
}

/// `body`, written in `Top` with the unknown `u` for `GIVEN`; and written in
/// a `Mid` that `Top` gives `u` as `p`, with `p` for it. Each with the path of
/// the instance that holds it. `u` is 6 mm unless a line of `body` says less.
fn here_and_one_down(body: &str) -> [(String, &'static str); 2] {
    let top = |written: &str| {
        format!(
            "structure def Top {{ param u : Length = auto  constraint u <= 6mm  maximize u  \
             {written} }}"
        )
    };
    [
        (top(&body.replace("GIVEN", "self.u")), "Top"),
        (
            format!(
                "structure def Mid {{ param p : Length = 1mm  {} }}\n{}",
                body.replace("GIVEN", "self.p"),
                top("sub m : Mid { p = self.u }")
            ),
            "Top.m",
        ),
    ]
}

/// A line in the braces of a sub with an unknown of its own reads another
/// sub's instance, or a collection's entries, in whatever way: the sub's
/// solve nests in the trials of the unknown they are given, and both are
/// decided. A forall block reads each entry, at the member it names; a
/// function is given the instance as a value, and so is what counts a
/// collection.
#[test]
fn a_subs_own_solve_nests_in_the_trials_of_whatever_its_braces_read() {
    let leaf = "sub leaf : LeafD { t = GIVEN }";
    let xs = "sub xs : Keyed<LeafD> { \"a\" => { t = GIVEN } }";
    for (read, line, w) in [
        (
            xs,
            "forall e in self.xs: constraint w <= e.t  maximize w",
            6.0,
        ),
        (
            "sub xs : Keyed<LeafD> { \"a\" => { t = GIVEN }  \"b\" => { t = 7mm } }",
            "forall e in self.xs: constraint w <= e.t  maximize w",
            6.0,
        ),
        (
            "sub xs : Keyed<Box> { \"a\" => { p = GIVEN } }",
            "forall e in self.xs: constraint w <= e.leaf.t  maximize w",
            6.0,
        ),
        (
            "sub leaf : LeafD { t = GIVEN }  sub xs : Keyed<LeafD> { \"a\" => { t = 6mm } }",
            "forall e in self.xs: constraint w <= e.t + self.leaf.t - 6mm  maximize w",
            6.0,
        ),
        (
            leaf,
            "forall k in 1..3: constraint w <= self.leaf.t * k  maximize w",
            6.0,
        ),
        (
            xs,
            "forall e in self.xs: constraint w <= t_of(e)  maximize w",
            6.0,
        ),
        (leaf, "constraint w <= t_of(self.leaf)  maximize w", 6.0),
        (
            leaf,
            "constraint w <= 7mm  maximize t_of(self.leaf) * w",
            7.0,
        ),
        (xs, "constraint w <= t_of(self.xs[\"a\"])  maximize w", 6.0),
        (xs, "constraint w <= self.xs.count * 7mm  maximize w", 7.0),
        (xs, "constraint w <= 7mm  maximize self.xs.count * w", 7.0),
    ] {
        for (written, holder) in
            here_and_one_down(&format!("{read}  sub other : LeafA {{ {line} }}"))
        {
            let other = format!("{holder}.other.w");
            assert_answers(
                &written,
                &[("Top.u", TRIED), (&other, TRIED)],
                &[("Top.u", millimetres(6.0)), (&other, millimetres(w))],
            );
        }
    }
}

/// A forall block reads of each entry the member it names, and no other: what
/// another member of an entry is given does not bear on the block. An unknown
/// given there keeps its value beside a violated block, in a sub's braces and
/// in the instance's own body; and a sub's solve does not wait on itself for
/// one that depends on its own answer.
#[test]
fn a_forall_block_reads_each_entry_at_the_member_it_names() {
    let block = "forall e in self.xs: constraint e.v <= 6mm";
    for (written, block) in [
        (
            format!("sub other : LeafD {{ {block} }}"),
            "Top.other/braces/constraint[0][\"a\"]",
        ),
        (block.to_owned(), "Top/constraint[1][\"a\"]"),
    ] {
        assert_answers(
            &format!(
                "structure def Top {{ param u : Length = auto  constraint u <= 8mm  maximize u  \
                 sub xs : Keyed<Two> {{ \"a\" => {{ t = self.u }} }}  {written} }}"
            ),
            &[("Top.u", TRIED)],
            &[("Top.u", millimetres(8.0)), (block, violated())],
        );
    }
    assert_answers(
        "structure def Top { param u : Length = auto  constraint u <= 6mm  maximize u  sub xs : \
         Keyed<LeafW> { \"a\" => { t = self.u  w = self.other.w } }  sub other : LeafA { forall e \
         in self.xs: constraint w <= e.t  maximize w } }",
        &[("Top.u", TRIED), ("Top.other.w", TRIED)],
        &[
            ("Top.u", millimetres(6.0)),
            ("Top.other.w", millimetres(6.0)),
        ],
    );
}

/// A line in braces that reads another sub as a value, a function's argument,
/// counts for the unknown that sub is given, which stays within it: the
/// value is what the sub is given. So does one that reads an entry of a
/// collection so, by its key or as a forall block's element, in a sub's braces
/// and in the instance's own body.
#[test]
fn a_line_on_an_instance_as_a_value_holds_the_unknown_it_is_given() {
    let leaf = "sub leaf : LeafD { t = GIVEN }";
    let xs = "sub xs : Keyed<LeafD> { \"a\" => { t = GIVEN }  \"b\" => { t = 5mm } }";
    for body in [
        format!("{leaf}  sub other : LeafD {{ constraint t_of(self.leaf) <= 5mm }}"),
        format!("{xs}  sub other : LeafD {{ constraint t_of(self.xs[\"a\"]) <= 5mm }}"),
        format!("{xs}  sub other : LeafD {{ forall e in self.xs: constraint t_of(e) <= 5mm }}"),
        format!("{xs}  forall e in self.xs: constraint t_of(e) <= 5mm"),
    ] {
        for (written, _) in here_and_one_down(&body) {
            assert_answers(
                &written,
                &[("Top.u", TRIED)],
                &[("Top.u", millimetres(5.0))],
            );
        }
    }
}

/// The value of an instance holds its parameters, the answer of another solve
/// among them, and what it was handed by path; and a structural query reads
/// whatever is inside the instance it is asked of. A sub's own solve nests in
/// the trials of an unknown that reaches it only so.
#[test]
fn a_subs_own_solve_nests_in_the_trials_that_reach_it_through_a_value_or_a_query() {
    let top = |body: &str| {
        format!(
            "structure def Top {{ param u : Length = auto  constraint u <= 6mm  maximize u  {body} \
             }}"
        )
    };
    let mid = |body: &str, given: &str| {
        format!(
            "structure def Mid {{ {body} }}\n{}",
            top(&format!("sub m : Mid {{ {given} }}"))
        )
    };
    let other = |line: &str| format!("sub other : LeafA {{ {line}  maximize w }}");
    for (written, solved, w) in [
        (
            top(&format!(
                "sub leaf : LeafA {{ t = self.u  constraint w <= t  maximize w }}  {}",
                other("constraint w <= w_of(self.leaf)")
            )),
            vec!["Top.leaf.w", "Top.other.w"],
            6.0,
        ),
        (
            top(&format!(
                "sub leaf : LeafA {{ constraint w <= self.u  maximize w }}  {}",
                other("constraint w <= w_of(self.leaf)")
            )),
            vec!["Top.leaf.w", "Top.other.w"],
            6.0,
        ),
        (
            mid(
                &format!(
                    "sub box : Box  {}",
                    other("constraint w <= t_of(self.box.leaf)")
                ),
                "box.leaf.t = self.u",
            ),
            vec!["Top.m.other.w"],
            6.0,
        ),
        (
            top(&format!(
                "sub box : Box {{ p = self.u }}  {}",
                other("constraint w <= self.box.children.count * 7mm")
            )),
            vec!["Top.other.w"],
            7.0,
        ),
        (
            mid(
                &format!(
                    "sub leaf : LeafD  {}",
                    other("constraint w <= self.children.count * 9mm")
                ),
                "leaf.t = self.u",
            ),
            vec!["Top.m.other.w"],
            9.0,
        ),
    ] {
        let lists: Vec<(&str, &[f64])> = [("Top.u", TRIED)]
            .into_iter()
            .chain(solved.iter().map(|at| (*at, TRIED)))
            .collect();
        let expected: Vec<(&str, HostAnswer)> = [("Top.u", millimetres(6.0))]
            .into_iter()
            .chain(solved.iter().map(|at| (*at, millimetres(w))))
            .collect();
        assert_answers(&written, &lists, &expected);
    }
}

/// The value of an instance holds nothing else of it: an unknown that reaches
/// only a `let` of the sub does not reach what reads the sub as a value.
#[test]
fn a_line_on_an_instance_as_a_value_reads_its_parameters_alone() {
    assert_answers(
        "structure def Slack { param p : Length = 1mm  pub let x : Length = auto }\n\
         fn p_of(slack : Slack) -> Length { slack.p }\n\
         structure def Top { param u : Length = auto  constraint u <= 6mm  maximize u  sub slack : \
         Slack { constraint x <= self.u  maximize x }  sub other : LeafA { constraint w <= \
         p_of(self.slack) + 6mm  maximize w } }",
        &[
            ("Top.u", TRIED),
            ("Top.slack.x", TRIED),
            ("Top.other.w", TRIED),
        ],
        &[
            ("Top.u", millimetres(6.0)),
            ("Top.slack.x", millimetres(6.0)),
            ("Top.other.w", millimetres(7.0)),
        ],
    );
}

/// What one instance is handed by path is in the value of that instance alone.
/// `m` is handed nothing, so whether its `leaf` is there is no part of its
/// value: `u`, which bounds the `x` that decides that, stays free of the line
/// on the value, violated whatever `u` is. So it does where another instance
/// of the definition is handed `leaf.t`, beside `m` or in another definition.
#[test]
fn what_one_instance_is_handed_does_not_bear_on_the_value_of_another() {
    let handed = "sub h : Mid { leaf.t = 2mm  constraint x >= 7mm  minimize x }";
    let far = format!("structure def Far {{ {handed} }}");
    for (definitions, beside) in [("", ""), ("", handed), (&far, "sub far : Far")] {
        for (line, constraint) in [
            (
                "sub other : LeafD { constraint q_of(self.m) <= 6mm }",
                "Top.other/braces/constraint[0]",
            ),
            ("constraint q_of(self.m) <= 6mm", "Top/constraint[1]"),
        ] {
            assert_answers(
                &format!(
                    "structure def Mid {{ param q : Length = 9mm  pub let x : Length = auto  sub \
                     leaf : LeafD where x > 5mm }}\n\
                     fn q_of(m : Mid) -> Length {{ m.q }}\n{definitions}\n\
                     structure def Top {{ param u : Length = auto  constraint u <= 8mm  maximize u  \
                     sub m : Mid {{ constraint x <= self.u  maximize x }}  {beside}  {line} }}"
                ),
                &[("Top.u", TRIED), ("Top.m.x", TRIED)],
                &[
                    ("Top.u", millimetres(8.0)),
                    ("Top.m.x", millimetres(8.0)),
                    (constraint, violated()),
                ],
            );
        }
    }
}

/// A read in a sub's braces that comes back to that sub through its writer is
/// a read of its own: `self.other.w` in the braces of `other` is its `w`. So
/// it bears on the sub's unknown as the bare name does, and is not given to the
/// sub's solve before its first trial, where it would wait for its own answer.
/// The read names the sub or the keyed entry, or takes it as a value; or it
/// takes in the entry among all of its collection's, as a forall block's and a
/// count do.
#[test]
fn a_braces_read_that_comes_back_to_the_sub_bears_on_its_own_unknown() {
    let sub = |line: &str| {
        (
            format!("structure def Top {{ sub other : LeafA {{ {line} }} }}"),
            "Top.other.w",
        )
    };
    let entry = |line: &str| {
        (
            format!(
                "structure def Top {{ sub xs : Keyed<LeafA> {{ \"a\" => {{ {line} }}  \"b\" => {{ w = \
                 7mm }} }} }}"
            ),
            "Top.xs[\"a\"].w",
        )
    };
    for ((written, at), w) in [
        (sub("constraint w >= 7mm  minimize self.other.w"), 7.0),
        (sub("constraint self.other.w >= 7mm  minimize w"), 7.0),
        (sub("constraint w_of(self.other) >= 7mm  minimize w"), 7.0),
        (entry("constraint w >= 7mm  minimize self.xs[\"a\"].w"), 7.0),
        (entry("constraint self.xs[\"a\"].w >= 7mm  minimize w"), 7.0),
        (
            entry("forall e in self.xs: constraint w <= e.w  maximize w"),
            7.0,
        ),
        (
            entry("constraint w <= self.xs.count * 4mm  maximize w"),
            8.0,
        ),
    ] {
        assert_answers(&written, &[(at, TRIED)], &[(at, millimetres(w))]);
    }
}

/// The unknowns `u`, within 5 and 8 mm, and `x`, within 5 and 9 mm, each as
/// long as it can be: what nothing else bears on decides 8 and 9 mm.
const U_AND_X: &str = "param u : Length = auto  constraint u >= 5mm  constraint u <= 8mm  \
                       maximize u  param x : Length = auto  constraint x >= 5mm  constraint x <= \
                       9mm  maximize x";

/// Asserts that `u` and `x` ([`U_AND_X`]) are `u` and `x` millimetres where
/// `written` stands in the instance that owns them, and where it stands one
/// instance down, in one that is given both.
fn assert_u_and_x(written: &str, u: f64, x: f64) {
    let down = written
        .replace("self.u", "self.p")
        .replace("self.x", "self.r");
    for source in [
        format!("structure def Top {{ {U_AND_X}  {written} }}"),
        format!(
            "structure def Mid {{ param p : Length = 1mm  param r : Length = 1mm  {down} }}\n\
             structure def Top {{ {U_AND_X}  sub m : Mid {{ p = self.u  r = self.x }} }}"
        ),
    ] {
        assert_answers(
            &source,
            &[("Top.u", TRIED), ("Top.x", TRIED)],
            &[("Top.u", millimetres(u)), ("Top.x", millimetres(x))],
        );
    }
}

/// A line that reads only through `self` decides the same whether it stands in
/// the braces of a sub that has no unknown, in those of a keyed entry, or in
/// the owner's own body, for each way a line reads a value of the owner: two
/// unknowns are tied by it where both can affect it, and only there.
#[test]
fn a_line_that_reads_through_self_decides_the_same_in_braces_as_in_the_owners_body() {
    let value = "let d = LeafW(t: self.x, w: 8mm)";
    let made = "let d = mk(self.x)";
    let sub = "sub d : LeafW { t = self.x  w = 8mm }";
    let keyed = "sub ds : Keyed<LeafW> { \"a\" => { t = self.x  w = 8mm }  \"b\" => { w = 7mm } }";
    let boxed = "let b = Box(p: self.x)";
    let mut rows: Vec<(String, &str, f64, f64)> = Vec::new();
    for declared in [value, made, sub] {
        for (line, u, x) in [
            ("constraint self.u <= self.d.w", 8.0, 9.0),
            ("constraint self.u <= 7mm where self.d.w > 5mm", 7.0, 9.0),
            ("constraint self.d.w <= 6mm", 8.0, 9.0),
            ("constraint self.u <= self.d.t", 8.0, 9.0),
            ("constraint self.d.t <= 7mm", 8.0, 7.0),
            ("constraint self.d.t + self.d.w <= 15mm", 8.0, 7.0),
        ] {
            rows.push((declared.to_owned(), line, u, x));
        }
    }
    for (declared, line, u, x) in [
        (keyed, "constraint self.u <= self.ds[\"a\"].w", 8.0, 9.0),
        (keyed, "constraint self.ds[\"a\"].t <= 7mm", 8.0, 7.0),
        (
            keyed,
            "forall e in self.ds: constraint self.u <= e.w",
            7.0,
            9.0,
        ),
        (
            keyed,
            "forall e in self.ds: constraint e.t <= 7mm",
            8.0,
            7.0,
        ),
        (boxed, "constraint self.b.p <= 7mm", 8.0, 7.0),
        ("let q = self.x", "constraint self.q <= 7mm", 8.0, 7.0),
    ] {
        rows.push((declared.to_owned(), line, u, x));
    }
    rows.push((
        format!("{value}  let q = self.d.w"),
        "constraint self.u <= self.q",
        8.0,
        9.0,
    ));
    for (declared, line, u, x) in rows {
        for placed in [
            line.to_owned(),
            format!("sub other : LeafD {{ {line} }}"),
            format!("sub xs : Keyed<LeafD> {{ \"k\" => {{ {line} }} }}"),
        ] {
            assert_u_and_x(&format!("{declared}  {placed}"), u, x);
        }
    }
}

/// A member of a structure value that a line of a sub's braces reads beside an
/// argument of the sub, or in an objective, does not tie what is given for
/// another member of the value to the line.
#[test]
fn a_braces_line_on_a_structure_values_member_is_not_tied_to_its_other_members() {
    for declared in ["let d = LeafW(t: self.x, w: 8mm)", "let d = mk(self.x)"] {
        for line in [
            "t = self.u  constraint t <= self.d.w",
            "minimize abs(self.u - self.d.w)",
        ] {
            assert_u_and_x(
                &format!("{declared}  sub other : LeafD {{ {line} }}"),
                8.0,
                9.0,
            );
        }
    }
}

/// The same line in the braces of a sub with an `auto` of its own: the sub's
/// solve reads the whole value before its first trial, and nests in the trials
/// of whatever that takes in, whether or not the line's member follows from it.
#[test]
fn a_subs_own_unknown_is_decided_beside_a_member_of_a_structure_value() {
    for (line, u, x) in [
        ("constraint w <= self.d.w  constraint w <= self.u", 8.0, 9.0),
        ("constraint w <= self.d.w  constraint w <= self.x", 8.0, 9.0),
        (
            "constraint w <= self.d.w  constraint self.d.t <= 7mm",
            8.0,
            7.0,
        ),
    ] {
        assert_answers(
            &format!(
                "structure def Top {{ {U_AND_X}  let d = LeafW(t: self.x, w: 8mm)  sub other : \
                 LeafA {{ {line}  maximize w }} }}"
            ),
            &[("Top.u", TRIED), ("Top.x", TRIED), ("Top.other.w", TRIED)],
            &[
                ("Top.u", millimetres(u)),
                ("Top.x", millimetres(x)),
                ("Top.other.w", millimetres(8.0)),
            ],
        );
    }
}

/// A sub with an unknown of its own. Its solve reads what a constraint of its
/// braces reads of the writer before its first trial (decision D6), also one
/// that counts for no unknown of the sub. So a solve of the writer that reads
/// the sub's answer reads it too, and nests in the outer solve whose trials
/// decide it.
const BOUNDED: &str = "structure def S2 { param t : Length = 1mm  param w : Length = auto  \
                       constraint w <= t  maximize w }\n";

/// Asserts `Top.u`, and `Top.m.x` and `Top.m.other.w`, each `x`, where `Top`,
/// written with `lines`, gives its unknown `u` to a `Mid` as `p`, and `Mid` is
/// written with `mid`.
fn assert_nested(mid: &str, lines: &str, u: HostAnswer, x: f64, w: (&str, f64)) {
    assert_answers(
        &format!(
            "{BOUNDED}structure def Mid {{ param p : Length = 1mm  param x : Length = auto  \
             {mid} }}\n\
             structure def Top {{ param u : Length = auto  {lines}  sub m : Mid {{ p = self.u }} \
             }}"
        ),
        &[("Top.u", TRIED), ("Top.m.x", TRIED), (w.0, TRIED)],
        &[
            ("Top.u", u),
            ("Top.m.x", millimetres(x)),
            (w.0, millimetres(w.1)),
        ],
    );
}

/// The unknown of `Mid` is given to the sub, whose braces read what `Top`
/// gives `Mid`: by its name or through a sibling's member, on a sub or on a
/// keyed entry, and beside a constraint that does count for the sub's unknown.
/// `Top` reads the inner answer in a constraint or in an objective.
#[test]
fn an_inner_solve_nests_in_the_trials_its_subs_braces_read() {
    let other = "Top.m.other.w";
    let bounded = "constraint x <= 7mm  maximize x  ";
    let by_name = "sub other : S2 { t = self.x  constraint self.p <= 8mm }";
    for (sub, w) in [
        (by_name, other),
        (
            "sub leaf : LeafD { t = self.p }  \
             sub other : S2 { t = self.x  constraint self.leaf.t <= 8mm }",
            other,
        ),
        (
            "sub xs : Keyed<S2> { \"k\" => { t = self.x  constraint self.p <= 8mm } }",
            "Top.m.xs[\"k\"].w",
        ),
        (
            "sub other : S2 { t = self.x  constraint self.p <= 8mm  constraint w <= self.p }",
            other,
        ),
    ] {
        for (lines, u) in [
            ("constraint self.m.x <= self.u  minimize u", 7.0),
            (
                "constraint u <= 8mm  constraint self.m.x <= self.u  maximize u",
                8.0,
            ),
            ("constraint u <= 8mm  maximize u * self.m.x", 8.0),
        ] {
            assert_nested(
                &format!("{bounded}{sub}"),
                lines,
                millimetres(u),
                7.0,
                (w, 7.0),
            );
        }
    }
    assert_nested(
        &format!("{bounded}{by_name}"),
        "constraint self.m.other.w <= self.u  maximize u",
        millimetres(8.0),
        7.0,
        (other, 7.0),
    );
}

/// The unknown of `Mid` comes to the sub only through a read of its braces:
/// beside the sub's unknown in an objective, or in a guard on a constraint
/// that counts for it. The sub is given what `Top` gives `Mid`.
#[test]
fn an_inner_solve_that_a_subs_braces_alone_read_nests_in_the_outer_trials() {
    let other = "Top.m.other.w";
    for (sub, w) in [
        (
            "sub other : LeafA { t = self.p  constraint self.p <= 8mm  maximize self.x * w }",
            9.0,
        ),
        (
            "sub other : LeafA { constraint self.p <= 8mm  \
             constraint w <= 7mm where self.x > 5mm  maximize w }",
            7.0,
        ),
    ] {
        assert_nested(
            &format!("constraint x <= 7mm  maximize x  {sub}"),
            "constraint u <= 8mm  maximize u * self.m.x",
            millimetres(8.0),
            7.0,
            (other, w),
        );
    }
}

/// The same where nothing decides the outer unknown: it stays undefined, and
/// the inner ones do not depend on it.
#[test]
fn an_inner_solve_is_decided_beside_an_undecided_unknown_its_subs_braces_read() {
    for lines in ["", "constraint u >= 20mm"] {
        assert_nested(
            "constraint x <= 7mm  maximize x  \
             sub other : S2 { t = self.x  constraint self.p <= 8mm }",
            lines,
            HostAnswer::Value(Value::Undef),
            7.0,
            ("Top.m.other.w", 7.0),
        );
    }
}

/// A trial of the unknown of `Mid` reads the decision of a sub's unknown only
/// where a gap starts at it. Here one constraint stays undetermined, for `load`
/// is not given, and the solve of `x` visits the sub for an objective that reads
/// no unknown of the sub, while the sub's solve is given what `Top` gives `Mid`,
/// by a read of its braces or as an argument. Nothing the solve of `x` judges
/// rests on that solve, so the two never wait on each other.
#[test]
fn an_inner_solve_waits_on_no_answer_that_its_undetermined_verdict_does_not_name() {
    let other = "Top.m.other.w";
    let read = "constraint self.m.x <= self.u  maximize u";
    let used = "maximize u * self.m.x";
    for (sub, lines, w) in [
        (
            "sub other : LeafA { constraint w <= self.p  maximize w  maximize self.x }",
            read,
            8.0,
        ),
        (
            "sub other : LeafA { constraint w <= self.p  maximize w  maximize self.x }",
            used,
            8.0,
        ),
        (
            "sub other : LeafA { constraint self.p <= 9mm  maximize w  maximize self.x }",
            read,
            9.0,
        ),
        (
            "sub leaf : LeafD { t = self.p }  \
             sub other : LeafA { constraint w <= self.leaf.t  maximize w  maximize self.x }",
            read,
            8.0,
        ),
        (
            "sub xs : Keyed<LeafD> { \"a\" => { t = self.p } }  \
             sub other : LeafA { forall e in self.xs: constraint w <= e.t  maximize w  \
             maximize self.x }",
            read,
            8.0,
        ),
        ("sub other : S2 { t = self.p  maximize self.x }", read, 8.0),
    ] {
        assert_nested(
            &format!(
                "param load : Length  constraint x <= 7mm  maximize x  constraint x <= load  {sub}"
            ),
            &format!("constraint u <= 8mm  {lines}"),
            millimetres(8.0),
            7.0,
            (other, w),
        );
    }
}

/// The same with no input missing: no value fits the unknown of `Mid`, and
/// `Top` leaves its own undecided. The sub's unknown is decided beside them.
#[test]
fn a_subs_solve_is_decided_beside_an_outer_and_an_inner_unknown_that_are_not() {
    for lines in ["", "constraint u >= 20mm"] {
        assert_answers(
            &format!(
                "structure def Mid {{ param p : Length = 1mm  param x : Length = auto  \
                 constraint x >= 20mm  \
                 sub other : LeafA {{ constraint w <= self.p  maximize w  maximize self.x }} }}\n\
                 structure def Top {{ param u : Length = auto  {lines}  \
                 sub m : Mid {{ p = self.u }} }}"
            ),
            &[
                ("Top.u", TRIED),
                ("Top.m.x", TRIED),
                ("Top.m.other.w", TRIED),
            ],
            &[
                ("Top.u", HostAnswer::Value(Value::Undef)),
                ("Top.m.x", HostAnswer::Value(Value::Undef)),
                ("Top.m.other.w", millimetres(9.0)),
            ],
        );
    }
}

/// The mirror: the sub is given what `Top` gives `Mid`, and its braces read
/// the unknown of `Mid`, which only that constraint, violated whatever is
/// tried, and an objective bear on.
#[test]
fn an_outer_solve_is_decided_beside_an_inner_unknown_its_subs_braces_read() {
    assert_answers(
        &format!(
            "{BOUNDED}structure def Mid {{ param p : Length = 1mm  param x : Length = auto  \
             constraint x >= 20mm  maximize x  \
             sub other : S2 {{ t = self.p  constraint self.x <= 8mm }} }}\n\
             structure def Top {{ param u : Length = auto  constraint u <= 8mm  maximize u  \
             sub m : Mid {{ p = self.u }} }}"
        ),
        &[
            ("Top.u", TRIED),
            ("Top.m.x", TRIED),
            ("Top.m.other.w", TRIED),
        ],
        &[
            ("Top.u", millimetres(8.0)),
            ("Top.m.x", HostAnswer::Value(Value::Undef)),
            ("Top.m.other.w", millimetres(8.0)),
        ],
    );
}

/// Asserts `Top.u` 8 mm and the inner unknown at `inner` 7 mm, where `Top`,
/// written with `lines`, gives its unknown `u` to a `Mid` written with `mid`
/// as `p`; and each of `others`.
fn assert_presence(mid: &str, lines: &str, inner: &str, others: &[(&str, f64)]) {
    let mut solved = vec![("Top.u", TRIED), (inner, TRIED)];
    solved.extend(others.iter().map(|(at, _)| (*at, TRIED)));
    let mut expected = vec![("Top.u", millimetres(8.0)), (inner, millimetres(7.0))];
    expected.extend(others.iter().map(|(at, value)| (*at, millimetres(*value))));
    assert_answers(
        &format!(
            "{BOUNDED}structure def Mid {{ param p : Length = 1mm  {mid} }}\n\
             structure def Top {{ param u : Length = auto  constraint u <= 8mm  maximize u  \
             {lines}  sub m : Mid {{ p = self.u }} }}"
        ),
        &solved,
        &expected,
    );
}

/// What `Top` gives `Mid` decides whether a sub is there, and the braces of
/// that sub read the unknown of `Mid`. The solve of that unknown asks whether
/// the sub is there, so it is given the value and nests in the outer trials:
/// for a constraint and an objective, on a keyed entry and a sub, under a
/// guard, in its `else` branch and under a guard on a solved sibling, each as
/// where the line stands in the body of `Mid` under the same guard.
#[test]
fn an_inner_solve_nests_in_the_trials_that_decide_whether_a_sub_reading_it_is_there() {
    const X: &str = "param x : Length = auto  maximize x";
    const X_TO_7: &str = "param x : Length = auto  constraint x <= 7mm  maximize x";
    for (mid, lines) in [
        // In the body of `Mid`.
        ("where p > 4mm { constraint x <= 7mm }", ""),
        // A constraint in the braces, which alone keeps `x` at 7 mm.
        (
            "where p > 4mm { sub os : Keyed<LeafD> { \"k\" => { constraint self.x <= 7mm } } }",
            "",
        ),
        (
            "where p > 4mm { sub os : Keyed<LeafD> { \"k\" => { constraint self.x <= 7mm } } }",
            "constraint self.m.x <= self.u",
        ),
        (
            "where p > 4mm { sub os : LeafD { constraint self.x <= 7mm } }",
            "",
        ),
    ] {
        assert_presence(&format!("{X}  {mid}"), lines, "Top.m.x", &[]);
    }
    for mid in [
        // In the body of `Mid`.
        "where p > 5mm { maximize x }",
        // An objective in the braces.
        "where p > 5mm { sub os : Keyed<LeafD> { \"k\" => { maximize self.x } } }",
        "where p > 5mm { sub os : LeafD { maximize self.x } }",
        "where p < 5mm { param q : Length = 1mm } else { sub os : Keyed<LeafD> { \"k\" => { \
         maximize self.x } } }",
    ] {
        assert_presence(&format!("{X_TO_7}  {mid}"), "", "Top.m.x", &[]);
    }
    // The guard on the answer of a sibling's solve.
    assert_presence(
        &format!(
            "{X_TO_7}  sub s : S2 {{ t = self.p }}  \
             where self.s.w > 4mm {{ sub os : Keyed<LeafD> {{ \"k\" => {{ maximize self.x }} }} }}"
        ),
        "",
        "Top.m.x",
        &[("Top.m.s.w", 8.0)],
    );
}

/// The mirror: the unknown of `Mid` decides whether the sub is there, and its
/// braces read what `Top` gives `Mid`, by its name and through a sibling.
#[test]
fn an_inner_solve_that_decides_whether_a_sub_is_there_nests_in_the_trials_its_braces_read() {
    for sub in [
        "maximize p",
        "sub other : LeafD { maximize self.p }",
        "sub other : LeafD { maximize self.leaf.t }",
        "sub os : Keyed<LeafD> { \"k\" => { maximize self.p } }",
    ] {
        assert_presence(
            &format!(
                "param x : Length = auto  constraint x <= 7mm  maximize x  \
                 sub leaf : LeafD {{ t = self.p }}  where x > 5mm {{ {sub} }}"
            ),
            "",
            "Top.m.x",
            &[],
        );
    }
}

/// The same where the unknown of `Mid` is an argument written `auto`.
#[test]
fn an_argument_unknown_nests_in_the_trials_that_decide_whether_a_sub_reading_it_is_there() {
    for line in [
        "constraint self.c.t <= 8mm",
        "sub os : Keyed<LeafD> { \"k\" => { constraint self.c.t <= 8mm } }",
        "sub os : LeafD { constraint self.c.t <= 8mm }",
    ] {
        assert_presence(
            &format!(
                "sub c : LeafD {{ t = auto  constraint t <= 7mm  maximize t }}  \
                 where p > 4mm {{ {line} }}"
            ),
            "",
            "Top.m/auto[c.t]",
            &[],
        );
    }
}

/// What a sub's braces read is given to the writer's solve only where a solve
/// of the sub is given it. A sub with no unknown has none; and an objective
/// term that reads no unknown of the sub is not among what its solve is
/// given. So a `p` given from the answer of `x` is no cycle there.
#[test]
fn a_braces_read_no_solve_of_the_sub_is_given_makes_no_cycle() {
    for sub in [
        "sub other : LeafW { t = self.x  constraint self.p <= 8mm }",
        "sub other : LeafA { t = self.p  maximize self.x }",
    ] {
        assert_answers(
            &format!(
                "structure def Mid {{ param p : Length = 1mm  param x : Length = auto  \
                 constraint x <= 7mm  maximize x  {sub} }}\n\
                 structure def Top {{ sub m : Mid {{ p = self.m.x }} }}"
            ),
            &[("Top.m.x", TRIED), ("Top.m.other.w", TRIED)],
            &[("Top.m.x", millimetres(7.0))],
        );
    }
}

/// Asserts `Top.u` and `Top.k` 8 mm, where `Top`'s two unknowns are given to
/// a `Mid` written with `mid` by the arguments `given`.
fn assert_two_given(mid: &str, given: &str) {
    assert_answers(
        &format!(
            "structure def Mid {{ {mid} }}\n\
             structure def Top {{ param u : Length = auto  constraint u <= 8mm  maximize u  \
             param k : Length = auto  constraint k <= 8mm  maximize k  sub m : Mid {{ {given} }} }}"
        ),
        &[("Top.u", TRIED), ("Top.k", TRIED)],
        &[("Top.u", millimetres(8.0)), ("Top.k", millimetres(8.0))],
    );
}

/// An objective in a sub's braces is under whatever decides whether the sub is
/// there, as one in the instance's own body is under its guard. So two unknowns
/// of an owner further out, one given for the value it reads and the other for
/// the value the guard reads, are one group: under a guard on the sub, around
/// it, in its `else` branch and through a `let`, on a keyed entry, and for a
/// sibling's member.
#[test]
fn an_objective_in_braces_ties_what_it_reads_with_what_decides_whether_its_sub_is_there() {
    for lines in [
        // In the body of `Mid`.
        "where r > 5mm { maximize p }",
        "sub other : LeafD where self.r > 5mm { maximize self.p }",
        "sub other : LeafD where self.r > 5mm { minimize self.p }",
        "where r > 5mm { sub other : LeafD { maximize self.p } }",
        "where r < 5mm { param q : Length = 1mm } else { sub other : LeafD { maximize self.p } }",
        "let on = r > 5mm  sub other : LeafD where self.on { maximize self.p }",
        "where r > 5mm { sub xs : Keyed<LeafD> { \"k\" => { maximize self.p } } }",
        "sub leaf : LeafD { t = self.p }  \
         sub other : LeafD where self.r > 5mm { maximize self.leaf.t }",
        // The sub is given a value too, which no line reads.
        "sub other : LeafD where self.r > 5mm { t = self.p  maximize self.p }",
    ] {
        assert_two_given(
            &format!("param p : Length = 1mm  param r : Length = 1mm  {lines}"),
            "p = self.u  r = self.k",
        );
    }
    // Both values handed on by path.
    assert_two_given(
        "sub a : LeafD  sub b : LeafD  \
         sub other : LeafD where self.b.t > 5mm { maximize self.a.t }",
        "a.t = self.u  b.t = self.k",
    );
}

/// The same with one more instance between.
#[test]
fn an_objective_in_braces_ties_them_two_instances_down() {
    assert_answers(
        "structure def Mid { param p : Length = 1mm  param r : Length = 1mm  \
         sub other : LeafD where self.r > 5mm { maximize self.p } }\n\
         structure def Outer { param p : Length = 1mm  param r : Length = 1mm  \
         sub m : Mid { p = self.p  r = self.r } }\n\
         structure def Top { param u : Length = auto  constraint u <= 8mm  maximize u  \
         param k : Length = auto  constraint k <= 8mm  maximize k  \
         sub o : Outer { p = self.u  r = self.k } }",
        &[("Top.u", TRIED), ("Top.k", TRIED)],
        &[("Top.u", millimetres(8.0)), ("Top.k", millimetres(8.0))],
    );
}

/// The unknown of `Mid` decides whether the sub is there, and its braces read a
/// value handed into `Mid` by path: the solve of that unknown is given it, as
/// it is where the value comes by name or the objective stands in the body of
/// `Mid`.
#[test]
fn an_inner_solve_that_decides_whether_a_sub_is_there_is_given_a_handed_value_its_braces_read() {
    const X: &str = "param x : Length = auto  constraint x <= 7mm  maximize x";
    for (mid, given) in [
        (
            "param p : Length = 1mm  sub leaf : LeafD { t = self.p }  \
             sub other : LeafD where self.x > 5mm { maximize self.leaf.t }",
            "p = self.u",
        ),
        ("sub leaf : LeafD  where x > 5mm { maximize self.leaf.t }", "leaf.t = self.u"),
        (
            "sub leaf : LeafD  sub other : LeafD where self.x > 5mm { maximize self.leaf.t }",
            "leaf.t = self.u",
        ),
    ] {
        assert_answers(
            &format!(
                "structure def Mid {{ {X}  {mid} }}\n\
                 structure def Top {{ param u : Length = auto  constraint u <= 8mm  maximize u  \
                 sub m : Mid {{ {given} }} }}"
            ),
            &[("Top.u", TRIED), ("Top.m.x", TRIED)],
            &[("Top.u", millimetres(8.0)), ("Top.m.x", millimetres(7.0))],
        );
    }
}

/// The outer unknown decides whether the sub is there, and the objective of
/// its braces reads the inner one, which has a value while the sub is absent
/// too: both are decided, wherever the objective is written.
#[test]
fn an_objective_that_is_absent_at_one_outer_value_leaves_both_unknowns_decided() {
    for sub in [
        "where p > 5mm { maximize y }",
        "sub o : Goal where self.p > 5mm { t = self.y }",
        "sub o : LeafD where self.p > 5mm { t = self.y  maximize t }",
        "sub o : LeafD where self.p > 5mm { maximize self.y }",
    ] {
        assert_answers(
            &format!(
                "structure def Goal {{ param t : Length = 1mm  maximize t }}\n\
                 structure def Mid {{ param p : Length = 1mm  param y : Length = auto  \
                 constraint y <= 7mm  maximize y  {sub} }}\n\
                 structure def Top {{ param u : Length = auto  constraint u <= 8mm  maximize u  \
                 sub m : Mid {{ p = self.u }} }}"
            ),
            &[("Top.u", TRIED), ("Top.m.y", TRIED)],
            &[("Top.u", millimetres(8.0)), ("Top.m.y", millimetres(7.0))],
        );
    }
}

/// What `Top` gives a sub as an argument that no line reads is not given to the
/// solve that decides whether the sub is there: so an argument that follows from
/// that solve's answer is no cycle, and neither is one beside a value that
/// follows from an outer unknown, which an objective of the braces reads.
#[test]
fn an_argument_no_line_reads_is_not_given_to_the_solve_that_decides_whether_its_sub_is_there() {
    const X: &str = "param x : Length = auto  constraint x <= 7mm  maximize x";
    for (mid, given) in [
        ("sub other : LeafD where self.x > 5mm { t = self.p }", "p = self.m.x"),
        (
            "param r : Length = 1mm  \
             sub other : LeafD where self.x > 5mm { t = self.p  maximize self.r }",
            "p = self.m.x  r = self.u",
        ),
    ] {
        assert_answers(
            &format!(
                "structure def Mid {{ param p : Length = 1mm  {X}  {mid} }}\n\
                 structure def Top {{ param u : Length = auto  constraint u <= 8mm  maximize u  \
                 sub m : Mid {{ {given} }} }}"
            ),
            &[("Top.u", TRIED), ("Top.m.x", TRIED)],
            &[("Top.u", millimetres(8.0)), ("Top.m.x", millimetres(7.0))],
        );
    }
}

/// A `Mid` with an unknown `x` of its own and `mid`, and a `Top` with `top`
/// that gives it `given`, which reads `Top`'s unknown `u`.
fn with_an_undecided_inner(definitions: &str, mid: &str, given: &str, top: &str) -> String {
    format!(
        "structure def Goal {{ param t : Length = 1mm  maximize t }}\n{definitions}\n\
         structure def Mid {{ param p : Length = 1mm  param x : Length = auto  {mid} }}\n\
         structure def Top {{ param u : Length = auto  sub m : Mid {{ {given} }}  {top} }}"
    )
}

/// What `Top/solves.u` answers of `written`, `Top`'s `u` and `m`'s `x` tried
/// at [`TRIED`], asked before and after `Top.u` on fresh hosts.
fn decision_of_u(written: &str) -> DecisionAnswer {
    let tried: Vec<Value> = TRIED.iter().copied().map(mm).collect();
    let listed = candidates(&[("Top.u", &tried), ("Top.m.x", &tried)]);
    let source = format!("{DEFINITIONS}{written}\n");
    let asked = |paths: &[&str]| answers(&source, "Top", &solve_kinds(), Some(&listed), paths);
    let first = asked(&["Top/solves.u", "Top.u"]).swap_remove(0);
    let last = asked(&["Top.u", "Top/solves.u"]).swap_remove(1);
    assert_eq!(first, last, "asked in either order of\n{written}");
    match first {
        HostAnswer::Decision(decision) => decision,
        other => panic!("`Top/solves.u` is a decision, not {other:?}, in\n{written}"),
    }
}

/// `line`, with the value it reads for its `#`, at each place under the guard
/// of `Mid`: written by `Mid`, in its body and a sub's braces, then by a
/// definition, one and two instances down; with those definitions.
fn at_each_place(line: &str) -> (String, [String; 6]) {
    let (of_p, of_t) = (line.replace('#', "self.p"), line.replace('#', "t"));
    let definitions = format!(
        "structure def Least {{ param t : Length = 1mm  minimize t }}\n\
         structure def Down {{ param t : Length = 1mm  {of_t} }}\n\
         structure def Holds {{ param t : Length = 1mm  sub g : Down {{ t = self.t }} }}"
    );
    let lines = [
        of_p.clone(),
        format!("sub o : LeafD {{ {of_p} }}"),
        format!("sub o : LeafD {{ t = self.p  {of_t} }}"),
        format!("sub o : Keyed<LeafD> {{ \"k\" => {{ {of_p} }} }}"),
        "sub o : Down { t = self.p }".to_owned(),
        "sub o : Holds { t = self.p }".to_owned(),
    ];
    (definitions, lines.map(|line| format!("where self.x > 6mm {{ {line} }}")))
}

// Reproduces followup:13156:56453bbe1c142b6f (spec 2.1, 2.3 "No value fits").
/// An inner unknown that is not unique leaves undetermined whether a sub is
/// there. A sub that can hold no constraint turns no value of the outer
/// unknown down for it, as an objective in the instance's own body does not:
/// wherever the objective is written, and where the sub holds no line at all.
#[test]
fn a_sub_that_can_hold_no_constraint_turns_no_value_down_where_its_presence_is_undecided() {
    const REC: &str = "structure def Rec { param n : Int = 0  param t : Length = 1mm  maximize t  \
                       where n > 0 { sub r : Rec { n = self.n - 1  t = self.t } } }";
    const OWN: &str = "maximize self.p where self.x > 3mm";
    // A sub with no line; and one a constraint reads, which holds without it.
    let no_line = format!("{OWN}  sub o : LeafD where self.x > 6mm {{ t = self.p }}");
    let read = format!("{no_line}  constraint self.p <= 9mm || self.o.t > 1mm");
    let (definitions, lines) = at_each_place("maximize #");
    let others = [
        ("where self.x > 6mm { sub o : Keyed<Goal> { \"k\" => { t = self.p } } }", "p = self.u", ""),
        ("where self.x > 6mm { let d = Goal(t: self.p) }", "p = self.u", ""),
        ("where self.x > 6mm { sub o : Rec { n = 2  t = self.p } }", "p = self.u", ""),
        ("where self.x > 6mm { sub o : Holds }", "o.g.t = self.u", ""),
        (&no_line, "p = self.u", ""),
        (&read, "p = self.u", ""),
        (OWN, "p = self.u", "where self.m.x > 6mm { sub o : LeafD }"),
        (
            OWN,
            "p = self.u",
            "sub o : List<LeafD>  constraint o.count == (if self.m.x > 6mm then 1 else 2)",
        ),
    ];
    let each = lines.iter().map(|line| (line.as_str(), "p = self.u", ""));
    for (mid, given, top) in each.chain(others) {
        let top = format!("constraint u <= 8mm  maximize u  {top}");
        assert_answers(
            &with_an_undecided_inner(&format!("{definitions}\n{REC}"), mid, given, &top),
            &[("Top.u", TRIED), ("Top.m.x", TRIED)],
            &[("Top.u", millimetres(8.0)), ("Top.m.x", HostAnswer::Value(Value::Undef))],
        );
    }
}

/// A sub that may hold a constraint still turns the value down, as the
/// constraint does in the instance's own body: wherever it is written, and
/// where it reads nothing (it counts through whether it exists).
#[test]
fn a_sub_that_may_hold_a_constraint_turns_the_value_down_where_its_presence_is_undecided() {
    const HELD: &str = "structure def Held { param t : Length = 1mm  constraint t <= 9mm }\n\
                        structure def Both { param t : Length = 1mm  maximize t  sub h : Held { t \
                        = self.t } }";
    let guarded = [
        "maximize self.p  constraint self.p <= 9mm",
        "sub o : LeafD { t = self.p  maximize t  constraint t <= 9mm }",
        "sub o : LeafD { maximize self.p  constraint 1mm <= 2mm }",
        "sub o : Both { t = self.p }",
        "sub o : Keyed<LeafD> { \"a\" => { maximize self.p }  \"b\" => { constraint t <= 9mm } }",
    ]
    .map(|line| (format!("where self.x > 6mm {{ {line} }}"), ""));
    let listed = [(
        "maximize self.p where self.x > 3mm".to_owned(),
        "sub o : List<Held>  constraint o.count == (if self.m.x > 6mm then 1 else 2)",
    )];
    for (mid, top) in guarded.iter().chain(&listed) {
        let top = format!("constraint u <= 8mm  maximize u  {top}");
        let written = with_an_undecided_inner(HELD, mid, "p = self.u", &top);
        match decision_of_u(&written) {
            DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits { .. }) => {}
            other => panic!("no value fits, not {other:?}, in\n{written}"),
        }
    }
}

/// The objective no trial could read is used all the same: it reads `u`
/// directly, so `u` is not unique, and not left to the default, which would
/// choose 7 mm.
#[test]
fn an_objective_in_a_sub_of_undecided_presence_keeps_its_unknown_from_the_default() {
    let (definitions, lines) = at_each_place("maximize #");
    let top = "constraint u >= 6mm  constraint u <= 8mm";
    let shown = Box::new([mm(6.0), mm(7.0)]);
    let not_unique = DecisionAnswer::NotDecided(ReasonAnswer::NotUnique { shown });
    for mid in &lines {
        let written = with_an_undecided_inner(&definitions, mid, "p = self.u", top);
        assert_eq!(decision_of_u(&written), not_unique, "{written}");
    }
}

/// The sub is there at `p` = 5 mm alone, where its objective is positive; at
/// each other value no trial could read it, and there it would be negative. A
/// term nobody read makes none of them best.
#[test]
fn an_objective_read_at_one_outer_value_alone_decides_for_it() {
    let (definitions, lines) = at_each_place("minimize (5.5mm - #) * #");
    for mid in &lines {
        let mid = format!("constraint x >= 8.5mm where self.p <= 5.5mm  {mid}");
        let top = "constraint u <= 8mm";
        assert_answers(
            &with_an_undecided_inner(&definitions, &mid, "p = self.u", top),
            &[("Top.u", TRIED), ("Top.m.x", TRIED)],
            &[("Top.u", millimetres(5.0))],
        );
    }
}

/// Who wrote the line no trial could read counts for the ranks: `Mid`'s comes
/// before the one of its `q`, so `c`'s, of the same rank as `Mid`'s, decides.
/// Where a definition below `Mid` wrote it, no line comes before another.
#[test]
fn an_objective_in_a_sub_of_undecided_presence_ranks_by_who_wrote_it() {
    let (definitions, lines) = at_each_place("maximize #");
    let top = "constraint u >= 6mm  constraint u <= 8mm  sub c : Goal { t = self.u }";
    for (at, mid) in lines.iter().enumerate() {
        let mid = format!("sub q : Least {{ t = self.p }}  {mid}");
        let written = with_an_undecided_inner(&definitions, &mid, "p = self.u", top);
        match (at, decision_of_u(&written)) {
            (0..4, DecisionAnswer::Decided { value, .. }) => assert_eq!(value, mm(8.0)),
            (4.., DecisionAnswer::NotDecided(ReasonAnswer::ObjectivesConflict { .. })) => {}
            (_, other) => panic!("{other:?} in\n{written}"),
        }
    }
}
