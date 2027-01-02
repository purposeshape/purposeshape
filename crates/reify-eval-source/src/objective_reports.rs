//! The reports on an objective that reaches below
//! (docs/prds/solve-on-the-core.md 5.7; docs/solve-specification.md 2.8;
//! ruled 2026-12-15, the fourth smaller point; leaf ψ₅, #12089). Nothing is
//! taken by reading, so an objective that reads an unknown an instance below
//! decides does not choose it. Where it has nothing it can choose, that is
//! an error (`ObjectiveCanChooseNothing`); where it has, a warning
//! (`ObjectiveReadsUnknownDecidedBelow`). Each names every such unknown, the
//! definition that decides it, and the line that would claim it, or why none
//! can.
//!
//! Each line is judged from the source, in the definition that writes it. A
//! line in a sub's braces is a member of the sub's instance, so what is
//! below is below that instance; the lines that claim are the writer's. What
//! it reads is [`crate::direct_reads`]'s answer, and a line not followed to
//! the end is not judged. What it can choose, and which open parameters
//! count as something to choose, are its terms' sources by the affect pass
//! ([`TableAffects::objectives`], [`InstanceBelow::braces_objectives`]).

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, PathStep};

use crate::decided_below::{Unclaimable, Way, decided_below, line, place_text};
use crate::definition_list::{Definition, DefinitionForm};
use crate::direct_reads::{DirectReads, Line, LineBraces, UnknownRead, lines};
use crate::member_table::MemberTable;
use crate::table_affects::{InstanceBelow, Source, TableAffects};
use crate::table_walk::named;
use crate::written_subs::{WrittenSub, WrittenSubs};

/// What the objectives `definition` writes are reported for.
#[derive(Debug, Default)]
pub(crate) struct Reports {
    pub(crate) errors: Vec<Diagnostic>,
    pub(crate) warnings: Vec<Diagnostic>,
}

/// The reports on the objectives `definition` writes, in its own text and in
/// the braces of its subs, which are written as `subs`. A purpose's are not
/// judged: what its subjects are, each application says.
pub(crate) fn reports<'d>(
    definition: &'d Definition,
    subs: &WrittenSubs,
    reads: &DirectReads<'d>,
) -> Reports {
    let mut reports = Reports::default();
    if definition.form != DefinitionForm::Structure {
        return reports;
    }
    let mut terms = TermsOfLines::new(definition, reads);
    for line in lines(definition) {
        let Some(objective) = &line.member.objective else {
            continue;
        };
        let chooses = terms.next(&line);
        let read = reads.of_line(&line);
        let reader = line.braces.as_ref().map(LineBraces::steps);
        let below: Vec<&UnknownRead<'_>> =
            decided_below(&read.unknowns, &reader.unwrap_or_default()).collect();
        let Some(unit) = line.member.unit else {
            continue;
        };
        if !read.followed || below.is_empty() {
            continue;
        }
        let clauses = |named| {
            let clauses = clauses(&below, named, definition, subs, reads);
            clauses.join("; ")
        };
        let (report, code, label) = if chooses {
            (
                Diagnostic::warning(format!(
                    "`{}` reads what it does not choose: {}",
                    objective.line,
                    clauses(Named::ByItsPath)
                )),
                DiagnosticCode::ObjectiveReadsUnknownDecidedBelow,
                "reads an unknown decided below",
            )
        } else {
            (
                Diagnostic::error(format!(
                    "this objective can choose nothing: {}",
                    clauses(Named::AsItsLineWrites)
                )),
                DiagnosticCode::ObjectiveCanChooseNothing,
                "can choose nothing",
            )
        };
        let report = report
            .with_code(code)
            .with_label(DiagnosticLabel::new(definition.units.get(unit).span, label));
        if chooses {
            reports.warnings.push(report);
        } else {
            reports.errors.push(report);
        }
    }
    reports
}

/// The sources of the terms of each objective [`lines`] lists, asked for in
/// its order.
struct TermsOfLines<'r, 'd> {
    definition: &'d Definition,
    reads: &'r DirectReads<'d>,
    /// How many of the definition's own objectives were asked for.
    own: usize,
    /// How many of those written in the braces of `braces` were.
    in_braces: usize,
    braces: Vec<PathStep>,
}

impl<'r, 'd> TermsOfLines<'r, 'd> {
    fn new(definition: &'d Definition, reads: &'r DirectReads<'d>) -> Self {
        Self {
            definition,
            reads,
            own: 0,
            in_braces: 0,
            braces: Vec::new(),
        }
    }

    /// Whether `line`, the next objective, has anything to choose: an
    /// unknown whose owner it is inside that can affect a term of it, or a
    /// parameter of the definition that can, which a writer may give an
    /// unknown.
    fn next(&mut self, line: &Line<'d>) -> bool {
        let members = &self.definition.members;
        let affects = members.affects();
        let Some(braces) = &line.braces else {
            let terms = &affects.objectives[self.own].terms;
            self.own += 1;
            let mut sources = terms.iter().flat_map(|term| &term.sources);
            return sources.any(|source| chosen_or_open(members, source));
        };
        let steps = braces.steps();
        if steps != self.braces {
            self.braces = steps;
            self.in_braces = 0;
        }
        let at = self.in_braces;
        self.in_braces += 1;
        let writers = below(affects, &self.braces).and_then(|held| held.braces_objectives.get(at));
        let mut writers = writers.into_iter().flatten().flatten();
        let target = self.reads.declared(braces.written.target);
        let own = braces.written.braces.map(MemberTable::affects);
        let mut own = own
            .into_iter()
            .flat_map(|affects| &affects.objectives[at].terms)
            .flat_map(|term| &term.sources);
        writers.any(|source| chosen_or_open(members, source))
            || own.any(|source| chosen_in_braces(braces, target, source))
    }
}

/// What `affects` records of the instance at `steps`.
fn below<'t>(affects: &'t TableAffects, steps: &[PathStep]) -> Option<&'t InstanceBelow> {
    affects
        .instances_below
        .iter()
        .find(|held| held.steps == steps)
}

/// Whether `source`, a source of the definition of `members`, is an unknown
/// of its instance or a parameter of it. A value handed in by path is
/// neither: it is for an instance below.
fn chosen_or_open(members: &MemberTable, source: &Source) -> bool {
    match source {
        Source::Member(name) => named(members, name)
            .iter()
            .any(|member| member.unknown || member.parameter),
        Source::Auto(_) => true,
        Source::Handed(_) | Source::Writer(_) => false,
    }
}

/// Whether `source`, a source of the braces `braces`, is an unknown of the
/// instance they are written for, of `target`: one its writer gives no value
/// for.
fn chosen_in_braces(braces: &LineBraces<'_>, target: Option<&Definition>, source: &Source) -> bool {
    match source {
        Source::Member(name) => {
            let given = braces
                .written
                .arguments
                .iter()
                .any(|argument| argument.parameter == *name && argument.guard.is_none());
            let unknown = |target: &Definition| {
                let members = named(&target.members, name);
                members.iter().any(|member| member.unknown)
            };
            !given && target.is_some_and(unknown)
        }
        Source::Auto(_) => true,
        Source::Handed(_) | Source::Writer(_) => false,
    }
}

/// How a report names an unknown.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Named {
    /// As the line that claims it writes it, `leaf.t`, with the sub before
    /// it where the line writes one name, `r.n`: an error says what to
    /// write.
    AsItsLineWrites,
    /// By its whole path: a warning explains the objective's own text.
    ByItsPath,
}

/// What `below`, unknowns decided below a line of `definition`, are decided
/// by, and how to claim them, a clause for each sub they are under and for
/// each that no line claims, in the order first read.
fn clauses(
    below: &[&UnknownRead<'_>],
    names: Named,
    definition: &Definition,
    subs: &WrittenSubs,
    reads: &DirectReads<'_>,
) -> Vec<String> {
    let mut clauses: Vec<Clause<'_>> = Vec::new();
    for unknown in below {
        match Way::to(&unknown.at, definition, subs, reads) {
            Way::No(why) => clauses.push(Clause::Unclaimable {
                decided: decided(&place_text(&unknown.at), unknown),
                why,
            }),
            Way::In {
                sub,
                under,
                written,
            } => {
                let name = match names {
                    Named::AsItsLineWrites if written.contains('.') => written.clone(),
                    _ => place_text(&unknown.at),
                };
                let decided = decided(&name, unknown);
                let held = clauses.iter_mut().find_map(|clause| match clause {
                    Clause::Claimed {
                        under: held,
                        decided,
                        written,
                        ..
                    } if *held == under => Some((decided, written)),
                    _ => None,
                });
                match held {
                    Some((all, claims)) => {
                        all.push(decided);
                        claims.push(written);
                    }
                    None => clauses.push(Clause::Claimed {
                        sub,
                        under,
                        decided: vec![decided],
                        written: vec![written],
                    }),
                }
            }
        }
    }
    clauses.iter().map(Clause::text).collect()
}

/// That `unknown`, called `name`, is decided where it is.
fn decided(name: &str, unknown: &UnknownRead<'_>) -> String {
    let guard = if unknown.in_guard {
        ", read in its guard,"
    } else {
        ""
    };
    let decided_in = unknown.decided_in.name().as_str();
    format!("{name}{guard} is decided inside {decided_in}")
}

/// What a report says of the unknowns one line would claim, or of one that
/// none would.
enum Clause<'s> {
    Claimed {
        sub: &'s WrittenSub,
        under: Vec<PathStep>,
        decided: Vec<String>,
        written: Vec<String>,
    },
    Unclaimable {
        decided: String,
        why: Unclaimable,
    },
}

impl Clause<'_> {
    fn text(&self) -> String {
        match self {
            Self::Claimed {
                sub,
                decided,
                written,
                ..
            } => {
                let written: Vec<&str> = written.iter().map(String::as_str).collect();
                let them = if written.len() == 1 { "it" } else { "them" };
                format!(
                    "{}; to decide {them} here write {}",
                    decided.join(", "),
                    line(sub, &written)
                )
            }
            Self::Unclaimable { decided, why } => format!("{decided}; {why}"),
        }
    }
}
