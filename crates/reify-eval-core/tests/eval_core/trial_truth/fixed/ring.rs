//! The family "a ring at the opener", a solve family: a toy solve whose
//! trial reaches the solve again under its own view, through a constraint
//! that reads it, or through a part the problem does not suppose.
//! Contract 7.7: a node reached again under a view it opened itself is on
//! a ring and answers "cycle". So the solve decides nothing: each of its
//! parts answers a failure, and no answer is an int a candidate supposed.
//! The reference interpreter answers the solve "cycle" by the engine's own
//! rule, and that an opener reached again under its own view answers
//! "cycle" is what the engine does, not settled meaning: a failure of this
//! check reports a change, not a defect.

use reify_eval_core::{Core, Failure};

use crate::sequences::design::{Part, ToyKind, cell, input, named, problem, solve, solved_int};
use crate::sequences::seen::Seen;
use crate::sequences::under_r::{at, read};
use crate::trial_truth::mismatch::{Check, Failures, Fault, HostAgainst};
use crate::trial_truth::openers::Opener;
use crate::trial_truth::reached::{Count, Reached};
use crate::trial_truth::template::{KindOfFamily, Member};

use super::walk::{
    AROUND_THE_OPENER, Family, Fixed, Heard, against_the_reference_and_stated, host_fault,
};

/// How the solve's trial reaches the solve again.
#[derive(Debug, Clone, Copy)]
enum Ring {
    /// Its second constraint reads s itself.
    ReadsTheSolve,
    /// Its constraint reads x = cell[b], b being part 1 of s, while the
    /// problem supposes part 0 alone.
    ReadsAPartNotSupposed,
}

const EVERY: [Ring; 2] = [Ring::ReadsTheSolve, Ring::ReadsAPartNotSupposed];

/// The candidates of the problem, each one part, in order.
const CANDIDATES: [i64; 2] = [7, 15];

/// Part `part` of the solve s, as an int, named `name`.
fn part(name: &'static str, part: i64) -> Member {
    Member::of(
        name,
        solved_int(read(&["s"]), part),
        format!("part {part} of the solve s, as an int"),
    )
}

impl Ring {
    /// The members of r but the solve, and what the solve reads.
    fn members(self) -> (Vec<Member>, Vec<&'static str>) {
        match self {
            Ring::ReadsTheSolve => (
                vec![
                    part("a", 0),
                    Member::of("x", cell([read(&["a"])]), "cell[a]".to_owned()),
                ],
                vec!["x", "s"],
            ),
            Ring::ReadsAPartNotSupposed => (
                vec![
                    part("a", 0),
                    part("b", 1),
                    Member::of("x", cell([read(&["b"])]), "cell[b]".to_owned()),
                ],
                vec!["x"],
            ),
        }
    }

    fn in_words(self) -> &'static str {
        match self {
            Ring::ReadsTheSolve => "a constraint reads the solve itself",
            Ring::ReadsAPartNotSupposed => {
                "a constraint reads a part the problem does not suppose: the problem has one \
                 part, the design two"
            }
        }
    }
}

fn design(ring: Ring) -> Fixed {
    let (mut members, reads) = ring.members();
    let constraints = reads.iter().map(|name| read(&[name]));
    let s = solve(input("problem"), [read(&["a"])], constraints);
    let words = format!(
        "the toy solve of the problem at \"problem\", supposing a, reading {}",
        reads.join(", then ")
    );
    members.push(Member::of("s", s, words));
    let candidates = CANDIDATES.map(|value| vec![Part::Int(value)]);
    Fixed {
        name: ring.in_words(),
        members,
        others: vec![(named("problem"), problem(candidates, reads.len() as u64))],
        opener: "s",
        opener_answers: Seen::Failure(Failure::Cycle),
    }
}

/// The family "a ring at the opener": a solve s over its part a, whose
/// problem tries a := 7, then 15; its constraints read x = cell[a] and
/// then s itself, or x = cell[b], b being part 1 of s, which the problem
/// does not suppose.
pub fn a_ring_at_the_opener() -> Family {
    Family {
        name: "a ring at the opener",
        kind: KindOfFamily::Solve,
        designs: EVERY.iter().map(|ring| design(*ring)).collect(),
    }
}

/// Under the check of a ring at the opener, the faults of a part of the
/// solve that answered other than a failure, and of an answer that is an
/// int a candidate supposed.
fn nothing_decided(fixed: &Fixed, heard: &Heard, reached: &mut Reached) -> Vec<Fault> {
    let parts = fixed
        .members
        .iter()
        .filter(|member| matches!(member.decl.kind, ToyKind::Solved(_)));
    let parts: Vec<_> = parts.map(|member| at(&[member.name])).collect();
    let mut faults = Vec::new();
    for (place, host) in &heard.told {
        let is_a_part = parts.contains(place);
        let failed = matches!(host, Seen::Failure(_));
        reached.add(
            Count::PartOfARingAtTheOpener,
            u64::from(is_a_part && failed),
        );
        if is_a_part && !failed {
            let stated = HostAgainst::Stated("a failure: the solve decided nothing".to_owned());
            faults.push(host_fault(Check::RingAtTheOpener, place, host, stated));
        }
        if let Seen::Int(value) = host
            && CANDIDATES.contains(value)
        {
            let stated = HostAgainst::Stated("no int a candidate supposed".to_owned());
            faults.push(host_fault(Check::RingAtTheOpener, place, host, stated));
        }
    }
    faults
}

fn judge(fixed: &Fixed, heard: &Heard, reached: &mut Reached) -> Vec<Fault> {
    let cycle = Seen::Failure(Failure::Cycle);
    let rang = heard
        .at(&fixed.opener())
        .filter(|seen| **seen == cycle)
        .count();
    reached.add(Count::RingAtTheOpener, rang as u64);
    let mut faults = nothing_decided(fixed, heard, reached);
    let check = Check::RingAtTheOpener;
    faults.extend(against_the_reference_and_stated(
        check, fixed, heard, reached,
    ));
    faults
}

/// Walks the family on every route around the opener, on cores
/// `core_under_test` builds.
pub fn walk(family: &Family, core_under_test: &dyn Fn() -> Core) -> Result<Reached, Failures> {
    let opener = Opener::ToySolve.kind();
    super::walk::walk(family, &AROUND_THE_OPENER, opener, core_under_test, &judge)
}
