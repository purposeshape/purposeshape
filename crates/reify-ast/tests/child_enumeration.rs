//! Child enumeration over the parsed AST: `Expr::for_each_child` and its
//! mutable mirror `Expr::for_each_child_mut`, and `MemberDecl::child_scopes`.
//!
//! Every exemplar's direct children are `Ident` leaves with distinct spans, and
//! the expected span sequence is written by hand, so the accessors are pinned by
//! something other than themselves. Child scopes are told apart by the names of
//! the params inside them.

use reify_ast::{
    ConstraintDecl, Expr, ExprKind, FnDef, GuardedGroupDecl, KeyedSubMemberEntry, LambdaParam,
    LetDecl, MatchArm, MatchArmDeclArmDecl, MatchArmDeclGroupDecl, MatchPattern, MemberDecl,
    ParamDecl, PortDecl, QuantifierKind, RelateDecl, SketchDecl, StringPart, SubDecl,
    SubDerivation, SubDerivationKind, TypeExpr, TypeExprKind, UnitExpr,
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

fn param(name: &str) -> MemberDecl {
    MemberDecl::Param(ParamDecl {
        name: name.to_string(),
        doc: None,
        is_priv: false,
        type_expr: None,
        default: None,
        where_clause: None,
        annotations: Vec::new(),
        span: no_span(),
        content_hash: ContentHash(0),
    })
}

fn let_member(name: &str) -> MemberDecl {
    MemberDecl::Let(LetDecl {
        name: name.to_string(),
        doc: None,
        is_pub: false,
        is_priv: false,
        is_aux: false,
        type_expr: None,
        value: leaf("v", 1),
        where_clause: None,
        annotations: Vec::new(),
        span: no_span(),
        content_hash: ContentHash(0),
    })
}

fn constraint() -> MemberDecl {
    MemberDecl::Constraint(ConstraintDecl {
        is_priv: false,
        label: None,
        expr: leaf("c", 1),
        where_clause: None,
        span: no_span(),
        content_hash: ContentHash(0),
    })
}

fn fn_member() -> MemberDecl {
    MemberDecl::Fn(FnDef {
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
    })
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

/// A bare instantiation `sub <name> = Foo()`: opens no child scope.
fn bare_sub(name: &str) -> SubDecl {
    SubDecl {
        name: name.to_string(),
        structure_name: "Foo".to_string(),
        type_args: Vec::new(),
        args: Vec::new(),
        is_collection: false,
        where_clause: None,
        body: None,
        spec_param_overrides: Vec::new(),
        spec_param_override_guards: Vec::new(),
        keyed_members: Vec::new(),
        is_aux: false,
        is_priv: false,
        pose_expr: None,
        index_binder: None,
        index_domain: None,
        relate_relations: Vec::new(),
        derivation: None,
        span: no_span(),
        content_hash: ContentHash(0),
    }
}

/// `sub <name> : Foo { members }`.
fn sub_with_body(name: &str, members: Vec<MemberDecl>) -> SubDecl {
    SubDecl {
        body: Some(members),
        ..bare_sub(name)
    }
}

/// `sub <name> : Foo { "k" => { overrides } … }`.
fn keyed_sub(name: &str, entries: Vec<(&str, Vec<MemberDecl>)>) -> SubDecl {
    SubDecl {
        keyed_members: entries
            .into_iter()
            .map(|(key, overrides)| KeyedSubMemberEntry {
                key: key.to_string(),
                overrides,
                param_overrides: Vec::new(),
                param_override_guards: Vec::new(),
                span: no_span(),
            })
            .collect(),
        ..bare_sub(name)
    }
}

/// `sub <name> = mirror of a across <plane> { members }`. Upholds SubDecl's
/// discriminator invariant: every specialization-scope field is empty.
fn derived_sub(name: &str, members: Vec<MemberDecl>) -> SubDecl {
    SubDecl {
        structure_name: String::new(),
        derivation: Some(Box::new(SubDerivation {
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
        })),
        ..bare_sub(name)
    }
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
            MemberDecl::Sub(sub_with_body("s", vec![param("a"), param("b")])),
            names(&[&["a", "b"]]),
        ),
        (
            "keyed Sub: one scope per entry, in entry order",
            MemberDecl::Sub(keyed_sub(
                "s",
                vec![("k1", vec![param("a")]), ("k2", vec![param("b")])],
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
            MemberDecl::Sub(derived_sub("s", vec![param("a")])),
            names(&[&["a"]]),
        ),
        (
            "bare-instantiation Sub",
            MemberDecl::Sub(bare_sub("s")),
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
