//! One part the probe built, read in its design's words: which of the
//! design's unknowns each auto of its flat problem is, the value a trial
//! of the design gives each auto, the probe's walked trial at a point, and
//! each name the flat problem gives as a path below the root. The flat
//! problem's autos are exactly the unknowns the probe asked the part for,
//! in its order.

use reify_core::{InstancePath, PathStep};
use reify_eval_instances::flat_problem::{Flat, FlatProblem};
use reify_ir::Value;

use crate::design::Design;
use crate::probe::{PartBuilt, WalkedPoint};
use crate::trials::{Trial, joined};

pub struct Part<'a> {
    pub design: &'a Design,
    pub flat: &'a Flat,
    pub short_of_group: bool,
    /// The design's index of each auto's unknown, in the autos' order.
    pub autos: Vec<usize>,
    /// Each trial the probe walked the part at, its indices in the autos'
    /// order; none for a part short of its group.
    pub walked: &'a [WalkedPoint],
}

impl<'a> Part<'a> {
    /// The part `built`, whose flat problem is `flat`, of `design`; or how
    /// its autos differ from the unknowns the probe asked for, or the auto
    /// no unknown of the design is.
    pub fn of(design: &'a Design, built: &'a PartBuilt, flat: &'a Flat) -> Result<Self, String> {
        let problem = flat.problem();
        let asked: Vec<_> = built.unknowns.iter().map(|name| name.typed()).collect();
        let autos: Vec<_> = (0..problem.autos().len())
            .map(|auto| problem.unknown(auto).typed())
            .collect();
        if autos != asked {
            return Err(format!(
                "its flat problem's autos are the unknowns {autos:?}, where the probe asked for \
                 {asked:?}"
            ));
        }
        let autos = autos
            .iter()
            .enumerate()
            .map(|(auto, steps)| {
                (0..design.unknowns.len())
                    .find(|&index| below_owner(design, &design.unknown_path(index)) == *steps)
                    .ok_or_else(|| format!("its auto {auto} is the unknown {steps:?}, which the design does not list"))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            design,
            flat,
            short_of_group: built.short_of_group,
            autos,
            walked: &built.walked,
        })
    }

    /// The trial the probe walked the part at the point of the literal
    /// form's `trial`; none where it walked none there.
    pub fn walked_at(&self, trial: &Trial) -> Option<&'a WalkedPoint> {
        self.walked
            .iter()
            .find(|point| self.agrees(trial, &point.indices))
    }

    pub fn problem(&self) -> &'a FlatProblem {
        self.flat.problem()
    }

    /// Its unknowns' slots, in the autos' order.
    pub fn slots(&self) -> Vec<&'static str> {
        self.autos
            .iter()
            .map(|&index| self.design.unknowns[index].slot)
            .collect()
    }

    /// The part in words: its slots, and whether it is short of its group.
    pub fn describe(&self) -> String {
        let slots = self.slots().join(", ");
        match self.short_of_group {
            true => format!("the part {{{slots}}}, short of its group"),
            false => format!("the part {{{slots}}}"),
        }
    }

    /// The value the trial `trial` gives each auto, in the autos' order.
    pub fn point(&self, trial: &Trial) -> Vec<Value> {
        let indices: Vec<usize> = self
            .autos
            .iter()
            .map(|&index| trial.combination[index])
            .collect();
        self.point_at(&indices)
    }

    /// The value each auto takes at `indices`, an index per auto into its
    /// unknown's values, in the autos' order.
    pub fn point_at(&self, indices: &[usize]) -> Vec<Value> {
        self.autos
            .iter()
            .zip(indices)
            .map(|(&unknown, &index)| self.design.unknowns[unknown].values[index].value())
            .collect()
    }

    /// Whether the trial `trial` gives each auto the value at `indices`.
    pub fn agrees(&self, trial: &Trial, indices: &[usize]) -> bool {
        self.autos
            .iter()
            .zip(indices)
            .all(|(&unknown, &index)| trial.combination[unknown] == index)
    }

    /// The point at `indices`, an index per auto, in words.
    pub fn describe_indices(&self, indices: &[usize]) -> String {
        self.autos
            .iter()
            .zip(indices)
            .map(|(&unknown, &index)| {
                let unknown = &self.design.unknowns[unknown];
                format!("{} = {}", unknown.slot, unknown.values[index].source())
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The path below the root of a name the flat problem gives by its
    /// steps below the owner.
    pub fn at(&self, steps: &[PathStep]) -> InstancePath {
        joined(&self.design.owner_path(), steps)
    }
}

/// The steps below `design`'s owner of `path`, a path at or below it.
fn below_owner(design: &Design, path: &InstancePath) -> Vec<PathStep> {
    let owner = design.owner_path().steps().len();
    path.steps()[owner..].to_vec()
}
