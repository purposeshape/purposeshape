//! The constant kind: a node that answers a value, a failure or absent
//! held in its own declaration, and declares children as that value does.
//! The edited snapshots of `sequences::edited_snapshot` hold each place a
//! trial supposes as one, with the supposed outcome.

mod tests {
    use std::any::type_name;

    use reify_eval_core::{
        Answer, Core, Declaration, Erased, Failure, Input, InputKey, KindId, Outcome, Path, Ref, Step,
    };

    use super::{constant_absent, constant_failure, constant_of, with_constants};
    use crate::toy::{self, Elements, answer_alone, cell_over, failed, member, sibling, value_of};

    /// A core with every toy kind and the constant kinds.
    fn core() -> Core {
        with_constants(toy::with_every_kind()).build()
    }

    /// The answer at `at` on a fresh core, on the snapshot of `inputs`.
    fn answer(inputs: Vec<(InputKey, Input)>, at: &Path) -> Answer<Erased> {
        let mut core = core();
        let snapshot = core.snapshot(inputs);
        answer_alone(&mut core, &snapshot, at)
    }

    /// The inputs of root scope "root" holding `held`, with `others`.
    fn under_root<'a>(
        held: impl IntoIterator<Item = (&'a str, Declaration)>,
        others: impl IntoIterator<Item = (InputKey, Input)>,
    ) -> Vec<(InputKey, Input)> {
        let mut inputs = toy::root_scope("root", toy::members(held)).to_vec();
        inputs.extend(others);
        inputs
    }

    fn of_kind() -> Failure {
        Failure::OfKind {
            kind: KindId("constant.test"),
            code: "a failure of the test's own",
        }
    }

    #[test]
    fn a_constant_int_answers_it_and_a_cell_over_it_reads_it() {
        let inputs = under_root(
            [
                ("a", constant_of(5_i64)),
                ("b", cell_over([sibling(&["a"])])),
            ],
            [],
        );
        assert_eq!(value_of::<i64>(answer(inputs.clone(), &member("a"))), 5);
        assert_eq!(value_of::<i64>(answer(inputs, &member("b"))), 5);
    }

    #[test]
    fn a_constant_flag_answers_it_and_a_guard_on_it_declares_its_members() {
        let inputs = under_root(
            [
                ("f", constant_of(true)),
                ("g", toy::guard(sibling(&["f"]), "g.members")),
            ],
            [toy::named(
                "g.members",
                toy::members([("x", cell_over([toy::constant(3)]))]),
            )],
        );
        assert!(value_of::<bool>(answer(inputs.clone(), &member("f"))));
        let x = toy::below("root", &["g", "x"]);
        assert_eq!(value_of::<i64>(answer(inputs, &x)), 3);
    }

    #[test]
    fn a_constant_absent_answers_absent() {
        let inputs = under_root([("a", constant_absent())], []);
        assert!(matches!(
            answer(inputs, &member("a")),
            Answer::Final(Outcome::Absent)
        ));
    }

    #[test]
    fn a_constant_failure_answers_it_and_a_cell_over_it_is_blocked_by_it() {
        let inputs = under_root(
            [
                ("a", constant_failure(of_kind())),
                ("b", cell_over([sibling(&["a"])])),
            ],
            [],
        );
        assert_eq!(failed(answer(inputs.clone(), &member("a"))), of_kind());
        assert_eq!(
            failed(answer(inputs, &member("b"))),
            Failure::BlockedBy {
                at: Ref::binding("0")
            }
        );
    }

    #[test]
    fn constant_members_declare_their_members() {
        let held = toy::members([("x", cell_over([toy::constant(7)]))]);
        let inputs = under_root([("s", constant_of(held))], []);
        let x = toy::below("root", &["s", "x"]);
        assert_eq!(value_of::<i64>(answer(inputs, &x)), 7);
    }

    #[test]
    fn constant_elements_declare_their_count_of_elements() {
        let held = Elements {
            count: 2,
            element: cell_over([toy::constant(4)]),
        };
        let inputs = under_root([("l", constant_of(held))], []);
        let element = |index| member("l").child(Step::index(index));
        assert_eq!(value_of::<i64>(answer(inputs.clone(), &element(0))), 4);
        assert_eq!(value_of::<i64>(answer(inputs.clone(), &element(1))), 4);
        assert!(matches!(
            answer(inputs, &element(2)),
            Answer::Final(Outcome::Absent)
        ));
    }

    #[test]
    fn a_cell_over_a_constant_flag_reads_a_wrong_type_naming_both() {
        let inputs = under_root(
            [
                ("f", constant_of(true)),
                ("w", cell_over([sibling(&["f"])])),
            ],
            [],
        );
        assert_eq!(
            failed(answer(inputs, &member("w"))),
            Failure::WrongType {
                expected: type_name::<i64>(),
                found: type_name::<bool>(),
            }
        );
    }
}
