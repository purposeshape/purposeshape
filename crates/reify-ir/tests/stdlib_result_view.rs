//! The typed view of the stdlib `Result` enum (`crates/reify-compiler/stdlib/result.ri`:
//! `Ok { value: T }`, `Err { error: E }`): `Value::result_ok`, `Value::result_err`
//! and `Value::as_result`.

use reify_ir::Value;

fn enum_value(type_name: &str, variant: &str, payload: Vec<(&str, Value)>) -> Value {
    Value::Enum {
        type_name: type_name.to_string(),
        variant: variant.to_string(),
        payload: payload
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    }
}

#[test]
fn result_ok_builds_the_ok_shape_result_ri_declares() {
    assert_eq!(
        Value::result_ok(Value::Int(7)),
        enum_value("Result", "Ok", vec![("value", Value::Int(7))]),
    );
}

#[test]
fn result_err_builds_the_err_shape_result_ri_declares() {
    let error = Value::String("bad".to_string());
    assert_eq!(
        Value::result_err(error.clone()),
        enum_value("Result", "Err", vec![("error", error)]),
    );
}

#[test]
fn as_result_reads_back_what_result_ok_and_result_err_build() {
    let ok = Value::result_ok(Value::Int(7));
    assert_eq!(ok.as_result(), Some(Ok(&Value::Int(7))));

    let error = Value::String("bad".to_string());
    let err = Value::result_err(error.clone());
    assert_eq!(err.as_result(), Some(Err(&error)));
}

#[test]
fn as_result_is_none_for_anything_that_is_not_a_well_formed_result() {
    let cases = [
        (
            "an Ok variant of another enum",
            enum_value("Outcome", "Ok", vec![("value", Value::Int(1))]),
        ),
        (
            "a Result with an unknown variant",
            enum_value("Result", "Maybe", vec![("value", Value::Int(1))]),
        ),
        (
            "an Ok with no `value` field",
            enum_value("Result", "Ok", vec![("error", Value::Int(1))]),
        ),
        (
            "an Err with no `error` field",
            enum_value("Result", "Err", vec![("value", Value::Int(1))]),
        ),
        ("an Option", Value::Option(Some(Box::new(Value::Int(1))))),
        ("Undef", Value::Undef),
    ];
    for (label, value) in cases {
        assert_eq!(value.as_result(), None, "{label}: {value:?}");
    }
}
