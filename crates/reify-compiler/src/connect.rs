use std::collections::{HashMap, HashSet};

use reify_core::{
    ConstraintNodeId, ContentHash, Diagnostic, DiagnosticCode, DiagnosticLabel, SourceSpan, Type,
    ValueCellId,
};
use reify_ir::{CompiledExpr, CompiledFunction, StructuralReason, Value};

use crate::expr::{compile_expr, extract_auto_free};
use crate::pending_bound_check::PendingBoundCheck;
use crate::port_path::{Endpoint, EndpointTarget};
use crate::scope::CompilationScope;
use crate::scope::sub_facts::SubFacts;
use crate::trait_bounds::trait_satisfies;
use crate::types::{
    CompiledConnection, CompiledConstraint, CompiledPort, CompiledTrait, GuardState,
    SubComponentDecl, ValueCellDecl, ValueCellKind, Visibility,
};

/// Check if an expression is an ad-hoc selector.
fn is_ad_hoc_selector(expr: &reify_ast::Expr) -> bool {
    matches!(&expr.kind, reify_ast::ExprKind::AdHocSelector { .. })
}

/// Auto-match port members between two pre-looked-up ports when no explicit port_mappings given.
///
/// Conditions for auto-matching:
/// 1. Both compiled ports must be `Some` (own-entity ports that exist in the context).
///    The caller resolves them with `own_compiled_port`, which is `None` for any endpoint
///    that is not an own port and for an own port that was not found (undefined-port
///    error will have been emitted by the caller).
/// 2. Both ports must share the same `type_name` (same trait).
/// 3. All Param/Auto members on both sides must match by name (all-or-nothing).
///
/// Returns:
/// - Identity mappings `[(name, name), ...]` sorted alphabetically when all members match.
/// - Empty vec when either port is `None`, traits differ, or members are unmatched.
///   In the unmatched case a Warning diagnostic is emitted.
pub(crate) fn auto_match_port_members(
    left_compiled: Option<&CompiledPort>,
    right_compiled: Option<&CompiledPort>,
    diagnostics: &mut Vec<Diagnostic>,
    span: SourceSpan,
) -> Vec<(String, String)> {
    use std::collections::BTreeSet;

    // Skip if either port is not found (undefined port error already emitted by caller)
    let (left_compiled, right_compiled) = match (left_compiled, right_compiled) {
        (Some(l), Some(r)) => (l, r),
        _ => return Vec::new(),
    };

    // Only auto-match when both ports implement the same trait
    if left_compiled.type_name != right_compiled.type_name {
        return Vec::new();
    }

    // Extract raw member names (strip "{port_name}." prefix) for Param/Auto members only
    let extract_members = |port: &CompiledPort| -> BTreeSet<String> {
        let prefix = format!("{}.", port.name);
        port.members
            .iter()
            .filter(|m| matches!(m.kind, ValueCellKind::Param | ValueCellKind::Auto { .. }))
            .filter_map(|m| m.id.member.strip_prefix(&prefix).map(|s| s.to_string()))
            .collect()
    };

    let left_names = extract_members(left_compiled);
    let right_names = extract_members(right_compiled);

    if left_names != right_names {
        // Collect unmatched names from each side
        let only_left: Vec<_> = left_names.difference(&right_names).cloned().collect();
        let only_right: Vec<_> = right_names.difference(&left_names).cloned().collect();

        let mut msg = format!(
            "port members do not match between '{}' and '{}' (same trait '{}'); \
             consider using explicit mapping {{ left_member -> right_member }}",
            left_compiled.name, right_compiled.name, left_compiled.type_name
        );
        if !only_left.is_empty() {
            msg.push_str(&format!("; unmatched on left: {}", only_left.join(", ")));
        }
        if !only_right.is_empty() {
            msg.push_str(&format!("; unmatched on right: {}", only_right.join(", ")));
        }

        diagnostics.push(
            Diagnostic::warning(msg)
                .with_label(DiagnosticLabel::new(span, "unmatched port members")),
        );
        return Vec::new();
    }

    // All members match — produce sorted identity mappings
    left_names
        .into_iter()
        .map(|name| (name.clone(), name))
        .collect()
}

/// Check if a source port direction is forward-compatible with a destination port direction.
pub(crate) fn is_forward_compatible(
    source: reify_core::PortDirection,
    dest: reify_core::PortDirection,
) -> bool {
    use reify_core::PortDirection::*;
    matches!(
        (source, dest),
        (Out, In) | (Out, Bidi) | (Bidi, In) | (Bidi, Bidi) | (Bidi, Out) | (In, Bidi)
    )
}

/// A deferred connect-param `auto` / `auto(free)` registration raised when the
/// **connector type is forward-declared** (parent structure compiled before
/// the connector's structure).
///
/// During `compile_connection`, `ctx.scope.template_registry` holds the
/// prelude ctor view overlaid with only the local templates declared above (via
/// `name_env::overlay_local_templates`): the local templates of every kind
/// compiled so far. `phase_entities` walks declarations in source order, so a connector
/// type declared later is not there yet. When the connector type is
/// forward-declared, the lookup returns `None` — but this is NOT a "no such
/// param" error: the connector structure may well have that param once
/// compiled. Deferring via this struct lets the post-pass
/// `phase_connect_auto_params` re-run the lookup against the fully-populated
/// template registry and push the scoped `ValueCellDecl` (or emit a genuine
/// "no such param" error if the param is truly absent).
///
/// `connector_name` (e.g. `"__connector_0"`) is captured at enqueue time
/// because `connector_index` is a per-entity counter incremented as each
/// connector sub is created during `compile_connection`, and cannot be
/// recomputed in the post-pass.
///
/// Mirrors `PendingSubOverrideAuto` (entity.rs) in structure and lifecycle.
pub(crate) struct PendingConnectAutoParam {
    /// Name of the parent structure that declares the `connect` (e.g. `"E"`).
    pub(crate) parent_entity_name: String,
    /// Synthetic connector sub-component name (e.g. `"__connector_0"`).
    pub(crate) connector_name: String,
    /// Name of the connector structure being instantiated (e.g. `"Conn7"`).
    pub(crate) connector_type: String,
    /// Name of the connect param bound to `auto` (e.g. `"gain"`).
    pub(crate) param_name: String,
    /// `false` = strict `auto`; `true` = `auto(free)`.
    pub(crate) free: bool,
    /// Span of the `auto` / `auto(free)` expression in source; used for error labels.
    pub(crate) span: SourceSpan,
}

/// Accumulated outputs from connection compilation.
pub(crate) struct ConnectAccumulator<'a> {
    pub(crate) constraints: &'a mut Vec<CompiledConstraint>,
    pub(crate) constraint_index: &'a mut u32,
    pub(crate) connections: &'a mut Vec<CompiledConnection>,
    pub(crate) sub_components: &'a mut Vec<SubComponentDecl>,
    pub(crate) connector_index: &'a mut u32,
    /// The parent structure's value cells. For each connect param bound to
    /// `auto`/`auto(free)` whose connector type is already in the template
    /// registry and declares that param, `compile_connection` pushes one scoped
    /// `ValueCellKind::Auto { free }` cell with id
    /// `ValueCellId("<entity>.__connector_N", "<param>")` (a duplicate param warns
    /// and the first assignment wins; a param the connector type does not declare
    /// is an error and pushes nothing). A forward-declared connector type goes to
    /// `pending_connect_auto_params` instead.
    pub(crate) value_cells: &'a mut Vec<ValueCellDecl>,
    /// Sink for deferred connect-param `auto` registrations raised when the
    /// connector type is forward-declared. Drained by the post-pass
    /// `phase_connect_auto_params` (task 4903).
    pub(crate) pending_connect_auto_params: &'a mut Vec<PendingConnectAutoParam>,
    /// Sink for the deferred constructor check of each non-`auto` connector
    /// block entry: one `PendingBoundCheck::CtorNamedArg` per entry, drained by
    /// the post-pass `phase_pending_bound_checks` against the complete template
    /// registry, so a forward-declared connector type is checked too.
    pub(crate) pending_bound_checks: &'a mut Vec<PendingBoundCheck>,
}

/// Read-only context for compiling connections.
pub(crate) struct ConnectContext<'a> {
    pub(crate) entity_name: &'a str,
    pub(crate) ports: &'a [CompiledPort],
    pub(crate) scope: &'a CompilationScope<'a>,
    pub(crate) enum_defs: &'a crate::type_resolution::EnumTable<'a>,
    pub(crate) functions: &'a [CompiledFunction],
    /// Trait registry for transitive LocatedPort checking.
    pub(crate) trait_registry: &'a HashMap<String, &'a CompiledTrait>,
}

/// Per-statement inputs for compiling a single connection.
pub(crate) struct ConnectInput<'a> {
    pub(crate) left_expr: &'a reify_ast::Expr,
    pub(crate) operator: reify_ast::ConnectOp,
    pub(crate) right_expr: &'a reify_ast::Expr,
    pub(crate) connector_type: Option<&'a str>,
    pub(crate) params: &'a [(String, reify_ast::Expr)],
    pub(crate) port_mappings: &'a [(String, String)],
    pub(crate) span: SourceSpan,
    /// The enclosing `forall` declaration's span when this connection is one
    /// element of a resolved `forall` elaboration, else `None`. Carried onto
    /// each queued `PendingBoundCheck::CtorNamedArg` as its dedup window.
    pub(crate) forall_decl: Option<SourceSpan>,
}

/// Resolve a connect endpoint to the DECLARED direction of the port it names.
///
/// By the endpoint's [`EndpointTarget`]:
/// * `OwnPort` — `p`, or `self.p`, which names the same port; read from
///   `ctx.ports`. Writing the dot buys no escape from this check, nor from the
///   undefined-port check in `report_undefined_endpoints`.
/// * `NamedMember` / `ElementMember` with one member — a port on a sub
///   (`sub.p`) or on one element of a collection or keyed sub (`vents[0].inlet`,
///   `vents["intake"].inlet`, the `forall` element). Read from the sub's
///   record (`SubFacts::port_direction`), which the entity Sub pre-pass filled
///   from the sub's resolved child template and keys on the SUB name: every
///   element shares the sub's child template.
/// * `Element`, which names no port, and any deeper member path — `None`.
///
/// `None` means "this compile cannot see the port's declaration", NOT "the
/// direction is Bidi". Callers must decline to check on `None`. Three cases
/// resolve to `None` today and are left as silent passes deliberately:
///   * A child structure declared LATER in the module is not yet in
///     `compiled_templates` when the parent compiles, so the Sub pre-pass never
///     recorded its ports. Closing this needs a deferred post-pass over the
///     fully-populated registry, which would either duplicate the direction
///     match across two phases or move the check to a point where the
///     `connect_compat_*` literal is already baked and hashed. Deferred to
///     #7374; `compile_connect_dotted_child_declared_later_unchecked` pins
///     today's behaviour so the order-dependence cannot change unobserved.
///   * A dotted endpoint naming a NON-port member (measured: `connect e1.w ->
///     e2.w` where `w` is a param) compiles clean today. Diagnosing it is a
///     separate question about what a connect endpoint may legally denote, and
///     erroring here would break sub-of-sub endpoint refs. A name the child
///     declares as nothing at all is NOT a silent pass: `names_undefined_port`
///     reports it (#7880).
///   * A MATCH-ARM sub whose arms disagree about a port's direction, or one of
///     whose arms has an unresolvable child structure. Every arm declares the
///     same sub NAME, so the pre-pass folds the arms to their intersection and
///     drops the contested port rather than answering with whichever arm
///     happened to compile last — see `cluster_port_directions` in
///     `scope/sub_facts.rs`. Arms that AGREE resolve normally and are checked.
fn endpoint_direction(
    ctx: &ConnectContext,
    endpoint: &Endpoint,
) -> Option<reify_core::PortDirection> {
    match endpoint.target() {
        EndpointTarget::OwnPort(port) => find_own_port(ctx, port).map(|p| p.direction),
        EndpointTarget::NamedMember { root: sub, members }
        | EndpointTarget::ElementMember { sub, members } => {
            let [port] = members.as_slice() else {
                return None;
            };
            ctx.scope.sub_facts(sub)?.port_direction(port)
        }
        EndpointTarget::Element => None,
    }
}

/// Whether a connect endpoint names nothing that exists.
///
/// * An own port (`p`, `self.p`) that is not one of this entity's ports.
/// * An element with no port below it (`vents[0]`): it is not a port.
/// * A member hung off a root that is not declared (see `names_declared_root`):
///   `ghost.outlet`, `ghost[0].outlet`, or `s.end` where `s` is a `let`.
/// * A member below a declared sub or a sub's element that the sub's resolved
///   child does not declare (#7880). A sub with no declared member names
///   (`SubFacts::declared_member_names` is `None`) is NOT a finding — its child
///   is not resolvable here, so the endpoint is left unchecked. A member of an own
///   port (`p.d`) is left unchecked too.
fn names_undefined_port(ctx: &ConnectContext, endpoint: &Endpoint) -> bool {
    match endpoint.target() {
        EndpointTarget::OwnPort(port) => !is_own_port(ctx, port),
        EndpointTarget::Element => true,
        EndpointTarget::NamedMember { root, members } => {
            !names_declared_root(ctx, root, true) || names_undeclared_member(ctx, root, members)
        }
        EndpointTarget::ElementMember { sub, members } => {
            !names_declared_root(ctx, sub, false) || names_undeclared_member(ctx, sub, members)
        }
    }
}

/// Whether `root` is declared on this entity: any sub, or, when
/// `may_be_own_port`, one of the entity's own ports.
///
/// Reads what the entity pre-pass records (sub records, `port_names`), which
/// cover the whole entity before any connect compiles, so a sub whose child is
/// declared later in the module (#7374), a trait-typed sub and a match-arm
/// cluster are all declared, whatever their resolution.
fn names_declared_root(ctx: &ConnectContext, root: &str, may_be_own_port: bool) -> bool {
    ctx.scope.sub_facts(root).is_some() || (may_be_own_port && ctx.scope.port_names.contains(root))
}

/// Whether `sub`'s resolved child declares no member named by a one-member
/// path (#7880); `false` whenever the child or the path is not checkable here.
fn names_undeclared_member(ctx: &ConnectContext, sub: &str, members: &[String]) -> bool {
    let [member] = members else {
        return false;
    };
    ctx.scope
        .sub_facts(sub)
        .and_then(SubFacts::declared_member_names)
        .is_some_and(|declared| !declared.contains(member))
}

/// Desugar a `chain` statement's elements into one (source, destination)
/// endpoint pair per hop, applying the spec §6.2 default-port rule.
///
/// Both places a `chain` is desugared — an entity member, and a `forall` body
/// after its bound variable is substituted — route through here, so the rule
/// has one implementation rather than one per site.
///
/// An element plays two roles in a multi-hop chain: destination of the hop that
/// arrives at it, and source of the hop that leaves it. Resolving it once per
/// ROLE — `In` as a destination, `Out` as a source — is what makes a chain
/// longer than two elements direction-valid: `chain a -> b -> c` becomes
/// `a.out -> b.in` and `b.out -> c.in`, never `a.out -> b.in` followed by the
/// `b.in -> c.in` that reading `b` one way in both roles would produce.
///
/// A hop is emitted only when BOTH of its endpoints resolved, so a §6.2 failure
/// yields exactly one precise diagnostic rather than that plus a downstream
/// "undefined port" from `compile_connection`. Both endpoints are always
/// attempted, so an element whose port cannot be inferred is reported in each
/// role it fails in.
///
/// Whether an element denotes ONE occurrence is a property of the element, not
/// of a role, so it is settled once per element before any hop is resolved: an
/// unindexed collection is reported once, however many hops it sits in.
pub(crate) fn chain_hops(
    ctx: &ConnectContext,
    elements: &[reify_ast::Expr],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<(reify_ast::Expr, reify_ast::Expr)> {
    use reify_core::PortDirection::{In, Out};
    let one_occurrence: Vec<bool> = elements
        .iter()
        .map(|elem| denotes_one_occurrence(ctx, elem, diagnostics))
        .collect();
    elements
        .windows(2)
        .zip(one_occurrence.windows(2))
        .filter_map(|(pair, ok)| {
            let source = if ok[0] {
                resolve_chain_endpoint(ctx, &pair[0], Out, diagnostics)
            } else {
                None
            };
            let dest = if ok[1] {
                resolve_chain_endpoint(ctx, &pair[1], In, diagnostics)
            } else {
                None
            };
            source.zip(dest)
        })
        .collect()
}

/// The sub a chain element names, in one of the two shapes §6.2 inference acts
/// on.
enum ChainElementSub<'a> {
    /// A bare `Ident`: `p1`.
    Bare(&'a str),
    /// An `IndexAccess` directly under an `Ident`: `vents[0]`, `vents["intake"]`.
    Indexed(&'a str),
}

/// Classify a chain element by the sub it names. Every other shape is `None`:
/// a `MemberAccess` (`sub.port`, `vents[0].inlet`) has already named its port,
/// and an `AdHocSelector` cannot be resolved by inference.
fn chain_element_sub(elem: &reify_ast::Expr) -> Option<ChainElementSub<'_>> {
    match &elem.kind {
        reify_ast::ExprKind::Ident(sub) => Some(ChainElementSub::Bare(sub)),
        reify_ast::ExprKind::IndexAccess { object, .. } => match &object.kind {
            reify_ast::ExprKind::Ident(sub) => Some(ChainElementSub::Indexed(sub)),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a chain element denotes at most one occurrence, reporting the one
/// shape that does not: a bare name of a collection or keyed sub, which denotes
/// N occurrences, so the port inference would pick belongs to none of them.
///
/// An own port of the enclosing entity is exempt: own ports take precedence
/// over a same-named sub (see `resolve_chain_endpoint`).
fn denotes_one_occurrence(
    ctx: &ConnectContext,
    elem: &reify_ast::Expr,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let Some(ChainElementSub::Bare(sub)) = chain_element_sub(elem) else {
        return true;
    };
    if !names_whole_collection(ctx, sub) {
        return true;
    }
    diagnostics.push(
        Diagnostic::error(format!(
            "chain element '{sub}' names a whole collection, not one occurrence; \
             chain its elements, e.g. 'forall v in {sub}: chain v -> ...'"
        ))
        .with_code(DiagnosticCode::ChainElementNotAnOccurrence)
        .with_label(DiagnosticLabel::new(
            elem.span,
            "names a collection, not one occurrence",
        )),
    );
    false
}

/// Resolve one chain element in one role to the endpoint expression the hop
/// should connect, per spec §6.2: an element naming ONE occurrence of a sub
/// becomes that sub's unique port usable in `needed`.
///
/// Everything else is handed back verbatim for `compile_connection` to judge,
/// so this function never duplicates a diagnostic that already has a home:
///
/// * an element that already names its port, or that falls outside the
///   endpoint grammar (`compile_connection` owns "invalid port reference");
/// * an own port of the enclosing entity — own ports take precedence over a
///   same-named sub, since inferring would silently repoint an existing chain;
/// * an indexer on a sub that is not a collection or keyed sub — `p1[0]` names
///   no occurrence, and inferring `p1[0].outlet` would emit a hop to a node
///   that does not exist;
/// * a bare collection name, which `chain_hops` has already refused — checked
///   again here so this function never infers for one on its own;
/// * a sub with no port facts (`SubFacts::port_directions` is `None`) — "not
///   resolvable at this point in the compile", covering a typo and a child
///   declared later in the module (#7374), where the silent pass is deliberate.
///
/// Usability is TIERED, not a union: a port declared in `needed` wins
/// outright, and only when the sub declares none does a `bidi` port — which
/// `is_forward_compatible` accepts in either role — become a candidate. A
/// union would make the common `in`/`out`/`bidi` sub ambiguous, though §6.2
/// reads it as having exactly one port per direction.
///
/// Zero or several usable ports is the §6.2 failure: it names what was
/// actually found and sends the author to the dotted form, leaving the
/// endpoint unresolved so `chain_hops` drops the hop.
fn resolve_chain_endpoint(
    ctx: &ConnectContext,
    elem: &reify_ast::Expr,
    needed: reify_core::PortDirection,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<reify_ast::Expr> {
    let Some(endpoint) = Endpoint::written(elem) else {
        return Some(elem.clone());
    };
    let name = endpoint.name();
    let sub = match chain_element_sub(elem) {
        Some(ChainElementSub::Bare(sub))
            if !is_own_port(ctx, sub) && !names_many_occurrences(ctx, sub) =>
        {
            sub
        }
        Some(ChainElementSub::Indexed(sub)) if names_many_occurrences(ctx, sub) => sub,
        _ => return Some(elem.clone()),
    };
    let Some(child_ports) = ctx.scope.sub_facts(sub).and_then(SubFacts::port_directions) else {
        return Some(elem.clone());
    };
    let declared_in = |wanted: reify_core::PortDirection| -> Vec<&str> {
        child_ports
            .iter()
            .filter(|(_, dir)| **dir == wanted)
            .map(|(port, _)| port.as_str())
            .collect()
    };
    let mut candidates = declared_in(needed);
    if candidates.is_empty() {
        candidates = declared_in(reify_core::PortDirection::Bidi);
    }
    let dir = needed.as_str();
    let found = match candidates.as_slice() {
        [port] => {
            return Some(reify_ast::Expr {
                kind: reify_ast::ExprKind::MemberAccess {
                    object: Box::new(elem.clone()),
                    member: (*port).to_string(),
                },
                span: elem.span,
            });
        }
        [] => format!("has no port usable as '{dir}'"),
        several => format!(
            "has several ports usable as '{dir}' ({})",
            several.join(", ")
        ),
    };
    diagnostics.push(
        Diagnostic::error(format!(
            "chain element '{name}' {found}; name the port explicitly on that element, \
             e.g. '{name}.<port>'"
        ))
        .with_code(DiagnosticCode::ChainPortNotUnique)
        .with_label(DiagnosticLabel::new(
            elem.span,
            format!("no unique port usable as '{dir}'"),
        )),
    );
    None
}

/// Whether `sub` names a sub-component that denotes MANY occurrences — a
/// `List<T>` collection or a `Keyed<T>` map — rather than exactly one.
///
/// Both maps must be consulted: keyed subs have `is_collection == false` and
/// are therefore absent from `collection_sub_names`, living in `keyed_sub_keys`
/// instead.
fn names_many_occurrences(ctx: &ConnectContext, sub: &str) -> bool {
    ctx.scope.collection_sub_names.contains(sub) || ctx.scope.keyed_sub_keys.contains_key(sub)
}

/// Whether `name`, written bare in a `chain` element or as the root of a
/// `connect` endpoint, denotes many occurrences rather than one: it names a
/// collection or keyed sub and no own port, since own ports take precedence
/// over a same-named sub.
fn names_whole_collection(ctx: &ConnectContext, name: &str) -> bool {
    !is_own_port(ctx, name) && names_many_occurrences(ctx, name)
}

/// The enclosing entity's own port declared as `name`.
fn find_own_port<'c>(ctx: &'c ConnectContext, name: &str) -> Option<&'c CompiledPort> {
    ctx.ports.iter().find(|p| p.name == name)
}

/// Whether `name` is one of the enclosing entity's own ports.
fn is_own_port(ctx: &ConnectContext, name: &str) -> bool {
    find_own_port(ctx, name).is_some()
}

/// The `CompiledPort` an own-port endpoint (`p` or `self.p`) denotes on THIS
/// entity; `None` for every other [`EndpointTarget`], and for an own name that
/// is not one of the entity's ports. Member auto-matching and the
/// asymmetric-LocatedPort check read the whole port here.
fn own_compiled_port<'c>(ctx: &'c ConnectContext, endpoint: &Endpoint) -> Option<&'c CompiledPort> {
    match endpoint.target() {
        EndpointTarget::OwnPort(port) => find_own_port(ctx, port),
        _ => None,
    }
}

/// What the endpoint checks concluded about one connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EndpointCheck {
    /// An endpoint denotes no single occurrence, so the connect is not
    /// compiled: no connection, no `connect_compat_*` constraint.
    Refused,
    /// The connect is compiled, its `connect_compat_*` constraint carrying
    /// this direction verdict.
    Directions(bool),
}

/// The endpoint checks every connect gets, wherever it is compiled: each
/// endpoint denotes one occurrence, names something that exists, and the two
/// declared directions suit the operator.
///
/// A whole-collection endpoint refuses the connect before the other checks
/// run, so the author gets the one precise remedy, as `chain_hops` does. An
/// endpoint whose declaration this compile cannot see passes the direction
/// check (see `endpoint_direction`).
pub(crate) fn check_connect_endpoints(
    ctx: &ConnectContext,
    left: &Endpoint,
    operator: reify_ast::ConnectOp,
    right: &Endpoint,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> EndpointCheck {
    if report_whole_collection_endpoints(ctx, left, right, span, diagnostics) {
        return EndpointCheck::Refused;
    }
    report_undefined_endpoints(ctx, left, right, span, diagnostics);
    EndpointCheck::Directions(directions_compatible(
        ctx,
        left,
        operator,
        right,
        span,
        diagnostics,
    ))
}

/// Report each endpoint, left then right, that dots a member onto a whole
/// collection or keyed sub (`vents.outlet`), returning whether any did.
fn report_whole_collection_endpoints(
    ctx: &ConnectContext,
    left: &Endpoint,
    right: &Endpoint,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let mut refused = false;
    for endpoint in [left, right] {
        if let EndpointTarget::NamedMember { root, members } = endpoint.target()
            && names_whole_collection(ctx, root)
        {
            diagnostics.push(
                Diagnostic::error(format!(
                    "connect endpoint '{}' names a whole collection, not one occurrence; \
                     connect its elements, e.g. 'forall v in {root}: connect v.{} ...'",
                    endpoint.name(),
                    members.join(".")
                ))
                .with_code(DiagnosticCode::ConnectEndpointNotAnOccurrence)
                .with_label(DiagnosticLabel::new(
                    span,
                    "names a collection, not one occurrence",
                )),
            );
            refused = true;
        }
    }
    refused
}

/// Report each endpoint, left then right, that names nothing that exists — see
/// `names_undefined_port`.
fn report_undefined_endpoints(
    ctx: &ConnectContext,
    left: &Endpoint,
    right: &Endpoint,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for endpoint in [left, right] {
        if names_undefined_port(ctx, endpoint) {
            diagnostics.push(
                Diagnostic::error(format!(
                    "undefined port '{}' in connect statement",
                    endpoint.name()
                ))
                .with_label(DiagnosticLabel::new(span, "undefined port")),
            );
        }
    }
}

/// Whether the endpoints' declared directions suit `operator`, reporting the
/// mismatch when they do not.
///
/// Directions are resolved more widely than the own-entity `CompiledPort`: a
/// port on a sub or a sub's element has no `CompiledPort` here, but its
/// declared direction is still knowable.
fn directions_compatible(
    ctx: &ConnectContext,
    left: &Endpoint,
    operator: reify_ast::ConnectOp,
    right: &Endpoint,
    span: SourceSpan,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let left_dir = endpoint_direction(ctx, left);
    let right_dir = endpoint_direction(ctx, right);
    match operator {
        reify_ast::ConnectOp::Forward => {
            match (left_dir, right_dir) {
                (Some(l), Some(r)) => {
                    if is_forward_compatible(l, r) {
                        true
                    } else {
                        diagnostics.push(
                            Diagnostic::error(format!(
                                "incompatible port directions for connect: {:?} -> {:?}",
                                l, r
                            ))
                            .with_label(DiagnosticLabel::new(span, "incompatible directions")),
                        );
                        false
                    }
                }
                // An endpoint whose port declaration this compile cannot see.
                _ => true,
            }
        }
        reify_ast::ConnectOp::Reverse => match (left_dir, right_dir) {
            (Some(l), Some(r)) => {
                if is_forward_compatible(r, l) {
                    true
                } else {
                    diagnostics.push(
                        Diagnostic::error(format!(
                            "incompatible port directions for connect: {:?} <- {:?}",
                            l, r
                        ))
                        .with_label(DiagnosticLabel::new(span, "incompatible directions")),
                    );
                    false
                }
            }
            _ => true,
        },
        reify_ast::ConnectOp::Bidirectional => match (left_dir, right_dir) {
            (Some(l), Some(r)) => {
                if l == reify_core::PortDirection::Bidi && r == reify_core::PortDirection::Bidi {
                    true
                } else {
                    diagnostics.push(
                            Diagnostic::error(format!(
                                "bidirectional connect requires both ports to be bidi, got {:?} <-> {:?}",
                                l, r
                            ))
                            .with_label(DiagnosticLabel::new(span, "both ports must be bidi")),
                        );
                    false
                }
            }
            _ => true,
        },
    }
}

/// A source-written connect endpoint, or `None` after reporting one outside
/// the endpoint grammar.
fn written_endpoint(expr: &reify_ast::Expr, diagnostics: &mut Vec<Diagnostic>) -> Option<Endpoint> {
    let endpoint = Endpoint::written(expr);
    if endpoint.is_none() {
        diagnostics.push(
            Diagnostic::error("invalid port reference in connect statement")
                .with_label(DiagnosticLabel::new(expr.span, "unsupported expression")),
        );
    }
    endpoint
}

/// Compile a single connection (from connect statement or chain desugaring).
pub(crate) fn compile_connection(
    ctx: &ConnectContext,
    input: &ConnectInput,
    diagnostics: &mut Vec<Diagnostic>,
    acc: &mut ConnectAccumulator,
) {
    let operator = input.operator;
    let span = input.span;
    let connector_type = input.connector_type;
    let params = input.params;
    let port_mappings = input.port_mappings;
    let Some(left) = written_endpoint(input.left_expr, diagnostics) else {
        return;
    };
    let Some(right) = written_endpoint(input.right_expr, diagnostics) else {
        return;
    };

    // Hoist the own-entity port lookups once — they feed `auto_match_port_members`
    // and the asymmetric-LocatedPort check, which need the whole `CompiledPort`
    // and are deliberately own-entity-only.
    let left_compiled = own_compiled_port(ctx, &left);
    let right_compiled = own_compiled_port(ctx, &right);

    let EndpointCheck::Directions(compatible) =
        check_connect_endpoints(ctx, &left, operator, &right, span, diagnostics)
    else {
        return;
    };

    // Asymmetric LocatedPort check: warn when exactly one side of a connection
    // satisfies LocatedPort (directly or via refinement chain). Sub-component
    // endpoints are skipped because they cannot be resolved to a CompiledPort in
    // the current entity scope; `self.p` is the entity's own port like bare `p`.
    {
        let left_type = left_compiled.map(|p| p.type_name.as_str());
        let right_type = right_compiled.map(|p| p.type_name.as_str());

        // NOTE: this check only works for trait-typed ports. Ports declared with a
        // structure type (or a built-in type) won't be found in the trait_registry,
        // so trait_satisfies returns false for them — no warning is emitted even if
        // the structure conforms to LocatedPort via a separate trait declaration.
        // This is a known limitation acceptable for the current use-cases.
        if let (Some(lt), Some(rt)) = (left_type, right_type) {
            let mut visited_l = HashSet::new();
            let mut visited_r = HashSet::new();
            let left_located = trait_satisfies(
                lt,
                reify_core::LOCATED_PORT_TRAIT,
                ctx.trait_registry,
                &mut visited_l,
            );
            let right_located = trait_satisfies(
                rt,
                reify_core::LOCATED_PORT_TRAIT,
                ctx.trait_registry,
                &mut visited_r,
            );

            if left_located != right_located {
                let (located_port, located_type, unlocated_port, unlocated_type) = if left_located {
                    (left.name(), lt, right.name(), rt)
                } else {
                    (right.name(), rt, left.name(), lt)
                };
                diagnostics.push(
                    Diagnostic::warning(format!(
                        "asymmetric LocatedPort: port \"{}\" ({}) satisfies LocatedPort but port \"{}\" ({}) does not \
                         — frame alignment constraint will not be generated",
                        located_port, located_type, unlocated_port, unlocated_type,
                    ))
                    .with_label(DiagnosticLabel::new(span, "asymmetric spatial frame")),
                );
            }
        }
    }

    // Create compatibility constraint
    let compat_id = ConstraintNodeId::new(ctx.entity_name, *acc.constraint_index);
    let compat_expr = CompiledExpr::literal(Value::Bool(compatible), Type::Bool);
    acc.constraints.push(CompiledConstraint {
        id: compat_id.clone(),
        label: Some(format!("connect_compat_{}_{}", left.name(), right.name())),
        expr: compat_expr,
        domain: None,
        optimized_target: None,
        span,
        arg_bindings: Vec::new(),
    });
    *acc.constraint_index += 1;

    // Handle connector sub-entity
    let connector_sub = if let Some(conn_type) = connector_type {
        let connector_name = format!("__connector_{}", *acc.connector_index);
        *acc.connector_index += 1;

        // Filter out `auto`/`auto(free)` params — those become scoped Auto cells
        // in the parent's value_cells (loop below); the Undef literal they would
        // otherwise compile to must not be the arg-map source of truth.
        //
        // Each remaining entry is a named constructor argument of `conn_type`:
        // queue its deferred name-then-type check in the same pass, anchored at
        // the entry's value (task 8125). An `auto` entry is name-checked by its
        // own `connect` diagnostic below, so it is never queued here.
        let mut compiled_args: Vec<(String, CompiledExpr)> = Vec::new();
        for (name, expr) in params {
            if extract_auto_free(expr).is_some() {
                continue;
            }
            let compiled = compile_expr(expr, ctx.scope, ctx.enum_defs, ctx.functions, diagnostics);
            acc.pending_bound_checks
                .push(PendingBoundCheck::CtorNamedArg {
                    target_name: conn_type.to_string(),
                    arg_name: name.clone(),
                    compiled_arg: compiled.clone(),
                    span: expr.span,
                    forall_decl: input.forall_decl,
                });
            compiled_args.push((name.clone(), compiled));
        }

        // Connect-param auto bindings (task 3810/ε step-6):
        // For each `(name, expr)` in `params` where the value is `auto`/`auto(free)`,
        // look up the param's declared type from the connector template's value_cells
        // and push a scoped ValueCellDecl into the parent's value_cells under
        // `ValueCellId("<entity>.__connector_N", "<param>")`.
        // The 3806/γ generic eval precedence guards (reify-eval's
        // `InsertPolicy::KeepExisting` in `graph/cell_contributions.rs`, and the
        // `DeterminacyState::Auto` skip in `unfold::elaborate_child_params_only`)
        // fire for ANY parent-owned scoped Auto cell, so no eval changes are needed.
        //
        // Duplicate-id guard (amend, task 3810): mirrors the duplicate-auto guards
        // of the sub paren-form auto-args loop and the body-form
        // `spec_param_overrides` loop in `entity::compile_entity`: if the same
        // param appears twice in the connect block
        // (e.g. `gain = auto\n gain = auto`), emit a warning and first-wins.
        for (param_name, param_expr) in params {
            let Some(free) = extract_auto_free(param_expr) else {
                continue;
            };
            // Three-case lookup (task 4903), mirroring the sub paren-form
            // auto-args lookup in `entity::compile_entity`, which defers its
            // Case 1 through `PendingSubOverrideAuto`:
            //
            // Case 1 — connector type not yet in the (incremental)
            //   template_registry: forward-declared. Defer to the post-pass
            //   `phase_connect_auto_params` so a connector type declared AFTER
            //   the referencing structure still resolves. Emit NO error here.
            //
            // Case 2 — connector type present but the param is genuinely
            //   absent: a compiled structure's value_cells are complete, so
            //   this is a real "no such param" error.
            //
            // Case 3 — connector type present and the param found: push the
            //   scoped Auto `ValueCellDecl` inline (original behavior).
            match ctx.scope.template_registry.and_then(|r| r.get(conn_type)) {
                None => {
                    // Case 1: forward-declared connector type — defer.
                    acc.pending_connect_auto_params
                        .push(PendingConnectAutoParam {
                            parent_entity_name: ctx.entity_name.to_string(),
                            connector_name: connector_name.clone(),
                            connector_type: conn_type.to_string(),
                            param_name: param_name.clone(),
                            free,
                            span: param_expr.span,
                        });
                }
                Some(tmpl) => {
                    let cell_type = tmpl
                        .value_cells
                        .iter()
                        .find(|vc| vc.id.member == param_name.as_str())
                        .map(|vc| vc.cell_type.clone());
                    let Some(cell_type) = cell_type else {
                        // Case 2: connector type present, param genuinely absent.
                        diagnostics.push(
                            Diagnostic::error(format!(
                                "connect `auto` param `{param_name}`: \
                                 no such param in connector type `{conn_type}`",
                            ))
                            .with_label(DiagnosticLabel::new(
                                param_expr.span,
                                "unknown connector param",
                            )),
                        );
                        continue;
                    };
                    // Case 3: connector type present, param found — push inline.
                    let scoped_entity = format!("{}.{}", ctx.entity_name, connector_name);
                    let scoped_id = ValueCellId::new(&scoped_entity, param_name.as_str());
                    if acc.value_cells.iter().any(|c| c.id == scoped_id) {
                        diagnostics.push(
                            Diagnostic::warning(format!(
                                "connect param `{param_name}`: duplicate auto; first assignment wins",
                            ))
                            .with_label(DiagnosticLabel::new(
                                param_expr.span,
                                "this param is a duplicate; it will be ignored",
                            )),
                        );
                    } else {
                        acc.value_cells.push(ValueCellDecl {
                            id: scoped_id,
                            kind: ValueCellKind::Auto { free },
                            visibility: Visibility::Public,
                            is_aux: false,
                            cell_type,
                            default_expr: None,
                            solver_hints: vec![],
                            span: param_expr.span,
                        });
                    }
                }
            }
        }

        let mut conn_hash = ContentHash::of_str(conn_type)
            .combine(ContentHash::of(&[operator.as_u8()]))
            .combine(ContentHash::of_str(left.name()))
            .combine(ContentHash::of_str(right.name()));
        for (_, expr) in &compiled_args {
            conn_hash = conn_hash.combine(expr.content_hash);
        }

        acc.sub_components.push(SubComponentDecl {
            name: connector_name.clone(),
            structure_name: conn_type.to_string(),
            visibility: Visibility::Private,
            args: compiled_args,
            type_args: vec![],
            is_collection: false,
            keyed_members: Vec::new(),
            keyed_member_overrides: Vec::new(),
            count_cell: None,
            guard_state: GuardState::None,
            pose: None,
            // Synthetic connector subs carry no `at auto` spec (ζ, task 4386).
            auto_pose: None,
            is_aux: false,
            span,
            content_hash: conn_hash,
        });

        Some(connector_name)
    } else {
        None
    };

    // Determine effective port mappings: explicit takes priority; otherwise auto-match.
    // Auto-matching is only attempted when directions are compatible, and only between
    // own-entity endpoints (`p` / `self.p`): a sub-member endpoint has no `CompiledPort`
    // here, so `auto_match_port_members` declines it.
    // Skipping when incompatible avoids a misleading "members do not match" warning when the
    // real problem is direction incompatibility.
    let effective_mappings = if port_mappings.is_empty() {
        if compatible {
            auto_match_port_members(left_compiled, right_compiled, diagnostics, span)
        } else {
            Vec::new() // direction error already emitted; skip auto-match
        }
    } else {
        port_mappings.to_vec()
    };

    let frame_constraint =
        if is_ad_hoc_selector(input.left_expr) && is_ad_hoc_selector(input.right_expr) {
            compile_frame_alignment(ctx, input, left.name(), right.name(), diagnostics, acc)
        } else {
            None
        };

    acc.connections.push(CompiledConnection {
        left_port: left.into_name(),
        operator,
        right_port: right.into_name(),
        connector_sub,
        compatibility_constraint: compat_id,
        port_mappings: effective_mappings,
        frame_constraint,
        span,
    });
}

/// The frame alignment of a connect with ad-hoc selectors on both sides: each
/// selector compiles to a Frame(3), and the constraint asks that they coincide.
/// An alignment [`StructuralReason::prove`] shows can never be verified is
/// refused with `E_CONSTRAINT_INERT` instead of generated.
fn compile_frame_alignment(
    ctx: &ConnectContext,
    input: &ConnectInput,
    left_port: &str,
    right_port: &str,
    diagnostics: &mut Vec<Diagnostic>,
    acc: &mut ConnectAccumulator,
) -> Option<ConstraintNodeId> {
    let left_frame = compile_expr(
        input.left_expr,
        ctx.scope,
        ctx.enum_defs,
        ctx.functions,
        diagnostics,
    );
    let right_frame = compile_expr(
        input.right_expr,
        ctx.scope,
        ctx.enum_defs,
        ctx.functions,
        diagnostics,
    );
    let frame_eq = CompiledExpr::binop(reify_ir::BinOp::Eq, left_frame, right_frame, Type::Bool);
    let label = format!("frame_align_{left_port}_{right_port}");

    if let Some(reason) = StructuralReason::prove(&frame_eq) {
        diagnostics.push(
            Diagnostic::error(format!(
                "E_CONSTRAINT_INERT: the frame alignment `{label}` this connect would generate \
                 can never be verified, so it is not generated: {reason}; write the connect \
                 without its @face/@edge selectors"
            ))
            .with_code(DiagnosticCode::ConstraintInert)
            .with_label(DiagnosticLabel::new(
                input.span,
                "this frame alignment can never be verified",
            )),
        );
        return None;
    }

    let fc_id = ConstraintNodeId::new(ctx.entity_name, *acc.constraint_index);
    acc.constraints.push(CompiledConstraint {
        id: fc_id.clone(),
        label: Some(label),
        expr: frame_eq,
        domain: None,
        optimized_target: None,
        span: input.span,
        arg_bindings: Vec::new(),
    });
    *acc.constraint_index += 1;
    Some(fc_id)
}
