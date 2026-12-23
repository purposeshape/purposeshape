//! The table of solver settings (docs/prds/solve-on-the-core.md section
//! 5.10), and nothing else: each count that ends a search, and each hidden
//! range that changes an answer, with today's value as its default and the
//! constant of reify-constraints it is copied from, cited by symbol. Those
//! constants stay where they are: the old engine computes what it did.
//!
//! A setting is a snapshot input (`setting_inputs`), so a solve whose
//! search reads it is stored under it. Leaf μ (#11849) adds three rows, the
//! default's scan steps, its scan steps per factor of ten and the changes it
//! locates in one scan. A row is declared once, in the list
//! `settings_table!` makes both [`Setting`] and [`Setting::ALL`] of, so a
//! declared row is in `ALL` and so named, bound and read; and every match
//! below is exhaustive, so a new row is not complete until it has a key, a
//! default and a shape.

use crate::setting_value::{RealRange, SettingValue};

/// Declares [`Setting`], one variant for each row written, and
/// [`Setting::ALL`], every row in the order written: one list, so that no
/// row is declared and left out of the table's order.
macro_rules! settings_table {
    ($($(#[$row_doc:meta])* $row:ident,)*) => {
        /// A solver setting: a count that ends a search, or a hidden range
        /// that changes an answer.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Setting {
            $($(#[$row_doc])* $row,)*
        }

        impl Setting {
            /// Every row of the table, in its order.
            pub const ALL: &'static [Setting] = &[$(Setting::$row,)*];
        }
    };
}

settings_table! {
    /// "Steps of a real search": 500 for each unknown plus one, and at
    /// most 5,000 (`solver/core.rs::FEASIBLE_OPT_ITERS_PER_DIM`,
    /// `solver/core.rs::MAX_ITERS`).
    RealSearchSteps,
    /// "Combinations tried by a discrete search": 100,000
    /// (`cpsat.rs::ENUMERATION_NODE_BUDGET`). The reference reads it.
    DiscreteCombinations,
    /// "Values in an integer's domain": 1,000 (`cpsat.rs::MAX_INT_DOMAIN`).
    IntegerDomainValues,
    /// "Discrete combinations in a part that also holds real unknowns": 64
    /// (`mixed_solve.rs::MIXED_ENUMERATION_NODE_BUDGET`).
    MixedDiscreteCombinations,
    /// "The range of a real unknown on a side no constraint bounds": 1
    /// micrometre to 10 m for a length, minus one turn to plus one turn for
    /// an angle, minus to plus one million in SI otherwise
    /// (`domain.rs::default_bounds_for`).
    RealRange,
}

impl Setting {
    /// The row's key, as the corpus writes it.
    pub fn key(self) -> &'static str {
        match self {
            Setting::RealSearchSteps => "real_search_steps",
            Setting::DiscreteCombinations => "discrete_combinations",
            Setting::IntegerDomainValues => "integer_domain_values",
            Setting::MixedDiscreteCombinations => "mixed_discrete_combinations",
            Setting::RealRange => "real_range",
        }
    }

    /// The row `name` is the key of; none where the table holds no such
    /// row.
    pub fn named(name: &str) -> Option<Setting> {
        Setting::ALL.iter().copied().find(|row| row.key() == name)
    }

    /// The row's value where nothing sets it: today's.
    pub fn default_value(self) -> SettingValue {
        match self {
            Setting::RealSearchSteps => SettingValue::Steps {
                per_unknown: 500,
                at_most: 5_000,
            },
            Setting::DiscreteCombinations => SettingValue::Count(100_000),
            Setting::IntegerDomainValues => SettingValue::Count(1_000),
            Setting::MixedDiscreteCombinations => SettingValue::Count(64),
            Setting::RealRange => SettingValue::Range(RealRange {
                length: (1e-6, 10.0),
                angle: (-std::f64::consts::TAU, std::f64::consts::TAU),
                other: (-1e6, 1e6),
            }),
        }
    }

    /// Whether `value` is of the row's shape.
    pub fn accepts(self, value: &SettingValue) -> bool {
        match self {
            Setting::RealSearchSteps => matches!(value, SettingValue::Steps { .. }),
            Setting::DiscreteCombinations
            | Setting::IntegerDomainValues
            | Setting::MixedDiscreteCombinations => matches!(value, SettingValue::Count(_)),
            Setting::RealRange => matches!(value, SettingValue::Range(_)),
        }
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
