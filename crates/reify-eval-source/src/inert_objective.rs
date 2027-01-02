//! An objective that reads no unknown anywhere is an error, `ObjectiveInert`
//! (docs/solve-specification.md 2.8, "The reports";
//! docs/prds/solve-on-the-core.md 5.7; leaf ψ₅, #12089): there is nothing it
//! could choose. The old compile's pass raises it too
//! (`reify-compiler`, `post_passes/inert_objective.rs`), on its own output
//! and where nothing may inherit the objective; nothing is inherited here
//! (ruled 2026-12-13), so that reason to stay silent is gone.
//!
//! It is raised only on a proof, since a false one would refuse a legal
//! source:
//!
//! - the definition is private to its module and writes the line itself. Of a
//!   `pub` one, a module not yet written may give a parameter `auto`;
//! - everything the line reads was followed ([`crate::direct_reads`]), it
//!   names a cell, and it reads no unknown;
//! - no line of the program hands a value by path into what it reads;
//! - no use of the definition gives a parameter it reads an unknown: not
//!   `auto`, by name, by path or in a constructor call, and not an argument
//!   that reads an unknown, since an objective follows one through the value
//!   it is part of (ruled 2026-12-15, the sixth smaller point). An argument
//!   that reads a parameter of the writer's own is followed to the writer's
//!   uses in turn;
//! - no use the program writes makes its being there follow an unknown: an
//!   objective is under what decides whether its instance is there, a sub's
//!   guard or a collection's count, as it is under its own guard.

use std::collections::HashSet;

use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, ModuleName, PathName, PathStep,
};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction};

use crate::claim_lines::place_text;
use crate::definition_list::{Definition, DefinitionForm};
use crate::direct_reads::{DirectReads, Line, Reads, lines};
use crate::hop_declarations::next_definitions;
use crate::made_reads::{read_steps, references_in};
use crate::member_kind::MemberKind;
use crate::member_table::{CollectionMember, MemberOrigin, MemberTable};
use crate::objective_reports::braces_objective;
use crate::reference_table::{ReferenceRead, ReferenceRoot};
use crate::table_affects::Source;
use crate::table_walk::{Written, own_units, placement_unit, written_instances};
use crate::unit::{Argument, ArgumentScope, Unit};
use crate::unit_id::UnitId;

/// An error for each objective of `program` that reads no unknown anywhere.
pub(crate) fn reports<'d>(program: &'d [Definition], reads: &DirectReads<'d>) -> Vec<Diagnostic> {
    let uses = Uses::new(program, reads);
    let private = program
        .iter()
        .filter(|definition| !definition.marks.public)
        .filter(|definition| definition.form == DefinitionForm::Structure);
    private
        .flat_map(lines)
        .filter_map(|line| report(&line, &uses, reads))
        .collect()
}

/// The error of the objective `line`, where it is proved to read no unknown.
fn report<'d>(line: &Line<'d>, uses: &Uses<'_, 'd>, reads: &DirectReads<'d>) -> Option<Diagnostic> {
    let objective = line.member.objective.as_ref()?;
    let unit = line.definition.units.get(line.member.unit?);
    if line.member.origin != MemberOrigin::Own {
        return None;
    }
    let read = reads.of_line(line);
    let named = named(unit);
    if !read.followed
        || !read.unknowns.is_empty()
        || named.is_empty()
        || handed_into(line)
        || read
            .parameters
            .iter()
            .any(|parameter| uses.give_an_unknown(line.definition, parameter, &mut HashSet::new()))
        || uses.are_there_by_an_unknown(line.definition, &mut HashSet::new())
    {
        return None;
    }
    let it = if named.len() == 1 { "it" } else { "them" };
    let definition = line.definition.name.name().as_str();
    let change = match read.parameters.first() {
        Some(parameter) => format!(
            "write `{} = auto` where `{definition}` is used, or declare it `auto`, or remove the \
             objective",
            parameter.as_str()
        ),
        None => "declare a value it reads `auto`, or remove the objective".to_string(),
    };
    let message = format!(
        "`{}` reads no unknown: no `auto` is written for {}, and no use in the module gives {it} \
         one; {change}",
        objective.line,
        named.join(", ")
    );
    Some(
        Diagnostic::error(message)
            .with_code(DiagnosticCode::ObjectiveInert)
            .with_label(DiagnosticLabel::new(unit.span, "reads no unknown")),
    )
}

/// The cells `unit` names, as its text does, each once.
fn named(unit: &Unit) -> Vec<String> {
    let mut named = Vec::new();
    for id in references_in(&unit.tree) {
        let Some(reference) = unit.references.get(id) else {
            continue;
        };
        if reference.read != ReferenceRead::Value {
            continue;
        }
        for steps in read_steps(&unit.tree, reference) {
            let steps: Vec<PathStep> = steps
                .into_iter()
                .filter(|step| {
                    !matches!(
                        step,
                        PathStep::Braces | PathStep::AsValue | PathStep::Open(None)
                    )
                })
                .collect();
            let of = match reference.root {
                ReferenceRoot::Writer => "self.",
                _ => "",
            };
            if matches!(steps.first(), Some(PathStep::Member(_))) {
                let text = format!("{of}{}", place_text(&steps));
                if !named.contains(&text) {
                    named.push(text);
                }
            }
        }
    }
    named
}

/// Whether a line of the program hands a value by path into an instance the
/// objective `line` reads, in any form its own instance takes.
fn handed_into(line: &Line<'_>) -> bool {
    let objective = |table: &MemberTable| {
        table.affects_by_handed().records().any(|affects| {
            let objective = &affects.objectives[line.number];
            let terms = objective.terms.iter().flat_map(|term| &term.sources);
            terms.chain(&objective.reads_directly).any(is_handed)
        })
    };
    let members = &line.definition.members;
    let Some(braces) = &line.braces else {
        return objective(members);
    };
    let steps = braces.steps();
    let mut records = members.affects_by_handed().records();
    records.any(|affects| {
        let terms = braces_objective(affects, &steps, line.number);
        terms.into_iter().flatten().flatten().any(is_handed)
    }) || braces.written.braces.is_some_and(objective)
}

fn is_handed(source: &Source) -> bool {
    matches!(source, Source::Handed(_))
}

/// A definition by its name without type arguments: a use of one
/// specialisation is a use of its generic's line.
type Bare<'d> = (Option<&'d ModuleName>, &'d PathName);

fn bare(name: &DefinitionName) -> Bare<'_> {
    (name.module(), name.name())
}

/// Where the instances of the definitions of a program are written, and
/// what each is given.
struct Uses<'r, 'd> {
    reads: &'r DirectReads<'d>,
    given: Vec<Given<'d>>,
    /// The guards of the subs and collections, and the counts of the lists,
    /// by what each declares an instance of.
    present: Vec<Use<'d>>,
    /// Each definition an instance is declared of, with the one that
    /// declares it.
    declared_in: Vec<(Bare<'d>, &'d Definition)>,
    calls: Vec<Use<'d>>,
}

/// What a definition writes that decides `parameter` of an instance of
/// `receiver`: an argument's value, or the guard it is under.
struct Given<'d> {
    receiver: Bare<'d>,
    parameter: &'d PathName,
    writer: &'d Definition,
    text: Text<'d>,
}

/// What gives a parameter its value.
enum Text<'d> {
    /// `auto`, or a value the pass does not read.
    Unknown,
    /// The unit, in the writer's own text or in the braces it writes.
    Unit(UnitId, Option<Written<'d>>),
}

/// A unit of `writer` that decides whether an instance of `receiver` is
/// there, or that may make one by a constructor call, its own or one in a
/// function it reaches.
struct Use<'d> {
    receiver: Bare<'d>,
    writer: &'d Definition,
    text: Text<'d>,
}

impl<'r, 'd> Uses<'r, 'd> {
    fn new(program: &'d [Definition], reads: &'r DirectReads<'d>) -> Self {
        let mut uses = Self {
            reads,
            given: Vec::new(),
            present: Vec::new(),
            declared_in: Vec::new(),
            calls: Vec::new(),
        };
        for writer in program {
            uses.record_arguments(writer);
            uses.record_presence(writer);
            uses.record_calls(writer);
        }
        uses
    }

    /// Records the arguments `writer` writes for the instances it declares
    /// and, by path, for those below them.
    fn record_arguments(&mut self, writer: &'d Definition) {
        for line in lines(writer) {
            if let Some(connector) = line.member.connector() {
                for argument in &connector.arguments {
                    let text = match argument.unit {
                        Some(unit)
                            if argument.written == ArgumentScope::Call && line.braces.is_none() =>
                        {
                            Text::Unit(unit, None)
                        }
                        _ => Text::Unknown,
                    };
                    self.given.push(Given {
                        receiver: bare(&connector.definition),
                        parameter: &argument.parameter,
                        writer,
                        text,
                    });
                }
            }
            if line.braces.is_some() {
                continue;
            }
            for written in written_instances(line.member) {
                let Some(target) = self.reads.declared(written.target) else {
                    continue;
                };
                for argument in written.arguments {
                    self.record_argument(writer, &written, argument, target);
                }
                for path in written.path_arguments {
                    let mut receivers = vec![target];
                    for hop in &path.through {
                        let next = receivers.iter().flat_map(|receiver| {
                            next_definitions(receiver, hop, |name| self.reads.definition(name))
                                .unwrap_or_default()
                        });
                        receivers = next.map(|next| next.definition).collect();
                    }
                    for receiver in receivers {
                        self.record_argument(writer, &written, &path.argument, receiver);
                    }
                }
            }
        }
    }

    fn record_argument(
        &mut self,
        writer: &'d Definition,
        written: &Written<'d>,
        argument: &'d Argument,
        receiver: &'d Definition,
    ) {
        let braces = (argument.written == ArgumentScope::Braces).then(|| written.clone());
        let value = match argument.unit {
            Some(unit) => Text::Unit(unit, braces),
            None => Text::Unknown,
        };
        // Which value holds follows the guard, so what it reads counts too.
        let guard = argument.guard.map(|guard| match guard.unit {
            Some(unit) => Text::Unit(unit, Some(written.clone())),
            None => Text::Unknown,
        });
        let given = [value].into_iter().chain(guard).map(|text| Given {
            receiver: bare(&receiver.name),
            parameter: &argument.parameter,
            writer,
            text,
        });
        self.given.extend(given);
    }

    /// Records what decides whether each instance `writer` declares is there,
    /// and how many elements its lists have.
    fn record_presence(&mut self, writer: &'d Definition) {
        let lines: Vec<Line<'d>> = lines(writer)
            .into_iter()
            .filter(|line| line.braces.is_none())
            .collect();
        for line in &lines {
            let declares = matches!(line.member.kind, MemberKind::Sub | MemberKind::Collection);
            let target = self.reads.declared(&line.member.declared_type);
            let Some(target) = target.filter(|_| declares) else {
                continue;
            };
            let counts = lines.iter().filter_map(|count| {
                let Some(CollectionMember::Count { collection }) = &count.member.collection else {
                    return None;
                };
                let of_it = line.member.name.as_ref() == Some(collection);
                of_it.then(|| count.member.unit.into_iter().chain(count.guards()))
            });
            let units = line.guards().into_iter().chain(counts.flatten());
            self.present.extend(units.map(|unit| Use {
                receiver: bare(&target.name),
                writer,
                text: Text::Unit(unit, None),
            }));
            self.declared_in.push((bare(&target.name), writer));
        }
    }

    /// Records the units of `writer` that make an instance by a constructor
    /// call, each with every definition it may make one of.
    fn record_calls(&mut self, writer: &'d Definition) {
        let texts = texts(writer);
        for (id, unit) in writer.units.iter() {
            let own = unit.sites.iter().map(|site| bare(&site.definition));
            let reached = unit.functions.iter().flat_map(|function| {
                made_by(function)
                    .into_iter()
                    .filter_map(|text| self.reads.named_by(text))
                    .map(|definition| bare(&definition.name))
            });
            let mut made: Vec<Bare<'d>> = own.chain(reached).collect();
            made.dedup();
            for receiver in made {
                let found = texts.iter().find(|(held, _)| *held == id);
                self.calls.push(Use {
                    receiver,
                    writer,
                    text: match found {
                        Some((_, braces)) => Text::Unit(id, braces.clone()),
                        None => Text::Unknown,
                    },
                });
            }
        }
    }

    /// Whether some use of `definition` may give its parameter `parameter` an
    /// unknown. `asked` holds the questions already being answered, so that a
    /// ring of uses ends.
    fn give_an_unknown(
        &self,
        definition: &'d Definition,
        parameter: &PathName,
        asked: &mut HashSet<(Bare<'d>, PathName)>,
    ) -> bool {
        if definition.marks.public || definition.form != DefinitionForm::Structure {
            return true;
        }
        let receiver = bare(&definition.name);
        if !asked.insert((receiver, parameter.clone())) {
            return false;
        }
        let given = self
            .given
            .iter()
            .filter(|given| given.receiver == receiver && given.parameter == parameter)
            .map(|given| (given.writer, &given.text));
        let calls = self
            .calls
            .iter()
            .filter(|call| call.receiver == receiver)
            .map(|call| (call.writer, &call.text));
        given
            .chain(calls)
            .any(|(writer, text)| self.may_be_an_unknown(writer, text, asked))
    }

    /// Whether an instance of `definition` may be there by an unknown, in a
    /// use the program writes; `asked` holds the definitions already asked
    /// of.
    fn are_there_by_an_unknown(
        &self,
        definition: &'d Definition,
        asked: &mut HashSet<Bare<'d>>,
    ) -> bool {
        let receiver = bare(&definition.name);
        if !asked.insert(receiver) {
            return false;
        }
        let of_it = |call: &&Use<'d>| call.receiver == receiver;
        let decided = self.present.iter().chain(&self.calls).filter(of_it);
        let mut decided = decided.map(|call| (call.writer, &call.text));
        decided.any(|(writer, text)| self.may_be_an_unknown(writer, text, &mut HashSet::new()))
            || self
                .declared_in
                .iter()
                .filter(|(declared, _)| *declared == receiver)
                .any(|(_, writer)| self.are_there_by_an_unknown(writer, asked))
    }

    /// Whether the value `text`, which `writer` writes, reads an unknown, or
    /// may.
    fn may_be_an_unknown(
        &self,
        writer: &'d Definition,
        text: &Text<'d>,
        asked: &mut HashSet<(Bare<'d>, PathName)>,
    ) -> bool {
        let Text::Unit(unit, braces) = text else {
            return true;
        };
        let Reads {
            unknowns,
            parameters,
            followed,
        } = self
            .reads
            .beside_what_it_makes(writer, braces.as_ref(), *unit);
        !followed
            || !unknowns.is_empty()
            || parameters
                .iter()
                .any(|parameter| self.give_an_unknown(writer, parameter, asked))
    }
}

/// The units of `definition`'s text whose place the pass knows, each with
/// the sub or keyed entry whose braces write it.
fn texts(definition: &Definition) -> Vec<(UnitId, Option<Written<'_>>)> {
    let mut found = Vec::new();
    for line in lines(definition) {
        let braces = line.braces.as_ref().map(|braces| &braces.written);
        let own = own_units(line.member).chain(placement_unit(line.member));
        found.extend(own.map(|unit| (unit, braces.cloned())));
        if line.member.kind == MemberKind::AppliedConstraintDefinition {
            let units = line.member.arguments.iter().filter_map(|a| a.unit);
            found.extend(units.map(|unit| (unit, braces.cloned())));
        }
        if braces.is_some() {
            continue;
        }
        for written in written_instances(line.member) {
            let by_path = written.path_arguments.iter().map(|path| &path.argument);
            for argument in written.arguments.iter().chain(by_path) {
                let in_braces = || Some(written.clone());
                let scope = match argument.written {
                    ArgumentScope::Call => None,
                    ArgumentScope::Braces => in_braces(),
                };
                found.extend(argument.unit.map(|unit| (unit, scope)));
                let guard = argument.guard.and_then(|guard| guard.unit);
                found.extend(guard.map(|unit| (unit, in_braces())));
            }
        }
    }
    found
}

/// The definitions `function`'s body makes an instance of by a constructor
/// call, as it names each.
fn made_by(function: &CompiledFunction) -> Vec<&str> {
    let mut made = Vec::new();
    let body = &function.body;
    for (_, binding) in &body.let_bindings {
        constructed(binding, &mut made);
    }
    constructed(&body.result_expr, &mut made);
    made
}

fn constructed<'t>(tree: &'t CompiledExpr, made: &mut Vec<&'t str>) {
    if let CompiledExprKind::StructureInstanceCtor { type_name, .. } = &tree.kind {
        made.push(type_name);
    }
    tree.for_each_child(&mut |child| constructed(child, made));
}
