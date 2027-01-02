//! What an instance tells a solve, computed from source alone (PRD 5.6
//! item 5): from the definition's member table, the braces its declarer
//! wrote and the arguments it wrote. Nothing is evaluated: no cell, guard,
//! count or definition list is read, so a solve can learn the problem
//! before it decides an unknown a guard may read. Guards and constraint
//! numbers come from [`crate::placement`], as the instance's do.
//!
//! A problem it cannot list whole is refused, never listed in part: an
//! unknown the member table marks unlisted (an `auto` written as an
//! unanchored constructor call's, an applied constraint's or a purpose
//! application's argument, or as a port's cell, the port's own unknown)
//! answers `Unbuilt::Unknown`; and a constraint a port's body writes, which
//! no kind evaluates yet (#11763), answers what it answers itself,
//! `no-kind-supplied`; and an unknown, an `auto` or a child written for a
//! name whose several declarations the instance does not build
//! ([`crate::name_declarations::unbuilt_names`]) answers
//! `Unbuilt::SeveralDeclarations`, as the instance answers that name.
//!
//! An `auto` written by path, a claim (leaf ψ₄, introduced by #12087), is
//! an unknown of its writer, listed at its site (`auto[m.leaf.t]`) under
//! the guards of the member it is written for, its own braces guard and
//! each hop's guard tests, wherever it holds; the instance a handed value
//! reaches is given its parameter, as by an argument written by name, and
//! the instances in between are handed the path as an input, so the
//! relation follows a path one level at a time and no problem is refused
//! for one. The one case left refused is a parameter whose own default is
//! `auto`, handed an argument by path under a guard: while the guard is
//! false it keeps its own unknown, given under a guard cell of an instance
//! above it, which no problem can name
//! (`Unbuilt::GuardedHandedArgumentToAutoParameter`, owned by #13092). An
//! unknown, constraint, objective or child written in an else branch or a
//! match arm is listed under its guard tests as any guarded one is, and a
//! sub name built from several declarations is listed once per
//! declaration, each under its own tests. A sub's `at auto` and a
//! connector's `auto` arguments are listed, as the arguments a table writes
//! are. For following a cause through the instance
//! ([`crate::cause_follow`]), it also records the collection each forall
//! block ranges over and each parameter whose cell reads its unit's names
//! at the writer, as the instance's cell is evaluated
//! ([`crate::member_evaluation::read_at_writer`]).
//!
//! An instance made by an expression lists its problem as any instance
//! does: each parameter it was made with is given, under no guard, so it is
//! no unknown, and its constraints read it from outside. An instance a cell
//! opens from a value is declared as a made one, and follows.
//!
//! A purpose only checks (PRD 5.6 item 10): nothing at or below a purpose
//! instance belongs to any owner's problem, by path and by construction,
//! with nothing filtered here. A problem lists only members that give a
//! verdict, objectives, unknowns and children that are subs, collections
//! or typed connects' connectors, so neither an application nor its
//! purpose's constraints are listed; reify-eval-source's `can_read` leaves an application's
//! value arguments and the purpose's reads out of what the applier's
//! constraints read; and a purpose instance is given no solve of its
//! applier's. An instance a purpose's expression makes keeps its own
//! problem and solve.
//!
//! The kind is every instance's fixed child `problem`, bound to its
//! instance's table, definition, arguments and braces, or the arguments it
//! was made with; it declares no children, and its result follows from
//! those bindings alone.

use std::sync::Arc;

use reify_core::{DefinitionName, PathName};
use reify_eval_core::{Cx, Hash128, Kind, KindId, Produced, Ref};
use reify_eval_source::{
    CollectionMember, DeclaredType, Member, MemberKind, MemberTable, objective_text,
};

use crate::argument_unknowns::{self, ArgumentUnknown, WrittenIn};
use crate::constraint_form::ConstraintForm;
use crate::core_seam;
use crate::declarations::{ARGUMENTS, BRACES, DEFINITION, MADE_ARGUMENTS, MEMBER_KINDS, TABLE};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::given_arguments::{GivenArguments, handed_in};
use crate::kind_ids;
use crate::made_arguments::MadeArguments;
use crate::member_evaluation;
use crate::member_kinds::MemberKinds;
use crate::name_declarations;
use crate::placement::{Placement, each_member};
use crate::port_members;
use crate::problem::{
    self, ChildInstances, GuardAt, HandedRead, KeyedChild, OutsideReads, Problem, ProblemChild,
    ProblemConstraint, ProblemObjective, ProblemUnknown, UnknownAt, UnknownSort,
    declared_value_type,
};
use crate::problem_formulas;
use crate::problem_relations;
use crate::step_map;
use crate::table_site::TableSite;
use crate::written_arguments::{WrittenArgument, WrittenArguments};
use crate::written_braces::WrittenBraces;

pub(crate) struct ProblemKind;

impl Kind for ProblemKind {
    type Out = Problem;
    const ID: KindId = kind_ids::PROBLEM;
    const VERSION: u32 = 32;

    async fn run(cx: &Cx) -> Produced<Problem> {
        match listed(cx).await {
            Ok(Ok(problem)) => core_seam::value(problem),
            Ok(Err(failure)) => core_seam::failed(Self::ID, &failure),
            Err(answered) => answered,
        }
    }

    fn content(out: &Problem) -> Option<Hash128> {
        Some(out.content())
    }

    fn size(out: &Problem) -> u64 {
        let bytes = std::mem::size_of_val(out)
            + std::mem::size_of_val(out.unknowns.as_slice())
            + std::mem::size_of_val(out.constraints.as_slice())
            + std::mem::size_of_val(out.objectives.as_slice())
            + std::mem::size_of_val(out.children.as_slice())
            + std::mem::size_of_val(out.relation.unknowns.as_slice())
            + std::mem::size_of_val(out.relation.inputs.as_slice())
            + std::mem::size_of_val(out.relation.objectives.as_slice())
            + std::mem::size_of_val(out.relation.groups.as_slice())
            + std::mem::size_of_val(out.relation.arguments.as_slice())
            + std::mem::size_of_val(out.relation.places.as_slice())
            + std::mem::size_of_val(out.relation.instances_below.as_slice())
            + std::mem::size_of_val(out.relation.given_to_solves_below.as_slice())
            + std::mem::size_of_val(out.read_at_writer.as_slice())
            + std::mem::size_of_val(out.read_handed.as_slice())
            + std::mem::size_of_val(out.links.as_slice())
            + std::mem::size_of_val(out.formulas.cells.as_slice())
            + std::mem::size_of_val(out.formulas.constraints.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// The problem of the instance whose bindings `cx` reads, or what the body
/// answers where a binding failed.
async fn listed(cx: &Cx) -> Result<Result<Problem, InstanceFailure>, Produced<Problem>> {
    let table = core_seam::need::<MemberTable, _>(cx, &Ref::binding(TABLE)).await?;
    let definition = core_seam::need::<DefinitionName, _>(cx, &Ref::binding(DEFINITION)).await?;
    let written = core_seam::optional::<WrittenArguments, _>(cx, &Ref::binding(ARGUMENTS)).await?;
    let made = core_seam::optional::<MadeArguments, _>(cx, &Ref::binding(MADE_ARGUMENTS)).await?;
    let braces = core_seam::optional::<WrittenBraces, _>(cx, &Ref::binding(BRACES)).await?;
    let member_kinds = core_seam::need::<MemberKinds, _>(cx, &Ref::binding(MEMBER_KINDS)).await?;
    Ok(problem_of(
        &definition,
        &table,
        GivenArguments::of(written.as_deref(), made.as_deref()),
        braces.as_deref(),
        &member_kinds,
    ))
}

/// The problem of an instance of `definition`, whose member table is
/// `table`, given `arguments`, written by its declarer or made with, and
/// `braces` by its declarer, a root given neither; its formulas read with
/// `member_kinds`, the table its instance declares its members by.
pub(crate) fn problem_of(
    definition: &DefinitionName,
    table: &MemberTable,
    arguments: Option<GivenArguments<'_>>,
    braces: Option<&WrittenBraces>,
    member_kinds: &MemberKinds,
) -> Result<Problem, InstanceFailure> {
    let braces_table = braces.map(|braces| &braces.table);
    if table
        .reads()
        .unlisted
        .iter()
        .chain(braces_table.into_iter().flat_map(|t| &t.reads().unlisted))
        .next()
        .is_some()
    {
        return Err(InstanceFailure::NotBuilt(Unbuilt::Unknown));
    }
    let mut listing = Listing {
        problem: Problem::default(),
        arguments,
    };
    listing.table(table, TableSite::Definition(definition))?;
    if let Some(braces) = braces {
        listing.table(
            &braces.table,
            TableSite::Braces {
                writer: &braces.writer,
            },
        )?;
    }
    listing.problem.outside = outside(table, arguments, braces);
    listing.problem.read_at_writer = read_at_writer(arguments);
    listing.problem.read_handed = read_handed(arguments);
    listing.problem.relation =
        problem_relations::relation_of(&listing.problem, table, arguments, braces);
    listing.problem.links = problem_relations::links_of(&listing.problem, table, arguments, braces);
    listing.problem.written = written_by_declarer(arguments, braces);
    listing.problem.formulas =
        problem_formulas::formulas_of(definition, table, arguments, braces, member_kinds);
    Ok(listing.problem)
}

/// The content of what the instance's declarer wrote for it, `arguments`
/// and `braces`, and of whose units they name, the definition either was
/// written by, as its declarer's problem's child holds them; none where
/// it wrote nothing, as for a root or an instance made with arguments. So
/// a sub written nothing lists the problem its definition's root does,
/// and a node reused at that second place costs no body run (scenario H6,
/// contract 5.3); such a sub reads nothing its writer wrote, so no loop
/// closes through what was written for it. A sub given only path arguments
/// answers none too, though its solve can read what its writer wrote at
/// `/handed[p]` and a loop can close through it: naming that read in the
/// loop's report is owned by #13145.
fn written_by_declarer(
    arguments: Option<GivenArguments<'_>>,
    braces: Option<&WrittenBraces>,
) -> Option<Hash128> {
    let given = arguments
        .and_then(GivenArguments::written)
        .filter(|given| !given.arguments().is_empty());
    let writer = given
        .map(WrittenArguments::writer)
        .or(braces.map(|braces| &braces.writer))?;
    Some(problem::written_content(
        writer,
        given.map_or(&[][..], WrittenArguments::arguments),
        braces.map(|braces| &braces.table),
    ))
}

/// A problem as its tables are walked.
struct Listing<'a> {
    problem: Problem,
    /// The arguments the instance's parameters were given.
    arguments: Option<GivenArguments<'a>>,
}

impl Listing<'_> {
    /// Lists what `table`, written at `site`, holds; its constraints are
    /// numbered among the table's own.
    fn table(&mut self, table: &MemberTable, site: TableSite<'_>) -> Result<(), InstanceFailure> {
        let unbuilt = name_declarations::unbuilt_names(table, site);
        let handed = self.arguments.filter(|_| !site.in_braces());
        let written_in = WrittenIn::of(table, handed);
        let mut constraints = 0;
        let mut failure = None;
        each_member(
            table,
            site,
            &Placement::default(),
            &mut |member, placement| {
                if failure.is_none()
                    && let Err(found) = self.member(
                        member,
                        placement,
                        (site, &written_in),
                        &unbuilt,
                        &mut constraints,
                    )
                {
                    failure = Some(found);
                }
            },
        );
        failure.map_or(Ok(()), Err)
    }

    /// Lists what `member`, written at `site` and `placement` in the table
    /// `written_in` describes, holds. Where it is listed and declares a
    /// name of `unbuilt`, whose declarations the instance does not build,
    /// or writes a claim the instance answers not built, the problem is
    /// refused, as the instance answers that name or claim.
    fn member(
        &mut self,
        member: &Member,
        placement: &Placement,
        (site, written_in): (TableSite<'_>, &WrittenIn<'_>),
        unbuilt: &[PathName],
        constraints: &mut u64,
    ) -> Result<(), InstanceFailure> {
        let child = matches!(member.kind, MemberKind::Sub | MemberKind::Collection);
        let connection = member.connection.as_ref();
        let connector = connection.and_then(|connection| connection.connector.as_ref());
        let written = argument_unknowns::of_member(member, placement, site, written_in);
        if let Some(Err(unbuilt)) = written
            .iter()
            .map(|written| &written.hop_guards)
            .find(|hop_guards| hop_guards.is_err())
        {
            return Err(InstanceFailure::NotBuilt(unbuilt.clone()));
        }
        if let Some(failure) = member
            .port
            .as_ref()
            .and_then(|body| port_members::unlisted_verdict(&body.cells))
        {
            return Err(failure);
        }
        let guards: Vec<GuardAt> = placement
            .under(site, member.guard)
            .into_iter()
            .map(GuardAt::tested)
            .collect();
        if member.kind.gives_verdict() {
            let at = if site.in_braces() {
                step_map::braces_constraint(*constraints)
            } else {
                step_map::constraint(*constraints)
            };
            *constraints += 1;
            self.problem.constraints.push(ProblemConstraint {
                at,
                guards: guards.clone(),
                shape: ConstraintForm::of(member).shape(),
            });
        }
        if let Some(objective) = &member.objective {
            let unit = member
                .unit
                .ok_or(InstanceFailure::NotBuilt(Unbuilt::WrittenWithNoUnit))?;
            self.problem.objectives.push(ProblemObjective {
                sense: objective.sense,
                line: Arc::clone(&objective.line),
                text: Arc::from(objective_text(objective)),
                in_braces: site.in_braces(),
                unit: site.unit(unit),
                guards: guards.clone(),
            });
        }
        if let (Some(connection), Some(connector)) = (connection, connector) {
            self.problem.children.push(ProblemChild {
                at: site.connect_step(connection.index),
                definition: connector.definition.clone(),
                writer: site.owner().clone(),
                guards: guards.clone(),
                instances: ChildInstances::One {
                    arguments: connector.arguments.clone(),
                    braces: None,
                },
            });
        }
        let Some(name) = &member.name else {
            self.problem
                .unknowns
                .extend(written.iter().map(argument_unknown));
            return Ok(());
        };
        if unbuilt.contains(name) && (member.unknown || child || !written.is_empty()) {
            return Err(InstanceFailure::NotBuilt(Unbuilt::SeveralDeclarations));
        }
        if member.unknown {
            self.named_unknown(member, name, guards.clone())?;
        }
        if child {
            self.child(member, name, site, guards)?;
        }
        self.problem
            .unknowns
            .extend(written.iter().map(argument_unknown));
        Ok(())
    }

    /// The named unknown `member`, called `name`: a typed `let`'s always,
    /// and a parameter's unless its declarer gives it unguarded or it was
    /// made with an argument. A parameter given under a guard is listed
    /// with that guard: while the guard is false it keeps its own default
    /// `auto`.
    fn named_unknown(
        &mut self,
        member: &Member,
        name: &PathName,
        guards: Vec<GuardAt>,
    ) -> Result<(), InstanceFailure> {
        let given = match self.arguments.filter(|_| member.parameter) {
            None => None,
            Some(GivenArguments::Made(made)) if made.for_parameter(name).is_some() => {
                return Ok(());
            }
            Some(GivenArguments::Made(_)) => None,
            Some(GivenArguments::Written(written)) => written.for_parameter(name),
        };
        let given_under = match given {
            None => None,
            Some(
                WrittenArgument::Guarded { guard, .. }
                | WrittenArgument::Unknown { guard: Some(guard) },
            ) => Some(GuardAt::own(step_map::braces_guard(guard.index))),
            Some(
                WrittenArgument::Unit { .. }
                | WrittenArgument::Unknown { guard: None }
                | WrittenArgument::NoUnit { guard: None }
                | WrittenArgument::Handed { guard: None, .. }
                | WrittenArgument::HandedUnknown { guard: None, .. }
                | WrittenArgument::HandedValue(_),
            ) => return Ok(()),
            Some(
                WrittenArgument::Handed { guard: Some(_), .. }
                | WrittenArgument::HandedUnknown { guard: Some(_), .. },
            ) => {
                return Err(InstanceFailure::NotBuilt(
                    Unbuilt::GuardedHandedArgumentToAutoParameter,
                ));
            }
            Some(WrittenArgument::NoUnit { guard: Some(_) }) => {
                return Err(InstanceFailure::NotBuilt(Unbuilt::WrittenWithNoUnit));
            }
            Some(WrittenArgument::SeveralGuarded) => {
                return Err(InstanceFailure::NotBuilt(Unbuilt::SeveralGuardedArguments));
            }
        };
        let value_type = declared_value_type(&member.declared_type).cloned();
        self.problem.unknowns.push(ProblemUnknown {
            at: UnknownAt::Member(step_map::member(name)),
            guards,
            given_under,
            placement: None,
            sort: UnknownSort::of_value_type(value_type.as_ref()),
            value_type,
        });
        Ok(())
    }

    /// The child `member`, a sub or a collection called `name` written at
    /// `site`, as data.
    fn child(
        &mut self,
        member: &Member,
        name: &PathName,
        site: TableSite<'_>,
        guards: Vec<GuardAt>,
    ) -> Result<(), InstanceFailure> {
        let no_kind = InstanceFailure::NoKindSupplied {
            member: member.kind,
            under_guard: false,
        };
        let DeclaredType::Definition(definition) = &member.declared_type else {
            return Err(no_kind);
        };
        let instances = match (member.kind, &member.collection) {
            (MemberKind::Sub, _) => ChildInstances::One {
                arguments: member.arguments.clone(),
                braces: member.braces.clone(),
            },
            (_, Some(CollectionMember::List)) => ChildInstances::Counted {
                count: step_map::count(name),
            },
            (_, Some(CollectionMember::Keyed(entries))) => ChildInstances::Keyed(
                entries
                    .iter()
                    .map(|entry| KeyedChild {
                        key: entry.key.clone(),
                        arguments: entry.arguments.clone(),
                        braces: entry.braces.clone(),
                    })
                    .collect(),
            ),
            _ => return Err(no_kind),
        };
        self.problem.children.push(ProblemChild {
            at: step_map::member(name),
            definition: definition.clone(),
            writer: site.owner().clone(),
            guards,
            instances,
        });
        Ok(())
    }
}

/// The unknown `written` is, present under the guards of the member it is
/// written in or for, its own braces guard, and, for a claim, each hop's
/// guard tests, cells of the instances below that declare the hops.
fn argument_unknown(written: &ArgumentUnknown) -> ProblemUnknown {
    ProblemUnknown {
        at: UnknownAt::Argument(written.site.clone()),
        guards: written
            .guards
            .iter()
            .cloned()
            .map(GuardAt::tested)
            .chain(written.written_under_tests())
            .collect(),
        given_under: None,
        placement: written.placement.clone(),
        value_type: written.value_type.clone(),
        sort: UnknownSort::of_value_type(written.value_type.as_ref()),
    }
}

/// Each parameter `arguments` give a call-form argument, in the order
/// given, whose cell reads its unit's names at the writer.
fn read_at_writer(arguments: Option<GivenArguments<'_>>) -> Vec<PathName> {
    let Some(written) = arguments.and_then(GivenArguments::written) else {
        return Vec::new();
    };
    written
        .parameters()
        .into_iter()
        .filter(|parameter| {
            written
                .for_parameter(parameter)
                .is_some_and(|argument| member_evaluation::read_at_writer(&argument))
        })
        .collect()
}

/// Each parameter `arguments` hand an argument down by path, in the order
/// given, with its line's count of writers up and whether it is guarded.
fn read_handed(arguments: Option<GivenArguments<'_>>) -> Vec<HandedRead> {
    let Some(written) = arguments.and_then(GivenArguments::written) else {
        return Vec::new();
    };
    written
        .parameters()
        .into_iter()
        .filter_map(|parameter| match written.for_parameter(&parameter)? {
            WrittenArgument::Handed { line, guard, .. }
            | WrittenArgument::HandedUnknown { line, guard, .. } => Some(HandedRead {
                up: written.line_up(line),
                guarded: guard.is_some(),
                parameter,
            }),
            _ => None,
        })
        .collect()
}

/// What the constraints of an instance with `table` and `braces` can read
/// from outside: each parameter `arguments` give that they read, and the
/// names of the braces' writer they read, by each table's record for the
/// paths the instance is handed, which leaves out what is read only by an
/// argument that one of those paths replaces. What the writer is handed
/// tells no record apart: its names are those its plain form reads
/// ([`reify_eval_source::Readable::writer`]), so they may include one read
/// only by an argument that a path handed to the writer replaces.
fn outside<'t>(
    table: &'t MemberTable,
    arguments: Option<GivenArguments<'_>>,
    braces: Option<&'t WrittenBraces>,
) -> OutsideReads {
    let handed = handed_in(arguments);
    let inside = |table: &'t MemberTable| &table.reads_by_handed().where_handed(&handed).inside;
    let own = inside(table);
    let braces = braces.map(|braces| inside(&braces.table));
    let read = |parameter: &PathName| {
        [Some(own), braces]
            .into_iter()
            .flatten()
            .any(|inside| inside.parameters.contains(parameter.as_str()))
    };
    OutsideReads {
        arguments: arguments
            .map(|arguments| arguments.parameters().into_iter().filter(read).collect())
            .unwrap_or_default(),
        writer: braces
            .map(|inside| inside.writer.iter().cloned().collect())
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod unit_tests {
    mod groups;
    mod models;
    mod relation;
    mod written;

    use reify_core::{
        AutoAnchor, AutoSite, AutoSiteSegment, CallChain, InstancePath, PathKey, PathName,
        PathStep, Type,
    };
    use reify_eval_core::Step;
    use reify_eval_source::{Argument, BranchCondition, MemberKind, Sense};

    use std::mem::Discriminant;

    use self::models::{SOURCE, name, problem};
    use super::problem_of;
    use crate::auto_sites::AutosAt;
    use crate::declarations::CollectionAt;
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::formulas::{Formula, Formulas};
    use crate::given_arguments::GivenArguments;
    use crate::made_arguments::{MadeArgument, MadeArguments};
    use crate::problem::{
        ChildInstances, ConstraintShape, GuardAt, PlacementAuto, Problem, ProblemUnknown,
        UnknownAt, UnknownSort,
    };
    use crate::step_map;
    use crate::test_support::{
        arguments_changed, compiled, in_entry, length, member_of, member_step, problem_in,
        values_by_path, written_by,
    };
    use crate::unit_key;
    use crate::{Host, HostAnswer, MemberKinds, Settings};

    /// `Holder`, applying a purpose with `applications` written last: one
    /// application's value argument reads its own unknown `w`, another's
    /// `cap`, a parameter `Top` gives an argument.
    fn holder_source(applications: &str) -> String {
        format!(
            "structure def Bracket {{ param t : Length = 3mm   constraint t >= 1mm }}\n\
             purpose thin_below(subject : Structure, limit : Length) {{ constraint subject.t \
             < limit }}\n\
             structure def Holder {{ sub b : Bracket   param w : Length = auto   param cap : \
             Length = 4mm   constraint w >= 1mm   {applications} }}\n\
             structure def Top {{ sub h : Holder {{ cap = 3mm }} }}\n"
        )
    }

    /// A purpose only checks (PRD 5.6 item 10): nothing of an application
    /// is listed in any problem. Neither the applier's problem, at a root
    /// or below `Top`, nor its subject's lists an application, its value
    /// arguments or what they read, so each equals its problem without the
    /// lines but for its formulas' unit keys: those are positional, so the
    /// two applications renumber the applier's units (solve-on-the-core
    /// 5.6, κ₁), and the formulas are compared by step and kind alone.
    #[test]
    fn an_application_and_what_its_arguments_read_are_in_no_problem() {
        let applying = compiled(&holder_source(
            "purpose thin_below(self.b, w)   purpose thin_below(b, cap)",
        ));
        let applications = applying
            .get(&in_entry("Holder"))
            .expect("the source defines Holder")
            .members
            .iter()
            .filter(|member| member.kind == MemberKind::AppliedPurpose && member.applied.is_some())
            .count();
        assert_eq!(applications, 2, "both applications are well formed");
        let not_applying = compiled(&holder_source(""));
        for (definition, declarer) in [
            ("Holder", None),
            ("Holder", Some(("Top", "h"))),
            ("Bracket", Some(("Holder", "b"))),
        ] {
            let problem_in = |definitions| {
                unkeyed(
                    problem(definitions, definition, declarer).unwrap_or_else(|failure| {
                        panic!("{definition}'s problem below {declarer:?} is built: {failure:?}")
                    }),
                )
            };
            assert_eq!(
                problem_in(&applying),
                problem_in(&not_applying),
                "{definition} below {declarer:?}"
            );
        }
    }

    /// A problem with its formulas' unit keys left out: the rest whole, each
    /// member's formula by step and kind, and each constraint's by step.
    type Unkeyed = (Problem, Vec<(Step, Discriminant<Formula>)>, Vec<Step>);

    /// `problem` with its formulas' unit keys left out: its formulas by step
    /// and by kind alone, everything else whole. A key names a unit by its
    /// number among its definition's units, and the second output numbers
    /// the measure units it builds after every written unit, an
    /// application's arguments' included, so an application shifts their
    /// keys while listing nothing of itself.
    fn unkeyed(problem: Problem) -> Unkeyed {
        let cells = problem
            .formulas
            .cells
            .iter()
            .map(|cell| (cell.at.clone(), std::mem::discriminant(&cell.formula)))
            .collect();
        let constraints = problem
            .formulas
            .constraints
            .iter()
            .map(|constraint| constraint.at.clone())
            .collect();
        let whole = Problem {
            formulas: Formulas::default(),
            ..problem
        };
        (whole, cells, constraints)
    }

    fn of_asm(declarer: &str) -> Problem {
        problem(&compiled(SOURCE), "Asm", Some((declarer, "asm")))
            .unwrap_or_else(|failure| panic!("Asm's problem is built: {failure:?}"))
    }

    fn unknown_at<'p>(problem: &'p Problem, at: &UnknownAt) -> Option<&'p ProblemUnknown> {
        problem.unknowns.iter().find(|unknown| unknown.at == *at)
    }

    fn argument_site(member: &str, key: Option<&str>, parameter: &str) -> UnknownAt {
        let anchor = AutoAnchor::Member {
            name: name(member),
            key: key.map(PathKey::new),
        };
        UnknownAt::Argument(
            AutoSite::new(anchor, vec![AutoSiteSegment::Argument(name(parameter))])
                .expect("one segment"),
        )
    }

    #[test]
    fn the_unknowns_are_listed_with_the_guards_they_are_present_under() {
        let problem = of_asm("Top");
        let base = unknown_at(&problem, &UnknownAt::Member(member_step("base")))
            .expect("the named unknown `base` is listed");
        assert!(base.guards.is_empty());
        assert_eq!(base.given_under, None);
        let len = unknown_at(&problem, &argument_site("b", None, "len"))
            .expect("the braces argument `len = auto` of `b` is listed by its auto site");
        assert_eq!(len.guards, [GuardAt::own(step_map::guard(0))]);
        assert!(
            unknown_at(&problem, &UnknownAt::Member(member_step("k"))).is_none(),
            "Beam's `k` is the unknown of `b`'s own problem"
        );
        assert_eq!(problem.unknowns.len(), 3, "{:?}", problem.unknowns);
    }

    #[test]
    fn a_keyed_entrys_auto_argument_is_listed_with_its_key() {
        let definitions = compiled(
            "structure def Vent { param w : Length = 1mm }\n\
             structure def Manifold {\n    param big : Bool = true\n    sub vents : Keyed<Vent> \
             where big {\n        \"a\" => { w = auto }\n    }\n}\n",
        );
        let problem = problem(&definitions, "Manifold", None).expect("Manifold's problem");
        let w = unknown_at(&problem, &argument_site("vents", Some("a"), "w"))
            .expect("the entry's `w = auto` is listed with its key");
        assert_eq!(w.guards, [GuardAt::own(step_map::guard(0))]);
    }

    #[test]
    fn an_auto_parameter_is_listed_unless_its_declarer_gives_it_unguarded() {
        let gap = UnknownAt::Member(member_step("gap"));
        let guarded = of_asm("Top");
        let given = unknown_at(&guarded, &gap).expect("`gap`, given under a guard, is listed");
        assert_eq!(
            given.given_under,
            Some(GuardAt::own(step_map::braces_guard(0)))
        );
        assert!(unknown_at(&of_asm("Given"), &gap).is_none());
        assert!(
            unknown_at(&of_asm("GivenAuto"), &gap).is_none(),
            "the `auto` the declarer writes is the writer's unknown"
        );
        let root = problem(&compiled(SOURCE), "Asm", None).expect("a root's problem");
        let own = unknown_at(&root, &gap).expect("a root's `gap` is its own unknown");
        assert_eq!(own.given_under, None);
    }

    #[test]
    fn an_auto_argument_under_a_guard_is_the_writers_unknown_and_else_the_receivers() {
        let gap = UnknownAt::Member(member_step("gap"));
        let receiver = of_asm("GuardedAuto");
        let own = unknown_at(&receiver, &gap)
            .expect("while the guard is false, `gap` keeps its own default `auto`");
        assert_eq!(
            own.given_under,
            Some(GuardAt::own(step_map::braces_guard(0)))
        );
        let writer =
            problem(&compiled(SOURCE), "GuardedAuto", None).expect("GuardedAuto's problem");
        let written = unknown_at(&writer, &argument_site("asm", None, "gap"))
            .expect("while the guard holds, `gap` is the writer's unknown");
        assert_eq!(
            written.guards,
            [GuardAt::holding(vec![
                member_step("asm"),
                step_map::braces_guard(0)
            ])]
        );
    }

    #[test]
    fn a_guarded_argument_with_no_unit_for_an_auto_parameter_refuses_the_problem() {
        let definitions = compiled(SOURCE);
        let (_, braces) = written_by(&definitions, "Top", "asm");
        let table = &definitions.get(&in_entry("Asm")).expect("Asm").members;
        let no_unit: [fn(&mut Argument); 2] = [
            |argument| argument.unit = None,
            |argument| argument.guard.as_mut().expect("`gap` is guarded").unit = None,
        ];
        for change in no_unit {
            let arguments = arguments_changed(&definitions, "Top", "asm", "gap", change);
            assert_eq!(
                problem_of(
                    &in_entry("Asm"),
                    table,
                    Some(GivenArguments::Written(&arguments)),
                    braces.as_ref(),
                    &MemberKinds::built(),
                )
                .err(),
                Some(InstanceFailure::NotBuilt(Unbuilt::WrittenWithNoUnit))
            );
        }
    }

    #[test]
    fn the_constraints_are_numbered_as_the_instance_numbers_them_with_their_guards() {
        let problem = of_asm("Top");
        let at: Vec<_> = problem
            .constraints
            .iter()
            .map(|constraint| constraint.at.clone())
            .collect();
        assert_eq!(
            at,
            [
                step_map::constraint(0),
                step_map::constraint(1),
                step_map::constraint(2),
                step_map::braces_constraint(0),
            ]
        );
        assert_eq!(
            problem.constraints[2].guards,
            [GuardAt::own(step_map::guard(1))]
        );
        assert!(
            !at.contains(&step_map::arguments()),
            "the verdict on arguments never bears"
        );
    }

    #[test]
    fn an_objective_is_listed_with_its_sense_and_unit() {
        let definitions = compiled(SOURCE);
        let problem = problem(&definitions, "Asm", Some(("Top", "asm"))).expect("Asm's problem");
        let objective = definitions
            .get(&in_entry("Asm"))
            .expect("Asm")
            .members
            .iter()
            .find(|member| member.kind == MemberKind::Objective)
            .and_then(|member| member.unit)
            .expect("Asm's objective has a unit");
        assert_eq!(problem.objectives.len(), 1);
        assert_eq!(problem.objectives[0].sense, Sense::Minimize);
        assert_eq!(
            problem.objectives[0].unit,
            unit_key::of(&in_entry("Asm"), objective)
        );
        assert!(problem.objectives[0].guards.is_empty());
    }

    /// Each objective is listed with its line as written and whether the
    /// instance's declarer wrote it in the instance's braces, where its
    /// writer is the declarer (spec 2.2, "Writer"; leaf ζ #11842).
    #[test]
    fn an_objective_is_listed_with_its_line_and_whether_it_is_written_in_braces() {
        let definitions = compiled(
            "structure def Plate { param t : Length = auto   minimize t }\n\
             structure def Asm { sub p : Plate { maximize t * 2 } }\n",
        );
        let problem =
            problem(&definitions, "Plate", Some(("Asm", "p"))).expect("Plate's problem below Asm");
        let lines: Vec<(Sense, &str, bool)> = problem
            .objectives
            .iter()
            .map(|objective| (objective.sense, &*objective.line, objective.in_braces))
            .collect();
        assert_eq!(
            lines,
            [
                (Sense::Minimize, "minimize t", false),
                (Sense::Maximize, "maximize t * 2", true)
            ]
        );
    }

    #[test]
    fn the_outside_reads_are_the_arguments_and_writer_names_a_constraint_can_read() {
        let problem = of_asm("Top");
        assert_eq!(problem.outside.arguments, [name("span"), name("gap")]);
        assert_eq!(problem.outside.writer, [name("s")]);
    }

    /// A parameter only an argument by name reads is no outside read of an
    /// instance handed a path that replaces that argument, whether a
    /// constraint of its definition would have read it on or one of its
    /// braces: `a` reaches the leaf in `n` alone. An instance opened from a
    /// value that carries the path reads as `m` does.
    #[test]
    fn a_parameter_only_a_replaced_argument_reads_is_no_outside_read() {
        let definitions = compiled(
            "structure def Leaf { param t : Length = 1mm }\n\
             structure def Mid { param a : Length = 1mm  param b : Length = 1mm  \
             sub leaf : Leaf { t = self.a }  constraint self.leaf.t <= 9mm  constraint b <= 9mm }\n\
             structure def Bare { param a : Length = 1mm  sub leaf : Leaf { t = self.a } }\n\
             structure def Top { param v : Length = 2mm  \
             sub m : Mid { a = self.v  b = self.v  leaf.t = 4mm }  \
             sub n : Mid { a = self.v  b = self.v }  \
             sub p : Bare { a = self.v  leaf.t = 4mm  constraint leaf.t <= 9mm }  \
             sub q : Bare { a = self.v  constraint leaf.t <= 9mm } }\n",
        );
        let read = |definition: &str, sub: &str| {
            problem(&definitions, definition, Some(("Top", sub)))
                .expect("the sub's problem")
                .outside
                .arguments
        };
        assert_eq!(read("Mid", "m"), [name("b")]);
        assert_eq!(read("Mid", "n"), [name("a"), name("b")]);
        assert_eq!(read("Bare", "p"), []);
        assert_eq!(read("Bare", "q"), [name("a")]);

        let fields = ["a", "b"].map(|parameter| MadeArgument {
            parameter: name(parameter),
            value: length(2.0),
            undefined: None,
        });
        let carried = values_by_path(&[("leaf.t", length(4.0))]);
        let without = MadeArguments::new(fields.to_vec());
        let with = without.clone().with_by_path(carried);
        let opened = |made: &MadeArguments| {
            let given = Some(GivenArguments::Made(made));
            problem_in(&definitions, "Mid", given, None)
                .outside
                .arguments
        };
        assert_eq!(opened(&with), [name("b")]);
        assert_eq!(opened(&without), [name("a"), name("b")]);
    }

    /// Leo's ruling of 2026-12-01 (Q-I3): what an argument makes is its
    /// writer's, even where the receiving parameter's default may make one.
    #[test]
    fn an_argument_replacing_a_default_that_makes_an_instance_is_not_read() {
        let definitions = compiled(
            "structure def Flange { param d : Length   constraint d >= 5mm }\n\
             structure def Motor {\n    param shaft_d : Length = auto\n    constraint shaft_d \
             >= 4mm\n    param mount : Flange = Flange(d: 6mm)\n}\n\
             structure def RigA { sub m : Motor { mount = Flange(d: shaft_d) } }\n",
        );
        let problem = problem(&definitions, "Motor", Some(("RigA", "m"))).expect("m's problem");
        assert!(
            problem.outside.arguments.is_empty(),
            "{:?}",
            problem.outside
        );
    }

    #[test]
    fn the_children_are_listed_as_data() {
        let definitions = compiled(SOURCE);
        let problem = problem(&definitions, "Asm", Some(("Top", "asm"))).expect("Asm's problem");
        let at: Vec<Step> = problem
            .children
            .iter()
            .map(|child| child.at.clone())
            .collect();
        assert_eq!(
            at,
            [
                step_map::member(&name("b")),
                step_map::member(&name("vents"))
            ]
        );
        let b = &problem.children[0];
        assert_eq!(b.definition, in_entry("Beam"));
        assert_eq!(b.guards, [GuardAt::own(step_map::guard(0))]);
        let ChildInstances::One { arguments, braces } = &b.instances else {
            panic!("`b` is one instance: {:?}", b.instances);
        };
        assert_eq!(arguments, &member_of(&definitions, "Asm", "b").arguments);
        assert!(arguments[0].unknown);
        assert!(braces.is_some());
        let vents = &problem.children[1];
        assert_eq!(vents.definition, in_entry("Vent"));
        assert!(vents.guards.is_empty());
        assert_eq!(
            vents.instances,
            ChildInstances::Counted {
                count: step_map::count(&name("vents"))
            }
        );
    }

    /// `auto`s written as constructor calls' arguments: in a `let`'s value,
    /// guarded or not, in a guarded sub's call-form argument, and in a
    /// constraint, which rule F gives no anchor.
    const CONSTRUCTOR_AUTOS: &str = "structure def Plate { param t : Length   let ok = t >= 0mm }\n\
         structure def Widget { param p : Plate }\n\
         structure def Made { let d = Plate(t: auto) }\n\
         structure def Guarded { param c : Bool = true   let x = Plate(t: auto) where c }\n\
         structure def Holder { param c : Bool = true   sub w = Widget(p: Plate(t: auto)) where \
         c }\n\
         structure def Loose { constraint Plate(t: auto).ok }\n";

    /// The site, `member#0.t` or `member.argument#0.t`, of the `auto` given
    /// `t` by the call at chain `[0]` that `member`'s own expression, or its
    /// argument `argument`, writes.
    fn constructor_site(member: &str, argument: Option<&str>) -> UnknownAt {
        let anchor = AutoAnchor::Member {
            name: name(member),
            key: None,
        };
        let segments = argument
            .map(|argument| AutoSiteSegment::Argument(name(argument)))
            .into_iter()
            .chain([
                AutoSiteSegment::Chain(CallChain::new(vec![0]).expect("one index")),
                AutoSiteSegment::Argument(name("t")),
            ])
            .collect();
        UnknownAt::Argument(
            AutoSite::new(anchor, segments).expect("each chain followed by its argument"),
        )
    }

    #[test]
    fn a_constructor_auto_with_an_anchor_is_listed_at_its_site_under_its_members_guards() {
        let definitions = compiled(CONSTRUCTOR_AUTOS);
        let unknowns = |definition: &str| {
            problem(&definitions, definition, None)
                .unwrap_or_else(|failure| panic!("{definition}'s problem is built: {failure:?}"))
                .unknowns
        };
        let guarded = |at: UnknownAt| ProblemUnknown {
            at,
            guards: vec![GuardAt::own(step_map::guard(0))],
            given_under: None,
            placement: None,
            // Each `Plate(t: auto)` fills `t : Length`.
            value_type: Some(Type::length()),
            sort: UnknownSort::Real,
        };
        assert_eq!(
            unknowns("Made"),
            [ProblemUnknown {
                at: constructor_site("d", None),
                guards: vec![],
                given_under: None,
                placement: None,
                value_type: Some(Type::length()),
                sort: UnknownSort::Real,
            }]
        );
        assert_eq!(unknowns("Guarded"), [guarded(constructor_site("x", None))]);
        assert_eq!(
            unknowns("Holder"),
            [guarded(constructor_site("w", Some("p")))]
        );
    }

    #[test]
    fn a_constructor_auto_with_no_anchor_refuses_the_problem() {
        let definitions = compiled(CONSTRUCTOR_AUTOS);
        assert_eq!(
            problem(&definitions, "Loose", None).err(),
            Some(InstanceFailure::NotBuilt(Unbuilt::Unknown)),
            "a constraint's constructor `auto` has no anchor"
        );
    }

    /// An unknown or a constraint written in an else branch is listed under
    /// its block's guard false, and a child written in a match arm under the
    /// match's discriminant being one of the arm's variants.
    #[test]
    fn what_an_alternative_holds_is_listed_under_its_branch_test() {
        let definitions = compiled(
            "enum Shape { Round, Square }\n\
             structure def Alt {\n    param c : Bool = true\n    where c { let a : Length = 1mm \
             } else { let u : Length = auto }\n}\n\
             structure def Checked {\n    param c : Bool = true\n    where c { let a : Length = \
             1mm } else { constraint 2mm >= 1mm }\n}\n\
             structure def Disc { param d : Length = 1mm }\n\
             structure def Matched {\n    param s : Shape = Shape.Round\n    match s {\n        \
             Round => sub r : Disc,\n        Square => sub q : Disc\n    }\n}\n",
        );
        let listed = |definition: &str| {
            problem(&definitions, definition, None)
                .unwrap_or_else(|failure| panic!("{definition}'s problem is listed: {failure:?}"))
        };
        let c_false = GuardAt {
            steps: vec![step_map::guard(0)],
            condition: BranchCondition::GuardFalse,
        };
        let alt = listed("Alt");
        let u = unknown_at(&alt, &UnknownAt::Member(member_step("u")))
            .expect("the else branch's unknown `u` is listed");
        assert_eq!(u.guards, std::slice::from_ref(&c_false));
        let checked = listed("Checked");
        let constraints: Vec<_> = checked
            .constraints
            .iter()
            .map(|constraint| (constraint.at.clone(), constraint.guards.clone()))
            .collect();
        assert_eq!(constraints, [(step_map::constraint(0), vec![c_false])]);
        let matched = listed("Matched");
        let r = matched
            .children
            .iter()
            .find(|child| child.at == member_step("r"))
            .expect("the arm's sub `r` is listed");
        assert_eq!(
            r.guards,
            [GuardAt {
                steps: vec![step_map::guard(0)],
                condition: BranchCondition::GuardIsOneOf(vec![name("Round")]),
            }]
        );
    }

    /// A sub declared in both branches of a `where` block: `Built` places
    /// neither declaration, and `Placed` places one with `at`.
    const DECLARED_TWICE: &str = "structure def Disc { param d : Length = 1mm }\n\
         structure def Built {\n    param c : Bool = true\n    where c { sub r : Disc } else { sub \
         r : Disc { d = 2mm } }\n}\n\
         structure def Placed {\n    param c : Bool = true\n    let p : Length = 2mm\n    where c \
         { sub r : Disc at p } else { sub r : Disc }\n}\n";

    /// A sub name whose declarations rule E builds is listed once per
    /// declaration, each under its own tests; the walk of a trial visits
    /// the child once, by its step.
    #[test]
    fn a_built_sub_name_is_listed_once_per_declaration_under_its_tests() {
        let definitions = compiled(DECLARED_TWICE);
        let built = problem(&definitions, "Built", None).expect("Built's problem is listed");
        let listed: Vec<_> = built
            .children
            .iter()
            .map(|child| (child.at.clone(), child.guards.clone()))
            .collect();
        let under = |condition| {
            vec![GuardAt {
                steps: vec![step_map::guard(0)],
                condition,
            }]
        };
        assert_eq!(
            listed,
            [
                (member_step("r"), under(BranchCondition::GuardTrue)),
                (member_step("r"), under(BranchCondition::GuardFalse)),
            ]
        );
    }

    /// A sub name declared more than once, one declaration placed with
    /// `at`, is not built, and its problem is refused as the instance
    /// answers the name.
    #[test]
    fn a_listed_name_whose_declarations_are_not_built_refuses_the_problem() {
        let definitions = compiled(DECLARED_TWICE);
        assert_eq!(
            problem(&definitions, "Placed", None).err(),
            Some(InstanceFailure::NotBuilt(Unbuilt::SeveralDeclarations))
        );
    }

    /// An instance made by an expression lists its problem: a parameter it
    /// was made with is given, unguarded, so it is no unknown, and its
    /// constraints read it from outside; one it was not made with keeps
    /// its own default.
    #[test]
    fn a_made_instance_lists_its_problem_with_its_made_parameters_given() {
        let definitions = compiled(
            "structure def Plate { param t : Length = auto   param w : Length = auto   param \
             note : Length = 1mm   constraint t + w >= 3mm }\n",
        );
        let table = &definitions
            .get(&in_entry("Plate"))
            .expect("the source defines Plate")
            .members;
        let made = MadeArguments::new(
            ["t", "note"]
                .map(|name| MadeArgument {
                    parameter: PathName::new(name).expect("an identifier"),
                    value: reify_ir::Value::Int(1),
                    undefined: None,
                })
                .to_vec(),
        );
        let problem = problem_of(
            &in_entry("Plate"),
            table,
            Some(GivenArguments::Made(&made)),
            None,
            &MemberKinds::built(),
        )
        .expect("a made instance lists its problem");
        assert_eq!(
            problem.unknowns,
            [ProblemUnknown {
                at: UnknownAt::Member(member_step("w")),
                guards: Vec::new(),
                given_under: None,
                placement: None,
                value_type: Some(Type::length()),
                sort: UnknownSort::Real,
            }]
        );
        assert_eq!(
            problem.outside.arguments,
            [PathName::new("t").expect("an identifier")]
        );
    }

    /// Each constraint is listed with what it gives: one verdict, or a
    /// forall block's per element of a collection or of a range or list
    /// of values, as the instance declares it. A count constraint gives
    /// its collection's count cell, and is no constraint listed.
    #[test]
    fn a_constraint_is_listed_with_its_shape() {
        let definitions = compiled(
            "structure def Vent { param w : Length = 3mm }\n\
             structure def Asm { param n : Int = 2   sub vents : List<Vent>   constraint \
             vents.count == n   constraint n >= 1   forall v in vents : constraint v.w > 2mm   \
             forall i in 0..n : constraint i < 5   forall w in [1mm, 3mm] : constraint w > 0mm \
             }\n",
        );
        let shapes: Vec<ConstraintShape> = problem(&definitions, "Asm", None)
            .expect("Asm lists its problem")
            .constraints
            .iter()
            .map(|constraint| constraint.shape.clone())
            .collect();
        assert_eq!(
            shapes,
            [
                ConstraintShape::Verdict,
                ConstraintShape::OverCollection(Some(CollectionAt::Instance(vec![
                    step_map::member(&name("vents"))
                ]))),
                ConstraintShape::OverValues,
                ConstraintShape::OverValues,
            ]
        );
    }

    /// Placements written each way, beside a named unknown and a braces
    /// `auto` (PRD solve-on-the-core 5.3 item 4).
    const PLACEMENTS: &str = "structure def Pin { param d : Length = 2mm }\n\
         structure def Holder {\n    sub pin : Pin at auto(free)\n    let x : Length = auto\n    \
         sub q : Pin { d = auto }\n}\n\
         structure def Plain { sub pin : Pin at auto }\n\
         structure def Seeded { sub pin : Pin at auto(seed = 3mm) }\n";

    /// The site of the placement of the sub `pin`.
    fn pin_site() -> AutoSite {
        AutosAt::placement_of(&name("pin"))
    }

    /// How a placement's `auto` is written rides on the unknown listed at
    /// the placement's site: `auto(free)` is marked, a bare `auto` is not,
    /// and each parameter is carried by name. No other unknown carries a
    /// form.
    #[test]
    fn a_placement_s_unknown_carries_how_its_auto_is_written() {
        let definitions = compiled(PLACEMENTS);
        let unknowns = |definition: &str| {
            problem(&definitions, definition, None)
                .unwrap_or_else(|failure| panic!("{definition}'s problem is built: {failure:?}"))
                .unknowns
        };
        let placed = |definition: &str| -> PlacementAuto {
            unknowns(definition)
                .into_iter()
                .find(|unknown| unknown.at == UnknownAt::Argument(pin_site()))
                .unwrap_or_else(|| panic!("{definition} lists its placement's unknown"))
                .placement
                .unwrap_or_else(|| panic!("{definition}'s placement carries its form"))
        };
        let free = placed("Holder");
        assert!(free.free, "{free:?}");
        assert!(free.parameters.is_empty(), "{free:?}");
        let plain = placed("Plain");
        assert!(!plain.free, "{plain:?}");
        assert!(plain.parameters.is_empty(), "{plain:?}");
        let seeded = placed("Seeded");
        assert!(!seeded.free, "{seeded:?}");
        let names: Vec<&str> = seeded
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect();
        assert_eq!(names, ["seed"]);
        let holder = unknowns("Holder");
        assert_eq!(holder.len(), 3, "{holder:?}");
        for unknown in holder
            .iter()
            .filter(|u| u.at != UnknownAt::Argument(pin_site()))
        {
            assert_eq!(unknown.placement, None, "{unknown:?}");
        }
    }

    /// The host answers the mark with the problem, by path.
    #[test]
    fn the_host_answers_how_a_placement_s_auto_is_written() {
        let definitions = compiled(PLACEMENTS);
        let roots = [in_entry("Holder"), in_entry("Seeded")];
        let mut host = Host::debugging();
        let loaded = host.load(
            &definitions,
            &MemberKinds::built(),
            &roots,
            &Settings::default(),
        );
        let mut placement = |root: &str| {
            let path: InstancePath = format!("{root}/problem")
                .parse()
                .unwrap_or_else(|error| panic!("a path: {error}"));
            let Ok(HostAnswer::Problem(problem)) = host.answer(&loaded, &path) else {
                panic!("{root}'s problem is answered");
            };
            problem
                .unknowns
                .into_iter()
                .find(|unknown| unknown.at == [PathStep::Auto(pin_site())])
                .unwrap_or_else(|| panic!("{root} lists its placement's unknown"))
                .placement
        };
        let free = placement("Holder").expect("the placement carries its form");
        assert!(free.free, "{free:?}");
        let seeded = placement("Seeded").expect("the placement carries its form");
        assert!(!seeded.free, "{seeded:?}");
        let names: Vec<&str> = seeded
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect();
        assert_eq!(names, ["seed"]);
    }
}
