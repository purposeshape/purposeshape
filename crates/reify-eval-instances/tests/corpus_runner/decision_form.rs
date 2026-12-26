//! An unknown's decision and what it carries, as an `[[expect]]` row pins
//! it (docs/prds/solve-on-the-core.md sections 5.8 and 5.11):
//! `decision = { word = ..., ... }`, an inline table with closed keys.
//!
//! `word` is one decision word, or a list of them meaning any of them. A
//! `decided` decision may pin its value by exactly one value part: `value`,
//! `one_of`, `range` or `near`. What a decision carries is pinned by keys
//! each of which belongs to one word: `notes` and `settled_by` (what
//! settled the value: pinned, an objective's rank and line, or the default
//! and its stretch) to `decided`; `named` and `inner`
//! to `no-value-fits`; `shown` (exactly two values) or `shown_from` (the
//! set two are shown from) to `not-unique`; `stopped_by` and `tie` to
//! `none-found`; `cause` to `presence-undetermined`; `conflict` (the rank
//! and the objectives that conflict) to `objectives-conflict`;
//! `undetermined_term` (the rank, the term and what leaves it undetermined)
//! to `objective-undetermined`. The two last words are the reasons on an
//! unknown a written objective leaves open (decision D16), which leaf ζ
//! compares.
//!
//! The amendment of 2026-12-15 retired `terms`, for which `settled_by`
//! stands, and `warnings`: no decision carries a warning (section 5.8). A
//! decision writing either is refused naming the key, what it held and
//! what stands for it (`RETIRED_KEYS`).

use std::fmt;

use reify_core::InstancePath;
use serde::Deserialize;
use serde::de::Error as _;

use crate::expected_value::ExpectedValue;
use crate::objective_forms::ObjectiveLine;
use crate::solve_settings::{self, PATH_DEPTH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DecisionWord {
    Decided,
    NoValueFits,
    NotUnique,
    NoneFound,
    PresenceUndetermined,
    ObjectivesConflict,
    ObjectiveUndetermined,
}

impl DecisionWord {
    /// Whether the word is a reason a written objective leaves an unknown
    /// open (decision D16).
    pub fn is_an_objective_reason(self) -> bool {
        matches!(
            self,
            DecisionWord::ObjectivesConflict | DecisionWord::ObjectiveUndetermined
        )
    }
}

impl fmt::Display for DecisionWord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DecisionWord::Decided => "decided",
            DecisionWord::NoValueFits => "no-value-fits",
            DecisionWord::NotUnique => "not-unique",
            DecisionWord::NoneFound => "none-found",
            DecisionWord::PresenceUndetermined => "presence-undetermined",
            DecisionWord::ObjectivesConflict => "objectives-conflict",
            DecisionWord::ObjectiveUndetermined => "objective-undetermined",
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    /// The words any of which meets the row.
    pub words: Vec<DecisionWord>,
    pub value: Option<ValuePart>,
    pub carried: Carried,
}

impl Decision {
    /// Whether the row pins "none found" and nothing else.
    pub fn is_none_found(&self) -> bool {
        self.words == [DecisionWord::NoneFound]
    }

    /// The keys of what the decision carries that the row pins.
    pub fn carried_keys(&self) -> Vec<&'static str> {
        self.carried.keys()
    }

    /// The words of the row that are reasons a written objective leaves an
    /// unknown open, which leaf ζ compares.
    pub fn objective_reasons(&self) -> Vec<DecisionWord> {
        self.words
            .iter()
            .copied()
            .filter(|word| word.is_an_objective_reason())
            .collect()
    }

    /// Whether what stopped the search is a setting or the range setting's
    /// edge.
    pub fn names_a_setting(&self) -> bool {
        matches!(
            self.carried.stopped_by,
            Some(StoppedBy::Setting { .. } | StoppedBy::RangeEdge { .. })
        )
    }

    /// Whether the decision pins a number: its value part (a `value` or
    /// `one_of` holding one, or any `range` or `near`), or what it carries
    /// (a `shown` or `shown_from` value holding one, or the stretch of a
    /// default; leaf η #11843), so that each is compared as the run
    /// compares numbers.
    pub fn pins_a_number(&self) -> bool {
        let value = match &self.value {
            None => false,
            Some(ValuePart::Value(value)) => value.holds_a_number(),
            Some(ValuePart::OneOf(values)) => values.iter().any(ExpectedValue::holds_a_number),
            Some(ValuePart::Range(_) | ValuePart::Near(_)) => true,
        };
        let shown = match &self.carried.shown {
            Some(Shown::Two(values) | Shown::From(values)) => {
                values.iter().any(ExpectedValue::holds_a_number)
            }
            None => false,
        };
        let stretch = matches!(
            self.carried.settled_by,
            Some(SettledBy::Default { stretch: Some(_) })
        );
        value || shown || stretch
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ValuePart {
    Value(ExpectedValue),
    OneOf(Vec<ExpectedValue>),
    Range(Range),
    Near(Near),
}

/// A range with at most one bound on each side and at least one bound.
#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub lower: Option<Bound>,
    pub upper: Option<Bound>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bound {
    pub value: ExpectedValue,
    pub inclusive: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Near {
    pub value: ExpectedValue,
    pub within: ExpectedValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoteKind {
    StrictBound,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub kind: NoteKind,
}

/// What settled a decided value: it was pinned, an objective's rank (and
/// the line, where the row names it), or the default (and the stretch it
/// took the middle of, where it has one).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "RawSettledBy")]
pub enum SettledBy {
    Pinned,
    Objective { rank: u32, line: Option<String> },
    Default { stretch: Option<Stretch> },
}

/// The stretch of fitting values the default took the middle of.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stretch {
    pub low: ExpectedValue,
    pub high: ExpectedValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum SettledByCase {
    Pinned,
    Objective,
    Default,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSettledBy {
    by: SettledByCase,
    rank: Option<u32>,
    line: Option<String>,
    stretch: Option<Stretch>,
}

impl TryFrom<RawSettledBy> for SettledBy {
    type Error = String;

    fn try_from(raw: RawSettledBy) -> Result<Self, String> {
        let written: Vec<&str> = [
            raw.rank.is_some().then_some("rank"),
            raw.line.is_some().then_some("line"),
            raw.stretch.is_some().then_some("stretch"),
        ]
        .into_iter()
        .flatten()
        .collect();
        let allowed: &[&str] = match raw.by {
            SettledByCase::Pinned => &[],
            SettledByCase::Objective => &["rank", "line"],
            SettledByCase::Default => &["stretch"],
        };
        let case = match raw.by {
            SettledByCase::Pinned => "pinned",
            SettledByCase::Objective => "objective",
            SettledByCase::Default => "default",
        };
        if let Some(key) = written.iter().find(|key| !allowed.contains(key)) {
            return Err(format!(
                "`settled_by = {{ by = \"{case}\" }}` carries no `{key}`"
            ));
        }
        Ok(match raw.by {
            SettledByCase::Pinned => SettledBy::Pinned,
            SettledByCase::Objective => SettledBy::Objective {
                rank: raw.rank.ok_or_else(|| {
                    "`settled_by = { by = \"objective\" }` needs the `rank` that settled the \
                     value"
                        .to_string()
                })?,
                line: raw.line,
            },
            SettledByCase::Default => SettledBy::Default {
                stretch: raw.stretch,
            },
        })
    }
}

/// The rank at which written objectives conflict, and those objectives:
/// at least two, which no remaining candidate satisfies at once (PRD 5.8).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "RawConflict")]
pub struct Conflict {
    pub rank: u32,
    pub objectives: Vec<ObjectiveLine>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConflict {
    rank: u32,
    objectives: Vec<ObjectiveLine>,
}

impl TryFrom<RawConflict> for Conflict {
    type Error = String;

    fn try_from(raw: RawConflict) -> Result<Self, String> {
        if raw.objectives.len() < 2 {
            return Err(format!(
                "`conflict.objectives` names {} objective(s): a conflict is between at least \
                 two objectives that no remaining candidate satisfies at once",
                raw.objectives.len()
            ));
        }
        Ok(Conflict {
            rank: raw.rank,
            objectives: raw.objectives,
        })
    }
}

/// The rank whose term is undetermined, the term's source text, and what
/// leaves it undetermined.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UndeterminedTerm {
    pub rank: u32,
    pub term: String,
    #[serde(deserialize_with = "crate::path_text::path")]
    pub cause: InstancePath,
}

/// The inner solve a "no value fits" names, and its reason.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inner {
    #[serde(deserialize_with = "crate::path_text::path")]
    pub path: InstancePath,
    pub word: DecisionWord,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// The two candidates shown.
    Two(Vec<ExpectedValue>),
    /// A set two of which are shown, which two not pinned.
    From(Vec<ExpectedValue>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Edge {
    Lower,
    Upper,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MissingBound {
    Below,
    Above,
}

/// The setting a search that found none names: a solve setting, or the
/// instance layer's path depth, which can end a search too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum StopSetting {
    Solve(reify_eval_solve::Setting),
    PathDepth,
}

impl TryFrom<String> for StopSetting {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        if name == PATH_DEPTH {
            return Ok(StopSetting::PathDepth);
        }
        solve_settings::named(&name, &[PATH_DEPTH]).map(StopSetting::Solve)
    }
}

/// What stopped a search that found none.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(try_from = "toml::Value")]
pub enum StoppedBy {
    Setting {
        setting: StopSetting,
        value: u64,
    },
    RangeEdge {
        edge: Edge,
        missing_bound: MissingBound,
    },
    NoCandidates,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingStop {
    setting: StopSetting,
    value: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EdgeStop {
    range_edge: Edge,
    missing_bound: MissingBound,
}

impl TryFrom<toml::Value> for StoppedBy {
    type Error = String;

    fn try_from(written: toml::Value) -> Result<Self, String> {
        let table = match written {
            toml::Value::String(text) if text == "no-candidates" => {
                return Ok(StoppedBy::NoCandidates);
            }
            toml::Value::Table(table) => table,
            other => {
                return Err(format!(
                    "`stopped_by` is `{{ setting, value }}`, `{{ range_edge, missing_bound }}` \
                     or \"no-candidates\", got `{other}`"
                ));
            }
        };
        if table.contains_key("setting") {
            let stop: SettingStop = toml::Value::Table(table)
                .try_into()
                .map_err(|error| format!("`stopped_by`: {error}"))?;
            Ok(StoppedBy::Setting {
                setting: stop.setting,
                value: stop.value,
            })
        } else {
            let stop: EdgeStop = toml::Value::Table(table)
                .try_into()
                .map_err(|error| format!("`stopped_by`: {error}"))?;
            Ok(StoppedBy::RangeEdge {
                edge: stop.range_edge,
                missing_bound: stop.missing_bound,
            })
        }
    }
}

/// What a decision carries beyond its word, where the row pins it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Carried {
    pub notes: Option<Vec<Note>>,
    pub named: Option<Vec<InstancePath>>,
    pub inner: Option<Inner>,
    pub shown: Option<Shown>,
    pub stopped_by: Option<StoppedBy>,
    pub tie: Option<Vec<InstancePath>>,
    pub cause: Option<InstancePath>,
    pub settled_by: Option<SettledBy>,
    pub conflict: Option<Conflict>,
    pub undetermined_term: Option<UndeterminedTerm>,
}

impl Carried {
    /// Each key the row pins, with the one word that carries it.
    fn pinned(&self) -> Vec<(&'static str, DecisionWord)> {
        let shown = match self.shown {
            Some(Shown::Two(_)) => Some("shown"),
            Some(Shown::From(_)) => Some("shown_from"),
            None => None,
        };
        [
            (
                self.notes.is_some().then_some("notes"),
                DecisionWord::Decided,
            ),
            (
                self.named.is_some().then_some("named"),
                DecisionWord::NoValueFits,
            ),
            (
                self.inner.is_some().then_some("inner"),
                DecisionWord::NoValueFits,
            ),
            (shown, DecisionWord::NotUnique),
            (
                self.stopped_by.is_some().then_some("stopped_by"),
                DecisionWord::NoneFound,
            ),
            (self.tie.is_some().then_some("tie"), DecisionWord::NoneFound),
            (
                self.cause.is_some().then_some("cause"),
                DecisionWord::PresenceUndetermined,
            ),
            (
                self.settled_by.is_some().then_some("settled_by"),
                DecisionWord::Decided,
            ),
            (
                self.conflict.is_some().then_some("conflict"),
                DecisionWord::ObjectivesConflict,
            ),
            (
                self.undetermined_term
                    .is_some()
                    .then_some("undetermined_term"),
                DecisionWord::ObjectiveUndetermined,
            ),
        ]
        .into_iter()
        .filter_map(|(key, word)| key.map(|key| (key, word)))
        .collect()
    }

    fn keys(&self) -> Vec<&'static str> {
        self.pinned().into_iter().map(|(key, _)| key).collect()
    }
}

/// A decision as written: every key optional, so the rules are checked in
/// `TryFrom` and reported in words.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDecision {
    #[serde(deserialize_with = "one_or_list")]
    word: Vec<DecisionWord>,
    value: Option<ExpectedValue>,
    one_of: Option<Vec<ExpectedValue>>,
    range: Option<RawRange>,
    near: Option<Near>,
    notes: Option<Vec<Note>>,
    #[serde(default, deserialize_with = "crate::path_text::optional_paths")]
    named: Option<Vec<InstancePath>>,
    inner: Option<Inner>,
    shown: Option<Vec<ExpectedValue>>,
    shown_from: Option<Vec<ExpectedValue>>,
    stopped_by: Option<StoppedBy>,
    #[serde(default, deserialize_with = "crate::path_text::optional_paths")]
    tie: Option<Vec<InstancePath>>,
    #[serde(default, deserialize_with = "crate::path_text::optional_path")]
    cause: Option<InstancePath>,
    settled_by: Option<SettledBy>,
    conflict: Option<Conflict>,
    undetermined_term: Option<UndeterminedTerm>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRange {
    above: Option<ExpectedValue>,
    at_least: Option<ExpectedValue>,
    below: Option<ExpectedValue>,
    at_most: Option<ExpectedValue>,
}

/// `word = "decided"` or `word = ["decided", "none-found"]`.
fn one_or_list<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<DecisionWord>, D::Error> {
    let written = toml::Value::deserialize(deserializer)?;
    let words: Vec<DecisionWord> = match written {
        toml::Value::Array(_) => written.try_into(),
        one => one.try_into().map(|word| vec![word]),
    }
    .map_err(|error| D::Error::custom(format!("`word`: {error}")))?;
    if words.is_empty() {
        return Err(D::Error::custom("`word` lists no decision word"));
    }
    Ok(words)
}

/// The one bound of a side, where it has one.
fn side(
    sides: [(&str, Option<ExpectedValue>, bool); 2],
    which: &str,
) -> Result<Option<Bound>, String> {
    let written: Vec<(&str, ExpectedValue, bool)> = sides
        .into_iter()
        .filter_map(|(key, value, inclusive)| value.map(|value| (key, value, inclusive)))
        .collect();
    match <[_; 1]>::try_from(written) {
        Ok([(_, value, inclusive)]) => Ok(Some(Bound { value, inclusive })),
        Err(written) if written.is_empty() => Ok(None),
        Err(written) => {
            let keys: Vec<&str> = written.iter().map(|(key, ..)| *key).collect();
            Err(format!(
                "a range holds one {which} bound; it has `{}`",
                keys.join("`, `")
            ))
        }
    }
}

impl TryFrom<RawRange> for Range {
    type Error = String;

    fn try_from(raw: RawRange) -> Result<Self, String> {
        let lower = side(
            [
                ("above", raw.above, false),
                ("at_least", raw.at_least, true),
            ],
            "lower",
        )?;
        let upper = side(
            [("below", raw.below, false), ("at_most", raw.at_most, true)],
            "upper",
        )?;
        if lower.is_none() && upper.is_none() {
            return Err("a range holds no bound; it needs at least one".to_string());
        }
        Ok(Range { lower, upper })
    }
}

/// The keys of a decision the amendment of 2026-12-15 retired, each with
/// what stands for it now.
const RETIRED_KEYS: &[(&str, &str)] = &[
    (
        "terms",
        "write what settled the value as `settled_by` (`{ by = \"pinned\" }`, \
         `{ by = \"objective\", rank, line? }` or `{ by = \"default\", stretch? }`)",
    ),
    (
        "warnings",
        "nothing stands for it: no decision carries a warning \
         (docs/prds/solve-on-the-core.md section 5.8)",
    ),
];

/// Refuses a decision writing a retired key, naming the key, what it held
/// and what stands for it.
fn refuse_retired_keys(table: &toml::Table) -> Result<(), String> {
    match RETIRED_KEYS
        .iter()
        .find_map(|(key, instead)| table.get(*key).map(|held| (key, held, instead)))
    {
        Some((key, held, instead)) => Err(format!(
            "a decision's `{key}` (here `{held}`) was retired by the amendment of 2026-12-15 \
             (docs/prds/solve-on-the-core.md section 5.11): {instead}"
        )),
        None => Ok(()),
    }
}

impl<'de> Deserialize<'de> for Decision {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let table = toml::Table::deserialize(deserializer)?;
        refuse_retired_keys(&table).map_err(D::Error::custom)?;
        let raw: RawDecision = toml::Value::Table(table)
            .try_into()
            .map_err(D::Error::custom)?;
        Decision::try_from(raw).map_err(D::Error::custom)
    }
}

impl TryFrom<RawDecision> for Decision {
    type Error = String;

    fn try_from(raw: RawDecision) -> Result<Self, String> {
        let words = raw.word;
        if let Some(word) = words
            .iter()
            .enumerate()
            .find_map(|(at, word)| words[..at].contains(word).then_some(word))
        {
            return Err(format!("`word` lists `{word}` more than once"));
        }
        let range = raw.range.map(Range::try_from).transpose()?;
        let parts = [
            ("value", raw.value.map(ValuePart::Value)),
            ("one_of", raw.one_of.map(ValuePart::OneOf)),
            ("range", range.map(ValuePart::Range)),
            ("near", raw.near.map(ValuePart::Near)),
        ];
        let mut present: Vec<(&str, ValuePart)> = parts
            .into_iter()
            .filter_map(|(key, part)| part.map(|part| (key, part)))
            .collect();
        if present.len() > 1 {
            let keys: Vec<&str> = present.iter().map(|(key, _)| *key).collect();
            return Err(format!(
                "a decision holds at most one value part; it has `{}`",
                keys.join("`, `")
            ));
        }
        let value = present.pop();
        if let Some((key, _)) = &value
            && !words.contains(&DecisionWord::Decided)
        {
            return Err(format!(
                "a value part (`{key}`) belongs to the decision `decided`, which `word` does \
                 not name"
            ));
        }
        if matches!(&value, Some((_, ValuePart::OneOf(values))) if values.is_empty()) {
            return Err("`one_of` lists no value".to_string());
        }
        let shown = match (raw.shown, raw.shown_from) {
            (Some(_), Some(_)) => {
                return Err("a decision pins `shown` or `shown_from`, not both".to_string());
            }
            (Some(two), None) if two.len() != 2 => {
                return Err(format!(
                    "`shown` holds the two candidates shown; it has {}",
                    two.len()
                ));
            }
            (Some(two), None) => Some(Shown::Two(two)),
            (None, Some(set)) => Some(Shown::From(set)),
            (None, None) => None,
        };
        let carried = Carried {
            notes: raw.notes,
            named: raw.named,
            inner: raw.inner,
            shown,
            stopped_by: raw.stopped_by,
            tie: raw.tie,
            cause: raw.cause,
            settled_by: raw.settled_by,
            conflict: raw.conflict,
            undetermined_term: raw.undetermined_term,
        };
        if let Some((key, word)) = carried
            .pinned()
            .into_iter()
            .find(|(_, word)| !words.contains(word))
        {
            return Err(format!(
                "`{key}` is carried by the decision `{word}`, which `word` does not name"
            ));
        }
        Ok(Decision {
            words,
            value: value.map(|(_, part)| part),
            carried,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::Decision;

    #[derive(Deserialize)]
    struct Row {
        #[expect(dead_code, reason = "only whether the decision reads is asserted")]
        decision: Decision,
    }

    fn read(decision: &str) -> Result<(), String> {
        toml::from_str::<Row>(&format!("decision = {decision}"))
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn refused(case: &str, decision: &str, named: &str) {
        match read(decision) {
            Ok(()) => panic!("{case}: `{decision}` must be refused"),
            Err(error) => assert!(
                error.contains(named),
                "{case}: the refusal must name {named}, got: {error}"
            ),
        }
    }

    fn pins(decision: &str) -> bool {
        #[derive(Deserialize)]
        struct Pinning {
            decision: Decision,
        }
        toml::from_str::<Pinning>(&format!("decision = {decision}"))
            .unwrap_or_else(|error| panic!("`{decision}` reads: {error}"))
            .decision
            .pins_a_number()
    }

    /// A number a decision carries is pinned as its value is (leaf η
    /// #11843): the two values shown, a set two are shown from, and the
    /// stretch of a default; a rank's line and a bare word pin none.
    #[test]
    fn what_a_decision_carries_pins_a_number() {
        for decision in [
            r#"{ word = "decided", value = "8 mm" }"#,
            r#"{ word = "not-unique", shown = ["5.25 mm", "9.75 mm"] }"#,
            r#"{ word = "not-unique", shown_from = ["35 mm", "25 mm", "20 mm"] }"#,
            r#"{ word = "decided", settled_by = { by = "default", stretch = { low = "1 mm", high = "15 mm" } } }"#,
        ] {
            assert!(pins(decision), "{decision} pins a number");
        }
        for decision in [
            r#"{ word = "no-value-fits" }"#,
            r#"{ word = "decided", settled_by = { by = "objective", rank = 0, line = "minimize t" } }"#,
            r#"{ word = "decided", settled_by = { by = "default" } }"#,
        ] {
            assert!(!pins(decision), "{decision} pins no number");
        }
    }

    #[test]
    fn a_decided_value_part_is_exactly_one_of_four() {
        for decision in [
            r#"{ word = "decided" }"#,
            r#"{ word = "decided", value = "3 mm" }"#,
            r#"{ word = "decided", one_of = ["1", "2"] }"#,
            r#"{ word = "decided", range = { above = "1 mm" } }"#,
            r#"{ word = "decided", near = { value = "3.06", within = "0.000001" } }"#,
        ] {
            if let Err(error) = read(decision) {
                panic!("`{decision}` must read: {error}");
            }
        }
        refused(
            "two value parts",
            r#"{ word = "decided", value = "3 mm", near = { value = "3 mm", within = "1 mm" } }"#,
            "`value`, `near`",
        );
        refused(
            "a value part beside a word that is not decided",
            r#"{ word = "none-found", value = "3 mm" }"#,
            "`value`",
        );
    }

    #[test]
    fn what_settled_a_value_and_the_two_reasons_of_an_objective_read() {
        for decision in [
            r#"{ word = "decided", settled_by = { by = "pinned" } }"#,
            r#"{ word = "decided", value = "3 mm", settled_by = { by = "objective", rank = 0, line = "minimize self.m.leaf.mass" } }"#,
            r#"{ word = "decided", value = "3 mm", settled_by = { by = "objective", rank = 1 } }"#,
            r#"{ word = "decided", settled_by = { by = "default", stretch = { low = "3 mm", high = "9 mm" } } }"#,
            r#"{ word = "decided", settled_by = { by = "default" } }"#,
            r#"{ word = "objectives-conflict" }"#,
            r#"{ word = "objectives-conflict", conflict = { rank = 0, objectives = [{ writer = "AsmBPBare.a", line = "minimize len" }, { writer = "AsmBPBare.p", line = "maximize h" }] } }"#,
            r#"{ word = "objective-undetermined", undetermined_term = { rank = 0, term = "self.rate * len", cause = "Asm.rate" } }"#,
        ] {
            if let Err(error) = read(decision) {
                panic!("`{decision}` must read: {error}");
            }
        }
    }

    #[test]
    fn what_settled_a_value_and_the_reasons_are_refused_where_they_do_not_belong() {
        for (case, decision, named) in [
            (
                "`settled_by` beside `none-found`",
                r#"{ word = "none-found", settled_by = { by = "pinned" } }"#,
                &["`settled_by`", "`decided`"][..],
            ),
            (
                "`conflict` beside `decided`",
                r#"{ word = "decided", conflict = { rank = 0, objectives = [{ writer = "Asm.a", line = "minimize len" }, { writer = "Asm.p", line = "maximize h" }] } }"#,
                &["`conflict`", "`objectives-conflict`"],
            ),
            (
                "`undetermined_term` beside `objectives-conflict`",
                r#"{ word = "objectives-conflict", undetermined_term = { rank = 0, term = "len", cause = "Asm.rate" } }"#,
                &["`undetermined_term`", "`objective-undetermined`"],
            ),
            (
                "an objective that settled a value, with no rank",
                r#"{ word = "decided", settled_by = { by = "objective" } }"#,
                &["rank"],
            ),
            (
                "an unknown case of what settled a value",
                r#"{ word = "decided", settled_by = { by = "inherited" } }"#,
                &["inherited"],
            ),
            (
                "a conflict naming no objective",
                r#"{ word = "objectives-conflict", conflict = { rank = 0, objectives = [] } }"#,
                &["`conflict.objectives`", "two"],
            ),
            (
                "a conflict naming one objective",
                r#"{ word = "objectives-conflict", conflict = { rank = 0, objectives = [{ writer = "Asm.a", line = "minimize len" }] } }"#,
                &["`conflict.objectives`", "two"],
            ),
            (
                "an unknown key inside `conflict`",
                r#"{ word = "objectives-conflict", conflict = { rank = 0, objectives = [], colour = "red" } }"#,
                &["colour"],
            ),
        ] {
            for name in named {
                refused(case, decision, name);
            }
        }
    }

    #[test]
    fn a_range_holds_at_least_one_bound_and_one_per_side() {
        refused(
            "a range with no bound",
            r#"{ word = "decided", range = {} }"#,
            "no bound",
        );
        refused(
            "two lower bounds",
            r#"{ word = "decided", range = { above = "1 mm", at_least = "1 mm" } }"#,
            "`above`, `at_least`",
        );
        refused(
            "two upper bounds",
            r#"{ word = "decided", range = { below = "2 mm", at_most = "2 mm" } }"#,
            "`below`, `at_most`",
        );
        if let Err(error) =
            read(r#"{ word = "decided", range = { above = "1 mm", at_most = "1.001 mm" } }"#)
        {
            panic!("a range with one bound each side must read: {error}");
        }
    }
}
