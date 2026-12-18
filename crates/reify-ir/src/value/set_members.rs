//! A set's members in the order of their element keys: the one place that order, and the invariant that an element key names one member of its set, are made.

use std::collections::BTreeSet;

use reify_core::ElementKey;

use super::value_type::Value;

/// The members of `members`, each with its element key
/// ([`Value::element_key`]), in the order of the keys: never the order the
/// set keeps them in.
///
/// # Panics
///
/// When two members share a key: an element key names one member of its
/// set, or two instances would have one name. Only what
/// `Value::exact_content_hash` names as its exceptions can bring that about.
pub fn members_by_element_key(members: &BTreeSet<Value>) -> Vec<(ElementKey, &Value)> {
    let mut keyed: Vec<(ElementKey, &Value)> = members
        .iter()
        .map(|member| (member.element_key(), member))
        .collect();
    keyed.sort_by_key(|(key, _)| *key);
    for pair in keyed.windows(2) {
        if let [(key, one), (next, other)] = pair {
            assert!(
                key != next,
                "an element key names one member of its set, but {one:?} and {other:?} \
                 share {key:?}"
            );
        }
    }
    keyed
}

#[cfg(test)]
mod tests;
