//! What a purpose's body may hold (PRD 5.7; D13 items 22 and 23). A purpose
//! only checks: it decides no unknown and optimises nothing, so an `auto` or
//! an objective written in its body is a coded error. Only a structure
//! definition applies a purpose, so a purpose line in a purpose's body, or
//! in a trait's, is one too. As in a sub's braces, a rejected member stays
//! in its table with no units, and what it holds is rejected with it,
//! unreported.

use reify_ast::{Declaration, MaximizeDecl, MemberDecl, MinimizeDecl, TraitDecl};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan};

use crate::braces::written_auto;
use crate::group::held_branches;

/// The coded error that the body of the purpose `purpose` cannot hold the
/// member `decl`; `None` for a member it holds. A purpose line is never
/// lowered as an application there.
pub(crate) fn rejection(decl: &MemberDecl, purpose: &str) -> Option<Diagnostic> {
    let (code, message, span) = match decl {
        MemberDecl::PurposeApplication(applied) => (
            DiagnosticCode::PurposeApplicationMisplaced,
            format!(
                "a purpose applied in the body of purpose `{purpose}`; {}",
                APPLY_IN_A_DEFINITION
            ),
            applied.span,
        ),
        MemberDecl::Minimize(MinimizeDecl { span, .. })
        | MemberDecl::Maximize(MaximizeDecl { span, .. }) => (
            DiagnosticCode::ObjectiveInPurpose,
            format!("an objective inside purpose `{purpose}`; write it in the definition"),
            *span,
        ),
        _ => (
            DiagnosticCode::AutoInPurpose,
            format!(
                "an `auto` inside purpose `{purpose}`; a purpose only checks, so it decides no \
                 unknown"
            ),
            written_auto(decl)?,
        ),
    };
    Some(misplaced(code, message, span, "in a purpose's body"))
}

/// The coded error of each purpose line the traits of `declarations` write,
/// those in their `where` blocks included. A conformer does not inherit the
/// line, so each is reported once, at its trait.
pub(crate) fn trait_rejections(declarations: &[Declaration]) -> Vec<Diagnostic> {
    let mut rejections = Vec::new();
    for declaration in declarations {
        if let Declaration::Trait(declared) = declaration {
            trait_lines(declared, &declared.members, &mut rejections);
        }
    }
    rejections
}

fn trait_lines(declared: &TraitDecl, members: &[MemberDecl], into: &mut Vec<Diagnostic>) {
    for member in members {
        if let MemberDecl::PurposeApplication(applied) = member {
            into.push(misplaced(
                DiagnosticCode::PurposeApplicationMisplaced,
                format!(
                    "a purpose applied in trait `{}`; {APPLY_IN_A_DEFINITION}",
                    declared.name
                ),
                applied.span,
                "in a trait",
            ));
        }
        for branch in held_branches(member) {
            trait_lines(declared, branch, into);
        }
    }
}

const APPLY_IN_A_DEFINITION: &str = "apply a purpose only in a structure definition";

fn misplaced(code: DiagnosticCode, message: String, span: SourceSpan, label: &str) -> Diagnostic {
    Diagnostic::error(message)
        .with_code(code)
        .with_label(DiagnosticLabel::new(span, label))
}
