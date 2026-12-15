//! The settings of a solve (docs/prds/solve-on-the-core.md section 5.10):
//! one closed list of keys, read by an entry's `[settings]`, by a row's
//! `settings` and by a none-found decision's `stopped_by`. Leaf ι's (#11845)
//! table names each setting by the same key. The three rows section 5.10
//! adds for the default (`default_scan_steps`,
//! `default_scan_steps_per_decade`, `default_stretch_ends`) are given their
//! table rows by leaf μ (#11849), in leaf ι's table. A key not on the list
//! fails the load, naming it. `[settings]` and `stopped_by` also read the
//! instance layer's path depth, `PATH_DEPTH`, which is no solve setting.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;

use crate::expected_value::ExpectedValue;

/// The one key of `[settings]` that is not a solve setting: the instance
/// layer's path depth.
pub const PATH_DEPTH: &str = "path_depth";

/// One setting of section 5.10.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(try_from = "String")]
pub enum SettingKey {
    RealSearchSteps,
    DiscreteCombinations,
    IntegerDomainValues,
    MixedDiscreteCombinations,
    RealRange,
    CostMargin,
    DefaultScanSteps,
    DefaultScanStepsPerDecade,
    DefaultStretchEnds,
}

impl SettingKey {
    pub const ALL: &'static [SettingKey] = &[
        SettingKey::RealSearchSteps,
        SettingKey::DiscreteCombinations,
        SettingKey::IntegerDomainValues,
        SettingKey::MixedDiscreteCombinations,
        SettingKey::RealRange,
        SettingKey::CostMargin,
        SettingKey::DefaultScanSteps,
        SettingKey::DefaultScanStepsPerDecade,
        SettingKey::DefaultStretchEnds,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SettingKey::RealSearchSteps => "real_search_steps",
            SettingKey::DiscreteCombinations => "discrete_combinations",
            SettingKey::IntegerDomainValues => "integer_domain_values",
            SettingKey::MixedDiscreteCombinations => "mixed_discrete_combinations",
            SettingKey::RealRange => "real_range",
            SettingKey::CostMargin => "cost_margin",
            SettingKey::DefaultScanSteps => "default_scan_steps",
            SettingKey::DefaultScanStepsPerDecade => "default_scan_steps_per_decade",
            SettingKey::DefaultStretchEnds => "default_stretch_ends",
        }
    }

    /// The value a setting of this key holds, read from its TOML.
    fn value(self, written: toml::Value) -> Result<SettingValue, String> {
        let read = match self {
            SettingKey::RealRange => written
                .try_into()
                .map(|range: RealRange| SettingValue::RealRange(Box::new(range))),
            SettingKey::CostMargin => written.try_into().map(SettingValue::CostMargin),
            SettingKey::RealSearchSteps
            | SettingKey::DiscreteCombinations
            | SettingKey::IntegerDomainValues
            | SettingKey::MixedDiscreteCombinations
            | SettingKey::DefaultScanSteps
            | SettingKey::DefaultScanStepsPerDecade
            | SettingKey::DefaultStretchEnds => written.try_into().map(SettingValue::Count),
        };
        read.map_err(|error| format!("the setting `{self}`: {error}"))
    }
}

impl fmt::Display for SettingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl SettingKey {
    /// The setting named `name`. An unknown name is refused naming every
    /// setting and each key of `beside`, the other keys its table may hold.
    pub fn named(name: &str, beside: &[&str]) -> Result<SettingKey, String> {
        SettingKey::ALL
            .iter()
            .copied()
            .find(|key| key.name() == name)
            .ok_or_else(|| {
                let expected: Vec<&str> = SettingKey::ALL
                    .iter()
                    .map(|key| key.name())
                    .chain(beside.iter().copied())
                    .collect();
                format!(
                    "unknown setting `{name}`, expected one of `{}`",
                    expected.join("`, `")
                )
            })
    }
}

impl TryFrom<String> for SettingKey {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        SettingKey::named(&name, &[])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
    /// A count that ends a search.
    Count(u64),
    RealRange(Box<RealRange>),
    CostMargin(CostMargin),
}

/// Where a real search looks on a side no constraint bounds, by kind of
/// quantity.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RealRange {
    pub length: Option<Bounds>,
    pub angle: Option<Bounds>,
    pub other: Option<Bounds>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    pub low: ExpectedValue,
    pub high: ExpectedValue,
}

/// A `Money` objective's margin: a fraction of the best cost, at least the
/// floor in SI.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostMargin {
    pub fraction: f64,
    pub floor: f64,
}

/// The solve settings an entry or a row sets, by key.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(try_from = "toml::Table")]
pub struct SolveSettings(BTreeMap<SettingKey, SettingValue>);

impl SolveSettings {
    pub fn keys(&self) -> impl Iterator<Item = SettingKey> + '_ {
        self.0.keys().copied()
    }

    /// The settings `table` sets, where its reader has taken out the keys
    /// `beside`: a refusal of an unknown key names them too.
    pub fn read_beside(table: toml::Table, beside: &[&str]) -> Result<Self, String> {
        table
            .into_iter()
            .map(|(name, written)| {
                let key = SettingKey::named(&name, beside)?;
                Ok((key, key.value(written)?))
            })
            .collect::<Result<_, String>>()
            .map(SolveSettings)
    }
}

impl TryFrom<toml::Table> for SolveSettings {
    type Error = String;

    fn try_from(table: toml::Table) -> Result<Self, String> {
        SolveSettings::read_beside(table, &[])
    }
}
