//! The refusals the two trajectory composers share, and the one Error each is
//! reported as.

use reify_core::{Diagnostic, DiagnosticCode};
use reify_ir::arg_acceptance::FieldRejection;

use super::shaper::ShaperError;
use super::simulate::ParticipationMismatch;

/// Why a trajectory composer (`trampoline::simulate_trajectory_value` or
/// `input_shape::input_shape_value`) refused its input rather than computing a
/// result.
#[derive(Debug, Clone, PartialEq)]
pub enum TrajectoryInputFault {
    /// A present field (on the shaper, an actuator limit, or a waypoint's `t`)
    /// its declared dimension refuses.
    Rejected(FieldRejection),
    /// A shaper that is malformed for any other reason the caller must fix: a
    /// missing declared field, a value of the wrong shape, or a structure that
    /// is not a shaper. Reported as the coded `ComputeInputMalformed` Error.
    Malformed(ShaperError),
    /// A TOTS-arm profile joint, by index, that no `actuator_limits` entry
    /// bounds: the joint is never solved against a substituted bound. Reported
    /// as the coded `TotsJointUncovered` Error.
    UncoveredJoint(usize),
    /// A mode whose joint participation does not have one entry per mechanism
    /// DOF: a per-node mode shape, or an unreadable one. Reported as the coded
    /// `ModalParticipationMismatch` Error.
    ParticipationMismatch(ParticipationMismatch),
}

impl TrajectoryInputFault {
    /// The one Error `builtin`'s caller reports for this fault: the coded
    /// `DimensionedArgRejected` for a refused field, the coded
    /// `ComputeInputMalformed` for a malformed shaper, the coded
    /// `TotsJointUncovered` naming `actuator_limits` and the joint index for an
    /// uncovered joint, and the coded `ModalParticipationMismatch` naming the
    /// mode, its entry count and the DOF count for a participation mismatch.
    pub fn to_error(&self, builtin: &str) -> Diagnostic {
        match self {
            TrajectoryInputFault::Rejected(rejection) => rejection.to_error(builtin),
            TrajectoryInputFault::Malformed(error) => {
                Diagnostic::error(format!("{builtin}: {error}"))
                    .with_code(DiagnosticCode::ComputeInputMalformed)
            }
            TrajectoryInputFault::UncoveredJoint(joint) => Diagnostic::error(format!(
                "{builtin}: actuator_limits has no entry for profile joint {joint}; a TOTS \
                 shaper solves only the joints an actuator limit bounds"
            ))
            .with_code(DiagnosticCode::TotsJointUncovered),
            TrajectoryInputFault::ParticipationMismatch(mismatch) => {
                Diagnostic::error(format!("{builtin}: {mismatch}"))
                    .with_code(DiagnosticCode::ModalParticipationMismatch)
            }
        }
    }
}

impl From<FieldRejection> for TrajectoryInputFault {
    fn from(rejection: FieldRejection) -> Self {
        TrajectoryInputFault::Rejected(rejection)
    }
}

impl From<ParticipationMismatch> for TrajectoryInputFault {
    fn from(mismatch: ParticipationMismatch) -> Self {
        TrajectoryInputFault::ParticipationMismatch(mismatch)
    }
}
