//! Accessors over a `MultiCaseResult` container and its per-case
//! `ElasticResult` values, each accepted as either a `Value::Map` or a
//! `Value::StructureInstance`.

use std::collections::BTreeMap;

use reify_ir::Value;

/// Per-field accessor for a per-case ElasticResult value, handling both
/// `Value::Map` (legacy / synthetic fixture shape) and
/// `Value::StructureInstance` (the shape that `solve_load_cases` emits at
/// runtime, task 4088).
///
/// Mirrors the e2e dual-shape accessor `extract_field` in
/// `crates/reify-eval-fea-tests/tests/buckling_mode_shape.rs`.
///
/// Returns `Some(&value)` when `case_val` is a Map or StructureInstance that
/// contains `field`, `None` otherwise.  Returning `Option<&Value>` (not a
/// normalised `BTreeMap`) preserves borrows into the per-case value, so
/// callers that return `&SampledField` / `&Type` references do not need to
/// clone.
///
/// **Key layouts differ:**
/// - `Value::Map` keys by `Value::String(field)` (BTreeMap<Value,Value>)
/// - `Value::StructureInstance` keys by plain `String` (PersistentMap<String,Value>)
pub(super) fn case_field<'a>(case_val: &'a Value, field: &str) -> Option<&'a Value> {
    match case_val {
        Value::Map(m) => m.get(&Value::String(field.to_string())),
        Value::StructureInstance(data) => data.fields.get(&field.to_string()),
        _ => None,
    }
}

/// True iff `case_val` is a valid per-case ElasticResult container:
/// either `Value::Map` or `Value::StructureInstance`.
///
/// NOTE: any `StructureInstance` type_name is accepted here (mirrors the
/// pre-existing any-`Map` behaviour). If a future diagnostic ever needs to
/// distinguish a foreign struct (e.g. `BucklingResult` passed by mistake),
/// gate on `data.type_name == "ElasticResult"` in this function.
pub(super) fn is_case_container(case_val: &Value) -> bool {
    matches!(case_val, Value::Map(_) | Value::StructureInstance(_))
}

/// Extract the inner `cases` `BTreeMap` from a `MultiCaseResult` struct
/// instance. The outer container is accepted in BOTH shapes:
///   - `Value::Map { "cases" -> Value::Map }` (synthetic / fixture shape,
///     field-keyed by `Value::String`)
///   - `Value::StructureInstance { fields: { "cases" -> Value::Map } }` (the
///     shape `solve_load_cases` emits at runtime, task 4088, field-keyed by
///     plain `String`)
///
/// The inner `cases` container is a `Value::Map<case-name, per-case
/// ElasticResult>` in both shapes — only the OUTER container type differs.
///
/// Returns `Some` with a reference to the inner BTreeMap when the shape
/// matches, or `None` on any shape mismatch:
///   - `arg` is neither `Value::Map` nor `Value::StructureInstance`
///   - the outer container has no `"cases"` field
///   - the `"cases"` value is not `Value::Map`
///
/// Factored out to avoid the four-step boilerplate duplicated between
/// `case_names` and `result_for`. Every future accessor that reads `cases`
/// from a `MultiCaseResult` instance should route through this helper. The
/// StructureInstance arm is additive (the `Value::Map` path is unchanged), so
/// all existing consumers (`case_names` / `result_for` / `envelope_*` /
/// `worst_buckling_case` / `envelope_critical_load`) gain StructureInstance
/// support from this single extension.
pub(super) fn extract_cases_map(arg: &Value) -> Option<&BTreeMap<Value, Value>> {
    let cases_val = match arg {
        Value::Map(m) => m.get(&Value::String("cases".to_string())),
        Value::StructureInstance(d) => d.fields.get(&"cases".to_string()),
        _ => return None,
    };
    match cases_val {
        Some(Value::Map(m)) => Some(m),
        _ => None,
    }
}

/// Return the keys of the `cases` Map inside a `MultiCaseResult` struct
/// instance as a `Value::List<Value::String>`, in BTreeMap lexicographic
/// (alphabetical) order.
///
/// # Input shape
///
/// `args == [Value::Map { "cases" -> Value::Map<Value::String, Value> }]`
///
/// The outer Map is the `MultiCaseResult` struct instance (field-keyed by
/// `Value::String`). The inner `"cases"` field holds the Map from case name
/// to per-case `ElasticResult`.
///
/// # Output
///
/// `Value::List(Vec<Value::String>)` of the `cases` Map's keys in BTreeMap
/// natural order (lexicographic on `Value::String`, which is deterministic
/// and content-addressing-stable per `Value::Map`'s `BTreeMap` invariant).
///
/// # Failure modes
///
/// All argument-shape failures collapse to `Value::Undef` (silent-Undef
/// discipline, mirroring `envelope_reduce`):
///   - arity != 1
///   - `args[0]` is not `Value::Map` or has no `"cases"` key mapping to a Map
///
/// Diagnostic emission is deferred to PRD task #10 (Diagnostic mapping for
/// multi-case-specific failure modes).
pub(super) fn case_names(args: &[Value]) -> Value {
    if args.len() != 1 {
        return Value::Undef;
    }
    match extract_cases_map(&args[0]) {
        Some(cases) => Value::List(cases.keys().cloned().collect()),
        None => Value::Undef,
    }
}

/// Look up a single case by name from a `MultiCaseResult` struct instance.
///
/// # Input shape
///
/// `args == [Value::Map { "cases" -> Value::Map<Value::String, Value> }, Value::String(key)]`
///
/// The first arg is the `MultiCaseResult` struct instance (field-keyed by
/// `Value::String`). The second arg is the case name to look up.
///
/// # Output
///
/// The `Value` stored at `cases[key]` (an `ElasticResult` Map), or
/// `Value::Undef` if the key is absent from the Map.
///
/// # Failure modes
///
/// All argument-shape failures collapse to `Value::Undef` (silent-Undef
/// discipline, mirroring `envelope_reduce`):
///   - arity != 2
///   - `args[0]` is not `Value::Map`
///   - `args[1]` is not `Value::String`
///   - outer Map has no `"cases"` key
///   - `"cases"` value is not `Value::Map`
///   - key is absent from the `cases` Map (missing key → silent Undef
///     per PRD task #10 deferral; matches the `envelope_*` convention)
///
/// Diagnostic emission is deferred to PRD task #10.
pub(super) fn result_for(args: &[Value]) -> Value {
    if args.len() != 2 {
        return Value::Undef;
    }
    // Validation order mirrors `case_names`: extract cases-map (args[0]) first,
    // then validate the scalar `key` (args[1]). Functionally equivalent under
    // silent-Undef discipline (any bad-args combination → Value::Undef regardless
    // of order); the shared shape keeps the two accessors visually parallel.
    let cases = match extract_cases_map(&args[0]) {
        Some(c) => c,
        None => return Value::Undef,
    };
    let key = match &args[1] {
        Value::String(s) => s,
        _ => return Value::Undef,
    };
    cases
        .get(&Value::String(key.clone()))
        .cloned()
        .unwrap_or(Value::Undef)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use reify_core::{DimensionVector, Type};
    use reify_ir::{PersistentMap, StructureInstanceData, StructureTypeId, Value};
    use reify_test_support::multi_case_result_value;

    use crate::fea::eval_fea;
    use crate::fea::test_support::*;

    // ── case_names dispatcher signal ────────────────────────────────────────

    #[test]
    fn case_names_dispatcher_returns_some() {
        // `case_names` must be a recognised FEA function name — `eval_fea`
        // must return `Some(_)`, not `None`. The actual value may be Undef
        // (wrong arity), but `None` would mean the arm is missing.
        assert!(eval_fea("case_names", &[]).is_some());
    }

    // ── case_names happy path ────────────────────────────────────────────────

    #[test]
    fn case_names_returns_sorted_keys_as_list_of_strings() {
        // Three cases with names that sort lexicographically:
        //   "operating" < "overload" < "transport"
        // BTreeMap natural order is lexicographic on Value::String, so the
        // returned list must be in this order regardless of insertion order.
        let er_op = make_fixture_elastic_result(10);
        let er_ov = make_fixture_elastic_result(20);
        let er_tr = make_fixture_elastic_result(30);
        let mcr = multi_case_result_value(&[
            ("transport", er_tr),
            ("operating", er_op),
            ("overload", er_ov),
        ]);

        let result = eval_fea("case_names", &[mcr]).unwrap();
        assert_eq!(
            result,
            Value::List(vec![
                Value::String("operating".to_string()),
                Value::String("overload".to_string()),
                Value::String("transport".to_string()),
            ]),
            "case_names should return keys in BTreeMap lexicographic order"
        );
    }

    // ── case_names argument-shape negative paths ─────────────────────────────

    #[test]
    fn case_names_zero_args_returns_undef() {
        assert!(eval_fea("case_names", &[]).unwrap().is_undef());
    }

    #[test]
    fn case_names_two_args_returns_undef() {
        let mcr = multi_case_result_value(&[]);
        assert!(
            eval_fea("case_names", &[mcr, Value::String("extra".to_string())])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn case_names_non_map_arg_returns_undef() {
        assert!(
            eval_fea("case_names", &[Value::Int(42)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn case_names_map_without_cases_field_returns_undef() {
        // A Map without a "cases" key is not a valid MultiCaseResult struct.
        let mut m = BTreeMap::new();
        m.insert(Value::String("other_field".to_string()), Value::Int(1));
        assert!(eval_fea("case_names", &[Value::Map(m)]).unwrap().is_undef());
    }

    #[test]
    fn case_names_cases_field_non_map_returns_undef() {
        // A Map with "cases" key but non-Map value is malformed.
        let mut m = BTreeMap::new();
        m.insert(
            Value::String("cases".to_string()),
            Value::Int(99), // not a Map
        );
        assert!(eval_fea("case_names", &[Value::Map(m)]).unwrap().is_undef());
    }

    // ── result_for dispatcher signal ─────────────────────────────────────────

    #[test]
    fn result_for_dispatcher_returns_some() {
        // `result_for` must be a recognised FEA function name — `eval_fea`
        // must return `Some(_)`, not `None`. The actual value may be Undef
        // (wrong arity), but `None` would mean the arm is missing.
        assert!(eval_fea("result_for", &[]).is_some());
    }

    // ── result_for happy path ────────────────────────────────────────────────

    #[test]
    fn result_for_existing_key_returns_the_elastic_result_value() {
        // Fixture: MCR with one case "operating" whose ElasticResult has
        // iterations=42 as a recognisable distinguishing value.
        let er_op = make_fixture_elastic_result(42);
        let mcr = multi_case_result_value(&[("operating", er_op.clone())]);

        let result =
            eval_fea("result_for", &[mcr, Value::String("operating".to_string())]).unwrap();

        assert_eq!(
            result, er_op,
            "result_for should return the exact ElasticResult value for the key"
        );
    }

    #[test]
    fn result_for_missing_key_returns_undef() {
        let er_op = make_fixture_elastic_result(42);
        let mcr = multi_case_result_value(&[("operating", er_op)]);

        let result = eval_fea("result_for", &[mcr, Value::String("missing".to_string())]).unwrap();

        assert!(
            result.is_undef(),
            "result_for with a missing key should return Undef (silent-Undef per PRD task #10)"
        );
    }

    // ── result_for argument-shape negative paths ─────────────────────────────

    #[test]
    fn result_for_zero_args_returns_undef() {
        assert!(eval_fea("result_for", &[]).unwrap().is_undef());
    }

    #[test]
    fn result_for_one_arg_returns_undef() {
        // arity must be exactly 2 (mcr, key)
        let mcr = multi_case_result_value(&[]);
        assert!(eval_fea("result_for", &[mcr]).unwrap().is_undef());
    }

    #[test]
    fn result_for_three_args_returns_undef() {
        let mcr = multi_case_result_value(&[]);
        assert!(
            eval_fea(
                "result_for",
                &[mcr, Value::String("k".to_string()), Value::Int(3)]
            )
            .unwrap()
            .is_undef()
        );
    }

    #[test]
    fn result_for_non_map_first_arg_returns_undef() {
        assert!(
            eval_fea(
                "result_for",
                &[Value::Int(1), Value::String("k".to_string())]
            )
            .unwrap()
            .is_undef()
        );
    }

    #[test]
    fn result_for_non_string_key_returns_undef() {
        // Second arg must be Value::String — passing e.g. Value::Real rejects.
        let mcr = multi_case_result_value(&[]);
        assert!(
            eval_fea("result_for", &[mcr, Value::Real(1.0)])
                .unwrap()
                .is_undef()
        );
    }

    #[test]
    fn result_for_map_without_cases_field_returns_undef() {
        let mut m = BTreeMap::new();
        m.insert(Value::String("other".to_string()), Value::Int(1));
        assert!(
            eval_fea(
                "result_for",
                &[Value::Map(m), Value::String("k".to_string())]
            )
            .unwrap()
            .is_undef()
        );
    }

    #[test]
    fn result_for_cases_field_non_map_returns_undef() {
        let mut m = BTreeMap::new();
        m.insert(Value::String("cases".to_string()), Value::Int(99));
        assert!(
            eval_fea(
                "result_for",
                &[Value::Map(m), Value::String("k".to_string())]
            )
            .unwrap()
            .is_undef()
        );
    }

    /// Build a `MultiCaseResult`-shaped `Value::StructureInstance` from a slice
    /// of `(case_name, per-case Value)` pairs. Parallel to
    /// `reify_test_support::multi_case_result_value` (which emits the
    /// `Value::Map` shape) but emits the `Value::StructureInstance` shape that
    /// `solve_load_cases` produces at runtime — the OUTER mcr container. The
    /// inner `cases` field is a `Value::Map<case-name, per-case>` in both shapes
    /// (StructureInstance fields are keyed by plain `String`).
    fn multi_case_result_si_value(cases: &[(&str, Value)]) -> Value {
        let mut inner = BTreeMap::new();
        for (name, val) in cases {
            inner.insert(Value::String((*name).to_string()), val.clone());
        }
        let fields: PersistentMap<String, Value> =
            [("cases".to_string(), Value::Map(inner))].into_iter().collect();
        Value::StructureInstance(Box::new(StructureInstanceData {
            type_id: StructureTypeId(0),
            type_name: "MultiCaseResult".to_string(),
            version: 1,
            fields,
        }))
    }

    /// step-7: `extract_cases_map` must accept a `Value::StructureInstance`
    /// MultiCaseResult (the shape `solve_load_cases` emits at runtime, task
    /// 4088) in addition to the `Value::Map` shape. Build the SAME two cases
    /// into both an outer Map MCR and an outer StructureInstance MCR, and assert
    /// two representative consumers — `case_names` and `envelope_von_mises` —
    /// return identical, non-Undef results for both outer shapes. The six
    /// `extract_cases_map` consumers all gain StructureInstance support from the
    /// single helper extension.
    ///
    /// RED before step-8: `extract_cases_map` matches only `Value::Map`, so the
    /// StructureInstance MCR cracks to `None` → both consumers return Undef,
    /// failing the non-Undef and Map==SI equality assertions.
    #[test]
    fn extract_cases_map_accepts_structure_instance_outer_mcr() {
        let grid = vec![0.0, 1.0, 2.0];
        let domain = Type::dimensionless_scalar();
        let pressure = Type::Scalar {
            dimension: DimensionVector::PRESSURE,
        };
        let tensor_codomain = Type::Matrix {
            m: 3,
            n: 3,
            quantity: Box::new(pressure),
        };

        // Distinct per-case stress so envelope_von_mises is non-trivial, making
        // the Map==SI equality a meaningful check (not all-zero).
        let a_stress = wrap_sampled_field(
            make_sampled_tensor_3x3_1d(
                "a_stress",
                grid.clone(),
                vec![
                    [100.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    [0.0, 50.0, 0.0, 50.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    [200.0, 0.0, 0.0, 0.0, 200.0, 0.0, 0.0, 0.0, 200.0],
                ],
            ),
            domain.clone(),
            tensor_codomain.clone(),
        );
        let b_stress = wrap_sampled_field(
            make_sampled_tensor_3x3_1d(
                "b_stress",
                grid.clone(),
                vec![
                    [50.0, 0.0, 0.0, 0.0, 50.0, 0.0, 0.0, 0.0, 50.0],
                    [200.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                    [0.0, 100.0, 0.0, 100.0, 0.0, 0.0, 0.0, 0.0, 0.0],
                ],
            ),
            domain.clone(),
            tensor_codomain,
        );
        let disp = wrap_sampled_field(
            make_sampled_1d("disp", grid.clone(), vec![0.0, 0.0, 0.0]),
            domain.clone(),
            domain,
        );

        let case_a = make_fixture_elastic_result_with_fields(disp.clone(), a_stress);
        let case_b = make_fixture_elastic_result_with_fields(disp, b_stress);

        let map_mcr = multi_case_result_value(&[("A", case_a.clone()), ("B", case_b.clone())]);
        let si_mcr = multi_case_result_si_value(&[("A", case_a), ("B", case_b)]);

        // case_names: identical sorted-key list from both outer shapes, non-Undef.
        // from_ref borrows (no clone); the mcrs are moved into the envelope calls below.
        let names_map = eval_fea("case_names", std::slice::from_ref(&map_mcr)).unwrap();
        let names_si = eval_fea("case_names", std::slice::from_ref(&si_mcr)).unwrap();
        assert!(
            !names_map.is_undef(),
            "Map-outer case_names must be non-Undef (control)"
        );
        assert!(!names_si.is_undef(), "SI-outer case_names must be non-Undef");
        assert_eq!(
            names_si, names_map,
            "case_names must be identical for Map and SI outer MCR"
        );

        // envelope_von_mises: identical per-grid envelope Field from both, non-Undef.
        let env_map = eval_fea("envelope_von_mises", &[map_mcr]).unwrap();
        let env_si = eval_fea("envelope_von_mises", &[si_mcr]).unwrap();
        assert!(
            !env_map.is_undef(),
            "Map-outer envelope_von_mises must be non-Undef (control)"
        );
        assert!(
            !env_si.is_undef(),
            "SI-outer envelope_von_mises must be non-Undef"
        );
        assert_eq!(
            env_si, env_map,
            "envelope_von_mises must be identical for Map and SI outer MCR"
        );
    }
}
