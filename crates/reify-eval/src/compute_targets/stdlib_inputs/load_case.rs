//! The decode of a multi-case sweep's `cases` input: the `List<LoadCase>`
//! itself, and each `LoadCase` read name first, so an error in its other
//! fields can name the case it belongs to.

use reify_core::SourceSpan;
use reify_ir::{StructureInstanceData, Value};

use super::{
    DecodeFailure, DecodeStdlibInput, InputDecodeError, required_string, required_value,
    structure_fields,
};

/// The positional input a sweep reads its cases from.
const CASES: &str = "cases";

/// The cases of a sweep's `cases` input: `Undef` is unresolved, and any
/// other non-list is a `WrongShape`. An empty list is the sweep's to refuse.
pub(crate) fn decode_load_cases(value: &Value) -> Result<&[Value], InputDecodeError> {
    match value {
        Value::List(cases) => Ok(cases),
        Value::Undef => Err(InputDecodeError::new(
            CASES,
            None,
            DecodeFailure::Unresolved,
        )),
        other => Err(InputDecodeError::wrong_shape(
            CASES,
            None,
            "List<LoadCase>",
            format!("{other:?}"),
        )),
    }
}

/// One `LoadCase`, read as far as its `name`; [`parts`](Self::parts) reads
/// the rest once the caller holds the name.
pub(crate) struct NamedLoadCase<'a> {
    pub(crate) name: &'a str,
    /// Where the case was built, when its value carries the span.
    pub(crate) span: Option<SourceSpan>,
    data: &'a StructureInstanceData,
}

impl<'a> NamedLoadCase<'a> {
    /// The case `value`: an `Undef` case or name is unresolved, a
    /// non-structure is not a structure, and a name that is not a `String`
    /// is a `WrongShape`.
    pub(crate) fn decode(value: &'a Value) -> Result<Self, InputDecodeError> {
        let data = structure_fields(value, LoadCaseParts::STRUCTURE)?;
        Ok(Self {
            name: required_string(data, LoadCaseParts::STRUCTURE, "name")?,
            span: data.source_span(),
            data,
        })
    }

    /// The fields this case's single-case inputs are built from.
    pub(crate) fn parts(&self) -> Result<LoadCaseParts, InputDecodeError> {
        LoadCaseParts::decode_fields(self.data)
    }
}

/// The fields of one `LoadCase` that its single-case inputs are built from:
/// `loads` and `supports` as given, their content the per-case solve's to
/// decode.
pub(crate) struct LoadCaseParts {
    pub(crate) loads: Value,
    pub(crate) supports: Value,
    /// `Some(x)` iff the case's `options` field is `Option(Some(x))`.
    pub(crate) options_override: Option<Value>,
}

impl DecodeStdlibInput for LoadCaseParts {
    const STRUCTURE: &'static str = "LoadCase";

    fn decode_fields(data: &StructureInstanceData) -> Result<Self, InputDecodeError> {
        Ok(Self {
            loads: required_value(data, Self::STRUCTURE, "loads")?.clone(),
            supports: required_value(data, Self::STRUCTURE, "supports")?.clone(),
            options_override: match data.fields.get("options") {
                Some(Value::Option(Some(options))) => Some((**options).clone()),
                _ => None,
            },
        })
    }
}
