//! The expression-value helper's contract (`reify_test_support::expr_value`):
//! reify-expr's evaluator over the check-faithful program's entry cells.
//!
//! Every case asserts a typed `reify_ir::Value`, and the Bool-reducing cases
//! (`(…) == 5mm`) discriminate: a wrong undef gives `undef == 5mm`, which is
//! undef, and a wrong number gives `false`, so neither reads as `true`.
//!
//! Compiled only with the `expr-value` feature (the workspace build enables it
//! through reify-spec-conformance's dev-dependency; on its own:
//! `cargo test -p reify-test-support --features expr-value --test expr_value`).

#![cfg(feature = "expr-value")]

use reify_ir::Value;
use reify_test_support::check_faithful::check_source_as;
use reify_test_support::expr_value::let_value;

/// The value of `name` in `source`, checked as `<module>.ri`.
fn value_of(module: &str, source: &str, name: &str) -> Result<Value, String> {
    let_value(&check_source_as(module, source), name)
}

#[track_caller]
fn assert_undef(v: Result<Value, String>) {
    match v {
        Ok(Value::Undef) => {}
        other => panic!("expected Ok(Undef), got {other:?}"),
    }
}

#[track_caller]
fn assert_bool(v: Result<Value, String>, expected: bool) {
    match v {
        Ok(Value::Bool(b)) => assert_eq!(b, expected),
        other => panic!("expected Ok(Bool({expected})), got {other:?}"),
    }
}

#[test]
fn true_and_an_unset_bool_is_undef() {
    let src = "module kleene\n\nstructure def K {\n    param u : Bool\n    let r : Bool = true and u\n}\n";
    assert_undef(value_of("kleene", src, "r"));
}

#[test]
fn false_and_an_unset_bool_is_false() {
    let src = "module kleene\n\nstructure def K {\n    param u : Bool\n    let r : Bool = false and u\n}\n";
    assert_bool(value_of("kleene", src, "r"), false);
}

#[test]
fn a_determined_condition_selects_its_branch_whatever_the_other_is() {
    let src = "module cond\n\nstructure def C {\n    param w : Length\n    let r : Bool = (if true then 5mm else w) == 5mm\n}\n";
    assert_bool(value_of("cond", src, "r"), true);
}

#[test]
fn a_defaultless_param_reads_undef() {
    let src = "module unset\n\nstructure def U {\n    param u : Bool\n}\n";
    assert_undef(value_of("unset", src, "u"));
}

/// A single declaration-order pass would read `later` as undef, so `r`
/// would be `undef and true`, which is undef: only the fixpoint gives true.
/// `later` is a defaulted param: the front end does not yet type a forward
/// read of a later `let` (#6584 owns that), so a let cannot be the later cell.
#[test]
fn a_let_reading_a_later_cell_still_evaluates() {
    let src = "module order\n\nstructure def O {\n    let r : Bool = later and true\n    param later : Bool = true\n}\n";
    assert_bool(value_of("order", src, "r"), true);
}

/// The function table holds the module's own functions: `five(2mm)` is
/// entered and gives 5mm. A call the table could not resolve would give
/// undef, and `undef == 5mm` is undef.
#[test]
fn a_user_function_on_a_defined_argument_is_entered() {
    let src = "module funcs\n\nfn five(x : Length) -> Length { 5mm }\n\nstructure def F {\n    let r : Bool = five(2mm) == 5mm\n}\n";
    assert_bool(value_of("funcs", src, "r"), true);
}

/// `eval_expr` over a value map is the old engine's reader, under which a
/// user function is not entered with an undefined argument. Spec §9.2.7, as
/// amended by instances-on-the-core D10(d), enters it (`five(u)` is 5mm);
/// only the new core's pending reader does. The helper reports the reader's
/// answer, so the §9.2.7 fixture is where that divergence is judged.
#[test]
fn a_user_function_on_an_unset_argument_is_strict_under_the_old_reader() {
    let src = "module funcs\n\nfn five(x : Length) -> Length { 5mm }\n\nstructure def F {\n    param u : Length\n    let r : Bool = five(u) == 5mm\n}\n";
    assert_undef(value_of("funcs", src, "r"));
}

#[test]
fn an_unknown_name_is_an_error_naming_it() {
    let src = "module named\n\nstructure def N {\n    let r : Bool = true\n}\n";
    let err = value_of("named", src, "no_such_cell").expect_err("no cell has that name");
    assert!(err.contains("no_such_cell"), "{err}");
}

#[test]
fn a_source_with_a_compile_error_is_an_error() {
    let src = "module broken\n\nstructure def B {\n    let r : Bool = nope_alpha\n}\n";
    let err = value_of("broken", src, "r").expect_err("the source does not compile");
    assert!(!err.is_empty());
    let unparsed = value_of("unparsed", "structure def {\n", "r").expect_err("no parse");
    assert!(!unparsed.is_empty());
}

#[test]
fn a_name_two_structures_define_is_ambiguous() {
    let src = "module twice\n\nstructure def A {\n    let r : Bool = true\n}\n\nstructure def B {\n    let r : Bool = false\n}\n";
    let err = value_of("twice", src, "r").expect_err("two templates define `r`");
    assert!(err.contains("ambiguous"), "{err}");
    assert!(err.contains('A') && err.contains('B'), "{err}");
}
