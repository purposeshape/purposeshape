//! The family "a call declaring a child": a call over terms that may be a
//! slot, whose run declares children at its sites, and a cell over its
//! first child.

use reify_eval_core::Step;

use crate::sequences::design::{
    Bind, Decl, ModelPath, Part, PartType, Site, ToyKind, call, call_step, calls_value, cell, decl,
    declarer, input, named, passed, site, step,
};
use crate::sequences::under_r::{at, read};
use crate::trial_truth::template::{
    Family, Filling, K1Bound, Member, OnTrial, Scope, Seat, Slot, Template,
};

use crate::toy;

use super::shared::{every_filling, hole, no_swap, reads};

/// The call's terms, in order.
const TERMS: [&[&str]; 4] = [&["a"], &["i"], &["a", "i"], &["i", "a"]];

/// What the call's sites declare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sites {
    /// One site, declaring one child always.
    DeclaringAlways,
    /// The same site, declaring only while the flag slot f, bound at the
    /// call's "when", holds.
    WhileF,
    /// One site, declaring a child per term.
    OnePerTerm,
    /// Three sites, the middle one's callee reading a, passed down by the
    /// call as "x": a child declared before the run reads a, one that reads
    /// it, and one declared after.
    Three,
    /// Two sites, the first declaring its child in the request that also
    /// reads a, bound at the call's "beside": a child declared in the
    /// request of a read that depends, and one declared after.
    BesideA,
}

const SITES: [Sites; 5] = [
    Sites::DeclaringAlways,
    Sites::WhileF,
    Sites::OnePerTerm,
    Sites::Three,
    Sites::BesideA,
];

/// What the first site gives its one child beside the call's sum, so that
/// a candidate can make a child, and the call, negative.
const FIRST_OFFSET: i64 = -1;

/// The index of the slot m/<1> among the family's slots.
const FIRST_CHILD: usize = 2;

/// The child of m at the chain `sites`, then the iteration `each`.
fn child(sites: &[u64], each: Option<u64>) -> ModelPath {
    at(&["m"]).child(call_step(sites, each))
}

impl Sites {
    fn sites(self) -> Vec<Site> {
        let first = site(&[1], false, FIRST_OFFSET, cell([]));
        match self {
            Sites::DeclaringAlways | Sites::WhileF => vec![first],
            Sites::OnePerTerm => vec![site(&[1], true, 0, cell([]))],
            Sites::Three => {
                let over_x = decl(ToyKind::Cell, [("1", passed("x", []))]);
                vec![
                    first,
                    site(&[2], false, 0, over_x),
                    site(&[3], false, 0, cell([])),
                ]
            }
            Sites::BesideA => vec![first.reading_beside(), site(&[2], false, 0, cell([]))],
        }
    }

    /// The bindings the call has beside its terms and sites.
    fn bindings(self) -> Vec<(&'static str, Bind)> {
        match self {
            Sites::WhileF => vec![("when", read(&["f"]))],
            Sites::Three => vec![("x", read(&["a"]))],
            Sites::BesideA => vec![(toy::BESIDE, read(&["a"]))],
            Sites::DeclaringAlways | Sites::OnePerTerm => Vec::new(),
        }
    }

    /// The step of the first child the sites declare.
    fn first_child(self) -> Step {
        match self {
            Sites::OnePerTerm => call_step(&[1], Some(0)),
            _ => call_step(&[1], None),
        }
    }

    fn in_words(self) -> &'static str {
        match self {
            Sites::DeclaringAlways => "<1> declaring cell[] given the sum - 1",
            Sites::WhileF => {
                "<1> declaring cell[] given the sum - 1, only while f, bound at \"when\", holds"
            }
            Sites::OnePerTerm => "<1> declaring cell[] at <1[j]> for each term j, given the term",
            Sites::Three => {
                "<1> declaring cell[] given the sum - 1; <2> declaring cell[given, x] given the \
                 sum, x being a passed down by m; <3> declaring cell[] given the sum"
            }
            Sites::BesideA => {
                "<1> declaring cell[] given the sum - 1 in the request that also reads a, bound \
                 at the call's \"beside\"; <2> declaring cell[] given the sum, in a request of \
                 its own"
            }
        }
    }
}

/// m = call(Tm, sites), its sites at the input "m.calls".
fn the_call(terms: &[&str], sites: Sites) -> Member {
    let mut decl: Decl = call(terms.iter().map(|term| read(&[term])), input("m.calls"));
    for (name, bind) in sites.bindings() {
        decl.bindings.insert(name.to_owned(), bind);
    }
    let words = format!(
        "a call over [{}], its sites (the input \"m.calls\"): {}",
        terms.join(", "),
        sites.in_words()
    );
    Member {
        name: "m",
        decl,
        words,
        inputs: vec![(named("m.calls"), calls_value(sites.sites()))],
    }
}

/// k = cell[m's first child].
fn the_cell_k(sites: Sites) -> Member {
    let first = sites.first_child();
    let over = cell([declarer([step("m"), first])]);
    Member::of("k", over, "cell[m's first child]".to_owned())
}

/// m = call([Tm], sites) and k = cell[m's first child]: Tm is a, i, a then
/// i, or i then a; the sites one declaring always, one declaring only
/// while the flag slot f, bound at the call's "when", holds, one child per
/// term, three sites, the middle one's callee reading a through a
/// binding the call passes down, or two sites, the first declaring its
/// child in the request that also reads a, bound at the call's "beside".
/// The slots: a, supposed 0, 1 and 2; f, supposed true or false, and as a
/// probe family an int; and as a probe family the child m/<1>, supposed
/// two ints. It is for a child a body declares under the trial, declared
/// before and after its run first depended, and declared in the same
/// request as a read that depended (the rule of `sequences::dependence`;
/// contract 6 once landed); a child that exists only under the trial.
///
/// A child a call declared cannot be held in an edited snapshot, so a
/// trial supposing m/<1> has none, and K2 to K4 alone judge its reads.
pub fn a_call_declaring_a_child() -> Family {
    let members = |filling: &Filling| {
        let sites = SITES[filling.choice(1)];
        vec![the_call(TERMS[filling.choice(0)], sites), the_cell_k(sites)]
    };
    let terms: Vec<String> = TERMS.iter().map(|terms| terms.join(" then ")).collect();
    let terms: Vec<&str> = terms.iter().map(String::as_str).collect();
    let sites = SITES.map(Sites::in_words);
    Family {
        name: "a call declaring a child",
        template: Template {
            holes: vec![hole("Tm", &terms), hole("sites", &sites)],
            members: Box::new(members),
            opener_in: Scope::R,
        },
        slots: vec![
            Slot {
                name: "a",
                of_type: PartType::Int,
                seat: Seat::Member {
                    of: Scope::R,
                    held: 6,
                },
                outcomes: vec![Part::Int(0), Part::Int(1), Part::Int(2)],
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
            Slot {
                name: "m/<1>",
                of_type: PartType::Int,
                seat: Seat::Below {
                    at: child(&[1], None),
                },
                outcomes: vec![Part::Int(70), Part::Int(-80)],
                gate_leaves_out: Vec::new(),
            },
        ],
        i_holds: 5,
        reads: [
            reads(&[&["a"], &["f"], &["i"], &["m"], &["k"]]),
            vec![
                child(&[1], None),
                child(&[1], Some(0)),
                child(&[1], Some(1)),
                child(&[2], None),
                child(&[3], None),
            ],
            reads(&[&["none"]]),
        ]
        .concat(),
        deciding: vec![vec![at(&["k"])], vec![at(&["m"])]],
        k1_bound: Box::new(
            |_, on_trial: &OnTrial, _| match on_trial.contains(&FIRST_CHILD) {
                true => K1Bound::NoEdit,
                false => K1Bound::every_read(),
            },
        ),
        swapped: no_swap(),
        smallest: every_filling(),
    }
}
