//! Which structure a derived sub (`sub b = mirror of a across P`) is an
//! instance of: its prototype's.

use std::collections::HashSet;

use reify_ast::{ColonBody, MemberDecl, SubDecl, SubForm};

/// The form that names the structure `sub` is an instance of: `sub`'s own, or,
/// for a derived sub, that of the sub its chain of prototypes among `members`,
/// the entity's own, starts from. `None` when that chain runs in a cycle or
/// reaches a name that is not one instance: no sub of the entity, or a
/// collection. It is never [`SubForm::Derived`].
pub(crate) fn instantiated_sub<'a>(
    sub: &'a SubDecl,
    members: &'a [MemberDecl],
) -> Option<&'a SubForm> {
    let mut followed = HashSet::new();
    let mut current = &sub.form;
    while let SubForm::Derived(derivation) = current {
        let prototype = &derivation.prototype.name;
        if !followed.insert(prototype) {
            return None;
        }
        current = members.iter().find_map(|member| match member {
            MemberDecl::Sub(s) if s.name == *prototype => Some(&s.form),
            _ => None,
        })?;
        if let SubForm::Collection { .. }
        | SubForm::Colon {
            body: Some(ColonBody::Keyed(_)),
            ..
        } = current
        {
            return None;
        }
    }
    Some(current)
}
