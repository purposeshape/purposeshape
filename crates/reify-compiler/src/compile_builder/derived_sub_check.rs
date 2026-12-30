//! Refuses a derived sub, which parses but is lowered by neither core: the
//! module's compile and reify-eval-source's module lowering each report what
//! [`derived_sub_refusals`] gives. #6616 stops the first of the two calls when
//! it lowers the arm.

use reify_ast::{
    Declaration, MemberDecl, ParsedModule, SubDerivationKind, SubForm, walk_all_member_bodies,
};
use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel};

/// One [`DiagnosticCode::DerivedSubNotCompiled`] error for each derived sub
/// (`sub b = mirror of a across P`, `sub b = image of a under T`) of `parsed`,
/// in any member body: one for each place one is written, however many
/// definitions inherit it. Both cores skip the same subs as they lower.
pub fn derived_sub_refusals(parsed: &ParsedModule) -> Vec<Diagnostic> {
    let mut refusals = Vec::new();
    for scope in parsed
        .declarations
        .iter()
        .flat_map(Declaration::member_scopes)
    {
        refuse_in(scope.members, &mut refusals);
    }
    refusals
}

fn refuse_in(members: &[MemberDecl], refusals: &mut Vec<Diagnostic>) {
    walk_all_member_bodies(members, &mut |member| {
        let MemberDecl::Sub(sub) = member else {
            return;
        };
        let SubForm::Derived(derivation) = &sub.form else {
            return;
        };
        let word = match derivation.kind {
            SubDerivationKind::Mirror { .. } => "mirror",
            SubDerivationKind::Image { .. } => "image",
        };
        refusals.push(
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
