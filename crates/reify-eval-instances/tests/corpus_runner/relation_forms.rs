//! The forms of an `[[expect]]` row that pin what a solve reads from an
//! instance's `problem`, and their neighbours
//! (docs/prds/solve-on-the-core.md sections 5.3, 5.4, 5.6 and 5.11): which
//! constraints count for an unknown, what ties unknowns, where a gap
//! starts and what can affect a place, an instance's groups, a verdict's
//! measure, the report for a loop, what `check` says of a root, how two
//! answers stand to each other, what a solve over a result that is not
//! deterministic owes, and the unknowns an instance's `problem` lists. Each
//! holds only what a catalogue row needs.

use reify_core::InstancePath;
use serde::Deserialize;

use crate::decision_form::DecisionWord;

use crate::expected_value::ExpectedValue;

/// On an unknown's path: the constraints that count for it, and those
/// that do not.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    #[serde(deserialize_with = "crate::path_text::paths")]
    pub constraints: Vec<InstancePath>,
    #[serde(default, deserialize_with = "crate::path_text::paths")]
    pub not: Vec<InstancePath>,
}

/// The unknowns tied with the row's, and what ties them.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ties {
    #[serde(deserialize_with = "crate::path_text::paths")]
    pub unknowns: Vec<InstancePath>,
    #[serde(deserialize_with = "crate::path_text::paths")]
    pub by: Vec<InstancePath>,
}

/// The unknowns an instance's `problem` lists: a claimed unknown is listed
/// by its writer's and not by its leaf's.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProblemUnknowns {
    #[serde(deserialize_with = "crate::path_text::paths")]
    pub unknowns: Vec<InstancePath>,
}

/// On a constraint: the places where its gap can start.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gap {
    #[serde(deserialize_with = "crate::path_text::paths")]
    pub starts_at: Vec<InstancePath>,
}

/// A verdict's measure: each comparison's difference of sides, or none
/// where the constraint is no combination of numeric comparisons.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "toml::Value")]
pub enum Measure {
    Differences(Vec<ExpectedValue>),
    None,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Differences {
    differences: Vec<ExpectedValue>,
}

impl TryFrom<toml::Value> for Measure {
    type Error = String;

    fn try_from(written: toml::Value) -> Result<Self, String> {
        match written {
            toml::Value::String(text) if text == "none" => Ok(Measure::None),
            toml::Value::Table(table) => toml::Value::Table(table)
                .try_into::<Differences>()
                .map(|measure| Measure::Differences(measure.differences))
                .map_err(|error| format!("`measure`: {error}")),
            other => Err(format!(
                "`measure` is `{{ differences = [...] }}` or \"none\", got `{other}`"
            )),
        }
    }
}

/// The report for a loop: the solves on it, the reads that close it, and
/// where to write the `auto`s that decide it in one place.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    #[serde(deserialize_with = "crate::path_text::paths")]
    pub solves: Vec<InstancePath>,
    /// Each read's source text.
    pub closing_reads: Vec<String>,
    #[serde(deserialize_with = "crate::path_text::paths")]
    pub auto_at: Vec<InstancePath>,
}

/// What `check` says of a root.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Check {
    Fails,
    Passes,
    PassesWithPartialFlag,
}

/// The row's answer differs from the answer at `path` by more than
/// `by_more_than`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiffersFrom {
    #[serde(deserialize_with = "crate::path_text::path")]
    pub path: InstancePath,
    pub by_more_than: ExpectedValue,
}

/// The row's answer is within `within` of the answer at `path`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NearPath {
    #[serde(deserialize_with = "crate::path_text::path")]
    pub path: InstancePath,
    pub within: ExpectedValue,
}

/// `not_failed = {}`: the answer is not a failure.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotFailed {}

/// A real value compared, with the searches, within `times` the tolerance
/// the search states for the unknown at `of`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tolerance {
    #[serde(deserialize_with = "crate::path_text::path")]
    pub of: InstancePath,
    pub times: f64,
}

/// What a solve over a result that is not deterministic owes, on one side
/// of the edge where inputs within their declared tolerance disagree on
/// whether the problem is feasible (docs/solve-specification.md Part 3,
/// C5): away from it, an agreement between runs; at it, the decisions any
/// one run may answer. Written `{ away_from_edge = ... }` or
/// `{ at_edge = [...] }`, one side per row.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "RawDuty")]
pub enum Duty {
    AwayFromEdge(Agreement),
    AtEdge(Vec<DecisionWord>),
}

/// How the values of two runs away from the edge stand to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Agreement {
    AgreeWithinDeclaredTolerance,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDuty {
    away_from_edge: Option<Agreement>,
    at_edge: Option<Vec<DecisionWord>>,
}

impl TryFrom<RawDuty> for Duty {
    type Error = String;

    fn try_from(raw: RawDuty) -> Result<Self, String> {
        match (raw.away_from_edge, raw.at_edge) {
            (Some(agreement), None) => Ok(Duty::AwayFromEdge(agreement)),
            (None, Some(words)) if !words.is_empty() => Ok(Duty::AtEdge(words)),
            _ => Err(
                "a `duty` names one side of the edge, `away_from_edge` or `at_edge`, with \
                 what is owed there"
                    .to_string(),
            ),
        }
    }
}
