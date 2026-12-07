//! Child enumeration over the parsed AST: `Expr::for_each_child` and its
//! mutable mirror `Expr::for_each_child_mut`.
//!
//! Every exemplar's direct children are `Ident` leaves with distinct spans, and
//! the expected span sequence is written by hand, so the accessors are pinned by
//! something other than themselves.

use reify_ast::{
    Expr, ExprKind, LambdaParam, MatchArm, MatchPattern, QuantifierKind, StringPart, TypeExpr,
    TypeExprKind, UnitExpr,
};
use reify_core::SourceSpan;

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
