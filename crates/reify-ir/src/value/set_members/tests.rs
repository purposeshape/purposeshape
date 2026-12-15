use std::collections::BTreeSet;

use super::*;

/// Two `Int` values the set keeps in one order (`first < second`) whose
/// element keys run the other way, so a test that holds them in a set bites
/// on the order it lists them in. Keys are the same in every run, so the
/// search finds the same pair each time.
fn kept_against_key_order() -> (Value, Value) {
    let values: Vec<Value> = (1..=20).map(Value::Int).collect();
    values
        .iter()
        .flat_map(|first| values.iter().map(move |second| (first, second)))
        .find(|(first, second)| first < second && first.element_key() > second.element_key())
        .map(|(first, second)| (first.clone(), second.clone()))
        .expect("two of 1..=20 whose keys run against their order")
}

#[test]
fn members_are_listed_in_the_order_of_their_keys_whatever_order_the_set_keeps() {
    let (first, second) = kept_against_key_order();
    let set = BTreeSet::from([first.clone(), second.clone()]);
    assert_eq!(
        set.iter().collect::<Vec<_>>(),
        vec![&first, &second],
        "the set keeps them in value order"
    );

    assert_eq!(
        members_by_element_key(&set),
        vec![
            (second.element_key(), &second),
            (first.element_key(), &first),
        ]
    );
}

#[test]
fn each_member_is_listed_once_with_its_own_element_key() {
    let set = BTreeSet::from([
        Value::Int(3),
        Value::length(0.002),
        Value::String("plate".to_string()),
    ]);

    let listed = members_by_element_key(&set);

    assert_eq!(listed.len(), set.len());
    for member in &set {
        assert_eq!(
            listed
                .iter()
                .filter(|(_, listed_member)| *listed_member == member)
                .map(|(key, _)| *key)
                .collect::<Vec<_>>(),
            vec![member.element_key()],
            "{member:?} is listed once, at its element key"
        );
    }
}
