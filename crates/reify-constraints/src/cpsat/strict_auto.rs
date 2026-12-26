//! P3 §3.4's strict-auto row on CP-SAT's FEASIBILITY arm (introduced by
//! #6554): with no objective declared, two models that disagree on a strict
//! auto are an Error naming both, rather than a silent first-model pick.
//!
//! A strict `auto` declares that the constraints determine its value. A free
//! auto (`auto(free)`) declares that any feasible value will do, so its
//! variation is never the culprit (P3 §10 item 5) and never named here.
//!
//! INTERIM, and CP-SAT-local by design: no placement abstraction and no shared
//! home with `DimensionalSolver`'s uniqueness demotion. #6901 absorbs this
//! module when it rewrites the strict-auto message, retypes the engine's undef
//! cause and codes the engine's `ap.free`-gated warning sites. Contract:
//! docs/prds/v0_6/solution-set-completeness.md §3.4.
//!
//! Imports only downward (`reify_core`, `reify_ir`, `std`) and nothing from its
//! parent `cpsat`, so it adds no module cycle.

use reify_core::{Diagnostic, DiagnosticCode, ValueCellId};
use reify_ir::{ResolutionProblem, Value};
use std::collections::HashMap;

/// What a feasibility walk has seen of the problem's strict autos: the first
/// model's strict projection and the first projection that differs from it.
///
/// A projection is the model's values at the strict autos, in declaration
/// order. Every model the tracker observes assigns every strict auto, because
/// its caller walks every auto; [`StrictWitnesses::observe`] enforces that.
pub(super) struct StrictWitnesses<'p> {
    /// The strict auto ids in declaration order. EMPTY iff the tracker is
    /// inert (see [`StrictWitnesses::for_feasibility`]).
    strict: Vec<&'p ValueCellId>,
    first: Option<Vec<Value>>,
    differing: Option<Vec<Value>>,
}

impl<'p> StrictWitnesses<'p> {
    /// The tracker for one feasibility solve of `problem` — THE single home of
    /// the rule's applicability.
    ///
    /// INERT when `problem` declares an objective, or declares no strict auto.
    /// Under an objective, the solution set a strict declaration constrains is
    /// the ARGMIN set, not the feasible set; judging it is the ranked path's
    /// business, and tied optima there are #8026's. A feasible-set Error under
    /// an objective would tell the user to add a constraint to a model whose
    /// objective may already determine it.
    pub(super) fn for_feasibility(problem: &'p ResolutionProblem) -> Self {
        let strict = if problem.objective.is_some() {
            Vec::new()
        } else {
            problem
                .auto_params
                .iter()
                .filter(|ap| !ap.free)
                .map(|ap| &ap.id)
                .collect()
        };
        Self {
            strict,
            first: None,
            differing: None,
        }
    }

    /// Record one model, and return whether it COUNTS toward the walk's
    /// solution cap. This is the one place that explains why CP-SAT's
    /// feasibility walk rejects leaves; the sites in `cpsat.rs` point here.
    ///
    /// An inert tracker counts every model, so the walk is exactly the plain
    /// `cap = 2` feasibility walk. An active one counts the first model and the
    /// first model whose strict projection differs from it, and nothing else. A
    /// model agreeing with the first on every strict auto teaches the walk
    /// nothing new, so the caller rejects it and the walk keeps looking past
    /// free-only variation for a strict disagreement. With only strict autos,
    /// any two distinct models disagree, so that is the plain walk too. Only a
    /// problem mixing strict and free autos walks further, at worst to the node
    /// budget; that cost is measured beside `solve_with_budget`'s cap.
    ///
    /// The caller still counts every model it sees, rejected or not, so its
    /// `unique` stays `complete && model_count == 1` over all of them.
    ///
    /// A budget-truncated walk that found no disagreement stays SILENT, the
    /// sound direction: the Error rests on two models actually found. P3's
    /// strict + Partial Warning is #6901's, not this tracker's.
    ///
    /// # Panics
    ///
    /// When a strict auto is absent from `model`. A walk over a NARROWED
    /// variable set, such as the mixed path's `enumerate_leaves` with a partial
    /// `searched` predicate, leaves residual autos unassigned. Such a walk must
    /// not reuse this tracker as it stands: projecting the gap as `Value::Undef`
    /// would silently disable the rule, or fabricate an `undef` witness. #6901's
    /// absorption has to settle that case rather than inherit it.
    pub(super) fn observe(&mut self, model: &HashMap<ValueCellId, Value>) -> bool {
        if self.strict.is_empty() {
            return true;
        }
        let projection: Vec<Value> = self
            .strict
            .iter()
            .map(|id| {
                model.get(*id).cloned().unwrap_or_else(|| {
                    panic!(
                        "StrictWitnesses: strict auto {id} is absent from an observed model; a \
                         feasibility walk searches every auto, so every leaf it reports assigns \
                         every strict auto"
                    )
                })
            })
            .collect();
        match &self.first {
            None => {
                self.first = Some(projection);
                true
            }
            Some(first) if self.differing.is_none() && projection != *first => {
                self.differing = Some(projection);
                true
            }
            Some(_) => false,
        }
    }

    /// The non-uniqueness Error, iff two disagreeing projections were
    /// observed.
    ///
    /// The message names both projections over the strict autos only. It
    /// claims no total count, because the walk stops at the second witness and
    /// never knows the total (C4).
    pub(super) fn non_uniqueness_error(&self) -> Option<Diagnostic> {
        let (first, differing) = (self.first.as_ref()?, self.differing.as_ref()?);
        Some(
            Diagnostic::error(format!(
                "strict auto parameters are not uniquely determined: these solutions both \
                 satisfy every constraint: {}; {}. Add a constraint that selects one, or \
                 declare the parameters auto(free) if any solution will do",
                self.render(first),
                self.render(differing),
            ))
            .with_code(DiagnosticCode::ConstraintNonUnique),
        )
    }

    /// `{<id> = <value>, ...}` over the strict autos.
    fn render(&self, projection: &[Value]) -> String {
        let pairs: Vec<String> = self
            .strict
            .iter()
            .zip(projection)
            .map(|(id, value)| format!("{id} = {value}"))
            .collect();
        format!("{{{}}}", pairs.join(", "))
    }
}

#[cfg(test)]
mod tests {
    //! The tracker's own behaviour and invariant, driven through its
    //! `pub(super)` seam, so they stay covered when the consumer in `cpsat` is
    //! refactored or absorbed. Fixtures are built inline: this module imports
    //! nothing from its parent `cpsat`, and its tests keep that rule.

    use super::StrictWitnesses;
    use reify_core::{DiagnosticCode, Type, ValueCellId};
    use reify_ir::{
        AutoParam, CompiledExpr, ObjectiveSense, ObjectiveSet, ResolutionProblem, Value, ValueMap,
    };
    use std::collections::HashMap;
    use std::sync::Arc;

    /// A Bool auto `S.<member>`, strict unless `free`.
    fn bool_auto(member: &str, free: bool) -> AutoParam {
        AutoParam {
            id: ValueCellId::new("S", member),
            param_type: Type::Bool,
            free,
        }
    }

    /// A problem over `autos` with no constraints and the given objective.
    fn problem(autos: Vec<AutoParam>, objective: Option<ObjectiveSet>) -> ResolutionProblem {
        ResolutionProblem {
            auto_params: autos,
            constraints: Vec::new(),
            current_values: ValueMap::new(),
            objective,
            functions: Arc::from(Vec::new()),
            dependent_cells: Vec::new(),
        }
    }

    /// One strict Bool auto `S.a`, no constraints and no objective, so the
    /// tracker built from it is ACTIVE.
    fn one_strict_bool_auto() -> ResolutionProblem {
        problem(vec![bool_auto("a", false)], None)
    }

    /// A model assigning each `(member, value)` pair to `S.<member>`.
    fn model(pairs: &[(&str, bool)]) -> HashMap<ValueCellId, Value> {
        pairs
            .iter()
            .map(|&(member, v)| (ValueCellId::new("S", member), Value::Bool(v)))
            .collect()
    }

    /// An objective over `S.a`. Only its presence matters to the tracker.
    fn minimize_a() -> ObjectiveSet {
        ObjectiveSet::single(
            ObjectiveSense::Minimize,
            CompiledExpr::value_ref(ValueCellId::new("S", "a"), Type::Bool),
        )
    }

    /// Feed `models` in order; return each `observe` answer.
    fn observe_all(
        witnesses: &mut StrictWitnesses<'_>,
        models: &[HashMap<ValueCellId, Value>],
    ) -> Vec<bool> {
        models.iter().map(|m| witnesses.observe(m)).collect()
    }

    /// Two models that disagree on every auto they assign.
    fn two_disagreeing_models() -> [HashMap<ValueCellId, Value>; 2] {
        [
            model(&[("a", true), ("b", true)]),
            model(&[("a", false), ("b", false)]),
        ]
    }

    #[test]
    fn under_an_objective_the_tracker_is_inert() {
        let p = problem(
            vec![bool_auto("a", false), bool_auto("b", false)],
            Some(minimize_a()),
        );
        let mut witnesses = StrictWitnesses::for_feasibility(&p);

        assert_eq!(
            observe_all(&mut witnesses, &two_disagreeing_models()),
            vec![true, true],
            "an inert tracker counts every model",
        );
        let error = witnesses.non_uniqueness_error();
        assert!(
            error.is_none(),
            "under an objective the strict declaration constrains the argmin set, \
             which this tracker never judges; got {error:?}",
        );
    }

    #[test]
    fn with_only_free_autos_the_tracker_is_inert() {
        let p = problem(vec![bool_auto("a", true), bool_auto("b", true)], None);
        let mut witnesses = StrictWitnesses::for_feasibility(&p);

        assert_eq!(
            observe_all(&mut witnesses, &two_disagreeing_models()),
            vec![true, true],
            "an inert tracker counts every model",
        );
        let error = witnesses.non_uniqueness_error();
        assert!(
            error.is_none(),
            "free autos are never judged; got {error:?}"
        );
    }

    /// Strict `a`, free `b`. The first model counts; one agreeing with it on
    /// `a` does not, however `b` varies; the first to disagree on `a` counts;
    /// nothing after that counts.
    #[test]
    fn an_active_tracker_counts_the_first_model_and_the_first_strict_disagreement() {
        let p = problem(vec![bool_auto("a", false), bool_auto("b", true)], None);
        let mut witnesses = StrictWitnesses::for_feasibility(&p);

        let answers = observe_all(
            &mut witnesses,
            &[
                model(&[("a", true), ("b", true)]),
                model(&[("a", true), ("b", false)]),
                model(&[("a", false), ("b", true)]),
                model(&[("a", false), ("b", false)]),
            ],
        );

        assert_eq!(answers, vec![true, false, true, false]);
    }

    #[test]
    fn an_active_tracker_that_saw_only_agreeing_models_reports_nothing() {
        let p = problem(vec![bool_auto("a", false), bool_auto("b", true)], None);
        let mut witnesses = StrictWitnesses::for_feasibility(&p);
        observe_all(
            &mut witnesses,
            &[
                model(&[("a", true), ("b", true)]),
                model(&[("a", true), ("b", false)]),
            ],
        );

        let error = witnesses.non_uniqueness_error();
        assert!(
            error.is_none(),
            "free-only variation is not the strict autos' non-uniqueness; got {error:?}",
        );
    }

    /// Strict `a` and `c` around free `b`. The Error carries the two
    /// projections over the strict autos only, each in declaration order.
    #[test]
    fn the_error_names_both_projections_over_the_strict_autos_in_declaration_order() {
        let p = problem(
            vec![
                bool_auto("a", false),
                bool_auto("b", true),
                bool_auto("c", false),
            ],
            None,
        );
        let mut witnesses = StrictWitnesses::for_feasibility(&p);
        observe_all(
            &mut witnesses,
            &[
                model(&[("a", true), ("b", true), ("c", true)]),
                model(&[("a", true), ("b", false), ("c", false)]),
            ],
        );

        let error = witnesses
            .non_uniqueness_error()
            .expect("the models disagree on strict `c`");
        assert_eq!(error.code, Some(DiagnosticCode::ConstraintNonUnique));
        for projection in ["{S.a = true, S.c = true}", "{S.a = true, S.c = false}"] {
            assert!(
                error.message.contains(projection),
                "`{projection}` missing from {:?}",
                error.message,
            );
        }
        assert!(
            !error.message.contains("S.b"),
            "a free auto is never named: {:?}",
            error.message,
        );
    }

    #[test]
    #[should_panic(expected = "strict auto S.a is absent from an observed model")]
    fn a_first_model_missing_a_strict_auto_breaks_the_walk_invariant() {
        let problem = one_strict_bool_auto();
        let mut witnesses = StrictWitnesses::for_feasibility(&problem);
        witnesses.observe(&HashMap::new());
    }

    /// The case a silent `Value::Undef` projection would turn into a fabricated
    /// witness: `undef` differs from the first model's `true`, so the tracker
    /// would name `S.a = undef` as a second solution.
    #[test]
    #[should_panic(expected = "strict auto S.a is absent from an observed model")]
    fn a_later_model_missing_a_strict_auto_breaks_the_walk_invariant() {
        let problem = one_strict_bool_auto();
        let mut witnesses = StrictWitnesses::for_feasibility(&problem);
        let complete = HashMap::from([(ValueCellId::new("S", "a"), Value::Bool(true))]);
        assert!(witnesses.observe(&complete), "the first model counts");
        witnesses.observe(&HashMap::new());
    }
}
