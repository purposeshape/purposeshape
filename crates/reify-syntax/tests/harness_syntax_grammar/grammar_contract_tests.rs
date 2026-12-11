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

/// `kind` itself, or, when it names a supertype, its expanded subtypes.
fn expanded_kind(node_types: &[Value], kind: &str) -> BTreeSet<String> {
    let is_supertype =
        node_type_entry(node_types, kind).is_some_and(|e| e.get("subtypes").is_some());
    if is_supertype {
        subtypes_expanded(node_types, kind)
    } else {
        BTreeSet::from([kind.to_string()])
    }
}

/// The named kinds of a node-types `types` array, supertypes expanded.
fn expanded_types(node_types: &[Value], types: &Value) -> BTreeSet<String> {
    types
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["named"].as_bool() == Some(true))
        .flat_map(|t| expanded_kind(node_types, t["type"].as_str().expect("a type has a name")))
        .collect()
}

fn container_entry<'a>(node_types: &'a [Value], container: &str) -> &'a Value {
    node_type_entry(node_types, container).unwrap_or_else(|| {
        panic!(
            "node-types.json has no entry for '{container}': the grammar renamed or removed \
             it, so its row in the lowering's contract is dead"
        )
    })
}

/// Every named kind the grammar can place directly in a `container` body: its
/// children, with a `wrapper` kind replaced by the wrapper's own children, plus the
/// kinds of every field whose kinds overlap `member_kinds` (a field holding an
/// expression or a name is the expression contract's concern, not this one's).
fn produced_kinds(
    node_types: &[Value],
    container: &str,
    wrapper: Option<&str>,
    member_kinds: &BTreeSet<&str>,
) -> BTreeSet<String> {
    let entry = container_entry(node_types, container);
    let mut produced = BTreeSet::new();
    for child in expanded_types(node_types, &entry["children"]["types"]) {
        if Some(child.as_str()) == wrapper {
            let wrapped = container_entry(node_types, &child);
            produced.extend(expanded_types(node_types, &wrapped["children"]["types"]));
        } else {
            produced.insert(child);
        }
    }
    for field in entry["fields"]
        .as_object()
        .into_iter()
        .flat_map(|f| f.values())
    {
        let kinds = expanded_types(node_types, &field["types"]);
        if kinds.iter().any(|k| member_kinds.contains(k.as_str())) {
            produced.extend(kinds);
        }
    }
    produced
}

#[test]
fn handled_containers_match_the_grammar_child_sets() {
    use reify_syntax::grammar_contract::{
        EXCLUDED_CHILD_KINDS, SHARED_CHILD_KINDS, handled_child_kinds,
    };

    let node_types = node_types();
    let handled = handled_child_kinds();

    // Non-vacuity: an empty or truncated table would vouch for nothing.
    assert!(
        handled.len() >= 10,
        "only {} handled containers were checked: the contract surface lost its rows",
        handled.len()
    );
    assert!(
        handled
            .iter()
            .any(|h| h.container == "structure_definition"),
        "`structure_definition`, the canonical member body, is not among the handled \
         containers"
    );

    let member_kinds: BTreeSet<&str> = handled
        .iter()
        .flat_map(|h| h.kinds.iter().copied())
        .collect();
    let mut offenders = Vec::new();
    for h in &handled {
        let produced = produced_kinds(&node_types, h.container, h.wrapper, &member_kinds);
        let excluded: BTreeSet<&str> = EXCLUDED_CHILD_KINDS
            .iter()
            .filter(|(container, _, _)| *container == h.container)
            .map(|(_, kind, _)| *kind)
            .collect();
        let lowered: BTreeSet<&str> = h.kinds.iter().copied().collect();

        offenders.extend(
            produced
                .iter()
                .filter(|k| {
                    let k = k.as_str();
                    !lowered.contains(k)
                        && !SHARED_CHILD_KINDS.contains(&k)
                        && !excluded.contains(k)
                })
                .map(|k| {
                    format!(
                        "{}: grammar child kind '{k}' has no lowering arm and no \
                         EXCLUDED_CHILD_KINDS row",
                        h.container
                    )
                }),
        );
        offenders.extend(
            lowered
                .union(&excluded)
                .filter(|k| !produced.contains(**k))
                .map(|k| {
                    format!(
                        "{}: '{k}' is handled or excluded but the grammar no longer produces it",
                        h.container
                    )
                }),
        );
    }
    assert!(
        offenders.is_empty(),
        "member-body dispatch and the grammar disagree:\n  {}",
        offenders.join("\n  ")
    );
}

#[test]
fn excluded_tables_are_reasoned_and_live() {
    use reify_syntax::grammar_contract::{
        EXCLUDED_CHILD_KINDS, EXCLUDED_CONTAINERS, handled_child_kinds,
    };

    let node_types = node_types();
    let handled: BTreeSet<&str> = handled_child_kinds().iter().map(|h| h.container).collect();
    let mut offenders = Vec::new();

    for (container, kind, reason) in EXCLUDED_CHILD_KINDS {
        if reason.trim().is_empty() {
            offenders.push(format!(
                "EXCLUDED_CHILD_KINDS ({container}, {kind}) carries no reason"
            ));
        }
        if !handled.contains(container) {
            offenders.push(format!(
                "EXCLUDED_CHILD_KINDS ({container}, {kind}) names a container no member-list \
                 spec or source-file row handles, so it excludes nothing"
            ));
        }
    }
    for (container, reason) in EXCLUDED_CONTAINERS {
        if reason.trim().is_empty() {
            offenders.push(format!(
                "EXCLUDED_CONTAINERS '{container}' carries no reason"
            ));
        }
        if node_type_entry(&node_types, container).is_none() {
            offenders.push(format!(
                "EXCLUDED_CONTAINERS '{container}' is not a named node type in node-types.json"
            ));
        }
        if handled.contains(container) {
            offenders.push(format!(
                "EXCLUDED_CONTAINERS '{container}' is also a handled container, which is \
                 incoherent"
            ));
        }
    }

    // (a′) a new member-list repeat must be routed through a spec or excused with a reason.
    let routed: BTreeSet<&str> = handled
        .iter()
        .copied()
        .chain(EXCLUDED_CONTAINERS.iter().map(|(container, _)| *container))
        .collect();
    let unrouted: BTreeSet<String> = member_repeat_sites(&grammar_json())
        .into_iter()
        .filter(|rule| !routed.contains(rule.as_str()))
        .collect();
    offenders.extend(unrouted.iter().map(|rule| {
        format!(
            "grammar.json rule '{rule}' has a member-list repeat but is neither a handled \
             container nor an EXCLUDED_CONTAINERS row"
        )
    }));

    assert!(
        offenders.is_empty(),
        "the container contract's exclusion tables are stale:\n  {}",
        offenders.join("\n  ")
    );
}
