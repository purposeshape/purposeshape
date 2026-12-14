//! The instance opened from a structure value (PRD 5.4): a member read on a
//! value that is not a field the value carries reaches an instance built
//! from that value. It is declared as a made instance is, of the definition
//! the value's type names, made with the value's fields as its arguments
//! ([`declarations::opened_instance`]), so its guards, its member lists and
//! the verdict on its arguments follow the parameters the value carries. A
//! field the value holds undefined is an argument of the class its opener
//! gives (D10(h)). A value carrying the values decided at or below its
//! instance opens to unsupplied until #11465 builds it, and so does one no
//! instance can be opened from: its type text names no definition, or it
//! carries a field that is no parameter's name, besides reify-ir's overlays
//! and an empty map of decided values (#11460).
//!
//! A cell that holds a structure value declares it opened once, at `/open`
//! below itself, a child of its result (`crate::cell`); an undefined field
//! there is of the class the cell's value was made with, else other. A
//! value met in mid-expression is opened by the node whose unit reads it,
//! at `/open[chain]` below that node's own place, the chain naming the
//! member read ([`Open`]); it is never in the node's list of what it made.

use reify_core::{CallChain, DefinitionName, PathName};
use reify_eval_core::{Declaration, Ref, Step};
use reify_expr::OpenRequest;
use reify_ir::{MATERIALIZED_ANNOTATIONS_KEY, SOURCE_SPAN_KEY, StructureInstanceData, Value};

use crate::cause::Class;
use crate::declarations::{self, PLACE};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::made_arguments::{MadeArgument, MadeArguments, MadeUndefined};
use crate::step_map;
use crate::structure_value::DECIDED_VALUES_FIELD;

/// The declaration of the instance opened from `value`, its fields the
/// arguments in name order, since a value keeps no order of its own, and
/// each field it holds undefined an argument of class `undefined_fields`;
/// unsupplied, naming why, where no such instance is built; none exactly
/// where `value` is no structure value.
pub(crate) fn declaration(value: &Value, undefined_fields: Class) -> Option<Declaration> {
    let Value::StructureInstance(data) = value else {
        return None;
    };
    Some(match opened(data, undefined_fields) {
        Ok((definition, arguments)) => declarations::opened_instance(&definition, &arguments),
        Err(unbuilt) => declarations::unsupplied(&InstanceFailure::NotBuilt(unbuilt)),
    })
}

/// The definition and the arguments of the instance opened from `data`, or
/// why none is built.
fn opened(
    data: &StructureInstanceData,
    undefined_fields: Class,
) -> Result<(DefinitionName, MadeArguments), Unbuilt> {
    let definition =
        step_map::definition_of_text(&data.type_name).ok_or(Unbuilt::UnopenableValue)?;
    match data.fields.get(DECIDED_VALUES_FIELD) {
        None => {}
        Some(Value::Map(decided)) if decided.is_empty() => {}
        Some(_) => return Err(Unbuilt::OpeningDecidedValues),
    }
    let not_fields = [
        DECIDED_VALUES_FIELD,
        MATERIALIZED_ANNOTATIONS_KEY,
        SOURCE_SPAN_KEY,
    ];
    let mut fields: Vec<_> = data
        .fields
        .iter()
        .filter(|(name, _)| !not_fields.contains(&name.as_str()))
        .collect();
    fields.sort_by_key(|(name, _)| *name);
    let arguments = fields
        .into_iter()
        .map(|(name, value)| {
            Ok(MadeArgument {
                parameter: PathName::new(name).map_err(|_| Unbuilt::UnopenableValue)?,
                undefined: value
                    .is_undef()
                    .then_some(MadeUndefined::Of(undefined_fields)),
                value: value.clone(),
            })
        })
        .collect::<Result<_, _>>()?;
    Ok((definition, MadeArguments::new(arguments)))
}

/// A member read a round asked of a value met in mid-expression and has no
/// answer for: the instance opened from the value at the read's chain, and
/// the member read of it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Open {
    pub(crate) chain: CallChain,
    declaration: Declaration,
    member: PathName,
}

impl Open {
    /// The open `request` asks at the named chain `chain`, each field its
    /// value holds undefined of the class `undefined_fields`.
    ///
    /// # Panics
    ///
    /// If the member read is not a member's name, or its value is no
    /// structure value: the walk asks an open only at a member read the
    /// compile wrote, of a structure value, so either is an earlier stage's
    /// fault.
    pub(crate) fn of_request(
        chain: &CallChain,
        request: &OpenRequest,
        undefined_fields: Class,
    ) -> Self {
        let member = PathName::new(request.member)
            .unwrap_or_else(|_| panic!("a member read names a member, not `{}`", request.member));
        let declaration = declaration(request.value, undefined_fields).unwrap_or_else(|| {
            panic!(
                "the evaluator opens only a structure value, not {:?}",
                request.value
            )
        });
        Self {
            chain: chain.clone(),
            declaration,
            member,
        }
    }

    /// The opened instance's step below its opener's own place.
    pub(crate) fn step(&self) -> Step {
        step_map::open_chain(&self.chain)
    }

    /// The opened instance's declaration.
    pub(crate) fn declaration(&self) -> Declaration {
        self.declaration.clone()
    }

    /// Where its opener reads the member of the opened instance.
    pub(crate) fn value_at(&self) -> Ref {
        Ref::binding(PLACE)
            .step(self.step())
            .step(step_map::member(&self.member))
    }
}

/// Whether `value` opens to an instance: exactly where [`declaration`]
/// gives one.
pub(crate) fn opens(value: &Value) -> bool {
    matches!(value, Value::StructureInstance(_))
}

#[cfg(test)]
mod tests {
    use reify_core::{DefinitionName, PathName};
    use reify_ir::{
        MATERIALIZED_ANNOTATIONS_KEY, PersistentMap, SOURCE_SPAN_KEY, StructureInstanceData, Value,
    };

    use super::declaration;
    use crate::cause::Class;
    use crate::declarations;
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::made_arguments::{MadeArgument, MadeArguments, MadeUndefined};
    use crate::structure_value::{DECIDED_VALUES_FIELD, StructureValue};

    fn name(text: &str) -> PathName {
        PathName::new(text).expect("a test name is an identifier")
    }

    fn plate() -> DefinitionName {
        DefinitionName::new(None, name("Plate"))
    }

    #[test]
    fn a_value_opens_to_a_made_instance_of_its_fields_undefined_ones_of_the_class_given() {
        let value = StructureValue::new(plate())
            .with_field(name("t"), Value::Undef)
            .with_field(name("w"), Value::Int(2))
            .into_value();
        let arguments = MadeArguments::new(vec![
            MadeArgument {
                parameter: name("t"),
                value: Value::Undef,
                undefined: Some(MadeUndefined::Of(Class::Partial)),
            },
            MadeArgument {
                parameter: name("w"),
                value: Value::Int(2),
                undefined: None,
            },
        ]);
        assert_eq!(
            declaration(&value, Class::Partial),
            Some(declarations::opened_instance(&plate(), &arguments))
        );
    }

    #[test]
    fn a_value_carrying_decided_values_opens_to_unsupplied() {
        let value = StructureValue::new(plate())
            .with_field(name("t"), Value::Int(1))
            .with_decided("w", Value::Int(2))
            .into_value();
        let failure = InstanceFailure::NotBuilt(Unbuilt::OpeningDecidedValues);
        assert_eq!(
            declaration(&value, Class::Other),
            Some(declarations::unsupplied(&failure))
        );
    }

    #[test]
    fn what_is_no_structure_value_opens_nothing() {
        assert_eq!(declaration(&Value::Int(1), Class::Other), None);
        assert_eq!(declaration(&Value::Undef, Class::Other), None);
    }

    /// A structure value of the type `type_name` with the fields `fields`,
    /// as a built-in may mint one.
    fn minted(type_name: &str, fields: &[(&str, Value)]) -> Value {
        let fields: PersistentMap<String, Value> = fields
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect();
        Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
            type_name, fields,
        )))
    }

    /// A value whose type text names no definition, or that carries a field
    /// that is no parameter's name, opens to unsupplied, naming it, rather
    /// than to nothing.
    #[test]
    fn a_value_no_instance_can_be_opened_from_opens_to_unsupplied() {
        let unopenable =
            declarations::unsupplied(&InstanceFailure::NotBuilt(Unbuilt::UnopenableValue));
        let of_a_member = minted("Plate.t", &[("t", Value::Int(1))]);
        assert_eq!(
            declaration(&of_a_member, Class::Other),
            Some(unopenable.clone())
        );
        let odd_field = minted("Plate", &[("t", Value::Int(1)), ("@@other", Value::Int(2))]);
        assert_eq!(declaration(&odd_field, Class::Other), Some(unopenable));
    }

    /// reify-ir's overlays and an empty map of decided values are no
    /// fields, so the value opens with its parameters alone.
    #[test]
    fn overlays_and_an_empty_map_of_decided_values_are_no_arguments() {
        let value = minted(
            "Plate",
            &[
                ("t", Value::Int(1)),
                (MATERIALIZED_ANNOTATIONS_KEY, Value::Int(2)),
                (SOURCE_SPAN_KEY, Value::Int(3)),
                (DECIDED_VALUES_FIELD, Value::Map(Default::default())),
            ],
        );
        let arguments = MadeArguments::new(vec![MadeArgument {
            parameter: name("t"),
            value: Value::Int(1),
            undefined: None,
        }]);
        assert_eq!(
            declaration(&value, Class::Other),
            Some(declarations::opened_instance(&plate(), &arguments))
        );
    }
}
