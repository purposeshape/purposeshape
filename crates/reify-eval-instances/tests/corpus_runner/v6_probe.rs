//! Scenario V6's probe (docs/prds/solve-on-the-core.md 12.2, leaf κ₁
//! #11846): a kind at `solves` that, through the public solve seam alone,
//! builds the flat problem of each group of its instance's unknowns before
//! any trial (`flat_problem::of_part`), and answers what each gave. It takes
//! the planning node's place, so it decides nothing.
//!
//! For each flat problem it got, it then compares the problem with the
//! engine at points the problem itself gives, never at a current value:
//! each unknown at the middle of its derived domain and at each derived
//! side (`reify_constraints::derive_domains`). At each point it opens a
//! trial supposing those values and walks the part, asking each verdict's
//! measure (`trial_walk::walk_part`), and evaluates the same point by the
//! solver's arithmetic (`reify_constraints::fold_dependent_cells`, and
//! `build_trial_values` where every unknown is real). Each comparison's two
//! sides must be the engine's to the bit, and each verdict the solver gives
//! must be the engine's. A constraint the flat problem takes whose verdict
//! the engine reads absent at a point is a disagreement too: the flat
//! problem would enforce what the engine does not.
//!
//! It also builds, for each group of two or more unknowns, the flat problem
//! of its first unknown alone, a part short of its group, and answers it
//! uncompared: a constraint reaching the group's other unknowns is then
//! left out, never read as a value.

use std::fmt::Write as _;

use reify_constraints::{
    LeafVerdict, ProblemParts, TrialModel, build_trial_values, comparison_verdict, derive_domains,
    fold_dependent_cells, leaf_verdicts,
};
use reify_core::{ConstraintNodeId, Type, ValueCellId};
use reify_eval_core::{Cx, Failure, Hash128, Kind, KindId, Outcome, Produced};
use reify_eval_instances::before_trial::{self, OwnProblem, OwnUnknown, ReadFailed};
use reify_eval_instances::flat_problem::{self, Flat, FlatFailed, FlatProblem, NotPlain};
use reify_eval_instances::trial_walk::{self, Asks, Measure, Reading, Seen, Trial};
use reify_eval_instances::{
    Comparison, ConstraintName, Host, MeasureTree, MemberKinds, PlaceName, Registration, Supposed,
    UnknownName,
};
use reify_eval_source::Comparing;
use reify_expr::EvalContext;
use reify_expr::kleene::KBool;
use reify_ir::{BinOp, CompiledExpr, CompiledExprKind, UnOp, Value, ValueMap};

use crate::geometry_host::with_kernel;

/// What the probe answers: one report per group of its instance's
/// unknowns, in the relation's order; and one per group of two or more
/// unknowns for its first unknown alone, uncompared.
#[derive(Debug, Clone, PartialEq)]
pub struct V6Report {
    pub groups: Vec<GroupReport>,
    pub alone: Vec<GroupReport>,
}

/// What building one group's flat problem gave.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupReport {
    /// The group's unknowns, every one taken present.
    pub unknowns: Vec<UnknownName>,
    pub flat: Result<FlatSeen, FailedSeen>,
}

/// A flat problem the module built, and what comparing it with the engine
/// gave.
#[derive(Debug, Clone, PartialEq)]
pub struct FlatSeen {
    /// The counting constraints it takes.
    pub plain: Vec<ConstraintName>,
    /// The counting constraints it leaves out, each with why and where.
    pub not_plain: Vec<NotPlain>,
    /// Each instance the part reaches whose constraints it could not list.
    pub unentered: Vec<PlaceName>,
    pub whole: bool,
    /// How many dependent cells it holds.
    pub cells: usize,
    pub compared: Compared,
}

/// What comparing a flat problem with the engine gave.
#[derive(Debug, Clone, PartialEq)]
pub enum Compared {
    /// The domain derivation refuted the problem by the constraint named:
    /// compared at no point.
    Refuted(String),
    /// Some unknown has no point its derived domain gives: compared at no
    /// point.
    NoPoint,
    /// Compared at `points` points.
    At(Agreement),
    /// Built to be read, not compared: a part short of its group.
    Skipped,
}

/// What comparing at points gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Agreement {
    pub points: usize,
    /// How many verdicts of the flat problem's constraints were compared.
    pub verdicts: usize,
    /// How many comparisons of a measure were compared side by side.
    pub comparisons: usize,
    /// How many verdicts of the flat problem's constraints the engine read
    /// absent: each is a disagreement too.
    pub absent: usize,
    /// Each disagreement, naming the point, the constraint and both values.
    pub disagreements: Vec<String>,
}

impl FlatSeen {
    fn of(flat: &Flat, compared: Compared) -> Self {
        Self {
            plain: flat.plain().to_vec(),
            not_plain: flat.not_plain().to_vec(),
            unentered: flat.unentered().to_vec(),
            whole: flat.is_whole(),
            cells: flat.problem().dependent_cells().len(),
            compared,
        }
    }
}

/// Why the module built no flat problem for a group.
#[derive(Debug, Clone, PartialEq)]
pub struct FailedSeen {
    pub class: FailedClass,
    pub text: String,
}

/// What kind of outcome a group's failure is: two refusals and the
/// module's own defects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailedClass {
    /// A read before the first trial failed.
    Read,
    /// A part unknown has no value type.
    Untyped,
    /// The module could not resolve what it read, or two functions answer
    /// one callee: its own defect.
    Defect,
}

impl FailedSeen {
    fn of(failed: &FlatFailed) -> Self {
        let class = match failed {
            FlatFailed::Read(_) => FailedClass::Read,
            FlatFailed::Untyped { .. } => FailedClass::Untyped,
            FlatFailed::Unresolved { .. } | FlatFailed::ClashingFunctions { .. } => {
                FailedClass::Defect
            }
        };
        Self {
            class,
            text: format!("{failed:?}"),
        }
    }
}

/// The probe: a solve that builds each group's flat problem, then compares
/// each with the engine through trials of points the problem gives.
pub struct V6Probe;

impl Kind for V6Probe {
    type Out = V6Report;
    const ID: KindId = KindId("corpus.v6-probe");
    const VERSION: u32 = 3;

    async fn run(cx: &Cx) -> Produced<V6Report> {
        match probed(cx).await {
            Ok(report) => Produced::Deterministic(Outcome::of(report)),
            Err(failed) => Produced::Deterministic(Outcome::Failure(Failure::BlockedBy {
                at: failed.at().clone(),
            })),
        }
    }

    fn content(out: &V6Report) -> Option<Hash128> {
        let mut text = String::new();
        let _ = write!(text, "{out:?}");
        Some(Hash128::of_bytes(text.as_bytes()))
    }

    fn size(out: &V6Report) -> u64 {
        let bytes = std::mem::size_of_val(out) + std::mem::size_of_val(out.groups.as_slice());
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// Every group's flat problem, and its first unknown's alone, each built
/// before any trial (after the first trial a plain read is refused), then
/// each group's compared with the engine.
async fn probed(cx: &Cx) -> Result<V6Report, ReadFailed> {
    let owner = before_trial::problem(cx).await?;
    let mut built = Vec::new();
    let mut alone = Vec::new();
    for group in &owner.relation().groups {
        let part: Vec<OwnUnknown<'_>> = group
            .unknowns
            .iter()
            .filter_map(|name| owner.own(name))
            .collect();
        if let [first, _, ..] = part.as_slice() {
            let flat = flat_problem::of_part(cx, &owner, std::slice::from_ref(first)).await;
            alone.push(GroupReport {
                unknowns: vec![first.name()],
                flat: match flat {
                    Ok(flat) => Ok(FlatSeen::of(&flat, Compared::Skipped)),
                    Err(failed) => Err(FailedSeen::of(&failed)),
                },
            });
        }
        let flat = flat_problem::of_part(cx, &owner, &part).await;
        built.push((group.unknowns.clone(), part, flat));
    }
    let mut groups = Vec::new();
    for (unknowns, part, flat) in built {
        let flat = match flat {
            Ok(flat) => {
                let compared = compared(cx, &owner, &part, &flat).await;
                Ok(FlatSeen::of(&flat, compared))
            }
            Err(failed) => Err(FailedSeen::of(&failed)),
        };
        groups.push(GroupReport { unknowns, flat });
    }
    Ok(V6Report { groups, alone })
}

/// `flat`, the flat problem of `part`, compared with the engine at each
/// point its derived domains give.
async fn compared(cx: &Cx, owner: &OwnProblem, part: &[OwnUnknown<'_>], flat: &Flat) -> Compared {
    let problem = flat.problem();
    let parts = ProblemParts {
        autos: problem.autos(),
        constraints: problem.constraints(),
        dependent_cells: problem.dependent_cells(),
        values: problem.values(),
        functions: problem.functions(),
    };
    let table = match derive_domains(parts, None) {
        Ok(table) => table,
        Err(refuted) => {
            let name = problem.constraint_name(refuted.narrowing()).map_or_else(
                || format!("{:?}", refuted.narrowing()),
                |name| format!("{:?}", name.typed()),
            );
            return Compared::Refuted(name);
        }
    };
    let mut candidates: Vec<Vec<Value>> = Vec::new();
    for (i, auto) in problem.autos().iter().enumerate() {
        let these = table
            .get(i)
            .map(|domain| auto_candidates(&auto.param_type, domain))
            .unwrap_or_default();
        if these.is_empty() {
            return Compared::NoPoint;
        }
        candidates.push(these);
    }
    let points = candidates.iter().map(Vec::len).max().unwrap_or(0);
    if points == 0 {
        return Compared::NoPoint;
    }
    let mut agreement = Agreement::default();
    for k in 0..points {
        let point: Vec<Value> = candidates
            .iter()
            .map(|these| these[k.min(these.len() - 1)].clone())
            .collect();
        compare_at(cx, owner, part, problem, k, &point, &mut agreement).await;
        agreement.points += 1;
    }
    Compared::At(agreement)
}

/// The values one auto of type `ty` takes over the points, from its
/// derived domain: a real at its seed box's middle and at each derived
/// side; an integer at its range's middle and ends; a bool at true and at
/// false; nothing for any other type.
fn auto_candidates(ty: &Type, domain: &reify_constraints::ParamDomain) -> Vec<Value> {
    match ty {
        Type::Scalar { dimension } => {
            let mut at: Vec<f64> = Vec::new();
            if let Some((lo, hi)) = domain.seed_box() {
                at.push(lo + (hi - lo) / 2.0);
            }
            at.extend(domain.lo().map(reify_constraints::Endpoint::value));
            at.extend(domain.hi().map(reify_constraints::Endpoint::value));
            at.into_iter()
                .filter(|value| value.is_finite())
                .map(|si_value| Value::Scalar {
                    si_value,
                    dimension: *dimension,
                })
                .collect()
        }
        Type::Int => match domain.int_range() {
            Ok((lo, hi)) => vec![
                Value::Int(lo + (hi - lo) / 2),
                Value::Int(lo),
                Value::Int(hi),
            ],
            Err(_) => Vec::new(),
        },
        Type::Bool => vec![Value::Bool(true), Value::Bool(false)],
        _ => Vec::new(),
    }
}

/// The engine and the solver's arithmetic compared at the point `point`
/// (the `k`-th), one value per auto of `problem`, each disagreement added
/// to `agreement`.
async fn compare_at(
    cx: &Cx,
    owner: &OwnProblem,
    part: &[OwnUnknown<'_>],
    problem: &FlatProblem,
    k: usize,
    point: &[Value],
    agreement: &mut Agreement,
) {
    let supposed: Vec<(OwnUnknown<'_>, Supposed)> = part
        .iter()
        .map(|unknown| {
            let auto = problem
                .auto_of(&unknown.name())
                .expect("the flat problem has an auto per part unknown");
            (*unknown, Supposed::Candidate(point[auto].clone()))
        })
        .collect();
    let trial = Trial::supposing(cx, supposed);
    let walked = trial_walk::walk_part(
        &trial,
        owner,
        part,
        Asks {
            measures: true,
            terms: false,
        },
        |_| false,
    )
    .await;
    drop(trial);

    let values = solver_values(problem, point);
    let at = format!("point {k} {point:?}");
    if let Some(disagreement) = trial_values_disagree(problem, point, &values) {
        agreement
            .disagreements
            .push(format!("{at}: {disagreement}"));
    }
    let context = EvalContext::new(&values, problem.functions());
    for reading in walked.readings() {
        let Reading::Verdict(verdict) = reading else {
            continue;
        };
        let Some(constraint) = flat_constraint(problem, &verdict.constraint) else {
            continue;
        };
        let named = format!("{at}: `{:?}`", verdict.constraint.typed());
        if verdict.seen == Seen::Absent {
            agreement.absent += 1;
            agreement.disagreements.push(format!(
                "{named}: the flat problem takes a constraint the engine reads absent"
            ));
            continue;
        }
        match &verdict.measure {
            Some(Measure::Of(tree)) => {
                agreement.verdicts += 1;
                compare_measure(
                    &named, constraint, tree, &values, problem, &context, agreement,
                );
            }
            Some(Measure::None) => {
                let all_satisfied = satisfied(constraint, &values, problem);
                let agrees = match verdict.seen {
                    Seen::Satisfied => Some(all_satisfied),
                    Seen::Violated => Some(!all_satisfied),
                    _ => None,
                };
                if let Some(agrees) = agrees {
                    agreement.verdicts += 1;
                    if !agrees {
                        agreement.disagreements.push(format!(
                            "{named}: the engine's verdict is {:?}, the solver's leaves all \
                             satisfied: {all_satisfied}",
                            verdict.seen
                        ));
                    }
                }
            }
            _ => {}
        }
    }
}

/// The solver's value map at `point`: the flat problem's values, each auto
/// given its value as the trial supposes it, folded through the dependent
/// cells in stored order.
fn solver_values(problem: &FlatProblem, point: &[Value]) -> ValueMap {
    let mut values = problem.values().clone();
    for (auto, value) in problem.autos().iter().zip(point) {
        values.insert(auto.id.clone(), value.clone());
    }
    let autos = problem.autos();
    fold_dependent_cells(
        &mut values,
        problem.dependent_cells(),
        problem.functions(),
        |id| autos.iter().any(|auto| &auto.id == id),
        None,
    );
    values
}

/// Where every auto is real: how `build_trial_values` disagrees with
/// `values` at an auto or a dependent cell; none where it agrees, or some
/// auto is not real.
fn trial_values_disagree(
    problem: &FlatProblem,
    point: &[Value],
    values: &ValueMap,
) -> Option<String> {
    let x: Vec<f64> = point
        .iter()
        .zip(problem.autos())
        .map(|(value, auto)| match (value, &auto.param_type) {
            (Value::Scalar { si_value, .. }, Type::Scalar { .. }) => Some(*si_value),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let model = TrialModel {
        auto_params: problem.autos(),
        base_values: problem.values(),
        dependent_cells: problem.dependent_cells(),
        functions: problem.functions(),
        dispatch: None,
    };
    let built = build_trial_values(&model, &x);
    let ids = problem
        .autos()
        .iter()
        .map(|auto| &auto.id)
        .chain(problem.dependent_cells().iter().map(|(id, _)| id));
    for id in ids {
        let (ours, theirs) = (value_of(values, id), value_of(&built, id));
        if !same_value(&ours, &theirs) {
            return Some(format!(
                "build_trial_values gives {theirs:?} at {id:?} where the fold gives {ours:?}"
            ));
        }
    }
    None
}

fn value_of(values: &ValueMap, id: &ValueCellId) -> Value {
    values.get(id).cloned().unwrap_or(Value::Undef)
}

/// The flat problem's constraint whose verdict is `name`.
fn flat_constraint<'p>(
    problem: &'p FlatProblem,
    name: &ConstraintName,
) -> Option<&'p (ConstraintNodeId, CompiledExpr)> {
    problem
        .constraints()
        .iter()
        .find(|(id, _)| problem.constraint_name(id) == Some(name))
}

/// Whether every leaf the solver judges of `constraint` is satisfied.
fn satisfied(
    constraint: &(ConstraintNodeId, CompiledExpr),
    values: &ValueMap,
    problem: &FlatProblem,
) -> bool {
    leaf_verdicts(
        std::slice::from_ref(constraint),
        values,
        problem.functions(),
        None,
    )
    .iter()
    .all(|leaf| matches!(leaf, LeafVerdict::Satisfied { .. }))
}

/// The flat constraint `constraint` compared with the engine's measure
/// `tree`, comparison by comparison, then as a whole.
fn compare_measure(
    named: &str,
    constraint: &(ConstraintNodeId, CompiledExpr),
    tree: &MeasureTree,
    values: &ValueMap,
    problem: &FlatProblem,
    context: &EvalContext<'_>,
    agreement: &mut Agreement,
) {
    let mut ours = Vec::new();
    if let Err(leaf) = spine_comparisons(&constraint.1, &mut ours) {
        agreement.disagreements.push(format!(
            "{named}: a leaf of the flat constraint is no comparison: {leaf:?}"
        ));
        return;
    }
    let theirs: Vec<&Comparison> = tree.comparisons();
    if ours.len() != theirs.len() {
        agreement.disagreements.push(format!(
            "{named}: the flat constraint has {} comparisons, the engine's measure {}",
            ours.len(),
            theirs.len()
        ));
        return;
    }
    for (index, ((op, left, right), engine)) in ours.iter().zip(&theirs).enumerate() {
        agreement.comparisons += 1;
        let left = reify_expr::eval_expr(left, context);
        let right = reify_expr::eval_expr(right, context);
        if Comparing::of(*op) != Some(engine.op) {
            agreement.disagreements.push(format!(
                "{named}: comparison {index} is {op:?} in the flat problem, {:?} in the engine",
                engine.op
            ));
        }
        if !same_value(&left, &engine.left) || !same_value(&right, &engine.right) {
            agreement.disagreements.push(format!(
                "{named}: comparison {index}'s sides are {left:?} and {right:?} by the solver's \
                 arithmetic, {:?} and {:?} by the engine",
                engine.left, engine.right
            ));
        }
        let solver_holds = matches!(
            comparison_verdict(*op, &left, &right),
            LeafVerdict::Satisfied { .. }
        );
        if solver_holds != (engine.holds() == KBool::True) {
            agreement.disagreements.push(format!(
                "{named}: comparison {index} holds by the solver: {solver_holds}; by the engine: \
                 {:?}",
                engine.holds()
            ));
        }
    }
    let solver_accepts = satisfied(constraint, values, problem);
    if solver_accepts != (tree.state() == KBool::True) {
        agreement.disagreements.push(format!(
            "{named}: the solver's leaves all satisfied: {solver_accepts}; the measure implies {:?}",
            tree.state()
        ));
    }
}

/// The comparisons of `expr`'s connective spine (`and`, `or`, `implies`,
/// `not`), in pre-order, each as its op and its two sides; the first leaf
/// that is no comparison where there is one.
fn spine_comparisons<'e>(
    expr: &'e CompiledExpr,
    found: &mut Vec<(BinOp, &'e CompiledExpr, &'e CompiledExpr)>,
) -> Result<(), &'e CompiledExpr> {
    match &expr.kind {
        CompiledExprKind::BinOp {
            op: BinOp::And | BinOp::Or | BinOp::Implies,
            left,
            right,
        } => {
            spine_comparisons(left, found)?;
            spine_comparisons(right, found)
        }
        CompiledExprKind::UnOp {
            op: UnOp::Not,
            operand,
        } => spine_comparisons(operand, found),
        CompiledExprKind::BinOp { op, left, right } if Comparing::of(*op).is_some() => {
            found.push((*op, left, right));
            Ok(())
        }
        _ => Err(expr),
    }
}

/// Whether two values are the same, a real compared to the bit.
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (
            Value::Scalar {
                si_value: x,
                dimension: dx,
            },
            Value::Scalar {
                si_value: y,
                dimension: dy,
            },
        ) => x.to_bits() == y.to_bits() && dx == dy,
        (Value::Real(x), Value::Real(y)) => x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

/// A fresh host whose `solves` is the probe, and its table of member kinds,
/// filled through the runner's one geometry host as every runner host is.
pub fn v6_host_and_kinds() -> (Host, MemberKinds) {
    let (registration, kinds) = with_kernel(
        Registration::new().kind::<V6Probe>(),
        MemberKinds::built().with_solves(V6Probe::ID),
    );
    (Host::debugging_with(registration), kinds)
}
