//! A purpose's declaration, lowered as a definition of the list (PRD 5.2):
//! its parameters classified, and its table. The table holds a `param` for
//! each value parameter, then the body, lowered as a definition's own
//! members are, in a scope whose own cells are the value parameters and the
//! body's `let`s, and in which a subject's name is the place an application
//! binds it to. A purpose is compiled once, whatever it is applied to.

use std::collections::{BTreeMap, HashMap, HashSet};

use reify_ast::{LetDecl, MemberDecl, PurposeDef};
use reify_compiler::SourceUnitNames;
use reify_core::{DefinitionName, Diagnostic, PathName, Type};

use crate::definition_scope::DefinitionNames;
use crate::group::held_branches;
use crate::inherited_members::trait_cell_types;
use crate::local_scope::LocalScope;
use crate::member_table::{self, LoweredTable, PurposeBody};
use crate::module_context::{ModuleContext, ModuleSet};
use crate::purpose_parameters::{self, Classified, PurposeParameters, SubjectType};
use crate::written_auto::is_auto;

/// A purpose as its declaration's lowering leaves it.
pub(crate) struct LoweredPurpose {
    pub(crate) name: DefinitionName,
    pub(crate) parameters: PurposeParameters,
    pub(crate) table: LoweredTable,
}

/// The purpose `purpose`, declared in `module`, lowered; the traits its
/// subjects are typed by may be declared in any of `modules`.
pub(crate) fn lower<'p, 'm>(
    purpose: &PurposeDef,
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
    diagnostics: &mut Vec<Diagnostic>,
) -> LoweredPurpose {
    let name = module.own_definition(&purpose.name);
    let type_params: HashSet<String> = purpose
        .type_params
        .iter()
        .map(|param| param.name.clone())
        .collect();
    let classified = purpose_parameters::classified(
        &purpose.name,
        &purpose.params,
        &type_params,
        module,
        modules,
        diagnostics,
    );
    let subjects = SubjectNames::of(&classified, module, modules);
    let parameters = PurposeParameters::of(&classified);
    let cells = own_cells(purpose, &parameters.values, &type_params, &subjects, module);
    let names = DefinitionNames::purpose(&purpose.name, &cells, &subjects.traits, module);
    let body = PurposeBody {
        name: &name,
        members: &purpose.members,
        values: &parameters.values,
        subjects: &subjects.written,
        subject_definitions: &subjects.definitions,
    };
    let table = member_table::lower_purpose(&body, &names, module, modules, diagnostics);
    LoweredPurpose {
        name,
        parameters,
        table,
    }
}

/// How a purpose's units read its subjects.
struct SubjectNames {
    /// Each subject's name, to the kind it is written with.
    written: BTreeMap<String, String>,
    /// Each subject's definition, for a subject a definition types.
    definitions: BTreeMap<String, DefinitionName>,
    /// For each trait a subject is typed by, as written, the types of the
    /// cells it declares.
    traits: Vec<(String, HashMap<String, Type>)>,
}

impl SubjectNames {
    fn of<'p, 'm>(
        classified: &[Classified<'_>],
        module: &'p ModuleContext<'m>,
        modules: &ModuleSet<'p, 'm>,
    ) -> Self {
        let mut names = Self {
            written: BTreeMap::new(),
            definitions: BTreeMap::new(),
            traits: Vec::new(),
        };
        for parameter in classified {
            let Classified::Subject(subject, kind) = parameter else {
                continue;
            };
            let name = subject.name.as_str().to_string();
            names.written.insert(name.clone(), kind.to_string());
            match &subject.declared {
                SubjectType::Definition(definition) => {
                    names.definitions.insert(name, definition.clone());
                }
                SubjectType::Trait(_) => {
                    let cells = modules
                        .trait_named(module, kind)
                        .map(|found| trait_cell_types(found.compiled))
                        .unwrap_or_default();
                    names.traits.push((kind.to_string(), cells));
                }
                SubjectType::Any => {}
            }
        }
        names
    }
}

/// The cells a unit of `purpose` reads as its own, each with its type: its
/// value parameters, then each `let` its body writes, at any depth, in the
/// order written. A typed `let` has the type written; one with no type has
/// the type of its value, compiled over the cells before it, as the existing
/// compile types a purpose's `let`. A defect found there is reported when
/// the `let`'s member is lowered, not here. One scope serves every `let`:
/// each is registered in it once typed.
fn own_cells(
    purpose: &PurposeDef,
    values: &[(PathName, Type)],
    type_params: &HashSet<String>,
    subjects: &SubjectNames,
    module: &ModuleContext<'_>,
) -> Vec<(String, Type)> {
    let value_cells: Vec<(String, Type)> = values
        .iter()
        .map(|(name, ty)| (name.as_str().to_string(), ty.clone()))
        .collect();
    let names = DefinitionNames::purpose(&purpose.name, &value_cells, &subjects.traits, module);
    let mut scope = names.scope();
    let mut cells = value_cells.clone();
    let mut lets = Vec::new();
    written_lets(&purpose.members, &mut lets);
    for binding in lets {
        let ty = match &binding.type_expr {
            Some(written) => module
                .written_types()
                .resolve(written, type_params)
                .unwrap_or(Type::Error),
            None if is_auto(&binding.value) => Type::Error,
            None => {
                let local = LocalScope {
                    scope: &scope,
                    names: SourceUnitNames::Purpose {
                        subjects: &subjects.written,
                    },
                    element: None,
                    text: module,
                };
                local
                    .compile(&binding.value, None, &mut Vec::new())
                    .expr
                    .result_type
            }
        };
        scope.register(&binding.name, ty.clone());
        cells.push((binding.name.clone(), ty));
    }
    cells
}

/// Each `let` of `members`, those in their groups' branches included, in the
/// order written.
fn written_lets<'d>(members: &'d [MemberDecl], into: &mut Vec<&'d LetDecl>) {
    for member in members {
        if let MemberDecl::Let(binding) = member {
            into.push(binding);
        }
        for branch in held_branches(member) {
            written_lets(branch, into);
        }
    }
}
