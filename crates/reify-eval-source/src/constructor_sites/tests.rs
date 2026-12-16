//! What a unit says about making: its constructor sites, the definition
//! each names by path text in the unit's tree, and the functions it reaches.

use std::path::Path;

use reify_core::{ChainLink, DefinitionName, InstancePath, ModuleName, PathName, Severity};
use reify_ir::{CompiledExpr, CompiledExprKind};

use crate::{Definition, SourceOutput, Unit, compile_entry};

fn name(text: &str) -> PathName {
    PathName::new(text).expect("an identifier")
}

fn entry(text: &str) -> DefinitionName {
    DefinitionName::new(None, name(text))
}

fn in_module(module: &str, text: &str) -> DefinitionName {
    let module = ModuleName::new(module.split('.').map(name).collect()).expect("a module name");
    DefinitionName::new(Some(module), name(text))
}

fn text_of(definition: &DefinitionName) -> String {
    InstancePath::new(definition.clone()).to_string()
}

fn accepted(path: &Path, source: &str) -> SourceOutput {
    let output = compile_entry(path, source)
        .unwrap_or_else(|refusal| panic!("the source was refused: {refusal:?}\n{source}"));
    let errors: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the source has errors: {errors:#?}\n{source}"
    );
    output
}

fn definition<'o>(output: &'o SourceOutput, name: &DefinitionName) -> &'o Definition {
    output
        .definitions
        .get(name)
        .unwrap_or_else(|| panic!("{name:?} is defined"))
}

/// The unit of the member `member` of `definition`.
fn unit_of<'d>(definition: &'d Definition, member: &str) -> &'d Unit {
    let member = definition
        .members
        .iter()
        .find(|m| m.name.as_ref().is_some_and(|n| n.as_str() == member))
        .unwrap_or_else(|| panic!("{member} is a member"));
    definition
        .units
        .get(member.unit.expect("the member has a unit"))
}

/// The type name of every constructor node of `tree`, lambda bodies
/// included, in pre-order.
fn constructed_names(tree: &CompiledExpr) -> Vec<String> {
    let mut names = Vec::new();
    tree.walk(&mut |node| {
        if let CompiledExprKind::StructureInstanceCtor { type_name, .. } = &node.kind {
            names.push(type_name.clone());
        }
    });
    names
}

const ONE_MODULE: &str = "structure def Plate { param t : Length }\n\
     fn mk(t : Length) -> Plate { Plate(t: t) }\n\
     structure def Top {\n    \
         param u : Length\n    \
         let c = Plate(t: 1mm)\n    \
         let d = mk(u)\n    \
         let y = u * 2\n\
     }\n\
     structure def Twin {\n    \
         param u : Length\n    \
         let c = Plate(t: 1mm)\n\
     }\n";

#[test]
fn a_constructor_is_one_site_naming_its_definition_by_path_text() {
    let output = accepted(Path::new("sites.ri"), ONE_MODULE);
    let top = definition(&output, &entry("Top"));
    let unit = unit_of(top, "c");
    let sites: Vec<_> = unit.sites.iter().collect();
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].place, Vec::<usize>::new());
    assert_eq!(sites[0].definition, entry("Plate"));
    let parameters: Vec<&str> = sites[0]
        .arguments
        .iter()
        .map(|argument| argument.parameter.as_str())
        .collect();
    assert_eq!(parameters, vec!["t"]);
    assert_eq!(
        constructed_names(&unit.tree),
        vec![text_of(&entry("Plate"))]
    );
}

#[test]
fn a_unit_with_no_constructor_and_no_call_has_no_site_and_reaches_no_function() {
    let output = accepted(Path::new("sites.ri"), ONE_MODULE);
    let unit = unit_of(definition(&output, &entry("Top")), "y");
    assert_eq!(unit.sites.iter().count(), 0);
    assert!(unit.functions.is_empty());
}

#[test]
fn the_rewrite_leaves_equal_texts_equal_in_content() {
    let output = accepted(Path::new("sites.ri"), ONE_MODULE);
    let top = unit_of(definition(&output, &entry("Top")), "c");
    let twin = unit_of(definition(&output, &entry("Twin")), "c");
    assert_eq!(top.content, twin.content);
}

#[test]
fn a_reached_function_names_its_definitions_as_its_own_module_binds_them() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let main_source = "module main\nimport lib\n\
         structure def Plate { param w : Length }\n\
         structure def Top {\n    \
             param u : Length\n    \
             let d = mk(u)\n\
         }\n";
    std::fs::write(dir.path().join("main.ri"), main_source).expect("main.ri written");
    std::fs::write(
        dir.path().join("lib.ri"),
        "module lib\npub structure def Plate { param t : Length }\n\
         pub fn mk(t : Length) -> Plate { Plate(t: t) }\n",
    )
    .expect("lib.ri written");
    let output = accepted(&dir.path().join("main.ri"), main_source);
    let unit = unit_of(definition(&output, &entry("Top")), "d");
    assert_eq!(
        unit.sites.iter().count(),
        0,
        "`mk(u)` constructs nothing itself"
    );
    let names: Vec<&str> = unit.functions.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, vec!["mk"]);
    let mk = &unit.functions[0];
    assert_eq!(
        constructed_names(&mk.body.result_expr),
        vec![text_of(&in_module("lib", "Plate"))],
        "resolved in `lib`, where `Plate` is lib's, not main's"
    );
}

#[test]
fn a_site_is_chained_by_its_number_and_a_call_in_a_lambda_or_a_quantifiers_predicate_has_none() {
    let source = "structure def Plate { param t : Length }\n\
         fn f(x : Length) -> Length { x * 2 }\n\
         structure def Top {\n    \
             let e = f(1mm) + Plate(t: 1mm).t\n    \
             let g = generate(2, |k : Int| Plate(t: k * 1mm))\n    \
             let q = forall i in [1, 2]: Plate(t: i * 1mm).t > 0mm\n\
         }\n";
    let output = accepted(Path::new("sites.ri"), source);
    let top = definition(&output, &entry("Top"));
    let chains = |member: &str| -> Vec<Option<Vec<ChainLink>>> {
        unit_of(top, member)
            .sites
            .iter()
            .map(|site| site.chain.as_ref().map(|chain| chain.links().to_vec()))
            .collect()
    };
    assert_eq!(
        chains("e"),
        [Some(vec![ChainLink::Number(1)])],
        "`f(1mm)` is site 0"
    );
    assert_eq!(
        chains("g"),
        [None],
        "a lambda body is numbered when applied"
    );
    assert_eq!(
        chains("q"),
        [None],
        "a call in a quantifier's predicate is made at the element's index"
    );
}
