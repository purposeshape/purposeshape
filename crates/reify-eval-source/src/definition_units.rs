//! The second pass of the lowering. Once every definition's table of the
//! program exists, each definition's compiled units are finished into its
//! units of source: their references typed against the tables, and their
//! content computed; rule E's checks of a name declared more than once,
//! which compare guards by content, run on them ([`crate::repeated_names`]);
//! each argument its subs and keyed entries write is checked to name a
//! parameter of its definition, read from that definition's table
//! ([`crate::argument_names`]), and each written by path to resolve hop by
//! hop through the tables ([`crate::path_arguments`]); and what it uses is
//! recorded. Then the
//! constructor `auto`s with an anchor are recorded ([`auto_anchors`]), what
//! each table's constraints can read ([`can_read`]), and what each of its
//! sources can affect ([`can_affect`]).

use std::collections::HashMap;

use reify_core::{DefinitionName, Diagnostic, ModuleName, Type};

use crate::argument_names::ArgumentNames;
use crate::auto_anchors;
use crate::can_affect;
use crate::can_read;
use crate::constructor_sites::ConstructorSites;
use crate::claim_lines;
use crate::decided_below::ConstraintReads;
use crate::definition_list::{Definition, DefinitionForm, LoweredDefinition};
use crate::direct_reads::DirectReads;
use crate::hop_declarations;
use crate::inert_objective;
use crate::member_kind::MemberKind;
use crate::member_table::{DeclaredType, LoweredTable, Member, MemberTable, Visibility};
use crate::module_context::{ModuleContext, ModuleSet};
use crate::objective_reports::{self, Reports};
use crate::path_arguments::PathArguments;
use crate::reached_functions::{self, ReachedFunctions};
use crate::reference_table::{self, ForbiddenReads, MemberView, Roots, Standing, Tables};
use crate::repeated_assignments::RepeatedAssignments;
use crate::repeated_names::RepeatedNames;
use crate::search_units;
use crate::specialisation_reports::report_unrepeated;
use crate::structure_names::StructureNames;
use crate::subject_reads::{self, SubjectCheck};
use crate::unit::{self, PendingUnit, Reader, Unit, Units};
use crate::unit_content::{self, FunctionContents};
use crate::unseen_instances::UnseenInstances;
use crate::uses;
use crate::value_member_reads::{self, WalkedFunctions};
use crate::written_subs::WrittenSubs;

/// The definitions `lowered`, each with its units finished and its uses
/// recorded. The steps of a reference may reach a definition of `stdlib`, the
/// standard library's finished part; every definition's module is one of
/// `modules`. A defect found typing a unit's references goes to
/// `diagnostics`; one a specialisation's units repeat is dropped
/// (`specialisation_reports`). A read of a private `let` in the body of a
/// function some unit reaches goes there once (`value_member_reads`). The
/// second output's own warnings go to `warnings`, each site once
/// ([`crate::repeated_assignments`], [`crate::objective_reports`]).
pub(crate) fn finish<'p, 'm>(
    lowered: Vec<LoweredDefinition>,
    stdlib: &[Definition],
    modules: &ModuleSet<'p, 'm>,
    diagnostics: &mut Vec<Diagnostic>,
    warnings: &mut Vec<Diagnostic>,
) -> Vec<Definition> {
    let mut tables = Vec::with_capacity(lowered.len());
    let mut pending = Vec::with_capacity(lowered.len());
    let mut texts = Vec::with_capacity(lowered.len());
    let mut subs: Vec<WrittenSubs> = Vec::with_capacity(lowered.len());
    let mut unseen = UnseenInstances::default();
    let mut used = Vec::with_capacity(lowered.len());
    let mut precisions = Vec::with_capacity(lowered.len());
    let names = StructureNames::new(
        lowered
            .iter()
            .map(|definition| &definition.name)
            .chain(stdlib.iter().map(|definition| &definition.name)),
    );
    let mut subject_checks: Vec<SubjectCheck> = Vec::new();
    for LoweredDefinition {
        name,
        table,
        marks,
        form,
        own_precision,
        module_precision,
    } in lowered
    {
        precisions.push((own_precision, module_precision));
        let LoweredTable {
            members,
            pending: units,
            argument_texts,
            type_arguments,
            sub_edges: _,
            specialisations: _,
            subject_checks: checks,
            repeated_names,
            argument_names,
            path_arguments,
            repeated_assignments,
            written_subs,
            unseen_instances,
        } = table;
        subject_checks.extend(checks);
        used.push(uses::uses(
            &name,
            &form,
            &members,
            &type_arguments,
            &units,
            modules,
            &names,
        ));
        let specialised = !name.type_arguments().is_empty();
        tables.push((name, form, marks, members));
        texts.push(argument_texts);
        subs.push(written_subs);
        unseen.extend(unseen_instances);
        pending.push((
            specialised,
            units,
            TableChecks {
                repeated_names,
                argument_names,
                path_arguments,
                repeated_assignments,
            },
        ));
    }
    let index = Index::new(
        tables
            .iter()
            .map(|(name, _, _, members)| (name, members))
            .chain(stdlib.iter().map(|d| (&d.name, &d.members))),
        modules,
        &names,
    );
    let mut functions = FunctionContents::default();
    let mut reached = ReachedFunctions::default();
    let mut walked_functions = WalkedFunctions::default();
    let units: Vec<Units> = pending
        .into_iter()
        .zip(&tables)
        .map(|((specialised, units, checks), (_, form, _, _))| {
            if specialised {
                let mut found = Vec::new();
                let units = finished_units(
                    units,
                    form,
                    &index,
                    &mut functions,
                    &mut reached,
                    &mut walked_functions,
                    &mut found,
                );
                checks.check(&units, &index, &mut found, warnings);
                report_unrepeated(diagnostics, found);
                units
            } else {
                let units = finished_units(
                    units,
                    form,
                    &index,
                    &mut functions,
                    &mut reached,
                    &mut walked_functions,
                    diagnostics,
                );
                checks.check(&units, &index, diagnostics, warnings);
                units
            }
        })
        .collect();
    diagnostics.extend(walked_functions.into_reports());
    let units_by_name: HashMap<&DefinitionName, &Units> = tables
        .iter()
        .map(|(name, _, _, _)| name)
        .zip(&units)
        .chain(stdlib.iter().map(|d| (&d.name, &d.units)))
        .collect();
    subject_reads::check(
        &subject_checks,
        |purpose| units_by_name.get(purpose).copied(),
        &index,
        diagnostics,
    );
    drop(units_by_name);
    let mut definitions: Vec<Definition> = tables
        .into_iter()
        .zip(units.into_iter().zip(texts))
        .zip(used)
        .zip(precisions)
        .map(
            |(
                (((name, form, marks, members), (units, argument_texts)), uses),
                (own_precision, module_precision),
            )| Definition {
                name,
                form,
                members,
                units,
                argument_texts,
                constraint_reads: Vec::new(),
                uses,
                marks,
                own_precision,
                module_precision,
            },
        )
        .collect();
    let anchored = auto_anchors::record(&mut definitions);
    can_read::record(&mut definitions, &anchored, stdlib);
    can_affect::record(&mut definitions, stdlib);
    search_units::record(&mut definitions, stdlib);
    let constraint_reads = reads_below(&definitions, stdlib, &subs, &unseen, diagnostics, warnings);
    for (definition, reads) in definitions.iter_mut().zip(constraint_reads) {
        definition.constraint_reads = reads;
    }
    definitions
}

/// Reports the objectives each of `definitions` writes that reach below
/// ([`objective_reports`]) or read no unknown ([`inert_objective`]), its subs
/// written as `subs` holds them in the same order; `unseen` are the instances
/// their text may make that no table lists. An inherited objective is a line
/// of each conforming definition, and a generic's of each specialisation:
/// each is reported once.
/// Answers, per definition, its constraints that reach below, which raise
/// nothing here: a report of one names what it reads
/// ([`claim_lines::of_constraints`]).
fn reads_below(
    definitions: &[Definition],
    stdlib: &[Definition],
    subs: &[WrittenSubs],
    unseen: &UnseenInstances,
    diagnostics: &mut Vec<Diagnostic>,
    warnings: &mut Vec<Diagnostic>,
) -> Vec<Vec<ConstraintReads>> {
    let reads = DirectReads::new(definitions, stdlib);
    let mut found = Reports::default();
    for (definition, subs) in definitions.iter().zip(subs) {
        let reports = objective_reports::reports(definition, subs, &reads);
        found.errors.extend(reports.errors);
        found.warnings.extend(reports.warnings);
    }
    let inert = inert_objective::reports(definitions, unseen, &reads);
    found.errors.extend(inert);
    report_unrepeated(diagnostics, found.errors);
    report_unrepeated(warnings, found.warnings);
    let subs = definitions.iter().zip(subs);
    subs.map(|(definition, subs)| claim_lines::of_constraints(definition, subs, &reads))
        .collect()
}

/// The checks of one definition's table that need every table of the
/// program, so run once its units are finished.
struct TableChecks {
    /// Rule E's checks of a name declared more than once.
    repeated_names: RepeatedNames,
    /// The arguments its subs and keyed entries write.
    argument_names: ArgumentNames,
    /// The arguments its subs and keyed entries write by path.
    path_arguments: PathArguments,
    /// The assignments its subs' and keyed entries' braces repeat.
    repeated_assignments: RepeatedAssignments,
}

impl TableChecks {
    /// Each check run on the table's finished `units`, a definition's table
    /// read through `index`, its reports appended to `diagnostics`. A sub
    /// declared in a trait is lowered once in each conforming definition's
    /// table, so an argument's or a path's report at a site already reported
    /// is dropped (`specialisation_reports`), and so is a repeated
    /// assignment's warning, which goes to `warnings`.
    fn check(
        self,
        units: &Units,
        index: &Index<'_, '_, '_>,
        diagnostics: &mut Vec<Diagnostic>,
        warnings: &mut Vec<Diagnostic>,
    ) {
        self.repeated_names.check(units, diagnostics);
        let mut found = Vec::new();
        self.argument_names.check(
            |definition, name| {
                index
                    .tables
                    .get(definition)
                    .map(|(table, _)| table.declares_parameter(name))
            },
            &mut found,
        );
        self.path_arguments.check(
            |definition, name| {
                index
                    .tables
                    .get(definition)
                    .map(|(table, _)| hop_declarations::declared(table, name))
            },
            &mut found,
        );
        report_unrepeated(diagnostics, found);
        self.repeated_assignments.report(warnings);
    }
}

/// `pending`, the units of a definition declared as `form`, finished.
fn finished_units<'m>(
    pending: Vec<PendingUnit>,
    form: &DefinitionForm,
    index: &Index<'_, '_, 'm>,
    functions: &mut FunctionContents<'m>,
    reached: &mut ReachedFunctions,
    walked_functions: &mut WalkedFunctions,
    diagnostics: &mut Vec<Diagnostic>,
) -> Units {
    Units::new(
        pending
            .into_iter()
            .map(|unit| {
                finished(
                    unit,
                    form,
                    index,
                    functions,
                    reached,
                    walked_functions,
                    diagnostics,
                )
            })
            .collect(),
    )
}

/// `pending`, a unit of a definition declared as `form`, finished.
fn finished<'m>(
    pending: PendingUnit,
    form: &DefinitionForm,
    index: &Index<'_, '_, 'm>,
    functions: &mut FunctionContents<'m>,
    reached: &mut ReachedFunctions,
    walked_functions: &mut WalkedFunctions,
    diagnostics: &mut Vec<Diagnostic>,
) -> Unit {
    let PendingUnit {
        compiled,
        constructs,
        frame,
        reader,
        span,
    } = pending;
    let roots = Roots {
        instance: &frame.instance,
        writer: frame.writer.as_ref(),
        text: frame.text.as_ref(),
        braces_lets: &frame.braces_lets,
        element: frame.element.as_ref(),
        subjects: &frame.subjects,
    };
    let mut reports = ForbiddenReads {
        reader: reader_words(form, &reader, &frame.instance),
        span,
        read_in: None,
        diagnostics,
    };
    let (references, standings) =
        reference_table::typed(&compiled.references, &roots, index, &mut reports);
    reference_table::missing_reads(&compiled.missing_members, &roots, index, &mut reports);
    let text = index
        .modules
        .module(frame.text.as_ref())
        .unwrap_or_else(|| {
            panic!(
                "a unit of `{}` is written in a module of the program",
                frame.instance.name().as_str()
            )
        });
    value_member_reads::private_lets(&compiled.expr, &standings, text, index, &mut reports);
    let sites = ConstructorSites::new(&compiled.expr, &compiled.instance_requests, constructs);
    let tree = sites.named_in(compiled.expr);
    let walked = unit_content::content(&tree, &references, &roots, text, index.modules, functions);
    walked_functions.private_lets(&walked.reached, index.modules, index, span);
    let read_references = unit::references_read(&tree);
    Unit {
        content: walked.content,
        references,
        tree,
        read_references,
        sites,
        functions: reached.of_unit(&walked.reached),
        unresolved_call: walked.unresolved_call,
        indistinguishable_functions: reached_functions::indistinguishable(&walked.reached),
        span,
    }
}

/// How a report names what reads, in a unit of `reader` about an instance of
/// `instance`, a definition declared as `form`: whatever a purpose's body
/// reads, the purpose reads (PRD 12.5).
fn reader_words(form: &DefinitionForm, reader: &Reader, instance: &DefinitionName) -> String {
    match form {
        DefinitionForm::Purpose(_) => format!("the purpose `{}`", instance.name().as_str()),
        DefinitionForm::Structure => reader.words(instance),
    }
}

/// Every member table of the program, with the module declaring each
/// definition, where the names its members' types are written in bind.
struct Index<'i, 'p, 'm> {
    tables: HashMap<&'i DefinitionName, (&'i MemberTable, &'p ModuleContext<'m>)>,
    modules: &'i ModuleSet<'p, 'm>,
    names: &'i StructureNames,
}

impl<'i, 'p, 'm> Index<'i, 'p, 'm> {
    fn new(
        tables: impl Iterator<Item = (&'i DefinitionName, &'i MemberTable)>,
        modules: &'i ModuleSet<'p, 'm>,
        names: &'i StructureNames,
    ) -> Self {
        let tables = tables
            .map(|(name, members)| {
                let declaring = modules.module(name.module()).unwrap_or_else(|| {
                    panic!(
                        "the definition `{}` is declared in a module of the program",
                        name.name().as_str()
                    )
                });
                (name, (members, declaring))
            })
            .collect();
        Self {
            tables,
            modules,
            names,
        }
    }

    /// What `member`, of a definition declared in `module`, stands at. Its
    /// value type is written where the member is.
    fn standing(&self, member: &Member, module: &'p ModuleContext<'m>) -> Standing {
        match (member.kind, &member.declared_type) {
            (MemberKind::Sub, DeclaredType::Definition(definition)) => {
                Standing::Instance(definition.clone())
            }
            (MemberKind::Sub, DeclaredType::UnresolvedTypeArgument(unresolved)) => {
                Standing::Instance(unresolved.definition.clone())
            }
            (MemberKind::Collection, DeclaredType::Definition(definition)) => {
                Standing::Collection(definition.clone())
            }
            (MemberKind::Cell, DeclaredType::Value(ty)) => {
                self.value_in(member.written_in(module, self.modules), ty)
            }
            _ => Standing::Opaque,
        }
    }

    /// What a value of `ty`, written in `module`, stands at: a value, or a
    /// list of values, of a definition the program lists.
    fn value_in(&self, module: &ModuleContext<'_>, ty: &Type) -> Standing {
        let listed = |written: &str| {
            self.names
                .definition(written, module)
                .filter(|name| self.tables.contains_key(name))
        };
        match ty {
            Type::StructureRef(written) => {
                listed(written).map_or(Standing::Opaque, Standing::Value)
            }
            Type::List(element) | Type::Set(element) | Type::Keyed(element) => match &**element {
                Type::StructureRef(written) => {
                    listed(written).map_or(Standing::Opaque, Standing::Values)
                }
                _ => Standing::Opaque,
            },
            _ => Standing::Opaque,
        }
    }

    /// The member `name` of `table`: a top-level member first, then one
    /// inside a branch. A name several arms of a match group declare is a
    /// cluster, which the walk does not see into; it is a private `let` when
    /// any arm's is.
    fn member_in(
        &self,
        table: &MemberTable,
        name: &str,
        module: &'p ModuleContext<'m>,
    ) -> Option<MemberView> {
        let named = |member: &&Member| member.name.as_ref().is_some_and(|n| n.as_str() == name);
        if let Some(member) = table.iter().find(named) {
            return Some(MemberView {
                standing: self.standing(member, module),
                private_let: is_private_let(member),
                braces_lets: braces_lets(member),
            });
        }
        table.iter().find_map(|member| {
            let found: Vec<MemberView> = member
                .branches
                .iter()
                .filter_map(|branch| self.member_in(branch, name, module))
                .collect();
            let private_let = found.iter().any(|view| view.private_let);
            let mut found = found.into_iter();
            let first = found.next()?;
            let standing = match (member.kind, found.next()) {
                (MemberKind::MatchGroup, Some(_)) => Standing::Opaque,
                _ => first.standing,
            };
            Some(MemberView {
                standing,
                private_let,
                braces_lets: first.braces_lets,
            })
        })
    }
}

/// The names of the `let`s the braces of `member`, a sub, declare and hold,
/// those in their `where` blocks included: the cells of its braces' table
/// the braces do not reject, as they reject every `param`.
fn braces_lets(member: &Member) -> Vec<String> {
    let mut lets = Vec::new();
    if let Some(table) = &member.braces {
        held_cell_names(table, &mut lets);
    }
    lets
}

/// The name of each cell of `table` the braces it is written in do not
/// reject, those its branches hold included.
fn held_cell_names(table: &MemberTable, into: &mut Vec<String>) {
    for member in table {
        if matches!(member.kind, MemberKind::Cell | MemberKind::GeometryMember)
            && !member.rejected
            && let Some(name) = &member.name
        {
            into.push(name.as_str().to_string());
        }
        for branch in &member.branches {
            held_cell_names(branch, into);
        }
    }
}

/// Whether `member` is a `let` that is not `pub` (spec 7.4): a value or
/// geometry cell that is not visible from outside its instance.
fn is_private_let(member: &Member) -> bool {
    matches!(member.kind, MemberKind::Cell | MemberKind::GeometryMember)
        && member.visibility == Visibility::Private
}

impl Tables for Index<'_, '_, '_> {
    fn member(&self, definition: &DefinitionName, name: &str) -> Option<MemberView> {
        let (table, module) = self.tables.get(definition)?;
        self.member_in(table, name, module)
    }

    fn value(&self, module: Option<&ModuleName>, ty: &Type) -> Standing {
        match self.modules.module(module) {
            Some(module) => self.value_in(module, ty),
            None => Standing::Opaque,
        }
    }
}
