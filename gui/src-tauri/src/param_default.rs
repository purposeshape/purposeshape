//! Parse-level param-default resolution: which top-level declaration a cell id
//! names, and the default expression (and its source text) of that cell's
//! param.
//!
//! Pure functions over a [`reify_ast::ParsedModule`]: no compile, no
//! evaluation, no engine state. `EngineSession`'s write-back
//! (`resolve_param_default_expr`, `resolve_rewritable_default_span`) and its
//! `cell_declaration` read both resolve through here, and the parse-only
//! fixture pins in `tests/param_default_tests.rs` run the same functions, so
//! the span the write-back splices, the literal the read reports and the
//! literal CI pins cannot disagree. They share the write-back's literal
//! admission rule too ([`admit_rewritable_literal`]), so the read never reports
//! a default the write would refuse to rewrite.

use reify_ast::{Declaration, Expr, ExprKind, MemberDecl, ParsedModule, UnitExpr};
use reify_core::ValueCellId;

/// The members of the top-level `structure def` or `occurrence def` named
/// `entity`, or `None` when the module declares no such entity.
///
/// This is the ONE home of the entity-bearing variant set, `Structure |
/// Occurrence`. It is deliberately identical to
/// `reify_eval::source_location::find_parsed_decl_containing_offset`, whose own
/// doc calls out that a single shared variant list is what keeps these
/// traversals from drifting when a new `Declaration` variant is added. The
/// OTHER two member-bearing top-level declarations, `TraitDecl` and
/// `PurposeDef` (which additionally nests `structures: Vec<StructureDef>`), are
/// deliberately out of reach, matching that same helper: neither is an entity
/// a `cell_id` names, so reaching into them could only produce a span
/// belonging to a different declaration than the caller asked about.
pub fn entity_members<'a>(parsed: &'a ParsedModule, entity: &str) -> Option<&'a [MemberDecl]> {
    parsed.declarations.iter().find_map(|decl| match decl {
        Declaration::Structure(s) if s.name == entity => Some(s.members.as_slice()),
        Declaration::Occurrence(o) if o.name == entity => Some(o.members.as_slice()),
        _ => None,
    })
}

/// The default EXPRESSION of the param `cell` names, or `None` when there is
/// no single rewritable default: the entity is not declared here (see
/// [`entity_members`]), or the member is not a param, has no default, is
/// declared more than once, or lives in a port body (the refusal rules of
/// [`reify_ast::find_param_default_expr`]).
pub fn param_default_expr<'a>(parsed: &'a ParsedModule, cell: &ValueCellId) -> Option<&'a Expr> {
    entity_members(parsed, &cell.entity)
        .and_then(|members| reify_ast::find_param_default_expr(members, &cell.member))
}

/// The source text of [`param_default_expr`]'s expression: exactly the range a
/// write-back splices, never the `param … =` prefix or a trailing comment.
///
/// A default [`admit_rewritable_literal`] refuses also reads `None`, so a
/// `Some` is exactly the span the write-back's source half would splice.
///
/// `source` must be the text `parsed` was parsed from. Span offsets are bytes,
/// and a span that does not fall on `source`'s char boundaries reads `None`
/// rather than panicking.
pub fn param_default_literal<'a>(
    parsed: &ParsedModule,
    source: &'a str,
    cell: &ValueCellId,
) -> Option<&'a str> {
    let expr = param_default_expr(parsed, cell)?;
    admit_rewritable_literal(expr).ok()?;
    source.get(expr.span.start as usize..expr.span.end as usize)
}

/// Why [`admit_rewritable_literal`] refused a param default.
#[derive(Debug)]
pub enum UnrewritableDefault<'a> {
    /// The default is not a literal: a formula, a name, a call, `auto`, …
    NotALiteral(&'a ExprKind),
    /// The default is a quantity literal whose unit the write-back cannot
    /// re-emit (see [`unit_is_emittable_as_written`]).
    UnemittableUnit(&'a UnitExpr),
}

/// Whether the write-back may splice a new literal over `expr`, a param's
/// default expression.
///
/// The ONE home of the INV-GUI-3 admission rule: a number, string or bool
/// literal is admitted, and a quantity literal is admitted when its unit is
/// one the write-back can re-emit. Anything else is refused, because
/// overwriting a formula or an `auto` with a constant silently destroys the
/// relationship it encodes (see `EngineSession::apply_param_to_source`).
/// `reify_ast::find_param_default_expr`'s doc assigns this policy to the GUI,
/// which is why it lives here. The write-back
/// (`EngineSession::resolve_rewritable_default_span`) turns each refusal into
/// its discriminated message; [`param_default_literal`] reads `None` for it.
///
/// A number or quantity literal may carry one leading `-`: the grammar's number
/// literals are unsigned, so the `-5mm` the write-back itself emits for a
/// negative value parses as a unary `-` over `5mm`. Any other unary form
/// (`-width`, `--5mm`, `!flag`) is not a literal.
pub fn admit_rewritable_literal(expr: &Expr) -> Result<(), UnrewritableDefault<'_>> {
    match &expr.kind {
        ExprKind::QuantityLiteral { unit, .. } => {
            if unit_is_emittable_as_written(unit) {
                Ok(())
            } else {
                Err(UnrewritableDefault::UnemittableUnit(unit))
            }
        }
        ExprKind::NumberLiteral { .. } | ExprKind::StringLiteral(_) | ExprKind::BoolLiteral(_) => {
            Ok(())
        }
        ExprKind::UnOp { op, operand }
            if op == "-"
                && matches!(
                    operand.kind,
                    ExprKind::NumberLiteral { .. } | ExprKind::QuantityLiteral { .. }
                ) =>
        {
            admit_rewritable_literal(operand)
        }
        other => Err(UnrewritableDefault::NotALiteral(other)),
    }
}

/// Reports whether a quantity literal's `unit` is one
/// `EngineSession::apply_param_to_source` can write back WITHOUT changing the
/// unit vocabulary the user authored — i.e. a bare symbol that
/// [`reify_core::units::unit_symbol_to_si`] resolves.
///
/// The write-back's serializer, `reify_ir::value_to_ri_literal_with_unit`,
/// validates its `preferred_unit` hint against the BUILT-IN table only: bare
/// `mm`/`m`/`in`/`deg`/… and nothing else. User-declared units (`unit mil :
/// Length = 0.0000254`, or `km` and `ft` out of `std.units`) live exclusively
/// in the compiler's per-module `UnitRegistry`, which that layer deliberately
/// has no view of. A hint it cannot resolve is silently DROPPED and the value
/// goes out on the canonical ladder instead — so without this gate, tweaking
/// `param thickness: Length = 200mil` would rewrite it as `5.08mm`. The number
/// is right; the vocabulary the user chose for their own document is gone, and
/// nothing told them.
///
/// That is the same class of silent destruction the non-literal gate exists to
/// prevent (see `EngineSession::apply_param_to_source`), so it gets the same
/// answer: REFUSE, with a discriminated message δ can surface, rather than
/// canonicalize behind the user's back. Compound unit expressions are refused
/// too, for one of two reasons depending on the dimension. Where the emitter
/// can spell the dimension from built-in symbols (`g/cm^3`, `mm^2`) it never
/// consults the hint, so `5g/cm^3` would come back as `5000kg/m^3`: the same
/// vocabulary loss. Where the dimension's spelling needs an import (`kN*m` is
/// an Energy, `N/mm^2` a Pressure) the emitter writes nothing at all, so the
/// edit would only be rejected one phase later with a much vaguer message.
///
/// This is a LIMITATION of the emitter, not a policy: the day
/// `value_to_ri_literal_with_unit` can resolve a hint through the compiled
/// module's `UnitRegistry`, this gate should widen to match rather than stay.
fn unit_is_emittable_as_written(unit: &UnitExpr) -> bool {
    match unit {
        UnitExpr::Unit(symbol) => reify_core::units::unit_symbol_to_si(symbol).is_some(),
        UnitExpr::Mul(..) | UnitExpr::Div(..) | UnitExpr::Pow(..) => false,
    }
}
