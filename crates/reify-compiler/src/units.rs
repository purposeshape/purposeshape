use std::collections::HashMap;

use reify_core::{
    ContentHash, Diagnostic, DiagnosticCode, DiagnosticLabel, DimensionVector, SourceSpan,
};
use reify_ir::Value;

use crate::types::CompiledUnit;

// --- Unit conversion ---

/// Convert a unit string and value to an SI-based `Value::Scalar`.
/// Returns `None` if the unit is unrecognized.
///
/// Delegates to [`reify_core::units::unit_symbol_to_si`] — the single
/// source-of-truth table shared with reify-stdlib's runtime
/// `parse_length`/`parse_length_r` (task #4535). Do not re-inline the match
/// arms here; edit the core table instead so both call sites stay in sync.
pub(crate) fn unit_to_scalar(value: f64, unit: &str) -> Option<(Value, DimensionVector)> {
    let (factor, dimension) = reify_core::units::unit_symbol_to_si(unit)?;
    Some((
        Value::Scalar {
            si_value: value * factor,
            dimension,
        },
        dimension,
    ))
}

// --- Unit registry ---

/// Internal unit entry — stored in the registry during compilation.
#[derive(Debug, Clone)]
pub struct UnitEntry {
    pub name: String,
    pub dimension: DimensionVector,
    /// SI conversion factor: si_value = value * factor.
    pub factor: f64,
    /// Additive offset for affine units (e.g., °C→K): si_value = value * factor + offset.
    pub offset: Option<f64>,
    pub is_pub: bool,
    pub span: SourceSpan,
    pub content_hash: ContentHash,
    /// Display path of the module that introduced this unit via prelude seeding,
    /// e.g. "std/units" or "dep". `None` for units declared in the current module.
    pub source_module: Option<String>,
}

impl UnitEntry {
    /// Construct a `UnitEntry` for prelude-seeded units.
    ///
    /// Bakes in `SourceSpan::prelude()` (so `is_prelude()` checks and
    /// diagnostic labels behave correctly) and the originating module's
    /// display path. The six shared fields are copied from `cu`.
    pub fn from_compiled_for_prelude(cu: &CompiledUnit, source_module: String) -> UnitEntry {
        UnitEntry {
            name: cu.name.clone(),
            dimension: cu.dimension,
            factor: cu.factor,
            offset: cu.offset,
            is_pub: cu.is_pub,
            span: SourceSpan::prelude(),
            content_hash: cu.content_hash,
            source_module: Some(source_module),
        }
    }
}

/// Registry mapping unit names to compiled unit entries.
/// Built incrementally during the unit pre-pass so later units can reference earlier ones.
pub struct UnitRegistry {
    entries: HashMap<String, UnitEntry>,
}

impl UnitRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        UnitRegistry {
            entries: HashMap::new(),
        }
    }

    /// Register a unit entry. Returns `Err(entry)` if the name is already registered.
    pub fn register(&mut self, entry: UnitEntry) -> Result<(), Box<UnitEntry>> {
        if self.entries.contains_key(&entry.name) {
            Err(Box::new(entry))
        } else {
            self.entries.insert(entry.name.clone(), entry);
            Ok(())
        }
    }

    /// Seed a prelude unit entry into the registry.
    ///
    /// Used to pre-populate the registry with units from prelude modules
    /// before processing module-local declarations. Duplicate prelude entries
    /// resolve first-wins, the `crate::name_env` rule: a later entry of an
    /// already-seeded name is ignored.
    pub fn seed_prelude_unit(&mut self, entry: UnitEntry) {
        self.entries.entry(entry.name.clone()).or_insert(entry);
    }

    /// Look up a unit by name.
    pub fn lookup(&self, name: &str) -> Option<&UnitEntry> {
        self.entries.get(name)
    }
}

impl Default for UnitRegistry {
    fn default() -> Self {
        UnitRegistry::new()
    }
}

// --- UnitExpr resolver (task 3803 / PRD §4.2) ---

/// Why a quantity literal's unit failed to resolve.
///
/// [`resolve_unit_expr`] returns it when a `UnitExpr` cannot be folded, and
/// `expr.rs` builds an [`UnitResolveError::UnknownUnit`] directly for a bare
/// literal such as `5xyz`; both render through the compiler's
/// `unit_resolve_error_to_diagnostic`.
///
/// All variants carry the *use-site* `span` that was threaded into the call —
/// the `UnitExpr` AST nodes carry no spans of their own, and the §3.1
/// contiguity invariant means the entire unit-expression is one source region.
#[derive(Debug, PartialEq)]
pub enum UnitResolveError {
    /// The unit name is in neither the module's unit registry nor the builtin
    /// unit table.
    UnknownUnit { name: String, span: SourceSpan },
    /// The unit has an additive offset (`UnitEntry.offset.is_some()`) and
    /// therefore cannot be used inside a compound expression.  Route bare
    /// affine literals (e.g. `20degC`) through the existing
    /// `lookup_unit_in_registry` / `unit_to_scalar` standalone path.
    AffineUnitInCompound { name: String, span: SourceSpan },
    /// The exponent in a `Pow` node fails [`reify_core::unit_exponent_in_range`]
    /// (numerator and denominator each within `i8`), the one bound a unit
    /// expression's exponent may carry, shared with the `.ri` emitter.
    ExponentOutOfRange {
        exponent: reify_core::Rational,
        span: SourceSpan,
    },
    /// Folding the expression overflows a slot of the resulting
    /// [`DimensionVector`] even though each written exponent is in range
    /// (`m^127^127^127`, or `m^1/127*m^1/126*m^1/125` whose Length exponent
    /// needs a denominator of 2000250).
    DimensionOverflow { span: SourceSpan },
}

/// Convert a [`UnitResolveError`] into a user-facing [`Diagnostic`].
///
/// Centralises diagnostic messaging for compound unit resolution failures so
/// that both call sites (`expr.rs` and `type_resolution.rs`) emit consistent
/// error messages, and each `UnitResolveError` variant is handled in exactly
/// one place. `expr.rs` also renders a bare quantity literal's unknown unit
/// through here, so `5xyz` and `5xyz/m` report it identically.
///
/// The span embedded in each error variant is used as the diagnostic label
/// location — it equals the `expr.span` threaded into `resolve_unit_expr` at
/// the call site, which covers the entire quantity literal source region.
///
/// Each arm carries its own [`DiagnosticCode`], so consumers filter unit
/// resolution failures by code rather than by message text.
pub(crate) fn unit_resolve_error_to_diagnostic(err: &UnitResolveError) -> Diagnostic {
    match err {
        UnitResolveError::UnknownUnit { name, span } => {
            Diagnostic::error(format!("unknown unit: {}", name))
                .with_code(DiagnosticCode::UnknownUnit)
                .with_label(DiagnosticLabel::new(*span, "unrecognized unit"))
        }

        UnitResolveError::AffineUnitInCompound { name, span } => Diagnostic::error(format!(
            "affine (offset) unit '{}' cannot be used in a compound unit expression",
            name
        ))
        .with_code(DiagnosticCode::AffineUnitInCompound)
        .with_label(DiagnosticLabel::new(*span, "affine unit in compound")),

        UnitResolveError::ExponentOutOfRange { exponent, span } => {
            Diagnostic::error(format!("unit exponent {} out of range", exponent))
                .with_code(DiagnosticCode::UnitExponentOutOfRange)
                .with_label(DiagnosticLabel::new(*span, "exponent out of range"))
        }

        UnitResolveError::DimensionOverflow { span } => Diagnostic::error(
            "the unit expression's combined dimension has an exponent out of range",
        )
        .with_code(DiagnosticCode::UnitDimensionOverflow)
        .with_label(DiagnosticLabel::new(
            *span,
            "dimension exponent out of range",
        )),
    }
}

/// One unit atom's SI conversion: `si_value = value * factor + offset.unwrap_or(0.0)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct UnitAtom {
    pub(crate) factor: f64,
    pub(crate) dimension: DimensionVector,
    pub(crate) offset: Option<f64>,
}

/// Resolve one unit name the way a bare quantity literal does: the module's
/// unit registry first, then the builtin unit table, which every module sees
/// with no import (NS-V1). A compound unit's factors resolve by this same rule,
/// so `7850kg/m^3` needs no unit module just as `2kg` needs none.
pub(crate) fn lookup_unit_atom(registry: &UnitRegistry, name: &str) -> Option<UnitAtom> {
    registry
        .lookup(name)
        .map(|entry| UnitAtom {
            factor: entry.factor,
            dimension: entry.dimension,
            offset: entry.offset,
        })
        .or_else(|| {
            reify_core::units::unit_symbol_to_si(name).map(|(factor, dimension)| UnitAtom {
                factor,
                dimension,
                offset: None,
            })
        })
}

/// Fold a `UnitExpr` AST node against `registry`, returning the combined
/// SI conversion factor and [`DimensionVector`] for the expression.
///
/// # Parameters
/// - `expr`     — the unit expression to evaluate (no spans stored in AST nodes)
/// - `registry` — the registry to look up atom names in, before the builtin
///   unit table (see [`lookup_unit_atom`])
/// - `span`     — the use-site source span (stamped into any error)
///
/// # Returns
/// `Ok((factor, dimension))` where `si_value = numeric_value * factor`.
///
/// # Errors
/// - [`UnitResolveError::UnknownUnit`]          — atom name neither in the
///   registry nor a builtin unit
/// - [`UnitResolveError::AffineUnitInCompound`] — affine unit in compound context
/// - [`UnitResolveError::ExponentOutOfRange`]   — `Pow` exponent outside
///   [`reify_core::unit_exponent_in_range`]
/// - [`UnitResolveError::DimensionOverflow`]    — the folded dimension overflows
///
/// # Standalone affine path
/// Bare affine literals like `20degC` must be routed through
/// `lookup_unit_in_registry` / `unit_to_scalar` (which applies the offset).
/// The ε integration task wires the bare-vs-compound routing in `expr.rs`.
pub fn resolve_unit_expr(
    expr: &reify_ast::UnitExpr,
    registry: &UnitRegistry,
    span: SourceSpan,
) -> Result<(f64, DimensionVector), UnitResolveError> {
    match expr {
        reify_ast::UnitExpr::Unit(name) => match lookup_unit_atom(registry, name) {
            None => Err(UnitResolveError::UnknownUnit {
                name: name.clone(),
                span,
            }),
            Some(UnitAtom {
                offset: Some(_), ..
            }) => Err(UnitResolveError::AffineUnitInCompound {
                name: name.clone(),
                span,
            }),
            Some(UnitAtom {
                factor, dimension, ..
            }) => Ok((factor, dimension)),
        },
        reify_ast::UnitExpr::Mul(a, b) => {
            let (fa, da) = resolve_unit_expr(a, registry, span)?;
            let (fb, db) = resolve_unit_expr(b, registry, span)?;
            let dimension = da
                .checked_mul(&db)
                .ok_or(UnitResolveError::DimensionOverflow { span })?;
            Ok((fa * fb, dimension))
        }
        reify_ast::UnitExpr::Div(a, b) => {
            let (fa, da) = resolve_unit_expr(a, registry, span)?;
            let (fb, db) = resolve_unit_expr(b, registry, span)?;
            let dimension = da
                .checked_div(&db)
                .ok_or(UnitResolveError::DimensionOverflow { span })?;
            Ok((fa / fb, dimension))
        }
        reify_ast::UnitExpr::Pow(a, exponent) => {
            let (fa, da) = resolve_unit_expr(a, registry, span)?;
            if !reify_core::unit_exponent_in_range(*exponent) {
                return Err(UnitResolveError::ExponentOutOfRange {
                    exponent: *exponent,
                    span,
                });
            }
            // `powi` keeps the integer path bit-identical to before #9236; a
            // factor-1.0 atom folds to exactly 1.0 either way (`1.0.powf(y)`).
            let factor = if exponent.den() == 1 {
                fa.powi(i32::from(exponent.num()))
            } else {
                fa.powf(f64::from(exponent.num()) / f64::from(exponent.den()))
            };
            let dimension = da
                .checked_pow_rational(*exponent)
                .ok_or(UnitResolveError::DimensionOverflow { span })?;
            Ok((factor, dimension))
        }
    }
}

#[cfg(test)]
mod tests;
