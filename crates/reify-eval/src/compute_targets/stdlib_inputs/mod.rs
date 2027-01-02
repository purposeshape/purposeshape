//! The decode of a compute trampoline's stdlib inputs (PRD
//! `docs/prds/v0_6/trampoline-decode-and-result-build.md` §4 C1/C2).
//!
//! A trampoline reads each `value_inputs` entry through a reader here, or
//! through a [`DecodeStdlibInput`] decoder for a trait-typed input. Every
//! reader fails with the ONE error type, [`InputDecodeError`], and
//! [`InputDecodeError::to_diagnostic`] is the one point where that error
//! becomes a diagnostic ([`InputDecodeError::into_failed`] wraps it as a
//! `ComputeOutcome::Failed`). Dimension policy comes only from
//! `arg_acceptance` spec constructors, passed down by the caller.

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};
use reify_ir::{StructureInstanceData, UnitVec3, Value};

use crate::ComputeOutcome;
use crate::arg_acceptance::{
    Acceptance, ArgRejection, ArgSpec, FieldAcceptance, FieldRejection, accept_arg, accept_field,
    accept_field_or_bare,
};

mod eigen_options;
mod elastic_material;
mod elastic_options;
mod fdm;
mod honored_set;
mod load_case;
mod loads;
mod point_target;
mod supports;
mod target;
mod tensegrity;
#[cfg(test)]
pub(crate) mod test_support;

pub(crate) use eigen_options::{
    BUCKLING_MULTI_CASE_OPTIONS_HONORED_SET, BucklingOptions, DampingKind,
    FREE_VIBRATION_MODAL_OPTIONS_HONORED_SET, MECHANISM_MODAL_HONORED_SET, MechanismModalOptions,
    ModalOptions,
};
pub(crate) use elastic_material::{DensityNeed, material_density};
pub(crate) use elastic_options::{
    AdaptiveParams, ELASTIC_STATIC_HONORED_SET, ElasticOptions, ExecutionParams,
    ShellExtractOptions, ShellRouteParams, declared_cg_solver_options, declared_linear_solver,
};
pub(crate) use fdm::{
    AsPrintedOptions, FdmProcess, FdmSliceOptions, check_as_printed_inputs, check_fdm_slice_inputs,
};
pub(crate) use honored_set::{check_honored_set, with_honored_set_warnings};
pub(crate) use load_case::{LoadCaseParts, NamedLoadCase, decode_load_cases};
pub(crate) use loads::{
    DecodedLoads, GravitySpec, LoadPath, LoadSpec, PointForceSpec, PointLoadSpec, PointMassSpec,
    PressureDirection, PressureLoadSpec, decode_loads,
};
pub(crate) use supports::{
    FaceSupportSpec, PartitionedSupports, SupportSpec, decode_supports, partition_supports,
    support_structure_name,
};
pub(crate) use target::{Target, decode_optional_target, decode_target};
pub(crate) use tensegrity::{
    FORM_FIND_FREE_TENSEGRITY_HONORED_SET, FORM_FIND_TENSEGRITY_HONORED_SET,
    MEMBRANE_LOAD_TENSEGRITY_HONORED_SET, PRESTRESS_STABILITY_TENSEGRITY_HONORED_SET,
    TENSEGRITY_LOAD_TENSEGRITY_HONORED_SET,
};

/// A stdlib structure (or trait) a trampoline decodes from one input `Value`.
pub(crate) trait DecodeStdlibInput: Sized {
    /// The name every path the decoder emits starts with: the trait name for
    /// a trait-typed input, never a conformer's concrete `type_name`.
    const STRUCTURE: &'static str;

    /// Decode from an already-destructured instance.
    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError>;

    /// Decode from the input `Value`: an `Undef` input is unresolved, and any
    /// other non-structure is not a structure.
    fn decode(value: &Value) -> Result<Self, InputDecodeError> {
        Self::decode_fields(structure_fields(value, Self::STRUCTURE)?)
    }

    /// The decode of the stdlib's zero-arg `STRUCTURE()`: every field at its
    /// `.ri`-declared default (INV-PD-1 C3).
    ///
    /// # Panics
    /// If the stdlib's own default does not decode.
    fn declared_default() -> Self {
        Self::decode(&honored_set::declared_default_value(Self::STRUCTURE)).unwrap_or_else(|err| {
            panic!(
                "INV-PD-1 C3: the stdlib's zero-arg {}() does not decode: {err}",
                Self::STRUCTURE
            )
        })
    }
}

/// The fields of `value`, decoded as the structure `input`: an `Undef` value
/// is unresolved, and any other non-structure is not a structure.
pub(crate) fn structure_fields<'a>(
    value: &'a Value,
    input: &'static str,
) -> Result<&'a StructureInstanceData, InputDecodeError> {
    match value {
        Value::StructureInstance(data) => Ok(data),
        Value::Undef => Err(InputDecodeError::new(
            input,
            None,
            DecodeFailure::Unresolved,
        )),
        other => Err(InputDecodeError::not_a_structure(input, None, other)),
    }
}

/// Why a stdlib input could not be decoded, and where: `input` names what was
/// decoded (a structure or trait, a positional param, or a Rust-minted
/// payload), `field` the field inside it, if any.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InputDecodeError {
    pub input: &'static str,
    pub field: Option<&'static str>,
    pub failure: DecodeFailure,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DecodeFailure {
    /// A defined value where a structure instance belongs.
    NotAStructure { got: String },
    /// A declared non-`Option` field that is absent or `none`.
    Missing,
    /// A value that has not resolved yet (`Undef`): not a mistake.
    Unresolved,
    /// A value of the wrong shape: a scalar positional input that is not a
    /// number, the wrong arity, a non-finite datum, an `Undef` inside a
    /// Rust-minted payload.
    WrongShape { expected: &'static str, got: String },
    /// A value the shared datum decoder (`reify_ir::decode_direction` /
    /// `frame_basis`) refused, whether the wrong kind of value or a malformed
    /// datum (a Frame whose basis is not a rotation), rendered in that
    /// decoder's own message, which for a direction ends in its fix hint.
    DatumRefused(reify_ir::DecodeDirectionError),
    /// Any present value the position's `ArgSpec` refuses, a wrong dimension
    /// or not a number at all; the rejection names its own path.
    Rejected(FieldRejection),
    /// A structure whose kind the decoding solver path does not honour:
    /// `owner` names the live task that owns honouring it there, and is
    /// `None` for a kind no task will honour (a user-defined one).
    UnsupportedKind {
        kind: String,
        owner: Option<HonourOwner>,
    },
    /// A string- or kind-typed position holding a value outside its closed
    /// set: never a fallthrough to a default variant (C1 inv 4).
    UnknownVariant {
        got: String,
        supported: &'static [&'static str],
    },
    /// INV-PD-1 C2: a declared param the trampoline ignores, set off its
    /// declared default.
    NotHonored(Box<reify_ir::honored_set::ParamNotHonored>),
    /// A coordinate kind's field that cannot place or apply it
    /// (coordinate-target-fea C9): `fault` at the item `index` (0-based) of
    /// its list, built at `span`. Built only by `point_target`'s reads.
    PointTargetFieldInvalid {
        index: usize,
        span: Option<SourceSpan>,
        fault: PlacementFault,
    },
}

/// Why a coordinate kind's field cannot place or apply it: the closed pair
/// of faults a [`DecodeFailure::PointTargetFieldInvalid`] carries. Each
/// renders as the reason of the unwrapped `Missing` / `WrongShape` it
/// replaces.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PlacementFault {
    /// The field is absent or `none`.
    Missing,
    /// The field holds the wrong arity or a non-finite datum.
    WrongShape { expected: &'static str, got: String },
}

impl std::fmt::Display for PlacementFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => f.write_str("missing"),
            Self::WrongShape { expected, got } => write!(f, "expected {expected}, got {got}"),
        }
    }
}

/// Who honours a refused kind later: `task`, the live task that owns
/// honouring it on `on`, the solver path that cannot honour it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HonourOwner {
    pub on: &'static str,
    pub task: u32,
}

impl InputDecodeError {
    pub(crate) fn new(
        input: &'static str,
        field: Option<&'static str>,
        failure: DecodeFailure,
    ) -> Self {
        Self {
            input,
            field,
            failure,
        }
    }

    pub(crate) fn not_a_structure(
        input: &'static str,
        field: Option<&'static str>,
        got: &Value,
    ) -> Self {
        Self::new(
            input,
            field,
            DecodeFailure::NotAStructure {
                got: format!("{got:?}"),
            },
        )
    }

    pub(crate) fn missing(input: &'static str, field: &'static str) -> Self {
        Self::new(input, Some(field), DecodeFailure::Missing)
    }

    pub(crate) fn wrong_shape(
        input: &'static str,
        field: Option<&'static str>,
        expected: &'static str,
        got: String,
    ) -> Self {
        Self::new(input, field, DecodeFailure::WrongShape { expected, got })
    }

    pub(crate) fn is_unresolved(&self) -> bool {
        self.failure == DecodeFailure::Unresolved
    }

    /// The `Failed` outcome of `target` for this error, carrying its
    /// [`to_diagnostic`](Self::to_diagnostic).
    pub(crate) fn into_failed(self, target: &str) -> ComputeOutcome {
        ComputeOutcome::Failed {
            diagnostics: self.to_diagnostic(target).into_iter().collect(),
            structured_detail: vec![],
        }
    }

    /// The diagnostic `target` reports for this error: a value its
    /// position's spec refuses is `DimensionedArgRejected` in the shared
    /// rejection wording, an unsupported kind `FeaLoadKindUnsupported`, a
    /// declared param left unhonored `ParamNotHonored` in its own wording, a
    /// coordinate kind's unplaceable field `FeaPointTargetFieldInvalid`
    /// labelled at the item, any other defined fault `ComputeInputMalformed`,
    /// and an unresolved input is `None`: it fails quietly.
    pub(crate) fn to_diagnostic(&self, target: &str) -> Option<Diagnostic> {
        match &self.failure {
            DecodeFailure::Unresolved => None,
            DecodeFailure::Rejected(rejection) => Some(rejection.to_error(target)),
            DecodeFailure::NotHonored(not_honored) => Some(not_honored.to_error()),
            DecodeFailure::UnsupportedKind { .. } => Some(
                Diagnostic::error(format!("{target}: {self}"))
                    .with_code(DiagnosticCode::FeaLoadKindUnsupported),
            ),
            DecodeFailure::PointTargetFieldInvalid { span, .. } => {
                let message = format!("{target}: {self}");
                let error = Diagnostic::error(message.clone())
                    .with_code(DiagnosticCode::FeaPointTargetFieldInvalid);
                Some(match span {
                    Some(span) => error.with_label(DiagnosticLabel::new(*span, message)),
                    None => error,
                })
            }
            DecodeFailure::NotAStructure { .. }
            | DecodeFailure::Missing
            | DecodeFailure::WrongShape { .. }
            | DecodeFailure::DatumRefused(_)
            | DecodeFailure::UnknownVariant { .. } => Some(
                Diagnostic::error(format!("{target}: {self}"))
                    .with_code(DiagnosticCode::ComputeInputMalformed),
            ),
        }
    }
}

/// `"{input}[.{field}]: {reason}"`; a rejection renders in the shared
/// rejection wording, which names its own path, and a coordinate kind's
/// field error as `"{input} #{index}[: {field}]: {reason}"`.
impl std::fmt::Display for InputDecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = DottedPath(self);
        match &self.failure {
            DecodeFailure::Rejected(rejection) => write!(f, "{rejection}"),
            DecodeFailure::NotHonored(not_honored) => write!(f, "{not_honored}"),
            DecodeFailure::PointTargetFieldInvalid { index, fault, .. } => {
                write!(f, "{} #{index}", self.input)?;
                if let Some(field) = self.field {
                    write!(f, ": {field}")?;
                }
                write!(f, ": {fault}")
            }
            DecodeFailure::NotAStructure { got } => {
                write!(f, "{path}: expected a structure, got {got}")
            }
            DecodeFailure::Missing => write!(f, "{path}: missing"),
            DecodeFailure::Unresolved => write!(f, "{path}: unresolved (Undef)"),
            DecodeFailure::WrongShape { expected, got } => {
                write!(f, "{path}: expected {expected}, got {got}")
            }
            DecodeFailure::DatumRefused(error) => write!(f, "{path}: {error}"),
            DecodeFailure::UnsupportedKind { kind, owner } => {
                write!(f, "{path}: unsupported kind '{kind}'")?;
                match owner {
                    Some(HonourOwner { on, task }) => {
                        write!(f, " on {on}; honouring it there is owned by #{task}")
                    }
                    None => Ok(()),
                }
            }
            DecodeFailure::UnknownVariant { got, supported } => write!(
                f,
                "{path}: unknown variant {got:?}, expected one of {}",
                supported.join(", ")
            ),
        }
    }
}

/// An [`InputDecodeError`]'s `"{input}[.{field}]"`.
struct DottedPath<'a>(&'a InputDecodeError);

impl std::fmt::Display for DottedPath<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.input)?;
        match self.0.field {
            Some(field) => write!(f, ".{field}"),
            None => Ok(()),
        }
    }
}

/// The required field `key` of `data`, read through `spec` as part of
/// `input`: absent or `none` is `Missing`, `Undef` is `Unresolved`, and a
/// present value the spec refuses is `Rejected`, naming `<input>.<key>`.
pub(crate) fn required_field(
    data: &StructureInstanceData,
    input: &'static str,
    key: &'static str,
    spec: &ArgSpec,
) -> Result<f64, InputDecodeError> {
    decoded_field(accept_field(data, key, spec), input, key)
}

/// [`required_field`] for a position that still takes the legacy bare
/// spelling of a dimensioned number (`accept_field_or_bare`).
pub(crate) fn required_field_or_bare(
    data: &StructureInstanceData,
    input: &'static str,
    key: &'static str,
    spec: &ArgSpec,
) -> Result<f64, InputDecodeError> {
    decoded_field(accept_field_or_bare(data, key, spec), input, key)
}

/// [`required_field`] that also refuses a non-finite value as a `WrongShape`.
pub(crate) fn required_finite_field(
    data: &StructureInstanceData,
    input: &'static str,
    key: &'static str,
    spec: &ArgSpec,
) -> Result<f64, InputDecodeError> {
    let si = required_field(data, input, key, spec)?;
    if si.is_finite() {
        Ok(si)
    } else {
        Err(InputDecodeError::wrong_shape(
            input,
            Some(key),
            "a finite number",
            si.to_string(),
        ))
    }
}

/// [`required_finite_field`] that also refuses a value that is not
/// positive as a `WrongShape`.
pub(crate) fn required_positive_finite_field(
    data: &StructureInstanceData,
    input: &'static str,
    key: &'static str,
    spec: &ArgSpec,
) -> Result<f64, InputDecodeError> {
    let si = required_finite_field(data, input, key, spec)?;
    if si > 0.0 {
        Ok(si)
    } else {
        Err(InputDecodeError::wrong_shape(
            input,
            Some(key),
            "a positive number",
            si.to_string(),
        ))
    }
}

/// The `Option<T>` field `key` of `data`, read through `spec` as part of
/// `input`: absent or `none` is `None`, otherwise as [`required_field`].
pub(crate) fn optional_field(
    data: &StructureInstanceData,
    input: &'static str,
    key: &'static str,
    spec: &ArgSpec,
) -> Result<Option<f64>, InputDecodeError> {
    decoded_optional_field(accept_field(data, key, spec), input, key)
}

/// The decode of the required field `key` of `input` from its classification.
fn decoded_field(
    acceptance: FieldAcceptance,
    input: &'static str,
    key: &'static str,
) -> Result<f64, InputDecodeError> {
    decoded_optional_field(acceptance, input, key)?
        .ok_or_else(|| InputDecodeError::missing(input, key))
}

/// The decode of field `key` of `input` from its classification, an absent
/// one `None`.
fn decoded_optional_field(
    acceptance: FieldAcceptance,
    input: &'static str,
    key: &'static str,
) -> Result<Option<f64>, InputDecodeError> {
    match acceptance {
        FieldAcceptance::Accepted(si) => Ok(Some(si)),
        FieldAcceptance::Absent => Ok(None),
        FieldAcceptance::Undefined => Err(InputDecodeError::new(
            input,
            Some(key),
            DecodeFailure::Unresolved,
        )),
        FieldAcceptance::Rejected(rejection) => Err(rejected_at(input, Some(key), rejection)),
    }
}

/// The value of the required field `key` of `data`, part of `input`: absent
/// or `none` is `Missing`, and `some(v)` is `v`.
pub(crate) fn required_value<'a>(
    data: &'a StructureInstanceData,
    input: &'static str,
    key: &'static str,
) -> Result<&'a Value, InputDecodeError> {
    match data.fields.get(key) {
        None | Some(Value::Option(None)) => Err(InputDecodeError::missing(input, key)),
        Some(Value::Option(Some(inner))) => Ok(inner),
        Some(value) => Ok(value),
    }
}

/// The structure-typed required field `key` of `data`, part of `input`.
pub(crate) fn required_structure<'a>(
    data: &'a StructureInstanceData,
    input: &'static str,
    key: &'static str,
) -> Result<&'a StructureInstanceData, InputDecodeError> {
    match required_value(data, input, key)? {
        Value::StructureInstance(inner) => Ok(inner),
        Value::Undef => Err(InputDecodeError::new(
            input,
            Some(key),
            DecodeFailure::Unresolved,
        )),
        other => Err(InputDecodeError::not_a_structure(input, Some(key), other)),
    }
}

/// The count-typed required field `key` of `data`, part of `input`: a
/// non-negative `Int`, in `C`, the integer type its consumer counts in. A
/// count `C` cannot hold is a `WrongShape`.
pub(crate) fn required_count<C: TryFrom<i64>>(
    data: &StructureInstanceData,
    input: &'static str,
    key: &'static str,
) -> Result<C, InputDecodeError> {
    const EXPECTED: &str = "a non-negative Int";
    match required_value(data, input, key)? {
        Value::Int(n) if *n < 0 => Err(InputDecodeError::wrong_shape(
            input,
            Some(key),
            EXPECTED,
            n.to_string(),
        )),
        Value::Int(n) => C::try_from(*n).map_err(|_| {
            InputDecodeError::wrong_shape(
                input,
                Some(key),
                "a count within its consumer's range",
                n.to_string(),
            )
        }),
        other => Err(unexpected_value(other, input, key, EXPECTED)),
    }
}

/// The `Bool` required field `key` of `data`, part of `input`.
pub(crate) fn required_bool(
    data: &StructureInstanceData,
    input: &'static str,
    key: &'static str,
) -> Result<bool, InputDecodeError> {
    match required_value(data, input, key)? {
        Value::Bool(b) => Ok(*b),
        other => Err(unexpected_value(other, input, key, "Bool")),
    }
}

/// The variant name of the enum-typed required field `key` of `data`, part
/// of `input`.
pub(crate) fn required_variant<'a>(
    data: &'a StructureInstanceData,
    input: &'static str,
    key: &'static str,
) -> Result<&'a str, InputDecodeError> {
    required_variant_and_payload(data, input, key).map(|(variant, _)| variant)
}

/// The named fields a `Value::Enum` variant carries.
pub(crate) type VariantPayload = [(String, Value)];

/// The variant name and named-field payload of the enum-typed required field
/// `key` of `data`, part of `input`, whatever the enum's type name.
pub(crate) fn required_variant_and_payload<'a>(
    data: &'a StructureInstanceData,
    input: &'static str,
    key: &'static str,
) -> Result<(&'a str, &'a VariantPayload), InputDecodeError> {
    match required_value(data, input, key)? {
        Value::Enum {
            variant, payload, ..
        } => Ok((variant, payload)),
        other => Err(unexpected_value(other, input, key, "an enum variant")),
    }
}

/// The count-typed required field `key` of `data`, part of `input`, read as
/// [`required_count`] reads it, except that zero is a `WrongShape`. Whether a
/// `.ri` constraint declares that refusal is the caller's to state.
pub(crate) fn required_positive_count<C: TryFrom<i64>>(
    data: &StructureInstanceData,
    input: &'static str,
    key: &'static str,
) -> Result<C, InputDecodeError> {
    match required_value(data, input, key)? {
        Value::Int(0) => Err(InputDecodeError::wrong_shape(
            input,
            Some(key),
            "a positive Int",
            "0".to_string(),
        )),
        _ => required_count(data, input, key),
    }
}

/// The `String` required field `key` of `data`, part of `input`.
pub(crate) fn required_string<'a>(
    data: &'a StructureInstanceData,
    input: &'static str,
    key: &'static str,
) -> Result<&'a str, InputDecodeError> {
    match required_value(data, input, key)? {
        Value::String(s) => Ok(s),
        other => Err(unexpected_value(other, input, key, "String")),
    }
}

/// The enum-typed required field `key` of `data`, part of `input`, mapped
/// through `table`, its closed set of `.ri` spellings.
pub(crate) fn required_enum<T: Copy>(
    data: &StructureInstanceData,
    input: &'static str,
    key: &'static str,
    table: &'static [(&'static str, T)],
    spellings: &'static [&'static str],
) -> Result<T, InputDecodeError> {
    closed_set_member(
        required_variant(data, input, key)?,
        input,
        key,
        table,
        spellings,
    )
}

/// The member of `table` spelled `name`, read at `input.key`: a name outside
/// the table is an `UnknownVariant` naming `spellings`, never a fallthrough
/// to a default member (C1 inv 4).
pub(crate) fn closed_set_member<T: Copy>(
    name: &str,
    input: &'static str,
    key: &'static str,
    table: &'static [(&'static str, T)],
    spellings: &'static [&'static str],
) -> Result<T, InputDecodeError> {
    table_member(name, table).ok_or_else(|| {
        InputDecodeError::new(
            input,
            Some(key),
            DecodeFailure::UnknownVariant {
                got: name.to_string(),
                supported: spellings,
            },
        )
    })
}

/// The member of `table`, a closed set of `.ri` spellings, spelled `name`:
/// what a name outside it means is the caller's to say.
pub(crate) fn table_member<T: Copy>(name: &str, table: &[(&'static str, T)]) -> Option<T> {
    table
        .iter()
        .find(|(spelling, _)| *spelling == name)
        .map(|(_, member)| *member)
}

/// The spellings of a closed-set `table`, in its order: what an
/// `UnknownVariant` from [`required_enum`] lists.
pub(crate) const fn spellings_of<T, const N: usize>(
    table: &[(&'static str, T); N],
) -> [&'static str; N] {
    let mut spellings = [""; N];
    let mut i = 0;
    while i < N {
        spellings[i] = table[i].0;
        i += 1;
    }
    spellings
}

/// The failure of a present field `key` of `input` that is not `expected`:
/// `Undef` is `Unresolved`, anything else a `WrongShape`.
fn unexpected_value(
    value: &Value,
    input: &'static str,
    key: &'static str,
    expected: &'static str,
) -> InputDecodeError {
    match value {
        Value::Undef => InputDecodeError::new(input, Some(key), DecodeFailure::Unresolved),
        other => InputDecodeError::wrong_shape(input, Some(key), expected, format!("{other:?}")),
    }
}

/// The positional input `input` at `index` of `value_inputs`: an absent one
/// is `Missing`.
pub(crate) fn positional<'a>(
    value_inputs: &'a [Value],
    index: usize,
    input: &'static str,
) -> Result<&'a Value, InputDecodeError> {
    value_inputs
        .get(index)
        .ok_or_else(|| InputDecodeError::new(input, None, DecodeFailure::Missing))
}

/// A scalar positional input `input`, read through `spec`: `Undef` is
/// `Unresolved`, a refused `Scalar` is `Rejected`, and any other refused
/// value is a `WrongShape` naming the spec's type.
///
/// This is the one exception to the refusal rule every other reader
/// follows: #6922's landed positional contract, pinned by the elastic,
/// buckling and modal geometry tests.
pub(crate) fn read_positional(
    value: &Value,
    input: &'static str,
    spec: &ArgSpec,
) -> Result<f64, InputDecodeError> {
    match accept_arg(value, spec) {
        Acceptance::Accepted(si) => Ok(si),
        Acceptance::Undefined => Err(InputDecodeError::new(
            input,
            None,
            DecodeFailure::Unresolved,
        )),
        Acceptance::Rejected(rejection) if matches!(value, Value::Scalar { .. }) => {
            Err(rejected_at(input, None, rejection))
        }
        Acceptance::Rejected(rejection) => Err(InputDecodeError::wrong_shape(
            input,
            None,
            spec.type_name,
            rejection.got,
        )),
    }
}

/// A `Vector3` at `input[.field]`: exactly three components of a
/// `Value::Vector` or `Value::List`, each read through `spec`. `Undef`, for
/// the vector or a component, is `Unresolved`, and a refused component is
/// `Rejected`; only a wrong container (not a Vector or List, the wrong
/// arity) is a `WrongShape`.
pub(crate) fn read_vec3(
    value: &Value,
    input: &'static str,
    field: Option<&'static str>,
    spec: &ArgSpec,
) -> Result<[f64; 3], InputDecodeError> {
    match value {
        Value::Vector(components) | Value::List(components) => match components.as_slice() {
            [x, y, z] => Ok([
                read_number(x, input, field, spec)?,
                read_number(y, input, field, spec)?,
                read_number(z, input, field, spec)?,
            ]),
            _ => Err(InputDecodeError::wrong_shape(
                input,
                field,
                "Vector3",
                format!("{} components", components.len()),
            )),
        },
        Value::Undef => Err(InputDecodeError::new(
            input,
            field,
            DecodeFailure::Unresolved,
        )),
        other => Err(InputDecodeError::wrong_shape(
            input,
            field,
            "Vector3",
            format!("{other:?}"),
        )),
    }
}

/// A `Point3` at `input[.field]`: exactly three components of a
/// `Value::Point`, each read through `spec` and finite. `Undef`, for the
/// point or a component, is `Unresolved`, and a refused component is
/// `Rejected`; a wrong container (not a Point, the wrong arity) or a
/// non-finite component is a `WrongShape`.
pub(crate) fn read_point3(
    value: &Value,
    input: &'static str,
    field: Option<&'static str>,
    spec: &ArgSpec,
) -> Result<[f64; 3], InputDecodeError> {
    let finite = |component: &Value| {
        let si = read_number(component, input, field, spec)?;
        if si.is_finite() {
            Ok(si)
        } else {
            Err(InputDecodeError::wrong_shape(
                input,
                field,
                "a finite number",
                si.to_string(),
            ))
        }
    };
    match value {
        Value::Point(components) => match components.as_slice() {
            [x, y, z] => Ok([finite(x)?, finite(y)?, finite(z)?]),
            _ => Err(InputDecodeError::wrong_shape(
                input,
                field,
                "Point3",
                format!("{} components", components.len()),
            )),
        },
        Value::Undef => Err(InputDecodeError::new(
            input,
            field,
            DecodeFailure::Unresolved,
        )),
        other => Err(InputDecodeError::wrong_shape(
            input,
            field,
            "Point3",
            format!("{other:?}"),
        )),
    }
}

/// The one `Direction` reader for trampoline inputs: the unit vector a
/// `Value::Direction` at `input[.field]` holds. `Undef` is `Unresolved`, and
/// any other value is `DatumRefused`, carrying `reify_ir::decode_direction`'s
/// refusal (a raw vector is not a direction).
pub(crate) fn read_direction(
    value: &Value,
    input: &'static str,
    field: Option<&'static str>,
) -> Result<UnitVec3, InputDecodeError> {
    match value {
        Value::Undef => Err(InputDecodeError::new(
            input,
            field,
            DecodeFailure::Unresolved,
        )),
        defined => reify_ir::decode_direction(defined).map_err(|error| {
            InputDecodeError::new(input, field, DecodeFailure::DatumRefused(error))
        }),
    }
}

/// The `Direction`-typed required field `key` of `data`, part of `input`:
/// absent or `none` is `Missing`; anything else is read by [`read_direction`].
pub(crate) fn required_direction(
    data: &StructureInstanceData,
    input: &'static str,
    key: &'static str,
) -> Result<UnitVec3, InputDecodeError> {
    read_direction(required_value(data, input, key)?, input, Some(key))
}

/// A `List` at `input[.field]`, each entry read through `spec`. `Undef`, for
/// the list or an entry, is `Unresolved`, and a refused entry is `Rejected`;
/// only a non-list is a `WrongShape`.
pub(crate) fn read_list(
    value: &Value,
    input: &'static str,
    field: Option<&'static str>,
    spec: &ArgSpec,
) -> Result<Vec<f64>, InputDecodeError> {
    match value {
        Value::List(items) => items
            .iter()
            .map(|item| read_number(item, input, field, spec))
            .collect(),
        Value::Undef => Err(InputDecodeError::new(
            input,
            field,
            DecodeFailure::Unresolved,
        )),
        other => Err(InputDecodeError::wrong_shape(
            input,
            field,
            "List",
            format!("{other:?}"),
        )),
    }
}

/// One number at `input[.field]`, read through `spec`: `Undef` is
/// `Unresolved`.
fn read_number(
    value: &Value,
    input: &'static str,
    field: Option<&'static str>,
    spec: &ArgSpec,
) -> Result<f64, InputDecodeError> {
    match read_component(value, input, field, spec) {
        ComponentRead::Accepted(si) => Ok(si),
        ComponentRead::Undefined => Err(InputDecodeError::new(
            input,
            field,
            DecodeFailure::Unresolved,
        )),
        ComponentRead::Rejected(err) => Err(err),
    }
}

/// The outcome of reading ONE numeric value — a component, a list entry or a
/// field's value — against an `ArgSpec`: any refused value is `Rejected` at
/// its path. `Undefined` stays distinct from `Rejected` because the caller
/// decides what an unresolved value means at its position (PRD
/// `dimension-checked-readers.md` decision 2).
pub(crate) enum ComponentRead {
    Accepted(f64),
    Undefined,
    Rejected(InputDecodeError),
}

/// Classify `value`, read at `input[.field]`, against `spec`: any refused
/// value is `Rejected` at that path.
pub(crate) fn read_component(
    value: &Value,
    input: &'static str,
    field: Option<&'static str>,
    spec: &ArgSpec,
) -> ComponentRead {
    match accept_arg(value, spec) {
        Acceptance::Accepted(si) => ComponentRead::Accepted(si),
        Acceptance::Undefined => ComponentRead::Undefined,
        Acceptance::Rejected(rejection) => {
            ComponentRead::Rejected(rejected_at(input, field, rejection))
        }
    }
}

/// The refusal, by its position's spec, of the value at `input[.field]`:
/// the one place a spec refusal becomes a decode error.
fn rejected_at(
    input: &'static str,
    field: Option<&'static str>,
    rejection: ArgRejection,
) -> InputDecodeError {
    let rejection = match field {
        Some(field) => FieldRejection::new(input, field, rejection),
        None => FieldRejection {
            path: input.to_string(),
            rejection,
        },
    };
    InputDecodeError::new(input, field, DecodeFailure::Rejected(rejection))
}

#[cfg(test)]
mod tests;
