//! The fixture guard of a lost-text test row: some parse error spans the
//! probed offset. Shared by the lost-text rows of the `cursor`, `goto_def`,
//! `hover` and `references::cross_file` tests, so every row guards the offset
//! it probes rather than merely that the fixture holds some error. Also the
//! one parse-error fixture both the `cursor` and `references::cross_file`
//! tests read: [`MEMBER_CONTINUATION_SRC`].
//!
//! Compiled only under `cfg(test)`. The guard reads `parsed.errors` itself
//! rather than calling [`super::lost_to_recovery`], so a fixture check never
//! leans on the predicate under test.

use reify_ast::ParsedModule;

/// A member-list row the grammar joined onto the previous member's
/// expression: `let x = 2mm * b`. The tree is clean, so the continuation check
/// reports a `MemberContinuationAmbiguity` at the row-leading `b`, and the AST
/// still holds that `b` as a use of `param b`: an error spans it, yet the
/// parse lost nothing there.
pub(crate) const MEMBER_CONTINUATION_SRC: &str =
    "structure S {\n    param b : Length = 1mm\n    let x = 2mm *\n    b\n}";

/// Whether some parse error of `parsed` spans byte `offset`: its half-open
/// `[start, end)` holds it.
pub(crate) fn parse_error_spans(parsed: &ParsedModule, offset: usize) -> bool {
    parsed
        .errors
        .iter()
        .any(|error| (error.span.start as usize..error.span.end as usize).contains(&offset))
}

/// Assert some parse error of `parsed` spans byte `offset`, so a lost-text
/// fixture that stops being broken at the probed offset fails here instead of
/// passing vacuously.
#[track_caller]
pub(crate) fn assert_parse_error_spans(parsed: &ParsedModule, offset: usize) {
    assert!(
        parse_error_spans(parsed, offset),
        "fixture: a parse error must span byte {offset}, got {:?}",
        parsed.errors
    );
}
