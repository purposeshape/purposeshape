//! The judge's evidence for one level in one context: what the engine
//! shows at every combination of the level's listed values, each a fresh
//! host given the source with a literal for each of the level's slots,
//! turned into the contract's data part by part.
//!
//! From the `auto` form only what the compiler pass says is read
//! (`relation.rs`), which the solver and the judge may share; its own check
//! is counts_pass. Nothing reads a decision, a solve or a planning node of
//! the level's owner.
//!
//! - An unknown whose cell is absent in the literal form is absent and in
//!   no part.
//! - The counting constraints are those any literal-form host finds that
//!   the relation counts for some present unknown.
//! - A link is a counting constraint, or a term used for a present
//!   unknown, with the unknowns it counts or is used for (specification 1,
//!   "Link", PROPOSED: "a link whose presence an unknown can affect ties
//!   every unknown that can affect it or its guard"). One absent at every
//!   combination is no link only where the case states that its guard is
//!   fixed before the first trial; the statement is refused where the
//!   constraint or term is there at any combination.
//! - A part's candidate holds every other unknown at its first listed
//!   value. Each holding of the others must show the part's constraints,
//!   their misses and the terms it uses alike (specification 1, "Trial",
//!   PROPOSED); a difference is the finding "a link reaches two parts".
//! - A term's `read_directly_by` comes from the owner's relation for an
//!   objective the owner holds, and is empty for one held below. Its writer
//!   is the instance holding it, or the one the case states.

mod combinations;
mod fixed;
mod problem;
mod read;
mod tries;
mod verdict;

use reify_core::InstancePath;
use reify_eval_instances::UnknownName;

use fixed::Fixed;
pub use read::{Inner, Unjudged};
use read::{Reading, State, TermRead};
pub use tries::{LevelTries, between};

use crate::case::{Case, Context};
use crate::definition::{Candidate, PartProblem, Sense, Term, TermShown, Trial, Verdict};
use crate::design::Design;
use crate::relation::{Reaches, Relations};
use crate::trials::TermAt;

/// What the engine shows of one level in one context.
pub struct LevelEvidence {
    pub design: Design,
    /// The design's unknowns that are present, by index into its list; a
    /// contract `Unknown` is a position here.
    pub present: Vec<usize>,
    pub absent: Vec<usize>,
    /// The counting constraints, each with the present unknowns it counts
    /// for.
    pub constraints: Vec<(InstancePath, Vec<usize>)>,
    /// The constraints a literal-form host finds that count for no present
    /// unknown: read by no trial, so the owner's summary works them out
    /// first.
    pub uncounted: Vec<InstancePath>,
    /// The used terms, each with the present unknowns it is used for.
    pub terms: Vec<(TermAt, Vec<usize>)>,
    /// Each combination of the design's unknowns, with what it showed.
    pub readings: Vec<(Vec<usize>, Reading)>,
    /// The hosts the evidence made.
    pub hosts: usize,
    equalities: Vec<InstancePath>,
    fixed: Fixed,
    writers: Vec<InstancePath>,
    goal_sense: Option<Sense>,
    names: Vec<UnknownName>,
    relations: Relations,
}

/// One part's problem and candidates, with what could not be judged.
/// Where `unjudged` is not empty, nothing else here may be judged.
#[derive(Debug)]
pub struct PartEvidence {
    /// The part's unknowns, by index into the design's list.
    pub unknowns: Vec<usize>,
    pub constraints: Vec<InstancePath>,
    pub problem: PartProblem,
    pub candidates: Vec<(Candidate, Trial)>,
    pub unjudged: Vec<Unjudged>,
    pub reaches_two_parts: Vec<String>,
    /// What the inner unknowns at the places the part's verdicts start at
    /// answered, where a failure or "none found", in the part's candidates'
    /// trials and in the default's extra trials.
    pub inner: Vec<Inner>,
}

impl LevelEvidence {
    pub fn read(case: &Case, context: &Context) -> Result<Self, Unjudged> {
        let design = case.level(context);
        let equalities = case.equality_paths();
        let shown = combinations::shown(&design, &equalities)?;
        let (host, loaded) = design
            .with_auto()
            .loaded()
            .map_err(|why| format!("written with `auto`: {why}"))?;
        let mut relations = Relations::read(host, loaded, design.owner_path());
        let names = (0..design.unknowns.len())
            .map(|index| {
                relations
                    .unknown_named(&design.unknown_path(index))
                    .ok_or_else(|| {
                        format!(
                            "the owner's problem lists no `{}`",
                            design.unknowns[index].at
                        )
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let reached: Vec<_> = names
            .iter()
            .map(|name| relations.reached(std::slice::from_ref(name)))
            .collect();
        let counted: Vec<(InstancePath, Vec<usize>)> = shown
            .constraints
            .iter()
            .map(|at| {
                let by = (0..names.len()).filter(|&u| relations.counts(&reached[u], at));
                (at.clone(), by.collect())
            })
            .collect();
        let used: Vec<(TermAt, Vec<usize>)> = shown
            .terms
            .iter()
            .map(|term| {
                let by = (0..names.len()).filter(|&u| relations.uses_term(&reached[u], term));
                (term.clone(), by.collect())
            })
            .collect();
        let fixed = Fixed::stated(case, &design, &shown)?;
        let present = shown.present;
        let keep = |by: &Vec<usize>| -> Vec<usize> {
            present
                .iter()
                .enumerate()
                .filter(|(_, u)| by.contains(u))
                .map(|(p, _)| p)
                .collect()
        };
        let uncounted = counted
            .iter()
            .filter(|(_, by)| keep(by).is_empty())
            .map(|(at, _)| at.clone())
            .collect();
        let (constraints, kept_constraints) = kept(counted, keep);
        let (terms, kept_terms) = kept(used, keep);
        let fixed = fixed.kept(&kept_constraints, &kept_terms);
        let readings = shown
            .readings
            .into_iter()
            .map(|(combination, reading)| {
                (combination, reading.kept(&kept_constraints, &kept_terms))
            })
            .collect();
        let writers = terms
            .iter()
            .map(|(term, _)| case.writer_of(&term.instance, term.objective))
            .collect();
        Ok(Self {
            design,
            present,
            absent: shown.absent,
            constraints,
            uncounted,
            terms,
            readings,
            hosts: shown.hosts + 1,
            equalities,
            fixed,
            writers,
            goal_sense: case.goal.as_ref().map(|own| own.sense),
            names,
            relations,
        })
    }

    /// Each link with the present unknowns it ties: every counting
    /// constraint and used term, but one absent at every combination whose
    /// guard the case states is fixed before the first trial.
    pub fn links(&self) -> Vec<Vec<usize>> {
        let constraints = (0..self.constraints.len())
            .filter(|&k| !self.fixed.constraints[k])
            .map(|k| self.constraints[k].1.clone());
        let terms = (0..self.terms.len())
            .filter(|&k| !self.fixed.terms[k])
            .map(|k| self.terms[k].1.clone());
        constraints.chain(terms).collect()
    }

    /// The evidence for the part of the present unknowns at `part`.
    pub fn part(&mut self, part: &[usize]) -> PartEvidence {
        let unknowns: Vec<usize> = part.iter().map(|&p| self.present[p]).collect();
        let constraints = linked_to(&self.constraints, part);
        let terms = linked_to(&self.terms, part);
        let reached = self.relations.reached(&self.part_names(&unknowns));
        let mut unjudged = Vec::new();
        let mut reaches_two_parts = Vec::new();
        let mut held = Vec::new();
        let mut inner = Vec::new();
        for candidate in self.part_candidates(&unknowns) {
            let combination = self.holding(&unknowns, &candidate);
            let reading = reading_at(&self.readings, &combination);
            let shown = verdicts(
                &mut self.relations,
                reading,
                &constraints,
                &reached,
                &mut unjudged,
            );
            let misses_here = misses(reading, &constraints, &mut unjudged);
            let terms_read = terms_of(reading, &terms);
            for (other, other_reading) in &self.readings {
                if other == &combination || unknowns.iter().any(|&u| other[u] != combination[u]) {
                    continue;
                }
                let elsewhere = verdicts(
                    &mut self.relations,
                    other_reading,
                    &constraints,
                    &reached,
                    &mut unjudged,
                );
                let misses_elsewhere = misses(other_reading, &constraints, &mut unjudged);
                let terms_elsewhere = terms_of(other_reading, &terms);
                if elsewhere != shown
                    || misses_elsewhere != misses_here
                    || terms_elsewhere != terms_read
                {
                    reaches_two_parts.push(format!(
                        "a link reaches two parts: at {} the part's constraints show {shown:?}, misses \
                         {misses_here:?} and terms {terms_read:?}; at {} {elsewhere:?}, {misses_elsewhere:?} \
                         and {terms_elsewhere:?}",
                        self.design.describe(&combination),
                        self.design.describe(other)
                    ));
                }
            }
            inner.extend(
                constraints
                    .iter()
                    .filter_map(|&k| reading.states[k].as_ref().ok())
                    .flat_map(State::inner)
                    .cloned(),
            );
            held.push((candidate, combination, shown, misses_here));
        }
        let shown_terms: Vec<Vec<TermShown>> = terms
            .iter()
            .map(|&k| {
                let reads = held.iter().filter_map(|(_, combination, _, _)| {
                    match &reading_at(&self.readings, combination).terms[k] {
                        Ok(read) => Some(read),
                        Err(why) => {
                            unjudged.push(why.clone());
                            None
                        }
                    }
                });
                verdict::terms_shown(&reads.collect::<Vec<_>>())
            })
            .collect();
        let problem = self
            .problem(&unknowns, &constraints, &terms)
            .unwrap_or_else(|why| {
                unjudged.push(why);
                PartProblem {
                    unknowns: Vec::new(),
                    equalities: Vec::new(),
                    terms: Vec::new(),
                }
            });
        let candidates = held
            .into_iter()
            .enumerate()
            .map(|(index, (candidate, _, verdicts, misses))| {
                let terms = shown_terms
                    .iter()
                    .filter_map(|shown| shown.get(index).copied())
                    .collect();
                (
                    candidate,
                    Trial {
                        verdicts,
                        misses,
                        terms,
                    },
                )
            })
            .collect();
        unjudged.sort();
        unjudged.dedup();
        inner.dedup();
        PartEvidence {
            inner,
            unknowns,
            constraints: constraints
                .iter()
                .map(|&k| self.constraints[k].0.clone())
                .collect(),
            problem,
            candidates,
            unjudged,
            reaches_two_parts,
        }
    }

    /// The owner's groups, each as the design's unknowns it holds, by
    /// index; none where the owner's problem cannot be read.
    pub fn groups(&mut self) -> Vec<Vec<usize>> {
        let Some(relation) = self.relations.owner_relation() else {
            return Vec::new();
        };
        relation
            .groups
            .iter()
            .map(|group| {
                (0..self.names.len())
                    .filter(|&u| group.unknowns.contains(&self.names[u]))
                    .collect()
            })
            .collect()
    }

    /// The extra trials of the part at `part`, between listed values.
    pub fn tries(&mut self, part: &[usize]) -> LevelTries<'_> {
        let unknowns: Vec<usize> = part.iter().map(|&p| self.present[p]).collect();
        let constraints: Vec<InstancePath> = linked_to(&self.constraints, part)
            .into_iter()
            .map(|k| self.constraints[k].0.clone())
            .collect();
        let equalities = constraints
            .iter()
            .filter(|at| self.equalities.contains(at))
            .cloned()
            .collect();
        let combinations: Vec<Vec<usize>> = self
            .part_candidates(&unknowns)
            .iter()
            .map(|candidate| self.holding(&unknowns, candidate))
            .collect();
        let terms = linked_to(&self.terms, part)
            .into_iter()
            .map(|k| {
                let has_a_value_somewhere = combinations.iter().any(|combination| {
                    reading_at(&self.readings, combination).terms[k] != Ok(TermRead::NoValue)
                });
                (self.terms[k].0.clone(), has_a_value_somewhere)
            })
            .collect();
        let asked = tries::Asked {
            constraints,
            equalities,
            terms,
        };
        let names = self.part_names(&unknowns);
        LevelTries::new(&self.design, unknowns, asked, names, &mut self.relations)
    }

    fn part_names(&self, unknowns: &[usize]) -> Vec<UnknownName> {
        unknowns.iter().map(|&u| self.names[u].clone()).collect()
    }

    /// Every candidate of the part of `unknowns`, as positions into each
    /// one's list.
    fn part_candidates(&self, unknowns: &[usize]) -> Vec<Candidate> {
        Design {
            unknowns: unknowns
                .iter()
                .map(|&u| self.design.unknowns[u].clone())
                .collect(),
            ..self.design.clone()
        }
        .combinations()
    }

    /// The combination of the design's unknowns holding `candidate` for
    /// `unknowns` and every other at its first listed value.
    fn holding(&self, unknowns: &[usize], candidate: &[usize]) -> Vec<usize> {
        let mut combination = vec![0; self.design.unknowns.len()];
        for (&u, &value) in unknowns.iter().zip(candidate) {
            combination[u] = value;
        }
        combination
    }

    fn problem(
        &mut self,
        unknowns: &[usize],
        constraints: &[usize],
        terms: &[usize],
    ) -> Result<PartProblem, Unjudged> {
        let listed = unknowns
            .iter()
            .map(|&u| problem::listed(&self.design.unknowns[u].values))
            .collect();
        let equalities = constraints
            .iter()
            .map(|&k| self.equalities.contains(&self.constraints[k].0))
            .collect();
        let part_names = self.part_names(unknowns);
        let terms = terms
            .iter()
            .map(|&k| self.term(k, &part_names))
            .collect::<Result<_, _>>()?;
        Ok(PartProblem {
            unknowns: listed,
            equalities,
            terms,
        })
    }

    fn term(&mut self, k: usize, part_names: &[UnknownName]) -> Result<Term, Unjudged> {
        let dimension = self
            .readings
            .iter()
            .find_map(|(_, reading)| match &reading.terms[k] {
                Ok(TermRead::Value { dimension, .. }) => Some(dimension.clone()),
                _ => None,
            })
            .unwrap_or_else(|| "no value seen".to_owned());
        let used = problem::UsedTerm {
            at: &self.terms[k].0,
            writer: &self.writers[k],
            owner: &self.design.owner_path(),
            goal_sense: self.goal_sense,
            dimension,
        };
        problem::term(&mut self.relations, &used, part_names)
    }
}

/// The entries linked to an unknown of `part`, by index.
fn linked_to<T>(entries: &[(T, Vec<usize>)], part: &[usize]) -> Vec<usize> {
    (0..entries.len())
        .filter(|&k| entries[k].1.iter().any(|p| part.contains(p)))
        .collect()
}

fn reading_at<'r>(readings: &'r [(Vec<usize>, Reading)], combination: &[usize]) -> &'r Reading {
    &readings
        .iter()
        .find(|(at, _)| at == combination)
        .unwrap_or_else(|| panic!("every combination was read, {combination:?} too"))
        .1
}

/// The verdicts of the constraints at `constraints` in `reading`, a cause
/// judged by what `reached` can affect; each that cannot be judged goes to
/// `unjudged`.
fn verdicts(
    relations: &mut Relations,
    reading: &Reading,
    constraints: &[usize],
    reached: &Reaches,
    unjudged: &mut Vec<Unjudged>,
) -> Vec<Verdict> {
    constraints
        .iter()
        .filter_map(|&k| match &reading.states[k] {
            Ok(state) => Some(verdict::verdict(state, &mut |place| {
                relations.affects_place(reached, place)
            })),
            Err(why) => {
                unjudged.push(why.clone());
                None
            }
        })
        .collect()
}

/// The terms at `terms` in `reading`, as read.
fn terms_of<'r>(reading: &'r Reading, terms: &[usize]) -> Vec<&'r Result<TermRead, Unjudged>> {
    terms.iter().map(|&k| &reading.terms[k]).collect()
}

/// The misses of the satisfied stated `==` constraints at `constraints`.
fn misses(reading: &Reading, constraints: &[usize], unjudged: &mut Vec<Unjudged>) -> Vec<f64> {
    constraints
        .iter()
        .filter_map(|&k| reading.misses[k].clone())
        .filter_map(|miss| miss.map_err(|why| unjudged.push(why)).ok())
        .collect()
}

/// The entries some present unknown keeps, each with the positions among
/// the present unknowns that `keep` maps its unknowns to; and the indices
/// kept, into the original list.
fn kept<T>(
    entries: Vec<(T, Vec<usize>)>,
    keep: impl Fn(&Vec<usize>) -> Vec<usize>,
) -> (Vec<(T, Vec<usize>)>, Vec<usize>) {
    let mut kept_entries = Vec::new();
    let mut indices = Vec::new();
    for (index, (entry, by)) in entries.into_iter().enumerate() {
        let by = keep(&by);
        if !by.is_empty() {
            kept_entries.push((entry, by));
            indices.push(index);
        }
    }
    (kept_entries, indices)
}
