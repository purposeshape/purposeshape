//! The extra trials the default asks for: a literal-form host with a real
//! number written for one unknown of a part and a listed value for every
//! other, read as the part's candidates are.

use reify_core::InstancePath;
use reify_eval_instances::UnknownName;

use crate::definition::{Candidate, Tries, Unknown, Verdict};
use crate::design::{Design, Literal};
use crate::evidence::read::{self, Unjudged};
use crate::evidence::verdict;
use crate::program::quiet;
use crate::relation::Relations;

/// The tries of one part of a level.
pub struct LevelTries<'e> {
    design: &'e Design,
    /// The part's unknowns, by index into the design's list.
    unknowns: Vec<usize>,
    constraints: Vec<InstancePath>,
    names: Vec<UnknownName>,
    relations: &'e mut Relations,
    /// Each try that could not be judged; its verdicts were given as none.
    pub unjudged: Vec<Unjudged>,
    /// How many hosts the tries made.
    pub made: usize,
}

impl<'e> LevelTries<'e> {
    pub fn new(
        design: &'e Design,
        unknowns: Vec<usize>,
        constraints: Vec<InstancePath>,
        names: Vec<UnknownName>,
        relations: &'e mut Relations,
    ) -> Self {
        Self {
            design,
            unknowns,
            constraints,
            names,
            relations,
            unjudged: Vec::new(),
            made: 0,
        }
    }

    /// The design whose only listed value for each unknown of the part is
    /// `held`'s, `at` metres for `unknown`, and the first listed for each
    /// other.
    fn tried(&self, unknown: Unknown, at: f64, held: &Candidate) -> Result<Design, Unjudged> {
        let mut design = self.design.clone();
        for (index, written) in design.unknowns.iter_mut().enumerate() {
            let position = self.unknowns.iter().position(|&u| u == index);
            let value = match position {
                Some(p) if p == unknown => between(&written.values, at).ok_or_else(|| {
                    format!("`{}` is no length, so no try at {at} m", written.slot)
                })?,
                Some(p) => written.values[held[p]],
                None => written.values[0],
            };
            written.values = vec![value];
        }
        Ok(design)
    }

    fn try_at(
        &mut self,
        unknown: Unknown,
        at: f64,
        held: &Candidate,
    ) -> Result<Vec<Verdict>, Unjudged> {
        let design = self.tried(unknown, at, held)?;
        let combination = vec![0; design.unknowns.len()];
        let (mut host, loaded) = design
            .at(&combination)
            .loaded()
            .map_err(|why| format!("a try at {}: {why}", design.describe(&combination)))?;
        self.made += 1;
        let owner = design.owner_path();
        let reading = read::read(&mut host, &loaded, &owner, &self.constraints, &[], &[]);
        quiet(&mut host)?;
        let reached = self.relations.reached(&self.names);
        let relations = &mut *self.relations;
        reading
            .states
            .iter()
            .map(|state| {
                state.as_ref().map_err(Clone::clone).map(|state| {
                    verdict::verdict(state, &mut |place| relations.affects_place(&reached, place))
                })
            })
            .collect()
    }
}

impl Tries for LevelTries<'_> {
    fn verdicts(&mut self, unknown: Unknown, at: f64, held: &Candidate) -> Vec<Verdict> {
        match self.try_at(unknown, at, held) {
            Ok(verdicts) => verdicts,
            Err(why) => {
                self.unjudged.push(why);
                Vec::new()
            }
        }
    }
}

/// A length of `at` metres, where the unknown's listed values are lengths.
fn between(values: &[Literal], at: f64) -> Option<Literal> {
    matches!(values.first(), Some(Literal::Mm(_))).then(|| Literal::Mm(at * 1000.0))
}
