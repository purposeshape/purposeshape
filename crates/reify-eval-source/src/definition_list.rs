//! The definition list: every structure and occurrence definition of the
//! program, each with its member table, its units of source and the
//! definitions it uses, keyed by its qualified name.

use std::collections::{HashSet, VecDeque};

use reify_ast::{Annotation, Declaration, MemberDecl, TraitBoundRef, TypeParamDecl};
use reify_core::{DefinitionName, Diagnostic};

use crate::member_table::{self, DefinitionBody, LoweredTable, MemberTable};
use crate::module_context::{ModuleContext, ModuleSet};
use crate::refusal::SourceRefusal;
use crate::specialisation::Substitution;
use crate::specialisation_reports::report_unrepeated;
use crate::unit::Units;

/// One structure or occurrence definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub name: DefinitionName,
    pub members: MemberTable,
    /// The units its member table names by id.
    pub units: Units,
    /// The definitions it uses, each once, in the order first used. A
    /// constructor call counts only where it is written in a unit, so one in
    /// a member or an argument that has none is absent.
    pub uses: Vec<DefinitionName>,
    pub marks: Marks,
}

/// What a definition's declaration says of it beside its members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marks {
    /// Whether it is marked `@test`.
    pub test: bool,
    /// Whether some type parameter has no default, so it has no instance
    /// without type arguments.
    pub needs_type_arguments: bool,
}

impl Marks {
    fn of(annotations: &[Annotation], type_params: &[TypeParamDecl]) -> Self {
        Self {
            test: reify_ast::has_test_annotation(annotations),
            needs_type_arguments: type_params.iter().any(|param| param.default.is_none()),
        }
    }
}

/// The program's definitions: the entry module's, then the user modules',
/// each module's in source order; then the specialisations they reach, in
/// the order first reached; then the standard library's.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DefinitionList {
    definitions: Vec<Definition>,
}

impl DefinitionList {
    pub(crate) fn new(definitions: Vec<Definition>) -> Self {
        Self { definitions }
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Definition> {
        self.definitions.iter()
    }

    pub fn get(&self, name: &DefinitionName) -> Option<&Definition> {
        self.definitions.iter().find(|d| &d.name == name)
    }

    pub fn len(&self) -> usize {
        self.definitions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.definitions.is_empty()
    }
}

impl<'l> IntoIterator for &'l DefinitionList {
    type Item = &'l Definition;
    type IntoIter = std::slice::Iter<'l, Definition>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// What the lowering reads of a structure or occurrence definition: the two
/// are written alike and lowered alike.
struct DefinitionSource<'a> {
    name: &'a str,
    bounds: &'a [TraitBoundRef],
    members: &'a [MemberDecl],
    marks: Marks,
}

impl<'a> DefinitionSource<'a> {
    fn of(declaration: &'a Declaration) -> Option<Self> {
        match declaration {
            Declaration::Structure(def) => Some(Self {
                name: &def.name,
                bounds: &def.trait_bounds,
                members: &def.members,
                marks: Marks::of(&def.annotations, &def.type_params),
            }),
            Declaration::Occurrence(def) => Some(Self {
                name: &def.name,
                bounds: &def.trait_bounds,
                members: &def.members,
                marks: Marks::of(&def.annotations, &def.type_params),
            }),
            _ => None,
        }
    }
}

/// A definition as its module's lowering leaves it: its table, with units
/// compiled whose references are not yet typed.
pub(crate) struct LoweredDefinition {
    pub(crate) name: DefinitionName,
    pub(crate) table: LoweredTable,
    pub(crate) marks: Marks,
}

/// The definitions `module` declares, in source order; the traits they
/// conform to may be declared in any of `modules`.
pub(crate) fn lower_module<'p, 'm>(
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Vec<LoweredDefinition>, SourceRefusal> {
    module
        .parsed()
        .declarations
        .iter()
        .filter_map(DefinitionSource::of)
        .map(|source| {
            let name = module.own_definition(source.name);
            let Some(template) = module.own_template(source.name) else {
                return Err(SourceRefusal::TemplateMissing { definition: name });
            };
            let body = DefinitionBody {
                name: &name,
                bounds: source.bounds,
                members: source.members,
            };
            let table = member_table::lower_definition(
                &body,
                template,
                &Substitution::none(),
                module,
                modules,
                diagnostics,
            );
            Ok(LoweredDefinition {
                name,
                table,
                marks: source.marks,
            })
        })
        .collect()
}

/// Lower, after `lowered`, each specialisation its tables name, and each
/// one those name in turn, once, in the order first reached; one `listed`
/// already holds is not lowered again. It ends, since every type argument
/// is a definition with no type parameters, so the specialisations are
/// finitely many.
pub(crate) fn lower_specialisations<'p, 'm>(
    lowered: &mut Vec<LoweredDefinition>,
    listed: &[Definition],
    modules: &ModuleSet<'p, 'm>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), SourceRefusal> {
    let mut known: HashSet<DefinitionName> = lowered
        .iter()
        .map(|definition| definition.name.clone())
        .chain(listed.iter().map(|definition| definition.name.clone()))
        .collect();
    let mut queue: VecDeque<DefinitionName> = lowered
        .iter()
        .flat_map(|definition| definition.table.specialisations.iter().cloned())
        .collect();
    while let Some(name) = queue.pop_front() {
        if !known.insert(name.clone()) {
            continue;
        }
        let specialised = lower_specialisation(name, modules, diagnostics)?;
        queue.extend(specialised.table.specialisations.iter().cloned());
        lowered.push(specialised);
    }
    Ok(())
}

/// The specialisation `name`: its generic's body, lowered over the generic's
/// template with the type arguments substituted.
fn lower_specialisation<'p, 'm>(
    name: DefinitionName,
    modules: &ModuleSet<'p, 'm>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<LoweredDefinition, SourceRefusal> {
    let written = name.name().as_str();
    let module = modules.module(name.module()).unwrap_or_else(|| {
        panic!("the generic `{written}` is declared in a module of the program")
    });
    let source = module
        .parsed()
        .declarations
        .iter()
        .filter_map(DefinitionSource::of)
        .find(|source| source.name == written)
        .unwrap_or_else(|| panic!("the generic `{written}` is declared in its module"));
    let Some(generic) = module.own_template(written) else {
        return Err(SourceRefusal::TemplateMissing { definition: name });
    };
    let substitution = Substitution::of(&name, generic, modules);
    let template = substitution.template(generic);
    let body = DefinitionBody {
        name: &name,
        bounds: source.bounds,
        members: source.members,
    };
    let mut found = Vec::new();
    let table = member_table::lower_definition(
        &body,
        &template,
        &substitution,
        module,
        modules,
        &mut found,
    );
    report_unrepeated(diagnostics, found);
    Ok(LoweredDefinition {
        marks: Marks {
            needs_type_arguments: false,
            ..source.marks
        },
        name,
        table,
    })
}
