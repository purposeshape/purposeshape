//! The split and compound answers a mock kernel serves through `reify_ir::MultiBody`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use reify_ir::{BRepKind, GeometryError, GeometryHandle, GeometryHandleId, GeometryOp};

use super::handle_ledger::HandleLedger;

/// The split fixtures and the `make_compound` call recorder. The owning
/// kernel hands in its [`HandleLedger`] on each call.
#[derive(Default)]
pub(super) struct MultiBodyFixtures {
    /// Per-target `execute_split` results.
    split_results: HashMap<GeometryHandleId, Vec<GeometryHandleId>>,
    /// Every `make_compound` input list, in call order.
    compound_calls: Arc<Mutex<Vec<Vec<GeometryHandleId>>>>,
}

impl MultiBodyFixtures {
    /// `execute_split` of a `GeometryOp::Split` whose target is `target`
    /// returns `pieces`. Seeds `target` and `pieces` as live handles.
    pub(super) fn seed_split(
        &mut self,
        handles: &mut HandleLedger,
        target: GeometryHandleId,
        pieces: Vec<GeometryHandleId>,
    ) {
        handles.seed(std::iter::once(target).chain(pieces.iter().copied()));
        self.split_results.insert(target, pieces);
    }

    /// Answer a `GeometryOp::Split` from the split fixtures, once its target
    /// passes the liveness check.
    pub(super) fn execute_split(
        &self,
        handles: &HandleLedger,
        op: &GeometryOp,
    ) -> Result<Vec<GeometryHandleId>, GeometryError> {
        let GeometryOp::Split { target, .. } = op else {
            return Err(GeometryError::OperationFailed(format!(
                "MockGeometryKernel::execute_split takes a Split op, got {op:?}"
            )));
        };
        handles.check(*target)?;
        self.split_results.get(target).cloned().ok_or_else(|| {
            GeometryError::OperationFailed(format!("no split fixture for {target:?}"))
        })
    }

    /// Record `inputs`, failing call included, then mint a compound over
    /// them; an empty list or a dead input is refused.
    pub(super) fn make_compound(
        &self,
        handles: &mut HandleLedger,
        inputs: &[GeometryHandleId],
    ) -> Result<GeometryHandle, GeometryError> {
        self.compound_calls.lock().unwrap().push(inputs.to_vec());
        if inputs.is_empty() {
            return Err(GeometryError::OperationFailed(
                "make_compound: input handle list must not be empty".into(),
            ));
        }
        for input in inputs {
            handles.check(*input)?;
        }
        let id = handles.mint();
        Ok(GeometryHandle {
            id,
            repr: Some(BRepKind::Compound),
        })
    }

    /// Shared handle to every `make_compound` input list, in call order.
    pub(super) fn compound_calls_ref(&self) -> Arc<Mutex<Vec<Vec<GeometryHandleId>>>> {
        self.compound_calls.clone()
    }
}
