//! Resolve a compiled call's `std::`-qualified name to the relation verb it
//! names, through the builtin registry.

use reify_builtins::{RelationKind, name_group};

/// The relation verb `qualified_name` names, or `None` when it names none.
///
/// The lookup is argc-INDEPENDENT on purpose: the classifier and the SolveSpace
/// patterns serve the arity-2 geometry queries `distance(p, q)` / `angle(a, b)`,
/// which share their verbs with the Relation rows but are not rows themselves
/// (`reify_builtins::lookup("distance", 2)` is `None`). Each caller checks the
/// arity its own pattern needs.
///
/// `name_group` is a second accessor over the registry's one name index, not a
/// second string map (I-REG-1). A deeper-qualified `std::kinematic::…` name does
/// not strip to a registered verb, so it resolves to `None`.
pub(crate) fn relation_verb(qualified_name: &str) -> Option<RelationKind> {
    let bare = qualified_name.strip_prefix("std::")?;
    name_group(bare).iter().find_map(|id| id.as_relation())
}

#[cfg(test)]
mod tests {
    use super::relation_verb;
    use reify_builtins::RelationKind;

    #[test]
    fn a_std_qualified_relation_name_resolves_to_its_verb() {
        assert_eq!(relation_verb("std::parallel"), Some(RelationKind::Parallel));
    }

    /// `std::distance` resolves whatever arity the call has, so the arity-2
    /// query reaches the classifier and SolveSpace's distance pattern.
    #[test]
    fn a_shared_query_verb_resolves_independently_of_argc() {
        assert_eq!(relation_verb("std::distance"), Some(RelationKind::Distance));
    }

    #[test]
    fn an_unqualified_name_resolves_to_nothing() {
        assert_eq!(relation_verb("parallel"), None);
    }

    #[test]
    fn an_unregistered_name_resolves_to_nothing() {
        assert_eq!(relation_verb("std::wibbly"), None);
    }

    /// The substring false positive `contains("angle")` had.
    #[test]
    fn a_name_merely_containing_a_verb_resolves_to_nothing() {
        assert_eq!(relation_verb("std::rectangle"), None);
    }

    #[test]
    fn a_deeper_qualified_name_resolves_to_nothing() {
        assert_eq!(relation_verb("std::kinematic::parallel"), None);
    }
}
