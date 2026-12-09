//! The family "an opener inside an instance": the opener declared in the
//! scope inst, a member of r, so that it names a member of r through a
//! binding inst passes down, and inst itself and inst's members by its
//! declarer. Its reads in order put a passed binding first, a; reversed,
//! a member of the instance, inst/w. Its slots give an unknown reached
//! through a passed binding, a, and one that is a member of the instance,
//! u.

use std::collections::BTreeSet;

use crate::sequences::design::{ModelPath, Part, PartType, cell, members, named, scope, step};
use crate::sequences::under_r::at;
use crate::trial_truth::template::{
    Family, Filling, K1Bound, Member, OnTrial, Scope, Seat, Slot, Template,
};

use super::shared::{every_filling, hole, no_swap, reads};

/// The instance the opener is declared in.
const INST: Scope = Scope::Instance("inst");

/// A term of the cell w, a member of inst.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Term {
    /// r's a, passed down by inst.
    A,
    /// inst's own u.
    U,
    /// r's i, passed down by inst.
    I,
}

const TERM_LISTS: [&[Term]; 4] = [&[Term::A], &[Term::U], &[Term::I], &[Term::A, Term::U]];

/// The index of the slot u among the family's slots.
const U: usize = 1;

impl Term {
    fn place(self) -> ModelPath {
        match self {
            Term::A => at(&["a"]),
            Term::U => at(&["inst", "u"]),
            Term::I => at(&["i"]),
        }
    }

    fn in_words(self) -> &'static str {
        match self {
            Term::A => "a",
            Term::U => "u",
            Term::I => "i",
        }
    }
}

/// `terms` in words.
fn in_words(terms: &[Term]) -> String {
    let words: Vec<_> = terms.iter().map(|term| term.in_words()).collect();
    format!("[{}]", words.join(", "))
}

/// inst, a scope over the members input "inst.m" holding w = cell[Tw],
/// each term named as a member of inst names it.
fn the_instance(terms: &[Term]) -> Member {
    let w = cell(terms.iter().map(|term| INST.names(&term.place())));
    let words = format!(
        "a scope over the members input \"inst.m\" holding w = cell{}",
        in_words(terms)
    );
    let mut inst = Member::of("inst", scope("inst.m"), words);
    inst.inputs
        .push((named("inst.m"), members([(step("w"), w)])));
    inst
}

/// inst = scope({w = cell[Tw]}), a member of r, holding the opener and the
/// slot u: Tw is [a], [u], [i] or [a, u], a and i passed down by inst. The
/// slots: a, a member of r, and u, a member of inst, each supposed two
/// ints. It is for a read through a view that names a passed binding:
/// read in order, the opener's first constraint is a, a passed binding,
/// read before anything in the view has worked inst out; reversed, the
/// first is inst/w, a member of inst, and a is read after the view worked
/// inst out. And for an unknown reached through a passed binding (a) or a
/// member of the instance (u), in a solve family each a part of the solve
/// inside inst.
///
/// Where u is on trial, inst has read the members input the edit replaced
/// u in, so its read is left out.
pub fn an_opener_inside_an_instance() -> Family {
    let members = |filling: &Filling| vec![the_instance(TERM_LISTS[filling.choice(0)])];
    let k1_bound = |_: &Filling, on_trial: &OnTrial, _: &[Part]| match on_trial.contains(&U) {
        true => K1Bound::Edit {
            left_out: BTreeSet::from([at(&["inst"])]),
        },
        false => K1Bound::every_read(),
    };
    let choices: Vec<String> = TERM_LISTS.iter().map(|terms| in_words(terms)).collect();
    let choices: Vec<&str> = choices.iter().map(String::as_str).collect();
    Family {
        name: "an opener inside an instance",
        template: Template {
            holes: vec![hole("Tw", &choices)],
            members: Box::new(members),
            opener_in: INST,
        },
        slots: vec![
            Slot {
                name: "a",
                of_type: PartType::Int,
                seat: Seat::Member {
                    of: Scope::R,
                    held: 2,
                },
                outcomes: vec![Part::Int(7), Part::Int(-40)],
            },
            Slot {
                name: "u",
                of_type: PartType::Int,
                seat: Seat::Member { of: INST, held: 3 },
                outcomes: vec![Part::Int(8), Part::Int(-50)],
            },
        ],
        i_holds: 1000,
        reads: reads(&[
            &["a"],
            &["i"],
            &["inst"],
            &["inst", "u"],
            &["inst", "none"],
            &["inst", "w"],
        ]),
        deciding: vec![
            vec![at(&["a"]), at(&["inst", "w"])],
            vec![at(&["inst", "u"])],
        ],
        k1_bound: Box::new(k1_bound),
        swapped: no_swap(),
        smallest: every_filling(),
    }
}
