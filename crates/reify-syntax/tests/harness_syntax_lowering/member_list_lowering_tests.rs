//! One member-list policy over every member body (docs/prds/v0_6/syntax-lowering-contract.md
//! §6.3, D5–D7, R7′): each body declares which member kinds it lowers, what its annotations
//! attach to, and whether it collects or rejects pragmas, and nothing a body cannot carry is
//! dropped silently.
//!
//! INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md). Every assertion
//! drives `reify_syntax::parse`, and every offset is derived from the source.

use reify_ast::{Declaration, ExprKind, MemberDecl, ParseError, ParsedModule, UnitExpr};
use reify_core::ModulePath;

const WHERE_PRAGMA: &str =
    include_str!("../../../../tests/prd-gate/fixtures/slc_where_pragma_dropped.ri");
const SPEC_BODY_PRAGMA: &str =
    include_str!("../../../../tests/prd-gate/fixtures/slc_spec_body_pragma_dropped.ri");

fn parse(source: &str) -> ParsedModule {
    reify_syntax::parse(source, ModulePath::single("member_list_test"))
}

/// The module's only error, which must read exactly `message`; a failure names every error.
#[track_caller]
fn sole_error<'m>(module: &'m ParsedModule, message: &str) -> &'m ParseError {
    let errors = &module.errors;
    assert_eq!(
        errors.len(),
        1,
        "expected exactly one error, got: {errors:?}"
    );
    assert_eq!(errors[0].message, message, "got: {errors:?}");
    &errors[0]
}

/// The one error reading exactly `message`; a failure names every error.
#[track_caller]
fn error_reading<'m>(module: &'m ParsedModule, message: &str) -> &'m ParseError {
    let errors = &module.errors;
    let matching: Vec<_> = errors.iter().filter(|e| e.message == message).collect();
    assert_eq!(
        matching.len(),
        1,
        "expected one error reading {message:?}, got: {errors:?}"
    );
    matching[0]
}

/// The byte offset of `needle` in `source`.
#[track_caller]
fn offset_of(source: &str, needle: &str) -> usize {
    source
        .find(needle)
        .unwrap_or_else(|| panic!("{needle:?} not in {source:?}"))
}

#[track_caller]
fn assert_starts_at(error: &ParseError, offset: usize) {
    assert_eq!(
        error.span.start as usize, offset,
        "expected the diagnostic to start at byte {offset}, got: {error:?}"
    );
}

#[track_caller]
fn assert_no_errors(module: &ParsedModule) {
    assert!(
        module.errors.is_empty(),
        "expected no errors, got: {:?}",
        module.errors
    );
}

#[track_caller]
fn structure<'m>(module: &'m ParsedModule, name: &str) -> &'m reify_ast::StructureDef {
    module
        .declarations
        .iter()
        .find_map(|d| match d {
            Declaration::Structure(s) if s.name == name => Some(s),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no structure {name} in {:?}", module.declarations))
}

#[track_caller]
fn trait_decl<'m>(module: &'m ParsedModule, name: &str) -> &'m reify_ast::TraitDecl {
    module
        .declarations
        .iter()
        .find_map(|d| match d {
            Declaration::Trait(t) if t.name == name => Some(t),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no trait {name} in {:?}", module.declarations))
}

#[track_caller]
fn param<'m>(members: &'m [MemberDecl], name: &str) -> &'m reify_ast::ParamDecl {
    members
        .iter()
        .find_map(|m| match m {
            MemberDecl::Param(p) if p.name == name => Some(p),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no param {name} in {members:?}"))
}

#[track_caller]
fn sub<'m>(members: &'m [MemberDecl], name: &str) -> &'m reify_ast::SubDecl {
    members
        .iter()
        .find_map(|m| match m {
            MemberDecl::Sub(s) if s.name == name => Some(s),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no sub {name} in {members:?}"))
}

#[track_caller]
fn guarded_group(members: &[MemberDecl]) -> &reify_ast::GuardedGroupDecl {
    members
        .iter()
        .find_map(|m| match m {
            MemberDecl::GuardedGroup(g) => Some(g),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no guarded group in {members:?}"))
}

fn annotation_names(annotations: &[reify_ast::Annotation]) -> Vec<&str> {
    annotations.iter().map(|a| a.name.as_str()).collect()
}

#[track_caller]
fn assert_is_mm(value: &reify_ast::Expr, expected: f64) {
    match &value.kind {
        ExprKind::QuantityLiteral { value, unit } => {
            assert_eq!(*value, expected);
            assert_eq!(unit, &UnitExpr::Unit("mm".to_string()));
        }
        other => panic!("expected {expected}mm, got {other:?}"),
    }
}

/// R7′: a guarded block has no pragma slot, so a pragma in a `where` body was dropped with no
/// diagnostic. It is now rejected at its `#`, and the block around it still lowers.
#[test]
fn slc_where_pragma_is_rejected_at_its_hash() {
    let module = parse(WHERE_PRAGMA);
    let error = sole_error(
        &module,
        "pragma '#frobnicate' is not supported in guarded block",
    );
    assert_starts_at(error, offset_of(WHERE_PRAGMA, "#frobnicate"));

    let s = structure(&module, "S");
    param(&s.members, "x");
    guarded_group(&s.members);
}

/// Control for R7′: an annotation in a `where` body is NOT dropped (it attaches to the guarded
/// param exactly as at body level), so the guarded block keeps accepting it.
#[test]
fn where_block_annotation_attaches_to_its_guarded_param() {
    let source = "structure S {\n  param x : Real = 1\n  where x > 0 {\n    @solver_hint(\"discrete_set\", vals)\n    param y : Length = auto\n  }\n}\n";
    let module = parse(source);
    assert_no_errors(&module);

    let group = guarded_group(&structure(&module, "S").members);
    let y = param(&group.members, "y");
    assert_eq!(annotation_names(&y.annotations), ["solver_hint"]);
}

/// R7′: a specialization body has neither a pragma nor an annotation slot, so both are
/// rejected at their sigils, while the override beside them is still applied.
#[test]
fn slc_spec_body_pragma_and_annotation_are_rejected_and_the_override_kept() {
    let module = parse(SPEC_BODY_PRAGMA);
    assert_eq!(
        module.errors.len(),
        2,
        "expected exactly two errors, got: {:?}",
        module.errors
    );
    let pragma = error_reading(
        &module,
        "pragma '#frobnicate' is not supported in specialization body",
    );
    assert_starts_at(pragma, offset_of(SPEC_BODY_PRAGMA, "#frobnicate"));
    let annotation = error_reading(
        &module,
        "annotation '@deprecated' is not supported in specialization body",
    );
    assert_starts_at(annotation, offset_of(SPEC_BODY_PRAGMA, "@deprecated"));

    let motor = sub(&structure(&module, "S").members, "motor");
    assert_eq!(
        motor.spec_param_overrides.len(),
        1,
        "{:?}",
        motor.spec_param_overrides
    );
    let (name, value) = &motor.spec_param_overrides[0];
    assert_eq!(name, "shaft_diameter");
    assert_is_mm(value, 8.0);
}

/// A keyed entry's override body is a specialization body too, so it rejects a pragma the same
/// way and still keeps the entry's assignment.
#[test]
fn keyed_entry_body_rejects_a_pragma_and_keeps_its_override() {
    let source = concat!(
        "structure S {\n",
        "  sub vents : Keyed<Vent> {\n",
        "    \"intake\" => {\n",
        "      area = 5mm\n",
        "      #frob(1)\n",
        "    }\n",
        "    \"exhaust\" => { area = 8mm }\n",
        "  }\n",
        "}\n",
    );
    let module = parse(source);
    let error = sole_error(
        &module,
        "pragma '#frob' is not supported in specialization body",
    );
    assert_starts_at(error, offset_of(source, "#frob"));

    let vents = sub(&structure(&module, "S").members, "vents");
    let intake = &vents.keyed_members[0];
    assert_eq!(intake.key, "intake");
    assert_eq!(
        intake.param_overrides.len(),
        1,
        "{:?}",
        intake.param_overrides
    );
    assert_eq!(intake.param_overrides[0].0, "area");
    assert_is_mm(&intake.param_overrides[0].1, 5.0);
}

/// Only params and lets carry annotations in a structure body; one drained onto a constraint
/// was dropped silently. It is reported, and it does not slide onto the next member.
#[test]
fn annotation_on_a_constraint_in_a_structure_body_is_reported() {
    let source =
        "structure S { @solver_hint(\"discrete_set\", vals) constraint x > 0 param y : Real }";
    let module = parse(source);
    let error = sole_error(
        &module,
        "annotation '@solver_hint' is not supported on constraint declaration in structure body",
    );
    assert_starts_at(error, offset_of(source, "@"));

    let y = param(&structure(&module, "S").members, "y");
    assert!(y.annotations.is_empty(), "{:?}", y.annotations);
}

/// Only fns carry annotations in a trait body; one on a trait param was dropped silently.
#[test]
fn annotation_on_a_param_in_a_trait_body_is_reported() {
    let source = "trait T {\n  @deprecated(\"x\")\n  param a : Real\n}\n";
    let module = parse(source);
    let error = sole_error(
        &module,
        "annotation '@deprecated' is not supported on param declaration in trait body",
    );
    assert_starts_at(error, offset_of(source, "@"));
}

/// A trailing annotation with no member after it was dropped silently.
#[test]
fn trailing_annotation_in_a_trait_body_is_reported() {
    let source = "trait T {\n  fn f(self) -> Real\n  @deprecated(\"x\")\n}\n";
    let module = parse(source);
    let error = sole_error(
        &module,
        "annotation '@deprecated' is not followed by a member in trait body",
    );
    assert_starts_at(error, offset_of(source, "@"));

    let t = trait_decl(&module, "T");
    let f = t
        .members
        .iter()
        .find_map(|m| match m {
            MemberDecl::Fn(f) if f.name == "f" => Some(f),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no fn f in {:?}", t.members));
    assert!(f.annotations.is_empty(), "{:?}", f.annotations);
}

/// A comment is not a member: it used to drain the pending annotation, so the hint vanished.
#[test]
fn a_comment_between_an_annotation_and_its_param_does_not_detach_it() {
    let source = "structure S {\n  @solver_hint(\"discrete_set\", vals)\n  // why\n  param b : Length = auto\n}\n";
    let module = parse(source);
    assert_no_errors(&module);

    let b = param(&structure(&module, "S").members, "b");
    assert_eq!(annotation_names(&b.annotations), ["solver_hint"]);
}
