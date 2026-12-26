//! The extra trials the default asks for: a literal-form host with a real
//! number written for one unknown of a part and a listed value for every
//! other, read whole as the part's candidates are: verdicts, misses and
//! terms.
//!
//! Not judged: an inner solve such a trial makes at a value between listed
//! ones is the reference's in the literal-form host, judged at no level;
//! nor is an unknown below that stays `auto` with no slot (`Case::below`),
//! which the reference solves in every literal-form host, so a fault in
//! that inner solve that the evidence and the solver share is not seen.

use reify_core::InstancePath;
use reify_eval_instances::UnknownName;

use crate::definition::{Candidate, TermShown, Trial, Tries, Unknown, Verdict};
use crate::design::{Design, Literal};
use crate::evidence::read::{self, Inner, TermRead, Unjudged};
use crate::evidence::verdict;
use crate::program::quiet;
use crate::relation::Relations;
use crate::trials::TermAt;

/// The tries of one part of a level.
pub struct LevelTries<'e> {
    design: &'e Design,
    /// The part's unknowns, by index into the design's list.
    unknowns: Vec<usize>,
    constraints: Vec<InstancePath>,
    /// The part's constraints stated to be `==` constraints.
    equalities: Vec<InstancePath>,
    /// The part's terms, each with whether the part can affect it where it
    /// has no value: as for its candidates, unless it has a value at none.
    terms: Vec<(TermAt, bool)>,
    names: Vec<UnknownName>,
    relations: &'e mut Relations,
    /// Each try that could not be judged; its trial was given as empty.
    pub unjudged: Vec<Unjudged>,
    /// What the inner unknowns at the starts of the tries' verdicts
    /// answered, where a failure or "none found".
    pub inner: Vec<Inner>,
    /// How many hosts the tries made.
    pub made: usize,
}

/// What a part's tries read: its constraints, those of them stated to be
/// `==`, and its terms with whether the part can affect each.
pub struct Asked {
    pub constraints: Vec<InstancePath>,
    pub equalities: Vec<InstancePath>,
    pub terms: Vec<(TermAt, bool)>,
}

impl<'e> LevelTries<'e> {
    pub fn new(
        design: &'e Design,
        unknowns: Vec<usize>,
        asked: Asked,
        names: Vec<UnknownName>,
        relations: &'e mut Relations,
    ) -> Self {
        Self {
            design,
            unknowns,
            constraints: asked.constraints,
            equalities: asked.equalities,
            terms: asked.terms,
            names,
            relations,
            unjudged: Vec::new(),
            inner: Vec::new(),
            made: 0,
        }
    }

    /// The design whose only listed value for each unknown of the part is
    /// `held`'s, `at` in SI units for `unknown`, and the first listed for each
    /// other.
    fn tried(&self, unknown: Unknown, at: f64, held: &Candidate) -> Result<Design, Unjudged> {
        let mut design = self.design.clone();
        for (index, written) in design.unknowns.iter_mut().enumerate() {
            let position = self.unknowns.iter().position(|&u| u == index);
            let value = match position {
                Some(p) if p == unknown => between(&written.values, at)
                    .ok_or_else(|| format!("`{}` is not real, so no try at {at}", written.slot))?,
                Some(p) => written.values[held[p]],
                None => written.values[0],
            };
            written.values = vec![value];
        }
        Ok(design)
    }

    fn try_at(&mut self, unknown: Unknown, at: f64, held: &Candidate) -> Result<Trial, Unjudged> {
        let design = self.tried(unknown, at, held)?;
        let combination = vec![0; design.unknowns.len()];
        let (mut host, loaded) = design
            .at(&combination)
            .loaded()
            .map_err(|why| format!("a try at {}: {why}", design.describe(&combination)))?;
        self.made += 1;
        let owner = design.owner_path();
        let terms: Vec<TermAt> = self.terms.iter().map(|(term, _)| term.clone()).collect();
        let reading = read::read(
            &mut host,
            &loaded,
            &owner,
            &self.constraints,
            &self.equalities,
            &terms,
        );
        quiet(&mut host)?;
        for state in reading.states.iter().flatten() {
            self.inner.extend(state.inner().cloned());
        }
        let reached = self.relations.reached(&self.names);
        let relations = &mut *self.relations;
        let verdicts = reading
            .states
            .iter()
            .map(|state| {
                state.as_ref().map_err(Clone::clone).map(|state| {
                    verdict::verdict(state, &mut |place| relations.affects_place(&reached, place))
                })
            })
            .collect::<Result<Vec<Verdict>, _>>()?;
        let misses = reading
            .misses
            .into_iter()
            .flatten()
            .collect::<Result<Vec<f64>, _>>()?;
        let terms = reading
            .terms
            .into_iter()
            .zip(&self.terms)
            .map(|(read, (_, part_can_affect))| {
                read.map(|read| match read {
                    TermRead::Value { number, .. } => TermShown::Value(number),
                    TermRead::Absent => TermShown::Absent,
                    TermRead::NoValue => TermShown::Undetermined {
                        part_can_affect: *part_can_affect,
                    },
                })
            })
            .collect::<Result<Vec<TermShown>, _>>()?;
        Ok(Trial {
            verdicts,
            misses,
            terms,
        })
    }
}

impl Tries for LevelTries<'_> {
    fn trial(&mut self, unknown: Unknown, at: f64, held: &Candidate) -> Trial {
        self.try_at(unknown, at, held).unwrap_or_else(|why| {
            self.unjudged.push(why);
            Trial {
                verdicts: Vec::new(),
                misses: Vec::new(),
                terms: Vec::new(),
            }
        })
    }
}

/// A value of `at` in SI units of the kind the unknown's listed values are:
/// a length or a plain real.
pub fn between(values: &[Literal], at: f64) -> Option<Literal> {
    match values.first() {
        Some(Literal::Mm(_)) => Some(Literal::Mm(at * 1000.0)),
        Some(Literal::Real(_)) => Some(Literal::Real(at)),
        _ => None,
    }
}
