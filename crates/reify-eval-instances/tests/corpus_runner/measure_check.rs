//! Whether a `measure` row is met (PRD solve-on-the-core 5.6; shared rule
//! 9: the leaf that builds an answer writes its comparison; leaf ε₁
//! #11838). A measure is no answer at its row's path, the verdict is, so
//! the row is compared, as a `gap` row is, against what the host answers
//! beside the paths (`Host::measure`).
//!
//! `measure = "none"` is met by a constraint that is no combination of
//! numeric comparisons, and missed at a path that gives no constraint's
//! verdict (`MeasureAnswer::NoVerdict`), so a row written at a cell's or an
//! instance's path is caught; `measure = { differences = [...] }` by a measure
//! with as many comparisons, each comparison's difference, its left side
//! less its right, compared in SI by the value matcher, in written order.
//! A path the host refuses is a miss naming the refusal.

use reify_core::InstancePath;
use reify_eval_instances::{DemandError, MeasureAnswer};

use crate::relation_forms::Measure;
use crate::value_match::value_mismatch;

/// How the host's `answered` measure of the constraint at `path` misses
/// the `measure` row `expected`; none where it meets it.
pub fn measure_mismatch(
    path: &InstancePath,
    expected: &Measure,
    answered: &Result<MeasureAnswer, DemandError>,
) -> Option<String> {
    let answer = match answered {
        Ok(answer) => answer,
        Err(refused) => {
            return Some(format!(
                "the host refuses the measure of `{path}`: {refused:?}"
            ));
        }
    };
    match (expected, answer) {
        (Measure::None, MeasureAnswer::None) => None,
        (Measure::Differences(expected), MeasureAnswer::Measure { differences, .. })
            if expected.len() == differences.len() =>
        {
            let missed: Vec<String> = expected
                .iter()
                .zip(differences)
                .enumerate()
                .filter_map(|(at, (expected, answered))| {
                    value_mismatch(expected, answered).map(|why| format!("comparison {at}: {why}"))
                })
                .collect();
            (!missed.is_empty()).then(|| {
                format!(
                    "the measure of `{path}` misses its differences: {}",
                    missed.join("; ")
                )
            })
        }
        _ => Some(format!(
            "expected the measure of `{path}` to be {expected:?}, answered {answer:?}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use reify_core::{InstancePath, PathName, PathStep};
    use reify_eval_instances::{DemandError, ImpliedState, MeasureAnswer};
    use reify_ir::Value;

    use super::measure_mismatch;
    use crate::evaluate_step::evaluate_problems;
    use crate::expected_value::parse;
    use crate::relation_forms::Measure;
    use crate::row_placement::{BuiltGates, ReadyRun, runs_for};
    use crate::seeded::seeded;

    fn path(text: &str) -> InstancePath {
        InstancePath::from_str(text).expect("a test path parses")
    }

    fn differences(texts: &[&str]) -> Measure {
        Measure::Differences(
            texts
                .iter()
                .map(|text| parse(text).unwrap_or_else(|error| panic!("`{text}`: {error}")))
                .collect(),
        )
    }

    fn measured(millimetres: &[f64]) -> Result<MeasureAnswer, DemandError> {
        Ok(MeasureAnswer::Measure {
            differences: millimetres
                .iter()
                .map(|mm| Value::length(mm / 1000.0))
                .collect(),
            implies: ImpliedState::Satisfied,
        })
    }

    #[test]
    fn a_none_row_is_met_by_none_and_missed_by_a_measure() {
        let at = path("M/constraint[1]");
        assert_eq!(
            measure_mismatch(&at, &Measure::None, &Ok(MeasureAnswer::None)),
            None
        );
        assert!(measure_mismatch(&at, &Measure::None, &measured(&[2.0])).is_some());
    }

    #[test]
    fn a_none_row_at_a_path_that_gives_no_constraints_verdict_is_a_miss() {
        let at = path("M.x");
        let found = measure_mismatch(&at, &Measure::None, &Ok(MeasureAnswer::NoVerdict))
            .expect("a `none` row at a cell's path misses");
        assert!(
            found.contains("NoVerdict"),
            "names what was answered: {found}"
        );
    }

    #[test]
    fn a_differences_row_is_met_by_those_differences_in_that_order() {
        let at = path("M/constraint[0]");
        let expected = differences(&["2 mm", "-4 mm"]);
        assert_eq!(
            measure_mismatch(&at, &expected, &measured(&[2.0, -4.0])),
            None
        );
        for (answered, what) in [
            (measured(&[-4.0, 2.0]), "another order"),
            (measured(&[2.0]), "fewer comparisons"),
            (measured(&[2.0, -4.0, 1.0]), "more comparisons"),
            (measured(&[2.0, -5.0]), "another value"),
            (Ok(MeasureAnswer::None), "none"),
            (Ok(MeasureAnswer::Absent), "absent"),
        ] {
            assert!(
                measure_mismatch(&at, &expected, &answered).is_some(),
                "{what} misses the row: {answered:?}"
            );
        }
    }

    #[test]
    fn a_refused_path_is_a_miss_naming_the_refusal() {
        let at = path("M/constraint[0]");
        let refused = Err(DemandError::NoNodeAt {
            path: Box::new(at.clone()),
            step: Box::new(PathStep::Member(PathName::new("x").expect("a name"))),
        });
        let found =
            measure_mismatch(&at, &Measure::None, &refused).expect("a refused path misses the row");
        assert!(found.contains("NoNodeAt"), "names the refusal: {found}");
    }

    /// An entry needing `measure` whose rows the host's measures meet gives
    /// no problem when it is evaluated.
    #[test]
    fn an_entry_of_measure_rows_answered_as_expected_gives_no_problem() {
        let expectations = r#"tests = "seeded"
rule = "seeded"
provenance = "PRD 12.1 rule 10"
needs = ["instance", "constraint", "measure"]
answer_basis = "seeded"

[[expect]]
path = "M/constraint[0]"
measure = { differences = ["2 mm", "-4 mm"] }

[[expect]]
path = "M/constraint[1]"
measure = "none"

[[expect]]
path = "M/constraint[0]"
verdict = "satisfied"
"#;
        let source = "enum Mode { A, B }\nstructure def M { param x : Length = 5mm  param mode : \
                      Mode = Mode.A  constraint x >= 3mm and x <= 9mm  constraint mode == \
                      Mode.A }\n";
        let entry = seeded("seeded-measure-rows", expectations, source);
        let runs = runs_for(&entry.record.needs, &entry.record.candidate_roots());
        assert_eq!(runs.len(), 1, "one run: {runs:?}");
        let problems: Vec<String> = evaluate_problems(
            &entry,
            ReadyRun {
                run: runs[0],
                built_gates: BuiltGates::default(),
            },
        )
        .iter()
        .map(ToString::to_string)
        .collect();
        assert!(problems.is_empty(), "unexpected problems: {problems:#?}");
    }
}
