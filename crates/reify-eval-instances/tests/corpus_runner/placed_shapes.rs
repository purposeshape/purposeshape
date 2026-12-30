//! The shape a scenario gives, and what it is below the placements of subs
//! (docs/prds/geometry-on-the-core.md 5.5). A scenario builds what it
//! expects by these from the placements the host answers, so it writes no
//! placed form out. This module holds no test, so no scenario file imports
//! from another.

use reify_expr::transform_inverse::inverse_transform;
use reify_ir::{GeometryDescription, Value};

use crate::ordered_answers::mm;

/// The box of `side` millimetres.
pub fn cube(side: f64) -> GeometryDescription {
    GeometryDescription::operation("box", vec![mm(side), mm(side), mm(side)])
        .expect("`box` of three lengths is a description")
}

/// `shape` placed by `at`, what the placement of a sub answers.
pub fn placed_by(at: &Value, shape: GeometryDescription) -> GeometryDescription {
    GeometryDescription::placed(at.clone(), shape).expect("a sub's placement is a transform")
}

/// `shape` re-expressed below the placements `through`, outermost first
/// (Q22): placed by the inverse of each, so the innermost's is outermost.
pub fn re_expressed(through: &[Value], shape: GeometryDescription) -> GeometryDescription {
    through.iter().fold(shape, |shape, at| {
        let inverse = inverse_transform(at).expect("a sub's placement has an inverse");
        placed_by(&inverse, shape)
    })
}
