//! The error of an objective that can choose nothing and the warning of one
//! that reads an unknown decided below beside what it can choose
//! (docs/solve-specification.md 2.8; docs/prds/solve-on-the-core.md 5.7,
//! leaf ψ₅ #12089), whole messages on the corpus's sources and on sources of
//! the same definitions.

use std::path::Path;

use reify_core::{Diagnostic, DiagnosticCode, Severity};

use crate::common::accepted;

const LEAF: &str = "structure def Leaf { param t : Length = auto   param w : Length = 1mm\n\
    constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * 2 }\n\
    structure def Mid  { sub leaf : Leaf }\n";
const WALL: &str = "structure def Wall { param rho : Real   param t : Length = auto\n\
    constraint t >= 3mm   constraint t <= 9mm   pub let mass = t * rho }\n";
const PLATE: &str = "structure def Plate { param t : Length = auto   param w : Length = auto\n\
    constraint t >= 3mm   constraint w >= 3mm   pub let area = t + w }\n";
const BEAM: &str = "structure def BeamB { param len : Length   param k : Length = auto\n\
    constraint k >= len / 2   constraint k <= len }\n";
const PLATE_OWN: &str = "structure def PlateOwn { param t : Length = auto\n\
    constraint t >= 3mm   constraint t <= 9mm   minimize t }\n";

/// The errors and the warnings of `source` with their messages, and the text
/// each is labelled at.
fn reported(source: &str) -> (Vec<Diagnostic>, Vec<Diagnostic>) {
    let output = accepted(Path::new("objective_reports.ri"), source);
    let errors = output
        .diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    (errors, output.warnings)
}

/// `report` is of `code`, says `message` and is labelled at `expression`.
fn assert_report(
    source: &str,
    report: &Diagnostic,
    code: DiagnosticCode,
    message: &str,
    expression: &str,
) {
    assert_eq!(report.message, message, "{source}");
    assert_eq!(report.code, Some(code), "{source}");
    let span = report.labels.first().expect("a label at the line").span;
    assert_eq!(
        &source[span.start as usize..span.end as usize],
        expression,
        "{source}"
    );
}

/// `source` raises one error, that its objective `expression` can choose
/// nothing for `clauses`, and no warning.
fn assert_chooses_nothing(source: &str, expression: &str, clauses: &str) {
    let (errors, warnings) = reported(source);
    let [error] = &errors[..] else {
        panic!("one error: {errors:#?}\n{source}");
    };
    let message = format!("this objective can choose nothing: {clauses}");
    let code = DiagnosticCode::ObjectiveCanChooseNothing;
    assert_report(source, error, code, &message, expression);
    assert!(warnings.is_empty(), "{warnings:#?}\n{source}");
}

/// `source` raises one warning, that its objective `line` reads what it does
/// not choose for `clauses`, and no error.
fn assert_warns(source: &str, line: &str, clauses: &str) {
    let (errors, warnings) = reported(source);
    let [warning] = &warnings[..] else {
        panic!("one warning: {warnings:#?}\n{source}");
    };
    let message = format!("`{line}` reads what it does not choose: {clauses}");
    let (_, expression) = line.split_once(' ').expect("a sense and an expression");
    let code = DiagnosticCode::ObjectiveReadsUnknownDecidedBelow;
    assert_report(source, warning, code, &message, expression);
    assert_eq!(warning.severity, Severity::Warning);
    assert!(errors.is_empty(), "{errors:#?}\n{source}");
}

fn assert_neither(source: &str) {
    let (errors, warnings) = reported(source);
    assert!(
        errors.is_empty() && warnings.is_empty(),
        "no report: {errors:#?} {warnings:#?}\n{source}"
    );
}

/// The text Leo ruled for `Top`, and each other form of the error: it names
/// an unknown as its line writes it.
#[test]
fn an_objective_that_can_choose_nothing_is_an_error_naming_the_lines_to_write() {
    for (source, expression, clauses) in [
        (
            format!("{LEAF}structure def Top  {{ sub m : Mid   minimize self.m.leaf.mass }}"),
            "self.m.leaf.mass",
            "leaf.t is decided inside Leaf; to decide it here write sub m : Mid { leaf.t = auto }",
        ),
        (
            "structure def Rivet { param n : Real = auto   constraint n >= 10   constraint n <= \
             100   pub let cost = 0.5 * n }\n\
             structure def Panel { sub r : Rivet   minimize self.r.cost }"
                .to_string(),
            "self.r.cost",
            "r.n is decided inside Rivet; to decide it here write sub r : Rivet { n = auto }",
        ),
        (
            "structure def PegFit { param d : Length   param fit : Length = auto   constraint fit \
             == d + 0.1mm   pub let area = fit * fit }\n\
             structure def Board  { sub p : PegFit { d = 5mm }   minimize self.p.area }"
                .to_string(),
            "self.p.area",
            "p.fit is decided inside PegFit; to decide it here write sub p : PegFit { d = 5mm   \
             fit = auto }",
        ),
        (
            format!(
                "{WALL}structure def AsmWalls {{ sub a : Wall {{ rho = 2 }}   sub b : Wall {{ \
                 rho = 3 }}\nconstraint self.a.t + self.b.t >= 14mm\n\
                 minimize self.a.mass + self.b.mass }}"
            ),
            "self.a.mass + self.b.mass",
            "a.t is decided inside Wall; to decide it here write sub a : Wall { rho = 2   t = \
             auto }; b.t is decided inside Wall; to decide it here write sub b : Wall { rho = 3   \
             t = auto }",
        ),
        (
            format!("{PLATE}structure def Asm {{ sub p : Plate   minimize self.p.area }}"),
            "self.p.area",
            "p.t is decided inside Plate, p.w is decided inside Plate; to decide them here write \
             sub p : Plate { t = auto   w = auto }",
        ),
        (
            format!(
                "{LEAF}structure def Asm {{ sub leaf = Leaf(w: 2mm)   minimize self.leaf.mass }}"
            ),
            "self.leaf.mass",
            "leaf.t is decided inside Leaf; to decide it here write sub leaf = Leaf(w: 2mm, t: \
             auto)",
        ),
        (
            format!(
                "{LEAF}structure def Asm {{ sub xs : Keyed<Leaf> {{ \"k\" => {{ w = 1mm }} }}\n\
                 minimize self.xs[\"k\"].mass }}"
            ),
            "self.xs[\"k\"].mass",
            "xs[\"k\"].t is decided inside Leaf; to decide it here write \"k\" => { w = 1mm   t = \
             auto }",
        ),
    ] {
        assert_chooses_nothing(&source, expression, clauses);
    }
}

/// A sub in a `match` arm is its name and type alone, so no line there
/// claims anything.
#[test]
fn an_unknown_in_a_match_arms_sub_says_why_no_line_claims_it() {
    let source = "enum Kind { A, B }\n\
         structure def Plate : Costed {\n\
         param supplier : String = \"a\"   param part_number : String = \"b\"\n\
         param unit_cost : Money = 2USD   param lead_time : Time = 1h\n\
         param quantity_produced : Real = auto\n\
         constraint quantity_produced >= 0.0   constraint quantity_produced <= 40.0 }\n\
         structure def Top { param k : Kind = Kind.A\n\
         match k { A => sub l : Plate, B => sub j : Plate }\n\
         minimize cost(self.descendants) }";
    // `k` is a parameter a user may give as `auto`, so it is a warning.
    let (errors, warnings) = reported(source);
    let ([], [warning]) = (&errors[..], &warnings[..]) else {
        panic!("one warning: {errors:#?} {warnings:#?}");
    };
    let why = "l.quantity_produced is decided inside Plate; l is declared in a `match` arm, where \
               a sub takes no braces; declare it under a `where` instead to decide it here";
    assert!(warning.message.contains(why), "{}", warning.message);
}

/// An unknown no line claims is named by its whole path, with why and what
/// to change.
#[test]
fn an_unknown_no_line_claims_says_why() {
    for (source, expression, clauses) in [
        (
            format!("{LEAF}structure def Top3 {{ let v = Mid()   minimize v.leaf.mass }}"),
            "v.leaf.mass",
            "v.leaf.t is decided inside Leaf; v is a value and a call takes no path yet; declare \
             it as a sub to decide it here",
        ),
        (
            format!("{LEAF}structure def Asm {{ let v = Leaf()   minimize v.mass }}"),
            "v.mass",
            "v.t is decided inside Leaf; v is a value; write `t: auto` in the call that makes it, \
             or declare it as a sub, to decide it here",
        ),
        (
            format!(
                "{LEAF}structure def Holder {{ pub let v = Leaf() }}\n\
                 structure def Asm {{ sub m : Holder   minimize self.m.v.mass }}"
            ),
            "self.m.v.mass",
            "m.v.t is decided inside Leaf; m.v is a value and a call takes no path yet; declare \
             it as a sub to decide it here",
        ),
        (
            format!(
                "{LEAF}structure def Asm {{ sub xs : List<Leaf>   constraint self.xs.count == 2\n\
                 minimize self.xs[0].mass }}"
            ),
            "self.xs[0].mass",
            "xs[0].t is decided inside Leaf; xs is a collection and a path goes through none yet; \
             declare the part as a sub of its own to decide it here",
        ),
        (
            format!("{LEAF}structure def Asm {{ sub m = Mid()   minimize self.m.leaf.mass }}"),
            "self.m.leaf.mass",
            "m.leaf.t is decided inside Leaf; m is written as a call and a call takes no path \
             yet; write it with braces to decide it here",
        ),
        (
            format!(
                "{LEAF}structure def Shut {{ priv sub leaf : Leaf   pub let mass = self.leaf.mass \
                 }}\nstructure def Asm {{ sub m : Shut   minimize self.m.mass }}"
            ),
            "self.m.mass",
            "m.leaf.t is decided inside Leaf; m.leaf is a `priv` sub of Shut; write it there \
             without `priv` to decide it here",
        ),
        (
            "structure def Cut { let x : Length = auto   constraint x >= 1mm   pub let y = x }\n\
             structure def Asm { sub c : Cut   minimize self.c.y }"
                .to_string(),
            "self.c.y",
            "c.x is decided inside Cut; x is a `let`, which is set where it is written; declare \
             it as a `param` of Cut to decide it here",
        ),
        (
            format!(
                "{LEAF}structure def Asm {{ sub m : Mid {{ let v = Leaf()   minimize v.mass }} }}"
            ),
            "v.mass",
            "m/braces.v.t is decided inside Leaf; v is a value in the braces of m, which hold no \
             sub; declare it as a sub outside them to decide it here",
        ),
        (
            format!(
                "{LEAF}fn made() -> Leaf {{ Leaf() }}\n\
                 structure def Asm {{ let v = made()   minimize v.mass }}"
            ),
            "v.mass",
            "v.t is decided inside Leaf; v is a value and a call takes no path yet; declare it as \
             a sub to decide it here",
        ),
    ] {
        assert_chooses_nothing(&source, expression, clauses);
    }
}

/// A `let` of the definition that decides it is set by no line from outside,
/// whatever holds the instance: no other advice is given first.
#[test]
fn an_unknown_written_as_a_let_says_so_wherever_it_is() {
    let cut = "structure def Cut { let x : Length = auto   constraint x >= 1mm   pub let y = x }\n\
               structure def Holder { pub let v = Cut() }\n\
               structure def Shut { priv sub c : Cut   pub let y = self.c.y }\n\
               fn made() -> Cut { Cut() }\n";
    for (held, place, expression) in [
        ("sub c : Cut", "c.x", "self.c.y"),
        ("let v = Cut()", "v.x", "v.y"),
        ("let v = made()", "v.x", "v.y"),
        ("sub m : Holder", "m.v.x", "self.m.v.y"),
        ("sub m : Shut", "m.c.x", "self.m.y"),
        ("sub c = Cut()", "c.x", "self.c.y"),
        (
            "sub xs : List<Cut>   constraint self.xs.count == 2",
            "xs[0].x",
            "self.xs[0].y",
        ),
    ] {
        assert_chooses_nothing(
            &format!("{cut}structure def Asm {{ {held}   minimize {expression} }}"),
            expression,
            &format!(
                "{place} is decided inside Cut; x is a `let`, which is set where it is written; \
                 declare it as a `param` of Cut to decide it here"
            ),
        );
    }
}

/// The `auto` the report says to write in the call that makes a value is
/// one the source takes, and leaves nothing to report.
#[test]
fn the_auto_a_report_tells_a_call_to_write_answers_it() {
    assert_neither(&format!(
        "{LEAF}structure def Asm {{ let v = Leaf(t: auto)   minimize v.mass }}"
    ));
}

/// An objective that has something to choose is warned of, each unknown
/// named by its whole path.
#[test]
fn an_objective_that_reads_below_beside_what_it_chooses_is_a_warning() {
    for (source, line, clauses) in [
        (
            format!(
                "{WALL}structure def AsmOne {{ sub a : Wall {{ rho = 2   t = auto }}   sub b : \
                 Wall {{ rho = 3 }}\nminimize self.a.mass + self.b.mass }}"
            ),
            "minimize self.a.mass + self.b.mass",
            "b.t is decided inside Wall; to decide it here write sub b : Wall { rho = 3   t = \
             auto }",
        ),
        (
            format!(
                "{BEAM}structure def AsmK2 {{ sub a : BeamB {{ len = auto }}\n\
                 constraint self.a.len >= 10mm   constraint self.a.len <= 100mm   minimize \
                 self.a.k }}"
            ),
            "minimize self.a.k",
            "a.k is decided inside BeamB; to decide it here write sub a : BeamB { len = auto   k \
             = auto }",
        ),
        (
            format!(
                "{LEAF}structure def TopE {{ param w : Length = auto   constraint w >= 1mm\n\
                 constraint w <= 9mm   sub m : Mid\n\
                 minimize w where self.m.leaf.t > 5mm }}"
            ),
            "minimize w",
            "m.leaf.t, read in its guard, is decided inside Leaf; to decide it here write sub m : \
             Mid { leaf.t = auto }",
        ),
        (
            format!(
                "{LEAF}structure def Mid3 {{ sub leaf : Leaf {{ t = auto }} }}\n\
                 structure def Asm {{ param load : Real   sub m : Mid3\n\
                 minimize self.m.leaf.mass * load }}"
            ),
            "minimize self.m.leaf.mass * load",
            "m.leaf.t is decided inside Mid3; to decide it here write sub m : Mid3 { leaf.t = \
             auto }",
        ),
    ] {
        assert_warns(&source, line, clauses);
    }
}

#[test]
fn an_objective_over_what_it_chooses_is_not_reported() {
    for source in [
        format!(
            "{BEAM}structure def AsmK2Both {{ sub a : BeamB {{ len = auto   k = auto }}\n\
             constraint self.a.len >= 10mm   constraint self.a.len <= 100mm   minimize self.a.k }}"
        ),
        PLATE_OWN.to_string(),
        format!(
            "{LEAF}structure def Top {{ sub m : Mid {{ leaf.t = auto }}   minimize self.m.leaf.mass }}"
        ),
    ] {
        assert_neither(&source);
    }
}

/// What the source does not settle is not reported: a compile error needs a
/// proof.
#[test]
fn a_read_that_cannot_be_followed_raises_neither() {
    assert_neither(&format!(
        "{LEAF}structure def Top {{ param n : Int = 0   sub leaf : Leaf\n\
         sub next : Top where self.n > 0 {{ n = self.n - 1 }}\n\
         minimize self.leaf.mass + self.next.leaf.mass }}"
    ));
}

/// What places a body the objective measures is something it reads, and a
/// pose that reads an unknown, or a parameter a user may give as one, leaves
/// it something to choose. One that reads neither leaves it nothing.
#[test]
fn a_placed_body_is_read_where_its_pose_puts_it() {
    let part = "structure def P { param h : Length = auto   constraint h >= 1mm\n\
                constraint h <= 9mm   pub let body = box(h, h, h) }\n";
    let top = |own: &str, at: &str| {
        format!(
            "{part}structure def Top {{ {own}   sub a : P{at}   sub b : P\n\
             minimize volume(union(self.a.body, self.b.body)) }}"
        )
    };
    let pose = " at frame3(point3(self.u, 0mm, 0mm), orient_identity())";
    assert_neither(&top(
        "param u : Length = auto   constraint u >= 1mm   constraint u <= 9mm",
        pose,
    ));
    assert_neither(&top("param u : Length = 2mm", pose));
    assert_neither(&top("", " at auto"));
    let constant = " at frame3(point3(2mm, 0mm, 0mm), orient_identity())";
    assert_chooses_nothing(
        &top("", constant),
        "volume(union(self.a.body, self.b.body))",
        "a.h is decided inside P; to decide it here write sub a : P { h = auto } at \
         frame3(point3(2mm, 0mm, 0mm), orient_identity()); b.h is decided inside P; to decide it \
         here write sub b : P { h = auto }",
    );
}

/// An objective in a sub's braces is a member of the sub's instance and a
/// line of its writer's: it chooses either's unknowns, and what is below it
/// is below the sub, claimed in the sub's own braces.
#[test]
fn an_objective_in_braces_is_judged_from_its_sub() {
    for braces in [
        "sub p : PlateOwn { maximize t }",
        "sub p : PlateOwn { t = auto   maximize t }",
    ] {
        assert_neither(&format!("{PLATE_OWN}structure def Asm8 {{ {braces} }}"));
    }
    let given = "structure def Asm8 { sub p : PlateOwn { t = 5mm   maximize t } }";
    let (errors, warnings) = reported(&format!("{PLATE_OWN}{given}"));
    assert!(
        matches!(&errors[..], [error] if error.code == Some(DiagnosticCode::ObjectiveInert)),
        "a given `t` is no unknown, here or below: {errors:#?}"
    );
    assert!(warnings.is_empty(), "{warnings:#?}");
    assert_chooses_nothing(
        &format!("{LEAF}structure def Top {{ sub m : Mid {{ minimize leaf.mass }} }}"),
        "leaf.mass",
        "leaf.t is decided inside Leaf; to decide it here write sub m : Mid { minimize leaf.mass   \
         leaf.t = auto }",
    );
    assert_neither(&format!(
        "{LEAF}structure def Top {{ sub m : Mid {{ minimize leaf.mass   leaf.t = auto }} }}"
    ));
    assert_warns(
        &format!(
            "{LEAF}structure def Asm {{ let w : Length = auto   constraint w >= 1mm   constraint \
             w <= 9mm\nsub m : Mid {{ minimize leaf.t + self.w }} }}"
        ),
        "minimize leaf.t + self.w",
        "m.leaf.t is decided inside Leaf; to decide it here write sub m : Mid { minimize leaf.t + \
         self.w   leaf.t = auto }",
    );
    assert_neither(&format!(
        "{LEAF}structure def Asm {{ sub k : Leaf   sub m : Mid {{ minimize self.k.t }} }}"
    ));
}

/// Two objectives in the braces of one sub, and one in another's, are each
/// judged by what its own terms can be affected by.
#[test]
fn each_braces_objective_is_judged_by_its_own_terms() {
    let source = format!(
        "{LEAF}structure def Asm {{ let w : Length = auto   constraint w >= 1mm\n\
         sub m : Mid {{ minimize self.w   minimize leaf.mass }}\n\
         sub n : Mid {{ minimize leaf.t + self.w }} }}"
    );
    let (errors, warnings) = reported(&source);
    assert_eq!(
        (errors.len(), warnings.len()),
        (1, 1),
        "{errors:#?} {warnings:#?}"
    );
    assert!(errors[0].message.contains("write sub m"), "{errors:#?}");
    assert!(warnings[0].message.contains("write sub n"), "{warnings:#?}");
}

/// A sub declared in two branches: an objective in the braces of one
/// declaration is reported with that declaration's line. What decides which
/// sub is there is a parameter a writer may leave open, so each may choose.
#[test]
fn an_objective_in_braces_is_reported_with_its_own_declarations_line() {
    let source = format!(
        "{LEAF}structure def Asm {{ param on : Bool = true\n\
         where on {{ sub m : Mid {{ minimize leaf.mass }} }} else {{\n\
         sub m : Mid {{ minimize leaf.t }} }} }}"
    );
    let (errors, warnings) = reported(&source);
    assert!(errors.is_empty(), "{errors:#?}");
    let messages: Vec<&str> = warnings.iter().map(|w| w.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "`minimize leaf.mass` reads what it does not choose: m.leaf.t is decided inside Leaf; \
             to decide it here write sub m : Mid { minimize leaf.mass   leaf.t = auto }",
            "`minimize leaf.t` reads what it does not choose: m.leaf.t is decided inside Leaf; to \
             decide it here write sub m : Mid { minimize leaf.t   leaf.t = auto }",
        ]
    );
}

/// A sub declared in two branches: each declaration's objective is judged by
/// its own terms, an error where they have nothing to choose, whichever
/// branch it is in and whatever else has the name.
#[test]
fn an_objective_in_braces_is_judged_by_its_own_declarations_terms() {
    let asm = |then: &str, otherwise: &str| {
        reported(&format!(
            "{LEAF}fn made() -> Mid {{ Mid() }}\n\
             structure def Asm {{ let w : Length = auto   constraint w >= 1mm   let on = 2mm > 1mm\n\
             where on {{ {then} }} else {{ {otherwise} }} }}"
        ))
    };
    let error = "sub m : Mid { minimize leaf.mass }";
    let warning = "sub m : Mid { minimize leaf.t + self.w }";
    let claims = |reports: &[Diagnostic], objective: &str| {
        let line = format!("write sub m : Mid {{ {objective}   leaf.t = auto }}");
        matches!(reports, [report] if report.message.ends_with(&line))
    };
    for (then, otherwise) in [(error, warning), (warning, error)] {
        let (errors, warnings) = asm(then, otherwise);
        assert!(claims(&errors, "minimize leaf.mass"), "{errors:#?}");
        assert!(
            claims(&warnings, "minimize leaf.t + self.w"),
            "{warnings:#?}"
        );
    }
    for (then, otherwise) in [("let m = made()", warning), (warning, "let m = made()")] {
        let (errors, warnings) = asm(then, otherwise);
        let [error] = &errors[..] else {
            panic!("one error, that a value and a sub share a name: {errors:#?}");
        };
        assert_ne!(
            error.code,
            Some(DiagnosticCode::ObjectiveCanChooseNothing),
            "{error:#?}"
        );
        assert!(
            claims(&warnings, "minimize leaf.t + self.w"),
            "{warnings:#?}"
        );
    }
}

/// A generic's line is a line of each of its specialisations, and an
/// inherited one of each definition that conforms: each is reported once.
#[test]
fn a_line_several_definitions_have_is_reported_once() {
    let source = format!(
        "{LEAF}trait Seal {{ param d : Length = 1mm }}\n\
         structure def One : Seal {{ param d : Length = 1mm }}\n\
         structure def Two : Seal {{ param d : Length = 2mm }}\n\
         structure def Box<T: Seal> {{ param s : T   sub leaf : Leaf   minimize self.leaf.mass }}\n\
         structure def Top {{ sub a : Box<One>   sub b : Box<Two> }}"
    );
    let (errors, _) = reported(&source);
    let ours = errors
        .iter()
        .filter(|error| error.code == Some(DiagnosticCode::ObjectiveCanChooseNothing));
    assert_eq!(ours.count(), 1, "{errors:#?}");
}
