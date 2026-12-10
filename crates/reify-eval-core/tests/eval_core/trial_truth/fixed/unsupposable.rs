//! The family "what cannot be supposed": an opener one of whose unknowns
//! names no place of its own (an input, a constant, or the place an
//! earlier unknown names), as the probe and as the toy solve. Contract 6,
//! second bullet: what a view substitutes has exactly one path. The opener
//! answers the failure "not supposable" naming that unknown and tells no
//! log, so there is no trial to judge: the check is that answer, and every
//! node's answer against the reference interpreter's.

use reify_eval_core::{Core, Failure, Ref};

use crate::sequences::design::{
    Bind, Decl, Part, cell, constant, input, int, named, probe, problem, solve, solved_int,
};
use crate::sequences::seen::Seen;
use crate::sequences::under_r::read;
use crate::trial_truth::mismatch::{Check, Failures, Fault};
use crate::trial_truth::openers::Opener;
use crate::trial_truth::reached::{Count, Reached};
use crate::trial_truth::template::{KindOfFamily, Member};

use super::walk::{AROUND_THE_OPENER, Family, Fixed, Heard, against_the_reference_and_stated};

/// Which of the opener's unknowns names no place of its own.
#[derive(Debug, Clone, Copy)]
enum Unsupposable {
    /// u1, bound to the input "a0", after u0 bound to a.
    AnInput,
    /// u0, bound to a constant.
    AConstant,
    /// u1, bound to a, as u0 is.
    AnEarlierUnknownsPlace,
}

const EVERY: [Unsupposable; 3] = [
    Unsupposable::AnInput,
    Unsupposable::AConstant,
    Unsupposable::AnEarlierUnknownsPlace,
];

/// The parts the problem's one candidate supposes, one per unknown.
const PARTS: [i64; 2] = [7, -40];

impl Unsupposable {
    /// The opener's unknowns, and the index of the one that names no place
    /// of its own.
    fn unknowns(self) -> (Vec<Bind>, usize) {
        match self {
            Unsupposable::AnInput => (vec![read(&["a"]), input("a0")], 1),
            Unsupposable::AConstant => (vec![constant(int(9))], 0),
            Unsupposable::AnEarlierUnknownsPlace => (vec![read(&["a"]), read(&["a"])], 1),
        }
    }

    fn in_words(self) -> &'static str {
        match self {
            Unsupposable::AnInput => {
                "an unknown bound to an input: u0 names a, u1 the input \"a0\""
            }
            Unsupposable::AConstant => "an unknown bound to a constant: u0 names the constant 9",
            Unsupposable::AnEarlierUnknownsPlace => {
                "two unknowns naming one place: u0 and u1 name a"
            }
        }
    }

    fn unknowns_in_words(self) -> &'static str {
        match self {
            Unsupposable::AnInput => "a and the input \"a0\"",
            Unsupposable::AConstant => "the constant 9",
            Unsupposable::AnEarlierUnknownsPlace => "a and a",
        }
    }
}

/// The opener of `kind` over `unknowns`, reading a then x.
fn the_opener(kind: KindOfFamily, unknowns: Vec<Bind>, words: &str) -> Member {
    let reads = [read(&["a"]), read(&["x"])];
    let (name, decl, opener): (_, Decl, _) = match kind {
        KindOfFamily::Probe => ("p", probe(input("problem"), unknowns, reads), "the probe"),
        KindOfFamily::Solve => (
            "s",
            solve(input("problem"), unknowns, reads),
            "the toy solve",
        ),
    };
    let words =
        format!("{opener} of the problem at \"problem\", supposing {words}, reading a, then x");
    Member::of(name, decl, words)
}

/// The slot a: a plain cell in a probe family, part 0 of the solve in a
/// solve family.
fn the_slot(kind: KindOfFamily) -> Member {
    match kind {
        KindOfFamily::Probe => Member::of(
            "a",
            cell([input("a0")]),
            "a cell over the input \"a0\" = 2".to_owned(),
        ),
        KindOfFamily::Solve => Member::of(
            "a",
            solved_int(read(&["s"]), 0),
            "part 0 of the solve s, as an int".to_owned(),
        ),
    }
}

fn design(kind: KindOfFamily, unsupposable: Unsupposable) -> Fixed {
    let (unknowns, at) = unsupposable.unknowns();
    let candidate: Vec<Part> = PARTS[..unknowns.len()]
        .iter()
        .map(|v| Part::Int(*v))
        .collect();
    let opener = the_opener(kind, unknowns, unsupposable.unknowns_in_words());
    let not_supposable = Failure::NotSupposable {
        at: Ref::binding(format!("u{at}")),
    };
    Fixed {
        name: unsupposable.in_words(),
        opener: opener.name,
        members: vec![
            the_slot(kind),
            Member::of("x", cell([read(&["a"])]), "cell[a]".to_owned()),
            opener,
        ],
        others: vec![
            (named("a0"), int(2)),
            (named("problem"), problem([candidate], 2)),
        ],
        opener_answers: Seen::Failure(not_supposable),
    }
}

/// The family "what cannot be supposed" as `kind`: as a probe family, the
/// probe p over the plain cell a; as a solve family, the toy solve s, a
/// being its part. Each design has the cell x over a, and the opener reads
/// a and x; its unknowns are one of: a and the input "a0"; a constant; a
/// and a again.
pub fn what_cannot_be_supposed(kind: KindOfFamily) -> Family {
    Family {
        name: "what cannot be supposed",
        kind,
        designs: EVERY
            .iter()
            .map(|unsupposable| design(kind, *unsupposable))
            .collect(),
    }
}

/// The opener asked of `family`: the probe in a probe family, the toy solve
/// in a solve family.
fn opener(family: &Family) -> Opener {
    match family.kind {
        KindOfFamily::Probe => Opener::Probe,
        KindOfFamily::Solve => Opener::ToySolve,
    }
}

fn judge(fixed: &Fixed, heard: &Heard, reached: &mut Reached) -> Vec<Fault> {
    let not_supposable =
        |seen: &&Seen| matches!(seen, Seen::Failure(Failure::NotSupposable { .. }));
    let answered = heard.at(&fixed.opener()).filter(not_supposable).count();
    reached.add(Count::OpenerNotSupposable, answered as u64);
    against_the_reference_and_stated(Check::NotSupposable, fixed, heard, reached)
}

/// Walks `family` on every route around the opener, on cores
/// `core_under_test` builds.
pub fn walk(family: &Family, core_under_test: &dyn Fn() -> Core) -> Result<Reached, Failures> {
    let opener = opener(family).kind();
    super::walk::walk(family, &AROUND_THE_OPENER, opener, core_under_test, &judge)
}
