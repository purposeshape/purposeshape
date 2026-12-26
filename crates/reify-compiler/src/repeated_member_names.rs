//! A structure body never declares one name twice in one context
//! ([`reify_core::DiagnosticCode::OneNameDeclaredTwiceInOneContext`]; the
//! language spec's same-name guarded declarations paragraph).
//!
//! Here a context is one member list: the body's own members, or one branch
//! of one guarded group, at any depth. A member with a trailing `where` sits
//! under a guard of its own, so it shares a context with no other member.
//! Written guards are compared by identity, never by condition. A pair of
//! two ports is left to `compile_entity`'s port pass, which rejects a
//! repeated port name whatever its guard.

use std::collections::HashMap;

use reify_ast::MemberDecl;
use reify_core::{Diagnostic, SourceSpan};

use crate::diagnostics::one_name_declared_twice_in_one_context;

/// Report each declaration in `members` written in the context of an earlier
/// declaration of its name.
pub(crate) fn report_names_declared_twice_in_one_context(
    members: &[MemberDecl],
    diagnostics: &mut Vec<Diagnostic>,
) {
    report_in_one_list(members, diagnostics);
}

/// Report the repeated declarations of the context `members`, then those of
/// each branch of each guarded group in it.
fn report_in_one_list(members: &[MemberDecl], diagnostics: &mut Vec<Diagnostic>) {
    let mut earlier: HashMap<&str, Vec<(SourceSpan, bool)>> = HashMap::new();
    for (name, span, is_port) in members.iter().filter_map(declared_name) {
        let declarations = earlier.entry(name).or_default();
        let paired = declarations
            .iter()
            .find(|(_, earlier_is_port)| !(is_port && *earlier_is_port));
        if let Some((earlier_span, _)) = paired {
            diagnostics.push(one_name_declared_twice_in_one_context(
                name,
                span,
                *earlier_span,
            ));
        }
        declarations.push((span, is_port));
    }
    for member in members {
        if let MemberDecl::GuardedGroup(group) = member {
            report_in_one_list(&group.members, diagnostics);
            report_in_one_list(&group.else_members, diagnostics);
        }
    }
}

/// The name, the site and whether it is a port, of `member` when it names
/// one member and has no trailing guard of its own.
fn declared_name(member: &MemberDecl) -> Option<(&str, SourceSpan, bool)> {
    match member {
        MemberDecl::Param(param) if param.where_clause.is_none() => {
            Some((&param.name, param.span, false))
        }
        MemberDecl::Let(binding) if binding.where_clause.is_none() => {
            Some((&binding.name, binding.span, false))
        }
        MemberDecl::Sub(sub) if sub.where_clause.is_none() => Some((&sub.name, sub.span, false)),
        MemberDecl::Port(port) if port.where_clause.is_none() => {
            Some((&port.name, port.span, true))
        }
        _ => None,
    }
}
