//! The kinds of question an evaluator can ask about realized geometry.
//!
//! A value that depends on realized geometry (a feature's datum, a selector's
//! geometry list) cannot be computed by the kernel-free evaluator alone. The
//! evaluator names what it needs with a [`RealizedQueryKind`] and asks the
//! realized world, when one is attached, to answer it.

use crate::datum_projection::FeatureDatumMember;

/// What a selector is coerced to when its geometry is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectorCoercion {
    /// Every sub-handle the selector selects, as a `List<Geometry>`.
    List,
    /// The selector's one sub-handle (`single(selector)`).
    Single,
    /// The selector's sub-handle at this position (`selector[i]`).
    Index(usize),
}

/// What an evaluator asks the realized world to compute.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RealizedQueryKind {
    /// The named datum of the realized feature the receiver denotes.
    FeatureDatum(FeatureDatumMember),
    /// The geometry the selector selects on its realized target.
    SelectorGeometry(SelectorCoercion),
}
