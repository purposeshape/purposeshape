use std::collections::HashSet;

use reify_core::diagnostics::{DiagnosticCode, SourceSpan};
use reify_core::identity::ValueCellId;

use super::*;
use crate::solve_failure::{NoProgressReason, SolveFailure};

// ── ResultRef tests (step-1) ─────────────────────────────────────────────

#[test]
fn test_result_ref_none() {
    let r = ResultRef::none();
    assert!(!r.has_hash());
    assert_eq!(r.content_hash(), None);
}

#[test]
fn test_result_ref_of_hash() {
    let hash = ContentHash::of(b"x");
    let r = ResultRef::of_hash(hash);
    assert!(r.has_hash());
    assert_eq!(r.content_hash(), Some(hash));
}

#[test]
fn test_result_ref_clone_eq_debug() {
    let hash = ContentHash::of(b"y");
    let r = ResultRef::of_hash(hash);
    let r2 = r.clone();
    assert_eq!(r, r2);
    // Debug output must include the type name and the inner hash content.
    let debug_str = format!("{:?}", r);
    assert!(debug_str.contains("ResultRef"));
    assert!(debug_str.contains(&format!("{:?}", hash)));
}

// ── ErrorRef tests (step-3) ──────────────────────────────────────────────

#[test]
fn test_error_ref_new() {
    let err = ErrorRef::new("oops");
    assert_eq!(err.message(), "oops");
}

#[test]
fn test_error_ref_from_eval_error() {
    let e = EvalError("boom".to_string());
    let via_from: ErrorRef = e.clone().into();
    assert_eq!(via_from.message(), "boom");
    // From and Into agree
    assert_eq!(ErrorRef::from(e), via_from);
}

#[test]
fn test_error_ref_display_clone_eq() {
    let err = ErrorRef::new("boom");
    assert_eq!(format!("{}", err), "boom");
    let err2 = err.clone();
    assert_eq!(err, err2);
    // Debug output must include the message content
    assert!(format!("{:?}", err).contains("boom"));
}

// ── ErrorRef diagnostic code tests (task #2330 step-1) ──────────────────
//
// Pin the optional `code` field on `ErrorRef`: builders, accessors, and
// backward-compatible defaults. See arch §9.2 lines 880-890.

#[test]
fn test_error_ref_new_has_no_code_by_default() {
    let err = ErrorRef::new("msg");
    assert_eq!(err.code(), None);
    // The message accessor is unaffected.
    assert_eq!(err.message(), "msg");
}

#[test]
fn test_error_ref_with_code_sets_code() {
    use reify_core::diagnostics::DiagnosticCode;
    let err = ErrorRef::new("msg").with_code(DiagnosticCode::ConstraintViolated);
    assert_eq!(err.code(), Some(DiagnosticCode::ConstraintViolated));
    // The message accessor is unaffected by the builder.
    assert_eq!(err.message(), "msg");
}

#[test]
fn test_error_ref_from_eval_error_defaults_code_to_none() {
    let e = EvalError("boom".to_string());
    let err: ErrorRef = e.into();
    assert_eq!(err.code(), None);
    assert_eq!(err.message(), "boom");
}

#[test]
fn test_error_ref_with_code_preserves_clone_eq() {
    use reify_core::diagnostics::DiagnosticCode;
    let err = ErrorRef::new("boom").with_code(DiagnosticCode::ConstraintViolated);
    let err2 = err.clone();
    assert_eq!(err, err2);
    // Two ErrorRefs with the same message but different codes must NOT compare equal.
    let plain = ErrorRef::new("boom");
    assert_ne!(err, plain);
}

#[test]
fn test_eval_error_display() {
    let err = EvalError("division by zero".to_string());
    assert_eq!(format!("{}", err), "division by zero");
    assert_eq!(err.0, "division by zero");

    // Verify Clone and PartialEq
    let err2 = err.clone();
    assert_eq!(err, err2);
}

#[test]
fn satisfaction_content_hash_deterministic() {
    // Same variant produces same hash on repeated calls
    let h1 = Satisfaction::Satisfied.content_hash();
    let h2 = Satisfaction::Satisfied.content_hash();
    assert_eq!(h1, h2);

    let h3 = Satisfaction::Violated.content_hash();
    let h4 = Satisfaction::Violated.content_hash();
    assert_eq!(h3, h4);

    let h5 = Satisfaction::Indeterminate.content_hash();
    let h6 = Satisfaction::Indeterminate.content_hash();
    assert_eq!(h5, h6);
}

#[test]
fn satisfaction_content_hash_distinct_variants() {
    let satisfied = Satisfaction::Satisfied.content_hash();
    let violated = Satisfaction::Violated.content_hash();
    let indeterminate = Satisfaction::Indeterminate.content_hash();

    assert_ne!(satisfied, violated);
    assert_ne!(satisfied, indeterminate);
    assert_ne!(violated, indeterminate);
}

#[test]
fn determinacy_state_auto_exists_and_is_distinct() {
    // Auto variant should exist and be distinct from other variants
    let auto = DeterminacyState::Auto;
    let determined = DeterminacyState::Determined;
    let undetermined = DeterminacyState::Undetermined;
    let provisional = DeterminacyState::Provisional;

    assert_ne!(auto, determined);
    assert_ne!(auto, undetermined);
    assert_ne!(auto, provisional);
}

#[test]
fn determinacy_state_auto_is_copy_clone_eq_hash() {
    let auto = DeterminacyState::Auto;
    let auto2 = auto; // Copy
    assert_eq!(auto, auto2); // PartialEq + Eq

    #[allow(clippy::clone_on_copy)]
    let auto3 = auto.clone(); // Clone
    assert_eq!(auto, auto3);

    // Hash: usable as HashMap key
    use std::collections::HashMap;
    let mut map = HashMap::new();
    map.insert(auto, "auto");
    assert_eq!(map.get(&DeterminacyState::Auto), Some(&"auto"));
}

#[test]
fn determinacy_state_auto_discriminant_is_3() {
    // Determined=0, Undetermined=1, Provisional=2, Auto=3
    assert_eq!(DeterminacyState::Determined as u8, 0);
    assert_eq!(DeterminacyState::Undetermined as u8, 1);
    assert_eq!(DeterminacyState::Provisional as u8, 2);
    assert_eq!(DeterminacyState::Auto as u8, 3);
}

#[test]
fn test_freshness_final() {
    let f = Freshness::Final;
    let f2 = f.clone();
    assert_eq!(f, f2);
    assert_eq!(format!("{:?}", f), "Final");
}

#[test]
fn test_freshness_intermediate() {
    let f = Freshness::Intermediate { generation: 42 };
    let f2 = f.clone();
    assert_eq!(f, f2);
    match &f {
        Freshness::Intermediate { generation } => assert_eq!(*generation, 42),
        _ => panic!("expected Intermediate"),
    }
}

#[test]
fn test_freshness_pending_none() {
    let f = Freshness::Pending {
        last_substantive: ResultRef::none(),
    };
    let f2 = f.clone();
    assert_eq!(f, f2);
    match &f {
        Freshness::Pending { last_substantive } => assert!(!last_substantive.has_hash()),
        _ => panic!("expected Pending"),
    }
}

#[test]
fn test_freshness_pending_some() {
    let hash = ContentHash::of(b"test");
    let f = Freshness::Pending {
        last_substantive: ResultRef::of_hash(hash),
    };
    let f2 = f.clone();
    assert_eq!(f, f2);
    match &f {
        Freshness::Pending { last_substantive } => {
            assert_eq!(last_substantive.content_hash(), Some(hash))
        }
        _ => panic!("expected Pending"),
    }
}

#[test]
fn test_freshness_failed() {
    let f = Freshness::Failed {
        error: ErrorRef::new("type mismatch"),
    };
    let f2 = f.clone();
    assert_eq!(f, f2);
    match &f {
        Freshness::Failed { error } => assert_eq!(error.message(), "type mismatch"),
        _ => panic!("expected Failed"),
    }
}

// --- Freshness::default() tests (task #2326) ---

#[test]
fn freshness_default_is_final() {
    // The canonical fallback for cache reads on absent entries must be Final.
    // This pins the type-level default so CacheStore::freshness() (task #2326)
    // can delegate to Freshness::default() rather than hard-coding Freshness::Final.
    assert_eq!(Freshness::default(), Freshness::Final);
}

// --- Freshness::is_final tests (task #2356) ---

#[test]
fn freshness_is_final_returns_true_only_for_final() {
    // is_final() must return true ONLY for Freshness::Final.
    assert!(Freshness::Final.is_final(), "Final.is_final() must be true");
    assert!(
        !Freshness::Intermediate { generation: 1 }.is_final(),
        "Intermediate.is_final() must be false"
    );
    assert!(
        !Freshness::Pending {
            last_substantive: ResultRef::none()
        }
        .is_final(),
        "Pending.is_final() must be false"
    );
    assert!(
        !Freshness::Failed {
            error: ErrorRef::new("e")
        }
        .is_final(),
        "Failed.is_final() must be false"
    );
}

// ── UndefCause unit tests (task 4321 / undef-self-describing α) ──────────────
//
// Tests Eq / Hash / Clone / Debug runtime behaviour on `UndefCause`.

fn span(start: u32, end: u32) -> SourceSpan {
    SourceSpan::new(start, end)
}

fn cell(entity: &str, member: &str) -> ValueCellId {
    ValueCellId::new(entity, member)
}

// ── Construct all 5 variants and assert inter-variant inequality ──────────

#[test]
fn distinct_variant_kinds_are_unequal() {
    let unbound = UndefCause::Unbound {
        param: cell("S", "a"),
        span: span(0, 5),
    };
    let awaiting = UndefCause::AwaitingSolve {
        param: cell("S", "k"),
    };
    let failed = UndefCause::SolveFailed(SolveFailure::Infeasible);
    let contract = UndefCause::OpContractFailed {
        code: DiagnosticCode::ConstraintViolated,
        span: span(10, 20),
    };
    let user = UndefCause::UserUndef {
        span: span(30, 35),
    };

    // Every pair of distinct variants must be unequal.
    assert_ne!(unbound, awaiting);
    assert_ne!(unbound, failed);
    assert_ne!(unbound, contract);
    assert_ne!(unbound, user);
    assert_ne!(awaiting, failed);
    assert_ne!(awaiting, contract);
    assert_ne!(awaiting, user);
    assert_ne!(failed, contract);
    assert_ne!(failed, user);
    assert_ne!(contract, user);

    // Debug round-trip: every variant produces a non-empty string.
    for v in [&unbound, &awaiting, &failed, &contract, &user] {
        assert!(!format!("{v:?}").is_empty());
    }
}

// ── Eq / Hash: dedup-by-(kind,cell) contract that β depends on (PRD Q4) ──

#[test]
fn same_unbound_same_span_equal_and_hash_dedup() {
    let a = UndefCause::Unbound { param: cell("S", "x"), span: span(0, 3) };
    let b = UndefCause::Unbound { param: cell("S", "x"), span: span(0, 3) };
    assert_eq!(a, b);
    // Both inserted into a HashSet → len == 1.
    let mut set = HashSet::new();
    set.insert(a);
    set.insert(b);
    assert_eq!(set.len(), 1, "two identical Unbound entries must dedup to 1");
}

#[test]
fn different_param_unbound_not_equal() {
    let a = UndefCause::Unbound { param: cell("S", "x"), span: span(0, 3) };
    let b = UndefCause::Unbound { param: cell("S", "y"), span: span(0, 3) };
    assert_ne!(a, b);
    let mut set = HashSet::new();
    set.insert(a);
    set.insert(b);
    assert_eq!(set.len(), 2, "Unbound with different params must be distinct");
}

#[test]
fn unbound_vs_user_undef_not_equal() {
    let a = UndefCause::Unbound { param: cell("S", "x"), span: span(0, 3) };
    let b = UndefCause::UserUndef { span: span(0, 3) };
    assert_ne!(a, b);
}

// ── Clone + Debug round-trip ──────────────────────────────────────────────

#[test]
fn clone_and_debug_work() {
    let orig = UndefCause::SolveFailed(SolveFailure::NoProgress(NoProgressReason::NoBestParam));
    let cloned = orig.clone();
    assert_eq!(orig, cloned);
    // Debug must produce a non-empty string without panicking.
    let debug_str = format!("{:?}", cloned);
    assert!(!debug_str.is_empty());
}
