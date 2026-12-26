//! Specification 2.1, "When a candidate fits": what each constraint that
//! counts does to a candidate under its trial, and so what the trial shows.

use super::{Cause, CauseAt, Nothing, Shows, Verdict};

/// What one constraint that counts does to the candidate under one trial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Absent or satisfied.
    NoObjection,
    /// Undetermined where the part's unknowns can affect no cause.
    LeftOut,
    /// A solve inside answered "none found" or a failure.
    ShowsNothing(Nothing),
    TurnsDown,
    /// A failure for a cause no unknown of the part can affect.
    Blocks,
}

/// 2.1: a candidate "fits if, under its trial, every constraint that counts
/// for the part is" absent, satisfied or left out. Where the constraints of
/// one trial do different things, the strongest decides, in this order:
/// blocks, turns down, shows nothing, fits.
pub fn shows(verdicts: &[Verdict]) -> Shows {
    let strongest = strongest(verdicts.iter().map(effect));
    match strongest {
        Effect::NoObjection | Effect::LeftOut => Shows::Fits,
        Effect::ShowsNothing(nothing) => Shows::Nothing(nothing),
        Effect::TurnsDown => Shows::TurnedDown,
        Effect::Blocks => Shows::Blocks,
    }
}

/// What one verdict does. 2.1: "A candidate does not fit, and is turned
/// down, if a constraint that counts is violated, or is undetermined for a
/// cause that an unknown of the part can affect"; an undetermined verdict
/// with no cause named is turned down. A failure with no cause named blocks
/// (2.1, "Where a constraint that counts answers a failure for a cause no
/// unknown of the part can affect").
pub fn effect(verdict: &Verdict) -> Effect {
    match verdict {
        Verdict::Absent | Verdict::Satisfied => Effect::NoObjection,
        Verdict::Violated => Effect::TurnsDown,
        Verdict::Undetermined(causes) if causes.is_empty() => Effect::TurnsDown,
        Verdict::Undetermined(causes) => strongest(
            causes
                .iter()
                .map(|cause| cause_effect(cause, Effect::LeftOut)),
        ),
        Verdict::Failed(causes) if causes.is_empty() => Effect::Blocks,
        Verdict::Failed(causes) => strongest(
            causes
                .iter()
                .map(|cause| cause_effect(cause, Effect::Blocks)),
        ),
    }
}

/// What one cause does; `unreachable` is what a cause the part cannot reach
/// does in the verdict that names it.
///
/// - 2.1, "A cause that is another unknown whose own solve answered 'no
///   value fits' or 'not unique' is one the part's unknowns can affect
///   whenever they can affect that solve."
/// - 2.1, PROPOSED: "where a solve inside answers 'none found' or a failure
///   ... that trial shows nothing about its candidate"; Part 3, C4. An inner
///   "none found" shows nothing whether or not the part can reach it.
/// - 2.1, "Blocked": an inner failure the part cannot reach blocks.
/// - 2.1, PROPOSED: "the same for another limit or a kernel error that the
///   candidate causes": a failure the part can reach turns down.
fn cause_effect(cause: &Cause, unreachable: Effect) -> Effect {
    match (cause.at, cause.part_can_affect) {
        (CauseAt::InnerNoneFound, _) => Effect::ShowsNothing(Nothing::NoneFound),
        (CauseAt::InnerFailed, true) => Effect::ShowsNothing(Nothing::Failure),
        (CauseAt::InnerFailed, false) => Effect::Blocks,
        (CauseAt::Place | CauseAt::InnerUndecided, true) => Effect::TurnsDown,
        (CauseAt::Place | CauseAt::InnerUndecided, false) => unreachable,
    }
}

fn strongest(effects: impl Iterator<Item = Effect>) -> Effect {
    effects
        .max_by_key(precedence)
        .unwrap_or(Effect::NoObjection)
}

/// Blocks, then turns down, then shows nothing (a failure before "none
/// found", as a failure is the stronger answer one level up, C4), then
/// fits.
fn precedence(effect: &Effect) -> u8 {
    match effect {
        Effect::NoObjection => 0,
        Effect::LeftOut => 1,
        Effect::ShowsNothing(Nothing::NoneFound) => 2,
        Effect::ShowsNothing(Nothing::Failure) => 3,
        Effect::TurnsDown => 4,
        Effect::Blocks => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Cause, CauseAt, Nothing, Shows, Verdict};
    use super::{Effect, effect, shows};

    fn cause(at: CauseAt, part_can_affect: bool) -> Cause {
        Cause {
            at,
            part_can_affect,
        }
    }

    fn undetermined(at: CauseAt, part_can_affect: bool) -> Verdict {
        Verdict::Undetermined(vec![cause(at, part_can_affect)])
    }

    fn failed(at: CauseAt, part_can_affect: bool) -> Verdict {
        Verdict::Failed(vec![cause(at, part_can_affect)])
    }

    #[test]
    fn absent_and_satisfied_constraints_fit() {
        assert_eq!(shows(&[Verdict::Absent, Verdict::Satisfied]), Shows::Fits);
        assert_eq!(shows(&[]), Shows::Fits);
    }

    #[test]
    fn a_violated_constraint_turns_the_candidate_down() {
        assert_eq!(
            shows(&[Verdict::Satisfied, Verdict::Violated]),
            Shows::TurnedDown
        );
    }

    /// The `Bracket` with `load` missing (2026-12-08, "Decide from the
    /// rest").
    #[test]
    fn undetermined_for_a_cause_the_part_cannot_affect_is_left_out() {
        let verdict = undetermined(CauseAt::Place, false);
        assert_eq!(effect(&verdict), Effect::LeftOut);
        assert_eq!(shows(&[verdict, Verdict::Satisfied]), Shows::Fits);
    }

    #[test]
    fn undetermined_for_a_cause_the_part_can_affect_turns_down() {
        assert_eq!(
            shows(&[undetermined(CauseAt::Place, true)]),
            Shows::TurnedDown
        );
        let mixed = Verdict::Undetermined(vec![
            cause(CauseAt::Place, false),
            cause(CauseAt::Place, true),
        ]);
        assert_eq!(shows(&[mixed]), Shows::TurnedDown);
    }

    #[test]
    fn undetermined_with_no_cause_named_turns_down() {
        assert_eq!(shows(&[Verdict::Undetermined(vec![])]), Shows::TurnedDown);
    }

    /// Entry `inner-part-broken-whatever-given-takes-outer-value`.
    #[test]
    fn an_inner_solve_with_no_value_the_part_reaches_turns_down() {
        assert_eq!(
            shows(&[undetermined(CauseAt::InnerUndecided, true)]),
            Shows::TurnedDown
        );
    }

    #[test]
    fn an_inner_none_found_or_reachable_failure_shows_nothing() {
        assert_eq!(
            shows(&[undetermined(CauseAt::InnerNoneFound, true)]),
            Shows::Nothing(Nothing::NoneFound)
        );
        assert_eq!(
            shows(&[undetermined(CauseAt::InnerNoneFound, false)]),
            Shows::Nothing(Nothing::NoneFound)
        );
        assert_eq!(
            shows(&[failed(CauseAt::InnerFailed, true)]),
            Shows::Nothing(Nothing::Failure)
        );
    }

    /// Entry `counting-constraint-that-fails-blocks-the-solve`.
    #[test]
    fn a_failure_the_part_cannot_affect_blocks() {
        assert_eq!(shows(&[failed(CauseAt::Place, false)]), Shows::Blocks);
        assert_eq!(shows(&[failed(CauseAt::InnerFailed, false)]), Shows::Blocks);
        assert_eq!(shows(&[Verdict::Failed(vec![])]), Shows::Blocks);
    }

    #[test]
    fn a_failure_the_candidate_causes_turns_down() {
        assert_eq!(shows(&[failed(CauseAt::Place, true)]), Shows::TurnedDown);
    }

    #[test]
    fn blocks_outranks_turned_down_which_outranks_shows_nothing() {
        let nothing = undetermined(CauseAt::InnerNoneFound, true);
        let blocks = failed(CauseAt::Place, false);
        assert_eq!(
            shows(&[nothing.clone(), Verdict::Violated]),
            Shows::TurnedDown
        );
        assert_eq!(shows(&[Verdict::Violated, blocks]), Shows::Blocks);
        assert_eq!(
            shows(&[undetermined(CauseAt::Place, false), nothing]),
            Shows::Nothing(Nothing::NoneFound)
        );
    }

    #[test]
    fn a_failure_inside_outranks_a_none_found_inside() {
        assert_eq!(
            shows(&[
                undetermined(CauseAt::InnerNoneFound, true),
                failed(CauseAt::InnerFailed, true),
            ]),
            Shows::Nothing(Nothing::Failure)
        );
    }
}
