//! One type-argument binder at every arity site — task 9358 (α₁), PRD
//! docs/prds/v0_6/generic-instantiation-and-call-binding.md §5 D2/D3, §6.1.
//!
//! An annotation `N<Args>` binds its arguments through `type_args::bind_type_args`:
//! a structure `Applied` is padded with the constructor's trailing defaults (so
//! `Holder<Bolt>` and `Holder<Bolt, Steel>` are one type), and a wrong count is
//! one coded `E_TYPE_ARG_ARITY` error with no `unresolved type` cascade.

use reify_compiler::CompiledModule;
use reify_core::{Diagnostic, Severity, Type, diagnostics::DiagnosticCode};
use reify_test_support::{bootstrap_compile_source, bootstrap_compile_source_with_stdlib};

const DEFAULT_PADDING: &str =
    include_str!("../../../../tests/prd-gate/fixtures/gicb_alpha_default_padding.ri");

fn errors(module: &CompiledModule) -> Vec<&Diagnostic> {
    module
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn messages(diags: &[&Diagnostic]) -> Vec<String> {
    diags.iter().map(|d| d.message.clone()).collect()
}

/// The declared type of `template`'s value cell `member`.
fn cell_type<'m>(module: &'m CompiledModule, template: &str, member: &str) -> &'m Type {
    let template = module
        .templates
        .iter()
        .find(|t| t.name == template)
        .unwrap_or_else(|| panic!("template '{template}' must exist"));
    &template
        .value_cells
        .iter()
        .find(|vc| vc.id.member == member)
        .unwrap_or_else(|| panic!("'{}' must have a value cell '{member}'", template.name))
        .cell_type
}

fn sref(name: &str) -> Type {
    Type::StructureRef(name.to_string())
}

fn holder_bolt_steel() -> Type {
    Type::Applied {
        name: "Holder".to_string(),
        args: vec![sref("Bolt"), sref("Steel")],
    }
}

/// Exactly one Error, coded `TypeArgArity`, with `message`, and no
/// `UnresolvedType` diagnostic of any severity.
fn assert_sole_arity_error(module: &CompiledModule, message: &str) {
    let errs = errors(module);
    assert_eq!(
        errs.len(),
        1,
        "expected exactly one error, got {:?}",
        messages(&errs)
    );
    assert_eq!(errs[0].code, Some(DiagnosticCode::TypeArgArity));
    assert_eq!(errs[0].message, message);
    assert!(
        !module
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::UnresolvedType)),
        "an arity error must not cascade into `unresolved type`: {:?}",
        module
            .diagnostics
            .iter()
            .map(|d| &d.message)
            .collect::<Vec<_>>()
    );
}

// (a) The fixture: `param h : Holder<Bolt>` with `Holder<U: Rigid, T: Rigid = Steel>`
// checks clean and pads the omitted trailing default.
#[test]
fn defaulted_type_param_is_padded_in_annotation_position() {
    let module = bootstrap_compile_source(DEFAULT_PADDING);
    let errs = errors(&module);
    assert!(
        errs.is_empty(),
        "fixture must check clean: {:?}",
        messages(&errs)
    );
    assert_eq!(cell_type(&module, "UseParam", "h"), &holder_bolt_steel());
}

// (b) R12 (2): the padded and the written-in-full annotation are one type, and
// it renders with every argument.
#[test]
fn padded_annotation_equals_the_written_in_full_annotation() {
    let source =
        format!("{DEFAULT_PADDING}\nstructure def UseFull {{ param h : Holder<Bolt, Steel> }}\n");
    let module = bootstrap_compile_source(&source);
    let errs = errors(&module);
    assert!(errs.is_empty(), "{:?}", messages(&errs));
    let padded = cell_type(&module, "UseParam", "h");
    let full = cell_type(&module, "UseFull", "h");
    assert_eq!(padded, full);
    assert_eq!(format!("{full}"), "Holder<Bolt, Steel>");
}

// (c) Too few arguments for a structure with no defaults.
#[test]
fn too_few_structure_args_is_one_coded_arity_error() {
    let source = "\
        trait Rigid {}\n\
        structure def Bolt : Rigid {}\n\
        structure def Pair<A: Rigid, B: Rigid> {}\n\
        structure def UsePair { param p : Pair<Bolt> }\n";
    let module = bootstrap_compile_source(source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: structure 'Pair' expects 2 type argument(s), got 1",
    );
    assert_eq!(cell_type(&module, "UsePair", "p"), &Type::Error);
}

// (d) Too many arguments: one error, from resolution; the post-pass adds none.
#[test]
fn too_many_structure_args_is_one_coded_range_arity_error() {
    let source = format!(
        "{DEFAULT_PADDING}\nstructure def UseThree {{ param h : Holder<Bolt, Steel, Steel> }}\n"
    );
    let module = bootstrap_compile_source(&source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: structure 'Holder' expects 1 to 2 type argument(s), got 3",
    );
}

// (e) A fn parameter, a position the value-cell post-pass never walked.
#[test]
fn fn_param_structure_arity_is_one_coded_error() {
    let source = format!("{DEFAULT_PADDING}\nfn f(h: Holder<Bolt, Steel, Steel>) -> Real = 1.0\n");
    let module = bootstrap_compile_source(&source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: structure 'Holder' expects 1 to 2 type argument(s), got 3",
    );
}

// (f) D2: a default is resolved on demand at the use site, with the earlier
// bound positions substituted into it.
#[test]
fn default_naming_an_earlier_param_is_resolved_on_demand() {
    let source = format!(
        "{DEFAULT_PADDING}\n\
         structure def Box2<T: Rigid = Steel, L = List<T>> {{}}\n\
         structure def UseBox {{ param b : Box2<Bolt> }}\n"
    );
    let module = bootstrap_compile_source(&source);
    let errs = errors(&module);
    assert!(errs.is_empty(), "{:?}", messages(&errs));
    assert_eq!(
        cell_type(&module, "UseBox", "b"),
        &Type::Applied {
            name: "Box2".to_string(),
            args: vec![sref("Bolt"), Type::List(Box::new(sref("Bolt")))],
        }
    );
}

// (g) A self-referential default terminates: padding `A` inside `A`'s own
// default lowers that inner default instead of resolving it again.
#[test]
fn self_referential_default_terminates() {
    let source = "\
        structure def A<T, U = A<T>> {}\n\
        structure def UseA { param a : A<Int> }\n";
    let module = bootstrap_compile_source(source);
    match cell_type(&module, "UseA", "a") {
        Type::Applied { name, args } => {
            assert_eq!(name, "A");
            assert_eq!(args.len(), 2, "padded to both positions: {args:?}");
            assert_eq!(args[0], Type::Int);
        }
        other => panic!("expected an Applied A, got {other:?}"),
    }
}

// ─── Alias arity (A1/A2): one coded error, no `unresolved type` cascade ───────

const NESTED_ALIAS_ARITY: &str =
    include_str!("../../../../tests/prd-gate/fixtures/gicb_alpha_nested_alias_arity.ri");

/// The text of `source` that `diagnostic`'s first label covers.
fn first_label_text<'a>(source: &'a str, diagnostic: &Diagnostic) -> Option<&'a str> {
    let span = diagnostic.labels.first()?.span;
    source.get(span.start as usize..span.end as usize)
}

// (a) The fixture: `type Q<X> = P<X, X>` used as `Q<Int>` names the inner alias
// and the counts, once, at the use.
#[test]
fn nested_alias_arity_is_one_coded_error_at_the_use() {
    let module = bootstrap_compile_source(NESTED_ALIAS_ARITY);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 2",
    );
    let err = errors(&module)[0];
    assert_eq!(first_label_text(NESTED_ALIAS_ARITY, err), Some("Q<Int>"));
    assert_eq!(cell_type(&module, "S", "q"), &Type::Error);
}

// (b) The direct spelling reports the same coded error.
#[test]
fn direct_alias_arity_is_one_coded_error() {
    let source = "\
        type P<T> = List<T>\n\
        structure def S { param q : P<Int, Int> }\n";
    let module = bootstrap_compile_source(source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 2",
    );
    assert_eq!(cell_type(&module, "S", "q"), &Type::Error);
}

// (d) A non-parametric alias whose body has an arity error reports it at its
// definition: the alias DFS surfaces its body's diagnostics.
#[test]
fn non_parametric_alias_body_arity_is_reported_at_the_definition() {
    let source = "\
        type P<T> = List<T>\n\
        type Bad = P<Int, Int>\n";
    let module = bootstrap_compile_source(source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 2",
    );
    assert_eq!(
        first_label_text(source, errors(&module)[0]),
        Some("P<Int, Int>")
    );
}

// (d') A PARAMETRIC alias whose whole body is a wrong-count use of another
// alias defers it: the alias DFS must not store the body as `Type::Error`
// (which would silence every use), so the use site instantiates the body and
// reports the coded error there, in each annotation position.
const DEFERRED_NESTED_ALIAS_ARITY: &str = "\
    type P<T> = List<T>\n\
    type W<U> = P<Int, Int>\n";

#[test]
fn parametric_alias_body_arity_is_reported_at_a_param_use() {
    let source = format!("{DEFERRED_NESTED_ALIAS_ARITY}structure def S {{ param w : W<Real> }}\n");
    let module = bootstrap_compile_source(&source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 2",
    );
}

#[test]
fn parametric_alias_body_arity_is_reported_at_a_fn_param_use() {
    let source = format!("{DEFERRED_NESTED_ALIAS_ARITY}fn f(x: W<Real>) -> Real = 1.0\n");
    let module = bootstrap_compile_source(&source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 2",
    );
}

// (d'') The same, when the inner alias's body does not mention its parameter
// and so resolves whole in the alias DFS. A wrong count must not fall back to
// that whole body (`W` silently becoming `List<Length>`): the use still
// instantiates `W`'s body and reports the coded error, and the cell is poisoned.
#[test]
fn parametric_alias_body_arity_is_reported_when_the_inner_body_resolves_whole() {
    let source = "\
        type P<T> = List<Length>\n\
        type W<U> = P<Int, Int>\n\
        structure def S { param w : W<Real> }\n";
    let module = bootstrap_compile_source(source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 2",
    );
    assert_eq!(cell_type(&module, "S", "w"), &Type::Error);
}

// (d''') A parametric alias whose body names no parameter is still instantiated
// at its use, so the binder decides its count: the body the alias DFS resolved
// whole is never the answer for a wrong count or a bare use.
const PHANTOM_PARAMETRIC_ALIAS: &str = "type P<T> = List<Length>\n";

#[test]
fn phantom_parametric_alias_given_too_many_args_is_an_arity_error() {
    let source = format!("{PHANTOM_PARAMETRIC_ALIAS}structure def S {{ param a : P<Int, Int> }}\n");
    let module = bootstrap_compile_source(&source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 2",
    );
    assert_eq!(cell_type(&module, "S", "a"), &Type::Error);
}

#[test]
fn phantom_parametric_alias_nested_in_a_builtin_is_an_arity_error() {
    let source =
        format!("{PHANTOM_PARAMETRIC_ALIAS}structure def S {{ param a : Option<P<Int, Int>> }}\n");
    let module = bootstrap_compile_source(&source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 2",
    );
    let cell = cell_type(&module, "S", "a");
    assert!(
        cell.any_descendant(&|t| matches!(t, Type::Error)),
        "the cell must be poisoned: {cell:?}"
    );
}

#[test]
fn bare_phantom_parametric_alias_is_an_arity_error() {
    let source = format!("{PHANTOM_PARAMETRIC_ALIAS}structure def S {{ param a : P }}\n");
    let module = bootstrap_compile_source(&source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 0",
    );
    assert_eq!(cell_type(&module, "S", "a"), &Type::Error);
}

// Hiding the alias from the simple-name step hides ONLY the alias: a type
// parameter or a structure that shares the parametric alias's name still wins
// there, so the bare name is never handed to the alias arm as a 0-argument use.
#[test]
fn type_param_named_like_a_phantom_parametric_alias_still_resolves_as_the_param() {
    let source = format!("{PHANTOM_PARAMETRIC_ALIAS}structure def D<P> {{ param a : P }}\n");
    let module = bootstrap_compile_source(&source);
    let errs = errors(&module);
    assert!(errs.is_empty(), "{:?}", messages(&errs));
    assert_eq!(cell_type(&module, "D", "a"), &Type::TypeParam("P".into()));
}

#[test]
fn structure_named_like_a_phantom_parametric_alias_still_resolves_as_the_structure() {
    let source = format!(
        "{PHANTOM_PARAMETRIC_ALIAS}structure def P {{}}\nstructure def S {{ param a : P }}\n"
    );
    let module = bootstrap_compile_source(&source);
    let errs = errors(&module);
    assert!(errs.is_empty(), "{:?}", messages(&errs));
    assert_eq!(cell_type(&module, "S", "a"), &sref("P"));
}

// A bare phantom parametric alias inside a NON-parametric alias body is the
// coded 0-argument error at that definition, not a silently stored
// `Option<List<Length>>`.
#[test]
fn bare_phantom_parametric_alias_in_a_non_parametric_alias_body_is_an_arity_error() {
    let source = format!("{PHANTOM_PARAMETRIC_ALIAS}type W = Option<P>\n");
    let module = bootstrap_compile_source(&source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 0",
    );
}

// A wrong-count phantom parametric alias nested in a builtin inside a
// PARAMETRIC alias body reports the coded error, never `unresolved type`, and
// reports exactly what the same body does when `P` names its parameter.
#[test]
fn phantom_parametric_alias_nested_in_a_parametric_alias_body_matches_its_control() {
    let arity_messages = |p_body: &str| -> Vec<String> {
        let source = format!(
            "type P<T> = {p_body}\n\
             type W<U> = Option<P<Int, Int>>\n\
             structure def S {{ param w : W<Real> }}\n"
        );
        let module = bootstrap_compile_source(&source);
        assert!(
            !module
                .diagnostics
                .iter()
                .any(|d| d.code == Some(DiagnosticCode::UnresolvedType)),
            "`P` = `{p_body}`: an arity error must not cascade into `unresolved type`: {:?}",
            module
                .diagnostics
                .iter()
                .map(|d| &d.message)
                .collect::<Vec<_>>()
        );
        let errs = errors(&module);
        assert!(
            !errs.is_empty(),
            "`P` = `{p_body}`: the wrong count must be reported"
        );
        for err in &errs {
            assert_eq!(
                err.code,
                Some(DiagnosticCode::TypeArgArity),
                "`P` = `{p_body}`"
            );
            assert_eq!(
                err.message, "E_TYPE_ARG_ARITY: type alias 'P' expects 1 type argument(s), got 2",
                "`P` = `{p_body}`"
            );
        }
        messages(&errs)
    };
    assert_eq!(arity_messages("List<Length>"), arity_messages("List<T>"));
}

// ─── Builtin, type-parameter, bare-alias and trait arity (#7337, R9, D4, D5) ──

const NONGENERIC_BUILTIN_ARGS: &str =
    include_str!("../../../../tests/prd-gate/fixtures/gicb_alpha_nongeneric_builtin_args.ri");

/// Exactly one Error, the coded arity error `message`, with no
/// `UnresolvedType` diagnostic; with the stdlib.
fn assert_sole_arity_error_with_stdlib(source: &str, message: &str) -> CompiledModule {
    let module = bootstrap_compile_source_with_stdlib(source);
    assert_sole_arity_error(&module, message);
    module
}

// (a) The fixture: five non-generic builtins given type arguments, five coded
// errors, every cell poisoned.
#[test]
fn nongeneric_builtin_given_args_is_a_coded_arity_error_each() {
    let module = bootstrap_compile_source_with_stdlib(NONGENERIC_BUILTIN_ARGS);
    let errs = errors(&module);
    let mut got: Vec<String> = messages(&errs);
    got.sort();
    let mut want: Vec<String> = ["Bool", "Int", "Length", "Orientation", "String"]
        .iter()
        .map(|n| format!("E_TYPE_ARG_ARITY: builtin type '{n}' expects 0 type argument(s), got 1"))
        .collect();
    want.sort();
    assert_eq!(got, want);
    assert!(
        errs.iter()
            .all(|d| d.code == Some(DiagnosticCode::TypeArgArity)),
        "{errs:?}"
    );
    for member in ["a", "b", "c", "d", "o"] {
        assert_eq!(cell_type(&module, "S", member), &Type::Error, "S.{member}");
    }
}

// (b) R9: `Frame`, `Transform3` and `Orientation3` are arity 0 too.
#[test]
fn frame_transform_orientation_given_args_are_arity_errors() {
    for (written, name) in [
        ("Frame<7>", "Frame"),
        ("Transform3<9>", "Transform3"),
        ("Orientation3<3>", "Orientation3"),
    ] {
        let source = format!("structure def S {{ param x : {written} }}\n");
        assert_sole_arity_error_with_stdlib(
            &source,
            &format!("E_TYPE_ARG_ARITY: builtin type '{name}' expects 0 type argument(s), got 1"),
        );
    }
}

// (c) A type parameter given args.
#[test]
fn type_parameter_given_args_is_an_arity_error() {
    let module = bootstrap_compile_source("structure def D<T> { param a : T<Int> }\n");
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: type parameter 'T' expects 0 type argument(s), got 1",
    );
}

// (d) A non-parametric alias given args, resolved and entity-bodied.
#[test]
fn non_parametric_alias_given_args_is_an_arity_error() {
    let resolved = bootstrap_compile_source("type L = Length\nstructure def S { param b : L<Bool> }\n");
    assert_sole_arity_error(
        &resolved,
        "E_TYPE_ARG_ARITY: type alias 'L' expects 0 type argument(s), got 1",
    );
    let entity_bodied =
        bootstrap_compile_source("enum Zq { A, B }\ntype AL = Zq\nstructure def S { param z : AL<Int> }\n");
    assert_sole_arity_error(
        &entity_bodied,
        "E_TYPE_ARG_ARITY: type alias 'AL' expects 0 type argument(s), got 1",
    );
}

// A parametric alias whose body never names its parameter is resolved whole by
// the alias DFS at its definition. Given its arguments it is still a
// parametric alias, never a builtin given arguments (the reify-cli
// lexical-scoping cell A-09 spells it through an import).
#[test]
fn parametric_alias_with_a_parameter_free_body_is_not_a_builtin() {
    let module =
        bootstrap_compile_source("type Gq<T> = List<Length>\nstructure def S { param g : Gq<Int> }\n");
    let errs = errors(&module);
    assert!(errs.is_empty(), "{:?}", messages(&errs));
    assert_eq!(
        cell_type(&module, "S", "g"),
        &Type::List(Box::new(Type::length()))
    );
}

// An unknown name given type arguments is not an arity error; the caller
// reports it unresolved, from an annotation, an alias body and a fn signature.
#[test]
fn unknown_name_given_args_is_unresolved_not_an_arity_error() {
    // (source, message, whether the value cell `S.x` is poisoned)
    let cases: [(&str, &str, bool); 3] = [
        (
            "structure def S { param x : Nope<Int> }\n",
            "unresolved type: Nope<Int>",
            true,
        ),
        (
            "type W<T> = Nope<T>\nstructure def S { param x : W<Int> }\n",
            "unresolved type: W<Int>",
            true,
        ),
        (
            "fn f(h: Nope<Int>) -> Real = 1.0\n",
            "unresolved type: Nope<Int>",
            false,
        ),
    ];
    for (source, message, poisons_cell) in cases {
        let module = bootstrap_compile_source(source);
        let errs = errors(&module);
        assert_eq!(
            errs.len(),
            1,
            "`{source}`: expected exactly one error, got {:?}",
            messages(&errs)
        );
        assert_eq!(
            errs[0].code,
            Some(DiagnosticCode::UnresolvedType),
            "`{source}`"
        );
        assert_eq!(errs[0].message, message, "`{source}`");
        assert!(
            !module
                .diagnostics
                .iter()
                .any(|d| d.code == Some(DiagnosticCode::TypeArgArity)),
            "`{source}`: an unknown name is not an arity error: {:?}",
            module
                .diagnostics
                .iter()
                .map(|d| &d.message)
                .collect::<Vec<_>>()
        );
        if poisons_cell {
            assert_eq!(cell_type(&module, "S", "x"), &Type::Error, "`{source}`");
        }
    }
}

// (e) D5: a parameterized builtin given the wrong count.
#[test]
fn parameterized_builtin_wrong_count_is_an_arity_error() {
    let module = bootstrap_compile_source("structure def S { param l : List<Int, Int> }\n");
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: builtin type 'List' expects 1 type argument(s), got 2",
    );
}

// (f) A trait given args keeps its own code, in the one arity shape.
#[test]
fn trait_given_args_is_type_arg_on_trait_in_the_arity_shape() {
    let module = bootstrap_compile_source(
        "trait SpecLike {}\nstructure def Foo : SpecLike {}\nstructure def S { param s : SpecLike<Foo> }\n",
    );
    let on_trait: Vec<&Diagnostic> = module
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::TypeArgOnTrait))
        .collect();
    assert_eq!(on_trait.len(), 1, "{:?}", module.diagnostics);
    let message = &on_trait[0].message;
    assert!(
        message
            .starts_with("E_TYPE_ARG_ON_TRAIT: trait 'SpecLike' expects 0 type argument(s), got 1")
            && message.ends_with("(#5024)"),
        "{message}"
    );
}

// ─── Applied enums (#8214, R14), the enum message shape, #8098 position 1 ────

const NESTED_GENERIC_ENUM: &str =
    include_str!("../../../../tests/prd-gate/fixtures/gicb_alpha_nested_generic_enum.ri");

/// `Ge<Real>`, with `Real` the dimensionless scalar.
fn ge_real() -> Type {
    Type::Applied {
        name: "Ge".to_string(),
        args: vec![Type::dimensionless_scalar()],
    }
}

// (a) The fixture: an applied generic enum resolves at any depth and through a
// non-parametric alias body, exactly as the top-level spelling does.
#[test]
fn applied_generic_enum_resolves_at_any_depth_and_through_an_alias() {
    let source = format!("{NESTED_GENERIC_ENUM}\nstructure def Sib {{ param p : Ge<Real> }}\n");
    let module = bootstrap_compile_source_with_stdlib(&source);
    let errs = errors(&module);
    assert!(
        errs.is_empty(),
        "fixture must check clean: {:?}",
        messages(&errs)
    );
    let top = cell_type(&module, "Sib", "p").clone();
    assert_eq!(top, ge_real());
    assert_eq!(
        cell_type(&module, "D", "a"),
        &Type::Option(Box::new(top.clone()))
    );
    assert_eq!(
        cell_type(&module, "D", "b"),
        &Type::List(Box::new(top.clone()))
    );
    assert_eq!(cell_type(&module, "D", "c"), &top);
}

const GE_DECL: &str = "enum Ge<T> { Both { a: T }, Nn }\ntype AL = Ge<Real>\n";

/// One annotation position: a declaration writing `ty` there, and how to read
/// the resolved type back out of the compiled module.
struct EnumPosition {
    label: &'static str,
    decl: fn(&str) -> String,
    read: fn(&CompiledModule) -> Option<Type>,
}

fn enum_positions() -> Vec<EnumPosition> {
    vec![
        EnumPosition {
            label: "fn param",
            decl: |ty| format!("fn fge(x: {ty}) -> Bool {{ true }}"),
            read: |m| {
                m.functions
                    .iter()
                    .find(|f| f.name == "fge")
                    .map(|f| f.params[0].1.clone())
            },
        },
        EnumPosition {
            label: "fn return",
            decl: |ty| format!("fn gge(x: {ty}) -> {ty} {{ x }}"),
            read: |m| {
                m.functions
                    .iter()
                    .find(|f| f.name == "gge")
                    .map(|f| f.return_type.clone())
            },
        },
        EnumPosition {
            label: "trait member param",
            decl: |ty| format!("trait HasGe {{ param x : {ty} }}"),
            read: |m| {
                let t = m.trait_defs.iter().find(|t| t.name == "HasGe")?;
                t.required_members
                    .iter()
                    .find(|r| r.name == "x")
                    .and_then(|r| match &r.kind {
                        reify_compiler::RequirementKind::Param(ty) => Some(ty.clone()),
                        _ => None,
                    })
            },
        },
        EnumPosition {
            label: "enum variant payload field",
            decl: |ty| format!("enum GHold {{ H {{ inner: {ty} }} }}"),
            read: |m| {
                let e = m.enum_defs.iter().find(|e| e.name == "GHold")?;
                match &e.variants.iter().find(|v| v.name == "H")?.payload {
                    reify_ir::VariantPayload::Named(fields) => fields
                        .iter()
                        .find(|(name, _)| name == "inner")
                        .map(|(_, ty)| ty.clone()),
                    reify_ir::VariantPayload::Unit => None,
                }
            },
        },
        EnumPosition {
            label: "constraint-def param",
            decl: |ty| format!("constraint def KGe {{\n    param x : {ty}\n    true\n}}"),
            read: |m| {
                let k = m.constraint_defs.iter().find(|k| k.name == "KGe")?;
                k.params.iter().find(|p| p.name == "x")?.ty.clone()
            },
        },
    ]
}

// (b) #8214's position table: every position that resolves an annotation
// resolves an applied generic enum, top level, nested and through an alias.
#[test]
fn applied_generic_enum_resolves_in_every_annotation_position() {
    let spellings = [
        ("Ge<Real>", ge_real()),
        ("Option<Ge<Real>>", Type::Option(Box::new(ge_real()))),
        ("AL", ge_real()),
    ];
    let mut failures = Vec::new();
    for position in enum_positions() {
        for (written, want) in &spellings {
            let source = format!("{GE_DECL}{}\n", (position.decl)(written));
            let module = bootstrap_compile_source_with_stdlib(&source);
            let errs = messages(&errors(&module));
            let got = (position.read)(&module);
            if !errs.is_empty() || got.as_ref() != Some(want) {
                failures.push(format!(
                    "`{written}` as {}: want {want:?}, got {got:?} with errors {errs:?}",
                    position.label
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// (c) A non-generic enum given type arguments: one coded enum arity error, at
// the top level, nested in a builtin and through an alias body.
#[test]
fn non_generic_enum_given_args_is_one_coded_arity_error() {
    const ZQ: &str = "enum Zq { Close, Medium }\n";
    const MESSAGE: &str = "E_TYPE_ARG_ARITY: enum 'Zq' expects 0 type argument(s), got 1";

    let top = bootstrap_compile_source(&format!("{ZQ}structure def S {{ param z : Zq<Int> }}\n"));
    assert_sole_arity_error(&top, MESSAGE);
    assert_eq!(cell_type(&top, "S", "z"), &Type::Error);

    let nested = bootstrap_compile_source(&format!(
        "{ZQ}structure def S {{ param z : Option<Zq<Int>> }}\n"
    ));
    assert_sole_arity_error(&nested, MESSAGE);

    let aliased = bootstrap_compile_source(&format!(
        "{ZQ}type AZ = Zq<Int>\nstructure def S {{ param z : AZ }}\n"
    ));
    assert_sole_arity_error(&aliased, MESSAGE);
}

// (d) A generic enum given the wrong count.
#[test]
fn generic_enum_wrong_count_is_one_coded_arity_error() {
    let module = bootstrap_compile_source(&format!(
        "{GE_DECL}structure def S {{ param g : Ge<Real, Real> }}\n"
    ));
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: enum 'Ge' expects 1 type argument(s), got 2",
    );
    assert_eq!(cell_type(&module, "S", "g"), &Type::Error);
}

/// The type of payload field `field` of `variant` in enum `enum_name`.
fn payload_field_type(
    module: &CompiledModule,
    enum_name: &str,
    variant: &str,
    field: &str,
) -> Type {
    let def = module
        .enum_defs
        .iter()
        .find(|e| e.name == enum_name)
        .unwrap_or_else(|| panic!("enum '{enum_name}' must exist"));
    let variant = def
        .variants
        .iter()
        .find(|v| v.name == variant)
        .unwrap_or_else(|| panic!("'{enum_name}' must have a variant '{variant}'"));
    match &variant.payload {
        reify_ir::VariantPayload::Named(fields) => fields
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, ty)| ty.clone())
            .unwrap_or_else(|| panic!("no payload field '{field}'")),
        reify_ir::VariantPayload::Unit => panic!("'{}' is a unit variant", variant.name),
    }
}

// (e)(a) #8098 position 1: a bare generic enum in a payload field takes the
// arity rule like every other annotation position.
#[test]
fn bare_generic_enum_payload_field_is_an_arity_error() {
    let module = bootstrap_compile_source_with_stdlib("enum Holder { H { inner: Result } }\n");
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: enum 'Result' expects 2 type argument(s), got 0",
    );
}

// (e)(c) #8098 position 1: a bare fully defaulted generic enum in a payload
// field fills its defaults.
#[test]
fn bare_defaulted_generic_enum_payload_field_fills_its_defaults() {
    let module =
        bootstrap_compile_source("enum Dflt<T = Int> { V { x: T } }\nenum Outer { O { w: Dflt } }\n");
    let errs = errors(&module);
    assert!(errs.is_empty(), "{:?}", messages(&errs));
    assert_eq!(
        payload_field_type(&module, "Outer", "O", "w"),
        Type::Applied {
            name: "Dflt".to_string(),
            args: vec![Type::Int],
        }
    );
}
