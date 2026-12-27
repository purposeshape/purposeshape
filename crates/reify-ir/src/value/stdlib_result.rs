//! The one Rust spelling of the stdlib `Result` enum that
//! `crates/reify-compiler/stdlib/result.ri` declares (`Ok { value: T }`,
//! `Err { error: E }`): build it with [`Value::result_ok`] / [`Value::result_err`]
//! and read it with [`Value::as_result`].

use super::value_type::Value;

const RESULT_TYPE: &str = "Result";
const OK_VARIANT: &str = "Ok";
const ERR_VARIANT: &str = "Err";
const OK_FIELD: &str = "value";
const ERR_FIELD: &str = "error";

impl Value {
    /// The stdlib `Ok { value }` carrying `value`.
    pub fn result_ok(value: Value) -> Value {
        Self::result_variant(OK_VARIANT, OK_FIELD, value)
    }

    /// The stdlib `Err { error }` carrying `error`.
    pub fn result_err(error: Value) -> Value {
        Self::result_variant(ERR_VARIANT, ERR_FIELD, error)
    }

    /// This value as a stdlib `Result`: `Ok(value)` for `Ok { value }`,
    /// `Err(error)` for `Err { error }`, and `None` for anything else,
    /// including a `Result` that lacks its variant's field.
    pub fn as_result(&self) -> Option<Result<&Value, &Value>> {
        let Value::Enum {
            type_name,
            variant,
            payload,
        } = self
        else {
            return None;
        };
        if type_name != RESULT_TYPE {
            return None;
        }
        let field = |name: &str| {
            payload
                .iter()
                .find_map(|(field, value)| (field == name).then_some(value))
        };
        match variant.as_str() {
            OK_VARIANT => field(OK_FIELD).map(Ok),
            ERR_VARIANT => field(ERR_FIELD).map(Err),
            _ => None,
        }
    }

    fn result_variant(variant: &str, field: &str, value: Value) -> Value {
        Value::Enum {
            type_name: RESULT_TYPE.to_string(),
            variant: variant.to_string(),
            payload: vec![(field.to_string(), value)],
        }
    }
}
