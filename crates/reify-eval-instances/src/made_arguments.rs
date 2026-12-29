//! The arguments an instance made by an expression was made with (design
//! 15.1, rule B; PRD 5.4): each parameter its constructor call gave, the
//! value the call evaluated, and, where that value is undefined, why: the
//! literal `undef`, or the class its maker read the argument as. The made
//! instance holds them as a constant, so its cells follow its arguments as
//! a sub's follow what its declarer wrote. A parameter given one is a cell
//! of that one value; the verdict on the made instance's arguments is given
//! each such parameter, under no guard, since nothing was written.
//!
//! An instance opened from a structure value ([`crate::adapter`]) can also
//! be given values by path ([`ValuesByPath`], introduced by #13178), each
//! for a parameter below it: what the instance the value was read from was
//! handed by path. Each is held as a constant, never as a line of a
//! writer's ([`crate::handed_arguments`]), since a value says what it is
//! and not where it was read, so an opened instance has no writer to read.

use std::hash::{Hash, Hasher};

use reify_core::PathName;
use reify_eval_core::Hash128;
use reify_eval_source::HandedPath;
use reify_ir::Value;

use crate::cause::{Class, Undefined};
use crate::cell_result::CellResult;
use crate::content::content_of;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct MadeArguments {
    arguments: Vec<MadeArgument>,
    by_path: ValuesByPath,
}

/// Values held as constants, each given to a parameter by the subs its path
/// still passes through below the instance that holds them; one with no sub
/// left is for that instance's own parameter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct ValuesByPath(Vec<ValueByPath>);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ValueByPath {
    below: Vec<PathName>,
    argument: MadeArgument,
}

/// One argument of a constructor call, as its maker evaluated it, or a
/// value given by path.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MadeArgument {
    pub(crate) parameter: PathName,
    pub(crate) value: Value,
    /// Why `value` is undefined; present exactly when it is.
    pub(crate) undefined: Option<MadeUndefined>,
}

/// Why a made argument has no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MadeUndefined {
    /// It is the literal `undef`, which the verdict on arguments does not
    /// count (D13 item 3).
    Literal,
    /// Its maker read it as of this class.
    Of(Class),
}

impl MadeArguments {
    /// The `arguments` given by name, and none by path.
    pub(crate) fn new(arguments: Vec<MadeArgument>) -> Self {
        Self {
            arguments,
            by_path: ValuesByPath::default(),
        }
    }

    /// These arguments, with the values `by_path` given by path.
    pub(crate) fn with_by_path(self, by_path: ValuesByPath) -> Self {
        Self { by_path, ..self }
    }

    /// The values given by path, each for a parameter below the instance.
    pub(crate) fn by_path(&self) -> &ValuesByPath {
        &self.by_path
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }

    /// The argument the instance was made with for its own `parameter`; none
    /// where the call gave it none.
    pub(crate) fn for_parameter(&self, parameter: &PathName) -> Option<&MadeArgument> {
        self.arguments
            .iter()
            .find(|argument| argument.parameter == *parameter)
    }

    /// Each parameter the call gave an argument, in the call's order.
    pub(crate) fn parameters(&self) -> impl Iterator<Item = &PathName> {
        self.arguments.iter().map(|argument| &argument.parameter)
    }

    /// The class of the arguments and the values by path that had no value,
    /// taken together; none where every one had a value.
    pub(crate) fn undefined_class(&self) -> Option<Class> {
        let by_path = self.by_path.0.iter().map(|given| &given.argument);
        Class::of_all(
            self.arguments
                .iter()
                .chain(by_path)
                .filter_map(|argument| argument.undefined)
                .map(|undefined| undefined.cause().class()),
        )
    }
}

impl ValuesByPath {
    /// The values `given`, each by the path to the parameter its argument
    /// is for.
    pub(crate) fn of(given: impl IntoIterator<Item = (HandedPath, MadeArgument)>) -> Self {
        Self(
            given
                .into_iter()
                .map(|(path, argument)| ValueByPath {
                    below: path.through().to_vec(),
                    argument,
                })
                .collect(),
        )
    }

    /// What the sub `sub` of the instance holding these is given: each value
    /// whose next hop is `sub`, that hop stripped, in order.
    pub(crate) fn through(&self, sub: &PathName) -> Self {
        Self(
            self.0
                .iter()
                .filter_map(|given| {
                    let (next, rest) = given.below.split_first()?;
                    (next == sub).then(|| ValueByPath {
                        below: rest.to_vec(),
                        argument: given.argument.clone(),
                    })
                })
                .collect(),
        )
    }

    /// Whether one of these is for the parameter `parameter` below the subs
    /// `below` of the sub `sub`: whether [`ValuesByPath::through`] gives
    /// `sub` a value for that target.
    pub(crate) fn reaches(&self, sub: &PathName, below: &[PathName], parameter: &PathName) -> bool {
        self.0.iter().any(|given| {
            given.argument.parameter == *parameter
                && given
                    .below
                    .split_first()
                    .is_some_and(|(next, rest)| next == sub && rest == below)
        })
    }

    /// The value for the parameter `parameter` below the subs `below` of the
    /// instance holding these, for its own parameter where `below` is empty.
    pub(crate) fn for_target(
        &self,
        below: &[PathName],
        parameter: &PathName,
    ) -> Option<&MadeArgument> {
        self.0
            .iter()
            .find(|given| given.below == below && given.argument.parameter == *parameter)
            .map(|given| &given.argument)
    }

    /// The path of each value handed on below the instance holding these, in
    /// order.
    pub(crate) fn paths(&self) -> Vec<HandedPath> {
        self.0
            .iter()
            .filter_map(|given| {
                HandedPath::new(given.below.clone(), given.argument.parameter.clone()).ok()
            })
            .collect()
    }

    /// Each parameter of the instance itself that one of these is for, in
    /// order.
    pub(crate) fn own_parameters(&self) -> impl Iterator<Item = &PathName> {
        self.0
            .iter()
            .filter(|given| given.below.is_empty())
            .map(|given| &given.argument.parameter)
    }
}

impl MadeUndefined {
    /// Why a parameter given such an argument is undefined.
    fn cause(self) -> Undefined {
        match self {
            MadeUndefined::Literal => Undefined::literal(),
            MadeUndefined::Of(class) => Undefined::argument(class),
        }
    }
}

impl MadeArgument {
    /// What the parameter's cell answers: the argument's value, undefined
    /// of its literal or of the class its maker read it as.
    pub(crate) fn result(&self) -> CellResult {
        CellResult::new(
            self.value.clone(),
            self.undefined.map(MadeUndefined::cause),
            &[],
        )
    }
}

impl Eq for MadeArgument {}

impl Hash for MadeArgument {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.parameter.hash(state);
        self.value.content_hash().hash(state);
        self.undefined.hash(state);
    }
}

#[cfg(test)]
mod tests {
    use reify_core::PathName;
    use reify_ir::Value;

    use super::{MadeArgument, MadeArguments, MadeUndefined, ValuesByPath};
    use crate::cause::{Cause, Class};
    use crate::test_support::{handed_path, values_by_path};

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("an identifier")
    }

    fn argument(value: Value, undefined: Option<MadeUndefined>) -> MadeArgument {
        MadeArgument {
            parameter: name("t"),
            value,
            undefined,
        }
    }

    /// Each `(path, value)` given by path.
    fn by_path(given: &[(&str, i64)]) -> ValuesByPath {
        let given: Vec<_> = given
            .iter()
            .map(|(path, value)| (*path, Value::Int(*value)))
            .collect();
        values_by_path(&given)
    }

    #[test]
    fn a_made_argument_answers_its_value_with_why_it_is_undefined() {
        let defined = argument(Value::Int(3), None).result();
        assert_eq!((defined.value, defined.undefined), (Value::Int(3), None));

        let literal = argument(Value::Undef, Some(MadeUndefined::Literal)).result();
        let literal = literal.undefined.expect("undefined");
        assert_eq!(
            (literal.cause(), literal.class()),
            (&Cause::LiteralUndef, Class::Partial)
        );

        for class in [Class::Partial, Class::Other] {
            let read = argument(Value::Undef, Some(MadeUndefined::Of(class))).result();
            let read = read.undefined.expect("undefined");
            assert_eq!(
                (read.cause(), read.class()),
                (&Cause::ArgumentHadNoValue, class)
            );
        }
    }

    #[test]
    fn the_undefined_arguments_class_is_partial_only_when_every_one_is() {
        let of = |undefined: &[Option<MadeUndefined>]| {
            let arguments = undefined
                .iter()
                .map(|undefined| match undefined {
                    Some(why) => argument(Value::Undef, Some(*why)),
                    None => argument(Value::Int(1), None),
                })
                .collect();
            MadeArguments::new(arguments).undefined_class()
        };
        let partial = Some(MadeUndefined::Of(Class::Partial));
        let other = Some(MadeUndefined::Of(Class::Other));
        let literal = Some(MadeUndefined::Literal);
        assert_eq!(of(&[None]), None);
        assert_eq!(of(&[None, partial, literal]), Some(Class::Partial));
        assert_eq!(of(&[partial, other]), Some(Class::Other));
    }

    #[test]
    fn arguments_that_differ_only_in_why_have_different_content() {
        let of = |undefined| MadeArguments::new(vec![argument(Value::Undef, Some(undefined))]);
        assert_ne!(
            of(MadeUndefined::Literal).content(),
            of(MadeUndefined::Of(Class::Partial)).content()
        );
        assert_ne!(
            of(MadeUndefined::Of(Class::Other)).content(),
            of(MadeUndefined::Of(Class::Partial)).content()
        );
    }

    #[test]
    fn a_sub_is_given_what_is_left_of_each_value_whose_next_hop_it_is() {
        let given = by_path(&[
            ("mid.leaf.t", 1),
            ("leaf.t", 2),
            ("other.w", 3),
            ("mid.b.u", 4),
        ]);
        assert_eq!(
            given.through(&name("mid")),
            by_path(&[("leaf.t", 1), ("b.u", 4)]),
            "in the order given"
        );
        let leaf = given.through(&name("leaf"));
        assert_eq!(
            leaf.for_target(&[], &name("t")).map(|given| &given.value),
            Some(&Value::Int(2)),
            "`leaf`'s own parameter"
        );
        assert_eq!(leaf.paths(), []);
        assert_eq!(given.through(&name("absent")), ValuesByPath::default());
    }

    #[test]
    fn a_value_is_found_by_the_subs_left_and_its_parameter() {
        let given = by_path(&[("mid.leaf.t", 1), ("leaf.t", 2)]);
        let found = |below: &[&str], parameter: &str| {
            let below: Vec<PathName> = below.iter().map(|hop| name(hop)).collect();
            given
                .for_target(&below, &name(parameter))
                .map(|given| given.value.clone())
        };
        assert_eq!(found(&["mid", "leaf"], "t"), Some(Value::Int(1)));
        assert_eq!(found(&["leaf"], "t"), Some(Value::Int(2)));
        assert_eq!(found(&["leaf"], "w"), None);
        assert_eq!(found(&["mid"], "t"), None);
        assert_eq!(found(&[], "t"), None);
    }

    #[test]
    fn a_value_is_handed_on_by_a_path_or_given_to_an_own_parameter() {
        let given = by_path(&[("mid.leaf.t", 1), ("mid.w", 2)]);
        assert_eq!(
            given.paths(),
            [handed_path("mid.leaf.t"), handed_path("mid.w")]
        );
        assert_eq!(given.own_parameters().count(), 0);
        let mid = given.through(&name("mid"));
        assert_eq!(mid.paths(), [handed_path("leaf.t")]);
        assert_eq!(mid.own_parameters().collect::<Vec<_>>(), [&name("w")]);
    }

    #[test]
    fn a_value_by_path_is_part_of_the_content_and_no_argument_by_name() {
        let made = |given: &[(&str, i64)]| {
            MadeArguments::new(vec![argument(Value::Int(3), None)]).with_by_path(by_path(given))
        };
        let one = made(&[("leaf.t", 5)]);
        assert_eq!(one.content(), made(&[("leaf.t", 5)]).content());
        for other in [&[][..], &[("leaf.t", 4)], &[("other.t", 5)]] {
            assert_ne!(one.content(), made(other).content(), "{other:?}");
        }
        assert_eq!(one.parameters().collect::<Vec<_>>(), [&name("t")]);
        assert_eq!(
            one.for_parameter(&name("t")).map(|given| &given.value),
            Some(&Value::Int(3)),
            "the argument by name"
        );
    }

    #[test]
    fn a_value_by_path_with_no_value_counts_in_the_class_of_the_undefined_ones() {
        let given = |undefined: MadeUndefined| {
            let argument = argument(Value::Undef, Some(undefined));
            ValuesByPath::of([(handed_path("leaf.t"), argument)])
        };
        let made = |own: MadeUndefined, handed: MadeUndefined| {
            MadeArguments::new(vec![argument(Value::Undef, Some(own))]).with_by_path(given(handed))
        };
        let partial = MadeUndefined::Of(Class::Partial);
        let other = MadeUndefined::Of(Class::Other);
        assert_eq!(
            made(partial, partial).undefined_class(),
            Some(Class::Partial)
        );
        assert_eq!(made(partial, other).undefined_class(), Some(Class::Other));
    }
}
