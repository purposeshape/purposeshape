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
