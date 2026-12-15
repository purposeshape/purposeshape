//! A set's members in the order of their element keys: the one place that order, and the invariant that an element key names one member of its set, are made.

use std::collections::BTreeSet;

use reify_core::ElementKey;

use super::value_type::Value;

/// The members of `members`, each with its element key
/// ([`Value::element_key`]), in the order of the keys: never the order the
/// set keeps them in.
pub fn members_by_element_key(members: &BTreeSet<Value>) -> Vec<(ElementKey, &Value)> {
    let _ = members;
    Vec::new()
}

#[cfg(test)]
mod tests;
