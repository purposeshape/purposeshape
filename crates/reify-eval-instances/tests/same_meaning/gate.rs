//! The walk: every law, and the places of one definition.

use reify_ir::Value;

use crate::asked::asked;
use crate::judge::{Side, broken};
use crate::laws::{
    braces_constraint, equal_content, extracted_let, function_call, guard_spelling, member_order,
    naming_a_value, naming_an_unknown, operand_order, quantifier, recursion,
};
use crate::pair::{Held, LeftOut, Pair};
use crate::places;
use crate::program::Program;
use crate::walk::{still_found, walked};

#[test]
fn naming_a_structure_value_changes_nothing() {
    walked(&naming_a_value::LAW);
}

#[test]
fn naming_an_unknown_changes_nothing() {
    walked(&naming_an_unknown::LAW);
}

#[test]
fn a_function_call_answers_as_its_body_written_out() {
    walked(&function_call::LAW);
}

#[test]
fn a_subexpression_extracted_into_a_let_keeps_every_answer() {
    walked(&extracted_let::LAW);
}

#[test]
fn one_instance_answers_alike_in_any_role_and_the_second_costs_no_body_run() {
    places::walked();
}

#[test]
fn a_constraint_in_a_subs_braces_answers_as_in_a_copy_of_the_definition() {
    walked(&braces_constraint::LAW);
}

#[test]
fn operand_order_changes_nothing() {
    walked(&operand_order::LAW);
}

#[test]
fn a_guard_means_the_same_however_it_is_spelled() {
    walked(&guard_spelling::LAW);
}

#[test]
fn member_order_definition_order_and_renaming_change_nothing() {
    walked(&member_order::LAW);
}

/// On main, member order decides what a `let` written before the `let` it
/// reads compiles to. The walk prints each pair as found, and fails once
/// one answers alike.
#[test]
fn a_let_written_before_the_let_it_reads_is_still_typed_by_member_order() {
    still_found(
        &member_order::LAW,
        &member_order::A_LET_BEFORE_THE_LET_IT_READS,
    );
}

#[test]
fn a_quantifier_answers_as_its_unrolled_form() {
    walked(&quantifier::LAW);
}

#[test]
fn a_recursion_answers_as_its_levels_written_out() {
    walked(&recursion::LAW);
}

#[test]
fn a_value_of_equal_content_made_another_way_is_the_same_to_every_reader() {
    walked(&equal_content::LAW);
}

/// The judge is not a rubber stamp: two programs that differ in one
/// literal break what a pair holds of them.
#[test]
fn two_designs_that_differ_are_told_apart() {
    let program = |thickness: &str| {
        Program::new(
            format!(
                "structure def Asm {{ param t : Length = {thickness}   constraint t >= 3mm }}\n"
            ),
            &["Asm"],
        )
    };
    let pair = Pair {
        what: "a plate of 5 mm and one of 1 mm".to_owned(),
        left: program("5mm"),
        right: program("1mm"),
        held: ["Asm.t", "Asm/constraint[0]", "Asm/summary"]
            .into_iter()
            .map(Held::at)
            .collect(),
        left_out: LeftOut::class(),
    };
    let paths: Vec<_> = pair.held.iter().flat_map(Held::left_paths).collect();
    let run = |program: &Program| {
        let compiled = program.compiled().expect("the program compiles");
        asked(&compiled, paths.iter().copied()).expect("the core reports nothing")
    };
    let (left, right) = (run(&pair.left), run(&pair.right));
    let side = |run| Side {
        default_roots: &[],
        run,
    };
    assert_eq!(broken(&pair, &side(&left), &side(&right)).len(), 3);
}

/// What runs is judged too: a right program that runs a solve the left
/// does not breaks `NoMoreSolves`, and two programs whose bodies differ by
/// kind break `SameBodyRuns`, while each program against itself breaks
/// neither.
#[test]
fn solve_and_body_run_counts_are_judged() {
    let judged = |left: &Program, right: &Program, held: Vec<Held>| {
        let pair = Pair {
            what: "a judge test".to_owned(),
            left: left.clone(),
            right: right.clone(),
            held,
            left_out: LeftOut::nothing(),
        };
        let run = |program: &Program, paths: Vec<&_>| {
            let compiled = program.compiled().expect("the program compiles");
            asked(&compiled, paths).expect("the core reports nothing")
        };
        let left = run(
            &pair.left,
            pair.held.iter().flat_map(Held::left_paths).collect(),
        );
        let right = run(
            &pair.right,
            pair.held.iter().flat_map(Held::right_paths).collect(),
        );
        let side = |run| Side {
            default_roots: &[],
            run,
        };
        broken(&pair, &side(&left), &side(&right))
    };

    let bounds = "constraint n >= 3   constraint n <= 3";
    let given = Program::new(
        format!("structure def Asm {{ param n : Int = 3   {bounds} }}\n"),
        &["Asm"],
    );
    let solved = Program::new(
        format!("structure def Asm {{ param n : Int = auto   {bounds} }}\n"),
        &["Asm"],
    )
    .trying("Asm.n", &[Value::Int(3)]);
    let solves = || {
        vec![
            Held::at("Asm.n"),
            Held::at("Asm/summary"),
            Held::NoMoreSolves,
        ]
    };
    let added_solve = judged(&given, &solved, solves());
    assert_eq!(added_solve.len(), 1, "{added_solve:?}");
    assert!(judged(&solved, &given, solves()).is_empty());

    let program = |member: &str| {
        Program::new(
            format!(
                "structure def Tag {{ param k : Int = 7 }}\nstructure def Asm {{ {member} }}\n"
            ),
            &["Asm"],
        )
    };
    let (sub, cell) = (program("sub s : Tag"), program("let s = 7"));
    let runs = || vec![Held::at("Asm/summary"), Held::SameBodyRuns];
    let by_kind = judged(&sub, &cell, runs());
    assert_eq!(by_kind.len(), 1, "{by_kind:?}");
    assert!(
        by_kind[0].contains("instances.instance"),
        "the message names a kind whose runs differ: {by_kind:?}"
    );
    assert!(judged(&sub, &sub, runs()).is_empty());
}
