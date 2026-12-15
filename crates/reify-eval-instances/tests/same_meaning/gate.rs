//! The walk: every law, and the places of one definition.

use reify_core::InstancePath;
use reify_ir::Value;

use crate::asked::asked;
use crate::judge::{Broken, Differing, Group, Side, broken};
use crate::laws::{
    added_constraint, added_purpose, braces_constraint, equal_content, extracted_let, false_guard,
    function_call, guard_spelling, member_order, naming_a_value, naming_an_unknown, operand_order,
    outside_an_instance, quantifier, recursion, unread_member,
};
use crate::pair::{Added, Held, LeftOut, Pair};
use crate::places;
use crate::program::{Program, path};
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
fn nothing_outside_an_instance_steers_it() {
    walked(&outside_an_instance::LAW);
}

#[test]
fn a_purpose_changes_no_value() {
    walked(&added_purpose::LAW);
}

#[test]
fn a_member_under_a_false_guard_changes_nothing_outside_itself() {
    walked(&false_guard::LAW);
}

#[test]
fn adding_a_member_nobody_reads_changes_nothing() {
    walked(&unread_member::LAW);
}

#[test]
fn a_constraint_that_does_not_bear_leaves_the_rest_stable() {
    walked(&added_constraint::LAW);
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
    assert_eq!(broken_alone(&pair).len(), 3);
}

/// What runs is judged too: a right program that runs a solve the left
/// does not breaks `NoMoreSolves`, and two programs whose bodies differ by
/// kind break `SameBodyRuns`, while each program against itself breaks
/// neither.
#[test]
fn solve_and_body_run_counts_are_judged() {
    let judged = |left: &Program, right: &Program, held: Vec<Held>| {
        broken_alone(&Pair {
            what: "a judge test".to_owned(),
            left: left.clone(),
            right: right.clone(),
            held,
            left_out: LeftOut::nothing(),
        })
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
    let Differing::Kinds(kinds) = &by_kind[0].differing else {
        panic!("the two programs' runs differ by kind: {by_kind:?}");
    };
    assert!(kinds.contains(&"instances.instance"), "{kinds:?}");
    assert!(judged(&sub, &sub, runs()).is_empty());
}

/// A pair cannot hold that its two programs run the same bodies while it
/// asks the right program for a thing it adds, since the left is not
/// asked for it.
#[test]
#[should_panic(expected = "so their body runs do not correspond")]
fn the_same_body_runs_are_not_held_where_the_right_program_adds_a_thing() {
    let program = |added: &str| {
        Program::new(
            format!("structure def Asm {{ param t : Length = 5mm{added} }}\n"),
            &["Asm"],
        )
    };
    broken_alone(&Pair {
        what: "a judge test".to_owned(),
        left: program(""),
        right: program("   let e = t"),
        held: vec![Held::at("Asm.t"), Held::SameBodyRuns],
        left_out: LeftOut {
            class: false,
            added: vec![Added::Cell(path("Asm.e"))],
        },
    });
}

/// Nor while it asks each program for another path.
#[test]
#[should_panic(expected = "so their body runs do not correspond")]
fn the_same_body_runs_are_not_held_between_other_paths() {
    let program = Program::new(
        "structure def Asm { param t : Length = 5mm   param u : Length = 5mm }\n",
        &["Asm"],
    );
    broken_alone(&Pair {
        what: "a judge test".to_owned(),
        left: program.clone(),
        right: program,
        held: vec![Held::between("Asm.t", "Asm.u"), Held::SameBodyRuns],
        left_out: LeftOut::nothing(),
    });
}

/// The judge holds a summary exactly with what the right program adds: a
/// constraint's verdict in the constraints group, a sub's summary group for
/// group, a purpose instance's summary in the purposes group, and a cell
/// that failed among the members. Each added thing left out of the list
/// breaks the summary in its own group, so the accounting is no rubber
/// stamp.
#[test]
fn a_summary_is_held_with_what_the_right_program_adds_counted() {
    let program = |purpose: &str, added: &str| {
        Program::new(
            format!(
                "structure def Check {{ param x : Length   constraint x >= 3mm }}\n{purpose}\
                 structure def Asm {{\n    param t : Length = 2mm\n    sub g : Check {{ x = 5mm }}\n    \
                 let rc : Bool = not rd\n    let rd : Bool = not rc\n{added}}}\n"
            ),
            &["Asm"],
        )
    };
    let left = program("", "");
    let right = program(
        "purpose robust(subject : Structure) { constraint subject.t >= 3mm }\n",
        "    constraint t >= 3mm\n    sub c : Check { x = self.t }\n    purpose robust(self)\n    \
         let e = rc\n",
    );
    let added = [
        (
            Added::Verdict(path("Asm/constraint[0]")),
            Group::Constraints,
        ),
        (Added::Instance(path("Asm.c")), Group::Constraints),
        (Added::Purpose(path("Asm/purpose[0]")), Group::Purposes),
        (Added::Cell(path("Asm.e")), Group::Members),
    ];
    let pair = |added: Vec<Added>| Pair {
        what: "a judge test".to_owned(),
        left: left.clone(),
        right: right.clone(),
        held: vec![Held::at("Asm/summary")],
        left_out: LeftOut {
            class: false,
            added,
        },
    };
    let every = broken_alone(&pair(
        added.iter().map(|(added, _)| added.clone()).collect(),
    ));
    assert!(every.is_empty(), "{every:?}");
    for (dropped, group) in &added {
        let rest = added
            .iter()
            .filter(|(added, _)| added != dropped)
            .map(|(added, _)| added.clone())
            .collect();
        let broken = broken_alone(&pair(rest));
        assert_eq!(broken.len(), 1, "without {dropped:?}: {broken:?}");
        assert_eq!(
            broken[0].differing,
            Differing::Groups(vec![*group]),
            "without {dropped:?}: {broken:?}"
        );
    }
}

/// What `pair`'s two programs, each asked once on a fresh host, the left
/// for what is held and the right for that and the things it adds, break
/// of what the pair holds.
fn broken_alone(pair: &Pair) -> Vec<Broken> {
    let run = |program: &Program, paths: Vec<InstancePath>| {
        let compiled = program.compiled().expect("the program compiles");
        asked(&compiled, &paths).expect("the core reports nothing")
    };
    let left = run(&pair.left, pair.left_paths());
    let right = run(&pair.right, pair.right_paths());
    let side = |run| Side {
        default_roots: &[],
        run,
    };
    broken(pair, &side(&left), &side(&right))
}
