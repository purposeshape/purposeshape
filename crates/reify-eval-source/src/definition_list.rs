//! The definition list: every structure and occurrence definition and every
//! purpose of the program, each with its member table, its units of source
//! and the definitions it uses, keyed by its qualified name.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet, VecDeque};

use reify_ast::{Annotation, Declaration, MemberDecl, PurposeDef, TraitBoundRef, TypeParamDecl};
use reify_compiler::derived_sub_refusals;
use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, InstancePath, SourceSpan,
};

use crate::argument_texts::ArgumentTexts;
use crate::auto_placement;
use crate::decided_below::ConstraintReads;
use crate::free_auto_value;
use crate::function_errors;
use crate::member_table::{self, DefinitionBody, LoweredTable, MemberTable};
use crate::module_context::{ModuleContext, ModuleSet};
use crate::precision::PrecisionLength;
use crate::purpose_body;
use crate::purpose_definition;
use crate::purpose_parameters::PurposeParameters;
use crate::refusal::SourceRefusal;
use crate::specialisation::Substitution;
use crate::specialisation_reports::report_unrepeated;
use crate::tradeoff_objective;
use crate::unit::Units;

/// One structure or occurrence definition, or one purpose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub name: DefinitionName,
    pub form: DefinitionForm,
    pub members: MemberTable,
    /// The units its member table names by id.
    pub units: Units,
    /// The source text of each argument it writes, by the unit of the
    /// argument's expression.
    pub argument_texts: ArgumentTexts,
    /// Each constraint it writes that reads an unknown decided below it, with
    /// the line that would claim each. A line is source text, so this is kept
    /// beside the table, as the argument texts are, and no result is keyed by
    /// it: an edit of spelling changes it alone (contract 3.1).
    pub constraint_reads: Vec<ConstraintReads>,
    /// The definitions it uses, each once, in the order first used. A
    /// constructor call counts only where it is written in a unit, so one in
    /// a member or an argument that has none is absent. Empty for a purpose,
    /// whose body is not walked (PRD D13 item 9).
    pub uses: Vec<DefinitionName>,
    pub marks: Marks,
    /// The tolerance class its own body's `#precision` writes, for a
    /// specialisation its generic's (docs/prds/geometry-on-the-core.md D9).
    pub own_precision: Option<PrecisionLength>,
    /// The tolerance class its module's `#precision` writes.
    pub module_precision: Option<PrecisionLength>,
}

/// What a definition is declared as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefinitionForm {
    /// A structure or occurrence definition: the two are written alike and
    /// lowered alike.
    Structure,
    /// A purpose, with its parameters. Its table holds its value parameters
    /// and its body; its subjects are places, not members.
    Purpose(PurposeParameters),
}

/// What a definition's declaration says of it beside its members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marks {
    /// Whether it is marked `@test`.
    pub test: bool,
    /// Whether some type parameter has no default, so it has no instance
    /// without type arguments.
    pub needs_type_arguments: bool,
    /// Whether it is written `pub`, so that a module that imports its own
    /// may write an instance of it.
    pub public: bool,
}

impl Marks {
    fn of(annotations: &[Annotation], type_params: &[TypeParamDecl], public: bool) -> Self {
        Self {
            test: reify_ast::has_test_annotation(annotations),
            needs_type_arguments: type_params.iter().any(|param| param.default.is_none()),
            public,
        }
    }
}

/// The program's definitions, each once, by its qualified name: the entry
/// module's, then the user modules', each module's in source order; then the
/// specialisations they reach, in the order first reached; then the standard
/// library's.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DefinitionList {
    definitions: Vec<Definition>,
}

impl DefinitionList {
    /// Panics if `definitions` names a definition twice: `lower_module`
    /// reports a repeated name instead of listing it.
    pub(crate) fn new(definitions: Vec<Definition>) -> Self {
        if let Some(repeat) = first_repeat(&definitions) {
            panic!(
                "`{}` is listed twice: a definition list names each definition once, by its \
                 qualified name, and lower_module reports a repeat instead of listing it",
                InstancePath::new(repeat.clone())
            );
        }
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

fn first_repeat(definitions: &[Definition]) -> Option<&DefinitionName> {
    let mut listed = HashSet::new();
    definitions
        .iter()
        .map(|definition| &definition.name)
        .find(|name| !listed.insert(*name))
}

impl<'l> IntoIterator for &'l DefinitionList {
    type Item = &'l Definition;
    type IntoIter = std::slice::Iter<'l, Definition>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// A declaration the list holds a definition for.
enum Declared<'a> {
    Definition(DefinitionSource<'a>),
    Purpose(&'a PurposeDef),
}

impl<'a> Declared<'a> {
    fn of(declaration: &'a Declaration) -> Option<Self> {
        match declaration {
            Declaration::Purpose(purpose) => Some(Self::Purpose(purpose)),
            _ => DefinitionSource::of(declaration).map(Self::Definition),
        }
    }

    fn name(&self) -> &'a str {
        match self {
            Self::Definition(source) => source.name,
            Self::Purpose(purpose) => &purpose.name,
        }
    }

    fn span(&self) -> SourceSpan {
        match self {
            Self::Definition(source) => source.span,
            Self::Purpose(purpose) => purpose.span,
        }
    }
}

/// What the lowering reads of a structure or occurrence definition: the two
/// are written alike and lowered alike.
struct DefinitionSource<'a> {
    name: &'a str,
    span: SourceSpan,
    bounds: &'a [TraitBoundRef],
    members: &'a [MemberDecl],
    marks: Marks,
}

impl<'a> DefinitionSource<'a> {
    fn of(declaration: &'a Declaration) -> Option<Self> {
        match declaration {
            Declaration::Structure(def) => Some(Self {
                name: &def.name,
                span: def.span,
                bounds: &def.trait_bounds,
                members: &def.members,
                marks: Marks::of(&def.annotations, &def.type_params, def.is_pub),
            }),
            Declaration::Occurrence(def) => Some(Self {
                name: &def.name,
                span: def.span,
                bounds: &def.trait_bounds,
                members: &def.members,
                marks: Marks::of(&def.annotations, &def.type_params, def.is_pub),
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
    pub(crate) form: DefinitionForm,
    pub(crate) own_precision: Option<PrecisionLength>,
    pub(crate) module_precision: Option<PrecisionLength>,
}

/// The definitions and purposes `module` declares, in source order, the
/// first of each name only; the traits they conform to may be declared in
/// any of `modules`. What [`whole_module_rejections`] finds is reported
/// first.
pub(crate) fn lower_module<'p, 'm>(
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Vec<LoweredDefinition>, SourceRefusal> {
    diagnostics.extend(whole_module_rejections(module, modules));
    first_declarations(module, diagnostics)
        .into_iter()
        .map(|declared| {
            let source = match declared {
                Declared::Purpose(purpose) => {
                    let lowered = purpose_definition::lower(purpose, module, modules, diagnostics);
                    return Ok(LoweredDefinition {
                        name: lowered.name,
                        table: lowered.table,
                        marks: Marks::of(&purpose.annotations, &purpose.type_params, purpose.is_pub),
                        form: DefinitionForm::Purpose(lowered.parameters),
                        own_precision: module.own_precision(&purpose.name),
                        module_precision: module.precision(),
                    });
                }
                Declared::Definition(source) => source,
            };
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
                form: DefinitionForm::Structure,
                own_precision: module.own_precision(source.name),
                module_precision: module.precision(),
            })
        })
        .collect()
}

/// The errors of `module` that no one definition's lowering finds: each
/// `auto` it writes where evaluation may skip or repeat it, each `auto(free)`
/// it writes for a value, each objective of `cost_robustness_tradeoff` it
/// writes, each derived sub it writes, which no table lowers, and each error
/// the existing compile raised in the text of a function the module writes or
/// of a trait's default it gives to a structure, where it can be told from an
/// error of another file's text (`function_errors`). A repeat is dropped among
/// this module's own only: a span names no file, so an error of another
/// module may have the same one.
fn whole_module_rejections<'p, 'm>(
    module: &'p ModuleContext<'m>,
    modules: &ModuleSet<'p, 'm>,
) -> Vec<Diagnostic> {
    let declarations = &module.parsed().declarations;
    let mut found = auto_placement::rejections(declarations);
    found.extend(free_auto_value::rejections(declarations));
    found.extend(tradeoff_objective::rejections(declarations));
    found.extend(derived_sub_refusals(module.parsed()));
    found.extend(purpose_body::trait_rejections(declarations));
    report_unrepeated(&mut found, function_errors::raised(module, modules));
    found.extend(function_errors::raised_in_given_defaults(module, modules));
    found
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
    let substitution = Substitution::of(&name, generic, module);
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
    let own_precision = module.own_precision(written);
    Ok(LoweredDefinition {
        marks: Marks {
            needs_type_arguments: false,
            ..source.marks
        },
        name,
        table,
        form: DefinitionForm::Structure,
        own_precision,
        module_precision: module.precision(),
    })
}

/// The structure and occurrence definitions and the purposes `module`
/// declares, in source order, keeping the first of each name: the three
/// share the module's name space. Each later one is reported and left out,
/// so it is never lowered against the first's template, the only one the
/// existing compile keeps for the name.
fn first_declarations<'m>(
    module: &ModuleContext<'m>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Declared<'m>> {
    let mut first_spans: HashMap<&str, SourceSpan> = HashMap::new();
    let mut first = Vec::new();
    for declared in module.parsed().declarations.iter().filter_map(Declared::of) {
        match first_spans.entry(declared.name()) {
            Entry::Occupied(earlier) => {
                diagnostics.push(defined_again(
                    declared.name(),
                    declared.span(),
                    *earlier.get(),
                ));
            }
            Entry::Vacant(slot) => {
                slot.insert(declared.span());
                first.push(declared);
            }
        }
    }
    first
}

fn defined_again(name: &str, repeat: SourceSpan, first: SourceSpan) -> Diagnostic {
    Diagnostic::error(format!("`{name}` is defined more than once in this module"))
        .with_code(DiagnosticCode::DuplicateDefinition)
        .with_label(DiagnosticLabel::new(repeat, "defined again here"))
        .with_label(DiagnosticLabel::new(first, "first defined here"))
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;

    use super::*;

    fn definition(name: &str) -> Definition {
        Definition {
            name: DefinitionName::new(None, PathName::new(name).expect("an identifier")),
            form: DefinitionForm::Structure,
            members: MemberTable::default(),
            units: Units::default(),
            argument_texts: ArgumentTexts::default(),
            constraint_reads: Vec::new(),
            uses: Vec::new(),
            marks: Marks {
                test: false,
                needs_type_arguments: false,
                public: false,
            },
            own_precision: None,
            module_precision: None,
        }
    }

    #[test]
    #[should_panic(expected = "`A`")]
    fn a_list_naming_a_definition_twice_is_never_built() {
        DefinitionList::new(vec![definition("A"), definition("A")]);
    }

    #[test]
    fn a_list_naming_each_definition_once_is_built() {
        let list = DefinitionList::new(vec![definition("A"), definition("B")]);
        assert_eq!(list.len(), 2);
    }
}
