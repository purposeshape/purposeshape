//! A definition's units of source: each expression the second output
//! compiles on its own, kept beside the member table, which names each unit
//! by its id; and how the table lowering compiles a member's units.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use reify_ast::{
    AssignmentPath, ColonBody, Expr, KeyedSubMemberEntry, MemberDecl, SubDecl, SubForm,
    SubParamOverride, WhereClause,
};
use reify_compiler::CompiledSourceUnit;
use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, ModuleName, PathName, Severity,
    SourceSpan, Type, ValueCellId,
};
use reify_ir::{CellDependency, CompiledExpr, CompiledFunction, DeterminacyPredicateKind};

use crate::argument_texts::{ArgumentTexts, argument_text};
use crate::constructor_auto::ConstructorAuto;
use crate::constructor_sites::ConstructorSites;
use crate::definition_scope::DefinitionNames;
use crate::determinacy_intrinsic;
use crate::guard::{BracesGuards, Guard};
use crate::instance_making;
use crate::local_scope::LocalScope;
use crate::module_context::{ModuleContext, identifier};
use crate::reference_table::{ElementOf, ReferenceTable};
use crate::unit_content::UnitContent;
use crate::unit_id::UnitId;
use crate::written_auto::is_auto;

/// One unit of source: its compiled tree, what the tree reads, and what it
/// means. Two units are equal when they mean the same.
///
/// Each constructor node of `tree`, and of the bodies of `functions`, names
/// the definition it makes an instance of by path text (the text of
/// `reify_core::InstancePath` for the definition alone).
#[derive(Debug, Clone)]
pub struct Unit {
    pub tree: CompiledExpr,
    pub references: ReferenceTable,
    pub content: UnitContent,
    /// The tree's constructor calls, each with the definition it makes.
    pub sites: ConstructorSites,
    /// The functions written in source the tree reaches, calling them or
    /// through one that does.
    pub functions: Arc<[CompiledFunction]>,
    pub(crate) unresolved_call: Option<String>,
    pub(crate) indistinguishable_functions: Option<String>,
    /// The unit's expression, where a report about what it reads points.
    pub(crate) span: SourceSpan,
    /// The references `tree` reads, by `references_read`'s rule, as the unit
    /// was built: a tree rewritten later leaves it stale, which
    /// [`Units::debug_assert_reads_current`] catches.
    pub(crate) read_references: HashSet<ValueCellId>,
}

impl PartialEq for Unit {
    fn eq(&self, other: &Self) -> bool {
        self.content == other.content
    }
}

impl Eq for Unit {}

impl Unit {
    /// Whether evaluating this unit may make an instance, by rule B's test
    /// (design 15.1).
    pub fn may_make_instances(&self) -> bool {
        instance_making::may_make_instances(&self.tree)
    }

    /// Whether evaluating this unit may make an instance: rule B's question
    /// answered with the bodies of the source functions the unit reaches
    /// ([`Unit::functions`]), so a call of one makes an instance only where
    /// its callee may. For the flat problem (solve-on-the-core 5.6), and for
    /// what the source tells of an instance's contents (5.3,
    /// [`crate::below_contents`]); rule B's [`Unit::may_make_instances`] stays
    /// conservative for its other readers.
    pub fn may_make_instances_looking_into_functions(&self) -> bool {
        instance_making::may_make_instances_looking_into(&self.tree, &self.functions)
    }

    /// Whether evaluating this unit, whose value is an instance the affect
    /// pass sees made ([`crate::made_reads::made_value`]), may make another
    /// beside it, by the same test.
    pub(crate) fn may_make_another_looking_into_functions(&self) -> bool {
        instance_making::may_make_another_looking_into(&self.tree, &self.functions)
    }

    /// Whether evaluating this unit may make more than one instance, by the
    /// same test.
    pub(crate) fn may_make_several_looking_into_functions(&self) -> bool {
        instance_making::may_make_several_looking_into(&self.tree, &self.functions)
    }

    /// Each `auto` the tree writes as a constructor call's argument, with the
    /// reference it compiled to, in site order; a call with no static chain,
    /// in a lambda body or a quantifier's predicate, contributes none.
    pub fn constructor_autos(&self) -> Vec<(ValueCellId, ConstructorAuto)> {
        let mut autos = Vec::new();
        for site in self.sites.iter() {
            let Some(chain) = &site.chain else {
                continue;
            };
            for argument in &site.arguments {
                if let Some(unknown) = &argument.unknown {
                    let auto = ConstructorAuto {
                        chain: chain.clone(),
                        argument: identifier(&argument.parameter),
                        parameter_type: argument.parameter_type.clone(),
                    };
                    autos.push((unknown.clone(), auto));
                }
            }
        }
        autos
    }

    /// Whether the tree reads its reference `id` other than as the subject
    /// of a `constrained` predicate, which reads the guards of the
    /// constraints that can read its subject and never the subject itself.
    pub(crate) fn reads(&self, id: &ValueCellId) -> bool {
        self.read_references.contains(id)
    }

    /// The name of a call in the tree or in a reached function's body that
    /// the existing compile left a built-in's call, although no built-in has
    /// that name and the module it is written in binds a function written
    /// in source of that name. Evaluated, it would answer undefined.
    pub fn unresolved_call(&self) -> Option<&str> {
        self.unresolved_call.as_deref()
    }

    /// The name two functions written in source that the tree reaches
    /// share, with the same parameter types, declared by different modules.
    /// reify-expr looks a call up by name and argument types, so it would
    /// call one of them for both.
    pub fn indistinguishable_functions(&self) -> Option<&str> {
        self.indistinguishable_functions.as_deref()
    }
}

/// The references `tree` reads other than as the subject of a `constrained`
/// predicate. A reference also read any other way is read.
pub(crate) fn references_read(tree: &CompiledExpr) -> HashSet<ValueCellId> {
    let subject_of_constrained = CellDependency::Determinacy(DeterminacyPredicateKind::Constrained);
    let mut read = HashSet::new();
    tree.for_each_dependency(|id, dependency| {
        if dependency != subject_of_constrained {
            read.insert(id.clone());
        }
    });
    read
}

/// A definition's units, in id order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Units {
    units: Vec<Unit>,
}

impl Units {
    /// The units of one definition, the unit of id `k` at position `k`.
    pub(crate) fn new(units: Vec<Unit>) -> Self {
        Self { units }
    }

    /// The unit `id` names. Panics on an id of another definition's units
    /// that this definition has no unit at.
    pub fn get(&self, id: UnitId) -> &Unit {
        self.units.get(id.index()).unwrap_or_else(|| {
            panic!(
                "a unit id names a unit of its own definition: {} of {}",
                id.index(),
                self.units.len()
            )
        })
    }

    /// Appends `unit`, a unit the second output builds after the units its
    /// members name (`crate::search_units`), and gives its id.
    pub(crate) fn push(&mut self, unit: Unit) -> UnitId {
        self.units.push(unit);
        UnitId::at(self.units.len() - 1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (UnitId, &Unit)> {
        self.units
            .iter()
            .enumerate()
            .map(|(index, unit)| (UnitId::at(index), unit))
    }

    pub fn len(&self) -> usize {
        self.units.len()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// Panics, where debug assertions are on, at a unit whose read set is no
    /// longer what its tree reads: a tree rewritten after the unit was built,
    /// which [`Unit::reads`] would answer for from the old tree.
    pub(crate) fn debug_assert_reads_current(&self) {
        for (id, unit) in self.iter() {
            debug_assert!(
                unit.read_references == references_read(&unit.tree),
                "a unit's read set is what its tree reads, but the tree of unit {} was \
                 rewritten after the unit was built",
                id.index()
            );
        }
    }
}

/// One argument a member writes: of a sub, for one of its definition's
/// parameters, or of an applied constraint definition. How it is spelled is
/// no part of it: its source text is recorded beside the units, by its unit
/// ([`ArgumentTexts`]), so an edit of spelling alone, or of a literal,
/// changes no table (contract 3.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Argument {
    pub parameter: PathName,
    pub written: ArgumentScope,
    /// The guard it is written with, numbered among its braces' guards.
    pub guard: Option<Guard>,
    /// The argument's expression; `None` where it is written `auto`, or
    /// where this output builds no unit for it.
    pub unit: Option<UnitId>,
    /// Whether the argument is written `auto`: an unknown of the instance
    /// whose text wrote it.
    pub unknown: bool,
    /// The `auto`s its unit writes as constructor calls' arguments, where
    /// rule F anchors them at the argument: a sub's argument written in the
    /// call's parentheses ([`crate::auto_anchors`]). Empty for every other.
    pub constructor_autos: Vec<ConstructorAuto>,
    /// The declared type of the parameter that receives it, where the
    /// instance's definition declares one: what an argument written `auto`
    /// is solved as (the sort of its unknown, PRD solve-on-the-core 5.5).
    /// For an argument written by path it is what its unit is expected to
    /// be, where that is found before the tables are; a claim is solved as
    /// [`crate::ClaimHops::value_type`].
    pub parameter_type: Option<Type>,
}

/// An argument written in a sub's braces, or a keyed entry's, by a path
/// through subs (`leaf.t = 5mm`, docs/prds/solve-on-the-core.md D17 and leaf
/// ψ₃): an argument for a parameter of an instance below the one the braces
/// are written on. It is listed apart from the instance's own arguments, so
/// no reader that keys an argument by its parameter takes it for one of the
/// instance's own definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathArgument {
    /// The subs the path passes through, outermost first: the path's hops
    /// but its last. Never empty.
    pub through: Vec<PathName>,
    /// The argument: `parameter` is the path's last name, its unit compiles
    /// in the braces' scope, and its guard is numbered among the braces'
    /// guards. Its text, recorded beside the units by its unit
    /// ([`ArgumentTexts`]), is the path as written, ` = `, then the
    /// expression.
    pub argument: Argument,
}

/// The arguments a single sub or a keyed entry writes: those that name a
/// parameter of its own definition, and those written by path.
pub(crate) struct InstanceArguments {
    pub(crate) arguments: Vec<Argument>,
    pub(crate) paths: Vec<PathArgument>,
}

/// Which scope an argument's names resolve in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArgumentScope {
    /// The caller's: an argument written in the call's parentheses (D10(g)).
    Call,
    /// The braces' rule (PRD 5.4): an assignment written in a sub's braces.
    Braces,
}

/// A unit compiled by the table lowering, before its references are typed
/// against the program's tables.
pub(crate) struct PendingUnit {
    pub(crate) compiled: CompiledSourceUnit,
    /// The definition each of `compiled`'s instance requests makes an
    /// instance of, in request order, as the unit's scope bound it.
    pub(crate) constructs: Vec<DefinitionName>,
    pub(crate) frame: UnitFrame,
    pub(crate) reader: Reader,
    /// The unit's expression.
    pub(crate) span: SourceSpan,
}

/// What a unit is the expression of, as a message about what it reads names
/// it.
#[derive(Clone)]
pub(crate) enum Reader {
    /// The own expression of the member of this name.
    Member(String),
    /// An argument for `parameter` that `of` writes: a sub, or an applied
    /// constraint definition.
    Argument { parameter: String, of: String },
    /// A constraint's verdict, which names nothing.
    Constraint,
    /// An objective's expression, which names nothing.
    Objective,
    /// The count a count constraint gives the list collection of this name.
    Count(String),
    /// What a forall block ranges over, a range or a list of values.
    ForallRange,
    /// The placement of the sub of this name.
    Placement(String),
    /// The condition of a guard: of the member or argument this reader names,
    /// or of a form that names nothing, a `where` block say, when `None`.
    Guard(Option<Box<Reader>>),
    /// What `reader` names, written in the braces of the sub `sub`.
    InBraces { sub: String, reader: Box<Reader> },
}

impl Reader {
    /// The reader of a unit about an instance of `instance`, in words.
    pub(crate) fn words(&self, instance: &DefinitionName) -> String {
        match self {
            Reader::Member(name) => format!("`{name}`"),
            Reader::Argument { parameter, of } => format!("the argument `{parameter}` of `{of}`"),
            Reader::Constraint => format!("a constraint of `{}`", instance.name().as_str()),
            Reader::Objective => format!("an objective of `{}`", instance.name().as_str()),
            Reader::Count(collection) => format!("the count of `{collection}`"),
            Reader::ForallRange => format!(
                "what a forall block of `{}` ranges over",
                instance.name().as_str()
            ),
            Reader::Placement(sub) => format!("the placement of `{sub}`"),
            Reader::Guard(Some(guarded)) => format!("the guard of {}", guarded.words(instance)),
            Reader::Guard(None) => format!("a guard of `{}`", instance.name().as_str()),
            Reader::InBraces { sub, reader } => match &**reader {
                Reader::Constraint => format!("the constraint in the braces of `{sub}`"),
                Reader::Objective => format!("the objective in the braces of `{sub}`"),
                Reader::Guard(None) => format!("a guard in the braces of `{sub}`"),
                reader => format!("{} in the braces of `{sub}`", reader.words(instance)),
            },
        }
    }

    /// This reader, of a unit written in the braces of the sub `braces_of`
    /// when given.
    pub(crate) fn written_in(self, braces_of: Option<&str>) -> Reader {
        match braces_of {
            None => self,
            Some(sub) => Reader::InBraces {
                sub: sub.to_string(),
                reader: Box::new(self),
            },
        }
    }
}

/// Where a unit stands, as its references are typed.
#[derive(Clone)]
pub(crate) struct UnitFrame {
    /// The definition of the instance the unit is about: its own names, and
    /// `self` outside braces, read that instance.
    pub(crate) instance: DefinitionName,
    /// The definition whose text wrote the sub's braces the unit is written
    /// in; `None` for a unit written in its instance's own text.
    pub(crate) writer: Option<DefinitionName>,
    /// The module whose text the unit is.
    pub(crate) text: Option<ModuleName>,
    /// The type of each `let` of the braces the unit is written in; empty
    /// for a unit written outside braces.
    pub(crate) braces_lets: BTreeMap<String, Type>,
    /// What a forall block's variable names, when the unit is the block's
    /// constraint.
    pub(crate) element: Option<ElementOf>,
    /// The definition of each subject a definition types, by its name, when
    /// the unit is written in a purpose's body; empty elsewhere.
    pub(crate) subjects: BTreeMap<String, DefinitionName>,
}

/// The units one definition's table lowering compiles, each given the id of
/// its position, and the source text of each argument whose expression is
/// one of them.
#[derive(Default)]
pub(crate) struct UnitSink {
    pending: Vec<PendingUnit>,
    argument_texts: ArgumentTexts,
}

impl UnitSink {
    pub(crate) fn push(&mut self, unit: PendingUnit) -> UnitId {
        let id = UnitId::at(self.pending.len());
        self.pending.push(unit);
        id
    }

    /// The compile of the unit `id`, which this sink minted.
    pub(crate) fn compiled(&self, id: UnitId) -> &CompiledSourceUnit {
        &self.pending[id.index()].compiled
    }

    /// Where the expression of the unit `id`, which this sink minted, is
    /// written.
    pub(crate) fn span(&self, id: UnitId) -> SourceSpan {
        self.pending[id.index()].span
    }

    /// Records `text`, the source text of an argument whose expression is
    /// the unit `unit`, which this sink minted; nothing where the argument
    /// has no unit or no source text.
    fn record_argument_text(&mut self, unit: Option<UnitId>, text: Option<Arc<str>>) {
        if let (Some(unit), Some(text)) = (unit, text) {
            self.argument_texts.record(unit, text);
        }
    }

    /// The units compiled, in id order, and the arguments' texts.
    pub(crate) fn into_parts(self) -> (Vec<PendingUnit>, ArgumentTexts) {
        (self.pending, self.argument_texts)
    }
}

/// Where units compile, and the frame each gets.
pub(crate) struct UnitScope<'l, 'm> {
    pub(crate) local: LocalScope<'l, 'm>,
    /// What `local`'s compile scope was built on, which binds each
    /// constructor call a unit makes.
    pub(crate) definitions: &'l DefinitionNames<'l, 'l>,
    pub(crate) frame: UnitFrame,
}

impl UnitScope<'_, '_> {
    /// The unit of `expr`, expected to be of `expected_type` when given.
    pub(crate) fn unit(
        &self,
        expr: &Expr,
        expected_type: Option<&Type>,
        reader: Reader,
        diagnostics: &mut Vec<Diagnostic>,
        sink: &mut UnitSink,
    ) -> UnitId {
        let compiled = self.local.compile(expr, expected_type, diagnostics);
        self.push(compiled, reader, expr.span, sink)
    }

    /// The unit of a constraint's verdict `expr`, for the constraint written
    /// at `span`: the constraint's own expression, or the application of a
    /// constraint definition whose predicate `expr` is. This is the one place
    /// a verdict of an inline constraint or of an applied constraint
    /// definition is compiled and judged. `None`, with the cause reported,
    /// when the verdict is not a `Bool` ([`report_unless_bool`]).
    pub(crate) fn verdict(
        &self,
        expr: &Expr,
        span: SourceSpan,
        reader: Reader,
        diagnostics: &mut Vec<Diagnostic>,
        sink: &mut UnitSink,
    ) -> Option<UnitId> {
        let mut reports = Vec::new();
        let compiled = self.local.compile(expr, Some(&Type::Bool), &mut reports);
        let is_bool = report_unless_bool(&compiled.expr.result_type, expr.span, span, &mut reports);
        diagnostics.extend(reports);
        is_bool.then(|| self.push(compiled, reader, span, sink))
    }

    /// The unit of `compiled`, the expression at `span` already compiled in
    /// this scope, which is not compiled again.
    pub(crate) fn push(
        &self,
        compiled: CompiledSourceUnit,
        reader: Reader,
        span: SourceSpan,
        sink: &mut UnitSink,
    ) -> UnitId {
        sink.push(PendingUnit {
            constructs: self.constructs(&compiled),
            compiled,
            frame: self.frame.clone(),
            reader,
            span,
        })
    }

    /// The definition each constructor call of `compiled` makes an instance
    /// of, in request order. The scope bound each call it compiled, so one
    /// that does not resolve is a defect of this crate and panics.
    fn constructs(&self, compiled: &CompiledSourceUnit) -> Vec<DefinitionName> {
        compiled
            .instance_requests
            .iter()
            .map(|request| {
                self.definitions
                    .constructed(&request.definition)
                    .unwrap_or_else(|| {
                        panic!(
                            "the constructor call of `{}` in a unit about `{}` names a \
                             definition its scope binds",
                            request.definition,
                            self.frame.instance.name().as_str()
                        )
                    })
            })
            .collect()
    }
}

/// The unit of the member `decl`'s own expression, compiled in `scope`: a
/// param's default, expected to be of the param's `declared_type`; a let's
/// value, expected to be of its type when one is written; a constraint's
/// verdict, which has a unit only when it is a `Bool` (see
/// [`UnitScope::verdict`]), and which in a purpose's body compiles a
/// determinacy intrinsic as the `forall` it abbreviates
/// ([`determinacy_intrinsic`]); an objective's expression, of any type.
/// `compiled` is a let's value already compiled for its type, which is not
/// compiled again. A member written in the braces of the sub `braces_of` is
/// read as one. `None` for a form with no expression of its own, for a
/// default or value written `auto`, which is no expression, for a constraint
/// of another type, and for an intrinsic whose argument is no subject.
pub(crate) fn own_unit(
    decl: &MemberDecl,
    declared_type: Option<&Type>,
    compiled: Option<CompiledSourceUnit>,
    scope: &UnitScope<'_, '_>,
    braces_of: Option<&str>,
    diagnostics: &mut Vec<Diagnostic>,
    sink: &mut UnitSink,
) -> Option<UnitId> {
    if let MemberDecl::Constraint(constraint) = decl {
        debug_assert!(
            compiled.is_none(),
            "a constraint's verdict is never pre-compiled: `verdict` compiles and judges it"
        );
        let expr = determinacy_intrinsic::constraint_expression(
            &constraint.expr,
            scope.local.names,
            diagnostics,
        )?;
        return scope.verdict(
            &expr,
            expr.span,
            Reader::Constraint.written_in(braces_of),
            diagnostics,
            sink,
        );
    }
    let (expr, expected_type, reader) = match decl {
        MemberDecl::Param(param) => (
            Cow::Borrowed(param.default.as_ref().filter(|default| !is_auto(default))?),
            declared_type,
            Reader::Member(param.name.clone()),
        ),
        MemberDecl::Let(binding) if !is_auto(&binding.value) => (
            Cow::Borrowed(&binding.value),
            declared_type,
            Reader::Member(binding.name.clone()),
        ),
        MemberDecl::Minimize(objective) => {
            (Cow::Borrowed(&objective.expr), None, Reader::Objective)
        }
        MemberDecl::Maximize(objective) => {
            (Cow::Borrowed(&objective.expr), None, Reader::Objective)
        }
        _ => return None,
    };
    let reader = reader.written_in(braces_of);
    let compiled =
        compiled.unwrap_or_else(|| scope.local.compile(&expr, expected_type, diagnostics));
    Some(scope.push(compiled, reader, expr.span, sink))
}

/// The codes the expression compiler reports a call with, labelled at the
/// call, when it typed the call by guess, as its first argument:
/// reify-compiler's expr.rs, `TERMINAL FIRST-ARG FALLBACK`.
const GUESSED_TYPE_CODES: [DiagnosticCode; 2] = [
    DiagnosticCode::UnresolvedFunction,
    DiagnosticCode::BuiltinArgShapeUnrecognized,
];

/// Whether a constraint's verdict, of type `ty`, is a `Bool`; when it is not,
/// reports why, in `reports`, which holds what compiling the verdict
/// reported. The verdict's expression is written at `root`, and the
/// constraint at `span` (see [`UnitScope::verdict`]).
///
/// - The poison `Error` adds no report: the expression compiler reported its
///   cause.
/// - A verdict that is itself a call the expression compiler typed by guess
///   has that guess's report at `root` ([`GUESSED_TYPE_CODES`]). The report
///   is raised to an error, and is labelled first at `span` when no label is
///   there already, since a definition's predicate may be written in another
///   file, whose text a report does not name. It is the verdict's report.
/// - Any other type is `ConstraintExpressionNotBool`, labelled at `span`. A
///   guessed call nested in the verdict, under an operator or in an `if`,
///   leaves its report as it is.
fn report_unless_bool(
    ty: &Type,
    root: SourceSpan,
    span: SourceSpan,
    reports: &mut Vec<Diagnostic>,
) -> bool {
    let other = match ty {
        Type::Bool => return true,
        Type::Error => return false,
        other => other,
    };
    let mut guessed = false;
    for report in reports
        .iter_mut()
        .filter(|report| is_guess_at(report, root))
    {
        report.severity = Severity::Error;
        if !report.labels.iter().any(|label| label.span == span) {
            report
                .labels
                .insert(0, DiagnosticLabel::new(span, "in this constraint"));
        }
        guessed = true;
    }
    if !guessed {
        reports.push(
            Diagnostic::error(format!(
                "a constraint must be a `Bool`, but this expression is a `{other}`"
            ))
            .with_code(DiagnosticCode::ConstraintExpressionNotBool)
            .with_label(DiagnosticLabel::new(span, "not a `Bool`")),
        );
    }
    false
}

/// Whether `report` is the expression compiler's report of a call written at
/// `root` that it typed by guess.
fn is_guess_at(report: &Diagnostic, root: SourceSpan) -> bool {
    report
        .code
        .is_some_and(|code| GUESSED_TYPE_CODES.contains(&code))
        && report.labels.iter().any(|label| label.span == root)
}

/// What a single sub, or one entry of a keyed sub, writes for the instance
/// it declares.
pub(crate) struct WrittenInstance<'d> {
    /// The sub, or the collection the entry is of, as a message names what
    /// is written.
    pub(crate) of: &'d str,
    /// The name the instance's definition is written with.
    pub(crate) definition: &'d str,
    /// Where that sub, or that collection, is written.
    pub(crate) span: SourceSpan,
    /// The arguments written in the call's parentheses, each
    /// `(parameter, value)`; a keyed entry writes none.
    pub(crate) call: &'d [(String, Expr)],
    /// The braces' assignments, each `(name, value, guard)` in source order,
    /// the name a parameter's or a path through subs. Read the braces'
    /// arguments by name through [`WrittenInstance::named_assignments`].
    pub(crate) assignments: Vec<(&'d AssignmentPath, &'d Expr, Option<&'d WhereClause>)>,
    /// The members the braces hold besides their assignments; `None` for a
    /// sub written with no braces. A keyed entry always writes braces.
    pub(crate) members: Option<&'d [MemberDecl]>,
}

impl<'d> WrittenInstance<'d> {
    /// The one instance `sub` declares; `None` for a collection, a list or
    /// keyed, and for a derived sub, which is not lowered.
    pub(crate) fn of_sub(sub: &'d SubDecl) -> Option<Self> {
        let instance = |definition| Self {
            of: &sub.name,
            definition,
            span: sub.span,
            call: &[],
            assignments: Vec::new(),
            members: None,
        };
        match &sub.form {
            SubForm::Instantiation {
                structure_name,
                args,
                ..
            } => Some(Self {
                call: args,
                ..instance(structure_name)
            }),
            SubForm::Colon {
                structure_name,
                body: None,
                ..
            } => Some(instance(structure_name)),
            SubForm::Colon {
                structure_name,
                body: Some(ColonBody::Members { members, overrides }),
                ..
            } => Some(Self {
                assignments: overrides.iter().map(SubParamOverride::as_parts).collect(),
                members: Some(members),
                ..instance(structure_name)
            }),
            SubForm::Collection { .. }
            | SubForm::Colon {
                body: Some(ColonBody::Keyed(_)),
                ..
            }
            | SubForm::Derived(_) => None,
        }
    }

    /// The entry `entry` of the keyed sub `collection`.
    pub(crate) fn of_entry(collection: &'d SubDecl, entry: &'d KeyedSubMemberEntry) -> Self {
        Self {
            of: &collection.name,
            definition: collection
                .form
                .element_structure_name()
                .expect("a keyed sub names a structure: only a derived sub names none"),
            span: collection.span,
            call: &[],
            assignments: entry.guarded_param_overrides().collect(),
            members: Some(&entry.overrides),
        }
    }

    /// The braces' arguments by name: each assignment whose name is one
    /// parameter's, as `(parameter, value, guard)` in source order. An
    /// assignment written by path is not among them.
    pub(crate) fn named_assignments(
        &self,
    ) -> impl Iterator<Item = (&'d str, &'d Expr, Option<&'d WhereClause>)> + '_ {
        self.assignments
            .iter()
            .filter_map(|&(path, value, guard)| Some((path.as_name()?.name.as_str(), value, guard)))
    }

    /// The `k` of each guard the braces write.
    pub(crate) fn braces_guards(&self) -> BracesGuards {
        BracesGuards::of(
            self.assignments.iter().filter_map(|(_, _, guard)| *guard),
            self.members.unwrap_or_default(),
        )
    }
}

/// The arguments `written` writes: its call-form arguments, whose units
/// compile in `call`, then its braces assignments, whose units compile in
/// `braces`, each expected to be of the type `parameter_type` gives the
/// names it is written by: one name for a call-form argument or a one-name
/// assignment, each hop for an assignment written by path
/// ([`crate::path_arguments::parameter_type`]). An argument written `auto`
/// is marked an unknown and has no unit. An assignment's guard is numbered
/// among the braces' guards, and its condition, a `Bool`, compiles in
/// `braces` too. With no scope, the arguments and guards are listed with no
/// unit. An assignment written by path is listed apart, as a
/// [`PathArgument`], the same way; whether the path names a parameter is
/// judged once every table exists ([`crate::path_arguments`]). The source
/// text of each argument that has a unit is recorded in `sink` by that unit,
/// taken from `text`, the module whose text wrote it.
pub(crate) fn instance_arguments(
    written: &WrittenInstance<'_>,
    text: &ModuleContext<'_>,
    call: Option<&UnitScope<'_, '_>>,
    braces: Option<&UnitScope<'_, '_>>,
    parameter_type: impl Fn(&[&str]) -> Option<Type>,
    diagnostics: &mut Vec<Diagnostic>,
    sink: &mut UnitSink,
) -> InstanceArguments {
    let call_types: BTreeMap<&str, Option<Type>> = written
        .call
        .iter()
        .map(|(parameter, _)| (parameter.as_str(), parameter_type(&[parameter.as_str()])))
        .collect();
    let mut arguments = call_arguments(
        written.call,
        written.of,
        text,
        call,
        |parameter: &str| call_types.get(parameter)?.as_ref(),
        diagnostics,
        sink,
    );
    let mut paths = Vec::new();
    let braces_guards = written.braces_guards();
    for &(path, value, guard) in &written.assignments {
        let names: Vec<&str> = path.hops().iter().map(|hop| hop.name.as_str()).collect();
        let expected = parameter_type(&names);
        let parameter = names.last().expect("an assignment path is never empty");
        let written_name = path.to_string();
        let reader = argument_reader(&written_name, written.of);
        let unknown = is_auto(value);
        let unit = braces
            .filter(|_| !unknown)
            .map(|scope| scope.unit(value, expected.as_ref(), reader.clone(), diagnostics, sink));
        let guard = guard.map(|clause| Guard {
            index: braces_guards.index(&clause.condition),
            unit: braces.map(|scope| {
                scope.unit(
                    &clause.condition,
                    Some(&Type::Bool),
                    Reader::Guard(Some(Box::new(reader))),
                    diagnostics,
                    sink,
                )
            }),
        });
        sink.record_argument_text(unit, argument_text(text, &written_name, " = ", value));
        let argument = Argument {
            parameter: identifier(parameter),
            written: ArgumentScope::Braces,
            guard,
            unit,
            unknown,
            constructor_autos: Vec::new(),
            parameter_type: expected,
        };
        match path.as_name() {
            Some(_) => arguments.push(argument),
            None => paths.push(PathArgument {
                through: path.hops()[..path.hops().len() - 1]
                    .iter()
                    .map(|hop| identifier(&hop.name))
                    .collect(),
                argument,
            }),
        }
    }
    InstanceArguments { arguments, paths }
}

/// The arguments written in the parentheses of a call `of` writes, each
/// `(parameter, value)`, with units compiled in `scope` as
/// [`instance_arguments`] does, and the source text of each that has a unit
/// recorded in `sink`, taken from `text`, the module whose text wrote them.
pub(crate) fn call_arguments<'t>(
    written: &[(String, Expr)],
    of: &str,
    text: &ModuleContext<'_>,
    scope: Option<&UnitScope<'_, '_>>,
    parameter_type: impl Fn(&str) -> Option<&'t Type>,
    diagnostics: &mut Vec<Diagnostic>,
    sink: &mut UnitSink,
) -> Vec<Argument> {
    let mut arguments = Vec::with_capacity(written.len());
    for (parameter, value) in written {
        let unknown = is_auto(value);
        let unit = scope.filter(|_| !unknown).map(|scope| {
            scope.unit(
                value,
                parameter_type(parameter),
                argument_reader(parameter, of),
                diagnostics,
                sink,
            )
        });
        sink.record_argument_text(unit, argument_text(text, parameter, ": ", value));
        arguments.push(Argument {
            parameter: identifier(parameter),
            written: ArgumentScope::Call,
            guard: None,
            unit,
            unknown,
            constructor_autos: Vec::new(),
            parameter_type: parameter_type(parameter).cloned(),
        });
    }
    arguments
}

fn argument_reader(parameter: &str, of: &str) -> Reader {
    Reader::Argument {
        parameter: parameter.to_string(),
        of: of.to_string(),
    }
}
