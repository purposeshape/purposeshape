//! The family "an opener met under the trial that took in nothing of it":
//! a second probe q, over a plain cell of its own, whose trials read a cell
//! over the slot a, and which the probe p reads under its trial of a.

use std::collections::BTreeSet;

use crate::sequences::design::{Part, PartType, cell, input, int, named, probe, problem};
use crate::sequences::under_r::{at, read};
use crate::trial_truth::template::{Family, Filling, K1Bound, Member, Scope, Seat, Slot, Template};

use super::shared::{every_filling, hole, no_swap, reads};

/// The candidates of q's problem, by how many it has.
const Q_CANDIDATES: [&[i64]; 2] = [&[60], &[60, -70]];

/// What the plain cell k, q's unknown, holds.
const K_HOLDS: i64 = 4;

/// over = cell[a], k = cell over "k0", and q, the probe of the problem at
/// "q.problem" over k, whose one constraint is over.
fn members(filling: &Filling) -> Vec<Member> {
    let candidates = Q_CANDIDATES[filling.choice(0)];
    let q_problem = problem(candidates.iter().map(|k| vec![Part::Int(*k)]), 1);
    let mut q = Member::of(
        "q",
        probe(input("q.problem"), [read(&["k"])], [read(&["over"])]),
        format!(
            "the probe of the problem at \"q.problem\", supposing k to be each of {candidates:?}, \
             reading over"
        ),
    );
    q.inputs.push((named("q.problem"), q_problem));
    let mut k = Member::of(
        "k",
        cell([input("k0")]),
        format!("a cell over the input \"k0\" = {K_HOLDS}"),
    );
    k.inputs.push((named("k0"), int(K_HOLDS)));
    vec![
        Member::of("over", cell([read(&["a"])]), "cell[a]".to_owned()),
        k,
        q,
    ]
}

/// over = cell[a], a plain cell k, and q, the probe over k whose one
/// constraint is over, with one or two candidates; p, over a, reads q,
/// over, a, i, k and a place where nothing is declared. The slot a,
/// supposed three ints. As a probe family only. It is for a view-opener
/// that p's trial meets and that took in nothing of that trial before its
/// own first view, having read only its problem: under p's trial a := v, q
/// answers as it does in the snapshot, so p's read of q gives q's log in
/// the snapshot, flagged "did not depend", which K2 judges. The variations
/// are fixed: q's candidates one and two; p's candidates one (each alone)
/// and three (in order); q read first (in order) and last (reversed).
///
/// The edited snapshot does not speak for the read of q, an opener the
/// trial deferred, so K1 leaves it out. The reference defers q as the core
/// does, by the same rule, so K3 and K4 on the read of q witness nothing.
pub fn an_opener_met_under_the_trial() -> Family {
    let words: Vec<String> = Q_CANDIDATES
        .iter()
        .map(|candidates| format!("{} candidates", candidates.len()))
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    Family {
        name: "an opener met under the trial that took in nothing of it",
        template: Template {
            holes: vec![hole("q's problem", &words)],
            members: Box::new(members),
            opener_in: Scope::R,
        },
        slots: vec![Slot {
            name: "a",
            of_type: PartType::Int,
            seat: Seat::Member {
                of: Scope::R,
                held: 2,
            },
            outcomes: vec![Part::Int(7), Part::Int(-40), Part::Int(15)],
            gate_leaves_out: Vec::new(),
        }],
        i_holds: 1000,
        reads: reads(&[&["q"], &["over"], &["a"], &["i"], &["k"], &["none"]]),
        deciding: Vec::new(),
        k1_bound: Box::new(|_, _, _| K1Bound::Edit {
            left_out: BTreeSet::from([at(&["q"])]),
        }),
        swapped: no_swap(),
        smallest: every_filling(),
    }
}
