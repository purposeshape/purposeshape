//! Lowering of the type arguments written at a use site to [`Type`]s.
//!
//! A use site is a `sub x = Target<A, B>()` instantiation (including a
//! match-arm sub) or a parameterized trait bound (`structure def S :
//! Container<A>`). Every such site lowers its written type arguments through
//! the two functions here, so all of them resolve a written argument the same
//! way.

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, Severity, SourceSpan, Type};

use crate::type_resolution::{ResolutionCtx, resolve_type_expr};

/// Reserved prefix used to mint the synthetic `Type::TypeParam` placeholder
/// for an `auto:` / `auto(free):` type-argument slot (see
/// [`lower_sub_type_args`]). The placeholder lives in the same
/// `Type::TypeParam(_)` namespace as user-declared type-params and is
/// transparently skipped by `check_type_param_bounds`, so a user-declared
/// type-param sharing this prefix could mask the bound-check at the wrong
/// site. `compile_entity` rejects this prefix at the declaration site (see
/// `AutoTypeParamReservedPrefix` diagnostic) so the namespaces stay disjoint.
pub(crate) const AUTO_TYPE_PARAM_PLACEHOLDER_PREFIX: &str = "__auto_";

/// A single `auto:` / `auto(free):` type-argument clause within a
/// sub-component instantiation's `type_args` list.
///
/// `position` is the index into the target template's `type_params` (and the
/// matching `SubComponentDecl.type_args` placeholder slot). `bound` is the
/// trait name the candidate must satisfy (e.g. `"Seal"`); `free` distinguishes
/// strict `auto:` (`false`) from `auto(free):` (`true`).
pub(crate) struct AutoClause {
    /// Index into the target's `type_params` / the sub's `type_args` slots.
    pub(crate) position: usize,
    /// Strict (`false`) vs. free (`true`) resolution flag.
    pub(crate) free: bool,
    /// The required trait bound the resolved candidate must satisfy.
    pub(crate) bound: String,
    /// Span of the `auto:` clause, used for per-param diagnostic labels.
    pub(crate) span: SourceSpan,
}

/// The lowered type arguments of one sub-component instantiation.
pub(crate) struct LoweredSubTypeArgs {
    /// One `Type` per written type argument, in source order. An `auto:` slot
    /// holds its `Type::TypeParam("__auto_<bound>")` placeholder.
    pub(crate) types: Vec<Type>,
    /// One clause per `auto:` / `auto(free):` slot, in source order.
    pub(crate) auto_clauses: Vec<AutoClause>,
}

/// Lower one written (non-`auto:`) type argument to a [`Type`].
///
/// A `Named` argument resolves through the one type-expression resolver,
/// [`resolve_type_expr`], over `rctx`: builtins, the type params in scope,
/// user and parametric aliases, parameterized builtins (`List<Length>`) and
/// applied structures (`Wrap<Widget>`, arity-bound by the resolver) all lower
/// in full, nested arguments included. When the resolver cannot resolve it:
/// - if it reported an error, the argument lowers to `Type::Error`, so the
///   bound checks (which skip `Type::Error` as already diagnosed) raise no
///   second, misleading error about a structure that does not exist
///   (`Beam<Rate<Bogus>>` must not become a structure `Rate`);
/// - otherwise it lowers to `Type::StructureRef(name)`, the legacy shape for an
///   unknown bare name. Only the `auto:` seeding backstop diagnoses that shape
///   today; a plain use site (`Box<Nope>()`) compiles silently, and diagnosing
///   an unknown name at lowering is owned by #8151.
///
/// A resolved argument that carries a nested `Type::Error` the resolver did
/// not report (`Holder<Nonexistent>`) gets one coded `UnresolvedType` error
/// here, so every `Type::Error` this function returns follows an Error
/// diagnostic.
///
/// Any other kind is a dimensional expression, which a type-argument position
/// does not admit: it is reported and lowers to `Type::Error`, preserving
/// positional alignment for the bound checks.
pub(crate) fn lower_written_type_arg(
    ta: &reify_ast::TypeExpr,
    rctx: &ResolutionCtx<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Type {
    if let reify_ast::TypeExprKind::Named { name, .. } = &ta.kind {
        let reported_before = diagnostics.len();
        let resolved = resolve_type_expr(ta, rctx, diagnostics);
        let reported_error = diagnostics[reported_before..]
            .iter()
            .any(|d| d.severity == Severity::Error);
        match resolved {
            // The resolver lowers a nested argument it cannot resolve to
            // `Type::Error` even when it reported nothing (an unknown bare
            // name nested in an applied argument, `Holder<Nonexistent>`).
            // Every consumer reads a carried `Type::Error` as already
            // diagnosed, so keep "a lowered `Type::Error` follows an Error
            // diagnostic" here: report the argument once.
            Some(ty) if !reported_error && ty.any_descendant(&Type::is_error) => {
                diagnostics.push(
                    Diagnostic::error(format!("unresolved type in type argument: {ta}"))
                        .with_code(DiagnosticCode::UnresolvedType)
                        .with_label(DiagnosticLabel::new(ta.span, "unknown type")),
                );
                ty
            }
            Some(ty) => ty,
            None if reported_error => Type::Error,
            None => Type::StructureRef(name.clone()),
        }
    } else {
        diagnostics.push(
            Diagnostic::error(format!(
                "unexpected dimensional expression in type argument: {}",
                ta
            ))
            .with_label(DiagnosticLabel::new(
                ta.span,
                "unexpected dimensional expression in type argument",
            )),
        );
        Type::Error
    }
}

/// Lower the type arguments of one sub-component instantiation.
///
/// An `auto:` / `auto(free):` slot is lowered to a synthetic
/// `Type::TypeParam("__auto_<bound>")` placeholder (skipped by
/// `check_type_param_bounds`) and recorded as an [`AutoClause`]; the deferred
/// `phase_auto_type_param_resolution` rewrites the slot to a concrete type once
/// the target template is reachable (task 3558). Every other argument lowers
/// through [`lower_written_type_arg`].
///
/// The function is pure: the caller decides what to do with the returned
/// clauses (each sub site queues its own `AutoResolutionRequest`).
pub(crate) fn lower_sub_type_args(
    type_args: &[reify_ast::TypeExpr],
    rctx: &ResolutionCtx<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> LoweredSubTypeArgs {
    let mut auto_clauses: Vec<AutoClause> = Vec::new();
    let types: Vec<Type> = type_args
        .iter()
        .enumerate()
        .map(|(position, ta)| match &ta.kind {
            reify_ast::TypeExprKind::Auto { free, bound } => {
                auto_clauses.push(AutoClause {
                    position,
                    free: *free,
                    bound: bound.clone(),
                    span: ta.span,
                });
                Type::TypeParam(format!("{AUTO_TYPE_PARAM_PLACEHOLDER_PREFIX}{bound}"))
            }
            _ => lower_written_type_arg(ta, rctx, diagnostics),
        })
        .collect();
    LoweredSubTypeArgs {
        types,
        auto_clauses,
    }
}
