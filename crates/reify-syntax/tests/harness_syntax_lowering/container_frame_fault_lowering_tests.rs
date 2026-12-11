//! Header faults named (docs/prds/v0_6/syntax-lowering-contract.md η, §7): a fault in a
//! container's frame (its header, braces or guard condition) is reported by what it breaks,
//! at the fault, beside any body fault. INV-SF-7 `parse-is-value-faithful`.

use reify_ast::{Declaration, MemberDecl, ParseError, ParseErrorKind, ParsedModule};
use reify_core::ModulePath;

fn parse(source: &str) -> ParsedModule {
    reify_syntax::parse(source, ModulePath::single("container_frame_fault_test"))
}

/// The byte offset of `needle` in `source`, plus `delta`.
#[track_caller]
fn offset_of(source: &str, needle: &str, delta: usize) -> usize {
    source
        .find(needle)
        .unwrap_or_else(|| panic!("{needle:?} not in {source:?}"))
        + delta
}

/// The module's error with exactly `message` starting at `start`; a failure names every error.
#[track_caller]
fn error_at<'m>(module: &'m ParsedModule, message: &str, start: usize) -> &'m ParseError {
    module
        .errors
        .iter()
        .find(|e| e.message == message && e.span.start as usize == start)
        .unwrap_or_else(|| {
            panic!(
                "no error {message:?} starting at byte {start}, got: {:?}",
                module.errors
            )
        })
}

#[track_caller]
fn assert_error_count(module: &ParsedModule, count: usize) {
    assert_eq!(
        module.errors.len(),
        count,
        "expected {count} error(s), got: {:?}",
        module.errors
    );
}

struct FrameFault {
    origin: &'static str,
    source: &'static str,
    message: &'static str,
    needle: &'static str,
    delta: usize,
}

const fn row(
    origin: &'static str,
    source: &'static str,
    message: &'static str,
    needle: &'static str,
    delta: usize,
) -> FrameFault {
    FrameFault {
        origin,
        source,
        message,
        needle,
        delta,
    }
}

const TYPE_PARAMS: &str = "syntax error in type parameter list";
const TRAIT_BOUNDS: &str = "syntax error in trait bound list";
/// `0 junk` is the detached-unit shape, so the guard's header report carries that remedy.
const GUARD_JUNK: &str = "syntax error in guarded block header — if `junk` is a unit, it must \
                          follow its number with no whitespace: write `0junk` in place of `0 junk`";

const FRAME_FAULTS: &[FrameFault] = &[
    row(
        "slc_struct_header_fault",
        "structure S<T: > { param a : Real = 1 }",
        TYPE_PARAMS,
        ":",
        0,
    ),
    row(
        "#8275 structure type param default",
        "structure S<T = > { param x: Real = 1 }",
        TYPE_PARAMS,
        "= >",
        0,
    ),
    row(
        "#8275 occurrence type param",
        "occurrence O<T: > { param x: Real = 1 }",
        TYPE_PARAMS,
        ":",
        0,
    ),
    row(
        "#8275 constraint def type param",
        "constraint def C<T: > { param x: Real\n x > 0 }",
        TYPE_PARAMS,
        ":",
        0,
    ),
    row(
        "#8275 trait type param",
        "trait T<X: > { param x: Real }",
        TYPE_PARAMS,
        ":",
        0,
    ),
    row(
        "type param bound with a dangling `+`",
        "structure S<T: A + > { param x: Real = 1 }",
        TYPE_PARAMS,
        "+",
        0,
    ),
    row(
        "#8275 structure refinement args: the MISSING `>`",
        "structure S : A<Real { param x: Real = 1 }",
        TRAIT_BOUNDS,
        " {",
        0,
    ),
    row(
        "#8275 trait refinement",
        "trait T : { param x: Real }",
        TRAIT_BOUNDS,
        ":",
        0,
    ),
    row(
        "#8275 control: structure refinement",
        "structure S : { param x: Real = 1 }",
        TRAIT_BOUNDS,
        ":",
        0,
    ),
    row(
        "trait bound list with a dangling `+`",
        "trait T : A + { param x: Real }",
        TRAIT_BOUNDS,
        "+",
        0,
    ),
    row(
        "η review: a `:` after a constraint def, which has no trait bound list",
        "constraint def C : { param x: Real\n x > 0 }",
        "syntax error in constraint definition header",
        ":",
        0,
    ),
    row(
        "η review: a `:` after a purpose, which has no trait bound list",
        "purpose P(x: Real) : { let y = 1 }",
        "syntax error in purpose declaration header",
        ") :",
        2,
    ),
    row(
        "δ #9347 review: structure junk",
        "structure S junk { param a : Real }",
        "syntax error in structure definition header",
        "junk",
        0,
    ),
    row(
        "δ #9347 review: occurrence junk",
        "occurrence O junk { param a : Real }",
        "syntax error in occurrence definition header",
        "junk",
        0,
    ),
    row(
        "δ #9347 review: constraint def junk",
        "constraint def C junk { param x: Real\n x > 0 }",
        "syntax error in constraint definition header",
        "junk",
        0,
    ),
    row(
        "δ #9347 review: trait junk",
        "trait T junk { param x: Real }",
        "syntax error in trait declaration header",
        "junk",
        0,
    ),
    row(
        "δ #9347 review: purpose junk",
        "purpose P(x: Real) junk { let y = 1 }",
        "syntax error in purpose declaration header",
        "junk",
        0,
    ),
    row(
        "δ #9347 review: guarded block junk",
        "structure S { param x : Real = 1\n  where x > 0 junk { param a : Real } }",
        GUARD_JUNK,
        "junk",
        0,
    ),
    row(
        "η review: a guard condition with a detached unit carries its remedy",
        "structure S { param x : Length = 1mm\n  where x > 5 mm { param a : Real } }",
        "syntax error in guarded block header — if `mm` is a unit, it must follow its number \
         with no whitespace: write `5mm` in place of `5 mm`",
        "5 mm",
        2,
    ),
    row(
        "guard with no condition: the MISSING condition",
        "structure S { where { param a : Real } }",
        "missing condition in guarded block",
        "where",
        5,
    ),
    row(
        "unclosed body at end of input: the zero-width MISSING `}`",
        "structure S {\n",
        "missing '}' in structure definition",
        "{",
        1,
    ),
];

#[test]
fn each_container_frame_fault_is_named_and_located() {
    let mut failures = Vec::new();
    for fault in FRAME_FAULTS {
        let module = parse(fault.source);
        let start = offset_of(fault.source, fault.needle, fault.delta);
        let named = match module.errors.as_slice() {
            [error] => {
                error.message == fault.message
                    && error.kind == ParseErrorKind::Syntax
                    && error.span.start as usize == start
            }
            _ => false,
        };
        if !named {
            failures.push(format!(
                "{}: expected exactly one Syntax error {:?} starting at byte {start}, got {:?} \
                 for {:?}",
                fault.origin, fault.message, module.errors, fault.source,
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn a_header_fault_is_reported_beside_a_body_fault() {
    let source = "structure S junk { param a : Real = ) }";
    let module = parse(source);
    assert_error_count(&module, 2);
    error_at(
        &module,
        "syntax error in structure definition header",
        offset_of(source, "junk", 0),
    );
    error_at(
        &module,
        "syntax error in structure body",
        offset_of(source, "= )", 0),
    );

    let source = "structure S { param x : Real = 1\n  where x > 0 junk { param a : Real = ) } }";
    let module = parse(source);
    assert_error_count(&module, 2);
    error_at(&module, GUARD_JUNK, offset_of(source, "junk", 0));
    error_at(
        &module,
        "syntax error in guarded block",
        offset_of(source, "= )", 0),
    );
}

#[test]
fn an_inner_type_argument_report_is_not_doubled() {
    let source = "structure S : A<,> { param x: Real = 1 }";
    let module = parse(source);
    assert_error_count(&module, 1);
    assert_eq!(
        module.errors[0].message,
        "syntax error in type argument list"
    );
}

#[test]
fn leaf_type_parameter_faults_keep_their_leaf_refusal() {
    for (source, prefix) in [
        ("enum E<T: > { A }", "invalid enum declaration: "),
        (
            "fn f<T: >(x: T) -> T { x }",
            "invalid function definition: ",
        ),
    ] {
        let module = parse(source);
        assert_error_count(&module, 1);
        assert!(
            module.errors[0].message.starts_with(prefix),
            "{source:?}: expected an error starting with {prefix:?}, got {:?}",
            module.errors,
        );
    }
}

#[test]
fn a_container_with_a_header_fault_is_kept() {
    let module = parse("structure S<T: > { param a : Real = 1 }");
    let structure = module
        .declarations
        .iter()
        .find_map(|d| match d {
            Declaration::Structure(s) if s.name == "S" => Some(s),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no structure S in {:?}", module.declarations));
    assert!(
        matches!(structure.members.as_slice(), [MemberDecl::Param(p)] if p.name == "a"),
        "expected the sole member `param a`, got {:?}",
        structure.members,
    );
}

// ── Purpose params are leaves (#8080) ───────────────────────────────────────

#[track_caller]
fn purpose<'m>(module: &'m ParsedModule, name: &str) -> &'m reify_ast::PurposeDef {
    module
        .declarations
        .iter()
        .find_map(|d| match d {
            Declaration::Purpose(p) if p.name == name => Some(p),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no purpose {name} in {:?}", module.declarations))
}

#[test]
fn a_purpose_param_missing_its_kind_is_refused_at_the_gap() {
    let source = "purpose P(x: ) { }";
    let module = parse(source);
    assert_error_count(&module, 1);
    let gap = offset_of(source, "x:", 2);
    let error = error_at(&module, "invalid purpose parameter: x:", gap);
    assert_eq!(error.kind, ParseErrorKind::Syntax, "{error:?}");
    assert_eq!(error.span.end as usize, gap, "zero-width: {error:?}");
    let params = &purpose(&module, "P").params;
    assert!(params.is_empty(), "the faulty param was kept: {params:?}");
}

#[test]
fn a_purpose_param_fault_is_reported_beside_a_body_fault() {
    let source = "purpose P(x: ) { let y = }";
    let module = parse(source);
    assert_error_count(&module, 2);
    error_at(
        &module,
        "invalid purpose parameter: x:",
        offset_of(source, "x:", 2),
    );
    error_at(
        &module,
        "invalid let: let y =",
        offset_of(source, "let y =", "let y =".len()),
    );
}

#[test]
fn a_well_formed_purpose_param_list_is_unchanged() {
    let source = "purpose P(x: Real, ) { }";
    let module = parse(source);
    assert_error_count(&module, 0);
    let params = &purpose(&module, "P").params;
    assert!(
        matches!(params.as_slice(), [p] if p.name == "x" && p.entity_kind == "Real"),
        "expected the sole param `x: Real`, got {params:?}",
    );
}
