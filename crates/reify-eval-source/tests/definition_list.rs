//! The definition list of the second output (docs/prds/instances-on-the-core.md
//! section 5.2), seen through its one entry, `compile_entry`.

use std::collections::HashSet;
use std::path::Path;

use reify_ast::Declaration;
use reify_compiler::parse_with_stdlib;
use reify_compiler::stdlib_loader::stdlib_sources;
use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DimensionVector, ModulePath, PathName, Severity,
    Type,
};
use reify_eval_source::{
    DeclaredType, DefinitionForm, DefinitionList, Member, MemberKind, MemberTable,
    PurposeParameters, ReferenceRoot, SourceOutput, SourceRefusal, Subject, SubjectType,
    TypeArgumentProblem, Unit, UnresolvedTypeArgument, compile_entry, default_roots,
};

mod common;
#[path = "common/modules.rs"]
mod modules;
#[path = "definition_list/specialisations.rs"]
mod specialisations;
use common::{accepted, entry_definition, name};
use modules::module_definition;

fn names(list: &DefinitionList) -> Vec<DefinitionName> {
    list.iter()
        .map(|definition| definition.name.clone())
        .collect()
}

fn errors_of(output: &SourceOutput) -> Vec<&Diagnostic> {
    output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

const EVERY_TOP_LEVEL_FORM: &str = "
structure def Plate { param t : Length = 3mm }
trait Marked { param mark : Int = 0 }
occurrence def Event { param at : Real = 0 }
enum Colour { Red, Green }
fn twice(x : Real) -> Real { x * 2 }
constraint def Positive {
    param v : Real
    v > 0
}
purpose ready(subject : Structure) {
    constraint determined(subject)
}
structure def Bracket { param w : Length = 5mm }
";

#[test]
fn the_list_holds_the_entry_files_definitions_by_qualified_name() {
    let output = accepted(Path::new("forms.ri"), EVERY_TOP_LEVEL_FORM);
    let entry: Vec<DefinitionName> = names(&output.definitions)
        .into_iter()
        .filter(|definition| definition.module().is_none())
        .collect();
    assert_eq!(
        entry,
        vec![
            entry_definition("Plate"),
            entry_definition("Event"),
            entry_definition("ready"),
            entry_definition("Bracket"),
        ],
        "the entry module's definitions are its structure and occurrence defs and its \
         purposes, in source order"
    );
    for not_a_definition in ["Marked", "Colour", "twice", "Positive"] {
        assert!(
            output
                .definitions
                .get(&entry_definition(not_a_definition))
                .is_none(),
            "`{not_a_definition}` is not a definition of the list"
        );
    }
}

#[test]
fn an_occurrence_def_is_lowered_exactly_as_a_structure_def() {
    let body = "{\n    param t : Length = 3mm\n    let area = t * t\n    constraint t > 0mm\n}\n";
    let source = format!("structure def Plate {body}occurrence def Event {body}");
    let output = accepted(Path::new("same_body.ri"), &source);
    let table = |definition: &str| {
        &output
            .definitions
            .get(&entry_definition(definition))
            .unwrap_or_else(|| panic!("`{definition}` is listed"))
            .members
    };
    let shape: Vec<(Option<&str>, MemberKind, &DeclaredType)> = table("Plate")
        .iter()
        .map(|member| {
            (
                member.name.as_ref().map(PathName::as_str),
                member.kind,
                &member.declared_type,
            )
        })
        .collect();
    let length = DeclaredType::Value(Type::length());
    let area = DeclaredType::Value(Type::Scalar {
        dimension: DimensionVector::AREA,
    });
    assert_eq!(
        shape,
        vec![
            (Some("t"), MemberKind::Cell, &length),
            (Some("area"), MemberKind::Cell, &area),
            (None, MemberKind::Constraint, &DeclaredType::None),
        ],
        "the structure def's table lowers its body"
    );
    assert_eq!(
        table("Event"),
        table("Plate"),
        "an occurrence def with the same body has the same table: names, kinds, declared \
         types, origins and branches"
    );
}

#[test]
fn the_list_reaches_imports_and_the_standard_library() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let main_source = "module main\nimport lib\nstructure def Main { sub m : Motor }\n";
    std::fs::write(dir.path().join("main.ri"), main_source).expect("main.ri written");
    std::fs::write(
        dir.path().join("lib.ri"),
        "module lib\npub structure def Motor { param p : Real = 1 }\n\
         structure def Hidden { param q : Real = 2 }\n",
    )
    .expect("lib.ri written");

    let output = accepted(&dir.path().join("main.ri"), main_source);
    let listed = names(&output.definitions);
    let position = |definition: &DefinitionName| {
        listed
            .iter()
            .position(|listed| listed == definition)
            .unwrap_or_else(|| panic!("{definition:?} is not in the list: {listed:?}"))
    };

    let main = position(&entry_definition("Main"));
    let motor = position(&module_definition("lib", "Motor"));
    let hidden = position(&module_definition("lib", "Hidden"));
    let tolerance = position(&module_definition(
        "std.tolerancing",
        "DimensionalTolerance",
    ));

    assert!(
        main < motor && motor < hidden,
        "the entry's definitions come first, then lib's in source order: {listed:?}"
    );
    assert!(
        hidden < tolerance,
        "the user modules' definitions come before the standard library's: {listed:?}"
    );
    let last_entry = listed
        .iter()
        .rposition(|definition| definition.module().is_none())
        .expect("the entry has a definition");
    let first_stdlib = listed
        .iter()
        .position(|definition| {
            definition
                .module()
                .is_some_and(|module| module.segments()[0].as_str() == "std")
        })
        .expect("the standard library has a definition");
    let last_user = listed
        .iter()
        .rposition(|definition| {
            definition
                .module()
                .is_some_and(|module| module.segments()[0].as_str() != "std")
        })
        .expect("lib has a definition");
    assert!(
        last_entry < motor && last_user < first_stdlib,
        "entry, then user modules, then the standard library: {listed:?}"
    );
}

#[test]
fn a_source_that_does_not_parse_is_refused() {
    let refusal = compile_entry(
        Path::new("broken.ri"),
        "structure def Broken { param t : Length = }\n",
    )
    .expect_err("a source with a syntax error is refused, never a partial list");
    match refusal {
        SourceRefusal::NotParsed { module, errors } => {
            assert_eq!(module, ModulePath::single("broken"));
            assert!(!errors.is_empty(), "the refusal carries the parse errors");
        }
        other => panic!("expected NotParsed, got {other:?}"),
    }
}

#[test]
fn an_import_the_program_could_not_compile_is_refused() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let source = "import missing_mod\nstructure def A { param t : Length = 1mm }\n";
    let refusal = compile_entry(&dir.path().join("needs.ri"), source)
        .expect_err("an import the program did not compile is refused");
    match refusal {
        SourceRefusal::ImportNotCompiled { module, import } => {
            assert_eq!(module, ModulePath::single("needs"));
            assert_eq!(import, ModulePath::single("missing_mod"));
        }
        other => panic!("expected ImportNotCompiled, got {other:?}"),
    }
}

/// A program compile follows a `std.*` import and compiles it from the
/// embedded stdlib, so the import is compiled even though no file backs it.
#[test]
fn a_std_import_the_program_compiled_is_not_refused() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let source = "import std.si_units\nstructure def A { param p : Pressure = 200GPa }\n";
    let output = accepted(&dir.path().join("stiff.ri"), source);
    assert!(
        names(&output.definitions).contains(&entry_definition("A")),
        "the entry's definition is listed"
    );
}

#[test]
fn a_std_import_naming_no_std_module_is_refused() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let source = "import std.no_such_module\nstructure def A { param t : Length = 1mm }\n";
    let refusal = compile_entry(&dir.path().join("needs.ri"), source)
        .expect_err("a std import the program did not compile is refused");
    match refusal {
        SourceRefusal::ImportNotCompiled { module, import } => {
            assert_eq!(module, ModulePath::single("needs"));
            assert_eq!(
                import,
                ModulePath::from_dotted("std.no_such_module").expect("a dotted path")
            );
        }
        other => panic!("expected ImportNotCompiled, got {other:?}"),
    }
}

#[test]
fn tables_are_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<reify_eval_source::DefinitionList>();
}

/// Every structure and occurrence definition and every purpose the standard
/// library's sources write, in registration order, with whether it declares
/// members of its own.
fn stdlib_definitions_written() -> Vec<(DefinitionName, bool)> {
    let mut written = Vec::new();
    for (registered, source) in stdlib_sources() {
        let path = ModulePath::from_dotted(registered)
            .unwrap_or_else(|e| panic!("`{registered}` is a module path: {e:?}"));
        let parsed = parse_with_stdlib(&source, path);
        assert!(
            parsed.errors.is_empty(),
            "the stdlib module `{registered}` parses: {:?}",
            parsed.errors
        );
        for declaration in &parsed.declarations {
            let (definition, members) = match declaration {
                Declaration::Structure(def) => (&def.name, &def.members),
                Declaration::Occurrence(def) => (&def.name, &def.members),
                Declaration::Purpose(def) => (&def.name, &def.members),
                _ => continue,
            };
            written.push((
                module_definition(registered, definition),
                !members.is_empty(),
            ));
        }
    }
    written
}

#[test]
fn the_standard_library_lowers_with_no_error() {
    let output = accepted(
        Path::new("probe.ri"),
        "structure def Probe { param x : Length = 1mm }\n",
    );
    let errors = errors_of(&output);
    assert!(
        errors.is_empty(),
        "the standard library lowers with no error: {errors:#?}"
    );

    let written = stdlib_definitions_written();
    assert!(
        !written.is_empty(),
        "the standard library writes definitions"
    );
    let listed: Vec<DefinitionName> = names(&output.definitions)
        .into_iter()
        .filter(|definition| {
            definition
                .module()
                .is_some_and(|module| module.segments()[0].as_str() == "std")
        })
        .collect();
    let expected: Vec<DefinitionName> = written.iter().map(|(name, _)| name.clone()).collect();
    assert_eq!(
        listed, expected,
        "the list holds every stdlib structure and occurrence def and purpose, in \
         registration order"
    );
    for (definition, declares_members) in &written {
        let table = &output
            .definitions
            .get(definition)
            .unwrap_or_else(|| panic!("{definition:?} is listed"))
            .members;
        assert!(
            !declares_members || !table.is_empty(),
            "{definition:?} declares members, so its table is not empty"
        );
    }
}

#[test]
fn the_entry_is_deterministic() {
    let source = "
trait Weighted { param mass : Mass = 1kg }
structure def Plate : Weighted {
    param t : Length = 3mm
    let area = t * t
    sub tolerance : DimensionalTolerance
}
structure def Holder { sub p : Plate   let doubled = p.t * 2 }
";
    let first = accepted(Path::new("same.ri"), source);
    let second = accepted(Path::new("same.ri"), source);
    assert_eq!(
        first.definitions, second.definitions,
        "two lowerings of one source give equal lists"
    );
}

#[test]
fn an_import_that_binds_against_the_standard_library_lists_it() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let main_source = "module main\n#no_prelude\nimport lib\n\
                       structure def Main { param x : Real = 1.0 }\n";
    std::fs::write(dir.path().join("main.ri"), main_source).expect("main.ri written");
    std::fs::write(
        dir.path().join("lib.ri"),
        "module lib\npub structure def L { sub d : DimensionalTolerance }\n",
    )
    .expect("lib.ri written");

    let output = accepted(&dir.path().join("main.ri"), main_source);
    let lib = output
        .definitions
        .get(&module_definition("lib", "L"))
        .expect("the import's definition is listed");
    let d = lib
        .members
        .iter()
        .find(|member| member.name == Some(name("d")))
        .expect("`d` is in L's table");
    let tolerance = module_definition("std.tolerancing", "DimensionalTolerance");
    assert_eq!(
        d.declared_type,
        DeclaredType::Definition(tolerance.clone()),
        "lib does not opt out of the prelude, so its sub binds into the standard library"
    );
    assert!(
        output.definitions.get(&tolerance).is_some(),
        "a definition a listed sub names is listed too, though the entry opts out of the \
         prelude: {:?}",
        names(&output.definitions)
    );
}

#[test]
fn a_program_whose_every_module_opts_out_lists_no_stdlib_definition() {
    let output = accepted(
        Path::new("alone.ri"),
        "#no_prelude\nstructure def Alone { param x : Real = 1.0 }\n",
    );
    assert_eq!(
        names(&output.definitions),
        vec![entry_definition("Alone")],
        "no module binds against the standard library, so none of it is listed"
    );
}

#[test]
fn an_auto_type_argument_the_compiler_cannot_choose_is_the_subs_entry() {
    let source = "
trait Seal {}
structure def GraphiteSeal : Seal { param t : Length = 2mm }
structure def ORingSeal : Seal { param t : Length = 3mm }
structure def Bearing<T: Seal> { param n : Int = 1 }
structure def Assembly { sub b = Bearing<auto: Seal>() }
";
    let output = accepted(Path::new("unchosen.ri"), source);
    let assembly = output
        .definitions
        .get(&entry_definition("Assembly"))
        .expect("`Assembly` is listed");
    let b = assembly
        .members
        .iter()
        .find(|member| member.name == Some(name("b")))
        .expect("`b` is in Assembly's table");
    assert_eq!(b.kind, MemberKind::Sub);
    assert_eq!(
        b.declared_type,
        DeclaredType::UnresolvedTypeArgument(UnresolvedTypeArgument {
            definition: entry_definition("Bearing"),
            position: 0,
            problem: TypeArgumentProblem::NotChosen,
        }),
        "two seals fit, so the compiler chose none: the sub's entry says which argument"
    );
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the unchosen argument is the sub's outcome, not a diagnostic: {errors:#?}"
    );
    let bearing = output
        .definitions
        .get(&entry_definition("Bearing"))
        .expect("the generic's own entry is still listed");
    assert!(bearing.marks.needs_type_arguments);
}

/// Reproduces defect `explore:20261201T132751:1`: a definition declared twice
/// was lowered twice, the second against the first's template.
#[test]
fn a_definition_declared_twice_is_reported_and_its_first_declaration_listed() {
    for second in ["structure def", "occurrence def"] {
        let source = format!(
            "structure def A {{ param t : Length = 1mm }}\n{second} A {{ param w : Length = 2mm }}\n"
        );
        let output = accepted(Path::new("twice.ri"), &source);
        let errors = errors_of(&output);
        assert_eq!(
            errors.iter().map(|d| d.code).collect::<Vec<_>>(),
            vec![Some(DiagnosticCode::DuplicateDefinition)],
            "the repeat is the one error, and its members are never lowered: {errors:#?}"
        );
        assert!(
            errors[0].message.contains("`A`"),
            "the error names the definition: {:?}",
            errors[0].message
        );
        assert_eq!(
            errors[0].labels.len(),
            2,
            "the error is labelled at the repeat and at the first definition: {:#?}",
            errors[0]
        );
        let listed = names(&output.definitions);
        assert_eq!(
            listed
                .iter()
                .filter(|listed| **listed == entry_definition("A"))
                .count(),
            1,
            "`A` is listed once: {listed:?}"
        );
        let members: Vec<Option<&str>> = output
            .definitions
            .get(&entry_definition("A"))
            .expect("`A` is listed")
            .members
            .iter()
            .map(|member| member.name.as_ref().map(PathName::as_str))
            .collect();
        assert_eq!(
            members,
            vec![Some("t")],
            "the listed `A` is the first declaration ({second} repeat)"
        );
    }
}

#[test]
fn one_name_in_two_modules_is_no_repeat() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let main_source = "module main\nimport lib\nstructure def A { param t : Length = 1mm }\n";
    std::fs::write(dir.path().join("main.ri"), main_source).expect("main.ri written");
    std::fs::write(
        dir.path().join("lib.ri"),
        "module lib\npub structure def A { param u : Length = 2mm }\n",
    )
    .expect("lib.ri written");

    let output = accepted(&dir.path().join("main.ri"), main_source);
    let errors = errors_of(&output);
    assert!(
        errors.is_empty(),
        "a name defined once in each of two modules is no repeat: {errors:#?}"
    );
    for definition in [entry_definition("A"), module_definition("lib", "A")] {
        assert!(
            output.definitions.get(&definition).is_some(),
            "{definition:?} is listed: {:?}",
            names(&output.definitions)
        );
    }
}

#[test]
fn an_explicit_std_import_lists_each_definition_once() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let source = "import std.tolerancing\nstructure def A { sub d : DimensionalTolerance }\n";
    let output = accepted(&dir.path().join("tolerant.ri"), source);
    let errors = errors_of(&output);
    assert!(
        errors.is_empty(),
        "the explicit standard-library import resolves with no error: {errors:#?}"
    );
    let tolerance = module_definition("std.tolerancing", "DimensionalTolerance");
    let d = output
        .definitions
        .get(&entry_definition("A"))
        .expect("`A` is listed")
        .members
        .iter()
        .find(|member| member.name == Some(name("d")))
        .expect("`d` is in A's table");
    assert_eq!(
        d.declared_type,
        DeclaredType::Definition(tolerance.clone()),
        "`d` binds through the explicit import into std.tolerancing"
    );
    let listed = names(&output.definitions);
    assert!(
        listed.contains(&tolerance),
        "the imported definition is listed: {listed:?}"
    );
    let distinct: HashSet<&DefinitionName> = listed.iter().collect();
    assert_eq!(
        distinct.len(),
        listed.len(),
        "no qualified name is listed twice: {listed:?}"
    );
}

const PURPOSES: &str = "
trait Rated { param rating : Length }
structure def Plate { param t : Length = 3mm }
purpose thin(subject : Structure, limit : Length) {
    let margin = limit - 1mm
    constraint subject.t < limit
    where limit > 1mm {
        constraint subject.t > 0mm
    }
}
purpose plated(subject : Plate) { constraint subject.t > 1mm }
structure def Asm { sub p : Plate }
purpose rated(subject : Rated) { constraint subject.rating > 1mm }
";

fn parameters<'o>(output: &'o SourceOutput, purpose: &str) -> &'o PurposeParameters {
    let definition = output
        .definitions
        .get(&entry_definition(purpose))
        .unwrap_or_else(|| panic!("`{purpose}` is listed"));
    match &definition.form {
        DefinitionForm::Purpose(parameters) => parameters,
        DefinitionForm::Structure => panic!("`{purpose}` is listed as a purpose"),
    }
}

fn subject(text: &str, declared: SubjectType) -> Subject {
    Subject {
        name: name(text),
        declared,
    }
}

/// PRD 5.2: every purpose reached is in the definition list, beside the
/// definitions; D10(e): a parameter typed by a structure, a trait or
/// `Structure` is a subject, any other a value.
#[test]
fn purposes_are_listed_with_their_parameters_classified() {
    let output = accepted(Path::new("purposes.ri"), PURPOSES);
    assert!(errors_of(&output).is_empty(), "{:#?}", output.diagnostics);
    let entry: Vec<DefinitionName> = names(&output.definitions)
        .into_iter()
        .filter(|definition| definition.module().is_none())
        .collect();
    assert_eq!(
        entry,
        ["Plate", "thin", "plated", "Asm", "rated"].map(entry_definition)
    );
    for structure in ["Plate", "Asm"] {
        let definition = output
            .definitions
            .get(&entry_definition(structure))
            .expect("listed");
        assert_eq!(definition.form, DefinitionForm::Structure, "{structure}");
    }
    assert_eq!(
        parameters(&output, "thin"),
        &PurposeParameters {
            subjects: vec![subject("subject", SubjectType::Any)],
            values: vec![(name("limit"), Type::length())],
        }
    );
    assert_eq!(
        parameters(&output, "plated").subjects,
        vec![subject(
            "subject",
            SubjectType::Definition(entry_definition("Plate"))
        )]
    );
    assert_eq!(
        parameters(&output, "rated").subjects,
        vec![subject(
            "subject",
            SubjectType::Trait(entry_definition("Rated"))
        )]
    );
}

/// Design decision 2: a value parameter is a `param` of the purpose's table
/// with no unit; the body is lowered as a definition's, and a read of a
/// subject is a reference rooted at the subject.
#[test]
fn a_purposes_table_holds_its_value_parameters_and_body() {
    let output = accepted(Path::new("purposes.ri"), PURPOSES);
    let thin = output
        .definitions
        .get(&entry_definition("thin"))
        .expect("listed");
    let shape: Vec<(Option<&str>, MemberKind, bool, bool, bool)> = thin
        .members
        .iter()
        .map(|member| {
            (
                member.name.as_ref().map(PathName::as_str),
                member.kind,
                member.parameter,
                member.unit.is_some(),
                member.guard.is_some(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        vec![
            (Some("limit"), MemberKind::Cell, true, false, false),
            (Some("margin"), MemberKind::Cell, false, true, false),
            (None, MemberKind::Constraint, false, true, false),
            (None, MemberKind::GuardedGroup, false, false, true),
        ]
    );
    let constraint = thin.members.iter().nth(2).expect("the constraint");
    let unit = thin.units.get(constraint.unit.expect("a unit"));
    assert!(
        unit.references
            .iter()
            .any(|reference| reference.root == ReferenceRoot::Subject(name("subject"))),
        "{:?}",
        unit.references
    );
    assert!(
        thin.uses.is_empty(),
        "a purpose's body is not walked for uses"
    );
}

/// An untyped `let` of a purpose's body has the type of its value, compiled
/// over the value parameters and the `let`s before it, so a `let` reading an
/// earlier untyped one is typed through it.
#[test]
fn a_purposes_untyped_let_is_typed_over_the_lets_before_it() {
    let source = "purpose roomy(subject : Structure, limit : Length) {\n\
                  \x20   let margin = limit - 1mm\n\
                  \x20   let doubled = margin * 2\n\
                  \x20   let quadrupled = doubled * 2\n\
                  \x20   constraint subject.t < quadrupled\n\
                  }\n";
    let output = accepted(Path::new("purposes.ri"), source);
    assert!(errors_of(&output).is_empty(), "{:#?}", output.diagnostics);
    let roomy = output
        .definitions
        .get(&entry_definition("roomy"))
        .expect("listed");
    for written in ["margin", "doubled", "quadrupled"] {
        let member = roomy
            .members
            .iter()
            .find(|member| member.name.as_ref().map(PathName::as_str) == Some(written))
            .unwrap_or_else(|| panic!("`{written}` is a member"));
        let unit = roomy.units.get(member.unit.expect("a unit"));
        assert_eq!(unit.tree.result_type, Type::length(), "`{written}`");
    }
}

const DETERMINACY_INTRINSICS: &str = "
purpose all_params(subject : Structure) { constraint AllParamsDetermined(subject) }
purpose all_params_written(subject : Structure) {
    constraint forall __p in subject.params: determined(__p)
}
purpose all_geometry(subject : Structure) { constraint AllGeometryDetermined(subject) }
purpose all_geometry_written(subject : Structure) {
    constraint forall __p in subject.geometric_params: determined(__p)
}
purpose guarded(subject : Structure, limit : Length) {
    where limit > 1mm {
        constraint AllParamsDetermined(subject)
    } else {
        constraint AllGeometryDetermined(subject)
    }
}
";

/// The one constraint member `table` holds.
fn the_constraint(table: &MemberTable) -> &Member {
    let mut constraints = table
        .iter()
        .filter(|member| member.kind == MemberKind::Constraint);
    let constraint = constraints.next().expect("a constraint member");
    assert!(constraints.next().is_none(), "one constraint member");
    constraint
}

/// The unit of the one constraint member of `purpose`'s own table.
fn constraint_unit<'o>(output: &'o SourceOutput, purpose: &str) -> &'o Unit {
    let definition = output
        .definitions
        .get(&entry_definition(purpose))
        .unwrap_or_else(|| panic!("`{purpose}` is listed"));
    let constraint = the_constraint(&definition.members);
    definition.units.get(
        constraint
            .unit
            .unwrap_or_else(|| panic!("`{purpose}`'s constraint has a unit")),
    )
}

/// Task 4197 (α): in a purpose's body, `AllParamsDetermined(s)` and
/// `AllGeometryDetermined(s)` of a subject `s` mean exactly the reflective
/// `forall` they abbreviate, at the top of the body and in either arm of a
/// group.
#[test]
fn a_purposes_determinacy_intrinsic_is_the_reflective_forall_it_abbreviates() {
    let output = accepted(Path::new("intrinsics.ri"), DETERMINACY_INTRINSICS);
    assert!(errors_of(&output).is_empty(), "{:#?}", output.diagnostics);
    for (intrinsic, written) in [
        ("all_params", "all_params_written"),
        ("all_geometry", "all_geometry_written"),
    ] {
        assert_eq!(
            constraint_unit(&output, intrinsic),
            constraint_unit(&output, written),
            "`{intrinsic}` means `{written}`"
        );
    }
    let guarded = output
        .definitions
        .get(&entry_definition("guarded"))
        .expect("listed");
    let group = guarded
        .members
        .iter()
        .find(|member| member.kind == MemberKind::GuardedGroup)
        .expect("the where-group");
    for (branch, top_level) in [(0, "all_params"), (1, "all_geometry")] {
        let constraint = the_constraint(&group.branches[branch]);
        assert_eq!(
            guarded
                .units
                .get(constraint.unit.expect("the guarded constraint has a unit")),
            constraint_unit(&output, top_level),
            "an intrinsic in branch {branch} means what a top-level one does"
        );
    }
}

/// The intrinsic's argument is a subject of the purpose; a value parameter,
/// or any arity but one, is refused as an argument and its constraint left
/// with no unit, never refused as out of scope.
#[test]
fn a_determinacy_intrinsic_whose_argument_is_no_subject_is_refused_as_such() {
    for (purpose, source) in [
        (
            "of_a_value",
            "purpose of_a_value(subject : Structure, limit : Length) {\n\
             \x20   constraint AllParamsDetermined(limit)\n\
             }\n",
        ),
        (
            "of_two",
            "purpose of_two(subject : Structure) {\n\
             \x20   constraint AllGeometryDetermined(subject, subject)\n\
             }\n",
        ),
    ] {
        let output = accepted(Path::new("intrinsics.ri"), source);
        let codes: Vec<Option<DiagnosticCode>> =
            errors_of(&output).iter().map(|d| d.code).collect();
        assert!(
            codes.contains(&Some(DiagnosticCode::DeterminacyIntrinsicArg)),
            "{purpose}: {:#?}",
            output.diagnostics
        );
        assert!(
            !codes.contains(&Some(DiagnosticCode::DeterminacyIntrinsicScope)),
            "{purpose}: {:#?}",
            output.diagnostics
        );
        let definition = output
            .definitions
            .get(&entry_definition(purpose))
            .unwrap_or_else(|| panic!("`{purpose}` is listed"));
        assert_eq!(
            the_constraint(&definition.members).unit,
            None,
            "{purpose}: a refused intrinsic has no unit"
        );
    }
}

/// The desugar is confined to a purpose's body: a definition's constraint
/// writing an intrinsic is refused as out of its scope.
#[test]
fn a_determinacy_intrinsic_outside_a_purpose_is_refused_as_out_of_scope() {
    let source = "structure def S {\n\
                  \x20   param t : Length = 1mm\n\
                  \x20   constraint AllParamsDetermined(t)\n\
                  }\n";
    let output = accepted(Path::new("intrinsics.ri"), source);
    assert!(
        errors_of(&output)
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::DeterminacyIntrinsicScope)),
        "{:#?}",
        output.diagnostics
    );
}

#[test]
fn the_standard_librarys_purposes_are_listed() {
    let output = accepted(
        Path::new("probe.ri"),
        "structure def Probe { param x : Length = 1mm }\n",
    );
    for purpose in ["simulation_ready", "design_review"] {
        let definition = output
            .definitions
            .get(&module_definition("std.determinacy.purposes", purpose))
            .unwrap_or_else(|| panic!("`{purpose}` is listed"));
        assert!(
            matches!(definition.form, DefinitionForm::Purpose(_)),
            "{purpose}: {:?}",
            definition.form
        );
    }
}

/// Decisions D22 and PRD D13 item 9: a purpose is never a root, and a use in
/// its body does not count.
#[test]
fn default_roots_never_name_a_purpose() {
    let source = "
structure def Plate { param t : Length = 3mm }
purpose fits(subject : Structure) { constraint subject.w > Plate().t }
structure def Asm {
    param w : Length = 5mm
    purpose fits(self)
}
";
    let output = accepted(Path::new("roots.ri"), source);
    assert_eq!(
        default_roots(&output.definitions),
        vec![entry_definition("Plate"), entry_definition("Asm")]
    );
}

#[test]
fn a_purpose_named_like_a_structure_of_its_module_is_a_duplicate() {
    let source = "
structure def thin { param t : Length = 3mm }
purpose thin(subject : Structure) { constraint subject.t < 4mm }
";
    let output = accepted(Path::new("duplicate.ri"), source);
    assert!(
        output
            .diagnostics
            .iter()
            .any(|d| d.code == Some(DiagnosticCode::DuplicateDefinition)),
        "{:#?}",
        output.diagnostics
    );
    assert_eq!(
        output
            .definitions
            .get(&entry_definition("thin"))
            .map(|definition| &definition.form),
        Some(&DefinitionForm::Structure),
        "the first declaration is listed"
    );
}
