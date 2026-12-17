//! Refuses an assignment in a sub's braces named by a path of two or more
//! names (`sub m : Mid { leaf.t = auto }`), which the old compiler gives no
//! meaning: docs/prds/solve-on-the-core.md leaf ψ₂, decision D17.

use reify_ast::{Declaration, MemberDecl, ParsedModule, walk_all_member_bodies};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};

/// One [`DiagnosticCode::AssignmentPathNotSupported`] error for each
/// assignment written by path in the braces of any sub of `parsed`: in a
/// structure, occurrence, trait or purpose body, a structure nested in a
/// purpose, a guarded branch, a keyed entry or a derived body.
///
/// The member lists come from [`Declaration::member_scopes`], which must name
/// every declaration kind that owns one, so the braces paths of a kind that
/// gains a member list reach this check, not only entity.rs, which reads
/// one-name assignments only and would drop them unreported.
pub(crate) fn validate_module(parsed: &ParsedModule, diagnostics: &mut Vec<Diagnostic>) {
    for scope in parsed
        .declarations
        .iter()
        .flat_map(Declaration::member_scopes)
    {
        validate_members(scope.members, diagnostics);
    }
}

fn validate_members(members: &[MemberDecl], diagnostics: &mut Vec<Diagnostic>) {
    walk_all_member_bodies(members, &mut |member| {
        let MemberDecl::Sub(sub) = member else {
            return;
        };
        for path in sub
            .assignment_names()
            .filter(|path| path.as_name().is_none())
        {
            diagnostics.push(
                Diagnostic::error(format!(
                    "a path in a sub's braces is not supported on this engine yet: \
                     `{path}` in the braces of `{}`",
                    sub.name
                ))
                .with_code(DiagnosticCode::AssignmentPathNotSupported)
                .with_label(DiagnosticLabel::new(path.span(), "written by path")),
            );
        }
    });
}
