//! Typing a `.member` read once its receiver is compiled: the MemberAccess arm
//! in expr.rs compiles the receiver and the index, then calls down into here.

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type, ValueCellId};
use reify_ir::datum_projection::DatumMember;
use reify_ir::{CompiledExpr, CompiledExprKind, ReflectiveQueryKind, Value};

use crate::datum_projection::{
    DatumProjectionResolution, datum_projection_result_type, datum_projection_unavailable_hint,
};
use crate::member_path;
use crate::poison::{make_poison_literal, make_poison_type, propagate_poison};
use crate::reserved_names::{COLLECTION_AGGREGATION_MEMBERS, WILDCARD_STRUCTURE_KIND};
use crate::scope::CompilationScope;
use crate::types::{TopologyTemplate, ValueCellKind, Visibility};

/// The **acceptance policy** for an external `obj.member` projection: is it safe
/// to LOWER this member name to a `Value::StructureInstance` field read?
///
/// Deliberately NOT the membership authority. That is
/// [`member_path::resolve_hop`] (task #5424, contract C1-iv), which scans the
/// full five-container union `value_cells ∪ guarded_groups[].members ∪
/// sub_components ∪ ports ∪ realizations`. This predicate is narrower on
/// purpose: it accepts `value_cells ∪ ports ∪ sub_components` only.
///
/// The two containers it omits are genuine members the resolver knows about,
/// but accepting them here would lower to a projection the runtime cannot
/// materialise — `StructureInstanceData.fields` excludes them, so the read
/// silently evaluates to `Value::Undef`, exactly the pre-existing class already
/// documented for ports/subs at the `member_known` note below. Trading today's
/// loud `StructureMemberNotFound` for a silent undef is what PRD decision D9
/// forbids, so the widening waits on the constructor/eval materialization half
/// (#5935). #5430 (η) converts this site to the resolver; it may not widen
/// acceptance before #5935 lands.
///
/// Used at both the purpose-subject concrete-subject validation path (task-2200)
/// and the SIR-α entity-scope StructureRef member-access path (task-3540 /
/// ds-sentinel L4, task #4649), so the two diagnostics stay in lockstep.
fn template_has_member(template: &TopologyTemplate, name: &str) -> bool {
    template.value_cells.iter().any(|vc| vc.id.member == name)
        || template.ports.iter().any(|p| p.name == name)
        || template.sub_components.iter().any(|sc| sc.name == name)
}

/// Returns `true` if `template` declares a port named `port_name` with a
/// nested `priv param` member named `member` (task #5171). Companion to
/// [`member_path::resolve_hop`]'s `PrivateMember` verdict, but keyed by the
/// port-qualified composite name `CompiledPort::members` cells actually carry
/// (`ValueCellId.member == "<port_name>.<member>"`, set in entity.rs's
/// port-member compilation), rather than a bare top-level member name.
///
/// A separate helper is needed because the two-level `<sub>.<port>.<member>`
/// access shape never reaches the resolver: the intermediate `<sub>.<port>`
/// access does not resolve to a `Type::StructureRef` (ports are absent from
/// `value_cells`), so the `Type::StructureRef` member-access block's priv gate
/// is never entered for the outer `.<member>`. The AST-pattern branch in
/// `compile_expr_guarded` (mirroring the cluster / keyed-sub branches) calls
/// this directly instead. Retiring that shape — and with it this helper — is
/// task η's (#5430), which routes the two-level matchers through
/// `member_path::resolve_member_path`.
///
/// The `kind == Param` guard mirrors the load-bearing guard on
/// `member_path::value_cell_visibility`: a port may also declare `let` members,
/// which default to `Visibility::Private` but are never externally accessible
/// by name.
pub(crate) fn port_member_is_priv(
    template: &TopologyTemplate,
    port_name: &str,
    member: &str,
) -> bool {
    template.ports.iter().any(|p| {
        // Short-circuit on the name check first so the `format!` allocation
        // below only happens for an actually-matching port, not on every
        // port scanned.
        p.name == port_name && {
            let composite = format!("{port_name}.{member}");
            p.members.iter().any(|vc| {
                vc.id.member == composite
                    && vc.kind == ValueCellKind::Param
                    && vc.visibility == Visibility::Private
            })
        }
    })
}

/// Resolve a `<sub>.<port>.<member>` receiver ident to the name of the structure
/// that declares `<port>`, for the priv port-member gate in `compile_member_access`.
///
/// Two receiver sources, checked in order:
///   1. A sub-component of the enclosing structure — `scope.sub_component_types`
///      (the external-access receiver task #5171 handled: `h.secret.main` where
///      `h` is a `sub`).
///   2. A function-body param / local bound to a `Type::StructureRef(name)` —
///      `scope.resolve(name)` (the fn-body receiver: `fn leak(m: PortHost) -> …
///      { m.secret.main }`). Fn-body params/lets are registered into `scope.names`
///      via `scope.register`, NOT `sub_component_types`, so the sub lookup misses
///      them; this fallback lets the gate fire for the fn-body receiver too.
///
/// Returns the structure name (owned) or `None`. The caller keeps the
/// `sub_name != "self"` / `!collection_sub_names` guards and the
/// `port_member_is_priv` fire condition, so adding this receiver source cannot
/// relax the gate or mis-claim cluster / keyed-sub accesses — it only widens
/// *which receiver idents* the already-name-specific gate considers.
pub(crate) fn receiver_structure_name(scope: &CompilationScope, sub_name: &str) -> Option<String> {
    if let Some(name) = scope.sub_component_types.get(sub_name) {
        return Some(name.clone());
    }
    if let Some((_, Type::StructureRef(name))) = scope.resolve(sub_name) {
        return Some(name.clone());
    }
    None
}

/// Emit the cross-sub geometry-access diagnostic via `make_poison_literal` (task-3397).
///
/// Used at all three sub-member-access sites (non-collection sub, bare collection
/// sub, indexed collection sub) when the missing member is found in
/// `scope.sub_realization_names` — i.e. it exists as a `RealizationDecl` on the
/// child template, but cross-sub geometry access is not yet supported in v0.1.
///
/// Centralising the wording here prevents drift across the three call sites and
/// makes the keyword "geometry"+"not yet supported in v0.1" grep-findable in one
/// place.  The anti-cascade contract is preserved: `make_poison_literal` returns
/// `Type::Error`, so downstream type-checks short-circuit and no cascade
/// diagnostics fire.
#[track_caller]
fn make_cross_sub_geometry_error(
    diagnostics: &mut Vec<Diagnostic>,
    member: &str,
    sub_name: &str,
    child_struct: &str,
    span: reify_core::SourceSpan,
) -> CompiledExpr {
    make_poison_literal(
        diagnostics,
        Diagnostic::error(format!(
            "cross-sub access to geometry-typed member '{}' on sub '{}' \
             is not yet supported in v0.1; compose geometry inside '{}' \
             or pass scalar parameters to its primitives",
            member, sub_name, child_struct
        ))
        .with_label(DiagnosticLabel::new(span, "cross-sub geometry access")),
    )
}

/// Check whether `member` is a geometry realization on the sub named `sub_name`,
/// and if so emit the cross-sub geometry diagnostic via `make_cross_sub_geometry_error`
/// (task-3397).
///
/// Returns `Some(poisoned_expr)` when the member is found in
/// `scope.sub_realization_names[sub_name]`, so the caller can `return` early with
/// `Type::Error` and skip the generic "unknown member" path.  Returns `None` when
/// the member is not a realization, allowing the caller to fall through to its
/// existing generic-error branch.
///
/// Used at the two **collection-sub** member-access sites (bare collection sub,
/// indexed collection sub).  Collection-sub cross-sub geometry remains deferred
/// in v0.1 because per-instance handles would require per-element realisation,
/// which is out of scope.  The **non-collection** sub site uses the sibling
/// helper [`try_resolve_cross_sub_geometry_value_ref`] instead, which produces a
/// working value-ref (task 3441) rather than a diagnostic.
///
/// # Invariant (task-3420)
///
/// `sub_realization_names[sub_name].is_some()` implies
/// `sub_component_types.contains_key(sub_name)`.  Both maps are populated
/// together in `entity.rs` (regular Sub pre-pass and match-arm Sub pre-pass)
/// inside the same `if let Some(child_tmpl) = find_template(...)` guard, with
/// `sub_component_types` written unconditionally before the template lookup.
/// The `sub_component_types.get(sub_name)` lookup below enforces this invariant
/// in **all** build modes (debug and release; task-3431) and names the offending
/// sub instance in the panic message (task-3439), so a future code path that
/// populates `sub_realization_names` without `sub_component_types` panics
/// loudly rather than silently producing a diagnostic that names the sub
/// instance instead of its child structure.
pub(crate) fn try_emit_cross_sub_geometry(
    scope: &CompilationScope<'_>,
    sub_name: &str,
    member: &str,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CompiledExpr> {
    if scope
        .sub_realization_names
        .get(sub_name)
        .is_some_and(|s| s.contains(member))
    {
        let child_struct = scope
            .sub_component_types
            .get(sub_name)
            .unwrap_or_else(|| panic!(
                "sub_realization_names ⊂ sub_component_types invariant (task-3420; release-enforced task-3431): \
                 sub '{}' has realization entries but no structure-name entry — check entity.rs Sub/match-arm pre-passes",
                sub_name
            ))
            .as_str();
        Some(make_cross_sub_geometry_error(
            diagnostics,
            member,
            sub_name,
            child_struct,
            span,
        ))
    } else {
        None
    }
}

/// **Non-collection** sub working path for cross-sub geometry access (task 3441).
///
/// When `<sub_name>` is a non-collection sub of the current entity AND `<member>`
/// is a geometry realisation on its child structure (per
/// `scope.sub_realization_names[sub_name].contains(member)`), this helper
/// produces a synthetic `CompiledExpr` of kind
/// `CompiledExprKind::CrossSubGeometryRef` (task 3508) whose entity stamp follows
/// the same `format!("{}.{}", entity_name, sub_name)` convention the
/// `MemberAccess` arm of expr.rs's `compile_expr_guarded_with_expected_inner`
/// uses for scalar cross-sub member access, with `Type::Geometry`.
///
/// Returns `None` when the member is neither a geometry realisation nor a
/// forward-declared member, allowing the caller to fall through to its existing
/// "unknown member" branch.
///
/// **No diagnostic emitted on success.**  After GHR-γ step-4 the
/// `CrossSubGeometryRef` falls through to the standard `ValueCellDecl` path in
/// entity.rs.  The eval side (engine_build.rs `seed_cross_sub_named_steps`)
/// stamps the scoped value cell (`ValueCellId("<parent>.<sub>", member)`) with a
/// `Value::GeometryHandle` derived from the child's realization handle.  The
/// eval-time arm in `reify_expr::eval_expr` dereferences the scoped cell
/// directly (GHR-γ step-8).
///
/// The collection-sub call sites continue to use [`try_emit_cross_sub_geometry`]
/// to emit the v0.1 diagnostic until per-instance handles are implemented.
///
/// # Forward-declared sub (scalar fallback, task 3806 step-10)
///
/// When the parent template is compiled before the child template (i.e., the sub's
/// `structure_name` was not yet in `compiled_templates` at the time the parent's
/// scope was built), `scope.sub_member_types` and `scope.sub_realization_names`
/// are both empty for that sub.
///
/// The two cases are handled differently to avoid a panic in eval:
///
/// * **Genuine geometry realization** (`sub_realization_names[sub].contains(member)`):
///   emit `CrossSubGeometryRef` — the bare-let drop site in entity.rs silently drops
///   it.  `CrossSubGeometryRef` must only appear at bare-let top-level (hence the
///   `unreachable!()` guard in `eval_expr`).
///
/// * **Forward-declared child, non-geometry member**: emit `ValueCellRef(scoped_id,
///   Type::Geometry)` instead.  `CrossSubGeometryRef` would panic in `eval_expr` when
///   it appears inside a constraint BinOp (not at bare-let top-level), so we use
///   `ValueCellRef` — which the solver evaluates by snapshot lookup, not by panicking.
///   The deferred post-pass (`phase_sub_override_autos`) pushes the scoped Auto
///   `ValueCellDecl` into the parent template once all entities are compiled, and
///   the M3 solver resolves it against the parent's constraints.
///
/// Note: `geometry_operand.rs::try_resolve_cross_sub_geom_ref` still uses the combined
/// `sub_member_is_cross_sub_geometry_or_forward_declared` predicate for GeomRef::Sub
/// resolution; only the value-ref path (this function) distinguishes the two cases.
pub(crate) fn try_resolve_cross_sub_geometry_value_ref(
    scope: &CompilationScope<'_>,
    sub_name: &str,
    member: &str,
) -> Option<CompiledExpr> {
    // Split the two reasons a member might be absent from sub_member_types:
    //   1. Genuine geometry realization — sub_realization_names contains the member.
    //   2. Forward-declared child — sub_component_types has the sub but
    //      sub_member_types does not (child not yet compiled).
    let has_realization = scope
        .sub_realization_names
        .get(sub_name)
        .is_some_and(|s| s.contains(member));
    let is_forward_declared = scope.sub_component_types.contains_key(sub_name)
        && !scope.sub_member_types.contains_key(sub_name);

    if !has_realization && !is_forward_declared {
        return None;
    }

    let scoped_entity = format!("{}.{}", scope.entity_name, sub_name);
    let scoped_id = ValueCellId::new(&scoped_entity, member);

    if has_realization {
        // Genuine geometry member: emit the typed CrossSubGeometryRef discriminator
        // so the bare-let drop site in entity.rs can recognise and silently drop it
        // (V0.1 no-op with a warning).  Safe only at bare-let top-level; the
        // `unreachable!()` in eval_expr guards this invariant.
        Some(CompiledExpr::cross_sub_geometry_ref(scoped_id, Type::Geometry))
    } else {
        // Forward-declared child (is_forward_declared, !has_realization):
        // emit ValueCellRef so constraint expressions can be evaluated by the
        // solver without panicking.  The static type is `Type::Error` — the child
        // is not yet compiled, so the member's true type is genuinely unknown here.
        //
        // `Type::Error` (rather than the former `Type::Geometry` placeholder) is
        // load-bearing for the type-hygiene comparison guard (task 4490): it
        // propagates through arithmetic via `infer_binop_type`'s anti-cascade
        // (`2 * Error → Error`) and is skipped by the guard's gradualism.  The old
        // `Type::Geometry` placeholder instead yielded `Int` under `*`, so a
        // forward-declared dimensional constraint like `2 * self.b.bore == 20mm`
        // typed as `Int == Scalar[m]` and the guard false-positived.
        //
        // Eval is unaffected: the DimensionalSolver evaluates constraint operands
        // numerically via `reify_expr::eval_expr(...).as_f64()` and never inspects
        // an operand's static `Type`, so it produces identical residuals regardless
        // of declaration order.  Regression guard:
        // `reify_eval/tests/auto_sub_override_resolution.rs`
        //   `sub_override_auto_forward_declared_dimensional_constraint_type_agnostic`
        // (task 4123 step-1; placeholder type changed Geometry→Error for task 4490).
        Some(CompiledExpr::value_ref(scoped_id, Type::Error))
    }
}

/// Resolve `<scope>.<cluster>.<inner>` against a per-arm member-type map for a
/// match-arm decl group (task 2373).
///
/// Shared by the `self.<cluster>.<inner>` and `<sub>.<cluster>.<inner>`
/// branches in the `MemberAccess` arm of `compile_expr_guarded`. The two
/// call sites differ only in:
///
/// * `scoped_entity` — the entity stamp for the synthetic `ValueCellId`
///   (`scope.entity_name` for the inner case, `<entity>.<sub>` for the
///   external case),
/// * `sub_qualifier` — diagnostic preamble fragment (`None` ⇒ "match-arm
///   types"; `Some("bolt")` ⇒ "match-arm types of sub 'bolt'"),
///
/// while the per-arm lookup, missing-arm filter, divergent-types branch,
/// and synthetic stamp construction are identical. Extracting them here
/// avoids the ~70 lines of duplication called out in the post-impl review.
///
/// Returns a poison literal (`Type::Error`) on missing-arm or divergent-type
/// diagnostics so downstream expressions don't cascade.
///
/// # Empty `per_arm` invariant (review-cycle-1, blocking-fix; task 2373 step-22)
///
/// Empty `per_arm` is a producer-side bug. This guard is the single source of
/// truth for the empty-per_arm "match-arm cluster has no resolvable arm
/// structures" diagnostic for **both** call sites:
///
/// * `self.<cluster>.<inner>` (inner call site, in the `MemberAccess` arm of
///   expr.rs's `compile_expr_guarded_with_expected_inner`) — task 2869
///   removed the former `Some(arms) if !arms.is_empty()` precheck there and
///   now passes `.map(Vec::as_slice).unwrap_or(&[])` directly, so `None` and
///   `Some(empty)` both reach this guard.
/// * `<sub>.<cluster>.<inner>` (external call site, in the same arm) — checked
///   that the cluster entry exists before calling, but per_arm can still be
///   empty if no arm structures resolved.
///
/// Centralizing here means any future call site is safe by construction and
/// emits a uniform diagnostic without a separate precheck.
pub(crate) fn resolve_cluster_inner_member(
    per_arm: &[(String, std::collections::BTreeMap<String, Type>)],
    inner: &str,
    scoped_entity: &str,
    group_name: &str,
    sub_qualifier: Option<&str>,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    // Empty per_arm guard (task 2373 step-22): without this, the
    // `missing.is_empty()` branch below would index `lookups[0]` and panic
    // with index-out-of-bounds. Emit a uniform cluster-shape diagnostic and
    // return a poison literal so downstream expressions don't cascade.
    if per_arm.is_empty() {
        let qualifier_pre = match sub_qualifier {
            Some(s) => format!(" of sub '{}'", s),
            None => String::new(),
        };
        return make_poison_literal(
            diagnostics,
            Diagnostic::error(format!(
                "match-arm cluster '{}'{} has no resolvable arm structures; \
                 cannot resolve member '{}'",
                group_name, qualifier_pre, inner
            ))
            .with_label(DiagnosticLabel::new(
                span,
                "cluster has no resolved arm structures",
            )),
        );
    }
    let lookups: Vec<(String, Option<Type>)> = per_arm
        .iter()
        .map(|(sname, mts)| (sname.clone(), mts.get(inner).cloned()))
        .collect();
    let missing: Vec<&str> = lookups
        .iter()
        .filter_map(|(s, t)| if t.is_none() { Some(s.as_str()) } else { None })
        .collect();

    let qualifier: String = match sub_qualifier {
        Some(s) => format!(" of sub '{}'", s),
        None => String::new(),
    };

    if missing.is_empty() {
        // All arms have the field; check that all types agree.
        let first_type = lookups[0].1.clone().unwrap();
        let all_equal = lookups.iter().all(|(_, t)| t.as_ref() == Some(&first_type));
        if all_equal {
            let synthetic_member = format!("__match_arm_group_{}__{}", group_name, inner);
            let id = ValueCellId::new(scoped_entity, &synthetic_member);
            return CompiledExpr::value_ref(id, first_type);
        }
        // Divergent types across arms — emit precise diagnostic listing each
        // arm's structure → divergent type.
        let divergent: Vec<String> = lookups
            .iter()
            .map(|(s, t)| {
                format!(
                    "{}: {}",
                    s,
                    t.as_ref().map(|x| x.to_string()).unwrap_or_default()
                )
            })
            .collect();
        return make_poison_literal(
            diagnostics,
            Diagnostic::error(format!(
                "field '{}' has divergent types across match-arm types{}: {}",
                inner,
                qualifier,
                divergent.join(", ")
            ))
            .with_label(DiagnosticLabel::new(
                span,
                "divergent field types across cluster arms",
            )),
        );
    }
    // Some arms are missing the field — emit precise diagnostic naming the
    // offending arm types.
    make_poison_literal(
        diagnostics,
        Diagnostic::error(format!(
            "field '{}' is not present in match-arm types{}: {}",
            inner,
            qualifier,
            missing.join(", ")
        ))
        .with_label(DiagnosticLabel::new(
            span,
            "field missing from one or more cluster arms",
        )),
    )
}

// ── compiler-type-hygiene ε1 step-2: extracted shared fall-through tail ────

/// Collection-aggregation dispatch (`count`/`sum`/`keys`/`values`) or the
/// generic "member access not yet supported" poison — the residual tail
/// reached by every `MemberAccess` receiver-type arm once its own
/// special-cased handling has been exhausted.
///
/// Extracted verbatim (compiler-type-hygiene ε1 step-2, PRD
/// docs/prds/v0_6/compiler-type-hygiene.md §7.4) from the former if-chain's
/// final branch so the upcoming exhaustive `match &compiled_obj.result_type`
/// (step-6) can point every plain `Type` variant — and the residual
/// fall-through from the `TypeParam`/datum/feature handlers — at ONE named
/// function. NO control-flow or message change from the pre-extraction
/// behaviour.
///
/// Deliberately NOT hoisted ahead of the type-directed dispatch: the
/// collection-aggregation check is name-directed but NOT order-independent
/// — `structRef.count` / `traitObj.count` / a non-`ValueRef` `typeParam.count`
/// must keep resolving via their own arms (StructureMemberNotFound /
/// projection / poison), not the receiver-agnostic `Type::Int` arm below.
/// Every caller reaches this function only as its OWN residual, preserving
/// that precedence.
fn member_access_aggregation_or_unsupported(
    compiled_obj: CompiledExpr,
    member: &str,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    if COLLECTION_AGGREGATION_MEMBERS.contains(&member) {
        // Anti-cascade consumer (task-448 / task-1921 S4): if the object
        // is already poisoned, propagate via propagate_poison() (a
        // Literal node) rather than emitting a dead MethodCall that
        // downstream passes could try to evaluate.  This is a consumer
        // propagating an existing poison — NOT a new producer — so
        // make_poison_literal does not apply (no new diagnostic is
        // pushed).  Cross-reference: the poison policy in poison.rs's
        // module header.
        if compiled_obj.result_type.is_error() {
            return propagate_poison();
        }
        // Infer result type from method and object type.
        //
        // Wrong-receiver arms (ds-sentinel L4, task #4649): when the receiver
        // is not the correct collection type for the aggregation member, emit a
        // Severity::Error diagnostic and return Type::Error (anti-cascade poison).
        // The incoming-poison short-circuit at :3674 guarantees this fires at
        // most once per site (never double-fires on an already-poisoned receiver).
        let result_type = match member {
            // `count` is intentionally receiver-agnostic: it returns Type::Int for
            // any collection receiver (List, Map, or sub-instance list) and is
            // polymorphic by design. The forall-count synthesis path (which builds
            // collection sizes over structure subs) relies on this arm being
            // unconditional. Wrong-receiver poisoning is not applied here — task
            // #4649's guard covers sum/keys/values only. If a genuinely non-collection
            // receiver reaches this arm, the incoming-poison short-circuit at the top
            // of this block has already filtered Type::Error objects, so any concrete
            // type here is either a real collection or a type that may become one at
            // runtime (e.g. a TraitObject whose concrete kind is unknown statically).
            "count" => Type::Int,
            "sum" => match &compiled_obj.result_type {
                Type::List(inner) => (**inner).clone(),
                _ => make_poison_type(
                    diagnostics,
                    Diagnostic::error(format!(
                        "'.sum' requires a List receiver, but got {}",
                        compiled_obj.result_type
                    ))
                    .with_label(DiagnosticLabel::new(
                        span,
                        "wrong receiver type for aggregation",
                    ))
                    .with_code(DiagnosticCode::AggregationReceiverNotCollection),
                ),
            },
            "keys" => match &compiled_obj.result_type {
                Type::Map(k, _) => Type::List(k.clone()),
                _ => make_poison_type(
                    diagnostics,
                    Diagnostic::error(format!(
                        "'.keys' requires a Map receiver, but got {}",
                        compiled_obj.result_type
                    ))
                    .with_label(DiagnosticLabel::new(
                        span,
                        "wrong receiver type for aggregation",
                    ))
                    .with_code(DiagnosticCode::AggregationReceiverNotCollection),
                ),
            },
            "values" => match &compiled_obj.result_type {
                Type::Map(_, v) => Type::List(v.clone()),
                _ => make_poison_type(
                    diagnostics,
                    Diagnostic::error(format!(
                        "'.values' requires a Map receiver, but got {}",
                        compiled_obj.result_type
                    ))
                    .with_label(DiagnosticLabel::new(
                        span,
                        "wrong receiver type for aggregation",
                    ))
                    .with_code(DiagnosticCode::AggregationReceiverNotCollection),
                ),
            },
            // task-2066 amend: this arm is structurally unreachable today — the outer
            // `if COLLECTION_AGGREGATION_MEMBERS.contains(...)` guard constrains `member`
            // to one of count/sum/keys/values, each of which has an explicit arm above.
            // `debug_assert!(false, ...)` panics in debug/test builds to detect drift
            // between the const and this match early; in release builds we fall back to an
            // error diagnostic + Type::Error (anti-cascade policy) rather than an ICE.
            // If you extend COLLECTION_AGGREGATION_MEMBERS, add a matching arm here.
            _ => {
                debug_assert!(
                    false,
                    "COLLECTION_AGGREGATION_MEMBERS restricts member to \
                     count/sum/keys/values; extend the inner match when you extend the const"
                );
                make_poison_type(
                    diagnostics,
                    Diagnostic::error(format!(
                        "internal: unknown aggregation member '{}'; \
                         expected one of count/sum/keys/values",
                        member
                    ))
                    .with_label(DiagnosticLabel::new(span, "unknown aggregation member")),
                )
            }
        };
        CompiledExpr::method_call(compiled_obj, member.to_string(), vec![], result_type)
    } else {
        // Already-poisoned short-circuit: root-cause error was reported
        // at the producer site, so we do not push a new diagnostic here.
        // Use propagate_poison() — the no-assert consumer helper — per
        // the poison policy in poison.rs's module header.
        if compiled_obj.result_type.is_error() {
            return propagate_poison();
        }
        // Anti-cascade (task-448/task-1921/task-1969): by-construction
        // invariant — make_poison_literal pushes the diagnostic and
        // returns the poison literal in one call.
        make_poison_literal(
            diagnostics,
            Diagnostic::error(format!("member access not yet supported: .{}", member))
                .with_label(DiagnosticLabel::new(span, "unsupported")),
        )
    }
}
/// The fn-body declaration-order rule (task #5494, PRD stdlib-namespace D-8).
///
/// A free fn's body and param defaults compile in source order, interleaved
/// with structure templates, so they may use a module-local `structure def`'s
/// template — by constructor or by member access — only if it is declared
/// ABOVE the fn. `Some` names the violation when `name` is in the scope's
/// [`CompilationScope::unavailable_local_template_names`]; `None` for every
/// other name, and always for scopes that do not set that field (entity,
/// trait-static, assoc-fn).
///
/// Whether the message is true depends on the writer; see
/// [`CompilationScope::unavailable_local_template_names`].
pub(crate) fn later_declared_structure_error(
    scope: &CompilationScope,
    name: &str,
    span: reify_core::SourceSpan,
) -> Option<Diagnostic> {
    let unavailable = scope
        .unavailable_local_template_names
        .is_some_and(|names| names.contains(name));
    unavailable.then(|| {
        Diagnostic::error(format!(
            "structure '{name}' is declared after this function; \
             move `structure def {name}` above it"
        ))
        .with_code(DiagnosticCode::StructureDeclaredAfterFunction)
        .with_label(DiagnosticLabel::new(
            span,
            "structure declared later in the file",
        ))
    })
}

// ── compiler-type-hygiene ε1 step-4: named per-kind handlers ───────────────

/// The member read `compiled_obj.member`, typed by the receiver's type.
///
/// Called by the `MemberAccess` arm of `compile_expr_guarded_with_expected_inner`
/// after its name-directed pre-pass, and by the source-unit mode for a receiver
/// that is not a path.
pub(crate) fn member_access_by_receiver_type(
    compiled_obj: CompiledExpr,
    member: &str,
    scope: &CompilationScope,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    // ── compiler-type-hygiene ε1 step-6: exhaustive receiver-type match ─
    //
    // THE RESHAPE (PRD docs/prds/v0_6/compiler-type-hygiene.md §7.4 /
    // decision 8, INV-COMP-1). ONE exhaustive `match &compiled_obj
    // .result_type` over all 39 `Type` variants, deliberately with NO
    // `_` arm: a future 40th variant makes this fail to compile,
    // forcing its author to make an explicit MemberAccess decision
    // instead of silently inheriting the poison tail.
    //
    // The four special-receiver arms below partition a set of 11
    // variants that is DISJOINT from the 28-variant tail arm (and from
    // each other) — every `Type` variant appears in EXACTLY one arm —
    // so, unlike the pre-step-6 if-chain, arm order cannot change
    // which handler fires. That disjointness is also why the former
    // `!compiled_obj.result_type.is_error()` guards ahead of the
    // StructureRef/TraitObject and TypeParam checks are dropped here:
    // they are subsumed by exhaustiveness — `Type::Error` is its own
    // discriminant, grouped into the tail arm below, so an
    // already-poisoned receiver can no longer reach a special handler
    // at all. It always lands on `member_access_aggregation_or_
    // unsupported`, whose own `is_error()` short-circuit (unchanged
    // since step-2) propagates the poison exactly as before.
    //
    // Each handler's OWN doc comment (below) documents the
    // intra-handler precedence it preserves verbatim from the
    // pre-extraction if-chain (e.g. purpose-subject reflection running
    // before StructureInstance projection inside
    // `member_access_on_structure_like`).
    //
    // Collection-aggregation (`count`/`sum`/`keys`/`values`) is
    // deliberately NOT its own arm and NOT hoisted ahead of this
    // match: it is name-directed but NOT order-independent across
    // receiver KINDS — `structRef.count` / `traitObj.count` / a
    // non-ValueRef `typeParam.count` must keep resolving via their own
    // handler (StructureMemberNotFound / projection / poison), not
    // the receiver-agnostic `Type::Int` arm inside the tail. So it
    // stays the shared residual: the 28 plain variants below map to
    // it directly, and the 3 fall-through handlers (TypeParam
    // non-ValueRef, datum non-projection-member, feature
    // aggregation-member) delegate to it internally as their own
    // residual.
    match &compiled_obj.result_type {
        Type::StructureRef(_) | Type::TraitObject(_) => {
            member_access_on_structure_like(compiled_obj, member, scope, span, diagnostics)
        }
        Type::TypeParam(_) => {
            member_access_on_type_param(compiled_obj, member, scope, span, diagnostics)
        }
        Type::Axis | Type::Plane | Type::Frame(_) | Type::Direction | Type::Point { .. } => {
            member_access_on_datum(compiled_obj, member, span, diagnostics)
        }
        Type::Geometry | Type::Selector(_) | Type::AnySelector => {
            member_access_on_feature(compiled_obj, member, span, diagnostics)
        }
        // The remaining 28 variants carry no special MemberAccess
        // receiver-type semantics: collection-aggregation members
        // (count/sum/keys/values) resolve here, and every other
        // member is the generic unsupported-member poison.
        // `Type::Error` is included here (not a fifth special arm) —
        // see the module note above for why that is behavior-neutral.
        Type::Bool
        | Type::Int
        | Type::String
        | Type::Scalar { .. }
        | Type::Enum(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(_, _)
        | Type::Keyed(_)
        | Type::Option(_)
        | Type::Function { .. }
        | Type::Field { .. }
        | Type::Feature
        | Type::Vector { .. }
        | Type::Tensor { .. }
        | Type::Complex(_)
        | Type::Orientation(_)
        | Type::Transform(_)
        | Type::AffineMap(_)
        | Type::Range(_)
        | Type::BoundingBox
        | Type::ScalarParam(_)
        | Type::Matrix { .. }
        | Type::Error
        | Type::Union(_)
        | Type::Relation
        | Type::Applied { .. }
        | Type::Projection { .. } => {
            member_access_aggregation_or_unsupported(compiled_obj, member, span, diagnostics)
        }
    }
}

/// `<receiver>.<member>` where the receiver's static type is
/// `Type::StructureRef` or `Type::TraitObject`.
///
/// Runs purpose-subject reflection (task-2181) FIRST — its inner guard
/// requires `Type::StructureRef(_)` specifically, so for a `TraitObject`
/// receiver it is a no-op and control falls straight through to task 3540
/// (SIR-α) `StructureInstance` field projection, which handles both
/// `StructureRef` and `TraitObject` receivers uniformly. Every path through
/// this function returns; the trailing `unreachable!` only guards the
/// impossible case where a caller invokes this fn for a non-matching
/// receiver type.
fn member_access_on_structure_like(
    compiled_obj: CompiledExpr,
    member: &str,
    scope: &CompilationScope,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    // ── Purpose-subject member access (task-2181) ──────────────────────
    //
    // Trigger: compiled_obj is a ValueRef whose entity stamp equals the
    // current scope's entity name (= the purpose name) AND its type is
    // StructureRef(_) AND we are NOT in entity scope.
    //
    // The `!scope.is_entity_scope` guard prevents misfiring in entity
    // bodies: `param material : Material` in a structure registers
    // `material` as Type::StructureRef("Material") when Material is a
    // known structure name.  Without the guard, `material.density` in a
    // structure constraint would silently emit
    // `ValueRef(entity_name, "density")` — a cell that doesn't exist —
    // rather than the correct "member access not yet supported" error.
    // Purpose scopes have is_entity_scope=false (`traits::compile_purpose`
    // uses CompilationScope::new); entity scopes set is_entity_scope=true
    // (`entity::compile_entity`).
    //
    // Combining the outer type-check with the inner ValueRef pattern into
    // a single `if let` removes a statically infallible inner match and
    // makes the control flow unambiguous — no implicit fall-through.
    //
    // Anti-cascade: this branch is placed AFTER the compile_obj call so
    // the existing `is_error()` poison short-circuit below still fires
    // for already-poisoned subjects.
    //
    // Per-param stamp invariant (task-2181 β, PRD §4.1 contract C1):
    // When a purpose param identifier (e.g. `subject`) is accessed as
    // `subject.mass`, the member-ref compiles to a ValueCellId whose
    // entity stamp is `format!("{}::{}", purpose_name, param_name)` —
    // e.g. `"lightweight::subject"`. This makes each param's refs
    // disjoint even in multi-param purposes. `activate_purpose` (task β)
    // remaps each per-param stamp to the bound entity_ref via a per-param
    // `remap_entity(format!("{}::{}", purpose_name, param.name), entity_ref)`
    // loop; task γ adds `activate_purpose_with_bindings` for independent
    // per-param entity bindings.
    //
    // The `let Some(param_root) = scope.purpose_param_root(&id.member)` conjunct
    // guards forward-compatibility for task δ (let-bindings in purpose bodies):
    // future lets will register via `scope.register` with the same
    // entity_name, but NOT via `register_purpose_param`, so they will
    // NOT trigger this branch and will instead fall through to the
    // normal member-access path. Binding `param_root` directly in the guard
    // eliminates the duplicate lookup that was previously needed inside the
    // `else` branch below (reviewer suggestion code_reuse_efficiency).
    if let CompiledExprKind::ValueRef(ref id) = compiled_obj.kind
        && matches!(&compiled_obj.result_type, Type::StructureRef(_))
        && id.entity == scope.entity_name
        && !scope.is_entity_scope
        && let Some(param_root) = scope.purpose_param_root(&id.member)
    {
        if let Some(query_kind) = ReflectiveQueryKind::from_member_name(member) {
            // Reflective-aggregation placeholder (task-2289).
            //
            // Emits the marker variant `PurposeReflectiveAggregation`,
            // which `Engine::activate_purpose` (in
            // `crates/reify-eval/src/engine_purposes.rs`) walks and
            // replaces with a populated `ListLiteral` of `ValueRef`s
            // built from `CompiledPurpose.resolved_queries`. Each
            // reflective query yields the bound entity's admitted cells,
            // flipping `forall p in subject.params: determined(p)` from
            // a vacuous-true result to a real check.
            //
            // The compile-time placeholder element type stays
            // `List<Real>`; activation refines each element's
            // `result_type` from the looked-up `ValueCellNode.cell_type`.
            //
            // See `docs/notes/purpose-reflective-aggregation.md` for the
            // full rationale and the §8 acceptance test in
            // `crates/reify-eval/tests/purpose_activation.rs`.
            return CompiledExpr::purpose_reflective_aggregation(
                id.member.clone(),
                query_kind,
                Type::List(Box::new(Type::dimensionless_scalar())),
            );
        } else {
            // Regular member access (e.g., `subject.mass`):
            //   - Emit a ValueRef whose entity stamp equals the purpose
            //     name (= scope.entity_name).  At activation time,
            //     `activate_purpose` calls `remap_entity(purpose_name,
            //     entity_ref)` which rewrites this ref to
            //     `ValueCellId(entity_ref, member)` — exactly the bound
            //     entity's member cell.
            //   - Concrete-subject validation (task-2200): when the subject
            //     type is a named structure (not the generic "Structure"
            //     wildcard) and template_registry is available, verify that
            //     `member` is declared in the template (value_cells, ports,
            //     or sub_components).  If not found in any, emit
            //     "has no member" and return a Type::Error poison so
            //     downstream checks (e.g., `subject.bogus > 0`) do not
            //     cascade.  Port/sub members fall through to the existing
            //     CompiledExpr::value_ref emit — their type resolution is a
            //     separate follow-up task.
            //   - Wildcard path: when entity_kind == "Structure" or registry
            //     lookup fails (no template by that name), fall through
            //     silently — the generic form binds at activation time and
            //     has no static template to validate against.
            //   - Belt-and-braces: `struct_name != WILDCARD_STRUCTURE_KIND` makes
            //     the wildcard-skip intent explicit even though a registry miss
            //     (no template named "Structure") would also fall through.
            //     Both guards are intentional: the name guard protects
            //     against a hypothetical future stdlib "Structure" template;
            //     the registry-miss guard covers other unregistered wildcard
            //     kinds (e.g., "Occurrence").
            //   - Type::dimensionless_scalar() is a compile-time fallback; member-type
            //     resolution (e.g., Length vs. Mass) is a separate
            //     follow-up task and is NOT addressed here.
            let struct_name = match &compiled_obj.result_type {
                Type::StructureRef(name) => name.clone(),
                _ => unreachable!("outer guard ensures StructureRef"),
            };
            if struct_name != WILDCARD_STRUCTURE_KIND
                && let Some(registry) = scope.template_registry
                && let Some(template) = registry.get(struct_name.as_str())
            {
                // Accept members from value_cells, ports, or sub_components.
                // Port/sub members are valid member kinds even if their type
                // resolution is not yet implemented — only truly undeclared
                // names get a "has no member" diagnostic.
                let member_known = template_has_member(template, member);
                if !member_known {
                    return make_poison_literal(
                        diagnostics,
                        Diagnostic::error(format!(
                            "structure '{}' has no member '{}'",
                            struct_name, member
                        ))
                        .with_label(DiagnosticLabel::new(span, "unknown member"))
                        .with_code(DiagnosticCode::StructureMemberNotFound),
                    );
                }
                // E_PRIV_MEMBER_ACCESS (task #3978 δ): a purpose subject is an
                // external view of the bound structure, so accessing a priv
                // member through it is gated exactly like an external
                // `obj.member` dot-access (sibling check at the StructureRef
                // branch). The wildcard "Structure" subject is already excluded
                // by the enclosing `struct_name != WILDCARD_STRUCTURE_KIND` guard.
                //
                // The verdict AND its rendering both come from the single
                // member-shape authority (task #5424, C1-iv): this site decides
                // only what to DO with a `PrivateMember` error, never what
                // counts as one. `resolve_hop` maps an unknown member to
                // `UnknownMember` and a wildcard / registry-miss / trait-object
                // receiver to `Indeterminate`, so neither is treated as priv —
                // identical to the helper this replaced.
                if let Err(err @ member_path::MemberPathError::PrivateMember { .. }) =
                    member_path::resolve_hop(&compiled_obj.result_type, member, scope)
                    && let Some(diagnostic) = err.to_diagnostic(span)
                {
                    return make_poison_literal(diagnostics, diagnostic);
                }
            }
            // Per-param stamp: encode `purpose_name::param_name` as the entity
            // so each param's refs are disjoint (task-2181 β, PRD §4.1 C1).
            // `param_root` is already bound by the outer `if let` guard's
            // `let Some(param_root) = scope.purpose_param_root(&id.member)`
            // conjunct — no second lookup or `.expect()` needed.
            let stamp_entity = format!("{}::{}", id.entity, param_root);
            let member_id = ValueCellId::new(&stamp_entity, member);
            // W5 (task #4629): both wildcard "Structure" subjects AND concrete
            // named purpose params use TypeParam("StructureMember").  Per-member type
            // resolution is a separate task for both cases — concrete params cannot
            // resolve their member types at compile time either.  TypeParam triggers
            // the comparison guard's TypeParam early-return
            // (emit_comparison_operand_diagnostics lines 353-357), silencing spurious
            // dimension mismatches like `subject.a - subject.b > 0mm` where the member
            // is actually a Length (valid) but types as Real under the dimensionless
            // fallback.  Using dimensionless_scalar() for concrete params (the previous
            // approach) caused false-positive DimensionMismatch errors after the B2
            // suppression was removed.
            return CompiledExpr::value_ref(
                member_id,
                Type::TypeParam("StructureMember".to_string()),
            );
        }
    }
    // ── End purpose-subject member access ──────────────────────────────

    // ── task 3540 (SIR-α): StructureInstance field projection ──────────
    //
    // Handler esc-3540-182 (A): when the object resolves to a
    // structure/trait-typed value, `.member` projects the field out of
    // the runtime `Value::StructureInstance`. This is the entity-scope
    // member-access path for chains like
    // `self.primary.material.youngs_modulus` — `self.primary.material`
    // already resolves (via the `self.sub.member` branch of expr.rs's
    // MemberAccess arm) to a value-ref whose runtime value is a
    // `Value::StructureInstance`
    // (the structure-def param/let default lowered by the
    // StructureInstanceCtor path). Reuse `IndexAccess` with a
    // string-literal key (handler (A)(1) — no new CompiledExprKind);
    // the eval-side IndexAccess arm reads `fields[member]`.
    //
    // (A)(2) member-Type resolution: for a concrete `StructureRef`,
    // resolve the declared field type from the structure-def template
    // in `scope.template_registry` (esc-3540-177-threaded). For a
    // `TraitObject` the concrete runtime type is not statically known
    // (traits are not in `template_registry`); fall back to `Type::dimensionless_scalar()`
    // — a permissive, non-poison type so the chain neither cascades nor
    // is rejected. The runtime `Value` is whatever the field actually
    // holds (e.g. a `Value::Scalar`), independent of this static type.
    //
    // The poison short-circuit must run first so an already-errored
    // object propagates rather than being treated as a structure.
    if !compiled_obj.result_type.is_error()
        && let Type::StructureRef(struct_name) | Type::TraitObject(struct_name) =
            &compiled_obj.result_type
    {
        // task 5494: a fn-body receiver typed as a same-module structure declared
        // BELOW the fn has no template yet. Checked BEFORE the permissive
        // registry-miss fallback and the datum/priv branches below, so a `priv`
        // member of a later-declared structure is never silently readable.
        if matches!(&compiled_obj.result_type, Type::StructureRef(_))
            && let Some(diagnostic) = later_declared_structure_error(scope, struct_name, span)
        {
            return make_poison_literal(diagnostics, diagnostic);
        }
        // Split the lookup so we can distinguish "member present", "struct unknown",
        // and "struct known but member absent" (ds-sentinel L4, task #4649).
        let template = scope
            .template_registry
            .and_then(|r| r.get(struct_name.as_str()));
        let resolved = template.and_then(|t| {
            t.value_cells
                .iter()
                .find(|vc| vc.id.member == *member)
                .map(|vc| vc.cell_type.clone())
        });

        // Poison only when: (1) receiver is concrete StructureRef, (2) struct IS
        // in the registry, (3) struct_name is not the wildcard sentinel, AND
        // (4) member is absent from value_cells, ports, AND sub_components.
        //
        // `template_has_member` is the single source of truth for membership
        // across all three categories, shared with the purpose-subject sibling at
        // :3374-3394 (via `template_has_member`) so a future member-kind addition
        // updates both paths atomically (ds-sentinel L4, task #4649).
        //
        // NOTE: even for a "known" port/sub name, `resolved` (value_cells only)
        // will be None and `member_type` falls back to `dimensionless_scalar()` via
        // the `unwrap_or` below — a permissive non-poison type, preserving the
        // existing runtime behaviour (StructureInstanceData.fields excludes
        // ports/subs, so the access returns `Value::Undef` at runtime regardless).
        //
        // TraitObject (struct not in registry) and registry-miss keep the
        // permissive dimensionless fallback byte-for-byte to preserve TraitObject
        // behaviour and avoid false positives (ds-sentinel L4, task #4649).
        //
        // The `struct_name != WILDCARD_STRUCTURE_KIND` guard mirrors the explicit
        // skip in the purpose-subject sibling at :3370 — belt-and-braces against a
        // hypothetical future stdlib "Structure" template entering the registry.
        let member_known = template.is_some_and(|t| template_has_member(t, member));
        // ── geometric-relations η: intrinsic self-datum on a sub ref ──
        //
        // An intrinsic self-datum projection on a sub-instance ref
        // (`a.frame`, `a.origin`, `a.xy_plane`, …): origin/frame/x/y/z/
        // *_plane are NOT declared members of the sub's structure, but
        // every `StructureRef` carries the intrinsic identity-frame datums
        // (the datum-projection table's `ReceiverKind::StructureAnchor`
        // rows, whose `SelfDatum` binding evaluates only `self.<datum>`).
        // Resolve the codomain via those rows and lower to the SAME cross-sub
        // datum-access shape a declared member uses below (`IndexAccess {
        // ValueRef(sub), Literal(String(member)) }`) — the node `reify-eval`'s
        // `decode_operand` decodes as a sub datum and the relate-solve
        // grounds/places against (e.g. `ground(a)` → `fasten(a.frame,
        // self.frame)`). Placed BEFORE the "no member" poison so an
        // intrinsic datum is accepted; a user-declared member of the same
        // name still shadows (`member_known` is true → this is skipped and
        // the declared-member path runs). TraitObject receivers have no
        // `StructureAnchor` rows → `Unavailable` → unchanged.
        if !member_known
            && let DatumProjectionResolution::Resolved(datum_type) =
                datum_projection_result_type(&compiled_obj.result_type, member)
        {
            let key = CompiledExpr::literal(Value::String(member.to_string()), Type::String);
            return CompiledExpr::index_access(compiled_obj, key, datum_type);
        }
        // E_PRIV_MEMBER_ACCESS (task #3978 δ; guarded/port members task #5171):
        // a `priv` member (priv param / priv sub / priv port, including a priv
        // param nested in a `guarded_groups[]` block) is hidden from external
        // dot-access. Only a concrete `StructureRef` reaches a known template
        // here; `self.member` and bare-name internal references are resolved
        // by the earlier self/entity-scope branch (~:3106) and never reach
        // this point, so this gates exactly the external `obj.member` access.
        // Deliberately placed BEFORE the StructureMemberNotFound check below:
        // a priv guarded-block member is NOT `member_known` (`template_has_member`
        // doesn't scan `guarded_groups`), so without this ordering
        // StructureMemberNotFound would fire first and the priv gate below
        // would never be reached (task #5171). This is a no-op reorder for
        // every OTHER priv member kind (top-level param / sub / port): those
        // are already `member_known`, so StructureMemberNotFound never fired
        // for them regardless of order.
        //
        // The verdict and its rendering both come from the single member-shape
        // authority (task #5424, C1-iv). The two explicit guards below are kept
        // even though `resolve_hop` would independently answer "not priv" for
        // both (a `TraitObject` receiver → `Indeterminate(TraitObjectReceiver)`,
        // the wildcard → `Indeterminate(WildcardStructure)`): they document the
        // ordering contract at this site rather than delegating it.
        if matches!(&compiled_obj.result_type, Type::StructureRef(_))
            && struct_name.as_str() != WILDCARD_STRUCTURE_KIND
            && let Err(err @ member_path::MemberPathError::PrivateMember { .. }) =
                member_path::resolve_hop(&compiled_obj.result_type, member, scope)
            && let Some(diagnostic) = err.to_diagnostic(span)
        {
            return make_poison_literal(diagnostics, diagnostic);
        }
        if !member_known
            && matches!(&compiled_obj.result_type, Type::StructureRef(_))
            && struct_name.as_str() != WILDCARD_STRUCTURE_KIND
            && template.is_some()
        {
            return make_poison_literal(
                diagnostics,
                Diagnostic::error(format!(
                    "structure '{struct_name}' has no member '{member}'"
                ))
                .with_label(DiagnosticLabel::new(span, "unknown member"))
                .with_code(DiagnosticCode::StructureMemberNotFound),
            );
        }

        let member_type = resolved.unwrap_or(Type::dimensionless_scalar());
        let key = CompiledExpr::literal(Value::String(member.to_string()), Type::String);
        return CompiledExpr::index_access(compiled_obj, key, member_type);
    }

    // Defensive fallback (reviewer amendment, robustness): every path above
    // returns, so this is unreachable today — but reachability depends on
    // the SIR-α block's guard above (`!is_error() && StructureRef |
    // TraitObject`) staying unconditionally true whenever the caller invokes
    // this fn, which holds only because the caller (the exhaustive
    // `match &compiled_obj.result_type` in `compile_expr_guarded`) never
    // dispatches here for anything else. That invariant is implicit rather
    // than enforced by the type system, so a future edit narrowing the
    // guard above could silently make this reachable. `debug_assert!`
    // surfaces that drift loudly in debug/test builds (mirroring the
    // analogous drift-guard in `member_access_aggregation_or_unsupported`,
    // step-2); the release fallback degrades to the shared poison tail
    // rather than panicking (ICE), consistent with the module's
    // anti-cascade policy of poisoning instead of crashing on an
    // unexpected receiver.
    debug_assert!(
        false,
        "member_access_on_structure_like called with a receiver that is neither \
         StructureRef nor TraitObject: {:?}",
        compiled_obj.result_type
    );
    member_access_aggregation_or_unsupported(compiled_obj, member, span, diagnostics)
}

/// `<param>.<member>` where the receiver's static type is a still-unresolved
/// `Type::TypeParam` (the pre-monomorphization L2 path, task 4596).
///
/// Returns `TypeParamMemberNotInBound` or a flat `ValueRef` when the receiver
/// is itself a `ValueRef`; otherwise (a nested, non-`ValueRef` expression)
/// falls through to the shared aggregation/poison tail — we cannot
/// construct the flat key without the receiver's own member name.
fn member_access_on_type_param(
    compiled_obj: CompiledExpr,
    member: &str,
    scope: &CompilationScope,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    // ── Type::TypeParam member access (task 4596) ───────────────────────
    //
    // `<param>.<member>` where the receiver is a still-unresolved
    // `Type::TypeParam(param_name)` (the un-monomorphized L2 path).
    //
    // α's monomorphization rewrite handles the post-resolve StructureRef
    // path via the branch above; this branch handles the pre-resolve path
    // inside the auto-type-param search loop.
    //
    // NODE SHAPE (critical — deviates from a naïve index_access):
    // `eval_index_access` (reify-expr/src/lib.rs) only projects a field
    // when the object evaluates to `Value::StructureInstance`.  Inside the
    // search loop the `seal` cell has no StructureInstance (still TypeParam)
    // and β seeds the FLAT key `ValueCellId::new(param_member, field)` —
    // NOT a StructureInstance at `ValueCellId(entity, param)`.
    // So `index_access(value_ref(seal), "thickness")` would evaluate to
    // `Undef` and the constraint would stay `Indeterminate`, failing to
    // unblock ζ.  The correct node is a FLAT
    // `value_ref(ValueCellId::new(receiver_member, member), trait_member_type)`
    // which `eval_expr ValueRef` resolves via direct `get_or_undef`, matching
    // β's per-candidate seed key exactly
    // (param_member == receiver's ValueCellId.member, per `param_type_member`
    // in auto_type_param.rs).
    //
    // SOUNDNESS CONTRACT: this branch NEVER returns a node whose
    // `result_type` is `Type::TypeParam(_)` and NEVER synthesizes a
    // permissive placeholder type.  When no bound trait declares `member`,
    // the impl-step-4 negative path below emits `TypeParamMemberNotInBound`
    // and returns a poison literal.
    let Type::TypeParam(param_name) = &compiled_obj.result_type else {
        unreachable!("member_access_on_type_param called with a non-TypeParam receiver")
    };
    // Resolve the receiver's param-member name from the compiled_obj.
    // The receiver must be a ValueRef (e.g. `ValueCellId(entity,"seal")`);
    // its `.member` is the flat-key entity component β seeds under.
    if let CompiledExprKind::ValueRef(ref receiver_id) = compiled_obj.kind {
        let receiver_member = receiver_id.member.clone();
        let bound_traits = scope
            .type_param_bounds
            .get(param_name.as_str())
            .cloned()
            .unwrap_or_default();

        // Walk bound traits to find the first one declaring `member`.
        let found_type: Option<Type> = bound_traits.iter().find_map(|trait_name| {
            scope
                .trait_member_types
                .get(trait_name.as_str())
                .and_then(|members| members.get(member))
                .cloned()
        });

        if let Some(member_type) = found_type {
            // Positive path: emit the flat ValueRef that β's per-candidate
            // ValueMap can resolve.
            return CompiledExpr::value_ref(
                ValueCellId::new(receiver_member, member.to_string()),
                member_type,
            );
        } else {
            // Negative path (step-4): no bound trait declares `member`.
            // Emit a targeted diagnostic and return a poison literal.
            // Anti-cascade: one Error + one poison (never a TypeParam
            // result_type, never a permissive placeholder).
            let bound_names = if bound_traits.is_empty() {
                format!("(no bounds on type parameter '{param_name}')")
            } else {
                bound_traits.join(", ")
            };
            return make_poison_literal(
                diagnostics,
                Diagnostic::error(format!(
                    "type parameter '{param_name}' (bound: {bound_names}) \
                     has no member '{member}': the bound trait does not declare '{member}'"
                ))
                .with_label(DiagnosticLabel::new(
                    span,
                    format!("'{member}' not declared by bound trait"),
                ))
                .with_code(DiagnosticCode::TypeParamMemberNotInBound),
            );
        }
    }
    // If the receiver is not a ValueRef (e.g. a nested expr), fall
    // through to the generic poison below — we cannot construct the
    // flat key without the receiver's member name.
    member_access_aggregation_or_unsupported(compiled_obj, member, span, diagnostics)
}

/// Shared `Resolved`/`Unavailable`/`Ambiguous` handling for a resolved datum-
/// projection member lookup, lowering to a `MethodCall` or the matching
/// typed-rejection poison.
///
/// Factored out of `member_access_on_datum` and `member_access_on_feature`
/// (reviewer amendment, code_reuse_duplication): both callers guard entry
/// with their own distinct receiver-kind condition
/// (`DatumMember::from_name(member).is_some()` for a datum receiver;
/// `!COLLECTION_AGGREGATION_MEMBERS.contains` for a feature receiver) but,
/// once inside, resolved the projection via a byte-identical
/// `match datum_projection_result_type(...)` — the pre-ε1-step-4 code shared
/// this block once via a combined `if` guard. Keeping the resolution in ONE
/// place means a future diagnostic-message or lowering change is made once
/// instead of drifting between two copies.
fn resolve_datum_projection_or_poison(
    compiled_obj: CompiledExpr,
    member: &str,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    match datum_projection_result_type(&compiled_obj.result_type, member) {
        DatumProjectionResolution::Resolved(result_type) => {
            CompiledExpr::method_call(compiled_obj, member.to_string(), vec![], result_type)
        }
        DatumProjectionResolution::Unavailable => {
            // Typed rejection of a nonsense projection (e.g. `point.dir`,
            // `plane.dir`). make_poison_literal enforces the anti-cascade
            // contract (one Severity::Error diagnostic + poison literal).
            // Where an obvious redirect exists (plane.dir → .normal),
            // append it as a "; use .normal" hint so the message matches
            // the documented canonical form.
            let mut message = format!(
                "{} has no projection '.{}'",
                compiled_obj.result_type, member
            );
            if let Some(hint) =
                datum_projection_unavailable_hint(&compiled_obj.result_type, member)
            {
                message.push_str(&format!("; use .{}", hint.as_str()));
            }
            make_poison_literal(
                diagnostics,
                Diagnostic::error(message)
                    .with_label(DiagnosticLabel::new(span, "no such datum projection"))
                    .with_code(DiagnosticCode::DatumProjectionUnavailable),
            )
        }
        DatumProjectionResolution::Ambiguous { suggestions } => {
            // A bare directional projection that could mean several
            // members (e.g. `frame.dir`): suggest the disambiguating
            // members to write instead ("write frame.z").
            let suggested = suggestions
                .iter()
                .map(|s| format!(".{s}"))
                .collect::<Vec<_>>()
                .join(", ");
            make_poison_literal(
                diagnostics,
                Diagnostic::error(format!(
                    "ambiguous datum projection '.{}' on {}: it could be any of \
                     {} — write one of those instead (e.g. write {})",
                    member,
                    compiled_obj.result_type,
                    suggested,
                    suggestions
                        .last()
                        .map(|s| format!(".{s}"))
                        .unwrap_or_default(),
                ))
                .with_label(DiagnosticLabel::new(span, "ambiguous datum projection"))
                .with_code(DiagnosticCode::DatumProjectionAmbiguous),
            )
        }
    }
}

/// `<datum>.<member>` where the receiver's static type is a datum type
/// (`Axis`/`Plane`/`Frame`/`Direction`/`Point`) — geometric-relations β.
fn member_access_on_datum(
    compiled_obj: CompiledExpr,
    member: &str,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    // ── Datum-projection member access (geometric-relations β) ─────────
    //
    // `<datum>.<member>` where the receiver is a datum type
    // (Axis/Plane/Frame/Direction) — or a `Point`, which has no datum
    // projections — and `<member>` is a recognized datum-projection
    // member name (a `DatumMember`). Consults the projection table
    // (`reify_ir::datum_projection`, the single source of truth, through
    // `datum_projection.rs`'s typing view) to type-check and lower the
    // projection per the "implicit projection iff unique" rule.
    //
    // Placement: AFTER the StructureRef/TraitObject field-projection
    // branch above (a datum is neither) and BEFORE the collection-
    // aggregation / generic "member access not yet supported" fallthrough
    // below, so datum projections are resolved rather than rejected as
    // unsupported.  The receiver-type guard excludes `Type::Error`, so an
    // already-poisoned object falls through to the poison short-circuits
    // in the branches below (no double diagnostic).
    //
    // Lowering mirrors the collection-aggregation arm: a valid projection
    // becomes a `MethodCall` (method = projection name, no args); eval
    // dispatches the datum-projection method names on datum Values
    // (the projection member names are disjoint from count/sum/keys/values).
    if DatumMember::from_name(member).is_some() {
        return resolve_datum_projection_or_poison(compiled_obj, member, span, diagnostics);
    }
    member_access_aggregation_or_unsupported(compiled_obj, member, span, diagnostics)
}

/// `<feature>.<member>` where the receiver's static type is a feature type
/// (`Geometry`/`Selector`/`AnySelector`) — geometric-relations ε.
fn member_access_on_feature(
    compiled_obj: CompiledExpr,
    member: &str,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    // ── geometric-relations ε: feature→datum projections ───────────
    //
    // The same projection block also handles *feature* receivers —
    // `Type::Geometry` (a realized solid) and `Type::Selector(_)` /
    // `Type::AnySelector` (a topology selection) — projecting them to the
    // datum their trait bundle carries (`feature.axis : Axis`,
    // `.plane : Plane`, `.point : Point3<Length>`, `.dir : Direction`;
    // design §2.2). Whereas a β *datum* receiver only enters here for a
    // recognized projection member (a `DatumMember`), a feature
    // receiver enters for *any* non-aggregation member: a geometry/selector
    // has no other member-access semantics, so every such `.member` is a
    // feature→datum projection attempt and an unrecognized one
    // (`feature.foo`) is a typed rejection (`Unavailable` →
    // `DatumProjectionUnavailable`), not a generic "unsupported" fallthrough.
    // Collection-aggregation members (`count`/`sum`/`keys`/`values`) are
    // excluded so a selector's aggregation still routes to the arm below.
    //
    // Lowering is a `MethodCall` (method = projection name, no args), the
    // same NODE shape β uses — but the *eval* is kernel-backed: a feature
    // receiver evaluates to a `Value::GeometryHandle`/`Value::Selector`, for
    // which the pure `eval_datum_projection` returns `None` (→ `Undef`), and
    // the `reify-eval` geometry_ops post-process patches the cell with the
    // resolved feature-datum bundle projection. This is distinct from β's
    // pure datum→datum `eval_datum_projection` (which fires only for an
    // `Axis`/`Plane`/`Frame`/`Direction` runtime receiver).
    if !COLLECTION_AGGREGATION_MEMBERS.contains(&member) {
        return resolve_datum_projection_or_poison(compiled_obj, member, span, diagnostics);
    }
    member_access_aggregation_or_unsupported(compiled_obj, member, span, diagnostics)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod member_access_completeness_canary;
