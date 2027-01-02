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
//!   it is part of (ruled 2026-12-15, the sixth smaller point), nor one that
//!   makes an instance holding one, which is part of its value. The placement
//!   of a sub given a geometry value moves that value, so it counts as the
//!   argument does. An argument that reads a parameter of the writer's own is
//!   followed to the writer's uses in turn;
//! - no use the program writes makes its being there follow an unknown: an
//!   objective is under what decides whether its instance is there, as it is
//!   under its own guard. That is one rule for a sub, a collection's element,
//!   a connector and an instance a constructor call makes, in a `let`, an
//!   argument, a default or a function: an instance is there by the guards
//!   over the text that makes it, a list's count and what a forall block
//!   ranges over among them, and where the instance writing that text is
//!   there; made in an argument, where the instance given the argument is
//!   there too. An instance a forall block may make that no table lists
//!   ([`crate::unseen_instances`]) may be there by anything, and be given
//!   anything.

use std::collections::HashSet;

use reify_core::{
    DefinitionName, Diagnostic, DiagnosticCode, DiagnosticLabel, ModuleName, PathName, PathStep,
};
use reify_ir::{CompiledExpr, CompiledExprKind, CompiledFunction};

use crate::claim_lines::place_text;
use crate::definition_list::{Definition, DefinitionForm};
use crate::direct_reads::{DirectReads, Line, PlacedUnit, Reads, lines};
use crate::hop_declarations::next_definitions;
use crate::made_reads::{read_steps, references_in};
use crate::member_kind::MemberKind;
use crate::member_table::{CollectionMember, MemberOrigin, MemberTable};
use crate::objective_reports::braces_objective;
use crate::reference_table::{ReferenceRead, ReferenceRoot};
use crate::sub_placement::At;
use crate::table_affects::Source;
use crate::table_walk::{
    Written, named as members_named, own_units, placement_unit, written_instances,
};
use crate::unit::{Argument, ArgumentScope, PathArgument, Unit};
use crate::unseen_instances::UnseenInstances;

/// An error for each objective of `program` that reads no unknown anywhere;
/// `unseen` are the instances its forall blocks may make that no table lists.
pub(crate) fn reports<'d>(
    program: &'d [Definition],
    unseen: &UnseenInstances,
    reads: &DirectReads<'d>,
) -> Vec<Diagnostic> {
    let uses = Uses::new(program, unseen, reads);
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
        || given_by_uses(&read)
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

/// The parameters whose value, or whose part in placing a geometry value,
/// `read` takes from what an instance's writer gives.
fn given_by_uses<'r>(read: &'r Reads<'_>) -> impl Iterator<Item = &'r PathName> {
    read.parameters.iter().chain(&read.placed_by)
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
            if matches!(
                steps.first(),
                Some(PathStep::Member(_) | PathStep::Count(_))
            ) {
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
    let mut records = members.affects_by_handed().records();
    records.any(|affects| {
        let terms = braces_objective(affects, braces, line.number);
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
    unseen: &'r UnseenInstances,
    given: Vec<Given<'d>>,
    /// What the text that makes an instance is there by ([`there_by`]), and
    /// for a list what its count reads, by the definition it is of.
    present: Vec<Use<'d>>,
    /// Each definition some text makes an instance of, with each definition
    /// such an instance is there only with an instance of: the one whose text
    /// it is, and for one made in an argument each the argument is given to.
    declared_in: Vec<(Bare<'d>, &'d Definition)>,
    /// The units that may make an instance by a constructor call.
    calls: Vec<Use<'d>>,
}

/// What a definition writes that decides `parameter` of an instance of
/// `receiver`: an argument's value, the guard it is under, or for a geometry
/// value the placement of a sub it is handed down to.
struct Given<'d> {
    receiver: Bare<'d>,
    parameter: &'d PathName,
    writer: &'d Definition,
    text: Text<'d>,
}

/// What gives a parameter its value, or decides whether an instance is
/// there.
#[derive(Clone)]
enum Text<'d> {
    /// `auto`, or a value the pass does not read.
    Unknown,
    /// A unit of the writer's.
    Unit(PlacedUnit<'d>),
    /// A unit of the writer's that makes an instance the question is about,
    /// so it counts by what it gives that instance and chooses it by.
    Call(PlacedUnit<'d>),
    /// What the forall block this line of the writer's is ranges over, which
    /// decides how often what it writes is there.
    Range(Line<'d>),
}

/// What `writer` writes that decides whether an instance of `receiver` is
/// there: what the text that makes it is there by, a list's count, or the unit
/// that may make it by a constructor call, its own or one in a function it
/// reaches, which may choose whether it does.
struct Use<'d> {
    receiver: Bare<'d>,
    writer: &'d Definition,
    text: Text<'d>,
}

/// A unit of a definition's text that may make an instance, where the pass
/// knows its place.
struct PlacedText<'d> {
    unit: PlacedUnit<'d>,
    /// What it is there by: what its line is, and for an argument its own
    /// guard.
    there_by: Vec<Text<'d>>,
    /// The definitions of the instances it is an argument for.
    given_to: Vec<&'d Definition>,
}

impl<'r, 'd> Uses<'r, 'd> {
    fn new(
        program: &'d [Definition],
        unseen: &'r UnseenInstances,
        reads: &'r DirectReads<'d>,
    ) -> Self {
        let mut uses = Self {
            reads,
            unseen,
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
                            Text::Unit(PlacedUnit { unit, braces: None })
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
                    self.record_placement(writer, written.at, argument, target);
                }
                for path in written.path_arguments {
                    self.record_placements_on_the_way(writer, &written, path, target);
                    for receiver in self.receivers(target, path) {
                        self.record_argument(writer, &written, &path.argument, receiver);
                    }
                }
            }
        }
    }

    /// The definitions of the instances the argument `path`, written by path
    /// for an instance of `target`, is for: one by each way its hops are
    /// declared.
    fn receivers(&self, target: &'d Definition, path: &PathArgument) -> Vec<&'d Definition> {
        self.reached(target, &path.through)
    }

    /// The definitions of the instances `through`, the hops of a path, leads
    /// to from an instance of `target`.
    fn reached(&self, target: &'d Definition, through: &[PathName]) -> Vec<&'d Definition> {
        let mut receivers = vec![target];
        for hop in through {
            let next = receivers.iter().flat_map(|receiver| {
                next_definitions(receiver, hop, |name| self.reads.definition(name))
                    .unwrap_or_default()
            });
            receivers = next.map(|next| next.definition).collect();
        }
        receivers
    }

    /// Records the placement `at`, which `writer` writes, of a sub that
    /// `argument` is handed down through, where its parameter of `receiver`
    /// is a geometry value, which the placement re-expresses in the sub's
    /// frame.
    fn record_placement(
        &mut self,
        writer: &'d Definition,
        at: Option<&'d At>,
        argument: &'d Argument,
        receiver: &'d Definition,
    ) {
        let parameter = &argument.parameter;
        let mut declared = members_named(&receiver.members, parameter).into_iter();
        let Some(at) = at.filter(|_| declared.any(|it| it.kind == MemberKind::GeometryMember))
        else {
            return;
        };
        let text = match at {
            At::Pose(Some(unit)) => Text::Unit(PlacedUnit {
                unit: *unit,
                braces: None,
            }),
            At::Pose(None) | At::Auto(_) => Text::Unknown,
        };
        self.given.push(Given {
            receiver: bare(&receiver.name),
            parameter,
            writer,
            text,
        });
    }

    /// Records, as [`Uses::record_placement`] does, the placement of each sub
    /// the argument `path`, written for the instance `written` of `target`,
    /// passes through, that one's first.
    fn record_placements_on_the_way(
        &mut self,
        writer: &'d Definition,
        written: &Written<'d>,
        path: &'d PathArgument,
        target: &'d Definition,
    ) {
        for receiver in self.receivers(target, path) {
            self.record_placement(writer, written.at, &path.argument, receiver);
            for hops in 0..path.through.len() {
                let (before, hop) = (&path.through[..hops], &path.through[hops]);
                for holder in self.reached(target, before) {
                    for sub in members_named(&holder.members, hop) {
                        self.record_placement(holder, sub.at.as_ref(), &path.argument, receiver);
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
        // Which value holds follows the guard, so what it reads counts too.
        let guard = guard_of(argument, written);
        let value = value_of(argument, written);
        let given = [value].into_iter().chain(guard).map(|text| Given {
            receiver: bare(&receiver.name),
            parameter: &argument.parameter,
            writer,
            text,
        });
        self.given.extend(given);
    }

    /// Records what decides whether each instance a line of `writer` declares
    /// is there: a sub, a collection's elements, with how many a list has, and
    /// a connector.
    fn record_presence(&mut self, writer: &'d Definition) {
        let lines = lines(writer);
        for line in &lines {
            let member = line.member;
            if let Some(connector) = member.connector() {
                self.record_there_by(bare(&connector.definition), writer, there_by(line));
            }
            let declares = matches!(member.kind, MemberKind::Sub | MemberKind::Collection);
            let target = self.reads.declared(&member.declared_type);
            let Some(target) = target.filter(|_| declares && line.braces.is_none()) else {
                continue;
            };
            let counts = lines.iter().filter(|count| {
                matches!(
                    &count.member.collection,
                    Some(CollectionMember::Count { collection })
                        if member.name.as_ref() == Some(collection)
                )
            });
            let counts = counts.flat_map(|count| {
                let unit = count.member.unit.into_iter();
                let unit = unit.map(|unit| PlacedUnit { unit, braces: None });
                unit.map(Text::Unit).chain(there_by(count))
            });
            self.record_there_by(bare(&target.name), writer, there_by(line).chain(counts));
        }
    }

    /// Records that an instance of `receiver` that text of `writer` makes is
    /// there by `there_by`, where an instance of `writer` is.
    fn record_there_by(
        &mut self,
        receiver: Bare<'d>,
        writer: &'d Definition,
        there_by: impl Iterator<Item = Text<'d>>,
    ) {
        self.present.extend(there_by.map(|text| Use {
            receiver,
            writer,
            text,
        }));
        self.declared_in.push((receiver, writer));
    }

    /// Records the units of `writer` that make an instance by a constructor
    /// call, each with every definition it may make one of, and what decides
    /// whether that instance is there.
    fn record_calls(&mut self, writer: &'d Definition) {
        let texts = self.texts(writer);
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
            let held = texts.iter().find(|held| held.unit.unit == id);
            for receiver in made {
                let text = held.map_or(Text::Unknown, |held| Text::Call(held.unit.clone()));
                self.calls.push(Use {
                    receiver,
                    writer,
                    text,
                });
                if let Some(held) = held {
                    self.record_there_by(receiver, writer, held.there_by.iter().cloned());
                    let given_to = held.given_to.iter();
                    self.declared_in
                        .extend(given_to.map(|given_to| (receiver, *given_to)));
                }
            }
        }
    }

    /// The units of `writer`'s text whose place the pass knows.
    fn texts(&self, writer: &'d Definition) -> Vec<PlacedText<'d>> {
        let mut found = Vec::new();
        for line in lines(writer) {
            let braces = line.braces.as_ref().map(|braces| &braces.written);
            let applied = line.member.kind == MemberKind::AppliedConstraintDefinition;
            let applied = applied.then(|| line.member.arguments.iter().filter_map(|a| a.unit));
            let own = own_units(line.member)
                .chain(placement_unit(line.member))
                .chain(applied.into_iter().flatten());
            found.extend(own.map(|unit| PlacedText {
                unit: PlacedUnit {
                    unit,
                    braces: braces.cloned(),
                },
                there_by: there_by(&line).collect(),
                given_to: Vec::new(),
            }));
            if braces.is_some() {
                continue;
            }
            for written in written_instances(line.member) {
                let target = self.reads.declared(written.target);
                let by_name = written.arguments.iter();
                let by_name = by_name.map(|argument| (argument, Vec::from_iter(target)));
                let by_path = written.path_arguments.iter().map(|path| {
                    let given_to = target.map(|target| self.receivers(target, path));
                    (&path.argument, given_to.unwrap_or_default())
                });
                for (argument, given_to) in by_name.chain(by_path) {
                    let guard = guard_of(argument, &written);
                    let value = value_of(argument, &written);
                    for (text, guard) in [(Some(value), guard.clone()), (guard, None)] {
                        if let Some(Text::Unit(unit)) = text {
                            found.push(PlacedText {
                                unit,
                                there_by: there_by(&line).chain(guard).collect(),
                                given_to: given_to.clone(),
                            });
                        }
                    }
                }
            }
        }
        found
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
    /// use the program writes, one no table lists among them; `asked` holds
    /// the definitions already asked of.
    fn are_there_by_an_unknown(
        &self,
        definition: &'d Definition,
        asked: &mut HashSet<Bare<'d>>,
    ) -> bool {
        let receiver = bare(&definition.name);
        if !asked.insert(receiver) {
            return false;
        }
        if self.unseen.may_be_of(&definition.name) {
            return true;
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
        let read = match text {
            Text::Unknown => return true,
            Text::Unit(unit) => self.reads.of_unit(writer, unit),
            Text::Call(unit) => self.reads.given_to_what_it_makes(writer, unit),
            Text::Range(line) => self.reads.of_range(line),
        };
        !read.followed
            || !read.unknowns.is_empty()
            || given_by_uses(&read).any(|parameter| self.give_an_unknown(writer, parameter, asked))
    }
}

/// What decides whether what `line` writes is there, and for a forall block
/// how often: the guards it is under, and what the block ranges over.
fn there_by<'d>(line: &Line<'d>) -> impl Iterator<Item = Text<'d>> + use<'d> {
    let ranges = line.member.kind == MemberKind::ForallConstraint;
    let range = ranges.then(|| Text::Range(line.clone()));
    line.presence().into_iter().map(Text::Unit).chain(range)
}

/// The value of `argument`, written for the instance `written`.
fn value_of<'d>(argument: &Argument, written: &Written<'d>) -> Text<'d> {
    let braces = (argument.written == ArgumentScope::Braces).then(|| written.clone());
    argument.unit.map_or(Text::Unknown, |unit| {
        Text::Unit(PlacedUnit { unit, braces })
    })
}

/// The guard `argument`, written for the instance `written`, is under. Only
/// one in braces has one.
fn guard_of<'d>(argument: &Argument, written: &Written<'d>) -> Option<Text<'d>> {
    let guard = argument.guard?;
    let braces = Some(written.clone());
    Some(guard.unit.map_or(Text::Unknown, |unit| {
        Text::Unit(PlacedUnit { unit, braces })
    }))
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
