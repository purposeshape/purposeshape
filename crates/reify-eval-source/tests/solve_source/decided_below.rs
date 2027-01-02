//! The constraints that read an unknown decided below them, as a definition
//! records them for their reports (docs/prds/solve-on-the-core.md D20 and
//! 5.8, leaf ψ₅ #12089). A constraint that only checks is no defect, so
//! nothing is reported when its source compiles.

use std::path::Path;

use reify_core::{InstancePath, Severity};
use reify_eval_source::{Claim, Definition};

use crate::common::{accepted, entry_definition};

const WALL: &str = "structure def Wall { param rho : Real = 1   param t : Length = auto\n\
    constraint t >= 3mm   constraint t <= 9mm }\n";
const LEAF: &str = "structure def Leaf { param t : Length = auto   param w : Length = auto\n\
    constraint t >= 3mm   constraint w >= 3mm }\n\
    structure def Mid { sub leaf : Leaf }\n";

/// What `definition` of `source` records, each constraint as its path and
/// each unknown as its path, the definition deciding it, and its line, or
/// why it has none in parentheses.
fn recorded(source: &str, definition: &str) -> Vec<(String, Vec<String>)> {
    let output = accepted(Path::new("decided_below.ri"), source);
    let errors = output.diagnostics.iter();
    let errors: Vec<_> = errors.filter(|d| d.severity == Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:#?}\n{source}");
    assert!(output.warnings.is_empty(), "{:#?}", output.warnings);
    let name = entry_definition(definition);
    let found: &Definition = output.definitions.get(&name).expect("it is defined");
    let text = |steps: &[_]| {
        InstancePath::from_steps(name.clone(), steps.to_vec())
            .expect("a place below the instance")
            .to_string()
    };
    let constraints = found.constraint_reads.iter();
    constraints
        .map(|constraint| {
            let unknowns = constraint.unknowns.iter().map(|unknown| {
                let claim = match &unknown.claim {
                    Claim::Line(line) => line.clone(),
                    Claim::None(why) => format!("({why})"),
                };
                let decided_in = unknown.decided_in.name().as_str();
                format!("{} {decided_in} {claim}", text(&unknown.at))
            });
            (text(&constraint.at), unknowns.collect())
        })
        .collect()
}

/// `Asm`, of `source`'s definitions and its own `body`, records `expected`.
fn assert_recorded(source: &str, body: &str, expected: &[(&str, &[&str])]) {
    let source = format!("{source}structure def Asm {{ {body} }}\n");
    let recorded = recorded(&source, "Asm");
    let expected: Vec<(String, Vec<String>)> = expected
        .iter()
        .map(|(at, unknowns)| {
            let unknowns = unknowns.iter().map(ToString::to_string).collect();
            (at.to_string(), unknowns)
        })
        .collect();
    assert_eq!(recorded, expected, "{source}");
}

#[test]
fn a_constraint_lists_each_unknown_decided_below_with_its_line() {
    assert_recorded(
        WALL,
        "sub a : Wall { rho = 2 }   sub b : Wall { rho = 3 }\n\
         constraint self.a.t + self.b.t >= 14mm",
        &[(
            "Asm/constraint[0]",
            &[
                "Asm.a.t Wall sub a : Wall { rho = 2   t = auto }",
                "Asm.b.t Wall sub b : Wall { rho = 3   t = auto }",
            ],
        )],
    );
    assert_recorded(
        LEAF,
        "param load : Length   sub m : Mid\n\
         constraint load >= 1mm   constraint self.m.leaf.t <= load",
        &[(
            "Asm/constraint[1]",
            &["Asm.m.leaf.t Leaf sub m : Mid { leaf.t = auto }"],
        )],
    );
}

/// Each entry stands alone, so two unknowns of one sub have a line each.
#[test]
fn two_unknowns_of_one_sub_have_a_line_each() {
    assert_recorded(
        LEAF,
        "sub p : Leaf   constraint self.p.t >= self.p.w",
        &[(
            "Asm/constraint[0]",
            &[
                "Asm.p.t Leaf sub p : Leaf { t = auto }",
                "Asm.p.w Leaf sub p : Leaf { w = auto }",
            ],
        )],
    );
}

#[test]
fn a_constraint_over_what_its_definition_decides_lists_nothing() {
    assert_recorded(
        WALL,
        "sub a : Wall { t = auto }   param u : Length = auto   constraint self.a.t >= u",
        &[],
    );
    assert_eq!(recorded(WALL, "Wall"), []);
}

#[test]
fn a_guard_and_an_applied_definitions_arguments_are_read() {
    assert_recorded(
        WALL,
        "param u : Length = auto   sub a : Wall {}   constraint u >= 1mm where self.a.t > 5mm",
        &[(
            "Asm/constraint[0]",
            &["Asm.a.t Wall sub a : Wall { t = auto }"],
        )],
    );
    assert_recorded(
        &format!("{WALL}constraint def Thick {{ param of : Length   of >= 5mm }}\n"),
        "sub a : Wall   constraint Thick(of: self.a.t)",
        &[(
            "Asm/constraint[0]",
            &["Asm.a.t Wall sub a : Wall { t = auto }"],
        )],
    );
}

/// A constraint in a sub's braces is the writer's line, at the sub's
/// braces' own numbers.
#[test]
fn a_constraint_in_braces_is_recorded_on_its_writer() {
    assert_recorded(
        LEAF,
        "sub m : Mid { constraint 1mm <= 2mm   constraint leaf.t <= 7mm }",
        &[(
            "Asm.m/braces/constraint[1]",
            &[
                "Asm.m.leaf.t Leaf sub m : Mid { constraint 1mm <= 2mm   constraint leaf.t <= 7mm   \
               leaf.t = auto }",
            ],
        )],
    );
}

#[test]
fn an_unknown_no_line_claims_says_why() {
    assert_recorded(
        LEAF,
        "let v = Mid()   constraint v.leaf.t <= 7mm",
        &[(
            "Asm/constraint[0]",
            &[
                "Asm.v.leaf.t Leaf (v is a value and a call takes no path yet; declare it as a sub \
               to decide it here)",
            ],
        )],
    );
}

/// What the source settles is listed beside what it does not; a parameter
/// given under a guard over a default written `auto` is not settled.
#[test]
fn what_is_certain_is_listed_beside_what_is_not() {
    assert_recorded(
        WALL,
        "param on : Bool = true   sub a : Wall   sub b : Wall { t = 4mm where self.on }\n\
         constraint self.a.t + self.b.t <= 20mm",
        &[(
            "Asm/constraint[0]",
            &["Asm.a.t Wall sub a : Wall { t = auto }"],
        )],
    );
}
