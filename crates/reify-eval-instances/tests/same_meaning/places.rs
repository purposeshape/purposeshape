//! I5. One instance, any role: two instances of one definition given equal
//! argument values answer equally at every relative path, whatever their
//! role, depth and parent, and the second costs no body run.
//!
//! One program puts the definition `B` at each place of [`PLACES`]. For
//! every ordered pair of them, a fresh host is asked for every path of
//! [`BELOW`] at the first place and then at the second. The second place
//! must answer as the first did, and must run no body: a node reused at a
//! second place costs no body run when its reads give equal contents
//! (contract 5.3).
//!
//! **Left out.** The body runs of the instance node itself and of its
//! `/problem`, which read what the instance was declared with: a place is
//! asked for both before it is counted. And two costs that follow from
//! what a place is given ([`Given`]), each allowed only between two places
//! that differ in it:
//!
//! - The parameter's own cell, between a place handed the parameter's
//!   value and one that works it out. A default and an argument written
//!   with the same expression are one computation, and share it.
//! - The verdict on arguments and the summary that reads it, between a
//!   place given the parameter and one given nothing: the verdict names the
//!   parameters it is about, so the two verdicts differ in content though
//!   both are satisfied.

use std::collections::BTreeMap;

use reify_core::InstancePath;

use crate::asked::{Asked, Asking};
use crate::program::{Compiled, Program, path};
use crate::said::said;

/// How a place comes by the parameter `d` of `B`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Given {
    /// Nothing is given: the instance evaluates the default.
    Nothing,
    /// An argument is written, which the parameter's cell evaluates.
    Written,
    /// A value is handed over: a call's argument, evaluated by the cell
    /// that makes the instance, or a field of the value opened.
    Value,
}

/// One place the definition `B` stands at.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub role: &'static str,
    /// The definition that puts `B` there, or nothing where another
    /// place's holder does, or `B` is a root.
    holder: &'static str,
    root: &'static str,
    /// The instance's path.
    at: &'static str,
    given: Given,
}

impl Place {
    /// Whether the path `below` may cost a body run here after `first` was
    /// answered: see the module's "Left out".
    fn may_run(&self, below: &str, first: &Place) -> bool {
        let differ_in = |given: Given| (self.given == given) != (first.given == given);
        match below {
            ".d" => differ_in(Given::Value),
            "/arguments" | "/summary" => differ_in(Given::Nothing),
            _ => false,
        }
    }
}

pub const PLACES: [Place; 11] = [
    Place {
        role: "a root",
        holder: "",
        root: "B",
        at: "B",
        given: Given::Nothing,
    },
    Place {
        role: "a sub given nothing",
        holder: "structure def S { sub b : B }\n",
        root: "S",
        at: "S.b",
        given: Given::Nothing,
    },
    Place {
        role: "a sub given its default in braces",
        holder: "structure def SG { sub b : B { d = 6mm } }\n",
        root: "SG",
        at: "SG.b",
        given: Given::Written,
    },
    Place {
        role: "a sub given its default in the call form",
        holder: "structure def SC { sub b = B(d: 6mm) }\n",
        root: "SC",
        at: "SC.b",
        given: Given::Written,
    },
    Place {
        role: "a sub two levels down",
        holder: "structure def Deep { sub s : S }\n",
        root: "Deep",
        at: "Deep.s.b",
        given: Given::Nothing,
    },
    Place {
        role: "the first element of a list",
        holder: "structure def L { sub xs : List<B>   constraint xs.count == 2 }\n",
        root: "L",
        at: "L.xs[0]",
        given: Given::Nothing,
    },
    Place {
        role: "the second element of a list",
        holder: "",
        root: "L",
        at: "L.xs[1]",
        given: Given::Nothing,
    },
    Place {
        role: "an element of a keyed collection, given its default",
        holder: "structure def K { sub xs : Keyed<B> { \"a\" => { d = 6mm } } }\n",
        root: "K",
        at: "K.xs[\"a\"]",
        given: Given::Written,
    },
    Place {
        role: "a made instance",
        holder: "structure def M { let v = B() }\n",
        root: "M",
        at: "M.v/made[0]",
        given: Given::Nothing,
    },
    Place {
        role: "a made instance given its default",
        holder: "structure def MG { let v = B(d: 6mm) }\n",
        root: "MG",
        at: "MG.v/made[0]",
        given: Given::Value,
    },
    Place {
        role: "an opened value",
        holder: "",
        root: "M",
        at: "M.v/open",
        given: Given::Value,
    },
];

/// The definition every place holds: a parameter, a cell reading it, a
/// constraint that holds and one that is broken, a sub, and a cell that
/// makes an instance and another that reads it.
const DEFINITION: &str = "\
structure def Tag { param k : Int = 7 }
structure def B {
    param d : Length = 6mm
    let twice = d * 2
    constraint d > 1mm
    constraint twice > 20mm
    sub tag : Tag
    let made = Tag(k: 3)
    let read = made.k
}
";

/// The paths asked below each place.
pub const BELOW: [&str; 12] = [
    ".d",
    ".twice",
    "/constraint[0]",
    "/constraint[1]",
    ".tag",
    ".tag.k",
    ".made",
    ".read",
    ".made/made[0].k",
    "/arguments",
    "/summary",
    "/as-value",
];

/// What the walk of the places reached.
#[derive(Debug, Default)]
pub struct Walked {
    /// The ordered pairs of places walked.
    pub pairs: u64,
    /// The paths answered at a second place at no body run.
    pub reused: u64,
    /// How many of those answers each place gave, as the second.
    pub reused_at: BTreeMap<&'static str, u64>,
}

/// Walks every ordered pair of places, and fails if a second place answers
/// otherwise than the first, costs a body run, or was never answered at
/// none.
pub fn walked() -> Walked {
    let program = program()
        .compiled()
        .unwrap_or_else(|why| panic!("the program of the places: {why}"));
    let mut walked = Walked::default();
    let mut problems = Vec::new();
    for first in &PLACES {
        for second in PLACES.iter().filter(|second| second.at != first.at) {
            walked.pairs += 1;
            problems.extend(second_place(&program, first, second, &mut walked));
        }
    }
    println!(
        "I5 one instance, any role: {} ordered pairs of {} places, {} answers at no body run; \
         by second place {:?}",
        walked.pairs,
        PLACES.len(),
        walked.reused,
        walked.reused_at
    );
    assert!(
        problems.is_empty(),
        "I5 one instance, any role: {} problems:\n{}\n--- the program\n{}",
        problems.len(),
        problems.join("\n"),
        self::program().text
    );
    for place in &PLACES {
        assert!(
            walked.reused_at.get(place.role).copied().unwrap_or(0) > 0,
            "I5 one instance, any role: {} was never answered at no body run, so the walk says \
             nothing of it",
            place.role
        );
    }
    walked
}

fn program() -> Program {
    let holders: String = PLACES.iter().map(|place| place.holder).collect();
    let mut roots: Vec<&str> = Vec::new();
    for place in &PLACES {
        if !roots.contains(&place.root) {
            roots.push(place.root);
        }
    }
    Program::new(format!("{DEFINITION}{holders}"), &roots)
}

/// Each problem of `second` asked after `first` on one fresh host, in
/// words.
fn second_place(
    program: &Compiled,
    first: &Place,
    second: &Place,
    walked: &mut Walked,
) -> Vec<String> {
    let mut asking = Asking::of(program);
    let at = |place: &Place, below: &str| -> InstancePath { path(&format!("{}{below}", place.at)) };
    let firsts: Vec<Asked> = BELOW
        .iter()
        .map(|below| asking.ask(&at(first, below)).0)
        .collect();
    for declared in ["", "/problem"] {
        let _ = asking.ask(&at(second, declared));
    }

    let mut problems = Vec::new();
    for (below, was) in BELOW.iter().zip(&firsts) {
        let asked = at(second, below);
        let (is, runs) = asking.ask(&asked);
        if is != *was {
            problems.push(format!(
                "`{}`, {}, is {}, but `{asked}`, {}, is {}",
                at(first, below),
                first.role,
                said(was),
                second.role,
                said(&is)
            ));
        } else if runs.total() == 0 {
            walked.reused += 1;
            *walked.reused_at.entry(second.role).or_insert(0) += 1;
        } else if !second.may_run(below, first) {
            let ran: Vec<String> = runs
                .by_kind()
                .filter(|(_, runs)| *runs > 0)
                .map(|(kind, runs)| format!("{runs} of {kind}"))
                .collect();
            problems.push(format!(
                "`{asked}`, {}, cost body runs ({}) after `{}`, {}, was answered",
                second.role,
                ran.join(", "),
                at(first, below),
                first.role
            ));
        }
    }
    if let Err(reported) = asking.quiet() {
        problems.push(format!("{} after {}: {reported}", second.role, first.role));
    }
    problems
}
