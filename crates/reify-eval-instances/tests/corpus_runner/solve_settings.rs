//! The settings of a solve (docs/prds/solve-on-the-core.md section 5.10),
//! as an entry writes them: in its `[settings]`, in a row's `settings`, and
//! by name in a none-found decision's `stopped_by`. The one list of their
//! names is the table's, [`reify_eval_solve::Setting`]: a name it does not
//! hold fails the load, naming it. The three rows section 5.10 adds for the
//! default (`default_scan_steps`, `default_scan_steps_per_decade`,
//! `default_stretch_ends`) are the table's once leaf μ (#11849) adds them;
//! until then each is refused naming that leaf. `[settings]` and
//! `stopped_by` also read keys that are no solve setting (the instance
//! layer's path depth, `PATH_DEPTH`, among them), which their readers take
//! out and pass as `beside`, so a refusal offers them too.
//!
//! A written value becomes the table's where it is read
//! ([`SolveSettings::read_beside`]), so a value the table cannot take is a
//! loader refusal whether or not its entry is ready: a count for a count's
//! row; for `real_search_steps` a count of k is k steps whatever the part's
//! size, its row's default being 500 for each unknown plus one and at most
//! 5,000; a `real_range` overlays the kinds it writes on the default, each
//! bound in SI. What is kept is the table's inputs and nothing written, so
//! a row's settings go over an entry's as inputs
//! (`reify_eval_solve::SettingInputs::overlaid`). Which search reads a
//! setting, and so which leaf's word a set setting nothing reads waits on,
//! is [`read_by`].

use reify_core::DimensionVector;
use reify_eval_solve::{Setting, SettingInputs, SettingValue};
use serde::Deserialize;

use crate::expected_value::ExpectedValue;
use crate::needs::Need;
use crate::value_match::in_si;

/// The one key of `[settings]` and `stopped_by` that is not a solve
/// setting and that both read: the instance layer's path depth.
pub const PATH_DEPTH: &str = "path_depth";

/// The rows section 5.10 adds for the default's search, which leaf μ
/// (#11849) adds to the table.
const OWED_BY_MU: &[&str] = &[
    "default_scan_steps",
    "default_scan_steps_per_decade",
    "default_stretch_ends",
];

/// The table's row named `name`. A row leaf μ adds is refused naming it
/// and that leaf; any other name is refused naming every row of the table
/// and each key of `beside`, the other keys its table may hold.
pub fn named(name: &str, beside: &[&str]) -> Result<Setting, String> {
    if let Some(setting) = Setting::named(name) {
        return Ok(setting);
    }
    if OWED_BY_MU.contains(&name) {
        return Err(format!(
            "the setting `{name}` is a row leaf μ (#11849) adds to the settings table, which \
             does not hold it yet"
        ));
    }
    let expected: Vec<&str> = Setting::ALL
        .iter()
        .map(|setting| setting.key())
        .chain(beside.iter().copied())
        .collect();
    Err(format!(
        "unknown setting `{name}`, expected one of `{}`",
        expected.join("`, `")
    ))
}

/// The word of the search that reads `setting`, whose leaf makes its run
/// read the row.
pub fn read_by(setting: Setting) -> Need {
    match setting {
        Setting::DiscreteCombinations | Setting::IntegerDomainValues => Need::DiscreteSearch,
        Setting::MixedDiscreteCombinations => Need::MixedSearch,
        Setting::RealSearchSteps | Setting::RealRange => Need::RealSearch,
    }
}

/// The table's value of `setting`, read from its TOML `value`; or why the
/// table cannot take it, naming the setting.
fn table_value(setting: Setting, value: toml::Value) -> Result<SettingValue, String> {
    let refused = |error: toml::de::Error| format!("the setting `{}`: {error}", setting.key());
    match setting {
        Setting::RealSearchSteps => value
            .try_into()
            .map(|steps: u64| SettingValue::Steps {
                per_unknown: steps,
                at_most: steps,
            })
            .map_err(refused),
        Setting::DiscreteCombinations
        | Setting::IntegerDomainValues
        | Setting::MixedDiscreteCombinations => {
            value.try_into().map(SettingValue::Count).map_err(refused)
        }
        Setting::RealRange => value
            .try_into::<WrittenRange>()
            .map_err(refused)?
            .in_si()
            .map(SettingValue::Range),
    }
}

/// Where a real search looks on a side no constraint bounds, by kind of
/// quantity, as written: a kind not written keeps its default.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrittenRange {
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

/// The kind of quantity a side of the range covers: a dimension, or, for
/// `other`, every dimension but a length's and an angle's.
#[derive(Clone, Copy)]
enum Kind {
    Of(DimensionVector),
    Other,
}

impl WrittenRange {
    /// The range in SI, over the default.
    fn in_si(&self) -> Result<reify_eval_solve::RealRange, String> {
        let SettingValue::Range(default) = Setting::RealRange.default_value() else {
            panic!("the table's `real_range` default is a range");
        };
        Ok(reify_eval_solve::RealRange {
            length: side(
                "length",
                self.length.as_ref(),
                default.length,
                Kind::Of(DimensionVector::LENGTH),
            )?,
            angle: side(
                "angle",
                self.angle.as_ref(),
                default.angle,
                Kind::Of(DimensionVector::ANGLE),
            )?,
            other: side("other", self.other.as_ref(), default.other, Kind::Other)?,
        })
    }
}

/// One side of the range, `name`, in SI: `bounds` where written, else
/// `default`; refused where a bound is not of the side's kind or the low
/// is not below the high.
fn side(
    name: &str,
    bounds: Option<&Bounds>,
    default: (f64, f64),
    kind: Kind,
) -> Result<(f64, f64), String> {
    let Some(bounds) = bounds else {
        return Ok(default);
    };
    let low = bound(name, "low", &bounds.low, kind)?;
    let high = bound(name, "high", &bounds.high, kind)?;
    if low >= high {
        return Err(format!(
            "the setting `real_range`: its `{name}` low, {low} in SI, is not below its high, \
             {high}"
        ));
    }
    Ok((low, high))
}

/// One bound, `end`, of the side `name`, in SI.
fn bound(name: &str, end: &str, written: &ExpectedValue, kind: Kind) -> Result<f64, String> {
    let refused = |why: String| format!("the setting `real_range`: its `{name}` {end} {why}");
    let ExpectedValue::Number { magnitude, unit } = written else {
        return Err(refused(format!("is {written:?}, not a number")));
    };
    let (si_value, dimension) = match unit {
        None => (*magnitude, DimensionVector::DIMENSIONLESS),
        Some(unit) => {
            let (factor, dimension) = in_si(unit).ok_or_else(|| {
                refused(format!(
                    "names the unit `{unit}`, which the unit table lacks"
                ))
            })?;
            (magnitude * factor, dimension)
        }
    };
    let fits = match kind {
        Kind::Of(expected) => dimension == expected,
        Kind::Other => dimension != DimensionVector::LENGTH && dimension != DimensionVector::ANGLE,
    };
    if fits {
        Ok(si_value)
    } else {
        Err(refused(format!(
            "is of the dimension {dimension:?}, which the side `{name}` does not cover"
        )))
    }
}

/// The solve settings an entry or a row sets, as the table's inputs, each
/// set in the table's order.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(try_from = "toml::Table")]
pub struct SolveSettings(SettingInputs);

impl SolveSettings {
    pub fn keys(&self) -> impl Iterator<Item = Setting> + '_ {
        self.0.rows()
    }

    /// The settings `table` sets, each as the table's value, where its
    /// reader has taken out the keys `beside`: a refusal of an unknown key
    /// names them too, and a value the table cannot take is refused naming
    /// its setting.
    pub fn read_beside(table: toml::Table, beside: &[&str]) -> Result<Self, String> {
        let mut set = table
            .into_iter()
            .map(|(name, value)| {
                let setting = named(&name, beside)?;
                Ok((setting, table_value(setting, value)?))
            })
            .collect::<Result<Vec<_>, String>>()?;
        set.sort_by_key(|(setting, _)| table_position(*setting));
        set.into_iter()
            .try_fold(SettingInputs::new(), |inputs, (setting, value)| {
                inputs
                    .with(setting, value)
                    .map_err(|refused| refused.to_string())
            })
            .map(SolveSettings)
    }

    /// The table's inputs these settings give a load.
    pub fn inputs(&self) -> &SettingInputs {
        &self.0
    }
}

/// Where `setting` stands in the table.
fn table_position(setting: Setting) -> usize {
    Setting::ALL
        .iter()
        .position(|row| *row == setting)
        .expect("every setting is a row of the table")
}

impl TryFrom<toml::Table> for SolveSettings {
    type Error = String;

    fn try_from(table: toml::Table) -> Result<Self, String> {
        SolveSettings::read_beside(table, &[])
    }
}

#[cfg(test)]
mod tests {
    use reify_eval_solve::{RealRange, Setting, SettingValue};

    use super::SolveSettings;

    fn read(text: &str) -> Result<SolveSettings, String> {
        let table: toml::Table = toml::from_str(text).expect("a TOML table");
        SolveSettings::read_beside(table, &[])
    }

    fn written(text: &str) -> SolveSettings {
        read(text).expect("the settings load")
    }

    /// A count of steps is that many steps whatever the part's size; a
    /// range overlays the kinds it writes on the default, in SI.
    #[test]
    fn written_settings_become_the_table_s_inputs() {
        let settings = written(
            r#"
discrete_combinations = 5
real_search_steps = 10
real_range = { length = { low = "1 mm", high = "2 m" } }
"#,
        );
        let inputs = settings.inputs();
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

    /// A range the table cannot take is refused where it is read, naming
    /// the setting, the side and the end, and saying why: a bound of a
    /// dimension its side does not cover, a unit the unit table lacks, or a
    /// low not below its high.
    #[test]
    fn a_range_bound_the_table_cannot_take_is_refused_naming_the_setting_side_and_why() {
        for (case, text, names, why) in [
            (
                "an angle under `length`",
                r#"real_range = { length = { low = "1 deg", high = "2 m" } }"#,
                "its `length` low",
                "which the side `length` does not cover",
            ),
            (
                "a length under `other`",
                r#"real_range = { other = { low = "-1", high = "5 mm" } }"#,
                "its `other` high",
                "which the side `other` does not cover",
            ),
            (
                "a unit the unit table lacks",
                r#"real_range = { angle = { low = "1 zorks", high = "2 deg" } }"#,
                "its `angle` low",
                "names the unit `zorks`, which the unit table lacks",
            ),
            (
                "a low above the high",
                r#"real_range = { length = { low = "2 m", high = "1 mm" } }"#,
                "its `length` low",
                "is not below its high",
            ),
            (
                "a low equal to the high",
                r#"real_range = { length = { low = "1 m", high = "1 m" } }"#,
                "its `length` low",
                "is not below its high",
            ),
        ] {
            let refused = read(text).expect_err(&format!("{case} is refused"));
            assert!(
                refused.contains("`real_range`")
                    && refused.contains(names)
                    && refused.contains(why),
                "{case}: the refusal names the setting, `{names}`, and says `{why}`, got: \
                 {refused}"
            );
        }
    }
}
