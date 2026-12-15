//! The lowering's diagnostic sink: every parse error lowering emits goes through one
//! [`DiagSink`], which owns the error vector and its interior mutability.
//!
//! INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md): a diagnostic is
//! one line, quotes source only through a bounded excerpt, and is located at the fault. The
//! primitives that hold that rule live here, beside the vector they write. Like its siblings,
//! this module reads a bare `tree_sitter::Node` plus the source text and no lowering state.

use std::cell::RefCell;

use reify_ast::{ParseError, ParseErrorKind};
use reify_core::SourceSpan;
use tree_sitter::Node;

use super::detached_unit;
use super::fault_diagnosis::{fault_anchor, frame_fault_reports};

/// A short, single-line excerpt of `text`, safe to interpolate into a diagnostic message.
///
/// INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md), task #5392:
/// a diagnostic that reprints a block of source is unreadable, and on a recovered parse
/// the node in question can span an entire declaration. Truncates at the first newline,
/// then to at most 40 characters, appending an ellipsis when anything was cut.
///
/// Truncation is on a CHARACTER boundary via `char_indices`, never a byte slice: the
/// source is UTF-8 and `&s[..40]` would panic mid-codepoint on any non-ASCII input.
fn bounded_excerpt(text: &str) -> String {
    const MAX_CHARS: usize = 40;
    let (first_line, had_newline) = match text.find('\n') {
        Some(i) => (&text[..i], true),
        None => (text, false),
    };
    match first_line.char_indices().nth(MAX_CHARS) {
        Some((byte_idx, _)) => format!("{}…", &first_line[..byte_idx]),
        None if had_newline => format!("{first_line}…"),
        None => first_line.to_string(),
    }
}

/// The errors one lowering emits over `source`, in emission order.
///
/// Interior mutability, so that `&self` lowering methods can emit; only this type touches
/// the `RefCell`, so no caller can hold a borrow across an emission.
pub(super) struct DiagSink<'a> {
    source: &'a str,
    errors: RefCell<Vec<ParseError>>,
}

/// A point in a [`DiagSink`]'s emission history, taken by [`DiagSink::mark`] and asked
/// [`DiagSink::emitted_since`]: "did the pass I just ran speak?".
pub(super) struct DiagMark(usize);

impl<'a> DiagSink<'a> {
    /// An empty sink over `source`.
    pub(super) fn new(source: &'a str) -> Self {
        Self {
            source,
            errors: RefCell::new(Vec::new()),
        }
    }

    /// Push a `Syntax`-kind parse error.
    pub(super) fn push_error(&self, message: String, span: SourceSpan) {
        self.errors
            .borrow_mut()
            .push(ParseError::new(ParseErrorKind::Syntax, message, span));
    }

    /// Push a parse error for a faulty subtree, narrowing the span to the first
    /// ERROR/MISSING descendant so the diagnostic points at the fault itself
    /// rather than at the whole enclosing construct.
    ///
    /// INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md),
    /// task #5392: when a subtree carries an ERROR or MISSING node the lowered
    /// AST no longer corresponds to the source, so the construct must be refused
    /// loudly rather than lowered best-effort. Dropping it silently is what let a
    /// missing `;` in a function body evaporate a `let` binding and change the
    /// program's value with no diagnostic at all.
    ///
    /// `message` must be one line and must never interpolate RAW `node_text`: echoing a
    /// multi-line slice of source is what made these diagnostics unreadable and
    /// mislocated. A bounded [`Self::snippet`] excerpt is the only permitted source text
    /// (see [`Self::push_fault_error_with_excerpt`]).
    ///
    /// When the anchor is a detached unit suffix, [`Self::with_detached_unit_hint`] appends a
    /// remedy.
    pub(super) fn push_fault_error(&self, node: Node, message: impl Into<String>) {
        let anchor = fault_anchor(node);
        let message = self.with_detached_unit_hint(message.into(), anchor);
        self.push_error(message, self.span(anchor));
    }

    /// `message` with [`detached_unit::remedy_hint`] appended when `fault` is a unit detached
    /// from its number (`1000.0 N/m`, rejected on purpose by docs/prds/unit-expressions.md
    /// §3.1, task #7190), else `message` unchanged. The one append rule shared by every place
    /// a fault becomes a message; the hint quotes through [`bounded_excerpt`].
    pub(super) fn with_detached_unit_hint(&self, mut message: String, fault: Node) -> String {
        if let Some(hint) = detached_unit::remedy_hint(fault, self.source, bounded_excerpt) {
            message.push_str(&hint);
        }
        message
    }

    /// Push `<what>: <snippet(node)>`, located at `node`'s first fault by
    /// [`Self::push_fault_error`]'s rule.
    ///
    /// INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md), tasks
    /// #5392 and #6156: the excerpt says WHICH construct or text, the span says WHERE.
    /// Spanning the whole node instead reported every fault inside a body at the start of
    /// the construct enclosing it.
    pub(super) fn push_fault_error_with_excerpt(&self, node: Node, what: &str) {
        self.push_fault_error(node, format!("{what}: {}", self.snippet(node)));
    }

    /// Report each fault in a container's frame (header, braces, guard condition) that no
    /// error yet touches, by [`frame_fault_reports`], through [`Self::push_fault_error`].
    /// Called after the header is lowered, so a precise header report wins, and before the
    /// member bodies, so no body error can hide a missing brace.
    pub(super) fn report_frame_faults(&self, container: Node) {
        let reports = frame_fault_reports(container, &self.errors.borrow());
        for report in reports {
            self.push_fault_error(report.part, report.message);
        }
    }

    /// Extract the source text for a node.
    pub(super) fn node_text(&self, node: Node) -> &'a str {
        &self.source[node.start_byte()..node.end_byte()]
    }

    /// Create a SourceSpan from a tree-sitter node.
    pub(super) fn span(&self, node: Node) -> SourceSpan {
        SourceSpan::new(node.start_byte() as u32, node.end_byte() as u32)
    }

    /// A short, single-line excerpt of a node's source text, safe to interpolate into a
    /// diagnostic message: [`bounded_excerpt`] of the node's text.
    pub(super) fn snippet(&self, node: Node) -> String {
        bounded_excerpt(self.node_text(node))
    }

    /// The current point in the emission history.
    pub(super) fn mark(&self) -> DiagMark {
        DiagMark(self.errors.borrow().len())
    }

    /// Whether any error was emitted after `mark` was taken.
    pub(super) fn emitted_since(&self, mark: &DiagMark) -> bool {
        self.errors.borrow().len() > mark.0
    }

    /// Whether no error has been emitted yet.
    pub(super) fn is_empty(&self) -> bool {
        self.errors.borrow().is_empty()
    }

    /// The emitted errors, in emission order.
    pub(super) fn into_inner(self) -> Vec<ParseError> {
        self.errors.into_inner()
    }
}

#[cfg(test)]
mod tests {
    use reify_core::SourceSpan;
    use tree_sitter::Node;

    use super::super::fault_diagnosis::with_root;
    use super::DiagSink;

    fn first_child_of_kind<'t>(root: Node<'t>, kind: &str) -> Node<'t> {
        let mut cursor = root.walk();
        root.children(&mut cursor)
            .find(|child| child.kind() == kind)
            .unwrap_or_else(|| panic!("fixture must contain a top-level {kind}"))
    }

    #[test]
    fn a_mark_tells_whether_anything_was_emitted_after_it() {
        let sink = DiagSink::new("structure S {}\n");
        assert!(sink.is_empty());
        let mark = sink.mark();
        assert!(!sink.emitted_since(&mark));
        sink.push_error("first".to_string(), SourceSpan::new(0, 1));
        assert!(sink.emitted_since(&mark));
        assert!(!sink.is_empty());
        let later = sink.mark();
        assert!(!sink.emitted_since(&later));
    }

    #[test]
    fn a_fault_error_quotes_the_construct_and_points_at_its_first_fault() {
        let source = "@foo(1 +)\nstructure S { param x: Real }";
        let missing_operand = source.find("+)").expect("fixture holds `+)`") + 1;
        with_root(source, |root| {
            let annotation = first_child_of_kind(root, "annotation");
            assert!(
                annotation.has_error(),
                "the fixture must carry a fault inside the annotation"
            );
            assert_ne!(annotation.start_byte(), missing_operand);

            let sink = DiagSink::new(source);
            sink.push_fault_error_with_excerpt(annotation, "invalid annotation");
            let errors = sink.into_inner();

            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(errors[0].message, "invalid annotation: @foo(1 +)");
            assert_eq!(errors[0].span.start as usize, missing_operand, "{errors:?}");
        });
    }

    #[test]
    fn a_fault_error_at_a_detached_unit_carries_its_remedy() {
        let source = "structure S { let k = 1000.0 N/m }";
        let unit = source.find(" N/m").expect("fixture holds ` N/m`") + 1;
        with_root(source, |root| {
            let structure = first_child_of_kind(root, "structure_definition");

            let sink = DiagSink::new(source);
            sink.push_fault_error(structure, "invalid let");
            let errors = sink.into_inner();

            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(
                errors[0].message,
                "invalid let — if `N` in `k` is a unit, it must follow its number with no \
                 whitespace: write `1000.0N` in place of `1000.0 N`"
            );
            assert_eq!(errors[0].span.start as usize, unit, "{errors:?}");
        });
    }

    #[test]
    fn a_frame_fault_is_reported_unless_an_error_in_the_sink_already_touches_it() {
        let source = "structure S junk { param a : Real }";
        let junk = source.find("junk").expect("fixture holds `junk`");
        with_root(source, |root| {
            let structure = first_child_of_kind(root, "structure_definition");

            let fresh = DiagSink::new(source);
            fresh.report_frame_faults(structure);
            let errors = fresh.into_inner();
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(
                errors[0].message,
                "syntax error in structure definition header"
            );
            assert_eq!(errors[0].span.start as usize, junk, "{errors:?}");

            let already_reported = DiagSink::new(source);
            let junk_span = SourceSpan::new(junk as u32, (junk + "junk".len()) as u32);
            already_reported.push_error("earlier".to_string(), junk_span);
            already_reported.report_frame_faults(structure);
            let messages: Vec<String> = already_reported
                .into_inner()
                .into_iter()
                .map(|e| e.message)
                .collect();
            assert_eq!(messages, ["earlier"]);
        });
    }

    #[test]
    fn a_snippet_of_a_multi_line_node_is_its_first_line_marked_as_cut() {
        let source = "structure S {\n  let a = 1\n}\n";
        with_root(source, |root| {
            let structure = first_child_of_kind(root, "structure_definition");
            assert_eq!(DiagSink::new(source).snippet(structure), "structure S {…");
        });
    }

    #[test]
    fn into_inner_returns_the_errors_in_push_order() {
        let sink = DiagSink::new("structure S {}\n");
        for message in ["first", "second", "third"] {
            sink.push_error(message.to_string(), SourceSpan::new(0, 1));
        }
        let messages: Vec<String> = sink.into_inner().into_iter().map(|e| e.message).collect();
        assert_eq!(messages, ["first", "second", "third"]);
    }
}
