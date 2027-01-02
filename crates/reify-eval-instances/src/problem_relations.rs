//! Builds the relation a problem carries ([`crate::affect`]) for the
//! arguments and braces its instance was given, from what the second output
//! records per definition (`TableAffects`, PRD solve-on-the-core 5.3): the
//! definition table's for the instance's own members and the instances it
//! writes or makes, and the braces table's for the constraints and
//! objectives its declarer wrote in its braces. Neither record follows what
//! the braces tie to an unknown of the instance through that unknown's solve,
//! since neither holds the other's links: `own_solves` adds it (#13214).
//!
//! It reads only what `problem_of` already has: the member tables, the
//! arguments and the braces, never a cell or a child (scenario S1).
//!
//! A source of a table is named as the problem names it: a member that the
//! problem lists as an unknown, or a constructor's or an argument's `auto`
//! at its site (a claim's included, written by path), is that unknown; a
//! parameter its declarer gives, a path handed into the instance that
//! continues below it (leaf ψ₄ #12087), or what its braces read of their
//! writer, is an input; a parameter given under a guard is both. Any other source is
//! fixed for this instance: a parameter that keeps its default, at a root
//! or where no argument is written, and a path the definition can be
//! handed that this instance is not.
//!
//! The record read is that of the paths the instance is handed
//! ([`records`], introduced by #13149). An argument the definition writes
//! for a sub that a path handed in from further out replaces decides
//! nothing ("The outermost line holds", Leo, 2026-12-15), so what it reads
//! counts for nothing here: the relation is that of the same definition
//! with the argument not written. A line further out under a guard replaces
//! nothing, since then no argument holds, so what the argument further in
//! reads counts.
//!
//! The second output's relation keeps what a parameter's default reads
//! where the parameter is given an argument, so a given parameter's default
//! can make an unknown count that its argument does not read. That errs
//! toward counting, as the pass does wherever it cannot tell (PRD 5.3), but
//! it is a known defect, owned by #13161: the solve of an unknown such a
//! default reads takes in the argument before its first trial
//! (`OwnProblem::inputs_given_to`), so where the argument depends on that
//! unknown through another instance, both solves answer a `cycle` in a
//! model with no loop.
//!
//! A verdict the second output names, a constraint's or a forall block's on
//! one entry ([`VerdictAt`], #13237), is named by the core steps the verdict
//! itself has below the instance ([`Table::verdict`]), so a name the relation
//! lists and one a walk read are equal.

use std::collections::HashMap;

use reify_core::{PathElement, PathStep};
use reify_eval_core::Step;
use reify_eval_source::{
    ArgumentReads, BelowDirectly, GapPlace, InputsReached, InstanceBelow as SourceInstanceBelow,
    MemberTable, ObjectiveAffects, PlaceAffects, Reach as SourceReach, Reached as SourceReached,
    ReachedDirectly, Source, TableAffects, VerdictAt, WrittenValue,
};

use crate::affect::{
    Affectors, ArgumentRead, ArgumentRelation, BelowReach, Input, InputAffects, InstanceBelow,
    ObjectiveRelation, Place, PlaceRelation, ProblemRelation, Reach, Reached, TermRelation,
    UnknownAffects, UnknownsBelow,
};
use crate::constraint_name::{ConstraintName, UnknownName};
use crate::given_arguments::{GivenArguments, handed_in};
use crate::problem::{GuardAt, GuardedLink, LinkGuards, Problem, UnknownAt};
use crate::step_map;
use crate::written_braces::WrittenBraces;

mod by_source;
mod groups;
mod own_solves;

use by_source::BySource;
use own_solves::OwnSolves;

/// What the second output records of an instance's sources, for the paths
/// the instance is handed: of `table`, its definition's, and of the braces
/// its declarer wrote. An instance opened from a structure value is handed
/// those the value carries, so what they replace counts for nothing in it
/// either (introduced by #13178). An instance handed none, a root or one a
/// constructor call makes, reads the plain records.
fn records<'t>(
    table: &'t MemberTable,
    arguments: Option<GivenArguments<'_>>,
    braces: Option<&'t WrittenBraces>,
) -> (&'t TableAffects, Option<&'t TableAffects>) {
    let handed = handed_in(arguments);
    (
        table.affects_by_handed().where_handed(&handed),
        braces.map(|braces| braces.table.affects_by_handed().where_handed(&handed)),
    )
}

/// The relation of `problem`, listed for an instance whose definition's
/// table is `table`, given `arguments` and `braces`.
pub(crate) fn relation_of(
    problem: &Problem,
    table: &MemberTable,
    arguments: Option<GivenArguments<'_>>,
    braces: Option<&WrittenBraces>,
) -> ProblemRelation {
    let (own, braced) = records(table, arguments, braces);
    let names = Names::of(problem, arguments, braced);
    let reach = |source: &Source| names.reach(own.of(source), braced.and_then(|b| b.of(source)));
    let directly = |source: &Source| {
        own.directly_of(source)
            .iter()
            .map(reached_directly)
            .collect()
    };
    let unknowns: Vec<UnknownAffects> = names
        .unknowns
        .listed()
        .iter()
        .map(|(source, unknown)| UnknownAffects {
            unknown: unknown.clone(),
            reach: reach(source),
            directly: directly(source),
        })
        .collect();
    let objectives: Vec<ObjectiveRelation> = own
        .objectives
        .iter()
        .chain(braced.into_iter().flat_map(|braced| &braced.objectives))
        .map(|objective| names.objective(objective))
        .collect();
    let instances_below: Vec<InstanceBelow> = own
        .instances_below
        .iter()
        .map(|below| names.instance_below(below))
        .collect();
    let groups = groups::of(&groups::Listed {
        problem,
        sources: &names.unknowns,
        unknowns: &unknowns,
        objectives: &objectives,
        instances_below: &instances_below,
        own,
        braced,
    });
    let arguments = own
        .arguments
        .iter()
        .map(|read| names.argument(read))
        .collect();
    let as_listed: Vec<PlaceRelation> = own
        .places
        .iter()
        .map(|held| names.place(held, Table::Own))
        .chain(
            braced
                .into_iter()
                .flat_map(|braced| &braced.places)
                .map(|held| names.place(held, Table::Braces)),
        )
        .collect();
    let links = affectors_of_links(&names, own, &as_listed, &objectives);
    let solves = OwnSolves::of(&groups, &unknowns, links);
    let given: Vec<Input> = names
        .inputs
        .listed()
        .iter()
        .map(|(_, input)| input.clone())
        .collect();
    let inputs = names
        .inputs
        .listed()
        .iter()
        .map(|(source, input)| {
            let reach = reach(source);
            InputAffects {
                input: input.clone(),
                read_inside: groups::read_inside(&reach, &own.below_ties),
                listed_for: reach.constraints.clone(),
                reach: solves.followed(input, reach, &as_listed),
                directly: directly(source),
            }
        })
        .collect();
    let places = as_listed
        .iter()
        .map(|held| PlaceRelation {
            place: held.place.clone(),
            affected_by: Affectors {
                unknowns: held.affected_by.unknowns.clone(),
                inputs: solves.inputs_into(&held.affected_by, &given),
            },
        })
        .collect();
    ProblemRelation {
        unknowns,
        inputs,
        objectives,
        groups,
        arguments,
        places,
        instances_below,
        given_to_solves_below: own.below_given.clone(),
    }
}

/// What can affect each link of an instance's two tables: its definition's,
/// `own`, and its braces'. `places` and `objectives` list the definition's
/// first, then the braces'. What a link of the definition gives an unknown is
/// read at the unknown's own place, which the second output already follows
/// through the definition's links; a link of the braces, at the constraint's
/// place or the objective's term.
fn affectors_of_links<'r>(
    names: &Names,
    own: &TableAffects,
    places: &'r [PlaceRelation],
    objectives: &'r [ObjectiveRelation],
) -> Vec<&'r Affectors> {
    let (own_places, braces_places) = places.split_at(own.places.len());
    let place_of: HashMap<&GapPlace, &PlaceRelation> = own
        .places
        .iter()
        .map(|held| &held.place)
        .zip(own_places)
        .collect();
    let unknowns_places = names.unknowns.listed().iter().filter_map(|(source, _)| {
        place_of.get(&match source {
            Source::Member(name) => GapPlace::Member(name.clone()),
            Source::Auto(site) => GapPlace::Auto(site.clone()),
            Source::Handed(_) | Source::Writer(_) => return None,
        })
    });
    let braces_terms = objectives[own.objectives.len()..]
        .iter()
        .flat_map(|objective| &objective.terms)
        .map(|term| &term.affected_by);
    unknowns_places
        .copied()
        .chain(braces_places)
        .map(|held| &held.affected_by)
        .chain(braces_terms)
        .collect()
}

/// Each constraint of `problem`'s own listed under guards, then each of
/// its objectives so listed, with the unknowns and inputs that can affect
/// those guards: the sources the second output records for each guard
/// (the ones the presence mark reads, [`groups::recorded_sources`]), named
/// as the problem names them. An objective is listed at the position the
/// problem's objectives and its relation's both give it.
pub(crate) fn links_of(
    problem: &Problem,
    table: &MemberTable,
    arguments: Option<GivenArguments<'_>>,
    braces: Option<&WrittenBraces>,
) -> Vec<LinkGuards> {
    let (own, braced) = records(table, arguments, braces);
    let names = Names::of(problem, arguments, braced);
    let listed = |link: GuardedLink, guards: &[GuardAt]| {
        let sources: Option<Vec<Source>> = guards
            .iter()
            .map(|guard| groups::recorded_sources(own, braced, guard))
            .collect::<Option<Vec<Vec<Source>>>>()
            .map(|each| each.into_iter().flatten().collect());
        LinkGuards {
            link,
            guards: guards.to_vec(),
            affected_by: sources.map(|sources| names.affectors(&sources)),
        }
    };
    let constraints = problem
        .constraints
        .iter()
        .filter(|constraint| !constraint.guards.is_empty())
        .map(|constraint| {
            listed(
                GuardedLink::Constraint(constraint.at.clone()),
                &constraint.guards,
            )
        });
    let objectives = problem
        .objectives
        .iter()
        .enumerate()
        .filter(|(_, objective)| !objective.guards.is_empty())
        .map(|(at, objective)| listed(GuardedLink::Objective(at), &objective.guards));
    constraints.chain(objectives).collect()
}

/// Which of an instance's tables records a place or a verdict: its
/// definition's, or the braces its declarer wrote.
#[derive(Clone, Copy)]
enum Table {
    Own,
    Braces,
}

impl Table {
    /// The core steps of `verdict`, of this table's constraints, below the
    /// instance.
    fn verdict(self, verdict: &VerdictAt) -> Vec<Step> {
        let constraint = match self {
            Table::Own => step_map::constraint(verdict.constraint),
            Table::Braces => step_map::braces_constraint(verdict.constraint),
        };
        let entry = verdict.entry.clone().map(PathElement::Key);
        [constraint]
            .into_iter()
            .chain(entry.as_ref().map(step_map::element))
            .collect()
    }
}

/// The problem's names for the sources of its tables.
struct Names {
    /// Each unknown the problem lists, as a source of its tables.
    unknowns: BySource<UnknownName>,
    /// Each input the instance is given, as a source of its tables.
    inputs: BySource<Input>,
}

impl Names {
    fn of(
        problem: &Problem,
        arguments: Option<GivenArguments<'_>>,
        braced: Option<&TableAffects>,
    ) -> Self {
        let unknowns = problem
            .unknowns
            .iter()
            .map(|unknown| {
                let source = match &unknown.at {
                    UnknownAt::Member(step) => Source::Member(
                        step_map::member_name(step).expect("a named unknown is a member"),
                    ),
                    UnknownAt::Argument(site) => Source::Auto(site.clone()),
                };
                (source, unknown.name())
            })
            .collect();
        let parameters = arguments
            .map(GivenArguments::parameters)
            .unwrap_or_default()
            .into_iter()
            .map(|parameter| {
                (
                    Source::Member(parameter.clone()),
                    Input::Parameter(parameter),
                )
            });
        let handed = arguments
            .map(GivenArguments::handed_paths)
            .unwrap_or_default()
            .into_iter()
            .map(|path| (Source::Handed(path.clone()), Input::Handed(path)));
        let writer = braced
            .into_iter()
            .flat_map(|braced| &braced.sources)
            .filter_map(|held| match &held.source {
                Source::Writer(read) => Some((held.source.clone(), Input::Writer(read.clone()))),
                Source::Member(_) | Source::Auto(_) | Source::Handed(_) => None,
            });
        Self {
            unknowns: BySource::new(unknowns),
            inputs: BySource::new(parameters.chain(handed).chain(writer).collect()),
        }
    }

    /// What `below`, of the definition's table, records of an instance below.
    fn instance_below(&self, below: &SourceInstanceBelow) -> InstanceBelow {
        InstanceBelow {
            steps: below.steps.clone(),
            may_hold_constraint: below.may_hold_constraint,
            objectives_read_directly_by: self.affectors(&below.objectives_read_directly_by),
            braces_terms: below
                .braces_objectives
                .iter()
                .flat_map(|objective| &objective.terms)
                .map(|sources| self.affectors(sources))
                .collect(),
        }
    }

    /// The unknowns and inputs among `sources`, the unknowns in the
    /// problem's order and the inputs in the instance's.
    fn affectors(&self, sources: &[Source]) -> Affectors {
        Affectors {
            unknowns: self.unknowns.among(sources),
            inputs: self.inputs.among(sources),
        }
    }

    /// What a source reaches, from the definition table's `own` and the
    /// braces table's `braced`, named below the problem's instance.
    fn reach(&self, own: Option<&SourceReach>, braced: Option<&SourceReach>) -> Reach {
        let mut constraints: Vec<ConstraintName> = Vec::new();
        let mut below = Vec::new();
        for (table, reach) in [(Table::Own, own), (Table::Braces, braced)] {
            let verdicts = reach.into_iter().flat_map(|reach| &reach.constraints);
            constraints.extend(verdicts.map(|at| ConstraintName::below_owner(table.verdict(at))));
        }
        for reached in own.into_iter().chain(braced).flat_map(|reach| &reach.below) {
            let inputs = match &reached.reached {
                SourceReached::Whole => Reached::Whole,
                SourceReached::Inputs(inputs) => {
                    let instance = core_steps(&reached.steps);
                    for (table, verdicts) in [
                        (Table::Own, &inputs.constraints),
                        (Table::Braces, &inputs.braces_constraints),
                    ] {
                        constraints.extend(verdicts.iter().map(|at| {
                            let steps = [instance.clone(), table.verdict(at)].concat();
                            ConstraintName::below_owner(steps)
                        }));
                    }
                    Reached::Inputs(below_inputs(inputs))
                }
            };
            below.push(BelowReach {
                steps: reached.steps.clone(),
                reached: inputs,
            });
        }
        Reach { constraints, below }
    }

    /// The place `held` names in the table `table`, below the problem's
    /// instance, with the unknowns and inputs that can affect it: a source
    /// that is neither is fixed for this instance and drops out.
    fn place(&self, held: &PlaceAffects, table: Table) -> PlaceRelation {
        let place = match &held.place {
            GapPlace::Member(name) => Place::Member(name.clone()),
            GapPlace::Element(name) => Place::Element(name.clone()),
            GapPlace::Constraint(at) => {
                Place::Constraint(ConstraintName::below_owner(table.verdict(at)))
            }
            GapPlace::Auto(site) => Place::Auto(site.clone()),
        };
        PlaceRelation {
            place,
            affected_by: self.affectors(&held.sources),
        }
    }

    fn objective(&self, objective: &ObjectiveAffects) -> ObjectiveRelation {
        ObjectiveRelation {
            terms: objective
                .terms
                .iter()
                .map(|term| TermRelation {
                    affected_by: self.affectors(&term.sources),
                })
                .collect(),
            reads_directly: self.affectors(&objective.reads_directly),
        }
    }

    fn argument(&self, reads: &ArgumentReads) -> ArgumentRelation {
        ArgumentRelation {
            read: match &reads.read {
                WrittenValue::Argument { steps, parameter } => ArgumentRead::Argument {
                    steps: steps.clone(),
                    parameter: parameter.clone(),
                },
                WrittenValue::Writer { steps, read } => ArgumentRead::Writer {
                    steps: steps.clone(),
                    read: read.clone(),
                },
            },
            own: self.unknowns.among(&reads.own),
            below: reads
                .below
                .iter()
                .map(|read| {
                    let at = core_steps(&read.steps);
                    UnknownsBelow {
                        steps: read.steps.clone(),
                        unknowns: read
                            .unknowns
                            .iter()
                            .filter_map(|source| {
                                let step = match source {
                                    Source::Member(name) => step_map::member(name),
                                    Source::Auto(site) => step_map::auto(site),
                                    Source::Handed(_) | Source::Writer(_) => return None,
                                };
                                Some(UnknownName::below_owner(
                                    at.iter().cloned().chain([step]).collect(),
                                ))
                            })
                            .collect(),
                        through: read.through.clone(),
                    }
                })
                .collect(),
        }
    }
}

/// The inputs `reached` names of an instance below, typed: each parameter,
/// then each path handed into it, then what its braces read of the problem's
/// instance.
fn below_inputs(reached: &InputsReached) -> Vec<Input> {
    let parameters = reached.inputs.iter().cloned().map(Input::Parameter);
    let handed = reached.handed.iter().cloned().map(Input::Handed);
    let writer = reached.writer.iter().cloned().map(Input::Writer);
    parameters.chain(handed).chain(writer).collect()
}

/// What a source reaches directly of one instance below, typed.
///
/// # Panics
///
/// On an input named by an `auto`, which the second output refuses to
/// record: it names what reaches an instance below by that instance's
/// parameters, the paths it is handed and what its braces read, and an
/// `auto` is an unknown of its own.
fn reached_directly(below: &BelowDirectly) -> BelowReach {
    let reached = match &below.reached {
        ReachedDirectly::Whole => Reached::Whole,
        ReachedDirectly::Inputs(inputs) => Reached::Inputs(
            inputs
                .iter()
                .map(|input| match input {
                    Source::Member(parameter) => Input::Parameter(parameter.clone()),
                    Source::Handed(path) => Input::Handed(path.clone()),
                    Source::Writer(read) => Input::Writer(read.clone()),
                    Source::Auto(site) => panic!(
                        "the second output names an instance below's input by what it is given, \
                         not by an unknown: {site:?}"
                    ),
                })
                .collect(),
        ),
    };
    BelowReach {
        steps: below.steps.clone(),
        reached,
    }
}

/// The core steps of an instance below that the second output names by
/// typed steps.
///
/// # Panics
///
/// On a typed step no kind of this crate declares a child at: the second
/// output names an instance below by a member, an element, a connector or a
/// made site, each of which one is.
fn core_steps(steps: &[PathStep]) -> Vec<Step> {
    step_map::core_steps(steps).unwrap_or_else(|step| {
        panic!("the second output names an instance below by steps the instance declares: {step:?}")
    })
}
