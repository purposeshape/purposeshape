//! One member-list policy over every member body (docs/prds/v0_6/syntax-lowering-contract.md
//! §6.3, D5–D7, R7′): each body declares which member kinds it lowers, what its annotations
//! attach to, and whether it collects or rejects pragmas, and nothing a body cannot carry is
//! dropped silently.
//!
//! INV-SF-7 `parse-is-value-faithful` (docs/legibility/design-invariants.md). Every assertion
//! drives `reify_syntax::parse`, and every offset is derived from the source.

use reify_ast::{Declaration, ExprKind, MemberDecl, ParseError, ParsedModule, UnitExpr};
use reify_core::ModulePath;
use reify_test_support::specialization_fixtures::{keyed_entries, specialization_body};

const WHERE_PRAGMA: &str =
    include_str!("../../../../tests/prd-gate/fixtures/slc_where_pragma_dropped.ri");
const SPEC_BODY_PRAGMA: &str =
    include_str!("../../../../tests/prd-gate/fixtures/slc_spec_body_pragma_dropped.ri");
const PURPOSE_BODY_ERROR: &str =
    include_str!("../../../../tests/prd-gate/fixtures/slc_purpose_body_error.ri");
const PURPOSE_BODY_SUB: &str =
    include_str!("../../../../tests/prd-gate/fixtures/decl_passes_purpose_body_sub_swallowed.ri");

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

/// The errors starting with `prefix`; a failure names every error.
#[track_caller]
fn errors_starting_with<'m>(module: &'m ParsedModule, prefix: &str) -> Vec<&'m ParseError> {
    module
        .errors
        .iter()
        .filter(|e| e.message.starts_with(prefix))
        .collect()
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

/// A guarded block's `else` body is a guarded-block body of its own, so it rejects a pragma
/// the same way the `where` body does.
#[test]
fn else_body_pragma_is_rejected_at_its_hash() {
    let source =
        "structure S {\n  param c : Bool = true\n  where c { param a : Real } else { #p(1) }\n}\n";
    let module = parse(source);
    let error = sole_error(&module, "pragma '#p' is not supported in guarded block");
    assert_starts_at(error, offset_of(source, "#p"));

    let group = guarded_group(&structure(&module, "S").members);
    param(&group.members, "a");
    assert!(group.else_members.is_empty(), "{:?}", group.else_members);
}

/// The `where` and `else` bodies are separate bodies, so an annotation trailing the `where`
/// body is reported there rather than carried across `} else {` onto the first else member.
#[test]
fn annotation_trailing_a_where_body_is_not_carried_into_the_else_body() {
    let source = concat!(
        "structure S {\n",
        "  param c : Bool = true\n",
        "  where c { param a : Real\n",
        "  @solver_hint(\"discrete_set\", vals) } else { param b : Real }\n",
        "}\n",
    );
    let module = parse(source);
    let error = sole_error(
        &module,
        "annotation '@solver_hint' is not followed by a member in guarded block",
    );
    assert_starts_at(error, offset_of(source, "@"));

    let group = guarded_group(&structure(&module, "S").members);
    let b = param(&group.else_members, "b");
    assert!(b.annotations.is_empty(), "{:?}", b.annotations);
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
    let (_, overrides) = specialization_body(motor);
    assert_eq!(overrides.len(), 1, "{overrides:?}");
    let shaft = &overrides[0];
    assert_eq!(shaft.name.to_string(), "shaft_diameter");
    assert_is_mm(&shaft.value, 8.0);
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
    let intake = &keyed_entries(vents)[0];
    assert_eq!(intake.key, "intake");
    assert_eq!(
        intake.param_overrides.len(),
        1,
        "{:?}",
        intake.param_overrides
    );
    assert_eq!(intake.param_overrides[0].name.to_string(), "area");
    assert_is_mm(&intake.param_overrides[0].value, 5.0);
}

/// Only params and lets carry annotations in a structure body; one drained onto a sub was
/// dropped silently. It is reported, and it does not slide onto the next member.
#[test]
fn annotation_on_a_sub_in_a_structure_body_is_reported() {
    let source = "structure S {\n  @deprecated(\"x\")\n  sub s : T\n  param y : Real\n}\n";
    let module = parse(source);
    let error = sole_error(
        &module,
        "annotation '@deprecated' is not supported on sub declaration in structure body",
    );
    assert_starts_at(error, offset_of(source, "@"));

    let members = &structure(&module, "S").members;
    sub(members, "s");
    let y = param(members, "y");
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

/// A pragma between a trait fn's annotation and the fn used to drop the annotation; it now
/// leaves it pending, so the fn keeps it and the trait keeps the pragma.
#[test]
fn a_pragma_between_a_trait_annotation_and_its_fn_does_not_detach_it() {
    let source = "trait T {\n  @deprecated(\"x\")\n  #p(1)\n  fn f(self) -> Real\n}\n";
    let module = parse(source);
    assert_no_errors(&module);

    let t = trait_decl(&module, "T");
    let f = t
        .members
        .iter()
        .find_map(|m| match m {
            MemberDecl::Fn(f) if f.name == "f" => Some(f),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no fn f in {:?}", t.members));
    assert_eq!(annotation_names(&f.annotations), ["deprecated"]);
    let pragma_names: Vec<&str> = t.pragmas.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(pragma_names, ["p"]);
}

/// An occurrence body names itself in its diagnostics; it used to share the structure body's
/// wording.
#[test]
fn occurrence_body_error_names_the_occurrence_body() {
    let source = "occurrence O {\n  param a : Real = )\n}\n";
    let module = parse(source);
    let error = sole_error(&module, "syntax error in occurrence body");
    assert_starts_at(error, offset_of(source, "= )"));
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

/// A purpose body's `ERROR` is reported by the body, at the fault inside it (#8080), not by
/// the backstop as "syntax error in purpose declaration" spanning the whole declaration.
#[test]
fn slc_purpose_body_error_is_located_by_the_body() {
    let module = parse(PURPOSE_BODY_ERROR);
    assert_eq!(
        module.errors.len(),
        1,
        "expected exactly one error, got: {:?}",
        module.errors
    );
    let error = &module.errors[0];
    assert!(
        error.message.starts_with("syntax error in purpose body"),
        "got: {:?}",
        module.errors
    );
    let member = offset_of(PURPOSE_BODY_ERROR, "param y:");
    let member = member..member + "param y:".len();
    assert!(
        member.contains(&(error.span.start as usize)),
        "expected the diagnostic inside `param y:` {member:?}, got: {error:?}"
    );
}

/// compiler-declaration-passes B4 (#8732): a `sub` in a purpose body is an `ERROR`, reported
/// on its own line by the purpose body; the purpose itself survives.
#[test]
fn purpose_body_sub_is_reported_on_its_line() {
    let module = parse(PURPOSE_BODY_SUB);
    let sub_line = PURPOSE_BODY_SUB[..offset_of(PURPOSE_BODY_SUB, "sub q = Plate()")]
        .matches('\n')
        .count()
        + 1;
    let errors = errors_starting_with(&module, "syntax error in purpose body");
    assert!(
        errors.iter().any(|e| e
            .render(PURPOSE_BODY_SUB)
            .starts_with(&format!("{sub_line}:"))),
        "expected a purpose-body error on line {sub_line}, got: {:?}",
        module.errors
    );
    assert!(
        module
            .declarations
            .iter()
            .any(|d| matches!(d, Declaration::Purpose(p) if p.name == "Stiff")),
        "purpose Stiff was dropped: {:?}",
        module.declarations
    );
}

/// A port body's members are leaves refused by their own message, so a faulty `let` reads
/// "invalid let", not the outer port's "invalid port"; the faulty port is still refused whole.
#[test]
fn faulty_port_body_member_is_refused_by_its_own_leaf() {
    let source = "structure S {\n  port a : in T {\n    let y =\n  }\n}\n";
    let module = parse(source);
    let error = sole_error(&module, "invalid let: let y =");
    assert_starts_at(error, offset_of(source, "let y =") + "let y =".len());

    let s = structure(&module, "S");
    assert!(
        !s.members.iter().any(|m| matches!(m, MemberDecl::Port(_))),
        "the faulty port was kept: {:?}",
        s.members
    );
}

/// A derived body's `ERROR` names the derived body, not the structure around it. The leading
/// `keep w` matters: without a well-formed item first, recovery swallows the whole `sub` into
/// a structure-body `ERROR` and the derived body never forms.
#[test]
fn derived_body_error_names_the_derived_body() {
    let source = concat!(
        "structure P {\n",
        "  param w : Length = 1mm\n",
        "}\n",
        "structure A {\n",
        "  sub a : P\n",
        "  sub b = mirror of a across P_plane {\n",
        "    keep w\n",
        "    >= )\n",
        "  }\n",
        "}\n",
    );
    let module = parse(source);
    let errors = errors_starting_with(&module, "syntax error in derived body");
    assert_eq!(errors.len(), 1, "got: {:?}", module.errors);
    assert_starts_at(errors[0], offset_of(source, ">= )"));
    assert!(
        errors_starting_with(&module, "syntax error in structure body").is_empty(),
        "got: {:?}",
        module.errors
    );
}

/// A sketch body's `ERROR` is reported by the body, not by the sketch leaf's refusal.
#[test]
fn sketch_body_error_names_the_sketch_body() {
    let source = "structure S {\n  sketch p {\n    let x = 1\n    >= )\n  }\n}\n";
    let module = parse(source);
    let errors = errors_starting_with(&module, "syntax error in sketch body");
    assert_eq!(errors.len(), 1, "got: {:?}", module.errors);
    assert_starts_at(errors[0], offset_of(source, ">= )"));
    assert!(
        errors_starting_with(&module, "invalid sketch block").is_empty(),
        "got: {:?}",
        module.errors
    );
}
