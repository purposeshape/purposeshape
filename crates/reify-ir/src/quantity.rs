//! SI newtypes for the typed kernel seam: a [`Length`] (metres) or an
//! [`Angle`] (radians) holds a FINITE magnitude, minted only from a LENGTH- or
//! ANGLE-dimensioned source (`accept`) or a finite SI f64 (`from_metres` /
//! `from_radians`). Design: `docs/prds/v0_6/kernel-interface-typed-seam.md`
//! §4.5, ruling R2.

use crate::arg_acceptance::{
    Acceptance, ArgRejection, ArgSpec, accept_arg, angle_spec, length_spec,
};
use crate::value::Value;

/// A finite length in SI metres. Sign and zero are each consumer's own rule.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Length(f64);

/// A finite angle in SI radians. Sign and range are each consumer's own rule.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Angle(f64);

/// The outcome of [`Length::accept`] / [`Angle::accept`]: the eval gate's
/// [`Acceptance`] with its accepted arm split on finiteness.
#[derive(Debug, PartialEq)]
pub enum QuantityAcceptance<Q> {
    /// A finite magnitude of the expected dimension.
    Accepted(Q),
    /// The expected dimension, but NaN or ±inf; carries the raw SI value.
    NonFinite(f64),
    /// `Value::Undef`: not yet resolved.
    Undefined,
    /// Defined but not of the expected dimension; `accept_arg`'s own rejection.
    Rejected(ArgRejection),
}

/// The one classification both `accept`s share: `accept_arg` under `spec`,
/// with a non-finite accepted magnitude split out before `mint` sees it.
fn classify<Q>(value: &Value, spec: &ArgSpec, mint: fn(f64) -> Q) -> QuantityAcceptance<Q> {
    match accept_arg(value, spec) {
        Acceptance::Accepted(si) if si.is_finite() => QuantityAcceptance::Accepted(mint(si)),
        Acceptance::Accepted(si) => QuantityAcceptance::NonFinite(si),
        Acceptance::Undefined => QuantityAcceptance::Undefined,
        Acceptance::Rejected(rej) => QuantityAcceptance::Rejected(rej),
    }
}

impl Length {
    /// Classify `value` as a finite LENGTH, exactly as the eval gate does.
    pub fn accept(value: &Value) -> QuantityAcceptance<Length> {
        classify(value, &length_spec(), Length)
    }

    /// A `Length` of `m` metres, or `None` unless `m` is finite.
    // G-allow: production SI sources (engine posing, decode_plane, AffineMap decode) are admitted by θ₄ #8983
    pub fn from_metres(m: f64) -> Option<Length> {
        m.is_finite().then_some(Length(m))
    }

    /// The magnitude in SI metres.
    pub fn metres(self) -> f64 {
        self.0
    }
}

impl Angle {
    /// Classify `value` as a finite ANGLE, exactly as the eval gate does.
    pub fn accept(value: &Value) -> QuantityAcceptance<Angle> {
        classify(value, &angle_spec(), Angle)
    }

    /// An `Angle` of `r` radians, or `None` unless `r` is finite.
    // G-allow: production SI sources (engine posing, decode_plane, AffineMap decode) are admitted by θ₄ #8983
    pub fn from_radians(r: f64) -> Option<Angle> {
        r.is_finite().then_some(Angle(r))
    }

    /// The magnitude in SI radians.
    pub fn radians(self) -> f64 {
        self.0
    }
}

/// The one Length→Value bridge: a LENGTH `Value::Scalar` of the same metres.
impl From<Length> for Value {
    fn from(l: Length) -> Value {
        Value::length(l.metres())
    }
}

/// The one Angle→Value bridge: an ANGLE `Value::Scalar` of the same radians.
impl From<Angle> for Value {
    fn from(a: Angle) -> Value {
        Value::angle(a.radians())
    }
}

/// A test-fixture `Length` (or LENGTH `Value`) of `m` metres, shared by
/// reify-ir's own unit tests. reify-ir cannot dev-depend on reify-test-support
/// (`tests/dag_invariant.rs`), so this is the crate-local stand-in for
/// `reify_test_support::quantities::metres`.
#[cfg(test)]
pub(crate) fn metres<Q: From<Length>>(m: f64) -> Q {
    Q::from(Length::from_metres(m).expect("a finite test length"))
}

/// A test-fixture `Angle` (or ANGLE `Value`) of `r` radians, the [`metres`]
/// twin: the crate-local stand-in for `reify_test_support::quantities::radians`.
#[cfg(test)]
pub(crate) fn radians<Q: From<Angle>>(r: f64) -> Q {
    Q::from(Angle::from_radians(r).expect("a finite test angle"))
}

#[cfg(test)]
mod tests;
