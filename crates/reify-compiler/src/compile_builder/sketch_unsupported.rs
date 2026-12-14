//! The specialization-scope pass of α's sketch rejection: [`validate_module`]
//! reports every sketch block inside a specialization body or keyed override
//! block with `crate::sketch_unsupported::diagnostic`, the one message.
//!
//! The message lives outside compile_builder because guards must not depend on
//! compile_builder (PRD compiler-module-namespace σ).
//!
//! Deletion boundary: constrained-2d-sketch γ (#5508) replaces the rejection
//! with real compile lowering and removes this module together with its call
//! sites.

use reify_ast::{MemberDecl, ParsedModule};
use reify_core::Diagnostic;

use super::specialization_scope_check::for_each_specialization_member;
use crate::sketch_unsupported::diagnostic;

/// Reject every sketch block that sits inside a specialization scope.
///
/// Scope roots and their traversal come from the §8.7 check's own walker, so
/// both passes see exactly the same members. That walker never descends into a
/// sketch body, so a block is reported once, as a unit.
pub(crate) fn validate_module(parsed: &ParsedModule, diagnostics: &mut Vec<Diagnostic>) {
    for_each_specialization_member(parsed, &mut |member| {
        if let MemberDecl::Sketch(sketch) = member {
            diagnostics.push(diagnostic(sketch.span));
        }
    });
}
