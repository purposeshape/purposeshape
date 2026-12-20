//! The scenarios of the solve seam (docs/prds/solve-on-the-core.md section
//! 10), built by leaf β (#11835).
//!
//! I1: with no kind at `solves` the solve answers that no kind is
//! supplied, and its unknown and what reads it are blocked; with the solve
//! crate's kind and no candidates listed, the solve and its real unknown
//! answer "not built yet", naming the real search (leaf λ, #11848), and
//! what reads the unknown is blocked.

use reify_eval_instances::{
    AnswerFailure, Host, HostAnswer, InstanceFailure, MemberKinds, Registration, SolveFailure,
    Unbuilt, UnbuiltSolve,
};

use crate::ordered_answers::{assert_in_both_orders, assert_in_both_orders_on};
use crate::planning_scenarios::planning;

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
