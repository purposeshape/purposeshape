//! Substitution of free identifier uses in a parsed `reify_ast::Expr`. Uses
//! bound by a `Lambda`, `Quantifier` or `Match`-arm binder are left alone, but
//! replacement expressions are NOT alpha-renamed: a free name inside one is
//! captured by an enclosing binder of the same name.

use std::collections::HashMap;

use reify_core::SourceSpan;

/// Substitute constraint parameter references in an AST expression.
///
/// Every FREE use of a name in `bindings` becomes a clone of the bound
/// expression, which keeps that expression's own span. Which uses are free is
/// [`substitute_free_idents`]' single rule set.
pub(crate) fn substitute_expr(
    expr: &reify_ast::Expr,
    bindings: &HashMap<String, reify_ast::Expr>,
) -> reify_ast::Expr {
    substitute_free_idents(expr, &|name, _use_span| bindings.get(name).cloned())
}

/// Clone `expr`, replacing every FREE use of an identifier for which
/// `replace(name, use_span)` returns `Some`.
///
/// The one statement of which uses a binder captures, so every AST-level
/// substitution shares the same scoping rules:
///   * a `Lambda`'s params scope over its body;
///   * a `Quantifier`'s variable scopes over its predicate ONLY — the
///     collection is compiled in the enclosing scope;
///   * a `Match` arm's `VariantBind` local binders scope over that arm's body
///     ONLY — the discriminant and sibling arms sit outside it.
///
/// Those are the complete set of name-binding `ExprKind` forms. `Auto { params }`
/// is not one: its `name = value` entries are call arguments evaluated in the
/// enclosing scope. Every node other than a replaced use keeps its span.
pub(crate) fn substitute_free_idents(
    expr: &reify_ast::Expr,
    replace: &dyn Fn(&str, SourceSpan) -> Option<reify_ast::Expr>,
) -> reify_ast::Expr {
    rewrite_free_idents(expr, replace, &[])
}

/// [`substitute_free_idents`]' recursion; `bound` holds the names the enclosing
/// binders have captured at this point.
fn rewrite_free_idents<'e>(
    expr: &'e reify_ast::Expr,
    replace: &dyn Fn(&str, SourceSpan) -> Option<reify_ast::Expr>,
    bound: &[&'e str],
) -> reify_ast::Expr {
    use reify_ast::{Expr, ExprKind, MatchArm, MatchPattern, StringPart};

    let sub = |e: &'e Expr| rewrite_free_idents(e, replace, bound);
    let sub_box = |e: &'e Expr| Box::new(sub(e));
    let sub_vec = |es: &'e [Expr]| -> Vec<Expr> { es.iter().map(sub).collect() };
    let sub_under = |binders: &mut dyn Iterator<Item = &'e str>, e: &'e Expr| {
        let inner: Vec<&'e str> = bound.iter().copied().chain(binders).collect();
        rewrite_free_idents(e, replace, &inner)
    };

    let kind = match &expr.kind {
        // ── the substitution site ────────────────────────────────────────
        ExprKind::Ident(name) => {
            if !bound.contains(&name.as_str())
                && let Some(replacement) = replace(name, expr.span)
            {
                return replacement;
            }
            ExprKind::Ident(name.clone())
        }

        // ── binders ──────────────────────────────────────────────────────
        ExprKind::Lambda { params, body } => ExprKind::Lambda {
            params: params.clone(),
            body: Box::new(sub_under(&mut params.iter().map(|p| p.name.as_str()), body)),
        },
        ExprKind::Quantifier {
            kind,
            variable,
            variable_span,
            collection,
            predicate,
        } => ExprKind::Quantifier {
            kind: *kind,
            variable: variable.clone(),
            variable_span: *variable_span,
            collection: sub_box(collection),
            predicate: Box::new(sub_under(
                &mut std::iter::once(variable.as_str()),
                predicate,
            )),
        },
        ExprKind::Match { discriminant, arms } => ExprKind::Match {
            discriminant: sub_box(discriminant),
            arms: arms
                .iter()
                .map(|arm| {
                    let mut arm_binders = arm
                        .patterns
                        .iter()
                        .flat_map(|p| match p {
                            MatchPattern::VariantBind { binders, .. } => binders.as_slice(),
                            MatchPattern::Wildcard | MatchPattern::Variant(_) => &[],
                        })
                        .map(|(_, local)| local.as_str());
                    MatchArm {
                        patterns: arm.patterns.clone(),
                        body: sub_under(&mut arm_binders, &arm.body),
                        span: arm.span,
                    }
                })
                .collect(),
        },

        // ── leaves ───────────────────────────────────────────────────────
        ExprKind::NumberLiteral { .. }
        | ExprKind::QuantityLiteral { .. }
        | ExprKind::StringLiteral(_)
        | ExprKind::BoolLiteral(_)
        | ExprKind::EnumAccess { .. }
        | ExprKind::Undef => expr.kind.clone(),

        // ── structural recursion ─────────────────────────────────────────
        ExprKind::Auto { free, params } => ExprKind::Auto {
            free: *free,
            params: params.iter().map(|(n, v)| (n.clone(), sub(v))).collect(),
        },
        ExprKind::BinOp { op, left, right } => ExprKind::BinOp {
            op: op.clone(),
            left: sub_box(left),
            right: sub_box(right),
        },
        ExprKind::UnOp { op, operand } => ExprKind::UnOp {
            op: op.clone(),
            operand: sub_box(operand),
        },
        ExprKind::FunctionCall {
            name,
            args,
            arg_names,
        } => ExprKind::FunctionCall {
            name: name.clone(),
            args: sub_vec(args),
            arg_names: arg_names.clone(),
        },
        ExprKind::MemberAccess { object, member } => ExprKind::MemberAccess {
            object: sub_box(object),
            member: member.clone(),
        },
        ExprKind::Conditional {
            condition,
            then_branch,
            else_branch,
        } => ExprKind::Conditional {
            condition: sub_box(condition),
            then_branch: sub_box(then_branch),
            else_branch: sub_box(else_branch),
        },
        ExprKind::ListLiteral(items) => ExprKind::ListLiteral(sub_vec(items)),
        ExprKind::SetLiteral(items) => ExprKind::SetLiteral(sub_vec(items)),
        ExprKind::MapLiteral(pairs) => {
            ExprKind::MapLiteral(pairs.iter().map(|(k, v)| (sub(k), sub(v))).collect())
        }
        ExprKind::IndexAccess { object, index } => ExprKind::IndexAccess {
            object: sub_box(object),
            index: sub_box(index),
        },
        ExprKind::AdHocSelector {
            base,
            selector,
            args,
        } => ExprKind::AdHocSelector {
            base: sub_box(base),
            selector: selector.clone(),
            args: sub_vec(args),
        },
        ExprKind::Range {
            lower,
            upper,
            lower_inclusive,
            upper_inclusive,
        } => ExprKind::Range {
            lower: lower.as_deref().map(sub_box),
            upper: upper.as_deref().map(sub_box),
            lower_inclusive: *lower_inclusive,
            upper_inclusive: *upper_inclusive,
        },
        ExprKind::QualifiedAccess { qualifier, member } => ExprKind::QualifiedAccess {
            qualifier: sub_box(qualifier),
            member: member.clone(),
        },
        ExprKind::InstanceQualifiedAccess { object, qualified } => {
            ExprKind::InstanceQualifiedAccess {
                object: sub_box(object),
                qualified: sub_box(qualified),
            }
        }
        ExprKind::TraitMethodCall {
            object,
            trait_name,
            method,
            args,
        } => ExprKind::TraitMethodCall {
            object: sub_box(object),
            trait_name: trait_name.clone(),
            method: method.clone(),
            args: sub_vec(args),
        },
        ExprKind::TraitStaticCall {
            trait_name,
            method,
            args,
        } => ExprKind::TraitStaticCall {
            trait_name: trait_name.clone(),
            method: method.clone(),
            args: sub_vec(args),
        },
        ExprKind::VariantConstruct { name, fields } => ExprKind::VariantConstruct {
            name: name.clone(),
            fields: fields.iter().map(|(f, v)| (f.clone(), sub(v))).collect(),
        },
        ExprKind::InterpolatedString(parts) => ExprKind::InterpolatedString(
            parts
                .iter()
                .map(|part| match part {
                    StringPart::Literal(text) => StringPart::Literal(text.clone()),
                    StringPart::Hole(e) => StringPart::Hole(sub_box(e)),
                })
                .collect(),
        ),
    };

    Expr {
        kind,
        span: expr.span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `substitute_expr` must recurse into `ExprKind::Auto`'s `params` value
    /// expressions. A component-fix / seed param (`auto(seed = T.field)`) holds
    /// a full value expression that references real bindings, so instantiating a
    /// structure that binds those names must rewrite them *inside* the auto
    /// param — otherwise monomorphization would carry a stale reference. This is
    /// the one walker that is correctness-relevant for monomorphization (the
    /// LSP/lint walker recursion added alongside it is checked elsewhere).
    /// Mirrors the MapLiteral / FunctionCall substitution recursion arms.
    /// Regression guard for geometric-relations δ (task 4384).
    #[test]
    fn substitute_expr_recurses_into_auto_params() {
        let span = SourceSpan::new(0, 0);

        // `auto(seed = T.field)` — the param value is a member-access whose base
        // `T` references the binding to be substituted; `free` is preserved.
        let auto = reify_ast::Expr {
            kind: reify_ast::ExprKind::Auto {
                free: false,
                params: vec![(
                    "seed".to_string(),
                    reify_ast::Expr {
                        kind: reify_ast::ExprKind::MemberAccess {
                            object: Box::new(reify_ast::Expr {
                                kind: reify_ast::ExprKind::Ident("T".to_string()),
                                span,
                            }),
                            member: "field".to_string(),
                        },
                        span,
                    },
                )],
            },
            span,
        };

        // Bind `T` → `S`.
        let mut bindings: HashMap<String, reify_ast::Expr> = HashMap::new();
        bindings.insert(
            "T".to_string(),
            reify_ast::Expr {
                kind: reify_ast::ExprKind::Ident("S".to_string()),
                span,
            },
        );

        let result = substitute_expr(&auto, &bindings);

        match result.kind {
            reify_ast::ExprKind::Auto { free, params } => {
                assert!(!free, "free flag must be preserved through substitution");
                assert_eq!(params.len(), 1, "param count must be preserved");
                assert_eq!(params[0].0, "seed", "param name must be preserved");
                match &params[0].1.kind {
                    reify_ast::ExprKind::MemberAccess { object, member } => {
                        assert_eq!(member, "field", "member segment must be preserved");
                        match &object.kind {
                            reify_ast::ExprKind::Ident(n) => assert_eq!(
                                n, "S",
                                "auto param value base must be substituted T → S"
                            ),
                            other => panic!("expected substituted Ident(S), got {other:?}"),
                        }
                    }
                    other => panic!("expected MemberAccess param value, got {other:?}"),
                }
            }
            other => panic!("expected ExprKind::Auto, got {other:?}"),
        }
    }

    /// A match arm's payload binder (`Circle { radius: r }`) rebinds `r` over
    /// THAT arm's body, so `substitute_expr` must leave the arm-bound `r` alone —
    /// while the discriminant and a binder-free sibling arm, which sit outside
    /// the binder, still substitute. Constraint-param substitution used to rewrite
    /// the arm-bound name; only the generate-unroll walker had this rule.
    #[test]
    fn substitute_expr_respects_a_match_arm_payload_binder() {
        let source = "structure S {\n    let x = match f(r) { Circle { radius: r } => r * 2, _ => r * 3 }\n}";
        let parsed = reify_syntax::parse(source, reify_core::ModulePath::single("test_subst"));
        assert!(
            parsed.errors.is_empty(),
            "parse errors: {:?}",
            parsed.errors
        );
        let expr = parsed
            .declarations
            .iter()
            .find_map(|decl| match decl {
                reify_ast::Declaration::Structure(s) => s.members.iter().find_map(|m| match m {
                    reify_ast::MemberDecl::Let(l) if l.name == "x" => Some(l.value.clone()),
                    _ => None,
                }),
                _ => None,
            })
            .expect("`let x` must parse");

        let mut bindings: HashMap<String, reify_ast::Expr> = HashMap::new();
        bindings.insert(
            "r".to_string(),
            reify_ast::Expr {
                kind: reify_ast::ExprKind::Ident("outer".to_string()),
                span: SourceSpan::new(0, 0),
            },
        );
        let result = substitute_expr(&expr, &bindings);

        let ident_of = |e: &reify_ast::Expr| match &e.kind {
            reify_ast::ExprKind::Ident(n) => n.clone(),
            other => panic!("expected an Ident, got {other:?}"),
        };
        let left_operand = |e: &reify_ast::Expr| match &e.kind {
            reify_ast::ExprKind::BinOp { left, .. } => ident_of(left),
            other => panic!("expected an arm body `r * k`, got {other:?}"),
        };
        let reify_ast::ExprKind::Match { discriminant, arms } = &result.kind else {
            panic!("expected the Match shape to survive, got {:?}", result.kind);
        };
        let reify_ast::ExprKind::FunctionCall { args, .. } = &discriminant.kind else {
            panic!(
                "expected the `f(r)` discriminant, got {:?}",
                discriminant.kind
            );
        };
        assert_eq!(
            ident_of(&args[0]),
            "outer",
            "the discriminant is outside every binder"
        );
        assert_eq!(
            left_operand(&arms[0].body),
            "r",
            "the arm-bound `r` must survive"
        );
        assert_eq!(
            left_operand(&arms[1].body),
            "outer",
            "a binder-free arm still substitutes"
        );
    }
}
