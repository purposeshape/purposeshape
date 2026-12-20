//! The scenarios of the solve seam (docs/prds/solve-on-the-core.md section
//! 10), built by leaf β (#11835).
//!
//! I1: with no kind at `solves` the solve answers that no kind is
//! supplied, and its unknown and what reads it are blocked; with the solve
//! crate's kind and no candidates listed, the solve and its real unknown
//! answer "not built yet", naming the real search (leaf λ, #11848), and
//! what reads the unknown is blocked.
//!
//! I6: the test solver, rebuilt on the public seam of section 5.1, answers
//! every ready entry it answered before, as the entry expects. The entries
//! are those needing one of the words of the test solver's leaves
//! (`solve-forced`, `solve-infeasible`, `nested-solve`). The main corpus
//! test (`every_ready_entry_answers_as_it_expects`) already evaluates every
//! ready run of each and compares its answers, so I6 does not evaluate them
//! a second time. It holds what that test cannot see: none of them may
//! drop out of the ready ones while every word it needs is built and it is
//! not disputed, and each ready one has a row with a path, which is what
//! makes the main test evaluate it.

use reify_eval_instances::{
    AnswerFailure, Host, HostAnswer, InstanceFailure, MemberKinds, Registration, SolveFailure,
    Unbuilt, UnbuiltSolve,
};

use crate::bookkeeping::{Built, Disputed, unbuilt_by_owner};
use crate::corpus_tree::{self, LoadedEntry, Problem};
use crate::needs::Need;
use crate::ordered_answers::{assert_in_both_orders, assert_in_both_orders_on};
use crate::planning_scenarios::planning;
use crate::runs::runs_of;

/// The words of the entries the test solver answers.
const SOLVED: [Need; 3] = [Need::SolveForced, Need::SolveInfeasible, Need::NestedSolve];

fn solved(entry: &LoadedEntry) -> bool {
    entry.record.needs.iter().any(|need| SOLVED.contains(need))
}

/// Whether `entry` has a ready run, by `runs_of`, the one readiness rule
/// that `ready_entries` also applies.
fn is_ready(entry: &LoadedEntry, built: &Built, disputed: &Disputed) -> bool {
    !runs_of(
        &entry.record.needs,
        &entry.record.candidate_roots(),
        built,
        disputed.lists(&entry.id),
    )
    .ready_runs()
    .is_empty()
}

#[test]
fn scenario_i6() {
    let root = corpus_tree::corpus_root();
    // A problem met loading the corpus or its bookkeeping is the main
    // corpus test's to report.
    let mut unreported = Vec::new();
    let (built, _) = Built::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::BUILT,
        &mut unreported,
    ));
    let (disputed, _) = Disputed::parse(&corpus_tree::bookkeeping_text(
        &root,
        corpus_tree::DISPUTED,
        &mut unreported,
    ));
    let (entries, _) = corpus_tree::load_corpus(&root);
    let mut problems = Vec::new();
    let mut ready = 0;
    for entry in entries.iter().filter(|entry| solved(entry)) {
        if is_ready(entry, &built, &disputed) {
            ready += 1;
            if !entry.record.expect.iter().any(|row| row.path.is_some()) {
                problems.push(Problem::new(
                    &entry.id,
                    "is ready but has no row with a path, so the main corpus test does not \
                     evaluate it",
                ));
            }
        } else if unbuilt_by_owner(&entry.record.needs, &built).is_empty()
            && !disputed.lists(&entry.id)
        {
            problems.push(Problem::new(
                &entry.id,
                "needs only built words and is not disputed, but has no ready run",
            ));
        }
    }
    assert!(
        ready > 0,
        "the corpus has ready entries the test solver answers"
    );
    println!("scenario I6: {ready} ready entries the test solver answers");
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
        kind: UnbuiltSolve::RealSearch,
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

/// With the solve crate's kinds and no candidates listed, a real unknown
/// answers "not built yet", naming the real search that would derive its
/// candidates (leaf λ, #11848), and what reads it is blocked. The planning
/// node at `solves` answers the groups (leaf δ, #11839), and the failure is
/// its group's solve's, which the unknown shares. Until the reference was
/// built (leaf ε₂, #11840) every solve answered "not built yet" for
/// itself.
#[test]
fn an_unlisted_real_unknown_answers_not_built_yet_naming_the_real_search() {
    let kinds = reify_eval_solve::with_solves(MemberKinds::built());
    assert_in_both_orders_on(
        solve_crate_host,
        ASM,
        "Asm",
        &kinds,
        None,
        &[
            ("Asm/solves", planning(&[&["Asm.x"]])),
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
            ("Asm/solves", planning(&[&["Asm/auto[a.len]"]])),
            ("Asm/auto[a.len]", not_built_yet()),
        ],
    );
    let HostAnswer::Failed(AnswerFailure::Solve(failure)) = not_built_yet() else {
        unreachable!("a solve's failure")
    };
    assert_eq!(failure.task(), Some(11848), "leaf λ builds the real search");
}
