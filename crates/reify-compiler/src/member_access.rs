//! Typing a `.member` read once its receiver is compiled: the MemberAccess arm
//! in expr.rs compiles the receiver and the index, then calls down into here.

use reify_core::{Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type, ValueCellId};
use reify_ir::datum_projection::DatumMember;
use reify_ir::{CompiledExpr, CompiledExprKind, DatumTrait, ReflectiveQueryKind, Value};

use crate::datum_projection::{
    DatumProjectionResolution, datum_projection_result_type, datum_projection_unavailable_hint,
};
use crate::member_path;
use crate::poison::{make_poison_literal, make_poison_type, propagate_poison};
use crate::reserved_names::{COLLECTION_AGGREGATION_MEMBERS, WILDCARD_STRUCTURE_KIND};
use crate::scope::CompilationScope;
use crate::types::{TopologyTemplate, ValueCellKind, Visibility};

/// The acceptance policy for an external `obj.member` projection: is it safe
/// to lower this member name to a `Value::StructureInstance` field read? Shared
/// by the purpose-subject and the structure-receiver branches of
/// [`member_access_on_structure_like`].
///
/// Not the membership authority. That is [`member_path::resolve_hop`], which
/// scans `value_cells ∪ guarded_groups[].members ∪ sub_components ∪ ports ∪
/// realizations`. This predicate accepts only `value_cells ∪ ports ∪
/// sub_components`: `StructureInstanceData.fields` excludes the other two, so
/// accepting them would trade a loud `StructureMemberNotFound` for a silent
/// `Value::Undef`. Widening waits on the constructor/eval materialization half
/// (#5935); #5430 converts this site to the resolver and may not widen
/// acceptance before that lands.
fn template_has_member(template: &TopologyTemplate, name: &str) -> bool {
    template.value_cells.iter().any(|vc| vc.id.member == name)
        || template.ports.iter().any(|p| p.name == name)
        || template.sub_components.iter().any(|sc| sc.name == name)
}

/// Whether `template` declares a port named `port_name` with a nested `priv
/// param` member named `member`. Companion to [`member_path::resolve_hop`]'s
/// `PrivateMember` verdict, keyed by the port-qualified composite name
/// `CompiledPort::members` cells carry
/// (`ValueCellId.member == "<port_name>.<member>"`).
///
/// The two-level `<sub>.<port>.<member>` access never reaches the resolver: the
/// intermediate `<sub>.<port>` does not type as a `Type::StructureRef`, since
/// ports are absent from `value_cells`. The AST-pattern branch in expr.rs's
/// `compile_expr_guarded_with_expected_inner` calls this directly instead.
/// #5430 retires that shape, and this helper with it, by routing the two-level
/// matchers through `member_path::resolve_member_path`.
///
/// Only a `Param` counts: a port's `let` members also default to
/// `Visibility::Private`, but are never accessible by name from outside.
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
/// that declares `<port>`, for the priv port-member gate in expr.rs's
/// `compile_expr_guarded_with_expected_inner`.
///
/// Two receiver sources, checked in order:
///   1. A sub-component of the enclosing structure: its record's structure name
///      (`scope.sub_facts`), as in `h.secret.main` where `h` is a `sub`.
///   2. A function-body param or local bound to a `Type::StructureRef(name)`
///      (`fn leak(m: PortHost) -> … { m.secret.main }`). These are registered in
///      `scope.names`, not as sub records, so the sub lookup misses them.
///
/// `None` for any other receiver.
pub(crate) fn receiver_structure_name(scope: &CompilationScope, sub_name: &str) -> Option<String> {
    if let Some(facts) = scope.sub_facts(sub_name) {
        return Some(facts.structure_name().to_owned());
    }
    if let Some((_, Type::StructureRef(name))) = scope.resolve(sub_name) {
        return Some(name.clone());
    }
    None
}

/// The poison for a geometry-typed member read across a collection sub, which
/// is not supported in v0.1. The one wording for both collection-sub sites
/// (bare and indexed).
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
/// and if so emit the cross-sub geometry diagnostic via `make_cross_sub_geometry_error`.
///
/// `Some(poison)` when the member is one of `sub_name`'s realizations
/// (`SubFacts::has_realization`); `None` lets the caller fall through to its
/// generic "unknown member" branch.
///
/// Used at the two collection-sub member-access sites (bare and indexed), where
/// per-instance handles would need per-element realisation. The non-collection
/// sub site uses [`try_resolve_cross_sub_geometry_value_ref`], which produces a
/// working value-ref.
pub(crate) fn try_emit_cross_sub_geometry(
    scope: &CompilationScope<'_>,
    sub_name: &str,
    member: &str,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<CompiledExpr> {
    let facts = scope.sub_facts(sub_name)?;
    if !facts.has_realization(member) {
        return None;
    }
    Some(make_cross_sub_geometry_error(
        diagnostics,
        member,
        sub_name,
        facts.structure_name(),
        span,
    ))
}

/// The cross-sub geometry read of a non-collection sub: `Some` value-ref when
/// `<member>` is a geometry realisation on `<sub_name>`'s child structure
/// (`SubFacts::has_realization`) or the sub is forward-declared, `None` to let
/// the caller fall through to its "unknown member" branch. It emits no
/// diagnostic.
///
/// The ref's entity stamp is `"<entity>.<sub>"`, as for a scalar cross-sub read.
/// The eval side (engine_build.rs `seed_cross_sub_named_steps`) stamps that cell
/// with a `Value::GeometryHandle` derived from the child's realization handle.
///
/// # The two cases
///
/// A forward-declared sub's record has no member types and no realization names.
/// Under the unified pass's order (`compile_builder/pass_schedule.rs`) that
/// happens only when the target shares a read cycle with the parent and is
/// declared after it, or is not a local structure.
///
/// * **Genuine geometry realization**: a `CrossSubGeometryRef`, which must only
///   appear at bare-let top level, since `eval_expr` is `unreachable!()` on it.
///
/// * **Forward-declared child**: a plain `ValueRef`, which the solver evaluates
///   by snapshot lookup, so it is safe inside a constraint expression too.
///   `phase_sub_override_autos` pushes the scoped Auto `ValueCellDecl` into the
///   parent once all entities are compiled, and the solver resolves it against
///   the parent's constraints.
///
/// `geometry_operand.rs::try_resolve_cross_sub_geom_ref` does not distinguish
/// the two: it uses the combined
/// `sub_member_is_cross_sub_geometry_or_forward_declared` predicate.
pub(crate) fn try_resolve_cross_sub_geometry_value_ref(
    scope: &CompilationScope<'_>,
    sub_name: &str,
    member: &str,
) -> Option<CompiledExpr> {
    let facts = scope.sub_facts(sub_name)?;
    let has_realization = facts.has_realization(member);
    let is_forward_declared = facts.is_forward_declared();

    if !has_realization && !is_forward_declared {
        return None;
    }

    let scoped_entity = format!("{}.{}", scope.entity_name, sub_name);
    let scoped_id = ValueCellId::new(&scoped_entity, member);

    if has_realization {
        // The typed discriminator lets entity.rs's bare-let drop site recognise it.
        Some(CompiledExpr::cross_sub_geometry_ref(scoped_id, Type::Geometry))
    } else {
        // The child is not compiled yet, so the member's type is unknown here.
        // `Type::Error` is load-bearing: it propagates through arithmetic
        // (`2 * Error → Error`) and the comparison guard skips it, where a concrete
        // placeholder would raise a false dimension mismatch on a constraint like
        // `2 * self.b.bore == 20mm`. The solver evaluates operands numerically and
        // never reads an operand's static type.
        Some(CompiledExpr::value_ref(scoped_id, Type::Error))
    }
}

/// Resolve `<scope>.<cluster>.<inner>` against a per-arm member-type map for a
/// match-arm decl group.
///
/// Shared by the `self.<cluster>.<inner>` and `<sub>.<cluster>.<inner>`
/// branches of expr.rs's `MemberAccess` arm, which differ only in:
///
/// * `scoped_entity` — the entity stamp for the synthetic `ValueCellId`
///   (`scope.entity_name` for the inner case, `<entity>.<sub>` for the
///   external case),
/// * `sub_qualifier` — diagnostic preamble fragment (`None` ⇒ "match-arm
///   types"; `Some("bolt")` ⇒ "match-arm types of sub 'bolt'").
///
/// Returns a poison literal (`Type::Error`) on missing-arm or divergent-type
/// diagnostics so downstream expressions don't cascade.
///
/// An empty `per_arm` (no arm structure resolved) draws the "match-arm cluster
/// has no resolvable arm structures" diagnostic here, so callers need no
/// precheck.
pub(crate) fn resolve_cluster_inner_member(
    per_arm: &[(String, std::collections::BTreeMap<String, Type>)],
    inner: &str,
    scoped_entity: &str,
    group_name: &str,
    sub_qualifier: Option<&str>,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    // `lookups[0]` below needs at least one arm.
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
        // arm's structure → divergent type, spelled together: two arms' types may
        // be two modules' same-named enums.
        let types: Vec<&Type> = lookups.iter().filter_map(|(_, t)| t.as_ref()).collect();
        let spell = Type::spelling_among(&types);
        let divergent: Vec<String> = lookups
            .iter()
            .map(|(s, t)| format!("{}: {}", s, t.as_ref().map(spell).unwrap_or_default()))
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

/// Collection-aggregation dispatch (`count`/`sum`/`keys`/`values`) or the
/// generic "member access not yet supported" poison: the residual of every
/// receiver-type handler of [`member_access_by_receiver_type`].
///
/// Not to be hoisted ahead of the type-directed dispatch. The aggregation check
/// is name-directed but not order-independent: `structRef.count` /
/// `traitObj.count` / a non-`ValueRef` `typeParam.count` must resolve via their
/// own handler (StructureMemberNotFound / projection / poison), not through the
/// receiver-agnostic `Type::Int` arm below.
fn member_access_aggregation_or_unsupported(
    compiled_obj: CompiledExpr,
    member: &str,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    if COLLECTION_AGGREGATION_MEMBERS.contains(&member) {
        // A consumer of an existing poison, not a producer: propagate it rather
        // than emit a dead MethodCall (poison policy: poison.rs's module header).
        if compiled_obj.result_type.is_error() {
            return propagate_poison();
        }
        // Infer result type from method and object type.
        //
        // A receiver that is not the member's collection type is an error and
        // yields Type::Error. The poison short-circuit above means an
        // already-poisoned receiver never draws a second diagnostic here.
        let result_type = match member {
            // `count` is intentionally receiver-agnostic: Type::Int for any
            // receiver. The forall-count synthesis path (which builds collection
            // sizes over structure subs) relies on this arm being unconditional,
            // and a receiver may only become a collection at runtime (e.g. a
            // TraitObject whose concrete kind is unknown statically).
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
            // Unreachable: the COLLECTION_AGGREGATION_MEMBERS check above admits only
            // the names with an arm. The debug_assert catches drift between the
            // const and this match; a release build degrades to an error diagnostic
            // rather than an ICE.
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
        // Already poisoned: the root cause was reported at the producer.
        if compiled_obj.result_type.is_error() {
            return propagate_poison();
        }
        make_poison_literal(
            diagnostics,
            Diagnostic::error(format!("member access not yet supported: .{}", member))
                .with_label(DiagnosticLabel::new(span, "unsupported")),
        )
    }
}

/// The fn-body declaration-order rule (PRD stdlib-namespace D-8).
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
    // Exhaustive over `Type`, with no `_` arm (PRD
    // docs/prds/v0_6/compiler-type-hygiene.md §7.4, INV-COMP-1): a new variant
    // fails to compile here until its author decides its MemberAccess semantics.
    //
    // Every variant appears in exactly one arm, so arm order cannot change which
    // handler fires, and an already-poisoned receiver (`Type::Error`, in the tail
    // arm) never reaches a special handler.
    //
    // Collection aggregation is not an arm of its own; see
    // `member_access_aggregation_or_unsupported`.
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
        // No special receiver semantics: an aggregation member resolves, and
        // every other member is the generic unsupported-member poison.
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
/// A datum-trait receiver (`let roll : CylindricalFeature = body`) is refused
/// first: it holds a geometry handle, not a `StructureInstance`, so a field
/// projection off it would evaluate to undef.
///
/// Purpose-subject reflection runs next. Its guard requires a
/// `Type::StructureRef(_)`, so any other `TraitObject` receiver falls through to
/// the `StructureInstance` field projection, which handles both receiver types.
/// Every path returns before the trailing `debug_assert!`, which catches a
/// caller that invokes this fn for any other receiver type.
fn member_access_on_structure_like(
    compiled_obj: CompiledExpr,
    member: &str,
    scope: &CompilationScope,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    if DatumTrait::of_type(&compiled_obj.result_type).is_some() {
        return resolve_datum_projection_or_poison(compiled_obj, member, span, diagnostics);
    }

    // ── Purpose-subject member access ──
    //
    // Fires for `subject.member` where `subject` is a purpose param of a
    // structure type, outside entity scope.
    //
    // The `!scope.is_entity_scope` guard keeps it out of entity bodies:
    // `param material : Material` in a structure registers `material` as
    // Type::StructureRef("Material"), and without the guard `material.density`
    // would silently emit a ref to a cell that does not exist. Purpose scopes
    // have is_entity_scope=false (`traits::compile_purpose`); entity scopes set
    // it (`entity::compile_entity`).
    //
    // `purpose_param_root` answers only for names registered through
    // `register_purpose_param`, so any other name in a purpose scope takes the
    // ordinary member-access path.
    //
    // Stamp invariant (docs/prds/v0_6/purposes-completion.md §4.1, C1): the
    // member ref's entity is `"<purpose>::<param>"`, e.g.
    // `"lightweight::subject"`, so each param's refs are disjoint in a
    // multi-param purpose. Activation remaps each stamp to the entity bound to
    // that param.
    if let CompiledExprKind::ValueRef(ref id) = compiled_obj.kind
        && matches!(&compiled_obj.result_type, Type::StructureRef(_))
        && id.entity == scope.entity_name
        && !scope.is_entity_scope
        && let Some(param_root) = scope.purpose_param_root(&id.member)
    {
        if let Some(query_kind) = ReflectiveQueryKind::from_member_name(member) {
            // A placeholder that `Engine::activate_purpose` replaces with a
            // `ListLiteral` of `ValueRef`s built from
            // `CompiledPurpose.resolved_queries`, so that
            // `forall p in subject.params: determined(p)` ranges over the bound
            // entity's admitted cells instead of holding vacuously. The element
            // type stays `List<Real>` until activation reads each cell's own type.
            // Rationale: `docs/notes/purpose-reflective-aggregation.md`.
            return CompiledExpr::purpose_reflective_aggregation(
                id.member.clone(),
                query_kind,
                Type::List(Box::new(Type::dimensionless_scalar())),
            );
        } else {
            // Regular member access (e.g., `subject.mass`). A subject of a named
            // structure type is validated against that structure's template. The
            // wildcard "Structure" and any other kind with no template of its name
            // (e.g. "Occurrence") bind at activation and have nothing to validate
            // against, so they pass through.
            let struct_name = match &compiled_obj.result_type {
                Type::StructureRef(name) => name.clone(),
                _ => unreachable!("outer guard ensures StructureRef"),
            };
            if struct_name != WILDCARD_STRUCTURE_KIND
                && let Some(registry) = scope.template_registry
                && let Some(template) = registry.get(struct_name.as_str())
            {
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
                // A purpose subject is an external view of the bound structure, so a
                // `priv` member read through it is refused exactly like an external
                // `obj.member`. `resolve_hop` decides what counts as private; this site
                // decides only what to do about it. An unknown member or an
                // indeterminate receiver is not `PrivateMember`.
                if let Err(err @ member_path::MemberPathError::PrivateMember { .. }) =
                    member_path::resolve_hop(&compiled_obj.result_type, member, scope)
                    && let Some(diagnostic) = err.to_diagnostic(span)
                {
                    return make_poison_literal(diagnostics, diagnostic);
                }
            }
            let stamp_entity = format!("{}::{}", id.entity, param_root);
            let member_id = ValueCellId::new(&stamp_entity, member);
            // A purpose cannot type its subject's members at compile time.
            // TypeParam makes the comparison guard
            // (`emit_comparison_operand_diagnostics`) return early; a dimensionless
            // fallback would raise a false mismatch on
            // `subject.a - subject.b > 0mm`.
            return CompiledExpr::value_ref(
                member_id,
                Type::TypeParam("StructureMember".to_string()),
            );
        }
    }

    // ── StructureInstance field projection ──
    //
    // `.member` projects the field out of the runtime
    // `Value::StructureInstance`, in chains like
    // `self.primary.material.youngs_modulus`. It lowers to an `IndexAccess` with
    // a string-literal key, whose eval arm reads `fields[member]`.
    //
    // The static type is the field's declared type, read from the structure's
    // template in `scope.template_registry`. A `TraitObject`'s concrete type is
    // not statically known, so it falls back to `Type::dimensionless_scalar()`, a
    // permissive type under which the chain neither cascades nor is rejected; the
    // runtime value is whatever the field holds.
    if !compiled_obj.result_type.is_error()
        && let Type::StructureRef(struct_name) | Type::TraitObject(struct_name) =
            &compiled_obj.result_type
    {
        // A fn-body receiver typed as a same-module structure declared below the fn
        // has no template yet. Checked before the permissive registry-miss fallback
        // and the datum/priv branches below, so a `priv` member of a later-declared
        // structure is never silently readable.
        if matches!(&compiled_obj.result_type, Type::StructureRef(_))
            && let Some(diagnostic) = later_declared_structure_error(scope, struct_name, span)
        {
            return make_poison_literal(diagnostics, diagnostic);
        }
        let template = scope
            .template_registry
            .and_then(|r| r.get(struct_name.as_str()));
        let resolved = template.and_then(|t| {
            t.value_cells
                .iter()
                .find(|vc| vc.id.member == *member)
                .map(|vc| vc.cell_type.clone())
        });

        // Only a concrete, non-wildcard StructureRef whose template is known is
        // refused for a missing member, below. A TraitObject or a registry miss
        // keeps the permissive dimensionless type. So does a port or sub name:
        // `resolved` reads value_cells only, and the access returns
        // `Value::Undef` at runtime (StructureInstanceData.fields excludes
        // ports and subs).
        let member_known = template.is_some_and(|t| template_has_member(t, member));
        // An intrinsic self-datum projection on a sub-instance ref (`a.frame`,
        // `a.origin`, `a.xy_plane`, …). These are not declared members of the
        // sub's structure, but every `StructureRef` carries the identity-frame
        // datums (the datum-projection table's `ReceiverKind::StructureAnchor`
        // rows). It lowers to the same `IndexAccess` shape a declared member uses
        // below, which `reify-eval`'s `decode_operand` decodes as a sub datum for
        // the relate-solve (e.g. `ground(a)` → `fasten(a.frame, self.frame)`).
        // Checked before the "no member" poison; a declared member of the same
        // name shadows the datum.
        if !member_known
            && let DatumProjectionResolution::Resolved(datum_type) =
                datum_projection_result_type(&compiled_obj.result_type, member)
        {
            let key = CompiledExpr::literal(Value::String(member.to_string()), Type::String);
            return CompiledExpr::index_access(compiled_obj, key, datum_type);
        }
        // A `priv` member (param, sub or port, including a param nested in a
        // guarded block) is hidden from an external `obj.member`. Internal
        // references never reach this point: `self.member` and bare names resolve
        // in the entity-scope branch of expr.rs's
        // `compile_expr_guarded_with_expected_inner`.
        //
        // This must run before the StructureMemberNotFound check below:
        // `template_has_member` does not scan `guarded_groups`, so a priv member
        // of a guarded block would otherwise be reported as unknown.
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

    // Unreachable: the only caller, `member_access_by_receiver_type`, dispatches
    // here for a StructureRef or a TraitObject alone, and every path above
    // returns. The debug_assert catches a guard above narrowed past that; a
    // release build degrades to the shared poison tail rather than an ICE.
    debug_assert!(
        false,
        "member_access_on_structure_like called with a receiver that is neither \
         StructureRef nor TraitObject: {:?}",
        compiled_obj.result_type
    );
    member_access_aggregation_or_unsupported(compiled_obj, member, span, diagnostics)
}

/// `<param>.<member>` where the receiver's static type is a still-unresolved
/// `Type::TypeParam` (the pre-monomorphization path).
///
/// Returns `TypeParamMemberNotInBound` or a flat `ValueRef` when the receiver
/// is itself a `ValueRef`. Any other receiver falls through to the shared
/// aggregation/poison tail: the flat key needs the receiver's own member name.
fn member_access_on_type_param(
    compiled_obj: CompiledExpr,
    member: &str,
    scope: &CompilationScope,
    span: reify_core::SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> CompiledExpr {
    // Monomorphization rewrites a resolved type param to a StructureRef, which
    // takes the structure path. This one runs inside the auto-type-param search
    // loop, where the receiver's cell holds no
    // `StructureInstance` yet, so an `IndexAccess` on it would evaluate to
    // `Undef`. The search seeds the flat key
    // `ValueCellId::new(param_member, field)` instead (`param_type_member` in
    // auto_type_param.rs), so the node must be a `ValueRef` with exactly that
    // key.
    //
    // SOUNDNESS CONTRACT: this branch never returns a node whose `result_type`
    // is `Type::TypeParam(_)` and never synthesizes a permissive placeholder
    // type. When no bound trait declares `member`, it is refused below.
    let Type::TypeParam(param_name) = &compiled_obj.result_type else {
        unreachable!("member_access_on_type_param called with a non-TypeParam receiver")
    };
    // The receiver's `.member` is the flat key's entity component.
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
            return CompiledExpr::value_ref(
                ValueCellId::new(receiver_member, member.to_string()),
                member_type,
            );
        } else {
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
    member_access_aggregation_or_unsupported(compiled_obj, member, span, diagnostics)
}

/// Shared `Resolved`/`Unavailable`/`Ambiguous` handling for a resolved datum-
/// projection member lookup, lowering to a `MethodCall` or the matching
/// typed-rejection poison.
///
/// Each caller guards entry with its own receiver-kind condition:
/// - `member_access_on_datum`: `DatumMember::from_name(member).is_some()`;
/// - `member_access_on_feature`: `!COLLECTION_AGGREGATION_MEMBERS.contains`;
/// - `member_access_on_structure_like`: a `DatumTrait` receiver, for any
///   member. The projection table has no trait-object rows, so that caller
///   always gets the `Unavailable` rejection.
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
            // A datum-trait let is only a relation operand. Where the geometry
            // let it names has the projection, teach that spelling.
            if DatumTrait::of_type(&compiled_obj.result_type).is_some()
                && matches!(
                    datum_projection_result_type(&Type::Geometry, member),
                    DatumProjectionResolution::Resolved(_)
                )
            {
                message.push_str(&format!(
                    "; it is only a relation operand, so project off the geometry let it \
                     names, as in `body.{member}`"
                ));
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
    // A recognized datum-projection member (a `DatumMember`) is typed and
    // lowered by the projection table (`reify_ir::datum_projection`, through
    // `datum_projection.rs`'s typing view) under the "implicit projection iff
    // unique" rule. `Point` has no datum projections, so every such member is a
    // typed rejection. A valid projection becomes a `MethodCall` with no args,
    // which eval dispatches by name on the datum value; the projection names are
    // disjoint from count/sum/keys/values.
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
    // A feature receiver — `Type::Geometry` (a realized solid) or a topology
    // selection — projects to the datum its trait bundle carries
    // (`feature.axis : Axis`, `.plane : Plane`, `.point : Point3<Length>`,
    // `.dir : Direction`). A geometry or selector has no other member-access
    // semantics, so every member that is not an aggregation is a projection
    // attempt, and an unrecognized one (`feature.foo`) is a typed rejection
    // rather than the generic "unsupported" poison.
    //
    // The node shape is the datum receivers', but the eval is kernel-backed: the
    // pure `eval_datum_projection` returns `None` for a `Value::GeometryHandle` /
    // `Value::Selector`, and `reify-eval`'s geometry_ops post-process patches the
    // cell.
    if !COLLECTION_AGGREGATION_MEMBERS.contains(&member) {
        return resolve_datum_projection_or_poison(compiled_obj, member, span, diagnostics);
    }
    member_access_aggregation_or_unsupported(compiled_obj, member, span, diagnostics)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod member_access_completeness_canary;
