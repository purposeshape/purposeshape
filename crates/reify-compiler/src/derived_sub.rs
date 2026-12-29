//! Which structure a derived sub (`sub b = mirror of a across P`) is an
//! instance of: its prototype's.

use std::collections::HashSet;

use reify_ast::{MemberDecl, SubDecl};

/// The sub whose structure `sub` is an instance of: `sub` itself, or, for a
/// derived sub, the one its chain of prototypes among `members`, the entity's
/// own, starts from. `None` when that chain runs in a cycle or reaches a name
/// that is not one instance: no sub of the entity, or a collection.
pub(crate) fn instantiated_sub<'a>(
    sub: &'a SubDecl,
    members: &'a [MemberDecl],
) -> Option<&'a SubDecl> {
    let mut followed = HashSet::new();
    let mut current = sub;
    while let Some(derivation) = &current.derivation {
        let prototype = &derivation.prototype.name;
        if !followed.insert(prototype) {
            return None;
        }
        current = members.iter().find_map(|member| match member {
            MemberDecl::Sub(s) if s.name == *prototype => Some(s),
            _ => None,
        })?;
        if current.is_collection || !current.keyed_members.is_empty() {
            return None;
        }
    }
    Some(current)
}
