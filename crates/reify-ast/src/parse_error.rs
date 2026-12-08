//! The parse error the parser emits, and the rule that renders its position.

use reify_core::{DiagnosticCode, SourceSpan};

/// Which family of parse error this is, so consumers tell families apart by data rather
/// than by message text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParseErrorKind {
    /// A parse error with no more specific kind.
    Syntax,
    /// A member-list line the grammar joined onto the previous member's expression.
    MemberContinuationAmbiguity,
    /// A CST fault no lowering error touched, reported by the module-level backstop.
    UnattributedFault,
}

impl ParseErrorKind {
    /// The diagnostic code a parse error of this kind is reported under.
    pub fn diagnostic_code(self) -> DiagnosticCode {
        match self {
            Self::Syntax => DiagnosticCode::ParseSyntaxError,
            Self::MemberContinuationAmbiguity => DiagnosticCode::MemberContinuationAmbiguity,
            Self::UnattributedFault => DiagnosticCode::UnattributedParseFault,
        }
    }
}

/// A parse error.
#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: String,
    pub span: SourceSpan,
    pub kind: ParseErrorKind,
}

impl ParseError {
    /// The constructor every `ParseError` the parser emits is built through, so that a change
    /// to what a parse error carries has one construction site to follow.
    pub fn new(kind: ParseErrorKind, message: impl Into<String>, span: SourceSpan) -> Self {
        Self {
            message: message.into(),
            span,
            kind,
        }
    }

    /// Render as `line:col: message`, both 1-based, using the source text the span indexes.
    ///
    /// INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md), task #5392:
    /// a parse error a user cannot locate is only marginally better than silence. `SourceSpan`
    /// carries byte offsets only, and this — like every parse-error renderer here — converts
    /// them through `line_col_with_offsets`, the single home of that rule, so every caller
    /// reports positions the same way.
    ///
    /// Degrades rather than aborting on a span that does not index `source`: the prelude
    /// sentinel ([`SourceSpan::PRELUDE_SENTINEL_OFFSET`]) becomes the canonical
    /// "no user-file location" fallback `1:1`, and any other out-of-range offset (a stale
    /// span, or one belonging to a different file) is clamped to `source.len()`. See
    /// `line_col_with_offsets` for why each is handled that way.
    ///
    /// This builds a newline table to serve ONE lookup, which is the same O(len(source)) it
    /// would cost to scan; rendering a whole list should go through
    /// [`render_all`](Self::render_all) instead, which builds one table for all of them.
    pub fn render(&self, source: &str) -> String {
        self.render_with_offsets(source, &reify_core::build_line_offsets(source))
    }

    /// Render every error in `errors` against `source`, building the newline table ONCE.
    ///
    /// INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md), task #5392.
    /// [`render`](Self::render) is O(len(source)) per call, and every caller renders in a loop
    /// over `Parsed::errors`, so the naive shape costs O(errors × len(source)). That was
    /// tolerable when a malformed file produced one or two parse errors; it is not now that
    /// `diagnose_error_node` emits up to 8 diagnostics per `ERROR` node and a file can carry
    /// several such nodes (measured on the 24-broken-function corpus: 22 diagnostics from one
    /// parse), each of which would re-scan the whole source from byte 0.
    ///
    /// Same output as mapping [`render`](Self::render), one string per input error, in order —
    /// by construction, since both resolve positions through `line_col_with_offsets` (via
    /// `locate_each`) and format through `render_at`.
    pub fn render_all(errors: &[ParseError], source: &str) -> Vec<String> {
        Self::locate_each(errors, source, Self::render_at)
    }

    /// The batching policy every list consumer shares: resolve each error's position against
    /// ONE newline table for the whole list, then let `at` turn the error and its position
    /// into an output.
    pub(crate) fn locate_each<'a, T>(
        errors: &'a [ParseError],
        source: &str,
        at: impl Fn(&'a ParseError, usize, usize) -> T,
    ) -> Vec<T> {
        // The only short-circuit worth having: with nothing to render, the table would be a
        // scan of the whole source for no lookups at all. A SINGLE error is deliberately NOT
        // special-cased — `render` builds exactly this same table to serve its one lookup, so
        // forking there would buy nothing and leave two code paths to keep in agreement.
        if errors.is_empty() {
            return Vec::new();
        }
        let line_offsets = reify_core::build_line_offsets(source);
        errors
            .iter()
            .map(|e| {
                let (line, col) = e.line_col_with_offsets(source, &line_offsets);
                at(e, line, col)
            })
            .collect()
    }

    /// [`render`](Self::render) against a pre-built newline table.
    ///
    /// INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md), task #5392.
    /// `line_offsets` must be [`reify_core::build_line_offsets`] of the SAME `source`; passing
    /// another file's table yields a wrong position, never a panic. The position comes from
    /// `line_col_with_offsets`, which documents the rule and its degenerate inputs.
    pub fn render_with_offsets(&self, source: &str, line_offsets: &[usize]) -> String {
        let (line, col) = self.line_col_with_offsets(source, line_offsets);
        self.render_at(line, col)
    }

    /// The `line:col: message` shape, at an already-resolved position.
    fn render_at(&self, line: usize, col: usize) -> String {
        format!("{line}:{col}: {}", self.message)
    }

    /// The 1-based `(line, col)` of this error's span start, against a pre-built newline table.
    ///
    /// O(log M) to find the line plus O(column) to count the codepoints on it, against
    /// [`reify_core::byte_offset_to_line_col`]'s O(len(source)) scan from byte 0.
    ///
    /// Deliberately reproduces that function's semantics exactly, including its two degenerate
    /// inputs, rather than approximating them:
    ///
    /// - The prelude sentinel ([`SourceSpan::PRELUDE_SENTINEL_OFFSET`]) short-circuits to
    ///   `(1, 1)`, the canonical "no user-file location" fallback, before anything indexes
    ///   `source`.
    /// - Any other out-of-range offset (a stale span, or one belonging to a different file) is
    ///   clamped to `source.len()`.
    ///
    /// A `line`/`col` pair is derived the same way `byte_offset_to_line_col` derives it: the
    /// line is one more than the number of `'\n'` strictly before `offset` (a binary search
    /// here, a full character walk there), and the column is one more than the number of
    /// codepoints between the start of that line and `offset`. The column walk starts at the
    /// line start — always a character boundary, since `'\n'` is one byte — and stops at
    /// `offset` without ever slicing there, so an offset that is not a character boundary
    /// degrades to a position rather than panicking, exactly as the scanning version does.
    ///
    /// "Reproduces exactly" is a DUPLICATION, not a settled placement, and
    /// `render_with_offsets_agrees_with_the_scanning_render` — an exhaustive `0..=source.len()`
    /// equivalence test — exists only to hold the two in lockstep. The conversion belongs in
    /// `reify_core` beside [`reify_core::build_line_offsets`] and its table-based INVERSE
    /// `line_col_to_byte_offset_with_offsets`, as the missing forward sibling of that pair,
    /// with [`reify_core::byte_offset_to_line_col`] delegating to it; this method would then
    /// reduce to a call to it and that test would collapse to a couple of unit cases. Only the
    /// PARSE-ERROR formatting has a reason to live here — `reify-cli` cannot name
    /// `reify_ast::ParseError` — and that reason does not extend to the line/col algorithm,
    /// since `reify-cli` depends on `reify-core` directly. Not done here: `reify-core` is
    /// outside task #5392's lock set.
    fn line_col_with_offsets(&self, source: &str, line_offsets: &[usize]) -> (usize, usize) {
        let offset = self.span.start as usize;
        if offset == SourceSpan::PRELUDE_SENTINEL_OFFSET {
            return (1, 1);
        }
        let offset = offset.min(source.len());

        // Number of newlines strictly before `offset`; `line_offsets` is sorted ascending.
        let preceding_newlines = line_offsets.partition_point(|&nl| nl < offset);
        let line = preceding_newlines + 1;
        let line_start = match preceding_newlines.checked_sub(1) {
            Some(i) => line_offsets[i] + 1,
            None => 0,
        };
        let col = source[line_start..]
            .char_indices()
            .take_while(|(i, _)| line_start + i < offset)
            .count()
            + 1;
        (line, col)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{ParseError, ParseErrorKind};
    use reify_core::{DiagnosticCode, SourceSpan};

    /// A parse error a user cannot locate is only marginally better than silence.
    ///
    /// INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md), task #5392:
    /// `SourceSpan` carries byte offsets only, and the CLI printed `err.message` alone — no
    /// file, no line, no column. `render` is the single place that converts an offset into a
    /// position a human can act on.
    #[test]
    fn parse_error_render_includes_line_and_column() {
        let source =
            "structure T {\n  let v = f(1)\n}\nfn f(i: Int) -> Real {\n  let x0 = 1\n  x0\n}\n";
        let off = source
            .find("let x0")
            .expect("fixture must contain 'let x0'") as u32;

        let err = ParseError::new(
            ParseErrorKind::Syntax,
            "missing ';' after `let` binding in function body",
            SourceSpan::new(off, off + 6),
        );

        let rendered = err.render(source);

        // `let x0` is on line 5, indented two spaces, so column 3 — both 1-based.
        assert!(
            rendered.starts_with("5:3:"),
            "expected the rendered error to lead with its 1-based line:column position \
             `5:3:`; got {rendered:?}",
        );
        assert!(
            rendered.contains("missing ';'"),
            "the rendered error must still carry its message; got {rendered:?}",
        );
        assert!(
            !rendered.contains('\n'),
            "a rendered parse error must be a single line — a multi-line render means source \
             is being echoed back into the diagnostic; got {rendered:?}",
        );
    }

    /// Offset 0 is the boundary the loop in `byte_offset_to_line_col` never enters: it must
    /// still report `1:1`, not `0:0`.
    #[test]
    fn parse_error_render_at_offset_zero_is_one_one() {
        let source = "fn f() -> Int { 1 }\n";
        let err = ParseError::new(
            ParseErrorKind::Syntax,
            "syntax error in source file",
            SourceSpan::new(0, 2),
        );

        let rendered = err.render(source);
        assert!(
            rendered.starts_with("1:1:"),
            "byte offset 0 must render as the 1-based position `1:1:`; got {rendered:?}",
        );
    }

    /// A prelude-sentinel span must degrade, never abort.
    ///
    /// `SourceSpan::PRELUDE_SENTINEL_OFFSET` (`u32::MAX`) lies far past the end of any real
    /// source. `byte_offset_to_line_col` short-circuits it to `(1, 1)` ahead of its
    /// `debug_assert!(offset <= source.len())`, but only if `render` passes the sentinel
    /// through unclamped — clamping it to `source.len()` first would silently turn a
    /// "no user-file location" marker into a bogus end-of-file position.
    #[test]
    fn parse_error_render_tolerates_the_prelude_sentinel() {
        let source = "fn f() -> Int { 1 }\n";
        let sentinel = SourceSpan::PRELUDE_SENTINEL_OFFSET as u32;
        let err = ParseError::new(
            ParseErrorKind::Syntax,
            "syntax error in source file",
            SourceSpan::new(sentinel, sentinel),
        );

        let rendered = err.render(source);
        assert!(
            rendered.starts_with("1:1:"),
            "a prelude-sentinel span must render as the `1:1:` no-user-file-location \
             fallback rather than panicking or reporting an end-of-file position; \
             got {rendered:?}",
        );
    }

    /// The batch path must agree with the scanning path at EVERY offset.
    ///
    /// INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md), task #5392.
    /// `render_with_offsets` exists only to avoid re-scanning the source once per diagnostic;
    /// it earns that by reproducing `reify_core::byte_offset_to_line_col` exactly, so the two
    /// are compared here at every byte offset of a fixture chosen to hit each way they could
    /// diverge: an offset before any newline (line 1, where the `checked_sub` line-start
    /// branch is taken), offsets on and immediately after a newline (the off-by-one the binary
    /// search would get wrong), MULTI-BYTE characters (byte length != codepoint count, so a
    /// column computed from bytes would drift), consecutive newlines (an empty line, whose
    /// line start IS its line end), a trailing newline, and `source.len()` itself.
    ///
    /// Offsets that fall inside a multi-byte character are included deliberately: a span is
    /// normally on a character boundary, but the scanning version tolerates one that is not,
    /// and a slicing implementation would panic there instead.
    #[test]
    fn render_with_offsets_agrees_with_the_scanning_render() {
        let source = "fn f() -> Int {
  let α = 1

  α + 1
}
";
        let line_offsets = reify_core::build_line_offsets(source);

        for offset in 0..=source.len() {
            let err = ParseError::new(
                ParseErrorKind::Syntax,
                "m",
                SourceSpan::new(offset as u32, offset as u32),
            );
            let (line, col) = reify_core::byte_offset_to_line_col(source, offset);
            assert_eq!(
                err.render_with_offsets(source, &line_offsets),
                format!("{line}:{col}: m"),
                "batch render disagrees with the scanning render at byte offset {offset} \
                 of {source:?}",
            );
        }
    }

    /// `render_all` is the loop the CLI and MCP call sites run: empty in, empty out, and the
    /// spans that have no line to report still degrade rather than panicking.
    ///
    /// INV-SF-7, task #5392. `render_all` has ONE code path — only the empty case returns
    /// early, and it builds nothing — so agreement with mapping `render` holds by
    /// construction and is not what needs pinning. What does is the behaviour on the two
    /// inputs that carry no usable position: an offset past the end of `source` (a stale
    /// span, or one belonging to a different file) and the prelude sentinel.
    #[test]
    fn render_all_handles_empty_input_and_locationless_spans() {
        let source = "fn f() -> Int {
  let x = 1
  x
}
";
        let mk = |off: u32, msg: &str| {
            ParseError::new(ParseErrorKind::Syntax, msg, SourceSpan::new(off, off))
        };

        assert!(
            ParseError::render_all(&[], source).is_empty(),
            "rendering no errors must yield no strings",
        );

        let errors = vec![
            mk(0, "first"),
            mk(18, "second"),
            // Out of range: clamped to the end of the source, never a panic.
            mk(source.len() as u32 + 500, "past end"),
            mk(SourceSpan::PRELUDE_SENTINEL_OFFSET as u32, "prelude"),
        ];
        let rendered = ParseError::render_all(&errors, source);

        assert_eq!(
            rendered.len(),
            errors.len(),
            "render_all must yield one string per input error, in order; got {rendered:?}",
        );

        // Derived, not hard-coded: the clamp target is whatever the canonical scanning
        // conversion reports for the end of the source.
        let (end_line, end_col) = reify_core::byte_offset_to_line_col(source, source.len());
        assert_eq!(
            rendered[2],
            format!("{end_line}:{end_col}: past end"),
            "an out-of-range offset must clamp to the end of the source",
        );
        assert_eq!(
            rendered[3], "1:1: prelude",
            "a prelude-sentinel span has no user-file location and must fall back to `1:1`",
        );
    }

    /// Every `ParseErrorKind`. The match has no wildcard arm, so a new kind does not compile
    /// until it is listed here.
    fn all_kinds() -> [ParseErrorKind; 3] {
        let kinds = [
            ParseErrorKind::Syntax,
            ParseErrorKind::MemberContinuationAmbiguity,
            ParseErrorKind::UnattributedFault,
        ];
        match kinds[0] {
            ParseErrorKind::Syntax
            | ParseErrorKind::MemberContinuationAmbiguity
            | ParseErrorKind::UnattributedFault => kinds,
        }
    }

    /// Consumers tell parse-error families apart by the code each kind maps to, so every kind
    /// has its own code and no two kinds share one.
    #[test]
    fn each_parse_error_kind_maps_to_its_own_diagnostic_code() {
        assert_eq!(
            ParseErrorKind::Syntax.diagnostic_code(),
            DiagnosticCode::ParseSyntaxError,
        );
        assert_eq!(
            ParseErrorKind::MemberContinuationAmbiguity.diagnostic_code(),
            DiagnosticCode::MemberContinuationAmbiguity,
        );
        assert_eq!(
            ParseErrorKind::UnattributedFault.diagnostic_code(),
            DiagnosticCode::UnattributedParseFault,
        );

        let kinds = all_kinds();
        let codes: HashSet<DiagnosticCode> = kinds.iter().map(|k| k.diagnostic_code()).collect();
        assert_eq!(
            codes.len(),
            kinds.len(),
            "two parse-error kinds map to one diagnostic code: {codes:?}",
        );
    }

    /// The kind is data for consumers, never part of the rendered text: the same message at the
    /// same span renders identically whatever its kind.
    #[test]
    fn render_does_not_depend_on_kind() {
        let source = "fn f() -> Int {\n  let x = 1\n  x\n}\n";
        let offset = source.find("let x").expect("fixture must contain 'let x'");
        let span = SourceSpan::new(offset as u32, offset as u32 + 5);
        let message = "missing ';'";
        let errors = all_kinds().map(|kind| ParseError::new(kind, message, span));

        let (line, col) = reify_core::byte_offset_to_line_col(source, offset);
        let expected = format!("{line}:{col}: {message}");
        assert_eq!(
            ParseError::render_all(&errors, source),
            vec![expected.clone(); errors.len()],
        );
        for err in &errors {
            assert_eq!(
                err.render(source),
                expected,
                "render of a {:?} error",
                err.kind
            );
        }
    }

    #[test]
    fn new_carries_its_kind() {
        let span = SourceSpan::new(3, 7);
        let err = ParseError::new(ParseErrorKind::MemberContinuationAmbiguity, "m", span);
        assert_eq!(err.kind, ParseErrorKind::MemberContinuationAmbiguity);
        assert_eq!(err.message, "m");
        assert_eq!(err.span, span);
    }
}
