//! The family "an instance given an argument": a scope given the binding
//! k, whose member reads it as a passed binding, the scope a member of r
//! or of a guard on the flag slot f.

use crate::sequences::design::{
    Bind, Decl, Key, Part, PartType, Val, cell, members, named, passed, scope, step,
};
use crate::sequences::under_r::{at, read};
use crate::trial_truth::template::{Family, Filling, K1Bound, Member, Scope, Seat, Slot, Template};

use super::shared::{Over, every_filling, guard_over, hole, hole_over, no_swap, reads};

/// What the instance is given at k.
const ARGUMENTS: [Over; 3] = [Over::Member("a"), Over::Member("i"), Over::Constant(30)];

/// Where the instance is declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Declarer {
    /// r: inst.
    R,
    /// A guard g on f: g/inst.
    AGuardOnF,
}

const DECLARERS: [Declarer; 2] = [Declarer::R, Declarer::AGuardOnF];

impl Declarer {
    fn in_words(self) -> &'static str {
        match self {
            Declarer::R => "a member of r",
            Declarer::AGuardOnF => "a member of a guard on f",
        }
    }
}

/// The instance's members input: w = cell[k], k passed by the instance.
fn the_instances_members() -> (Key, Val) {
    let w = cell([passed("k", [])]);
    (named("inst.m"), members([(step("w"), w)]))
}

/// The instance, given at k what `k` binds.
fn the_instance(k: Bind) -> Decl {
    let mut inst = scope("inst.m");
    inst.bindings.insert("k".to_owned(), k);
    inst
}

/// The members of r that declare the instance, given `argument`, where
/// `declarer` says.
fn declaring(argument: Over, declarer: Declarer) -> Member {
    let words = format!(
        "a scope over the members input \"inst.m\": w = cell[k, passed by inst], given at k {}",
        argument.in_words()
    );
    match declarer {
        Declarer::R => {
            let mut inst = Member::of("inst", the_instance(argument.bind()), words);
            inst.inputs.push(the_instances_members());
            inst
        }
        Declarer::AGuardOnF => {
            let (k, passing) = match argument {
                Over::Member(name) => (passed(name, []), vec![name]),
                Over::Constant(_) => (argument.bind(), Vec::new()),
            };
            let held = vec![("inst", the_instance(k))];
            let words = format!(
                "a guard on f over the members input \"g.m\", passing down [{}]: inst = {words}",
                passing.join(", ")
            );
            let mut g = guard_over("g", read(&["f"]), held, &passing, words);
            g.inputs.push(the_instances_members());
            g
        }
    }
}

/// inst = scope({w = cell[passed k]}) with the binding k: k is a, i or a
/// constant; inst is a member of r, or a member of a guard g on the flag
/// slot f. The slots: a, supposed two ints; f, supposed true or false,
/// and as a probe family an int. It is for a passed binding read through
/// its declarer, the declarer's declaration depending or not.
pub fn an_instance_given_an_argument() -> Family {
    let members = |filling: &Filling| {
        let argument = ARGUMENTS[filling.choice(0)];
        vec![declaring(argument, DECLARERS[filling.choice(1)])]
    };
    let declarers = DECLARERS.map(Declarer::in_words);
    Family {
        name: "an instance given an argument",
        template: Template {
            holes: vec![hole_over("k", &ARGUMENTS), hole("inst", &declarers)],
            members: Box::new(members),
            opener_in: Scope::R,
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
                gate_leaves_out: Vec::new(),
            },
            Slot {
                name: "f",
                of_type: PartType::Flag,
                seat: Seat::Member {
                    of: Scope::R,
                    held: 9,
                },
                outcomes: vec![Part::Flag(true), Part::Flag(false), Part::Int(13)],
                gate_leaves_out: Vec::new(),
            },
        ],
        i_holds: 1000,
        reads: reads(&[
            &["a"],
            &["f"],
            &["i"],
            &["inst"],
            &["g"],
            &["inst", "w"],
            &["g", "inst"],
            &["g", "inst", "w"],
            &["none"],
        ]),
        deciding: vec![vec![at(&["inst", "w"]), at(&["g", "inst", "w"])]],
        k1_bound: Box::new(|_, _, _| K1Bound::every_read()),
        swapped: no_swap(),
        smallest: every_filling(),
    }
}
