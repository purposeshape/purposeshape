//! Refuses an assignment in a sub's braces named by a path of two or more
//! names (`sub m : Mid { leaf.t = auto }`), which the old compiler gives no
//! meaning: docs/prds/solve-on-the-core.md leaf ψ₂, decision D17.

use reify_ast::{Declaration, MemberDecl, ParsedModule, walk_all_member_bodies};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};

/// One [`DiagnosticCode::AssignmentPathNotSupported`] error for each
/// assignment written by path in the braces of any sub of `parsed`: in a
/// structure, occurrence, trait or purpose body, a structure nested in a
/// purpose, a guarded branch, a keyed entry or a derived body.
pub(crate) fn validate_module(parsed: &ParsedModule, diagnostics: &mut Vec<Diagnostic>) {
    for decl in &parsed.declarations {
        // Exhaustive match (no `_ =>`), as in
        // `specialization_scope_check::for_each_specialization_member`: a
        // declaration kind that gains a `Vec<MemberDecl>` body must be
        // decided here, or its braces paths would reach entity.rs, which
        // reads one-name assignments only and would drop them unreported.
        match decl {
            Declaration::Structure(s) => validate_members(&s.members, diagnostics),
            Declaration::Occurrence(o) => validate_members(&o.members, diagnostics),
            Declaration::Trait(t) => validate_members(&t.members, diagnostics),
            Declaration::Purpose(p) => {
                validate_members(&p.members, diagnostics);
                for s in &p.structures {
                    validate_members(&s.members, diagnostics);
                }
            }
            // No other declaration kind holds a `Vec<MemberDecl>` body, so
            // none can hold a sub.
            Declaration::Import(_)
            | Declaration::Enum(_)
            | Declaration::Function(_)
            | Declaration::Field(_)
            | Declaration::Constraint(_)
            | Declaration::Unit(_)
            | Declaration::TypeAlias(_)
            | Declaration::Default(_)
            | Declaration::Module(_)
            | Declaration::Joint(_) => {}
        }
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
