//! The designs walked, each with the paths asked of it and what is due at
//! each.

use reify_eval_core::{Answer, Erased, Failure, Outcome, Ref};
use reify_ir::Value;

use crate::cell_result::CellResult;
use crate::declarations::INSTANCE;
use crate::subject_bindings::SubjectNames;
use crate::test_support::{length, member_step};
use crate::verdict::{Verdict, VerdictState};

/// A design, and what every order of the ready work of one request for its
/// asked paths is held to.
pub(super) struct Design {
    pub(super) name: &'static str,
    pub(super) source: String,
    /// The definition asked as a root.
    pub(super) root: &'static str,
    /// Each path asked, with what it must be told.
    pub(super) asked: Vec<(&'static str, Told)>,
    /// How many times the unit that takes the most rounds is evaluated, the
    /// last time included.
    pub(super) rounds: usize,
}

/// What a path is told, typed as the kind of its node answers: all of the
/// answer, so an order that changed a cause, a diagnostic, a blocking ref
/// or what a verdict is about shows.
#[derive(Debug, PartialEq)]
pub(super) enum Told {
    Cell(Answer<CellResult>),
    Verdict(Answer<Verdict>),
}

impl Told {
    /// `answer`, typed as this one is.
    pub(super) fn typed_alike(&self, answer: Answer<Erased>) -> Told {
        match self {
            Told::Cell(_) => Told::Cell(answer.downcast()),
            Told::Verdict(_) => Told::Verdict(answer.downcast()),
        }
    }
}

/// A cell of the defined `value`, with nothing to report.
fn cell(value: Value) -> Told {
    Told::Cell(Answer::Final(Outcome::of(CellResult::new(
        value,
        None,
        &[],
    ))))
}

/// A cell blocked by the member `name` beside it, which failed.
fn blocked_by_own(name: &str) -> Told {
    let at = own(name);
    Told::Cell(Answer::Final(Outcome::Failure(Failure::BlockedBy { at })))
}

/// The ref a unit reads the member `name` of its own instance by.
fn own(name: &str) -> Ref {
    Ref::binding(INSTANCE).step(member_step(name))
}

/// A structure, a function that makes one, and one that opens a member of
/// the one it is given.
const PLATES: &str = "structure def Plate { param t : Length  pub let w = t * 2 }\n\
                      fn mk(t : Length) -> Plate { Plate(t: t) }\n\
                      fn width(p : Plate) -> Length { p.w }\n";

/// Each sibling reads a flag, then the parameter its branch takes, then
/// makes a plate of it, then opens the plate's member: four needs, so five
/// rounds, and the two units' needs and the nodes they make come between
/// one another.
pub(super) fn siblings_that_each_make_an_instance_and_open_its_member() -> Design {
    let siblings = "structure def S {\n\
                    \x20 param flag : Bool = true\n\
                    \x20 param a : Length = 2mm\n\
                    \x20 param b : Length = 5mm\n\
                    \x20 let m = width(if flag then mk(a) else mk(b))\n\
                    \x20 let n = width(if flag then mk(b) else mk(a))\n\
                    }\n";
    Design {
        name: "siblings that each make an instance and open its member",
        source: [PLATES, siblings].concat(),
        root: "S",
        asked: vec![("S.m", cell(length(4.0))), ("S.n", cell(length(10.0)))],
        rounds: 5,
    }
}

/// Each sibling reads the same list, then opens a member of every element of
/// it, two in one need: the corpus's design of quantifiers over a list of
/// structures.
pub(super) fn siblings_that_each_open_a_member_of_every_element_of_a_list() -> Design {
    let source = include_str!(
        "../../../tests/corpus/evaluator-reads/binder-member-read-over-a-list-opens-each-element.ri"
    );
    Design {
        name: "siblings that each open a member of every element of a list",
        source: source.to_owned(),
        root: "Asm",
        asked: vec![
            ("Asm.some", cell(Value::Bool(true))),
            ("Asm.all", cell(Value::Bool(false))),
        ],
        rounds: 3,
    }
}

/// Units that make nothing and open nothing: a quantifier that reads its
/// list and then what its body names, and a match that reads its subject
/// and then what its arm names.
pub(super) fn siblings_that_read_in_several_rounds() -> Design {
    let source = "enum Outline { Round { radius: Length }, Bare }\n\
                  structure def S {\n\
                  \x20 param xs : List<Length> = [1mm, 3mm]\n\
                  \x20 param lo : Length = 1mm\n\
                  \x20 param o : Outline = Round { radius: 2mm }\n\
                  \x20 param a : Length = 2mm\n\
                  \x20 param b : Length = 5mm\n\
                  \x20 let e = exists x in xs: x > lo\n\
                  \x20 let m = match o { Round { radius: r } => r + a, Bare => b }\n\
                  }\n";
    Design {
        name: "siblings that read in several rounds",
        source: source.to_owned(),
        root: "S",
        asked: vec![("S.e", cell(Value::Bool(true))), ("S.m", cell(length(4.0)))],
        rounds: 3,
    }
}

/// A list of shapes read through a sub placed by an `at`: one need asks the
/// member and its placement, two nodes that work in either order.
pub(super) fn a_read_placed_by_its_sub() -> Design {
    let source = "structure def Peg {\n\
                  \x20 param w : Length = 10mm\n\
                  \x20 pub let parts = [box(w, w, w)]\n\
                  }\n\
                  structure def Pair {\n\
                  \x20 sub b : Peg at transform3(orient_identity(), vec3(50mm, 0mm, 0mm))\n\
                  \x20 let n = self.b.parts.count\n\
                  }\n";
    Design {
        name: "a read placed by its sub",
        source: source.to_owned(),
        root: "Pair",
        asked: vec![("Pair.n", cell(Value::Int(1)))],
        rounds: 2,
    }
}

/// Each reader asks both failing members in one need, in the order it
/// writes them. It is blocked by the first of them in need order, whichever
/// of them failed first.
pub(super) fn readers_of_two_members_that_fail() -> Design {
    let source = "structure def S {\n\
                  \x20 param w : Length = 10mm\n\
                  \x20 let body = box(w, w, w)\n\
                  \x20 let slow = volume(body)\n\
                  \x20 let fast = volume(box(1mm, 1mm, 1mm))\n\
                  \x20 let z = slow + fast\n\
                  \x20 let y = fast + slow\n\
                  }\n";
    Design {
        name: "readers of two members that fail",
        source: source.to_owned(),
        root: "S",
        asked: vec![
            ("S.z", blocked_by_own("slow")),
            ("S.y", blocked_by_own("fast")),
        ],
        rounds: 2,
    }
}

/// A constraint whose unit makes an instance and opens its member, beside a
/// cell with the same expression: the constraint kind's body drives its
/// rounds as the cell's does, and its verdict names what they read.
pub(super) fn a_constraint_beside_a_cell() -> Design {
    let scope = "structure def S {\n\
                 \x20 param flag : Bool = true\n\
                 \x20 param a : Length = 2mm\n\
                 \x20 param b : Length = 5mm\n\
                 \x20 let m = width(if flag then mk(a) else mk(b))\n\
                 \x20 constraint width(if flag then mk(a) else mk(b)) > 3mm\n\
                 }\n";
    let satisfied = Verdict {
        state: VerdictState::Satisfied,
        about: vec![own("flag"), own("a")],
        subjects: SubjectNames::NONE.clone(),
    };
    Design {
        name: "a constraint beside a cell",
        source: [PLATES, scope].concat(),
        root: "S",
        asked: vec![
            (
                "S/constraint[0]",
                Told::Verdict(Answer::Final(Outcome::of(satisfied))),
            ),
            ("S.m", cell(length(4.0))),
        ],
        rounds: 5,
    }
}
