//! The shapes a setting's value takes (docs/prds/solve-on-the-core.md
//! section 5.10): a count, the steps of a real search, or the range of a
//! real unknown on a side no constraint bounds. Which shape a setting takes
//! is the table's ([`crate::settings::Setting::accepts`]).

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
