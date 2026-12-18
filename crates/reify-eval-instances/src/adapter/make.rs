//! What one make request of the walk becomes (PRD 5.4 and 5.5): an instance
//! a unit's node declares at `/made[chain]` below its own place, of the
//! definition the constructor node names by path text, made with each
//! argument's value and, where that is undefined, why.
//!
//! Why an undefined argument has no value is read from its origin, by the
//! order the rounds read a unit's own undefined value, scoped to the one
//! argument: the literal `undef` (a parameter bound to it included); else
//! other, where an operation had no value with its inputs defined; else of
//! the classes of the undefined reads behind it, partial only when every
//! one is; else other. So each constructor call's arguments get the class
//! of their own reads, and a function parameter carries the origin of the
//! argument it was bound to (PRD 16's two points, settled by #10651).

use std::collections::HashMap;

use reify_core::{CallChain, DefinitionName, PathName, ValueCellId};
use reify_eval_core::{Declaration, Ref, Step};
use reify_expr::{ArgumentOrigin, MakeRequest};
use reify_ir::Value;

use crate::cause::Class;
use crate::declarations::{self, PLACE};
use crate::made_arguments::{MadeArgument, MadeArguments, MadeUndefined};
use crate::step_map;

/// An instance a round asked to make and has no value for yet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Make {
    pub(crate) chain: CallChain,
    definition: DefinitionName,
    arguments: MadeArguments,
}

impl Make {
    /// The instance `request` asks to make at the named chain `chain`, its
    /// arguments' undefined reads of the classes `classes` gives by
    /// reference.
    ///
    /// # Panics
    ///
    /// If the request's definition text does not parse as a definition's
    /// path text, or names more than a definition: the second output writes
    /// that text, so either is an earlier stage's fault.
    pub(crate) fn of_request(
        chain: &CallChain,
        request: &MakeRequest,
        classes: &HashMap<ValueCellId, Class>,
    ) -> Self {
        let definition = step_map::definition_of_text(request.definition).unwrap_or_else(|| {
            panic!(
                "a constructor node names its definition by its path text, not `{}`",
                request.definition
            )
        });
        let arguments = request
            .arguments
            .iter()
            .map(|argument| MadeArgument {
                parameter: PathName::new(&argument.parameter).unwrap_or_else(|_| {
                    panic!(
                        "a constructor argument names a parameter, not `{}`",
                        argument.parameter
                    )
                }),
                undefined: undefined(&argument.value, &argument.origin, classes),
                value: argument.value.clone(),
            })
            .collect();
        Self {
            chain: chain.clone(),
            definition,
            arguments: MadeArguments::new(arguments),
        }
    }

    /// The made instance's step below its maker's own place.
    pub(crate) fn step(&self) -> Step {
        step_map::made(&self.chain)
    }

    /// The class of the arguments it is made with that have no value,
    /// taken together; none where every one has a value.
    pub(crate) fn made_with(&self) -> Option<Class> {
        self.arguments.undefined_class()
    }

    /// The made instance's declaration.
    pub(crate) fn declaration(&self) -> Declaration {
        declarations::made_instance(&self.definition, &self.arguments)
    }

    /// Where its maker reads the made instance's value.
    pub(crate) fn value_at(&self) -> Ref {
        Ref::binding(PLACE)
            .step(self.step())
            .step(step_map::as_value())
    }
}

/// The instances a unit's rounds made, by chain: each one's value, and the
/// class of the arguments it was made with that had no value, where any had
/// none.
#[derive(Debug, Default)]
pub(crate) struct Made {
    values: HashMap<CallChain, Value>,
    classes: HashMap<CallChain, Class>,
}

impl Made {
    /// `make` made `value`.
    pub(crate) fn insert(&mut self, make: Make, value: Value) {
        if let Some(class) = make.made_with() {
            self.classes.insert(make.chain.clone(), class);
        }
        self.values.insert(make.chain, value);
    }

    /// The value made at `chain`; none where nothing was.
    pub(crate) fn value(&self, chain: &CallChain) -> Option<&Value> {
        self.values.get(chain)
    }

    /// The chain of every instance made.
    pub(crate) fn chains(&self) -> impl Iterator<Item = &CallChain> {
        self.values.keys()
    }

    /// The class of the arguments that had no value of the makes at
    /// `chains` that made `value`, taken together (D10(h)); none where no
    /// such make had any.
    pub(crate) fn class_of<'c>(
        &self,
        value: &Value,
        chains: impl IntoIterator<Item = &'c CallChain>,
    ) -> Option<Class> {
        let equal = chains
            .into_iter()
            .filter(|chain| self.values.get(*chain) == Some(value));
        Class::of_all(equal.filter_map(|chain| self.classes.get(chain).copied()))
    }
}

/// Why an argument of `value`, from `origin`, has no value; none where it
/// has one.
fn undefined(
    value: &Value,
    origin: &ArgumentOrigin,
    classes: &HashMap<ValueCellId, Class>,
) -> Option<MadeUndefined> {
    if !value.is_undef() {
        return None;
    }
    let ArgumentOrigin::Computed {
        reads,
        operation_failed,
    } = origin
    else {
        return Some(MadeUndefined::Literal);
    };
    if *operation_failed {
        return Some(MadeUndefined::Of(Class::Other));
    }
    let mut undefined_reads = reads.iter().filter_map(|read| classes.get(read)).peekable();
    if undefined_reads.peek().is_none() {
        return Some(MadeUndefined::Of(Class::Other));
    }
    let partial = undefined_reads.all(|class| *class == Class::Partial);
    Some(MadeUndefined::Of(if partial {
        Class::Partial
    } else {
        Class::Other
    }))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use reify_core::ValueCellId;
    use reify_expr::ArgumentOrigin;
    use reify_ir::Value;

    use super::undefined;
    use crate::cause::Class;
    use crate::made_arguments::MadeUndefined;

    fn id(name: &str) -> ValueCellId {
        ValueCellId::new("Top", name)
    }

    fn computed(reads: &[&str], operation_failed: bool) -> ArgumentOrigin {
        ArgumentOrigin::Computed {
            reads: reads.iter().map(|name| id(name)).collect(),
            operation_failed,
        }
    }

    #[test]
    fn an_undefined_argument_is_read_by_the_rounds_order_scoped_to_it() {
        let classes = HashMap::from([(id("u"), Class::Partial), (id("w"), Class::Other)]);
        let of = |origin: &ArgumentOrigin| undefined(&Value::Undef, origin, &classes);
        assert_eq!(of(&ArgumentOrigin::Literal), Some(MadeUndefined::Literal));
        assert_eq!(
            of(&computed(&["u"], true)),
            Some(MadeUndefined::Of(Class::Other))
        );
        assert_eq!(
            of(&computed(&["u", "x"], false)),
            Some(MadeUndefined::Of(Class::Partial))
        );
        assert_eq!(
            of(&computed(&["u", "w"], false)),
            Some(MadeUndefined::Of(Class::Other))
        );
        assert_eq!(
            of(&computed(&["x"], false)),
            Some(MadeUndefined::Of(Class::Other))
        );
        assert_eq!(
            undefined(&Value::Int(1), &computed(&["u"], false), &classes),
            None
        );
    }
}
