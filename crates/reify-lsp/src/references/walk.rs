//! The entity member body every single-entity reference walk starts from. The
//! child enumeration a walk descends through is reify-ast's:
//! `Expr::for_each_child`, `MemberDecl::for_each_direct_expr` and
//! `MemberDecl::child_scopes`.

use reify_ast::{Declaration, MemberDecl};

/// Return the value-bearing member list of an entity declaration
/// (structure / occurrence / trait / purpose), or `None` for declaration kinds
/// that carry no member body. Mirrors the member extraction in `goto_def`.
pub(super) fn entity_members(decl: &Declaration) -> Option<&[MemberDecl]> {
    match decl {
        Declaration::Structure(s) => Some(&s.members),
        Declaration::Occurrence(o) => Some(&o.members),
        Declaration::Trait(t) => Some(&t.members),
        Declaration::Purpose(p) => Some(&p.members),
        _ => None,
    }
}
