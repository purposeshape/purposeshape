//! What a load sets of the settings table (docs/prds/solve-on-the-core.md
//! section 5.10), and what a solve reads of it.
//!
//! Each set row is one snapshot input, under `solve.setting.<key>`
//! ([`SettingInputs::snapshot_inputs`]); a row not set has no input and
//! reads as its default. Every solve declaration binds every row
//! ([`bindings`]), since the planning node that declares it does not know
//! its search, and a binding names a key without its value. The body reads
//! only the rows its search declares ([`read`]), and the core puts an input
//! in a body's key only where the body reads it (contract 7.6), so a
//! setting is in the key of exactly the solves it bounds. [`ReadSettings`]
//! panics where a search asks a row it did not declare, which would read a
//! value outside its key, and where a set input is not of its row's shape,
//! which [`SettingInputs::with`] never sets; each panic names the setting,
//! and the host answers the solve pending with it.

use std::fmt;

use reify_eval_core::{Binding, Cx, Input, InputKey, Produced};
use reify_eval_instances::{SnapshotInputs, SolveResult};

use crate::core_seam;
use crate::setting_value::SettingValue;
use crate::settings::Setting;

/// The settings a program is loaded with: rows of the table, each set once
/// to a value of its shape. A row not set takes its default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingInputs {
    set: Vec<(Setting, SettingValue)>,
}

/// Why a setting is refused, naming it.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingRefused {
    /// The value is not of the row's shape.
    WrongShape {
        setting: Setting,
        value: SettingValue,
    },
    /// The row is set twice.
    SetTwice(Setting),
}

impl fmt::Display for SettingRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingRefused::WrongShape { setting, value } => write!(
                f,
                "the setting `{}` takes a value of the shape of its default, {:?}, not {value:?}",
                setting.key(),
                setting.default_value(),
            ),
            SettingRefused::SetTwice(setting) => {
                write!(f, "the setting `{}` is set twice", setting.key())
            }
        }
    }
}

impl std::error::Error for SettingRefused {}

impl SettingInputs {
    /// No setting set.
    // G-allow: the one recipe for loading settings on a host; the corpus runner loads through it
    pub fn new() -> Self {
        Self::default()
    }

    /// These settings with `setting` set to `value`; refused where `value`
    /// is not of the row's shape, or the row is set already.
    // G-allow: the one recipe for loading settings on a host; the corpus runner loads through it
    pub fn with(mut self, setting: Setting, value: SettingValue) -> Result<Self, SettingRefused> {
        if !setting.accepts(&value) {
            return Err(SettingRefused::WrongShape { setting, value });
        }
        if self.value(setting).is_some() {
            return Err(SettingRefused::SetTwice(setting));
        }
        self.set.push((setting, value));
        Ok(self)
    }

    /// The value `setting` is set to; none where it is not set.
    // G-allow: the one recipe for loading settings on a host; the corpus runner loads through it
    pub fn value(&self, setting: Setting) -> Option<SettingValue> {
        self.set
            .iter()
            .find(|(set, _)| *set == setting)
            .map(|(_, value)| *value)
    }

    /// The rows set, in the order set.
    // G-allow: the one recipe for loading settings on a host; the corpus runner loads through it
    pub fn rows(&self) -> impl Iterator<Item = Setting> + '_ {
        self.set.iter().map(|(setting, _)| *setting)
    }

    /// These settings, with each row `over` sets at its value there in
    /// place of this one's: a row's own settings over an entry's.
    // G-allow: the one recipe for loading settings on a host; the corpus runner loads through it
    pub fn overlaid(&self, over: &SettingInputs) -> SettingInputs {
        let kept = self
            .set
            .iter()
            .filter(|(setting, _)| over.value(*setting).is_none());
        SettingInputs {
            set: kept.chain(&over.set).copied().collect(),
        }
    }

    /// The snapshot inputs a host loads a program with: `beside`, and one
    /// input for each set setting.
    // G-allow: the one recipe for loading settings on a host; the corpus runner loads through it
    pub fn snapshot_inputs(&self, beside: SnapshotInputs) -> SnapshotInputs {
        self.inputs()
            .into_iter()
            .fold(beside, |inputs, (key, input)| inputs.with(key, input))
    }

    /// One input for each set setting, under its row's key, in the order
    /// set.
    fn inputs(&self) -> Vec<(InputKey, Input)> {
        self.set
            .iter()
            .map(|(setting, value)| (input_key(*setting), Input::of(*value, value.content())))
            .collect()
    }
}

/// The key a row's value is a snapshot input under.
pub(crate) fn input_key(setting: Setting) -> InputKey {
    InputKey::named(format!("solve.setting.{}", setting.key()))
}

/// The name of the binding of a row in a solve's declaration.
fn binding(setting: Setting) -> String {
    format!("setting.{}", setting.key())
}

/// The bindings every solve declaration carries: one for each row of the
/// table, bound to its snapshot input.
pub(crate) fn bindings() -> impl Iterator<Item = (String, Binding)> {
    Setting::ALL
        .iter()
        .map(|setting| (binding(*setting), Binding::Input(input_key(*setting))))
}

/// What the rows `declared` read, each through its binding: its set value,
/// or its default where nothing sets it. The solve answers blocked by a
/// binding whose input is no setting's value; it panics, naming the
/// setting, where a set value is not of its row's shape
/// ([`ReadSettings::of`]).
pub(crate) async fn read(
    cx: &Cx,
    declared: &'static [Setting],
) -> Result<ReadSettings, Produced<SolveResult>> {
    let mut read = Vec::with_capacity(declared.len());
    for setting in declared {
        let value =
            core_seam::optional::<SettingValue, SolveResult>(cx, &binding(*setting)).await?;
        read.push(value.map(|value| *value));
    }
    Ok(ReadSettings::of(declared, read))
}

/// What a search's declared rows read: each its set value, or its default.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReadSettings {
    declared: &'static [Setting],
    values: Vec<SettingValue>,
}

impl ReadSettings {
    /// What the rows `declared` read, given what was read of each, in
    /// their order: none where nothing set it.
    ///
    /// # Panics
    ///
    /// Where `read` does not give one for each row of `declared`; and where
    /// a value read is not of its row's shape, which no load through
    /// [`SettingInputs::with`] sets, naming the setting, its row's shape and
    /// the value.
    pub(crate) fn of(
        declared: &'static [Setting],
        read: impl IntoIterator<Item = Option<SettingValue>>,
    ) -> Self {
        let read: Vec<Option<SettingValue>> = read.into_iter().collect();
        assert_eq!(
            read.len(),
            declared.len(),
            "one read for each declared setting, {}",
            keys(declared)
        );
        let values = declared
            .iter()
            .zip(read)
            .map(|(setting, value)| match value {
                None => setting.default_value(),
                Some(value) if setting.accepts(&value) => value,
                Some(value) => panic!(
                    "the setting `{}` is set to {value:?}, which is not of its row's shape, \
                     that of its default {:?}: a load sets it through `SettingInputs::with`, \
                     which refuses such a value",
                    setting.key(),
                    setting.default_value(),
                ),
            })
            .collect();
        Self { declared, values }
    }

    /// The count `setting` reads.
    ///
    /// # Panics
    ///
    /// Where the search did not declare `setting`, naming it and the rows
    /// it did declare, or it is not a count.
    pub(crate) fn count(&self, setting: Setting) -> u64 {
        match self.value(setting) {
            SettingValue::Count(count) => count,
            other => panic!("the setting `{}` is no count: {other:?}", setting.key()),
        }
    }

    fn value(&self, setting: Setting) -> SettingValue {
        let Some(at) = self
            .declared
            .iter()
            .position(|declared| *declared == setting)
        else {
            panic!(
                "the search reads the setting `{}`, which it does not declare; it declares {}",
                setting.key(),
                keys(self.declared)
            );
        };
        self.values[at]
    }
}

/// The keys of `settings`, for a message.
fn keys(settings: &[Setting]) -> String {
    if settings.is_empty() {
        return "none".to_owned();
    }
    settings
        .iter()
        .map(|setting| format!("`{}`", setting.key()))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use reify_eval_core::InputKey;
    use reify_eval_instances::SnapshotInputs;

    use super::{ReadSettings, SettingInputs};
    use crate::setting_value::SettingValue;
    use crate::settings::Setting;

    #[test]
    fn a_value_of_the_wrong_shape_is_refused_naming_the_setting() {
        let refused = SettingInputs::new()
            .with(Setting::RealRange, SettingValue::Count(3))
            .expect_err("a count is no range");
        assert!(refused.to_string().contains("real_range"), "{refused}");

        let refused = SettingInputs::new()
            .with(Setting::DiscreteCombinations, SettingValue::Count(3))
            .and_then(|set| set.with(Setting::DiscreteCombinations, SettingValue::Count(4)))
            .expect_err("a setting set twice");
        assert!(
            refused.to_string().contains("discrete_combinations"),
            "{refused}"
        );
    }

    #[test]
    fn each_set_setting_is_one_input_under_its_own_key() {
        let set = |combinations: u64, values: u64| {
            SettingInputs::new()
                .with(
                    Setting::DiscreteCombinations,
                    SettingValue::Count(combinations),
                )
                .and_then(|set| set.with(Setting::IntegerDomainValues, SettingValue::Count(values)))
                .expect("counts are the shape of both rows")
        };
        let inputs = set(5, 10).inputs();
        let keys: Vec<&InputKey> = inputs.iter().map(|(key, _)| key).collect();
        assert_eq!(
            keys,
            vec![
                &InputKey::named("solve.setting.discrete_combinations"),
                &InputKey::named("solve.setting.integer_domain_values"),
            ],
            "one input for each set row, none for an unset one"
        );
        // The inputs go beside others: no key of the table is any other's.
        let _ = set(5, 10).snapshot_inputs(SnapshotInputs::new());

        let other_value = set(6, 10).inputs();
        let other_row = set(5, 11).inputs();
        assert_eq!(inputs[0], set(5, 10).inputs()[0]);
        assert_ne!(inputs[0].1, other_value[0].1, "the row's own value changed");
        assert_eq!(inputs[1].1, other_value[1].1, "another row's value changed");
        assert_eq!(inputs[0].1, other_row[0].1, "another row's value changed");
        assert_ne!(inputs[1].1, other_row[1].1, "the row's own value changed");
    }

    #[test]
    fn a_search_reads_the_default_where_nothing_is_set() {
        const DECLARED: &[Setting] = &[Setting::DiscreteCombinations];
        assert_eq!(
            ReadSettings::of(DECLARED, [None]).count(Setting::DiscreteCombinations),
            100_000
        );
        assert_eq!(
            ReadSettings::of(DECLARED, [Some(SettingValue::Count(7))])
                .count(Setting::DiscreteCombinations),
            7
        );
    }

    #[test]
    #[should_panic(expected = "integer_domain_values")]
    fn asking_a_setting_the_search_did_not_declare_panics_naming_it() {
        const DECLARED: &[Setting] = &[Setting::DiscreteCombinations];
        ReadSettings::of(DECLARED, [None]).count(Setting::IntegerDomainValues);
    }

    /// A value no load through `SettingInputs::with` sets is a broken
    /// invariant, not an answer: the read panics naming the setting and its
    /// row's shape.
    #[test]
    #[should_panic(expected = "the setting `discrete_combinations` is set to Steps")]
    fn a_read_value_not_of_its_row_s_shape_panics_naming_the_setting() {
        const DECLARED: &[Setting] = &[Setting::DiscreteCombinations];
        ReadSettings::of(
            DECLARED,
            [Some(SettingValue::Steps {
                per_unknown: 1,
                at_most: 1,
            })],
        );
    }

    /// A row's own settings go over an entry's: each row `over` sets takes
    /// its value there, and every other row keeps its own.
    #[test]
    fn settings_overlaid_take_each_row_set_over_them() {
        let counts = |rows: &[(Setting, u64)]| {
            rows.iter()
                .try_fold(SettingInputs::new(), |set, (setting, count)| {
                    set.with(*setting, SettingValue::Count(*count))
                })
                .expect("counts are the shape of these rows")
        };
        let entry = counts(&[
            (Setting::DiscreteCombinations, 5),
            (Setting::IntegerDomainValues, 10),
        ]);
        let row = counts(&[
            (Setting::IntegerDomainValues, 20),
            (Setting::MixedDiscreteCombinations, 3),
        ]);
        let overlaid = entry.overlaid(&row);
        assert_eq!(
            overlaid.rows().collect::<Vec<_>>(),
            vec![
                Setting::DiscreteCombinations,
                Setting::IntegerDomainValues,
                Setting::MixedDiscreteCombinations,
            ]
        );
        assert_eq!(
            overlaid.value(Setting::DiscreteCombinations),
            Some(SettingValue::Count(5))
        );
        assert_eq!(
            overlaid.value(Setting::IntegerDomainValues),
            Some(SettingValue::Count(20))
        );
        assert_eq!(
            overlaid.value(Setting::MixedDiscreteCombinations),
            Some(SettingValue::Count(3))
        );
        assert_eq!(SettingInputs::new().overlaid(&row), row);
        assert_eq!(entry.overlaid(&SettingInputs::new()), entry);
    }
}
