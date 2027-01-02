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
//! ([`TableAffects::objectives`], [`crate::InstanceBelow::braces_objectives`]).

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, PathStep};

use crate::claim_lines::{Way, decided_below, line, place_text};
use crate::decided_below::Unclaimable;
use crate::definition_list::{Definition, DefinitionForm};
use crate::direct_reads::{DirectReads, Line, LineBraces, UnknownRead, lines};
use crate::member_table::MemberTable;
use crate::table_affects::{Source, TableAffects};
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
    for line in lines(definition) {
        let Some(objective) = &line.member.objective else {
            continue;
        };
        let read = reads.of_line(&line);
        let reader = line.braces.as_ref().map(LineBraces::steps);
        let below: Vec<&UnknownRead<'_>> =
            decided_below(&read.unknowns, &reader.unwrap_or_default()).collect();
        let Some(unit) = line.member.unit else {
            continue;
        };
        // The affect pass has no placement, so it does not say whether a
        // parameter that places what the line reads is one to choose by.
        if !read.followed || !read.placed_by.is_empty() || below.is_empty() {
            continue;
        }
        let clauses = |named| {
            let clauses = clauses(&below, named, &line, subs, reads);
            clauses.join("; ")
        };
        let span = definition.units.get(unit).span;
        if has_a_choice(&line, reads) {
            let message = format!(
                "`{}` reads what it does not choose: {}",
                objective.line,
                clauses(Named::ByItsPath)
            );
            reports.warnings.push(
                Diagnostic::warning(message)
                    .with_code(DiagnosticCode::ObjectiveReadsUnknownDecidedBelow)
                    .with_label(DiagnosticLabel::new(span, "reads an unknown decided below")),
            );
        } else {
            let message = format!(
                "this objective can choose nothing: {}",
                clauses(Named::AsItsLineWrites)
            );
            reports.errors.push(
                Diagnostic::error(message)
                    .with_code(DiagnosticCode::ObjectiveCanChooseNothing)
                    .with_label(DiagnosticLabel::new(span, "can choose nothing")),
            );
        }
    }
    reports
}

/// Whether the objective `line` has anything to choose: an unknown whose
/// owner it is inside that can affect a term of it, or a parameter of its
/// definition that can, which a writer may give an unknown.
fn has_a_choice(line: &Line<'_>, reads: &DirectReads<'_>) -> bool {
    let members = &line.definition.members;
    let affects = members.affects();
    let Some(braces) = &line.braces else {
        let terms = &affects.objectives[line.number].terms;
        let mut sources = terms.iter().flat_map(|term| &term.sources);
        return sources.any(|source| chosen_or_open(members, source));
    };
    let mut writers = braces_objective(affects, braces, line.number)
        .into_iter()
        .flatten()
        .flatten();
    let target = reads.declared(braces.written.target);
    let own = braces.written.braces.map(MemberTable::affects);
    let mut own = own
        .into_iter()
        .flat_map(|affects| &affects.objectives[line.number].terms)
        .flat_map(|term| &term.sources);
    writers.any(|source| chosen_or_open(members, source))
        || own.any(|source| chosen_in_braces(braces, target, source))
}

/// The terms `affects`, a definition's record, gives the objective numbered
/// `number` among those of `braces`, which the definition writes.
pub(crate) fn braces_objective<'t>(
    affects: &'t TableAffects,
    braces: &LineBraces<'_>,
    number: usize,
) -> Option<&'t Vec<Vec<Source>>> {
    let steps = braces.steps();
    let below = affects.instances_below.iter();
    let objective = below
        .filter(|held| held.steps == steps)
        .flat_map(|held| &held.braces_objectives)
        .find(|held| held.declaration == braces.declaration && held.number == number)?;
    Some(&objective.terms)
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

/// What `below`, unknowns decided below `line`, are decided by, and how the
/// definition that writes it, whose subs are written as `subs`, would claim
/// them: a clause for each sub they are under and for each that no line
/// claims, in the order first read.
fn clauses(
    below: &[&UnknownRead<'_>],
    names: Named,
    line: &Line<'_>,
    subs: &WrittenSubs,
    reads: &DirectReads<'_>,
) -> Vec<String> {
    let mut clauses: Vec<Clause<'_>> = Vec::new();
    for unknown in below {
        match Way::to(&unknown.at, line, subs, reads) {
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
