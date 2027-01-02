//! Whether what a decision carries meets what its row pins
//! (docs/prds/solve-on-the-core.md 5.8 and 5.11; shared rule 9: the leaf
//! that builds an answer writes its comparison; leaf η #11843).
//!
//! A decision row is compared here after its word and its value part
//! (answer_check.rs). Each key the row pins belongs to one word
//! (decision_form.rs), and is compared only against a reason of that word:
//! a row allowing two words is met by the other whatever the key pins. A
//! decision names each place typed below the instance whose solve decided
//! the unknown, its owner (the one above the `solves` of the node the row
//! was asked at, decision_nodes::owner_of: for an unknown a writer above
//! claimed, that writer, whatever instance holds the value), or below the owner's writer for a place outside
//! it (a writer's name). A row's place below the owner is compared below
//! it; any other below the owner's writer.
//!
//! - `named`: the constraints that turned the best points down, as a set;
//! - `inner`: the inner unknown, and its reason's word;
//! - `shown`: the two values in either order; `shown_from`: both shown
//!   values among the set; each compared as the run compares values;
//! - `stopped_by`: the setting by its key and value, the range edge and the
//!   side with no bound, or no candidates; a stop the reference gives
//!   loudly (the last trial disagreeing, a midpoint that does not fit)
//!   misses every `stopped_by` row;
//! - `tie`: the tied constraints, as a set;
//! - `cause`: one of the places the guard's cause starts at;
//! - `settled_by`: pinned; an objective's rank and, where the row names
//!   one, a line among the rank's lines; the default and, where the row
//!   names it, its stretch's two ends compared as values, an end within
//!   twice the stated tolerance where the run compares within it: the end
//!   of a strict or `!=` side lies one `==` band past its written number,
//!   and the stretch finder halves to within one tolerance of that;
//! - `notes`: the notes' kinds as a list, `[]` met by no note alone;
//! - `conflict`: the rank, and the objectives as a set of writer and line,
//!   each writer's path rendered as ranks_check renders it;
//! - `undetermined_term`: the rank, the term's text (a term with no text of
//!   its own, one that is not its objective's whole expression, misses it
//!   saying so), and one of the places its cause starts at.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::{
    DecisionAnswer, Edge as AnsweredEdge, InnerReasonAnswer, Note as AnsweredNote, ObjectiveLine,
    ReasonAnswer, SettledBy as AnsweredSettledBy, Side, StoppedBy as AnsweredStop,
};
use reify_ir::Value;

use crate::decision_form::{
    Carried, Conflict, DecisionWord, Edge, Inner, MissingBound, Note, NoteKind, SettledBy, Shown,
    StopSetting, StoppedBy, UndeterminedTerm,
};
use crate::expected_value::ExpectedValue;
use crate::ranks_check;
use crate::solve_settings::PATH_DEPTH;
use crate::value_match::{Closeness, in_si, value_mismatch_by};

/// How what the decision `answered` carries misses what the row pins of
/// it, `carried`, as text naming each key missed and both sides; none
/// where it meets every key. `owner` is the instance whose solve decided
/// the row's unknown.
pub fn carried_mismatch(
    owner: &InstancePath,
    carried: &Carried,
    answered: &DecisionAnswer,
    closeness: Closeness,
) -> Option<String> {
    let misses: Vec<Option<String>> = match answered {
        DecisionAnswer::Decided {
            notes, settled_by, ..
        } => vec![
            carried
                .notes
                .as_ref()
                .and_then(|row| notes_missed(row, notes)),
            carried
                .settled_by
                .as_ref()
                .and_then(|row| settled_by_missed(row, settled_by, closeness)),
        ],
        DecisionAnswer::NotDecided(reason) => reason_misses(owner, carried, reason, closeness),
    };
    let misses: Vec<String> = misses.into_iter().flatten().collect();
    (!misses.is_empty()).then(|| misses.join("; "))
}

/// The word that names the reason `reason`.
pub fn reason_word(reason: &ReasonAnswer) -> DecisionWord {
    match reason {
        ReasonAnswer::NoValueFits { .. } => DecisionWord::NoValueFits,
        ReasonAnswer::NotUnique { .. } => DecisionWord::NotUnique,
        ReasonAnswer::NoneFound { .. } => DecisionWord::NoneFound,
        ReasonAnswer::PresenceUndetermined { .. } => DecisionWord::PresenceUndetermined,
        ReasonAnswer::ObjectivesConflict { .. } => DecisionWord::ObjectivesConflict,
        ReasonAnswer::ObjectiveUndetermined { .. } => DecisionWord::ObjectiveUndetermined,
    }
}

/// How `reason` misses each key of `carried` its word carries.
fn reason_misses(
    owner: &InstancePath,
    carried: &Carried,
    reason: &ReasonAnswer,
    closeness: Closeness,
) -> Vec<Option<String>> {
    match reason {
        ReasonAnswer::NoValueFits { turned_down, inner } => {
            let constraints: Vec<Vec<PathStep>> = turned_down
                .iter()
                .map(|verdict| verdict.constraint.clone())
                .collect();
            vec![
                carried
                    .named
                    .as_ref()
                    .and_then(|row| places_missed("named", owner, row, &constraints)),
                carried
                    .inner
                    .as_ref()
                    .and_then(|row| inner_missed(owner, row, inner.as_ref())),
            ]
        }
        ReasonAnswer::NotUnique { shown } => vec![
            carried
                .shown
                .as_ref()
                .and_then(|row| shown_missed(row, shown, closeness)),
        ],
        ReasonAnswer::NoneFound {
            stopped_by, tie, ..
        } => vec![
            carried
                .stopped_by
                .as_ref()
                .and_then(|row| stopped_by_missed(row, stopped_by)),
            carried
                .tie
                .as_ref()
                .and_then(|row| places_missed("tie", owner, row, tie)),
        ],
        ReasonAnswer::PresenceUndetermined { cause, .. } => {
            vec![carried.cause.as_ref().and_then(|row| {
                cause_missed(owner, row, cause).map(|why| format!("`cause`: {why}"))
            })]
        }
        ReasonAnswer::ObjectivesConflict { rank, objectives } => vec![
            carried
                .conflict
                .as_ref()
                .and_then(|row| conflict_missed(owner, row, *rank, objectives)),
        ],
        ReasonAnswer::ObjectiveUndetermined {
            rank, text, cause, ..
        } => vec![
            carried
                .undetermined_term
                .as_ref()
                .and_then(|row| term_missed(owner, row, *rank, text.as_deref(), cause)),
        ],
    }
}

/// The steps the place at `path` is named by in a decision of `owner`'s
/// solve: below the owner where it is below it, else below the owner's
/// writer, the owner without its last step; none where it is below
/// neither.
fn typed_below(owner: &InstancePath, path: &InstancePath) -> Option<Vec<PathStep>> {
    if path.root() != owner.root() {
        return None;
    }
    if let Some(rest) = path.steps().strip_prefix(owner.steps()) {
        return Some(rest.to_vec());
    }
    let (_, writer) = owner.steps().split_last()?;
    path.steps().strip_prefix(writer).map(<[PathStep]>::to_vec)
}

/// The places at `steps` below `owner`, as root paths, for a miss's text.
fn shown_places(owner: &InstancePath, places: &[Vec<PathStep>]) -> Vec<String> {
    places
        .iter()
        .map(|steps| {
            let all = owner.steps().iter().chain(steps).cloned().collect();
            InstancePath::from_steps(owner.root().clone(), all)
                .map_or_else(|_| format!("{steps:?}"), |at| at.to_string())
        })
        .collect()
}

fn texts(paths: &[InstancePath]) -> Vec<String> {
    paths.iter().map(ToString::to_string).collect()
}

/// Whether `one` and `other` hold the same items, whatever their order.
fn same_set<T: PartialEq>(one: &[T], other: &[T]) -> bool {
    one.iter().all(|item| other.contains(item)) && other.iter().all(|item| one.contains(item))
}

/// How the places `answered` miss the row's `expected`, as sets.
fn places_missed(
    key: &str,
    owner: &InstancePath,
    expected: &[InstancePath],
    answered: &[Vec<PathStep>],
) -> Option<String> {
    let typed: Option<Vec<Vec<PathStep>>> =
        expected.iter().map(|at| typed_below(owner, at)).collect();
    let met = typed.is_some_and(|typed| same_set(&typed, answered));
    (!met).then(|| {
        format!(
            "`{key}`: expected {:?}, answered {:?}",
            texts(expected),
            shown_places(owner, answered)
        )
    })
}

fn inner_missed(
    owner: &InstancePath,
    expected: &Inner,
    answered: Option<&InnerReasonAnswer>,
) -> Option<String> {
    let row = format!("`{}` {}", expected.path, expected.word);
    let Some(inner) = answered else {
        return Some(format!("`inner`: expected {row}, answered no inner reason"));
    };
    let word = reason_word(&inner.reason);
    let met = typed_below(owner, &expected.path).as_deref() == Some(inner.unknown.as_slice())
        && word == expected.word;
    (!met).then(|| {
        let at = shown_places(owner, std::slice::from_ref(&inner.unknown));
        format!("`inner`: expected {row}, answered `{}` {word}", at.join(""))
    })
}

fn shown_missed(expected: &Shown, shown: &[Value; 2], closeness: Closeness) -> Option<String> {
    let same = |row, value| value_mismatch_by(row, value, closeness).is_none();
    let (key, row, met) = match expected {
        Shown::Two(two) => (
            "shown",
            two,
            match two.as_slice() {
                [one, other] => {
                    (same(one, &shown[0]) && same(other, &shown[1]))
                        || (same(one, &shown[1]) && same(other, &shown[0]))
                }
                _ => false,
            },
        ),
        Shown::From(set) => (
            "shown_from",
            set,
            shown
                .iter()
                .all(|value| set.iter().any(|row| same(row, value))),
        ),
    };
    (!met).then(|| format!("`{key}`: expected {row:?}, answered {shown:?}"))
}

fn stopped_by_missed(expected: &StoppedBy, answered: &AnsweredStop) -> Option<String> {
    let met = match (expected, answered) {
        (
            StoppedBy::Setting { setting, value },
            AnsweredStop::Setting {
                key,
                value: answered,
            },
        ) => setting_key(*setting) == *key && value == answered,
        (
            StoppedBy::RangeEdge {
                edge,
                missing_bound,
            },
            AnsweredStop::RangeEdge {
                edge: answered_edge,
                missing_bound: answered_side,
            },
        ) => edge_of(*edge) == *answered_edge && side_of(*missing_bound) == *answered_side,
        (StoppedBy::NoCandidates, AnsweredStop::NoCandidates) => true,
        _ => false,
    };
    (!met).then(|| format!("`stopped_by`: expected {expected:?}, answered {answered:?}"))
}

/// The key of the setting a row's `stopped_by` names.
fn setting_key(setting: StopSetting) -> &'static str {
    match setting {
        StopSetting::Solve(setting) => setting.key(),
        StopSetting::PathDepth => PATH_DEPTH,
    }
}

fn edge_of(edge: Edge) -> AnsweredEdge {
    match edge {
        Edge::Lower => AnsweredEdge::Lower,
        Edge::Upper => AnsweredEdge::Upper,
    }
}

fn side_of(missing: MissingBound) -> Side {
    match missing {
        MissingBound::Below => Side::Below,
        MissingBound::Above => Side::Above,
    }
}

/// Why `cause` misses the row's place `expected`, one of the places it
/// starts at.
fn cause_missed(
    owner: &InstancePath,
    expected: &InstancePath,
    cause: &[Vec<PathStep>],
) -> Option<String> {
    let met = typed_below(owner, expected).is_some_and(|typed| cause.contains(&typed));
    (!met).then(|| {
        format!(
            "expected `{expected}` among the places the cause starts at, answered {:?}",
            shown_places(owner, cause)
        )
    })
}

/// How the end `got` of a default's stretch misses `expected`: as a value
/// does, but where the run compares within the stated tolerance, an end
/// within twice it of the written number meets it. The end of a strict or
/// `!=` side lies one `==` band, the stated tolerance of a length, past
/// its written number, and the stretch finder halves to within one
/// tolerance of that end.
fn end_missed(expected: &ExpectedValue, got: &Value, closeness: Closeness) -> Option<String> {
    let why = value_mismatch_by(expected, got, closeness)?;
    let within_two = || -> Option<bool> {
        let ExpectedValue::Number { magnitude, unit } = expected else {
            return None;
        };
        let (factor, dimension) = match unit {
            Some(unit) => in_si(unit)?,
            None => (1.0, reify_core::DimensionVector::DIMENSIONLESS),
        };
        let answered = got.as_f64()?;
        let stated = reify_eval_solve::stated_tolerance(got)?;
        Some(dimension == got.dimension() && (magnitude * factor - answered).abs() <= 2.0 * stated)
    };
    let met = closeness == Closeness::WithinStatedTolerance && within_two() == Some(true);
    (!met).then_some(why)
}

fn settled_by_missed(
    expected: &SettledBy,
    answered: &AnsweredSettledBy,
    closeness: Closeness,
) -> Option<String> {
    let why = match (expected, answered) {
        (SettledBy::Pinned, AnsweredSettledBy::Pinned) => None,
        (
            SettledBy::Objective { rank, line },
            AnsweredSettledBy::Objective { rank: got, lines },
        ) => {
            if usize::try_from(*rank).ok() != Some(*got) {
                Some(format!("the objectives at rank {rank}"))
            } else {
                line.as_ref()
                    .filter(|line| !lines.iter().any(|answered| *answered.line == ***line))
                    .map(|line| format!("the line `{line}` among the lines of rank {rank}"))
            }
        }
        (SettledBy::Default { stretch }, AnsweredSettledBy::Default { stretch: got }) => {
            stretch.as_ref().and_then(|stretch| {
                end_missed(&stretch.low, &got.low, closeness)
                    .map(|why| format!("the default's stretch, its low end: {why}"))
                    .or_else(|| {
                        end_missed(&stretch.high, &got.high, closeness)
                            .map(|why| format!("the default's stretch, its high end: {why}"))
                    })
            })
        }
        (SettledBy::Pinned, _) => Some("pinned".to_string()),
        (SettledBy::Objective { rank, .. }, _) => Some(format!("the objectives at rank {rank}")),
        (SettledBy::Default { .. }, _) => Some("the default".to_string()),
    };
    why.map(|why| format!("`settled_by`: expected {why}, answered {answered:?}"))
}

fn notes_missed(expected: &[Note], answered: &[AnsweredNote]) -> Option<String> {
    let kinds: Vec<AnsweredNote> = expected
        .iter()
        .map(|note| match note.kind {
            NoteKind::StrictBound => AnsweredNote::StrictBound,
        })
        .collect();
    (kinds != answered).then(|| format!("`notes`: expected {kinds:?}, answered {answered:?}"))
}

fn conflict_missed(
    owner: &InstancePath,
    expected: &Conflict,
    rank: usize,
    objectives: &[ObjectiveLine],
) -> Option<String> {
    let row: Vec<(String, String)> = expected
        .objectives
        .iter()
        .map(|objective| (objective.writer.to_string(), objective.line.clone()))
        .collect();
    let answered: Vec<(String, String)> = objectives
        .iter()
        .map(|objective| {
            let writer = ranks_check::writer_path(owner, owner.steps(), &objective.writer)
                .map_or_else(|| format!("{:?}", objective.writer), |at| at.to_string());
            (writer, objective.line.to_string())
        })
        .collect();
    let met = usize::try_from(expected.rank).ok() == Some(rank) && same_set(&row, &answered);
    (!met).then(|| {
        format!(
            "`conflict`: expected rank {} between {row:?}, answered rank {rank} between \
             {answered:?}",
            expected.rank
        )
    })
}

fn term_missed(
    owner: &InstancePath,
    expected: &UndeterminedTerm,
    rank: usize,
    text: Option<&str>,
    cause: &[Vec<PathStep>],
) -> Option<String> {
    let mut whys = Vec::new();
    if usize::try_from(expected.rank).ok() != Some(rank) {
        whys.push(format!("rank {}, answered rank {rank}", expected.rank));
    }
    match text {
        None => whys.push(format!(
            "the term `{}`, answered a term with no text of its own: only a term that is its \
             objective's whole expression has one",
            expected.term
        )),
        Some(text) if text != expected.term => {
            whys.push(format!("the term `{}`, answered `{text}`", expected.term));
        }
        Some(_) => {}
    }
    whys.extend(cause_missed(owner, &expected.cause, cause));
    (!whys.is_empty()).then(|| format!("`undetermined_term`: {}", whys.join("; ")))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use reify_core::{InstancePath, PathName, PathStep};
    use reify_eval_instances::{
        Class, DecisionAnswer, Edge, InnerReasonAnswer, Note, ObjectiveLine, ReasonAnswer,
        SettledBy, Side, StoppedBy, Stretch, TrialStateAnswer, TrialVerdictAnswer, Writer,
    };
    use reify_eval_source::Sense;
    use reify_ir::Value;
    use serde::Deserialize;

    use super::carried_mismatch;
    use crate::decision_form::Carried;
    use crate::expectation::{Expectation, Form};
    use crate::ordered_answers::mm;
    use crate::scenario_builders::path;
    use crate::value_match::Closeness;

    #[derive(Deserialize)]
    struct Rows {
        expect: Vec<Expectation>,
    }

    /// What the decision row about `at`, written `decision`, carries, as
    /// the loader reads it.
    fn carried_at(at: &str, decision: &str) -> Carried {
        let text = format!("[[expect]]\npath = \"{at}\"\ndecision = {decision}\n");
        let form = toml::from_str::<Rows>(&text)
            .unwrap_or_else(|error| panic!("the row loads: {error}"))
            .expect
            .remove(0)
            .form;
        match form {
            Form::Decision(decision) => decision.carried,
            other => panic!("a decision row, got {other:?}"),
        }
    }

    /// The owner of the unknown at `at`: its path without the last step.
    fn owner_of(at: &str) -> InstancePath {
        let at = path(at);
        let (_, owner) = at.steps().split_last().expect("an unknown below a root");
        InstancePath::from_steps(at.root().clone(), owner.to_vec()).expect("a path")
    }

    /// How `answered` misses the row about `at` written `decision`.
    fn missed_at(at: &str, decision: &str, answered: &DecisionAnswer) -> Option<String> {
        carried_mismatch(
            &owner_of(at),
            &carried_at(at, decision),
            answered,
            Closeness::Exact,
        )
    }

    /// How `answered` misses the row about `Asm.x` written `decision`.
    fn missed(decision: &str, answered: &DecisionAnswer) -> Option<String> {
        missed_at("Asm.x", decision, answered)
    }

    /// The row about `Asm.x` written `decision` is met by each of `met`
    /// and missed by each of `misses`, each miss naming `key` and the
    /// text of each side it is given.
    fn met_and_missed(
        decision: &str,
        key: &str,
        met: &[DecisionAnswer],
        misses: &[(DecisionAnswer, &[&str])],
    ) {
        for answered in met {
            assert_eq!(missed(decision, answered), None, "{decision}: {answered:?}");
        }
        for (answered, sides) in misses {
            let found = missed(decision, answered)
                .unwrap_or_else(|| panic!("{decision} is missed by {answered:?}"));
            assert!(
                found.contains(&format!("`{key}`")),
                "the miss names `{key}`: {found}"
            );
            for side in *sides {
                assert!(found.contains(side), "the miss names `{side}`: {found}");
            }
        }
    }

    fn name(text: &str) -> PathStep {
        PathStep::Member(PathName::new(text).expect("an identifier"))
    }

    fn members(names: &[&str]) -> Vec<PathStep> {
        names.iter().map(|text| name(text)).collect()
    }

    fn verdict(steps: Vec<PathStep>) -> TrialVerdictAnswer {
        TrialVerdictAnswer {
            constraint: steps,
            state: TrialStateAnswer::Violated,
        }
    }

    fn no_value_fits(constraints: &[u64]) -> DecisionAnswer {
        DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits {
            turned_down: constraints
                .iter()
                .map(|at| verdict(vec![PathStep::Constraint(*at)]))
                .collect(),
            inner: None,
        })
    }

    fn decided(settled_by: SettledBy, notes: Vec<Note>) -> DecisionAnswer {
        DecisionAnswer::Decided {
            value: mm(3.0),
            notes,
            settled_by,
        }
    }

    fn none_found(stopped_by: StoppedBy, tie: Vec<Vec<PathStep>>) -> DecisionAnswer {
        DecisionAnswer::NotDecided(ReasonAnswer::NoneFound {
            stopped_by,
            tie,
            best: None,
        })
    }

    fn not_unique(one: Value, other: Value) -> DecisionAnswer {
        DecisionAnswer::NotDecided(ReasonAnswer::NotUnique {
            shown: Box::new([one, other]),
        })
    }

    fn line(writer: Writer, text: &str) -> ObjectiveLine {
        ObjectiveLine {
            writer,
            line: text.into(),
            sense: if text.starts_with("maximize") {
                Sense::Maximize
            } else {
                Sense::Minimize
            },
            in_braces_of: None,
        }
    }

    fn below(names: &[&str]) -> Writer {
        Writer::Below(members(names))
    }

    /// `named` is met by the constraints that turned the best points down
    /// as a set, each below the owner, and missed by fewer or more.
    #[test]
    fn named_is_met_by_the_constraints_turned_down_as_a_set() {
        met_and_missed(
            r#"{ word = "no-value-fits", named = ["Asm/constraint[0]", "Asm/constraint[1]"] }"#,
            "named",
            &[no_value_fits(&[0, 1]), no_value_fits(&[1, 0])],
            &[
                (
                    no_value_fits(&[0]),
                    &["Asm/constraint[1]", "Asm/constraint[0]"],
                ),
                (no_value_fits(&[0, 1, 2]), &["Asm/constraint[2]"]),
            ],
        );
    }

    /// `inner` is met by the inner unknown below the owner with a reason
    /// of the row's word, and missed by no inner reason, another word or
    /// another unknown.
    #[test]
    fn inner_is_met_by_the_inner_unknown_and_its_reason_s_word() {
        let inner = |unknown: &[&str], reason: ReasonAnswer| {
            DecisionAnswer::NotDecided(ReasonAnswer::NoValueFits {
                turned_down: Vec::new(),
                inner: Some(InnerReasonAnswer {
                    unknown: members(unknown),
                    reason: Box::new(reason),
                }),
            })
        };
        let fits_none = || ReasonAnswer::NoValueFits {
            turned_down: Vec::new(),
            inner: None,
        };
        met_and_missed(
            r#"{ word = "no-value-fits", inner = { path = "Asm.i.k", word = "no-value-fits" } }"#,
            "inner",
            &[inner(&["i", "k"], fits_none())],
            &[
                (no_value_fits(&[0]), &["Asm.i.k"]),
                (
                    inner(
                        &["i", "k"],
                        ReasonAnswer::NotUnique {
                            shown: Box::new([Value::Int(1), Value::Int(2)]),
                        },
                    ),
                    &["no-value-fits", "not-unique"],
                ),
                (inner(&["i", "j"], fits_none()), &["Asm.i.k", "Asm.i.j"]),
            ],
        );
    }

    /// `shown` is met by the two values in either order; `shown_from` by
    /// two values each of the set.
    #[test]
    fn shown_is_met_by_the_pair_in_either_order_and_shown_from_by_two_of_the_set() {
        met_and_missed(
            r#"{ word = "not-unique", shown = ["2", "3"] }"#,
            "shown",
            &[
                not_unique(Value::Int(2), Value::Int(3)),
                not_unique(Value::Int(3), Value::Int(2)),
            ],
            &[(not_unique(Value::Int(2), Value::Int(4)), &["Int(4)"])],
        );
        met_and_missed(
            r#"{ word = "not-unique", shown_from = ["1", "2", "3", "4"] }"#,
            "shown_from",
            &[
                not_unique(Value::Int(2), Value::Int(4)),
                not_unique(Value::Int(4), Value::Int(1)),
            ],
            &[(not_unique(Value::Int(2), Value::Int(5)), &["Int(5)"])],
        );
    }

    /// Under the halving closeness a shown value within the tolerance the
    /// solve states for it is the row's value; compared exactly it is not.
    #[test]
    fn shown_values_are_compared_as_the_run_compares_values() {
        let decision = r#"{ word = "not-unique", shown = ["5.25 mm", "9.75 mm"] }"#;
        let tolerance =
            reify_eval_solve::stated_tolerance(&mm(5.25)).expect("a length has a stated tolerance");
        let off = |value: Value| match value {
            Value::Scalar {
                si_value,
                dimension,
            } => Value::Scalar {
                si_value: si_value - tolerance / 2.0,
                dimension,
            },
            other => other,
        };
        let answered = not_unique(off(mm(5.25)), off(mm(9.75)));
        let carried = carried_at("Asm.x", decision);
        let owner = owner_of("Asm.x");
        assert_eq!(
            carried_mismatch(
                &owner,
                &carried,
                &answered,
                Closeness::WithinStatedTolerance
            ),
            None
        );
        assert!(carried_mismatch(&owner, &carried, &answered, Closeness::Exact).is_some());
    }

    /// `stopped_by` is met by the setting of that key and value, the edge
    /// and the side, or no candidates; a stop the reference gives loudly
    /// (the last trial disagreeing, a midpoint that does not fit) misses
    /// every `stopped_by` row.
    #[test]
    fn stopped_by_is_met_by_what_stopped_the_search() {
        let loud = || {
            [
                (
                    none_found(StoppedBy::LastTrialDisagrees, Vec::new()),
                    &[][..],
                ),
                (
                    none_found(StoppedBy::MidpointDoesNotFit, Vec::new()),
                    &[][..],
                ),
            ]
        };
        let setting = |key: &'static str, value: u64| {
            none_found(StoppedBy::Setting { key, value }, Vec::new())
        };
        let mut misses = vec![
            (setting("integer_domain_values", 11), &["11"][..]),
            (
                setting("discrete_combinations", 10),
                &["discrete_combinations"][..],
            ),
        ];
        misses.extend(loud());
        met_and_missed(
            r#"{ word = "none-found", stopped_by = { setting = "integer_domain_values", value = 10 } }"#,
            "stopped_by",
            &[setting("integer_domain_values", 10)],
            &misses,
        );
        met_and_missed(
            r#"{ word = "none-found", stopped_by = { setting = "path_depth", value = 5 } }"#,
            "stopped_by",
            &[setting("path_depth", 5)],
            &loud(),
        );
        let edge = |edge, missing_bound| {
            none_found(
                StoppedBy::RangeEdge {
                    edge,
                    missing_bound,
                },
                Vec::new(),
            )
        };
        let mut misses = vec![(edge(Edge::Upper, Side::Above), &["Upper"][..])];
        misses.extend(loud());
        met_and_missed(
            r#"{ word = "none-found", stopped_by = { range_edge = "lower", missing_bound = "below" } }"#,
            "stopped_by",
            &[edge(Edge::Lower, Side::Below)],
            &misses,
        );
        let mut misses = vec![(edge(Edge::Lower, Side::Below), &["Lower"][..])];
        misses.extend(loud());
        met_and_missed(
            r#"{ word = "none-found", stopped_by = "no-candidates" }"#,
            "stopped_by",
            &[none_found(StoppedBy::NoCandidates, Vec::new())],
            &misses,
        );
    }

    /// `tie` is met by the constraints a stop ties as a set, each below
    /// the owner.
    #[test]
    fn tie_is_met_by_the_tied_constraints_as_a_set() {
        let tied = vec![name("a"), PathStep::Constraint(1)];
        met_and_missed(
            r#"{ word = "none-found", tie = ["Asm.a/constraint[1]"] }"#,
            "tie",
            &[none_found(StoppedBy::NoCandidates, vec![tied])],
            &[(
                none_found(StoppedBy::NoCandidates, Vec::new()),
                &["Asm.a/constraint[1]"],
            )],
        );
    }

    fn presence_undetermined(cause: Vec<Vec<PathStep>>) -> DecisionAnswer {
        DecisionAnswer::NotDecided(ReasonAnswer::PresenceUndetermined {
            guard: members(&["on"]),
            class: Class::Other,
            cause,
        })
    }

    /// `cause` on "presence undetermined" is met where the row's path is
    /// one of the places the guard's cause starts at: below the owner, or,
    /// outside it, below the owner's writer.
    #[test]
    fn cause_is_met_by_one_of_the_places_the_guard_s_cause_starts_at() {
        met_and_missed(
            r#"{ word = "presence-undetermined", cause = "Asm.flag" }"#,
            "cause",
            &[
                presence_undetermined(vec![members(&["flag"])]),
                presence_undetermined(vec![members(&["other"]), members(&["flag"])]),
            ],
            &[(
                presence_undetermined(vec![members(&["other"])]),
                &["Asm.flag", "Asm.other"],
            )],
        );
        let row = r#"{ word = "presence-undetermined", cause = "Asm.flag" }"#;
        assert_eq!(
            missed_at(
                "Asm.a.x",
                row,
                &presence_undetermined(vec![members(&["flag"])])
            ),
            None,
            "a place outside the owner `Asm.a` is typed below its writer `Asm`"
        );
    }

    /// `settled_by` is met by what settled the value: pinned; an
    /// objective by its rank and, where the row names one, a line of that
    /// rank; the default and, where the row names it, its stretch's ends.
    #[test]
    fn settled_by_is_met_by_what_settled_the_value() {
        let objective = |rank, lines: &[&str]| {
            decided(
                SettledBy::Objective {
                    rank,
                    lines: lines.iter().map(|text| line(below(&[]), text)).collect(),
                },
                Vec::new(),
            )
        };
        let default = |low: f64, high: f64| {
            decided(
                SettledBy::Default {
                    stretch: Box::new(Stretch {
                        low: mm(low),
                        high: mm(high),
                    }),
                },
                Vec::new(),
            )
        };
        met_and_missed(
            r#"{ word = "decided", settled_by = { by = "pinned" } }"#,
            "settled_by",
            &[decided(SettledBy::Pinned, Vec::new())],
            &[(objective(0, &["minimize len"]), &["pinned", "Objective"])],
        );
        met_and_missed(
            r#"{ word = "decided", settled_by = { by = "objective", rank = 0, line = "minimize len" } }"#,
            "settled_by",
            &[
                objective(0, &["minimize len"]),
                objective(0, &["maximize h", "minimize len"]),
            ],
            &[
                (objective(1, &["minimize len"]), &["minimize len"]),
                (
                    objective(0, &["maximize h"]),
                    &["minimize len", "maximize h"],
                ),
                (decided(SettledBy::Pinned, Vec::new()), &["Pinned"]),
            ],
        );
        met_and_missed(
            r#"{ word = "decided", settled_by = { by = "objective", rank = 1 } }"#,
            "settled_by",
            &[objective(1, &["maximize h"])],
            &[(objective(0, &["maximize h"]), &["rank"])],
        );
        met_and_missed(
            r#"{ word = "decided", settled_by = { by = "default", stretch = { low = "1 mm", high = "3 mm" } } }"#,
            "settled_by",
            &[default(1.0, 3.0)],
            &[
                (default(1.0, 4.0), &["3 mm"]),
                (decided(SettledBy::Pinned, Vec::new()), &["Pinned"]),
            ],
        );
        met_and_missed(
            r#"{ word = "decided", settled_by = { by = "default" } }"#,
            "settled_by",
            &[default(1.0, 4.0)],
            &[(decided(SettledBy::Pinned, Vec::new()), &["Pinned"])],
        );
    }

    /// Under the halving closeness an end of a default's stretch within
    /// twice the stated tolerance of the row's number meets it, as the end
    /// of `t != 5mm` found at 5.001953125 mm meets 5 mm; three tolerances
    /// off misses, and compared exactly any miss is one (leaf η #11843).
    #[test]
    fn a_stretchs_ends_are_compared_within_twice_the_stated_tolerance() {
        let decision = r#"{ word = "decided", settled_by = { by = "default", stretch = { low = "5 mm", high = "12 mm" } } }"#;
        let tolerance =
            reify_eval_solve::stated_tolerance(&mm(5.0)).expect("a length has a stated tolerance");
        let with_low = |low: f64| {
            decided(
                SettledBy::Default {
                    stretch: Box::new(Stretch {
                        low: Value::length(0.005 + low),
                        high: mm(12.0),
                    }),
                },
                Vec::new(),
            )
        };
        let carried = carried_at("Asm.x", decision);
        let owner = owner_of("Asm.x");
        let halved = |answered: &DecisionAnswer| {
            carried_mismatch(&owner, &carried, answered, Closeness::WithinStatedTolerance)
        };
        assert_eq!(halved(&with_low(1.953_125e-6)), None);
        assert_eq!(halved(&with_low(1.9 * tolerance)), None);
        assert!(halved(&with_low(3.0 * tolerance)).is_some());
        assert!(
            carried_mismatch(&owner, &carried, &with_low(1.5 * tolerance), Closeness::Exact)
                .is_some()
        );
    }

    /// `notes` is met by the decided value's notes as a list of kinds;
    /// `[]` by no note alone.
    #[test]
    fn notes_are_met_by_the_same_kinds_and_an_empty_list_by_no_note() {
        met_and_missed(
            r#"{ word = "decided", notes = [{ kind = "strict-bound" }] }"#,
            "notes",
            &[decided(SettledBy::Pinned, vec![Note::StrictBound])],
            &[(decided(SettledBy::Pinned, Vec::new()), &["StrictBound"])],
        );
        met_and_missed(
            r#"{ word = "decided", notes = [] }"#,
            "notes",
            &[decided(SettledBy::Pinned, Vec::new())],
            &[(
                decided(SettledBy::Pinned, vec![Note::StrictBound]),
                &["StrictBound"],
            )],
        );
    }

    fn conflict(rank: usize, objectives: Vec<ObjectiveLine>) -> DecisionAnswer {
        DecisionAnswer::NotDecided(ReasonAnswer::ObjectivesConflict { rank, objectives })
    }

    /// `conflict` is met by the rank and the objectives as a set, each by
    /// its writer's path, as ranks_check renders a writer, and its line.
    #[test]
    fn conflict_is_met_by_the_rank_and_the_objectives_as_a_set() {
        let len = || line(below(&["a"]), "minimize len");
        let h = || line(below(&["p"]), "maximize h");
        met_and_missed(
            r#"{ word = "objectives-conflict", conflict = { rank = 0, objectives = [{ writer = "Asm.a", line = "minimize len" }, { writer = "Asm.p", line = "maximize h" }] } }"#,
            "conflict",
            &[conflict(0, vec![len(), h()]), conflict(0, vec![h(), len()])],
            &[
                (conflict(1, vec![len(), h()]), &["rank"]),
                (
                    conflict(0, vec![len(), line(below(&["q"]), "maximize h")]),
                    &["Asm.p", "Asm.q"],
                ),
                (
                    conflict(0, vec![len(), h(), line(below(&[]), "minimize w")]),
                    &["minimize w"],
                ),
            ],
        );
        let writer = r#"{ word = "objectives-conflict", conflict = { rank = 0, objectives = [{ writer = "Asm", line = "minimize w" }, { writer = "Asm.a", line = "maximize h" }] } }"#;
        let answered = conflict(
            0,
            vec![
                line(Writer::OwnersWriter, "minimize w"),
                line(below(&[]), "maximize h"),
            ],
        );
        assert_eq!(
            missed_at("Asm.a.x", writer, &answered),
            None,
            "the owner's writer of `Asm.a` is `Asm`, and the owner itself `Asm.a`"
        );
    }

    fn undetermined(rank: usize, text: Option<&str>, cause: Vec<Vec<PathStep>>) -> DecisionAnswer {
        DecisionAnswer::NotDecided(ReasonAnswer::ObjectiveUndetermined {
            rank,
            objective: line(below(&[]), "minimize t * load"),
            term: 0,
            text: text.map(Arc::from),
            cause,
        })
    }

    /// `undetermined_term` is met by the rank, the term's text and one of
    /// the places its cause starts at; a term with no text of its own
    /// misses it, saying so.
    #[test]
    fn undetermined_term_is_met_by_the_rank_the_text_and_a_place_of_its_cause() {
        let load = || vec![members(&["load"])];
        met_and_missed(
            r#"{ word = "objective-undetermined", undetermined_term = { rank = 0, term = "t * load", cause = "Asm.load" } }"#,
            "undetermined_term",
            &[undetermined(0, Some("t * load"), load())],
            &[
                (undetermined(1, Some("t * load"), load()), &["rank"]),
                (undetermined(0, Some("t"), load()), &["t * load"]),
                (undetermined(0, None, load()), &["no text of its own"]),
                (
                    undetermined(0, Some("t * load"), vec![members(&["t"])]),
                    &["Asm.load", "Asm.t"],
                ),
            ],
        );
    }

    /// A key is compared only against the reason of its own word: a row
    /// allowing two words is met by the other word whatever the key pins.
    #[test]
    fn a_key_is_compared_only_against_an_answer_of_its_own_word() {
        let row = r#"{ word = ["no-value-fits", "decided"], named = ["Asm/constraint[0]"] }"#;
        assert_eq!(missed(row, &decided(SettledBy::Pinned, Vec::new())), None);
        assert!(missed(row, &no_value_fits(&[1])).is_some());
    }
}
