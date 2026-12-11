//! The grammar contract: the lowering's kind tables checked against the
//! grammar.json and node-types.json generated with the linked parser
//! (`tree_sitter_reify::{GRAMMAR_JSON, NODE_TYPES}`), so a grammar kind the
//! lowering does not know reds here, naming it, instead of vanishing silently.

use serde_json::Value;

fn grammar_json() -> Value {
    serde_json::from_str(tree_sitter_reify::GRAMMAR_JSON)
        .expect("tree_sitter_reify::GRAMMAR_JSON is the generated grammar.json and must parse")
}

/// Does `value` hold, at any depth, an object whose `type` is `ty`?
///
/// Only the `type` key is compared: an ALIAS's `value` string names the alias,
/// it is not a node.
fn contains_node_type(value: &Value, ty: &str) -> bool {
    match value {
        Value::Object(map) => {
            map.get("type").and_then(Value::as_str) == Some(ty)
                || map.values().any(|v| contains_node_type(v, ty))
        }
        Value::Array(items) => items.iter().any(|v| contains_node_type(v, ty)),
        _ => false,
    }
}

/// The rule owning each member-list body repeat in grammar.json, one entry per
/// repeat (a rule with two such repeats is listed twice).
///
/// A REPEAT / REPEAT1 is a member-list body when its content references a
/// grammar symbol and carries no STRING token. A string token is a separator
/// or terminator, so consecutive items can never be adjacent and no join can
/// form; a repeat with none puts items directly against each other, the shape
/// that lets one member's trailing expression swallow the next member's first
/// token (INV-SF-7). Every repeat is classified by its own content, nested
/// ones included.
fn member_repeat_sites(grammar: &Value) -> Vec<String> {
    fn walk(rule: &str, value: &Value, sites: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                let ty = map.get("type").and_then(Value::as_str);
                if matches!(ty, Some("REPEAT" | "REPEAT1")) {
                    let content = &map["content"];
                    if contains_node_type(content, "SYMBOL")
                        && !contains_node_type(content, "STRING")
                    {
                        sites.push(rule.to_string());
                    }
                }
                map.values().for_each(|v| walk(rule, v, sites));
            }
            Value::Array(items) => items.iter().for_each(|v| walk(rule, v, sites)),
            _ => {}
        }
    }

    let rules = grammar["rules"]
        .as_object()
        .expect("grammar.json has a `rules` object");
    let mut sites = Vec::new();
    for (name, rule) in rules {
        walk(name, rule, &mut sites);
    }
    sites
}

#[test]
fn member_list_containers_cover_every_member_repeat_in_the_grammar() {
    let grammar = grammar_json();
    let sites = member_repeat_sites(&grammar);

    // Non-vacuity: a walk that silently matches nothing would make every
    // assertion below pass while vouching for nothing at all.
    assert!(
        sites.len() >= 15,
        "the grammar.json walk found only {} member-list repeats — it is broken, \
         not the grammar. Sites: {sites:?}",
        sites.len()
    );
    assert!(
        sites.iter().any(|r| r == "structure_definition"),
        "the grammar.json walk missed `structure_definition`, the canonical \
         member-list body. Sites: {sites:?}"
    );

    let covered = reify_syntax::member_continuation::MEMBER_LIST_CONTAINERS;
    let excluded = reify_syntax::member_continuation::MEMBER_LIST_CONTAINER_EXCLUSIONS;

    // (i) every member-list body in the grammar is covered or excluded.
    let uncovered: Vec<_> = sites
        .iter()
        .filter(|rule| {
            !covered.contains(&rule.as_str()) && !excluded.iter().any(|(r, _)| r == rule)
        })
        .collect();
    assert!(
        uncovered.is_empty(),
        "grammar.json has member-list body repeats that the member-continuation \
         check neither covers nor deliberately excludes, so INV-SF-7 is \
         unenforced there: {uncovered:?}. Add each rule to \
         `MEMBER_LIST_CONTAINERS` (with a must-error test), or to \
         `MEMBER_LIST_CONTAINER_EXCLUSIONS` with the reason it cannot join."
    );

    // (ii) every exclusion states why.
    let unreasoned: Vec<_> = excluded
        .iter()
        .filter(|(_, reason)| reason.trim().is_empty())
        .map(|(rule, _)| *rule)
        .collect();
    assert!(
        unreasoned.is_empty(),
        "these exclusions carry no reason, so nobody can tell a decision from an \
         oversight: {unreasoned:?}"
    );

    // (iii) no dead entries: every name on either list is a real grammar rule.
    let rules = grammar["rules"]
        .as_object()
        .expect("grammar.json has a `rules` object");
    let dead: Vec<_> = covered
        .iter()
        .copied()
        .chain(excluded.iter().map(|(r, _)| *r))
        .filter(|name| !rules.contains_key(*name))
        .collect();
    assert!(
        dead.is_empty(),
        "these names are not grammar rules in grammar.json — the grammar renamed \
         or removed them and the tables rotted: {dead:?}"
    );

    // (iv) the two tables must not contradict each other.
    let both: Vec<_> = excluded
        .iter()
        .map(|(r, _)| *r)
        .filter(|r| covered.contains(r))
        .collect();
    assert!(
        both.is_empty(),
        "these rules are both covered and excluded, which is incoherent: {both:?}"
    );
}
