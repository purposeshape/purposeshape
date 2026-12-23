//! The table of solver settings (docs/prds/solve-on-the-core.md section
//! 5.10), and nothing else.

use crate::setting_value::SettingValue;

/// A solver setting: a count that ends a search, or a hidden range that
/// changes an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Setting {
    RealSearchSteps,
    DiscreteCombinations,
    IntegerDomainValues,
    MixedDiscreteCombinations,
    RealRange,
}

impl Setting {
    /// Every row of the table, in its order.
    pub const ALL: &'static [Setting] = &[];

    /// The row's key, as the corpus writes it.
    pub fn key(self) -> &'static str {
        todo!("the table's keys: step-2 of #11845")
    }

    /// The row `name` is the key of; none where the table holds no such
    /// row.
    pub fn named(name: &str) -> Option<Setting> {
        todo!("the table's names, {name}: step-2 of #11845")
    }

    /// The row's value where nothing sets it: today's.
    pub fn default_value(self) -> SettingValue {
        todo!("the table's defaults: step-2 of #11845")
    }

    /// Whether `value` is of the row's shape.
    pub fn accepts(self, value: &SettingValue) -> bool {
        todo!("the table's shapes, {value:?}: step-2 of #11845")
    }
}

#[cfg(test)]
mod tests {
    use super::Setting;
    use crate::setting_value::{RealRange, SettingValue};

    #[test]
    fn every_row_is_named_by_its_key() {
        assert_eq!(Setting::ALL.len(), 5, "the table's five rows");
        for row in Setting::ALL {
            assert_eq!(Setting::named(row.key()), Some(*row), "{row:?}");
        }
        for (at, row) in Setting::ALL.iter().enumerate() {
            for other in &Setting::ALL[at + 1..] {
                assert_ne!(row.key(), other.key(), "{row:?} and {other:?}");
            }
        }
    }

    /// A name the table does not hold names no row: a near miss, a key of
    /// the instance layer, a setting no leaf builds, and the three rows
    /// leaf μ (#11849) adds to the table.
    #[test]
    fn a_name_the_table_does_not_hold_names_no_row() {
        for name in [
            "real_steps",
            "path_depth",
            "cost_margin",
            "default_scan_steps",
            "default_scan_steps_per_decade",
            "default_stretch_ends",
        ] {
            assert_eq!(Setting::named(name), None, "`{name}`");
        }
    }

    #[test]
    fn each_row_accepts_its_default_and_only_its_own_shape() {
        for row in Setting::ALL {
            assert!(row.accepts(&row.default_value()), "{row:?}");
        }
        assert!(!Setting::RealRange.accepts(&SettingValue::Count(3)));
        let range = SettingValue::Range(RealRange {
            length: (0.001, 1.0),
            angle: (-1.0, 1.0),
            other: (-10.0, 10.0),
        });
        assert!(!Setting::DiscreteCombinations.accepts(&range));
    }
}
