//! The settings of a solve (docs/prds/solve-on-the-core.md section 5.10):
//! one closed list of keys, read by an entry's `[settings]`, by a row's
//! `settings` and by a none-found decision's `stopped_by`. Leaf ι's table
//! names each setting by the same key. A key not on the list fails the
//! load, naming it.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;

use crate::expected_value::ExpectedValue;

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
}

impl SettingKey {
    pub const ALL: &'static [SettingKey] = &[
        SettingKey::RealSearchSteps,
        SettingKey::DiscreteCombinations,
        SettingKey::IntegerDomainValues,
        SettingKey::MixedDiscreteCombinations,
        SettingKey::RealRange,
        SettingKey::CostMargin,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SettingKey::RealSearchSteps => "real_search_steps",
            SettingKey::DiscreteCombinations => "discrete_combinations",
            SettingKey::IntegerDomainValues => "integer_domain_values",
            SettingKey::MixedDiscreteCombinations => "mixed_discrete_combinations",
            SettingKey::RealRange => "real_range",
            SettingKey::CostMargin => "cost_margin",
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
            | SettingKey::MixedDiscreteCombinations => written.try_into().map(SettingValue::Count),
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
    fn named(name: &str, beside: &[&str]) -> Result<SettingKey, String> {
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
