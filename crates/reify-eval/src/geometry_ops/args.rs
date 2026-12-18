//! Argument decoding for `geometry_ops` (selector-resolution-factoring β,
//! task 8748), the bottom layer of the `geometry_ops` children.
//!
//! - [`named`] decodes the named arguments of a compiled geometry op
//!   (length, angle, dimensionless, point and datum arguments).
//! - [`positional`] resolves positional call arguments over a `ValueMap`
//!   (the `resolve_*_arg` family used by the selector and query dispatch).
//!
//! The two halves share no item, so neither imports the other.

pub(super) mod named;
pub(super) mod positional;
