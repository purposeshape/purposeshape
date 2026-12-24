//! Parse-only pins for `crate::param_default`, including the fixture premises
//! the live rail-lengthening and slider gates depend on (PRD
//! `docs/prds/v0_6/ai-native-editing.md` §7.1).

use reify_ast::{MemberDecl, ParsedModule};
use reify_core::{ModulePath, ValueCellId};

use crate::param_default::{entity_members, param_default_expr, param_default_literal};

const PRINTER_RI: &str = include_str!("../../../../prj/printer_v01/printer.ri");
const SLIDER_WRITE_BACK_RI: &str = include_str!("../../../test/fixtures/slider_write_back.ri");

const SYNTHETIC: &str = "structure def Part {
    param width: Length = 120mm // note
    let half = width / 2
    param bare : Length
}
occurrence def Machining { param feed_rate : Real = 100 }
";

/// The parse `engine.rs::parse_entry` runs: no compile, no evaluation.
fn parse(source: &str, stem: &str) -> ParsedModule {
    let parsed = reify_compiler::parse_with_stdlib(source, ModulePath::single(stem));
    assert!(
        parsed.errors.is_empty(),
        "{stem}: parse errors: {:?}",
        parsed.errors
    );
    parsed
}

fn cell(id: &str) -> ValueCellId {
    id.parse::<ValueCellId>()
        .unwrap_or_else(|e| panic!("{id}: not a cell id: {e}"))
}

// ─── (a) synthetic sources ──────────────────────────────────────────────────

#[test]
fn literal_is_the_default_expression_only() {
    let parsed = parse(SYNTHETIC, "part");
    // Never the `=`, never the trailing comment.
    assert_eq!(
        param_default_literal(&parsed, SYNTHETIC, &cell("Part.width")),
        Some("120mm")
    );
}

#[test]
fn expr_and_literal_agree_on_the_span() {
    let parsed = parse(SYNTHETIC, "part");
    let expr = param_default_expr(&parsed, &cell("Part.width")).expect("Part.width has a default");
    assert_eq!(
        &SYNTHETIC[expr.span.start as usize..expr.span.end as usize],
        "120mm"
    );
}

#[test]
fn an_occurrence_member_resolves() {
    let parsed = parse(SYNTHETIC, "part");
    assert_eq!(
        param_default_literal(&parsed, SYNTHETIC, &cell("Machining.feed_rate")),
        Some("100")
    );
}

#[test]
fn non_rewritable_cells_read_none() {
    let parsed = parse(SYNTHETIC, "part");
    for id in ["Nosuch.width", "Part.nosuch", "Part.half", "Part.bare"] {
        assert_eq!(
            param_default_literal(&parsed, SYNTHETIC, &cell(id)),
            None,
            "{id}"
        );
        assert!(param_default_expr(&parsed, &cell(id)).is_none(), "{id}");
    }
}

#[test]
fn entity_members_covers_structures_and_occurrences_only() {
    let parsed = parse(SYNTHETIC, "part");
    assert_eq!(
        entity_members(&parsed, "Part").map(<[MemberDecl]>::len),
        Some(3)
    );
    assert_eq!(
        entity_members(&parsed, "Machining").map(<[MemberDecl]>::len),
        Some(1)
    );
    assert!(entity_members(&parsed, "Nosuch").is_none());
}

// ─── (b) premise pins over the tracked fixtures ─────────────────────────────

#[test]
fn printer_rail_cells_carry_the_rewritable_literal() {
    let parsed = parse(PRINTER_RI, "printer");
    // The rail gate's two edits rewrite these literals through reify_set_parameter.
    for id in ["CoreXY.y_rail_len", "AFrame.rail_span_m"] {
        assert_eq!(
            param_default_literal(&parsed, PRINTER_RI, &cell(id)),
            Some("800mm"),
            "{id}"
        );
    }
}

#[test]
fn printer_x_rail_len_is_a_let() {
    let parsed = parse(PRINTER_RI, "printer");
    // B7's no-default refusal subject: a let, so it has no rewritable default.
    assert_eq!(
        param_default_literal(&parsed, PRINTER_RI, &cell("CoreXY.x_rail_len")),
        None
    );
    let members = entity_members(&parsed, "CoreXY").expect("printer.ri declares CoreXY");
    assert!(
        members
            .iter()
            .any(|m| matches!(m, MemberDecl::Let(l) if l.name == "x_rail_len")),
        "CoreXY.x_rail_len must stay a `let` member"
    );
}

#[test]
fn slider_write_back_width_carries_the_rewritable_literal() {
    let parsed = parse(SLIDER_WRITE_BACK_RI, "slider_write_back");
    // The slider gate's write-back precondition (task 7680).
    assert_eq!(
        param_default_literal(
            &parsed,
            SLIDER_WRITE_BACK_RI,
            &cell("SliderWriteBack.width")
        ),
        Some("40mm")
    );
}
