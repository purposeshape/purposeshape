//! The constraints that read an unknown decided below them, as a definition
//! records them for their reports (docs/prds/solve-on-the-core.md D20 and
//! 5.8, leaf ψ₅ #12089). A constraint that only checks is no defect, so
//! nothing is reported when its source compiles.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, InstancePath, Severity};
use reify_eval_source::{Claim, Definition, SourceOutput};

use crate::common::{accepted, entry_definition};

const WALL: &str = "structure def Wall { param rho : Real = 1   param t : Length = auto\n\
    constraint t >= 3mm   constraint t <= 9mm }\n";
const LEAF: &str = "structure def Leaf { param t : Length = auto   param w : Length = auto\n\
    constraint t >= 3mm   constraint w >= 3mm }\n\
    structure def Mid { sub leaf : Leaf }\n";

/// A constraint's path, and for each unknown it reads the text
/// [`recorded_in`] gives.
type Recorded = (String, Vec<String>);

/// What `definition` of `source`, which compiles, records.
fn recorded(source: &str, definition: &str) -> Vec<Recorded> {
    let output = accepted(Path::new("decided_below.ri"), source);
    let errors = errors(&output);
    assert!(errors.is_empty(), "{errors:#?}\n{source}");
    assert!(output.warnings.is_empty(), "{:#?}", output.warnings);
    recorded_in(&output, definition)
}

fn errors(output: &SourceOutput) -> Vec<&Diagnostic> {
    let all = output.diagnostics.iter();
    all.filter(|d| d.severity == Severity::Error).collect()
}

/// What `definition` of `output` records, each constraint as its path and
/// each unknown as its path, the definition deciding it, and its line, or
/// why it has none in parentheses.
fn recorded_in(output: &SourceOutput, definition: &str) -> Vec<Recorded> {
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
    assert_eq!(recorded(&source, "Asm"), owned(expected), "{source}");
}

fn owned(expected: &[(&str, &[&str])]) -> Vec<Recorded> {
    let owned = |(at, unknowns): &(&str, &[&str])| {
        let unknowns = unknowns.iter().map(ToString::to_string).collect();
        (at.to_string(), unknowns)
    };
    expected.iter().map(owned).collect()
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

/// A sub declared in two branches: a constraint in the braces of one
/// declaration has that declaration's line, whichever of them has braces
/// and whatever each is a sub of.
#[test]
fn a_constraint_in_braces_has_the_line_of_the_declaration_it_is_written_in() {
    const AT: &str = "Asm.m/braces/constraint[0]";
    let other = format!("{LEAF}structure def Other {{ sub part : Leaf }}\n");
    for (then, otherwise, expected) in [
        (
            "sub m : Mid { constraint leaf.t <= 7mm }",
            "sub m : Mid { constraint leaf.t <= 8mm }",
            [
                "Asm.m.leaf.t Leaf sub m : Mid { constraint leaf.t <= 7mm   leaf.t = auto }",
                "Asm.m.leaf.t Leaf sub m : Mid { constraint leaf.t <= 8mm   leaf.t = auto }",
            ]
            .as_slice(),
        ),
        (
            "sub m : Mid { constraint leaf.t <= 7mm }",
            "sub m : Mid",
            &["Asm.m.leaf.t Leaf sub m : Mid { constraint leaf.t <= 7mm   leaf.t = auto }"],
        ),
        (
            "sub m : Mid",
            "sub m : Mid { constraint leaf.t <= 8mm }",
            &["Asm.m.leaf.t Leaf sub m : Mid { constraint leaf.t <= 8mm   leaf.t = auto }"],
        ),
        (
            "sub m : Mid { constraint leaf.t <= 7mm }",
            "sub m : Other { constraint part.t <= 8mm }",
            &[
                "Asm.m.leaf.t Leaf sub m : Mid { constraint leaf.t <= 7mm   leaf.t = auto }",
                "Asm.m.part.t Leaf sub m : Other { constraint part.t <= 8mm   part.t = auto }",
            ],
        ),
    ] {
        let body = format!("param on : Bool = true   where on {{ {then} }} else {{ {otherwise} }}");
        let each: Vec<&[&str]> = expected.iter().map(std::slice::from_ref).collect();
        let expected: Vec<_> = each.into_iter().map(|unknown| (AT, unknown)).collect();
        assert_recorded(&other, &body, &expected);
    }
}

/// An entry's declarations are told apart by its key, not by where in its
/// braces each stands.
#[test]
fn a_constraint_in_an_entry_has_the_line_of_the_entry_it_is_written_in() {
    assert_recorded(
        LEAF,
        "param on : Bool = true\n\
         where on { sub m : Keyed<Mid> { \"k\" => { constraint leaf.t <= 7mm } } } else {\n\
         sub m : Keyed<Mid> { \"j\" => {}   \"k\" => { constraint leaf.t <= 8mm } } }",
        &[
            (
                "Asm.m[\"k\"]/braces/constraint[0]",
                &["Asm.m[\"k\"].leaf.t Leaf \"k\" => { constraint leaf.t <= 7mm   leaf.t = auto }"],
            ),
            (
                "Asm.m[\"k\"]/braces/constraint[0]",
                &["Asm.m[\"k\"].leaf.t Leaf \"k\" => { constraint leaf.t <= 8mm   leaf.t = auto }"],
            ),
        ],
    );
}

/// Two traits that declare one sub.
#[test]
fn a_constraint_in_the_braces_of_a_traits_sub_has_that_traits_line() {
    let source = format!(
        "{LEAF}trait A {{ sub m : Mid {{ constraint leaf.t <= 7mm }} }}\n\
         trait B {{ sub m : Mid {{ constraint leaf.t <= 8mm }} }}\n\
         structure def Asm : A + B {{}}\n"
    );
    assert_eq!(
        recorded(&source, "Asm"),
        owned(&[
            (
                "Asm.m/braces/constraint[0]",
                &["Asm.m.leaf.t Leaf sub m : Mid { constraint leaf.t <= 7mm   leaf.t = auto }"],
            ),
            (
                "Asm.m/braces/constraint[0]",
                &["Asm.m.leaf.t Leaf sub m : Mid { constraint leaf.t <= 8mm   leaf.t = auto }"],
            ),
        ])
    );
}

/// These reports run on a source that is refused too: a second declaration
/// of the name, one that is no sub with a text of its own included, leaves
/// the error that refuses it and the line of the declaration read.
#[test]
fn a_sub_declared_again_by_mistake_keeps_its_own_line() {
    let own = owned(&[(
        "Asm.m/braces/constraint[0]",
        &["Asm.m.leaf.t Leaf sub m : Mid { constraint leaf.t <= 7mm   leaf.t = auto }"],
    )]);
    let definitions = LEAF.replace(
        "sub leaf : Leaf",
        "param x : Length = 1mm   sub leaf : Leaf",
    );

    let source = format!(
        "{definitions}structure def Asm {{ sub m : Mid {{ constraint leaf.t <= 7mm }}\n\
         sub m : Mid {{ x = 2mm }} }}\n"
    );
    let output = accepted(Path::new("decided_below.ri"), &source);
    let [error] = errors(&output)[..] else {
        panic!("one error: {:#?}\n{source}", output.diagnostics);
    };
    let twice = DiagnosticCode::OneNameDeclaredTwiceInOneContext;
    assert_eq!(error.code, Some(twice), "{error:#?}");
    assert_eq!(recorded_in(&output, "Asm"), own, "{source}");

    let source = format!(
        "{definitions}structure def Asm {{ sub a : Leaf\n\
         sub m = mirror of a across plane_yz {{ }}\n\
         sub m : Mid {{ constraint leaf.t <= 7mm }} }}\n"
    );
    let output = accepted(Path::new("decided_below.ri"), &source);
    assert!(!errors(&output).is_empty(), "a derived sub is refused");
    assert_eq!(recorded_in(&output, "Asm"), own, "{source}");
}

/// A name that is a value and a sub is read through the value alone, as a
/// line's first step and as a later one.
#[test]
fn a_value_that_shares_its_name_with_a_sub_is_no_sub() {
    for (source, unknown) in [
        (
            format!(
                "{LEAF}structure def Asm {{ sub v : Leaf   let v = Mid()\n\
                 constraint self.v.leaf.t <= 7mm }}\n"
            ),
            "Asm.v.leaf.t Leaf (v is a value and a call takes no path yet; declare it as a sub to \
             decide it here)",
        ),
        (
            format!(
                "{LEAF}structure def Two {{ sub v : Leaf   let v = Mid() }}\n\
                 structure def Asm {{ sub m : Two   constraint self.m.v.leaf.t <= 7mm }}\n"
            ),
            "Asm.m.v.leaf.t Leaf (m.v is a value and a call takes no path yet; declare it as a \
             sub to decide it here)",
        ),
    ] {
        let output = accepted(Path::new("decided_below.ri"), &source);
        assert!(!errors(&output).is_empty(), "two members named `v`");
        let expected = owned(&[("Asm/constraint[0]", &[unknown])]);
        assert_eq!(recorded_in(&output, "Asm"), expected, "{source}");
    }
}

/// A value a `let` in a sub's braces makes is named by its cell's path, and
/// told apart from one the definition's text makes: braces hold no sub.
#[test]
fn an_unknown_in_a_value_braces_make_is_named_by_its_cell() {
    const WHY: &str = "which hold no sub; declare it as a sub outside them to decide it here)";
    assert_recorded(
        LEAF,
        "sub m : Mid { let v = Leaf()   constraint v.t <= 7mm }",
        &[(
            "Asm.m/braces/constraint[0]",
            &[&format!(
                "Asm.m/braces.v.t Leaf (v is a value in the braces of m, {WHY}"
            )],
        )],
    );
    assert_recorded(
        LEAF,
        "sub ms : Keyed<Mid> { \"k\" => { let v = Leaf()   constraint v.t <= 7mm } }",
        &[(
            "Asm.ms[\"k\"]/braces/constraint[0]",
            &[&format!(
                "Asm.ms[\"k\"]/braces.v.t Leaf (v is a value in the braces of ms[\"k\"], {WHY}"
            )],
        )],
    );
    // An alias goes on to the sub, which a line claims.
    assert_recorded(
        LEAF,
        "sub m : Mid { let v = leaf   constraint v.t <= 7mm }",
        &[(
            "Asm.m/braces/constraint[0]",
            &[
                "Asm.m.leaf.t Leaf sub m : Mid { let v = leaf   constraint v.t <= 7mm   leaf.t = \
               auto }",
            ],
        )],
    );
}

/// The value is met from further out too: through an argument the braces
/// give, and in braces below the line's own sub.
#[test]
fn a_value_braces_make_is_met_through_an_argument_they_give() {
    const WHY: &str = "which hold no sub; declare it as a sub outside them to decide it here)";
    let given = LEAF.replace("sub leaf : Leaf", "param x : Length   sub leaf : Leaf");
    let source = format!(
        "{given}structure def Outer {{ sub m : Mid {{ let v = Leaf()   x = v.t }} }}\n\
         structure def Asm {{ sub o : Outer   sub m : Mid {{ let v = Leaf()   x = v.t }}\n\
         constraint self.m.x <= 7mm   constraint self.o.m.x <= 7mm }}\n"
    );
    assert_eq!(
        recorded(&source, "Asm"),
        owned(&[
            (
                "Asm/constraint[0]",
                &[&format!(
                    "Asm.m/braces.v.t Leaf (v is a value in the braces of m, {WHY}"
                )],
            ),
            (
                "Asm/constraint[1]",
                &[&format!(
                    "Asm.o.m/braces.v.t Leaf (v is a value in the braces of o.m, {WHY}"
                )],
            ),
        ])
    );
}
