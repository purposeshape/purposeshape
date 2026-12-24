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
    /// solution cap.
    ///
    /// An inert tracker counts every model, so the walk is exactly the plain
    /// feasibility walk. An active one counts the first model and the first
    /// model whose strict projection differs from it, and nothing else: a model
    /// agreeing with the first on every strict auto teaches the walk nothing
    /// new, so the walk keeps looking past it.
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
    //! The tracker's own invariant, driven through its `pub(super)` seam. The
    //! fixture is built inline: this module imports nothing from its parent
    //! `cpsat`, and its tests keep that rule.

    use super::StrictWitnesses;
    use reify_core::{Type, ValueCellId};
    use reify_ir::{AutoParam, ResolutionProblem, Value, ValueMap};
    use std::collections::HashMap;
    use std::sync::Arc;

    /// One strict Bool auto `S.a`, no constraints and no objective, so the
    /// tracker built from it is ACTIVE.
    fn one_strict_bool_auto() -> ResolutionProblem {
        ResolutionProblem {
            auto_params: vec![AutoParam {
                id: ValueCellId::new("S", "a"),
                param_type: Type::Bool,
                free: false,
            }],
            constraints: Vec::new(),
            current_values: ValueMap::new(),
            objective: None,
            functions: Arc::from(Vec::new()),
            dependent_cells: Vec::new(),
        }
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
