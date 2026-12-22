//! The constant kind: a node that answers a value, a failure or absent
//! held in its own declaration, and declares children as that value does.
//! The edited snapshots of `sequences::edited_snapshot` hold each place a
//! trial supposes as one, with the supposed outcome, and the answer of a
//! view-opener an enclosing opener took in, which stays under its trials
//! (the answer that stays). It is a kind of its own, as the probe is (PRD
//! 5.4): no generated design holds one, so it is in no list of toy kinds
//! and the reference interpreter has no meaning for it.

use std::marker::PhantomData;

use reify_eval_core::{
    Binding, Builder, Cx, Declaration, Failure, Hash128, Kind, KindId, Outcome, Produced, Ref,
    Step, Value,
};

use crate::toy::{self, Collection, Contented, Elements, Members, Scope, Solution};

/// A value a constant can hold, with the id of the constant kind that
/// holds it and the children it declares as a node's value.
pub trait ConstantValue: Value + Contented + Sized {
    const KIND: KindId;

    /// The child the value declares at `step`.
    fn declares(&self, _step: &Step) -> Option<Declaration> {
        None
    }

    /// The steps the value declares children at, in order.
    fn steps(&self) -> impl Iterator<Item = Step> {
        std::iter::empty()
    }
}

impl ConstantValue for i64 {
    const KIND: KindId = KindId("toy.constant.int");
}

impl ConstantValue for bool {
    const KIND: KindId = KindId("toy.constant.flag");
}

/// A toy solve's answer, which declares no children.
impl ConstantValue for Solution {
    const KIND: KindId = KindId("toy.constant.solution");
}

/// Members, declaring as a scope's value does.
impl ConstantValue for Members {
    const KIND: KindId = KindId("toy.constant.members");

    fn declares(&self, step: &Step) -> Option<Declaration> {
        <Scope as Kind>::declares(self, step)
    }

    fn steps(&self) -> impl Iterator<Item = Step> {
        <Scope as Kind>::steps(self)
    }
}

/// Elements, declaring as a collection's value does.
impl ConstantValue for Elements {
    const KIND: KindId = KindId("toy.constant.elements");

    fn declares(&self, step: &Step) -> Option<Declaration> {
        <Collection as Kind>::declares(self, step)
    }

    fn steps(&self) -> impl Iterator<Item = Step> {
        <Collection as Kind>::steps(self)
    }
}

/// A failure held as a constant, by a test-local encoding: its debug
/// form, which tells unequal failures apart.
impl Contented for Failure {
    fn content(&self) -> Hash128 {
        Hash128::of_bytes(format!("{self:?}").as_bytes())
    }
}

/// Answers the `T` bound at "value"; where that reads absent, the failure
/// bound at "failure", or absent where neither is bound. A failed read is
/// its answer. Its value declares children as `T` does.
pub struct Constant<T>(PhantomData<fn() -> T>);

impl<T: ConstantValue> Kind for Constant<T> {
    type Out = T;
    const ID: KindId = T::KIND;
    const VERSION: u32 = 1;

    async fn run(cx: &Cx) -> Produced<T> {
        let held = match cx.read::<T>(&Ref::binding("value")).await {
            Outcome::Absent => cx.read::<Failure>(&Ref::binding("failure")).await,
            Outcome::Value(value) => return Produced::Deterministic(Outcome::Value(value)),
            Outcome::Failure(failure) => return Produced::Deterministic(Outcome::Failure(failure)),
        };
        Produced::Deterministic(match held {
            Outcome::Value(failure) => Outcome::Failure((*failure).clone()),
            Outcome::Absent => Outcome::Absent,
            Outcome::Failure(failure) => Outcome::Failure(failure),
        })
    }

    fn content(out: &T) -> Option<Hash128> {
        Some(out.content())
    }

    fn declares(out: &T, step: &Step) -> Option<Declaration> {
        out.declares(step)
    }

    fn steps(out: &T) -> impl Iterator<Item = Step> {
        out.steps()
    }

    fn size(_out: &Self::Out) -> u64 {
        1
    }
}

/// A constant node answering `value`.
pub fn constant_of<T: ConstantValue>(value: T) -> Declaration {
    Declaration::new(T::KIND).bind("value", Binding::Constant(toy::input_of(value)))
}

/// A constant node answering absent.
pub fn constant_absent() -> Declaration {
    Declaration::new(<i64 as ConstantValue>::KIND)
}

/// A constant node answering `failure`.
pub fn constant_failure(failure: Failure) -> Declaration {
    Declaration::new(<i64 as ConstantValue>::KIND)
        .bind("failure", Binding::Constant(toy::input_of(failure)))
}

/// `builder` with the five constant kinds.
pub fn with_constants(builder: Builder) -> Builder {
    builder
        .kind::<Constant<i64>>()
        .and_then(|builder| builder.kind::<Constant<bool>>())
        .and_then(|builder| builder.kind::<Constant<Members>>())
        .and_then(|builder| builder.kind::<Constant<Elements>>())
        .and_then(|builder| builder.kind::<Constant<Solution>>())
        .expect("the constant kinds' ids are distinct from every other kind's")
}

mod tests {
    use std::any::type_name;

    use reify_eval_core::{
        Answer, Core, Declaration, Erased, Failure, Input, InputKey, KindId, Outcome, Path, Ref,
        Step,
    };

    use super::{constant_absent, constant_failure, constant_of, with_constants};
    use crate::toy::{
        self, Elements, Part, answer_alone, cell_over, failed, member, sibling, value_of,
    };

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
    fn a_constant_solution_answers_it_and_its_solved_parts_take_their_parts() {
        let held = toy::Solution(vec![Part::Int(4), Part::Flag(true)]);
        let inputs = under_root(
            [
                ("s", constant_of(held.clone())),
                ("n", toy::solved_int(sibling(&["s"]), 0)),
                ("f", toy::solved_flag(sibling(&["s"]), 1)),
            ],
            [],
        );
        assert_eq!(
            value_of::<toy::Solution>(answer(inputs.clone(), &member("s"))),
            held
        );
        assert_eq!(value_of::<i64>(answer(inputs.clone(), &member("n"))), 4);
        assert!(value_of::<bool>(answer(inputs, &member("f"))));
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
