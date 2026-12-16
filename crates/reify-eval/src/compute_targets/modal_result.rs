//! The modal family's `ModalResult` and `Mode` values: their one builder pair
//! and its inverse decode (`docs/prds/v0_6/trampoline-decode-and-result-build.md`
//! §4 C3, ζ #8693). Every modal producer builds through it, and every reader of a
//! `ModalResult`'s modes decodes through it. Each producer's field dispositions
//! for both structures are declared beside the builders (INV-PD-2 C1′,
//! `docs/prds/v0_6/result-field-vacuity-closure.md` §4).

use reify_core::DimensionVector;
use reify_ir::field_disposition::{
    AllowlistedField, DegradedField, FieldDispositionDeclaration, UndeclaredWrite,
};
use reify_ir::{StructureInstanceData, Value};

use crate::arg_acceptance::{dimensionless_spec, frequency_spec};
use crate::compute_targets::stdlib_inputs::{
    DecodeFailure, DecodeStdlibInput, InputDecodeError, read_vec3, required_field, required_value,
    structure_fields,
};

/// The stdlib structure [`build_modal_result`] writes.
const MODAL_RESULT: &str = "ModalResult";
/// The stdlib structure [`build_mode`] writes.
const MODE: &str = "Mode";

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
            (MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE.field, Value::Undef),
        ],
    )
}

/// PVAC C1′-2's registry entry for the one field [`build_modal_result`] writes
/// that `ModalResult` does not declare: `topology`, always `Undef` because no
/// producer carries an attributed mesh, owned by #7097.
#[rustfmt::skip]
pub(crate) const MODAL_RESULT_TOPOLOGY_UNDECLARED_WRITE: UndeclaredWrite = UndeclaredWrite { structure: "ModalResult", field: "topology", owner: 7097 };

/// Opaque `Part` placeholder: a zero-field `Part` instance. Every production
/// producer of a modal `.part` field writes it until `.part` converges on the
/// analysed body's `GeometryHandleRef` join key, which #7097 owns.
pub(crate) fn placeholder_part() -> Value {
    registry_free_instance("Part", [])
}

/// INV-PD-2's C1′ declaration for the `ModalResult` `modal::free_vibration`
/// builds: `boundary_conditions` and `damping` echo the decoded `ModalOptions`
/// (S15 K5-4).
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by modal_result's disposition partition test via reify_test_support::result_parity::disposition_partition and by the PVAC gate (#7102)
pub(crate) const FREE_VIBRATION_MODAL_RESULT_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "modal::free_vibration",
    structure: "ModalResult",
    populated: &[
        "modes",
        "boundary_conditions",
        "damping",
        "mass_matrix_norm",
        "stiffness_matrix_norm",
    ],
    degraded: &[],
    allowlisted: &[
        AllowlistedField { field: "part", owner: 7097 },
    ],
};

/// INV-PD-2's C1′ declaration for the `Mode`s `modal::free_vibration` builds.
/// A mode index the eigensolve leaves without a shape or participation entry
/// builds the honest `Undef`: an input-conditional absence `populated` admits.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by modal_result's disposition partition test via reify_test_support::result_parity::disposition_partition and by the PVAC gate (#7102)
pub(crate) const FREE_VIBRATION_MODE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "modal::free_vibration",
    structure: "Mode",
    populated: &[
        "frequency",
        "shape",
        "participation_mass",
        "damping_ratio",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the `ModalResult` `modal::mechanism_modal`
/// builds: `damping` echoes the caller's descriptor, `Undef` when none was
/// supplied; the norms are the Frobenius norms of the physical lumped M and K,
/// excluding the anchor DOF.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by modal_result's disposition partition test via reify_test_support::result_parity::disposition_partition and by the PVAC gate (#7102)
pub(crate) const MECHANISM_MODAL_MODAL_RESULT_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "modal::mechanism_modal",
    structure: "ModalResult",
    populated: &[
        "modes",
        "damping",
        "mass_matrix_norm",
        "stiffness_matrix_norm",
    ],
    degraded: &[
        DegradedField { field: "boundary_conditions", reason: "the joint tree, not a Support, constrains the lumped solve, so an empty list or an echo of the caller's supports would misreport it", upgrade: None },
    ],
    allowlisted: &[
        AllowlistedField { field: "part", owner: 7097 },
    ],
};

/// INV-PD-2's C1′ declaration for the `Mode`s `modal::mechanism_modal` builds.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by modal_result's disposition partition test via reify_test_support::result_parity::disposition_partition and by the PVAC gate (#7102)
pub(crate) const MECHANISM_MODAL_MODE_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "modal::mechanism_modal",
    structure: "Mode",
    populated: &[
        "frequency",
        "damping_ratio",
    ],
    degraded: &[
        DegradedField { field: "shape", reason: "the lumped eigenvector is one scalar generalized coordinate per spanning-tree body, with no per-node Vector3 displacement field", upgrade: None },
        DegradedField { field: "participation_mass", reason: "it projects onto ModalOptions.reference_direction, but the lumped DOFs carry no spatial direction to project onto", upgrade: None },
    ],
    allowlisted: &[],
};

/// The inverse of [`build_mode`]: every declared field is read, and an `Undef`
/// `shape` or `participation_mass` decodes to `None`.
impl DecodeStdlibInput for ModeParts {
    const STRUCTURE: &'static str = MODE;

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        let shape = match required_value(data, MODE, "shape")? {
            Value::Undef => None,
            Value::List(nodes) => Some(
                nodes
                    .iter()
                    .map(|node| read_vec3(node, MODE, Some("shape"), &dimensionless_spec()))
                    .collect::<Result<_, _>>()?,
            ),
            other => {
                return Err(InputDecodeError::wrong_shape(
                    MODE,
                    Some("shape"),
                    "a list of Vector3",
                    format!("{other:?}"),
                ));
            }
        };
        let participation_mass = match required_value(data, MODE, "participation_mass")? {
            Value::Undef => None,
            _ => Some(required_field(
                data,
                MODE,
                "participation_mass",
                &dimensionless_spec(),
            )?),
        };
        Ok(Self {
            frequency_hz: required_field(data, MODE, "frequency", &frequency_spec())?,
            shape,
            participation_mass,
            damping_ratio: required_field(data, MODE, "damping_ratio", &dimensionless_spec())?,
        })
    }
}

/// The modes of a `ModalResult`: its `modes`, a non-empty list of `Mode`, each
/// decoded by [`ModeParts`]' decode. A non-structure, an absent `modes`, or a
/// `modes` that is not a non-empty list is malformed input; an `Undef` `modes`
/// is unresolved.
pub(crate) fn decode_modal_result_modes(
    modal_result: &Value,
) -> Result<Vec<ModeParts>, InputDecodeError> {
    const MODES: &str = "modes";
    let data = structure_fields(modal_result, MODAL_RESULT)?;
    match required_value(data, MODAL_RESULT, MODES)? {
        Value::List(modes) if !modes.is_empty() => modes.iter().map(ModeParts::decode).collect(),
        Value::Undef => Err(InputDecodeError::new(
            MODAL_RESULT,
            Some(MODES),
            DecodeFailure::Unresolved,
        )),
        Value::List(_) => Err(InputDecodeError::wrong_shape(
            MODAL_RESULT,
            Some(MODES),
            "at least one Mode",
            "an empty list".to_string(),
        )),
        other => Err(InputDecodeError::wrong_shape(
            MODAL_RESULT,
            Some(MODES),
            "a list of Mode",
            format!("{other:?}"),
        )),
    }
}

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;
