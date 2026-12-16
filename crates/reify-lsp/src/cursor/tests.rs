use reify_ast::{ExprKind, ParseErrorKind, ParsedModule};
use reify_core::{ModulePath, SourceSpan};

use super::bindings::{Binding, BindingKind};
use super::parse_error_fixtures::{
    MEMBER_CONTINUATION_SRC, assert_parse_error_spans, parse_error_spans,
};
use super::{
    CursorTarget, DeclOrigin, Trivia, ValueBinding, lost_to_recovery, resolve_cursor, typing_anchor,
};
use crate::decl_oracle::{decl_name_and_span, name_token_span};
use crate::test_fixtures::{
    NAMED_DECL_SNIPPETS, PURPOSE_NESTED_MEMBERS, occurrences, span_of, word_occurrences,
};

/// Parse `source` the way the server does, prelude enums included.
fn parse(source: &str) -> ParsedModule {
    reify_compiler::parse_with_stdlib(source, ModulePath::single("test"))
}

/// [`parse`], asserting the fixture parses clean so a recovery-mangled
/// fixture cannot pass vacuously.
fn parse_clean(source: &str) -> ParsedModule {
    let parsed = parse(source);
    assert!(
        parsed.errors.is_empty(),
        "fixture must parse clean, got {:?} for: {source}",
        parsed.errors
    );
    parsed
}

/// The local binding a value use resolves to, or a panic naming the target.
fn local<'t, 'a>(target: &'t CursorTarget<'a>) -> &'t Binding<'a> {
    match target {
        CursorTarget::ValueUse {
            binding: ValueBinding::Local(binding),
            token: _,
        } => binding,
        other => panic!("expected a local value use, got {other:?}"),
    }
}

/// Assert the cursor at `offset` is a value use of a local binding named
/// `name`, of `kind`, declared by the token at `decl_start`.
fn assert_local(
    source: &str,
    parsed: &ParsedModule,
    offset: usize,
    name: &str,
    kind: BindingKind,
    decl_start: usize,
) {
    let target = resolve_cursor(parsed, source, offset);
    let binding = local(&target);
    assert_eq!(binding.name, name, "binding name at {offset}");
    assert_eq!(binding.kind, kind, "binding kind at {offset}");
    assert_eq!(
        binding.decl_token,
        span_of(decl_start, name),
        "declaring token of the binding at {offset}"
    );
}

/// Assert the cursor at `offset` is a value use that no local binding
/// captures, naming `name` at that token.
fn assert_module_level(source: &str, parsed: &ParsedModule, offset: usize, name: &str) {
    match resolve_cursor(parsed, source, offset) {
        CursorTarget::ValueUse {
            binding: ValueBinding::ModuleLevel { name: resolved },
            token,
        } => {
            assert_eq!(resolved, name, "module-level name at {offset}");
            assert_eq!(token, span_of(offset, name), "use token at {offset}");
        }
        other => panic!("expected a module-level value use of `{name}`, got {other:?}"),
    }
}

/// Assert the cursor at `offset` is a declaration-namespace use of `name`.
fn assert_type_use(source: &str, parsed: &ParsedModule, offset: usize, name: &str) {
    match resolve_cursor(parsed, source, offset) {
        CursorTarget::TypeUse {
            name: resolved,
            token,
        } => {
            assert_eq!(resolved, name, "type-use name at {offset}");
            assert_eq!(token, span_of(offset, name), "type-use token at {offset}");
        }
        other => panic!("expected a type use of `{name}`, got {other:?}"),
    }
}

fn assert_none(label: &str, source: &str, parsed: &ParsedModule, offset: usize) {
    let target = resolve_cursor(parsed, source, offset);
    assert!(
        matches!(target, CursorTarget::None),
        "{label}: expected None, got {target:?}"
    );
}

// --- DeclName ---

#[test]
fn every_named_declaration_token_is_decl_name() {
    for (source, expected) in NAMED_DECL_SNIPPETS {
        let parsed = parse_clean(source);
        let token = name_token_span(source, SourceSpan::new(0, source.len() as u32), expected);
        let midpoint = (token.start + token.len() / 2) as usize;
        match resolve_cursor(&parsed, source, midpoint) {
            CursorTarget::DeclName { decl } => {
                assert_eq!(decl.name, *expected, "declared name for: {source}");
                assert_eq!(decl.token, token, "name token for: {source}");
                match decl.origin {
                    DeclOrigin::TopLevel(declaration) => assert_eq!(
                        decl_name_and_span(declaration).map(|(name, _)| name),
                        Some(*expected),
                        "the carried declaration is the one named, for: {source}"
                    ),
                    DeclOrigin::PurposeNested => {
                        panic!("a top-level declaration is not purpose-nested: {source}")
                    }
                }
            }
            other => panic!("expected DeclName for {source}, got {other:?}"),
        }
    }
}

#[test]
fn a_purpose_nested_structure_name_is_decl_name() {
    let source = PURPOSE_NESTED_MEMBERS;
    let parsed = parse_clean(source);
    let probe = source.find("structure def Probe").unwrap() + "structure def ".len();
    match resolve_cursor(&parsed, source, probe) {
        CursorTarget::DeclName { decl } => {
            assert_eq!(decl.name, "Probe");
            assert_eq!(decl.token, span_of(probe, "Probe"));
            assert!(
                matches!(decl.origin, DeclOrigin::PurposeNested),
                "Probe is nested in a purpose, got {:?}",
                decl.origin
            );
        }
        other => panic!("expected DeclName for Probe, got {other:?}"),
    }
}

// --- ValueUse: local entity-member bindings ---

#[test]
fn member_tokens_and_uses_resolve_to_their_binding() {
    let source = "\
structure Plate {
    param width : Length = 10mm
    param bore : Length = auto
    let v = width
    sub chain = Pipe()
}";
    let parsed = parse_clean(source);
    let width = occurrences(source, "width");
    assert_local(
        source,
        &parsed,
        width[0],
        "width",
        BindingKind::Param,
        width[0],
    );
    assert_local(
        source,
        &parsed,
        width[1],
        "width",
        BindingKind::Param,
        width[0],
    );

    let bore = source.find("bore").unwrap();
    assert_local(source, &parsed, bore, "bore", BindingKind::Auto, bore);

    let chain = source.find("chain").unwrap();
    assert_local(source, &parsed, chain, "chain", BindingKind::Sub, chain);
}

#[test]
fn a_later_let_shadows_a_same_named_param_in_the_flat_body() {
    let source = "\
structure S {
    param x : Length = 1mm
    let x = 2mm
    let y = x
}";
    let parsed = parse_clean(source);
    let xs = occurrences(source, "x");
    assert_eq!(xs.len(), 3, "param x, let x, the use");
    assert_local(source, &parsed, xs[2], "x", BindingKind::Let, xs[1]);
}

#[test]
fn a_guarded_param_shadows_only_inside_its_branch() {
    let source = "\
structure S {
    param cond: Bool = true
    param x: Length = 1mm
    where cond {
        param x: Length = 2mm
        let inner = x
    }
    let outer = x
}";
    let parsed = parse_clean(source);
    let xs = occurrences(source, "x");
    assert_eq!(
        xs.len(),
        4,
        "top param, guarded param, inner use, outer use"
    );
    assert_local(source, &parsed, xs[2], "x", BindingKind::Param, xs[1]);
    assert_local(source, &parsed, xs[3], "x", BindingKind::Param, xs[0]);
}

#[test]
fn a_member_use_inside_a_purpose_nested_structure_resolves_to_its_param() {
    let source = PURPOSE_NESTED_MEMBERS;
    let parsed = parse_clean(source);
    let decl = source.find("param depth").unwrap() + "param ".len();
    let use_site = source.find("depth * 2").unwrap();
    assert_local(source, &parsed, use_site, "depth", BindingKind::Param, decl);
}

// --- ValueUse: members inherited from a conformed same-file trait ---

/// Assert the cursor at `offset` is a value use of a member named `name`, of
/// `kind`, inherited from the trait member declared by the token at
/// `decl_start`, and owned by the conformer `owner`.
fn assert_inherited(
    source: &str,
    parsed: &ParsedModule,
    offset: usize,
    name: &str,
    kind: BindingKind,
    decl_start: usize,
    owner: &str,
) {
    match resolve_cursor(parsed, source, offset) {
        CursorTarget::ValueUse {
            binding: ValueBinding::Inherited(binding),
            token: _,
        } => {
            assert_eq!(binding.name, name, "inherited name at {offset}");
            assert_eq!(binding.kind, kind, "inherited kind at {offset}");
            assert_eq!(
                binding.decl_token,
                span_of(decl_start, name),
                "declaring trait token of the member used at {offset}"
            );
            assert_eq!(binding.owner, owner, "conformer owning the use at {offset}");
        }
        other => panic!("expected an inherited value use of `{name}` at {offset}, got {other:?}"),
    }
}

#[test]
fn a_trait_inherited_member_resolves_to_the_trait_member_owned_by_the_conformer() {
    // a. Direct conformance.
    let source = "trait T {\n    param x : Real = 0.5\n}\nstructure def S : T {\n    let y = x\n}";
    let parsed = parse_clean(source);
    let xs = word_occurrences(source, "x");
    assert_eq!(xs.len(), 2, "T's param x and S's use");
    assert_inherited(source, &parsed, xs[1], "x", BindingKind::Param, xs[0], "S");

    // b. Through a refinement chain: S conforms to T, which refines U.
    let source = "trait U {\n    param w : Real = 0.25\n}\ntrait T : U {\n    param x : Real = 0.5\n}\nstructure def S : T {\n    let y = w\n}";
    let parsed = parse_clean(source);
    let ws = word_occurrences(source, "w");
    assert_eq!(ws.len(), 2, "U's param w and S's use");
    assert_inherited(source, &parsed, ws[1], "w", BindingKind::Param, ws[0], "S");

    // c. A trait body sees the members of the trait it refines.
    let source = "trait U {\n    param w : Real = 0.25\n}\ntrait T : U {\n    let z = w\n}";
    let parsed = parse_clean(source);
    let ws = word_occurrences(source, "w");
    assert_eq!(ws.len(), 2, "U's param w and T's use");
    assert_inherited(source, &parsed, ws[1], "w", BindingKind::Param, ws[0], "T");

    // d. A refinement cycle terminates; A's `a` is reached through B.
    let source = "trait A : B {\n    param a : Real = 1.0\n}\ntrait B : A {\n    param b : Real = 2.0\n}\nstructure def S : B {\n    let y = a\n}";
    let parsed = parse_clean(source);
    let as_ = word_occurrences(source, "a");
    assert_eq!(as_.len(), 2, "A's param a and S's use");
    assert_inherited(
        source,
        &parsed,
        as_[1],
        "a",
        BindingKind::Param,
        as_[0],
        "S",
    );

    // e. A lambda param wins inside the lambda only.
    let source = "trait T {\n    param x : Real = 0.5\n}\nstructure def S : T {\n    let f = |x| x * 2\n    let y = x\n}";
    let parsed = parse_clean(source);
    let xs = word_occurrences(source, "x");
    assert_eq!(
        xs.len(),
        4,
        "T's param x, the lambda param, its use, S's use"
    );
    assert_local(source, &parsed, xs[2], "x", BindingKind::LambdaParam, xs[1]);
    assert_inherited(source, &parsed, xs[3], "x", BindingKind::Param, xs[0], "S");

    // f. An own guarded member wins over the trait's, even outside its branch.
    let source = "trait T {\n    param x : Real = 0.5\n}\nstructure def S : T {\n    param c : Bool = true\n    where c {\n        param x : Real = 2.0\n    }\n    let y = x\n}";
    let parsed = parse_clean(source);
    let xs = word_occurrences(source, "x");
    assert_eq!(xs.len(), 3, "T's param x, S's guarded param x, S's use");
    assert_local(source, &parsed, xs[2], "x", BindingKind::Param, xs[1]);

    // g. Merge order, as `reify eval` answers it: of two bounds declaring the
    // name, the first bound's wins (`S : A + B` evaluates S.y = 1, `S : B + A`
    // S.y = 2), whatever order the traits are declared in.
    for (bounds, winner) in [("A + B", 0), ("B + A", 1)] {
        let source = format!(
            "trait A {{\n    param x : Real = 1.0\n}}\ntrait B {{\n    param x : Real = 2.0\n}}\nstructure def S : {bounds} {{\n    let y = x\n}}"
        );
        let parsed = parse_clean(&source);
        let xs = word_occurrences(&source, "x");
        assert_eq!(xs.len(), 3, "{bounds}: A's x, B's x, S's use");
        assert_inherited(
            &source,
            &parsed,
            xs[2],
            "x",
            BindingKind::Param,
            xs[winner],
            "S",
        );
    }

    // h. A refinement's member comes before the refining trait's own
    // redeclaration (`reify eval` answers S.y = 1, U's default).
    let source = "trait U {\n    param x : Real = 1.0\n}\ntrait T : U {\n    param x : Real = 2.0\n}\nstructure def S : T {\n    let y = x\n}";
    let parsed = parse_clean(source);
    let xs = word_occurrences(source, "x");
    assert_eq!(xs.len(), 3, "U's x, T's x, S's use");
    assert_inherited(source, &parsed, xs[2], "x", BindingKind::Param, xs[0], "S");
}

// --- ValueUse: names no local binding captures ---

#[test]
fn a_value_name_no_local_binding_captures_is_module_level() {
    let source = "\
fn area(x: Length) -> Length { x }
structure A {
    let v = area(2mm)
    let y = nowhere
}
structure B {
    param q : Length = 1mm
}
structure C {
    let z = q
}";
    let parsed = parse_clean(source);
    let callee = source.find("area(2mm)").unwrap();
    assert_module_level(source, &parsed, callee, "area");
    let unbound = source.find("nowhere").unwrap();
    assert_module_level(source, &parsed, unbound, "nowhere");
    let foreign = source.find("let z = q").unwrap() + "let z = ".len();
    assert_module_level(source, &parsed, foreign, "q");
}

// --- MemberSegment ---

#[test]
fn a_member_segment_is_member_segment_and_its_base_is_the_sub() {
    let source = "\
structure Bolt {
    param diameter : Length = 8mm
}
structure Holder {
    param diameter : Length = 3mm
    sub h = Bolt()
    let d = h.diameter
}";
    let parsed = parse_clean(source);
    let base = source.find("h.diameter").unwrap();
    let segment = base + "h.".len();
    match resolve_cursor(&parsed, source, segment) {
        CursorTarget::MemberSegment {
            base: Some(base_expr),
            token,
        } => {
            assert_eq!(base_expr.kind, ExprKind::Ident("h".to_string()));
            assert_eq!(base_expr.span, span_of(base, "h"));
            assert_eq!(token, span_of(segment, "diameter"));
        }
        other => panic!("expected the `diameter` segment of `h.diameter`, got {other:?}"),
    }
    let sub_decl = source.find("sub h").unwrap() + "sub ".len();
    assert_local(source, &parsed, base, "h", BindingKind::Sub, sub_decl);
}

// --- TypeUse ---

#[test]
fn declaration_namespace_use_sites_are_type_use() {
    let source = "\
type Pressure = Force
structure Tank {
    param p : Pressure = 1.0
    sub b = Bracket()
}
structure Bracket {
    param w : Length = 1mm
}";
    let parsed = parse_clean(source);
    let type_position = occurrences(source, "Pressure")[1];
    assert_type_use(source, &parsed, type_position, "Pressure");
    let construction = occurrences(source, "Bracket")[0];
    assert_type_use(source, &parsed, construction, "Bracket");

    let import = "import parts.Hole\nstructure S {\n    sub h = Hole()\n}";
    let parsed = parse_clean(import);
    let entity = occurrences(import, "Hole")[0];
    assert_type_use(import, &parsed, entity, "Hole");
}

// --- Keyword ---

#[test]
fn keywords_are_keyword() {
    let source = "structure S {\n    param x : Length = 1mm\n}";
    let parsed = parse_clean(source);
    for word in ["structure", "param"] {
        let offset = source.find(word).unwrap();
        match resolve_cursor(&parsed, source, offset) {
            CursorTarget::Keyword { word: resolved } => assert_eq!(resolved, word),
            other => panic!("expected Keyword `{word}`, got {other:?}"),
        }
    }
}

#[test]
fn chain_is_a_keyword_only_where_a_chain_statement_starts() {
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
    let parsed = parse_clean(source);
    let keyword = occurrences(source, "chain")[0];
    match resolve_cursor(&parsed, source, keyword) {
        CursorTarget::Keyword { word } => assert_eq!(word, "chain"),
        other => panic!("expected the chain keyword, got {other:?}"),
    }

    let half_typed = "structure def S {\n    param a : Length = 1mm\n    chain a ->\n}\n";
    let parsed = parse(half_typed);
    assert!(
        !parsed.errors.is_empty(),
        "fixture must be half-typed: the statement must not parse"
    );
    let keyword = occurrences(half_typed, "chain")[0];
    assert_none("half-typed chain statement", half_typed, &parsed, keyword);
}

// --- Trivia ---

#[test]
fn comments_and_string_literals_are_trivia() {
    let source = "\
structure S {
    param w : Length = 1mm // mentions Bracket here
    param label : String = \"Foo\"
}";
    let parsed = parse_clean(source);
    let in_comment = source.find("Bracket").unwrap();
    let target = resolve_cursor(&parsed, source, in_comment);
    assert!(
        matches!(target, CursorTarget::Trivia(Trivia::Comment)),
        "expected a comment, got {target:?}"
    );
    let in_string = source.find("\"Foo\"").unwrap() + 1;
    let target = resolve_cursor(&parsed, source, in_string);
    assert!(
        matches!(target, CursorTarget::Trivia(Trivia::String)),
        "expected a string literal, got {target:?}"
    );
}

// --- None ---

#[test]
fn positions_naming_nothing_are_none() {
    let source = "\
unit meter : Length
structure S {
    param d : Length = 5meter
}";
    let parsed = parse_clean(source);
    let indentation = source.find("    param").unwrap() + 1;
    assert_none("whitespace", source, &parsed, indentation);
    let suffix = source.find("5meter").unwrap() + 1;
    assert_none("the unit suffix of `5meter`", source, &parsed, suffix);
    assert_none(
        "past the end of the file",
        source,
        &parsed,
        source.len() + 10,
    );

    let empty = parse("");
    assert_none("empty source", "", &empty, 0);
}

// --- The error-recovery tail ---

#[test]
fn a_caret_after_a_member_dot_on_incomplete_input_is_member_segment() {
    let source = "structure Foo {\n    let x = part.\n}";
    let parsed = parse(source);
    let caret = source.find("part.").unwrap() + "part.".len();
    match resolve_cursor(&parsed, source, caret) {
        CursorTarget::MemberSegment {
            base: Some(base), ..
        } => {
            assert_eq!(base.kind, ExprKind::Ident("part".to_string()));
        }
        other => panic!("expected a member segment based on `part`, got {other:?}"),
    }
}

#[test]
fn a_caret_after_a_declaration_colon_on_incomplete_input_is_an_empty_type_use() {
    let source = "structure Foo {\n    param x: \n}";
    let parsed = parse(source);
    let caret = source.find("param x: ").unwrap() + "param x: ".len();
    match resolve_cursor(&parsed, source, caret) {
        CursorTarget::TypeUse { name, .. } => assert_eq!(name, ""),
        other => panic!("expected an empty type use, got {other:?}"),
    }
}

// --- The error-recovery tail: text the parse lost ---

const LOST_IMPORTED_SUB: &str = "import parts.Hole\nstructure Assembly {\n    sub hole = Hole\n}";

#[test]
fn a_name_in_a_statement_the_parse_lost_is_a_module_level_use() {
    // (a) A paren-less construction of an imported structure.
    let source = LOST_IMPORTED_SUB;
    let parsed = parse(source);
    let hole = occurrences(source, "Hole")[1];
    assert_parse_error_spans(&parsed, hole);
    assert_module_level(source, &parsed, hole, "Hole");
    let sub = source.find("sub hole").unwrap();
    match resolve_cursor(&parsed, source, sub) {
        CursorTarget::Keyword { word } => assert_eq!(word, "sub"),
        other => panic!("expected the `sub` keyword of the lost statement, got {other:?}"),
    }

    // (b) Recovery drops only the broken statement: its siblings keep their
    // AST answers.
    let source = "\
structure Bracket {
    param w : Length = 1mm
}
structure S {
    param d : Length = 2mm
    sub b = Bracket
    let v = d
}";
    let parsed = parse(source);
    let bracket = occurrences(source, "Bracket")[1];
    assert_parse_error_spans(&parsed, bracket);
    assert_module_level(source, &parsed, bracket, "Bracket");
    let d = word_occurrences(source, "d");
    assert_eq!(d.len(), 2, "param d, the use in `let v = d`");
    assert_local(source, &parsed, d[1], "d", BindingKind::Param, d[0]);

    // (c) Top-level debris.
    let source = "structure Bracket {\n    param w : Length = 1mm\n}\nfoo Bracket bar\n";
    let parsed = parse(source);
    let bracket = occurrences(source, "Bracket")[1];
    assert_parse_error_spans(&parsed, bracket);
    assert_module_level(source, &parsed, bracket, "Bracket");
}

#[test]
fn the_lost_text_fallback_reads_only_names_inside_a_parse_error() {
    // (a) Outside every error span the fallback does not apply.
    let source = LOST_IMPORTED_SUB;
    let parsed = parse(source);
    let parts = source.find("parts").unwrap();
    assert!(
        !parse_error_spans(&parsed, parts),
        "fixture: no parse error spans the import path, got {:?}",
        parsed.errors
    );
    assert_none(
        "the import path outside the lost statement",
        source,
        &parsed,
        parts,
    );

    // (b) A quantity and whitespace in lost text name nothing. The number lexes
    // as its own token, so the error starts at the unit suffix: the probe sits
    // there, where the byte-based word under the cursor is still `5mm`.
    let source = "structure S {\n    sub b = 5mm Bracket\n}";
    let parsed = parse(source);
    let suffix = source.find("5mm").unwrap() + "5".len();
    let space = suffix + "mm".len();
    assert_parse_error_spans(&parsed, suffix);
    assert_parse_error_spans(&parsed, space);
    assert_none(
        "the unit suffix of `5mm` in lost text",
        source,
        &parsed,
        suffix,
    );
    assert_none("the space after `5mm` in lost text", source, &parsed, space);

    // (c) A keyword spelling in lost text: the parse cannot tell keyword from
    // identifier there.
    let source = "structure S {\n    sub b = chain\n}";
    let parsed = parse(source);
    let chain = word_occurrences(source, "chain")[0];
    assert_parse_error_spans(&parsed, chain);
    assert_none("`chain` in lost text", source, &parsed, chain);
}

#[test]
fn lost_to_recovery_holds_inside_a_recovery_error_span_and_nowhere_else() {
    // A recovery error's span is half-open: its start byte is lost text, its
    // end byte is not.
    let parsed = parse(LOST_IMPORTED_SUB);
    let [error] = parsed.errors.as_slice() else {
        panic!(
            "fixture: one parse error, the lost statement, got {:?}",
            parsed.errors
        );
    };
    let (start, end) = (error.span.start as usize, error.span.end as usize);
    assert!(start < end, "fixture: the error spans text, got {error:?}");
    assert!(lost_to_recovery(&parsed, start), "the span's start byte");
    assert!(lost_to_recovery(&parsed, end - 1), "the span's last byte");
    assert!(!lost_to_recovery(&parsed, end), "the span's end byte");

    // A zero-width error span, as the half-typed `chain a ->` leaves, holds
    // no offset.
    let half_typed = "structure def S {\n    param a : Length = 1mm\n    chain a ->\n}\n";
    let parsed = parse(half_typed);
    let zero_width = parsed
        .errors
        .iter()
        .find(|error| error.span.start == error.span.end)
        .unwrap_or_else(|| panic!("fixture: a zero-width error span, got {:?}", parsed.errors));
    assert!(
        !lost_to_recovery(&parsed, zero_width.span.start as usize),
        "a zero-width error span at {:?}",
        zero_width.span
    );

    // A clean parse loses nothing anywhere.
    let clean = "structure S {\n    param d : Length = 2mm\n    let v = d\n}";
    let parsed = parse_clean(clean);
    for offset in 0..=clean.len() {
        assert!(
            !lost_to_recovery(&parsed, offset),
            "clean parse at {offset}"
        );
    }
}

#[test]
fn a_member_continuation_ambiguity_is_no_lost_text() {
    let source = MEMBER_CONTINUATION_SRC;
    let parsed = parse(source);
    let b = word_occurrences(source, "b");
    assert_eq!(b.len(), 2, "param b, the row-leading use");
    assert!(
        parsed
            .errors
            .iter()
            .all(|error| error.kind == ParseErrorKind::MemberContinuationAmbiguity),
        "fixture: a clean tree, so only continuation errors, got {:?}",
        parsed.errors
    );
    assert_parse_error_spans(&parsed, b[1]);

    assert!(
        !lost_to_recovery(&parsed, b[1]),
        "the joined row is in the AST, so nothing was lost"
    );
    assert_local(source, &parsed, b[1], "b", BindingKind::Param, b[0]);
}

// --- typing_anchor ---

#[test]
fn typing_anchor_is_the_start_of_the_identifier_ending_at_the_caret() {
    let source = "structure Foo {\n    let x = part.dia\n}";
    let segment = source.find("dia").unwrap();
    assert_eq!(typing_anchor(source, segment + "dia".len()), segment);

    let spaced = "structure Foo {\n    let x = part. \n}";
    let caret = spaced.find("part. ").unwrap() + "part. ".len();
    assert_eq!(typing_anchor(spaced, caret), caret);
}

// --- ValueUse: declaration and expression binders ---

#[test]
fn a_fn_param_shadows_a_same_named_top_level_fn_in_its_body() {
    // #7607 case 1.
    let source = "fn f(area: Length) -> Length { area }\nfn area(x: Length) -> Length { x }";
    let parsed = parse_clean(source);
    let area = word_occurrences(source, "area");
    assert_eq!(area[0], 5, "fixture: the parameter token starts at byte 5");
    assert_local(source, &parsed, area[1], "area", BindingKind::FnParam, 5);
    assert_local(source, &parsed, 5, "area", BindingKind::FnParam, 5);
    match resolve_cursor(&parsed, source, area[2]) {
        CursorTarget::DeclName { decl } => assert_eq!(decl.name, "area"),
        other => panic!("expected the declaration name of `fn area`, got {other:?}"),
    }
}

#[test]
fn a_lambda_param_shadows_a_same_named_top_level_fn_in_its_body() {
    // #7607 case 2.
    let source = "fn zed(x: Length) -> Length { x }\nfield def temp : Point3 -> Real { source = analytical { |zed| zed } }";
    let parsed = parse_clean(source);
    let zed = word_occurrences(source, "zed");
    assert_local(
        source,
        &parsed,
        zed[2],
        "zed",
        BindingKind::LambdaParam,
        zed[1],
    );
}

#[test]
fn a_lambda_param_shadows_an_entity_param_only_inside_the_lambda() {
    let source = "\
structure S {
    param x : Real = 1
    let f = |x| x * 2
    let y = x
}";
    let parsed = parse_clean(source);
    let x = word_occurrences(source, "x");
    assert_local(source, &parsed, x[2], "x", BindingKind::LambdaParam, x[1]);
    assert_local(source, &parsed, x[3], "x", BindingKind::Param, x[0]);
}

#[test]
fn a_quantifier_variable_binds_in_its_predicate_but_not_its_collection() {
    let source = "\
structure S {
    param x : Real = 0
    constraint forall x in [x, 2]: x > 0
}";
    let parsed = parse_clean(source);
    let x = word_occurrences(source, "x");
    assert_local(source, &parsed, x[2], "x", BindingKind::Param, x[0]);
    assert_local(source, &parsed, x[3], "x", BindingKind::QuantifierVar, x[1]);
}

#[test]
fn a_fn_body_let_after_a_same_named_param_wins_for_the_result() {
    let source = "fn f(x: Length) -> Length { let x = 2mm ; x }";
    let parsed = parse_clean(source);
    let x = word_occurrences(source, "x");
    assert_local(source, &parsed, x[2], "x", BindingKind::FnLet, x[1]);
}

#[test]
fn joint_constraint_def_and_purpose_params_bind_in_their_bodies() {
    let joint = "joint ball(c: Point, d: Point) with orientation: Orientation = coincident(c, d)";
    let parsed = parse_clean(joint);
    let c = word_occurrences(joint, "c");
    assert_local(joint, &parsed, c[1], "c", BindingKind::JointParam, c[0]);

    let constraint = "constraint def Wall {\n    param t : Length\n    t > 1mm\n}";
    let parsed = parse_clean(constraint);
    let t = word_occurrences(constraint, "t");
    assert_local(
        constraint,
        &parsed,
        t[1],
        "t",
        BindingKind::ConstraintParam,
        t[0],
    );

    let purpose = "purpose lightweight(subject : Structure) { minimize subject.mass }";
    let parsed = parse_clean(purpose);
    let subject = word_occurrences(purpose, "subject");
    assert_local(
        purpose,
        &parsed,
        subject[1],
        "subject",
        BindingKind::PurposeParam,
        subject[0],
    );
}

#[test]
fn a_match_arm_binder_binds_only_in_its_own_arm() {
    let source = "\
structure S {
    let area = match outline {
        Circle { radius: r } => r,
        Rect { width: w, height: h } => r
    }
}";
    let parsed = parse_clean(source);
    let r = word_occurrences(source, "r");
    assert_local(source, &parsed, r[1], "r", BindingKind::MatchBinder, r[0]);
    assert_module_level(source, &parsed, r[2], "r");
}

#[test]
fn an_associated_fn_body_sees_its_own_params_but_not_the_trait_members() {
    let source = "\
trait Shape {
    param side : Length
    fn area(self, k: Real) -> Length { side * k }
}";
    let parsed = parse_clean(source);
    let k = word_occurrences(source, "k");
    assert_local(source, &parsed, k[1], "k", BindingKind::FnParam, k[0]);
    let side = word_occurrences(source, "side");
    assert_module_level(source, &parsed, side[1], "side");
}

// --- The word under the cursor ---

const WORD_FIXTURE: &str = "\
structure S {
    param width : Length = 80mm
    let fillet_radius = width * 2
    constraint fillet_radius > width
}";

/// The token of the value use the cursor at `offset` is on.
fn value_use_token(source: &str, parsed: &ParsedModule, offset: usize) -> SourceSpan {
    match resolve_cursor(parsed, source, offset) {
        CursorTarget::ValueUse { binding: _, token } => token,
        other => panic!("expected a value use at {offset}, got {other:?}"),
    }
}

#[test]
fn every_byte_of_an_identifier_names_its_whole_token() {
    let parsed = parse_clean(WORD_FIXTURE);
    for start in word_occurrences(WORD_FIXTURE, "fillet_radius") {
        let token = span_of(start, "fillet_radius");
        let last = start + "fillet_radius".len() - 1;
        for offset in [start, start + "fillet".len(), last] {
            assert_eq!(
                value_use_token(WORD_FIXTURE, &parsed, offset),
                token,
                "token at {offset}"
            );
        }
    }
}

#[test]
fn every_byte_of_a_keyword_names_the_keyword() {
    let parsed = parse_clean(WORD_FIXTURE);
    let start = WORD_FIXTURE.find("param").unwrap();
    for offset in [start, start + 2, start + "param".len() - 1] {
        match resolve_cursor(&parsed, WORD_FIXTURE, offset) {
            CursorTarget::Keyword { word } => assert_eq!(word, "param"),
            other => panic!("expected the keyword `param` at {offset}, got {other:?}"),
        }
    }
}

#[test]
fn bytes_outside_every_identifier_name_nothing() {
    let parsed = parse_clean(WORD_FIXTURE);
    let space = WORD_FIXTURE.find(" > ").unwrap();
    assert_none("the space before `>`", WORD_FIXTURE, &parsed, space);
    assert_none("the `>` operator", WORD_FIXTURE, &parsed, space + 1);
    let quantity = WORD_FIXTURE.find("80mm").unwrap();
    assert_none("the digits of `80mm`", WORD_FIXTURE, &parsed, quantity);
    let end = WORD_FIXTURE.len();
    assert_none("the end of the file", WORD_FIXTURE, &parsed, end);
    assert_none("past the end of the file", WORD_FIXTURE, &parsed, end + 100);
}
