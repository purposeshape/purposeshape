//! Every entry is loaded on a host whose core evaluates the test solver of
//! decision D8, in the core's debug mode, its table of member kinds naming
//! that solver at `solves`, with the entry's `[candidates]` for the solver to
//! try, or none.
//!
//! A candidate is written in the catalogue's notation and tried as the
//! evaluator's value: a number with a unit as its SI scalar, through the
//! unit table value_match.rs compares with; a unitless integral number as
//! an integer, any other unitless number as a real; a bool as a bool.
//! Nothing else can be tried, a text included, and an entry giving it is a
//! problem.

use reify_core::DefinitionName;
use reify_eval_instances::{Host, Loaded, MemberKinds, Settings, TestCandidates};
use reify_eval_source::DefinitionList;
use reify_ir::Value;

use crate::corpus_tree::{LoadedEntry, Problem};
use crate::expected_value::ExpectedValue;
use crate::value_match::in_si;

/// The id text of the test solver's solve kind, whose body runs a host
/// counts.
pub const SOLVE_KIND: &str = "instances.test.solve";

/// A fresh host whose core evaluates the test solver, in the core's debug
/// mode, and the table of member kinds this crate builds with its solve the
/// test solver.
pub fn solving_host_and_kinds() -> (Host, MemberKinds) {
    (
        Host::debugging_with_test_solver(),
        MemberKinds::built().with_test_solver(),
    )
}

/// The program of `definitions` loaded on `host`, with `candidates` for
/// the test solver to try where there are any.
pub fn load(
    host: &mut Host,
    definitions: &DefinitionList,
    member_kinds: &MemberKinds,
    roots: &[DefinitionName],
    settings: &Settings,
    candidates: Option<&TestCandidates>,
) -> Loaded {
    match candidates {
        None => host.load(definitions, member_kinds, roots, settings),
        Some(candidates) => {
            host.load_solving(definitions, member_kinds, roots, settings, candidates)
        }
    }
}

/// The candidates `entry` gives the test solver, none where it gives
/// none; or the problem, naming the entry, that keeps them from being
/// tried.
pub fn entry_candidates(entry: &LoadedEntry) -> Result<Option<TestCandidates>, Problem> {
    let Some(given) = &entry.record.candidates else {
        return Ok(None);
    };
    let lists = given
        .unknown
        .iter()
        .map(|list| {
            let values = list
                .values
                .iter()
                .map(tried_value)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|why| {
                    Problem::new(&entry.id, format!("a candidate of `{}` {why}", list.path))
                })?;
            Ok((list.path.clone(), values))
        })
        .collect::<Result<Vec<_>, Problem>>()?;
    TestCandidates::new(lists).map(Some).map_err(|refusal| {
        Problem::new(
            &entry.id,
            format!("the test solver refuses the candidates: {refusal:?}"),
        )
    })
}

/// The value the test solver tries for `candidate`, or why it cannot be
/// tried.
fn tried_value(candidate: &ExpectedValue) -> Result<Value, String> {
    match candidate {
        ExpectedValue::Bool(value) => Ok(Value::Bool(*value)),
        ExpectedValue::Number {
            magnitude,
            unit: Some(unit),
        } => in_si(unit)
            .map(|(factor, dimension)| Value::Scalar {
                si_value: magnitude * factor,
                dimension,
            })
            .ok_or_else(|| format!("names the unit `{unit}`, which the unit table lacks")),
        ExpectedValue::Number {
            magnitude,
            unit: None,
        } => Ok(integral(*magnitude).map_or(Value::Real(*magnitude), Value::Int)),
        ExpectedValue::Text(text) => Err(format!(
            "is the text `\"{text}\"`, which the test solver cannot try"
        )),
        other => Err(format!("is {other:?}, which the test solver cannot try")),
    }
}

/// `magnitude` as an integer, where it is one.
fn integral(magnitude: f64) -> Option<i64> {
    let in_range = (i64::MIN as f64..=i64::MAX as f64).contains(&magnitude);
    (magnitude.fract() == 0.0 && in_range).then_some(magnitude as i64)
}

#[cfg(test)]
mod tests {
    use reify_core::DimensionVector;
    use reify_ir::Value;

    use super::tried_value;
    use crate::expected_value::parse;

    fn tried(text: &str) -> Result<Value, String> {
        tried_value(&parse(text).unwrap_or_else(|error| panic!("`{text}` parses: {error}")))
    }

    #[test]
    fn a_candidate_is_tried_as_the_value_the_evaluator_gives() {
        assert_eq!(
            tried("20mm"),
            Ok(Value::Scalar {
                si_value: 0.02,
                dimension: DimensionVector::LENGTH,
            })
        );
        assert_eq!(tried("3"), Ok(Value::Int(3)));
        assert_eq!(tried("2.5"), Ok(Value::Real(2.5)));
        assert_eq!(tried("true"), Ok(Value::Bool(true)));
    }

    #[test]
    fn a_candidate_that_cannot_be_tried_says_why() {
        assert!(tried("undefined").is_err());
        assert!(tried("[1, 2]").is_err());
        assert!(tried("3 zorks").is_err());
    }

    #[test]
    fn a_text_candidate_cannot_be_tried_and_says_why() {
        match tried("\"acme\"") {
            Ok(value) => panic!("a text candidate must not be tried, yet it read as {value:?}"),
            Err(why) => assert!(
                why.contains("`\"acme\"`") && why.contains("text"),
                "the refusal must name the text and say it is one: {why}"
            ),
        }
    }
}
