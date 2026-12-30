//! Every member a module's definitions write: the members of each structure,
//! occurrence and trait definition, at any depth. A member's child scopes
//! ([`MemberDecl::child_scopes`]) are braces bodies, keyed entries, derived
//! bodies, port and sketch bodies, guarded branches and match arms, so all of
//! them are reached. A purpose's body is not walked: an `auto` or an
//! objective there is refused by the purpose rules. The structures nested in
//! one are, apart, by [`each_nested_member`].

use reify_ast::{Declaration, MemberDecl};

/// Apply `visit` to every member `declarations` write, in source order, each
/// member before the members of its child scopes.
pub(crate) fn each_member<'a>(
    declarations: &'a [Declaration],
    visit: &mut dyn FnMut(&'a MemberDecl),
) {
    for declaration in declarations {
        match declaration {
            Declaration::Structure(def) => members(&def.members, visit),
            Declaration::Occurrence(def) => members(&def.members, visit),
            Declaration::Trait(def) => members(&def.members, visit),
            _ => {}
        }
    }
}

/// Apply `visit`, as [`each_member`] does, to every member of the structures
/// nested in the bodies of the purposes `declarations` write, which the
/// existing compile compiles as it does a top-level one.
pub(crate) fn each_nested_member<'a>(
    declarations: &'a [Declaration],
    visit: &mut dyn FnMut(&'a MemberDecl),
) {
    for declaration in declarations {
        if let Declaration::Purpose(purpose) = declaration {
            for def in &purpose.structures {
                members(&def.members, visit);
            }
        }
    }
}

/// Each member of `list` and, after it, the members of its child scopes.
fn members<'a>(list: &'a [MemberDecl], visit: &mut dyn FnMut(&'a MemberDecl)) {
    for member in list {
        visit(member);
        for scope in member.child_scopes() {
            members(scope, visit);
        }
    }
}
