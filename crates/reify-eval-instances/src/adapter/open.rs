//! The instance opened from a structure value (PRD 5.4): a member read on a
//! value that is not a field the value carries reaches an instance built
//! from that value. It is declared as a made instance is, of the definition
//! the value's type names, made with the value's fields as its arguments
//! ([`declarations::opened_instance`]), so its guards, its member lists and
//! the verdict on its arguments follow the parameters the value carries. A
//! field the value holds undefined is an argument of the class its opener
//! gives (D10(h)). A value carrying the values decided at or below its
//! instance opens to unsupplied until #10655 builds it.
//!
//! A cell that holds a structure value opens it once, at `/open` below
//! itself ([`declare_holding`]); an undefined field there is of the class
//! the cell's value was made with, else other. A value met in mid-expression
//! is opened by the node whose unit reads it, at `/open[chain]` below that
//! node's own place, the chain naming the member read ([`Open`]); it is
//! never in the node's list of what it made. A value whose type names no
//! definition opens nothing.

use reify_core::PathName;
use reify_eval_core::{Cx, Declaration, Ref, Step};
use reify_expr::OpenRequest;
use reify_ir::Value;

use crate::cause::Class;
use crate::cell_result::CellResult;
use crate::core_seam;
use crate::declarations::{self, PLACE};
use crate::failure::{InstanceFailure, Unbuilt};
use crate::made_arguments::{MadeArgument, MadeArguments, MadeUndefined};
use crate::step_map;
use crate::structure_value::DECIDED_VALUES_FIELD;

/// The declaration of the instance opened from `value`, its fields the
/// arguments in name order, since a value keeps no order of its own, and
/// each field it holds undefined an argument of class `undefined_fields`;
/// none where `value` is no structure value of a definition.
pub(crate) fn declaration(value: &Value, undefined_fields: Class) -> Option<Declaration> {
    let Value::StructureInstance(data) = value else {
        return None;
    };
    let definition = step_map::definition_of_text(&data.type_name)?;
    let decided = data.fields.get(DECIDED_VALUES_FIELD);
    if matches!(decided, Some(Value::Map(decided)) if !decided.is_empty()) {
        let failure = InstanceFailure::NotBuilt(Unbuilt::OpeningDecidedValues);
        return Some(declarations::unsupplied(&failure));
    }
    let mut fields: Vec<_> = data.fields.iter().collect();
    fields.sort_by_key(|(name, _)| *name);
    let arguments = fields
        .into_iter()
        .filter_map(|(name, value)| {
            Some(MadeArgument {
                parameter: PathName::new(name).ok()?,
                undefined: value
                    .is_undef()
                    .then_some(MadeUndefined::Of(undefined_fields)),
                value: value.clone(),
            })
        })
        .collect();
    let arguments = MadeArguments::new(arguments);
    Some(declarations::opened_instance(&definition, &arguments))
}

/// A member read a round asked of a value met in mid-expression and has no
/// answer for: the instance opened from the value at the read's chain, and
/// the member read of it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Open {
    pub(crate) chain: Vec<u64>,
    declaration: Declaration,
    member: PathName,
}

impl Open {
    /// The open `request` asks at the named chain `chain`, each field its
    /// value holds undefined of the class `undefined_fields`; none where the
    /// value is no structure value of a definition.
    ///
    /// # Panics
    ///
    /// If the member read is not a member's name: the walk asks an open
    /// only at a member read the compile wrote, so it is an earlier
    /// stage's fault.
    pub(crate) fn of_request(
        chain: &[u64],
        request: &OpenRequest,
        undefined_fields: Class,
    ) -> Option<Self> {
        let member = PathName::new(request.member)
            .unwrap_or_else(|_| panic!("a member read names a member, not `{}`", request.member));
        Some(Self {
            chain: chain.to_vec(),
            declaration: declaration(request.value, undefined_fields)?,
            member,
        })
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

/// Declares `/open`, the instance opened from the value `cell` answers,
/// where that value is a structure value of a definition.
pub(crate) async fn declare_holding(cx: &Cx, cell: &CellResult) {
    let undefined_fields = cell.made_with.unwrap_or(Class::Other);
    if let Some(declaration) = declaration(&cell.value, undefined_fields) {
        core_seam::declare(cx, step_map::open(), declaration).await;
    }
}

#[cfg(test)]
mod tests {
    use reify_core::{DefinitionName, PathName};
    use reify_ir::Value;

    use super::declaration;
    use crate::cause::Class;
    use crate::declarations;
    use crate::failure::{InstanceFailure, Unbuilt};
    use crate::made_arguments::{MadeArgument, MadeArguments, MadeUndefined};
    use crate::structure_value::StructureValue;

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
    fn what_is_no_structure_value_of_a_definition_opens_nothing() {
        assert_eq!(declaration(&Value::Int(1), Class::Other), None);
        assert_eq!(declaration(&Value::Undef, Class::Other), None);
    }
}
