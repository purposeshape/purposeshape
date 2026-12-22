//! A constructor's type-argument binding Σ: building it and applying it
//! (contract: docs/prds/v0_6/generic-instantiation-and-call-binding.md §6.1).
//!
//! Lowest stratum: this module imports nothing from the crate, so it cannot join a
//! module SCC (INV-ARCH-1).

use std::collections::HashMap;

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type};
use reify_ir::TypeParam;

/// What a type constructor is, for the arity diagnostic's wording (D3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeCtorKind {
    Alias,
    Structure,
    Enum,
    Builtin,
    Trait,
    TypeParam,
}

impl TypeCtorKind {
    fn label(self) -> &'static str {
        match self {
            TypeCtorKind::Alias => "type alias",
            TypeCtorKind::Structure => "structure",
            TypeCtorKind::Enum => "enum",
            TypeCtorKind::Builtin => "builtin type",
            TypeCtorKind::Trait => "trait",
            TypeCtorKind::TypeParam => "type parameter",
        }
    }
}

/// The constructor a type-argument list is written against.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TypeCtor<'a> {
    pub kind: TypeCtorKind,
    pub name: &'a str,
}

/// How many type arguments a constructor takes.
#[derive(Debug, Clone, Copy)]
pub(crate) enum TypeArity<'a> {
    /// The constructor's declared parameters: an alias, structure or enum.
    Declared(&'a [TypeParam]),
    /// A count with no parameter names: a parameterized builtin's row arity, and 0
    /// for every bare name.
    Fixed(usize),
}

impl TypeArity<'_> {
    /// The number of declared positions.
    pub(crate) fn total(&self) -> usize {
        match self {
            TypeArity::Declared(params) => params.len(),
            TypeArity::Fixed(n) => *n,
        }
    }

    /// The fewest arguments accepted: 1 + the index of the last parameter with no
    /// default (0 when every parameter has one); `total` for a fixed arity.
    pub(crate) fn required(&self) -> usize {
        match self {
            TypeArity::Declared(params) => params
                .iter()
                .rposition(|p| p.default.is_none())
                .map_or(0, |last| last + 1),
            TypeArity::Fixed(n) => *n,
        }
    }
}

/// The one arity rule and the one arity diagnostic (D3): `required <= got <= total`.
///
/// Every arity decision runs this rule (INV-α1); it alone builds the
/// `TypeArgArity` and `TypeArgOnTrait` diagnostics. A trait answers
/// `TypeArgOnTrait`, every other kind `TypeArgArity`. The primary label sits at
/// `span`, the use site.
pub(crate) fn check_type_arity(
    arity: &TypeArity,
    got: usize,
    ctor: TypeCtor,
    span: SourceSpan,
) -> Result<(), Diagnostic> {
    let (required, total) = (arity.required(), arity.total());
    if (required..=total).contains(&got) {
        return Ok(());
    }
    let expects = if required == total {
        total.to_string()
    } else {
        format!("{required} to {total}")
    };
    let (code, suffix) = match ctor.kind {
        TypeCtorKind::Trait => (
            DiagnosticCode::TypeArgOnTrait,
            "; trait type arguments are not yet supported (#5024)",
        ),
        _ => (DiagnosticCode::TypeArgArity, ""),
    };
    let mnemonic = code
        .mnemonic()
        .expect("TypeArgArity / TypeArgOnTrait carry a mnemonic (D3)");
    let TypeCtor { kind, name } = ctor;
    Err(Diagnostic::error(format!(
        "{mnemonic}: {} '{name}' expects {expects} type argument(s), got {got}{suffix}",
        kind.label()
    ))
    .with_code(code)
    .with_label(DiagnosticLabel::new(
        span,
        format!("'{name}' declares {total} type parameter(s)"),
    )))
}

/// A complete binding: exactly one `Type` per declared position, in declaration
/// order, the written argument else the default. Complete is not concrete (D1).
///
/// There is no constructor but [`bind_type_args`].
#[derive(Debug, Clone)]
pub(crate) struct Sigma<'a> {
    arity: TypeArity<'a>,
    args: Vec<Type>,
}

impl Sigma<'_> {
    /// The bound arguments, one per declared position.
    pub(crate) fn args(&self) -> &[Type] {
        &self.args
    }

    /// The argument bound to the parameter `param`; `None` for an unknown name and
    /// for a fixed arity, which names no parameters.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by the one resolver's parameter lookup")
    )] // debt: task 9364
    pub(crate) fn get(&self, param: &str) -> Option<&Type> {
        match self.arity {
            TypeArity::Declared(params) => params
                .iter()
                .position(|p| p.name == param)
                .map(|i| &self.args[i]),
            TypeArity::Fixed(_) => None,
        }
    }

    /// The binding as a name→`Type` map, one entry per declared parameter: the one
    /// bridge to [`substitute_type_params`] and unification.
    pub(crate) fn as_map(&self) -> HashMap<String, Type> {
        match self.arity {
            TypeArity::Declared(params) => params
                .iter()
                .map(|p| p.name.clone())
                .zip(self.args.iter().cloned())
                .collect(),
            TypeArity::Fixed(_) => HashMap::new(),
        }
    }

    /// No argument has a `TypeParam` or `ScalarParam` anywhere in it, itself
    /// included. An unbound placeholder is a `TypeParam`, so it is not concrete.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by the monomorph instantiation pass")
    )] // debt: task 9360
    pub(crate) fn is_concrete(&self) -> bool {
        !self.args.iter().any(|arg| {
            arg.any_descendant(&|t: &Type| matches!(t, Type::TypeParam(_) | Type::ScalarParam(_)))
        })
    }
}

/// Bind `args` to a constructor's positions (D3): check the count with
/// [`check_type_arity`], then fill each missing trailing position from its default,
/// with the earlier bound positions substituted into it.
///
/// A default that is a whole `StructureRef(<earlier parameter>)` is read as that
/// parameter's bound argument: `convert_type_params` lowers a sibling name in a
/// default to that shape until #5994.
pub(crate) fn bind_type_args<'a>(
    arity: TypeArity<'a>,
    args: Vec<Type>,
    ctor: TypeCtor<'_>,
    span: SourceSpan,
) -> Result<Sigma<'a>, Diagnostic> {
    check_type_arity(&arity, args.len(), ctor, span)?;
    let mut args = args;
    if let TypeArity::Declared(params) = arity {
        let mut bound: HashMap<String, Type> = params
            .iter()
            .map(|p| p.name.clone())
            .zip(args.iter().cloned())
            .collect();
        for param in &params[args.len()..] {
            // `check_type_arity` admits a short count only down to the required
            // prefix, so every missing position has a default. A broken invariant
            // panics in every profile: padding with `Type::Error` would lose the
            // arity diagnostic silently in a release build.
            let filled = match &param.default {
                Some(Type::StructureRef(name)) if bound.contains_key(name) => bound[name].clone(),
                Some(default) => substitute_type_params(default, &bound),
                None => unreachable!(
                    "check_type_arity admitted a missing position '{}' with no default",
                    param.name
                ),
            };
            bound.insert(param.name.clone(), filled.clone());
            args.push(filled);
        }
    }
    Ok(Sigma { arity, args })
}

/// Substitute resolved type parameters in a `Type` from a name→`Type` map.
///
/// Walks a fully-resolved `Type` and rewrites every `Type::TypeParam(name)`
/// leaf to `subst[name]` when bound, leaving unbound type-params unchanged
/// (passthrough). This is the resolved-`Type`-walk analog of the AST-expr
/// substitution in `type_resolution::resolve_type_alias_expr_with_subst` (PRD D3).
///
/// Used at generic-call sites (task 4231 β) to substitute the matched
/// function's return type once `unify` has bound the type parameters from the
/// argument types.
///
/// The `match` is intentionally exhaustive (no `_` wildcard) so that any future
/// `Type` variant forces a compile error here rather than silently passing
/// through unsubstituted — important for a recursive type walk.
pub(crate) fn substitute_type_params(ty: &Type, subst: &HashMap<String, Type>) -> Type {
    match ty {
        // Type-parameter leaf: substitute when bound, else pass through.
        Type::TypeParam(name) => subst.get(name).cloned().unwrap_or_else(|| ty.clone()),

        // Single-inner-Type wrappers: recurse and rebuild.
        Type::List(inner) => Type::List(Box::new(substitute_type_params(inner, subst))),
        Type::Set(inner) => Type::Set(Box::new(substitute_type_params(inner, subst))),
        Type::Keyed(inner) => Type::Keyed(Box::new(substitute_type_params(inner, subst))),
        Type::Option(inner) => Type::Option(Box::new(substitute_type_params(inner, subst))),
        Type::Complex(inner) => Type::Complex(Box::new(substitute_type_params(inner, subst))),
        Type::Range(inner) => Type::Range(Box::new(substitute_type_params(inner, subst))),

        // Two-inner-Type wrappers.
        Type::Map(key, val) => Type::Map(
            Box::new(substitute_type_params(key, subst)),
            Box::new(substitute_type_params(val, subst)),
        ),
        Type::Field { domain, codomain } => Type::Field {
            domain: Box::new(substitute_type_params(domain, subst)),
            codomain: Box::new(substitute_type_params(codomain, subst)),
        },

        // Function: substitute each param + the return type.
        Type::Function {
            params,
            return_type,
        } => Type::Function {
            params: params
                .iter()
                .map(|p| substitute_type_params(p, subst))
                .collect(),
            return_type: Box::new(substitute_type_params(return_type, subst)),
        },

        // Quantity-bearing aggregates: recurse into the quantity slot.
        Type::Point { n, quantity } => Type::Point {
            n: *n,
            quantity: Box::new(substitute_type_params(quantity, subst)),
        },
        Type::Vector { n, quantity } => Type::Vector {
            n: *n,
            quantity: Box::new(substitute_type_params(quantity, subst)),
        },
        Type::Tensor { rank, n, quantity } => Type::Tensor {
            rank: *rank,
            n: *n,
            quantity: Box::new(substitute_type_params(quantity, subst)),
        },
        Type::Matrix { m, n, quantity } => Type::Matrix {
            m: *m,
            n: *n,
            quantity: Box::new(substitute_type_params(quantity, subst)),
        },

        // Union: substitute each arm.
        Type::Union(arms) => Type::Union(
            arms.iter()
                .map(|a| substitute_type_params(a, subst))
                .collect(),
        ),

        // task 4602 β: Applied — recurse/rebuild args (β = recurse-only; no
        // projection reduction — that is δ/normalize_type).
        Type::Applied { name, args } => Type::Applied {
            name: name.clone(),
            args: args.iter().map(|a| substitute_type_params(a, subst)).collect(),
        },
        // task 4602 β: Projection — recurse/rebuild base (β = recurse-only; no
        // reduction — normalize_type/δ handles that).
        Type::Projection { base, member } => Type::Projection {
            base: Box::new(substitute_type_params(base, subst)),
            member: member.clone(),
        },

        // Dimension-param scalar: substitute when bound (mirrors the TypeParam
        // arm above), else pass through unchanged. Nested dim-params inside
        // Vector/Point/Tensor/Matrix quantity slots substitute for free via the
        // quantity-slot recursion already in place above.
        Type::ScalarParam(name) => subst.get(name).cloned().unwrap_or_else(|| ty.clone()),

        // All remaining leaves carry no inner `Type` to substitute.
        Type::Bool
        | Type::Int
        | Type::String
        | Type::Scalar { .. }
        | Type::Enum(_)
        | Type::StructureRef(_)
        | Type::TraitObject(_)
        | Type::Geometry
        // Feature identity token (task 4808 / P1 γ): inner-Type-free leaf.
        | Type::Feature
        | Type::Orientation(_)
        | Type::Frame(_)
        | Type::Transform(_)
        | Type::AffineMap(_)
        | Type::Plane
        | Type::Axis
        | Type::Direction
        // Relation directive (γ): a leaf with no inner `Type` to substitute.
        | Type::Relation
        | Type::BoundingBox
        | Type::Selector(_)
        | Type::AnySelector
        | Type::Error => ty.clone(),
    }
}

#[cfg(test)]
mod tests;
