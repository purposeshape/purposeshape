//! A strict discrete `auto` that the constraints leave with several solutions,
//! and no objective, is a user-visible Error naming them on both cold
//! `Engine::eval` and warm `Engine::eval_cached`, rather than silently the first
//! solution found (PRD2 B4, P3 §3.4 on CP-SAT's feasibility arm, introduced by
//! #6554).
//!
//! The undef cause of the unresolved cells is deliberately not asserted: #6901
//! retypes it. Messages are asserted only as `<id> = <value>` pairs, never as
//! prose, because #6901 also rewrites the wording.

use reify_core::{Diagnostic, DiagnosticCode, Severity, ValueCellId, VersionId};
use reify_eval::EvalResult;
use reify_ir::Value;

use crate::underdetermined_support::{
    compile_without_errors, production_registry_engine, workspace_root,
};

/// Exactly one of `a`, `b`: two models, `(a=T, b=F)` and `(a=F, b=T)`.
const STRICT_XOR: &str = r#"
structure Toggle {
    param a : Bool = auto
    param b : Bool = auto
    constraint a or b
    constraint not (a and b)
}
"#;

/// [`STRICT_XOR`] with both autos declared `auto(free)`.
const FREE_XOR: &str = r#"
structure Toggle {
    param a : Bool = auto(free)
    param b : Bool = auto(free)
    constraint a or b
    constraint not (a and b)
}
"#;

/// One model: `a = true, b = false`.
const STRICT_ONE_MODEL: &str = r#"
structure Toggle {
    param a : Bool = auto
    param b : Bool = auto
    constraint a
    constraint not (a and b)
}
"#;

/// [`STRICT_XOR`] under an objective whose argmin, `a = false, b = true`, is
/// unique.
const STRICT_XOR_UNIQUE_ARGMIN: &str = r#"
structure Toggle {
    param a : Bool = auto
    param b : Bool = auto
    constraint a or b
    constraint not (a and b)
    minimize (if a then 1.0 else 0.0)
}
"#;

/// Strict `a` declared before free `b`, constraint `a or b`. The leading
/// models, `(a=T, b=T)` and `(a=T, b=F)`, agree on `a`; `(a=F, b=T)` does not.
const STRICT_BEFORE_FREE: &str = r#"
structure Toggle {
    param a : Bool = auto
    param b : Bool = auto(free)
    constraint a or b
}
"#;

/// Repo-relative path of the M-WASTE fixture, read from disk so the verify
/// planner derives the coupling.
const MWASTE_COUPLED_BOOL_PATH: &str = "tests/prd-gate/fixtures/mwaste_coupled_bool.ri";

fn toggle(member: &str) -> ValueCellId {
    ValueCellId::new("Toggle", member)
}

/// `Toggle.<member> = <value>`, rendered through the `Display` impls the
/// diagnostic uses.
fn named(member: &str, value: bool) -> String {
    format!("{} = {}", toggle(member), Value::Bool(value))
}

/// Cold `eval` through the production registry.
fn cold(src: &str, what: &str) -> EvalResult {
    production_registry_engine().eval(&compile_without_errors(src, what))
}

/// A fresh engine's first `eval_cached`, which solves on the warm per-template
/// arm through plain `solve()`.
fn warm(src: &str, what: &str) -> EvalResult {
    production_registry_engine()
        .eval_cached(&compile_without_errors(src, what), VersionId(1))
        .eval_result
}

fn errors(result: &EvalResult) -> Vec<&Diagnostic> {
    result
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

/// Every `ConstraintNonUnique`-coded diagnostic, matched by code.
fn non_unique(result: &EvalResult) -> Vec<&Diagnostic> {
    result
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(DiagnosticCode::ConstraintNonUnique))
        .collect()
}

#[track_caller]
fn exact_bool(result: &EvalResult, id: &ValueCellId, what: &str) -> bool {
    match result.values.get(id) {
        Some(Value::Bool(v)) => *v,
        other => panic!("{id} in the {what} eval must be an exact Bool; got {other:?}"),
    }
}

/// The sole `ConstraintNonUnique` diagnostic, required to be an Error.
#[track_caller]
fn sole_non_unique_error<'r>(result: &'r EvalResult, what: &str) -> &'r Diagnostic {
    let [d] = non_unique(result)[..] else {
        panic!(
            "{what}: expected exactly one ConstraintNonUnique diagnostic; got {:#?}",
            result.diagnostics
        );
    };
    assert_eq!(d.severity, Severity::Error, "{what}: {d:#?}");
    d
}

#[test]
fn strict_two_model_bools_error_naming_both_on_cold_and_warm_eval() {
    for (what, result) in [
        ("cold strict xor", cold(STRICT_XOR, "strict xor")),
        ("warm strict xor", warm(STRICT_XOR, "strict xor")),
    ] {
        let d = sole_non_unique_error(&result, what);
        for (member, value) in [("a", true), ("b", false), ("a", false), ("b", true)] {
            let pair = named(member, value);
            assert!(
                d.message.contains(&pair),
                "{what}: the Error must name both solutions; `{pair}` is missing from {:?}",
                d.message,
            );
        }
        for member in ["a", "b"] {
            assert_eq!(
                result.values.get(&toggle(member)),
                Some(&Value::Undef),
                "{what}: Toggle.{member} must stay unresolved, not silently the first solution",
            );
        }
    }
}

/// Only strict `a` is the culprit: free `b` varying is what `auto(free)`
/// declares, so the Error names `a` alone. `Toggle.b`'s value and the undef
/// cause are not asserted (#6901).
#[test]
fn strict_auto_beside_a_varying_free_auto_errors_naming_only_it_on_cold_and_warm_eval() {
    for (what, result) in [
        (
            "cold strict before free",
            cold(STRICT_BEFORE_FREE, "strict before free"),
        ),
        (
            "warm strict before free",
            warm(STRICT_BEFORE_FREE, "strict before free"),
        ),
    ] {
        let d = sole_non_unique_error(&result, what);
        for value in [true, false] {
            let pair = named("a", value);
            assert!(
                d.message.contains(&pair),
                "{what}: `{pair}` is missing from {:?}",
                d.message,
            );
        }
        assert!(
            !d.message.contains("Toggle.b"),
            "{what}: the free auto is not the culprit and must not be named: {:?}",
            d.message,
        );
        assert_eq!(
            result.values.get(&toggle("a")),
            Some(&Value::Undef),
            "{what}: Toggle.a must stay unresolved, not silently the first solution",
        );
    }
}

#[test]
fn free_twin_resolves_with_no_error() {
    for (what, result) in [
        ("cold free xor", cold(FREE_XOR, "free xor")),
        ("warm free xor", warm(FREE_XOR, "free xor")),
    ] {
        assert!(errors(&result).is_empty(), "{what}: {:#?}", errors(&result));
        assert!(
            non_unique(&result).is_empty(),
            "{what}: {:#?}",
            non_unique(&result)
        );
        let a = exact_bool(&result, &toggle("a"), what);
        let b = exact_bool(&result, &toggle("b"), what);
        assert!(
            a != b,
            "{what}: exactly one of a, b must hold; got a={a}, b={b}"
        );
    }
}

#[test]
fn strict_one_model_bools_resolve_with_no_error() {
    for (what, result) in [
        (
            "cold strict one model",
            cold(STRICT_ONE_MODEL, "strict one model"),
        ),
        (
            "warm strict one model",
            warm(STRICT_ONE_MODEL, "strict one model"),
        ),
    ] {
        assert!(errors(&result).is_empty(), "{what}: {:#?}", errors(&result));
        assert!(
            exact_bool(&result, &toggle("a"), what),
            "{what}: a must be true"
        );
        assert!(
            !exact_bool(&result, &toggle("b"), what),
            "{what}: b must be false"
        );
    }
}

/// The objective gate. Cold `eval` ranks, and the unique argmin satisfies the
/// strict declaration. Warm `eval_cached` calls plain `solve()`, which does not
/// rank; WHICH model it returns is the cold/warm divergence #8026 and #6699
/// own and is not pinned here, only that it raises no non-uniqueness Error.
#[test]
fn strict_bools_under_an_objective_with_a_unique_argmin_raise_no_error_cold_or_warm() {
    let what = "cold strict xor under an objective";
    let result = cold(STRICT_XOR_UNIQUE_ARGMIN, what);
    assert!(errors(&result).is_empty(), "{what}: {:#?}", errors(&result));
    assert!(
        !exact_bool(&result, &toggle("a"), what),
        "{what}: the argmin has a = false"
    );
    assert!(
        exact_bool(&result, &toggle("b"), what),
        "{what}: the argmin has b = true"
    );

    let what = "warm strict xor under an objective";
    let result = warm(STRICT_XOR_UNIQUE_ARGMIN, what);
    assert!(
        non_unique(&result).is_empty(),
        "{what}: {:#?}",
        non_unique(&result)
    );
    exact_bool(&result, &toggle("a"), what);
    exact_bool(&result, &toggle("b"), what);
}

/// `mwaste_coupled_bool.ri` stays free of the non-uniqueness Error on both
/// paths, by design. Its strict `wide` has two feasible values, but the model
/// declares an objective (`minimize volume(body)`) that CP-SAT cannot score. A
/// declared but unscorable objective establishes no argmin set, so P3 §3.4's
/// `Exhaustive, n > 1` Error row does not apply; the true argmin is unique
/// (`wide = false`), and "add a constraint" would be a false diagnosis. See
/// the #6554 note on the fixture's row in
/// docs/prds/v0_6/material-waste-cost-minimisation.md §2.3.
///
/// The silent first-model pick is MWASTE α #8487's B2, which is expected to
/// turn `wide` undef with its own coded warning; α then replaces only the
/// exact-Bool assertion below.
#[test]
fn mwaste_coupled_bool_raises_no_non_uniqueness_error_on_cold_or_warm_eval() {
    let path = workspace_root().join(MWASTE_COUPLED_BOOL_PATH);
    let src = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "the M-WASTE fixture must be readable at {} ({e}). It is read from \
             disk on purpose; keep `MWASTE_COUPLED_BOOL_PATH` a full \
             `tests/prd-gate/fixtures/<name>.ri` path so the verify planner \
             derives the coupling — do not inline a copy.",
            path.display()
        )
    });
    let wide = ValueCellId::new("CoupledBool", "wide");

    for (what, result) in [
        (
            "cold mwaste_coupled_bool",
            cold(&src, "mwaste_coupled_bool"),
        ),
        (
            "warm mwaste_coupled_bool",
            warm(&src, "mwaste_coupled_bool"),
        ),
    ] {
        assert!(
            non_unique(&result).is_empty(),
            "{what}: {:#?}",
            non_unique(&result)
        );
        exact_bool(&result, &wide, what);
    }
}
