//! The one decoder of the fault envelope `wrap_occt_call` (`cpp/occt_wrapper.cpp`)
//! puts in a bridge exception's `what()`.
//!
//! Grammar: `<tag><op>: <detail>` for a Contract fault, and
//! `<tag>OCCT <op>: <detail>` for a Native or Internal one, where `<tag>` is one
//! [`FfiFaultTag`] byte and `<op>` is non-empty and ends at the first `": "`.
//! Any other `what()` is un-enveloped — an [`FfiFaultKind::Internal`] fault
//! with no op, whose detail is the whole text verbatim.

use std::fmt;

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
