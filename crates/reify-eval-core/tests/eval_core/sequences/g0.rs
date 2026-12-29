//! The G0 gate: random sequences of host events, edits among them, over
//! every toy kind registered so far (cells that divide, scopes, guards,
//! collections, shapes and measures on the toy kernel, and calls whose
//! runs declare children, on a branch and in a loop, and solves whose
//! trials read through a view, with the solved parts reading them, found
//! again in the store after an edit by what their trials rested on, what a
//! call dropped as it declared a child a trial read had read included, and
//! the solves of two sibling instances over one members source, declared
//! otherwise, demanded one after the other in requests of their own, and
//! solves met inside another solve's trials, which follow them or are
//! deferred to the snapshot, and pairs of solves reading each other's
//! unknowns through their views, and a call whose run declares a child
//! adding nothing to its sum while a flag reads true, which an edit flips,
//! so that an inherited declarer answering alike comes to declare a child
//! or stops declaring one, drawn by `child_draws`, and probes, which log
//! what each read through their views gave and whether it depended on that
//! view's own substitution, a probe met inside another's trials included,
//! and a probe over unknowns that read it, whose reads through its view
//! reach a count and a guard on trial and a supposed place below an absent
//! parent or of another type, drawn by `on_trial_draws`, and a root of its
//! own holding a probe over a count whose element is a nested group of
//! solves, so that views open three deep, drawn by `three_level_draws`, and
//! warm nodes,
//! which start from what was there last time and may return last time's
//! result again, with cells reading them, drawn by `warm_draws`, and
//! solves met inside no trial started from last time's solution, edited
//! and edited back so that the earlier result is found again beside one a
//! warm run filed, drawn by `warm_solve_draws`, and slow nodes, which
//! report progress, publish a partial result and do their last step on the
//! toy kernel, with cells and other slow nodes reading them, drawn by
//! `slow_draws`, and at times as the child the toggled child's call
//! declares, which a display run of the call answers from what it shows,
//! and Fault events arming the session core's kernel to fail the next slow
//! runs outside the inputs, after drawn events and before the first
//! request on an edited snapshot, so that a run or a re-check of what that
//! request inherits meets the failure; and two requests live at once,
//! opened together before the core takes a turn, on one snapshot or on a
//! snapshot and an edit of it, each path at a priority, drawn by
//! `together_draws`, leaf τ) in
//! designs that may hold rings of waits and limit settings, with
//! evaluations that may be given a paths budget, and requests left live on
//! a snapshot an edit is then evaluated on, so that the new snapshot
//! inherits what is kept there (contract 4.4), among them a request left
//! unfinished on a snapshot that itself inherited, so that a later snapshot
//! inherits from one whose demand is unanswered and whose own confirmation
//! may be outstanding (leaf ξ₁), and requests whose demand is replaced,
//! dropping a path they were told whose reads an edit then changes, which
//! the first request on that edit demands again (leaf ξ₂), and limit
//! settings lowered and raised again across an inheritance, so that a
//! node a live request keeps comes to fail a setting and to pass it again
//! (leaf ξ₃), at the gate's fixed seeds,
//! pass check 1 (each warm answer the core told, a warm node's or a
//! warm-started solve's, handed to the reference within its node's
//! tolerance, and an answer reading such a node told nothing in its
//! snapshot not compared), check 2 and the order check, which leave out,
//! and count, each answer worked out from an answer no store can carry (a
//! warm-started solve whose run is filed nowhere, and what depended on
//! it: `filed_nowhere`), every one of which check 1 compares, the session
//! asking the core for each such solve a demanded path is worked out from
//! (`filed_nowhere::unstored_solves_worked_out_into`; contract 6, "When
//! nothing is filed"; Leo's ruling of 2026-12-17 on esc-11997-3), check 3
//! (the debug mode re-derives every final answer told from its snapshot's
//! index and agrees), the budget check, and the edited-snapshot
//! comparison, run on every probe's first answer on each snapshot ahead of
//! check 1: the probe's trials and the trials nested in them, compared
//! with edited snapshots in which what an opener took in before its view
//! stays at its answer (`edited_trials`, catalogue C14),
//! comparing final answers only: an intermediate answer is recorded, never
//! compared, and must come before the request's final or pending answer at
//! its path (contract 9); a pending answer is recorded, never compared, its
//! last final result, where some, a final told at its path before or what
//! the reference answers there on a snapshot made so far; a request told
//! pending at a path is told the final there once, compared as any final,
//! and nothing else after the pending, no intermediate answer included,
//! and is told it within the host call in which another request on its
//! snapshot is told it (contract 9, as ruled, esc-10574-4); and the reads
//! check after the last event (leaf υ:
//! `Core::reads` at each answer check 1 compares equals the reference's
//! record of what its node read, where it ran no trial, and starts with it
//! where it did, and `Core::readers` is the inverse of `Core::reads`), and
//! together reach every shape the census names, so the run is not vacuous.
//! REIFY_EVAL_CORE_SEQUENCES=N widens the run to seeds 1..=N outside the
//! gate (PRD 5.5), and the widened run reports, on one line, its seeds, how
//! many sequences ran and how many host events they held, the counts the
//! amendment log records of a wide run (PRD 12.2), and on another how often
//! it reached each shape of freshness the census names (leaf σ).

use std::env::{self, VarError};
use std::ops::RangeInclusive;

use super::case::Case;
use super::generator::{GATE_SEEDS, gate_case};
use super::mismatch::Mismatch;
use super::print::{Expectation, print_test};
use super::reach::{Reach, Shape};
use super::reduce::{candidates, size};
use super::session::{check, toy_core};
use super::shrink::shrink;

/// Widens the run to seeds 1..=N outside the gate.
const WIDEN: &str = "REIFY_EVAL_CORE_SEQUENCES";

/// The seeds `WIDEN` widens the run to, if it names a number of seeds.
fn widened() -> Option<RangeInclusive<u64>> {
    match env::var(WIDEN) {
        Err(VarError::NotPresent) => None,
        Ok(text) => {
            let last = text
                .parse()
                .unwrap_or_else(|_| panic!("{WIDEN}={text:?} is not a number of seeds"));
            Some(1..=last)
        }
        Err(unreadable) => panic!("{WIDEN} cannot be read: {unreadable}"),
    }
}

/// The shapes of freshness the census names (leaf σ), which a wide run
/// reports how often it reached.
const FRESHNESS: [Shape; 9] = [
    Shape::ReaderShownBeforeFinal,
    Shape::ProgressForUndemandedPath,
    Shape::ShownOnEditedSnapshot,
    Shape::PendingTold,
    Shape::PendingLastToldBefore,
    Shape::FinalAfterPending,
    Shape::PendingOnEditedSnapshot,
    Shape::FinalOnLaterSnapshotAfterPending,
    Shape::DisplayRunAnsweredChild,
];

/// `case`, failing with `mismatch`, shrunk while the honest core fails it
/// alike (`Mismatch::alike`: an accepted-trial mismatch at the same read
/// with the same values, any other of the same kind) and printed as a
/// named regression to paste in and fix.
fn regression(seed: u64, case: Case, mismatch: &Mismatch) -> String {
    let fails_alike =
        |case: &Case| check(case, &toy_core).is_err_and(|found| mismatch.alike(&found));
    let shrunk = shrink(case, candidates, size, fails_alike);
    let name = format!("g0_case_from_seed_{seed}");
    let printed = print_test(&shrunk, seed, &name, Expectation::PassesWithToyKinds);
    format!("shrunk and printed as a regression to paste in and fix:\n{printed}")
}

#[test]
fn random_sequences_with_edits_over_every_toy_kind_satisfy_g0() {
    let widened = widened();
    let mut reach = Reach::default();
    let (mut sequences, mut host_events) = (0_u64, 0);
    for seed in widened.clone().unwrap_or(GATE_SEEDS) {
        let case = gate_case(seed);
        sequences += 1;
        host_events += case.events.len();
        match check(&case, &toy_core) {
            Ok(found) => reach.add(&found),
            Err(mismatch) => panic!(
                "seed {seed}: {mismatch}\n{}",
                regression(seed, case, &mismatch)
            ),
        }
    }
    if let Some(seeds) = widened {
        println!("G0 wide run: seeds {seeds:?}, {sequences} sequences, {host_events} host events");
        let reached: Vec<String> = FRESHNESS
            .iter()
            .map(|shape| format!("{shape:?} {}", reach.count(*shape)))
            .collect();
        println!("G0 wide run, freshness reached: {}", reached.join(", "));
        println!(
            "G0 wide run, answers compared by no check: {}",
            reach.compared_by_no_check()
        );
    }
    assert_eq!(
        reach.compared_by_no_check(),
        0,
        "answers check 1 skipped and check 2 left out, compared by no check: {reach:?}"
    );
    assert_eq!(
        reach.missing(),
        [],
        "shapes the seeds never reached: {reach:?}"
    );
}
