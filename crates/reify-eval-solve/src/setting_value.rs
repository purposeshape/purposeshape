//! The shapes a setting's value takes (docs/prds/solve-on-the-core.md
//! section 5.10): a count, the steps of a real search, or the range of a
//! real unknown on a side no constraint bounds. Which shape a setting takes
//! is the table's ([`crate::settings::Setting::accepts`]).

use reify_eval_core::Hash128;

/// A setting's value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SettingValue {
    /// A count: of combinations tried, or of values in a domain.
    Count(u64),
    /// The steps of a real search: `per_unknown` for each unknown of its
    /// part plus one, and at most `at_most`.
    Steps { per_unknown: u64, at_most: u64 },
    /// The range of a real unknown on a side no constraint bounds.
    Range(RealRange),
}

/// The range of a real unknown on a side no constraint bounds, by the
/// unknown's dimension, each a `(low, high)` in SI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RealRange {
    pub length: (f64, f64),
    pub angle: (f64, f64),
    /// Any other dimension, a number with no unit among them.
    pub other: (f64, f64),
}

impl SettingValue {
    /// The value's content: its shape and the bits of each of its numbers,
    /// so that equal values have equal content and no two values share it.
    pub(crate) fn content(&self) -> Hash128 {
        let mut bytes = Vec::new();
        match self {
            SettingValue::Count(count) => {
                bytes.push(0);
                bytes.extend_from_slice(&count.to_le_bytes());
            }
            SettingValue::Steps {
                per_unknown,
                at_most,
            } => {
                bytes.push(1);
                bytes.extend_from_slice(&per_unknown.to_le_bytes());
                bytes.extend_from_slice(&at_most.to_le_bytes());
            }
            SettingValue::Range(range) => {
                bytes.push(2);
                for (low, high) in [range.length, range.angle, range.other] {
                    bytes.extend_from_slice(&low.to_bits().to_le_bytes());
                    bytes.extend_from_slice(&high.to_bits().to_le_bytes());
                }
            }
        }
        Hash128::of_bytes(&bytes)
    }
}
