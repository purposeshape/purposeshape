//! What a path argument's path names (docs/prds/solve-on-the-core.md D18,
//! leaf ψ₃ #12085): every hop is a single sub, not `priv`, of the definition
//! the previous hop reaches, the first hop a sub of the definition of the
//! instance the braces are written on; the last name is a parameter,
//! whatever its default. Its hops are looked up in other definitions'
//! tables, which exist only once every table is lowered, so each path is
//! recorded as its table is lowered and resolved in
//! `definition_units::finish`, as [`crate::argument_names`] does for one
//! name. A sub a trait declares is lowered in the table of each definition
//! that conforms, and a generic's in each specialisation's, so the error at
//! a hop is reported once (`specialisation_reports::report_unrepeated`).
//!
//! Each hop takes every declaration of its name in the table, top level or
//! in a branch, so a sub written under a guard, or in a `where` branch, is a
//! hop. A hop whose sub's type gives no definition stops the walk with no
//! report: the report that its type gives none covers it. Each failure has a
//! code of its own, labelled at the failing hop: [`DiagnosticCode`]'s
//! `PathHopNamesNoMember`, `PathHopNotASingleSub`, `PathHopPrivateSub`,
//! `PathHopCollectionNotAccepted` and `PathLastNameIsLet`; a last name that
//! is neither a parameter nor a `let` is `SubArgumentNamesNoParameter`, by
//! the test a one-name argument meets.
//!
//! Before that, while a table is lowered, [`parameter_type`] gives the type
//! an argument's unit is expected to have, a one-name argument's and a
//! path's alike, from the existing compile's templates.

use reify_core::{DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type};

use crate::definition_scope::template_cell_type;
use crate::module_context::{ModuleSet, SubTarget};
use crate::unit::WrittenInstance;

/// The declared type of the parameter the names `names` reach, written in
/// the braces or the call of an instance of `target`: one name is a
/// parameter of `target`; for a path, each name but the last is a single
/// sub of the definition the previous name reaches, by its existing-compile
/// template, read in the module that declares that definition. `None`
/// where a name does not resolve so, a hop of a generic or collection sub
/// included, or the last name is no cell of the definition reached, or its
/// type is [`Type::Error`]. Whether a path is a fault is judged once every
/// table exists ([`PathArguments::check`]), where a hop is looked for in
/// every declaration of its name; a path this walk gives up on compiles its
/// unit with no expected type. A claim is not solved as this type but as the
/// one its record holds ([`crate::ClaimHops::value_type`]), from the tables.
pub(crate) fn parameter_type(
    target: &SubTarget<'_>,
    names: &[&str],
    modules: &ModuleSet<'_, '_>,
) -> Option<Type> {
    let (last, hops) = names.split_last()?;
    let mut definition = target.name.clone();
    let mut template = target.template;
    for hop in hops {
        let sub = template
            .sub_components
            .iter()
            .find(|sub| sub.name == *hop)
            .filter(|sub| !sub.is_collection && sub.type_args.is_empty())?;
        let next = modules
            .module(definition.module())?
            .sub_target(&sub.structure_name)?;
        if !next.template.type_params.is_empty() {
            return None;
        }
        definition = next.name;
        template = next.template;
    }
    template_cell_type(template, last)
        .filter(|ty| **ty != Type::Error)
        .cloned()
}

/// The paths the subs and keyed entries of one table write, each for the
/// definition its instance resolves to.
#[derive(Default)]
pub(crate) struct PathArguments {
    written: Vec<WrittenPath>,
}

/// One path, as written for the instance of a definition.
struct WrittenPath {
    /// The sub, or the collection the entry is of, as written.
    instance: String,
    /// The definition the instance is of: where the first hop is looked for.
    definition: DefinitionName,
    /// The path as written, its hops joined by `.`.
    text: String,
    /// Each hop's name and where it is written, in source order; two or more.
    hops: Vec<(String, SourceSpan)>,
}

impl PathArguments {
    /// Records each assignment `instance` writes by path for an instance of
    /// `definition`, guarded or not, in source order.
    pub(crate) fn record(&mut self, instance: &WrittenInstance<'_>, definition: &DefinitionName) {
        self.written.extend(
            instance
                .assignments
                .iter()
                .filter(|(path, _, _)| path.as_name().is_none())
                .map(|(path, _, _)| WrittenPath {
                    instance: instance.of.to_string(),
                    definition: definition.clone(),
                    text: path.to_string(),
                    hops: path
                        .hops()
                        .iter()
                        .map(|hop| (hop.name.clone(), hop.span))
                        .collect(),
                }),
        );
    }

    /// The error of each recorded path that does not resolve, into
    /// `diagnostics` in recorded order. `declared` answers what a
    /// definition's table declares under a name; `None` for a definition
    /// with no table, which is not looked into.
    pub(crate) fn check<'t>(
        self,
        declared: impl Fn(&DefinitionName, &str) -> Option<Declared<'t>>,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        for path in &self.written {
            path.walk(&path.definition, 0, &declared, diagnostics);
        }
    }
}

/// What a definition's table declares under one name, as a path reads it:
/// every member of that name at its top level, then in each branch, nested
/// ones included; a sub's braces and a port's body are not looked in. Which
/// member is what is decided by `hop_declarations::declared`, the one rule
/// every reader of a path follows it by.
pub(crate) struct Declared<'t> {
    /// Whether a `param` declares the name, by `MemberTable::declares_parameter`.
    pub(crate) parameter: bool,
    /// Each member declaring it, in that order.
    pub(crate) members: Vec<Declaration<'t>>,
}

/// What a member a path names is, as a hop.
pub(crate) enum Declaration<'t> {
    /// A single sub, not `priv`, of this definition: the walk goes on in it.
    Sub(&'t DefinitionName),
    /// A single sub whose type gives no definition: the walk stops, silent.
    Unresolved,
    /// A `priv` sub.
    PrivateSub,
    /// A list or keyed collection, in these words.
    Collection(&'static str),
    /// A `let`.
    Let,
    /// Any other member, in these words: a parameter, a port, ...
    NotASub(&'static str),
}

impl WrittenPath {
    /// Resolves the hop at `at` in `definition`'s table, then the hops after
    /// it in each definition it reaches, reporting each failure.
    fn walk<'t>(
        &self,
        definition: &DefinitionName,
        at: usize,
        declared_in: &impl Fn(&DefinitionName, &str) -> Option<Declared<'t>>,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let (name, _) = &self.hops[at];
        let Some(declared) = declared_in(definition, name) else {
            return;
        };
        if at + 1 == self.hops.len() {
            if declared.parameter {
                return;
            }
            let report = if declared
                .members
                .iter()
                .any(|member| matches!(member, Declaration::Let))
            {
                self.last_name_is_let(definition)
            } else {
                self.names_no_parameter(definition)
            };
            diagnostics.push(report);
            return;
        }
        if declared.members.is_empty() {
            diagnostics.push(self.error(
                at,
                format!(
                    "passes through `{name}`, but `{}` has no member of that name",
                    words(definition)
                ),
                DiagnosticCode::PathHopNamesNoMember,
            ));
            return;
        }
        for member in declared.members {
            match member {
                Declaration::Sub(next) => self.walk(next, at + 1, declared_in, diagnostics),
                Declaration::Unresolved => {}
                Declaration::PrivateSub => diagnostics.push(self.error(
                    at,
                    format!(
                        "passes through `{name}`, a `priv` sub of `{}`, which is not seen from \
                         outside its instance",
                        words(definition)
                    ),
                    DiagnosticCode::PathHopPrivateSub,
                )),
                Declaration::Collection(collection) => diagnostics.push(self.error(
                    at,
                    format!(
                        "passes through `{name}`, {collection} of `{}`: a path through a list or \
                         keyed collection is not accepted yet (#12090); name each element as a \
                         sub of its own and write the path through that sub",
                        words(definition)
                    ),
                    DiagnosticCode::PathHopCollectionNotAccepted,
                )),
                Declaration::Let => {
                    diagnostics.push(self.not_a_single_sub(at, "a `let`", definition))
                }
                Declaration::NotASub(what) => {
                    diagnostics.push(self.not_a_single_sub(at, what, definition))
                }
            }
        }
    }

    /// The error that the path's hop `at`, in `definition`, is `what`.
    fn not_a_single_sub(&self, at: usize, what: &str, definition: &DefinitionName) -> Diagnostic {
        let name = &self.hops[at].0;
        self.error(
            at,
            format!(
                "passes through `{name}`, {what} of `{}`: every hop of a path is a single sub, \
                 and a value held in a member cannot be reached into",
                words(definition)
            ),
            DiagnosticCode::PathHopNotASingleSub,
        )
    }

    /// The error that the path, at its hop `at`, `says`.
    fn error(&self, at: usize, says: String, code: DiagnosticCode) -> Diagnostic {
        Diagnostic::error(format!(
            "the path `{}` in the braces of `{}` {says}",
            self.text, self.instance
        ))
        .with_code(code)
        .with_label(DiagnosticLabel::new(self.hops[at].1, "this hop"))
    }

    fn last_name_is_let(&self, definition: &DefinitionName) -> Diagnostic {
        let last = self.hops.len() - 1;
        let says = format!(
            "ends at `{}`, a `let` of `{}`: a `let` cannot be set from outside",
            self.hops[last].0,
            words(definition)
        );
        self.error(last, says, DiagnosticCode::PathLastNameIsLet)
    }

    /// The error of a last name that is neither a parameter nor a `let`, as
    /// `argument_names` words a one-name argument's.
    fn names_no_parameter(&self, definition: &DefinitionName) -> Diagnostic {
        let (_, span) = self.hops[self.hops.len() - 1];
        Diagnostic::error(format!(
            "the sub `{}` gives an argument to `{}`, which is not a parameter of `{}`",
            self.instance,
            self.text,
            words(definition)
        ))
        .with_code(DiagnosticCode::SubArgumentNamesNoParameter)
        .with_label(DiagnosticLabel::new(span, "this name"))
    }
}

fn words(definition: &DefinitionName) -> &str {
    definition.name().as_str()
}
