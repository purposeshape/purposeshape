//! Grid and codomain-shape adapters over reify-ir's `SampledField`, imported
//! downward by every fea group: `as_sampled_field` cracks a Sampled
//! `Value::Field`, `metadata_matches` decides whether two per-case fields can
//! be index-paired, and `TensorShape` names the 3×3 and 3-vector codomains
//! with their per-node strides.

use reify_core::Type;
use reify_ir::{FieldSourceKind, SampledField, Value};

/// Codomain shape of a per-node tensor window: the 3×3 stress and frame
/// matrices and the displacement 3-vectors the fea groups validate.
#[derive(Clone, Copy)]
pub(super) enum TensorShape {
    /// 3×3 row-major tensor: `Type::Matrix { m: 3, n: 3, .. }` or
    /// `Type::Tensor { rank: 2, n: 3, .. }`. Stride 9 on the data buffer.
    Matrix3x3,
    /// 3-component vector: `Type::Vector { n: 3, .. }` or
    /// `Type::Tensor { rank: 1, n: 3, .. }`. Stride 3 on the data buffer.
    /// Used by `envelope_displacement_magnitude`.
    Vector3,
}

impl TensorShape {
    pub(super) fn stride(self) -> usize {
        match self {
            TensorShape::Matrix3x3 => 9,
            TensorShape::Vector3 => 3,
        }
    }

    /// Returns `Some(quantity)` when `codomain` matches this tensor shape
    /// (extracts the scalar quantity for the result codomain), `None`
    /// otherwise. The result scalar codomain inherits the quantity (e.g.
    /// `Pressure` from a `Matrix<3,3,Pressure>` becomes the result's
    /// `Type::Scalar { dimension: PRESSURE }`; `Length` from a
    /// `Vector<3,Length>` becomes the result's
    /// `Type::Scalar { dimension: LENGTH }`).
    pub(super) fn extract_quantity(self, codomain: &Type) -> Option<Type> {
        match (self, codomain) {
            (
                TensorShape::Matrix3x3,
                Type::Matrix {
                    m: 3,
                    n: 3,
                    quantity,
                },
            ) => Some((**quantity).clone()),
            (
                TensorShape::Matrix3x3,
                Type::Tensor {
                    rank: 2,
                    n: 3,
                    quantity,
                },
            ) => Some((**quantity).clone()),
            (TensorShape::Vector3, Type::Vector { n: 3, quantity }) => Some((**quantity).clone()),
            (
                TensorShape::Vector3,
                Type::Tensor {
                    rank: 1,
                    n: 3,
                    quantity,
                },
            ) => Some((**quantity).clone()),
            _ => None,
        }
    }
}

/// Extract `(&domain_type, &codomain_type, &SampledField)` from a
/// `Value::Field` whose `source` is `Sampled` and whose `lambda` slot holds
/// a `Value::SampledField`. Returns `None` on any mismatch:
///   - value is not `Value::Field`
///   - `source` is not `FieldSourceKind::Sampled`
///   - `lambda` does not hold a `Value::SampledField`
///
/// Used by both `envelope_reduce` and `linear_combine` to avoid duplicating
/// the three-level match pattern. Returning borrows avoids cloning the
/// (potentially large) data buffer — callers only clone lightweight metadata
/// (`bounds_min/max`, `spacing`, `axis_grids`) when constructing output.
pub(super) fn as_sampled_field(v: &Value) -> Option<(&Type, &Type, &SampledField)> {
    match v {
        Value::Field {
            source: FieldSourceKind::Sampled,
            lambda,
            domain_type,
            codomain_type,
        } => match lambda.as_ref() {
            Value::SampledField(sf) => Some((domain_type, codomain_type, sf)),
            _ => None,
        },
        _ => None,
    }
}

/// Composite metadata-equality predicate used by `envelope_reduce`'s and
/// `linear_combine`'s per-case validation loops. Returns `false` on any of:
///   - grid mismatch (`SampledField::same_grid` — kind, axis_grids, bounds,
///     spacing, interpolation; field names are ignored)
///   - data-length mismatch, so per-index pairing never truncates a payload
///   - domain-type mismatch
///   - codomain-type mismatch
pub(super) fn metadata_matches(
    reference: &SampledField,
    candidate: &SampledField,
    ref_domain: &Type,
    ref_codomain: &Type,
    candidate_domain: &Type,
    candidate_codomain: &Type,
) -> bool {
    candidate_domain == ref_domain
        && candidate_codomain == ref_codomain
        && reference.same_grid(candidate)
        && reference.data.len() == candidate.data.len()
}
