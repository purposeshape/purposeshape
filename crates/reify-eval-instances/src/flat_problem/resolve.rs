//! The resolution and plainness of a part's flat problem: for each
//! counting constraint ([`super::reach`]) but a link read absent, every
//! reference of its unit placed below the owner by the cause follower's
//! binding placement and resolved to an auto, a value or a cell expanded
//! through the formula its instance's problem records; the first place
//! reached other than through a plain formula marks the constraint not
//! plain, and so does counting for an unknown of the owner outside the
//! part. What it resolved is kept, every unit run plainly with where each
//! of its references reads, for the assembly ([`super::assemble`]).

use std::collections::HashMap;
use std::sync::Arc;

use reify_core::{AutoSite, PathStep, ValueCellId};
use reify_eval_core::{Cx, InputKey, Step};
use reify_eval_source::{MeasureShape, Reference, ReferenceRead, Unit, is_geometry_type};
use reify_ir::CompiledExpr;

use super::outcome::{FlatFailed, NotPlain, NotPlainBecause};
use super::reach::{Boxed, Counting, Reach, Reached, joined};
use crate::adapter;
use crate::affect::Place;
use crate::before_trial::{LinkPresence, OwnProblem, OwnUnknown};
use crate::cause_follow::{self, Placed};
use crate::constraint_name::{ConstraintName, Located, PlaceName, UnknownName};
use crate::core_seam::{self, Read};
use crate::declarations::{self, ConstraintSource};
use crate::formulas::{Formula, VerdictFormula};
use crate::part_reach::{self, Affects};
use crate::placed_read;
use crate::problem::{Problem, UnknownAt};
use crate::step_map;

/// What resolving a part gave: the constraints taken, those left out, the
/// instances reached whose constraints could not be listed, and every place
/// resolved.
pub(super) struct Resolved {
    pub(super) plain: Vec<PlainConstraint>,
    pub(super) not_plain: Vec<NotPlain>,
    pub(super) unentered: Vec<PlaceName>,
    pub(super) places: Places,
}

/// A counting constraint resolved plain: its name, its node below the
/// owner, whose run ([`Places::run`]) is its verdict's unit, and its
/// measure's shape where that unit is its measure's.
pub(super) struct PlainConstraint {
    pub(super) name: ConstraintName,
    pub(super) node: Vec<Step>,
    pub(super) shape: Option<MeasureShape>,
}

/// Where a reference of a unit run below the owner reads: a place.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Key {
    /// The place at these steps below the owner.
    Below(Vec<Step>),
    /// A name of the owner's writer, at these steps below the writer.
    Outside(Vec<Step>),
}

/// A unit run plainly at a node below the owner, with the place each of
/// its references reads, by the id its tree reads it as.
pub(super) struct Run {
    pub(super) unit: Arc<Unit>,
    pub(super) targets: Vec<(ValueCellId, Key)>,
}

/// What a place is, followed through every alias.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PlaceKind {
    /// The part unknown at this position of the part.
    Auto(usize),
    /// A value the part cannot affect, read before the first trial.
    Value,
    /// A cell expanded through its plain formula, whose run is at its
    /// place.
    Cell,
}

/// Every place resolved, every unit run plainly, and each place that is
/// another's alias.
pub(super) struct Places {
    resolutions: HashMap<Vec<Step>, Option<Resolution>>,
    runs: HashMap<Vec<Step>, Run>,
    /// Each place whose cell passes on another's value: an `auto` argument,
    /// passing on its writer's unknown.
    aliases: HashMap<Vec<Step>, Key>,
}

impl Places {
    /// The place `key` names, followed through every alias.
    pub(super) fn canonical(&self, key: &Key) -> Key {
        let mut key = key.clone();
        while let Key::Below(steps) = &key
            && let Some(alias) = self.aliases.get(steps)
        {
            key = alias.clone();
        }
        key
    }

    /// What the place `key` is, `key` followed through every alias; none
    /// where it was not resolved plain.
    pub(super) fn kind(&self, key: &Key) -> Option<PlaceKind> {
        match self.canonical(key) {
            Key::Outside(_) => Some(PlaceKind::Value),
            Key::Below(steps) => match self.resolutions.get(&steps)? {
                Some(Resolution::Auto(position)) => Some(PlaceKind::Auto(*position)),
                Some(Resolution::Value) => Some(PlaceKind::Value),
                Some(Resolution::Cell) if self.runs.contains_key(&steps) => Some(PlaceKind::Cell),
                Some(Resolution::Cell | Resolution::NotPlain(..)) | None => None,
            },
        }
    }

    /// The unit run plainly at the node at `node`.
    pub(super) fn run(&self, node: &[Step]) -> Option<&Run> {
        self.runs.get(node)
    }
}

/// What a place below the owner resolves to.
#[derive(Debug, Clone, PartialEq)]
enum Resolution {
    /// The part unknown at this position of the part.
    Auto(usize),
    /// A value the part cannot affect, read before the first trial.
    Value,
    /// A cell expanded through its plain formula.
    Cell,
    /// Reached other than through a plain formula.
    NotPlain(NotPlainBecause, PlaceName),
}

impl From<Reached> for Resolution {
    /// What every place of an instance not entered resolves to.
    fn from(reached: Reached) -> Self {
        match reached {
            Reached::Value | Reached::Entered => Resolution::Value,
            Reached::NotPlain(because, at) => Resolution::NotPlain(because, at),
        }
    }
}

pub(super) struct Resolver<'a> {
    cx: &'a Cx,
    /// Each part unknown's step below the owner, in the part's order.
    part: Vec<Step>,
    /// Each of the owner's unknowns' steps below it.
    owner_unknowns: Vec<Step>,
    reach: Reach<'a>,
    /// Each owner constraint under guards no part unknown can affect,
    /// with whether it is there, read before the first trial.
    links: Vec<(ConstraintName, LinkPresence)>,
    /// Each place resolved, and each being expanded (`None`).
    places: HashMap<Vec<Step>, Option<Resolution>>,
    /// Each unit run plainly, by its node.
    runs: HashMap<Vec<Step>, Run>,
    /// Each place that is another's alias.
    aliases: HashMap<Vec<Step>, Key>,
    units: HashMap<InputKey, Arc<Unit>>,
    /// The constraint being resolved, which a failure names.
    resolving: Option<ConstraintName>,
}

impl<'a> Resolver<'a> {
    /// The resolver of the part `part` of the owner's unknowns, whose
    /// problem is `owner`, its links read before the first trial `links`
    /// (`before_trial::link_presence`).
    pub(super) fn new(
        cx: &'a Cx,
        owner: &OwnProblem,
        part: &[OwnUnknown<'_>],
        links: Vec<(ConstraintName, LinkPresence)>,
    ) -> Self {
        let names: Vec<UnknownName> = part.iter().map(OwnUnknown::name).collect();
        Self {
            cx,
            part: part.iter().map(OwnUnknown::step).collect(),
            owner_unknowns: owner.unknowns().map(|unknown| unknown.step()).collect(),
            reach: Reach::new(cx, owner, &names),
            links,
            places: HashMap::new(),
            runs: HashMap::new(),
            aliases: HashMap::new(),
            units: HashMap::new(),
            resolving: None,
        }
    }

    /// Every counting constraint, resolved, the units of their verdicts
    /// read in one request. A link read absent ties nothing and the engine
    /// does not enforce it, so it is neither taken nor left out: it is not
    /// a counting constraint of the part.
    pub(super) async fn resolved(mut self) -> Result<Resolved, FlatFailed> {
        let Counting {
            constraints: mut counting,
            shared,
            unentered,
        } = self.reach.counting().await?;
        counting.retain(|(instance, at)| !self.absent(instance, at));
        let asked: Vec<(InputKey, ConstraintName)> = counting
            .iter()
            .filter_map(
                |(instance, at)| match self.constraint_formula(instance, at)?.1 {
                    VerdictFormula::Constraint(source) => Some((
                        verdict_unit(&source).clone(),
                        ConstraintName::below_owner(joined(instance, [at])),
                    )),
                    VerdictFormula::OverElements | VerdictFormula::NotAnExpression => None,
                },
            )
            .collect();
        let keys = asked.iter().map(|(key, _)| key.clone()).collect();
        if let Err(key) = self.read_units(keys).await {
            let (_, constraint) = asked
                .into_iter()
                .find(|(asked, _)| *asked == key)
                .expect("each unit read is a verdict's unit some constraint asked for");
            return Err(FlatFailed::Unresolved {
                constraint,
                reference: gave_no_unit(&key),
            });
        }
        let mut plain = Vec::new();
        let mut not_plain = Vec::new();
        for (instance, at) in counting {
            let node = joined(&instance, [&at]);
            let name = ConstraintName::below_owner(node.clone());
            self.resolving = Some(name.clone());
            let also_others = shared.contains(&(instance.clone(), at.clone()));
            match self.constraint(&instance, &at, also_others).await? {
                None => {
                    let shape = match self.constraint_formula(&instance, &at) {
                        Some((_, VerdictFormula::Constraint(source))) => measure_shape(&source),
                        _ => None,
                    };
                    plain.push(PlainConstraint { name, node, shape });
                }
                Some((because, place)) => not_plain.push(NotPlain {
                    constraint: name,
                    because,
                    at: place,
                }),
            }
        }
        Ok(Resolved {
            plain,
            not_plain,
            unentered,
            places: Places {
                resolutions: self.places,
                runs: self.runs,
                aliases: self.aliases,
            },
        })
    }

    /// The constraint at `at` of the instance at `instance`, which counts
    /// for an unknown of the owner outside the part too where `shared`:
    /// none where it is plain, else why not and where.
    async fn constraint(
        &mut self,
        instance: &[Step],
        at: &Step,
        shared: bool,
    ) -> Result<Option<(NotPlainBecause, PlaceName)>, FlatFailed> {
        let node = joined(instance, [at]);
        let here = PlaceName::new(node.clone(), Located::Below);
        let Some((problem, formula)) = self.constraint_formula(instance, at) else {
            return Err(self.unresolved(format!("the constraint at {node:?} has no formula")));
        };
        let source = match formula {
            VerdictFormula::OverElements => return Ok(Some((NotPlainBecause::OverElements, here))),
            VerdictFormula::NotAnExpression => {
                return Ok(Some((NotPlainBecause::NotAnExpression, here)));
            }
            VerdictFormula::Constraint(source) => source,
        };
        if self.guarded(instance, &problem, at) {
            return Ok(Some((NotPlainBecause::Guarded, here)));
        }
        if shared {
            return Ok(Some((NotPlainBecause::OtherUnknown, here)));
        }
        let unit = self.unit(verdict_unit(&source)).await?;
        match self.references(&node, true, &problem, &unit).await? {
            Resolution::NotPlain(because, place) => Ok(Some((because, place))),
            Resolution::Auto(_) | Resolution::Value | Resolution::Cell => Ok(None),
        }
    }

    /// The problem of the entered instance at `instance` and the formula
    /// of its constraint at `at`; none where it records none.
    fn constraint_formula(
        &self,
        instance: &[Step],
        at: &Step,
    ) -> Option<(Arc<Problem>, VerdictFormula)> {
        let problem = self.reach.problem(instance)?;
        let formula = problem
            .formulas
            .constraints
            .iter()
            .find(|constraint| constraint.at == *at)?
            .formula
            .clone();
        Some((problem, formula))
    }

    /// Whether the constraint at `at` of the instance at `instance` is a
    /// link of the owner read absent before the first trial.
    fn absent(&self, instance: &[Step], at: &Step) -> bool {
        instance.is_empty() && self.link(at) == Some(LinkPresence::Absent)
    }

    /// Whether the owner's constraint at `at` was read before the first
    /// trial, and if so whether it is there.
    fn link(&self, at: &Step) -> Option<LinkPresence> {
        let name = ConstraintName::below_owner(vec![at.clone()]);
        self.links
            .iter()
            .find(|(link, _)| *link == name)
            .map(|(_, presence)| *presence)
    }

    /// Whether the constraint at `at` of the instance at `instance`, whose
    /// problem is `problem`, is listed under a guard that does not plainly
    /// hold for the part: at the owner, any but a link read present before
    /// the first trial (one whose guards a part unknown can affect, or
    /// whose guards' sources are not recorded, is not read; one read
    /// undefined ties, but the engine does not judge it as present); below
    /// it, any guard, for where it cannot tell, it counts.
    fn guarded(&self, instance: &[Step], problem: &Problem, at: &Step) -> bool {
        let listed = problem
            .constraints
            .iter()
            .find(|constraint| constraint.at == *at)
            .is_some_and(|constraint| !constraint.guards.is_empty());
        if !listed {
            return false;
        }
        !instance.is_empty() || self.link(at) != Some(LinkPresence::Present)
    }

    /// What the unit `unit`, run by the node at `node` (a verdict where
    /// `verdict`) of the instance whose problem is `problem`, reaches: the
    /// first reach that is not plain, else plain, its run kept.
    fn references<'f>(
        &'f mut self,
        node: &'f [Step],
        verdict: bool,
        problem: &'f Arc<Problem>,
        unit: &'f Arc<Unit>,
    ) -> Boxed<'f, Resolution> {
        Box::pin(async move {
            let here = PlaceName::new(node.to_vec(), Located::Below);
            if let Some(because) = unit_not_plain(unit) {
                return Ok(Resolution::NotPlain(because, here));
            }
            let mut targets = Vec::new();
            for reference in unit.references.iter() {
                let (resolution, target) =
                    self.reference(node, verdict, problem, reference).await?;
                match (resolution, target) {
                    (resolution @ Resolution::NotPlain(..), _) => return Ok(resolution),
                    (_, Some(target)) => targets.push((reference.id.clone(), target)),
                    (_, None) => {
                        return Err(self.unresolved(format!(
                            "{:?} {:?}, read at {node:?}, resolved plain but read no place",
                            reference.root, reference.steps
                        )));
                    }
                }
            }
            self.runs.insert(
                node.to_vec(),
                Run {
                    unit: Arc::clone(unit),
                    targets,
                },
            );
            Ok(Resolution::Cell)
        })
    }

    /// What `reference`, read by the node at `node`, resolves to, and the
    /// place it reads: a presence, a structural query, an argument's
    /// unknown and a read ending at an `/open` or `/as-value` are not
    /// plain; any other is placed below the owner, a name of the owner's
    /// writer being a value.
    async fn reference(
        &mut self,
        node: &[Step],
        verdict: bool,
        problem: &Problem,
        reference: &Reference,
    ) -> Result<(Resolution, Option<Key>), FlatFailed> {
        let here = PlaceName::new(node.to_vec(), Located::Below);
        let not_plain = |because| Ok((Resolution::NotPlain(because, here.clone()), None));
        match &reference.read {
            ReferenceRead::Value => {}
            ReferenceRead::Presence | ReferenceRead::Query(_) => {
                return not_plain(NotPlainBecause::NotAnExpression);
            }
            ReferenceRead::ArgumentUnknown { .. } => {
                return not_plain(NotPlainBecause::MadeInstance);
            }
        }
        if matches!(
            reference.steps.last(),
            Some(PathStep::AsValue | PathStep::Open(_))
        ) {
            return not_plain(NotPlainBecause::NotAnExpression);
        }
        let Ok(read) = adapter::core_ref(reference) else {
            return not_plain(NotPlainBecause::MadeInstance);
        };
        match cause_follow::placed(node, verdict, Some(problem), &read) {
            Placed::Below(steps) => {
                let resolution = self.place(steps.clone()).await?;
                Ok((resolution, Some(Key::Below(steps))))
            }
            Placed::Outside => Ok((Resolution::Value, Some(Key::Outside(read.steps().to_vec())))),
            Placed::Unplaced => Err(self.unresolved(format!(
                "{:?} {:?}, read at {node:?}, is placed nowhere",
                reference.root, reference.steps
            ))),
        }
    }

    /// What the place at `steps` below the owner resolves to, once; a place
    /// whose formulas read it again is the module's failure.
    fn place(&mut self, steps: Vec<Step>) -> Boxed<'_, Resolution> {
        Box::pin(async move {
            match self.places.get(&steps) {
                Some(Some(resolution)) => return Ok(resolution.clone()),
                Some(None) => {
                    return Err(
                        self.unresolved(format!("the formulas at {steps:?} read themselves"))
                    );
                }
                None => {}
            }
            self.places.insert(steps.clone(), None);
            let resolution = self.resolve(&steps).await?;
            self.places.insert(steps, Some(resolution.clone()));
            Ok(resolution)
        })
    }

    /// What the place at `steps` below the owner resolves to: a part
    /// unknown is an auto; a place the part cannot affect a value; a count
    /// or an element it can affect is not plain; an unknown below the owner
    /// is decided by its own solve; an unknown of the owner outside the
    /// part is not the part's to read as a value; a member is expanded
    /// through its formula.
    async fn resolve(&mut self, steps: &[Step]) -> Result<Resolution, FlatFailed> {
        let here = PlaceName::new(steps.to_vec(), Located::Below);
        let not_plain = |because| Ok(Resolution::NotPlain(because, here.clone()));
        if let [only] = steps {
            if let Some(position) = self.part.iter().position(|step| step == only) {
                return Ok(Resolution::Auto(position));
            }
            if self.owner_unknowns.contains(only) {
                return not_plain(NotPlainBecause::OtherUnknown);
            }
        }
        if let Some((last, holder)) = steps.split_last()
            && let Some(collection) = step_map::count_name(last)
        {
            return match self
                .reach
                .affects_at(holder, &Place::Element(collection))
                .await?
            {
                Err(reached) => Ok(reached.into()),
                Ok(Affects::No) => Ok(Resolution::Value),
                Ok(Affects::Yes | Affects::Unlisted) => not_plain(NotPlainBecause::Count),
            };
        }
        let Some((holder, place)) = part_reach::held(steps) else {
            return not_plain(NotPlainBecause::NotAnExpression);
        };
        match self.reach.affects_at(&holder, &place).await? {
            Err(reached) => return Ok(reached.into()),
            Ok(Affects::No) => return Ok(Resolution::Value),
            Ok(Affects::Yes | Affects::Unlisted) => {}
        }
        let problem = self
            .reach
            .problem(&holder)
            .expect("an instance the part's reach answered for is entered");
        let below_owner = !holder.is_empty();
        let last = steps.last().expect("a held place has a step");
        match &place {
            Place::Element(_) => not_plain(NotPlainBecause::Count),
            Place::Constraint(_) => not_plain(NotPlainBecause::NotAnExpression),
            Place::Auto(_) if below_owner => not_plain(NotPlainBecause::InnerSolve),
            Place::Auto(_) => not_plain(NotPlainBecause::OtherUnknown),
            Place::Member(_) => {
                let unknown = problem
                    .unknowns
                    .iter()
                    .any(|unknown| unknown.at == UnknownAt::Member(last.clone()));
                if unknown {
                    return match below_owner {
                        true => not_plain(NotPlainBecause::InnerSolve),
                        false => not_plain(NotPlainBecause::OtherUnknown),
                    };
                }
                let Some(cell) = problem.formulas.cells.iter().find(|cell| cell.at == *last) else {
                    return not_plain(NotPlainBecause::NotAnExpression);
                };
                match cell.formula.clone() {
                    Formula::Unit { unit } => {
                        let unit = self.unit(&unit).await?;
                        self.references(steps, false, &problem, &unit).await
                    }
                    Formula::WritersUnknown(site) => {
                        self.writers_unknown(steps, &holder, 1, &site).await
                    }
                    Formula::HandedUnknown { writers_up, site } => {
                        self.writers_unknown(steps, &holder, writers_up, &site)
                            .await
                    }
                    Formula::OwnUnknown | Formula::OwnSiteUnknown(_) if below_owner => {
                        not_plain(NotPlainBecause::InnerSolve)
                    }
                    Formula::OwnUnknown | Formula::OwnSiteUnknown(_) => {
                        not_plain(NotPlainBecause::OtherUnknown)
                    }
                    Formula::Made => not_plain(NotPlainBecause::MadeInstance),
                    Formula::Guarded => not_plain(NotPlainBecause::Guarded),
                    Formula::Nothing | Formula::NotAnExpression => {
                        not_plain(NotPlainBecause::NotAnExpression)
                    }
                }
            }
        }
    }

    /// What the cell at `steps`, of the instance at `holder`, resolves to
    /// where it passes on the unknown at `site` of the writer `writers_up`
    /// writers above that instance: that unknown, aliased as the cell; not
    /// plain where that writer is not below the owner, which the flat
    /// problem cannot place.
    async fn writers_unknown(
        &mut self,
        steps: &[Step],
        holder: &[Step],
        writers_up: u32,
        site: &AutoSite,
    ) -> Result<Resolution, FlatFailed> {
        let writer =
            (0..writers_up).try_fold(holder.to_vec(), |at, _| cause_follow::writer_below(&at));
        let Some(writer) = writer else {
            return Ok(Resolution::NotPlain(
                NotPlainBecause::InnerSolve,
                PlaceName::new(steps.to_vec(), Located::Below),
            ));
        };
        let passed_on = joined(&writer, [&step_map::auto(site)]);
        self.aliases
            .insert(steps.to_vec(), Key::Below(passed_on.clone()));
        self.place(passed_on).await
    }

    /// The unit at `key`, read once.
    async fn unit(&mut self, key: &InputKey) -> Result<Arc<Unit>, FlatFailed> {
        if !self.units.contains_key(key)
            && let Err(key) = self.read_units(vec![key.clone()]).await
        {
            return Err(self.unresolved(gave_no_unit(&key)));
        }
        Ok(Arc::clone(&self.units[key]))
    }

    /// Reads each of `keys` not read yet, all in one request, each through
    /// a unit child of the solve; the first that gave no unit where one
    /// gave none.
    async fn read_units(&mut self, keys: Vec<InputKey>) -> Result<(), InputKey> {
        let mut wanted: Vec<InputKey> = Vec::new();
        for key in keys {
            if !self.units.contains_key(&key) && !wanted.contains(&key) {
                wanted.push(key);
            }
        }
        if wanted.is_empty() {
            return Ok(());
        }
        let children = wanted
            .iter()
            .map(|key| (step_map::unit(key), declarations::unit_input(key)))
            .collect();
        let read = core_seam::read_children::<Unit>(self.cx, children).await;
        for (key, read) in wanted.into_iter().zip(read) {
            match read {
                Read::Value(unit) => {
                    self.units.insert(key, unit);
                }
                Read::Absent | Read::PresenceUndetermined(_) | Read::Failed => return Err(key),
            }
        }
        Ok(())
    }

    /// The module's own failure, naming the constraint being resolved.
    ///
    /// # Panics
    ///
    /// Where no constraint is being resolved: the one failure met before
    /// the first is resolved, a verdict's unit that gave none, names the
    /// constraint that asked for it itself ([`Resolver::resolved`]).
    fn unresolved(&self, reference: String) -> FlatFailed {
        FlatFailed::Unresolved {
            constraint: self
                .resolving
                .clone()
                .expect("the module fails only while it resolves a constraint"),
            reference,
        }
    }
}

/// What a failure names when the unit at `key` gave no unit.
fn gave_no_unit(key: &InputKey) -> String {
    format!("the unit {key:?} gave no unit")
}

/// The shape of a constraint's measure, where it has one: its verdict is
/// flattened from its measure's unit ([`verdict_unit`]).
fn measure_shape(source: &ConstraintSource) -> Option<MeasureShape> {
    match source {
        ConstraintSource::Own { measure, .. } | ConstraintSource::Braces { measure, .. } => {
            measure.as_ref().map(|measure| measure.shape.clone())
        }
    }
}

/// The unit a constraint's verdict is flattened from: its measure's, where
/// it has one, else its own.
fn verdict_unit(source: &ConstraintSource) -> &InputKey {
    match source {
        ConstraintSource::Own { unit, measure } | ConstraintSource::Braces { unit, measure } => {
            measure.as_ref().map_or(unit, |measure| &measure.unit)
        }
    }
}

/// Why `unit` itself is not plain: it may make an instance, looking into
/// the bodies of the source functions it reaches, so a call of one is plain
/// where its callee makes none; or the engine does not build it (the
/// adapter's census refuses it, and every node of it answers this crate's
/// `NotBuilt` failure); or the engine answers some read of it through kinds
/// a plain evaluation never asks, a geometry read through a sub placed by
/// its placement, or a value typed geometry anywhere in it or in a function
/// it reaches, which may give a built-in call a shape.
fn unit_not_plain(unit: &Unit) -> Option<NotPlainBecause> {
    if unit.may_make_instances_looking_into_functions() {
        return Some(NotPlainBecause::MadeInstance);
    }
    if adapter::census(unit).is_some() {
        return Some(NotPlainBecause::NotAnExpression);
    }
    let placed = placed_read::placements(unit, adapter::walked);
    let geometry_function = unit.functions.iter().any(|function| {
        function.params.iter().any(|(_, ty)| is_geometry_type(ty))
            || is_geometry_type(&function.return_type)
            || typed_geometry(&function.body.result_expr)
            || function
                .body
                .let_bindings
                .iter()
                .any(|(_, bound)| typed_geometry(bound))
    });
    (!placed.is_empty() || typed_geometry(&unit.tree) || geometry_function)
        .then_some(NotPlainBecause::NotAnExpression)
}

/// Whether any node of `tree` is typed geometry.
fn typed_geometry(tree: &CompiledExpr) -> bool {
    let mut found = false;
    tree.walk(&mut |node| found |= is_geometry_type(&node.result_type));
    found
}
