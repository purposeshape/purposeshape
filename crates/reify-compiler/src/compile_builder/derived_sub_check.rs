//! Refuses a derived sub, which parses but is not lowered; #6616 deletes this
//! pass when it lowers the arm.

use reify_ast::{Declaration, MemberDecl, ParsedModule, SubDerivationKind, walk_all_member_bodies};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};

/// One [`DiagnosticCode::DerivedSubNotCompiled`] error for each derived sub
/// (`sub b = mirror of a across P`, `sub b = image of a under T`) of `parsed`,
/// in any member body. `compile_entity` and `compile_trait` skip the same subs.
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
        let Some(derivation) = &sub.derivation else {
            return;
        };
        let word = match derivation.kind {
            SubDerivationKind::Mirror { .. } => "mirror",
            SubDerivationKind::Image { .. } => "image",
        };
        diagnostics.push(
            Diagnostic::error(format!(
                "derived sub `{}` (`{word} of {}`) is not compiled yet: derived subs parse, \
                 but the compiler does not lower them until #6616",
                sub.name, derivation.prototype.name
            ))
            .with_code(DiagnosticCode::DerivedSubNotCompiled)
            .with_label(DiagnosticLabel::new(sub.span, "derived sub")),
        );
    });
}
