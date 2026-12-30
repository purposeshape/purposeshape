//! Child enumeration over the parsed AST: `Expr::for_each_child` and its
//! mutable mirror `Expr::for_each_child_mut`, `MemberDecl::child_scopes`,
//! `MemberDecl::for_each_direct_expr`, and `Declaration::member_scopes`.
//!
//! Expressions carry distinct spans, and the expected span sequence is written
//! by hand, so the accessors are pinned by something other than themselves.
//! Child scopes are told apart by the names of the params inside them. An
//! expression that must NOT be yielded starts at 90 or above, so an exact
//! span-list assertion also proves its absence. Each primitive also has one
//! nested exemplar whose grandchildren (or nested scope) must not be yielded,
//! which pins DIRECT.

use reify_ast::{
    Annotation, AssociatedTypeDecl, ChainDecl, ColonBody, ConnectDecl, ConnectOp, ConstraintDecl,
    ConstraintInstDecl, Declaration, DefaultDecl, EnumDecl, EnumVariantDecl, Expr, ExprKind,
    FnBody, FnDef, FnParam, ForallConnectBody, ForallConnectDecl, ForallConstraintBody,
    ForallConstraintDecl, GuardedGroupDecl, IndexClause, KeyedSubMemberEntry, LambdaParam, LetDecl,
    MatchArm,
    MatchArmDeclArmDecl, MatchArmDeclGroupDecl, MatchPattern, MaximizeDecl, MemberDecl,
    MemberScope, MetaBlockDecl, MinimizeDecl, ModuleDecl, OccurrenceDef, ParamDecl, PortDecl,
    PortRef, PurposeApplicationDecl, PurposeDef, QuantifierKind, RelateDecl, ScopeOrigin,
    SketchDecl, StringPart, StructureDef, SubDecl, SubDerivation, SubDerivationKind,
    SubDisposition, SubDispositionKind, SubForm, SubParamOverride, TraitDecl, TypeExpr, TypeExprKind,
    UnitExpr, WhereClause,
};
use reify_core::{ContentHash, PortDirection, SourceSpan, SpannedIdent};

fn span(start: u32) -> SourceSpan {
    SourceSpan::new(start, start + 1)
}

fn spans(starts: &[u32]) -> Vec<SourceSpan> {
    starts.iter().copied().map(span).collect()
}

fn leaf(name: &str, start: u32) -> Expr {
    Expr {
        kind: ExprKind::Ident(name.to_string()),
        span: span(start),
    }
}

fn boxed(name: &str, start: u32) -> Box<Expr> {
    Box::new(leaf(name, start))
}

fn node(kind: ExprKind) -> Expr {
    Expr {
        kind,
        span: SourceSpan::new(0, 1000),
    }
}

fn child_spans(expr: &Expr) -> Vec<SourceSpan> {
    let mut seen = Vec::new();
    expr.for_each_child(&mut |child| seen.push(child.span));
    seen
}

fn child_spans_mut(expr: &mut Expr) -> Vec<SourceSpan> {
    let mut seen = Vec::new();
    expr.for_each_child_mut(&mut |child| seen.push(child.span));
    seen
}

/// One exemplar per children-bearing `ExprKind` variant, with the starts of
/// its direct children's spans in the order they must be visited.
fn exemplars_with_children() -> Vec<(&'static str, Expr, Vec<u32>)> {
    vec![
        (
            "BinOp",
            node(ExprKind::BinOp {
                op: "+".to_string(),
                left: boxed("l", 1),
                right: boxed("r", 2),
            }),
            vec![1, 2],
        ),
        (
            "UnOp",
            node(ExprKind::UnOp {
                op: "-".to_string(),
                operand: boxed("x", 1),
            }),
            vec![1],
        ),
        (
            "FunctionCall",
            node(ExprKind::FunctionCall {
                name: "f".to_string(),
                args: vec![leaf("a", 1), leaf("b", 2)],
                arg_names: vec![None, Some("b".to_string())],
            }),
            vec![1, 2],
        ),
        (
            "MemberAccess",
            node(ExprKind::MemberAccess {
                object: boxed("o", 1),
                member: "m".to_string(),
            }),
            vec![1],
        ),
        (
            "Conditional",
            node(ExprKind::Conditional {
                condition: boxed("c", 1),
                then_branch: boxed("t", 2),
                else_branch: boxed("e", 3),
            }),
            vec![1, 2, 3],
        ),
        (
            "ListLiteral",
            node(ExprKind::ListLiteral(vec![leaf("a", 1), leaf("b", 2)])),
            vec![1, 2],
        ),
        (
            "SetLiteral",
            node(ExprKind::SetLiteral(vec![leaf("a", 1), leaf("b", 2)])),
            vec![1, 2],
        ),
        (
            "MapLiteral",
            node(ExprKind::MapLiteral(vec![
                (leaf("k1", 1), leaf("v1", 2)),
                (leaf("k2", 3), leaf("v2", 4)),
            ])),
            vec![1, 2, 3, 4],
        ),
        (
            "IndexAccess",
            node(ExprKind::IndexAccess {
                object: boxed("o", 1),
                index: boxed("i", 2),
            }),
            vec![1, 2],
        ),
        (
            "Match",
            node(ExprKind::Match {
                discriminant: boxed("d", 1),
                arms: vec![
                    MatchArm {
                        patterns: vec![MatchPattern::Variant("In".to_string())],
                        body: leaf("in_body", 2),
                        span: span(90),
                    },
                    MatchArm {
                        patterns: vec![MatchPattern::Wildcard],
                        body: leaf("other_body", 3),
                        span: span(91),
                    },
                ],
            }),
            vec![1, 2, 3],
        ),
        (
            "Lambda",
            node(ExprKind::Lambda {
                params: vec![LambdaParam {
                    name: "x".to_string(),
                    type_expr: Some(TypeExpr {
                        kind: TypeExprKind::Named {
                            name: "Real".to_string(),
                            type_args: Vec::new(),
                        },
                        span: span(90),
                    }),
                    span: span(91),
                }],
                body: boxed("body", 1),
            }),
            vec![1],
        ),
        (
            "Quantifier",
            node(ExprKind::Quantifier {
                kind: QuantifierKind::ForAll,
                variable: "x".to_string(),
                variable_span: span(90),
                collection: boxed("coll", 1),
                predicate: boxed("pred", 2),
            }),
            vec![1, 2],
        ),
        (
            "AdHocSelector",
            node(ExprKind::AdHocSelector {
                base: boxed("base", 1),
                selector: "face".to_string(),
                args: vec![leaf("a", 2), leaf("b", 3)],
            }),
            vec![1, 2, 3],
        ),
        (
            "QualifiedAccess",
            node(ExprKind::QualifiedAccess {
                qualifier: boxed("Foo", 1),
                member: "bar".to_string(),
            }),
            vec![1],
        ),
        (
            "InstanceQualifiedAccess",
            node(ExprKind::InstanceQualifiedAccess {
                object: boxed("obj", 1),
                qualified: boxed("qualified", 2),
            }),
            vec![1, 2],
        ),
        (
            "Range",
            node(ExprKind::Range {
                lower: Some(boxed("lo", 1)),
                upper: Some(boxed("hi", 2)),
                lower_inclusive: true,
                upper_inclusive: false,
            }),
            vec![1, 2],
        ),
        (
            "Range with only an upper bound",
            node(ExprKind::Range {
                lower: None,
                upper: Some(boxed("hi", 1)),
                lower_inclusive: false,
                upper_inclusive: true,
            }),
            vec![1],
        ),
        (
            "TraitMethodCall",
            node(ExprKind::TraitMethodCall {
                object: boxed("obj", 1),
                trait_name: "T".to_string(),
                method: "m".to_string(),
                args: vec![leaf("a", 2), leaf("b", 3)],
            }),
            vec![1, 2, 3],
        ),
        (
            "TraitStaticCall",
            node(ExprKind::TraitStaticCall {
                trait_name: "T".to_string(),
                method: "m".to_string(),
                args: vec![leaf("a", 1), leaf("b", 2)],
            }),
            vec![1, 2],
        ),
        (
            "VariantConstruct",
            node(ExprKind::VariantConstruct {
                name: "Circle".to_string(),
                fields: vec![
                    ("radius".to_string(), leaf("r", 1)),
                    ("centre".to_string(), leaf("c", 2)),
                ],
            }),
            vec![1, 2],
        ),
        (
            "InterpolatedString",
            node(ExprKind::InterpolatedString(vec![
                StringPart::Literal("a=".to_string()),
                StringPart::Hole(boxed("a", 1)),
                StringPart::Literal(", b=".to_string()),
                StringPart::Hole(boxed("b", 2)),
            ])),
            vec![1, 2],
        ),
        (
            "Auto",
            node(ExprKind::Auto {
                free: false,
                params: vec![
                    ("x".to_string(), leaf("x", 1)),
                    ("orientation".to_string(), leaf("o", 2)),
                ],
            }),
            vec![1, 2],
        ),
    ]
}

#[test]
fn every_expr_kind_with_children_yields_them_in_source_order() {
    for (name, expr, expected) in exemplars_with_children() {
        assert_eq!(child_spans(&expr), spans(&expected), "{name}");
    }
}

#[test]
fn for_each_child_does_not_descend_into_grandchildren() {
    let mut expr = node(ExprKind::BinOp {
        op: "+".to_string(),
        left: Box::new(Expr {
            kind: ExprKind::BinOp {
                op: "*".to_string(),
                left: boxed("a", 90),
                right: boxed("b", 91),
            },
            span: span(1),
        }),
        right: boxed("c", 2),
    });
    assert_eq!(child_spans(&expr), spans(&[1, 2]));
    assert_eq!(child_spans_mut(&mut expr), spans(&[1, 2]));
}

#[test]
fn leaf_expr_kinds_yield_no_children() {
    let leaves = [
        (
            "NumberLiteral",
            ExprKind::NumberLiteral {
                value: 1.0,
                is_real: true,
            },
        ),
        (
            "QuantityLiteral",
            ExprKind::QuantityLiteral {
                value: 80.0,
                unit: UnitExpr::Unit("mm".to_string()),
            },
        ),
        ("StringLiteral", ExprKind::StringLiteral("s".to_string())),
        ("BoolLiteral", ExprKind::BoolLiteral(true)),
        ("Ident", ExprKind::Ident("x".to_string())),
        (
            "EnumAccess",
            ExprKind::EnumAccess {
                type_name: "Direction".to_string(),
                variant: "In".to_string(),
            },
        ),
        ("Undef", ExprKind::Undef),
        (
            "Auto without params",
            ExprKind::Auto {
                free: true,
                params: Vec::new(),
            },
        ),
        (
            "InterpolatedString of literals only",
            ExprKind::InterpolatedString(vec![StringPart::Literal("plain".to_string())]),
        ),
    ];
    for (name, kind) in leaves {
        assert_eq!(child_spans(&node(kind)), Vec::new(), "{name}");
    }
}

#[test]
fn for_each_child_mut_visits_the_same_children_as_for_each_child() {
    for (name, mut expr, _) in exemplars_with_children() {
        let shared = child_spans(&expr);
        assert_eq!(child_spans_mut(&mut expr), shared, "{name}");

        expr.for_each_child_mut(&mut |child| child.kind = ExprKind::Ident("rewritten".to_string()));
        let mut rewritten = Vec::new();
        expr.for_each_child(&mut |child| rewritten.push((child.span, child.kind.clone())));
        let expected: Vec<_> = shared
            .into_iter()
            .map(|s| (s, ExprKind::Ident("rewritten".to_string())))
            .collect();
        assert_eq!(rewritten, expected, "{name}");
    }
}

// ── MemberDecl::child_scopes ────────────────────────────────────────────────

fn no_span() -> SourceSpan {
    SourceSpan::new(0, 1)
}

/// `param <name>` with no default, guard or annotation.
fn param_decl(name: &str) -> ParamDecl {
    ParamDecl {
        name: name.to_string(),
        doc: None,
        is_priv: false,
        type_expr: None,
        default: None,
        where_clause: None,
        annotations: Vec::new(),
        span: no_span(),
        content_hash: ContentHash(0),
    }
}

fn param(name: &str) -> MemberDecl {
    MemberDecl::Param(param_decl(name))
}

/// `let <name> = <value>` with no guard.
fn let_decl(name: &str, value: Expr) -> LetDecl {
    LetDecl {
        name: name.to_string(),
        doc: None,
        is_pub: false,
        is_priv: false,
        is_aux: false,
        type_expr: None,
        value,
        where_clause: None,
        annotations: Vec::new(),
        span: no_span(),
        content_hash: ContentHash(0),
    }
}

fn let_member(name: &str) -> MemberDecl {
    MemberDecl::Let(let_decl(name, leaf("v", 1)))
}

/// `constraint <expr>` with no guard.
fn constraint_decl(expr: Expr) -> ConstraintDecl {
    ConstraintDecl {
        is_priv: false,
        label: None,
        expr,
        where_clause: None,
        span: no_span(),
        content_hash: ContentHash(0),
    }
}

fn constraint() -> MemberDecl {
    MemberDecl::Constraint(constraint_decl(leaf("c", 1)))
}

/// A bodyless `fn f()` with no params or annotations.
fn fn_def() -> FnDef {
    FnDef {
        name: "f".to_string(),
        doc: None,
        is_pub: false,
        type_params: Vec::new(),
        params: Vec::new(),
        return_type: None,
        body: None,
        span: no_span(),
        content_hash: ContentHash(0),
        annotations: Vec::new(),
    }
}

fn fn_member() -> MemberDecl {
    MemberDecl::Fn(fn_def())
}

fn relate() -> MemberDecl {
    MemberDecl::Relate(RelateDecl {
        relations: vec![leaf("r", 1)],
        span: no_span(),
        content_hash: ContentHash(0),
    })
}

fn guarded(members: Vec<MemberDecl>, else_members: Vec<MemberDecl>) -> MemberDecl {
    MemberDecl::GuardedGroup(GuardedGroupDecl {
        condition: leaf("cond", 1),
        members,
        else_members,
        span: no_span(),
        content_hash: ContentHash(0),
    })
}

fn port(members: Vec<MemberDecl>) -> MemberDecl {
    MemberDecl::Port(PortDecl {
        name: "p".to_string(),
        direction: Some(PortDirection::In),
        type_name: "FluidPort".to_string(),
        is_priv: false,
        members,
        frame_expr: None,
        where_clause: None,
        span: no_span(),
        content_hash: ContentHash(0),
    })
}

fn sketch(members: Vec<MemberDecl>) -> MemberDecl {
    MemberDecl::Sketch(SketchDecl {
        name: "profile".to_string(),
        members,
        span: no_span(),
        content_hash: ContentHash(0),
    })
}

fn match_arm_group(arms: Vec<(&str, MemberDecl)>) -> MemberDecl {
    MemberDecl::MatchArmDeclGroup(MatchArmDeclGroupDecl {
        discriminant: leaf("d", 1),
        arms: arms
            .into_iter()
            .map(|(pattern, member)| MatchArmDeclArmDecl {
                patterns: vec![pattern.to_string()],
                member: Box::new(member),
                span: no_span(),
            })
            .collect(),
        span: no_span(),
        content_hash: ContentHash(0),
    })
}

/// A sub of the form `form`, with nothing else declared.
fn sub(name: &str, form: SubForm) -> SubDecl {
    SubDecl {
        name: name.to_string(),
        form,
        where_clause: None,
        is_aux: false,
        is_priv: false,
        pose_expr: None,
        relate_relations: Vec::new(),
        span: no_span(),
        content_hash: ContentHash(0),
    }
}

/// `sub <name> [index] = Foo(args)`: opens no child scope.
fn instantiation(name: &str, args: Vec<(String, Expr)>, index: Option<IndexClause>) -> SubDecl {
    sub(
        name,
        SubForm::Instantiation {
            structure_name: "Foo".to_string(),
            type_args: Vec::new(),
            args,
            index,
        },
    )
}

/// `sub <name> : Foo { body }`.
fn colon_sub(name: &str, body: ColonBody) -> SubDecl {
    sub(
        name,
        SubForm::Colon {
            structure_name: "Foo".to_string(),
            type_args: Vec::new(),
            body: Some(body),
        },
    )
}

/// `sub <name> : Foo { overrides members }`.
fn sub_with_body(
    name: &str,
    overrides: Vec<SubParamOverride>,
    members: Vec<MemberDecl>,
) -> SubDecl {
    colon_sub(name, ColonBody::Members { members, overrides })
}

/// `"<key>" => { param_overrides overrides }`.
fn keyed_entry(
    key: &str,
    param_overrides: Vec<SubParamOverride>,
    overrides: Vec<MemberDecl>,
) -> KeyedSubMemberEntry {
    KeyedSubMemberEntry {
        key: key.to_string(),
        overrides,
        param_overrides,
        span: no_span(),
    }
}

/// The clause `mirror of a across <plane> { members }`.
fn mirror_of_a(members: Vec<MemberDecl>) -> SubDerivation {
    SubDerivation {
        kind: SubDerivationKind::Mirror {
            plane: leaf("plane", 1),
        },
        prototype: SpannedIdent {
            name: "a".to_string(),
            span: no_span(),
        },
        param_overrides: Vec::new(),
        param_resets: Vec::new(),
        dispositions: Vec::new(),
        members,
        span: no_span(),
    }
}

/// `sub <name> = <derivation>`.
fn derived_sub(name: &str, derivation: SubDerivation) -> SubDecl {
    sub(name, SubForm::Derived(Box::new(derivation)))
}

/// The names of the params in each child scope `member` opens, scope by scope.
fn scope_param_names(member: &MemberDecl) -> Vec<Vec<String>> {
    member
        .child_scopes()
        .map(|scope| {
            scope
                .iter()
                .map(|m| match m {
                    MemberDecl::Param(p) => p.name.clone(),
                    _ => "<not a param>".to_string(),
                })
                .collect()
        })
        .collect()
}

fn names(groups: &[&[&str]]) -> Vec<Vec<String>> {
    groups
        .iter()
        .map(|group| group.iter().map(|n| n.to_string()).collect())
        .collect()
}

#[test]
fn child_scopes_yields_each_scope_a_member_opens() {
    let cases: Vec<(&str, MemberDecl, Vec<Vec<String>>)> = vec![
        (
            "GuardedGroup: then branch, then else branch",
            guarded(vec![param("then")], vec![param("else")]),
            names(&[&["then"], &["else"]]),
        ),
        ("Port body", port(vec![param("a")]), names(&[&["a"]])),
        ("Sketch body", sketch(vec![param("a")]), names(&[&["a"]])),
        (
            "Sub with a specialization body",
            MemberDecl::Sub(sub_with_body(
                "s",
                Vec::new(),
                vec![param("a"), param("b")],
            )),
            names(&[&["a", "b"]]),
        ),
        (
            "keyed Sub: one scope per entry, in entry order",
            MemberDecl::Sub(colon_sub(
                "s",
                ColonBody::Keyed(vec![
                    keyed_entry("k1", Vec::new(), vec![param("a")]),
                    keyed_entry("k2", Vec::new(), vec![param("b")]),
                ]),
            )),
            names(&[&["a"], &["b"]]),
        ),
        (
            "MatchArmDeclGroup: one single-member scope per arm, in arm order",
            match_arm_group(vec![("A", param("a")), ("B", param("b"))]),
            names(&[&["a"], &["b"]]),
        ),
        (
            "derived Sub: the derived body",
            MemberDecl::Sub(derived_sub("s", mirror_of_a(vec![param("a")]))),
            names(&[&["a"]]),
        ),
        (
            "bare-instantiation Sub",
            MemberDecl::Sub(instantiation("s", Vec::new(), None)),
            Vec::new(),
        ),
        ("Param", param("a"), Vec::new()),
        ("Let", let_member("a"), Vec::new()),
        ("Constraint", constraint(), Vec::new()),
        ("Fn", fn_member(), Vec::new()),
        ("Relate", relate(), Vec::new()),
    ];
    for (name, member, expected) in cases {
        assert_eq!(scope_param_names(&member), expected, "{name}");
    }
}

#[test]
fn child_scopes_does_not_flatten_nested_scopes() {
    let member = port(vec![guarded(vec![param("x")], Vec::new())]);
    let scopes: Vec<&[MemberDecl]> = member.child_scopes().collect();
    assert_eq!(scopes.len(), 1, "only the port body itself");
    assert!(
        matches!(scopes[0], [MemberDecl::GuardedGroup(_)]),
        "the port body holds the guarded group, not the param inside its branch"
    );
}

#[test]
fn child_scopes_borrows_the_members_own_lists() {
    let member = guarded(vec![param("then")], vec![param("else")]);
    let MemberDecl::GuardedGroup(group) = &member else {
        unreachable!()
    };
    let scopes: Vec<&[MemberDecl]> = member.child_scopes().collect();
    assert_eq!(scopes.len(), 2);
    assert!(std::ptr::eq(scopes[0], group.members.as_slice()));
    assert!(std::ptr::eq(scopes[1], group.else_members.as_slice()));
}

// ── MemberDecl::for_each_direct_expr ────────────────────────────────────────

fn direct_expr_spans(member: &MemberDecl) -> Vec<SourceSpan> {
    let mut seen = Vec::new();
    member.for_each_direct_expr(&mut |e| seen.push(e.span));
    seen
}

fn where_at(start: u32) -> Option<WhereClause> {
    Some(WhereClause {
        condition: leaf("guard", start),
        span: no_span(),
    })
}

fn ident(name: &str) -> SpannedIdent {
    SpannedIdent {
        name: name.to_string(),
        span: no_span(),
    }
}

/// `param <name> = <default>`, whose default starts at `start`. Placed inside a
/// child scope, it is an expression `for_each_direct_expr` must not yield.
fn param_with_default(name: &str, start: u32) -> MemberDecl {
    MemberDecl::Param(ParamDecl {
        default: Some(leaf("default", start)),
        ..param_decl(name)
    })
}

fn named(values: &[(&str, u32)]) -> Vec<(String, Expr)> {
    values
        .iter()
        .map(|&(name, start)| (name.to_string(), leaf(name, start)))
        .collect()
}

/// [`named`], for the braces' assignments, whose names are one-hop paths.
/// The braces assignment `name = <leaf at start> [where guard]`.
fn assignment(name: &str, start: u32, guard: Option<WhereClause>) -> SubParamOverride {
    SubParamOverride {
        name: ident(name).into(),
        value: leaf(name, start),
        guard,
    }
}

fn real_type() -> TypeExpr {
    TypeExpr {
        kind: TypeExprKind::Named {
            name: "Real".to_string(),
            type_args: Vec::new(),
        },
        span: no_span(),
    }
}

/// A derived sub carrying every expression-bearing derivation part: an `at`
/// pose at 1, the operand at 2, a guarded override (value 3, guard 4), an
/// unguarded override (value 5), a `keep … using` plane at 6 and an `exclude`
/// with none. The pose is the sub's own expression that a derived sub really
/// carries, and yielding it before the operand is the walk order, not source
/// order.
fn derived_sub_with_every_part(kind: SubDerivationKind) -> MemberDecl {
    let mut derivation = mirror_of_a(vec![param_with_default("inner", 90)]);
    derivation.kind = kind;
    derivation.param_overrides = vec![
        SubParamOverride {
            name: ident("z").into(),
            value: leaf("z_value", 3),
            guard: where_at(4),
        },
        SubParamOverride {
            name: ident("w").into(),
            value: leaf("w_value", 5),
            guard: None,
        },
    ];
    derivation.param_resets = vec![ident("h").into()];
    derivation.dispositions = vec![
        SubDisposition {
            kind: SubDispositionKind::Keep,
            path: vec![ident("web"), ident("hub")],
            using_plane: Some(leaf("using", 6)),
            span: no_span(),
        },
        SubDisposition {
            kind: SubDispositionKind::Exclude,
            path: vec![ident("rib")],
            using_plane: None,
            span: no_span(),
        },
    ];
    MemberDecl::Sub(SubDecl {
        pose_expr: Some(leaf("pose", 1)),
        ..derived_sub("b", derivation)
    })
}

#[test]
fn derived_sub_yields_its_operand_override_values_and_guards_and_using_plane() {
    let cases = [
        (
            "mirror",
            SubDerivationKind::Mirror {
                plane: leaf("plane", 2),
            },
        ),
        (
            "image",
            SubDerivationKind::Image {
                transform: leaf("transform", 2),
            },
        ),
    ];
    for (name, kind) in cases {
        let member = derived_sub_with_every_part(kind);
        assert_eq!(
            direct_expr_spans(&member),
            spans(&[1, 2, 3, 4, 5, 6]),
            "{name}: the derived body's members (default at 90) are a child scope, not \
             direct expressions"
        );
    }
}

#[test]
fn an_indexed_instantiation_yields_its_own_expressions() {
    let index = IndexClause {
        binder: ident("i"),
        domain: leaf("domain", 4),
    };
    let indexed = MemberDecl::Sub(SubDecl {
        pose_expr: Some(leaf("pose", 3)),
        relate_relations: vec![leaf("relation", 5)],
        where_clause: where_at(6),
        ..instantiation("s", named(&[("a", 1), ("b", 2)]), Some(index))
    });
    assert_eq!(
        direct_expr_spans(&indexed),
        spans(&[1, 2, 3, 4, 5, 6]),
        "args, pose, index domain, relations, then where"
    );
}

#[test]
fn a_specialized_sub_yields_its_override_values_but_not_braces_guards() {
    let specialization = MemberDecl::Sub(SubDecl {
        pose_expr: Some(leaf("pose", 3)),
        relate_relations: vec![leaf("relation", 4)],
        where_clause: where_at(5),
        ..sub_with_body(
            "s",
            vec![assignment("t", 1, where_at(90)), assignment("w", 2, None)],
            vec![param_with_default("inner", 91)],
        )
    });
    assert_eq!(
        direct_expr_spans(&specialization),
        spans(&[1, 2, 3, 4, 5]),
        "override values, pose, relations, then where; never the braces guard (90) or the \
         body's members (91)"
    );
}

#[test]
fn a_keyed_sub_yields_its_where_and_entry_values_but_not_braces_guards() {
    let keyed = MemberDecl::Sub(SubDecl {
        where_clause: where_at(1),
        ..colon_sub(
            "k",
            ColonBody::Keyed(vec![
                keyed_entry(
                    "intake",
                    vec![assignment("area", 2, where_at(93))],
                    vec![param_with_default("inner", 92)],
                ),
                keyed_entry(
                    "exhaust",
                    vec![
                        assignment("area", 3, None),
                        assignment("depth", 4, where_at(94)),
                    ],
                    Vec::new(),
                ),
            ]),
        )
    });
    assert_eq!(
        direct_expr_spans(&keyed),
        spans(&[1, 2, 3, 4]),
        "the sub's where, then each entry's override values in entry order; never an entry's \
         braces guards (93, 94) or its overrides' members (92)"
    );
}

#[test]
fn member_kinds_yield_their_direct_expressions() {
    let connect = |start: u32| ConnectDecl {
        left: PortRef {
            expr: leaf("left", start),
        },
        operator: ConnectOp::Forward,
        right: PortRef {
            expr: leaf("right", start + 1),
        },
        connector_type: Some("BoltSet".to_string()),
        params: named(&[("grade", start + 2), ("count", start + 3)]),
        port_mappings: vec![("shaft".to_string(), "bore".to_string())],
        span: no_span(),
        content_hash: ContentHash(0),
    };
    let chain = |starts: &[u32]| ChainDecl {
        elements: starts.iter().map(|&s| leaf("element", s)).collect(),
        span: no_span(),
        content_hash: ContentHash(0),
    };
    let constraint_inst = |starts: (u32, u32), guard: u32| ConstraintInstDecl {
        name: "MinWall".to_string(),
        args: named(&[("wall", starts.0), ("depth", starts.1)]),
        where_clause: where_at(guard),
        span: no_span(),
        content_hash: ContentHash(0),
    };

    let cases: Vec<(&str, MemberDecl, Vec<u32>)> = vec![
        (
            "Param: default, where",
            MemberDecl::Param(ParamDecl {
                default: Some(leaf("default", 1)),
                where_clause: where_at(2),
                ..param_decl("p")
            }),
            vec![1, 2],
        ),
        (
            "Param whose default is compound: the default itself, never its operands",
            MemberDecl::Param(ParamDecl {
                default: Some(Expr {
                    kind: ExprKind::BinOp {
                        op: "+".to_string(),
                        left: boxed("a", 90),
                        right: boxed("b", 91),
                    },
                    span: span(1),
                }),
                ..param_decl("p")
            }),
            vec![1],
        ),
        (
            "Let: value, where",
            MemberDecl::Let(LetDecl {
                where_clause: where_at(2),
                ..let_decl("l", leaf("value", 1))
            }),
            vec![1, 2],
        ),
        (
            "Constraint: expr, where",
            MemberDecl::Constraint(ConstraintDecl {
                where_clause: where_at(2),
                ..constraint_decl(leaf("expr", 1))
            }),
            vec![1, 2],
        ),
        (
            "ConstraintInst: args, where",
            MemberDecl::ConstraintInst(constraint_inst((1, 2), 3)),
            vec![1, 2, 3],
        ),
        (
            "PurposeApplication: args, where",
            MemberDecl::PurposeApplication(PurposeApplicationDecl {
                name: "robust".to_string(),
                args: vec![leaf("a", 1), leaf("b", 2)],
                arg_names: vec![None, Some("b".to_string())],
                where_clause: where_at(3),
                span: no_span(),
                content_hash: ContentHash(0),
            }),
            vec![1, 2, 3],
        ),
        (
            "Minimize: expr, where",
            MemberDecl::Minimize(MinimizeDecl {
                expr: leaf("volume", 1),
                where_clause: where_at(2),
                span: no_span(),
                content_hash: ContentHash(0),
            }),
            vec![1, 2],
        ),
        (
            "Maximize: expr, where",
            MemberDecl::Maximize(MaximizeDecl {
                expr: leaf("thickness", 1),
                where_clause: where_at(2),
                span: no_span(),
                content_hash: ContentHash(0),
            }),
            vec![1, 2],
        ),
        (
            "GuardedGroup: condition only, never a branch member's expressions",
            guarded(
                vec![param_with_default("a", 90)],
                vec![param_with_default("b", 91)],
            ),
            vec![1],
        ),
        (
            "Port: frame, where, never the body",
            MemberDecl::Port(PortDecl {
                name: "p".to_string(),
                direction: Some(PortDirection::Out),
                type_name: "MechanicalPort".to_string(),
                is_priv: false,
                members: vec![param_with_default("d", 90)],
                frame_expr: Some(leaf("frame", 1)),
                where_clause: where_at(2),
                span: no_span(),
                content_hash: ContentHash(0),
            }),
            vec![1, 2],
        ),
        (
            "Connect: left, right, param values",
            MemberDecl::Connect(connect(1)),
            vec![1, 2, 3, 4],
        ),
        (
            "Chain: elements",
            MemberDecl::Chain(chain(&[1, 2, 3])),
            vec![1, 2, 3],
        ),
        (
            "ForallConnect over a connect: collection, then the connect",
            MemberDecl::ForallConnect(ForallConnectDecl {
                variable: "v".to_string(),
                collection: leaf("coll", 1),
                body: ForallConnectBody::Connect(Box::new(connect(2))),
                span: no_span(),
                content_hash: ContentHash(0),
            }),
            vec![1, 2, 3, 4, 5],
        ),
        (
            "ForallConnect over a chain: collection, then the elements",
            MemberDecl::ForallConnect(ForallConnectDecl {
                variable: "v".to_string(),
                collection: leaf("coll", 1),
                body: ForallConnectBody::Chain(chain(&[2, 3])),
                span: no_span(),
                content_hash: ContentHash(0),
            }),
            vec![1, 2, 3],
        ),
        (
            "ForallConstraint over a constraint: collection, expr, where",
            MemberDecl::ForallConstraint(ForallConstraintDecl {
                variable: "v".to_string(),
                collection: leaf("coll", 1),
                body: ForallConstraintBody::Constraint(ConstraintDecl {
                    where_clause: where_at(3),
                    ..constraint_decl(leaf("expr", 2))
                }),
                span: no_span(),
                content_hash: ContentHash(0),
            }),
            vec![1, 2, 3],
        ),
        (
            "ForallConstraint over an instantiation: collection, args, where",
            MemberDecl::ForallConstraint(ForallConstraintDecl {
                variable: "v".to_string(),
                collection: leaf("coll", 1),
                body: ForallConstraintBody::Instantiation(constraint_inst((2, 3), 4)),
                span: no_span(),
                content_hash: ContentHash(0),
            }),
            vec![1, 2, 3, 4],
        ),
        (
            "MatchArmDeclGroup: discriminant only, never an arm's member",
            match_arm_group(vec![("A", param_with_default("a", 90))]),
            vec![1],
        ),
        (
            "Relate: relations",
            MemberDecl::Relate(RelateDecl {
                relations: vec![leaf("r1", 1), leaf("r2", 2)],
                span: no_span(),
                content_hash: ContentHash(0),
            }),
            vec![1, 2],
        ),
    ];
    for (name, member, expected) in cases {
        assert_eq!(direct_expr_spans(&member), spans(&expected), "{name}");
    }
}

#[test]
fn fn_sketch_and_expression_free_members_yield_nothing() {
    let cases: Vec<(&str, MemberDecl)> = vec![
        (
            "Fn: its params and body open the fn's own scope",
            MemberDecl::Fn(FnDef {
                params: vec![FnParam {
                    name: "x".to_string(),
                    is_self: false,
                    type_expr: real_type(),
                    default: Some(leaf("x_default", 90)),
                    span: no_span(),
                }],
                body: Some(FnBody {
                    let_bindings: vec![let_decl("y", leaf("y_value", 91))],
                    result_expr: leaf("result", 92),
                }),
                annotations: vec![Annotation {
                    name: "doc".to_string(),
                    args: vec![leaf("annotation_arg", 93)],
                    span: no_span(),
                }],
                ..fn_def()
            }),
        ),
        (
            "Sketch: its body is a child scope",
            sketch(vec![param_with_default("a", 90)]),
        ),
        (
            "AssociatedType",
            MemberDecl::AssociatedType(AssociatedTypeDecl {
                name: "Material".to_string(),
                default_type: Some(real_type()),
                span: no_span(),
                content_hash: ContentHash(0),
            }),
        ),
        (
            "MetaBlock",
            MemberDecl::MetaBlock(MetaBlockDecl {
                entries: vec![("description".to_string(), "A bracket".to_string())],
                span: no_span(),
                content_hash: ContentHash(0),
            }),
        ),
        (
            "Param whose only expression is an annotation arg",
            MemberDecl::Param(ParamDecl {
                annotations: vec![Annotation {
                    name: "range".to_string(),
                    args: vec![leaf("annotation_arg", 90)],
                    span: no_span(),
                }],
                ..param_decl("p")
            }),
        ),
    ];
    for (name, member) in cases {
        assert_eq!(direct_expr_spans(&member), Vec::new(), "{name}");
    }
}

// ── Declaration::member_scopes ──────────────────────────────────────────────

fn decl_span(start: u32) -> SourceSpan {
    SourceSpan::new(start, start + 10)
}

/// `structure <name> { <members> }` spanning `start..start + 10`.
fn structure_def(name: &str, start: u32, members: Vec<MemberDecl>) -> StructureDef {
    StructureDef {
        name: name.to_string(),
        doc: None,
        is_pub: false,
        type_params: Vec::new(),
        trait_bounds: Vec::new(),
        members,
        span: decl_span(start),
        content_hash: ContentHash(0),
        pragmas: Vec::new(),
        annotations: Vec::new(),
    }
}

fn occurrence(name: &str, start: u32, members: Vec<MemberDecl>) -> Declaration {
    Declaration::Occurrence(OccurrenceDef {
        name: name.to_string(),
        doc: None,
        is_pub: false,
        type_params: Vec::new(),
        trait_bounds: Vec::new(),
        members,
        span: decl_span(start),
        content_hash: ContentHash(0),
        pragmas: Vec::new(),
        annotations: Vec::new(),
    })
}

fn trait_decl(name: &str, start: u32, members: Vec<MemberDecl>) -> Declaration {
    Declaration::Trait(TraitDecl {
        name: name.to_string(),
        doc: None,
        is_pub: false,
        type_params: Vec::new(),
        refinements: Vec::new(),
        members,
        span: decl_span(start),
        content_hash: ContentHash(0),
        pragmas: Vec::new(),
        annotations: Vec::new(),
    })
}

fn purpose(
    name: &str,
    start: u32,
    members: Vec<MemberDecl>,
    structures: Vec<StructureDef>,
) -> Declaration {
    Declaration::Purpose(PurposeDef {
        name: name.to_string(),
        is_pub: false,
        type_params: Vec::new(),
        params: Vec::new(),
        members,
        defaults: Vec::new(),
        structures,
        span: decl_span(start),
        content_hash: ContentHash(0),
        pragmas: Vec::new(),
        annotations: Vec::new(),
    })
}

/// A scope as plain data: its owner, the names of the params in its members,
/// its span and its origin.
type ScopeSummary = (String, Vec<String>, SourceSpan, ScopeOrigin);

fn summarize(scope: MemberScope<'_>) -> ScopeSummary {
    let param_names = scope
        .members
        .iter()
        .map(|m| match m {
            MemberDecl::Param(p) => p.name.clone(),
            _ => "<not a param>".to_string(),
        })
        .collect();
    (
        scope.owner.to_string(),
        param_names,
        scope.span,
        scope.origin,
    )
}

fn scope_summaries(decl: &Declaration) -> Vec<ScopeSummary> {
    decl.member_scopes().map(summarize).collect()
}

fn summary(owner: &str, params: &[&str], start: u32, origin: ScopeOrigin) -> ScopeSummary {
    (
        owner.to_string(),
        params.iter().map(|p| p.to_string()).collect(),
        decl_span(start),
        origin,
    )
}

#[test]
fn a_structure_yields_its_body_as_one_scope() {
    let decl = Declaration::Structure(structure_def("S", 10, vec![param("width")]));
    assert_eq!(
        scope_summaries(&decl),
        vec![summary("S", &["width"], 10, ScopeOrigin::DeclarationBody)]
    );
}

#[test]
fn a_structure_scope_borrows_the_structures_own_member_list() {
    let decl = Declaration::Structure(structure_def("S", 10, vec![param("width")]));
    let Declaration::Structure(s) = &decl else {
        unreachable!()
    };
    let scopes: Vec<MemberScope<'_>> = decl.member_scopes().collect();
    assert_eq!(scopes.len(), 1);
    assert!(std::ptr::eq(scopes[0].members, s.members.as_slice()));
}

#[test]
fn occurrence_and_trait_each_yield_their_body_as_one_scope() {
    let cases: Vec<(&str, Declaration, Vec<ScopeSummary>)> = vec![
        (
            "Occurrence",
            occurrence("Weld", 20, vec![param("heat")]),
            vec![summary("Weld", &["heat"], 20, ScopeOrigin::DeclarationBody)],
        ),
        (
            "Trait",
            trait_decl("Rigid", 30, vec![param("stiffness")]),
            vec![summary(
                "Rigid",
                &["stiffness"],
                30,
                ScopeOrigin::DeclarationBody,
            )],
        ),
    ];
    for (name, decl, expected) in cases {
        assert_eq!(scope_summaries(&decl), expected, "{name}");
    }
}

#[test]
fn a_purpose_yields_its_body_then_each_nested_structure_in_source_order() {
    let decl = purpose(
        "P",
        100,
        vec![param("own")],
        vec![
            structure_def("A", 110, vec![param("a")]),
            structure_def("B", 130, vec![param("b")]),
        ],
    );
    assert_eq!(
        scope_summaries(&decl),
        vec![
            summary("P", &["own"], 100, ScopeOrigin::DeclarationBody),
            summary("A", &["a"], 110, ScopeOrigin::NestedStructure),
            summary("B", &["b"], 130, ScopeOrigin::NestedStructure),
        ]
    );
}

#[test]
fn a_purpose_without_nested_structures_yields_only_its_body() {
    let decl = purpose("P", 100, vec![param("own")], Vec::new());
    assert_eq!(
        scope_summaries(&decl),
        vec![summary("P", &["own"], 100, ScopeOrigin::DeclarationBody)]
    );
}

#[test]
fn member_less_declaration_kinds_yield_no_scope() {
    let cases: Vec<(&str, Declaration)> = vec![
        (
            "Module",
            Declaration::Module(ModuleDecl {
                path: "a.b".to_string(),
                span: decl_span(0),
                content_hash: ContentHash(0),
            }),
        ),
        (
            "Default",
            Declaration::Default(DefaultDecl {
                type_expr: real_type(),
                value: leaf("steel", 90),
                span: decl_span(20),
                content_hash: ContentHash(0),
            }),
        ),
        (
            "Enum",
            Declaration::Enum(EnumDecl {
                name: "Finish".to_string(),
                doc: None,
                is_pub: false,
                type_params: Vec::new(),
                variants: vec![EnumVariantDecl::unit("Matte")],
                span: decl_span(40),
                content_hash: ContentHash(0),
                annotations: Vec::new(),
            }),
        ),
    ];
    for (name, decl) in cases {
        assert_eq!(scope_summaries(&decl), Vec::new(), "{name}");
    }
}

fn annotation(name: &str) -> Vec<Annotation> {
    vec![Annotation {
        name: name.to_string(),
        args: Vec::new(),
        span: decl_span(200),
    }]
}

fn annotation_names(scope: &MemberScope<'_>) -> Vec<String> {
    scope.annotations.iter().map(|a| a.name.clone()).collect()
}

#[test]
fn each_member_scope_carries_its_own_entitys_annotations() {
    let mut structure = structure_def("S", 10, vec![param("width")]);
    structure.annotations = annotation("on_structure");

    let mut occurrence = occurrence("Weld", 20, vec![param("heat")]);
    let Declaration::Occurrence(o) = &mut occurrence else {
        unreachable!()
    };
    o.annotations = annotation("on_occurrence");

    let mut trait_ = trait_decl("Rigid", 30, vec![param("stiffness")]);
    let Declaration::Trait(t) = &mut trait_ else {
        unreachable!()
    };
    t.annotations = annotation("on_trait");

    let mut nested = structure_def("A", 110, vec![param("a")]);
    nested.annotations = annotation("on_nested");
    let mut purpose_ = purpose("P", 100, vec![param("own")], vec![nested]);
    let Declaration::Purpose(p) = &mut purpose_ else {
        unreachable!()
    };
    p.annotations = annotation("on_purpose");

    let cases: Vec<(&str, Declaration, Vec<Vec<&str>>)> = vec![
        (
            "Structure",
            Declaration::Structure(structure),
            vec![vec!["on_structure"]],
        ),
        ("Occurrence", occurrence, vec![vec!["on_occurrence"]]),
        ("Trait", trait_, vec![vec!["on_trait"]]),
        (
            "Purpose",
            purpose_,
            vec![vec!["on_purpose"], vec!["on_nested"]],
        ),
    ];
    for (name, decl, expected) in &cases {
        let got: Vec<Vec<String>> = decl
            .member_scopes()
            .map(|scope| annotation_names(&scope))
            .collect();
        assert_eq!(&got, expected, "{name}");
    }

    let (_, purpose_decl, _) = &cases[3];
    let Declaration::Purpose(p) = purpose_decl else {
        unreachable!()
    };
    let scopes: Vec<MemberScope<'_>> = purpose_decl.member_scopes().collect();
    assert_eq!(scopes.len(), 2);
    assert!(std::ptr::eq(
        scopes[1].annotations,
        p.structures[0].annotations.as_slice()
    ));

    let enum_decl = Declaration::Enum(EnumDecl {
        name: "Finish".to_string(),
        doc: None,
        is_pub: false,
        type_params: Vec::new(),
        variants: vec![EnumVariantDecl::unit("Matte")],
        span: decl_span(40),
        content_hash: ContentHash(0),
        annotations: annotation("on_enum"),
    });
    assert_eq!(enum_decl.member_scopes().count(), 0, "Enum");
}
