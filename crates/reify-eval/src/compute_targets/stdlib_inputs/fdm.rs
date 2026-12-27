//! The FDM structure family's decoders: `FDMProcess`, `AsPrintedOptions`,
//! `FDMSliceOptions` and `FDMCouponOverride`.
//!
//! It also holds the two FDM trampolines' INV-PD-1 C1 declarations of what
//! each does with each param of those structures, and the helpers that check
//! a call's inputs against them: [`check_fdm_slice_inputs`] for `fdm::slice`
//! and [`check_as_printed_inputs`] for `fdm::as_printed_material`. They live
//! here because `tests/infra/test_trampoline_decode_ratchet.py` allows the
//! param names only inside `stdlib_inputs`.
//!
//! Undef policy (ruling R5 B1; PRD `dimension-checked-readers.md` decision 2
//! / row B6): every position is `Unresolved` on `Undef`, so a trampoline fails
//! quietly through `into_failed`.

use std::sync::LazyLock;

use reify_core::Diagnostic;
use reify_fdm::{BaseElastic, CouponOverride, InfillPattern, Rung};
use reify_ir::honored_set::{HonoredSetDeclaration, IgnoredParam, InapplicableParam};
use reify_ir::{StructureInstanceData, UnitVec3, Value};
use reify_solver_elastic::IsotropicElastic;

use super::{
    DecodeStdlibInput, InputDecodeError, check_honored_set, optional_field, required_bool,
    required_count, required_direction, required_enum, required_field, required_finite_field,
    required_structure, required_value, spellings_of, structure_fields, unexpected_value,
};
use crate::arg_acceptance::{density_spec, dimensionless_spec, length_spec, pressure_spec};

/// The `FDMProcess` params the FDM trampolines read, in SI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FdmProcess {
    pub(crate) build_direction: UnitVec3,
    pub(crate) layer_height: f64,
    pub(crate) walls: u32,
    pub(crate) top_bottom_layers: u32,
    pub(crate) infill_density: f64,
    pub(crate) infill_pattern: InfillPattern,
    pub(crate) material: BaseElastic,
}

impl DecodeStdlibInput for FdmProcess {
    const STRUCTURE: &'static str = "FDMProcess";

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        Ok(FdmProcess {
            build_direction: required_direction(data, Self::STRUCTURE, "build_direction")?,
            layer_height: required_finite_field(
                data,
                Self::STRUCTURE,
                "layer_height",
                &length_spec(),
            )?,
            walls: required_count(data, Self::STRUCTURE, "walls")?,
            top_bottom_layers: required_count(data, Self::STRUCTURE, "top_bottom_layers")?,
            infill_density: infill_density(data)?,
            infill_pattern: infill_pattern(data)?,
            material: base_material(required_structure(data, Self::STRUCTURE, "material")?)?,
        })
    }
}

/// `FDMProcess.infill_density`, a volume fraction in (0, 1]: any other value,
/// NaN included, is a `WrongShape`.
fn infill_density(process: &StructureInstanceData) -> Result<f64, InputDecodeError> {
    const KEY: &str = "infill_density";
    let input = FdmProcess::STRUCTURE;
    let density = required_field(process, input, KEY, &dimensionless_spec())?;
    if density > 0.0 && density <= 1.0 {
        Ok(density)
    } else {
        Err(InputDecodeError::wrong_shape(
            input,
            Some(KEY),
            "a volume fraction in (0, 1]",
            density.to_string(),
        ))
    }
}

/// The `.ri` spelling of each [`InfillPattern`]: the one statement of that
/// fact.
const INFILL_PATTERNS: [(&str, InfillPattern); 5] = [
    ("Gyroid", InfillPattern::Gyroid),
    ("Cubic", InfillPattern::Cubic),
    ("Grid", InfillPattern::Grid),
    ("Triangular", InfillPattern::Triangular),
    ("Honeycomb", InfillPattern::Honeycomb),
];

const INFILL_PATTERN_NAMES: [&str; INFILL_PATTERNS.len()] = spellings_of(&INFILL_PATTERNS);

/// `FDMProcess.infill_pattern`: a variant outside [`INFILL_PATTERNS`] is an
/// `UnknownVariant`.
fn infill_pattern(process: &StructureInstanceData) -> Result<InfillPattern, InputDecodeError> {
    required_enum(
        process,
        FdmProcess::STRUCTURE,
        "infill_pattern",
        &INFILL_PATTERNS,
        &INFILL_PATTERN_NAMES,
    )
}

/// `FDMProcess.material`: the isotropic pair plus `density`, every path named
/// by the `ElasticMaterial` trait.
fn base_material(material: &StructureInstanceData) -> Result<BaseElastic, InputDecodeError> {
    let elastic = IsotropicElastic::decode_fields(material)?;
    Ok(BaseElastic {
        youngs_modulus: elastic.youngs_modulus,
        poisson_ratio: elastic.poisson_ratio,
        density: required_field(
            material,
            IsotropicElastic::STRUCTURE,
            "density",
            &density_spec(),
        )?,
    })
}

/// The `target_fidelity` Int of `data`, part of `input`, as the fidelity
/// [`Rung`] it names. Every Int naming no rung in [`Rung::ALL`], negative or
/// above the top rung, is the same `WrongShape` listing the valid fidelities —
/// never capped to the top rung. A non-Int is a `WrongShape` with that
/// expectation too, `Undef` is `Unresolved` and an absent field `Missing`.
fn required_rung(
    data: &StructureInstanceData,
    input: &'static str,
) -> Result<Rung, InputDecodeError> {
    const KEY: &str = "target_fidelity";
    let expected = FIDELITY_RUNGS.as_str();
    match required_value(data, input, KEY)? {
        Value::Int(n) => Rung::from_fidelity(*n).ok_or_else(|| {
            InputDecodeError::wrong_shape(input, Some(KEY), expected, n.to_string())
        }),
        other => Err(unexpected_value(other, input, KEY, expected)),
    }
}

/// The `WrongShape` expectation of [`required_rung`], derived from
/// [`Rung::ALL`] (e.g. "a fidelity rung: 0 (RFast) or 1 (R0)").
static FIDELITY_RUNGS: LazyLock<String> = LazyLock::new(|| {
    let valid = Rung::ALL
        .iter()
        .map(|r| format!("{} ({r:?})", r.fidelity()))
        .collect::<Vec<_>>()
        .join(" or ");
    format!("a fidelity rung: {valid}")
});

/// The `AsPrintedOptions` params the as-printed trampolines read, in SI.
///
/// `target_fidelity` is the rung the `fdm::as_printed_material` ladder
/// computes; each rung producer IS one rung and ignores it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AsPrintedOptions {
    pub(crate) line_width: f64,
    pub(crate) coupon: CouponOverride,
    pub(crate) orthotropic: bool,
    pub(crate) target_fidelity: Rung,
}

impl DecodeStdlibInput for AsPrintedOptions {
    const STRUCTURE: &'static str = "AsPrintedOptions";

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        Ok(AsPrintedOptions {
            line_width: required_finite_field(data, Self::STRUCTURE, "line_width", &length_spec())?,
            coupon: CouponOverride::decode_fields(required_structure(
                data,
                Self::STRUCTURE,
                "coupon",
            )?)?,
            orthotropic: required_bool(data, Self::STRUCTURE, "orthotropic")?,
            target_fidelity: required_rung(data, Self::STRUCTURE)?,
        })
    }
}

/// The `FDMSliceOptions` params `fdm_slice` reads. `target_fidelity` is
/// validated (it must name a [`Rung`]) and not otherwise used: the slice is the
/// same whatever the rung, so it stays out of the slice cache key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FdmSliceOptions {
    pub(crate) target_fidelity: Rung,
}

impl DecodeStdlibInput for FdmSliceOptions {
    const STRUCTURE: &'static str = "FDMSliceOptions";

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        Ok(FdmSliceOptions {
            target_fidelity: required_rung(data, Self::STRUCTURE)?,
        })
    }
}

/// INV-PD-1's C1 declaration of what `fdm::slice` does with each
/// `FDMProcess` param. The five `SliceSettings` fields reach PrusaSlicer.
/// `build_direction` is decoded but never applied: the body is exported to
/// the STL in its own frame and PrusaSlicer slices along +Z, so honoring it
/// (orienting the body before the export) is owned by #13007. The material's
/// elastic constants shape no toolpath, and each `*_provenance` param is a
/// citation record. The reason literal is repeated per entry because PDROP
/// reads `reason:` as a string literal only.
#[rustfmt::skip]
pub(crate) const FDM_SLICE_FDM_PROCESS_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "fdm::slice",
    structure: "FDMProcess",
    honored: &[
        "layer_height",
        "walls",
        "top_bottom_layers",
        "infill_density",
        "infill_pattern",
    ],
    ignored: &[
        IgnoredParam { param: "build_direction", owner: 13007 },
    ],
    not_applicable: &[
        InapplicableParam { param: "material", reason: "it is an ElasticMaterial, whose elastic constants shape no toolpath: the slicer reads the geometry and the process settings only" },
        InapplicableParam { param: "build_direction_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "layer_height_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "walls_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "top_bottom_layers_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "infill_density_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "infill_pattern_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "material_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
    ],
};

/// INV-PD-1's C1 declaration of what `fdm::slice` does with each
/// `FDMSliceOptions` param: `target_fidelity` is validated (it must name a
/// [`Rung`]) and otherwise unused.
#[rustfmt::skip]
pub(crate) const FDM_SLICE_OPTIONS_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "fdm::slice",
    structure: "FDMSliceOptions",
    honored: &[],
    ignored: &[],
    not_applicable: &[
        InapplicableParam { param: "target_fidelity", reason: "the slice is the same whatever the rung" },
    ],
};

/// C2/C3 of `fdm::slice`'s two declarations on its decoded `process` and
/// `options`: the first ignored param off its default is the error;
/// otherwise the not-applicable warnings, the process's then the options'.
pub(crate) fn check_fdm_slice_inputs(
    process: &Value,
    options: &Value,
) -> Result<Vec<Diagnostic>, InputDecodeError> {
    let mut warnings = check_honored_set(process, &FDM_SLICE_FDM_PROCESS_HONORED_SET)?;
    warnings.extend(check_honored_set(options, &FDM_SLICE_OPTIONS_HONORED_SET)?);
    Ok(warnings)
}

/// INV-PD-1's C1 declaration of what the `fdm::as_printed_material` ladder
/// does with each `FDMProcess` param. The R-fast rung reads all seven
/// mechanical params: `build_direction` frames the law, `material` is the
/// base the knockdowns scale, and the rest shape the zones and the
/// correlations. Each `*_provenance` param is a citation record.
#[rustfmt::skip]
pub(crate) const AS_PRINTED_MATERIAL_FDM_PROCESS_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "fdm::as_printed_material",
    structure: "FDMProcess",
    honored: &[
        "build_direction",
        "layer_height",
        "walls",
        "top_bottom_layers",
        "infill_density",
        "infill_pattern",
        "material",
    ],
    ignored: &[],
    not_applicable: &[
        InapplicableParam { param: "build_direction_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "layer_height_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "walls_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "top_bottom_layers_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "infill_density_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "infill_pattern_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
        InapplicableParam { param: "material_provenance", reason: "it is a citation record of where its param's value came from, documentation that no computation reads" },
    ],
};

/// INV-PD-1's C1 declaration of what the `fdm::as_printed_material` ladder
/// does with each `AsPrintedOptions` param. The R-fast rung reads
/// `line_width`, `coupon` and `orthotropic`, and `target_fidelity` picks the
/// rung (`select_rungs`).
///
/// Known limit (PRD §12.2, the `solver::elastic_static` `shell_*`
/// precedent; per-path ticket tkt_0RY0ZH4H3YJS4JWBQVS6Z45HR0): a declaration
/// has no path axis. The R0 rung maps the toolpath and reads no
/// `AsPrintedOptions` param, and its slice shares `fdm::slice`'s
/// `build_direction` drop, which #13007 owns.
#[rustfmt::skip]
pub(crate) const AS_PRINTED_MATERIAL_OPTIONS_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "fdm::as_printed_material",
    structure: "AsPrintedOptions",
    honored: &[
        "line_width",
        "coupon",
        "orthotropic",
        "target_fidelity",
    ],
    ignored: &[],
    not_applicable: &[],
};

/// INV-PD-1's C1 declaration of what the `fdm::as_printed_material` ladder
/// does with each `FDMCouponOverride` param: `reify_fdm::correlation` reads
/// every override in place of its computed constant. The
/// transverse-isotropic law has one in-plane modulus, so there `ey` stands
/// in for an absent `ex`; the orthotropic law reads both.
///
/// Known limit (a declaration has no value-conditional axis): on the
/// transverse-isotropic law a coupon that sets both `ex` and `ey` drops
/// `ey` with no diagnostic. Refusing or warning on that case is owned by
/// #13110.
#[rustfmt::skip]
pub(crate) const AS_PRINTED_MATERIAL_COUPON_HONORED_SET: HonoredSetDeclaration = HonoredSetDeclaration {
    trampoline: "fdm::as_printed_material",
    structure: "FDMCouponOverride",
    honored: &[
        "ex",
        "ey",
        "ez",
        "gxy",
        "infill_gibson_ashby_c",
        "infill_gibson_ashby_n",
    ],
    ignored: &[],
    not_applicable: &[],
};

/// C2/C3 of the `fdm::as_printed_material` ladder's three declarations on
/// its decoded `process` and `options`, the options' nested `coupon`
/// included: the first ignored param off its default is the error;
/// otherwise the not-applicable warnings, process, options, then coupon.
pub(crate) fn check_as_printed_inputs(
    process: &Value,
    options: &Value,
) -> Result<Vec<Diagnostic>, InputDecodeError> {
    let mut warnings = check_honored_set(process, &AS_PRINTED_MATERIAL_FDM_PROCESS_HONORED_SET)?;
    warnings.extend(check_honored_set(
        options,
        &AS_PRINTED_MATERIAL_OPTIONS_HONORED_SET,
    )?);
    let input = AsPrintedOptions::STRUCTURE;
    let coupon = required_value(structure_fields(options, input)?, input, "coupon")?;
    warnings.extend(check_honored_set(
        coupon,
        &AS_PRINTED_MATERIAL_COUPON_HONORED_SET,
    )?);
    Ok(warnings)
}

/// `FDMCouponOverride`: each `none` field is no override.
impl DecodeStdlibInput for CouponOverride {
    const STRUCTURE: &'static str = "FDMCouponOverride";

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        let modulus =
            |key: &'static str| optional_field(data, Self::STRUCTURE, key, &pressure_spec());
        let coefficient =
            |key: &'static str| optional_field(data, Self::STRUCTURE, key, &dimensionless_spec());
        Ok(CouponOverride {
            ex: modulus("ex")?,
            ey: modulus("ey")?,
            ez: modulus("ez")?,
            gxy: modulus("gxy")?,
            infill_c: coefficient("infill_gibson_ashby_c")?,
            infill_n: coefficient("infill_gibson_ashby_n")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{DiagnosticCode, DimensionVector};
    use reify_fdm::{BaseElastic, CouponOverride, InfillPattern, Rung};
    use reify_ir::{UnitVec3, Value};
    use reify_test_support::stdlib_defaults::{stdlib_default_instance, with_fields};

    use super::super::test_support::{
        as_printed_options, assert_one_coded_error, assert_partitions_its_structure, coupon_none,
        fdm_process, fdm_slice_options, hand_built_material, with_field, without_field,
    };
    use super::super::{DecodeFailure, DecodeStdlibInput, InputDecodeError};
    use super::{
        AS_PRINTED_MATERIAL_COUPON_HONORED_SET, AS_PRINTED_MATERIAL_FDM_PROCESS_HONORED_SET,
        AS_PRINTED_MATERIAL_OPTIONS_HONORED_SET, AsPrintedOptions,
        FDM_SLICE_FDM_PROCESS_HONORED_SET, FDM_SLICE_OPTIONS_HONORED_SET, FdmProcess,
        FdmSliceOptions, check_as_printed_inputs, check_fdm_slice_inputs,
    };
    use crate::arg_acceptance::FieldRejection;
    use crate::compute_targets::scalar;

    fn at(input: &'static str, key: &'static str, failure: DecodeFailure) -> InputDecodeError {
        InputDecodeError::new(input, Some(key), failure)
    }

    /// The refusal of `input.target_fidelity = off`, an Int naming no rung:
    /// the same expectation, listing every valid fidelity, whatever `off` is.
    fn off_ladder(input: &'static str, off: i64) -> InputDecodeError {
        at(
            input,
            "target_fidelity",
            DecodeFailure::WrongShape {
                expected: super::FIDELITY_RUNGS.as_str(),
                got: off.to_string(),
            },
        )
    }

    fn process_with(key: &str, field: Value) -> Value {
        with_field(fdm_process(), key, field)
    }

    fn assert_wrong_shape_at<T: std::fmt::Debug>(
        decoded: Result<T, InputDecodeError>,
        input: &str,
        key: &str,
    ) {
        match decoded {
            Err(InputDecodeError {
                input: got_input,
                field: Some(field),
                failure: DecodeFailure::WrongShape { .. },
            }) => assert_eq!((got_input, field), (input, key)),
            other => panic!("expected WrongShape at {input}.{key}, got {other:?}"),
        }
    }

    fn assert_rejected_at<T: std::fmt::Debug>(decoded: Result<T, InputDecodeError>, path: &str) {
        match decoded {
            Err(InputDecodeError {
                failure: DecodeFailure::Rejected(FieldRejection { path: got_path, .. }),
                ..
            }) => assert_eq!(got_path, path),
            other => panic!("expected Rejected at {path}, got {other:?}"),
        }
    }

    // ── FDMProcess ───────────────────────────────────────────────────────────

    #[test]
    fn a_complete_process_decodes_every_field_it_declares() {
        assert_eq!(
            FdmProcess::decode(&fdm_process()),
            Ok(FdmProcess {
                build_direction: UnitVec3::from_vector([0.0, 0.0, 1.0]).expect("+Z is a direction"),
                layer_height: 2.0e-4,
                walls: 3,
                top_bottom_layers: 4,
                infill_density: 0.2,
                infill_pattern: InfillPattern::Gyroid,
                material: BaseElastic {
                    youngs_modulus: 2.0e9,
                    poisson_ratio: 0.35,
                    density: 1040.0,
                },
            })
        );
    }

    #[test]
    fn a_direction_build_direction_decodes_to_the_unit_vector_it_holds() {
        let decoded = FdmProcess::decode(&process_with(
            "build_direction",
            reify_test_support::values::direction_val(1.0, 2.0, 3.0),
        ))
        .expect("a Direction build direction decodes");
        assert_eq!(
            decoded.build_direction,
            UnitVec3::from_vector([1.0, 2.0, 3.0]).expect("a non-zero direction")
        );
    }

    /// A vector is never read as a build axis, the old `vec3(0, 0, 1)`
    /// default spelling included: never +Z. Which values the reader refuses
    /// is `read_direction`'s own test.
    #[test]
    fn a_build_direction_that_is_not_a_direction_is_the_decoders_refusal() {
        for refused in [
            reify_test_support::vec3_dimensionless(0.0, 0.0, 1.0),
            Value::Real(1.0),
        ] {
            let refusal = reify_ir::decode_direction(&refused)
                .expect_err("the decoder refuses a non-Direction");
            assert_eq!(
                FdmProcess::decode(&process_with("build_direction", refused)),
                Err(at(
                    "FDMProcess",
                    "build_direction",
                    DecodeFailure::DatumRefused(refusal)
                ))
            );
        }
    }

    #[test]
    fn an_undef_build_direction_is_unresolved_and_an_absent_one_missing() {
        assert_eq!(
            FdmProcess::decode(&process_with("build_direction", Value::Undef)),
            Err(at(
                "FDMProcess",
                "build_direction",
                DecodeFailure::Unresolved
            ))
        );
        assert_eq!(
            FdmProcess::decode(&without_field(fdm_process(), "build_direction")),
            Err(at("FDMProcess", "build_direction", DecodeFailure::Missing))
        );
    }

    #[test]
    fn a_missing_layer_height_is_missing_and_an_undef_one_unresolved() {
        assert_eq!(
            FdmProcess::decode(&without_field(fdm_process(), "layer_height")),
            Err(at("FDMProcess", "layer_height", DecodeFailure::Missing))
        );
        assert_eq!(
            FdmProcess::decode(&process_with("layer_height", Value::Undef)),
            Err(at("FDMProcess", "layer_height", DecodeFailure::Unresolved))
        );
    }

    #[test]
    fn an_undef_process_is_unresolved() {
        assert_eq!(
            FdmProcess::decode(&Value::Undef),
            Err(InputDecodeError::new(
                "FDMProcess",
                None,
                DecodeFailure::Unresolved
            ))
        );
    }

    #[test]
    fn a_negative_wall_count_is_a_wrong_shape() {
        assert_wrong_shape_at(
            FdmProcess::decode(&process_with("walls", Value::Int(-1))),
            "FDMProcess",
            "walls",
        );
    }

    #[test]
    fn an_infill_density_outside_its_volume_fraction_domain_is_a_wrong_shape() {
        for outside in [0.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert_wrong_shape_at(
                FdmProcess::decode(&process_with("infill_density", Value::Real(outside))),
                "FDMProcess",
                "infill_density",
            );
        }
    }

    #[test]
    fn a_solid_infill_density_decodes() {
        assert_eq!(
            FdmProcess::decode(&process_with("infill_density", Value::Real(1.0)))
                .map(|p| p.infill_density),
            Ok(1.0)
        );
    }

    #[test]
    fn an_unknown_infill_pattern_is_an_unknown_variant_naming_the_supported_set() {
        let err = FdmProcess::decode(&process_with(
            "infill_pattern",
            Value::enum_unit("InfillPattern", "Spiral"),
        ))
        .expect_err("Spiral is not an InfillPattern");
        assert_eq!(
            err,
            InputDecodeError::new(
                "FDMProcess",
                Some("infill_pattern"),
                DecodeFailure::UnknownVariant {
                    got: "Spiral".into(),
                    supported: &["Gyroid", "Cubic", "Grid", "Triangular", "Honeycomb"],
                },
            )
        );
        let outcome = err.into_failed("fdm_slice");
        assert_one_coded_error(
            &outcome,
            DiagnosticCode::ComputeInputMalformed,
            "FDMProcess.infill_pattern",
        );
        assert_one_coded_error(&outcome, DiagnosticCode::ComputeInputMalformed, "Spiral");
    }

    #[test]
    fn every_known_infill_pattern_decodes_to_its_variant() {
        for (name, pattern) in [
            ("Gyroid", InfillPattern::Gyroid),
            ("Cubic", InfillPattern::Cubic),
            ("Grid", InfillPattern::Grid),
            ("Triangular", InfillPattern::Triangular),
            ("Honeycomb", InfillPattern::Honeycomb),
        ] {
            let decoded = FdmProcess::decode(&process_with(
                "infill_pattern",
                Value::enum_unit("InfillPattern", name),
            ));
            assert_eq!(decoded.map(|p| p.infill_pattern), Ok(pattern), "{name}");
        }
    }

    #[test]
    fn a_missing_or_incomplete_material_is_missing_at_its_path() {
        assert_eq!(
            FdmProcess::decode(&without_field(fdm_process(), "material")),
            Err(at("FDMProcess", "material", DecodeFailure::Missing))
        );
        let no_density = hand_built_material(vec![
            ("youngs_modulus", scalar(2.0e9, DimensionVector::PRESSURE)),
            ("poisson_ratio", Value::Real(0.35)),
        ]);
        assert_eq!(
            FdmProcess::decode(&process_with("material", no_density)),
            Err(at("ElasticMaterial", "density", DecodeFailure::Missing))
        );
        let no_poisson_ratio = hand_built_material(vec![
            ("youngs_modulus", scalar(2.0e9, DimensionVector::PRESSURE)),
            ("density", scalar(1040.0, DimensionVector::MASS_DENSITY)),
        ]);
        assert_eq!(
            FdmProcess::decode(&process_with("material", no_poisson_ratio)),
            Err(at(
                "ElasticMaterial",
                "poisson_ratio",
                DecodeFailure::Missing
            ))
        );
    }

    #[test]
    fn an_undef_base_modulus_is_unresolved() {
        let undef_modulus = hand_built_material(vec![
            ("youngs_modulus", Value::Undef),
            ("poisson_ratio", Value::Real(0.35)),
            ("density", scalar(1040.0, DimensionVector::MASS_DENSITY)),
        ]);
        assert_eq!(
            FdmProcess::decode(&process_with("material", undef_modulus)),
            Err(at(
                "ElasticMaterial",
                "youngs_modulus",
                DecodeFailure::Unresolved
            ))
        );
    }

    // ── AsPrintedOptions ─────────────────────────────────────────────────────

    fn options_with(key: &str, field: Value) -> Value {
        with_field(as_printed_options(), key, field)
    }

    #[test]
    fn complete_options_decode_every_field() {
        assert_eq!(
            AsPrintedOptions::decode(&as_printed_options()),
            Ok(AsPrintedOptions {
                line_width: 4.0e-4,
                coupon: CouponOverride::default(),
                orthotropic: false,
                target_fidelity: Rung::RFast,
            })
        );
    }

    #[test]
    fn a_target_fidelity_of_one_decodes_to_r0() {
        assert_eq!(
            AsPrintedOptions::decode(&options_with("target_fidelity", Value::Int(1)))
                .map(|o| o.target_fidelity),
            Ok(Rung::R0)
        );
    }

    /// An Int naming no implemented rung, negative or above the top rung, is
    /// refused at its path with the one expectation listing the valid
    /// fidelities, never capped to R0, and reaches the user as one coded error
    /// naming that path.
    #[test]
    fn a_target_fidelity_off_the_ladder_is_a_wrong_shape_naming_its_path() {
        for off in [-1, 2] {
            assert_eq!(
                AsPrintedOptions::decode(&options_with("target_fidelity", Value::Int(off))),
                Err(off_ladder("AsPrintedOptions", off)),
            );
            let err = AsPrintedOptions::decode(&options_with("target_fidelity", Value::Int(off)))
                .expect_err("an off-ladder fidelity is refused");
            assert_one_coded_error(
                &err.into_failed("as_printed_material"),
                DiagnosticCode::ComputeInputMalformed,
                "AsPrintedOptions.target_fidelity",
            );
        }
    }

    #[test]
    fn a_real_undef_or_absent_target_fidelity_fails_at_its_path() {
        assert_wrong_shape_at(
            AsPrintedOptions::decode(&options_with("target_fidelity", Value::Real(1.0))),
            "AsPrintedOptions",
            "target_fidelity",
        );
        assert_eq!(
            AsPrintedOptions::decode(&options_with("target_fidelity", Value::Undef)),
            Err(at(
                "AsPrintedOptions",
                "target_fidelity",
                DecodeFailure::Unresolved
            ))
        );
        assert_eq!(
            AsPrintedOptions::decode(&without_field(as_printed_options(), "target_fidelity")),
            Err(at(
                "AsPrintedOptions",
                "target_fidelity",
                DecodeFailure::Missing
            ))
        );
    }

    #[test]
    fn a_missing_non_finite_or_bare_line_width_fails_at_its_path() {
        assert_eq!(
            AsPrintedOptions::decode(&without_field(as_printed_options(), "line_width")),
            Err(at("AsPrintedOptions", "line_width", DecodeFailure::Missing))
        );
        assert_wrong_shape_at(
            AsPrintedOptions::decode(&options_with(
                "line_width",
                scalar(f64::NAN, DimensionVector::LENGTH),
            )),
            "AsPrintedOptions",
            "line_width",
        );
        assert_rejected_at(
            AsPrintedOptions::decode(&options_with("line_width", Value::Real(4.0e-4))),
            "AsPrintedOptions.line_width",
        );
    }

    #[test]
    fn a_missing_coupon_is_missing_and_an_undef_one_unresolved() {
        assert_eq!(
            AsPrintedOptions::decode(&without_field(as_printed_options(), "coupon")),
            Err(at("AsPrintedOptions", "coupon", DecodeFailure::Missing))
        );
        assert_eq!(
            AsPrintedOptions::decode(&options_with("coupon", Value::Undef)),
            Err(at("AsPrintedOptions", "coupon", DecodeFailure::Unresolved))
        );
    }

    #[test]
    fn a_non_bool_orthotropic_is_a_wrong_shape() {
        assert_wrong_shape_at(
            AsPrintedOptions::decode(&options_with("orthotropic", Value::Int(1))),
            "AsPrintedOptions",
            "orthotropic",
        );
    }

    // ── FDMSliceOptions ──────────────────────────────────────────────────────

    fn slice_options_with(key: &str, field: Value) -> Value {
        with_field(fdm_slice_options(), key, field)
    }

    #[test]
    fn complete_slice_options_decode_their_target_fidelity() {
        assert_eq!(
            FdmSliceOptions::decode(&fdm_slice_options()),
            Ok(FdmSliceOptions {
                target_fidelity: Rung::RFast,
            })
        );
        assert_eq!(
            FdmSliceOptions::decode(&slice_options_with("target_fidelity", Value::Int(1))),
            Ok(FdmSliceOptions {
                target_fidelity: Rung::R0,
            })
        );
    }

    #[test]
    fn a_slice_target_fidelity_off_the_ladder_undef_or_absent_fails_at_its_path() {
        for off in [-1, 2] {
            assert_eq!(
                FdmSliceOptions::decode(&slice_options_with("target_fidelity", Value::Int(off))),
                Err(off_ladder("FDMSliceOptions", off)),
            );
        }
        assert_eq!(
            FdmSliceOptions::decode(&slice_options_with("target_fidelity", Value::Undef)),
            Err(at(
                "FDMSliceOptions",
                "target_fidelity",
                DecodeFailure::Unresolved
            ))
        );
        assert_eq!(
            FdmSliceOptions::decode(&without_field(fdm_slice_options(), "target_fidelity")),
            Err(at(
                "FDMSliceOptions",
                "target_fidelity",
                DecodeFailure::Missing
            ))
        );
    }

    // ── FDMCouponOverride ────────────────────────────────────────────────────

    fn coupon_with(key: &str, field: Value) -> Value {
        with_field(coupon_none(), key, field)
    }

    fn some(value: Value) -> Value {
        Value::Option(Some(Box::new(value)))
    }

    #[test]
    fn an_all_none_coupon_overrides_nothing() {
        assert_eq!(
            CouponOverride::decode(&coupon_none()),
            Ok(CouponOverride::default())
        );
    }

    #[test]
    fn a_coupon_modulus_reads_through_the_pressure_spec() {
        assert_eq!(
            CouponOverride::decode(&coupon_with(
                "ex",
                some(scalar(2.0e9, DimensionVector::PRESSURE))
            ))
            .map(|c| c.ex),
            Ok(Some(2.0e9))
        );
        assert_rejected_at(
            CouponOverride::decode(&coupon_with(
                "ex",
                some(scalar(2.0e9, DimensionVector::LENGTH)),
            )),
            "FDMCouponOverride.ex",
        );
    }

    #[test]
    fn a_bare_infill_coefficient_reads_and_an_absent_modulus_is_no_override() {
        let coupon = without_field(
            coupon_with("infill_gibson_ashby_c", Value::Real(2.0)),
            "gxy",
        );
        let decoded = CouponOverride::decode(&coupon).expect("the coupon decodes");
        assert_eq!(decoded.infill_c, Some(2.0));
        assert_eq!(decoded.gxy, None);
    }

    #[test]
    fn an_undef_coupon_field_is_unresolved() {
        assert_eq!(
            CouponOverride::decode(&coupon_with("ez", Value::Undef)),
            Err(at("FDMCouponOverride", "ez", DecodeFailure::Unresolved))
        );
    }

    // ── INV-PD-1: fdm::slice's C1 declarations ───────────────────────────────

    #[test]
    fn the_fdm_slice_process_declaration_partitions_fdm_process() {
        assert_partitions_its_structure(&FDM_SLICE_FDM_PROCESS_HONORED_SET);
    }

    #[test]
    fn the_fdm_slice_options_declaration_partitions_fdm_slice_options() {
        assert_partitions_its_structure(&FDM_SLICE_OPTIONS_HONORED_SET);
    }

    /// The stdlib's own `FDMProcess()` and `FDMSliceOptions()` are silent:
    /// every ignored and not-applicable param sits at its declared default.
    #[test]
    fn the_declared_slice_defaults_are_silent() {
        let warnings = check_fdm_slice_inputs(
            &stdlib_default_instance("FDMProcess"),
            &stdlib_default_instance("FDMSliceOptions"),
        )
        .unwrap_or_else(|err| panic!("{err}"));
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    // ── INV-PD-1: fdm::as_printed_material's C1 declarations ─────────────────

    #[test]
    fn the_as_printed_process_declaration_partitions_fdm_process() {
        assert_partitions_its_structure(&AS_PRINTED_MATERIAL_FDM_PROCESS_HONORED_SET);
    }

    #[test]
    fn the_as_printed_options_declaration_partitions_as_printed_options() {
        assert_partitions_its_structure(&AS_PRINTED_MATERIAL_OPTIONS_HONORED_SET);
    }

    #[test]
    fn the_as_printed_coupon_declaration_partitions_fdm_coupon_override() {
        assert_partitions_its_structure(&AS_PRINTED_MATERIAL_COUPON_HONORED_SET);
    }

    /// The stdlib's own `FDMProcess()` and `AsPrintedOptions()` are silent,
    /// and so is a fully overridden orthotropic coupon, because every coupon
    /// param is declared honored. The coupon half pins that classification:
    /// it reds if a coupon param moves to `ignored` or `not_applicable`. That
    /// the correlations read each override is `reify_fdm::correlation`'s
    /// tests' job.
    #[test]
    fn the_declared_as_printed_defaults_and_a_full_coupon_are_silent() {
        let process = stdlib_default_instance("FDMProcess");
        let defaults = stdlib_default_instance("AsPrintedOptions");
        let modulus = |gpa: f64| some(scalar(gpa * 1.0e9, DimensionVector::PRESSURE));
        let coupon = with_fields(
            stdlib_default_instance("FDMCouponOverride"),
            &[
                ("ex", modulus(2.1)),
                ("ey", modulus(2.0)),
                ("ez", modulus(1.6)),
                ("gxy", modulus(0.8)),
                ("infill_gibson_ashby_c", some(Value::Real(1.1))),
                ("infill_gibson_ashby_n", some(Value::Real(2.2))),
            ],
        );
        let full = with_fields(
            defaults.clone(),
            &[("coupon", coupon), ("orthotropic", Value::Bool(true))],
        );
        for options in [defaults, full] {
            let warnings =
                check_as_printed_inputs(&process, &options).unwrap_or_else(|err| panic!("{err}"));
            assert!(warnings.is_empty(), "{warnings:?}");
        }
    }
}
