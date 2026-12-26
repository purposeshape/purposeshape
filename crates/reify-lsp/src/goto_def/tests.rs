use super::*;
use crate::cursor::parse_error_fixtures::assert_parse_error_spans;
use crate::cursor::{CursorTarget, resolve_cursor};
use crate::decl_oracle::name_token_span;
use crate::test_fixtures::test_uri;
use reify_ast::find_named_member_span;
use tower_lsp::lsp_types::Url;

/// Test helper: return the UTF-16 code unit count of the Nth line of `source`.
///
/// LSP `Position.character` is defined in UTF-16 code units
/// (`PositionEncodingKind::UTF16`), matching the convention already used in
/// `convert.rs` (`offset_to_position` / `position_to_offset`).
///
/// Every declaration in these tests is single-line with `range.end`
/// pinned to the end of that line. Computing the expected end from
/// the source keeps assertions self-consistent if the declaration
/// text ever changes (e.g. renaming a param or widening a literal),
/// avoiding manual recompute of hard-coded character offsets.
fn line_end_char(source: &str, line: u32) -> u32 {
    source
        .lines()
        .nth(line as usize)
        .expect("line index out of range in test source")
        .encode_utf16()
        .count() as u32
}

#[test]
fn line_end_char_returns_utf16_units() {
    // Supplementary-plane emoji U+1F600 is 1 `char` but 2 UTF-16 code units.
    // "abc\u{1F600}" → 3 ASCII chars + 1 emoji = 4 chars but 5 UTF-16 code units.
    // LSP Position.character is defined in UTF-16 code units (PositionEncodingKind::UTF16),
    // so line_end_char must return 5, not 4.
    let source = "abc\u{1F600}";
    assert_eq!(
        line_end_char(source, 0),
        5,
        "line_end_char must return UTF-16 code unit count, not char count"
    );
}

// --- step-7: go-to-definition tests ---

#[test]
fn goto_def_thickness_in_constraint_returns_param_location() {
    let source = reify_test_support::bracket_source();
    // 'thickness' in 'constraint thickness > 2mm' is on line 9
    let position = Position::new(9, 15);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for thickness ref should return location");
    assert_eq!(loc.uri, test_uri());
    // Should point to the param declaration:
    // "    param thickness: Length = 5mm" (line 3)
    assert_eq!(loc.range.start.line, 3);
    assert_eq!(
        loc.range.start.character, 4,
        "param keyword starts after 4-space indent"
    );
    assert_eq!(loc.range.end.line, 3, "declaration should be single-line");
    assert_eq!(
        loc.range.end.character,
        line_end_char(source, 3),
        "end should cover full 'param thickness: Length = 5mm'"
    );
}

#[test]
fn goto_def_width_in_constraint_expr_returns_param_location() {
    let source = reify_test_support::bracket_source();
    // 'width' in 'constraint thickness < width / 4' is on line 10
    // "    constraint thickness < width / 4"
    //                            ^-- char 30
    let position = Position::new(10, 30);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for width ref should return location");
    assert_eq!(loc.uri, test_uri());
    // Should point to param width on line 1:
    // "    param width: Length = 80mm"
    assert_eq!(loc.range.start.line, 1);
    assert_eq!(
        loc.range.start.character, 4,
        "param keyword starts after 4-space indent"
    );
    assert_eq!(loc.range.end.line, 1, "declaration should be single-line");
    assert_eq!(
        loc.range.end.character,
        line_end_char(source, 1),
        "end should cover full 'param width: Length = 80mm'"
    );
}

#[test]
fn goto_def_volume_returns_let_location() {
    let source = reify_test_support::bracket_source();
    // 'volume' in "let volume = ..." on line 7
    let position = Position::new(7, 8);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for volume should return location");
    assert_eq!(loc.uri, test_uri());
    // Should point to itself (the let declaration) on line 7:
    // "    let volume = width * height * thickness"
    assert_eq!(loc.range.start.line, 7);
    assert_eq!(
        loc.range.start.character, 4,
        "let keyword starts after 4-space indent"
    );
    assert_eq!(loc.range.end.line, 7, "declaration should be single-line");
    assert_eq!(
        loc.range.end.character,
        line_end_char(source, 7),
        "end should cover full 'let volume = width * height * thickness'"
    );
}

#[test]
fn goto_def_occurrence_param_returns_location() {
    let source = "occurrence def Joint {\n    param diameter: Length = 10mm\n    constraint diameter > 5mm\n}";
    // 'diameter' in the constraint is on line 2, col 15
    let position = Position::new(2, 15);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for diameter ref in occurrence should return location");
    assert_eq!(loc.uri, test_uri());
    // Should point to param declaration on line 1:
    // "    param diameter: Length = 10mm"
    assert_eq!(loc.range.start.line, 1);
    assert_eq!(
        loc.range.start.character, 4,
        "param keyword starts after 4-space indent"
    );
    assert_eq!(loc.range.end.line, 1, "declaration should be single-line");
    assert_eq!(
        loc.range.end.character,
        line_end_char(source, 1),
        "end should cover full 'param diameter: Length = 10mm'"
    );
}

#[test]
fn goto_def_occurrence_let_returns_location() {
    let source = "occurrence def Joint {\n    param diameter: Length = 10mm\n    let radius = diameter / 2\n}";
    // 'radius' on line 2, col 8
    let position = Position::new(2, 8);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for let member in occurrence should return location");
    assert_eq!(loc.uri, test_uri());
    // Should point to let declaration on line 2:
    // "    let radius = diameter / 2"
    assert_eq!(loc.range.start.line, 2);
    assert_eq!(
        loc.range.start.character, 4,
        "let keyword starts after 4-space indent"
    );
    assert_eq!(loc.range.end.line, 2, "declaration should be single-line");
    assert_eq!(
        loc.range.end.character,
        line_end_char(source, 2),
        "end should cover full 'let radius = diameter / 2'"
    );
}

#[test]
fn goto_def_keyword_returns_none() {
    let source = reify_test_support::bracket_source();
    // 'param' keyword on line 1
    let position = Position::new(1, 6);
    assert!(
        compute_goto_definition(source, &test_uri(), position).is_none(),
        "goto-def on keyword should return None"
    );
}

#[test]
fn goto_def_structure_name_resolves_to_its_own_name_token() {
    // Task 6388: goto-def on a top-level declaration NAME used to return
    // None — a deliberate non-goal, now lifted. Standard LSP behaviour is
    // that goto-def on a definition returns that definition, and the
    // cross-file path (decl_name_span_in) has always returned the
    // NAME TOKEN for the very same symbol; this closes that asymmetry.
    let source = reify_test_support::bracket_source();
    // 'Bracket' on line 0: "structure def Bracket {"
    let position = Position::new(0, 16);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def on a structure name should resolve to its own name token");
    assert_eq!(loc.uri, test_uri());

    // Derive the expected columns from the fixture rather than hard-coding
    // 14/21, so the assertion survives a fixture edit.
    let name_start = source.find("Bracket").expect("fixture declares Bracket");
    assert_eq!(loc.range.start.line, 0);
    assert_eq!(loc.range.start.character, name_start as u32);
    assert_eq!(loc.range.end.line, 0);
    assert_eq!(
        loc.range.end.character,
        (name_start + "Bracket".len()) as u32
    );
}

// --- guarded group go-to-definition tests ---

#[test]
fn goto_def_param_inside_where_block() {
    // Source with guarded_x declared inside a where block,
    // referenced by let ref_x = guarded_x on line 5.
    let source = "structure S {\n    param cond : Bool = true\n    where cond {\n        param guarded_x : Length = 5mm\n    }\n    let ref_x = guarded_x\n}";
    // Line 5: "    let ref_x = guarded_x"
    //                          ^-- char 16 = start of 'guarded_x' reference
    let position = Position::new(5, 16);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for guarded_x ref should return location");
    assert_eq!(loc.uri, test_uri());
    // Should point to the param declaration on line 3:
    // "        param guarded_x : Length = 5mm"
    assert_eq!(loc.range.start.line, 3);
    assert_eq!(
        loc.range.start.character, 8,
        "param keyword starts after 8-space indent"
    );
    // Assert range.end covers the full declaration line.
    assert_eq!(loc.range.end.line, 3, "declaration should be single-line");
    assert_eq!(
        loc.range.end.character,
        line_end_char(source, 3),
        "end should cover full 'param guarded_x : Length = 5mm'"
    );
}

#[test]
fn goto_def_let_inside_else_block() {
    // Source with fallback declared inside an else block,
    // referenced by let use_fb = fallback on line 7.
    let source = "structure S {\n    param cond : Bool = true\n    where cond {\n        param a : Length = 1mm\n    } else {\n        let fallback = 10\n    }\n    let use_fb = fallback\n}";
    // Line 7: "    let use_fb = fallback"
    //                           ^-- char 17 = start of 'fallback' reference
    let position = Position::new(7, 17);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for fallback ref should return location");
    assert_eq!(loc.uri, test_uri());
    // Should point to the let declaration on line 5:
    // "        let fallback = 10"
    assert_eq!(loc.range.start.line, 5);
    assert_eq!(
        loc.range.start.character, 8,
        "let keyword starts after 8-space indent"
    );
    // Assert range.end covers the full declaration line.
    assert_eq!(loc.range.end.line, 5, "declaration should be single-line");
    assert_eq!(
        loc.range.end.character,
        line_end_char(source, 5),
        "end should cover full 'let fallback = 10'"
    );
}

// --- enclosing-declaration scoping tests ---

#[test]
fn goto_def_cursor_in_second_decl_scopes_to_enclosing() {
    // Two structures with identically-named param x.
    // Cursor on 'x' in B's `let y = x` should jump to B's param x, not A's.
    let source = "structure A {\n    param x: Length = 5mm\n}\nstructure B {\n    param x: Bool = true\n    let y = x\n}";
    // Line 5: "    let y = x"
    //                      ^ col 12 = 'x' reference
    let position = Position::new(5, 12);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for x in B should return location");
    assert_eq!(loc.uri, test_uri());
    // Should point to B's param x on line 4, NOT A's on line 1:
    // "    param x: Bool = true"
    assert_eq!(
        loc.range.start.line, 4,
        "expected B's param x (line 4), got line {}",
        loc.range.start.line
    );
    assert_eq!(
        loc.range.start.character, 4,
        "param keyword starts after 4-space indent"
    );
    assert_eq!(loc.range.end.line, 4, "declaration should be single-line");
    assert_eq!(
        loc.range.end.character,
        line_end_char(source, 4),
        "end should cover full 'param x: Bool = true'"
    );
}

#[test]
fn goto_def_cursor_in_occurrence_scopes_to_enclosing() {
    // Structure A and occurrence B both have param diameter.
    // Cursor on 'diameter' in B's constraint should jump to B's param, not A's.
    let source = "structure A {\n    param diameter: Length = 10mm\n}\noccurrence def B {\n    param diameter: Length = 20mm\n    constraint diameter > 5mm\n}";
    // Line 5: "    constraint diameter > 5mm"
    //                        ^ col 15 = 'diameter' reference
    let position = Position::new(5, 15);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for diameter in B should return location");
    assert_eq!(loc.uri, test_uri());
    // Should point to B's param diameter on line 4, NOT A's on line 1:
    // "    param diameter: Length = 20mm"
    assert_eq!(
        loc.range.start.line, 4,
        "expected B's param diameter (line 4), got line {}",
        loc.range.start.line
    );
    assert_eq!(
        loc.range.start.character, 4,
        "param keyword starts after 4-space indent"
    );
    assert_eq!(loc.range.end.line, 4, "declaration should be single-line");
    assert_eq!(
        loc.range.end.character,
        line_end_char(source, 4),
        "end should cover full 'param diameter: Length = 20mm'"
    );
}

#[test]
fn goto_def_existing_single_decl_unchanged() {
    // Verify that all existing single-declaration goto_def behavior still
    // works after the enclosing-declaration scoping refactoring.
    let source = reify_test_support::bracket_source();
    // Test 1: thickness ref in constraint → param declaration
    let loc = compute_goto_definition(source, &test_uri(), Position::new(9, 15))
        .expect("thickness ref should resolve");
    assert_eq!(loc.range.start.line, 3);
    // Test 2: width ref in constraint expr → param declaration
    let loc = compute_goto_definition(source, &test_uri(), Position::new(10, 30))
        .expect("width ref should resolve");
    assert_eq!(loc.range.start.line, 1);
    // Test 3: volume let → itself
    let loc = compute_goto_definition(source, &test_uri(), Position::new(7, 8))
        .expect("volume should resolve");
    assert_eq!(loc.range.start.line, 7);
}

#[test]
fn goto_def_cursor_in_first_decl_still_finds_own_member() {
    // When cursor is inside the first declaration, scoped search should
    // still find members (not accidentally skip them).
    let source = "structure A {\n    param x: Length = 5mm\n    let y = x\n}\nstructure B {\n    param x: Bool = true\n}";
    // Line 2: "    let y = x"
    //                      ^ col 12 = 'x' reference inside A
    let position = Position::new(2, 12);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for x in A should return location");
    // Should point to A's param x on line 1
    assert_eq!(
        loc.range.start.line, 1,
        "expected A's param x (line 1), got line {}",
        loc.range.start.line
    );
}

#[test]
fn goto_def_does_not_resolve_a_name_only_another_entity_declares() {
    // Cursor on 'y' in A's `let z = y`; only B declares a `y`. A member of
    // another entity is not in scope here: cross-entity member references are
    // not valid Reify, which hover already pins in
    // `hover_no_fallback_to_other_structure_member`. The flat all-scopes
    // member lookup that used to jump to B's param is gone, so goto-def
    // resolves nothing rather than an unrelated declaration.
    let source = "structure A {\n    param x: Length = 5mm\n    let z = y\n}\nstructure B {\n    param y: Length = 20mm\n}";
    // Line 2: "    let z = y"
    //                      ^ col 12 = 'y' reference inside A's span
    let position = Position::new(2, 12);
    assert_eq!(
        compute_goto_definition(source, &test_uri(), position),
        None,
        "a name only another entity declares must not resolve across entities"
    );
}

#[test]
fn goto_def_outside_declarations_does_not_resolve_an_entity_member() {
    // Standalone 'x' between two declarations, outside both spans. No binding
    // is in scope there, and A's `param x` is a member of A, visible only
    // inside A's body; the all-scopes member fallback that used to jump to it
    // is gone.
    let source = "structure A {\n    param x: Length = 5mm\n}\nx\nstructure B {\n    param y: Length = 20mm\n}";
    // Line 3: "x" — standalone word between declarations
    //          ^ col 0
    let position = Position::new(3, 0);
    assert_eq!(
        compute_goto_definition(source, &test_uri(), position),
        None,
        "an entity member is not visible outside its entity"
    );
}

#[test]
fn goto_def_declaration_name_resolves_to_itself() {
    // Task 6388: this source/position pair used to be asserted as None by a
    // test misleadingly named `goto_def_unknown_word_returns_none` — 'Foo'
    // is not an unknown word, it is the structure's own name. It now
    // resolves to its own name token.
    let source = "structure Foo {\n  param x: Length = 5mm\n}";
    let position = Position::new(0, 12); // on 'Foo'
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def on a declaration name should resolve to itself");
    assert_eq!(loc.uri, test_uri());
    let name_start = source.find("Foo").expect("source declares Foo");
    assert_eq!(loc.range.start.line, 0);
    assert_eq!(loc.range.start.character, name_start as u32);
    assert_eq!(loc.range.end.line, 0);
    assert_eq!(loc.range.end.character, (name_start + "Foo".len()) as u32);
}

#[test]
fn goto_def_unknown_word_returns_none() {
    // The genuine no-match contract (task 6388 keeps this covered, with an
    // honest fixture): a word naming neither a member nor a top-level
    // declaration still returns None.
    let source = "structure Foo {\n    let y = nowhere\n}";
    let unknown = source.find("nowhere").expect("source mentions nowhere");
    let position = crate::convert::offset_to_position(source, unknown as u32 + 1);
    assert!(
        compute_goto_definition(source, &test_uri(), position).is_none(),
        "goto-def on a word matching no member and no declaration should return None"
    );
}

// --- task 6388: uniform same-file declaration-name resolution ---

/// The snippet table and `occurrences` are SHARED, not mirrored — see
/// `crate::test_fixtures`.
use crate::test_fixtures::{NAMED_DECL_SNIPPETS, occurrences};

/// Convert an LSP range back to the `[start, end)` byte range it covers.
fn range_to_byte_range(source: &str, range: Range) -> (usize, usize) {
    (
        position_to_offset(source, range.start),
        position_to_offset(source, range.end),
    )
}

#[test]
fn goto_def_cursor_on_declaration_name_resolves_for_every_kind() {
    for (source, name) in NAMED_DECL_SNIPPETS {
        let name_offset = source
            .find(name)
            .unwrap_or_else(|| panic!("snippet must contain {name:?}: {source}"));
        // A byte INSIDE the name token, so the cursor reads it as the name.
        // The midpoint rather than `name_offset + 1`: the latter overshoots
        // a ONE-character name (e.g. `structure S`, where the token is
        // `[10, 11)` and offset 11 is already the following space).
        let position =
            crate::convert::offset_to_position(source, (name_offset + name.len() / 2) as u32);

        let loc = compute_goto_definition(source, &test_uri(), position)
            .unwrap_or_else(|| panic!("goto-def on {name:?} returned None for: {source}"));
        assert_eq!(loc.uri, test_uri(), "uri mismatch for: {source}");

        let (lo, hi) = range_to_byte_range(source, loc.range);
        assert_eq!(
            &source[lo..hi],
            *name,
            "goto-def range {:?} sliced to {:?}, expected exactly {name:?} for: {source}",
            loc.range,
            &source[lo..hi]
        );
        assert_eq!(
            lo, name_offset,
            "goto-def should land on the DECLARATION's own name token for: {source}"
        );
    }
}

#[test]
fn goto_def_unnamed_declaration_kinds_return_none() {
    // The three `Declaration` variants that declare no name of their own.
    // Driven through the SINGLE-FILE entry point on purpose: the cross-file
    // Phase 0 would navigate an `import` to its target file, which is a
    // different contract.
    //
    // Each row's WORD is chosen to be exactly what a hypothetical name arm
    // for that variant would return, so the row actually fails if the arm is
    // ever flipped from None to Some. Pointing the import row at the module
    // PATH segment `parts`, or the module row at a single letter of a dotted
    // `a.b.c` path, would leave both rows green under such a change.
    let cases = [
        // The ENTITY name an `Import` binds — what an Import name arm would
        // yield. Correctly None today: `Import` declares no name of its own,
        // there is no local `Hole` declaration, and no member named `Hole`.
        ("import parts.Hole", "Hole"),
        // Single-segment `module a` (the shape every `examples/*.ri` uses),
        // so the word under the cursor IS the whole module path.
        ("module a", "a"),
        ("default Material = steel", "Material"),
    ];
    for (source, word) in cases {
        let offset = source
            .find(word)
            .unwrap_or_else(|| panic!("snippet must contain {word:?}: {source}"));
        // Midpoint, not `offset + 1`: the latter overshoots a ONE-character
        // word such as `module a`, landing past the end of the source, where
        // the cursor reads no word and the assertion goes vacuous.
        let position = crate::convert::offset_to_position(source, (offset + word.len() / 2) as u32);
        assert!(
            compute_goto_definition(source, &test_uri(), position).is_none(),
            "unnamed declaration kind should not resolve {word:?} for: {source}"
        );
    }
}

/// Parse a test fixture the same way the goto-def entry point does, and
/// assert it parses clean — a fixture that silently fails to parse would
/// make an ordering pin below pass without exercising the conflict it
/// claims to set up.
fn parse_clean(source: &str) -> reify_ast::ParsedModule {
    let parsed = reify_compiler::parse_with_stdlib(source, ModulePath::single("test"));
    assert!(
        parsed.errors.is_empty(),
        "fixture must parse clean, got {:?} for: {source}",
        parsed.errors
    );
    parsed
}

#[test]
fn goto_def_cursor_on_declaration_name_beats_same_named_member() {
    // ORDERING PIN: a declaration's own name token is classified before any
    // binding.
    //
    // `Bar` holds a member pathologically named `Foo` — the same name as the
    // structure declared above it. With the cursor on `structure Foo`'s own
    // name token, the cursor is the declaration's name; resolving the word as
    // a value name first could find `param Foo` inside `Bar` and jump THERE
    // instead, and this test is what makes that reordering red.
    let source = "structure Foo {\n    param x : Length = 5mm\n}\nstructure Bar {\n    param Foo : Length = 1mm\n}";
    let parsed = parse_clean(source);

    // Fixture guard: the shadowing member must really exist, or the pin is
    // vacuous.
    let bar = parsed
        .declarations
        .iter()
        .find_map(|d| match d {
            reify_ast::Declaration::Structure(s) if s.name == "Bar" => Some(s),
            _ => None,
        })
        .expect("fixture declares structure Bar");
    let shadow = find_named_member_span(&bar.members, "Foo")
        .expect("fixture: Bar must hold a member named Foo for this pin to bite");

    let decl_name = source.find("Foo").expect("source declares Foo");
    let position = crate::convert::offset_to_position(source, decl_name as u32 + 1);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("cursor on a declaration's own name token must resolve");

    let (lo, hi) = range_to_byte_range(source, loc.range);
    assert_eq!(
        &source[lo..hi],
        "Foo",
        "expected the declaration name token"
    );
    assert_eq!(
        lo, decl_name,
        "must land on `structure Foo`'s own name token, not on the same-named \
             member at offset {}",
        shadow.span.start
    );
}

#[test]
fn goto_def_member_use_wins_over_same_named_top_level_declaration() {
    // ORDERING PIN: a local binding captures a use before any module-level
    // name can.
    //
    // A top-level `fn width` shares its name with `S`'s `param width`. A use
    // of the member must resolve to the MEMBER statement span, never to the
    // fn's name token.
    let source = "fn width(x: Length) -> Length { x }\nstructure S {\n    param width : Length = 5mm\n    let v = width\n}";
    let parsed = parse_clean(source);

    // Fixture guard: the conflicting top-level declaration must really exist.
    assert!(
        parsed.declarations.iter().any(|d| matches!(
            d,
            reify_ast::Declaration::Function(f) if f.name == "width"
        )),
        "fixture must declare a top-level `fn width` for this pin to bite"
    );

    let fn_name = source.find("width").expect("fixture declares fn width");
    let member = source
        .find("param width")
        .expect("fixture declares the member");
    let use_site = source.find("let v = width").expect("fixture holds a use") + "let v = ".len();
    let position = crate::convert::offset_to_position(source, use_site as u32 + 1);

    let loc =
        compute_goto_definition(source, &test_uri(), position).expect("a member use must resolve");
    let (lo, hi) = range_to_byte_range(source, loc.range);
    assert_eq!(
        lo,
        member,
        "a member use must resolve to the MEMBER statement (offset {member}), \
             not to the same-named `fn width` name token (offset {fn_name}); got {:?}",
        &source[lo..hi]
    );
    assert!(
        source[lo..hi].starts_with("param width"),
        "expected the member statement span, got {:?}",
        &source[lo..hi]
    );
}

#[test]
fn goto_def_on_a_purpose_nested_member_use_lands_on_its_param() {
    use crate::test_fixtures::{PURPOSE_NESTED_MEMBERS, purpose_nested_members_uri};
    let source = PURPOSE_NESTED_MEMBERS;
    let uri = purpose_nested_members_uri();
    let depth_use = source.find("depth * 2").unwrap();
    let position = crate::convert::offset_to_position(source, depth_use as u32 + 1);
    let loc = compute_goto_definition(source, &uri, position)
        .expect("the `depth` use inside a purpose-nested structure resolves");
    assert_eq!(loc.uri, uri);
    let param_depth = source.find("param depth").unwrap();
    assert_eq!(
        loc.range.start,
        crate::convert::offset_to_position(source, param_depth as u32),
        "lands on the `param depth` statement"
    );
}

#[test]
fn goto_def_resolves_a_purpose_nested_structure_file_wide() {
    // THE VISIBILITY QUESTION, ANSWERED (#6534). A `structure def` written
    // directly inside a `purpose` body lands in `PurposeDef.structures`, not
    // in `ParsedModule.declarations`, so #6388's uniform declaration-name
    // resolution — which walks `declarations` — never reached it. This test
    // used to pin that miss as a boundary and record the visibility question
    // as unanswered. The compiler already answers it:
    //
    // - `pre_pass.rs`'s `Declaration::Purpose` arm registers every
    //   `p.structures` entry through `ctx.record_or_report_duplicate(&s.name,
    //   s.span, EntityNameKind::Template(EntityKind::Structure))`, so the
    //   name occupies the MODULE-LEVEL structure namespace and collides
    //   with a same-named top-level `structure`.
    // - `entities_phase.rs`'s matching arm compiles it into the same
    //   `ctx.templates` as a top-level structure. The only thing scoped to
    //   the purpose is AMBIENT-DEFAULT resolution, via `Some(p.name)`
    //   (DD6 innermost-wins). A fn uses it exactly like a top-level
    //   structure, under the same declared-above rule.
    //
    // A module-level name is file-wide navigable, so goto-def resolves it
    // from anywhere in the file — and navigation is read-only, where a
    // slightly generous jump costs precision, not correctness.
    let source = "purpose Exploration() {\n    \
                      structure def InPurpose {\n        \
                      param x : Length = 5mm\n    \
                      }\n\
                      }\n\
                      structure Host {\n    \
                      sub s = InPurpose()\n\
                      }";
    let parsed = parse_clean(source);

    // Fixture guard: the nested structure must really live in
    // `PurposeDef.structures` and NOT in `declarations`, or this test pins
    // the ordinary top-level path and asserts nothing about the descent.
    let nested_names: Vec<&str> = parsed
        .declarations
        .iter()
        .filter_map(|d| match d {
            reify_ast::Declaration::Purpose(p) => Some(p),
            _ => None,
        })
        .flat_map(|p| p.structures.iter().map(|s| s.name.as_str()))
        .collect();
    assert_eq!(
        nested_names,
        vec!["InPurpose"],
        "fixture must nest `InPurpose` inside the purpose body"
    );
    assert!(
        !parsed.declarations.iter().any(|d| matches!(
            d,
            reify_ast::Declaration::Structure(s) if s.name == "InPurpose"
        )),
        "fixture must NOT also declare `InPurpose` at top level"
    );

    let decl = source.find("InPurpose").expect("source declares InPurpose");
    let use_site = source.rfind("InPurpose").expect("source constructs it");
    assert_ne!(
        decl, use_site,
        "fixture needs a use site distinct from the declaration"
    );
    let name_token = (decl, decl + "InPurpose".len());

    for (label, cursor) in [
        ("the declaration token itself", decl),
        (
            "a `sub s = InPurpose()` construction site elsewhere in the file",
            use_site,
        ),
    ] {
        let loc = compute_goto_definition(
            source,
            &test_uri(),
            crate::convert::offset_to_position(source, cursor as u32 + 1),
        )
        .unwrap_or_else(|| panic!("goto-def from {label} must resolve a purpose-nested structure"));
        assert_eq!(
            range_to_byte_range(source, loc.range),
            name_token,
            "from {label}: must land on the NAME TOKEN, the same shape every \
                 other declaration kind returns"
        );
    }
}

#[test]
fn goto_def_unit_suffixed_literal_does_not_resolve_to_its_unit_declaration() {
    // BOUNDARY PIN. Its former sibling, the purpose-nested-structure pin,
    // was RETIRED by #6534 (that name turned out to be file-wide visible);
    // this one survives because its cause is the word scanner, not a scope.
    //
    // Task 6388's "uniform across declaration kinds" claim holds at
    // DECLARATION sites for all eleven named kinds, but a `unit` has no
    // reachable USE site, and that limit is worth pinning rather than
    // leaving as a silent hole in the use-site table above.
    //
    // The cause is the WORD-SCANNING layer, not the declaration scan: every
    // alphanumeric byte is an identifier byte, so a unit-suffixed literal
    // fuses with its number into the one word `5meter`, and the cursor
    // classifies a quantity literal as naming nothing. Widening
    // `decl_name_and_span` cannot reach this; splitting a unit suffix would.
    let source = "unit meter : Length\nstructure S {\n    param x : Length = 5meter\n}";
    let parsed = parse_clean(source);

    let suffix = source
        .rfind("meter")
        .expect("fixture uses a `5meter` literal");
    // Fixture guard: the cursor at the suffix resolves to nothing, so the
    // None below pins the documented boundary rather than an unrelated miss.
    assert!(
        matches!(resolve_cursor(&parsed, source, suffix), CursorTarget::None),
        "the unit suffix must resolve to no cursor target, or this pin no \
             longer describes why the use site is unreachable"
    );
    assert!(
        compute_goto_definition_with_parsed(
            &parsed,
            source,
            &test_uri(),
            crate::convert::offset_to_position(source, suffix as u32)
        )
        .is_none(),
        "a unit-suffixed literal is not a use site the word scanner can reach"
    );

    // CONTRAST: the same unit's own DECLARATION name is navigable, so this
    // is a use-site limit, not a missing kind.
    let decl = source.find("meter").expect("fixture declares `unit meter`");
    assert!(
        compute_goto_definition_with_parsed(
            &parsed,
            source,
            &test_uri(),
            crate::convert::offset_to_position(source, (decl + "meter".len() / 2) as u32)
        )
        .is_some(),
        "the unit DECLARATION name must still resolve to itself"
    );
}

#[test]
fn goto_def_resolves_by_binding_scope_and_ignores_comments_and_strings() {
    // Each row names a word that is also a top-level declaration's name. The
    // first two sit where a nearer binding shadows the declaration, so the
    // jump lands on that binding. The last two sit inside a comment and a
    // string literal: a word there is not a reference position, so goto-def
    // returns None rather than resolving it.
    //
    // `(source, word, use_index, expected target occurrence or None, what)`,
    // indexing `occurrences(source, word)`.
    let cases: &[(&str, &str, usize, Option<usize>, &str)] = &[
        (
            "fn f(area: Length) -> Length { area }\nfn area(x: Length) -> Length { x }",
            "area",
            1,
            Some(0),
            "a function parameter used in its own body lands on `f`'s parameter",
        ),
        (
            "fn zed(x: Length) -> Length { x }\n\
                 field def temp : Point3 -> Real { source = analytical { |zed| zed } }",
            "zed",
            2,
            Some(1),
            "a lambda parameter used in its own body lands on the `|zed|` binder",
        ),
        (
            "structure Bracket {\n    param x : Length = 5mm\n}\n// mentions Bracket here",
            "Bracket",
            1,
            None,
            "an identifier inside a line COMMENT is not a reference position",
        ),
        (
            "structure Foo {\n    param x : Length = 5mm\n}\n\
                 structure S {\n    param label : String = \"Foo\"\n}",
            "Foo",
            1,
            None,
            "an identifier inside a STRING LITERAL is not a reference position",
        ),
    ];

    for (source, word, use_index, target_index, what) in cases {
        let parsed = parse_clean(source);
        let offsets = occurrences(source, word);
        let use_offset = offsets[*use_index];

        // Fixture guard: the use site classifies as the row says, so each
        // row pins its own resolution rather than an unrelated miss.
        let target = resolve_cursor(&parsed, source, use_offset);
        match target_index {
            Some(_) => assert!(
                matches!(
                    target,
                    CursorTarget::ValueUse {
                        binding: crate::cursor::ValueBinding::Local(_),
                        ..
                    }
                ),
                "row {what:?}: the use site must be a local binding's use, got {target:?}"
            ),
            None => assert!(
                matches!(target, CursorTarget::Trivia),
                "row {what:?}: the use site must be trivia, got {target:?}"
            ),
        }

        let landed = compute_goto_definition_with_parsed(
            &parsed,
            source,
            &test_uri(),
            crate::convert::offset_to_position(source, use_offset as u32),
        )
        .map(|loc| range_to_byte_range(source, loc.range));
        let expected = target_index.map(|index| (offsets[index], offsets[index] + word.len()));
        assert_eq!(landed, expected, "row {what:?}: {source}");
    }
}

#[test]
fn goto_def_use_site_resolves_to_top_level_declaration_name_token() {
    // Task 6388's headline symptom: goto-def on a USE of a top-level
    // declaration (far from the declaration itself) must jump to that
    // declaration's name token. `(source, name, use_occurrence_index)` —
    // occurrence 0 is always the declaration, so the assertion is that the
    // jump LEFT the use site and LANDED on the definition.
    let rows: &[(&str, &str, usize)] = &[
        // structure construction — the `sub b = Bracket()` case.
        (
            "structure def Bracket {\n    param w : Length = 5mm\n}\nstructure Asm {\n    sub b = Bracket()\n}",
            "Bracket",
            1,
        ),
        // fn call.
        (
            "fn area(x: Length) -> Length { x }\nstructure S {\n    let v = area(2mm)\n}",
            "area",
            1,
        ),
        // type alias in a type-annotation position.
        (
            "type Pressure = Force\nstructure S {\n    param p : Pressure = 1.0\n}",
            "Pressure",
            1,
        ),
        // enum name in a type position (occurrence 2 is `Dir.In`).
        (
            "enum Dir { In, Out }\nstructure S {\n    param d : Dir = Dir.In\n}",
            "Dir",
            1,
        ),
        // trait name in a bound.
        (
            "trait Rigid { param mass : Mass }\nstructure S : Rigid {\n    param mass : Mass\n}",
            "Rigid",
            1,
        ),
        // occurrence construction — `sub o = Welding()`.
        (
            "occurrence def Welding {\n    param method : Length = 1mm\n}\nstructure Asm {\n    sub o = Welding()\n}",
            "Welding",
            1,
        ),
        // field name referenced from an expression.
        (
            "field def temp : Point3 -> Real { source = analytical { |p| p } }\nstructure S {\n    let v = temp\n}",
            "temp",
            1,
        ),
    ];

    for (source, name, use_index) in rows {
        let offsets = occurrences(source, name);
        assert!(
            offsets.len() > *use_index,
            "fixture must contain a use of {name:?} at occurrence {use_index}: {source}"
        );
        let decl_offset = offsets[0];
        let use_offset = offsets[*use_index];
        let position =
            crate::convert::offset_to_position(source, (use_offset + name.len() / 2) as u32);

        let loc = compute_goto_definition(source, &test_uri(), position).unwrap_or_else(|| {
            panic!("goto-def on the USE of {name:?} returned None for: {source}")
        });
        assert_eq!(loc.uri, test_uri(), "uri mismatch for {name:?}: {source}");

        let (lo, hi) = range_to_byte_range(source, loc.range);
        assert_eq!(
            &source[lo..hi],
            *name,
            "goto-def range sliced to {:?}, expected exactly {name:?} for: {source}",
            &source[lo..hi]
        );
        assert_eq!(
            lo, decl_offset,
            "goto-def on a use of {name:?} must land on the DECLARATION's name \
                 token (offset {decl_offset}), not on the use site (offset {use_offset}): {source}"
        );
    }
}

#[test]
fn goto_def_local_declaration_wins_over_same_named_import() {
    // Precedence pin: a LOCAL top-level declaration beats an import of the
    // same name. This is the one ordering decision task 6388 makes that a
    // later refactor could silently invert — the same-file declaration
    // lookup runs inside the single-file core, which the cross-file entry
    // point consults before it looks a name up through an import.
    let source = "import parts.Hole\nstructure Hole {\n    param d : Length = 1mm\n}\nstructure Asm {\n    sub h = Hole()\n}";
    let target_source = "structure Hole {\n    param diameter: Length = 10mm\n}";
    let target_uri = parts_uri();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (target_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Occurrence 0 = the import, 1 = the local declaration, 2 = the use.
    let offsets = occurrences(source, "Hole");
    assert_eq!(offsets.len(), 3, "fixture should mention Hole three times");
    let position = crate::convert::offset_to_position(source, offsets[2] as u32 + 1);

    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("goto-def on `sub h = Hole()` should resolve");
    assert_eq!(
        loc.uri,
        test_uri(),
        "must resolve to the LOCAL declaration, not the imported target"
    );
    let (lo, hi) = range_to_byte_range(source, loc.range);
    assert_eq!(&source[lo..hi], "Hole");
    assert_eq!(
        lo, offsets[1],
        "must land on the local `structure Hole` name token"
    );
}

#[test]
fn goto_def_enum_variant_does_not_resolve_to_a_same_named_entity_member() {
    // Enum variant 'x' shares its name with param x in structure S. A variant
    // name is not a use of S's member, and S's members are not visible inside
    // the enum; the all-scopes member fallback that used to jump there is
    // gone, so goto-def resolves nothing.
    let source = "enum Foo { x }\nstructure S {\n    param x: Length = 5mm\n}";
    // Line 0: "enum Foo { x }"
    //                     ^ col 11 = 'x' variant
    let position = Position::new(0, 11);
    assert_eq!(
        compute_goto_definition(source, &test_uri(), position),
        None,
        "an enum variant must not resolve to another entity's member"
    );
}

#[test]
fn goto_def_does_not_resolve_to_a_member_of_an_unrelated_trait() {
    // Cursor on 'mass' inside structure S, which declares no `mass` and does
    // not conform to Rigid. Rigid's `param mass` is not in S's scope, so the
    // all-scopes member fallback that used to jump to it resolved an
    // unrelated declaration; cross-entity member references are not valid
    // Reify (hover pins the same in `hover_no_fallback_to_other_structure_member`).
    let source =
        "trait Rigid {\n    param mass: Length = 5mm\n}\nstructure S {\n    let y = mass\n}";
    // Line 4: "    let y = mass"
    //                      ^ col 12 = 'mass' reference
    let position = Position::new(4, 12);
    assert_eq!(
        compute_goto_definition(source, &test_uri(), position),
        None,
        "a member of a trait S does not conform to is not in S's scope"
    );
}

#[test]
fn goto_def_on_a_trait_inherited_member_lands_on_the_trait_member() {
    // A conformer inherits a same-file trait's members (`reify eval` gives
    // S.y = 0.5 even beside a top-level `fn x`), so goto-def on the use lands
    // on the trait member's statement. The last row is the precedence
    // control: an own member of the conformer wins over the trait's.
    const DIRECT: &str =
        "trait T {\n    param x : Real = 0.5\n}\nstructure def S : T {\n    let y = x\n}";
    let beside_fn = format!("fn x(a: Real) -> Real {{ a }}\n{DIRECT}");
    let rows: [(&str, &str, &str, usize, &str); 6] = [
        ("direct", DIRECT, "let y = x", 8, "param x : Real = 0.5"),
        (
            "beside a same-named fn",
            &beside_fn,
            "let y = x",
            8,
            "param x : Real = 0.5",
        ),
        (
            "inherited let",
            "trait T {\n    let half = 0.5\n}\nstructure def S : T {\n    let y = half\n}",
            "let y = half",
            8,
            "let half = 0.5",
        ),
        (
            "occurrence conformer",
            "trait T {\n    param x : Real = 0.5\n}\noccurrence def O : T {\n    let v = x\n}",
            "let v = x",
            8,
            "param x : Real = 0.5",
        ),
        (
            "purpose-nested conformer",
            "trait T {\n    param x : Real = 0.5\n}\npurpose p(subject : Structure) {\n    structure def Probe : T {\n        let d = x * 2\n    }\n}",
            "let d = x * 2",
            8,
            "param x : Real = 0.5",
        ),
        (
            "own member wins",
            "trait T {\n    param x : Real = 0.5\n}\nstructure def S : T {\n    param x : Real = 2.0\n    let y = x\n}",
            "let y = x",
            8,
            "param x : Real = 2.0",
        ),
    ];
    for (label, source, marker, delta, statement) in rows {
        parse_clean(source);
        let use_site = source.find(marker).expect("fixture holds the use") + delta;
        let position = crate::convert::offset_to_position(source, use_site as u32);
        let landing = source.find(statement).expect("fixture holds the statement");
        let fn_token = source
            .starts_with("fn x")
            .then(|| source.find('x').unwrap());
        let got = compute_goto_definition(source, &test_uri(), position)
            .map(|loc| range_to_byte_range(source, loc.range));
        assert_eq!(
            got,
            Some((landing, landing + statement.len())),
            "{label}: goto-def must land on {statement:?}, not on the `fn x` name \
             token (offset {fn_token:?}); source: {source}"
        );
    }
}

#[test]
fn goto_def_cursor_in_trait_scopes_to_enclosing() {
    // Structure A and trait T both have param x.
    // Cursor on 'x' in T's `let y = x` should jump to T's param x, not A's.
    let source = "structure A {\n    param x: Length = 5mm\n}\ntrait T {\n    param x: Length = 10mm\n    let y = x\n}";
    // Line 5: "    let y = x"
    //                      ^ col 12 = 'x' reference
    let position = Position::new(5, 12);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def for x in trait T should return location");
    assert_eq!(loc.uri, test_uri());
    // Should point to T's param x on line 4, NOT A's on line 1:
    // "    param x: Length = 10mm"
    assert_eq!(
        loc.range.start.line, 4,
        "expected T's param x (line 4), got line {}",
        loc.range.start.line
    );
    assert_eq!(
        loc.range.start.character, 4,
        "param keyword starts after 4-space indent"
    );
    assert_eq!(loc.range.end.line, 4, "declaration should be single-line");
    assert_eq!(
        loc.range.end.character,
        line_end_char(source, 4),
        "end should cover full 'param x: Length = 10mm'"
    );
}

// --- cross-file goto-definition tests ---

fn parts_uri() -> Url {
    Url::parse("file:///project/parts.ri").unwrap()
}

/// Helper: build a mock locator from a HashMap of (import_path -> (uri, source))
fn mock_locator(
    map: std::collections::HashMap<String, (Url, String)>,
) -> impl Fn(&str) -> Option<(Url, String)> {
    move |path: &str| map.get(path).cloned()
}

/// Helper: a mock resolver that follows every import through
/// [`mock_locator`], keyed on the import's path.
fn mock_resolver(
    map: std::collections::HashMap<String, (Url, String)>,
) -> impl Fn(&reify_ast::ImportDecl) -> Option<(Url, String)> {
    let locate = mock_locator(map);
    move |import: &reify_ast::ImportDecl| locate(&import.path)
}

#[test]
fn cross_file_entity_import_resolves_to_target_structure() {
    // Main source imports 'parts.Hole' and uses it as a sub-component type.
    let source = "import parts.Hole\nstructure Assembly {\n    sub hole = Hole()\n}";
    // Target file declares 'structure Hole { ... }'
    let target_source = "structure Hole {\n    param diameter: Length = 10mm\n}";
    let target_uri = parts_uri();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (target_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Cursor on 'Hole' in 'sub hole = Hole' (line 2, col 16)
    let position = Position::new(2, 16);
    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("cross-file goto-def should resolve imported Hole");
    assert_eq!(loc.uri, target_uri, "should point to the target file");
    assert_eq!(
        loc.range.start.line, 0,
        "should point to structure Hole declaration on line 0"
    );
}

#[test]
fn cross_file_goto_def_resolves_an_imported_name_in_a_statement_the_parse_lost() {
    // The paren-less `sub hole = Hole` is a syntax error, so recovery drops the
    // statement and the AST holds nothing at the cursor.
    let source = "import parts.Hole\nstructure Assembly {\n    sub hole = Hole\n}";
    // Cursor on `Hole` in `sub hole = Hole` (line 2, col 16).
    let position = Position::new(2, 16);
    assert_parse_error_spans(
        &parse_document(source, &test_uri()),
        crate::convert::position_to_offset(source, position),
    );
    let target_source = "structure Hole {\n    param diameter: Length = 10mm\n}";
    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (parts_uri(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("goto-def on an imported name in lost text should reach its declaration");
    assert_eq!(loc.uri, parts_uri(), "should point to the target file");
    assert_eq!(loc.range.start.line, 0, "the `structure Hole` line");
    assert_eq!(loc.range.start.character, 10, "the `Hole` name token");
}

#[test]
fn goto_def_resolves_a_same_file_structure_name_in_a_statement_the_parse_lost() {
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
    assert_parse_error_spans(&parse_document(source, &test_uri()), lost);
    let position = crate::convert::offset_to_position(source, lost as u32);
    let loc = compute_goto_definition(source, &test_uri(), position)
        .expect("goto-def on a same-file structure name in lost text should resolve");
    assert_eq!(loc.uri, test_uri());
    assert_eq!(loc.range.start.line, 0, "the `structure Bracket` line");
    assert_eq!(loc.range.start.character, 10, "the `Bracket` name token");
}

#[test]
fn cross_file_destructured_import_resolves_to_target_structure() {
    // Main source imports 'parts.{Bolt, Nut}', cursor on 'Bolt' in a constraint.
    let source =
        "import parts.{Bolt, Nut}\nstructure Assembly {\n    sub b = Bolt()\n    sub n = Nut()\n}";
    // Target file has both structures
    let target_source = "structure Bolt {\n    param length: Length = 20mm\n}\nstructure Nut {\n    param size: Length = 10mm\n}";
    let target_uri = parts_uri();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (target_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Cursor on 'Bolt' in 'sub b = Bolt' (line 2, col 12)
    let position = Position::new(2, 12);
    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("cross-file goto-def should resolve destructured import Bolt");
    assert_eq!(loc.uri, target_uri, "should point to the target file");
    assert_eq!(
        loc.range.start.line, 0,
        "should point to structure Bolt declaration on line 0"
    );
}

#[test]
fn cross_file_aliased_entity_import_resolves_to_original_name() {
    // Main source imports 'parts.Bolt as StdBolt', cursor on 'StdBolt' in code.
    let source = "import parts.Bolt as StdBolt\nstructure Assembly {\n    sub b = StdBolt()\n}";
    // Target file has 'structure Bolt { ... }' (original name)
    let target_source = "structure Bolt {\n    param length: Length = 20mm\n}";
    let target_uri = parts_uri();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (target_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Cursor on 'StdBolt' in 'sub b = StdBolt' (line 2, col 12)
    let position = Position::new(2, 12);
    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("cross-file goto-def should resolve aliased import StdBolt -> Bolt");
    assert_eq!(loc.uri, target_uri, "should point to the target file");
    assert_eq!(
        loc.range.start.line, 0,
        "should point to structure Bolt (original name) on line 0"
    );
}

#[test]
fn cross_file_function_import_resolves_to_fn_declaration() {
    // Main source imports 'math.Sqrt' (entity import, uppercase) and uses it.
    // In Reify, entity imports use uppercase first letter per convention.
    let source =
        "import math.Sqrt\nstructure Circle {\n    param r: Length = 5mm\n    let d = Sqrt(r)\n}";
    // Target file declares 'fn Sqrt(...)'
    let target_source = "fn Sqrt(x: Length) -> Length {\n    x\n}";
    let math_uri = Url::parse("file:///project/math.ri").unwrap();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "math".to_string(),
        (math_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Cursor on 'Sqrt' in 'let d = Sqrt(r)' (line 3, col 12)
    let position = Position::new(3, 12);
    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("cross-file goto-def should resolve imported fn Sqrt");
    assert_eq!(loc.uri, math_uri, "should point to the math target file");
    assert_eq!(
        loc.range.start.line, 0,
        "should point to fn Sqrt declaration on line 0"
    );
}

#[test]
fn cross_file_cursor_on_import_entity_navigates_to_target() {
    // Cursor on 'Hole' within 'import parts.Hole' (on the import statement itself)
    let source = "import parts.Hole\nstructure Assembly {\n    sub hole = Hole()\n}";
    let target_source = "structure Hole {\n    param diameter: Length = 10mm\n}";
    let target_uri = parts_uri();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (target_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Cursor on 'Hole' in 'import parts.Hole' (line 0, col 13)
    let position = Position::new(0, 13);
    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("cursor on import entity name should navigate to target declaration");
    assert_eq!(loc.uri, target_uri, "should point to the target file");
    assert_eq!(
        loc.range.start.line, 0,
        "should point to structure Hole in the target file"
    );
}

#[test]
fn cross_file_cursor_on_import_path_navigates_to_target() {
    // Cursor on 'parts' within 'import parts.Hole'
    let source = "import parts.Hole\nstructure Assembly {\n    sub hole = Hole()\n}";
    let target_source = "structure Hole {\n    param diameter: Length = 10mm\n}";
    let target_uri = parts_uri();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (target_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Cursor on 'parts' in 'import parts.Hole' (line 0, col 8)
    let position = Position::new(0, 8);
    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("cursor on import path should navigate to target");
    assert_eq!(loc.uri, target_uri, "should point to the target file");
    // For entity import with cursor on path, navigate to the entity declaration
    assert_eq!(
        loc.range.start.line, 0,
        "should point to structure Hole declaration"
    );
}

#[test]
fn cross_file_cursor_on_module_import_navigates_to_file_start() {
    // Module import: 'import utils' (no entity)
    let source = "import utils\nstructure S {\n    param x: Length = 1mm\n}";
    let target_source = "structure Helper {\n    param y: Length = 2mm\n}";
    let utils_uri = Url::parse("file:///project/utils.ri").unwrap();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "utils".to_string(),
        (utils_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Cursor on 'utils' in 'import utils' (line 0, col 8)
    let position = Position::new(0, 8);
    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("cursor on module import should navigate to file start");
    assert_eq!(loc.uri, utils_uri, "should point to the target file");
    assert_eq!(
        loc.range.start.line, 0,
        "module import should navigate to file start"
    );
    assert_eq!(loc.range.start.character, 0);
}

/// `parts.ri` with `Bolt` declared off the file start, so a jump to
/// `Bolt` and a jump to the file start are distinguishable.
const WASHER_THEN_BOLT: &str = "structure Washer {\n    param t: Length = 1mm\n}\nstructure Bolt {\n    param length: Length = 20mm\n}";

fn washer_then_bolt_resolver() -> impl Fn(&reify_ast::ImportDecl) -> Option<(Url, String)> {
    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (parts_uri(), WASHER_THEN_BOLT.to_string()),
    );
    mock_resolver(map)
}

#[test]
fn cross_file_cursor_on_aliased_entity_import_path_navigates_to_the_entity() {
    let source = "import parts.Bolt as StdBolt\nstructure Assembly {\n    sub b = StdBolt()\n}";
    // Cursor on 'parts' in 'import parts.Bolt as StdBolt' (line 0, col 8)
    let loc = compute_goto_definition_cross_file(
        source,
        &test_uri(),
        Position::new(0, 8),
        &washer_then_bolt_resolver(),
    )
    .expect("cursor on an entity import's path should navigate to its entity");
    assert_eq!(loc.uri, parts_uri());
    assert_eq!(
        loc.range.start,
        Position::new(3, 10),
        "should point to the `Bolt` token of `structure Bolt`"
    );
}

#[test]
fn cross_file_cursor_on_destructured_import_path_navigates_to_file_start() {
    let source = "import parts.{Bolt}\nstructure Assembly {\n    sub b = Bolt()\n}";
    // Cursor on 'parts' in 'import parts.{Bolt}' (line 0, col 8)
    let loc = compute_goto_definition_cross_file(
        source,
        &test_uri(),
        Position::new(0, 8),
        &washer_then_bolt_resolver(),
    )
    .expect("cursor on a destructured import's path should navigate to the target");
    assert_eq!(loc.uri, parts_uri());
    assert_eq!(
        loc.range,
        Range::default(),
        "no destructured name is under the cursor, so navigate to file start"
    );
}

// --- cfg-gated imports: only the import the session cfg keeps is followed ---

fn parts_a_uri() -> Url {
    Url::parse("file:///project/parts_a.ri").unwrap()
}

fn parts_b_uri() -> Url {
    Url::parse("file:///project/parts_b.ri").unwrap()
}

#[test]
fn cross_file_goto_def_follows_only_the_cfg_active_import() {
    use crate::multi_file_fixtures::{
        CFG_GATED_PAIR_ENTRY, PARTS_A_PULLEY, PARTS_B_PULLEY, feature_b_cfg,
    };
    let source = CFG_GATED_PAIR_ENTRY;
    let cfg = feature_b_cfg();
    let resolver = crate::workspace::cfg_gated_import_resolver(
        &cfg,
        mock_locator(std::collections::HashMap::from([
            (
                "parts_a".to_string(),
                (parts_a_uri(), PARTS_A_PULLEY.to_string()),
            ),
            (
                "parts_b".to_string(),
                (parts_b_uri(), PARTS_B_PULLEY.to_string()),
            ),
        ])),
    );
    let parsed = parse_document(source, &test_uri());
    let pulleys = occurrences(source, "Pulley");
    let use_site = *pulleys.last().expect("the entry uses `Pulley`");

    let loc = compute_goto_definition_cross_file_with_parsed(
        &parsed,
        source,
        &test_uri(),
        crate::convert::offset_to_position(source, use_site as u32),
        &resolver,
    )
    .expect("goto-def on `Pulley` must follow the feature-b import");
    let b_decl = occurrences(PARTS_B_PULLEY, "Pulley")[0];
    let parts_b_pulley = Location {
        uri: parts_b_uri(),
        range: span_to_range(
            PARTS_B_PULLEY,
            crate::test_fixtures::span_of(b_decl, "Pulley"),
        ),
    };
    assert_eq!(
        loc, parts_b_pulley,
        "under feature=b the use site must land on parts_b's `Pulley` name token"
    );

    // Phase 0: the cursor on the gated-off `import parts_a.{Pulley}` line.
    let on_gated_import = crate::convert::offset_to_position(source, pulleys[0] as u32);
    let phase_0 = compute_goto_definition_cross_file_with_parsed(
        &parsed,
        source,
        &test_uri(),
        on_gated_import,
        &resolver,
    );
    assert_eq!(
        phase_0,
        Some(parts_b_pulley),
        "phase 0 must skip the import the session cfg gates off, so the name under \
         the cursor falls through to phase 2 and resolves through the feature-b \
         import to parts_b's `Pulley` name token"
    );
}

// --- verification / regression tests ---

#[test]
fn cross_file_sub_component_type_resolves_through_entity_import() {
    // Verify: sub-component type 'sub hole = Hole' resolves through entity import.
    // (This overlaps step-1 but explicitly verifies the sub-component pattern.)
    let source = "import parts.Hole\nstructure Assembly {\n    sub hole = Hole()\n}";
    let target_source = "structure Hole {\n    param diameter: Length = 10mm\n}";
    let target_uri = parts_uri();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (target_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Cursor on 'Hole' in 'sub hole = Hole' (line 2, col 16)
    let position = Position::new(2, 16);
    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("sub-component type should resolve through entity import");
    assert_eq!(loc.uri, target_uri);
    assert_eq!(loc.range.start.line, 0);
}

#[test]
fn cross_file_unresolvable_import_returns_none_without_panic() {
    // Verify: when the resolver returns None, we get None back with no panic.
    let source = "import nonexistent.Foo\nstructure S {\n    sub f = Foo()\n}";
    let resolver = |_: &reify_ast::ImportDecl| -> Option<(Url, String)> { None };

    // Cursor on 'Foo' in 'sub f = Foo'
    let position = Position::new(2, 12);
    let result = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver);
    assert!(
        result.is_none(),
        "unresolvable import should return None, not panic"
    );
}

#[test]
fn find_declaration_in_source_with_multibyte_before_decl() {
    // End-to-end: target source has multi-byte chars before a structure declaration.
    // Parser should still find the declaration, and the name-token locator
    // should handle any tricky offsets gracefully.
    let target_source =
        "// comment with é accent\nstructure Widget {\n    param size: Length = 5mm\n}";
    let target_uri = Url::parse("file:///target.ri").unwrap();
    let result = find_declaration_in_source(target_source, "Widget", &target_uri);
    assert!(
        result.is_some(),
        "should find Widget declaration despite multi-byte chars"
    );
    let loc = result.unwrap();
    assert_eq!(loc.uri, target_uri);
    // Widget declaration is on line 1
    assert_eq!(loc.range.start.line, 1);
}

#[test]
fn cross_file_single_file_behavior_unchanged_with_resolver() {
    // Verify: existing single-file goto-def behavior is unchanged when
    // a cross-file resolver is present.
    let source = reify_test_support::bracket_source();
    let resolver = |_: &reify_ast::ImportDecl| -> Option<(Url, String)> { None };

    // Test 1: thickness ref in constraint → param declaration
    let loc =
        compute_goto_definition_cross_file(source, &test_uri(), Position::new(9, 15), &resolver)
            .expect("thickness ref should still resolve in single-file mode");
    assert_eq!(loc.range.start.line, 3);

    // Test 2: width ref in constraint expr → param declaration
    let loc =
        compute_goto_definition_cross_file(source, &test_uri(), Position::new(10, 30), &resolver)
            .expect("width ref should still resolve in single-file mode");
    assert_eq!(loc.range.start.line, 1);

    // Test 3: volume let → itself
    let loc =
        compute_goto_definition_cross_file(source, &test_uri(), Position::new(7, 8), &resolver)
            .expect("volume should still resolve in single-file mode");
    assert_eq!(loc.range.start.line, 7);
}

// --- innermost_member_scope_at integration regression tests ---
//
// The cursor's binding model reads `innermost_member_scope_at` to pick the
// member list a value use resolves in; these pin the scope it picks, and that
// goto-def never leaves it for another declaration's members.

#[test]
fn innermost_member_scope_at_integration_scoped_member_in_second_decl() {
    use crate::decl_oracle::innermost_member_scope_at;
    let source = "structure A {\n    param x: Length = 5mm\n}\nstructure B {\n    param x: Bool = true\n    let y = x\n}";
    let uri = test_uri();
    let parsed = reify_syntax::parse(source, crate::document_parse::document_module_path(&uri));

    let offset = source.find("let y").unwrap();
    let scope = innermost_member_scope_at(&parsed.declarations, offset)
        .expect("offset inside B should find B's member scope");
    assert_eq!(scope.owner, "B", "innermost scope should be B's body");
    assert!(
        !scope.members.is_empty(),
        "B's scope should hold its members"
    );

    // goto-def on the `x` in `let y = x` resolves in B's scope, not A's.
    let loc = compute_goto_definition(source, &test_uri(), Position::new(5, 12))
        .expect("goto-def for x should resolve in B");
    assert_eq!(loc.range.start.line, 4, "should point to B's param x");
}

#[test]
fn innermost_member_scope_at_integration_cursor_outside_returns_none() {
    // Cursor outside all declarations: no innermost scope, and no binding in
    // scope, so goto-def resolves nothing — A's `param x` is visible only
    // inside A's body.
    use crate::decl_oracle::innermost_member_scope_at;
    let source = "structure A {\n    param x: Length = 5mm\n}\nx\nstructure B {\n    param y: Length = 20mm\n}";
    let uri = test_uri();
    let parsed = reify_syntax::parse(source, crate::document_parse::document_module_path(&uri));

    let offset = source.find("\nx\n").unwrap() + 1;
    assert!(
        innermost_member_scope_at(&parsed.declarations, offset).is_none(),
        "offset outside declarations should have no member scope"
    );

    assert_eq!(
        compute_goto_definition(source, &test_uri(), Position::new(3, 0)),
        None,
        "an entity member is not visible outside its entity"
    );
}

#[test]
fn innermost_member_scope_at_integration_missing_member_does_not_resolve() {
    // Cursor in A on `y`, which A's scope lacks and only B declares. A
    // member of B is not in A's scope, so goto-def resolves nothing; the
    // all-scopes member fallback that used to find B's param is gone.
    use crate::decl_oracle::innermost_member_scope_at;
    let source = "structure A {\n    param x: Length = 5mm\n    let z = y\n}\nstructure B {\n    param y: Length = 20mm\n}";
    let uri = test_uri();
    let parsed = reify_syntax::parse(source, crate::document_parse::document_module_path(&uri));

    let offset = source.find("let z").unwrap();
    let scope = innermost_member_scope_at(&parsed.declarations, offset)
        .expect("offset inside A should find A's member scope");
    assert_eq!(scope.owner, "A");

    assert_eq!(
        compute_goto_definition(source, &test_uri(), Position::new(2, 12)),
        None,
        "a member only B declares must not resolve from A"
    );
}

// --- step-09: injectable parsed cores over a shared ParsedModule ---

/// `compute_goto_definition_with_parsed`, fed a `ParsedModule` built once by
/// the caller, must return the same `Location` as the
/// `compute_goto_definition` wrapper (which parses internally) for an
/// in-document member reference — proving the cache-fed core is
/// output-equivalent to the per-request path.
#[test]
fn compute_goto_definition_with_parsed_matches_wrapper() {
    let source = reify_test_support::bracket_source();
    let uri = test_uri();
    // 'thickness' in 'constraint thickness > 2mm' (line 9) → param on line 3.
    let position = Position::new(9, 15);

    let parsed = parse_document(source, &uri);

    let via_parsed = compute_goto_definition_with_parsed(&parsed, source, &uri, position);
    let via_wrapper = compute_goto_definition(source, &uri, position);

    assert!(
        via_parsed.is_some(),
        "with-parsed goto-def should resolve the thickness reference"
    );
    assert_eq!(
        via_parsed, via_wrapper,
        "with-parsed goto-def must match the wrapper output"
    );
}

/// `compute_goto_definition_cross_file_with_parsed`, fed a `ParsedModule`
/// built once by the caller plus an import resolver, must return the same
/// `Location` as the `compute_goto_definition_cross_file` wrapper (which
/// parses internally) for an imported-entity reference.
#[test]
fn compute_goto_definition_cross_file_with_parsed_matches_wrapper() {
    let source = "import parts.Hole\nstructure Assembly {\n    sub hole = Hole()\n}";
    let target_source = "structure Hole {\n    param diameter: Length = 10mm\n}";
    let uri = test_uri();
    let target_uri = parts_uri();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (target_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Cursor on 'Hole' in 'sub hole = Hole' (line 2, col 16).
    let position = Position::new(2, 16);

    let parsed = parse_document(source, &uri);

    let via_parsed =
        compute_goto_definition_cross_file_with_parsed(&parsed, source, &uri, position, &resolver);
    let via_wrapper = compute_goto_definition_cross_file(source, &uri, position, &resolver);

    assert!(
        via_parsed.is_some(),
        "cross-file with-parsed goto-def should resolve the imported Hole"
    );
    assert_eq!(
        via_parsed, via_wrapper,
        "cross-file with-parsed goto-def must match the wrapper output"
    );
}
// --- task #6341: cross-file goto-def for type aliases ---

/// Phase 2 must resolve an imported type-alias name to the alias's NAME token
/// in the target file.
#[test]
fn goto_def_cross_file_resolves_type_alias() {
    let source = "import parts.{Speed}\nstructure S {\n    param v: Speed = 1.0\n}";
    let target_source =
        "pub type Speed = Length / Time\nstructure Widget {\n    param w: Length = 5mm\n}";
    let target_uri = parts_uri();

    let mut map = std::collections::HashMap::new();
    map.insert(
        "parts".to_string(),
        (target_uri.clone(), target_source.to_string()),
    );
    let resolver = mock_resolver(map);

    // Cursor on 'Speed' in 'param v: Speed' (line 2, col 14).
    let position = Position::new(2, 14);
    let loc = compute_goto_definition_cross_file(source, &test_uri(), position, &resolver)
        .expect("cross-file goto-def should resolve the imported type alias Speed");
    assert_eq!(loc.uri, target_uri, "should point to the target file");
    assert_eq!(loc.range.start.line, 0);
    assert_eq!(
        loc.range.start.character,
        target_source.find("Speed").unwrap() as u32,
        "should point at the alias NAME token, not the declaration start"
    );
}

/// The shared helper's kind list, pinned at the boundary that moved.
///
/// HISTORY — this test was `find_declaration_name_span_still_skips_type_alias`
/// and asserted the exact opposite. `find_declaration_name_span` is
/// `pub(crate)` and the rename/reference collectors use it to decide what is
/// renameable, so while the use-site collectors walked expressions but not
/// TYPE expressions, a `TypeAlias` arm would have classified an alias as a
/// renameable home whose `param x : Alias` uses were all invisible — a
/// rename that moves the declaration and silently misses every use.
///
/// #6539 taught the collectors every `TypeExpr` root, which discharged that
/// condition, so #6972 admitted the alias. The test is rewritten rather than
/// deleted so the reversal is visible in the diff instead of the old claim
/// just vanishing.
///
/// `Unit` is asserted alongside, because it is what keeps the new admission
/// from reading as "the helper now takes everything": a unit's only use site
/// is a literal suffix that no collector can reach, so the SAME rule that
/// admitted the alias refuses the unit.
#[test]
fn find_declaration_name_span_admits_type_alias_and_still_refuses_unit() {
    let alias_src = "type Speed = Length / Time\n";
    assert_eq!(
        find_declaration_name_span(alias_src, "Speed"),
        Some(SourceSpan::new(
            alias_src.find("Speed").unwrap() as u32,
            (alias_src.find("Speed").unwrap() + "Speed".len()) as u32,
        )),
        "the shared helper must resolve a type alias to its NAME token: \
             every alias use is a type position, and type positions are \
             collected (#6539)"
    );
    assert!(
        find_declaration_name_span("unit meter : Length\n", "meter").is_none(),
        "the shared helper must still refuse a unit: its only use site is a \
             literal suffix, which carries no span for any collector to push, so \
             admitting it would hand rename a reference set holding the \
             declaration token alone"
    );
}

/// CROSS-FILE go-to-definition over the four declaration kinds #6388 left
/// same-file-navigable, plus the Unit contrast (#6539, rolled up in #6972).
///
/// THE ASYMMETRY THIS CLOSES. #6388 made SAME-FILE goto-def uniform across
/// all eleven named declaration kinds, but the cross-file path runs the
/// separate `decl_name_span_in` scan, which admitted only
/// Structure/Occurrence/Function/Enum/Trait/Field. So `type Pressure` was
/// navigable from its own file and not from an importer — the same name,
/// two answers, decided by which file the cursor sat in.
///
/// WHY A DESTRUCTURED IMPORT IS THE SCAFFOLD, and not four separate
/// `import defs.Name` lines: `lower_import` classifies a dotted import's
/// last segment by CAPITALISATION, so `import defs.lightweight` lowers to
/// `ImportKind::Module` with path `defs.lightweight` and never names an
/// entity at all. The destructured form pushes every identifier verbatim,
/// so it is the one import spelling that can expose a lowercase-named
/// declaration — and `purpose`/`joint`/`unit` names are conventionally
/// lowercase.
///
/// WHY THE CURSOR IS ON THE IMPORT TOKEN. Purpose and Joint have no
/// use-site syntax anywhere in the grammar (`purpose_declaration` and
/// `joint_definition` are the only productions naming them), so an import
/// token is the ONLY cursor position from which a user can ask for their
/// definition. Using it for all five keeps the comparison one-variable.
#[test]
fn cross_file_goto_def_resolves_the_four_newly_admitted_declaration_kinds() {
    const DEFS: &str = "type Pressure = Force\n\
                            constraint def Foo { x > 0 }\n\
                            purpose lightweight(subject : Structure) { minimize subject.mass }\n\
                            joint ball(c: Point, d: Point) with orientation: Orientation = coincident(c, d)\n\
                            unit meter : Length\n";
    const MAIN: &str = "import defs.{Pressure, Foo, lightweight, ball, meter}\n";

    let defs_uri = Url::parse("file:///project/defs.ri").unwrap();
    // Non-vacuity: a snippet broken by grammar drift would yield no
    // declaration, and every "does not resolve" branch below would pass for
    // the wrong reason.
    let defs_parsed = parse_clean(DEFS);
    assert_eq!(
        defs_parsed.declarations.len(),
        5,
        "fixture must declare all five kinds, got {:?}",
        defs_parsed.declarations.len()
    );

    let mut map = std::collections::HashMap::new();
    map.insert("defs".to_string(), (defs_uri.clone(), DEFS.to_string()));
    let resolver = mock_resolver(map);

    // Each name occurs exactly once in DEFS (at its declaration) and once in
    // MAIN (in the import list), so `find` is unambiguous for both.
    let goto_from_import = |name: &str| -> Option<Location> {
        let cursor = MAIN.find(name).expect("import list names it");
        compute_goto_definition_cross_file(
            MAIN,
            &test_uri(),
            crate::convert::offset_to_position(MAIN, cursor as u32),
            &resolver,
        )
    };

    for (name, kind) in [
        ("Pressure", "TypeAlias"),
        ("Foo", "Constraint"),
        ("lightweight", "Purpose"),
        ("ball", "Joint"),
    ] {
        let loc = goto_from_import(name)
            .unwrap_or_else(|| panic!("cross-file goto-def must resolve {kind} {name:?}"));
        assert_eq!(loc.uri, defs_uri, "{kind} {name:?}: wrong target file");
        let decl = DEFS.find(name).unwrap();
        assert_eq!(
            (
                position_to_offset(DEFS, loc.range.start),
                position_to_offset(DEFS, loc.range.end),
            ),
            (decl, decl + name.len()),
            "{kind} {name:?}: must land on the declaration's NAME TOKEN. \
                 Landing on offset 0 means the import phase fell back to \
                 `Range::default()` because the declaration scan refused the \
                 kind — which is exactly the asymmetry this pins closed"
        );
    }

    // --- The Unit contrast, stated as what is actually measurable ---
    //
    // The declaration scan refuses `meter` outright, so the cross-file
    // locator has no answer for it.
    assert!(
        find_declaration_in_source(DEFS, "meter", &defs_uri).is_none(),
        "the cross-file declaration locator must refuse a unit"
    );
    // From a USE site the public entry point returns None, because the suffix
    // fuses with its number into `5meter`, a quantity literal the cursor
    // classifies as naming nothing — so no import is consulted.
    let user = "import defs.{meter}\nstructure S {\n    param x : Length = 5meter\n}";
    let suffix = user
        .rfind("meter")
        .expect("fixture uses a `5meter` literal");
    assert!(
        matches!(
            resolve_cursor(&parse_clean(user), user, suffix),
            CursorTarget::None
        ),
        "fixture guard: the suffix must resolve to no cursor target, or the \
             None below pins an unrelated miss"
    );
    assert!(
        compute_goto_definition_cross_file(
            user,
            &test_uri(),
            crate::convert::offset_to_position(user, suffix as u32),
            &resolver,
        )
        .is_none(),
        "a unit-suffixed literal is not a cursor position cross-file \
             goto-def can resolve"
    );
    // From the IMPORT token it does NOT return None, and saying so matters:
    // the import phase answers every RESOLVABLE import, falling back to the
    // target file's start when the entity is not found. So the honest
    // contrast is "never reaches the declaration", not "returns None".
    let from_import = goto_from_import("meter").expect(
        "an import token always resolves at least to the target file, \
             whether or not the entity is found",
    );
    assert_eq!(
        (
            from_import.uri.clone(),
            position_to_offset(DEFS, from_import.range.start),
            position_to_offset(DEFS, from_import.range.end),
        ),
        (defs_uri.clone(), 0, 0),
        "a unit import token lands at the target file START (the \
             unresolved-entity fallback), never on the `unit meter` declaration"
    );
    assert_ne!(
        position_to_offset(DEFS, from_import.range.start),
        DEFS.find("meter").unwrap(),
        "and specifically not on the unit's name token"
    );
}

/// A declaration whose span does not contain its own name token must yield
/// `None`, not a span borrowed from elsewhere and not a zero-width span —
/// and the scan must NOT resume past the refusal.
///
/// Tree-sitter error recovery can produce a declaration node whose span is
/// truncated short of the name. Any span this function returns reaches the
/// `references/` rename write path, so the only answer that cannot
/// corrupt a buffer is a refusal.
///
/// The fixture carries TWO same-named declarations on purpose: with a
/// single declaration, `return None` and `continue` are indistinguishable.
/// Here they are not — a `continue` would hand back the SECOND
/// declaration's name token for the FIRST declaration, which is the
/// borrow-a-token-from-elsewhere hazard that bounding the search to the
/// declaration's own span exists to prevent.
#[test]
fn decl_name_span_in_refuses_without_resuming_the_declaration_scan() {
    let source = "structure Widget {\n}\nstructure Widget {\n}\n";
    let mut parsed = reify_compiler::parse_with_stdlib(source, ModulePath::single("_t"));
    assert_eq!(
        parsed.declarations.len(),
        2,
        "fixture: both same-named declarations must survive the parse"
    );

    // Truncate the FIRST declaration's span to cover only `struc`, the shape
    // an error-recovery span can take. Mutating a REAL parse keeps every
    // other field (AST node, content hash) honest.
    let mut truncated = false;
    if let reify_ast::Declaration::Structure(s) = &mut parsed.declarations[0] {
        s.span = SourceSpan::new(0, 5);
        truncated = true;
    }
    assert!(
        truncated,
        "fixture: declarations[0] must be the Structure whose span we truncate"
    );

    // Anti-vacuity: the second declaration's name token IS locatable, so a
    // scan that resumed past the refusal would have something to return.
    let reify_ast::Declaration::Structure(second) = &parsed.declarations[1] else {
        panic!("fixture: declarations[1] must be the second Structure");
    };
    let donor = name_token_span(source, second.span, "Widget");
    assert!(
        !donor.is_empty(),
        "fixture: the second declaration's name token must be locatable, \
             otherwise a resumed scan would return `None` for the wrong reason"
    );

    assert_eq!(
        decl_name_span_in(&parsed, source, "Widget"),
        None,
        "a declaration span that excludes its own name token must be refused \
             outright: neither a span that would reach the rename write path, nor \
             the later declaration's token at {donor:?}"
    );
}

/// A SHORT declaration name must resolve to the declaration's NAME token,
/// never to a character inside the leading keyword.
///
/// Every declaration span starts at its keyword (`structure`, `fn`, `enum`,
/// `trait`, `occurrence def`), and the grammar admits one-character
/// identifiers, so a locator that is not whole-word matches the `s` of
/// `structure` before the `s` of `structure s`. The resulting span reaches
/// the `references/` rename write path, where it rewrites byte 0 of the
/// user's file.
#[test]
fn find_declaration_name_span_short_name_is_name_token_not_keyword_prefix() {
    // (source, name, byte offset of the NAME token)
    let rows: &[(&str, &str, u32)] = &[
        ("structure s {\n}\n", "s", 10),
        ("fn n() -> Length {\n    1mm\n}\n", "n", 3),
        ("enum e {\n    A,\n}\n", "e", 5),
        ("trait t {\n}\n", "t", 6),
        ("occurrence def o {\n}\n", "o", 15),
        // Control: a name that cannot occur inside its keyword already works.
        ("structure Widget {\n}\n", "Widget", 10),
    ];

    for (source, name, name_offset) in rows {
        let expected = SourceSpan::new(*name_offset, name_offset + name.len() as u32);
        assert_eq!(
            &source[expected.start as usize..expected.end as usize],
            *name,
            "fixture is wrong: offset {name_offset} in {source:?} is not {name:?}"
        );
        assert_eq!(
            find_declaration_name_span(source, name),
            Some(expected),
            "declaration name {name:?} in {source:?} must resolve to its own \
                 NAME token, not to a character inside the leading keyword"
        );
    }
}
