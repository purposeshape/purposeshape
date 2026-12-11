//! The grammar contract: the lowering's kind tables checked against the
//! grammar.json and node-types.json generated with the linked parser
//! (`tree_sitter_reify::{GRAMMAR_JSON, NODE_TYPES}`), so a grammar kind the
//! lowering does not know reds here, naming it, instead of vanishing silently.

use serde_json::Value;
use std::collections::BTreeSet;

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

fn node_types() -> Vec<Value> {
    serde_json::from_str(tree_sitter_reify::NODE_TYPES)
        .expect("tree_sitter_reify::NODE_TYPES is the generated node-types.json and must parse")
}

fn node_type_entry<'a>(node_types: &'a [Value], kind: &str) -> Option<&'a Value> {
    node_types
        .iter()
        .find(|e| e["type"].as_str() == Some(kind) && e["named"].as_bool() == Some(true))
}

/// The named subtypes of `supertype`, with every subtype that is itself a
/// supertype expanded in its place.
fn subtypes_expanded(node_types: &[Value], supertype: &str) -> BTreeSet<String> {
    let subtypes = node_type_entry(node_types, supertype)
        .and_then(|e| e["subtypes"].as_array())
        .unwrap_or_else(|| {
            panic!(
                "node-types.json has no subtypes for `{supertype}`: it must be listed in \
                 grammar.js `supertypes`, or a dropped supertype reads as an empty set"
            )
        });
    let mut out = BTreeSet::new();
    for subtype in subtypes {
        if subtype["named"].as_bool() != Some(true) {
            continue;
        }
        let kind = subtype["type"]
            .as_str()
            .expect("a subtype has a `type` string");
        let is_supertype =
            node_type_entry(node_types, kind).is_some_and(|e| e.get("subtypes").is_some());
        if is_supertype {
            out.extend(subtypes_expanded(node_types, kind));
        } else {
            out.insert(kind.to_string());
        }
    }
    out
}

#[test]
fn expression_lowerers_match_the_expression_supertype() {
    let node_types = node_types();
    let lowered = reify_syntax::grammar_contract::expression_kinds();
    let excluded = reify_syntax::grammar_contract::EXCLUDED_EXPRESSION_KINDS;
    let grammar = subtypes_expanded(&node_types, "_expression");

    let expected: BTreeSet<String> = lowered
        .iter()
        .filter(|kind| !excluded.iter().any(|(k, _)| k == *kind))
        .map(|kind| kind.to_string())
        .collect();

    let mut offenders: Vec<String> = grammar
        .difference(&expected)
        .map(|k| format!("grammar `_expression` kind '{k}' has no EXPR_LOWERERS row"))
        .collect();
    offenders.extend(expected.difference(&grammar).map(|k| {
        format!(
            "EXPR_LOWERERS row '{k}' is not an `_expression` subtype: delete the dead row \
             or add an EXCLUDED_EXPRESSION_KINDS entry with its reason"
        )
    }));
    for (kind, reason) in excluded {
        if reason.trim().is_empty() {
            offenders.push(format!(
                "EXCLUDED_EXPRESSION_KINDS '{kind}' carries no reason"
            ));
        }
        if !lowered.contains(kind) {
            offenders.push(format!(
                "EXCLUDED_EXPRESSION_KINDS '{kind}' has no EXPR_LOWERERS row, so it excludes nothing"
            ));
        }
        if grammar.contains(*kind) {
            offenders.push(format!(
                "EXCLUDED_EXPRESSION_KINDS '{kind}' is an `_expression` subtype: the exclusion is stale"
            ));
        }
        if node_type_entry(&node_types, kind).is_none() {
            offenders.push(format!(
                "EXCLUDED_EXPRESSION_KINDS '{kind}' is not a named node type in node-types.json"
            ));
        }
    }
    assert!(
        offenders.is_empty(),
        "expression dispatch and the grammar disagree:\n  {}",
        offenders.join("\n  ")
    );
}

#[test]
fn declaration_lowerers_match_the_declaration_supertype() {
    let node_types = node_types();
    let grammar = subtypes_expanded(&node_types, "_declaration");
    let lowered = reify_syntax::grammar_contract::declaration_kinds();
    let shared = reify_syntax::grammar_contract::SHARED_CHILD_KINDS;
    let expected: BTreeSet<String> = lowered
        .iter()
        .chain(shared)
        .map(|kind| kind.to_string())
        .collect();

    let mut offenders: Vec<String> = grammar
        .difference(&expected)
        .map(|k| format!("grammar `_declaration` kind '{k}' has no DECLARATION_LOWERERS row"))
        .collect();
    offenders.extend(expected.difference(&grammar).map(|k| {
        format!("DECLARATION_LOWERERS row '{k}' is not a `_declaration` subtype (dead row)")
    }));
    if grammar.contains("module_declaration") {
        offenders.push(
            "`module_declaration` became a `_declaration` subtype: lower_source_file handles \
             it before the table, so the top-of-file rule would change silently"
                .to_string(),
        );
    }
    offenders.extend(
        lowered
            .iter()
            .filter(|kind| shared.contains(kind))
            .map(|k| {
                format!("'{k}' is both a DECLARATION_LOWERERS row and a SHARED_CHILD_KINDS kind")
            }),
    );
    assert!(
        offenders.is_empty(),
        "declaration dispatch and the grammar disagree:\n  {}",
        offenders.join("\n  ")
    );
}
