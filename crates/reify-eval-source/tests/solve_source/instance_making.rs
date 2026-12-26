//! Two tests of whether a unit may make instances.
//!
//! Rule B's test (design 15.1, rule B's first bullet), `may_make_instances`:
//! a unit may where it constructs one, calls a function written in source,
//! holds a value of function type, or calls a built-in whose result may hold
//! a structure, unless that built-in only selects or passes a value along.
//!
//! The finer test, `may_make_instances_looking_into_functions`, asks the same
//! question but looks into the bodies of the source functions the unit
//! reaches: a call makes an instance only where its callee may, by the same
//! per-node rule, or where a parameter or the result of a reached function
//! may hold a structure or a function (solve-on-the-core 5.6, #13040). A
//! parameter's default is looked into whether or not the call passes that
//! argument, so `default_call`, which passes every argument, may make one.
//!
//! The closed list of selecting built-ins is checked by the test of
//! `src/instance_making.rs`, against a source that calls each.

use std::path::Path;

use reify_eval_source::{SourceOutput, Unit};

use crate::common::{accepted, entry_definition};

const SOURCE: &str = "structure def Plate { param t : Length }\n\
                      fn mk() -> Plate { Plate(t: 1mm) }\n\
                      fn two() -> Length { 2mm }\n\
                      fn half(x : Length) -> Length { x / 2 }\n\
                      fn via(x : Length) -> Length { half(x) * 4 }\n\
                      fn hidden(v : Length) -> Length { let p = Plate(t: v); p.t }\n\
                      fn deep(v : Length) -> Length { hidden(v) }\n\
                      fn takes(p : Plate) -> Length { p.t }\n\
                      fn lam(x : Length) -> Length { let g = |y : Length| y * 2; g(x) }\n\
                      fn made_default(x : Length, k : Length = Plate(t: 2mm).t) -> Length { x + k \
                      }\n\
                      fn plain_default(x : Length, k : Length = 2mm) -> Length { x + k }\n\
                      structure def Asm {\n    param w : Length = 2mm\n    param xs : List<Length> \
                      = [1mm, 2mm]\n    let made = Plate(t: 1mm)\n    let called = mk()\n    let \
                      plain_call = two()\n    let f = |i : Int| i * 2\n    let x = w * 2\n    let \
                      first = xs[0]\n    let literal = 3mm\n    let via_call = via(w)\n    let \
                      hidden_call = hidden(w)\n    let deep_call = deep(w)\n    let takes_call = \
                      takes(made)\n    let lambda_call = lam(w)\n    let default_call = \
                      made_default(w, 3mm)\n    let plain_default_call = plain_default(w)\n    \
                      constraint Plate(t: w).t > 1mm\n}\n";

fn compiled() -> SourceOutput {
    accepted(Path::new("instance_making.ri"), SOURCE)
}

/// The unit of the member `name` of `Asm`, or of its first constraint for
/// `None`.
fn unit_of<'o>(output: &'o SourceOutput, name: Option<&str>) -> &'o Unit {
    let asm = output
        .definitions
        .get(&entry_definition("Asm"))
        .expect("the source defines Asm");
    let member = asm
        .members
        .iter()
        .find(|member| member.name.as_ref().map(|n| n.as_str()) == name)
        .unwrap_or_else(|| panic!("Asm declares {name:?}"));
    asm.units
        .get(member.unit.unwrap_or_else(|| panic!("{name:?} has a unit")))
}

#[test]
fn a_unit_that_constructs_calls_a_source_function_or_holds_a_function_may_make_instances() {
    let output = compiled();
    for name in ["made", "called", "plain_call", "f"] {
        assert!(
            unit_of(&output, Some(name)).may_make_instances(),
            "`{name}` may make instances"
        );
    }
    assert!(
        unit_of(&output, None).may_make_instances(),
        "a constructor in an operand of a constraint may make instances"
    );
}

#[test]
fn a_unit_that_computes_selects_or_is_a_literal_makes_none() {
    let output = compiled();
    for name in ["x", "first", "literal"] {
        assert!(
            !unit_of(&output, Some(name)).may_make_instances(),
            "`{name}` makes no instance"
        );
    }
}

#[test]
fn looking_into_functions_a_call_makes_an_instance_only_where_its_callee_may() {
    let output = compiled();
    for name in [
        "called",
        "hidden_call",
        "deep_call",
        "takes_call",
        "lambda_call",
        "default_call",
        "made",
        "f",
    ] {
        assert!(
            unit_of(&output, Some(name)).may_make_instances_looking_into_functions(),
            "`{name}` may make instances, looking into the functions it reaches"
        );
    }
    assert!(
        unit_of(&output, None).may_make_instances_looking_into_functions(),
        "a constructor in an operand of a constraint may make instances"
    );
    for name in [
        "plain_call",
        "via_call",
        "plain_default_call",
        "x",
        "first",
        "literal",
    ] {
        assert!(
            !unit_of(&output, Some(name)).may_make_instances_looking_into_functions(),
            "`{name}` makes no instance, looking into the functions it reaches"
        );
    }
}
