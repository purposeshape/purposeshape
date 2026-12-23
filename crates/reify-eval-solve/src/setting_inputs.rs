//! What a load sets of the settings table (docs/prds/solve-on-the-core.md
//! section 5.10), and what a solve reads of it.

use std::fmt;

use reify_eval_core::{Input, InputKey};
use reify_eval_instances::SnapshotInputs;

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
        todo!("{f:p}: step-4 of #11845")
    }
}

impl SettingInputs {
    /// No setting set.
    pub fn new() -> Self {
        Self::default()
    }

    /// These settings with `setting` set to `value`.
    pub fn with(self, setting: Setting, value: SettingValue) -> Result<Self, SettingRefused> {
        todo!("{setting:?} {value:?}: step-4 of #11845")
    }

    /// The snapshot inputs a host loads a program with: `beside`, and one
    /// input for each set setting.
    pub fn snapshot_inputs(&self, beside: SnapshotInputs) -> SnapshotInputs {
        todo!("{beside:?}: step-4 of #11845")
    }

    /// One input for each set setting, under its row's key, in the order
    /// set.
    fn inputs(&self) -> Vec<(InputKey, Input)> {
        todo!("step-4 of #11845")
    }
}

/// The key a row's value is a snapshot input under.
pub(crate) fn input_key(setting: Setting) -> InputKey {
    todo!("{setting:?}: step-4 of #11845")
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
    pub(crate) fn of(
        declared: &'static [Setting],
        read: impl IntoIterator<Item = Option<SettingValue>>,
    ) -> Self {
        let _ = read.into_iter();
        todo!("{declared:?}: step-4 of #11845")
    }

    /// The count `setting` reads.
    ///
    /// # Panics
    ///
    /// Where the search did not declare `setting`, or it is not a count.
    pub(crate) fn count(&self, setting: Setting) -> u64 {
        todo!("{setting:?} {self:?}: step-4 of #11845")
    }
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
}
