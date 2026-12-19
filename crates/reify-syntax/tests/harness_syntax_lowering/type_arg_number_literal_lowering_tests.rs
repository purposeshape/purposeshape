//! Lowering tests for a `number_literal` in type-argument position
//! (`Matrix<2, 3, Real>`, `Tensor<1, 3, Real>`).
//!
//! A numeric type argument lowers to `TypeExprKind::IntegerLiteral(u32)`.
//! The grammar's `number_literal` token also admits `_` digit separators,
//! fractions and exponents, so the lowering must decide what each of those
//! means in an integer slot:
//!
//! * `_` separators are value-faithful: `1_000` lowers to `IntegerLiteral(1000)`.
//! * A fractional or exponent form (`2.5`, `2.0`, `1e2`) and a value above
//!   `u32::MAX` are refused with a parse error located at the literal, and the
//!   refused argument is left out of the list. None of them lowers to a
//!   placeholder `IntegerLiteral(0)`.
//!
//! The tests drive only the public `reify_syntax::parse` seam.

use reify_ast::{ParseError, TypeExpr, TypeExprKind};

/// Parse a one-function source and return its parse errors together with the
/// type arguments of the function's return type. Unlike a clean-parse helper,
/// this does not assert the errors are empty: refusal is what several of these
/// tests pin.
fn parse_return_type_args(source: &str) -> (Vec<ParseError>, Vec<TypeExpr>) {
    let module = reify_syntax::parse(
        source,
        reify_core::ModulePath::single("type_arg_number_literal_lowering_test"),
    );
    let decls = &module.declarations;
    assert_eq!(
        decls.len(),
        1,
        "expected exactly one declaration in {:?}, got {:?}",
        source,
        decls
    );
    let reify_ast::Declaration::Function(f) = &decls[0] else {
        panic!("expected a Function declaration, got {:?}", decls[0]);
    };
    let rt = f.return_type.as_ref().expect("expected a return type");
    let TypeExprKind::Named { type_args, .. } = &rt.kind else {
        panic!("expected the return type to be Named, got {:?}", rt.kind);
    };
    (module.errors.clone(), type_args.clone())
}

/// The kinds of the lowered type arguments, for whole-list comparisons.
fn kinds(args: &[TypeExpr]) -> Vec<TypeExprKind> {
    args.iter().map(|a| a.kind.clone()).collect()
}

fn named(name: &str) -> TypeExprKind {
    TypeExprKind::Named {
        name: name.to_string(),
        type_args: Vec::new(),
    }
}

/// Assert exactly one parse error, that its message quotes `literal` in
/// backticks, and that its span slices `source` to exactly `literal`.
fn assert_one_error_at_literal(source: &str, errors: &[ParseError], literal: &str) {
    assert_eq!(
        errors.len(),
        1,
        "expected exactly one parse error for {:?}, got {:?}",
        source,
        errors
    );
    let quoted = format!("`{literal}`");
    assert!(
        errors[0].message.contains(&quoted),
        "the error message must quote the literal as {quoted}, got {:?}",
        errors[0].message
    );
    let span = errors[0].span;
    assert_eq!(
        &source[span.start as usize..span.end as usize],
        literal,
        "the error span must cover exactly the refused literal"
    );
}

fn assert_no_integer_literal(args: &[TypeExpr], value: u32) {
    assert!(
        !args
            .iter()
            .any(|a| a.kind == TypeExprKind::IntegerLiteral(value)),
        "no type argument may lower to IntegerLiteral({value}), got {:?}",
        kinds(args)
    );
}

/// Reproduces finding:fk-27509addba1f: a fractional numeric type argument
/// (`Matrix<2.5, …>`) silently lowered to `IntegerLiteral(0)` with no parse
/// error. It must be refused at the literal, and its well-formed siblings must
/// still be lowered.
#[test]
fn defect_fractional_type_arg_is_refused_not_zeroed() {
    let src = "fn f() -> Matrix<2.5, 3, Real> { 0 }";
    let (errors, args) = parse_return_type_args(src);
    assert_one_error_at_literal(src, &errors, "2.5");
    assert_no_integer_literal(&args, 0);
    let ks = kinds(&args);
    assert!(
        ks.contains(&TypeExprKind::IntegerLiteral(3)),
        "the well-formed sibling `3` must still lower, got {ks:?}"
    );
    assert!(
        ks.contains(&named("Real")),
        "the well-formed sibling `Real` must still lower, got {ks:?}"
    );
}

/// An exponent form is real-form even when integral-valued: `1e2` is refused,
/// neither zeroed nor converted to 100.
#[test]
fn exponent_type_arg_is_refused() {
    let src = "fn f() -> Tensor<1e2, 3, Real> { 0 }";
    let (errors, args) = parse_return_type_args(src);
    assert_one_error_at_literal(src, &errors, "1e2");
    assert_no_integer_literal(&args, 0);
    assert_no_integer_literal(&args, 100);
}

/// A fractional form is refused even when its value is integral: `2.0` is
/// neither zeroed nor converted to 2.
#[test]
fn integral_fraction_type_arg_is_refused() {
    let src = "fn f() -> Matrix<2.0, 3, Real> { 0 }";
    let (errors, args) = parse_return_type_args(src);
    assert_one_error_at_literal(src, &errors, "2.0");
    assert_no_integer_literal(&args, 0);
    assert_no_integer_literal(&args, 2);
}

/// A value one above `u32::MAX` is refused rather than zeroed, and the
/// diagnosis is the out-of-range one: it names the limit `4294967295`, which
/// the refusal of a non-integer literal does not.
#[test]
fn out_of_range_type_arg_is_refused() {
    let src = "fn f() -> Matrix<4294967296, 3, Real> { 0 }";
    let (errors, args) = parse_return_type_args(src);
    assert_one_error_at_literal(src, &errors, "4294967296");
    assert!(
        errors[0].message.contains(&u32::MAX.to_string()),
        "an out-of-range literal's error must name the limit {}, got {:?}",
        u32::MAX,
        errors[0].message
    );
    assert_no_integer_literal(&args, 0);
}

/// `_` digit separators are value-faithful in a type argument, as everywhere
/// else a `number_literal` is lowered.
#[test]
fn underscore_separated_type_arg_lowers_to_its_value() {
    let src = "fn f() -> Matrix<1_000, 3, Real> { 0 }";
    let (errors, args) = parse_return_type_args(src);
    assert!(errors.is_empty(), "unexpected parse errors: {errors:?}");
    assert_eq!(
        args.first().map(|a| a.kind.clone()),
        Some(TypeExprKind::IntegerLiteral(1000)),
        "`1_000` must lower to IntegerLiteral(1000), got {:?}",
        kinds(&args)
    );
}

/// Control: plain integer type arguments lower unchanged.
#[test]
fn plain_integer_type_args_lower_unchanged() {
    let src = "fn f() -> Matrix<2, 3, Real> { 0 }";
    let (errors, args) = parse_return_type_args(src);
    assert!(errors.is_empty(), "unexpected parse errors: {errors:?}");
    assert_eq!(
        kinds(&args),
        vec![
            TypeExprKind::IntegerLiteral(2),
            TypeExprKind::IntegerLiteral(3),
            named("Real"),
        ]
    );
}

/// Control: `u32::MAX` itself is in range.
#[test]
fn u32_max_type_arg_lowers_to_its_value() {
    let src = "fn f() -> Matrix<4294967295, 3, Real> { 0 }";
    let (errors, args) = parse_return_type_args(src);
    assert!(errors.is_empty(), "unexpected parse errors: {errors:?}");
    assert_eq!(
        args.first().map(|a| a.kind.clone()),
        Some(TypeExprKind::IntegerLiteral(u32::MAX)),
        "`4294967295` must lower to IntegerLiteral(u32::MAX), got {:?}",
        kinds(&args)
    );
}
