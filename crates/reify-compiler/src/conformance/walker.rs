//! Walk a param type against an arg through wrappers; emit what `conformance_accepts` decides.

use std::collections::{HashMap, HashSet};

use reify_core::direction::DIRECTION_MIGRATION_HINT;
use reify_core::{DiagnosticCode, DiagnosticLabel, DimensionVector, Type, ValueCellId};
use reify_ir::{CompiledExpr, CompiledExprKind};

use crate::conformance::call_promotion::promote_function_call_to_structure_ref;
use crate::conformance::trait_leaf::{
    check_leaf_trait_conformance, emit_leaf_conformance_for_arg_type,
};
use crate::conformance::walk_ctx::{WalkCtx, diag_at};
use crate::expr::const_numeric_value;
use crate::geometry_traits_inference::is_geometry_operand;
use crate::type_acceptance::{ArgEvidence, ArgVerdict, ParamFamily, conformance_accepts};
use crate::types::{TopologyTemplate, ValueCellKind};
use crate::unresolved_function::{EVAL_DEFERRED_BUILTIN_NAMES, is_known_builtin};

/// Walk `param_type` against `compiled_arg`, recursing into literal Option/List/Set/Map
/// wrappers. Every other pair goes to [`walk_param_against_arg_type`] with the literal
/// attached, so each leaf verdict comes from [`conformance_accepts`].
pub(super) fn walk_param_against_arg(param_type: &Type, compiled_arg: &CompiledExpr, ctx: &mut WalkCtx<'_>) {
    match (param_type, &compiled_arg.kind) {
        // Option wrapper: recurse into the inner value.
        (Type::Option(inner_p), CompiledExprKind::OptionSome(inner_a)) => {
            walk_param_against_arg(inner_p, inner_a, ctx);
        }
        // none is always valid for any Option<T> param.
        (Type::Option(_), CompiledExprKind::OptionNone) => {}
        // List wrapper: recurse on each element. Covers both user-written
        // ListLiteral (compile-time) and ReflectiveCellList (post-activation,
        // task-2458) — RCL behaves identically to ListLiteral at this layer
        // and is included so future refactors that move activation earlier
        // do not silently fall through to the type-level fallback (task-2543).
        (
            Type::List(inner_p),
            CompiledExprKind::ListLiteral(elements)
            | CompiledExprKind::ReflectiveCellList(elements),
        ) => {
            for elem in elements {
                walk_param_against_arg(inner_p, elem, ctx);
            }
        }
        // Set wrapper: recurse on each element.
        (Type::Set(inner_p), CompiledExprKind::SetLiteral(elements)) => {
            for elem in elements {
                walk_param_against_arg(inner_p, elem, ctx);
            }
        }
        // Map wrapper: recurse on both key and value positions independently.
        (Type::Map(key_p, val_p), CompiledExprKind::MapLiteral(entries)) => {
            for (key_expr, val_expr) in entries {
                walk_param_against_arg(key_p, key_expr, ctx);
                walk_param_against_arg(val_p, val_expr, ctx);
            }
        }
        // A structure call whose result type fell back to Real/Int is promoted to its
        // StructureRef, so diagnostics name the structure (e.g. 'Steel', not 'Real').
        _ => {
            let promoted =
                promote_function_call_to_structure_ref(compiled_arg, ctx.registries.templates);
            let effective_type = promoted.as_ref().unwrap_or(&compiled_arg.result_type);
            walk_param_against_arg_type(param_type, effective_type, Some(compiled_arg), ctx);
        }
    }
}

/// Emit a single `Diagnostic::error` with
/// [`DiagnosticCode::TypeNotConformingToStructureRef`] when an arg type does not
/// match a `Type::StructureRef` param (task-4584).
///
/// Modelled on [`emit_leaf_conformance_for_arg_type`]: one diagnostic, one label
/// at `ctx.span`, message names the required structure and the offending type.
pub(super) fn emit_structure_ref_mismatch(param_type: &Type, arg_type: &Type, ctx: &mut WalkCtx<'_>) {
    ctx.diagnostics.push(
        diag_at(
            ctx.severity,
            format!(
                "argument '{}' has type '{}' but param '{}' requires structure type '{}'",
                ctx.arg_name, arg_type, ctx.arg_name, param_type,
            ),
        )
        .with_code(DiagnosticCode::TypeNotConformingToStructureRef)
        .with_label(DiagnosticLabel::new(
            ctx.span,
            format!("expected '{}', got '{}'", param_type, arg_type),
        )),
    );
}

/// Emit a single `Diagnostic::error` with
/// [`DiagnosticCode::TypeNotConformingToVector`] when an arg does not conform to a
/// `Type::Vector`-typed param (task-4622): either the arg is not vector-shaped, or it is
/// `Type::Vector` with a mismatched arity (n). The verdict is [`conformance_accepts`]'s.
///
/// Modelled on [`emit_structure_ref_mismatch`]: one diagnostic, one label at `ctx.span`,
/// message names the required vector type and the offending arg type.
fn emit_vector_mismatch(param_type: &Type, arg_type: &Type, ctx: &mut WalkCtx<'_>) {
    ctx.diagnostics.push(
        diag_at(
            ctx.severity,
            format!(
                "argument '{}' has type '{}' but param '{}' requires vector type '{}'",
                ctx.arg_name, arg_type, ctx.arg_name, param_type,
            ),
        )
        .with_code(DiagnosticCode::TypeNotConformingToVector)
        .with_label(DiagnosticLabel::new(
            ctx.span,
            format!("expected '{}', got '{}'", param_type, arg_type),
        )),
    );
}

/// Emit a single diagnostic when an arg type does not match a `Type::Selector` or
/// `Type::AnySelector` param (task-4598), branching the code on the *nature* of the
/// mismatch (task 5302 α, D2):
///
/// - **Selector-kind mismatch** — a concrete `Selector(j)` arg with `j != k`, or a
///   bare `AnySelector` arg, against a single-kind `Selector(k)` param — carries
///   [`DiagnosticCode::SelectorKindMismatch`] and names the expected/found selector
///   kinds (the `SelectorKind` Display strings, e.g. `FaceSelector`/`EdgeSelector`).
///   This mirrors the fn-call param-binding path's `SelectorKindMismatch` tagging
///   (task 4581 / 4371 BT1) so the same wrong-kind error is coded uniformly in both
///   the ctor and fn-call surfaces.
/// - **Pose-vs-set** — a coordinate-pose arg (`Frame`/`Transform`/`Point`) against
///   a selector-typed param — keeps [`DiagnosticCode::ArgTypeMismatch`] but appends
///   the fixed hint substring `a coordinate pose is not a region target; select a
///   face/edge/vertex instead` (PRD §4 D2; task 4833's fixtures assert on it). A
///   message variant, not a new failure class.
/// - **Every other selector-slot mismatch** — a non-selector arg (`String`, `Int`,
///   …), or any arg against a bare `AnySelector` param — keeps
///   [`DiagnosticCode::ArgTypeMismatch`] with the plain message (the disallow-string
///   over-tag guard per 4581).
///
/// Modelled on [`emit_structure_ref_mismatch`] / [`emit_vector_mismatch`]: one
/// diagnostic, one label at `ctx.span`. No new code minted (both already exist in
/// diagnostics.rs). Severity is `ctx.severity` in BOTH branches (severity-invariant:
/// the 5302 knob governs the whole selector surface uniformly — see design decision
/// Q3/Option-A). The same-kind case (`Selector(k)` arg vs `Selector(k)` param) never
/// reaches here — the relation's `type_compatible` arm accepts it — so
/// the `j != k` guard is defensive, not load-bearing.
fn emit_selector_mismatch(param_type: &Type, arg_type: &Type, ctx: &mut WalkCtx<'_>) {
    let is_kind_mismatch = match (param_type, arg_type) {
        (Type::Selector(k), Type::Selector(j)) => j != k,
        (Type::Selector(_), Type::AnySelector) => true,
        _ => false,
    };
    if is_kind_mismatch {
        ctx.diagnostics.push(
            diag_at(
                ctx.severity,
                format!(
                    "argument '{}' has selector kind '{}' but param '{}' requires selector kind '{}'",
                    ctx.arg_name, arg_type, ctx.arg_name, param_type,
                ),
            )
            .with_code(DiagnosticCode::SelectorKindMismatch)
            .with_label(DiagnosticLabel::new(
                ctx.span,
                format!("expected '{}', got '{}'", param_type, arg_type),
            )),
        );
    } else {
        // Pose-vs-set (task 5302 α, PRD §4 D2): a coordinate pose — `Frame(n)`,
        // `Transform(n)`, or `Point { .. }` — passed to a selector-typed field is
        // a common authoring confusion (a pose locates a datum; a selector names a
        // region target). It stays `ArgTypeMismatch` (a message variant, NOT a new
        // failure class / code) but carries a fixed hint substring — the
        // deterministic string task 4833's pose-vs-set fixtures assert on
        // verbatim. Every non-pose non-selector arg (`String`, `Int`, …) keeps the
        // plain message (disallow-string over-tag guard, 4581).
        let is_pose = matches!(
            arg_type,
            Type::Frame(_) | Type::Transform(_) | Type::Point { .. }
        );
        let mut message = format!(
            "argument '{}' has type '{}' but param '{}' requires selector type '{}'",
            ctx.arg_name, arg_type, ctx.arg_name, param_type,
        );
        if is_pose {
            message.push_str(
                "; a coordinate pose is not a region target; select a face/edge/vertex instead",
            );
        }
        ctx.diagnostics.push(
            diag_at(ctx.severity, message)
                .with_code(DiagnosticCode::ArgTypeMismatch)
                .with_label(DiagnosticLabel::new(
                    ctx.span,
                    format!("expected '{}', got '{}'", param_type, arg_type),
                )),
        );
    }
}

/// Emit a single `DiagnosticCode::ArgTypeMismatch` diagnostic (at `ctx.severity`)
/// for a general concrete-leaf param/arg type mismatch (task 5302 α — the fully
/// general arg-shape pass that replaces the old silent `_` fall-through in
/// [`walk_param_against_arg_type`]).
///
/// Message shape mirrors the 4598 selector wording (`emit_selector_mismatch`):
/// `"argument 'X' has type 'A' but param 'X' requires type 'B'"`. Reused for any
/// non-wrapper / non-trait / non-selector / non-vector / non-structure leaf whose
/// arg the leaf relation ([`conformance_accepts`]) rejects for a family
/// [`emit_rejection`] routes here (String←Int, Bool←String, dimensioned-scalar
/// mismatch, a datum slot given another type, …). No new diagnostic code is
/// minted — `ArgTypeMismatch` already exists.
///
/// Some rejections append a fix hint after `"; "`; [`arg_type_mismatch_hint`]
/// lists which. The label never carries a hint.
fn emit_arg_type_mismatch(param_type: &Type, arg_ty: &Type, ctx: &mut WalkCtx<'_>) {
    let (required, actual) = Type::pair_names(param_type, arg_ty);
    let mut message = format!(
        "argument '{0}' has type '{actual}' but param '{0}' requires type '{required}'",
        ctx.arg_name,
    );
    if let Some(hint) = arg_type_mismatch_hint(param_type, arg_ty) {
        message.push_str("; ");
        message.push_str(&hint);
    }
    ctx.diagnostics.push(
        diag_at(ctx.severity, message)
            .with_code(DiagnosticCode::ArgTypeMismatch)
            .with_label(DiagnosticLabel::new(
                ctx.span,
                format!("expected '{required}', got '{actual}'"),
            )),
    );
}

/// The one spelling of a matrix value: a nested list carries no shape or quantity
/// in its type, so it is rejected at a `Matrix` or rank-2 `Tensor` slot.
const MATRIX_LIST_MIGRATION_HINT: &str = "write matrix([[...], ...])";

/// The fix hint an [`emit_arg_type_mismatch`] rejection appends, if any.
/// [`emit_quantity_conflict`] asks it too, for a rank-0 `Tensor`'s quantity slot.
///
/// Gated per family, never appended unconditionally: the emitter is shared with
/// the `Bool` / `Int` / `String` / dimensionless `Real` families task 5465
/// promoted, where "pass a dimensioned Bool literal" would be nonsense.
/// - a DIMENSIONED `Scalar` param: the D4-6 literal hint;
/// - a `Direction` param given a `Vector3` of any quantity: `dir(...)`
///   (docs/prds/v0_6/direction-typing.md C7). The builtin-slot gate,
///   `builtin_signatures::direction_mismatch_hint`, must agree; the test
///   `ctor_and_builtin_direction_slots_agree_on_the_dir_hint` holds them together;
/// - a `Matrix` or rank-2 `Tensor` param given a nested list `List<List<_>>`:
///   `matrix([[...], ...])`. A flat list gets no hint: it is not a matrix literal.
fn arg_type_mismatch_hint(param_type: &Type, arg_ty: &Type) -> Option<String> {
    match (param_type, arg_ty) {
        (Type::Scalar { dimension }, _) if !dimension.is_dimensionless() => {
            Some(dimensioned_scalar_migration_hint(dimension))
        }
        (Type::Direction, Type::Vector { n: 3, .. }) => Some(DIRECTION_MIGRATION_HINT.to_owned()),
        (Type::Matrix { .. } | Type::Tensor { rank: 2, .. }, Type::List(inner))
            if matches!(**inner, Type::List(_)) =>
        {
            Some(MATRIX_LIST_MIGRATION_HINT.to_owned())
        }
        _ => None,
    }
}

/// An example unit literal for `dimension`: `"1m"`, `"1m/s^2"`, `"1kg/m^3"`,
/// `"1Pa"`.
///
/// The unit is [`reify_core::ri_compound_unit_expr`]'s, the spelling `.ri`
/// value emission writes, so the hint and the emitter cannot disagree and every
/// `NAMED_DIMENSIONS` row is covered with no per-dimension table.
///
/// `None` where that emitter declines (see its doc). Also `None` for a
/// dimension with no positive exponent (`Frequency`, s⁻¹), which the emitter
/// writes as signed powers (`s^-1`): the hint offers an example only in the
/// numerator/denominator form.
///
/// Declining is deliberate: an example that does not parse is worse than none,
/// because the reader would paste it. The round-trip guard in
/// `struct_ctor_field_conformance_tests.rs` walks every `NAMED_DIMENSIONS` row
/// and fails the build if any offered example stops resolving to its own
/// dimension.
fn example_unit_literal(dimension: &DimensionVector) -> Option<String> {
    if !dimension.0.iter().any(|exponent| exponent.num() > 0) {
        return None;
    }
    reify_core::ri_compound_unit_expr(dimension).map(|unit| format!("1{unit}"))
}

/// The D4-6 migration hint clause appended to a rejection at a DIMENSIONED
/// `Scalar` ctor slot.
///
/// Shape: ``"pass a dimensioned <Dimension> literal such as `<example>`"``,
/// COPIED from `ArgRejection::message` in `crates/reify-ir/src/arg_acceptance.rs`
/// so the compile-time and runtime diagnostics for the same authoring mistake
/// read the same way. The clause itself is computed here rather than imported:
/// the only hints `reify-ir` renders are the fixed LENGTH / Density / Angle
/// literals it reads from `reify_core::units`, nothing that works for an
/// arbitrary dimension — and the ctor-slot LENGTH wording deliberately differs
/// from the shared one (pinned by
/// `builtin_slot_and_ctor_conformance_length_hints_are_deliberately_different`).
///
/// Degrades rather than disappearing, so the hint is present unconditionally at
/// a dimensioned slot:
/// * a composite dimension not in `NAMED_DIMENSIONS` has no `canonical_name()`,
///   and falls back to the `Display` form as the NAME (where `·`/`^-1` are fine
///   — it is prose, not something the reader pastes);
/// * a dimension with no clean example literal keeps the clause and drops only
///   the `such as` tail.
fn dimensioned_scalar_migration_hint(dimension: &DimensionVector) -> String {
    let name = dimension
        .canonical_name()
        .map(str::to_owned)
        .unwrap_or_else(|| dimension.to_string());
    match example_unit_literal(dimension) {
        Some(example) => format!("pass a dimensioned {name} literal such as `{example}`"),
        None => format!("pass a dimensioned {name} literal"),
    }
}

/// Type-level walker: recurse `param_type` against `arg_type` through wrapper pairs and the
/// implicit-Some unwrap, and judge every other pair with [`judge_leaf`], whose verdicts all
/// come from [`conformance_accepts`]. Recursing first is that relation's precondition.
/// `literal` is the compiled arg at the top-level pair only: every recursion, the
/// implicit-Some unwrap included, passes `None`.
fn walk_param_against_arg_type(
    param_type: &Type,
    arg_type: &Type,
    literal: Option<&CompiledExpr>,
    ctx: &mut WalkCtx<'_>,
) {
    match (param_type, arg_type) {
        (Type::Option(inner_p), Type::Option(inner_a)) => {
            walk_param_against_arg_type(inner_p, inner_a, None, ctx);
        }
        (Type::List(inner_p), Type::List(inner_a)) => {
            walk_param_against_arg_type(inner_p, inner_a, None, ctx);
        }
        (Type::Set(inner_p), Type::Set(inner_a)) => {
            walk_param_against_arg_type(inner_p, inner_a, None, ctx);
        }
        (Type::Map(key_p, val_p), Type::Map(key_a, val_a)) => {
            walk_param_against_arg_type(key_p, key_a, None, ctx);
            walk_param_against_arg_type(val_p, val_a, None, ctx);
        }
        // Implicit-Some (spec §4.9 `Option<T>` row): a bare arg is checked against `T`.
        (Type::Option(inner_p), arg_ty) if !matches!(arg_ty, Type::Option(_)) => {
            walk_param_against_arg_type(inner_p, arg_ty, None, ctx);
        }
        _ => judge_leaf(param_type, arg_type, literal, ctx),
    }
}

/// The walker's single leaf funnel: emits whatever [`conformance_accepts`] decides for
/// `param_type` against `arg_ty`.
fn judge_leaf(
    param_type: &Type,
    arg_ty: &Type,
    literal: Option<&CompiledExpr>,
    ctx: &mut WalkCtx<'_>,
) {
    let evidence = arg_evidence(arg_ty, literal, ctx.registries.templates);
    match conformance_accepts(param_type, arg_ty, evidence, ctx.registries.enum_defs) {
        ArgVerdict::Accept | ArgVerdict::Unverifiable => {}
        ArgVerdict::Reject(family) => emit_rejection(family, param_type, arg_ty, ctx),
        ArgVerdict::QuantityConflict { param_q, arg_q } => {
            emit_quantity_conflict(param_type, arg_ty, param_q, arg_q, ctx);
        }
        ArgVerdict::RequiresTraitConformance(required_trait) => match literal {
            Some(compiled_arg) => check_leaf_trait_conformance(required_trait, compiled_arg, ctx),
            None => check_type_level_trait_conformance(required_trait, arg_ty, ctx),
        },
    }
}

fn arg_evidence(
    arg_ty: &Type,
    literal: Option<&CompiledExpr>,
    templates: &HashMap<String, &TopologyTemplate>,
) -> ArgEvidence {
    match literal {
        Some(expr) if is_geometry_operand(expr) => ArgEvidence::GeometryValue,
        Some(expr) if const_numeric_value(expr).is_some() => ArgEvidence::ConstantNumber,
        // A structure call promoted to its StructureRef is no longer judged by the guess.
        Some(expr) if *arg_ty == expr.result_type && type_may_be_guessed(expr, templates) => {
            ArgEvidence::GuessedType
        }
        _ => ArgEvidence::Opaque,
    }
}

/// Whether `arg` takes its type from a call [`call_type_is_guessed`] names, directly or
/// through an `if`, a `match` or an entity's `let`.
fn type_may_be_guessed(arg: &CompiledExpr, templates: &HashMap<String, &TopologyTemplate>) -> bool {
    let mut pending = vec![arg];
    let mut seen_lets = HashSet::new();
    while let Some(expr) = pending.pop() {
        match &expr.kind {
            CompiledExprKind::FunctionCall { function, .. }
                if call_type_is_guessed(&function.name) =>
            {
                return true;
            }
            CompiledExprKind::Conditional {
                then_branch,
                else_branch,
                ..
            } => pending.extend([then_branch.as_ref(), else_branch.as_ref()]),
            CompiledExprKind::Match { arms, .. } => {
                pending.extend(arms.iter().map(|arm| &arm.body));
            }
            CompiledExprKind::ValueRef(id) if seen_lets.insert(id) => {
                pending.extend(let_initializer(id, templates));
            }
            _ => {}
        }
    }
    false
}

/// Calls that `expr.rs` builds and types itself, under names [`is_known_builtin`] does not
/// know.
const COMPILER_TYPED_CALLS: &[&str] = &["__interp_render", "cost", "filter"];

/// Whether a `FunctionCall` to `name` was typed by the terminal first-arg fallback of
/// `expr.rs`, so that its type says nothing about its value: the callee is unresolved, or is
/// a builtin whose type no family or registry row states.
fn call_type_is_guessed(name: &str) -> bool {
    EVAL_DEFERRED_BUILTIN_NAMES.contains(&name)
        || !(is_known_builtin(name) || COMPILER_TYPED_CALLS.contains(&name))
}

/// The initializer of the `let` cell `id`, whose entity is a structure name followed by the
/// subs leading to the cell. `None` for any other cell.
fn let_initializer<'a>(
    id: &ValueCellId,
    templates: &HashMap<String, &'a TopologyTemplate>,
) -> Option<&'a CompiledExpr> {
    let mut path = id.entity.split('.');
    let mut owner = *templates.get(path.next()?)?;
    for sub_name in path {
        let sub = owner.sub_components.iter().find(|s| s.name == sub_name)?;
        owner = templates.get(sub.structure_name.as_str())?;
    }
    owner
        .all_value_cells()
        .find(|cell| cell.id.member == id.member && cell.kind == ValueCellKind::Let)?
        .default_expr
        .as_ref()
}

/// Trait conformance of an arg known only by its type (no literal to inspect) at a
/// trait-object param.
fn check_type_level_trait_conformance(required_trait: &str, arg_ty: &Type, ctx: &mut WalkCtx<'_>) {
    match arg_ty {
        Type::StructureRef(_) | Type::TraitObject(_) => {
            emit_leaf_conformance_for_arg_type(arg_ty, required_trait, ctx);
        }
        // Unverifiable without a literal: geometry conformance needs the op-array, an
        // error was already reported, and a type parameter is decided at instantiation.
        Type::Geometry | Type::Error | Type::TypeParam(_) => {}
        // Any other leaf type cannot carry trait bounds.
        _ => {
            ctx.diagnostics.push(
                diag_at(
                    ctx.severity,
                    format!(
                        "type '{}' does not conform to trait '{}' required by param '{}'",
                        arg_ty, required_trait, ctx.arg_name
                    ),
                )
                .with_code(DiagnosticCode::TypeNotConformingToTrait)
                .with_label(DiagnosticLabel::new(
                    ctx.span,
                    format!("expected a type conforming to trait '{}'", required_trait),
                )),
            );
        }
    }
}

/// Emits the mismatch diagnostic of the param `family` an [`ArgVerdict::Reject`] names.
fn emit_rejection(family: ParamFamily, param_type: &Type, arg_ty: &Type, ctx: &mut WalkCtx<'_>) {
    match family {
        ParamFamily::StructureRef => emit_structure_ref_mismatch(param_type, arg_ty, ctx),
        ParamFamily::Vector => emit_vector_mismatch(param_type, arg_ty, ctx),
        ParamFamily::Selector => emit_selector_mismatch(param_type, arg_ty, ctx),
        ParamFamily::Wrapper => emit_wrapper_shape_mismatch(param_type, arg_ty, ctx),
        ParamFamily::Point
        | ParamFamily::MatrixTensor
        | ParamFamily::Field
        | ParamFamily::Enum
        | ParamFamily::ScalarFamily
        | ParamFamily::Datum
        | ParamFamily::Geometry => emit_arg_type_mismatch(param_type, arg_ty, ctx),
    }
}

/// Emit [`DiagnosticCode::TypeNotConformingToTrait`] when a `List`/`Set`/`Map` param is
/// supplied an arg of another shape (a bare leaf, or a differently-shaped wrapper).
fn emit_wrapper_shape_mismatch(param_type: &Type, arg_type: &Type, ctx: &mut WalkCtx<'_>) {
    let (expected, actual) = Type::pair_names(param_type, arg_type);
    ctx.diagnostics.push(
        diag_at(
            ctx.severity,
            format!(
                "type '{actual}' does not match wrapper shape required by param '{}' \
                 (expected '{expected}')",
                ctx.arg_name
            ),
        )
        .with_code(DiagnosticCode::TypeNotConformingToTrait)
        .with_label(DiagnosticLabel::new(
            ctx.span,
            format!("expected '{expected}', got '{actual}'"),
        )),
    );
}

/// Emit [`DiagnosticCode::ArgTypeMismatch`] for an [`ArgVerdict::QuantityConflict`]. The
/// message names "the compared shape": under wrapper recursion that is the inner type.
///
/// A rank-0 `Tensor` is a single scalar slot, so there the message appends the hint
/// [`arg_type_mismatch_hint`] gives that scalar slot.
fn emit_quantity_conflict(
    param_type: &Type,
    arg_ty: &Type,
    param_quantity: &Type,
    arg_quantity: &Type,
    ctx: &mut WalkCtx<'_>,
) {
    let mut message = format!(
        "argument '{}' has quantity '{}' but param '{}' requires quantity '{}' \
         (the compared shape '{}' is otherwise accepted at '{}'; only the quantity \
         slot disagrees)",
        ctx.arg_name, arg_quantity, ctx.arg_name, param_quantity, arg_ty, param_type,
    );
    let hint = match param_type {
        Type::Tensor { rank: 0, .. } => arg_type_mismatch_hint(param_quantity, arg_ty),
        _ => None,
    };
    if let Some(hint) = hint {
        message.push_str("; ");
        message.push_str(&hint);
    }
    ctx.diagnostics.push(
        diag_at(ctx.severity, message)
            .with_code(DiagnosticCode::ArgTypeMismatch)
            .with_label(DiagnosticLabel::new(
                ctx.span,
                format!("quantity mismatch: expected '{param_quantity}', got '{arg_quantity}'"),
            )),
    );
}
