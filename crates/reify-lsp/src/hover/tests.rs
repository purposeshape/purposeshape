use super::*;
use crate::convert::offset_to_position;
use crate::cursor::parse_error_fixtures::assert_parse_error_spans;
use crate::test_fixtures::{NAMED_DECL_SNIPPETS, occurrences};
use tower_lsp::lsp_types::Url;

fn test_uri() -> Url {
    Url::parse("file:///test.ri").unwrap()
}

/// Helper: compute hover and extract the markdown text from the result.
fn hover_markdown(source: &str, position: Position) -> Option<String> {
    hover_markdown_at(source, &test_uri(), position)
}

/// [`hover_markdown`] for a source opened under `uri`.
fn hover_markdown_at(source: &str, uri: &Url, position: Position) -> Option<String> {
    let hover = compute_hover(source, uri, position)?;
    match hover.contents {
        tower_lsp::lsp_types::HoverContents::Markup(markup) => Some(markup.value),
        _ => None,
    }
}

// --- step-1: hover on param declarations ---

#[test]
fn hover_on_width_param_shows_type_info() {
    let source = reify_test_support::bracket_source();
    // 'width' starts at byte 30 in "param width: Length = 80mm"
    // Line 1, char ~6 (after 4-space indent + 'param ')
    let position = Position::new(1, 10); // on 'width'
    let md = hover_markdown(source, position).expect("hover should return info for width");
    assert!(md.contains("param"), "should mention 'param', got: {md}");
    assert!(md.contains("width"), "should mention 'width', got: {md}");
    assert!(
        md.contains("Scalar"),
        "should mention type Scalar, got: {md}"
    );
}

#[test]
fn hover_on_thickness_param_shows_type_info() {
    let source = reify_test_support::bracket_source();
    // 'thickness' is on line 3 (0-indexed)
    let position = Position::new(3, 10); // on 'thickness'
    let md = hover_markdown(source, position).expect("hover should return info for thickness");
    assert!(md.contains("param"), "should mention 'param', got: {md}");
    assert!(
        md.contains("thickness"),
        "should mention 'thickness', got: {md}"
    );
    assert!(
        md.contains("Scalar"),
        "should mention type Scalar, got: {md}"
    );
}

#[test]
fn hover_on_money_param_shows_usd_in_type_string() {
    let source = "structure S {\n    param p: Money = auto\n}";
    // 'p' is on line 1: "    param p: Money = auto"
    // 4 spaces + "param " = 10 chars, so 'p' is at column 10
    let position = Position::new(1, 10); // on 'p'
    let md = hover_markdown(source, position).expect("hover should return info for Money param");
    assert!(
        md.contains("Scalar[USD]"),
        "type string should contain 'Scalar[USD]' (source-form via Type::Display), got: {md}"
    );
    assert!(
        !md.contains("Rational"),
        "type string must not contain 'Rational' (raw Debug), got: {md}"
    );
    assert!(
        !md.contains("DimensionVector("),
        "type string must not contain 'DimensionVector(' (raw Debug), got: {md}"
    );
}

// --- step-3: hover on let binding and ident references ---

#[test]
fn hover_on_volume_let_shows_let_info() {
    let source = reify_test_support::bracket_source();
    // 'volume' is on line 7: "    let volume = width * height * thickness"
    let position = Position::new(7, 8); // on 'volume'
    let md = hover_markdown(source, position).expect("hover should return info for volume");
    assert!(md.contains("let"), "should mention 'let', got: {md}");
    assert!(md.contains("volume"), "should mention 'volume', got: {md}");
}

#[test]
fn hover_on_thickness_in_constraint_shows_param_info() {
    let source = reify_test_support::bracket_source();
    // 'thickness' in 'constraint thickness > 2mm' is on line 9
    let position = Position::new(9, 15); // on 'thickness' in constraint
    let md = hover_markdown(source, position).expect("hover should return info for thickness ref");
    assert!(
        md.contains("param"),
        "should show param (declaration type), got: {md}"
    );
    assert!(
        md.contains("thickness"),
        "should show 'thickness', got: {md}"
    );
}

#[test]
fn hover_on_width_in_let_expr_shows_param_info() {
    let source = reify_test_support::bracket_source();
    // 'width' in 'let volume = width * height * thickness' is on line 7
    let position = Position::new(7, 17); // on 'width' in the expression
    let md =
        hover_markdown(source, position).expect("hover should return info for width ref in let");
    assert!(
        md.contains("param"),
        "should show param (declaration type), got: {md}"
    );
    assert!(md.contains("width"), "should show 'width', got: {md}");
}

#[test]
fn hover_on_whitespace_returns_none() {
    let source = reify_test_support::bracket_source();
    // Position at the start of line 1 (indentation whitespace)
    let position = Position::new(1, 0);
    assert!(
        compute_hover(source, &test_uri(), position).is_none(),
        "hover on whitespace should return None"
    );
}

// --- step-5: hover edge cases ---

#[test]
fn hover_on_structure_name_shows_summary() {
    let source = reify_test_support::bracket_source();
    // 'Bracket' is on line 0: "structure def Bracket {"
    let position = Position::new(0, 16); // on 'Bracket'
    let md = hover_markdown(source, position).expect("hover should return info for structure name");
    assert!(
        md.contains("Bracket"),
        "should mention 'Bracket', got: {md}"
    );
    assert!(
        md.contains("5 params"),
        "should mention param count, got: {md}"
    );
}

#[test]
fn hover_on_keyword_param_shows_description() {
    let source = reify_test_support::bracket_source();
    // 'param' keyword on line 1
    let position = Position::new(1, 6); // on 'param'
    let md = hover_markdown(source, position).expect("hover should return info for keyword param");
    assert!(
        md.to_lowercase().contains("param"),
        "should describe param keyword, got: {md}"
    );
}

#[test]
fn hover_on_keyword_constraint_shows_description() {
    let source = reify_test_support::bracket_source();
    // 'constraint' keyword on line 9
    let position = Position::new(9, 6); // on 'constraint'
    let md =
        hover_markdown(source, position).expect("hover should return info for keyword constraint");
    assert!(
        md.to_lowercase().contains("constraint"),
        "should describe constraint keyword, got: {md}"
    );
}

#[test]
fn hover_on_unknown_word_returns_none() {
    // A source where a word is not a member, structure, or keyword
    let source = "structure Foo {\n  param x: Length = unknownword\n}";
    // 'unknownword' is on line 1 around char 22
    let position = Position::new(1, 22);
    // unknownword is not a recognized keyword, member, or structure
    // (it may cause a compile error, but hover should handle it)
    let result = compute_hover(source, &test_uri(), position);
    // unknownword isn't a keyword, member, or structure — should be None
    assert!(result.is_none(), "unknown word should return None hover");
}

// --- doc comment hover on members ---

#[test]
fn hover_on_documented_param_shows_doc() {
    let source =
        "structure Bracket {\n    /// The width dimension.\n    param width: Length = 80mm\n}";
    let position = Position::new(2, 10); // on 'width'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("param width") && md.contains("Scalar[m]"),
        "should contain param signature, got: {md}"
    );
    assert!(
        md.contains("The width dimension."),
        "should contain doc comment, got: {md}"
    );
}

#[test]
fn hover_on_documented_let_shows_doc() {
    let source = "structure Bracket {\n    param width: Length = 80mm\n    param height: Length = 40mm\n    /// Computed volume.\n    let area = width * height\n}";
    let position = Position::new(4, 8); // on 'area'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("let area"),
        "should contain let signature, got: {md}"
    );
    assert!(
        md.contains("Computed volume."),
        "should contain doc comment, got: {md}"
    );
}

#[test]
fn hover_on_undocumented_param_no_doc_section() {
    let source = reify_test_support::bracket_source();
    let position = Position::new(1, 10); // on 'width'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(md.contains("param"), "should contain 'param', got: {md}");
    assert!(md.contains("width"), "should contain 'width', got: {md}");
    // No doc section — no trailing paragraph
    assert!(
        !md.ends_with("\n\n"),
        "should not end with double newline (empty doc section), got: {md}"
    );
}

// --- doc comment hover on structures ---

#[test]
fn hover_on_documented_structure_shows_doc() {
    let source = "/// A mounting bracket.\nstructure Bracket {\n    param width: Length = 80mm\n}";
    let position = Position::new(1, 12); // on 'Bracket'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("structure Bracket"),
        "should contain structure name, got: {md}"
    );
    assert!(
        md.contains("A mounting bracket."),
        "should contain doc comment, got: {md}"
    );
}

#[test]
fn hover_on_undocumented_structure_no_doc_section() {
    let source = reify_test_support::bracket_source();
    let position = Position::new(0, 16); // on 'Bracket'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("Bracket"),
        "should contain structure name, got: {md}"
    );
    // Should not have extra blank doc section
    assert!(
        !md.contains("\n\n\n"),
        "should not have triple newline (empty doc section), got: {md}"
    );
}

// --- doc comment hover on fn/trait/enum ---

#[test]
fn hover_on_fn_name_shows_signature_and_doc() {
    let source = "/// Compute area.\nfn area(w: Length, h: Length) -> Length { w * h }";
    let position = Position::new(1, 4); // on 'area'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("fn area"),
        "should contain fn signature, got: {md}"
    );
    assert!(
        md.contains("Compute area."),
        "should contain doc comment, got: {md}"
    );
}

#[test]
fn hover_on_fn_name_without_doc_shows_signature() {
    let source = "fn area(w: Length, h: Length) -> Length { w * h }";
    let position = Position::new(0, 4); // on 'area'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("fn area"),
        "should contain fn signature, got: {md}"
    );
    // No doc section
    assert!(
        !md.ends_with("\n\n"),
        "should not end with double newline, got: {md}"
    );
}

#[test]
fn hover_on_trait_name_shows_doc() {
    let source = "/// Rigid body trait.\ntrait Rigid {\n    param mass: Length\n}";
    let position = Position::new(1, 7); // on 'Rigid'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("trait Rigid"),
        "should contain trait name, got: {md}"
    );
    assert!(
        md.contains("Rigid body trait."),
        "should contain doc comment, got: {md}"
    );
}

#[test]
fn hover_on_enum_name_shows_doc() {
    let source = "/// Flow direction.\nenum Direction { In, Out }";
    let position = Position::new(1, 6); // on 'Direction'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("enum Direction"),
        "should contain enum name, got: {md}"
    );
    assert!(
        md.contains("Flow direction."),
        "should contain doc comment, got: {md}"
    );
}

// --- occurrence hover tests ---

#[test]
fn hover_on_occurrence_name_shows_occurrence_keyword() {
    let source = "occurrence def Joint {\n    param diameter: Length = 10mm\n}";
    // 'Joint' starts after 'occurrence def ' = col 15
    let position = Position::new(0, 16);
    let md =
        hover_markdown(source, position).expect("hover should return info for occurrence name");
    assert!(
        md.contains("occurrence Joint"),
        "should show 'occurrence Joint', not 'structure Joint', got: {md}"
    );
}

#[test]
fn hover_on_occurrence_member_shows_param_info() {
    let source = "occurrence def Joint {\n    param diameter: Length = 10mm\n}";
    // 'diameter' on line 1, col 10
    let position = Position::new(1, 10);
    let md =
        hover_markdown(source, position).expect("hover should return info for occurrence member");
    assert!(md.contains("param"), "should mention 'param', got: {md}");
    assert!(
        md.contains("diameter"),
        "should mention 'diameter', got: {md}"
    );
    assert!(md.contains("Scalar"), "should mention 'Scalar', got: {md}");
}

#[test]
fn hover_on_documented_occurrence_shows_doc() {
    let source =
        "/// A joint process.\noccurrence def Joint {\n    param diameter: Length = 10mm\n}";
    // 'Joint' starts after 'occurrence def ' = col 15 on line 1
    let position = Position::new(1, 16);
    let md = hover_markdown(source, position)
        .expect("hover should return info for documented occurrence name");
    assert!(
        md.contains("occurrence Joint"),
        "should show 'occurrence Joint', got: {md}"
    );
    assert!(
        md.contains("A joint process."),
        "should contain doc comment, got: {md}"
    );
}

// --- guarded-group hover tests ---

#[test]
fn hover_on_structure_with_where_block_shows_correct_counts() {
    let source = r#"structure S {
    param a : Bool = true
    param b : Length = 1mm
    where a {
        param guarded_x : Length = 5mm
        let guarded_y = 2
    }
    constraint b > 0mm
}"#;
    // 'S' is on line 0 at col 10 (after 'structure ')
    let position = Position::new(0, 10);
    let md = hover_markdown(source, position).expect("hover should return info for structure S");
    assert!(
        md.contains("structure S"),
        "should mention 'structure S', got: {md}"
    );
    // Should show correct recursive counts: 3 params, 1 let, 1 constraint
    assert!(
        md.contains("3 params"),
        "should show 3 params (a, b, guarded_x), got: {md}"
    );
    assert!(
        md.contains("1 lets"),
        "should show 1 lets (guarded_y), got: {md}"
    );
    assert!(
        md.contains("1 constraints"),
        "should show 1 constraints, got: {md}"
    );
}

// --- edge cases ---

#[test]
fn hover_multiline_doc_renders_all_lines() {
    let source =
        "/// First line.\n/// Second line.\nstructure Bracket {\n    param width: Length = 80mm\n}";
    let position = Position::new(2, 12); // on 'Bracket'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("First line."),
        "should contain first line, got: {md}"
    );
    assert!(
        md.contains("Second line."),
        "should contain second line, got: {md}"
    );
}

#[test]
fn hover_doc_with_blank_line_paragraph() {
    let source = "/// First paragraph.\n///\n/// Second paragraph.\nstructure Bracket {\n    param width: Length = 80mm\n}";
    let position = Position::new(3, 12); // on 'Bracket'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("First paragraph."),
        "should contain first para, got: {md}"
    );
    assert!(
        md.contains("Second paragraph."),
        "should contain second para, got: {md}"
    );
}

#[test]
fn hover_on_documented_param_reference_in_expr_shows_doc() {
    // Hover on 'width' used in a let expression, not at the declaration site
    let source = "structure Bracket {\n    /// The width.\n    param width: Length = 80mm\n    let doubled = width * 2\n}";
    let position = Position::new(3, 18); // on 'width' in 'width * 2'
    let md = hover_markdown(source, position).expect("hover should return info");
    assert!(
        md.contains("The width."),
        "should show doc for referenced param, got: {md}"
    );
}

#[test]
fn hover_on_empty_source_returns_none() {
    let result = compute_hover("", &test_uri(), Position::new(0, 0));
    assert!(result.is_none(), "empty source should return None hover");
}

// --- cross-structure scoping tests ---

#[test]
fn hover_on_a_purpose_nested_member_use_shows_its_param() {
    use crate::test_fixtures::{PURPOSE_NESTED_MEMBERS, purpose_nested_members_uri};
    let source = PURPOSE_NESTED_MEMBERS;
    let depth_use = source.find("depth * 2").unwrap();
    let position = offset_to_position(source, depth_use as u32 + 1);
    let hover = compute_hover(source, &purpose_nested_members_uri(), position)
        .expect("the `depth` use inside a purpose-nested structure has a hover");
    let HoverContents::Markup(markup) = hover.contents else {
        panic!("hover must be markdown");
    };
    assert!(
        markup.value.contains("param depth"),
        "expected the `param depth` member hover, got: {}",
        markup.value
    );
}

/// Characterization test: hover intentionally does NOT fall back to unscoped
/// member lookup when the scoped lookup returns None. This is the key
/// difference from goto_def.rs, which does a two-pass search (scoped, then
/// unscoped) as a navigation convenience. For hover, showing type/value info
/// from a foreign structure's member would be misleading, because
/// cross-structure member references are not valid in the Reify language.
///
/// Here, `unique_a` only exists in structure A. Hovering on the text
/// `unique_a` inside structure B should return None — it should NOT show
/// A's member info via an unscoped fallback.
#[test]
fn hover_no_fallback_to_other_structure_member() {
    let source = "\
structure A {
    param unique_a: Length = 5mm
}
structure B {
    param unique_b: Length = 10mm
    let ref_a = unique_a
}";
    // 'unique_a' in 'let ref_a = unique_a' is on line 5, col 16
    let position = Position::new(5, 16);
    let result = hover_markdown(source, position);
    assert!(
        result.is_none(),
        "hover on 'unique_a' inside B should return None \
             (no fallback to A's member), got: {:?}",
        result
    );
}

/// A conformer inherits a same-file trait's members: hover on the use renders
/// the trait's param with the conformer's evaluated value (`reify eval` gives
/// S.x = 0.5), even beside a same-named `fn x`. The trait member carries no
/// doc: the parser drops a `///` comment on a trait member today.
#[test]
fn hover_on_a_trait_inherited_member_renders_the_trait_param() {
    const TRAIT: &str = "trait T {\n    param x : Real = 0.5\n}\n";
    const CONFORMER: &str = "structure def S : T {\n    let y = x\n}";
    for source in [
        format!("{TRAIT}{CONFORMER}"),
        format!("fn x(a: Real) -> Real {{ a }}\n{TRAIT}{CONFORMER}"),
    ] {
        let use_site = source.find("let y = x").unwrap() + "let y = ".len();
        assert_eq!(
            hover_markdown(&source, offset_to_position(&source, use_site as u32)).as_deref(),
            Some("```reify\nparam x: Real = 0.5\n```"),
            "hover on the inherited `x` for: {source}"
        );
    }
}

#[test]
fn hover_value_scoped_to_owning_declaration() {
    // Two structures with same-named param 'width' but different defaults.
    // Hover on 'width' inside B should show B's evaluated value (0.02 m),
    // NOT A's value (0.005 m). This tests the bug scenario where
    // compute_hover used templates.first() for value lookup.
    let source = "structure A {\n    param width: Length = 5mm\n}\nstructure B {\n    param width: Length = 20mm\n}";
    // 'width' inside B is on line 4, col 10
    let position = Position::new(4, 10);
    let md = hover_markdown(source, position).expect("hover should return info for width in B");
    assert!(
        md.contains("0.02 m"),
        "should show B's value (0.02 m), got: {md}"
    );
    assert!(
        !md.contains("0.005 m"),
        "should NOT show A's value (0.005 m), got: {md}"
    );
}

#[test]
fn hover_value_for_member_reference_in_second_structure() {
    // Two structures with same-named param 'x', where B also has a let
    // that references 'x'. Hover on 'x' in the let expression within B
    // should show B's value (0.02 m), not A's value (0.005 m).
    // This tests that value scoping works for member references in expressions.
    let source = "structure A {\n    param x: Length = 5mm\n}\nstructure B {\n    param x: Length = 20mm\n    let doubled = x * 2\n}";
    // 'x' in 'let doubled = x * 2' is on line 5, col 18
    let position = Position::new(5, 18);
    let md =
        hover_markdown(source, position).expect("hover should return info for x reference in B");
    assert!(
        md.contains("0.02 m"),
        "should show B's value (0.02 m), got: {md}"
    );
    assert!(
        !md.contains("0.005 m"),
        "should NOT show A's value (0.005 m), got: {md}"
    );
}

#[test]
fn hover_on_shared_member_in_second_structure() {
    // Two structures with identically-named member 'width' but different types.
    // Hover on 'width' inside B should show Bool, not Scalar.
    let source = "structure A {\n    param width: Length = 5mm\n}\nstructure B {\n    param width: Bool = true\n}";
    // 'width' inside B is on line 4, col 10
    let position = Position::new(4, 10);
    let md = hover_markdown(source, position).expect("hover should return info for width in B");
    assert!(
        md.contains("Bool"),
        "should show Bool type from structure B, got: {md}"
    );
    assert!(
        !md.contains("Scalar"),
        "should NOT show Scalar type from structure A, got: {md}"
    );
    assert!(
        md.contains("= true"),
        "should show B's Bool value (= true), got: {md}"
    );
    assert!(
        !md.contains("= 5mm"),
        "should NOT show A's Scalar value (= 5mm), got: {md}"
    );
}

// --- auto / auto(free) hover tests ---

#[test]
fn hover_on_bare_auto_param_shows_auto() {
    let source = "structure S {\n    param x: Length = auto\n}";
    let position = Position::new(1, 10); // on 'x'
    let md = hover_markdown(source, position).expect("hover should return info for auto param x");
    assert!(
        md.contains("auto x:"),
        "should contain 'auto x:', got: {md}"
    );
    assert!(
        !md.contains("auto(free)"),
        "should NOT contain 'auto(free)' for bare auto param, got: {md}"
    );
}

#[test]
fn hover_on_auto_free_param_shows_auto_free() {
    let source = "structure S {\n    param x: Length = auto(free)\n}";
    let position = Position::new(1, 10); // on 'x'
    let md =
        hover_markdown(source, position).expect("hover should return info for auto(free) param x");
    assert!(
        md.contains("auto(free) x:"),
        "should contain 'auto(free) x:', got: {md}"
    );
}

// --- keyword completeness coverage ---

/// Verify that every keyword exposed by the completion engine also has a hover
/// description, AND that every described keyword is still in a completion list.
///
/// Forward check (completion → hover): adding a keyword to any completion list
/// without a hover entry fails here.
///
/// Reverse check (hover → completion): removing a keyword from every completion
/// list while leaving its description in KEYWORD_DESCRIPTIONS fails here,
/// preventing stale descriptions from silently accumulating.
#[test]
fn all_completion_keywords_have_hover_descriptions() {
    use std::collections::HashSet;

    use crate::completion::{
        BODY_KEYWORDS, CONTEXTUAL_BODY_KEYWORDS, EXPR_KEYWORDS, TOP_LEVEL_KEYWORDS,
    };

    let completion_union: HashSet<&str> = TOP_LEVEL_KEYWORDS
        .iter()
        .chain(BODY_KEYWORDS.iter())
        .chain(CONTEXTUAL_BODY_KEYWORDS.iter())
        .chain(EXPR_KEYWORDS.iter())
        .copied()
        .collect();

    // Forward: every completion keyword must have a description.
    let mut missing_desc: Vec<&str> = completion_union
        .iter()
        .copied()
        .filter(|kw| keyword_description(kw).is_none())
        .collect();
    missing_desc.sort_unstable();
    assert!(
        missing_desc.is_empty(),
        "keywords in completion lists but missing a hover description: {:?}",
        missing_desc
    );

    // Reverse: every described keyword must appear in at least one completion list.
    let mut stale: Vec<&str> = KEYWORD_DESCRIPTIONS
        .iter()
        .map(|(kw, _)| *kw)
        .filter(|kw| !completion_union.contains(kw))
        .collect();
    stale.sort_unstable();
    assert!(
        stale.is_empty(),
        "keywords in KEYWORD_DESCRIPTIONS but absent from all completion lists (stale): {:?}",
        stale
    );
}

// --- step-05: injectable hover core over a shared AnalysisContext ---

/// `compute_hover_in_context`, fed a view over a document's per-version
/// analysis memo (what the server's hover handler builds), must return output
/// identical to the `compute_hover` wrapper — proving the cache-fed core path
/// is output-equivalent to the per-request path.
#[test]
fn compute_hover_in_context_matches_wrapper() {
    let source = reify_test_support::bracket_source();
    let uri = test_uri();
    let position = Position::new(1, 10); // on 'width'

    let document = crate::document::DocumentState::new(
        uri.clone(),
        source.to_string(),
        1,
        reify_compiler::cfg::CfgSet::host_default(),
    );
    let ctx = AnalysisContext::view(document.analysis());

    let via_context = compute_hover_in_context(&ctx, source, position);
    let via_wrapper = compute_hover(source, &uri, position);

    assert!(
        via_context.is_some(),
        "in-context hover should return info for 'width'"
    );
    assert_eq!(
        via_context, via_wrapper,
        "in-context hover must match the wrapper output"
    );
}

// --- relation ΔDOF contract hover (geometric-relations γ, task 4383) ---

/// Hovering a relation call surfaces its ΔDOF contract. `offset(pa, pb, 5mm)`
/// over two `Plane` operands + a `Length` metric must produce the exact
/// signature `offset(Plane,Plane,Length) -> Relation removes 3` — the
/// user-observable hover signal (the metric operand renders by its dimension
/// name, `Length`, not `Scalar[m]`).
///
/// RED: hover has no relation branch yet — `offset` is not a member,
/// structure, user fn, or keyword, so hover falls through every branch to
/// `None` and `hover_markdown` returns `None`.
#[test]
fn hover_on_offset_relation_shows_delta_dof_contract() {
    let source = "structure S {\n    param pa: Plane\n    param pb: Plane\n    let r = offset(pa, pb, 5mm)\n}";
    // 'offset' on line 3 starts at column 12 ("    let r = " = 12 chars).
    let position = Position::new(3, 14); // on 'offset'
    let md = hover_markdown(source, position)
        .expect("hover should return the ΔDOF contract for an offset relation call");
    assert!(
        md.contains("offset(Plane,Plane,Length) -> Relation removes 3"),
        "hover should surface the offset ΔDOF contract, got: {md}"
    );
}

/// `concentric(a, b)` over two `Axis` operands removes 4 DOF (a coincident
/// axis). Hover must surface `-> Relation removes 4`.
#[test]
fn hover_on_concentric_relation_shows_delta_dof_contract() {
    let source =
        "structure S {\n    param a: Axis\n    param b: Axis\n    let r = concentric(a, b)\n}";
    // 'concentric' on line 3 starts at column 12.
    let position = Position::new(3, 15); // on 'concentric'
    let md = hover_markdown(source, position)
        .expect("hover should return the ΔDOF contract for a concentric relation call");
    assert!(
        md.contains("concentric"),
        "hover should name the relation, got: {md}"
    );
    assert!(
        md.contains("-> Relation removes 4"),
        "hover should surface the concentric ΔDOF (removes 4), got: {md}"
    );
}

/// The arity-3 metric DRIVE relation `distance(p1, p2, 5mm)` is a relation
/// (it removes 1 DOF): `distance` is a Relation row, and the hover gate admits
/// its arity-3 DRIVE form. Hover must surface its ΔDOF contract, with the
/// Point operands rendered as bare `Point`.
#[test]
fn hover_on_distance_drive_relation_shows_delta_dof_contract() {
    let source = "structure S {\n    param p1: Point3<Length>\n    param p2: Point3<Length>\n    let r = distance(p1, p2, 5mm)\n}";
    // 'distance' on line 3 starts at column 12 ("    let r = " = 12 chars).
    let position = Position::new(3, 14); // on 'distance'
    let md = hover_markdown(source, position)
        .expect("hover should return the ΔDOF contract for an arity-3 distance DRIVE relation");
    assert!(
        md.contains("distance(Point,Point,Length) -> Relation removes 1"),
        "hover should surface the distance DRIVE ΔDOF contract, got: {md}"
    );
}

/// The arity-2 `distance(p1, p2)` DERIVE form is a geometry query, NOT a
/// relation: the hover gate admits the name `distance`, yet must not surface
/// a relation contract for it. `relation_contract` returns `None` for the arity-2 form,
/// so the branch falls through (to the query/keyword path) rather than
/// rendering `-> Relation removes …`.
#[test]
fn hover_on_distance_derive_form_is_not_a_relation_contract() {
    let source = "structure S {\n    param p1: Point3<Length>\n    param p2: Point3<Length>\n    let d = distance(p1, p2)\n}";
    // 'distance' on line 3 starts at column 12.
    let position = Position::new(3, 14); // on 'distance'
    let md = hover_markdown(source, position);
    assert!(
        md.as_deref()
            .is_none_or(|m| !m.contains("Relation removes")),
        "arity-2 distance DERIVE form must not surface a relation contract, got: {md:?}"
    );
}

// ── undef-cause hover tests (ζ, PRD §4.4 / S3 / S4 / BT11) ──────────────

/// (1) Hover over an unbound required param → hover markdown contains the
/// cause line appended (contains "because" and "unbound").
#[test]
fn hover_on_undef_param_appends_cause_set() {
    // outer_d is a required param with no default → undef/Unbound
    let source = "structure S {\n    param outer_d: Length\n}";
    // Line 1: "    param outer_d: Length"
    // col 10 is the 'o' in 'outer_d'
    let position = Position::new(1, 10);
    let md =
        hover_markdown(source, position).expect("hover should return info for undef param outer_d");
    assert!(md.contains("param"), "should mention 'param', got: {md}");
    assert!(
        md.contains("outer_d"),
        "should mention 'outer_d', got: {md}"
    );
    assert!(
        md.to_lowercase().contains("because"),
        "undef param hover should contain cause line with 'because', got: {md}"
    );
    assert!(
        md.contains("unbound"),
        "undef param hover should contain 'unbound', got: {md}"
    );
}

/// (2) Hover over a determined param (bracket_source width = 80mm) → no cause
/// line appended ("because" must NOT appear in the markdown).
#[test]
fn hover_on_determined_param_appends_no_cause_set() {
    let source = reify_test_support::bracket_source();
    // Line 1: "    param width: Length = 80mm"
    // col 10 is the 'w' in 'width'
    let position = Position::new(1, 10);
    let md = hover_markdown(source, position)
        .expect("hover should return info for determined param width");
    assert!(
        !md.to_lowercase().contains("because"),
        "determined param hover must NOT contain 'because', got: {md}"
    );
}

/// (3) Hover over an undef `let` that propagates an unbound param → the
/// hover markdown contains the propagated root cause (the unbound param name).
#[test]
fn hover_on_undef_let_shows_propagated_root_cause() {
    // 'thickness' is a let that references the unbound param 'outer_d'
    let source = "structure S {\n    param outer_d: Length\n    let thickness = outer_d\n}";
    // Line 2: "    let thickness = outer_d"
    // col 8 is the 't' in 'thickness'
    let position = Position::new(2, 8);
    let md =
        hover_markdown(source, position).expect("hover should return info for undef let thickness");
    assert!(
        md.to_lowercase().contains("because"),
        "undef let hover should contain cause line with 'because', got: {md}"
    );
    assert!(
        md.contains("outer_d"),
        "undef let hover should mention the root cause param 'outer_d', got: {md}"
    );
}

/// BT12 (S4, task 4326 η) — cross-surface SET-level agreement anchor:
/// hover over `wall_thickness` (mirrors `examples/undef_self_describing.ri`'s
/// Tube) names BOTH tracer cause members (`outer_diameter`, `wall_ratio`)
/// with "unbound", exactly 2 causes, and does NOT invent a cause — in
/// particular it must not name `wall_thickness` as its own cause (it is
/// the propagated subject, not a root cause).
///
/// GUI/LSP share `reify_eval::format_undef_causes` (member-only body); the
/// CLI uses its own entity-qualified formatter (`Tube.outer_diameter
/// unbound`) — see task 4326 plan design_decisions for why BT12 asserts
/// set-level agreement (same cause SET across surfaces), not
/// byte-identical strings.
#[test]
fn hover_bt12_wall_thickness_names_both_causes_no_invented_cause() {
    let source = "structure Tube {\n    param outer_diameter: Length\n    param wall_ratio: Real\n    let wall_thickness = outer_diameter * wall_ratio\n}";
    // Line 3: "    let wall_thickness = outer_diameter * wall_ratio"; col 8 is 'w'.
    let position = Position::new(3, 8);
    let md = hover_markdown(source, position)
        .expect("hover should return info for undef let wall_thickness");

    assert!(
        md.contains("outer_diameter") && md.contains("unbound"),
        "hover should name outer_diameter unbound, got: {md}"
    );
    assert!(
        md.contains("wall_ratio") && md.contains("unbound"),
        "hover should name wall_ratio unbound, got: {md}"
    );

    // Exactly 2 causes: extract the "undef because: <body>" line and count.
    let cause_line = md
        .lines()
        .find(|l| l.to_lowercase().contains("because"))
        .expect("hover markdown must contain a cause line");
    let body = cause_line
        .split("because:")
        .nth(1)
        .expect("cause line must have a because: body")
        .trim();
    let cause_count = body.split(", ").count();
    assert_eq!(
        cause_count, 2,
        "cause line must contain exactly 2 causes, got {cause_count}: {body}"
    );

    // No invented cause: wall_thickness must not name itself.
    assert!(
        !md.contains("wall_thickness unbound"),
        "hover must NOT invent wall_thickness as its own cause, got: {md}"
    );
}

// ── step-3 / step-4: match-arm cluster member hover (task #3567) ─────────

/// Hovering on a match-arm cluster member (`head`) resolves the union type.
///
/// Source: `Bolt` has `match head_type { Hex => sub head : HexHead, Socket => sub head : SocketHead }`.
/// Hover at the `head` token must return `Some(..)` with markdown containing
/// `Union<` and both arm type names `HexHead` and `SocketHead`.
///
/// RED before step-4: `find_member_decl("head", Some("Bolt"))` returns None
/// (cluster subs are in `sub_components`, not `value_cells`/`guarded_groups`);
/// `match_arm_groups` is never consulted, so hover returns None and the
/// `Some(..)` assertion fails.
///
/// GREEN after step-4: `find_match_arm_group_union` is called as a fallback,
/// synthesises `Type::Union(vec![HexHead, SocketHead])`, and hover renders it
/// as `Union<HexHead | SocketHead>` in the markdown.
///
/// **Layer split note:** this unit test hits `hover_markdown` directly and
/// verifies the `find_match_arm_group_union` fallback in isolation.
/// `lsp_hover_on_cluster_member_resolves_union` in
/// `crates/reify-lsp/tests/match_block_decls_lsp_tests.rs` exercises the same
/// fixture through the full tower-lsp request path (server → handler → hover).
/// The two tests share the same source string and `Position::new(5, 33)` by
/// design — if the fixture ever changes, both will need updating together.
#[test]
fn hover_on_match_arm_cluster_member_shows_union_type() {
    let source = "\
enum HeadType { Hex, Socket }
structure HexHead { }
structure SocketHead { }
structure Bolt {
    param head_type : HeadType = HeadType.Hex
    match head_type { Hex => sub head : HexHead, Socket => sub head : SocketHead }
}";
    // Line 5: "    match head_type { Hex => sub head : HexHead, ..."
    //    0123456789012345678901234567890123
    //                                   ^ col 33 = 'h' in 'head'
    let position = Position::new(5, 33);
    let md = hover_markdown(source, position)
        .expect("hover on match-arm cluster member 'head' must return Some");
    assert!(
        md.contains("Union<"),
        "hover on cluster member should show union type (contains 'Union<'), got: {md}"
    );
    assert!(
        md.contains("HexHead"),
        "hover on cluster member should name HexHead arm type, got: {md}"
    );
    assert!(
        md.contains("SocketHead"),
        "hover on cluster member should name SocketHead arm type, got: {md}"
    );
}

// --- task #6341: hover on type-alias declarations ---

/// Hover on an alias whose RHS names a structure. The compiler leaves
/// `resolved_type` as `None` here (the alias DFS runs before structures are
/// compiled — see #6259), so the signature must come from the author's
/// `type_expr` spelling, which is always available on the parsed decl.
#[test]
fn hover_on_unresolvable_type_alias_shows_source_spelling() {
    let source = "structure Fit {\n    param d: Length = 5mm\n}\ntype F = Fit\n";
    // Line 3 is "type F = Fit"; column 5 is the 'F' name token.
    let position = Position::new(3, 5);
    let md = hover_markdown(source, position).expect("hover on a type-alias name must return Some");
    assert!(
        md.contains("```reify\ntype F = Fit\n```"),
        "hover should render the alias signature fence, got: {md}"
    );
}

/// The signature line echoes the author's surface spelling, NOT the resolved
/// `Type`'s semantic Display (which would print `type Speed = Scalar[m·s^-1]`
/// — a `type` line the user never wrote).
#[test]
fn hover_on_resolvable_type_alias_shows_source_spelling_not_resolved_type() {
    let source = "type Speed = Length / Time\nstructure S {\n    param v: Speed = 1.0\n}";
    let position = Position::new(0, 6); // on 'Speed'
    let md = hover_markdown(source, position)
        .expect("hover on a resolvable type-alias name must return Some");
    assert!(
        md.contains("type Speed = Length / Time"),
        "signature must echo the source spelling, got: {md}"
    );
    assert!(
        !md.contains("type Speed = Scalar["),
        "signature must not render the resolved Type in the `type ... =` slot, got: {md}"
    );
}

/// The new alias arm must not swallow positions on the alias RHS: the `Fit`
/// token still resolves through the structure-name hover.
#[test]
fn hover_on_type_alias_rhs_name_is_unaffected() {
    let source = "structure Fit {\n    param d: Length = 5mm\n}\ntype F = Fit\n";
    // Line 3 "type F = Fit": column 10 is inside the 'Fit' RHS token.
    let position = Position::new(3, 10);
    let md = hover_markdown(source, position)
        .expect("hover on the alias RHS structure name must return Some");
    assert!(
        md.contains("structure Fit"),
        "RHS name should still resolve as a structure, got: {md}"
    );
}
/// A parameterized alias must render its type-parameter list, including bounds.
/// Probe-verified: `Vel2` has `type_params.len() == 1` and `type_expr` Display
/// `Q / Time`.
#[test]
fn hover_on_parameterized_type_alias_shows_type_params() {
    let source = "pub type Vel2<Q: Dimension> = Q / Time\n";
    let position = Position::new(0, 10); // on 'Vel2'
    let md = hover_markdown(source, position)
        .expect("hover on a parameterized type-alias name must return Some");
    assert!(
        md.contains("type Vel2<Q: Dimension> = Q / Time"),
        "signature must render the type-parameter list, got: {md}"
    );
}

/// A zero-parameter alias must emit no empty bracket pair.
#[test]
fn hover_on_simple_alias_has_no_angle_brackets() {
    let source = "type Nickname = Bool\n";
    let position = Position::new(0, 7); // on 'Nickname'
    let md =
        hover_markdown(source, position).expect("hover on a simple type alias must return Some");
    assert!(
        md.contains("type Nickname = Bool"),
        "signature must render the alias, got: {md}"
    );
    assert!(
        !md.contains("<>"),
        "a zero-param alias must not emit an empty bracket pair, got: {md}"
    );
}

/// `format_type_params` advertises `<T, U: Numeric, V: A + B = Int>`, but only
/// the single-bound single-param shape (`<Q: Dimension>`, above) and the empty
/// shape were pinned. The multi-bound ` + ` join and the ` = default` suffix are
/// both live — `lower_type_params_inner` (crates/reify-syntax/src/ts_parser.rs)
/// fills `bounds` from a trait-bound list and `default` from the `default`
/// field — and the same string is reused as the completion `detail`, so a
/// separator or spacing bug there would ship silently on two surfaces at once.
#[test]
fn hover_on_multi_bound_defaulted_type_alias_renders_full_param_list() {
    let source = "pub type Foo<T, U: Dimension + Numeric = Length> = U / Time\n";
    let position = Position::new(0, 10); // on 'Foo'
    let md = hover_markdown(source, position)
        .expect("hover on a multi-parameter type-alias name must return Some");
    assert!(
        md.contains("type Foo<T, U: Dimension + Numeric = Length> = U / Time"),
        "signature must render both params, join bounds with ' + ', and append \
             the default, got: {md}"
    );
}

/// The behaviour this feature mostly delivers is hovering an alias at a USE
/// site (`param v: Speed`), yet every other alias test puts the cursor on the
/// declaration's own name. The use-site path is materially different: with a
/// cursor inside the structure body `enclosing` resolves to that structure, so
/// the scoped-member lookups run (and must miss) before control reaches the
/// alias arm. A future change there could swallow the alias hover with no
/// other test failing.
#[test]
fn hover_on_type_alias_at_use_site_shows_signature() {
    let source = "type Speed = Length / Time\nstructure S {\n    param v: Speed = 1.0\n}";
    let position = Position::new(2, 14); // on 'Speed' in 'param v: Speed'
    let md =
        hover_markdown(source, position).expect("hover on a type-alias USE site must return Some");
    assert!(
        md.contains("type Speed = Length / Time"),
        "the alias use site must resolve to the alias signature, got: {md}"
    );
}

/// An alias doc comment is appended below the signature, exactly as the
/// fn/trait/enum arms already do.
#[test]
fn hover_on_documented_type_alias_appends_doc() {
    let source = "/// Speed of travel.\ntype Speed = Length / Time\n";
    let position = Position::new(1, 6); // on 'Speed'
    let md = hover_markdown(source, position)
        .expect("hover on a documented type-alias name must return Some");
    assert!(
        md.contains("type Speed = Length / Time"),
        "signature must still render, got: {md}"
    );
    assert!(
        md.contains("Speed of travel."),
        "doc comment must be appended, got: {md}"
    );
}

/// The resolved type is surfaced additively when it ADDS information.
#[test]
fn hover_on_resolvable_alias_appends_resolved_type() {
    let source = "type Speed = Length / Time\n";
    let position = Position::new(0, 6); // on 'Speed'
    let md = hover_markdown(source, position).expect("hover must return Some");
    assert!(
        md.contains("type Speed = Length / Time"),
        "signature must render, got: {md}"
    );
    assert!(
        md.contains("Scalar[m\u{b7}s^-1]"),
        "resolved type must be surfaced, got: {md}"
    );
}

/// `resolved_type` is None for an entity-named alias (#6259 phase ordering), so
/// there is nothing to add and no resolves-to line may appear.
#[test]
fn hover_on_unresolvable_alias_omits_resolved_line() {
    let source = "structure Fit {\n    param d: Length = 5mm\n}\ntype F = Fit\n";
    let position = Position::new(3, 5); // on 'F'
    let md = hover_markdown(source, position).expect("hover must return Some");
    assert!(
        md.contains("type F = Fit"),
        "signature must render, got: {md}"
    );
    assert!(
        !md.contains("resolves to"),
        "no resolves-to line when resolved_type is None, got: {md}"
    );
}

#[test]
fn hover_on_parameterized_alias_omits_resolved_line() {
    let source = "pub type Vel2<Q: Dimension> = Q / Time\n";
    let position = Position::new(0, 10); // on 'Vel2'
    let md = hover_markdown(source, position).expect("hover must return Some");
    assert!(
        !md.contains("resolves to"),
        "a parameterized alias has no resolved_type, got: {md}"
    );
}

/// When the resolved Display is byte-identical to the source spelling the line
/// is pure noise, so it is suppressed.
#[test]
fn hover_on_alias_omits_redundant_resolved_line() {
    let source = "type Nickname = Bool\n";
    let position = Position::new(0, 7); // on 'Nickname'
    let md = hover_markdown(source, position).expect("hover must return Some");
    assert!(
        md.contains("type Nickname = Bool"),
        "signature must render, got: {md}"
    );
    assert!(
        !md.contains("resolves to"),
        "a redundant resolves-to line must be suppressed, got: {md}"
    );
}

/// Shadow path, hover half. A user alias reusing a prelude alias name is
/// registered as user-declared (`phase_aliases` skips prelude seeding for any
/// redeclared name), so it must render the USER's body and still reach
/// `compiled.type_aliases` for the resolves-to line. If the compiler ever
/// marked a shadowed name as prelude-seeded, `into_compiled` would drop it and
/// the resolves-to line would silently vanish while the negative tests above
/// (which use never-shadowed names) kept passing. `Rate` is a real stdlib alias.
#[test]
fn hover_on_user_alias_shadowing_a_prelude_alias_uses_the_user_body() {
    let source = "type Rate = Length\n";
    let position = Position::new(0, 6); // on 'Rate'
    let md = hover_markdown(source, position).expect("hover must return Some");
    assert!(
        md.contains("type Rate = Length"),
        "the USER's body must render, not the prelude's, got: {md}"
    );
    assert!(
        md.contains("resolves to `Scalar[m]`"),
        "the shadowing alias must still reach compiled.type_aliases, got: {md}"
    );
}

// --- task #6500: hover on unit declarations ---

/// The fixture name is deliberately non-SI. `si_units.rs` emits a `pub unit`
/// for every SI base, prefixed and derived unit into the prelude, and a
/// module-local unit duplicating one of those names is REJECTED with
/// "duplicate unit declaration … already defined in stdlib prelude" and never
/// reaches `compiled.units` — which would make every assertion below vacuous.
/// `hoop` was probe-verified to compile with zero diagnostics and to appear in
/// `AnalysisContext.compiled.units`.
#[test]
fn hover_on_unit_declaration_name_shows_signature() {
    let source = "unit hoop : Length\n";
    // Line 0 "unit hoop : Length": column 6 is inside the 'hoop' name token.
    let position = Position::new(0, 6);
    let md = hover_markdown(source, position).expect("hover on a unit name must return Some");
    assert!(
        md.contains("```reify\nunit hoop : Length\n```"),
        "hover should render the unit signature fence, got: {md}"
    );
}

/// The new unit arm must not swallow positions on the unit's DIMENSION type,
/// mirroring `hover_on_type_alias_rhs_name_is_unaffected`.
///
/// Stated as "must not render the unit signature" rather than "must be None":
/// a dimension type is restricted by the compiler to the builtin dimension
/// names (probe: `unit hoop : HoopDim` reds with "unknown dimension type"), and
/// no hover surface covers those today — but a future one is a legitimate
/// addition, and this test must pin the swallow property, not the absence.
#[test]
fn hover_on_unit_dimension_type_is_unaffected() {
    let source = "unit hoop : Length\n";
    // Line 0 "unit hoop : Length": column 13 is inside the 'Length' token.
    let position = Position::new(0, 13);
    if let Some(md) = hover_markdown(source, position) {
        assert!(
            !md.contains("unit hoop"),
            "the dimension-type position must not resolve to the unit signature, got: {md}"
        );
    }
}

/// (a) A plain unit adds no information beyond its signature, so no
/// conversion line may appear — the same "only when it adds information"
/// rule the type-alias arm applies to its resolves-to line.
///
/// Probe-verified compiled values: `unit hoop : Length` yields
/// `CompiledUnit { factor: 1.0, offset: None }`.
#[test]
fn hover_on_unit_without_conversion_omits_conversion_line() {
    let source = "unit hoop : Length\n";
    let position = Position::new(0, 6); // on 'hoop'
    let md = hover_markdown(source, position).expect("hover must return Some");
    assert!(
        md.contains("unit hoop : Length"),
        "signature must render, got: {md}"
    );
    assert!(
        !md.contains("SI"),
        "a factor-1 offset-free unit must emit no conversion line, got: {md}"
    );
}

/// (b) A conversion factor is information the signature does not carry — the
/// signature line is identical for `unit hoopm : Length` and
/// `unit hoopm : Length = 0.001`, so the factor must be surfaced.
///
/// Probe-verified: `CompiledUnit { factor: 0.001, offset: None }`.
#[test]
fn hover_on_unit_with_conversion_shows_factor() {
    let source = "unit hoopm : Length = 0.001\n";
    let position = Position::new(0, 6); // on 'hoopm'
    let md = hover_markdown(source, position).expect("hover must return Some");
    assert!(
        md.contains("unit hoopm : Length"),
        "signature must render, got: {md}"
    );
    assert!(
        md.contains("0.001"),
        "the SI conversion factor must be surfaced, got: {md}"
    );
}

/// (c) An affine unit carries BOTH a factor and an offset, and the offset is
/// the half a reader most needs (it is why the unit is not a pure scaling).
///
/// Probe-verified: `unit hoopC : Temperature = 1 offset 273.15` yields
/// `CompiledUnit { factor: 1.0, offset: Some(273.15) }` — note the factor is
/// 1.0 here, so an implementation gating the whole line on `factor != 1.0`
/// would drop the offset silently. That is exactly what this case pins.
#[test]
fn hover_on_affine_unit_shows_factor_and_offset() {
    let source = "unit hoopC : Temperature = 1 offset 273.15\n";
    let position = Position::new(0, 6); // on 'hoopC'
    let md = hover_markdown(source, position).expect("hover must return Some");
    assert!(
        md.contains("unit hoopC : Temperature"),
        "signature must render, got: {md}"
    );
    assert!(
        md.contains("273.15"),
        "the affine offset must be surfaced, got: {md}"
    );
    // Pinned against the rendered factor token, not a bare `1`: `273.15`
    // already contains a `1`, so a bare-digit assertion would pass even with
    // the factor half dropped entirely.
    assert!(
        md.contains("\u{d7}1"),
        "the conversion factor must be surfaced alongside the offset, got: {md}"
    );
}

/// (d) THE DOCUMENTED DEGRADE PATH, which the four cases above deliberately
/// avoid by using non-SI names.
///
/// `AnalysisContext::find_unit`'s contract names one non-exceptional `None`:
/// a module-local unit duplicating a PRELUDE unit is rejected with
/// "duplicate unit declaration … already defined in stdlib prelude" and
/// never reaches `compiled.units`, so the declaration exists in the AST
/// while the compiled entry does not. The hover arm must then render the
/// signature ALONE rather than treat the miss as a bug — and until this
/// test, nothing exercised that path, so an arm that grew an `expect()` on
/// the compiled entry, or that made the signature conditional on it, would
/// have shipped green.
///
/// `find_unit` is asserted directly, not just inferred from the absent
/// conversion line: a factor-1 offset-free unit ALSO emits no `SI:` line
/// (case (a)), so the markdown alone cannot tell the degrade path from the
/// adds-no-information path. Task #6500.
#[test]
fn hover_on_prelude_duplicate_unit_degrades_to_signature() {
    // `mm` is a PRELUDE unit symbol: `si_units.rs` emits `pub unit <prefix><base>`
    // for every SI prefix/base pair, so the prelude names are symbols
    // (`m`, `mm`, `kg`, `Pa`), never spelled-out words like `meter`. Under
    // strict stdlib visibility (NS-V1) the std module declaring it reaches the
    // entry's prelude only through its import.
    let source = "import std.si_units\nunit mm : Length\n";
    let ctx = AnalysisContext::new(source, &test_uri());
    assert!(
        ctx.find_unit("mm").is_none(),
        "fixture must actually hit the prelude-duplicate path, or this test \
             exercises the ordinary lookup instead"
    );
    assert!(
        ctx.compiled
            .diagnostics
            .iter()
            .any(|d| d.message.contains("duplicate unit declaration 'mm'")),
        "the local `mm` must be rejected as a duplicate of the imported unit, got: {:?}",
        ctx.compiled.diagnostics
    );

    let position = Position::new(1, 5); // on 'mm'
    let md = hover_markdown(source, position)
        .expect("hover must still return Some when the compiled entry is absent");
    assert!(
        md.contains("```reify\nunit mm : Length\n```"),
        "the signature must render from the AST alone, got: {md}"
    );
    assert!(
        !md.contains("SI"),
        "no compiled entry means no conversion line to append, got: {md}"
    );
}

/// The `type` keyword itself must have a hover description, like every other
/// declaration-introducing keyword. Task #6341.
#[test]
fn hover_on_type_keyword_shows_description() {
    let source = "type Speed = Length / Time\n";
    let position = Position::new(0, 1); // on the 'type' token
    let md =
        hover_markdown(source, position).expect("hover on the 'type' keyword must return Some");
    assert!(
        md.contains("**type**"),
        "keyword hover should bold the keyword, got: {md}"
    );
}

// --- `chain`: a keyword only at the head of a body statement ---

/// The keyword hover is the last arm of `compute_hover_in_context`, reached
/// only after the member, entity, declaration and relation lookups all miss,
/// so hovering the `chain` of a real chain statement also pins that none of
/// them claims it first.
#[test]
fn hover_on_chain_keyword_of_chain_statement_shows_description() {
    let source = "\
trait FluidPort { param diameter : Length }
occurrence def Pipe {
    port inlet : in FluidPort { param diameter : Length = 25mm }
    port outlet : out FluidPort { param diameter : Length = 25mm }
}
structure def Pipeline {
    sub p1 = Pipe()
    sub p2 = Pipe()
    chain p1 -> p2
}
";
    let parsed = reify_syntax::parse(source, reify_core::ModulePath::single("test"));
    assert!(
        parsed.errors.is_empty(),
        "fixture must parse clean: {:?}",
        parsed.errors
    );
    let keyword = occurrences(source, "chain")[0];
    let md = hover_markdown(source, offset_to_position(source, keyword as u32))
        .expect("hover on the 'chain' keyword must return Some");
    assert!(
        md.contains("**chain**"),
        "keyword hover should bold the keyword, got: {md}"
    );
}

/// `chain` is an ordinary identifier outside statement position, so a binding
/// that borrows the name hovers as that binding, at its declaration and at a
/// use, and never as the keyword.
#[test]
fn hover_on_binding_named_chain_shows_the_binding_not_the_keyword() {
    let source = "structure def S {\n    param a : Length = 1mm\n    param b : Length = 2mm\n    let chain = a < b\n    constraint chain\n}\n";
    let sites = occurrences(source, "chain");
    assert_eq!(
        sites.len(),
        2,
        "fixture should hold the declaration and one use of `chain`"
    );
    for site in sites {
        let md = hover_markdown(source, offset_to_position(source, site as u32))
            .expect("hover on a binding named 'chain' must return Some");
        assert!(
            md.contains("let chain"),
            "should show the binding, got: {md}"
        );
        assert!(
            !md.contains("**chain**"),
            "must not show the keyword description, got: {md}"
        );
    }
}

/// The other form that carries the keyword: the `chain` that is a `forall`'s
/// body, which sits mid-line after the `forall … :` head.
#[test]
fn hover_on_chain_keyword_of_forall_chain_shows_description() {
    let source = "structure def S {\n    forall v in vents: chain v.out -> hub.a -> hub.b\n}\n";
    let parsed = reify_syntax::parse(source, reify_core::ModulePath::single("test"));
    assert!(
        parsed.errors.is_empty(),
        "fixture must parse clean: {:?}",
        parsed.errors
    );
    let keyword = occurrences(source, "chain")[0];
    let md = hover_markdown(source, offset_to_position(source, keyword as u32))
        .expect("hover on the 'chain' of a forall body must return Some");
    assert!(
        md.contains("**chain**"),
        "keyword hover should bold the keyword, got: {md}"
    );
}

/// The keyword is found wherever the grammar lets a chain statement stand
/// beyond a structure body: an occurrence's body, and a `structure def`
/// nested in a `purpose`, which the AST keeps out of the purpose's own members.
#[test]
fn hover_on_chain_keyword_shows_description_in_occurrence_and_purpose_nested_structure() {
    let fixtures = [
        (
            "occurrence",
            "occurrence def Line {\n    sub p1 = Pipe()\n    sub p2 = Pipe()\n    chain p1 -> p2\n}\n",
        ),
        (
            "structure nested in a purpose",
            "purpose Exploration() {\n    structure def Inner {\n        sub p1 = Pipe()\n        sub p2 = Pipe()\n        chain p1 -> p2\n    }\n}\n",
        ),
    ];
    for (container, source) in fixtures {
        let parsed = reify_syntax::parse(source, reify_core::ModulePath::single("test"));
        assert!(
            parsed.errors.is_empty(),
            "{container} fixture must parse clean: {:?}",
            parsed.errors
        );
        let keyword = occurrences(source, "chain")[0];
        let md = hover_markdown(source, offset_to_position(source, keyword as u32))
            .unwrap_or_else(|| panic!("hover on the 'chain' in {container} must return Some"));
        assert!(
            md.contains("**chain**"),
            "{container}: keyword hover should bold the keyword, got: {md}"
        );
    }
}

/// An identifier hover does not resolve reaches the keyword arm, and must not
/// read as the keyword there: a name no binding declares (a typo, or one
/// declared further down), a `.field` segment, a `forall` loop variable.
#[test]
fn hover_on_chain_identifier_no_lookup_resolves_shows_no_keyword_description() {
    let fixtures = [
        (
            "unresolved name",
            "structure def S {\n    param a : Length = 1mm\n    let x = chain\n}\n",
        ),
        (
            "field segment",
            "structure def S {\n    sub s = T()\n    let x = s.chain\n}\n",
        ),
        (
            "forall variable",
            "structure def S {\n    forall chain in vents: connect chain.a -> hub.b\n}\n",
        ),
    ];
    for (position, source) in fixtures {
        let parsed = reify_syntax::parse(source, reify_core::ModulePath::single("test"));
        assert!(
            parsed.errors.is_empty(),
            "{position} fixture must parse clean, so `chain` is an identifier: {:?}",
            parsed.errors
        );
        for site in occurrences(source, "chain") {
            let md = hover_markdown(source, offset_to_position(source, site as u32));
            assert!(
                md.as_deref().is_none_or(|md| !md.contains("**chain**")),
                "{position}: an identifier must not read as the keyword, got: {md:?}"
            );
        }
    }
}

/// A sub is not among the names hover resolves, so one named like a
/// contextual keyword reaches the keyword arm at its declaration and at a
/// use. Looping over completion's contextual keywords also makes this the
/// guard that `is_keyword_use` gates every one of them.
#[test]
fn hover_on_sub_named_like_a_contextual_keyword_shows_no_keyword_description() {
    use crate::completion::CONTEXTUAL_BODY_KEYWORDS;

    for keyword in CONTEXTUAL_BODY_KEYWORDS {
        let source = "structure def Drive {\n    sub KEYWORD = Pipe()\n    sub other = Pipe()\n    connect KEYWORD.outlet -> other.inlet\n}\n"
                .replace("KEYWORD", keyword);
        let parsed = reify_syntax::parse(&source, reify_core::ModulePath::single("test"));
        assert!(
            parsed.errors.is_empty(),
            "fixture must parse clean: {:?}",
            parsed.errors
        );
        let sites = occurrences(&source, keyword);
        assert_eq!(
            sites.len(),
            2,
            "fixture should hold the declaration and one use of `{keyword}`"
        );
        for site in sites {
            let md = hover_markdown(&source, offset_to_position(&source, site as u32));
            assert!(
                md.as_deref()
                    .is_none_or(|md| !md.contains(&format!("**{keyword}**"))),
                "a sub named `{keyword}` must not read as the keyword, got: {md:?}"
            );
        }
    }
}

/// A statement still being typed lowers to no chain, so nothing in the AST
/// shows that its `chain` is the keyword and hover stays silent until it
/// parses. Pinned on purpose: `is_keyword_use` documents the trade, and a
/// check backed by the syntax tree would turn this into a description.
#[test]
fn hover_on_chain_keyword_of_half_typed_statement_shows_no_keyword_description() {
    let source = "structure def S {\n    param a : Length = 1mm\n    chain a ->\n}\n";
    let parsed = reify_syntax::parse(source, reify_core::ModulePath::single("test"));
    assert!(
        !parsed.errors.is_empty(),
        "fixture must be half-typed: the statement must not parse"
    );
    let keyword = occurrences(source, "chain")[0];
    let md = hover_markdown(source, offset_to_position(source, keyword as u32));
    assert!(
        md.as_deref().is_none_or(|md| !md.contains("**chain**")),
        "a statement that has not parsed has no chain to show, got: {md:?}"
    );
}

// --- task #8773: the exact markdown every symbol class renders ---

/// One row per hover symbol class, each pinning the EXACT markdown the editor
/// shows. The substring tests above let a reordered `\n\n` section or a
/// dropped doc paragraph through; this table does not. Each row reuses the
/// source and position of the named existing test. The two member rows
/// declare a `Real` param where their named tests declare a `Length` one: a
/// dimensioned member renders as `width: Scalar[m]`, which the
/// `corpus_no_bare_scalar` guard reads as a bare annotation. Their named
/// tests keep pinning that rendering.
#[test]
fn hover_markdown_of_every_existing_symbol_class_is_pinned() {
    let param_keyword_md = format!(
        "**param** \u{2014} {}",
        keyword_description("param").expect("`param` has a keyword description")
    );
    let rows: [(&str, &str, Position, &str); 13] = [
        (
            "member (hover_on_documented_param_shows_doc)",
            "structure Bracket {\n    /// The fill ratio.\n    param ratio: Real = 0.5\n}",
            Position::new(2, 10),
            "```reify\nparam ratio: Real = 0.5\n```\n\nThe fill ratio.",
        ),
        (
            "member with undef cause (hover_on_undef_param_appends_cause_set)",
            "structure S {\n    param outer_d: Real\n}",
            Position::new(1, 10),
            "```reify\nparam outer_d: Real\n```\n\nundef because: outer_d unbound",
        ),
        (
            "match-arm cluster (hover_on_match_arm_cluster_member_shows_union_type)",
            "enum HeadType { Hex, Socket }\nstructure HexHead { }\nstructure SocketHead { }\nstructure Bolt {\n    param head_type : HeadType = HeadType.Hex\n    match head_type { Hex => sub head : HexHead, Socket => sub head : SocketHead }\n}",
            Position::new(5, 33),
            "```reify\nsub head: Union<HexHead | SocketHead>\n```\n\nmatch-arm cluster",
        ),
        (
            "structure (hover_on_documented_structure_shows_doc)",
            "/// A mounting bracket.\nstructure Bracket {\n    param width: Length = 80mm\n}",
            Position::new(1, 12),
            "```reify\nstructure Bracket\n```\n\n1 params, 0 lets, 0 constraints\n\nA mounting bracket.",
        ),
        (
            "occurrence (hover_on_documented_occurrence_shows_doc)",
            "/// A joint process.\noccurrence def Joint {\n    param diameter: Length = 10mm\n}",
            Position::new(1, 16),
            "```reify\noccurrence Joint\n```\n\n1 params, 0 lets, 0 constraints\n\nA joint process.",
        ),
        (
            "fn (hover_on_fn_name_shows_signature_and_doc)",
            "/// Compute area.\nfn area(w: Length, h: Length) -> Length { w * h }",
            Position::new(1, 4),
            "```reify\nfn area(w: Length, h: Length) -> Length\n```\n\nCompute area.",
        ),
        (
            "trait (hover_on_trait_name_shows_doc)",
            "/// Rigid body trait.\ntrait Rigid {\n    param mass: Length\n}",
            Position::new(1, 7),
            "```reify\ntrait Rigid\n```\n\nRigid body trait.",
        ),
        (
            "enum (hover_on_enum_name_shows_doc)",
            "/// Flow direction.\nenum Direction { In, Out }",
            Position::new(1, 6),
            "```reify\nenum Direction\n```\n\n2 variants\n\nFlow direction.",
        ),
        (
            "type alias with resolves-to (hover_on_resolvable_alias_appends_resolved_type)",
            "type Speed = Length / Time\n",
            Position::new(0, 6),
            "```reify\ntype Speed = Length / Time\n```\n\nresolves to `Scalar[m\u{b7}s^-1]`",
        ),
        (
            "documented type alias (hover_on_documented_type_alias_appends_doc)",
            "/// Speed of travel.\ntype Speed = Length / Time\n",
            Position::new(1, 6),
            "```reify\ntype Speed = Length / Time\n```\n\nresolves to `Scalar[m\u{b7}s^-1]`\n\nSpeed of travel.",
        ),
        (
            "unit with SI line (hover_on_unit_with_conversion_shows_factor)",
            "unit hoopm : Length = 0.001\n",
            Position::new(0, 6),
            "```reify\nunit hoopm : Length\n```\n\nSI: \u{d7}0.001",
        ),
        (
            "relation builtin (hover_on_offset_relation_shows_delta_dof_contract)",
            "structure S {\n    param pa: Plane\n    param pb: Plane\n    let r = offset(pa, pb, 5mm)\n}",
            Position::new(3, 14),
            "```reify\noffset(Plane,Plane,Length) -> Relation removes 3\n```",
        ),
        (
            "keyword (hover_on_keyword_param_shows_description)",
            reify_test_support::bracket_source(),
            Position::new(1, 6),
            param_keyword_md.as_str(),
        ),
    ];
    for (label, source, position, expected) in rows {
        assert_eq!(
            hover_markdown(source, position).as_deref(),
            Some(expected),
            "hover markdown for the {label} row"
        );
    }
}

// --- task #8773: hover on every named declaration kind ---

/// The position of the middle byte of the `name` token starting at
/// `name_offset`. The midpoint rather than `name_offset + 1`, so a
/// one-character name such as `structure S` still resolves.
fn name_midpoint(source: &str, name_offset: usize, name: &str) -> Position {
    offset_to_position(source, (name_offset + name.len() / 2) as u32)
}

/// Every named declaration kind renders a hover on its name, headed by a
/// signature block that names it. A new `NAMED_DECL_SNIPPETS` row with no
/// hover reds here.
#[test]
fn hover_renders_every_named_decl_snippet() {
    for (source, name) in NAMED_DECL_SNIPPETS {
        let name_offset = source
            .find(name)
            .unwrap_or_else(|| panic!("snippet must contain {name:?}: {source}"));
        let md = hover_markdown(source, name_midpoint(source, name_offset, name))
            .unwrap_or_else(|| panic!("hover on {name:?} returned None for: {source}"));
        let header = md
            .strip_prefix("```reify\n")
            .and_then(|rest| rest.lines().next())
            .unwrap_or_else(|| {
                panic!("hover on {name:?} must open with a reify signature block, got {md:?}")
            });
        assert!(
            header.contains(name),
            "the signature line {header:?} must name {name:?} for: {source}"
        );
    }
}

/// PRD S27 B1: hover renders the field def, purpose, constraint def and joint
/// declared in the tooling-front-end hover fixture.
#[test]
fn hover_on_each_kind_in_the_hover_decl_kinds_fixture() {
    const HOVER_DECL_KINDS: &str =
        include_str!("../../../../tests/prd-gate/fixtures/tooling_fe_hover_decl_kinds.ri");
    let uri = Url::parse("file:///tooling_fe_hover_decl_kinds.ri").unwrap();
    let rows = [
        (
            "field def ",
            "heat",
            "```reify\nfield def heat : Real -> Real\n```",
        ),
        (
            "purpose ",
            "lightweight",
            "```reify\npurpose lightweight(subject: Structure)\n```",
        ),
        (
            "constraint def ",
            "Positive",
            "```reify\nconstraint def Positive\n```\n\n1 params, 1 predicates",
        ),
        (
            "joint ",
            "pin_joint",
            "```reify\njoint pin_joint(c: Point3<Length>, d: Point3<Length>) with orientation: Orientation\n```",
        ),
    ];
    for (keyword, name, expected) in rows {
        let name_offset = HOVER_DECL_KINDS
            .find(&format!("{keyword}{name}"))
            .unwrap_or_else(|| panic!("the fixture must declare `{keyword}{name}`"))
            + keyword.len();
        let position = name_midpoint(HOVER_DECL_KINDS, name_offset, name);
        assert_eq!(
            hover_markdown_at(HOVER_DECL_KINDS, &uri, position).as_deref(),
            Some(expected),
            "hover on {name:?} in the fixture"
        );
    }
}

/// A joint's doc comment is appended below its signature, as the fn arm does.
#[test]
fn hover_on_documented_joint_appends_doc() {
    let source = "/// A ball joint.\njoint ball(c: Point, d: Point) with orientation: Orientation = coincident(c, d)";
    let name_offset = source.find("joint ball").unwrap() + "joint ".len();
    assert_eq!(
        hover_markdown(source, name_midpoint(source, name_offset, "ball")).as_deref(),
        Some(
            "```reify\njoint ball(c: Point, d: Point) with orientation: Orientation\n```\n\nA ball joint."
        )
    );
}

/// A joint with more than one DOF field renders them as a braced record.
#[test]
fn hover_on_record_form_joint_renders_braced_dof_list() {
    let source =
        "joint cylindrical(a: Axis, b: Axis) with { angle: Angle, travel: Length } = coaxial(a, b)";
    let name_offset = source.find("cylindrical").unwrap();
    assert_eq!(
        hover_markdown(source, name_midpoint(source, name_offset, "cylindrical")).as_deref(),
        Some(
            "```reify\njoint cylindrical(a: Axis, b: Axis) with { angle: Angle, travel: Length }\n```"
        )
    );
}

/// The signatures of the new kinds place their type parameters between the
/// name and the `(`, and list every param. Each source is lifted from a
/// passing parser or compiler test.
#[test]
fn hover_on_generic_and_multi_param_decls_renders_full_signature() {
    let rows = [
        (
            "/// A revolute joint.\npub joint revolve<T>(a: Axis) with x: Angle = coaxial(a, a)",
            "joint ",
            "revolve",
            "```reify\njoint revolve<T>(a: Axis) with x: Angle\n```\n\nA revolute joint.",
        ),
        (
            "constraint def Aligned<T> {\n    param t: T\n    param w: Length\n    w > 0\n}",
            "constraint def ",
            "Aligned",
            "```reify\nconstraint def Aligned<T>\n```\n\n2 params, 1 predicates",
        ),
        (
            "purpose fits_within(part : Structure, envelope : Structure) {\n    constraint part.length < envelope.length\n}",
            "purpose ",
            "fits_within",
            "```reify\npurpose fits_within(part: Structure, envelope: Structure)\n```",
        ),
    ];
    for (source, keyword, name, expected) in rows {
        let name_offset = source
            .find(&format!("{keyword}{name}"))
            .unwrap_or_else(|| panic!("the source must declare `{keyword}{name}`: {source}"))
            + keyword.len();
        assert_eq!(
            hover_markdown(source, name_midpoint(source, name_offset, name)).as_deref(),
            Some(expected),
            "hover on {name:?}"
        );
    }
}

// --- task #9325: hover dispatches on the cursor target ---

/// The hover markdown at the start of the `nth` occurrence of `word`.
fn hover_on_occurrence(source: &str, word: &str, nth: usize) -> Option<String> {
    let sites = occurrences(source, word);
    let site = *sites
        .get(nth)
        .unwrap_or_else(|| panic!("{word:?} occurs {} times in {source:?}", sites.len()));
    hover_markdown(source, offset_to_position(source, site as u32))
}

#[test]
fn hover_on_a_fn_param_use_renders_the_param_not_a_same_named_fn() {
    // #7607 case 1: inside `f`, `area` is f's parameter.
    let source = "fn f(area: Length) -> Length { area }\nfn area(x: Length) -> Length { x }";
    let md = hover_on_occurrence(source, "area", 1).expect("hover on f's body `area`");
    assert!(
        md.contains("area: Length"),
        "should render the parameter, got: {md}"
    );
    assert!(
        !md.contains("fn area("),
        "must not render the shadowed top-level fn, got: {md}"
    );
}

#[test]
fn hover_on_a_declaration_name_inside_a_comment_returns_none() {
    let source = "structure Bracket {\n    param d : Length = 1mm // mentions Bracket here\n}";
    assert_eq!(hover_on_occurrence(source, "Bracket", 1), None);
}

#[test]
fn hover_on_a_fn_call_use_renders_the_fn_signature() {
    let source = "fn area(x: Length) -> Length { x }\nstructure S {\n    let v = area(2mm)\n}";
    let md = hover_on_occurrence(source, "area", 1).expect("hover on the callee");
    assert!(
        md.contains("fn area(x: Length) -> Length"),
        "a module-level call renders the fn, got: {md}"
    );
}

#[test]
fn hover_on_a_member_shadowed_by_a_later_let_renders_the_let() {
    let source = "structure S {\n    param x : Length = 1mm\n    let x = 2mm\n    let y = x\n}";
    let md = hover_on_occurrence(source, "x", 2).expect("hover on the use of `x`");
    assert!(
        md.contains("let x"),
        "the use resolves to the later let, got: {md}"
    );
    assert!(
        !md.contains("param x"),
        "must not render the shadowed param, got: {md}"
    );
}

#[test]
fn hover_on_a_structure_name_in_a_statement_the_parse_lost_renders_the_structure() {
    let source = "\
structure Bracket {
    param w : Length = 1mm
}
structure S {
    param d : Length = 2mm
    sub b = Bracket
    let v = d
}";
    let lost = occurrences(source, "Bracket")[1];
    assert_parse_error_spans(&crate::document_parse::parse_document(source, &test_uri()), lost);
    let md = hover_markdown(source, offset_to_position(source, lost as u32))
        .expect("hover on a structure name in lost text renders the structure");
    assert!(
        md.contains("structure Bracket"),
        "should render the structure, got: {md}"
    );
    assert!(
        md.contains("1 params"),
        "should render the structure's counts, got: {md}"
    );
}
