//! The modal family's `ModalResult` and `Mode` values: their one builder pair
//! (`docs/prds/v0_6/trampoline-decode-and-result-build.md` §4 C3, ζ #8693).
//! Every modal producer builds through it.

use reify_core::DimensionVector;
use reify_ir::{StructureInstanceData, Value};

/// The stdlib structure [`build_modal_result`] writes.
pub(crate) const MODAL_RESULT: &str = "ModalResult";
/// The stdlib structure [`build_mode`] writes.
pub(crate) const MODE: &str = "Mode";

/// One `Mode`. A `None` is the honest `Undef` of a path that cannot compute that
/// field: the lumped mechanism model has no per-node shape and no spatial
/// direction to project a participation mass onto.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ModeParts {
    pub(crate) frequency_hz: f64,
    /// One dimensionless displacement per mesh node, in node order.
    pub(crate) shape: Option<Vec<[f64; 3]>>,
    pub(crate) participation_mass: Option<f64>,
    pub(crate) damping_ratio: f64,
}

/// One `ModalResult`. Its `part` and `topology` are not parts: no producer can
/// supply either today, so [`build_modal_result`] writes both itself.
#[derive(Debug, Clone)]
pub(crate) struct ModalResultParts {
    pub(crate) modes: Vec<ModeParts>,
    /// Applied, from the support realization; sourced from the decoded
    /// `ModalOptions` echo until S16 ξ #9120 lands `DirichletRealization.applied`.
    pub(crate) boundary_conditions: Value,
    /// Applied, from the damping plan; sourced from the decoded `ModalOptions`
    /// echo until S16 ξ #9120 lands the plans' applied descriptor.
    pub(crate) damping: Value,
    pub(crate) mass_matrix_norm: f64,
    pub(crate) stiffness_matrix_norm: f64,
}

/// A registry-free `type_name` instance writing exactly `fields` (C5).
fn registry_free_instance<const N: usize>(type_name: &str, fields: [(&str, Value); N]) -> Value {
    Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        type_name,
        fields
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )))
}

/// The `Mode` value of `parts`.
pub(crate) fn build_mode(parts: ModeParts) -> Value {
    let shape = parts.shape.map_or(Value::Undef, |nodes| {
        Value::List(
            nodes
                .into_iter()
                .map(|node| Value::Vector(node.map(Value::Real).to_vec()))
                .collect(),
        )
    });
    registry_free_instance(
        MODE,
        [
            (
                "frequency",
                Value::Scalar {
                    si_value: parts.frequency_hz,
                    dimension: DimensionVector::FREQUENCY,
                },
            ),
            ("shape", shape),
            (
                "participation_mass",
                parts.participation_mass.map_or(Value::Undef, Value::Real),
            ),
            ("damping_ratio", Value::Real(parts.damping_ratio)),
        ],
    )
}

/// The `ModalResult` value of `parts`, its `modes` each built by [`build_mode`].
pub(crate) fn build_modal_result(parts: ModalResultParts) -> Value {
    registry_free_instance(
        MODAL_RESULT,
        [
            ("part", placeholder_part()),
            (
                "modes",
                Value::List(parts.modes.into_iter().map(build_mode).collect()),
            ),
            ("boundary_conditions", parts.boundary_conditions),
            ("damping", parts.damping),
            ("mass_matrix_norm", Value::Real(parts.mass_matrix_norm)),
            (
                "stiffness_matrix_norm",
                Value::Real(parts.stiffness_matrix_norm),
            ),
            // The undeclared write owned by #7097 (C3 inv 3 / D4): no producer
            // carries an attributed mesh, so there is no topology to report.
            ("topology", Value::Undef),
        ],
    )
}

/// Opaque `Part` placeholder: a zero-field `Part` instance. Every production
/// producer of a modal `.part` field writes it until `.part` converges on the
/// analysed body's `GeometryHandleRef` join key, which #7097 owns.
pub(crate) fn placeholder_part() -> Value {
    registry_free_instance("Part", [])
}

#[cfg(test)]
mod tests;
