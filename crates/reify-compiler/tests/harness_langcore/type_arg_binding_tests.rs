//! One type-argument binder at every arity site — task 9358 (α₁), PRD
//! docs/prds/v0_6/generic-instantiation-and-call-binding.md §5 D2/D3, §6.1.
//!
//! An annotation `N<Args>` binds its arguments through `type_args::bind_type_args`:
//! a structure `Applied` is padded with the constructor's trailing defaults (so
//! `Holder<Bolt>` and `Holder<Bolt, Steel>` are one type), and a wrong count is
//! one coded `E_TYPE_ARG_ARITY` error with no `unresolved type` cascade.

use reify_compiler::CompiledModule;
use reify_core::{Diagnostic, Severity, Type, diagnostics::DiagnosticCode};
use reify_test_support::compile_source;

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
    let module = compile_source(DEFAULT_PADDING);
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
    let module = compile_source(&source);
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
    let module = compile_source(source);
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
    let module = compile_source(&source);
    assert_sole_arity_error(
        &module,
        "E_TYPE_ARG_ARITY: structure 'Holder' expects 1 to 2 type argument(s), got 3",
    );
}

// (e) A fn parameter, a position the value-cell post-pass never walked.
#[test]
fn fn_param_structure_arity_is_one_coded_error() {
    let source = format!("{DEFAULT_PADDING}\nfn f(h: Holder<Bolt, Steel, Steel>) -> Real = 1.0\n");
    let module = compile_source(&source);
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
    let module = compile_source(&source);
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
    let module = compile_source(source);
    match cell_type(&module, "UseA", "a") {
        Type::Applied { name, args } => {
            assert_eq!(name, "A");
            assert_eq!(args.len(), 2, "padded to both positions: {args:?}");
            assert_eq!(args[0], Type::Int);
        }
        other => panic!("expected an Applied A, got {other:?}"),
    }
}
