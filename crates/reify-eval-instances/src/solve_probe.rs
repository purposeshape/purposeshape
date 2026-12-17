//! Test-only kinds at `solves` that this crate's unit tests of the solve
//! seam use: each a solve built as a kind of the solve crate would be, so
//! the seam is exercised from a kind's side (PRD solve-on-the-core 5.1).

use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced};

use crate::core_seam;
use crate::solve_failure::{SolveFailure, UnbuiltSolve};
use crate::solve_results::Planning;

/// A solve that is not built yet: it reads nothing and answers that
/// failure.
pub(crate) struct NotBuiltSolveKind;

impl Kind for NotBuiltSolveKind {
    type Out = Planning;
    const ID: KindId = KindId("instances.test.not-built-solve");
    const VERSION: u32 = 1;

    async fn run(_cx: &Cx) -> Produced<Planning> {
        core_seam::solve_failed(
            Self::ID,
            &SolveFailure::NotBuiltYet {
                kind: UnbuiltSolve::Solve,
            },
        )
    }

    fn content(out: &Planning) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &Planning) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.groups.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::InstancePath;
    use reify_eval_core::Kind;

    use super::NotBuiltSolveKind;
    use crate::host::{AnswerFailure, Host, HostAnswer, Loaded, Registration, Settings, Totals};
    use crate::member_kinds::MemberKinds;
    use crate::solve_failure::{SolveFailure, UnbuiltSolve};
    use crate::test_support::{compiled, in_entry};

    const ASM: &str = "structure def Asm { let x : Length = auto   constraint x == 20mm }\n";

    /// A host with the solve that is not built yet, and `Asm` loaded with
    /// `member_kinds`.
    fn loaded(member_kinds: &MemberKinds) -> (Host, Loaded) {
        let mut host = Host::debugging_with(Registration::new().kind::<NotBuiltSolveKind>());
        let loaded = host.load(
            &compiled(ASM),
            member_kinds,
            &[in_entry("Asm")],
            &Settings::default(),
        );
        (host, loaded)
    }

    fn answer(host: &mut Host, loaded: &Loaded, at: &str) -> HostAnswer {
        let path = InstancePath::from_str(at).expect("a test path parses");
        host.answer(loaded, &path)
            .expect("a test path can be asked")
    }

    fn not_built_yet() -> HostAnswer {
        HostAnswer::Failed(AnswerFailure::Solve(SolveFailure::NotBuiltYet {
            kind: UnbuiltSolve::Solve,
        }))
    }

    /// The solve's own failure is its unknown's, whichever is asked first,
    /// and names the task that builds the solve.
    #[test]
    fn an_unknown_answers_its_solve_s_own_failure() {
        let kinds = MemberKinds::built().with_solves(NotBuiltSolveKind::ID);
        for order in [["Asm/solves", "Asm.x"], ["Asm.x", "Asm/solves"]] {
            let (mut host, loaded) = loaded(&kinds);
            for at in order {
                assert_eq!(
                    answer(&mut host, &loaded, at),
                    not_built_yet(),
                    "{at}, asked in the order {order:?}"
                );
            }
            assert!(host.take_reports().is_empty());
        }
        let HostAnswer::Failed(AnswerFailure::Solve(failure)) = not_built_yet() else {
            unreachable!("a solve's failure")
        };
        assert_eq!(failure.task(), Some(11840), "leaf ε₂ builds the solve");
    }

    /// Only the unknown is the solve's: what reads it is blocked by it, and
    /// the summary counts both as failed.
    #[test]
    fn a_reader_of_that_unknown_is_blocked() {
        let kinds = MemberKinds::built().with_solves(NotBuiltSolveKind::ID);
        for asked in [
            &["Asm/constraint[0]", "Asm/summary"][..],
            &["Asm/summary"][..],
        ] {
            let (mut host, loaded) = loaded(&kinds);
            let answers: Vec<HostAnswer> = asked
                .iter()
                .map(|at| answer(&mut host, &loaded, at))
                .collect();
            if asked.len() == 2 {
                assert_eq!(answers[0], HostAnswer::Failed(AnswerFailure::Blocked));
            }
            let Some(HostAnswer::Summary(summary)) = answers.last() else {
                panic!("the summary answers a summary, asked {asked:?}: {answers:?}");
            };
            assert_eq!(
                summary.totals(),
                Totals {
                    violated: 0,
                    undetermined: 0,
                    failed: 2,
                },
                "asked {asked:?}"
            );
        }
    }

    /// With no kind at `solves`, the solve's failure is this crate's
    /// no-kind-supplied, which is no solve's own: the unknown is blocked
    /// (scenario S7).
    #[test]
    fn an_unknown_whose_solve_has_no_kind_is_still_blocked() {
        let (mut host, loaded) = loaded(&MemberKinds::built());
        assert_eq!(
            answer(&mut host, &loaded, "Asm.x"),
            HostAnswer::Failed(AnswerFailure::Blocked)
        );
    }
}
