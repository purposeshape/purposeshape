//! The placement read shared by every coordinate-addressed kind
//! (coordinate-target-fea C2/C9): its `at` and `radius`, decoded to a
//! [`PointTarget`], with a placement field that cannot place the item
//! labelled by the kind, the item's list index and the field
//! ([`DecodeFailure::PointTargetFieldInvalid`](super::DecodeFailure)).

use reify_ir::StructureInstanceData;

use super::{InputDecodeError, read_point3, required_field, required_value};
use crate::arg_acceptance::length_spec;
use crate::compute_targets::node_patch::PointTarget;

/// The placement field naming the point a coordinate kind acts at.
const AT: &str = "at";
/// The placement field naming the patch radius around `at`.
const RADIUS: &str = "radius";

/// The placement of the coordinate kind `kind`, the item `index` (0-based)
/// of its list: `at` a finite `Point3<Length>`, `radius` a finite,
/// non-negative `Length`. The stdlib declares no radius constraint (a
/// template constraint checks only the template default), so the refusal of
/// a negative radius lives here.
///
/// A missing, wrong-arity or non-finite field is a
/// `PointTargetFieldInvalid` at `index`, labelled at the item's
/// construction site; a wrong dimension stays `Rejected` and an `Undef`
/// stays `Unresolved` ([`InputDecodeError::at_list_index`]).
pub(crate) fn decode_point_target(
    data: &StructureInstanceData,
    kind: &'static str,
    index: usize,
) -> Result<PointTarget, InputDecodeError> {
    let span = data.source_span();
    placement(data, kind)
        .map(|(at, radius)| PointTarget { at, radius, span })
        .map_err(|err| err.at_list_index(index, span))
}

/// `at` and `radius`, each failure at `<kind>.<field>`.
fn placement(
    data: &StructureInstanceData,
    kind: &'static str,
) -> Result<([f64; 3], f64), InputDecodeError> {
    let at = read_point3(
        required_value(data, kind, AT)?,
        kind,
        Some(AT),
        &length_spec(),
    )?;
    let radius = required_field(data, kind, RADIUS, &length_spec())?;
    if !(radius.is_finite() && radius >= 0.0) {
        return Err(InputDecodeError::wrong_shape(
            kind,
            Some(RADIUS),
            "a non-negative finite Length",
            radius.to_string(),
        ));
    }
    Ok((at, radius))
}
