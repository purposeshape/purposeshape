//! α's loud "not yet supported" contract for `MemberDecl::Sketch`
//! (constrained-2d-sketch α, task 5506).
//!
//! α lands the `sketch { … }` grammar, AST and lowering but no compile
//! semantics, so every position that admits a sketch block must reject it with
//! an Error rather than drop it silently (INV-SF-1 / PRD §5 D14). This module is
//! the single home of that rejection: [`diagnostic`] is the one message, used
//! by the structure-level member loop (entity.rs), the guarded-member loop
//! (guards.rs) and `compile_builder::sketch_unsupported::validate_module`,
//! which covers the positions neither loop enters — specialization bodies and
//! keyed override blocks.
//!
//! Deletion boundary: constrained-2d-sketch γ (#5508) replaces the rejection
//! with real compile lowering and removes this module together with its call
//! sites.

use reify_core::{Diagnostic, DiagnosticLabel, SourceSpan};

/// The rejection for one sketch block, labelled across `span`.
pub(crate) fn diagnostic(span: SourceSpan) -> Diagnostic {
    Diagnostic::error( // pdiag:allow — α mints no code; γ (#5508) owns the E_SKETCH_* surface and deletes this module
        "sketch blocks are not yet supported \
         (compile lowering lands in constrained-2d-sketch task γ)",
    )
    .with_label(DiagnosticLabel::new(span, "not yet supported"))
}
