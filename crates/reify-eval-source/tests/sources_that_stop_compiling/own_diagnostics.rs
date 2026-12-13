//! Which of a program's second-output errors belong to one file's own text.

use reify_core::DiagnosticCode;

/// One error of the second output that belongs to a file's own text.
#[derive(Debug, Clone)]
pub struct Refusal {
    pub code: Option<DiagnosticCode>,
    /// 1-based, of the first label's start; `None` with no label in the text.
    pub line: Option<usize>,
    pub message: String,
}
