//! Substitution of free identifier uses in a parsed `reify_ast::Expr`. Uses
//! bound by a `Lambda`, `Quantifier` or `Match`-arm binder are left alone, and
//! the substitution is capture-avoiding: a binder whose name is free in a
//! replacement landing under it is renamed to a primed name (`x'`, `x''`, ...).
//! Source identifiers cannot contain `'`, so a primed name never collides with
//! a written one, and nothing is renamed unless a capture occurs. The rule is
//! stated in docs/reify-language-spec.md §4.1.3.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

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
/// enclosing scope. A binder whose name is free in a replacement landing in
/// its scope is renamed, with its uses, to its name followed by `'`s, so the
/// replacement keeps its meaning. Every node other than a replaced use keeps
/// its span.
pub(crate) fn substitute_free_idents(
    expr: &reify_ast::Expr,
    replace: &dyn Fn(&str, SourceSpan) -> Option<reify_ast::Expr>,
) -> reify_ast::Expr {
    rewrite_free_idents(expr, replace, &[])
        .expect("a capture names an enclosing binder, and the root has none")
}

/// A binder in scope: the name the source WROTE, which its uses match, and the
/// name the output EMITS for it, which differs only once it has been renamed.
#[derive(Clone)]
struct Binder<'e> {
    written: &'e str,
    emitted: Cow<'e, str>,
}

/// The binder at scope index `depth` would capture a free name of a
/// replacement landing in its scope.
#[derive(Debug)]
struct Capture {
    depth: usize,
}

/// [`substitute_free_idents`]' recursion; `scope` holds the enclosing
/// binders, outermost first.
fn rewrite_free_idents<'e>(
    expr: &'e reify_ast::Expr,
    replace: &dyn Fn(&str, SourceSpan) -> Option<reify_ast::Expr>,
    scope: &[Binder<'e>],
) -> Result<reify_ast::Expr, Capture> {
    use reify_ast::{Expr, ExprKind, LambdaParam, StringPart};

    let sub = |e: &'e Expr| rewrite_free_idents(e, replace, scope);
    let sub_box = |e: &'e Expr| sub(e).map(Box::new);
    let sub_vec = |es: &'e [Expr]| es.iter().map(sub).collect::<Result<Vec<_>, _>>();

    let kind = match &expr.kind {
        // ── the substitution site ────────────────────────────────────────
        ExprKind::Ident(name) => return rewrite_ident(name, expr.span, replace, scope),

        // ── binders ──────────────────────────────────────────────────────
        ExprKind::Lambda { params, body } => {
            let (body, group) = rewrite_under_binders(
                params.iter().map(|p| p.name.as_str()),
                body,
                replace,
                scope,
            )?;
            ExprKind::Lambda {
                params: params
                    .iter()
                    .map(|p| LambdaParam {
                        name: emitted_name(&group, &p.name),
                        ..p.clone()
                    })
                    .collect(),
                body: Box::new(body),
            }
        }
        ExprKind::Quantifier {
            kind,
            variable,
            variable_span,
            collection,
            predicate,
        } => {
            let collection = sub_box(collection)?;
            let (predicate, group) =
                rewrite_under_binders([variable.as_str()], predicate, replace, scope)?;
            ExprKind::Quantifier {
                kind: *kind,
                variable: emitted_name(&group, variable),
                variable_span: *variable_span,
                collection,
                predicate: Box::new(predicate),
            }
        }
        ExprKind::Match { discriminant, arms } => ExprKind::Match {
            discriminant: sub_box(discriminant)?,
            arms: arms
                .iter()
                .map(|arm| rewrite_match_arm(arm, replace, scope))
                .collect::<Result<_, _>>()?,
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
            params: params
                .iter()
                .map(|(n, v)| Ok((n.clone(), sub(v)?)))
                .collect::<Result<_, _>>()?,
        },
        ExprKind::BinOp { op, left, right } => ExprKind::BinOp {
            op: op.clone(),
            left: sub_box(left)?,
            right: sub_box(right)?,
        },
        ExprKind::UnOp { op, operand } => ExprKind::UnOp {
            op: op.clone(),
            operand: sub_box(operand)?,
        },
        ExprKind::FunctionCall {
            name,
            args,
            arg_names,
        } => ExprKind::FunctionCall {
            name: name.clone(),
            args: sub_vec(args)?,
            arg_names: arg_names.clone(),
        },
        ExprKind::MemberAccess { object, member } => ExprKind::MemberAccess {
            object: sub_box(object)?,
            member: member.clone(),
        },
        ExprKind::Conditional {
            condition,
            then_branch,
            else_branch,
        } => ExprKind::Conditional {
            condition: sub_box(condition)?,
            then_branch: sub_box(then_branch)?,
            else_branch: sub_box(else_branch)?,
        },
        ExprKind::ListLiteral(items) => ExprKind::ListLiteral(sub_vec(items)?),
        ExprKind::SetLiteral(items) => ExprKind::SetLiteral(sub_vec(items)?),
        ExprKind::MapLiteral(pairs) => ExprKind::MapLiteral(
            pairs
                .iter()
                .map(|(k, v)| Ok((sub(k)?, sub(v)?)))
                .collect::<Result<_, _>>()?,
        ),
        ExprKind::IndexAccess { object, index } => ExprKind::IndexAccess {
            object: sub_box(object)?,
            index: sub_box(index)?,
        },
        ExprKind::AdHocSelector {
            base,
            selector,
            args,
        } => ExprKind::AdHocSelector {
            base: sub_box(base)?,
            selector: selector.clone(),
            args: sub_vec(args)?,
        },
        ExprKind::Range {
            lower,
            upper,
            lower_inclusive,
            upper_inclusive,
        } => ExprKind::Range {
            lower: lower.as_deref().map(sub_box).transpose()?,
            upper: upper.as_deref().map(sub_box).transpose()?,
            lower_inclusive: *lower_inclusive,
            upper_inclusive: *upper_inclusive,
        },
        ExprKind::QualifiedAccess { qualifier, member } => ExprKind::QualifiedAccess {
            qualifier: sub_box(qualifier)?,
            member: member.clone(),
        },
        ExprKind::InstanceQualifiedAccess { object, qualified } => {
            ExprKind::InstanceQualifiedAccess {
                object: sub_box(object)?,
                qualified: sub_box(qualified)?,
            }
        }
        ExprKind::TraitMethodCall {
            object,
            trait_name,
            method,
            args,
        } => ExprKind::TraitMethodCall {
            object: sub_box(object)?,
            trait_name: trait_name.clone(),
            method: method.clone(),
            args: sub_vec(args)?,
        },
        ExprKind::TraitStaticCall {
            trait_name,
            method,
            args,
        } => ExprKind::TraitStaticCall {
            trait_name: trait_name.clone(),
            method: method.clone(),
            args: sub_vec(args)?,
        },
        ExprKind::VariantConstruct { name, fields } => ExprKind::VariantConstruct {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(f, v)| Ok((f.clone(), sub(v)?)))
                .collect::<Result<_, _>>()?,
        },
        ExprKind::InterpolatedString(parts) => ExprKind::InterpolatedString(
            parts
                .iter()
                .map(|part| match part {
                    StringPart::Literal(text) => Ok(StringPart::Literal(text.clone())),
                    StringPart::Hole(e) => sub_box(e).map(StringPart::Hole),
                })
                .collect::<Result<_, _>>()?,
        ),
    };

    Ok(Expr {
        kind,
        span: expr.span,
    })
}

/// An identifier use. A use bound in `scope` emits its binder's emitted name.
/// A free use `replace` maps becomes the replacement, unless a binder in
/// `scope` emits one of the replacement's free names: that is a capture by
/// the innermost such binder.
fn rewrite_ident(
    name: &str,
    span: SourceSpan,
    replace: &dyn Fn(&str, SourceSpan) -> Option<reify_ast::Expr>,
    scope: &[Binder<'_>],
) -> Result<reify_ast::Expr, Capture> {
    let ident = |name: &str| reify_ast::Expr {
        kind: reify_ast::ExprKind::Ident(name.to_string()),
        span,
    };
    if let Some(binder) = scope.iter().rev().find(|b| b.written == name) {
        return Ok(ident(&binder.emitted));
    }
    let Some(replacement) = replace(name, span) else {
        return Ok(ident(name));
    };
    if !scope.is_empty() {
        let free = free_idents(&replacement);
        if let Some(depth) = scope.iter().rposition(|b| free.contains(&*b.emitted)) {
            return Err(Capture { depth });
        }
    }
    Ok(replacement)
}

/// The names `expr` uses free, by [`substitute_free_idents`]' own rules.
fn free_idents(expr: &reify_ast::Expr) -> HashSet<String> {
    let names = RefCell::new(HashSet::new());
    substitute_free_idents(expr, &|name, _use_span| {
        names.borrow_mut().insert(name.to_string());
        None
    });
    names.into_inner()
}

/// One match arm: its patterns' `VariantBind` locals are one binder group over
/// its body.
fn rewrite_match_arm<'e>(
    arm: &'e reify_ast::MatchArm,
    replace: &dyn Fn(&str, SourceSpan) -> Option<reify_ast::Expr>,
    scope: &[Binder<'e>],
) -> Result<reify_ast::MatchArm, Capture> {
    use reify_ast::MatchPattern;

    let locals = arm
        .patterns
        .iter()
        .flat_map(|p| match p {
            MatchPattern::VariantBind { binders, .. } => binders.as_slice(),
            MatchPattern::Wildcard | MatchPattern::Variant(_) => &[],
        })
        .map(|(_field, local)| local.as_str());
    let (body, group) = rewrite_under_binders(locals, &arm.body, replace, scope)?;
    let patterns = arm
        .patterns
        .iter()
        .map(|p| match p {
            MatchPattern::VariantBind { name, binders } => MatchPattern::VariantBind {
                name: name.clone(),
                binders: binders
                    .iter()
                    .map(|(field, local)| (field.clone(), emitted_name(&group, local)))
                    .collect(),
            },
            MatchPattern::Wildcard | MatchPattern::Variant(_) => p.clone(),
        })
        .collect();
    Ok(reify_ast::MatchArm {
        patterns,
        body,
        span: arm.span,
    })
}

/// Walk `body` with one binder group pushed onto `scope`: a lambda's params, a
/// quantifier's variable, or one match arm's payload locals. A name written
/// twice in the group is one binder. Each time the walk reports a capture by a
/// binder of this group, that binder is renamed and the body walked again; a
/// capture by an enclosing binder propagates. Returns the body and the group's
/// binders with their final emitted names.
fn rewrite_under_binders<'e>(
    written: impl IntoIterator<Item = &'e str>,
    body: &'e reify_ast::Expr,
    replace: &dyn Fn(&str, SourceSpan) -> Option<reify_ast::Expr>,
    scope: &[Binder<'e>],
) -> Result<(reify_ast::Expr, Vec<Binder<'e>>), Capture> {
    let base = scope.len();
    let mut inner = scope.to_vec();
    for name in written {
        if inner[base..].iter().all(|b| b.written != name) {
            inner.push(Binder {
                written: name,
                emitted: Cow::Borrowed(name),
            });
        }
    }
    loop {
        match rewrite_free_idents(body, replace, &inner) {
            Ok(body) => return Ok((body, inner.split_off(base))),
            Err(Capture { depth }) if depth >= base => {
                inner[depth].emitted = Cow::Owned(fresh_name(&inner, depth));
            }
            Err(capture) => return Err(capture),
        }
    }
}

/// A new emitted name for the binder at `depth`: its current one followed by
/// `'`s, the first that no binder in `scope` emits. Every rename lengthens the
/// name, so repeated captures of one binder always make progress.
fn fresh_name(scope: &[Binder<'_>], depth: usize) -> String {
    let mut name = scope[depth].emitted.to_string();
    loop {
        name.push('\'');
        if scope.iter().all(|b| b.emitted != name) {
            return name;
        }
    }
}

/// The name the output emits for the binder `group` holds for `written`.
fn emitted_name(group: &[Binder<'_>], written: &str) -> String {
    group
        .iter()
        .find(|b| b.written == written)
        .map(|b| b.emitted.to_string())
        .expect("every name a binder group was built from is one of its binders")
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
        let expr = parse_let_value("match f(r) { Circle { radius: r } => r * 2, _ => r * 3 }");
        let result = substitute_expr(&expr, &binding("r", ident("outer")));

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
            ident_name(&args[0]),
            "outer",
            "the discriminant is outside every binder"
        );
        assert_eq!(
            ident_name(operands(&arms[0].body).0),
            "r",
            "the arm-bound `r` must survive"
        );
        assert_eq!(
            ident_name(operands(&arms[1].body).0),
            "outer",
            "a binder-free arm still substitutes"
        );
    }

    // ── capture avoidance ────────────────────────────────────────────────────
    //
    // Every capture test binds `r -> x` and lands the replacement under a
    // binder the source also wrote `x`. The binder's output name is whatever
    // the walker picks; what is pinned is alpha-equivalence: the binder no
    // longer shares the replacement's free name, and its own uses follow it.

    /// A lambda param written `x` must not capture the replacement's free `x`.
    #[test]
    fn a_lambda_param_does_not_capture_a_replacements_free_name() {
        let result = substitute_expr(&parse_let_value("|x| r + x"), &r_to_x());

        let (param, body) = sole_lambda_param(&result);
        assert_ne!(param, "x", "the param would capture the replacement's `x`");
        let (left, right) = operands(body);
        assert_eq!(ident_name(left), "x", "the replacement keeps its free `x`");
        assert_eq!(ident_name(right), param, "the param's own use follows it");
    }

    /// A quantifier variable written `x` must not capture the replacement's
    /// free `x` in its predicate; the collection sits outside the binder.
    #[test]
    fn a_quantifier_variable_does_not_capture_a_replacements_free_name() {
        let result = substitute_expr(&parse_let_value("forall x in xs: x > r"), &r_to_x());

        let reify_ast::ExprKind::Quantifier {
            variable,
            collection,
            predicate,
            ..
        } = &result.kind
        else {
            panic!(
                "expected the Quantifier shape to survive, got {:?}",
                result.kind
            );
        };
        assert_ne!(
            variable, "x",
            "the variable would capture the replacement's `x`"
        );
        assert_eq!(ident_name(collection), "xs", "the collection is untouched");
        let (left, right) = operands(predicate);
        assert_eq!(
            ident_name(left),
            variable,
            "the variable's own use follows it"
        );
        assert_eq!(ident_name(right), "x", "the replacement keeps its free `x`");
    }

    /// A match arm's payload local written `x` must not capture the
    /// replacement's free `x` in that arm's body; a binder-free sibling arm
    /// takes the replacement unchanged.
    #[test]
    fn a_match_arm_binder_does_not_capture_a_replacements_free_name() {
        let result = substitute_expr(
            &parse_let_value("match s { Circle { radius: x } => x > r, _ => r > 0 }"),
            &r_to_x(),
        );

        let reify_ast::ExprKind::Match { arms, .. } = &result.kind else {
            panic!("expected the Match shape to survive, got {:?}", result.kind);
        };
        let [reify_ast::MatchPattern::VariantBind { binders, .. }] = arms[0].patterns.as_slice()
        else {
            panic!(
                "expected arm 0's one `Circle {{ .. }}` pattern, got {:?}",
                arms[0].patterns
            );
        };
        let [(field, local)] = binders.as_slice() else {
            panic!("expected one payload binder, got {binders:?}");
        };
        assert_eq!(field, "radius", "the payload field name is not a binder");
        assert_ne!(local, "x", "the local would capture the replacement's `x`");
        let (left, right) = operands(&arms[0].body);
        assert_eq!(ident_name(left), local, "the local's own use follows it");
        assert_eq!(ident_name(right), "x", "the replacement keeps its free `x`");
        assert_eq!(
            ident_name(operands(&arms[1].body).0),
            "x",
            "a binder-free arm takes the replacement as is"
        );
    }

    /// Both of two nested lambda params written `x` sit over the replacement,
    /// so neither may keep the name `x`; the body's `x` use follows the inner.
    #[test]
    fn nested_same_name_binders_both_avoid_a_replacements_free_name() {
        let result = substitute_expr(&parse_let_value("|x| |x| r + x"), &r_to_x());

        let (outer, inner_lambda) = sole_lambda_param(&result);
        let (inner, body) = sole_lambda_param(inner_lambda);
        assert_ne!(
            outer, "x",
            "the outer param would capture the replacement's `x`"
        );
        assert_ne!(
            inner, "x",
            "the inner param would capture the replacement's `x`"
        );
        let (left, right) = operands(body);
        assert_eq!(ident_name(left), "x", "the replacement keeps its free `x`");
        assert_eq!(
            ident_name(right),
            inner,
            "the use follows the innermost binder"
        );
    }

    // ── no needless renaming ─────────────────────────────────────────────────
    //
    // entity.rs's `referenced_by_predicate` probe reads `substitute_expr(..) !=
    // input` as "the param is referenced", and `InstantiationHoists` matches
    // instantiated predicates exactly, so a binder is renamed only when it
    // would really capture.

    /// A replacement whose free name no binder shares renames nothing: the
    /// result is exactly the hand-written `|x| y + x`.
    #[test]
    fn a_replacement_no_binder_would_capture_renames_nothing() {
        let expected = parse_let_value("|x| y + x");
        let (_, expected_body) = sole_lambda_param(&expected);
        // The `y` use itself, so the replacement carries the span the
        // expected tree records for it.
        let y = operands(expected_body).0.clone();

        let result = substitute_expr(&parse_let_value("|x| r + x"), &binding("r", y));

        assert_eq!(result, expected);
    }

    /// A quantifier's collection sits outside its variable, so a replacement
    /// landing there is not captured and the variable keeps its name.
    #[test]
    fn a_replacement_in_a_quantifier_collection_renames_nothing() {
        let result = substitute_expr(&parse_let_value("forall x in r: x > 0"), &r_to_x());

        let reify_ast::ExprKind::Quantifier {
            variable,
            collection,
            predicate,
            ..
        } = &result.kind
        else {
            panic!(
                "expected the Quantifier shape to survive, got {:?}",
                result.kind
            );
        };
        assert_eq!(variable, "x", "nothing under the variable was replaced");
        assert_eq!(
            ident_name(collection),
            "x",
            "the collection takes the replacement"
        );
        assert_eq!(
            ident_name(operands(predicate).0),
            "x",
            "the variable's use is untouched"
        );
    }

    /// A binding with no use replaces nothing, so the result equals the input
    /// even though the binding's free name matches a binder.
    #[test]
    fn an_unused_binding_returns_the_input_unchanged() {
        let input = parse_let_value("|x| r + x");

        let result = substitute_expr(&input, &binding("q", ident("x")));

        assert_eq!(result, input);
    }

    // ── helpers ──────────────────────────────────────────────────────────────

    /// Parse `expr_src` as the value of `let probe` in a one-member structure.
    fn parse_let_value(expr_src: &str) -> reify_ast::Expr {
        let source = format!("structure S {{\n    let probe = {expr_src}\n}}");
        let parsed = reify_syntax::parse(&source, reify_core::ModulePath::single("test_subst"));
        assert!(
            parsed.errors.is_empty(),
            "parse errors in `{expr_src}`: {:?}",
            parsed.errors
        );
        parsed
            .declarations
            .iter()
            .find_map(|decl| match decl {
                reify_ast::Declaration::Structure(s) => s.members.iter().find_map(|m| match m {
                    reify_ast::MemberDecl::Let(l) if l.name == "probe" => Some(l.value.clone()),
                    _ => None,
                }),
                _ => None,
            })
            .expect("`let probe` must parse")
    }

    fn ident(name: &str) -> reify_ast::Expr {
        reify_ast::Expr {
            kind: reify_ast::ExprKind::Ident(name.to_string()),
            span: SourceSpan::new(0, 0),
        }
    }

    fn binding(name: &str, replacement: reify_ast::Expr) -> HashMap<String, reify_ast::Expr> {
        HashMap::from([(name.to_string(), replacement)])
    }

    /// `r -> x`: the replacement every capture test lands under an `x` binder.
    fn r_to_x() -> HashMap<String, reify_ast::Expr> {
        binding("r", ident("x"))
    }

    fn ident_name(e: &reify_ast::Expr) -> &str {
        match &e.kind {
            reify_ast::ExprKind::Ident(n) => n,
            other => panic!("expected an Ident, got {other:?}"),
        }
    }

    fn operands(e: &reify_ast::Expr) -> (&reify_ast::Expr, &reify_ast::Expr) {
        match &e.kind {
            reify_ast::ExprKind::BinOp { left, right, .. } => (left, right),
            other => panic!("expected a binary operation, got {other:?}"),
        }
    }

    /// A one-param lambda's param name and body.
    fn sole_lambda_param(e: &reify_ast::Expr) -> (&str, &reify_ast::Expr) {
        match &e.kind {
            reify_ast::ExprKind::Lambda { params, body } => match params.as_slice() {
                [param] => (&param.name, body),
                _ => panic!("expected one lambda param, got {params:?}"),
            },
            other => panic!("expected a Lambda, got {other:?}"),
        }
    }
}
