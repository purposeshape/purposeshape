//! The reference's record of what each node read (`Reference::reads_of`),
//! in the form the core tells a host (PRD 12.2, leaf υ): for each ref, the
//! declaration of each declarer a passed binding walked through, then the
//! input or the place it named; then each child a call's run declared and
//! read.

use reify_eval_core::Read;

use super::*;

const NOTHING: &[Read] = &[];

/// What the reference records the node at `path` read, once it is asked
/// for `path` alone.
fn reads_once_answered(design: &Inputs, path: &ModelPath) -> Vec<Read> {
    let mut reference = Reference::new(design.clone());
    reference.answer(path).expect("the design is valid");
    reference.reads_of(path).to_vec()
}

fn answer_read(path: &ModelPath) -> Read {
    Read::Answer(path.to_core())
}

fn input_read(name: &str) -> Read {
    Read::Input(named(name).to_core())
}

fn declaration_read(path: &ModelPath) -> Read {
    Read::Declaration(path.to_core())
}

/// Root scope `r` holding the cell a over "x" and the scope inner, whose
/// own bindings "src", a, and "key", the input "y", its member c reads
/// through passed bindings. c also reads its sibling d, "y" and a
/// constant.
fn passing_r() -> Inputs {
    let mut inner = scope("inner.m");
    inner
        .bindings
        .insert(String::from("src"), declarer([step("a")]));
    inner.bindings.insert(String::from("key"), input("y"));
    let mut design = scope_r(
        members([(step("a"), cell([input("x")])), (step("inner"), inner)]),
        &[("x", 4), ("y", 1)],
    );
    let c = cell([
        declarer([step("d")]),
        input("y"),
        constant(int(2)),
        passed("src", []),
        passed("key", []),
    ]);
    design.insert(
        named("inner.m"),
        members([(step("d"), cell([input("x")])), (step("c"), c)]),
    );
    design
}

/// The constant names no place, nor do the unset bindings a cell asks for
/// after its last term ("5", "pick" and "divisor").
#[test]
fn a_cell_records_its_declaration_walks_inputs_and_places_in_the_order_it_read_them() {
    let inner = at("r", &["inner"]);
    assert_eq!(
        reads_once_answered(&passing_r(), &at("r", &["inner", "c"])),
        [
            answer_read(&at("r", &["inner", "d"])),
            input_read("y"),
            declaration_read(&inner),
            answer_read(&at("r", &["a"])),
            declaration_read(&inner),
            input_read("y"),
        ]
    );
}

/// The sites declare [2] before [1], so the run's order is not the steps'.
#[test]
fn a_call_s_record_ends_with_each_child_it_declared_and_read_in_the_order_it_read_them() {
    let calls = calls_value([
        site(&[2], false, 1, cell([])),
        site(&[1], true, 0, cell([])),
    ]);
    let design = call_r(over_a_and_b(), calls, &[("a", 2), ("b", 3)]);
    assert_eq!(
        reads_once_answered(&design, &at("r", &["p"])),
        [
            input_read("a"),
            input_read("b"),
            input_read("calls"),
            Read::Child(call_step(&[2], None)),
            Read::Child(call_step(&[1], Some(0))),
            Read::Child(call_step(&[1], Some(1))),
        ]
    );
}

#[test]
fn a_node_answered_cycle_on_a_ring_records_nothing_and_its_reader_off_the_ring_records_it() {
    let design = two_cell_ring([(step("c"), cell([declarer([step("a")])]))]);
    let mut reference = Reference::new(design);
    for name in ["c", "a", "b"] {
        reference
            .answer(&at("r", &[name]))
            .expect("the design is valid");
    }
    assert_eq!(reference.reads_of(&at("r", &["a"])), NOTHING);
    assert_eq!(reference.reads_of(&at("r", &["b"])), NOTHING);
    assert_eq!(
        reference.reads_of(&at("r", &["c"])),
        [answer_read(&at("r", &["a"]))]
    );
}

/// Under a depth setting of 1, r/inner/c is too deep; no root "nothing"
/// is declared.
#[test]
fn an_answer_no_body_produced_records_nothing() {
    let (deep, reader, missing) = (
        at("r", &["inner", "c"]),
        at("r", &["reader"]),
        at("nothing", &[]),
    );
    let mut reference = Reference::new(nested_r(Some(1)));
    for path in [&reader, &deep, &missing] {
        reference.answer(path).expect("the design is valid");
    }
    assert_eq!(reference.reads_of(&deep), NOTHING);
    assert_eq!(reference.reads_of(&missing), NOTHING);
    assert_eq!(reference.reads_of(&reader), [answer_read(&deep)]);
}

/// The child [1], asked first, is resolving when the call declares it, so
/// the call stops there and runs again from its start when asked.
#[test]
fn a_call_dropped_as_it_declared_a_child_and_run_again_records_only_its_last_run() {
    let calls = calls_value([
        site(&[1], false, 1, cell([])),
        site(&[2], false, 2, cell([])),
    ]);
    let design = call_r(over_a_and_b(), calls, &[("a", 2), ("b", 3)]);
    let p = at("r", &["p"]);
    let mut reference = Reference::new(design.clone());
    reference
        .answer(&p_child(call_step(&[1], None)))
        .expect("the design is valid");
    assert!(
        reference.dropped_calls().any(|call| *call == p),
        "the call stopped at the child"
    );
    reference.answer(&p).expect("the design is valid");
    let whole_run = [
        input_read("a"),
        input_read("b"),
        input_read("calls"),
        Read::Child(call_step(&[1], None)),
        Read::Child(call_step(&[2], None)),
    ];
    assert_eq!(reference.reads_of(&p), whole_run);
    assert_eq!(reads_once_answered(&design, &p), whole_run);
}

/// What it read in its trials, k and n, is what its trials rested on, not
/// a read of its own.
#[test]
fn a_solve_records_its_reads_before_its_first_trial() {
    let s = at("r", &["s"]);
    let mut reference = Reference::new(first_holding_r());
    reference.answer(&s).expect("the design is valid");
    assert!(!reference.trials(&s).is_empty(), "the solve ran trials");
    assert_eq!(reference.reads_of(&s), [input_read("problem")]);
}

/// The unknown's ref walks the passed binding "u" to inner's constant,
/// which names no place: the solve's failure, before any trial. The
/// declaration walked is not a read of its own.
#[test]
fn a_solve_whose_substitution_walked_a_passed_binding_records_only_its_own_reads() {
    let mut inner = scope("inner.m");
    inner
        .bindings
        .insert(String::from("u"), constant(int(1)));
    let mut design = solve_r(
        members([(step("inner"), inner)]),
        problem([vec![Part::Int(1)]], 1),
        &[],
    );
    let held = [
        (
            step("s"),
            solve(input("problem"), [passed("u", [])], [declarer([step("k")])]),
        ),
        (step("k"), cell([])),
    ];
    design.insert(named("inner.m"), members(held));
    let s = at("r", &["inner", "s"]);
    let mut reference = Reference::new(design);
    assert_eq!(
        reference.answer(&s),
        Ok(Expected {
            node: Some(COLD_SOLVE),
            outcome: Expect::Failure(Failure::NotSupposable {
                at: Ref::binding(unknown(0).as_str()),
            }),
        })
    );
    assert!(reference.trials(&s).is_empty(), "no trial opened");
    assert_eq!(reference.reads_of(&s), [input_read("problem")]);
}
