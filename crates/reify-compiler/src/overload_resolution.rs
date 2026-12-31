//! Selection of the user-defined function a call resolves to among its same-name overloads.

use reify_core::Type;
// The overload ladder's per-slot predicates live in `reify-core` (#5689); see
// `reify_core::overload`'s module doc for the normative tier contract. This is
// the only resolver: evaluation looks up the callee recorded in the call node
// exactly and never re-resolves an overload (PRD cross-module-lexical-scoping
// C-I8).
use reify_core::overload::{
    slot_matches_exact_tier, slot_matches_head_tier, slot_matches_wildcard_tier,
};
use reify_ir::{CompiledExpr, CompiledFunction};

/// Result of attempting to resolve a function call against user-defined functions.
pub(crate) enum OverloadResolution<'a> {
    /// Exactly one user-defined function matches by name, arity, and exact param types.
    Resolved(&'a CompiledFunction),
    /// No user-defined function has this name at all — fall through to stdlib.
    NoUserFunctions,
    /// User-defined functions with this name exist, but none match the given arg types.
    /// Carries all same-name candidates for error reporting.
    NoMatch(Vec<&'a CompiledFunction>),
    /// Multiple user-defined functions match — ambiguous call.
    /// Carries all matching candidates for error reporting.
    Ambiguous(Vec<&'a CompiledFunction>),
}

/// Resolve a function call against the list of compiled user functions.
///
/// Uses **exact** type matching for concrete params; trait-object-carrying params
/// (`type_carries_trait_object`) act as resolution wildcards and match any arg
/// type.  Int→Real widening is NOT applied during overload resolution so that
/// `f(Int)` and `f(Real)` are treated as distinct overloads.
///
/// When both a concrete and a trait-object overload would match (the wildcard
/// relaxation makes the trait param accept a concrete arg), exact-tier matches
/// (every slot passes `slot_matches_exact_tier`) win: the wildcard matches are
/// discarded before Resolved/Ambiguous classification so a concrete arg
/// resolves to its concrete overload rather than being reported as ambiguous.
pub(crate) fn resolve_function_overload<'a>(
    name: &str,
    arg_types: &[Type],
    functions: &'a [CompiledFunction],
) -> OverloadResolution<'a> {
    // All user functions with the given name (for error reporting).
    let named: Vec<&CompiledFunction> = functions.iter().filter(|f| f.name == name).collect();

    if named.is_empty() {
        return OverloadResolution::NoUserFunctions;
    }

    // Among named functions, filter by arity and param-type compatibility.
    // Trait-carrying params are resolution wildcards; concrete params keep
    // exact equality.  This mirrors the structure-instantiation path where
    // named-arg binding is not type-gated and conformance is validated
    // separately (see task-4081 design decision §1).
    let matches: Vec<&CompiledFunction> = named
        .iter()
        .copied()
        .filter(|f| {
            // Tier 3 (WILDCARD) — the broadest tier. Disjuncts, their
            // `is_generic` gating (INV-6) and the D4 / task-4232 γ
            // type-param-ARG rule are documented once, at
            // `reify_core::overload::slot_matches_wildcard_tier`.
            let is_generic = !f.type_params.is_empty();
            f.params.len() == arg_types.len()
                && f.params
                    .iter()
                    .zip(arg_types.iter())
                    .all(|((_, param_ty), arg_ty)| {
                        slot_matches_wildcard_tier(param_ty, arg_ty, is_generic)
                    })
        })
        .collect();

    // Tie-break: prefer candidates that match ALL params by *exact* equality
    // (tier 1, `slot_matches_exact_tier`: an R1 placeholder slot is an
    // unknown, no other relaxation) over trait-carrying wildcard matches. Without
    // this, a function with both a trait-object overload and a concrete
    // overload — e.g. `couple(DrivingJoint)` + `couple(Real)` — would treat a
    // concrete arg like `couple(2.0)` as matching BOTH (the trait param acts as
    // a wildcard), yielding a spurious `Ambiguous` on previously-valid code.
    // When at least one exact match exists, the wildcard matches are discarded
    // before classification. (task-4081 overload-resolution regression fix.)
    let exact_matches: Vec<&CompiledFunction> = matches
        .iter()
        .copied()
        .filter(|f| {
            let is_generic = !f.type_params.is_empty();
            f.params
                .iter()
                .zip(arg_types.iter())
                .all(|((_, param_ty), arg_ty)| {
                    slot_matches_exact_tier(param_ty, arg_ty, is_generic)
                })
        })
        .collect();

    // Second tie-break tier (D-head-exact, result-fallback Layer-B task B2):
    // when no exact match exists, prefer candidates whose type-param-carrying
    // params are STRUCTURALLY compatible with their arg over the full wildcard
    // relaxation used by `matches`. What that means per slot is
    // `reify_core::overload::slot_matches_head_tier`'s remit; what stays here
    // is the POLICY: `head_matches` FILTERS `matches` (⊆ matches by
    // construction), so it can only NARROW a would-be ambiguity, never
    // introduce a spurious match. Single-candidate resolution and the
    // deliberate select-then-conflict behavior (a constructor-headed generic
    // param over-selecting a mismatched-head arg so the call site can emit
    // `E_FN_TYPE_ARG_CONFLICT`) are preserved because an empty `head_matches`
    // falls through to `matches` below.
    let head_matches: Vec<&CompiledFunction> = matches
        .iter()
        .copied()
        .filter(|f| {
            // Tier 2 (HEAD). Applied here as a FILTER over `matches` (tier 3),
            // which is the caller contract — tier 2 is NOT a subset of tier 3,
            // so a standalone pass would WIDEN resolution. Disjuncts, the
            // dim-param carve-out and the bare-vs-headed-`TypeParam`-arg rule
            // are documented once, at
            // `reify_core::overload::slot_matches_head_tier`.
            let is_generic = !f.type_params.is_empty();
            f.params
                .iter()
                .zip(arg_types.iter())
                .all(|((_, param_ty), arg_ty)| slot_matches_head_tier(param_ty, arg_ty, is_generic))
        })
        .collect();

    let resolved = if !exact_matches.is_empty() {
        exact_matches
    } else if !head_matches.is_empty() {
        head_matches
    } else {
        matches
    };

    match resolved.len() {
        1 => OverloadResolution::Resolved(resolved[0]),
        0 => OverloadResolution::NoMatch(named),
        _ => OverloadResolution::Ambiguous(resolved),
    }
}

/// Format a function signature for error messages: `name(T1, T2) -> Ret`, each
/// type as `spell` writes it.
fn format_fn_signature(f: &CompiledFunction, spell: fn(&Type) -> String) -> String {
    let params: Vec<String> = f.params.iter().map(|(_, ty)| spell(ty)).collect();
    format!(
        "{}({}) -> {}",
        f.name,
        params.join(", "),
        spell(&f.return_type)
    )
}

/// A call of `name` with arguments of `arg_types`, and its `candidates`'
/// signatures, as one diagnostic shows them. Two of the types may be two
/// modules' same-named enums, so all of them are spelled together
/// ([`Type::spelling_among`]).
fn format_call_and_signatures(
    name: &str,
    arg_types: &[Type],
    candidates: &[&CompiledFunction],
) -> (String, String) {
    let signature_types = candidates.iter().flat_map(|f| {
        let params = f.params.iter().map(|(_, ty)| ty);
        params.chain(std::iter::once(&f.return_type))
    });
    let named: Vec<&Type> = arg_types.iter().chain(signature_types).collect();
    let spell = Type::spelling_among(&named);
    let args: Vec<String> = arg_types.iter().map(spell).collect();
    let signatures: Vec<String> = candidates
        .iter()
        .map(|f| format_fn_signature(f, spell))
        .collect();
    (
        format!("{name}({})", args.join(", ")),
        signatures.join(", "),
    )
}

/// The message of the Error for a call of `name` with arguments of `arg_types`
/// that none of `candidates` takes.
pub(crate) fn no_matching_overload_message(
    name: &str,
    arg_types: &[Type],
    candidates: &[&CompiledFunction],
) -> String {
    let (call, signatures) = format_call_and_signatures(name, arg_types, candidates);
    format!("no matching overload for {call}, candidates: {signatures}")
}

/// The message of the Error for a call of `name` with arguments of `arg_types`
/// that every one of `candidates` takes; `kind` is `function` or `static-fn`.
pub(crate) fn ambiguous_call_message(
    kind: &str,
    name: &str,
    arg_types: &[Type],
    candidates: &[&CompiledFunction],
) -> String {
    let (call, signatures) = format_call_and_signatures(name, arg_types, candidates);
    format!(
        "ambiguous {kind} call: {} candidates match {call}: {signatures}",
        candidates.len()
    )
}

/// Whether `cand` could take `arg_types` by padding its trailing params: it
/// has strictly more params than args, and every provided arg matches its
/// param under the tier-3 wildcard gate that `resolve_function_overload`
/// applies — literally the same function (#5689), so the two cannot drift.
/// Says nothing about whether the trailing defaults exist.
///
/// The ONE "would pad" predicate, shared by [`try_default_padding`] and
/// `expr.rs`'s `pending_default_error` (task 5494).
pub(crate) fn provided_prefix_admits_padding(cand: &CompiledFunction, arg_types: &[Type]) -> bool {
    let provided = arg_types.len();
    if cand.params.len() <= provided {
        return false;
    }
    let is_generic = !cand.type_params.is_empty();
    cand.params[..provided]
        .iter()
        .zip(arg_types)
        .all(|((_, param_ty), arg_ty)| slot_matches_wildcard_tier(param_ty, arg_ty, is_generic))
}

/// Attempt to satisfy a `NoMatch` call via default-padding.
///
/// Searches `named` for the UNIQUE same-name candidate where:
/// - the candidate has more params than `provided` args,
/// - the provided prefix `arg_types[..provided]` matches `cand.params[..provided]`
///   using the same trait/type-param wildcard predicate as
///   `resolve_function_overload` (see below), and
/// - every trailing `cand.param_defaults[provided..]` is `Some`.
///
/// **Prefix predicate:** [`reify_core::overload::slot_matches_wildcard_tier`],
/// the tier-3 gate — the SAME function `resolve_function_overload` applies, not
/// a restatement of it (#5689). Its disjuncts, their `is_generic` gating
/// (INV-6) and the D4 / task-4232 γ type-param-ARG rule are documented there.
/// A trait-object param is a wildcard here for the same reason it is there: the
/// concrete arg type's trait conformance is validated downstream by
/// `phase_fn_arg_conformance`, not at resolution time.
///
/// This alignment is intentional: a call padded with defaults is compiled as a
/// normal `UserFunctionCall` whose trait-arg conformance is checked by
/// `phase_fn_arg_conformance`. Using stricter prefix semantics here than in the
/// overload resolver created a gap where `options` defaults on solver functions
/// were unreachable for any call involving trait-typed leading params (e.g. a
/// `ConstitutiveLaw`/`ElasticMaterial` material arg or a `List<Load>` loads
/// arg). (task-4544.)
///
/// `provided` is `arg_types.len()` — callers no longer pass `compiled_args`
/// because only its length was used and `arg_types` is always length-aligned
/// to `compiled_args` by construction (task-3702).
///
/// If exactly one such candidate exists, returns it together with the cloned default
/// `CompiledExpr`s for the trailing params. When multiple candidates are satisfiable,
/// uses specificity scoring to break the tie: counts the provided-prefix params where
/// `slot_matches_exact_tier(param_ty, arg_ty, is_generic)` (tier 1, the same
/// predicate as `resolve_function_overload`'s exact-match tie-break) and selects the candidate
/// with the strictly-greatest count; on an equal-count tie returns `None` (genuine
/// ambiguity → caller's NoMatch, preserving today's ambiguity-as-NoMatch UX).
/// Returns `None` when zero candidates are satisfiable (caller falls through to the
/// existing NoMatch error). (task-4788 / esc-4757-65.)
///
/// **Invariant:** every candidate in `named` that passes
/// [`provided_prefix_admits_padding`] must satisfy
/// `param_defaults.len() == params.len()` (task-3702 strict alignment now
/// enforced by `debug_assert!`). Violations are programming errors, not
/// recoverable call-site conditions.
pub(crate) fn try_default_padding<'a>(
    named: &[&'a CompiledFunction],
    arg_types: &[Type],
) -> Option<(&'a CompiledFunction, Vec<CompiledExpr>)> {
    let provided = arg_types.len();
    let mut satisfiable: Vec<(&CompiledFunction, Vec<CompiledExpr>)> = Vec::new();

    for &cand in named {
        if !provided_prefix_admits_padding(cand, arg_types) {
            continue;
        }
        // Strict invariant: param_defaults must be length-aligned to params.
        // Violations are bugs — surface them in debug builds. In release builds
        // the assert is compiled out, so we also `continue` on mismatch to
        // degrade gracefully instead of panicking on a future invariant-breaking
        // producer (task-3702 amendment-2).
        debug_assert!(
            cand.param_defaults.len() == cand.params.len(),
            "param_defaults.len() == params.len() invariant violated for candidate `{}` (task-3702): expected {}, got {}",
            cand.name,
            cand.params.len(),
            cand.param_defaults.len()
        );
        if cand.param_defaults.len() != cand.params.len() {
            continue;
        }
        // All trailing params must carry Some compiled default.
        let defaults: Option<Vec<CompiledExpr>> =
            cand.param_defaults[provided..].iter().cloned().collect();
        if let Some(defaults) = defaults {
            satisfiable.push((cand, defaults));
        }
    }

    match satisfiable.len() {
        1 => Some(satisfiable.into_iter().next().unwrap()),
        0 => None,
        _ => {
            // Multiple candidates pass the wildcard prefix — use specificity
            // scoring to break the tie.  Score each candidate by counting the
            // provided-prefix params where `slot_matches_exact_tier(param_ty,
            // arg_ty, is_generic)` holds (tier 1, the same predicate as
            // `resolve_function_overload`'s exact-match tie-break, NOT the
            // wildcard-relaxed satisfiability predicate).  Select the candidate with the strictly-greatest
            // count; on an equal-count tie (including the degenerate
            // all-wildcard score-0 case) return None and let the caller fall
            // through to its generic NoMatch error.
            //
            // This is a strict generalization of the old binary "filter to the
            // all-exact subset": a fully-exact candidate attains the maximum
            // possible count (== provided) and still wins, so no
            // currently-resolving call changes.  The change only newly-resolves
            // calls where one overload is strictly more specific than all
            // others (e.g. overload A scores 3 / overload B scores 4 — B wins
            // even though neither is all-exact).  On a genuine equal-count tie
            // we still surface "no matching overload" rather than a dedicated
            // Ambiguous diagnostic — the intentional UX trade-off preserved
            // from the original arm.  (task-4788 / esc-4757-65.)
            // Scores are precomputed in a single O(N·provided) pass so the
            // subsequent max/filter walk reads from the cache — no double
            // computation of the inner loop.
            let scored: Vec<(usize, (&CompiledFunction, Vec<CompiledExpr>))> = satisfiable
                .into_iter()
                .map(|(cand, defaults)| {
                    let is_generic = !cand.type_params.is_empty();
                    let score = cand.params[..provided]
                        .iter()
                        .zip(arg_types[..provided].iter())
                        .map(|((_, param_ty), arg_ty)| {
                            usize::from(slot_matches_exact_tier(param_ty, arg_ty, is_generic))
                        })
                        .sum::<usize>();
                    (score, (cand, defaults))
                })
                .collect();
            // scored is non-empty: this arm is only entered from the `_ =>` branch,
            // i.e. satisfiable.len() >= 2, so the unwrap_or(0) fallback is unreachable.
            let max_score = scored.iter().map(|(s, _)| *s).max().unwrap_or(0);
            let winners: Vec<_> = scored
                .into_iter()
                .filter(|(s, _)| *s == max_score)
                .map(|(_, entry)| entry)
                .collect();
            match winners.len() {
                1 => Some(winners.into_iter().next().unwrap()),
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests;
