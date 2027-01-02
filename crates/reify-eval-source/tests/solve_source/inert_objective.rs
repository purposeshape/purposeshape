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
        // A list's count, of the definition's own and of a sub's.
        (
            "structure def Peg { param d : Length = 2mm }\n\
             structure def Row { sub xs : List<Peg>   constraint self.xs.count == 2\n\
             minimize self.xs.count }"
                .to_string(),
            "`minimize self.xs.count` reads no unknown: no `auto` is written for xs.count, and no \
             use in the module gives it one; declare a value it reads `auto`,",
            "self.xs.count",
        ),
        (
            "structure def Peg { param d : Length = 2mm }\n\
             structure def Row { sub xs : List<Peg>   constraint self.xs.count == 2 }\n\
             structure def Top { sub m : Row   minimize self.m.xs.count + self.m.xs[0].d / 1mm }"
                .to_string(),
            "`minimize self.m.xs.count + self.m.xs[0].d / 1mm` reads no unknown: no `auto` is \
             written for m.xs.count, m.xs[0].d,",
            "self.m.xs.count + self.m.xs[0].d / 1mm",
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

/// A forall block makes what its constraint does for each value or element it
/// ranges over, so what decides how many there are decides whether that is
/// there. Each is judged over an unknown, which spares the objective, and over
/// a constant, which does not.
#[test]
fn an_unknown_over_what_a_forall_block_ranges_over_spares_it() {
    let parts = "structure def Inert { param a : Length = 3mm   param ok : Bool = true\n\
                 minimize a }\n\
                 structure def Peg { param d : Length = 2mm }\n\
                 structure def Row { param k : Int = 2   sub xs : List<Peg>\n\
                 constraint self.xs.count == k }\n\
                 fn good() -> Bool { Inert().ok }\n";
    let mut wrong = Vec::new();
    for shape in [
        "constraint self.ms.count == COUNT   forall v in self.ms: constraint Inert().ok",
        "constraint self.ms.count == COUNT   forall v in self.ms: constraint good()",
        "constraint self.ms.count == (if self.LENGTH > 2mm then 1 else 0)\n\
         forall v in self.ms: constraint Inert().ok",
        "constraint self.ms.count == 2   forall v in 0..COUNT: constraint Inert().ok",
        // In braces, over a list of the sub's and over one of the writer's.
        "constraint self.ms.count == 2\n\
         sub r : Row { k = self.COUNT   forall v in xs: constraint Inert().ok }",
        "constraint self.ms.count == COUNT\n\
         sub r : Row { forall v in self.ms: constraint Inert().ok }",
        // A keyed collection, by its guard.
        "constraint self.ms.count == 2   sub ks : Keyed<Peg> where self.LENGTH > 2mm { \"k\" => {} }\n\
         forall v in self.ks: constraint Inert().ok",
    ] {
        let top = |count: &str, length: &str| {
            let shape = shape.replace("COUNT", count).replace("LENGTH", length);
            format!(
                "{parts}structure def Top {{ {OWN}   param n : Int = auto   constraint n >= 0\n\
                 constraint n <= 3   param two : Int = 2   param k : Length = 3mm\n\
                 sub ms : List<Peg>   {shape} }}"
            )
        };
        let spared = errors(&top("n", "u"));
        if !spared.is_empty() {
            wrong.push((top("n", "u"), spared));
        }
        let raised = errors(&top("two", "k"));
        if !matches!(&raised[..], [error] if error.code == Some(DiagnosticCode::ObjectiveInert)) {
            wrong.push((top("two", "k"), raised));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A forall block of connects, and one of constraints this output builds no
/// unit for, may make an instance the member table says nothing of, so that
/// instance is not proved to be there by no unknown or to be given none. The
/// last case is the control: a definition such a block does not make.
#[test]
fn an_instance_a_forall_block_with_no_unit_makes_is_not_judged() {
    let parts = "occurrence def Signal {}\n\
                 structure def Ends { port c : out Signal {}\n port d : in Signal {} }\n\
                 structure def Inert { param a : Length = 3mm   param ok : Bool = true\n\
                 minimize a }\n\
                 structure def Link { param a : Length = 3mm   sub i : Inert { a = self.a } }\n\
                 constraint def Holds { param of : Bool   of }\n\
                 fn good() -> Bool { Inert().ok }\n";
    let top = |count: &str, block: &str| {
        format!(
            "{parts}structure def Top {{ {OWN}   param n : Int = auto   constraint n >= 0\n\
             constraint n <= 3   sub ms : List<Ends>   constraint self.ms.count == {count}\n\
             {block} }}"
        )
    };
    for (count, block) in [
        ("n", "forall v in self.ms: connect v.c -> v.d : Inert {}"),
        (
            "2",
            "forall v in self.ms: connect v.c -> v.d : Inert { a = self.u }",
        ),
        (
            "2",
            "where self.u > 2mm { forall v in self.ms: connect v.c -> v.d : Inert {} }",
        ),
        ("n", "forall v in self.ms: connect v.c -> v.d : Link {}"),
        (
            "2",
            "forall v in self.ms: constraint Inert().ok where self.u > 2mm",
        ),
        (
            "2",
            "forall v in self.ms: constraint Holds(of: Inert(a: self.u).ok)",
        ),
        ("n", "forall v in self.ms: constraint Holds(of: good())"),
    ] {
        assert_not_inert(&top(count, block));
    }
    assert_inert(
        &top(
            "n",
            "forall v in self.ms: connect v.c -> v.d : Ends {}   sub i : Inert",
        ),
        "`minimize a` reads no unknown:",
        "a",
    );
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

/// `Leaf` decides a `t` of its own, which a value a call makes carries with
/// it: into a parameter, through a function, in another value, as one of its
/// lengths, and into a guard, in each form a use is written in.
#[test]
fn a_value_that_makes_an_instance_with_an_unknown_spares_it() {
    let leaf = "structure def Leaf { param t : Length = auto   constraint t >= 1mm\n\
                constraint t <= 9mm }\n\
                fn made() -> Leaf { Leaf() }\n\
                fn thick() -> Length { Leaf().t }\n\
                structure def Holder { param mount : Leaf   minimize self.mount.t }\n";
    for uses in [
        "structure def Top { sub h : Holder { mount = Leaf() } }",
        "structure def Top { sub h = Holder(mount: Leaf()) }",
        "structure def Top { let h = Holder(mount: Leaf()) }",
        "structure def Top { sub h : Holder { mount = made() } }",
        "structure def Top { let h = Holder(mount: made()) }",
        "structure def Top { let l = Leaf()   sub h : Holder { mount = l } }",
    ] {
        assert_not_inert(&format!("{leaf}{uses}"));
    }
    let inert = "structure def Inert { param a : Length = 3mm   minimize a }\n";
    for uses in [
        "structure def Top { sub i : Inert { a = Leaf().t } }",
        "structure def Top { sub i : Inert { a = thick() } }",
        "structure def Top { let i = Inert(a: thick()) }",
        "structure def Top { sub i : Inert where Leaf().t > 2mm }",
        "structure def Mid { param mount : Leaf   sub p : Inert { a = self.mount.t } }\n\
         structure def Top { sub m : Mid { mount = Leaf() } }",
        "structure def Wrap { param leaf : Leaf }\n\
         structure def Mid { param wrap : Wrap   sub p : Inert { a = self.wrap.leaf.t } }\n\
         structure def Top { sub m : Mid { wrap = Wrap(leaf: Leaf()) } }",
    ] {
        let leaf = leaf.lines().filter(|line| !line.contains("Holder"));
        let leaf: Vec<&str> = leaf.collect();
        assert_not_inert(&format!("{}\n{inert}{uses}", leaf.join("\n")));
    }
    // An objective over what a call is given, which makes a `Leaf`.
    assert_not_inert(
        "structure def Leaf { param t : Length = auto   constraint t >= 1mm }\n\
         structure def Held { param a : Length = 3mm }\n\
         structure def Top { let h = Held(a: Leaf().t)   minimize h.a }",
    );
}

/// One function called twice makes two instances, one given the other's
/// unknown.
#[test]
fn an_instance_given_anothers_unknown_spares_it() {
    assert_not_inert(
        "structure def Pair { param a : Length = 3mm   param k : Length = auto\n\
         constraint k >= 1mm   minimize a }\n\
         fn other(a: Length) -> Length { Pair(a: a).k }\n\
         structure def Top { let i = other(other(1mm)) }",
    );
}

/// A call that makes one instance and is given no unknown is still no use
/// that spares the line.
#[test]
fn a_call_given_no_unknown_does_not_spare_it() {
    for uses in [
        "structure def Top { let i = Inert(a: 4mm) }",
        // A value that makes an instance with no unknown gives none.
        "structure def Peg { param d : Length = 2mm }\n\
         structure def Fit { param peg : Peg   sub i : Inert { a = self.peg.d } }\n\
         structure def Top { sub f : Fit { peg = Peg(d: 4mm) } }",
        "structure def Peg { param d : Length = 2mm }\n\
         structure def Top { let i = Inert(a: Peg(d: 4mm).d) }",
        "fn made(a: Length) -> Inert { Inert(a: a) }\n\
         structure def Top { let i = made(4mm) }",
    ] {
        assert_inert(
            &format!("{INERT}{uses}"),
            "`minimize a` reads no unknown:",
            "a",
        );
    }
}

/// `P` has a body, `Q` measures one it is given, `M` measures one it places.
const PLACED: &str = "structure def P { pub let body = box(1mm, 1mm, 1mm) }\n\
                      structure def M { param d : Length = 2mm\n\
                      sub a : P at frame3(point3(self.d, 0mm, 0mm), orient_identity())\n\
                      sub b : P   pub let both = union(self.a.body, self.b.body) }\n";

/// A body read through a sub stands where the sub is placed
/// (geometry-on-the-core 5.5, Q5), so what the pose reads the objective
/// does.
#[test]
fn a_placement_that_reads_an_unknown_spares_what_measures_the_placed_body() {
    let own = "param u : Length = auto   constraint u >= 1mm   constraint u <= 9mm";
    let pose = "frame3(point3(self.u, 0mm, 0mm), orient_identity())";
    for line in [
        format!(
            "sub a : P at {pose}   sub b : P   minimize volume(union(self.a.body, self.b.body))"
        ),
        format!(
            "sub a : P at {pose}   let g = volume(union(self.a.body, box(1mm, 1mm, 1mm)))\n\
             minimize g"
        ),
        format!("let pose = {pose}   sub a : P at pose   minimize volume(self.a.body)"),
        "sub a : P at auto   sub b : P   minimize volume(union(self.a.body, self.b.body))"
            .to_string(),
        "sub m : M { d = self.u }   minimize volume(self.m.both)".to_string(),
    ] {
        assert_not_inert(&format!("{PLACED}structure def Top {{ {own}   {line} }}"));
    }
}

/// A body handed to a placed sub is re-expressed in its frame (Q22), so what
/// the pose reads the sub's objective does, by name or by path.
#[test]
fn a_placement_that_reads_an_unknown_spares_what_measures_a_body_handed_in() {
    let own = "param u : Length = auto   constraint u >= 1mm   constraint u <= 9mm\n\
               let base = box(1mm, 1mm, 1mm)";
    let pose = "frame3(point3(self.u, 0mm, 0mm), orient_identity())";
    let q = "structure def Q { param b : Solid   minimize volume(b) }\n\
             structure def H { sub q : Q }\n";
    for line in [
        format!("sub q : Q {{ b = base }} at {pose}"),
        "sub q : Q { b = base } at auto".to_string(),
        format!("sub h : H {{ q.b = base }} at {pose}"),
    ] {
        assert_not_inert(&format!("{q}structure def Top {{ {own}   {line} }}"));
    }
    // Read from above, through a measure the sub makes of it.
    assert_not_inert(&format!(
        "structure def V {{ param b : Solid   pub let v = volume(b) }}\n\
         structure def Top {{ {own}   sub p : V {{ b = base }} at {pose}   minimize self.p.v }}"
    ));
}

/// A line in a placed sub's braces reads the sub's bodies in the sub's own
/// frame and its writer's in the writer's, so how the two stand is the pose.
/// The sub's own bodies alone stand where they are, whatever the pose.
#[test]
fn a_placement_that_reads_an_unknown_spares_a_braces_line_over_the_writers_body() {
    let own = "param u : Length = auto   constraint u >= 1mm   constraint u <= 9mm\n\
               let base = box(1mm, 1mm, 1mm)";
    let pose = "frame3(point3(self.u, 0mm, 0mm), orient_identity())";
    let top = |braces: &str, at: &str| {
        format!("{PLACED}structure def Top {{ {own}   sub a : P {{ {braces} }} at {at} }}")
    };
    let measured = "volume(union(body, self.base))";
    for (braces, at) in [
        (format!("minimize {measured}"), pose),
        (format!("minimize {measured}"), "auto"),
        (
            "let both = union(body, self.base)   minimize volume(both)".to_string(),
            pose,
        ),
    ] {
        assert_not_inert(&top(&braces, at));
    }
    let constant = "frame3(point3(2mm, 0mm, 0mm), orient_identity())";
    for (measured, at) in [(measured, constant), ("volume(body)", pose)] {
        assert_inert(
            &top(&format!("minimize {measured}"), at),
            &format!("`minimize {measured}` reads no unknown:"),
            measured,
        );
    }
}

/// A constant pose moves nothing an unknown could, and a length read through
/// a placed sub reads no pose.
#[test]
fn a_constant_placement_does_not_spare_it() {
    let pose = "frame3(point3(2mm, 0mm, 0mm), orient_identity())";
    assert_inert(
        &format!(
            "{}structure def Top {{ sub a : P at {pose}   sub b : P\n\
             minimize volume(union(self.a.body, self.b.body)) }}",
            "structure def P { pub let body = box(1mm, 1mm, 1mm) }\n"
        ),
        "`minimize volume(union(self.a.body, self.b.body))` reads no unknown:",
        "volume(union(self.a.body, self.b.body))",
    );
    assert_inert(
        &format!("{PLACED}structure def Top {{ sub m : M   minimize volume(self.m.both) }}"),
        "`minimize volume(self.m.both)` reads no unknown:",
        "volume(self.m.both)",
    );
    assert_inert(
        &format!(
            "structure def Q {{ param b : Solid   minimize volume(b) }}\n\
             structure def Top {{ let base = box(1mm, 1mm, 1mm)\n\
             sub q : Q {{ b = base }} at {pose} }}"
        ),
        "`minimize volume(b)` reads no unknown:",
        "volume(b)",
    );
    assert_inert(
        "structure def P { param w : Length = 1mm }\n\
         structure def Top { param u : Length = auto   constraint u >= 1mm\n\
         sub a : P at frame3(point3(self.u, 0mm, 0mm), orient_identity())\n\
         minimize self.a.w }",
        "`minimize self.a.w` reads no unknown:",
        "self.a.w",
    );
}
