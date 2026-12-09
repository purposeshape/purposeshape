//! The one decoder of the fault envelope `wrap_occt_call` (`cpp/occt_wrapper.cpp`)
//! puts in a bridge exception's `what()`.
//!
//! Grammar: `<tag><op>: <detail>` for a Contract fault, and
//! `<tag>OCCT <op>: <detail>` for a Native or Internal one, where `<tag>` is one
//! [`FfiFaultTag`] byte and `<op>` is non-empty and ends at the first `": "`.
//! Any other `what()` is un-enveloped — an [`FfiFaultKind::Internal`] fault
//! with no op, whose detail is the whole text verbatim.

use std::fmt;

use reify_ir::{ExportError, GeometryError, KernelFault, QueryError, TessError};

use crate::ffi::ffi::FfiFaultTag;

/// The head the rendered text puts before the op of a Native or Internal fault.
const OCCT_HEAD: &str = "OCCT ";

/// Who is at fault when a bridge call throws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FfiFaultKind {
    /// A precondition or postcondition Reify itself checks (`ContractViolation`).
    Contract,
    /// A failure OCCT raised (`Standard_Failure`).
    Native,
    /// Anything unforeseen: another C++ exception, or a throw that bypassed the
    /// envelope.
    Internal,
}

/// A bridge exception, decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FfiFault {
    pub(crate) kind: FfiFaultKind,
    /// The bridge symbol that failed; `None` when the throw carried no envelope.
    pub(crate) op: Option<String>,
    pub(crate) detail: String,
}

impl From<cxx::Exception> for FfiFault {
    fn from(exception: cxx::Exception) -> Self {
        decode(exception.what())
    }
}

fn decode(what: &str) -> FfiFault {
    enveloped(what).unwrap_or_else(|| FfiFault {
        kind: FfiFaultKind::Internal,
        op: None,
        detail: what.to_owned(),
    })
}

fn enveloped(what: &str) -> Option<FfiFault> {
    let tag = FfiFaultTag {
        repr: *what.as_bytes().first()?,
    };
    let kind = match tag {
        FfiFaultTag::Contract => FfiFaultKind::Contract,
        FfiFaultTag::Native => FfiFaultKind::Native,
        FfiFaultTag::Internal => FfiFaultKind::Internal,
        FfiFaultTag { .. } => return None,
    };
    // Every tag is one ASCII byte, so the text after it starts on a char boundary.
    let text = &what[1..];
    let text = match kind {
        FfiFaultKind::Contract => text,
        FfiFaultKind::Native | FfiFaultKind::Internal => text.strip_prefix(OCCT_HEAD)?,
    };
    let (op, detail) = text.split_once(": ")?;
    if op.is_empty() {
        return None;
    }
    Some(FfiFault {
        kind,
        op: Some(op.to_owned()),
        detail: detail.to_owned(),
    })
}

/// The user-visible text: `<op>: <detail>` for a Contract fault,
/// `OCCT <op>: <detail>` for the other kinds, and the bare detail when no op
/// is known.
impl fmt::Display for FfiFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.op, self.kind) {
            (None, _) => f.write_str(&self.detail),
            (Some(op), FfiFaultKind::Contract) => write!(f, "{op}: {}", self.detail),
            (Some(op), FfiFaultKind::Native | FfiFaultKind::Internal) => {
                write!(f, "{OCCT_HEAD}{op}: {}", self.detail)
            }
        }
    }
}

/// The one FFI-fault class policy: a Contract fault is a `ContractViolation`
/// (its op dropped, since user text renders from the detail); a Native or
/// Internal fault is a `KernelFailure` keeping the decoded op, empty when the
/// throw carried no envelope.
impl From<FfiFault> for KernelFault {
    fn from(fault: FfiFault) -> Self {
        match fault.kind {
            FfiFaultKind::Contract => KernelFault::ContractViolation {
                detail: fault.detail,
            },
            FfiFaultKind::Native | FfiFaultKind::Internal => KernelFault::KernelFailure {
                op: fault.op.unwrap_or_default(),
                detail: fault.detail,
            },
        }
    }
}

impl From<FfiFault> for GeometryError {
    fn from(fault: FfiFault) -> Self {
        KernelFault::from(fault).into()
    }
}

impl From<FfiFault> for QueryError {
    fn from(fault: FfiFault) -> Self {
        KernelFault::from(fault).into()
    }
}

impl From<FfiFault> for ExportError {
    fn from(fault: FfiFault) -> Self {
        KernelFault::from(fault).into()
    }
}

impl From<FfiFault> for TessError {
    fn from(fault: FfiFault) -> Self {
        KernelFault::from(fault).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` behind `tag`'s one wire byte, as `throw_fault` lays it out.
    fn tagged(tag: FfiFaultTag, text: &str) -> String {
        let mut what = String::from(char::from(tag.repr));
        what.push_str(text);
        what
    }

    /// The fallback: an op-less Internal fault carrying `what` verbatim.
    fn unenveloped(what: &str) -> FfiFault {
        FfiFault {
            kind: FfiFaultKind::Internal,
            op: None,
            detail: what.to_owned(),
        }
    }

    /// One well-formed envelope per kind decodes to its kind, op and detail —
    /// the op ending at the FIRST `": "` — and renders as the text behind the
    /// tag, independently of the C++ encoder.
    #[test]
    fn well_formed_envelope_decodes_each_kind_and_renders_the_text_behind_its_tag() {
        let cases = [
            (
                FfiFaultTag::Contract,
                "make_box: width must be positive",
                FfiFaultKind::Contract,
                "make_box",
                "width must be positive",
            ),
            (
                FfiFaultTag::Native,
                "OCCT make_box: Standard_ConstructionError (no message)",
                FfiFaultKind::Native,
                "make_box",
                "Standard_ConstructionError (no message)",
            ),
            (
                FfiFaultTag::Internal,
                "OCCT make_box: unexpected: a: b",
                FfiFaultKind::Internal,
                "make_box",
                "unexpected: a: b",
            ),
        ];
        for (tag, text, kind, op, detail) in cases {
            let fault = decode(&tagged(tag, text));
            let expected = FfiFault {
                kind,
                op: Some(op.to_owned()),
                detail: detail.to_owned(),
            };
            assert_eq!(fault, expected, "{text:?}");
            assert_eq!(fault.to_string(), text);
        }
    }

    /// A `what()` that breaks any part of the grammar is un-enveloped, whatever
    /// its first byte: an op-less Internal fault whose detail is the whole text.
    #[test]
    fn malformed_envelope_decodes_to_an_opless_internal_fault_with_the_raw_text() {
        let cases = [
            String::new(),
            "make_box: no tag byte".to_owned(),
            tagged(FfiFaultTag { repr: 4 }, "make_box: not a tag byte"),
            tagged(FfiFaultTag::Contract, ""),
            tagged(FfiFaultTag::Native, "make_box: no OCCT head"),
            tagged(FfiFaultTag::Internal, "make_box: no OCCT head"),
            tagged(FfiFaultTag::Contract, "make_box has no separator"),
            tagged(FfiFaultTag::Native, "OCCT make_box has no separator"),
            tagged(FfiFaultTag::Contract, ": empty op"),
            tagged(FfiFaultTag::Internal, "OCCT : empty op"),
        ];
        for what in cases {
            assert_eq!(decode(&what), unenveloped(&what), "{what:?}");
        }
    }

    fn contract_fault() -> FfiFault {
        decode(&tagged(
            FfiFaultTag::Contract,
            "make_box: width must be positive",
        ))
    }

    fn native_fault() -> FfiFault {
        decode(&tagged(
            FfiFaultTag::Native,
            "OCCT make_box: Standard_ConstructionError (no message)",
        ))
    }

    fn internal_fault() -> FfiFault {
        decode(&tagged(
            FfiFaultTag::Internal,
            "OCCT make_box: unexpected: a: b",
        ))
    }

    const UNENVELOPED_WHAT: &str = "make_box: no tag byte";

    fn unenveloped_fault() -> FfiFault {
        decode(UNENVELOPED_WHAT)
    }

    fn one_fault_of_each_kind() -> [FfiFault; 4] {
        [
            contract_fault(),
            native_fault(),
            internal_fault(),
            unenveloped_fault(),
        ]
    }

    /// The one class policy: a Contract fault is a `ContractViolation` (its op
    /// dropped), a Native or Internal one a `KernelFailure` keeping the op, and
    /// an un-enveloped one a `KernelFailure` with an empty op and the whole
    /// `what()` as detail.
    #[test]
    fn kernel_fault_from_ffi_fault_classes_each_kind() {
        let cases = [
            (
                contract_fault(),
                KernelFault::ContractViolation {
                    detail: "width must be positive".to_owned(),
                },
            ),
            (
                native_fault(),
                KernelFault::KernelFailure {
                    op: "make_box".to_owned(),
                    detail: "Standard_ConstructionError (no message)".to_owned(),
                },
            ),
            (
                internal_fault(),
                KernelFault::KernelFailure {
                    op: "make_box".to_owned(),
                    detail: "unexpected: a: b".to_owned(),
                },
            ),
            (
                unenveloped_fault(),
                KernelFault::KernelFailure {
                    op: String::new(),
                    detail: UNENVELOPED_WHAT.to_owned(),
                },
            ),
        ];
        for (fault, expected) in cases {
            assert_eq!(KernelFault::from(fault.clone()), expected, "{fault:?}");
        }
    }

    /// `GeometryError::from` gives the flat namesake of the fault's class.
    #[test]
    fn geometry_error_from_ffi_fault_is_the_flat_namesake_of_its_class() {
        for fault in one_fault_of_each_kind() {
            let expected = KernelFault::from(fault.clone());
            let error = GeometryError::from(fault);
            match KernelFault::try_from(error) {
                Ok(back) => assert_eq!(back, expected),
                Err(other) => panic!("expected the flat {expected:?}, got {other:?}"),
            }
        }
    }

    /// Each site error nests the fault's class as its `Kernel` variant.
    #[test]
    fn site_errors_from_ffi_fault_nest_its_class_as_kernel() {
        for fault in one_fault_of_each_kind() {
            let expected = KernelFault::from(fault.clone());
            match QueryError::from(fault.clone()) {
                QueryError::Kernel(k) => assert_eq!(k, expected),
                other => panic!("expected QueryError::Kernel({expected:?}), got {other:?}"),
            }
            match ExportError::from(fault.clone()) {
                ExportError::Kernel(k) => assert_eq!(k, expected),
                other => panic!("expected ExportError::Kernel({expected:?}), got {other:?}"),
            }
            match TessError::from(fault) {
                TessError::Kernel(k) => assert_eq!(k, expected),
                other => panic!("expected TessError::Kernel({expected:?}), got {other:?}"),
            }
        }
    }
}
