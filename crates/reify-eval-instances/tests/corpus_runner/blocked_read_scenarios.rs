//! What a solve blocked by what its braces read of the instance that wrote
//! them answers (docs/prds/solve-on-the-core.md 5.8, #13245): the place it is
//! blocked at, as it names the place a failed argument or a failed constraint
//! blocks it at.
//!
//! Reproduces followup:13156:blocked-writer-read-unnamed.

use reify_core::PathStep;
use reify_eval_instances::{AnswerFailure, HostAnswer, Settings, SolveFailure};
use reify_eval_solve::ReferenceCandidates;
use reify_ir::Value;

use crate::debug_mode::assert_quiet;
use crate::ordered_answers::{candidates, mm};
use crate::scenario_builders::{compiled, in_entry, path};
use crate::solving::{Solving, load, solve_host, solve_kinds};

const DEFINITIONS: &str = "structure def LeafA { param t : Length = 1mm  param w : Length = auto \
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
    let lists: Vec<(&str, &[Value])> = unknowns
        .iter()
        .map(|at| (*at, values.as_slice()))
        .collect();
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
