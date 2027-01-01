//! The last trial (docs/prds/solve-on-the-core.md section 5.5 step 6):
//! before it answers, a solve runs one trial supposing every present
//! unknown of its group with exactly the content its cell will hold, so
//! that the final state finds its work (contract section 6). Each part all
//! of whose unknowns are decided is judged by acceptance under it, and must
//! fit: a part it does not accept is a defect of the solve, answered
//! loudly as "none found", stopped by the disagreement ([`checked`]), and
//! never a check to relax. It carries the last trial's point, the part's
//! decided values, and the verdicts that trial read for the part. A part
//! with an unknown left undecided is walked under it too, and not judged:
//! its undecided cells hold their reasons (leaf η #11843), and the
//! verdicts that read them are found in the final state as well.

use reify_eval_core::Cx;
use reify_eval_instances::before_trial::{OwnProblem, OwnUnknown};
use reify_eval_instances::{Decision, Reason, StoppedBy, Supposed, UnknownName};
use reify_ir::Value;

use crate::acceptance::{self, JudgedTrial, Judgement, Terms};
use crate::answers::PartUnknown;
use crate::{before_first_trial, trials};

/// The last trial of a group whose present unknowns, in its order, are
/// `present`, each supposed with what `decided` says (an unknown of
/// undetermined presence with its reason), judged for each part of `parts`
/// all of whose unknowns are decided: each such part's index and its
/// judgement.
pub(crate) async fn run(
    cx: &Cx,
    problem: &OwnProblem,
    present: &[UnknownName],
    decided: &[(UnknownName, Decision)],
    parts: &[Vec<UnknownName>],
) -> Vec<(usize, JudgedTrial)> {
    let decision_of = |unknown: &UnknownName| {
        decided
            .iter()
            .find(|(named, _)| named == unknown)
            .map(|(_, decision)| decision.clone())
            .expect("the last trial supposes only unknowns the solve answered")
    };
    let pairs = present
        .iter()
        .map(|unknown| (unknown.clone(), Supposed::Decision(decision_of(unknown))))
        .collect();
    let trial = trials::open(cx, problem, pairs);
    let mut judged = Vec::new();
    for (at, part) in parts.iter().enumerate() {
        let own: Vec<OwnUnknown<'_>> = part
            .iter()
            .map(|name| before_first_trial::own_unknown(problem, name))
            .collect();
        // Only whether the part fits is checked: its terms are not read. A
        // part with an unknown left undecided is walked too, its judgement
        // dropped, so that the verdicts reading its undecided cells, which
        // hold their reasons, are found in the final state as well.
        let judgement = acceptance::judge(&trial, problem, &own, Terms::Skipped).await;
        if fully_decided(part, decided) {
            judged.push((at, judgement));
        }
    }
    judged
}

/// Whether every unknown of `part` is decided, as `decided` says.
pub(crate) fn fully_decided<U: PartialEq>(part: &[U], decided: &[(U, Decision)]) -> bool {
    part.iter().all(|unknown| {
        decided
            .iter()
            .any(|(named, decision)| named == unknown && matches!(decision, Decision::Decided(_)))
    })
}

/// `decided` once the last trial's judgements `judged` (each a part's
/// index in `parts`) are checked: a fit agrees and changes nothing; any
/// other judgement disagrees, and each unknown of that part answers "none
/// found", stopped by the disagreement, at the last trial's point: the
/// part's decided values, with the verdicts the trial read for it.
pub(crate) fn checked<U: PartUnknown>(
    decided: &mut [(U, Decision)],
    parts: &[Vec<U>],
    judged: &[(usize, JudgedTrial)],
) {
    for (
        at,
        JudgedTrial {
            judgement,
            verdicts,
        },
    ) in judged
    {
        if matches!(judgement, Judgement::Fits { .. }) {
            continue;
        }
        let (unknowns, values): (Vec<U>, Vec<Value>) = decided
            .iter()
            .filter(|(unknown, _)| parts[*at].contains(unknown))
            .filter_map(|(unknown, decision)| match decision {
                Decision::Decided(decided) => Some((unknown.clone(), decided.value().clone())),
                Decision::NotDecided(_) => None,
            })
            .unzip();
        let best = U::best_point(&unknowns, values, verdicts.clone());
        for (unknown, decision) in decided.iter_mut() {
            if parts[*at].contains(unknown) {
                *decision = Decision::NotDecided(Reason::NoneFound {
                    stopped_by: StoppedBy::LastTrialDisagrees,
                    tie: Vec::new(),
                    best: Some(Box::new(best.clone())),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::PathStep;
    use reify_eval_instances::{
        BestPoint, BlockedAt, Decision, Reason, SettledBy, SolveFailure, StoppedBy,
    };
    use reify_ir::Value;

    use super::{checked, fully_decided};
    use crate::acceptance::{JudgedTrial, Judgement};
    use crate::answers::ShowsNothing;
    use crate::closeness::Closeness;
    use crate::ranks::UsedTerms;

    fn decided(value: i64) -> Decision {
        Decision::decided(Value::Int(value), SettledBy::Pinned)
    }

    /// "None found", stopped by the disagreement, at the last trial's
    /// point; a test's unknowns name no place, so the point holds the
    /// trial's verdicts alone, of which these tests read none.
    fn disagrees() -> Decision {
        Decision::NotDecided(Reason::NoneFound {
            stopped_by: StoppedBy::LastTrialDisagrees,
            tie: Vec::new(),
            best: Some(Box::new(BestPoint {
                values: Vec::new(),
                verdicts: Vec::new(),
            })),
        })
    }

    /// `judgement`, its trial reading no verdict.
    fn judged(judgement: Judgement) -> JudgedTrial {
        JudgedTrial {
            judgement,
            verdicts: Vec::new(),
        }
    }

    fn not_unique() -> Decision {
        Decision::NotDecided(Reason::NotUnique {
            shown: Box::new([Value::Int(1), Value::Int(2)]),
        })
    }

    #[test]
    fn only_a_part_all_of_whose_unknowns_are_decided_is_judged() {
        let decisions = vec![("a", decided(1)), ("b", not_unique()), ("c", decided(3))];
        assert!(fully_decided(&["a", "c"], &decisions));
        assert!(!fully_decided(&["a", "b"], &decisions));
    }

    #[test]
    fn a_fit_agrees_and_changes_nothing() {
        let mut decisions = vec![("a", decided(1)), ("b", decided(2))];
        checked(
            &mut decisions,
            &[vec!["a"], vec!["b"]],
            &[
                (
                    0,
                    judged(Judgement::Fits {
                        closeness: Closeness::missing(&[]),
                        terms: UsedTerms::default(),
                    }),
                ),
                (
                    1,
                    judged(Judgement::Fits {
                        closeness: Closeness::missing(&[0.5]),
                        terms: UsedTerms::default(),
                    }),
                ),
            ],
        );
        assert_eq!(decisions, vec![("a", decided(1)), ("b", decided(2))]);
    }

    /// A last trial that does not accept a part's decisions is a defect the
    /// solve answers loudly: "none found", stopped by the disagreement, for
    /// that part's unknowns alone.
    #[test]
    fn any_other_judgement_disagrees_and_gives_that_part_none_found() {
        for judgement in [
            Judgement::TurnedDown {
                by: Vec::new(),
                unnamed: false,
                inner: None,
            },
            Judgement::Blocked {
                by: BlockedAt::Below(vec![PathStep::Constraint(0)]),
                constraints: Vec::new(),
            },
            Judgement::ShowsNothing(ShowsNothing::Failure(SolveFailure::Blocked {
                by: BlockedAt::Below(Vec::new()),
                constraints: Vec::new(),
            })),
            Judgement::Cycle,
        ] {
            let mut decisions = vec![("a", decided(1)), ("b", decided(2)), ("c", decided(3))];
            checked(
                &mut decisions,
                &[vec!["a", "c"], vec!["b"]],
                &[
                    (0, judged(judgement.clone())),
                    (
                        1,
                        judged(Judgement::Fits {
                            closeness: Closeness::missing(&[]),
                            terms: UsedTerms::default(),
                        }),
                    ),
                ],
            );
            assert_eq!(
                decisions,
                vec![("a", disagrees()), ("b", decided(2)), ("c", disagrees())],
                "{judgement:?}"
            );
        }
    }
}
