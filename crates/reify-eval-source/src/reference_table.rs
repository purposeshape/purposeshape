//! The table of what a unit reads: each reference its tree reads by a
//! unit-local id, where the reference's path starts, its steps typed against
//! the program's member tables, and what it reads at their end.
//!
//! These are this crate's own types, so that no expression-compiler type is
//! part of the second output. The expression compiler gives each reference's
//! steps as written; [`typed`] walks them against the member tables. That walk
//! is where a name is resolved against another definition's members, so it is
//! where a read of a `let` that is not `pub` is reported (PRD D13 item 14).
//! [`missing_reads`] walks a path the expression compiler found no member at
//! the same way, so that a read of a `let` a sub's braces declare, from
//! outside them, is reported as that (PRD D10(f)).
//!
//! The rule sees only what the walk types: a member's units, wherever it is
//! written, under a guard, in an else branch or in a match arm alike. A
//! member with no unit, one the braces it is written in reject say, is not
//! walked at all, so a read of a private `let` there is not reported. A
//! member read the unit's tree keeps, of a value no place holds, is no
//! reference; `crate::value_member_reads` checks it.

use std::collections::{BTreeMap, HashMap};

use reify_compiler::{
    LocalReference, MissingMember, ReferenceRead as WrittenRead, ReferenceRoot as WrittenRoot,
    SourceStep, StructuralQuery,
};
use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, ModuleName, PathElement, PathKey,
    PathName, PathStep, SourceSpan, Type, ValueCellId,
};

use crate::module_context::identifier;

/// The references one unit reads, in the order its compile minted them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReferenceTable {
    references: Vec<Reference>,
}

impl ReferenceTable {
    /// The table of `references`, each id once: a unit the second output
    /// builds from pieces of others (`crate::assembled_unit`) carries theirs.
    pub(crate) fn new(references: Vec<Reference>) -> Self {
        debug_assert!(
            references
                .iter()
                .enumerate()
                .all(|(k, r)| references[..k].iter().all(|before| before.id != r.id)),
            "a unit's references have distinct ids"
        );
        Self { references }
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Reference> {
        self.references.iter()
    }

    /// The reference the unit's tree reads as `id`.
    pub fn get(&self, id: &ValueCellId) -> Option<&Reference> {
        self.references.iter().find(|reference| &reference.id == id)
    }

    pub fn len(&self) -> usize {
        self.references.len()
    }

    pub fn is_empty(&self) -> bool {
        self.references.is_empty()
    }
}

impl<'t> IntoIterator for &'t ReferenceTable {
    type Item = &'t Reference;
    type IntoIter = std::slice::Iter<'t, Reference>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// One thing a unit reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// The id the unit's tree reads it as, local to the unit.
    pub id: ValueCellId,
    pub root: ReferenceRoot,
    pub steps: Vec<PathStep>,
    pub read: ReferenceRead,
}

/// Where a reference's steps start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceRoot {
    /// The instance the unit is about.
    Instance,
    /// The instance whose text wrote the sub's braces the unit is written in.
    Writer,
    /// The element a forall block ranges over, which the block's variable
    /// names in its constraint's unit.
    Element,
    /// The subject of this name of the purpose the unit is written in: the
    /// place an application of the purpose binds it to.
    Subject(PathName),
}

/// What a reference reads at the end of its steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceRead {
    /// The value there.
    Value,
    /// Whether the thing there is present.
    Presence,
    /// A structural query of the instance there.
    Query(InstanceQuery),
    /// The unknown an `auto` argument for `parameter` stands for.
    ArgumentUnknown { parameter: PathName },
}

/// The structural queries an instance answers about its own members.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstanceQuery {
    Children,
    Members,
    Descendants,
}

/// What the steps taken so far stand at.
#[derive(Debug, Clone)]
pub(crate) enum Standing {
    /// An instance of the definition: a root, a sub, a collection's element.
    Instance(DefinitionName),
    /// A collection of the definition's instances.
    Collection(DefinitionName),
    /// A value of the definition: a cell holding a structure value.
    Value(DefinitionName),
    /// A list of values of the definition: a cell holding a list, a set or
    /// a keyed map of structure values. No step is taken into it: an
    /// element of it is no place, and is read by the unit's tree.
    Values(DefinitionName),
    /// What the walk does not see into: a port, geometry, a cell typed by a
    /// trait or a type parameter, a cluster with several arms, anything
    /// unresolved. The steps after it are taken as written.
    Opaque,
}

/// A member as the walk sees it.
pub(crate) struct MemberView {
    /// What a step to the member stands at.
    pub(crate) standing: Standing,
    /// Whether it is a `let` that is not `pub`, which only its own
    /// definition's text may read. Of a name several branches declare, any.
    pub(crate) private_let: bool,
    /// The names of the `let`s its braces declare, when it is a sub written
    /// with braces; only the members of the same braces may read them.
    pub(crate) braces_lets: Vec<String>,
}

/// The program's member tables, as the walk reads them.
pub(crate) trait Tables {
    /// The member `name` of `definition`; `None` when the definition has no
    /// member of that name.
    fn member(&self, definition: &DefinitionName, name: &str) -> Option<MemberView>;

    /// What a value of type `ty`, written in the module `module`, stands at.
    fn value(&self, module: Option<&ModuleName>, ty: &Type) -> Standing;
}

/// The definitions a unit's roots stand at.
pub(crate) struct Roots<'r> {
    /// The definition of the instance the unit is about.
    pub(crate) instance: &'r DefinitionName,
    /// The definition whose text wrote the braces the unit is written in.
    pub(crate) writer: Option<&'r DefinitionName>,
    /// The module whose text the unit is, where its binders' types are
    /// written.
    pub(crate) text: Option<&'r ModuleName>,
    /// The type of each `let` of the braces the unit is written in.
    pub(crate) braces_lets: &'r BTreeMap<String, Type>,
    /// What a forall block's variable names, in the unit of the block's
    /// constraint.
    pub(crate) element: Option<&'r ElementOf>,
    /// The definition of each subject, by its name, of the purpose the unit
    /// is written in that a definition types; one typed `Structure` or a
    /// trait is not here, and stands at what the walk does not see into.
    pub(crate) subjects: &'r BTreeMap<String, DefinitionName>,
}

/// What a forall block's variable names.
#[derive(Debug, Clone)]
pub(crate) enum ElementOf {
    /// An element of the collection it ranges over, an instance of this
    /// definition.
    Instance(DefinitionName),
    /// One of the values it ranges over, of this type.
    Value(Type),
}

/// Where a unit's reads that it may not make are reported: the unit, in
/// words, and its expression; or, for a read a purpose's application makes
/// through a subject (PRD 12.5), the application in words and its line,
/// with the purpose's expression that reads as `read_in`.
pub(crate) struct ForbiddenReads<'d> {
    pub(crate) reader: String,
    pub(crate) span: SourceSpan,
    pub(crate) read_in: Option<SourceSpan>,
    pub(crate) diagnostics: &'d mut Vec<Diagnostic>,
}

impl ForbiddenReads<'_> {
    /// A read of `writer`'s `let` `name`, written in the braces of its sub
    /// `sub`, from outside those braces, at `span`.
    fn braces_let(&mut self, name: &str, sub: &str, writer: &DefinitionName, span: SourceSpan) {
        self.diagnostics.push(
            Diagnostic::error(format!(
                "`{name}` is a `let` written in the braces of `{sub}` and can be read only \
                 there; write the `let` in `{}`",
                writer.name().as_str()
            ))
            .with_code(DiagnosticCode::BracesLetReadFromOutside)
            .with_label(DiagnosticLabel::new(span, "read from outside the braces")),
        );
    }

    /// A read of `definition`'s `let` `name`, which is not `pub`.
    pub(crate) fn private_let(&mut self, name: &str, definition: &DefinitionName) {
        let report = Diagnostic::error(format!(
            "{} reads `{name}`, a `let` of `{}` that is not `pub`",
            self.reader,
            definition.name().as_str()
        ))
        .with_code(DiagnosticCode::PrivateLetReadFromAnotherDefinition);
        let report = match self.read_in {
            None => report.with_label(DiagnosticLabel::new(self.span, "this expression")),
            Some(read_in) => report
                .with_label(DiagnosticLabel::new(self.span, "this application"))
                .with_label(DiagnosticLabel::new(read_in, "read here, in the purpose")),
        };
        self.diagnostics.push(report);
    }
}

/// What each reference of a unit, by its id, stands at once its steps are
/// taken.
pub(crate) type EndStandings = HashMap<ValueCellId, Standing>;

/// The references of a unit, as the expression compiler wrote them, with
/// their steps typed against `tables`, and what each stands at. A step to a
/// private `let` of an instance whose text the unit is not is reported to
/// `reports`; the reference is kept.
pub(crate) fn typed(
    references: &[LocalReference],
    roots: &Roots<'_>,
    tables: &impl Tables,
    reports: &mut ForbiddenReads<'_>,
) -> (ReferenceTable, EndStandings) {
    let mut standings = EndStandings::new();
    let references = references
        .iter()
        .map(|reference| {
            let (root, walk) = walked(&reference.root, &reference.steps, roots, tables, reports);
            let mut steps = walk.steps;
            if reads_as_value(&reference.read, &walk.standing) {
                steps.push(PathStep::AsValue);
            }
            standings.insert(reference.id.clone(), walk.standing);
            Reference {
                id: reference.id.clone(),
                root,
                steps,
                read: read(&reference.read),
            }
        })
        .collect();
    (ReferenceTable { references }, standings)
}

/// Whether a reference read as `read`, whose walk ends at `standing`, reads
/// the `as-value` there: a value read of an instance or a collection does
/// (decision 11, PRD 5.4).
fn reads_as_value(read: &WrittenRead, standing: &Standing) -> bool {
    matches!(read, WrittenRead::Value)
        && matches!(standing, Standing::Instance(_) | Standing::Collection(_))
}

/// Report each of `missing`, the members the paths of a unit found missing,
/// that is a `let` written in the braces of the sub its path's steps reach:
/// only the members of those braces may read it. The steps are walked as
/// [`typed`] walks a reference's.
pub(crate) fn missing_reads(
    missing: &[MissingMember],
    roots: &Roots<'_>,
    tables: &impl Tables,
    reports: &mut ForbiddenReads<'_>,
) {
    for path in missing {
        let (_, walk) = walked(&path.root, &path.steps, roots, tables, reports);
        if let Some(braces) = walk.braces_at
            && braces.lets.contains(&path.member)
        {
            reports.braces_let(&path.member, &braces.sub, &braces.writer, path.span);
        }
    }
}

/// The walk of the steps `steps` from `root`.
fn walked<'w, 'd, T: Tables>(
    root: &WrittenRoot,
    steps: &[SourceStep],
    roots: &Roots<'_>,
    tables: &'w T,
    reports: &'w mut ForbiddenReads<'d>,
) -> (ReferenceRoot, Walk<'w, 'd, T>) {
    let mut walk = Walk::new(tables, reports);
    let mut steps = steps;
    let root = match root {
        WrittenRoot::Own => {
            walk.standing = Standing::Instance(roots.instance.clone());
            // A unit written in a sub's braces is its writer's text about
            // the sub's instance.
            walk.outside = roots.writer.is_some();
            ReferenceRoot::Instance
        }
        WrittenRoot::Writer => {
            let writer = roots.writer.unwrap_or_else(|| {
                panic!(
                    "a unit of `{}` reads its writer only when written in braces",
                    roots.instance.name().as_str()
                )
            });
            walk.standing = Standing::Instance(writer.clone());
            ReferenceRoot::Writer
        }
        WrittenRoot::BracesLet => {
            let instance = roots.instance.name().as_str();
            let [SourceStep::Member(name), after @ ..] = steps else {
                panic!("a read of a braces `let` of `{instance}` steps first to the `let`")
            };
            let ty = roots.braces_lets.get(name).unwrap_or_else(|| {
                panic!("`{name}` is a `let` of the braces a unit of `{instance}` is written in")
            });
            walk.steps.push(PathStep::Braces);
            walk.steps.push(PathStep::Member(identifier(name)));
            walk.standing = tables.value(roots.text, ty);
            walk.outside = true;
            steps = after;
            ReferenceRoot::Instance
        }
        WrittenRoot::Element => {
            let element = roots.element.unwrap_or_else(|| {
                panic!(
                    "a unit of `{}` reads a forall block's element only when it binds one",
                    roots.instance.name().as_str()
                )
            });
            walk.standing = match element {
                ElementOf::Instance(definition) => Standing::Instance(definition.clone()),
                ElementOf::Value(ty) => tables.value(roots.text, ty),
            };
            walk.outside = true;
            ReferenceRoot::Element
        }
        WrittenRoot::Subject => {
            let [SourceStep::Member(name), after @ ..] = steps else {
                panic!("a read of a purpose's subject steps first to the subject")
            };
            walk.standing = roots
                .subjects
                .get(name)
                .map_or(Standing::Opaque, |definition| {
                    Standing::Instance(definition.clone())
                });
            // A purpose is another definition's text (PRD D13 item 14).
            walk.outside = true;
            steps = after;
            ReferenceRoot::Subject(identifier(name))
        }
    };
    for step in steps {
        walk.step(step);
    }
    (root, walk)
}

/// The walk of `steps`, a typed reference's, from `standing`, outside the
/// instance whose text wrote them: a step to a private `let` is reported to
/// `reports`, as [`typed`] reports it. The steps are those a walk from
/// [`Standing::Opaque`] types, one to one with the steps written, so a
/// reference rooted at a subject typed `Structure` or a trait is walked
/// again from what an application binds the subject to; a step no such
/// walk types ends it.
pub(crate) fn rewalk(
    standing: Standing,
    steps: &[PathStep],
    tables: &impl Tables,
    reports: &mut ForbiddenReads<'_>,
) {
    let mut walk = Walk::new(tables, reports);
    walk.standing = standing;
    walk.outside = true;
    for step in steps {
        match step {
            PathStep::Member(name) => walk.step(&SourceStep::Member(name.as_str().to_string())),
            PathStep::Element(PathElement::Index(index)) => {
                let written = i64::try_from(*index)
                    .unwrap_or_else(|_| panic!("a typed index was written as an `i64`: {index}"));
                walk.step(&SourceStep::Index(written));
            }
            PathStep::Element(PathElement::Key(key)) => {
                walk.step(&SourceStep::Key(key.as_str().to_string()));
            }
            PathStep::Count(collection) => {
                walk.step(&SourceStep::Member(collection.as_str().to_string()));
                walk.step(&SourceStep::Count);
            }
            _ => return,
        }
    }
}

/// A sub written with braces that declare `let`s, as the last step of a walk
/// reached it.
struct BracesAt {
    sub: String,
    /// The definition whose text wrote the braces.
    writer: DefinitionName,
    lets: Vec<String>,
}

struct Walk<'w, 'd, T> {
    steps: Vec<PathStep>,
    standing: Standing,
    /// Whether the walk stands outside the instance whose text the unit is:
    /// after any step (into a sub, a collection's element or an opened
    /// value), at a forall block's element, or at the instance root of
    /// braces.
    outside: bool,
    /// The sub the last step reached, when its braces declare `let`s.
    braces_at: Option<BracesAt>,
    tables: &'w T,
    reports: &'w mut ForbiddenReads<'d>,
}

impl<'w, 'd, T: Tables> Walk<'w, 'd, T> {
    /// A walk that has taken no step, standing at what it does not see into.
    fn new(tables: &'w T, reports: &'w mut ForbiddenReads<'d>) -> Self {
        Self {
            steps: Vec::new(),
            standing: Standing::Opaque,
            outside: false,
            braces_at: None,
            tables,
            reports,
        }
    }

    /// Take `step`. A count step is the step to its collection's count
    /// cell, which stands in for the step to the collection before it.
    fn step(&mut self, step: &SourceStep) {
        self.braces_at = None;
        let standing = std::mem::replace(&mut self.standing, Standing::Opaque);
        self.standing = match (standing, step) {
            (_, SourceStep::Count) => {
                let collection = match self.steps.pop() {
                    Some(PathStep::Member(name)) => name,
                    other => {
                        panic!("a count step follows the step to its collection, not {other:?}")
                    }
                };
                self.steps.push(PathStep::Count(collection));
                Standing::Opaque
            }
            (Standing::Instance(definition), SourceStep::Member(name)) => {
                self.member(&definition, name)
            }
            (Standing::Value(definition), SourceStep::Member(name)) => {
                self.steps.push(PathStep::Open(None));
                self.outside = true;
                self.member(&definition, name)
            }
            (Standing::Collection(definition), SourceStep::Index(_) | SourceStep::Key(_)) => {
                self.steps.push(as_written(step));
                Standing::Instance(definition)
            }
            _ => {
                self.steps.push(as_written(step));
                Standing::Opaque
            }
        };
        self.outside = true;
    }

    fn member(&mut self, definition: &DefinitionName, name: &str) -> Standing {
        self.steps.push(PathStep::Member(identifier(name)));
        let Some(member) = self.tables.member(definition, name) else {
            return Standing::Opaque;
        };
        if self.outside && member.private_let {
            self.reports.private_let(name, definition);
        }
        if !member.braces_lets.is_empty() {
            self.braces_at = Some(BracesAt {
                sub: name.to_string(),
                writer: definition.clone(),
                lets: member.braces_lets,
            });
        }
        member.standing
    }
}

/// A step as written, converted one to one.
fn as_written(step: &SourceStep) -> PathStep {
    match step {
        SourceStep::Member(name) => PathStep::Member(identifier(name)),
        SourceStep::Index(index) => PathStep::Element(PathElement::Index(
            u64::try_from(*index)
                .unwrap_or_else(|_| panic!("a path's written index is a literal >= 0: {index}")),
        )),
        SourceStep::Key(key) => PathStep::Element(PathElement::Key(PathKey::new(key.as_str()))),
        SourceStep::Count => unreachable!("a count step is typed with the step before it"),
    }
}

fn read(read: &WrittenRead) -> ReferenceRead {
    match read {
        WrittenRead::Value => ReferenceRead::Value,
        WrittenRead::Presence => ReferenceRead::Presence,
        WrittenRead::Query(query) => ReferenceRead::Query(match query {
            StructuralQuery::Children => InstanceQuery::Children,
            StructuralQuery::Members => InstanceQuery::Members,
            StructuralQuery::Descendants => InstanceQuery::Descendants,
        }),
        WrittenRead::ArgumentUnknown { parameter } => ReferenceRead::ArgumentUnknown {
            parameter: identifier(parameter),
        },
    }
}
