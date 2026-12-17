//! The `ElasticResult` value: its one builder and that builder's strict inverse
//! (`docs/prds/v0_6/trampoline-decode-and-result-build.md` §4 C3/C4, ε #8690).
//! Every producer of an `ElasticResult` builds through it, and the persistent
//! cache's bridge decodes through it.

use reify_core::DimensionVector;
use reify_ir::field_disposition::{AllowlistedField, DegradedField, FieldDispositionDeclaration};
use reify_ir::{PersistentMap, StructureInstanceData, Value};
use reify_solver_elastic::{BudgetReason, ConvergenceStatus};

/// The stdlib structure [`build_elastic_result`] writes.
const ELASTIC_RESULT: &str = "ElasticResult";

/// The a-posteriori error-estimation outcome an `ElasticResult` reports.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AposterioriParts {
    pub(crate) convergence_status: ConvergenceStatus,
    /// The bare error-indicator `Field`; `None` when no estimate was computed.
    pub(crate) error_indicator: Option<Value>,
    pub(crate) global_relative_energy_error: Option<f64>,
}

impl AposterioriParts {
    /// The outcome of a solve that ran no refinement loop: trivially converged,
    /// with no estimate (task 2998).
    pub(crate) fn single_shot() -> Self {
        Self {
            convergence_status: ConvergenceStatus::Converged {
                final_indicator: 0.0,
            },
            error_indicator: None,
            global_relative_energy_error: None,
        }
    }
}

/// One `ElasticResult`, a field per declared param. A channel a path cannot
/// compute is the honest `Value::Undef`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ElasticResultParts {
    pub(crate) displacement: Value,
    pub(crate) stress: Value,
    pub(crate) divergence: Value,
    pub(crate) gradient: Value,
    pub(crate) curl: Value,
    pub(crate) rotation: Value,
    pub(crate) shear_angles: Value,
    pub(crate) frame: Value,
    pub(crate) shell_channels: Value,
    /// Pa.
    pub(crate) max_von_mises: f64,
    pub(crate) converged: bool,
    pub(crate) iterations: u32,
    pub(crate) warm_started: bool,
    pub(crate) aposteriori: AposterioriParts,
}

impl ElasticResultParts {
    /// A cold, non-adaptive solve that computed only `displacement` and
    /// `stress`.
    pub(crate) fn single_shot(
        displacement: Value,
        stress: Value,
        max_von_mises: f64,
        converged: bool,
        iterations: u32,
    ) -> Self {
        Self {
            displacement,
            stress,
            divergence: Value::Undef,
            gradient: Value::Undef,
            curl: Value::Undef,
            rotation: Value::Undef,
            shear_angles: Value::Undef,
            frame: Value::Undef,
            shell_channels: Value::Undef,
            max_von_mises,
            converged,
            iterations,
            warm_started: false,
            aposteriori: AposterioriParts::single_shot(),
        }
    }
}

/// The `ElasticResult` value of `parts`.
pub(crate) fn build_elastic_result(parts: &ElasticResultParts) -> Value {
    let aposteriori = &parts.aposteriori;
    let fields: PersistentMap<String, Value> = [
        ("displacement", parts.displacement.clone()),
        ("stress", parts.stress.clone()),
        ("divergence", parts.divergence.clone()),
        ("gradient", parts.gradient.clone()),
        ("curl", parts.curl.clone()),
        ("rotation", parts.rotation.clone()),
        ("shear_angles", parts.shear_angles.clone()),
        ("frame", parts.frame.clone()),
        ("shell_channels", parts.shell_channels.clone()),
        (
            "max_von_mises",
            Value::Scalar {
                si_value: parts.max_von_mises,
                dimension: DimensionVector::PRESSURE,
            },
        ),
        ("converged", Value::Bool(parts.converged)),
        ("iterations", Value::Int(i64::from(parts.iterations))),
        ("warm_started", Value::Bool(parts.warm_started)),
        (
            "convergence_status",
            convergence_status_to_value(&aposteriori.convergence_status),
        ),
        (
            "error_indicator",
            Value::Option(aposteriori.error_indicator.clone().map(Box::new)),
        ),
        (
            "global_relative_energy_error",
            Value::Option(
                aposteriori
                    .global_relative_energy_error
                    .map(|error| Box::new(Value::Real(error))),
            ),
        ),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_string(), value))
    .collect();
    Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        ELASTIC_RESULT,
        fields,
    )))
}

/// INV-PD-2's C1′ declaration for the `ElasticResult` `solver::elastic_static`
/// builds on its tet, shell and adaptive arms and replays from the persistent
/// cache. A channel one arm cannot compute is the honest `Undef` on that arm
/// only: the tet arm writes every derivative channel and `shell_channels`
/// `Undef`, the shell arm `displacement` and the derivative channels. The
/// two optional estimates are `none` when no a-posteriori estimate was made.
/// `frame` is `Undef` on every arm, the persisted replay included, for two
/// different reasons. On the tet arm it is not applicable: tet stress is
/// already global Cartesian, and #7884 owns moving that `Undef` to `none`. On
/// the shell arm the value exists but is dropped. The solve computes the
/// per-element local→global frames (reify-compute-contract
/// `ShellChannels.frame`), but `elastic_static::shell_channels_to_value`
/// builds the `ShellStress` without them, and the persisted replay stores no
/// frames. The "task θ" the shell arm's comment names was #3598, which has
/// landed, so no live task surfaces them. Follow-up ticket
/// tkt_0RY7TWRA25BCV6YVTVNF3HARCD, filed by #7101, asks for one, together
/// with correcting `solver_elastic.ri`'s claim that the engine populates the
/// shell frame. `convergence_status` is the success-asserting `Converged`
/// with a zero final indicator on every non-adaptive or declined solve, which
/// #8266 owns.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by elastic_result's every_elastic_result_disposition_declaration_holds via compute_targets::test_support::assert_declarations_hold and by the PVAC gate (#7102)
pub(crate) const SOLVER_ELASTIC_STATIC_ELASTIC_RESULT_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "solver::elastic_static",
    structure: "ElasticResult",
    populated: &[
        "displacement",
        "stress",
        "divergence",
        "gradient",
        "curl",
        "rotation",
        "shear_angles",
        "shell_channels",
        "max_von_mises",
        "converged",
        "iterations",
        "warm_started",
        "error_indicator",
        "global_relative_energy_error",
    ],
    degraded: &[
        DegradedField { field: "frame", reason: "tet stress is already global Cartesian, and the shell arm drops the per-element local frames its solve computes before the value is built", upgrade: None },
    ],
    allowlisted: &[
        AllowlistedField { field: "convergence_status", owner: 8266 },
    ],
};

/// INV-PD-2's C1′ declaration for the `ShellStress` `solver::elastic_static`
/// writes into `ElasticResult.shell_channels` on its shell arm
/// (`elastic_static::shell_channels_to_value`): `mid` is the result's
/// `stress` field, `top` and `bottom` the MITC3+ layer stresses.
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by elastic_result's every_elastic_result_disposition_declaration_holds via compute_targets::test_support::assert_declarations_hold and by the PVAC gate (#7102)
pub(crate) const SOLVER_ELASTIC_STATIC_SHELL_STRESS_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "solver::elastic_static",
    structure: "ShellStress",
    populated: &[
        "mid",
        "top",
        "bottom",
    ],
    degraded: &[],
    allowlisted: &[],
};

/// INV-PD-2's C1′ declaration for the pre-stress `ElasticResult`
/// `solver::buckling` writes into `BucklingResult.pre_stress`, live and on
/// cache replay, through [`ElasticResultParts::single_shot`]. `converged` is
/// the pre-stress solve's true outcome: the kernel's pre-stress CG asserts
/// convergence before it returns. `warm_started` is false by design
/// (esc-8690-1). `iterations` is the `0` the kernel's missing CG count leaves
/// (#7884), and `convergence_status` the success-asserting default (#8266).
#[rustfmt::skip]
#[cfg_attr(not(test), expect(dead_code, reason = "gate-only (D2): read by its partition test and the PVAC gate, never by production code"))]
// G-allow: gate-only declaration (D2), consumed by elastic_result's every_elastic_result_disposition_declaration_holds via compute_targets::test_support::assert_declarations_hold and by the PVAC gate (#7102)
pub(crate) const SOLVER_BUCKLING_ELASTIC_RESULT_DISPOSITIONS: FieldDispositionDeclaration = FieldDispositionDeclaration {
    producer: "solver::buckling",
    structure: "ElasticResult",
    populated: &[
        "displacement",
        "stress",
        "max_von_mises",
        "converged",
        "warm_started",
        "error_indicator",
        "global_relative_energy_error",
    ],
    degraded: &[
        DegradedField { field: "divergence", reason: "the single-shot pre-stress resample computes only displacement and stress, never the displacement gradient", upgrade: None },
        DegradedField { field: "gradient", reason: "the single-shot pre-stress resample computes only displacement and stress, never the displacement gradient", upgrade: None },
        DegradedField { field: "curl", reason: "the single-shot pre-stress resample computes only displacement and stress, never the displacement gradient", upgrade: None },
        DegradedField { field: "rotation", reason: "the single-shot pre-stress resample computes only displacement and stress, never the displacement gradient", upgrade: None },
        DegradedField { field: "shear_angles", reason: "the single-shot pre-stress resample computes only displacement and stress, never the displacement gradient", upgrade: None },
        DegradedField { field: "frame", reason: "the pre-stress column is a tet mesh whose stress is already global Cartesian, so no per-element frame exists", upgrade: None },
        DegradedField { field: "shell_channels", reason: "the pre-stress column is a tet mesh with no mid-surface or thickness axis, so it has no through-thickness layers", upgrade: None },
    ],
    allowlisted: &[
        AllowlistedField { field: "iterations", owner: 7884 },
        AllowlistedField { field: "convergence_status", owner: 8266 },
    ],
};

/// The inverse of [`build_elastic_result`]: `None` unless `value` is an
/// `ElasticResult` writing every declared field in the shape the builder
/// writes.
pub(crate) fn elastic_result_from_value(value: &Value) -> Option<ElasticResultParts> {
    let Value::StructureInstance(data) = value else {
        return None;
    };
    if data.type_name != ELASTIC_RESULT {
        return None;
    }
    let field = |name: &str| data.fields.get(name);
    let channel = |name: &str| field(name).cloned();
    let max_von_mises = match field("max_von_mises")? {
        Value::Scalar {
            si_value,
            dimension,
        } if *dimension == DimensionVector::PRESSURE => *si_value,
        _ => return None,
    };
    let Value::Bool(converged) = field("converged")? else {
        return None;
    };
    let Value::Int(iterations) = field("iterations")? else {
        return None;
    };
    let iterations = u32::try_from(*iterations).ok()?;
    let Value::Bool(warm_started) = field("warm_started")? else {
        return None;
    };
    let Value::Option(error_indicator) = field("error_indicator")? else {
        return None;
    };
    let global_relative_energy_error = match field("global_relative_energy_error")? {
        Value::Option(None) => None,
        Value::Option(Some(error)) => match error.as_ref() {
            Value::Real(error) => Some(*error),
            _ => return None,
        },
        _ => return None,
    };
    Some(ElasticResultParts {
        displacement: channel("displacement")?,
        stress: channel("stress")?,
        divergence: channel("divergence")?,
        gradient: channel("gradient")?,
        curl: channel("curl")?,
        rotation: channel("rotation")?,
        shear_angles: channel("shear_angles")?,
        frame: channel("frame")?,
        shell_channels: channel("shell_channels")?,
        max_von_mises,
        converged: *converged,
        iterations,
        warm_started: *warm_started,
        aposteriori: AposterioriParts {
            convergence_status: value_to_convergence_status(field("convergence_status")?)?,
            error_indicator: error_indicator.as_deref().cloned(),
            global_relative_energy_error,
        },
    })
}

/// Map a Rust [`BudgetReason`] to the DSL `enum BudgetReason` bare (empty-
/// payload) `Value::Enum` (task 4902), 1:1 with the variant names declared in
/// `solver_elastic.ri`.
fn budget_reason_to_value(reason: &BudgetReason) -> Value {
    let variant = match reason {
        BudgetReason::TargetMissed => "TargetMissed",
        BudgetReason::MaxIterations => "MaxIterations",
        BudgetReason::MaxDofs => "MaxDofs",
        BudgetReason::Stalled => "Stalled",
    };
    Value::Enum {
        type_name: "BudgetReason".to_string(),
        variant: variant.to_string(),
        payload: vec![],
    }
}

/// Map a Rust [`ConvergenceStatus`] to the DSL `enum ConvergenceStatus`
/// data-carrying `Value::Enum` (task 4902), 1:1 with `solver_elastic.ri`:
/// `Converged { final_indicator: Real }` and
/// `NotConverged { reason: BudgetReason }` (the `reason` payload nests
/// [`budget_reason_to_value`]).
fn convergence_status_to_value(status: &ConvergenceStatus) -> Value {
    match status {
        ConvergenceStatus::Converged { final_indicator } => Value::Enum {
            type_name: "ConvergenceStatus".to_string(),
            variant: "Converged".to_string(),
            payload: vec![("final_indicator".to_string(), Value::Real(*final_indicator))],
        },
        ConvergenceStatus::NotConverged { reason } => Value::Enum {
            type_name: "ConvergenceStatus".to_string(),
            variant: "NotConverged".to_string(),
            payload: vec![("reason".to_string(), budget_reason_to_value(reason))],
        },
    }
}

/// Inverse of [`budget_reason_to_value`]: map a bare (empty-payload)
/// `Value::Enum` `BudgetReason` back to a Rust [`BudgetReason`] (task #4942).
/// Returns `None` for any other `Value` shape or an unrecognised variant name.
fn value_to_budget_reason(v: &Value) -> Option<BudgetReason> {
    match v {
        Value::Enum { variant, .. } => match variant.as_str() {
            "TargetMissed" => Some(BudgetReason::TargetMissed),
            "MaxIterations" => Some(BudgetReason::MaxIterations),
            "MaxDofs" => Some(BudgetReason::MaxDofs),
            "Stalled" => Some(BudgetReason::Stalled),
            _ => None,
        },
        _ => None,
    }
}

/// Inverse of [`convergence_status_to_value`]: map the DSL `enum
/// ConvergenceStatus` data-carrying `Value::Enum` back to a Rust
/// [`ConvergenceStatus`] (task #4942). Returns `None` for any other `Value`
/// shape, an unrecognised variant name, a missing/malformed
/// `Converged.final_indicator` payload, or a missing/unrecognised
/// `NotConverged.reason` payload (via [`value_to_budget_reason`]).
fn value_to_convergence_status(v: &Value) -> Option<ConvergenceStatus> {
    let Value::Enum {
        variant, payload, ..
    } = v
    else {
        return None;
    };
    match variant.as_str() {
        "Converged" => match payload.iter().find(|(k, _)| k == "final_indicator") {
            Some((_, Value::Real(r))) => Some(ConvergenceStatus::Converged {
                final_indicator: *r,
            }),
            _ => None,
        },
        "NotConverged" => {
            let reason_val = payload
                .iter()
                .find(|(k, _)| k == "reason")
                .map(|(_, v)| v)?;
            Some(ConvergenceStatus::NotConverged {
                reason: value_to_budget_reason(reason_val)?,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;
