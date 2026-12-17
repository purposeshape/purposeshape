//! The scenarios of the solve seam (docs/prds/solve-on-the-core.md section
//! 10), built by leaf β (#11835).
//!
//! I1: with no kind at `solves` the solve answers that no kind is
//! supplied, and its unknown and what reads it are blocked; with the solve
//! crate's kind, the solve and its unknown answer "not built yet", naming
//! leaf ε₂ (#11840), and what reads the unknown is blocked.
//!
//! I6: the test solver, rebuilt on the public seam of section 5.1, answers
//! every ready entry it answered before, as the entry expects. The entries
//! are those needing one of the words of the test solver's leaves
//! (`solve-forced`, `solve-infeasible`, `nested-solve`); none of them may
//! drop out of the ready ones while every word it needs is built.

use std::collections::BTreeSet;

use reify_eval_instances::{
    AnswerFailure, Host, HostAnswer, InstanceFailure, MemberKinds, Registration, SolveFailure,
    Unbuilt, UnbuiltSolve,
};

use crate::bookkeeping::{Built, Disputed, unbuilt_by_owner};
use crate::corpus_tree::{self, EntryId, LoadedEntry, Problem};
use crate::evaluate_step::evaluate_problems;
use crate::needs::Need;
use crate::ordered_answers::{assert_in_both_orders, assert_in_both_orders_on};
use crate::ready::{ReadyEntry, ready_entries};

/// The words of the entries the test solver answers.
const SOLVED: [Need; 3] = [Need::SolveForced, Need::SolveInfeasible, Need::NestedSolve];

fn solved(entry: &LoadedEntry) -> bool {
    entry.record.needs.iter().any(|need| SOLVED.contains(need))
}

/// A problem for each entry the test solver answers that needs only built
/// words and is not disputed, but is not among `ready`.
fn dropped_out(ready: &BTreeSet<&EntryId>) -> Vec<Problem> {
    let root = corpus_tree::corpus_root();
    let mut problems = Vec::new();
    let (built, _) = Built::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::BUILT,
        &mut problems,
    ));
    let (disputed, _) = Disputed::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::DISPUTED,
        &mut problems,
    ));
    let (entries, _) = corpus_tree::load_corpus(&root);
    for entry in entries.iter().filter(|entry| solved(entry)) {
        let all_built = unbuilt_by_owner(&entry.record.needs, &built).is_empty();
        if all_built && !disputed.lists(&entry.id) && !ready.contains(&entry.id) {
            problems.push(Problem::new(
                &entry.id,
                "needs only built words and is not disputed, but has no ready run",
            ));
        }
    }
    problems
}

#[test]
fn scenario_i6() {
    let (ready, mut problems) = ready_entries();
    let solved_ready: Vec<&ReadyEntry> =
        ready.iter().filter(|ready| solved(&ready.entry)).collect();
    assert!(
        !solved_ready.is_empty(),
        "the corpus has ready entries the test solver answers"
    );
    let ids: BTreeSet<&EntryId> = solved_ready.iter().map(|ready| &ready.entry.id).collect();
    problems.extend(dropped_out(&ids));
    let mut runs = 0;
    for ready in &solved_ready {
        for &run in &ready.runs {
            runs += 1;
            problems.extend(evaluate_problems(&ready.entry, run));
        }
    }
    println!(
        "scenario I6: evaluated {} ready entries the test solver answers, in {runs} runs",
        solved_ready.len()
    );
    let listed: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(
        problems.is_empty(),
        "{} problems with the entries the test solver answers:\n{}",
        problems.len(),
        listed.join("\n")
    );
}

/// One unknown, and a constraint that reads it.
const ASM: &str = "structure def Asm { let x : Length = auto   constraint x == 20mm }\n";

/// An unknown written as an argument of a sub.
const ASM_WITH_SUB: &str = "structure def Beam { param len : Length = 1mm }\nstructure def \
                            Asm { sub a : Beam { len = auto } }\n";

fn blocked() -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Blocked)
}

fn not_built_yet() -> HostAnswer {
    HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet {
        kind: UnbuiltSolve::Solve,
    }))
}

/// A host built with the solve crate's kinds.
fn solve_crate_host() -> Host {
    Host::debugging_with(reify_eval_solve::kinds(Registration::new()))
}

#[test]
fn scenario_i1() {
    assert_in_both_orders(
        ASM,
        "Asm",
        &MemberKinds::built(),
        None,
        &[
            (
                "Asm/solves",
                HostAnswer::Failed(AnswerFailure::Instance(InstanceFailure::NotBuilt(
                    Unbuilt::Solve,
                ))),
            ),
            ("Asm.x", blocked()),
            ("Asm/constraint[0]", blocked()),
        ],
    );
}

#[test]
fn solve_kind_answers_not_built_yet() {
    let kinds = reify_eval_solve::with_solves(MemberKinds::built());
    assert_in_both_orders_on(
        solve_crate_host,
        ASM,
        "Asm",
        &kinds,
        None,
        &[
            ("Asm/solves", not_built_yet()),
            ("Asm.x", not_built_yet()),
            ("Asm/constraint[0]", blocked()),
        ],
    );
    assert_in_both_orders_on(
        solve_crate_host,
        ASM_WITH_SUB,
        "Asm",
        &kinds,
        None,
        &[
            ("Asm/solves", not_built_yet()),
            ("Asm/auto[a.len]", not_built_yet()),
        ],
    );
    let HostAnswer::Failed(AnswerFailure::Solve(failure)) = not_built_yet() else {
        unreachable!("a solve's failure")
    };
    assert_eq!(failure.task(), Some(11840), "leaf ε₂ builds the solve");
}
