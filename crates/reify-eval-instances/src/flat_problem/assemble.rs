//! The assembly of a part's flat problem from what its resolution kept
//! ([`super::resolve`]): one numbering of every place a plain constraint
//! reaches, built from the place itself, through which each unit's tree is
//! renumbered; the dependent cells, each after the cells it reads; the
//! values, read in one request before the first trial; the functions, each
//! once by its callee; and a measured constraint rebuilt from its measure.

use std::collections::{HashMap, HashSet};

use reify_core::{ConstraintNodeId, Type, ValueCellId};
use reify_eval_core::{Cx, Ref, Step};
use reify_eval_source::MeasureShape;
use reify_ir::{
    AutoParam, BinOp, CompiledExpr, CompiledExprKind, CompiledFunction, UnOp, Value, ValueMap,
};

use super::outcome::{Flat, FlatFailed, FlatProblem, NotPlain, NotPlainBecause};
use super::resolve::{Key, PlaceKind, Places, PlainConstraint, Resolved, Run};
use crate::before_trial::{self, OwnUnknown, ReadFailed};
use crate::constraint_name::{ConstraintName, Located, PlaceName};
use crate::core_seam::{self, Answered};

/// The entity of every id the flat problem numbers.
const ENTITY: &str = "flat-problem";

/// The flat problem of the part `part`, whose resolution is `resolved`:
/// the values its plain constraints reach read in one request, each
/// constraint reaching a place that answers no cell left out, as a member
/// no formula evaluates.
pub(super) async fn assembled(
    cx: &Cx,
    part: &[OwnUnknown<'_>],
    resolved: Resolved,
) -> Result<Flat, FlatFailed> {
    let Resolved {
        plain,
        mut not_plain,
        unentered,
        places,
    } = resolved;
    let assembly = Assembly { places: &places };
    let mut reached: Vec<Vec<Key>> = Vec::new();
    for constraint in &plain {
        let mut walk = Walk::default();
        assembly.visit_run(&constraint.name, &constraint.node, &mut walk)?;
        reached.push(walk.values);
    }
    let mut keys: Vec<Key> = Vec::new();
    for key in reached.iter().flatten() {
        if !keys.contains(key) {
            keys.push(key.clone());
        }
    }
    let refs: Vec<Ref> = keys.iter().map(value_ref).collect();
    let read = core_seam::read_cells(cx, &refs).await;
    let mut values: HashMap<Key, Value> = HashMap::new();
    let mut no_cell: Vec<Key> = Vec::new();
    for (key, answered) in keys.into_iter().zip(read) {
        let value = match answered {
            Answered::Value(value, _) => value,
            Answered::Undefined(_) | Answered::Absent | Answered::PresenceUndetermined(_) => {
                Value::Undef
            }
            Answered::Failed => return Err(FlatFailed::Read(read_failed(&key))),
            Answered::NotACell => {
                no_cell.push(key);
                continue;
            }
        };
        values.insert(key, value);
    }
    let mut taken = Vec::new();
    for (constraint, reached) in plain.into_iter().zip(reached) {
        match reached.iter().find(|key| no_cell.contains(key)) {
            Some(key) => not_plain.push(NotPlain {
                constraint: constraint.name,
                because: NotPlainBecause::NotAnExpression,
                at: place_name(key),
            }),
            None => taken.push(constraint),
        }
    }
    let problem = assembly.problem(part, &taken, &values)?;
    Ok(Flat::new(
        taken
            .into_iter()
            .map(|constraint| constraint.name)
            .collect(),
        not_plain,
        unentered,
        problem,
    ))
}

/// What a walk of the places some constraints reach found: the cells, each
/// after the cells it reads, and the values, each in first-reached order.
#[derive(Default)]
struct Walk {
    seen: HashSet<Key>,
    cells: Vec<Vec<Step>>,
    values: Vec<Key>,
}

struct Assembly<'p> {
    places: &'p Places,
}

impl Assembly<'_> {
    /// The flat problem of the constraints `taken` of the part `part`,
    /// `values` holding every value they reach.
    fn problem(
        &self,
        part: &[OwnUnknown<'_>],
        taken: &[PlainConstraint],
        values: &HashMap<Key, Value>,
    ) -> Result<FlatProblem, FlatFailed> {
        let mut walk = Walk::default();
        for constraint in taken {
            self.visit_run(&constraint.name, &constraint.node, &mut walk)?;
        }
        let mut autos = Vec::new();
        for unknown in part {
            let param_type = unknown
                .value_type()
                .cloned()
                .ok_or_else(|| FlatFailed::Untyped {
                    unknown: unknown.name(),
                })?;
            autos.push(AutoParam {
                id: cell_id(&Key::Below(vec![unknown.step()])),
                param_type,
                free: false,
            });
        }
        let mut functions = Functions::default();
        let mut constraints = Vec::new();
        for (index, constraint) in taken.iter().enumerate() {
            let run = self.run(&constraint.name, &constraint.node)?;
            functions.add(run)?;
            let tree = self.renumbered(run);
            let expr = match &constraint.shape {
                Some(shape) => {
                    rebuilt(shape, tree).map_err(|why| unresolved(&constraint.name, why))?
                }
                None => tree,
            };
            let index = u32::try_from(index).expect("fewer than 2^32 constraints");
            constraints.push((ConstraintNodeId::new(ENTITY, index), expr));
        }
        let mut places = HashMap::new();
        let mut dependent_cells = Vec::new();
        let anyone = taken.first().map(|constraint| &constraint.name);
        for steps in &walk.cells {
            let run = self
                .places
                .run(steps)
                .expect("a cell the walk reached has its run");
            functions.add(run)?;
            let key = Key::Below(steps.clone());
            places.insert(cell_id(&key), place_name(&key));
            dependent_cells.push((cell_id(&key), self.renumbered(run)));
        }
        let mut map = ValueMap::new();
        for key in &walk.values {
            let Some(value) = values.get(key) else {
                let name = anyone.expect("a value is reached from some constraint");
                return Err(unresolved(
                    name,
                    format!("the value at {key:?} was not read"),
                ));
            };
            places.insert(cell_id(key), place_name(key));
            map.insert(cell_id(key), value.clone());
        }
        Ok(FlatProblem::new(
            autos,
            part.iter().map(OwnUnknown::name).collect(),
            constraints,
            taken
                .iter()
                .map(|constraint| constraint.name.clone())
                .collect(),
            dependent_cells,
            map,
            functions.held,
            places,
        ))
    }

    /// The unit run at `node`, which the constraint `name` reaches.
    fn run(&self, name: &ConstraintName, node: &[Step]) -> Result<&Run, FlatFailed> {
        self.places
            .run(node)
            .ok_or_else(|| unresolved(name, format!("no unit was run plainly at {node:?}")))
    }

    /// Every place the unit run at `node` reaches, added to `walk`.
    fn visit_run(
        &self,
        name: &ConstraintName,
        node: &[Step],
        walk: &mut Walk,
    ) -> Result<(), FlatFailed> {
        for (_, target) in &self.run(name, node)?.targets {
            self.visit(name, target, walk)?;
        }
        Ok(())
    }

    /// The place `key` and every place its formula reaches, added to
    /// `walk`: a cell after the cells it reads.
    fn visit(&self, name: &ConstraintName, key: &Key, walk: &mut Walk) -> Result<(), FlatFailed> {
        let key = self.places.canonical(key);
        if !walk.seen.insert(key.clone()) {
            return Ok(());
        }
        match (self.places.kind(&key), &key) {
            (Some(PlaceKind::Auto(_)), _) => Ok(()),
            (Some(PlaceKind::Value), _) => {
                walk.values.push(key);
                Ok(())
            }
            (Some(PlaceKind::Cell), Key::Below(steps)) => {
                self.visit_run(name, steps, walk)?;
                walk.cells.push(steps.clone());
                Ok(())
            }
            (Some(PlaceKind::Cell), Key::Outside(_)) | (None, _) => Err(unresolved(
                name,
                format!("{key:?}, read by a plain formula, was not resolved plain"),
            )),
        }
    }

    /// The tree of `run`'s unit, each reference read as its place's id.
    fn renumbered(&self, run: &Run) -> CompiledExpr {
        run.unit.tree.clone().map_value_refs(&mut |id| match run
            .targets
            .iter()
            .find(|(local, _)| *local == id)
        {
            Some((_, key)) => cell_id(&self.places.canonical(key)),
            None => id,
        })
    }
}

/// The functions of every unit read, each once by its callee.
#[derive(Default)]
struct Functions {
    held: Vec<CompiledFunction>,
}

impl Functions {
    /// Adds each function of `run`'s unit not held yet; one whose callee a
    /// different function already answers is a clash.
    fn add(&mut self, run: &Run) -> Result<(), FlatFailed> {
        for function in run.unit.functions.iter() {
            let callee = function.fn_ref();
            match self.held.iter().find(|held| held.is(&callee)) {
                Some(held) if held.content_hash == function.content_hash => {}
                Some(_) => return Err(FlatFailed::ClashingFunctions { callee }),
                None => self.held.push(function.clone()),
            }
        }
        Ok(())
    }
}

/// The constraint of the measure `shape` whose unit's tree, renumbered, is
/// `tree`, the list of its comparisons' sides: each pair of sides compared
/// by its comparison, under the connectives as the shape writes them.
fn rebuilt(shape: &MeasureShape, tree: CompiledExpr) -> Result<CompiledExpr, String> {
    let CompiledExprKind::ListLiteral(sides) = tree.kind else {
        return Err(format!(
            "a measure unit is no list of sides: {:?}",
            tree.kind
        ));
    };
    let comparisons = shape.comparisons().len();
    if sides.len() != 2 * comparisons {
        return Err(format!(
            "a measure of {comparisons} comparisons has {} sides",
            sides.len()
        ));
    }
    Ok(spine(shape, &mut sides.into_iter()))
}

/// `shape` over the next of `sides`, a comparison's left then its right.
fn spine(shape: &MeasureShape, sides: &mut impl Iterator<Item = CompiledExpr>) -> CompiledExpr {
    let mut side = || {
        sides
            .next()
            .expect("`rebuilt` checked two sides per comparison")
    };
    match shape {
        MeasureShape::Comparison { op, .. } => {
            let left = side();
            let right = side();
            CompiledExpr::binop(op.op(), left, right, Type::Bool)
        }
        MeasureShape::Not(operand) => {
            CompiledExpr::unop(UnOp::Not, spine(operand, sides), Type::Bool)
        }
        MeasureShape::And(left, right) => connected(BinOp::And, left, right, sides),
        MeasureShape::Or(left, right) => connected(BinOp::Or, left, right, sides),
        MeasureShape::Implies(left, right) => connected(BinOp::Implies, left, right, sides),
    }
}

fn connected(
    op: BinOp,
    left: &MeasureShape,
    right: &MeasureShape,
    sides: &mut impl Iterator<Item = CompiledExpr>,
) -> CompiledExpr {
    let left = spine(left, sides);
    let right = spine(right, sides);
    CompiledExpr::binop(op, left, right, Type::Bool)
}

/// The one id of the place `key`, built from the place itself: injective,
/// never from a unit-local id.
fn cell_id(key: &Key) -> ValueCellId {
    match key {
        Key::Below(steps) => ValueCellId::new(format!("{ENTITY}.below"), format!("{steps:?}")),
        Key::Outside(steps) => ValueCellId::new(format!("{ENTITY}.writer"), format!("{steps:?}")),
    }
}

/// The ref, relative to the solve's bindings, of the value at `key`.
fn value_ref(key: &Key) -> Ref {
    match key {
        Key::Below(steps) => before_trial::below_instance(steps),
        Key::Outside(steps) => steps
            .iter()
            .fold(Ref::binding(before_trial::WRITER), |at, step| {
                at.step(step.clone())
            }),
    }
}

/// The refusal naming the value at `key`, whose read failed.
fn read_failed(key: &Key) -> ReadFailed {
    match key {
        Key::Below(steps) => ReadFailed::below(steps),
        Key::Outside(steps) => ReadFailed::at_writer(steps),
    }
}

fn place_name(key: &Key) -> PlaceName {
    match key {
        Key::Below(steps) => PlaceName::new(steps.clone(), Located::Below),
        Key::Outside(steps) => PlaceName::new(steps.clone(), Located::Outside),
    }
}

/// The module's own failure, naming the constraint `name`.
fn unresolved(name: &ConstraintName, reference: String) -> FlatFailed {
    FlatFailed::Unresolved {
        constraint: name.clone(),
        reference,
    }
}
