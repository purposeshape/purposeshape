//! The designs walked, each with the paths asked of it and what is due at
//! each.

use reify_eval_core::{Answer, Erased, Outcome};
use reify_ir::Value;

use crate::cell_result::CellResult;
use crate::test_support::length;
use crate::verdict::Verdict;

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
