//! The scope a unit of source compiles in (docs/prds/instances-on-the-core.md
//! section 5.2): which definitions and traits its names bind to, seen through
//! the second output's one entry, `compile_entry`.
//!
//! Each program is one the existing compile accepts, which each test checks
//! first: a defect found here is the second output's.

use std::path::Path;

use reify_compiler::cfg::CfgSet;
use reify_compiler::{CompiledModule, program};
use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, FIELD_ENTITY_PREFIX, PathStep, Severity, Type,
};
use reify_eval_source::{
    ArgumentScope, DeclaredType, Definition, Member, MemberKind, ReferenceRoot, SourceOutput, Unit,
};
use reify_ir::{
    CompiledExpr, CompiledExprKind, ConstraintChecker, ConstraintDiagnostics, ConstraintInput,
    ConstraintResult, Satisfaction, Value,
};

mod common;
#[path = "common/modules.rs"]
mod modules;
use common::{accepted, entry_definition, name};
use modules::module_definition;

/// Every constraint indeterminate, as the second output's own program compile
/// is handed.
struct Indeterminate;

impl ConstraintChecker for Indeterminate {
    fn check(&self, input: &ConstraintInput) -> Vec<ConstraintResult> {
        input
            .constraints
            .iter()
            .map(|(id, _)| ConstraintResult {
                id: id.clone(),
                satisfaction: Satisfaction::Indeterminate,
                diagnostics: ConstraintDiagnostics::default(),
                indeterminate_reason: None,
            })
            .collect()
    }

    fn is_compile_time_stub(&self) -> bool {
        true
    }
}

/// The existing program compile's entry module, for the program rooted at
/// `entry_path`, whose text is `source`; every import's Error is re-homed
/// onto it.
fn existing_compile(entry_path: &Path, source: &str) -> CompiledModule {
    program::compile_program(
        entry_path,
        source,
        &program::entry_dir_resolver(entry_path),
        &CfgSet::default(),
        &Indeterminate,
    )
    .into_entry()
}

fn error_diagnostics(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

/// The program's second output, once the existing compile has accepted it.
fn lowered(entry_path: &Path, source: &str) -> SourceOutput {
    let existing = existing_compile(entry_path, source);
    let existing = error_diagnostics(&existing.diagnostics);
    assert!(
        existing.is_empty(),
        "the existing compile accepts the program: {existing:#?}\n{source}"
    );
    accepted(entry_path, source)
}

fn errors(output: &SourceOutput) -> Vec<&Diagnostic> {
    error_diagnostics(&output.diagnostics)
}

fn definition<'o>(output: &'o SourceOutput, name: &DefinitionName) -> &'o Definition {
    output
        .definitions
        .get(name)
        .unwrap_or_else(|| panic!("{name:?} is in the list"))
}

fn member<'d>(definition: &'d Definition, name: &str) -> &'d Member {
    definition
        .members
        .iter()
        .find(|m| m.name.as_ref().is_some_and(|n| n.as_str() == name))
        .unwrap_or_else(|| panic!("no member `{name}` in {:#?}", definition.members))
}

/// Each braces argument of the sub `sub` of `definition`, with whether it has
/// a unit.
fn braces_units<'d>(definition: &'d Definition, sub: &str) -> Vec<(&'d str, bool)> {
    member(definition, sub)
        .arguments
        .iter()
        .filter(|argument| argument.written == ArgumentScope::Braces)
        .map(|argument| (argument.parameter.as_str(), argument.unit.is_some()))
        .collect()
}

/// A program of two files in a fresh directory, `lib.ri` and the entry
/// `main.ri`: the entry's path, and the directory that holds both.
fn two_files(main_source: &str, lib_source: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    std::fs::write(dir.path().join("main.ri"), main_source).expect("main.ri written");
    std::fs::write(dir.path().join("lib.ri"), lib_source).expect("lib.ri written");
    let entry = dir.path().join("main.ri");
    (dir, entry)
}

#[test]
fn a_constructor_call_in_a_subs_braces_binds_in_the_writers_module() {
    let source = "import std.tolerancing\n\
                  unit hand : Length = 0.1016\n\
                  structure def Foo { param x : Length = 1mm }\n\
                  structure def Asm {\n    \
                      sub t : DimensionalTolerance {\n        \
                          nominal = Foo(x: 2mm).x\n        \
                          upper_deviation = 1hand\n        \
                          lower_deviation = 0mm\n    \
                      }\n\
                  }\n";
    let output = lowered(Path::new("braces_writer.ri"), source);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let asm = definition(&output, &entry_definition("Asm"));
    assert_eq!(
        braces_units(asm, "t"),
        vec![
            ("nominal", true),
            ("upper_deviation", true),
            ("lower_deviation", true),
        ],
        "each braces assignment is a unit, its names bound in the writer's module"
    );
    assert!(
        asm.uses.contains(&entry_definition("Foo")),
        "the braces' constructor call makes an instance of the entry's `Foo`: {:?}",
        asm.uses
    );
}

const MAIN_WRITES_ITS_FOO_IN_LIBS_BRACES: &str = "module main\n\
     import lib\n\
     structure def Foo { param x : Length = 1mm }\n\
     structure def Asm { sub t : Tol { nominal = Foo(x: 2mm).x } }\n";

#[test]
fn a_braces_constructor_call_binds_the_writers_definition_not_the_targets_namesake() {
    let lib = "module lib\n\
               pub structure def Tol { param nominal : Length = 0mm }\n\
               structure def Foo { param y : Length = 5mm }\n";
    let (_dir, entry) = two_files(MAIN_WRITES_ITS_FOO_IN_LIBS_BRACES, lib);
    let output = lowered(&entry, MAIN_WRITES_ITS_FOO_IN_LIBS_BRACES);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let asm = definition(&output, &entry_definition("Asm"));
    assert!(
        asm.uses.contains(&entry_definition("Foo")),
        "the braces' `Foo` is the writer's: {:?}",
        asm.uses
    );
    assert!(
        !asm.uses.contains(&module_definition("lib", "Foo")),
        "the target's module's `Foo`, which the writer cannot see, is not used: {:?}",
        asm.uses
    );
}

#[test]
fn a_braces_name_the_target_binds_otherwise_gets_no_unit() {
    let lib = "module lib\n\
               pub structure def Tol {\n    \
                   param nominal : Length = 0mm\n    \
                   sub f : Foo\n\
               }\n\
               structure def Foo { param y : Length = 5mm }\n";
    let (_dir, entry) = two_files(MAIN_WRITES_ITS_FOO_IN_LIBS_BRACES, lib);
    let output = lowered(&entry, MAIN_WRITES_ITS_FOO_IN_LIBS_BRACES);
    assert!(
        output.diagnostics.is_empty(),
        "a braces scope that cannot be built is no defect of the program: {:#?}",
        output.diagnostics
    );
    let asm = definition(&output, &entry_definition("Asm"));
    assert_eq!(
        braces_units(asm, "t"),
        vec![("nominal", false)],
        "one bare name the braces bind to two definitions: the assignment gets no unit"
    );
    assert!(
        !asm.uses.contains(&module_definition("lib", "Foo")),
        "no unit binds the target's `Foo`: {:?}",
        asm.uses
    );
}

const CYLINDRICAL: &str = "trait Cylindrical {\n    \
         param diameter : Length\n    \
         param length : Length\n    \
         fn lateral_area(self) -> Scalar<Area> { pi * diameter * length }\n\
     }\n\
     structure def Pin : Cylindrical {\n    \
         param diameter : Length = 8mm\n    \
         param length : Length = 40mm\n\
     }\n";

/// Each constraint of `definition`, in order.
fn constraints(definition: &Definition) -> Vec<&Member> {
    definition
        .members
        .iter()
        .filter(|m| m.kind == MemberKind::Constraint)
        .collect()
}

/// The type the existing compile gives the cell `cell` of `definition`.
fn existing_cell_type<'c>(compiled: &'c CompiledModule, definition: &str, cell: &str) -> &'c Type {
    let template = compiled
        .templates
        .iter()
        .find(|t| t.name == definition)
        .unwrap_or_else(|| panic!("the existing compile has a template of `{definition}`"));
    &template
        .value_cells
        .iter()
        .find(|c| c.id.member == cell)
        .unwrap_or_else(|| panic!("the template of `{definition}` has a cell `{cell}`"))
        .cell_type
}

#[test]
fn a_trait_qualified_call_compiles_in_every_unit() {
    let source = format!(
        "{CYLINDRICAL}\
         structure def HalfPin : Cylindrical {{\n    \
             param diameter : Length = 8mm\n    \
             param length : Length = 40mm\n    \
             fn lateral_area(self) -> Scalar<Area> {{ pi * diameter * length / 2 }}\n\
         }}\n\
         structure def Assembly {{\n    \
             sub pin : Pin\n    \
             sub hp : HalfPin\n    \
             let wetted = pin.(Cylindrical::lateral_area)()\n    \
             let typed : Scalar<Area> = hp.(Cylindrical::lateral_area)()\n    \
             constraint pin.(Cylindrical::lateral_area)() > hp.(Cylindrical::lateral_area)()\n\
         }}\n"
    );
    let path = Path::new("trait_call.ri");
    let output = lowered(path, &source);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let assembly = definition(&output, &entry_definition("Assembly"));
    for cell in ["wetted", "typed"] {
        assert!(
            member(assembly, cell).unit.is_some(),
            "`{cell}`'s value is a unit"
        );
    }
    let constraints = constraints(assembly);
    assert_eq!(constraints.len(), 1, "Assembly has one constraint");
    assert!(
        constraints[0].unit.is_some(),
        "the constraint's verdict is a unit"
    );
    let existing = existing_compile(path, &source);
    assert_eq!(
        member(assembly, "wetted").declared_type,
        DeclaredType::Value(existing_cell_type(&existing, "Assembly", "wetted").clone()),
        "the untyped let has the type the existing compile gives it"
    );
}

#[test]
fn a_trait_qualified_call_on_a_sub_that_does_not_conform_is_rejected() {
    let source = format!(
        "{CYLINDRICAL}\
         structure def Plain {{\n    \
             param diameter : Length = 1mm\n    \
             param length : Length = 1mm\n\
         }}\n\
         structure def Bad {{\n    \
             sub p : Plain\n    \
             let w = p.(Cylindrical::lateral_area)()\n\
         }}\n"
    );
    let path = Path::new("not_conforming.ri");
    let existing = existing_compile(path, &source);
    let existing_codes: Vec<Option<DiagnosticCode>> = error_diagnostics(&existing.diagnostics)
        .iter()
        .map(|d| d.code)
        .collect();
    assert_eq!(
        existing_codes,
        vec![Some(DiagnosticCode::TraitNotImplemented)],
        "the existing compile rejects the call on a sub that does not conform: {:#?}",
        existing.diagnostics
    );
    let output = accepted(path, &source);
    assert!(
        errors(&output)
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::TraitNotImplemented)),
        "the second output rejects it too: {:#?}",
        output.diagnostics
    );
}

#[test]
fn a_type_parameters_bound_trait_types_its_member_reads() {
    let source = "trait Seal { param thickness : Length }\n\
                  structure def Bearing<T: Seal> {\n    \
                      param bore_radius : Length = 3mm\n    \
                      param seal : T\n    \
                      constraint seal.thickness < bore_radius\n\
                  }\n";
    let output = lowered(Path::new("bounded.ri"), source);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let bearing = definition(&output, &entry_definition("Bearing"));
    let constraints = constraints(bearing);
    assert_eq!(constraints.len(), 1, "Bearing has one constraint");
    assert!(
        constraints[0].unit.is_some(),
        "the constraint's verdict is a unit"
    );
}

#[test]
fn an_inherited_members_value_type_binds_in_its_traits_module() {
    let main = "module main\n\
                import lib\n\
                structure def Foo { param x : Length = 1mm }\n\
                structure def Asm : Holder { }\n";
    let lib = "module lib\n\
               pub trait Holder { param fs : List<Foo> = [] }\n\
               structure def Foo { param y : Length = 5mm }\n";
    let (_dir, entry) = two_files(main, lib);
    let output = lowered(&entry, main);
    let asm = definition(&output, &entry_definition("Asm"));
    assert!(
        asm.uses.contains(&module_definition("lib", "Foo")),
        "the inherited `fs`'s type is written in `lib`, where `Foo` is lib's: {:?}",
        asm.uses
    );
    assert!(
        !asm.uses.contains(&entry_definition("Foo")),
        "the entry's `Foo` is not what the trait's text names: {:?}",
        asm.uses
    );
}

#[test]
fn a_read_through_an_inherited_member_walks_the_definition_its_trait_names() {
    let main = "module main\n\
                import lib\n\
                structure def Foo { let area = 1mm * 1mm }\n\
                structure def Asm : Holder { let a = self.fs[0].area }\n";
    let lib = "module lib\n\
               pub trait Holder { param fs : List<Foo> = [] }\n\
               structure def Foo { pub let area = 2mm * 2mm }\n";
    let (_dir, entry) = two_files(main, lib);
    let output = lowered(&entry, main);
    assert!(
        errors(&output).is_empty(),
        "`fs` holds lib's `Foo`, whose `area` is `pub`: {:#?}",
        errors(&output)
    );
}

#[test]
fn a_binders_read_through_an_inherited_member_walks_the_definition_its_trait_names() {
    let main = "module main\n\
                import lib\n\
                structure def Foo { let area = 1mm * 1mm }\n\
                structure def Asm : Holder { let a = exists q in self.fs: q.area > 1mm * 1mm }\n";
    let lib = "module lib\n\
               pub trait Holder { param fs : List<Foo> = [] }\n\
               structure def Foo { pub let area = 2mm * 2mm }\n";
    let (_dir, entry) = two_files(main, lib);
    let output = lowered(&entry, main);
    assert!(
        errors(&output).is_empty(),
        "`q` is an element of `fs`, which holds lib's `Foo`, whose `area` is `pub`: {:#?}",
        errors(&output)
    );
}

#[test]
fn a_binders_read_of_a_private_let_of_the_definition_its_trait_names_is_an_error() {
    let main = "module main\n\
                import lib\n\
                structure def Asm : Holder { let a = exists q in self.fs: q.area > 1mm * 1mm }\n";
    let lib = "module lib\n\
               pub trait Holder { param fs : List<Foo> = [] }\n\
               structure def Foo { let area = 2mm * 2mm }\n";
    let (_dir, entry) = two_files(main, lib);
    let output = lowered(&entry, main);
    assert_eq!(
        errors(&output).iter().map(|d| d.code).collect::<Vec<_>>(),
        [Some(DiagnosticCode::PrivateLetReadFromAnotherDefinition)],
        "`q` is an element of `fs`, which holds lib's `Foo`, whose `area` is not `pub`: {:#?}",
        errors(&output)
    );
}

/// lib's text for the trait-default tests: a trait holding a list of `Foo`,
/// the definition `foo_definition` writes, and a trait whose default reads
/// its `area`.
fn lib_sized(foo_definition: &str) -> String {
    format!(
        "module lib\n\
         pub trait Holder {{ param fs : List<Foo> = [] }}\n\
         {foo_definition}\n\
         pub trait Sized {{ fn total(self, fs : List<Foo>) -> Area {{ fs[0].area }} }}\n"
    )
}

#[test]
fn a_trait_defaults_body_types_its_values_in_the_traits_module() {
    let main = "module main\n\
                import lib\n\
                structure def Foo { let area = 1mm * 1mm }\n\
                structure def Plate : Sized { param t : Length = 1mm }\n\
                structure def Asm : Holder {\n    \
                    sub p : Plate\n    \
                    let a = p.(Sized::total)(self.fs)\n\
                }\n";
    let lib = lib_sized("pub structure def Foo { pub let area = 2mm * 2mm }");
    let (_dir, entry) = two_files(main, &lib);
    let output = lowered(&entry, main);
    assert!(
        errors(&output).is_empty(),
        "`total`'s default is lib's text, where `Foo` is lib's, whose `area` is `pub`: {:#?}",
        errors(&output)
    );
}

#[test]
fn a_trait_defaults_read_of_a_private_let_of_its_traits_module_definition_is_an_error() {
    let main = "module main\n\
                import lib\n\
                structure def Plate : Sized { param t : Length = 1mm }\n\
                structure def Asm : Holder {\n    \
                    sub p : Plate\n    \
                    let a = p.(Sized::total)(self.fs)\n\
                }\n";
    let lib = lib_sized("structure def Foo { let area = 2mm * 2mm }");
    let (_dir, entry) = two_files(main, &lib);
    let output = lowered(&entry, main);
    let found: Vec<_> = errors(&output)
        .iter()
        .map(|d| (d.code, d.message.as_str()))
        .collect();
    assert_eq!(
        found,
        [(
            Some(DiagnosticCode::PrivateLetReadFromAnotherDefinition),
            "the function `Plate::Sized::total` reads `area`, a `let` of `Foo` that is not `pub`",
        )],
        "`total`'s default is lib's text, where `Foo` is lib's, whose `area` is not `pub`"
    );
}

#[test]
fn a_trait_defaults_self_stands_at_the_structure_it_is_given_to() {
    let main = "module main\n\
                import lib\n\
                structure def Plate : Sized { let area = 1mm * 1mm }\n\
                structure def Asm {\n    \
                    sub p : Plate\n    \
                    let a = p.(Sized::total)()\n\
                }\n";
    let lib = "module lib\n\
               pub trait Sized { fn total(self) -> Area { self.area } }\n\
               structure def Plate { let area = 2mm * 2mm }\n";
    let (_dir, entry) = two_files(main, lib);
    let output = lowered(&entry, main);
    assert!(
        errors(&output).is_empty(),
        "`self` is main's `Plate`, the structure the default is given to, which may read its own `let`: {:#?}",
        errors(&output)
    );
}

#[test]
fn a_defaulted_call_reads_the_default_in_the_module_that_wrote_the_function() {
    let main = "module main\n\
                import lib\n\
                structure def Foo { let area = 1mm * 1mm }\n\
                structure def Asm {\n    \
                    let x = total()\n    \
                    let y = total(3mm * 3mm)\n\
                }\n";
    let lib = "module lib\n\
               pub structure def Foo { pub let area = 2mm * 2mm }\n\
               pub fn total(a : Area = Foo().area) -> Area { a }\n";
    let (_dir, entry) = two_files(main, lib);
    let output = lowered(&entry, main);
    assert!(
        errors(&output).is_empty(),
        "`total`'s default is lib's text, where `Foo` is lib's, whose `area` is a `pub let`; \
         it is not `x`'s text: {:#?}",
        errors(&output)
    );
}

/// `f_double`, a top-level field of the module whose text holds it.
const F_DOUBLE: &str = "import std.fields\n\
     field def f_double : Real -> Real { source = analytical { |x| 2.0 * x } }\n";

/// A match binder has the payload type the scrutinee's own enum declares, not
/// that of the text module's enum of the same name (PRD
/// cross-module-lexical-scoping C-I11).
#[test]
fn a_match_binder_is_typed_by_the_scrutinees_enum_not_the_entrys_namesake() {
    let main = "module main\n\
                import lib\n\
                enum Grade { Hard { w : Mass } }\n\
                structure def Entry {\n    \
                    sub s : S\n    \
                    let m = match s.g { Hard { w: v } => v }\n\
                }\n";
    let lib = "module lib\n\
               enum Grade { Hard { w : Length } }\n\
               pub structure def S { pub let g = Hard { w: 2mm } }\n";
    let (_dir, path) = two_files(main, lib);
    let output = lowered(&path, main);
    let entry = definition(&output, &entry_definition("Entry"));
    let unit = entry
        .units
        .get(member(entry, "m").unit.expect("`m` is a unit"));
    assert_eq!(unit.tree.result_type, Type::length());
}

/// The name of each top-level field `tree` reads, in pre-order: a read the
/// existing compile compiles from a field's bare name, a `ValueRef` to
/// `ValueCellId::new(FIELD_ENTITY_PREFIX, <name>)`.
fn field_reads(tree: &CompiledExpr) -> Vec<String> {
    let mut fields = Vec::new();
    tree.walk(&mut |node| {
        if let CompiledExprKind::ValueRef(read) = &node.kind
            && read.entity == FIELD_ENTITY_PREFIX
        {
            fields.push(read.member.clone());
        }
    });
    fields
}

/// The unit of the braces assignment to `parameter` in the sub `sub` of
/// `definition`.
fn braces_unit<'d>(definition: &'d Definition, sub: &str, parameter: &str) -> &'d Unit {
    let argument = member(definition, sub)
        .arguments
        .iter()
        .find(|argument| {
            argument.written == ArgumentScope::Braces && argument.parameter.as_str() == parameter
        })
        .unwrap_or_else(|| panic!("`{sub}`'s braces write `{parameter}`"));
    definition
        .units
        .get(argument.unit.expect("the braces assignment is a unit"))
}

/// Whether `diagnostics` hold an Error coded `UnresolvedName`.
fn has_unresolved_name(diagnostics: &[Diagnostic]) -> bool {
    error_diagnostics(diagnostics)
        .iter()
        .any(|d| d.code == Some(DiagnosticCode::UnresolvedName))
}

/// Reproduces defect `followup:10663:esc-10663-1-g1-g3-g6-unlowered-constructs`:
/// a structure's own unit names a top-level field of its module, which the
/// existing compile binds in every structure's scope.
#[test]
fn a_structures_unit_reads_a_top_level_field_of_its_module() {
    let source = format!("{F_DOUBLE}structure def S {{ let v = sample(f_double, 3.0) }}\n");
    let output = lowered(Path::new("field_read.ri"), &source);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let s = definition(&output, &entry_definition("S"));
    let v = member(s, "v");
    let unit = s.units.get(v.unit.expect("`v`'s value is a unit"));
    assert_eq!(
        field_reads(&unit.tree),
        ["f_double"],
        "`v` reads the field as the existing compile does: {:#?}",
        unit.tree
    );
}

/// Reproduces defect `followup:10663:esc-10663-1-g1-g3-g6-unlowered-constructs`:
/// a member a trait gives a structure reads a field of the module whose text
/// the member is (the lexical-scoping D-16 shape).
#[test]
fn an_inherited_member_reads_a_top_level_field() {
    let source = "field def fl : Real -> Real { source = analytical { |x| 100.0 } }\n\
                  pub trait Fielded { let ff = fl }\n\
                  structure def Local : Fielded { }\n";
    let output = lowered(Path::new("inherited_field.ri"), source);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let local = definition(&output, &entry_definition("Local"));
    let ff = member(local, "ff");
    let unit = local.units.get(ff.unit.expect("`ff`'s value is a unit"));
    assert_eq!(
        field_reads(&unit.tree),
        ["fl"],
        "the inherited `ff` reads the field: {:#?}",
        unit.tree
    );
}

/// Reproduces defect `followup:10663:esc-10663-1-g1-g3-g6-unlowered-constructs`:
/// an assignment in a sub's braces names a top-level field of the writer's
/// module.
#[test]
fn a_braces_assignment_reads_a_top_level_field_of_the_writers_module() {
    let source = format!(
        "{F_DOUBLE}\
         structure def P {{ param g : Real = 1.0 }}\n\
         structure def W {{ sub p : P {{ g = sample(f_double, 1.0) }} }}\n"
    );
    let output = lowered(Path::new("braces_field.ri"), &source);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let w = definition(&output, &entry_definition("W"));
    assert_eq!(
        braces_units(w, "p"),
        vec![("g", true)],
        "the braces assignment is a unit"
    );
    let braces = braces_unit(w, "p", "g");
    assert_eq!(
        field_reads(&braces.tree),
        ["f_double"],
        "the braces assignment reads the writer module's field: {:#?}",
        braces.tree
    );
}

/// The existing compile binds no field in a purpose's body, so neither output
/// resolves a purpose's read of one.
#[test]
fn a_purpose_body_binds_a_field_as_the_existing_compile_does() {
    let source = format!(
        "{F_DOUBLE}\
         purpose sampled(subject : Structure) {{\n    \
             let v = sample(f_double, 3.0)\n\
         }}\n"
    );
    let path = Path::new("purpose_field.ri");
    let existing = existing_compile(path, &source);
    assert!(
        has_unresolved_name(&existing.diagnostics),
        "the existing compile leaves a field unbound in a purpose's body: {:#?}",
        existing.diagnostics
    );
    let output = accepted(path, &source);
    assert!(
        has_unresolved_name(&output.diagnostics),
        "so does the second output: {:#?}",
        output.diagnostics
    );
}

/// main.ri for the imported-field tests: reads `lf`, a field of lib.
const MAIN_SAMPLES_LIBS_FIELD: &str = "module main\n\
     import lib\n\
     import std.fields\n\
     structure def M { let v = sample(lf, 1.0) }\n";

/// Reproduces defect `followup:10663:esc-10663-1-g1-g3-g6-unlowered-constructs`:
/// an import's `pub` field binds, as the existing compile binds it (#11472).
#[test]
fn an_imports_pub_field_binds() {
    let lib = "module lib\n\
               import std.fields\n\
               pub field def lf : Real -> Real { source = analytical { |x| 3.0 * x } }\n";
    let (_dir, entry) = two_files(MAIN_SAMPLES_LIBS_FIELD, lib);
    let output = lowered(&entry, MAIN_SAMPLES_LIBS_FIELD);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let m = definition(&output, &entry_definition("M"));
    let unit = m
        .units
        .get(member(m, "v").unit.expect("`v`'s value is a unit"));
    assert_eq!(
        field_reads(&unit.tree),
        ["lf"],
        "`v` reads lib's field: {:#?}",
        unit.tree
    );
}

/// An import's field that is not `pub` stays unbound on both outputs.
#[test]
fn an_imports_field_that_is_not_pub_stays_unbound() {
    let lib = "module lib\n\
               import std.fields\n\
               field def lf : Real -> Real { source = analytical { |x| 3.0 * x } }\n";
    let (_dir, entry) = two_files(MAIN_SAMPLES_LIBS_FIELD, lib);
    let existing = existing_compile(&entry, MAIN_SAMPLES_LIBS_FIELD);
    assert!(
        has_unresolved_name(&existing.diagnostics),
        "the existing compile leaves a non-`pub` imported field unbound: {:#?}",
        existing.diagnostics
    );
    let output = accepted(&entry, MAIN_SAMPLES_LIBS_FIELD);
    assert!(
        has_unresolved_name(&output.diagnostics),
        "so does the second output: {:#?}",
        output.diagnostics
    );
}

/// Whether `unit` reads, from `root`, a path that ends at the member `last`.
fn reads_member_from(unit: &Unit, root: &ReferenceRoot, last: &str) -> bool {
    unit.references.iter().any(|reference| {
        reference.root == *root && reference.steps.last() == Some(&PathStep::Member(name(last)))
    })
}

/// A member of the same name wins over a top-level field: in a sub's braces
/// the writer's member, as the existing compile compiles a braces right side
/// in the writer's scope, where the member replaces the field; and in a
/// definition's own unit its own member.
#[test]
fn a_member_named_like_a_field_wins_over_the_field() {
    let source = "import std.fields\n\
                  field def fl : Real -> Real { source = analytical { |x| 100.0 } }\n\
                  structure def P { param g : Real = 1.0 }\n\
                  structure def W {\n    \
                      let fl : Real = 2.0\n    \
                      let r = fl\n    \
                      sub p : P { g = fl }\n\
                  }\n";
    let output = lowered(Path::new("member_beats_field.ri"), source);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let w = definition(&output, &entry_definition("W"));
    let braces = braces_unit(w, "p", "g");
    assert!(
        reads_member_from(braces, &ReferenceRoot::Writer, "fl"),
        "the braces' `fl` is the writer's member: {:#?}",
        braces.references
    );
    assert!(
        field_reads(&braces.tree).is_empty(),
        "the braces' `fl` is not the field: {:#?}",
        braces.tree
    );
    let own = w
        .units
        .get(member(w, "r").unit.expect("`r`'s value is a unit"));
    assert!(
        reads_member_from(own, &ReferenceRoot::Instance, "fl"),
        "`r`'s `fl` is W's own member: {:#?}",
        own.references
    );
    assert!(
        field_reads(&own.tree).is_empty(),
        "`r`'s `fl` is not the field: {:#?}",
        own.tree
    );
}

/// The string literals `tree` holds, in pre-order.
fn string_literals(tree: &CompiledExpr) -> Vec<String> {
    let mut strings = Vec::new();
    tree.walk(&mut |node| {
        if let CompiledExprKind::Literal(Value::String(s)) = &node.kind {
            strings.push(s.clone());
        }
    });
    strings
}

/// Reproduces defect `followup:10663:esc-10663-1-g1-g3-g6-unlowered-constructs`:
/// a `meta.key` read in a definition's own unit compiles to its meta block's
/// string, as the existing compile compiles it.
#[test]
fn a_definitions_own_unit_reads_its_meta_block() {
    let source = "structure def M {\n    \
                      meta { project = \"p\", version = \"0.1\" }\n    \
                      let proj = meta.project\n    \
                      let ver = meta.version\n\
                  }\n";
    let output = lowered(Path::new("meta_read.ri"), source);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let m = definition(&output, &entry_definition("M"));
    for (cell, key, value) in [("proj", "project", "p"), ("ver", "version", "0.1")] {
        let unit = m
            .units
            .get(member(m, cell).unit.expect("the read is a unit"));
        assert_eq!(
            string_literals(&unit.tree),
            vec![value.to_string()],
            "`{cell}` reads the meta key `{key}` as its block's string: {:#?}",
            unit.tree
        );
    }
}

/// Reproduces defect `followup:10663:esc-10663-1-g1-g3-g6-unlowered-constructs`:
/// a `let` a trait gives a definition reads the conformer's meta block, as
/// the existing compile reads it (the m9_combined.ri shape).
#[test]
fn an_inherited_member_reads_the_conformers_meta_block() {
    let source = "trait Labelled { let label = meta.material }\n\
                  structure def B : Labelled {\n    \
                      meta { material = \"steel\" }\n\
                  }\n";
    let output = lowered(Path::new("inherited_meta_read.ri"), source);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let b = definition(&output, &entry_definition("B"));
    let unit = b
        .units
        .get(member(b, "label").unit.expect("the read is a unit"));
    assert_eq!(
        string_literals(&unit.tree),
        vec!["steel".to_string()],
        "the inherited `label` reads B's meta key `material` as B's string: {:#?}",
        unit.tree
    );
}

/// A meta read the existing compile refuses, with no meta block or with no
/// such key, the second output refuses too.
#[test]
fn a_meta_read_the_existing_compile_refuses_stays_refused() {
    for (file, source) in [
        ("no_meta_block.ri", "structure def N { let k = meta.key }\n"),
        (
            "absent_meta_key.ri",
            "structure def K {\n    meta { a = \"x\" }\n    let k = meta.b\n}\n",
        ),
    ] {
        let path = Path::new(file);
        let existing = existing_compile(path, source);
        assert!(
            !error_diagnostics(&existing.diagnostics).is_empty(),
            "the existing compile refuses {file}: {:#?}",
            existing.diagnostics
        );
        let output = accepted(path, source);
        assert!(
            !errors(&output).is_empty(),
            "so does the second output, {file}: {:#?}",
            output.diagnostics
        );
    }
}

const MAIN_CONSTRUCTS_ITS_OWN_WIDGET: &str = "module main\n\
     import lib\n\
     structure def Widget { param w : Length = 1mm }\n\
     structure def Host { let made = Widget() }\n";

/// A definition's constructor call binds the definition its text module
/// binds the name to: the module's own `Widget`, over an import's same-named
/// `pub` one, as the unit's bindings in its text module bind the name.
#[test]
fn a_definitions_constructor_call_binds_its_modules_own_definition_over_an_imports_namesake() {
    let lib = "module lib\n\
               pub structure def Widget { param v : Length = 5mm }\n";
    let (_dir, entry) = two_files(MAIN_CONSTRUCTS_ITS_OWN_WIDGET, lib);
    let output = lowered(&entry, MAIN_CONSTRUCTS_ITS_OWN_WIDGET);
    assert!(
        errors(&output).is_empty(),
        "the second output accepts what the existing compile does: {:#?}",
        errors(&output)
    );
    let host = definition(&output, &entry_definition("Host"));
    assert!(
        host.uses.contains(&entry_definition("Widget")),
        "`Widget()` makes an instance of main's own `Widget`: {:?}",
        host.uses
    );
    assert!(
        !host.uses.contains(&module_definition("lib", "Widget")),
        "the import's `Widget` is shadowed: {:?}",
        host.uses
    );
}

const MAIN_NO_PRELUDE_CALLS_LIBS_L: &str = "module main\n\
     #no_prelude\n\
     import lib\n\
     structure def Main { let w = L() }\n";

/// A `#no_prelude` entry binds no import's definition: its effective prelude
/// is empty, so the existing compile leaves `L()` an unresolved call, and so
/// does the second output, which lowers no constructor and names no
/// definition of `lib`. Reproduces defect `review:11488:5a8dff990545`: the
/// scope's constructor role bound `L` through an env over the modules the
/// compile was handed, which the unit's own bindings do not bind, and
/// `compile_entry` panicked at the constructor call.
#[test]
fn a_no_prelude_entrys_call_of_an_imported_structure_lowers_no_constructor() {
    let lib = "module lib\n\
               #no_prelude\n\
               pub structure def L { param x : Real = 1.0 }\n";
    let (_dir, entry) = two_files(MAIN_NO_PRELUDE_CALLS_LIBS_L, lib);
    let output = lowered(&entry, MAIN_NO_PRELUDE_CALLS_LIBS_L);
    let main = definition(&output, &entry_definition("Main"));
    assert!(
        !main.uses.contains(&module_definition("lib", "L")),
        "`L()` makes no instance of lib's `L`: {:?}",
        main.uses
    );
}
