use std::sync::atomic::AtomicBool;

use reify_core::DimensionVector;
use reify_ir::{
    InterpolationKind, PersistentMap, SampledField, SampledGridKind, StructureInstanceData,
    StructureTypeId, Value,
};
use reify_solver_elastic::{BudgetReason, ConvergenceStatus};

use reify_test_support::field_honesty::degraded_fields_are_undef;

use super::test_support::assert_elastic_result_parity;
use super::{
    AposterioriParts, ElasticResultParts, SOLVER_BUCKLING_ELASTIC_RESULT_DISPOSITIONS,
    SOLVER_ELASTIC_STATIC_ELASTIC_RESULT_DISPOSITIONS,
    SOLVER_ELASTIC_STATIC_SHELL_STRESS_DISPOSITIONS, budget_reason_to_value, build_elastic_result,
    convergence_status_to_value, elastic_result_from_value, value_to_budget_reason,
    value_to_convergence_status,
};
use crate::compute_targets::test_support::assert_declarations_hold;
use crate::compute_targets::{
    sampled_disp_field, sampled_error_indicator_field, sampled_stress_field,
};

/// A one-cell Regular3D grid named `name`, carrying `data`.
fn grid_field(name: &str, data: Vec<f64>) -> SampledField {
    SampledField {
        name: name.to_string(),
        kind: SampledGridKind::Regular3D,
        bounds_min: vec![0.0, 0.0, 0.0],
        bounds_max: vec![1.0, 2.0, 3.0],
        spacing: vec![1.0, 2.0, 3.0],
        axis_grids: vec![vec![0.0, 1.0], vec![0.0, 2.0], vec![0.0, 3.0]],
        interpolation: InterpolationKind::Linear,
        data,
        oob_emitted: AtomicBool::new(false),
    }
}

fn displacement() -> Value {
    sampled_disp_field(grid_field("displacement", vec![0.25; 8 * 3]))
}

fn stress() -> Value {
    sampled_stress_field(grid_field("stress", vec![1.5e6; 8 * 9]))
}

fn single_shot_parts() -> ElasticResultParts {
    ElasticResultParts::single_shot(displacement(), stress(), 42.0, true, 7)
}

fn adaptive_parts() -> ElasticResultParts {
    ElasticResultParts {
        warm_started: true,
        aposteriori: AposterioriParts {
            convergence_status: ConvergenceStatus::NotConverged {
                reason: BudgetReason::MaxDofs,
            },
            error_indicator: Some(sampled_error_indicator_field(grid_field(
                "error_indicator",
                vec![3.0e4; 8],
            ))),
            global_relative_energy_error: Some(0.03),
        },
        ..ElasticResultParts::single_shot(displacement(), stress(), 9.5e6, false, 1000)
    }
}

fn fields_of(value: &Value) -> &PersistentMap<String, Value> {
    match value {
        Value::StructureInstance(data) => &data.fields,
        other => panic!("expected an ElasticResult StructureInstance, got {other:?}"),
    }
}

#[test]
fn build_elastic_result_mints_a_registry_free_instance_writing_the_declared_fields() {
    let value = build_elastic_result(&single_shot_parts());
    let Value::StructureInstance(data) = &value else {
        panic!("expected a StructureInstance, got {value:?}");
    };
    assert_eq!(data.type_name, "ElasticResult");
    assert_eq!(data.type_id, StructureTypeId::REGISTRY_FREE);
    assert_eq!(data.version, 1);
    assert_elastic_result_parity(&value);
}

#[test]
fn elastic_result_from_value_inverts_build_elastic_result() {
    for (label, parts) in [
        ("single-shot", single_shot_parts()),
        ("adaptive", adaptive_parts()),
    ] {
        assert_eq!(
            elastic_result_from_value(&build_elastic_result(&parts)),
            Some(parts),
            "{label}"
        );
    }
}

#[test]
fn elastic_result_from_value_rejects_a_non_structure_instance() {
    assert_eq!(elastic_result_from_value(&Value::Real(1.0)), None);
}

#[test]
fn elastic_result_from_value_rejects_another_structure() {
    let Value::StructureInstance(data) = build_elastic_result(&single_shot_parts()) else {
        unreachable!("build_elastic_result mints a StructureInstance")
    };
    let other = Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        "BucklingResult",
        data.fields.clone(),
    )));
    assert_eq!(elastic_result_from_value(&other), None);
}

/// The 6-key shape buckling's pre_stress carried before task 8690 lacks ten
/// declared keys, so it is no ElasticResult the builder wrote.
#[test]
fn elastic_result_from_value_rejects_a_value_missing_a_declared_key() {
    let six_keys: PersistentMap<String, Value> = [
        ("displacement", displacement()),
        ("stress", stress()),
        ("frame", Value::Undef),
        (
            "max_von_mises",
            Value::Scalar {
                si_value: 42.0,
                dimension: DimensionVector::PRESSURE,
            },
        ),
        ("converged", Value::Bool(true)),
        ("iterations", Value::Int(0)),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_string(), value))
    .collect();
    let value = Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
        "ElasticResult",
        six_keys,
    )));
    assert_eq!(elastic_result_from_value(&value), None);
}

/// `value`, a structure instance, with `field` set to `to`.
fn with_field(value: Value, field: &str, to: Value) -> Value {
    let Value::StructureInstance(mut data) = value else {
        panic!("expected a structure instance, got {value:?}");
    };
    data.fields.insert(field.to_string(), to);
    Value::StructureInstance(data)
}

fn bare_enum(type_name: &str, variant: &str, payload: Vec<(String, Value)>) -> Value {
    Value::Enum {
        type_name: type_name.to_string(),
        variant: variant.to_string(),
        payload,
    }
}

/// Every declared key the builder writes in a fixed shape is decoded strictly:
/// a value of another shape is no ElasticResult the builder wrote.
#[test]
fn elastic_result_from_value_rejects_a_declared_key_in_a_shape_the_builder_never_writes() {
    let cases = [
        (
            "max_von_mises",
            Value::Scalar {
                si_value: 42.0,
                dimension: DimensionVector::LENGTH,
            },
        ),
        ("max_von_mises", Value::Real(42.0)),
        ("converged", Value::Int(1)),
        ("iterations", Value::Real(7.0)),
        ("iterations", Value::Int(-1)),
        ("iterations", Value::Int(i64::from(u32::MAX) + 1)),
        ("warm_started", Value::Int(0)),
        ("error_indicator", Value::Real(3.0e4)),
        ("global_relative_energy_error", Value::Real(0.03)),
        (
            "global_relative_energy_error",
            Value::Option(Some(Box::new(Value::Int(0)))),
        ),
        ("convergence_status", Value::Real(0.0)),
        (
            "convergence_status",
            bare_enum("ConvergenceStatus", "Bogus", vec![]),
        ),
        (
            "convergence_status",
            bare_enum("ConvergenceStatus", "Converged", vec![]),
        ),
        (
            "convergence_status",
            bare_enum(
                "ConvergenceStatus",
                "NotConverged",
                vec![(
                    "reason".to_string(),
                    bare_enum("BudgetReason", "Bogus", vec![]),
                )],
            ),
        ),
    ];
    for (field, misshapen) in cases {
        let value = with_field(
            build_elastic_result(&adaptive_parts()),
            field,
            misshapen.clone(),
        );
        assert_eq!(
            elastic_result_from_value(&value),
            None,
            "{field} = {misshapen:?}"
        );
    }
}

#[test]
fn single_shot_leaves_every_uncomputed_channel_undef_and_reports_a_cold_converged_solve() {
    let parts = single_shot_parts();
    for (channel, value) in [
        ("divergence", &parts.divergence),
        ("gradient", &parts.gradient),
        ("curl", &parts.curl),
        ("rotation", &parts.rotation),
        ("shear_angles", &parts.shear_angles),
        ("frame", &parts.frame),
        ("shell_channels", &parts.shell_channels),
    ] {
        assert_eq!(value, &Value::Undef, "{channel}");
    }
    assert!(!parts.warm_started);
    assert_eq!(parts.aposteriori, AposterioriParts::single_shot());
    assert_eq!(
        AposterioriParts::single_shot(),
        AposterioriParts {
            convergence_status: ConvergenceStatus::Converged {
                final_indicator: 0.0
            },
            error_indicator: None,
            global_relative_energy_error: None,
        }
    );
}

#[test]
fn a_single_shot_result_writes_the_non_adaptive_aposteriori_defaults() {
    let value = build_elastic_result(&single_shot_parts());
    let fields = fields_of(&value);
    assert_eq!(
        fields.get("convergence_status"),
        Some(&Value::Enum {
            type_name: "ConvergenceStatus".to_string(),
            variant: "Converged".to_string(),
            payload: vec![("final_indicator".to_string(), Value::Real(0.0))],
        })
    );
    assert_eq!(fields.get("error_indicator"), Some(&Value::Option(None)));
    assert_eq!(
        fields.get("global_relative_energy_error"),
        Some(&Value::Option(None))
    );
}

#[test]
fn an_adaptive_result_writes_its_status_indicator_and_global_error() {
    let parts = adaptive_parts();
    let value = build_elastic_result(&parts);
    let fields = fields_of(&value);
    assert_eq!(
        fields.get("convergence_status"),
        Some(&convergence_status_to_value(
            &parts.aposteriori.convergence_status
        ))
    );
    assert_eq!(
        fields.get("error_indicator"),
        Some(&Value::Option(
            parts.aposteriori.error_indicator.clone().map(Box::new)
        ))
    );
    assert_eq!(
        fields.get("global_relative_energy_error"),
        Some(&Value::Option(Some(Box::new(Value::Real(0.03)))))
    );
    assert_eq!(fields.get("warm_started"), Some(&Value::Bool(true)));
}

/// `budget_reason_to_value` maps each `BudgetReason` variant to a bare
/// (empty-payload) `Value::Enum` whose `variant` string matches the DSL
/// `enum BudgetReason` (`solver_elastic.ri`) exactly (task 4902).
#[test]
fn budget_reason_to_value_maps_each_variant() {
    let cases = [
        (BudgetReason::TargetMissed, "TargetMissed"),
        (BudgetReason::MaxIterations, "MaxIterations"),
        (BudgetReason::MaxDofs, "MaxDofs"),
        (BudgetReason::Stalled, "Stalled"),
    ];
    for (reason, variant) in cases {
        assert_eq!(
            budget_reason_to_value(&reason),
            Value::Enum {
                type_name: "BudgetReason".to_string(),
                variant: variant.to_string(),
                payload: vec![],
            },
            "BudgetReason variant {variant} must map to a bare BudgetReason/{variant} enum value"
        );
    }
}

/// `convergence_status_to_value` maps both `ConvergenceStatus` variants to the
/// DSL `enum ConvergenceStatus` data-carrying `Value::Enum` shape
/// (`solver_elastic.ri`): `Converged { final_indicator: Real }` and
/// `NotConverged { reason: BudgetReason }` (task 4902).
#[test]
fn convergence_status_to_value_maps_both_variants() {
    let converged = ConvergenceStatus::Converged {
        final_indicator: 0.042,
    };
    assert_eq!(
        convergence_status_to_value(&converged),
        Value::Enum {
            type_name: "ConvergenceStatus".to_string(),
            variant: "Converged".to_string(),
            payload: vec![("final_indicator".to_string(), Value::Real(0.042))],
        },
    );

    let not_converged = ConvergenceStatus::NotConverged {
        reason: BudgetReason::MaxDofs,
    };
    assert_eq!(
        convergence_status_to_value(&not_converged),
        Value::Enum {
            type_name: "ConvergenceStatus".to_string(),
            variant: "NotConverged".to_string(),
            payload: vec![(
                "reason".to_string(),
                Value::Enum {
                    type_name: "BudgetReason".to_string(),
                    variant: "MaxDofs".to_string(),
                    payload: vec![],
                }
            )],
        },
    );
}

#[test]
fn the_convergence_status_codec_round_trips() {
    for reason in [
        BudgetReason::TargetMissed,
        BudgetReason::MaxIterations,
        BudgetReason::MaxDofs,
        BudgetReason::Stalled,
    ] {
        assert_eq!(
            value_to_budget_reason(&budget_reason_to_value(&reason)),
            Some(reason.clone())
        );
        let status = ConvergenceStatus::NotConverged { reason };
        assert_eq!(
            value_to_convergence_status(&convergence_status_to_value(&status)),
            Some(status)
        );
    }
    let converged = ConvergenceStatus::Converged {
        final_indicator: 0.042,
    };
    assert_eq!(
        value_to_convergence_status(&convergence_status_to_value(&converged)),
        Some(converged)
    );
}

/// INV-PD-2 C1′: each `ElasticResult` / `ShellStress` declaration partitions
/// its structure's declared fields and names a registered compute target.
#[test]
fn every_elastic_result_disposition_declaration_holds() {
    assert_declarations_hold(&[
        SOLVER_ELASTIC_STATIC_ELASTIC_RESULT_DISPOSITIONS,
        SOLVER_ELASTIC_STATIC_SHELL_STRESS_DISPOSITIONS,
        SOLVER_BUCKLING_ELASTIC_RESULT_DISPOSITIONS,
    ]);
}

/// V7 over the pre-stress `ElasticResult` `solver::buckling` writes: both its
/// builders (`solve_buckling_trampoline`, `value_from_buckling_result`) call
/// `ElasticResultParts::single_shot`, so every channel the declaration
/// degrades is written `Undef`.
#[test]
fn buckling_pre_stress_degraded_fields_are_undef() {
    let value = build_elastic_result(&ElasticResultParts::single_shot(
        displacement(),
        stress(),
        1.0e6,
        true,
        3,
    ));
    if let Err(violation) =
        degraded_fields_are_undef(&SOLVER_BUCKLING_ELASTIC_RESULT_DISPOSITIONS, &value)
    {
        panic!("buckling pre_stress: {violation}");
    }
}
