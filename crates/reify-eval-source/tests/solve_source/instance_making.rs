//! Rule B's test (design 15.1, rule B's first bullet): whether a unit may
//! make instances. It may where it constructs one, calls a function written
//! in source, holds a value of function type, or calls a built-in whose
//! result may hold a structure, unless that built-in only selects or passes
//! a value along.
//!
//! No built-in whose result is a structure value compiles in a small
//! source, and `filter`, `max_by` and their kin take a function argument,
//! which alone makes a unit one that may make instances; so the closed
//! list of selecting built-ins is covered by the implementation only.

use std::path::Path;

use reify_eval_source::{SourceOutput, Unit};

use crate::common::{accepted, entry_definition};

const SOURCE: &str = "structure def Plate { param t : Length }\n\
                      fn mk() -> Plate { Plate(t: 1mm) }\n\
                      fn two() -> Length { 2mm }\n\
                      structure def Asm {\n    param w : Length = 2mm\n    param xs : List<Length> \
                      = [1mm, 2mm]\n    let made = Plate(t: 1mm)\n    let called = mk()\n    let \
                      plain_call = two()\n    let f = |i : Int| i * 2\n    let x = w * 2\n    let \
                      first = xs[0]\n    let literal = 3mm\n    constraint Plate(t: w).t > 1mm\n}\n";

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
