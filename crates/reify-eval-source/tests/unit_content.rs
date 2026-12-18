//! The content of a unit of source (docs/prds/instances-on-the-core.md
//! section 5.2): what a unit means, which holds no name of the definition
//! the unit belongs to, and holds the definition each constructor call
//! resolves to, seen through the second output's one entry, `compile_entry`.

use std::path::Path;

use reify_compiler::parse_with_stdlib;
use reify_core::{DefinitionName, ModulePath, Severity};
use reify_eval_source::{SourceOutput, UnitContent};

mod common;
#[path = "common/imports.rs"]
mod imports;
#[path = "common/modules.rs"]
mod modules;
use common::{accepted, entry_definition};
use imports::accepted_with_imports;
use modules::module_definition;

const CYLINDRICAL_BODY: &str = "    param diameter : Length = 8mm\n    \
     param length : Length = 40mm\n    \
     let wetted = self.(Cylindrical::lateral_area)()\n";

const OVERRIDE: &str = "    fn lateral_area(self) -> Scalar<Area> { pi * diameter * length / 2 }\n";

/// Three conformers of one trait: `A` and `B` with the same body, which
/// dispatches the trait's instance fn on the instance itself, and `C` with
/// that body and an override of the fn.
fn self_dispatching_conformers() -> String {
    format!(
        "trait Cylindrical {{\n    \
             param diameter : Length\n    \
             param length : Length\n    \
             fn lateral_area(self) -> Scalar<Area> {{ pi * diameter * length }}\n\
         }}\n\
         structure def A : Cylindrical {{\n{CYLINDRICAL_BODY}}}\n\
         structure def B : Cylindrical {{\n{CYLINDRICAL_BODY}}}\n\
         structure def C : Cylindrical {{\n{CYLINDRICAL_BODY}{OVERRIDE}}}\n"
    )
}

/// The program's second output, once the existing compile has accepted it.
fn lowered(source: &str) -> SourceOutput {
    let parsed = parse_with_stdlib(source, ModulePath::single("contents".to_string()));
    assert!(
        parsed.errors.is_empty(),
        "the program parses: {:#?}",
        parsed.errors
    );
    let existing = reify_compiler::compile_with_stdlib(&parsed);
    let errors: Vec<_> = existing
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the existing compile accepts the program: {errors:#?}\n{source}"
    );
    let output = accepted(Path::new("contents.ri"), source);
    assert_no_error(&output);
    output
}

/// Asserts that the second output reports no Error.
fn assert_no_error(output: &SourceOutput) {
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the second output accepts it: {errors:#?}"
    );
}

/// The content of the unit of the entry definition `definition`'s member
/// `member`.
fn member_content(output: &SourceOutput, definition: &str, member: &str) -> UnitContent {
    content_of(output, &entry_definition(definition), member)
}

/// The content of the unit of `definition`'s member `member`.
fn content_of(output: &SourceOutput, definition: &DefinitionName, member: &str) -> UnitContent {
    let listed = output
        .definitions
        .get(definition)
        .unwrap_or_else(|| panic!("`{definition:?}` is in the list"));
    let unit = listed
        .members
        .iter()
        .find(|m| m.name.as_ref().is_some_and(|n| n.as_str() == member))
        .and_then(|m| m.unit)
        .unwrap_or_else(|| panic!("`{definition:?}.{member}` has a unit"));
    listed.units.get(unit).content
}

#[test]
fn a_self_dispatched_trait_call_holds_no_definition_name() {
    let output = lowered(&self_dispatching_conformers());
    assert_eq!(
        member_content(&output, "A", "wetted"),
        member_content(&output, "B", "wetted"),
        "two conformers whose bodies are the same dispatch the same fn body on themselves"
    );
}

#[test]
fn a_self_dispatched_trait_call_holds_the_body_it_runs() {
    let output = lowered(&self_dispatching_conformers());
    assert_ne!(
        member_content(&output, "A", "wetted"),
        member_content(&output, "C", "wetted"),
        "a conformer that overrides the fn runs another body"
    );
}

/// Two conformers of one trait with the same body, which dispatches on the
/// instance itself a trait fn that takes a parameter besides `self` and whose
/// body is `fn_body`.
fn conformers_dispatching_with_a_parameter(fn_body: &str) -> String {
    let body = "    param d : Length = 1mm\n    let w = self.(Sc::scaled)(2mm)\n";
    format!(
        "trait Sc {{\n    \
             param d : Length\n    \
             fn scaled(self, k : Length) -> Length {fn_body}\n\
         }}\n\
         structure def A : Sc {{\n{body}}}\n\
         structure def B : Sc {{\n{body}}}\n"
    )
}

#[test]
fn a_self_dispatched_trait_call_with_a_parameter_holds_no_definition_name() {
    let output = lowered(&conformers_dispatching_with_a_parameter("{ k * 2 }"));
    assert_eq!(
        member_content(&output, "A", "w"),
        member_content(&output, "B", "w"),
        "the fn's own parameter is read by meaning, not in the conformer's symbol"
    );
}

#[test]
fn a_self_dispatched_trait_call_whose_body_has_a_let_holds_no_definition_name() {
    let output = lowered(&conformers_dispatching_with_a_parameter(
        "{ let twice = k * 2; twice }",
    ));
    assert_eq!(
        member_content(&output, "A", "w"),
        member_content(&output, "B", "w"),
        "the fn body's own let is read by meaning, not in the conformer's symbol"
    );
}

#[test]
fn a_functions_content_does_not_depend_on_which_unit_reached_it_first() {
    let conformer = "structure def A : Sc {\n    \
                         param d : Length = 1mm\n    \
                         let w = self.(Sc::scaled)(2mm)\n\
                     }\n";
    let caller = "structure def Asm {\n    \
                      sub a : A\n    \
                      let v = a.(Sc::scaled)(2mm)\n\
                  }\n";
    let program = |first: &str, second: &str| {
        format!(
            "trait Sc {{\n    \
                 param d : Length\n    \
                 fn scaled(self, k : Length) -> Length {{ k * 2 }}\n\
             }}\n\
             {first}{second}"
        )
    };
    let conformer_first = lowered(&program(conformer, caller));
    let caller_first = lowered(&program(caller, conformer));
    for (definition, member) in [("A", "w"), ("Asm", "v")] {
        assert_eq!(
            member_content(&conformer_first, definition, member),
            member_content(&caller_first, definition, member),
            "`{definition}.{member}` calls one per-conformer fn, dispatched on the \
             instance itself in `A.w` and on a sub in `Asm.v`: its content is the \
             same whichever of them the lowering reaches first"
        );
    }
}

const LIB: &str = "module lib\npub structure def Plate { param t : Length = 1mm }\n";
const LIB2: &str = "module lib2\npub structure def Plate { param t : Length = 2mm }\n";

/// The second output of `entry`, compiled beside both libraries, so only
/// what the entry imports differs between two of them, once it has accepted
/// the program with no Error.
fn beside_both_libraries(entry: &str) -> SourceOutput {
    let output = accepted_with_imports(entry, &[("lib.ri", LIB), ("lib2.ri", LIB2)]);
    assert_no_error(&output);
    output
}

/// Asserts that the unit `Root.p` of `entry`, which imports `lib`, has
/// another content once the entry imports `lib2` instead: the same text then
/// makes an instance of `lib2::Plate`, not `lib::Plate`.
fn assert_rebinding_the_import_changes_the_content(entry: &str) {
    let from_lib = beside_both_libraries(entry);
    let from_lib2 = beside_both_libraries(&entry.replacen("import lib", "import lib2", 1));
    assert_ne!(
        member_content(&from_lib, "Root", "p"),
        member_content(&from_lib2, "Root", "p"),
        "the same text makes an instance of `lib::Plate` in one and `lib2::Plate` in the \
         other:\n{entry}"
    );
}

/// Reproduces defect `followup:10651:s2-content-omits-resolved-definition`
/// at the content seam: a unit whose constructor's written name binds
/// another definition had the same content.
#[test]
fn a_constructors_content_holds_the_definition_it_resolves_to() {
    assert_rebinding_the_import_changes_the_content(
        "module main\nimport lib\nstructure def Root { let p = Plate().t }\n",
    );
}

#[test]
fn a_reached_functions_constructor_content_holds_the_definition_it_resolves_to() {
    assert_rebinding_the_import_changes_the_content(
        "module main\nimport lib\nfn mk() -> Length { Plate().t }\n\
         structure def Root { let p = mk() }\n",
    );
}

#[test]
fn twins_in_two_modules_constructing_one_imported_definition_keep_equal_contents() {
    let output = accepted_with_imports(
        "module main\nimport lib\nimport twin\nstructure def A { let p = Plate().t }\n",
        &[
            ("lib.ri", LIB),
            (
                "twin.ri",
                "module twin\nimport lib\npub structure def B { let p = Plate().t }\n",
            ),
        ],
    );
    assert_no_error(&output);
    assert_eq!(
        content_of(&output, &entry_definition("A"), "p"),
        content_of(&output, &module_definition("twin", "B"), "p"),
        "each module binds `Plate` to `lib::Plate`: the constructor adds the definition it \
         makes, not the module it is written in or the definition the unit belongs to"
    );
}

/// Two definitions with the same text, each reading its own meta block's
/// `project`: the reading unit's content names neither definition.
#[test]
fn a_meta_read_holds_no_definition_name() {
    let output = lowered(
        "structure def A {\n    meta { project = \"p\" }\n    let label = meta.project\n}\n\
         structure def B {\n    meta { project = \"p\" }\n    let label = meta.project\n}\n",
    );
    assert_eq!(
        member_content(&output, "A", "label"),
        member_content(&output, "B", "label"),
        "two definitions with the same text read the same meta string"
    );
}

/// A `let` a trait gives two conformers reads each conformer's meta block:
/// the inherited unit's content names neither conformer.
#[test]
fn an_inherited_meta_read_holds_no_definition_name() {
    let output = lowered(
        "trait Labelled { let label = meta.material }\n\
         structure def A : Labelled {\n    meta { material = \"steel\" }\n}\n\
         structure def B : Labelled {\n    meta { material = \"steel\" }\n}\n",
    );
    assert_eq!(
        member_content(&output, "A", "label"),
        member_content(&output, "B", "label"),
        "two conformers whose blocks give `material` the same string read the same string"
    );
}

/// A meta read's content holds the string its block gives the key, so two
/// blocks that give it another string make reading units of another content.
#[test]
fn a_meta_read_holds_the_value_it_reads() {
    let output = lowered(
        "structure def A {\n    meta { project = \"p\" }\n    let label = meta.project\n}\n\
         structure def C {\n    meta { project = \"q\" }\n    let label = meta.project\n}\n",
    );
    assert_ne!(
        member_content(&output, "A", "label"),
        member_content(&output, "C", "label"),
        "the blocks give `project` another string, so the reads compute another string"
    );
}

/// A generic definition's meta read, in two specialisations and in a
/// non-generic twin: a specialisation keeps its generic's name, so its
/// reading unit reads the generic's block, lowers, and names no definition.
#[test]
fn a_specialisations_meta_read_holds_no_definition_name() {
    let output = lowered(
        "trait Seal {}\n\
         structure def GasketSeal : Seal { param thickness : Real = 2.0 }\n\
         structure def GraphiteSeal : Seal { param thickness : Real = 1.0 }\n\
         structure def Bearing<S: Seal> {\n    meta { project = \"p\" }\n    let label = meta.project\n}\n\
         structure def Twin {\n    meta { project = \"p\" }\n    let label = meta.project\n}\n\
         structure def Top {\n    \
             sub gasket = Bearing<GasketSeal>()\n    \
             sub graphite = Bearing<GraphiteSeal>()\n    \
             sub twin = Twin()\n\
         }\n",
    );
    let twin = member_content(&output, "Twin", "label");
    for seal in ["GasketSeal", "GraphiteSeal"] {
        let specialisation =
            entry_definition("Bearing").with_type_arguments(vec![entry_definition(seal)]);
        assert_eq!(
            content_of(&output, &specialisation, "label"),
            twin,
            "`Bearing<{seal}>` reads its generic's block, the same string as its twin's"
        );
    }
}
