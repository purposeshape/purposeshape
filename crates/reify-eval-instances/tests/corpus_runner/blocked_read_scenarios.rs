//! What a solve blocked by what its braces read of the instance that wrote
//! them answers (docs/prds/solve-on-the-core.md 5.8, #13245): the place it is
//! blocked at, as it names the place a failed argument or a failed constraint
//! blocks it at, and the constraints of the braces that read what failed.
//!
//! Reproduces followup:13156:blocked-writer-read-unnamed.

use reify_core::PathStep;
use reify_eval_instances::{AnswerFailure, BlockedAt, HostAnswer, Settings, SolveFailure};
use reify_eval_solve::ReferenceCandidates;
use reify_ir::Value;

use crate::debug_mode::assert_quiet;
use crate::ordered_answers::{assert_in_both_orders, candidates, mm};
use crate::scenario_builders::{compiled, in_entry, path};
use crate::solving::{Solving, load, solve_host, solve_kinds};

const DEFINITIONS: &str = "structure def LeafA { param t : Length = 1mm  param w : Length = auto \
                           }\n\
                           structure def TwoA { param w : Length = auto  param v : Length = auto \
                           }\n\
                           fn w_of(leaf : LeafA) -> Length { leaf.w }\n";

/// A sub whose unknown `w` fails: `w` is given from itself, a cycle.
const BAD: &str = "sub bad : LeafA { t = self.bad.w  constraint w <= t  maximize w }";

/// A sub whose braces read `bad`'s unknown of the writer.
const OTHER: &str =
    "sub other : LeafA { constraint w <= self.bad.w  constraint w <= 7mm  maximize w }";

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

/// The typed steps of the place `at` below its root.
fn steps(at: &str) -> Vec<PathStep> {
    path(at).steps().to_vec()
}

/// Asserts that what [`DEFINITIONS`] and `written`, which defines `Top`,
/// answer at the first of each of `blocked` is blocked, a solve's own
/// "blocked" or the core's, where the second says, the unknowns at `unknowns`
/// each tried at [`TRIED`]; asked in order and in reverse, each on a fresh
/// host.
fn assert_blocked_at(written: &str, unknowns: &[&str], blocked: &[(&str, &str)]) {
    // Shown where an assertion below fails: which source it is of.
    println!("{written}");
    let definitions = compiled(&source(written));
    let in_order: Vec<&(&str, &str)> = blocked.iter().collect();
    let reversed: Vec<&(&str, &str)> = blocked.iter().rev().collect();
    for (order, asked) in [("in order", in_order), ("in reverse", reversed)] {
        let mut host = solve_host();
        let loaded = load(
            &mut host,
            &definitions,
            &solve_kinds(),
            &[in_entry("Top")],
            &Settings::default(),
            &Solving::listing(tried(unknowns)),
        );
        for (at, place) in asked {
            let answer = host
                .answer(&loaded, &path(at))
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"));
            assert!(
                matches!(
                    answer,
                    HostAnswer::Failed(
                        AnswerFailure::Blocked | AnswerFailure::Solve(SolveFailure::Blocked { .. })
                    )
                ),
                "`{at}` asked {order} is blocked, not {answer:?}"
            );
            assert_eq!(
                host.blocked_by(&loaded, &path(at)),
                Ok(Some(vec![steps(place)])),
                "`{at}` asked {order}, blocked at `{place}`"
            );
        }
        assert_quiet(&mut host);
    }
}

/// Asserts that what [`DEFINITIONS`] and `written`, which defines `Top`,
/// answer at each of `expected` is that, the unknowns at `unknowns` each tried
/// at [`TRIED`]; asked in order and in reverse, each on a fresh host.
fn assert_answers(written: &str, unknowns: &[&str], expected: &[(&str, HostAnswer)]) {
    println!("{written}");
    assert_in_both_orders(
        &source(written),
        "Top",
        &solve_kinds(),
        Some(&tried(unknowns)),
        expected,
    );
}

/// The solve blocked at `by`, naming `constraints`.
fn blocked(by: BlockedAt, constraints: Vec<Vec<PathStep>>) -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::Blocked {
        by,
        constraints,
    }))
}

/// The constraint at position `k` in the braces of the solve's instance.
fn c(k: u64) -> Vec<PathStep> {
    vec![PathStep::Braces, PathStep::Constraint(k)]
}

/// A solve that reads, before its first trial, something of its writer that
/// failed is blocked there, not at its own unknown: whether a constraint, a
/// constraint's guard or an objective of the braces reads it, in one sub or in
/// a keyed entry; and at the very cell the line reads, a sub's member, a name
/// of the writer that reads it, or the value of a sub a function takes.
#[test]
fn a_solve_is_blocked_at_what_its_braces_read_of_the_writer() {
    for (beside, other, at, place) in [
        ("", OTHER, "Top.other.w", "Top.bad.w"),
        (
            "let q = self.bad.w",
            "sub other : LeafA { constraint w <= self.q  constraint w <= 7mm  maximize w }",
            "Top.other.w",
            "Top.q",
        ),
        (
            "",
            "sub other : LeafA { constraint w <= 7mm  maximize self.bad.w * w }",
            "Top.other.w",
            "Top.bad.w",
        ),
        (
            "",
            "sub other : LeafA { constraint w <= 6mm where self.bad.w > 2mm  constraint w <= 7mm  \
             maximize w }",
            "Top.other.w",
            "Top.bad.w",
        ),
        (
            "",
            "sub other : LeafA { constraint w <= w_of(self.bad)  constraint w <= 7mm  maximize w \
             }",
            "Top.other.w",
            "Top.bad/as-value",
        ),
        (
            "",
            "sub xs : Keyed<LeafA> { \"a\" => { constraint w <= self.bad.w  constraint w <= 7mm  \
             maximize w } }",
            "Top.xs[\"a\"].w",
            "Top.bad.w",
        ),
    ] {
        assert_blocked_at(
            &format!("structure def Top {{ {BAD}  {beside}  {other} }}"),
            &["Top.bad.w", at],
            &[(at, place)],
        );
    }
}

/// An outer solve whose constraint reads the unknown of such a blocked solve
/// answers that failure, blocked at the same place (specification Part 3, C4),
/// and does not answer that no value of its own fits.
#[test]
fn an_outer_solve_is_blocked_where_the_inner_one_is() {
    for (other, inner) in [
        (OTHER, "self.other.w"),
        (
            "sub xs : Keyed<LeafA> { \"a\" => { constraint w <= self.bad.w  constraint w <= 7mm  \
             maximize w } }",
            "self.xs[\"a\"].w",
        ),
    ] {
        let at = inner.replace("self", "Top.m");
        assert_blocked_at(
            &format!(
                "structure def Mid {{ {BAD}  {other}  param y : Length = auto  constraint y <= \
                 {inner}  maximize y }}\n\
                 structure def Top {{ sub m : Mid }}"
            ),
            &["Top.m.bad.w", &at, "Top.m.y"],
            &[("Top.m.y", "Top.m.bad.w"), (&at, "Top.m.bad.w")],
        );
    }
}

/// A solve blocked by what its braces read of the writer names the place below
/// the writer, and the constraint of the braces that reads it: the one that
/// counts for the unknown, one that counts for no unknown, and one whose guard
/// reads it. Where only an objective reads it, it names no constraint.
#[test]
fn a_blocked_solve_names_the_constraints_of_its_braces_that_read_what_failed() {
    for (beside, lines, by, constraints) in [
        (
            "",
            "constraint w <= self.bad.w  constraint w <= 7mm  maximize w",
            "Top.bad.w",
            vec![c(0)],
        ),
        (
            "let q = self.bad.w",
            "constraint w <= self.q  constraint w <= 7mm  maximize w",
            "Top.q",
            vec![c(0)],
        ),
        (
            "",
            "constraint self.bad.w <= 4mm  constraint w <= 7mm  maximize w",
            "Top.bad.w",
            vec![c(0)],
        ),
        (
            "",
            "constraint w <= 6mm where self.bad.w > 2mm  constraint w <= 7mm  maximize w",
            "Top.bad.w",
            vec![c(0)],
        ),
        (
            "",
            "constraint w <= 7mm  maximize self.bad.w * w",
            "Top.bad.w",
            Vec::new(),
        ),
    ] {
        assert_answers(
            &format!("structure def Top {{ {BAD}  {beside}  sub other : LeafA {{ {lines} }} }}"),
            &["Top.bad.w", "Top.other.w"],
            &[(
                "Top.other.w",
                blocked(BlockedAt::AtWriter(steps(by)), constraints),
            )],
        );
    }
}

/// The constraint such a solve names is blocked where the solve is, at the
/// cell its line reads, whatever that cell is blocked by; every other
/// constraint that reads the blocked unknown is blocked at the unknown
/// (esc-11843-1).
#[test]
fn the_constraint_a_blocked_solve_names_is_blocked_where_the_solve_is() {
    for (beside, read, place) in [
        ("", "self.bad.w", "Top.bad.w"),
        ("let q = self.bad.w", "self.q", "Top.q"),
    ] {
        assert_blocked_at(
            &format!(
                "structure def Top {{ {BAD}  {beside}  sub other : LeafA {{ constraint w <= \
                 {read}  constraint w <= 7mm  maximize w }} }}"
            ),
            &["Top.bad.w", "Top.other.w"],
            &[
                ("Top.other.w", place),
                ("Top.other/braces/constraint[0]", place),
                ("Top.other/braces/constraint[1]", "Top.other.w"),
            ],
        );
    }
    assert_blocked_at(
        &format!("structure def Top {{ {BAD}  let q = self.bad.w }}"),
        &["Top.bad.w"],
        &[("Top.q", "Top.bad.w")],
    );
}

/// Of two groups of one sub, each names only the constraints that count for
/// it: one given the same failed read by an objective alone names none, and
/// one no line of which reads what failed is not blocked.
#[test]
fn a_constraint_that_counts_for_another_group_is_not_named() {
    let at_bad = || BlockedAt::AtWriter(steps("Top.bad.w"));
    for (lines, w) in [
        (
            "constraint v <= self.bad.w  constraint w <= 7mm  maximize self.bad.w * w",
            blocked(at_bad(), Vec::new()),
        ),
        (
            "constraint v <= self.bad.w  constraint w == 7mm",
            HostAnswer::Value(mm(7.0)),
        ),
    ] {
        assert_answers(
            &format!("structure def Top {{ {BAD}  sub other : TwoA {{ {lines} }} }}"),
            &["Top.bad.w", "Top.other.w", "Top.other.v"],
            &[
                ("Top.other.v", blocked(at_bad(), vec![c(0)])),
                ("Top.other.w", w),
            ],
        );
    }
}

/// An outer solve that answers such an inner failure (C4) names both below its
/// own instance: the place, which the inner one names below its writer, and
/// the constraints, which it names below itself.
#[test]
fn an_outer_solve_names_the_inner_failure_below_its_own_instance() {
    assert_answers(
        &format!(
            "structure def Mid {{ {BAD}  {OTHER}  param y : Length = auto  constraint y <= \
             self.other.w  maximize y }}\n\
             structure def Top {{ sub m : Mid }}"
        ),
        &["Top.m.bad.w", "Top.m.other.w", "Top.m.y"],
        &[
            (
                "Top.m.y",
                blocked(
                    BlockedAt::Below(steps("Mid.bad.w")),
                    vec![[steps("Mid.other"), c(0)].concat()],
                ),
            ),
            (
                "Top.m.other.w",
                blocked(BlockedAt::AtWriter(steps("Mid.bad.w")), vec![c(0)]),
            ),
        ],
    );
}

/// A line of a sub's braces may come back, through the writer, to a member of
/// the sub itself that it is not given: that is read under a trial, and its
/// failure starts outside the sub, at the name the line reads. The solve names
/// it below the writer all the same, so what it names is there, and the
/// constraint that reads it is blocked there.
#[test]
fn a_read_of_the_writer_that_fails_under_a_trial_is_named_below_the_writer() {
    const WRITTEN: &str = "structure def Holder { sub inner : LeafA { t = self.inner.w  constraint \
                           w <= t  maximize w }  param w : Length = auto }\n\
                           structure def Top { sub other : Holder { constraint w <= \
                           self.other.inner.w  constraint w <= 7mm  maximize w } }";
    let unknowns = ["Top.other.inner.w", "Top.other.w"];
    assert_answers(
        WRITTEN,
        &unknowns,
        &[(
            "Top.other.w",
            blocked(BlockedAt::AtWriter(steps("Top.other.inner.w")), vec![c(0)]),
        )],
    );
    assert_blocked_at(
        WRITTEN,
        &unknowns,
        &[
            ("Top.other.w", "Top.other.inner.w"),
            ("Top.other/braces/constraint[0]", "Top.other.inner.w"),
            ("Top.other/braces/constraint[1]", "Top.other.w"),
        ],
    );
}
