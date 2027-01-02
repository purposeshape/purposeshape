//! The error of an objective that reads no unknown anywhere
//! (docs/solve-specification.md 2.8; docs/prds/solve-on-the-core.md 5.7,
//! leaf ψ₅ #12089): raised only on a proof, so each way a use can give a
//! parameter an unknown, each way the source leaves it open, silences it.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};

use crate::common::accepted;

const INERT: &str = "structure def Inert { param a : Length = 3mm   minimize a }\n";
/// `Top` has an unknown `u` of its own to give.
const OWN: &str = "param u : Length = auto   constraint u >= 1mm";

fn errors(source: &str) -> Vec<Diagnostic> {
    let output = accepted(Path::new("inert_objective.ri"), source);
    let errors = output.diagnostics.into_iter();
    errors
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect()
}

/// `source` raises one error, `ObjectiveInert`, whose message begins with
/// `begins`, labelled at `expression`.
fn assert_inert(source: &str, begins: &str, expression: &str) {
    let errors = errors(source);
    let [error] = &errors[..] else {
        panic!("one error: {errors:#?}\n{source}");
    };
    assert_eq!(error.code, Some(DiagnosticCode::ObjectiveInert), "{source}");
    assert!(
        error.message.starts_with(begins),
        "{}\n{source}",
        error.message
    );
    let span = error.labels.first().expect("a label at the line").span;
    assert_eq!(
        &source[span.start as usize..span.end as usize],
        expression,
        "{source}"
    );
}

/// `source` raises no error at all.
fn assert_not_inert(source: &str) {
    let errors = errors(source);
    assert!(errors.is_empty(), "{errors:#?}\n{source}");
}

#[test]
fn the_error_names_the_line_the_cells_and_what_to_change() {
    let found = errors(INERT);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].message,
        "`minimize a` reads no unknown: no `auto` is written for a, and no use in the module \
         gives it one; write `a = auto` where `Inert` is used, or declare it `auto`, or remove \
         the objective"
    );
}

#[test]
fn an_objective_that_reads_no_unknown_is_an_error() {
    for (source, begins, expression) in [
        (
            "structure DicMinUnread { param a : Real = auto   param k : Real = 3.0\n\
             constraint a >= 1.0   constraint a <= 5.0   minimize k * k }"
                .to_string(),
            "`minimize k * k` reads no unknown: no `auto` is written for k,",
            "k * k",
        ),
        (
            "structure def Through { param a : Length = 3mm   let b = a * 2   minimize b }"
                .to_string(),
            "`minimize b` reads no unknown: no `auto` is written for b,",
            "b",
        ),
        (
            "structure T { param a : Length = 5mm }\n\
             structure A { sub x : T { minimize a } }"
                .to_string(),
            "`minimize a` reads no unknown: no `auto` is written for a,",
            "a",
        ),
        (
            "structure def Part { param a : Length = 3mm   param b : Length = 4mm }\n\
             structure def Whole { sub p : Part { a = 5mm }   sub q : Part\n\
             minimize self.p.a + self.q.b }"
                .to_string(),
            "`minimize self.p.a + self.q.b` reads no unknown: no `auto` is written for p.a, q.b, \
             and no use in the module gives them one;",
            "self.p.a + self.q.b",
        ),
    ] {
        assert_inert(&source, begins, expression);
    }
}

/// Nothing is inherited, so an objective over its container's own constant
/// is inert whatever its subs decide (the old compile's pass spared it).
#[test]
fn a_subs_unknown_does_not_spare_its_containers_objective() {
    assert_inert(
        "structure def Solved { param t : Length = auto   constraint t >= 1mm }\n\
         structure def Box { param a : Length = 3mm   sub s : Solved   minimize a }",
        "`minimize a` reads no unknown",
        "a",
    );
}

#[test]
fn a_use_that_writes_auto_spares_it() {
    for top in [
        "sub i : Inert { a = auto }   constraint self.i.a >= 1mm",
        "sub i = Inert(a: auto)   constraint self.i.a >= 1mm",
        "sub is : Keyed<Inert> { \"k\" => { a = auto } }   constraint self.is[\"k\"].a >= 1mm",
        "let i = Inert(a: auto)   constraint i.a >= 1mm",
    ] {
        assert_not_inert(&format!("{INERT}structure def Top {{ {top} }}"));
    }
    assert_not_inert(&format!(
        "{INERT}structure def Mid {{ sub i : Inert }}\n\
         structure def Top {{ sub m : Mid {{ i.a = auto }}   constraint self.m.i.a >= 1mm }}"
    ));
}

/// A claim by path for a part the objective reads spares it, whichever
/// definition further out writes it.
#[test]
fn a_value_handed_in_by_path_spares_it() {
    let parts = "structure def Part { param a : Length = 3mm }\n\
                 structure def Mid { sub p : Part   minimize self.p.a }\n\
                 structure def Given { sub p : Part { a = 2mm }   minimize self.p.a }\n";
    assert_eq!(errors(parts).len(), 2);
    assert_not_inert(&format!(
        "{parts}structure def Top {{ sub m : Mid {{ p.a = auto }}   constraint self.m.p.a >= 1mm\n\
         sub n : Given {{ p.a = auto }}   constraint self.n.p.a >= 1mm }}"
    ));
    assert_not_inert(
        "structure def Part { param a : Length = 3mm }\n\
         structure def Mid { sub p : Part { minimize a } }\n\
         structure def Top { sub m : Mid { p.a = auto }   constraint self.m.p.a >= 1mm }",
    );
}

/// A sub declared in two branches: a value handed in by path spares the
/// objective of the declaration that reads it, and not the other's,
/// whichever branch each is in.
#[test]
fn a_value_handed_in_by_path_spares_the_declaration_that_reads_it() {
    for (then, otherwise) in [("minimize b", "minimize a"), ("minimize a", "minimize b")] {
        assert_inert(
            &format!(
                "structure def Part {{ param a : Length = 3mm   param b : Length = 3mm }}\n\
                 structure def Mid {{ param on : Bool = true\n\
                 where on {{ sub p : Part {{ {then} }} }} else {{ sub p : Part {{ {otherwise} }} }} }}\n\
                 structure def Top {{ sub m : Mid {{ p.a = auto }} }}"
            ),
            "`minimize b` reads no unknown",
            "b",
        );
    }
}

/// An objective follows an unknown through the value it is part of (Leo,
/// 2026-12-15, the sixth smaller point).
#[test]
fn an_argument_that_reads_an_unknown_spares_it() {
    for top in [
        format!("{OWN}   sub i : Inert {{ a = u * 2 }}"),
        format!("{OWN}   sub i = Inert(a: u * 2)"),
        format!("{OWN}   let i = Inert(a: u * 2)"),
        "sub leaf : Leaf   sub i : Inert { a = self.leaf.t }".to_string(),
    ] {
        assert_not_inert(&format!(
            "{INERT}structure def Leaf {{ param t : Length = auto   constraint t >= 1mm }}\n\
             structure def Top {{ {top} }}"
        ));
    }
    let cover = "structure def Cover { param c : Length   sub i : Inert { a = c * 2 } }\n";
    assert_not_inert(&format!(
        "{INERT}{cover}structure def Top {{ {OWN}   sub w : Cover {{ c = u }} }}"
    ));
    assert_eq!(
        errors(&format!(
            "{INERT}{cover}structure def Top {{ {OWN}   sub w : Cover {{ c = 4mm }} }}"
        ))
        .len(),
        1,
        "a constant through two uses is no unknown"
    );
}

/// Which value a parameter takes follows an unknown its argument's guard
/// reads, as its value follows one the argument reads.
#[test]
fn an_argument_whose_guard_reads_an_unknown_spares_it() {
    assert_not_inert(&format!(
        "{INERT}structure def Top {{ {OWN}   sub i : Inert {{ a = 4mm where self.u > 2mm }} }}"
    ));
    assert_not_inert(&format!(
        "{INERT}structure def Mid {{ sub i : Inert }}\n\
         structure def Top {{ {OWN}   sub m : Mid {{ i.a = 4mm where self.u > 2mm }} }}"
    ));
    let constant = errors(&format!(
        "{INERT}structure def Top {{ param on : Bool = true\n\
         sub i : Inert {{ a = 4mm where self.on }} }}"
    ));
    assert_eq!(constant.len(), 1, "{constant:#?}");
}

/// An objective is under what decides whether its instance is there, so an
/// unknown a sub's guard or a collection's count reads is one it reads.
#[test]
fn an_instance_an_unknown_decides_the_presence_of_spares_it() {
    for (parts, top) in [
        ("", "sub i : Inert where self.u > 2mm"),
        ("", "where self.u > 2mm { sub i : Inert }"),
        (
            "structure def Mid { sub i : Inert }",
            "sub m : Mid where self.u > 2mm",
        ),
        (
            "structure def Mid { param on : Bool = true   sub i : Inert where self.on }",
            "sub m : Mid { on = self.u > 2mm }",
        ),
        (
            "",
            "param n : Int = auto   sub is : List<Inert>   constraint self.is.count == n",
        ),
    ] {
        assert_not_inert(&format!(
            "{INERT}{parts}\nstructure def Top {{ {OWN}\n{top} }}"
        ));
    }
    let constant = errors(&format!(
        "{INERT}structure def Top {{ param on : Bool = true\n\
         sub i : Inert where self.on }}"
    ));
    assert_eq!(constant.len(), 1, "{constant:#?}");
}

/// Whatever makes an instance, it is there by every guard over the text that
/// makes it and by what its writer's instance is there by; made in an
/// argument, also by what the instance given the argument is there by. Each
/// shape is judged under a guard over an unknown, which spares the objective,
/// and under one over a constant, which does not.
#[test]
fn an_unknown_over_the_text_that_makes_an_instance_spares_it() {
    let parts = format!(
        "{INERT}occurrence def Signal {{}}\n\
         structure def Ends {{ port c : out Signal {{}}\n port d : in Signal {{}} }}\n\
         fn made() -> Inert {{ Inert() }}\n\
         structure def Holder {{ param mount : Inert }}\n\
         structure def Mid {{ let i = Inert() }}\n\
         structure def Deep {{ param on : Bool = true   sub h : Holder where self.on }}\n\
         structure def Def {{ param mount : Inert = Inert() }}\n"
    );
    let found = |line: &str| {
        errors(&format!(
            "{parts}structure def Top {{ {OWN}   param k : Length = 3mm\n\
             port a : out Signal {{}}\n port b : in Signal {{}}\n\
             {line} }}"
        ))
    };
    let guarded = [
        // A `let`.
        "let i = Inert() where GUARD",
        "where GUARD { let i = Inert() }",
        "let i = made() where GUARD",
        // In an instance that is there by the guard.
        "sub m : Mid where GUARD",
        "let m = Mid() where GUARD",
        "sub d : Def where GUARD",
        "let h = Holder(mount: Inert()) where GUARD",
        "where GUARD { sub ms : Keyed<Mid> { \"k\" => {} } }",
        // In a sub's braces.
        "sub e : Ends where GUARD { let i = Inert() }",
        "sub e : Ends { let i = Inert() where GUARD }",
        // In an argument, by name and by path.
        "sub h : Holder where GUARD { mount = Inert() }",
        "sub h = Holder(mount: Inert()) where GUARD",
        "sub h : Holder { mount = Inert() where GUARD }",
        "sub hs : Keyed<Holder> { \"k\" => { mount = Inert() where GUARD } }",
        "sub p : Deep { h.mount = Inert() where GUARD }",
        "sub p : Deep { on = GUARD   h.mount = Inert() }",
        // A connector.
        "where GUARD { connect a -> b : Inert {} }",
        "sub e : Ends where GUARD { connect c -> d : Inert {} }",
        "sub e : Ends { where GUARD { connect c -> d : Inert {} } }",
    ];
    let by_guard = guarded.map(|shape| {
        let under = |guard: &str| shape.replace("GUARD", guard);
        (under("self.u > 2mm"), under("self.k > 2mm"))
    });
    // A list, by its count.
    let listed = |n: &str| {
        format!("param n : Int = {n}   sub ms : List<Mid>   constraint self.ms.count == n")
    };
    let shapes = by_guard.into_iter().chain([(listed("auto"), listed("2"))]);
    let mut wrong = Vec::new();
    for (unknown, constant) in shapes {
        let spared = found(&unknown);
        if !spared.is_empty() {
            wrong.push((unknown, spared));
        }
        let raised = found(&constant);
        if !matches!(&raised[..], [error] if error.code == Some(DiagnosticCode::ObjectiveInert)) {
            wrong.push((constant, raised));
        }
    }
    let wrong: Vec<_> = wrong
        .iter()
        .map(|(line, errors)| {
            let errors: Vec<_> = errors.iter().map(|error| &error.message).collect();
            (line, errors)
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A constructor call written in another argument, and one a function's body
/// makes, are uses.
#[test]
fn a_constructor_call_anywhere_is_a_use() {
    let holder = "structure def Holder { param mount : Inert }\n";
    assert_not_inert(&format!(
        "{INERT}{holder}structure def Top {{ {OWN}   sub h : Holder {{ mount = Inert(a: self.u) }} }}"
    ));
    assert_not_inert(&format!(
        "{INERT}fn made(a: Length) -> Inert {{ Inert(a: a) }}\n\
         structure def Top {{ {OWN}   let i = made(u) }}"
    ));
}

/// What a downstream module may write, what the definition does not write
/// itself, and what the source does not settle, are no proof.
#[test]
fn what_is_not_proved_is_not_raised() {
    for source in [
        "pub structure def Inert { param a : Length = 3mm   minimize a }",
        "structure def Part { param a : Length = 3mm }\n\
         trait Sized { sub p : Part { minimize a } }\n\
         structure def One : Sized { param b : Length = 3mm }",
        "structure def One { param a : Length = 3mm   minimize 1mm }",
        "structure def Leaf { param t : Length = auto   constraint t >= 1mm }\n\
         structure def One { param on : Bool = true   param a : Length = 3mm\n\
         sub leaf : Leaf   let v = if on then Leaf() else Leaf(t: a)   minimize v.t }",
    ] {
        assert_not_inert(source);
    }
}

/// `auto` in one specialisation is a use of the generic's line.
#[test]
fn a_use_of_one_specialisation_spares_the_generics_line() {
    let parts = "trait Seal { param d : Length = 1mm }\n\
                 structure def One : Seal { param d : Length = 1mm }\n\
                 structure def Two : Seal { param d : Length = 2mm }\n\
                 structure def Box<T: Seal> { param s : T   param a : Length = 3mm   minimize a }\n";
    assert_not_inert(&format!(
        "{parts}structure def Top {{ sub a : Box<One>   sub b : Box<Two> {{ a = auto }}\n\
         constraint self.b.a >= 1mm }}"
    ));
    let inert = errors(&format!(
        "{parts}structure def Top {{ sub a : Box<One>   sub b : Box<Two> }}"
    ));
    assert_eq!(inert.len(), 1, "once for the one line: {inert:#?}");
}
