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

impl SolveSettings {
    /// The table's inputs these settings give a load.
    pub fn inputs(&self) -> Result<reify_eval_solve::SettingInputs, String> {
        todo!("{self:?}: step-8 of #11845")
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_solve::{RealRange, Setting, SettingValue};

    use super::SolveSettings;

    fn written(text: &str) -> SolveSettings {
        let table: toml::Table = toml::from_str(text).expect("a TOML table");
        SolveSettings::read_beside(table, &[]).expect("the settings load")
    }

    /// A count of steps is that many steps whatever the part's size; a
    /// range overlays the kinds it writes on the default, in SI.
    #[test]
    fn written_settings_become_the_table_s_inputs() {
        let inputs = written(
            r#"
discrete_combinations = 5
real_search_steps = 10
real_range = { length = { low = "1 mm", high = "2 m" } }
"#,
        )
        .inputs()
        .expect("the settings convert");
        assert_eq!(
            inputs.value(Setting::DiscreteCombinations),
            Some(SettingValue::Count(5))
        );
        assert_eq!(
            inputs.value(Setting::RealSearchSteps),
            Some(SettingValue::Steps {
                per_unknown: 10,
                at_most: 10
            })
        );
        let SettingValue::Range(default) = Setting::RealRange.default_value() else {
            panic!("the range's default is a range");
        };
        let Some(SettingValue::Range(RealRange {
            length: (low, high),
            angle,
            other,
        })) = inputs.value(Setting::RealRange)
        else {
            panic!("a range is set: {inputs:?}");
        };
        assert!((low - 0.001).abs() < 1e-12, "1 mm in SI, got {low}");
        assert!((high - 2.0).abs() < 1e-12, "2 m in SI, got {high}");
        assert_eq!(angle, default.angle);
        assert_eq!(other, default.other);
        assert_eq!(inputs.value(Setting::IntegerDomainValues), None);
    }

    #[test]
    fn a_range_bound_of_the_wrong_dimension_is_refused_naming_the_setting_and_kind() {
        for (case, text) in [
            (
                "an angle under `length`",
                r#"real_range = { length = { low = "1 deg", high = "2 m" } }"#,
            ),
            (
                "a low above the high",
                r#"real_range = { length = { low = "2 m", high = "1 mm" } }"#,
            ),
            (
                "a low equal to the high",
                r#"real_range = { length = { low = "1 m", high = "1 m" } }"#,
            ),
        ] {
            let refused = written(text)
                .inputs()
                .expect_err(&format!("{case} is refused"));
            assert!(
                refused.contains("real_range") && refused.contains("length"),
                "{case}: the refusal names the setting and the kind, got: {refused}"
            );
        }
    }
}
