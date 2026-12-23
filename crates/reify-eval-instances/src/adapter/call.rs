//! A built-in call a child kind answers (docs/prds/geometry-on-the-core.md
//! 5.5, G8): a call given a shape that describes nothing, `volume(body)`,
//! which the evaluator cannot compute and the round reader asks for at the
//! chain reify-expr numbers it by. The node whose unit asks it declares a
//! call child at `/call[chain]` below its own place, of the kind the kernel
//! slot names for the call's name, bound the name and each evaluated
//! argument as constants ([`declarations::call_child`]), and reads the
//! child's answer there, a [`CallAnswer`]. It is never in the node's list of
//! what it made, so it is never counted.
//!
//! The reader asks a call only once each of its arguments is here and
//! defined, so a failed operand blocks the unit first and an undefined one
//! makes the call undefined of its class, with no child declared. A call
//! whose name the slot names no kind for declares nothing: the unit answers
//! `no-kind-supplied` naming the call ([`Call::unsupplied`]).

use reify_core::CallChain;
use reify_eval_core::{Declaration, KindId, Ref, Step};
use reify_expr::CallRequest;
use reify_ir::Value;

use crate::core_seam::Read;
use crate::declarations::{self, PLACE};
use crate::failure::{InstanceFailure, KernelKind};
use crate::kernel_slot::CallAnswer;
use crate::step_map;

/// A call a round asked and has no answer for: the built-in's name and its
/// evaluated arguments, at its chain.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Call {
    pub(crate) chain: CallChain,
    pub(crate) name: String,
    arguments: Vec<Value>,
}

impl Call {
    /// The call `request` asks at the named chain `chain`.
    pub(crate) fn of_request(chain: &CallChain, request: &CallRequest) -> Self {
        Self {
            chain: chain.clone(),
            name: request.name.to_string(),
            arguments: request.arguments.to_vec(),
        }
    }

    /// The call child's step below its asker's own place.
    pub(crate) fn step(&self) -> Step {
        step_map::call(&self.chain)
    }

    /// The call child's declaration, of `kind`, the kind the kernel slot
    /// names for the call.
    pub(crate) fn declaration(&self, kind: KindId) -> Declaration {
        declarations::call_child(kind, &self.name, &self.arguments)
    }

    /// Where its asker reads the call child's answer.
    pub(crate) fn value_at(&self) -> Ref {
        Ref::binding(PLACE).step(self.step())
    }

    /// What the asking unit answers where the kernel slot names no kind for
    /// the call: no kind is supplied, naming it.
    pub(crate) fn unsupplied(&self) -> InstanceFailure {
        InstanceFailure::NoKernelKind {
            kernel: KernelKind::Call(self.name.clone()),
        }
    }
}

/// What a need's call gave: what its child answered, or that the kernel
/// slot names no kind for it, so no child is declared.
pub(crate) enum Called {
    Answered(Read<CallAnswer>),
    NoKind,
}

#[cfg(test)]
mod tests {
    use reify_core::CallChain;
    use reify_eval_core::{KindId, Ref};
    use reify_expr::{CallRequest, MadeAt};
    use reify_ir::{GeometryDescription, Value};

    use super::Call;
    use crate::declarations::PLACE;
    use crate::step_map;

    const VOLUME: KindId = KindId("instances.test.volume");
    const AREA: KindId = KindId("instances.test.area");

    fn chain(indices: &[u64]) -> CallChain {
        CallChain::new(indices.to_vec()).expect("a chain of one index or more")
    }

    fn cube(side: f64) -> Value {
        let side = Value::Real(side);
        Value::Geometry(
            GeometryDescription::operation("box", vec![side.clone(), side.clone(), side])
                .expect("`box` of three numbers is a description"),
        )
    }

    /// The call `name(arguments)` a round asks at `at`.
    fn call(at: &CallChain, name: &str, arguments: &[Value]) -> Call {
        let asked = MadeAt::Chain(at.clone());
        Call::of_request(
            at,
            &CallRequest {
                name,
                arguments,
                at: &asked,
            },
        )
    }

    /// A call child is below its asker's own place at `/call[chain]`, read
    /// there, never in the list of what it made.
    #[test]
    fn a_call_child_is_below_its_asker_s_place_at_its_chain() {
        let at = chain(&[0]);
        let asked = call(&at, "volume", &[cube(1.0)]);
        assert_eq!(asked.chain, at);
        assert_eq!(asked.name, "volume");
        assert_eq!(asked.step(), step_map::call(&at));
        assert_eq!(
            asked.value_at(),
            Ref::binding(PLACE).step(step_map::call(&at))
        );
    }

    /// A call child is of the kind its declaration is given, and its
    /// declaration holds the call's name and its arguments as constants:
    /// equal calls at two chains, so at two places, are declared alike
    /// (the two-places check, contract 5.4); a call that differs in an
    /// argument, in its name or in its kind is declared otherwise.
    #[test]
    fn a_call_child_is_declared_by_its_kind_name_and_arguments_alone() {
        let here = call(&chain(&[0]), "volume", &[cube(1.0)]);
        let there = call(&chain(&[3, 1]), "volume", &[cube(1.0)]);
        let declared = here.declaration(VOLUME);
        assert_eq!(declared.kind(), VOLUME);
        assert_eq!(declared, there.declaration(VOLUME));
        assert_eq!(declared.content(), there.declaration(VOLUME).content());

        let other_argument = call(&chain(&[0]), "volume", &[cube(2.0)]);
        let other_name = call(&chain(&[0]), "area", &[cube(1.0)]);
        let two_arguments = call(&chain(&[0]), "volume", &[cube(1.0), cube(1.0)]);
        for differing in [
            other_argument.declaration(VOLUME),
            other_name.declaration(VOLUME),
            two_arguments.declaration(VOLUME),
            here.declaration(AREA),
        ] {
            assert_ne!(declared.content(), differing.content(), "{differing:?}");
        }
    }
}
