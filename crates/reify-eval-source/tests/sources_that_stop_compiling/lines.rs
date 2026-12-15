//! Where a byte offset falls in a file's text, as a 1-based line number.

/// The 1-based line of byte `offset` in `text`; `None` past its end.
pub fn line_of(text: &str, offset: usize) -> Option<usize> {
    let before = text.as_bytes().get(..offset)?;
    Some(1 + before.iter().filter(|byte| **byte == b'\n').count())
}
