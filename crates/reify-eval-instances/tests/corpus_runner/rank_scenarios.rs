//! Scenario R1 (docs/prds/solve-on-the-core.md section 10, leaf ζ #11842):
//! ranks do not depend on the order of requests. The entry
//! `solve-ranks/two-parts-of-opposite-sense-in-one-rank` is loaded with the
//! reference and its lists on the solve crate's kinds, on a host in the
//! core's debug mode, and asked in order and in reverse, each on a fresh
//! host: its unknowns' cells and decisions, and the solve of the group
//! holding them (`Host::solve`), which records each part's ranks.
//!
//! The entry lists `AsmBP`'s unknowns, so its reference run compares
//! `AsmBP`'s rows and leaves `AsmBPBare`'s to the run with the searches.
//! The reference takes a list at an unknown's step below any owner, so
//! `AsmBPBare`, the same model without the owner's line, is tried over the
//! same values, and the scenario shows that without that line both parts'
//! lines share rank 0 and conflict.

use reify_core::{PathName, PathStep};
use reify_eval_instances::{
    DecisionAnswer, HostAnswer, ObjectiveLine, PartRanksAnswer, RankDid, RankRecord, ReasonAnswer,
    Writer,
};
use reify_eval_source::Sense;

use crate::compile_step::entry_file;
use crate::corpus_tree::{self, LoadedEntry};
use crate::debug_mode::assert_quiet;
use crate::decision_nodes::decision_node;
use crate::evaluate_step::{entry_kinds, settings};
use crate::ordered_answers::mm;
use crate::scenario_builders::{compiled, in_entry, path};
use crate::solving::{Solving, load, solve_host};

const ENTRY: &str = "solve-ranks/two-parts-of-opposite-sense-in-one-rank";

/// One request of the scenario: a path's answer, or the solve of the group
/// holding an unknown.
#[derive(Clone, Debug)]
enum Ask {
    Path(String),
    Solve(&'static str),
}

fn the_entry() -> LoadedEntry {
    let (entries, problems) = corpus_tree::load_corpus(&corpus_tree::corpus_root());
    assert!(problems.is_empty(), "the corpus loads: {problems:#?}");
    entries
        .into_iter()
        .find(|entry| entry.id.to_string() == ENTRY)
        .unwrap_or_else(|| panic!("the corpus has the entry `{ENTRY}`"))
}

/// What `asks` answer, asked in the order given, of the entry loaded at
/// both roots with its lists on a fresh host in the core's debug mode.
fn asked(entry: &LoadedEntry, asks: &[Ask]) -> Vec<HostAnswer> {
    let file = entry_file(entry).unwrap_or_else(|| panic!("{ENTRY} has one entry file"));
    let definitions = compiled(&file.text);
    let solving = Solving::of_entry(entry).unwrap_or_else(|problem| panic!("{problem}"));
    assert!(solving.candidates().is_some(), "{ENTRY} lists candidates");
    let mut host = solve_host();
    let loaded = load(
        &mut host,
        &definitions,
        &entry_kinds(entry),
        &[in_entry("AsmBP"), in_entry("AsmBPBare")],
        &settings(entry),
        &solving,
    );
    let answers = asks
        .iter()
        .map(|ask| {
            match ask {
                Ask::Path(at) => host.answer(&loaded, &path(at)),
                Ask::Solve(unknown) => host.solve(&loaded, &path(unknown)),
            }
            .unwrap_or_else(|error| panic!("{ask:?} can be asked: {error}"))
        })
        .collect();
    assert_quiet(&mut host);
    answers
}

/// What `asks` answer in order, each answered the same asked in reverse on
/// another fresh host.
fn in_both_orders(asks: &[Ask]) -> Vec<HostAnswer> {
    let entry = the_entry();
    let forward = asked(&entry, asks);
    let reversed: Vec<Ask> = asks.iter().rev().cloned().collect();
    let mut backward = asked(&entry, &reversed);
    backward.reverse();
    for ((ask, forward), backward) in asks.iter().zip(&forward).zip(&backward) {
        assert_eq!(forward, backward, "{ask:?} asked in order and in reverse");
    }
    forward
}

fn member(name: &str) -> PathStep {
    PathStep::Member(PathName::new(name).expect("an identifier"))
}

/// An objective line of the definition of the instance `writer` steps
/// below the owner.
fn line(writer: &[&str], text: &str, sense: Sense) -> ObjectiveLine {
    ObjectiveLine {
        writer: Writer::Below(writer.iter().map(|name| member(name)).collect()),
        line: text.into(),
        sense,
        in_braces_of: None,
    }
}

/// `lines` in the order of their text: a rank lists its lines in the walk's
/// read order, which the corpus compares as a multiset.
fn by_text(mut lines: Vec<ObjectiveLine>) -> Vec<ObjectiveLine> {
    lines.sort_by(|one, other| one.line.cmp(&other.line));
    lines
}

/// The ranks of the part of `answer`, a solve, whose unknowns are the
/// owner's claims at `claims`, each rank's lines [`by_text`].
fn ranks_of(answer: &HostAnswer, claims: [&str; 2]) -> Vec<RankRecord> {
    let HostAnswer::Solve(solve) = answer else {
        panic!("a solve is asked, not {answer:?}");
    };
    let unknowns: Vec<Vec<PathStep>> = claims.iter().map(|at| path(at).steps().to_vec()).collect();
    let part: &PartRanksAnswer = solve
        .parts
        .iter()
        .find(|part| {
            part.unknowns.len() == unknowns.len()
                && unknowns
                    .iter()
                    .all(|unknown| part.unknowns.contains(unknown))
        })
        .unwrap_or_else(|| panic!("a part of {claims:?}: {solve:?}"));
    part.ranks
        .iter()
        .map(|rank| RankRecord {
            terms: by_text(rank.terms.clone()),
            did: rank.did,
        })
        .collect()
}

/// The decision node of the unknown at `unknown`, as path text.
fn decision(unknown: &str) -> String {
    decision_node(&path(unknown))
        .unwrap_or_else(|| panic!("`{unknown}` names an unknown"))
        .to_string()
}

/// R1. `AsmBP`'s part ranks its owner's `maximize self.p.h` first, then
/// both parts' own lines, `minimize len` written by `AsmBP.a` and `maximize
/// h` by `AsmBP.p`, together at rank 1: both writers at one rank, after the
/// owner's, each rank narrowing. h = 50 mm and len = 50 mm. Without the
/// owner's line, `AsmBPBare`'s part has one rank holding both lines, which
/// conflict, and both its unknowns have no value for it. Every answer is
/// the same asked in either order.
#[test]
fn scenario_r1_ranks() {
    let asks = [
        Ask::Path("AsmBP.a.len".to_owned()),
        Ask::Path("AsmBP.p.h".to_owned()),
        Ask::Solve("AsmBP/auto[a.len]"),
        Ask::Path(decision("AsmBPBare/auto[a.len]")),
        Ask::Path(decision("AsmBPBare/auto[p.h]")),
        Ask::Solve("AsmBPBare/auto[p.h]"),
    ];
    let answered = in_both_orders(&asks);
    assert_eq!(answered[0], HostAnswer::Value(mm(50.0)), "AsmBP.a.len");
    assert_eq!(answered[1], HostAnswer::Value(mm(50.0)), "AsmBP.p.h");
    assert_eq!(
        ranks_of(&answered[2], ["AsmBP/auto[a.len]", "AsmBP/auto[p.h]"]),
        [
            RankRecord {
                terms: vec![line(&[], "maximize self.p.h", Sense::Maximize)],
                did: RankDid::Narrowed,
            },
            RankRecord {
                terms: vec![
                    line(&["p"], "maximize h", Sense::Maximize),
                    line(&["a"], "minimize len", Sense::Minimize),
                ],
                did: RankDid::Narrowed,
            },
        ],
        "AsmBP's ranks"
    );
    let both = vec![
        line(&["p"], "maximize h", Sense::Maximize),
        line(&["a"], "minimize len", Sense::Minimize),
    ];
    for (at, answer) in asks[3..5].iter().zip(&answered[3..5]) {
        match answer {
            HostAnswer::Decision(DecisionAnswer::NotDecided(
                ReasonAnswer::ObjectivesConflict { rank, objectives },
            )) => {
                assert_eq!(*rank, 0, "{at:?}");
                assert_eq!(by_text(objectives.clone()), both, "{at:?}");
            }
            other => panic!("{at:?}: objectives conflict, not {other:?}"),
        }
    }
    assert_eq!(
        ranks_of(
            &answered[5],
            ["AsmBPBare/auto[a.len]", "AsmBPBare/auto[p.h]"]
        ),
        [RankRecord {
            terms: both,
            did: RankDid::Conflict,
        }],
        "AsmBPBare's ranks"
    );
}
