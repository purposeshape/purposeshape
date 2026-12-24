//! The last trial (docs/prds/solve-on-the-core.md section 5.5 step 6):
//! before it answers, a solve runs one trial supposing every present
//! unknown of its group with exactly the content its cell will hold, so
//! that the final state finds its work (contract section 6). Each part all
//! of whose unknowns are decided is judged by acceptance under it, and must
//! fit: a part it does not accept is a defect of the solve, answered
//! loudly as "none found", stopped by the disagreement ([`checked`]), and
//! never a check to relax.

use reify_eval_core::Cx;
use reify_eval_instances::before_trial::{OwnProblem, OwnUnknown};
use reify_eval_instances::{Decision, Reason, StoppedBy, Supposed, UnknownName};

use crate::acceptance::{self, Judgement, Terms};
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
) -> Vec<(usize, Judgement)> {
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
        if !fully_decided(part, decided) {
            continue;
        }
        let own: Vec<OwnUnknown<'_>> = part
            .iter()
            .map(|name| before_first_trial::own_unknown(problem, name))
            .collect();
        // Only whether the part fits is checked: its terms are not read.
        let judgement = acceptance::judge(&trial, problem, &own, Terms::Skipped).await;
        judged.push((at, judgement));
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
/// found", stopped by the disagreement.
pub(crate) fn checked<U: PartialEq>(
    decided: &mut [(U, Decision)],
    parts: &[Vec<U>],
    judged: &[(usize, Judgement)],
) {
    for (at, judgement) in judged {
        if matches!(judgement, Judgement::Fits { .. }) {
            continue;
        }
        for (unknown, decision) in decided.iter_mut() {
            if parts[*at].contains(unknown) {
                *decision = Decision::NotDecided(Reason::NoneFound {
                    stopped_by: StoppedBy::LastTrialDisagrees,
                    tie: Vec::new(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use reify_core::PathStep;
    use reify_eval_instances::{Decision, Reason, SettledBy, SolveFailure, StoppedBy};
    use reify_ir::Value;

    use super::{checked, fully_decided};
    use crate::acceptance::Judgement;
    use crate::answers::ShowsNothing;
    use crate::closeness::Closeness;

    fn decided(value: i64) -> Decision {
        Decision::decided(Value::Int(value), SettledBy::Pinned)
    }

    fn disagrees() -> Decision {
        Decision::NotDecided(Reason::NoneFound {
            stopped_by: StoppedBy::LastTrialDisagrees,
            tie: Vec::new(),
        })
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
                    Judgement::Fits {
                        closeness: Closeness::missing(&[]),
                        terms: Vec::new(),
                    },
                ),
                (
                    1,
                    Judgement::Fits {
                        closeness: Closeness::missing(&[0.5]),
                        terms: Vec::new(),
                    },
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
                inner: None,
            },
            Judgement::Blocked(vec![PathStep::Constraint(0)]),
            Judgement::ShowsNothing(ShowsNothing::Failure(SolveFailure::Blocked {
                by: Vec::new(),
            })),
            Judgement::Cycle,
        ] {
            let mut decisions = vec![("a", decided(1)), ("b", decided(2)), ("c", decided(3))];
            checked(
                &mut decisions,
                &[vec!["a", "c"], vec!["b"]],
                &[
                    (0, judgement.clone()),
                    (
                        1,
                        Judgement::Fits {
                            closeness: Closeness::missing(&[]),
                            terms: Vec::new(),
                        },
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
