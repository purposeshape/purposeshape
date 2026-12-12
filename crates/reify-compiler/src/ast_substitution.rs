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
