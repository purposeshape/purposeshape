//! Parse-only pins for `crate::param_default`, including the fixture premises
//! the live rail-lengthening and slider gates depend on (PRD
//! `docs/prds/v0_6/ai-native-editing.md` §7.1).

use reify_ast::{MemberDecl, ParsedModule};
use reify_core::{ModulePath, ValueCellId};

use crate::param_default::{
    UnrewritableDefault, admit_rewritable_literal, entity_members, param_default_expr,
    param_default_literal,
};

const PRINTER_RI: &str = include_str!("../../../../prj/printer_v01/printer.ri");
const SLIDER_WRITE_BACK_RI: &str = include_str!("../../../test/fixtures/slider_write_back.ri");

const SYNTHETIC: &str = "structure def Part {
    param width: Length = 120mm // note
    let half = width / 2
    param bare : Length
}
occurrence def Machining { param feed_rate : Real = 100 }
trait Sealed { param color : Int = 3 }
purpose robust(subject : Structure) {
    let margin = 2
    structure def Inner { param depth : Length = 7mm }
}
";

/// Member-bearing declarations [`entity_members`] must NOT reach, each holding
/// a param with a literal default that would read `Some` if it did: a trait,
/// a purpose (by its own name), and a structure nested in that purpose.
const UNREACHED_ENTITIES: [(&str, &str); 3] = [
    ("Sealed", "Sealed.color"),
    ("robust", "robust.margin"),
    ("Inner", "Inner.depth"),
];

/// Default shapes the write-back refuses or admits, unsigned and signed. Only
/// ever parsed, never compiled, so a default may be ill-typed (`!3`).
const DEFAULT_SHAPES: &str = r#"unit mil : Length = 0.0000254
structure def Part {
    param width: Length = 80mm
    param computed: Length = width * 2
    param aliased: Length = width
    param scaled: Length = abs(width)
    param solved: Length = auto
    param thickness: Length = 200mil
    param flag: Bool = true
    param label: String = "unset"
    param count: Int = 4
    param ratio: Real = 0.5
    param offset: Length = -5mm
    param shift: Int = -3
    param bias: Real = -0.5
    param negated: Length = -width
    param twice: Length = --5mm
    param inverted: Int = !3
    param thin: Length = -200mil
}
"#;

/// The defaults the write-back admits, with the text each reads: a signed
/// number reads its sign too, because the splice replaces it.
const ADMITTED: [(&str, &str); 8] = [
    ("Part.width", "80mm"),
    ("Part.flag", "true"),
    ("Part.label", "\"unset\""),
    ("Part.count", "4"),
    ("Part.ratio", "0.5"),
    ("Part.offset", "-5mm"),
    ("Part.shift", "-3"),
    ("Part.bias", "-0.5"),
];

/// Defaults that are not literals: a formula, a name, a call, `auto`, and the
/// unary forms other than one `-` over a number (`-width`, `--5mm`, `!3`).
const NOT_A_LITERAL: [&str; 7] = [
    "Part.computed",
    "Part.aliased",
    "Part.scaled",
    "Part.solved",
    "Part.negated",
    "Part.twice",
    "Part.inverted",
];

/// Literals, unsigned and signed, in a module-declared unit the emitter cannot
/// re-emit.
const UNEMITTABLE_UNIT: [&str; 2] = ["Part.thickness", "Part.thin"];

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

    // The exclusion is exercised, not just documented: a trait, a purpose and
    // a structure nested in a purpose are declared above, each with a literal
    // default, and none of them is reached.
    for (entity, id) in UNREACHED_ENTITIES {
        assert!(entity_members(&parsed, entity).is_none(), "{entity}");
        assert_eq!(
            param_default_literal(&parsed, SYNTHETIC, &cell(id)),
            None,
            "{id}"
        );
    }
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

// ─── (c) the write-back's literal admission ─────────────────────────────────

/// Reproduces defect `review:12441:2677c705f530`: a default reify_set_parameter
/// refuses (a formula, a name, a call, `auto`, an unemittable unit) has a
/// default expression but reads no literal.
#[test]
fn a_default_the_write_back_refuses_reads_no_literal() {
    let parsed = parse(DEFAULT_SHAPES, "part");
    for id in NOT_A_LITERAL.into_iter().chain(UNEMITTABLE_UNIT) {
        // The walk finds it; admission is what refuses it.
        assert!(param_default_expr(&parsed, &cell(id)).is_some(), "{id}");
        assert_eq!(
            param_default_literal(&parsed, DEFAULT_SHAPES, &cell(id)),
            None,
            "{id}"
        );
    }
}

/// Reproduces defect `review:12441:2677c705f530`: every literal kind the
/// write-back admits still reads its text.
#[test]
fn every_admitted_literal_kind_reads_its_text() {
    let parsed = parse(DEFAULT_SHAPES, "part");
    for (id, text) in ADMITTED {
        assert_eq!(
            param_default_literal(&parsed, DEFAULT_SHAPES, &cell(id)),
            Some(text),
            "{id}"
        );
    }
}

/// Reproduces defect `review:12441:2677c705f530`: admission sorts the
/// write-back's two refusals apart, not-a-literal from unemittable-unit.
#[test]
fn admission_sorts_the_two_refusals() {
    let parsed = parse(DEFAULT_SHAPES, "part");
    let default_of = |id: &str| {
        param_default_expr(&parsed, &cell(id)).unwrap_or_else(|| panic!("{id} has a default"))
    };
    for (id, _) in ADMITTED {
        assert!(admit_rewritable_literal(default_of(id)).is_ok(), "{id}");
    }
    for id in NOT_A_LITERAL {
        assert!(
            matches!(
                admit_rewritable_literal(default_of(id)),
                Err(UnrewritableDefault::NotALiteral(_))
            ),
            "{id}"
        );
    }
    for id in UNEMITTABLE_UNIT {
        assert!(
            matches!(
                admit_rewritable_literal(default_of(id)),
                Err(UnrewritableDefault::UnemittableUnit(_))
            ),
            "{id}"
        );
    }
}
