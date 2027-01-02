//! The hint of a constraint, asked of the host on the reference's answers
//! (docs/prds/solve-on-the-core.md D20 and 5.8, leaf ψ₅ #12089): what it
//! names where the constraint is violated or undetermined, in whichever
//! instance and braces the constraint is, and that there is none where the
//! constraint holds, where the unknown is given from further out, and where
//! the path holds no verdict. Each is asked before and after the verdict.

use reify_core::{DiagnosticCode, InstancePath};
use reify_eval_instances::{HintAnswer, HostAnswer, Settings, VerdictAnswer};
use reify_eval_source::Claim;
use reify_ir::Value;

use crate::ordered_answers::{candidates, mm};
use crate::scenario_builders::{compiled, in_entry, path};
use crate::solving::{Solving, load, solve_host, solve_kinds};

const LEAF: &str = "structure def Leaf { param t : Length = auto   constraint t >= 3mm   \
                    constraint t <= 9mm }\n\
                    structure def Mid { sub leaf : Leaf   constraint self.leaf.t >= 20mm }\n";

/// What the reference tries for every unknown: the default's value, and
/// values on either side of each end of the stretch it is the middle of.
const TRIED: [f64; 5] = [2.0, 3.0, 6.0, 9.0, 10.0];

/// The hint of the constraint at `at` of `source`, whose unknowns are
/// `unknowns`; the same asked before its verdict and after it, each on a
/// fresh host. The verdict is `verdict`, where it is one.
fn hint(
    source: &str,
    unknowns: &[&str],
    at: &str,
    verdict: impl Fn(&HostAnswer) -> bool,
) -> Option<HintAnswer> {
    let at = path(at);
    let tried: Vec<Value> = TRIED.into_iter().map(mm).collect();
    let lists: Vec<(&str, &[Value])> = unknowns.iter().map(|at| (*at, &tried[..])).collect();
    let listed = candidates(&lists);
    let asked = |hint_first: bool| {
        let mut host = solve_host();
        let definitions = compiled(source);
        let loaded = load(
            &mut host,
            &definitions,
            &solve_kinds(),
            &[in_entry(at.root().name().as_str())],
            &Settings::default(),
            &Solving::listing_any(Some(&listed)),
        );
        let hint = |host: &mut reify_eval_instances::Host| {
            host.hint(&loaded, &at)
                .unwrap_or_else(|error| panic!("`{at}` can be asked: {error}"))
        };
        let first = hint_first.then(|| hint(&mut host));
        let answer = host.answer(&loaded, &at).expect("the path can be asked");
        assert!(verdict(&answer), "`{at}` answered {answer:?}\n{source}");
        first.unwrap_or_else(|| hint(&mut host))
    };
    let first = asked(true);
    assert_eq!(first, asked(false), "`{at}` in either order\n{source}");
    first
}

fn violated(answer: &HostAnswer) -> bool {
    *answer == HostAnswer::Verdict(VerdictAnswer::Violated)
}

fn undetermined(answer: &HostAnswer) -> bool {
    matches!(answer, HostAnswer::Verdict(VerdictAnswer::Undetermined(_)))
}

/// Each unknown of `hint` as its path below `root`, the definition deciding
/// it, and its line, or why it has none in parentheses.
fn texts(root: &str, hint: Option<HintAnswer>) -> Vec<String> {
    let Some(hint) = hint else {
        return Vec::new();
    };
    assert_eq!(
        hint.code(),
        DiagnosticCode::ConstraintReadsUnknownDecidedBelow
    );
    hint.unknowns
        .iter()
        .map(|unknown| {
            let at = InstancePath::from_steps(in_entry(root), unknown.at.clone())
                .expect("an unknown's place is a path");
            let claim = match &unknown.claim {
                Claim::Line(line) => line.clone(),
                Claim::None(why) => format!("({why})"),
            };
            format!("{at} {} {claim}", unknown.decided_in.name().as_str())
        })
        .collect()
}

#[test]
fn a_violated_constraint_names_each_unknown_decided_below() {
    let source = "structure def Wall { param rho : Real   param t : Length = auto   \
                  constraint t >= 3mm   constraint t <= 9mm }\n\
                  structure def Asm { sub a : Wall { rho = 2 }   sub b : Wall { rho = 3 }   \
                  constraint self.a.t + self.b.t >= 14mm }\n";
    let found = hint(
        source,
        &["Asm.a.t", "Asm.b.t"],
        "Asm/constraint[0]",
        violated,
    );
    assert_eq!(
        texts("Asm", found),
        [
            "Asm.a.t Wall sub a : Wall { rho = 2   t = auto }",
            "Asm.b.t Wall sub b : Wall { rho = 3   t = auto }",
        ]
    );
}

#[test]
fn an_undetermined_constraint_has_a_hint_and_a_satisfied_one_none() {
    let asm = |constraint: &str| {
        format!(
            "{LEAF}structure def Asm {{ param load : Length   sub a : Leaf   constraint {constraint} }}\n"
        )
    };
    let unknowns = ["Asm.a.t"];
    let found = hint(
        &asm("self.a.t <= load"),
        &unknowns,
        "Asm/constraint[0]",
        undetermined,
    );
    assert_eq!(
        texts("Asm", found),
        ["Asm.a.t Leaf sub a : Leaf { t = auto }"]
    );
    let holds = |answer: &HostAnswer| *answer == HostAnswer::Verdict(VerdictAnswer::Satisfied);
    let found = hint(
        &asm("self.a.t <= 10mm"),
        &unknowns,
        "Asm/constraint[0]",
        holds,
    );
    assert_eq!(found, None);
}

/// A constraint of an instance below is hinted in that instance's own
/// definition's text. What a path handed in from further out gives, a claim
/// or a value, the part does not decide, so there is no hint.
#[test]
fn an_instance_below_is_hinted_in_its_own_text_unless_given_from_further_out() {
    let at = "Asm.m/constraint[0]";
    let asm = |sub: &str| format!("{LEAF}structure def Asm {{ {sub} }}\n");
    let found = hint(&asm("sub m : Mid"), &["Asm.m.leaf.t"], at, violated);
    assert_eq!(
        texts("Asm", found),
        ["Asm.m.leaf.t Leaf sub leaf : Leaf { t = auto }"]
    );
    let given = asm("sub m : Mid { leaf.t = 5mm }");
    assert_eq!(hint(&given, &[], at, violated), None);
    // No value of `t` fits `Mid`'s own constraint once `Asm` decides it, so
    // its verdict is undetermined.
    let claimed = asm("sub m : Mid { leaf.t = auto }");
    let found = hint(&claimed, &["Asm/auto[m.leaf.t]"], at, |answer| {
        violated(answer) || undetermined(answer)
    });
    assert_eq!(found, None);
}

/// A constraint in braces is a line of the sub's writer.
#[test]
fn a_constraint_in_braces_is_hinted_in_its_writers_text() {
    let parts = "structure def Leaf { param t : Length = auto   constraint t >= 3mm   \
                 constraint t <= 9mm }\n\
                 structure def Mid { sub leaf : Leaf }\n";
    for (sub, at, unknown, line) in [
        (
            "sub m : Mid { constraint leaf.t >= 20mm }",
            "Asm.m/braces/constraint[0]",
            "Asm.m.leaf.t",
            "sub m : Mid { constraint leaf.t >= 20mm   leaf.t = auto }",
        ),
        (
            "sub ms : Keyed<Mid> { \"k\" => { constraint leaf.t >= 20mm } }",
            "Asm.ms[\"k\"]/braces/constraint[0]",
            "Asm.ms[\"k\"].leaf.t",
            "\"k\" => { constraint leaf.t >= 20mm   leaf.t = auto }",
        ),
    ] {
        let source = format!("{parts}structure def Asm {{ {sub} }}\n");
        let found = hint(&source, &[unknown], at, violated);
        assert_eq!(texts("Asm", found), [format!("{unknown} Leaf {line}")]);
    }
}

/// Of a sub declared in two branches, the hint shows the line of the
/// declaration that is present, and none where that one's constraint reads
/// nothing below, whatever the absent one's at the same path reads.
#[test]
fn a_constraint_in_braces_is_hinted_in_the_declaration_that_is_present() {
    let at = "Asm.m/braces/constraint[0]";
    let asked = |on: bool, otherwise: &str| {
        let source = format!(
            "structure def Leaf {{ param t : Length = auto   constraint t >= 3mm   constraint t \
             <= 9mm }}\n\
             structure def Mid {{ sub leaf : Leaf }}\n\
             structure def Asm {{ param on : Bool = {on}\n\
             where on {{ sub m : Mid {{ constraint leaf.t >= 20mm }} }} else {{\n\
             sub m : Mid {{ {otherwise} }} }} }}\n"
        );
        texts("Asm", hint(&source, &["Asm.m.leaf.t"], at, violated))
    };
    for (on, end) in [(true, "20mm"), (false, "30mm")] {
        let line = format!("sub m : Mid {{ constraint leaf.t >= {end}   leaf.t = auto }}");
        assert_eq!(
            asked(on, "constraint leaf.t >= 30mm"),
            [format!("Asm.m.leaf.t Leaf {line}")],
            "on = {on}"
        );
    }
    let none: [String; 0] = [];
    let otherwise = "constraint 2mm <= 1mm   constraint leaf.t >= 20mm";
    assert_eq!(asked(false, otherwise), none);
}

/// A value the braces make is named by its cell.
#[test]
fn an_unknown_in_a_value_braces_make_is_named_with_why() {
    let source = "structure def Leaf { param t : Length = auto   constraint t >= 3mm   \
                  constraint t <= 9mm }\n\
                  structure def Mid { sub leaf : Leaf }\n\
                  structure def Asm { sub m : Mid { let v = Leaf()   constraint v.t >= 20mm } }\n";
    let unknowns = ["Asm.m.leaf.t", "Asm.m/braces.v/open.t"];
    let found = hint(source, &unknowns, "Asm.m/braces/constraint[0]", violated);
    assert_eq!(
        texts("Asm", found),
        [
            "Asm.m/braces.v.t Leaf (v is a value in the braces of m, which hold no sub; declare \
             it as a sub outside them to decide it here)"
        ]
    );
}

/// An unknown inside a value is named, with why no line claims it.
#[test]
fn an_unknown_no_line_claims_is_named_with_why() {
    let source = "structure def Leaf { param t : Length = auto   constraint t >= 3mm   \
                  constraint t <= 9mm }\n\
                  structure def Mid { sub leaf : Leaf }\n\
                  structure def Asm { param load : Length   let v = Mid()   \
                  constraint v.leaf.t <= load }\n";
    let found = hint(
        source,
        &["Asm.v/open.leaf.t"],
        "Asm/constraint[0]",
        undetermined,
    );
    assert_eq!(
        texts("Asm", found),
        [
            "Asm.v.leaf.t Leaf (v is a value and a call takes no path yet; declare it as a sub to \
          decide it here)"
        ]
    );
}

#[test]
fn a_path_that_holds_no_such_verdict_has_no_hint() {
    let source = format!(
        "{LEAF}structure def Asm {{ param on : Bool = false   sub m : Mid\n\
         constraint self.m.leaf.t >= 20mm where on }}\n"
    );
    let unknowns = ["Asm.m.leaf.t"];
    for at in ["Asm.m", "Asm.m.leaf.t", "Asm/constraint[0]"] {
        let found = hint(&source, &unknowns, at, |answer| {
            !matches!(answer, HostAnswer::Verdict(_))
        });
        assert_eq!(found, None, "`{at}`");
    }
}
