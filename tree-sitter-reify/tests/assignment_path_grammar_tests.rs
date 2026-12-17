//! Grammar (CST-level) tests for a dotted path as the name of an assignment
//! in a sub's braces: `sub m : Mid { leaf.t = auto }`.
//!
//! Leaf ψ₂ of `docs/prds/solve-on-the-core.md` (#12082, decision D17). The
//! name slot of `param_assignment` (a specialization body, and so a keyed
//! entry's overrides) and of `derived_param_assignment` (a derived body,
//! resets included) takes either a bare `identifier` or an `assignment_path`
//! of two or more names. A one-name assignment keeps its bare `identifier`,
//! so every existing CST shape is unchanged. `named_argument` and
//! `connect_param_assignment` are not widened.
//!
//! This file is the CI-run grammar signal (`tree-sitter test` is not run by
//! the gate; see `derived_sub_grammar_tests.rs`). It asserts field presence,
//! node kind and source text, never whole-tree S-expressions.

use tree_sitter_reify::language;

/// The leaf's committed target surface.
const FIXTURE: &str = include_str!("../../tests/prd-gate/fixtures/claim_by_path_surface.ri");

fn make_parser() -> tree_sitter::Parser {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language().into())
        .expect("Error loading Reify grammar");
    parser
}

/// Walk a tree and collect all node kinds (depth-first, including anonymous nodes).
fn collect_kinds(node: tree_sitter::Node) -> Vec<String> {
    let mut kinds = vec![node.kind().to_string()];
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            kinds.extend(collect_kinds(cursor.node()));
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    kinds
}

/// Depth-first collection of every node with the given kind, in source order.
fn nodes_of_kind<'a>(node: tree_sitter::Node<'a>, kind: &str) -> Vec<tree_sitter::Node<'a>> {
    let mut found = Vec::new();
    if node.kind() == kind {
        found.push(node);
    }
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            found.extend(nodes_of_kind(cursor.node(), kind));
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    found
}

/// Assert `source` parses with zero `ERROR`/`MISSING` nodes, naming `label` in
/// the failure message.
fn assert_parses_clean(label: &str, source: &str) {
    let tree = make_parser().parse(source, None).expect("parse failed");
    let root = tree.root_node();
    let bad: Vec<String> = collect_kinds(root)
        .into_iter()
        .filter(|k| k == "ERROR" || k == "MISSING")
        .collect();
    assert!(
        !root.has_error() && bad.is_empty(),
        "{label}: expected 0 ERROR/MISSING nodes, got has_error={} bad={:?}\n\
         root s-expression:\n{}",
        root.has_error(),
        bad,
        root.to_sexp()
    );
}

/// Assert `source` DOES contain an error, naming `label`.
fn assert_has_error(label: &str, source: &str) {
    let tree = make_parser().parse(source, None).expect("parse failed");
    let root = tree.root_node();
    assert!(
        root.has_error(),
        "{label}: expected the parse to ERROR, but it parsed cleanly.\n\
         root s-expression:\n{}",
        root.to_sexp()
    );
}

/// Parse `source`, assert it is clean, and return the tree.
fn parse_clean(label: &str, source: &str) -> tree_sitter::Tree {
    assert_parses_clean(label, source);
    make_parser().parse(source, None).expect("parse failed")
}

/// Fetch a named field, failing with the containing node's S-expression.
fn field<'a>(node: tree_sitter::Node<'a>, name: &str) -> tree_sitter::Node<'a> {
    node.child_by_field_name(name).unwrap_or_else(|| {
        panic!(
            "expected a `{name}` field on `{}`; got:\n{}",
            node.kind(),
            node.to_sexp()
        )
    })
}

/// The source text of each named child of `node`, in order, with its kind.
fn named_children_text<'a>(node: tree_sitter::Node, source: &'a str) -> Vec<(String, &'a str)> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .map(|c| (c.kind().to_string(), &source[c.byte_range()]))
        .collect()
}

/// Assert that `assignment`'s `name` field is an `assignment_path` whose hops
/// are exactly `hops`, each an `identifier`.
fn assert_name_is_path(assignment: tree_sitter::Node, source: &str, hops: &[&str]) {
    let name = field(assignment, "name");
    assert_eq!(
        name.kind(),
        "assignment_path",
        "the name of `{}` must be an assignment_path",
        &source[assignment.byte_range()]
    );
    let expected: Vec<(String, &str)> = hops
        .iter()
        .map(|hop| ("identifier".to_string(), *hop))
        .collect();
    assert_eq!(named_children_text(name, source), expected);
}

/// The headline signal: the committed fixture parses clean.
#[test]
fn claim_by_path_fixture_parses_clean() {
    assert_parses_clean("tests/prd-gate/fixtures/claim_by_path_surface.ri", FIXTURE);
}

/// A two-name and a three-name path each name a `param_assignment`.
#[test]
fn a_path_is_the_name_of_a_braces_assignment() {
    const TWO: &str = "structure def S { sub m : Mid { leaf.t = auto } }";
    let tree = parse_clean("two-name path", TWO);
    let assignments = nodes_of_kind(tree.root_node(), "param_assignment");
    assert_eq!(assignments.len(), 1, "{}", tree.root_node().to_sexp());
    assert_name_is_path(assignments[0], TWO, &["leaf", "t"]);
    assert_eq!(&TWO[field(assignments[0], "value").byte_range()], "auto");

    const THREE: &str = "structure def S { sub s : Outer { mid.leaf.w = 7mm } }";
    let tree = parse_clean("three-name path", THREE);
    let assignments = nodes_of_kind(tree.root_node(), "param_assignment");
    assert_eq!(assignments.len(), 1, "{}", tree.root_node().to_sexp());
    assert_name_is_path(assignments[0], THREE, &["mid", "leaf", "w"]);
    assert_eq!(&THREE[field(assignments[0], "value").byte_range()], "7mm");
}

/// A derived body takes a path, for an override and for a reset.
#[test]
fn a_derived_body_takes_a_path() {
    const SRC: &str =
        "structure def S { sub b = mirror of a across P { leaf.t = 1mm  leaf.w = default } }";
    let tree = parse_clean("derived body", SRC);
    let assignments = nodes_of_kind(tree.root_node(), "derived_param_assignment");
    assert_eq!(assignments.len(), 2, "{}", tree.root_node().to_sexp());
    assert_name_is_path(assignments[0], SRC, &["leaf", "t"]);
    assert_name_is_path(assignments[1], SRC, &["leaf", "w"]);
    assert_eq!(field(assignments[1], "value").kind(), "default_reset");
}

/// A keyed entry's overrides reuse `specialization_body`, so they take a path.
#[test]
fn a_keyed_entry_takes_a_path() {
    const SRC: &str = "structure def S { sub vs : Keyed<V> { \"k\" => { leaf.t = auto } } }";
    let tree = parse_clean("keyed entry", SRC);
    let assignments = nodes_of_kind(tree.root_node(), "param_assignment");
    assert_eq!(assignments.len(), 1, "{}", tree.root_node().to_sexp());
    assert_name_is_path(assignments[0], SRC, &["leaf", "t"]);
}

/// Regression floor: a one-name assignment keeps a bare `identifier` name.
#[test]
fn a_one_name_assignment_keeps_a_bare_identifier() {
    for (label, source, kind) in [
        (
            "specialization body",
            "structure def S { sub m : Mid { t = 6mm } }",
            "param_assignment",
        ),
        (
            "derived body",
            "structure def S { sub b = mirror of a across P { t = 6mm } }",
            "derived_param_assignment",
        ),
    ] {
        let tree = parse_clean(label, source);
        let assignments = nodes_of_kind(tree.root_node(), kind);
        assert_eq!(
            assignments.len(),
            1,
            "{label}: {}",
            tree.root_node().to_sexp()
        );
        let name = field(assignments[0], "name");
        assert_eq!(name.kind(), "identifier", "{label}");
        assert_eq!(&source[name.byte_range()], "t", "{label}");
    }
}

/// Negative control: paths stay out of a call's named arguments, a connect
/// body, and every malformed spelling.
#[test]
fn paths_stay_out_of_other_forms() {
    for (label, source) in [
        (
            "named argument in a sub's call",
            "structure def S { sub m = Mid(leaf.t: auto) }",
        ),
        (
            "named argument in a let's call",
            "structure def TopV1 { let v = Mid(leaf.t: auto) }",
        ),
        (
            "connect body",
            "structure def S { connect a.p -> b.q { x.y = 1 } }",
        ),
        (
            "trailing dot",
            "structure def S { sub m : Mid { leaf. = 1mm } }",
        ),
        (
            "leading dot",
            "structure def S { sub m : Mid { .t = 1mm } }",
        ),
        (
            "double dot",
            "structure def S { sub m : Mid { leaf..t = 1mm } }",
        ),
        (
            "indexed hop",
            "structure def S { sub m : Mid { leaf[0].t = 1mm } }",
        ),
    ] {
        assert_has_error(label, source);
    }
}

/// A newline ends an assignment: a path on the next line starts a new one.
#[test]
fn a_path_on_the_next_line_starts_a_new_assignment() {
    const SRC: &str = "structure def S { sub m : Mid { t = 5mm\nleaf.t = auto } }";
    let tree = parse_clean("two lines", SRC);
    let body = nodes_of_kind(tree.root_node(), "specialization_body");
    assert_eq!(body.len(), 1, "{}", tree.root_node().to_sexp());
    let mut cursor = body[0].walk();
    let assignments: Vec<_> = body[0]
        .named_children(&mut cursor)
        .filter(|c| c.kind() == "param_assignment")
        .collect();
    assert_eq!(assignments.len(), 2, "{}", body[0].to_sexp());
    assert_eq!(&SRC[field(assignments[0], "name").byte_range()], "t");
    assert_eq!(&SRC[field(assignments[0], "value").byte_range()], "5mm");
    assert_name_is_path(assignments[1], SRC, &["leaf", "t"]);
}
