//! The arguments an instance made by an expression was made with (design
//! 15.1, rule B; PRD 5.4): each parameter its constructor call gave, the
//! value the call evaluated, and, where that value is undefined, why: the
//! literal `undef`, or the class its maker read the argument as. The made
//! instance holds them as a constant, so its cells follow its arguments as
//! a sub's follow what its declarer wrote. A parameter given one is a cell
//! of that one value; the verdict on the made instance's arguments is given
//! each such parameter, under no guard, since nothing was written.

use std::hash::{Hash, Hasher};

use reify_core::PathName;
use reify_eval_core::Hash128;
use reify_ir::Value;

use crate::cause::{Class, Undefined};
use crate::cell_result::CellResult;
use crate::content::content_of;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct MadeArguments(Vec<MadeArgument>);

/// One argument of a constructor call, as its maker evaluated it.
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
    pub(crate) fn new(arguments: Vec<MadeArgument>) -> Self {
        Self(arguments)
    }

    pub(crate) fn content(&self) -> Hash128 {
        content_of(self)
    }

    /// The argument the instance was made with for `parameter`; none where
    /// the call gave it none.
    pub(crate) fn for_parameter(&self, parameter: &PathName) -> Option<&MadeArgument> {
        self.0
            .iter()
            .find(|argument| argument.parameter == *parameter)
    }

    /// Each parameter the call gave an argument, in the call's order.
    pub(crate) fn parameters(&self) -> impl Iterator<Item = &PathName> {
        self.0.iter().map(|argument| &argument.parameter)
    }

    /// The class of the arguments that had no value, taken together; none
    /// where every one had a value.
    pub(crate) fn undefined_class(&self) -> Option<Class> {
        Class::of_all(
            self.0
                .iter()
                .filter_map(|argument| argument.undefined)
                .map(|undefined| undefined.cause().class()),
        )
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
    use reify_ir::Value;

    use super::{MadeArgument, MadeArguments, MadeUndefined};
    use crate::cause::{Cause, Class};

    fn argument(value: Value, undefined: Option<MadeUndefined>) -> MadeArgument {
        MadeArgument {
            parameter: reify_core::PathName::new("t").expect("an identifier"),
            value,
            undefined,
        }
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
}
