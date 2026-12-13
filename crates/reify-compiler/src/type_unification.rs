//! Structural unification of a generic function's declared parameter types against call-site argument types.

use std::collections::{HashMap, HashSet};

use reify_core::Type;
use reify_core::overload::eq_modulo_placeholders;

/// Returns `true` when `t` (or any type nested within it) is a
/// `Type::TypeParam` whose name is a member of `conflicted`.
///
/// Sibling of [`type_carries_type_param`](reify_core::overload::type_carries_type_param) — walks the identical
/// inner-Type-bearing constructor set (List/Set/Keyed/Option/Complex/Range;
/// Point/Vector/Tensor/Matrix quantity slot; Map; Field; Function
/// params+return; Union; Applied args; Projection base) but tests membership
/// in a caller-supplied name set rather than "carries any type param at all".
///
/// **Why this exists (task γ #4031 amendment).** `compile_variant_construct`'s
/// anti-cascade skip must not re-check a declared field type against an
/// already-conflicted type parameter: once a param has conflicted,
/// `subst`'s binding for it is an arbitrary first-writer-wins artifact (see
/// `unify`), so substituting it into a declared type and comparing would
/// emit a second, misleading diagnostic for the same root cause already
/// reported as `EnumTypeArgConflict`. A BARE `Type::TypeParam(p)` declared
/// field is easy to detect with a direct pattern match, but a COMPOUND
/// declared type that merely *mentions* a conflicted param somewhere inside
/// it (e.g. `c: List<T>` when sibling fields `a: T` / `b: T` already
/// conflicted on `T`) needs the identical skip — this predicate answers that
/// in one call regardless of nesting depth or constructor.
///
/// The match is intentionally exhaustive (no `_` wildcard), in lock-step with
/// `type_carries_type_param`, `unify`, and `substitute_type_params`, so a
/// future `Type` variant forces a compile-time decision here too.
pub(crate) fn type_mentions_conflicted_param(t: &Type, conflicted: &HashSet<String>) -> bool {
    match t {
        // The type-parameter leaf itself.
        Type::TypeParam(p) => conflicted.contains(p),

        // Single-inner-Type wrappers: recurse on the child.
        Type::List(inner)
        | Type::Set(inner)
        | Type::Keyed(inner)
        | Type::Option(inner)
        | Type::Complex(inner)
        | Type::Range(inner) => type_mentions_conflicted_param(inner, conflicted),

        // Quantity-bearing aggregates: recurse into the quantity slot.
        Type::Point { quantity, .. }
        | Type::Vector { quantity, .. }
        | Type::Tensor { quantity, .. }
        | Type::Matrix { quantity, .. } => type_mentions_conflicted_param(quantity, conflicted),

        // Two-inner-Type wrappers.
        Type::Map(key, val) => {
            type_mentions_conflicted_param(key, conflicted)
                || type_mentions_conflicted_param(val, conflicted)
        }
        Type::Field { domain, codomain } => {
            type_mentions_conflicted_param(domain, conflicted)
                || type_mentions_conflicted_param(codomain, conflicted)
        }

        // Function: any param, or the return type.
        Type::Function {
            params,
            return_type,
        } => {
            params
                .iter()
                .any(|p| type_mentions_conflicted_param(p, conflicted))
                || type_mentions_conflicted_param(return_type, conflicted)
        }

        // Union: any arm.
        Type::Union(arms) => arms
            .iter()
            .any(|arm| type_mentions_conflicted_param(arm, conflicted)),

        // task 4602 β: Applied — recurse into type args; Projection — recurse into base.
        Type::Applied { args, .. } => args
            .iter()
            .any(|arg| type_mentions_conflicted_param(arg, conflicted)),
        Type::Projection { base, .. } => type_mentions_conflicted_param(base, conflicted),

        // All remaining leaves carry no inner `Type`.
        Type::Bool
        | Type::Int
        | Type::String
        | Type::Scalar { .. }
        | Type::Enum(_)
        | Type::StructureRef(_)
        | Type::TraitObject(_)
        | Type::Geometry
        | Type::Feature
        | Type::Orientation(_)
        | Type::Frame(_)
        | Type::Transform(_)
        | Type::AffineMap(_)
        | Type::Plane
        | Type::Axis
        | Type::Direction
        | Type::Relation
        | Type::BoundingBox
        | Type::Selector(_)
        | Type::AnySelector
        | Type::ScalarParam(_)
        | Type::Error => false,
    }
}

/// A call-site type-argument inference conflict: the same type parameter was
/// bound to two different concrete types across a generic call's arguments.
///
/// Raised by [`unify`] when an earlier argument bound type parameter `param`
/// to `existing` and a later argument requires the incompatible `incoming`.
/// The call site (expr.rs) consumes this to emit
/// `DiagnosticCode::FnTypeArgConflict` (task 4231 β, PRD D2 / §4.2).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeArgConflict {
    pub(crate) param: String,
    pub(crate) existing: Type,
    pub(crate) incoming: Type,
}

/// The more informative of two types that are [`eq_modulo_placeholders`]:
/// an R1 placeholder slot on either side takes the other side's slot.
///
/// Walks exactly the constructor pairs `eq_modulo_placeholders` walks, so the
/// guard and the merge describe one relation. Called only when that guard
/// holds, so the shapes agree at every level; a leaf pair is equal, and keeps
/// `existing`.
fn merge_placeholder_slots(existing: &Type, arg: &Type) -> Type {
    if existing.is_unbound_placeholder() {
        return arg.clone();
    }
    if arg.is_unbound_placeholder() {
        return existing.clone();
    }
    let merge = |x: &Type, y: &Type| Box::new(merge_placeholder_slots(x, y));
    let merge_all = |xs: &[Type], ys: &[Type]| -> Vec<Type> {
        xs.iter()
            .zip(ys)
            .map(|(x, y)| merge_placeholder_slots(x, y))
            .collect()
    };
    match (existing, arg) {
        (Type::List(x), Type::List(y)) => Type::List(merge(x, y)),
        (Type::Set(x), Type::Set(y)) => Type::Set(merge(x, y)),
        (Type::Keyed(x), Type::Keyed(y)) => Type::Keyed(merge(x, y)),
        (Type::Option(x), Type::Option(y)) => Type::Option(merge(x, y)),
        (Type::Complex(x), Type::Complex(y)) => Type::Complex(merge(x, y)),
        (Type::Range(x), Type::Range(y)) => Type::Range(merge(x, y)),
        (Type::Map(xk, xv), Type::Map(yk, yv)) => Type::Map(merge(xk, yk), merge(xv, yv)),
        (
            Type::Field {
                domain: xd,
                codomain: xc,
            },
            Type::Field {
                domain: yd,
                codomain: yc,
            },
        ) => Type::Field {
            domain: merge(xd, yd),
            codomain: merge(xc, yc),
        },
        (
            Type::Function {
                params: xp,
                return_type: xr,
            },
            Type::Function {
                params: yp,
                return_type: yr,
            },
        ) => Type::Function {
            params: merge_all(xp, yp),
            return_type: merge(xr, yr),
        },
        (Type::Point { n, quantity: xq }, Type::Point { quantity: yq, .. }) => Type::Point {
            n: *n,
            quantity: merge(xq, yq),
        },
        (Type::Vector { n, quantity: xq }, Type::Vector { quantity: yq, .. }) => Type::Vector {
            n: *n,
            quantity: merge(xq, yq),
        },
        (
            Type::Tensor {
                rank,
                n,
                quantity: xq,
            },
            Type::Tensor { quantity: yq, .. },
        ) => Type::Tensor {
            rank: *rank,
            n: *n,
            quantity: merge(xq, yq),
        },
        (Type::Matrix { m, n, quantity: xq }, Type::Matrix { quantity: yq, .. }) => {
            Type::Matrix {
                m: *m,
                n: *n,
                quantity: merge(xq, yq),
            }
        }
        (Type::Union(xs), Type::Union(ys)) => Type::Union(merge_all(xs, ys)),
        (Type::Applied { name, args: xs }, Type::Applied { args: ys, .. }) => Type::Applied {
            name: name.clone(),
            args: merge_all(xs, ys),
        },
        (Type::Projection { base: xb, member }, Type::Projection { base: yb, .. }) => {
            Type::Projection {
                base: merge(xb, yb),
                member: member.clone(),
            }
        }
        _ => existing.clone(),
    }
}

/// Conservative, single-pass structural unification of a generic function's
/// declared parameter type against a concrete argument type.
///
/// Binds `Type::TypeParam` leaves in `declared` to the corresponding sub-type
/// of `arg`, accumulating into `subst`. Recurses through matching constructors
/// (List/Set/Keyed/Option/Complex/Range, Map, Field, Function of equal arity,
/// Point/Vector/Tensor/Matrix of equal shape, Union of equal length).
///
/// Conservative by design (PRD D2): the ONLY error is a type-parameter
/// double-binding (`Err(TypeArgConflict)`). A structural mismatch where
/// `declared` is not a `TypeParam` and its constructor does not match `arg`'s
/// returns `Ok(())` with no binding — eval is type-erased (INV-2), so a
/// declared/arg shape divergence is not itself a type error at this seam;
/// overload resolution is the separate match gate.
///
/// Pure and side-effect-free apart from mutating `subst`: it takes no
/// diagnostics sink, leaving emission to the call site.
///
/// **R1 placeholders** ([`Type::unbound_placeholder`], PRD
/// docs/prds/v0_6/generic-enum-type-arg-retention.md §6 R1(c)) unify with
/// anything, another placeholder included, and never conflict. A declared-side
/// placeholder binds nothing; a placeholder binding yields to any other incoming
/// type; an incoming placeholder never displaces a binding; a binding that agrees
/// with the incoming type once nested placeholder slots are read as unknown
/// merges with it slot by slot. User type params keep the conflict rule. Pinned
/// by the `unify_*placeholder*` tests in `type_unification/tests.rs`.
///
/// **β note — `Applied` vs `StructureRef` (task 4602):** `Applied{"C", [T]}`
/// unified against a bare `StructureRef("C")` hits the
/// `(Type::Applied { .. }, _) => Ok(())` fallthrough arm and binds **nothing**
/// for `T`.  This is the deliberate β posture: resolving arg bindings across an
/// Applied↔StructureRef pair requires the per-structure assoc-type table, which
/// belongs to δ (`normalize_type`).  The δ implementer must NOT assume that this
/// inference already happens here.
pub(crate) fn unify(
    declared: &Type,
    arg: &Type,
    subst: &mut HashMap<String, Type>,
) -> Result<(), TypeArgConflict> {
    match (declared, arg) {
        // An R1 placeholder is no type parameter of the generic being
        // instantiated, so it binds nothing.
        (placeholder, _) if placeholder.is_unbound_placeholder() => Ok(()),

        // Type-parameter leaf: bind if absent; re-bind to the same type is Ok;
        // re-bind to a different type conflicts — EXCEPT when exactly one side
        // is itself a bare `TypeParam` (an ERASED/unknown type). An erased
        // binding is provisional: a bare `TypeParam` arg carries no concrete
        // information (it arises inside generic fn bodies, or leaks out of
        // composing generics over a headless-`Enum` builtin — the
        // `or_else(parse_length_r(x), parse_length_r(y))` chain in task #4038 δ,
        // whose erased-arg result is `Applied{"Result", [T, E]}`). Binding a
        // param to such an erased arg must not later HARD-conflict with the
        // real concrete arg for the same param: concrete information wins, the
        // erased side yields. Two differing CONCRETE bindings (a genuine
        // type-arg conflict) and two differing ERASED bindings (e.g. `pair(a:A,
        // b:B)` with distinct generic params) still conflict as before.
        //
        // Design precedent: this mirrors the existing generic-body-permissive
        // posture (task 4232 γ D4, `fn_generic_body_permissive_tests.rs`) of
        // treating a bare `TypeParam` as a resolution wildcard rather than a
        // concrete value. The relaxation is deliberately scoped to that ONE
        // leaf shape — a bare `TypeParam` on the rebind side — and does NOT
        // extend to a HEADED type that merely carries a nested type-param
        // (e.g. the leaky `Applied{"Result", [T, E]}` itself, which is not a
        // `Type::TypeParam` at its own head): two differing CONCRETE bindings
        // still hard-conflict even when one of them is such a headed type.
        // `type_unification/tests.rs::unify_concrete_vs_headed_concrete_still_conflicts`
        // pins that boundary with a negative-path proof.
        (Type::TypeParam(p), _) => match subst.get(p) {
            None => {
                subst.insert(p.clone(), arg.clone());
                Ok(())
            }
            Some(existing) if existing == arg => Ok(()),
            // R1: an incoming placeholder never displaces a binding.
            Some(_) if arg.is_unbound_placeholder() => Ok(()),
            // R1: a placeholder binding yields to any other incoming type.
            Some(existing) if existing.is_unbound_placeholder() => {
                subst.insert(p.clone(), arg.clone());
                Ok(())
            }
            // R1, nested: the two sides agree once placeholder slots are read
            // as unknown, so merge them, each slot keeping its known side.
            Some(existing) if eq_modulo_placeholders(existing, arg) => {
                let merged = merge_placeholder_slots(existing, arg);
                subst.insert(p.clone(), merged);
                Ok(())
            }
            // Erased existing yields to concrete incoming: upgrade the binding.
            Some(existing)
                if matches!(existing, Type::TypeParam(_))
                    && !matches!(arg, Type::TypeParam(_)) =>
            {
                subst.insert(p.clone(), arg.clone());
                Ok(())
            }
            // Concrete existing absorbs an erased incoming: keep the concrete.
            Some(existing)
                if !matches!(existing, Type::TypeParam(_))
                    && matches!(arg, Type::TypeParam(_)) =>
            {
                Ok(())
            }
            Some(existing) => Err(TypeArgConflict {
                param: p.clone(),
                existing: existing.clone(),
                incoming: arg.clone(),
            }),
        },

        // Single-inner-Type constructors: recurse on the child.
        (Type::List(d), Type::List(a))
        | (Type::Set(d), Type::Set(a))
        | (Type::Keyed(d), Type::Keyed(a))
        | (Type::Option(d), Type::Option(a))
        | (Type::Complex(d), Type::Complex(a))
        | (Type::Range(d), Type::Range(a)) => unify(d, a, subst),

        // Two-inner-Type constructors.
        (Type::Map(dk, dv), Type::Map(ak, av)) => {
            unify(dk, ak, subst)?;
            unify(dv, av, subst)
        }
        (
            Type::Field {
                domain: dd,
                codomain: dc,
            },
            Type::Field {
                domain: ad,
                codomain: ac,
            },
        ) => {
            unify(dd, ad, subst)?;
            unify(dc, ac, subst)
        }

        // Function: equal arity → unify each param then the return type.
        (
            Type::Function {
                params: dp,
                return_type: dr,
            },
            Type::Function {
                params: ap,
                return_type: ar,
            },
        ) if dp.len() == ap.len() => {
            for (d, a) in dp.iter().zip(ap.iter()) {
                unify(d, a, subst)?;
            }
            unify(dr, ar, subst)
        }

        // Quantity-bearing aggregates: equal shape → unify the quantity slot.
        (
            Type::Point { n: dn, quantity: dq },
            Type::Point { n: an, quantity: aq },
        ) if dn == an => unify(dq, aq, subst),
        (
            Type::Vector { n: dn, quantity: dq },
            Type::Vector { n: an, quantity: aq },
        ) if dn == an => unify(dq, aq, subst),
        (
            Type::Tensor {
                rank: drk,
                n: dn,
                quantity: dq,
            },
            Type::Tensor {
                rank: ark,
                n: an,
                quantity: aq,
            },
        ) if drk == ark && dn == an => unify(dq, aq, subst),
        (
            Type::Matrix {
                m: dm,
                n: dn,
                quantity: dq,
            },
            Type::Matrix {
                m: am,
                n: an,
                quantity: aq,
            },
        ) if dm == am && dn == an => unify(dq, aq, subst),

        // Union: equal length → unify arm-by-arm.
        (Type::Union(da), Type::Union(aa)) if da.len() == aa.len() => {
            for (d, a) in da.iter().zip(aa.iter()) {
                unify(d, a, subst)?;
            }
            Ok(())
        }

        // task 4602 β: Applied — same name + same arity → element-wise unify args.
        (
            Type::Applied { name: dn, args: da },
            Type::Applied { name: an, args: aa },
        ) if dn == an && da.len() == aa.len() => {
            for (d, a) in da.iter().zip(aa.iter()) {
                unify(d, a, subst)?;
            }
            Ok(())
        }

        // task 4602 β: Projection — same member → unify bases.
        (
            Type::Projection { base: db, member: dm },
            Type::Projection { base: ab, member: am },
        ) if dm == am => unify(db, ab, subst),

        // Conservative fallthrough — listed explicitly with NO `_` wildcard so
        // a future `Type` variant forces a compile-time decision here, in
        // lock-step with `type_carries_type_param` and the exhaustive
        // `substitute_type_params`. Every arm below binds nothing and never
        // errors: reaching it means either (a) `declared` is an
        // inner-Type-bearing constructor whose matching-pair arm above did not
        // fire — a structural mismatch (e.g. declared `List<T>` vs arg `Int`,
        // or `Point` of a different `n`), which a type-erased seam (INV-2)
        // treats as a non-error; or (b) `declared` is a leaf with no inner
        // `Type`. (`TypeParam` is consumed by the first arm above.)
        //
        // Inner-Type-bearing constructors (structural mismatch → no binding):
        (Type::List(_), _)
        | (Type::Set(_), _)
        | (Type::Keyed(_), _)
        | (Type::Option(_), _)
        | (Type::Complex(_), _)
        | (Type::Range(_), _)
        | (Type::Map(_, _), _)
        | (Type::Field { .. }, _)
        | (Type::Function { .. }, _)
        | (Type::Point { .. }, _)
        | (Type::Vector { .. }, _)
        | (Type::Tensor { .. }, _)
        | (Type::Matrix { .. }, _)
        | (Type::Union(_), _)
        // task 4602 β: Applied/Projection structural mismatches → no binding.
        | (Type::Applied { .. }, _)
        | (Type::Projection { .. }, _) => Ok(()),

        // Dimension-param scalar: bind when the arg is a concrete Scalar, mirror
        // of the TypeParam arm above (bind / idempotent re-bind = Ok / differing
        // re-bind = Err(TypeArgConflict)). For non-Scalar args the arm falls
        // through to the leaves block and binds nothing (conservative per D8).
        (Type::ScalarParam(p), Type::Scalar { .. }) => match subst.get(p) {
            None => {
                subst.insert(p.clone(), arg.clone());
                Ok(())
            }
            Some(existing) if existing == arg => Ok(()),
            Some(existing) => Err(TypeArgConflict {
                param: p.clone(),
                existing: existing.clone(),
                incoming: arg.clone(),
            }),
        },

        // True leaves (no inner `Type` to bind):
        (Type::Bool, _)
        | (Type::Int, _)
        | (Type::String, _)
        | (Type::Scalar { .. }, _)
        | (Type::Enum(_), _)
        | (Type::StructureRef(_), _)
        | (Type::TraitObject(_), _)
        | (Type::Geometry, _)
        // Feature identity token (task 4808 / P1 γ): inner-Type-free leaf.
        | (Type::Feature, _)
        | (Type::Orientation(_), _)
        | (Type::Frame(_), _)
        | (Type::Transform(_), _)
        | (Type::AffineMap(_), _)
        | (Type::Plane, _)
        | (Type::Axis, _)
        | (Type::Direction, _)
        // Relation directive (γ): a leaf with no inner `Type` to bind.
        | (Type::Relation, _)
        | (Type::BoundingBox, _)
        | (Type::Selector(_), _)
        | (Type::AnySelector, _)
        // Dimension-param scalar against a non-Scalar arg: binds nothing (the
        // ScalarParam vs Scalar{..} case is handled by the arm above; reaching
        // this leaf means arg is not a concrete Scalar).
        | (Type::ScalarParam(_), _)
        | (Type::Error, _) => Ok(()),
    }
}

#[cfg(test)]
mod tests;
