//! What a scope knows about each `sub` it declares: the facts projected from
//! the sub's child `TopologyTemplate`, recorded once per sub by the entity
//! pre-pass and read through accessors.
//!
//! The fill and query methods live on [`super::CompilationScope`], which owns
//! the maps; this module holds the records and the pure template projections
//! they are built from. It imports downward only (`crate::types`,
//! `reify_core`), never its parent.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use reify_core::{PortDirection, Type};

use crate::types::{GuardedDeclGroup, TopologyTemplate};

/// Per-arm child-template member map for a match-arm cluster (task 2373).
///
/// `(structure_name, member_types)` where `member_types[m] = T` for that
/// arm's child template. Tracked as a tuple so each entry preserves both
/// the arm's structure name (for diagnostics) and its member typing.
pub type ArmMemberMap = (String, BTreeMap<String, Type>);

/// External-scope cluster entry (task 2373): the cluster definition plus
/// its per-arm member maps in arm-order. Used to typecheck
/// `<sub>.<cluster>.<inner>` access from outside a sub's structure.
pub type SubClusterEntry = (GuardedDeclGroup, Vec<ArmMemberMap>);

/// Everything the scope knows about one sub, keyed by sub name.
///
/// The absence ladder a reader walks:
///
/// * no record — the name is not a sub of this structure;
/// * a record whose [`Self::is_forward_declared`] holds — the sub's child
///   structure is not resolvable at this point in the compile (a target that
///   shares a read cycle with this structure and is declared after it — see
///   `compile_builder/pass_schedule.rs` — or one that is not a local structure
///   and names no template). Only its structure name is known;
/// * [`Self::port_directions`] / [`Self::declared_member_names`] `None` — no
///   connect check is possible against this sub (see [`SubPorts`]).
///
/// A record cannot hold member facts without a structure name. The two need
/// not come from the same declaration, though: the structure name is the
/// latest declaration's, while the member facts are the latest RESOLVED
/// declaration's (see [`Self::redeclare`]). So after a later unresolved
/// declaration of the same sub name — or a match-arm cluster whose last arm
/// is unresolvable — [`Self::structure_name`] names a structure that does not
/// own the recorded members or realizations.
#[derive(Debug, Clone)]
pub(crate) struct SubFacts {
    structure_name: String,
    /// `None` = forward-declared.
    resolved: Option<ResolvedSub>,
    /// Separate from `resolved` because a match-arm cluster none of whose arms
    /// resolves is forward-declared yet answers a present, EMPTY port map
    /// (see [`SubPorts::of_match_arm_cluster`]), which a connect chain reads
    /// differently from an absent one.
    ports: Option<SubPorts>,
}

impl SubFacts {
    /// A record for a sub declared as `structure_name`, holding whatever the
    /// declaration resolved.
    pub(super) fn declared(
        structure_name: &str,
        resolved: Option<ResolvedSub>,
        ports: Option<SubPorts>,
    ) -> Self {
        SubFacts {
            structure_name: structure_name.to_owned(),
            resolved,
            ports,
        }
    }

    /// A later declaration of the same sub name.
    ///
    /// It always renames the structure. It replaces the member facts and the
    /// port facts each only when it supplies them, so an unresolved later
    /// declaration never erases what an earlier resolved one recorded, and a
    /// match-arm arm (which supplies members, never ports) leaves the
    /// cluster's folded ports alone.
    pub(super) fn redeclare(
        &mut self,
        structure_name: &str,
        resolved: Option<ResolvedSub>,
        ports: Option<SubPorts>,
    ) {
        structure_name.clone_into(&mut self.structure_name);
        if resolved.is_some() {
            self.resolved = resolved;
        }
        if ports.is_some() {
            self.ports = ports;
        }
    }

    /// Replace the port facts: a match-arm cluster's fold over its arms.
    pub(super) fn set_ports(&mut self, ports: SubPorts) {
        self.ports = Some(ports);
    }

    /// The structure the sub was declared as: the element structure for a
    /// `Keyed<T>` sub, the last arm's for a match-arm cluster.
    pub(crate) fn structure_name(&self) -> &str {
        &self.structure_name
    }

    /// The sub's child structure is not resolvable here, so it has no member
    /// facts. Readers stay optimistic about its members rather than reporting
    /// them unknown.
    pub(crate) fn is_forward_declared(&self) -> bool {
        self.resolved.is_none()
    }

    /// The child's value members and their types; `None` when forward-declared.
    ///
    /// A `BTreeMap`, so iteration is lexicographic: bare collection-sub
    /// resolution, which picks the first member, is deterministic.
    pub(crate) fn member_types(&self) -> Option<&BTreeMap<String, Type>> {
        self.resolved.as_ref().map(|r| &r.member_types)
    }

    /// The type of one value member of the child.
    pub(crate) fn member_type(&self, member: &str) -> Option<&Type> {
        self.member_types()?.get(member)
    }

    /// `member` is a named realization of the child: a geometry let or
    /// geometry param, lowered as a `RealizationDecl`. A geometry LET has no
    /// value cell, so [`Self::member_type`] misses it while this holds; that
    /// is how a cross-sub geometry access is told from an unknown member.
    pub(crate) fn has_realization(&self, member: &str) -> bool {
        self.resolved
            .as_ref()
            .is_some_and(|r| r.realization_names.contains(member))
    }

    /// The child's declared port directions, for checking a dotted connect
    /// endpoint. `None` when no check is possible; see [`SubPorts`] for what
    /// a present map's misses mean.
    pub(crate) fn port_directions(&self) -> Option<&BTreeMap<String, PortDirection>> {
        self.ports.as_ref().map(|p| &p.directions)
    }

    /// The declared direction of one port of the child. A miss means "not
    /// resolvable here", never `Bidi`.
    pub(crate) fn port_direction(&self, port: &str) -> Option<PortDirection> {
        self.port_directions()?.get(port).copied()
    }

    /// Every member name the child declares; `None` when the child is not
    /// resolvable here. See [`SubPorts`].
    pub(crate) fn declared_member_names(&self) -> Option<&BTreeSet<String>> {
        self.ports.as_ref()?.declared_member_names.as_ref()
    }

    /// The match-arm clusters the child declares, each with its per-arm
    /// member maps, for typing `<sub>.<cluster>` and `<sub>.<cluster>.<inner>`
    /// from outside the child. Empty when there are none or the sub is
    /// forward-declared.
    pub(crate) fn match_arm_clusters(&self) -> &[SubClusterEntry] {
        self.resolved
            .as_ref()
            .map_or(&[], |r| r.match_arm_clusters.as_slice())
    }
}

/// The member facts of a sub whose child structure resolved.
#[derive(Debug, Clone)]
pub struct ResolvedSub {
    member_types: BTreeMap<String, Type>,
    /// `BTreeSet` for deterministic iteration, like `member_types`.
    realization_names: BTreeSet<String>,
    match_arm_clusters: Vec<SubClusterEntry>,
}

impl ResolvedSub {
    /// Member facts a caller projected from the child itself, with no
    /// match-arm clusters.
    pub fn new(member_types: BTreeMap<String, Type>, realization_names: BTreeSet<String>) -> Self {
        ResolvedSub {
            member_types,
            realization_names,
            match_arm_clusters: Vec::new(),
        }
    }

    /// A plain sub's member facts, including the child's own match-arm
    /// clusters. `resolve_arm` resolves each cluster arm's structure name to
    /// its template; an arm it cannot resolve gets an empty member map, and an
    /// arm that is not a structure an empty `("", {})` entry, so the per-arm
    /// entries stay aligned with the cluster's arms.
    pub(crate) fn of_child<'t>(
        child: &TopologyTemplate,
        resolve_arm: impl Fn(&str) -> Option<&'t TopologyTemplate>,
    ) -> Self {
        let match_arm_clusters = child
            .match_arm_groups
            .iter()
            .map(|group| {
                let per_arm = group
                    .arms
                    .iter()
                    .map(|arm| match &arm.arm_type {
                        Type::StructureRef(arm_struct) => (
                            arm_struct.clone(),
                            resolve_arm(arm_struct)
                                .map(member_type_map_from_template)
                                .unwrap_or_default(),
                        ),
                        _ => (String::new(), BTreeMap::new()),
                    })
                    .collect();
                (group.clone(), per_arm)
            })
            .collect();
        ResolvedSub {
            member_types: member_type_map_from_template(child),
            realization_names: realization_name_set_from_template(child),
            match_arm_clusters,
        }
    }

    /// One match-arm arm's member facts. An arm's sub records no nested
    /// clusters.
    pub(crate) fn of_arm_child(child: &TopologyTemplate) -> Self {
        ResolvedSub::new(
            member_type_map_from_template(child),
            realization_name_set_from_template(child),
        )
    }
}

/// The facts a dotted connect endpoint (`sub.port`) is checked against. Both
/// are read to REJECT source, so each answers only what is certain.
///
/// `directions`: a missing port means "this port's declaration is not
/// resolvable here": the named member is not a port (a name the child does
/// not declare at all is caught by `declared_member_names`), or it is a
/// match-arm cluster whose arms disagree about it. A miss is never `Bidi`;
/// a reader treats it as unknown and declines to check.
///
/// `declared_member_names`: `None` means do not check; a present set is
/// complete over what the child template records (a `port` inside the
/// child's `where { }` block is dropped from the template, so naming one
/// reads as undeclared).
#[derive(Debug, Clone)]
pub(crate) struct SubPorts {
    directions: BTreeMap<String, PortDirection>,
    declared_member_names: Option<BTreeSet<String>>,
}

impl SubPorts {
    /// A plain sub's resolved child: its ports and every name it declares.
    pub(crate) fn of_child(child: &TopologyTemplate) -> Self {
        SubPorts {
            directions: port_direction_map_from_template(child),
            declared_member_names: Some(declared_member_names_from_template(child)),
        }
    }

    /// A match-arm cluster's ports, given each arm's child (`None` for an
    /// arm whose child did not resolve or that is not a `sub`): directions
    /// are the INTERSECTION over the arms and declared names the UNION. See
    /// [`cluster_port_directions`] and [`cluster_declared_member_names`].
    pub(crate) fn of_match_arm_cluster(arm_children: &[Option<&TopologyTemplate>]) -> Self {
        SubPorts {
            directions: cluster_port_directions(arm_children),
            declared_member_names: cluster_declared_member_names(arm_children),
        }
    }
}

/// What the scope knows about a structure some sub is declared as, keyed by
/// structure name.
#[derive(Debug, Clone)]
pub(crate) struct StructureFacts {
    /// The traits the structure directly declares it conforms to.
    trait_bounds: Vec<String>,
    /// The `(declaring_trait, fn_name)` instance assoc fns it provides
    /// ([`assoc_fn_keys`]).
    assoc_fn_keys: HashSet<(String, String)>,
}

impl StructureFacts {
    pub(crate) fn of_template(template: &TopologyTemplate) -> Self {
        StructureFacts {
            trait_bounds: template.trait_bounds.clone(),
            assoc_fn_keys: assoc_fn_keys(template),
        }
    }

    pub(crate) fn trait_bounds(&self) -> &[String] {
        &self.trait_bounds
    }

    pub(crate) fn assoc_fn_keys(&self) -> &HashSet<(String, String)> {
        &self.assoc_fn_keys
    }
}

/// One arm of a match-arm cluster whose member is a `sub`: its sub name, the
/// structure it is declared as, and that structure's template when it
/// resolves.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MatchArmSub<'t> {
    pub(crate) sub_name: &'t str,
    pub(crate) structure_name: &'t str,
    pub(crate) child: Option<&'t TopologyTemplate>,
}

// ── Projections of a child template ──────────────────────────────────────

/// Build the `member_name → Type` map for a child `TopologyTemplate`: its
/// value cells.
///
/// Used for a sub's member types ([`ResolvedSub`]), for each arm of a
/// child's nested match-arm cluster, and by `compile_match_arm_decl_group`
/// for the per-arm member maps of the structure's own clusters, so a change
/// to the mapping (e.g. filtering hidden members) is applied once.
pub(crate) fn member_type_map_from_template(tmpl: &TopologyTemplate) -> BTreeMap<String, Type> {
    // GHR-γ (task 3605): after bypass retirement, geometry-typed params
    // (`param x : Solid = <geom>`) now produce a ValueCellDecl AND are included
    // here.  For non-collection subs, this means `self.<sub>.<geom-param>`
    // resolves through the normal `ValueRef` path (Type::Geometry cell) rather
    // than the `CrossSubGeometryRef` bypass — the bypass only fires for geometry
    // LETS which remain realization-only (no ValueCellDecl) and therefore still
    // miss in the sub's member types.
    //
    // PERMANENT ROUTING DECISION (ratified by task 4549, after GHR-γ/3605 and
    // GHR-δ/3606 both shipped):
    //
    // For **collection** subs, including geometry value cells means that bare
    // `self.<collection_sub>.<geom_param>` access intentionally emits the
    // "recommend indexed access" diagnostic rather than the geometry-specific
    // "not yet supported in v0.1" message.  This is the correct UX: a
    // collection sub has no single handle regardless of member type — the
    // actionable fix is always to pick a specific instance
    // (`<collection_sub>[i].<geom_param>`), which THEN surfaces the geometry
    // v0.1 limitation via the indexed-access branch.  Routing to the
    // geometry-specific message for bare access would be less actionable and
    // would degrade UX.
    //
    // The indexed-access branch (`bolts[0].body`) IS routed to the geometry-
    // specific diagnostic because it calls `try_emit_cross_sub_geometry` before
    // consulting the sub's member types — that ordering is intentional and tested.
    //
    // This routing is pinned by `collection_sub_bare_geometry_access_recommends_
    // indexed_access` (routing guard) and `collection_sub_indexed_geometry_access_
    // emits_specific_diagnostic` (indexed regression guard) in
    // `cross_sub_geometry_diagnostic_tests.rs`.
    tmpl.value_cells
        .iter()
        .map(|vc| (vc.id.member.clone(), vc.cell_type.clone()))
        .collect()
}

/// Collect the names of all named `RealizationDecl`s from a child `TopologyTemplate`.
///
/// Geometry-typed params (`param x : Solid = <geom>`) are lowered as BOTH a
/// `ValueCellDecl` (GHR-γ) AND a `RealizationDecl`.  Geometry lets
/// (`let x = box(...)`) are lowered as `RealizationDecl`s only (no value cell).
///
/// Geometry params appear in BOTH `member_type_map_from_template` output AND here.
/// Geometry lets appear here ONLY.  This lets `expr.rs` distinguish the cases:
/// - Solid param: [`SubFacts::member_type`] hits → `ValueRef` path.
/// - Geometry let: [`SubFacts::member_type`] misses but
///   [`SubFacts::has_realization`] holds → `CrossSubGeometryRef` path.
/// - Genuinely missing: neither → "unknown member" error.
fn realization_name_set_from_template(tmpl: &TopologyTemplate) -> BTreeSet<String> {
    tmpl.realizations
        .iter()
        .filter_map(|r| r.name.clone())
        .collect()
}

/// Build the `port_name → declared direction` map for a child `TopologyTemplate`,
/// so `connect.rs` can direction-check a DOTTED connect endpoint (`e1.p`), which
/// is invisible to the own-entity port list it would otherwise consult (task #7175).
///
/// Only declared ports are projected. A sub member that is not a port is simply
/// absent, which [`SubPorts`]' absence contract reads as "not resolvable", not as
/// a default direction.
fn port_direction_map_from_template(
    tmpl: &TopologyTemplate,
) -> BTreeMap<String, reify_core::PortDirection> {
    tmpl.ports
        .iter()
        .map(|p| (p.name.clone(), p.direction))
        .collect()
}

/// Collect every member name a child `TopologyTemplate` declares — ports,
/// value cells (params and lets), `where`-guarded members, named realizations,
/// subs and match-arm clusters — for [`SubFacts::declared_member_names`].
///
/// A sibling of `port_direction_map_from_template` /
/// `member_type_map_from_template`, but read to REJECT a dotted connect endpoint
/// (#7880), so it errs wide: over-inclusion only keeps a silent pass silent,
/// while under-inclusion is a false "undefined port" error. Fns and associated
/// types are deliberately excluded: they are not value-bearing members a connect
/// endpoint can denote.
fn declared_member_names_from_template(tmpl: &TopologyTemplate) -> BTreeSet<String> {
    tmpl.ports
        .iter()
        .map(|p| p.name.as_str())
        .chain(tmpl.all_value_cells().map(|vc| vc.id.member.as_str()))
        .chain(tmpl.realizations.iter().filter_map(|r| r.name.as_deref()))
        .chain(tmpl.sub_components.iter().map(|s| s.name.as_str()))
        .chain(tmpl.match_arm_groups.iter().map(|g| g.name.as_str()))
        .map(str::to_owned)
        .collect()
}

/// A match-arm cluster's port directions, given each arm's child template
/// (`None` for an arm whose child did not resolve): only what every arm
/// agrees on.
///
/// All arms of a cluster declare the same sub NAME, so they share one record.
/// Its member facts take the last resolved arm's answer, which is tolerable
/// for member TYPES, read to RESOLVE names. A direction is read to REJECT
/// source, so last-write-wins would turn a connect that is legal under the
/// selected arm into a hard error whenever the arms disagree.
///
/// The map is therefore the INTERSECTION over arms: a port survives only while
/// every arm declares it with the SAME direction, and a `None` arm empties the
/// map outright. Anything dropped falls back to [`SubPorts`]' absence
/// contract — "not resolvable here", hence unchecked — never to a default
/// direction.
fn cluster_port_directions(
    arm_children: &[Option<&TopologyTemplate>],
) -> BTreeMap<String, reify_core::PortDirection> {
    arm_children
        .iter()
        .map(|child| child.map_or_else(BTreeMap::new, port_direction_map_from_template))
        .reduce(|mut agreed, arm| {
            agreed.retain(|port, dir| arm.get(port) == Some(dir));
            agreed
        })
        .unwrap_or_default()
}

/// The member names a match-arm cluster declares, given each arm's child
/// template: the UNION over its arms, or `None` when any arm's child is
/// unresolvable.
///
/// The mirror image of `cluster_port_directions`' INTERSECTION: both are
/// read to REJECT source, so each fold keeps only what EVERY arm agrees is
/// wrong — a contested direction is dropped (unchecked), and a name any arm
/// declares is kept (not undeclared).
fn cluster_declared_member_names(
    arm_children: &[Option<&TopologyTemplate>],
) -> Option<BTreeSet<String>> {
    arm_children
        .iter()
        .try_fold(BTreeSet::new(), |mut names, child| {
            names.extend(declared_member_names_from_template((*child)?));
            Some(names)
        })
}

/// Collect the `(declaring_trait, fn_name)` keys of a conformer template's
/// instance associated functions — the exact set the post-entity registration
/// pass emits a per-conformer symbol for (task 3941 ζ).
///
/// Recorded per structure ([`StructureFacts`]) so the `TraitMethodCall`
/// dispatch arm can verify the receiver's conformer genuinely provides the
/// called assoc fn before lowering to its symbol (otherwise a non-conformance
/// lowers to an unregistered symbol → silent `Value::Undef`). Keyed by
/// `CompiledAssocFn.trait_name` (the declaring trait, resolved across
/// refinement chains by the conformance checker), so refinement-inherited
/// calls validate correctly.
fn assoc_fn_keys(template: &TopologyTemplate) -> HashSet<(String, String)> {
    template
        .assoc_fns
        .iter()
        .map(|af| (af.trait_name.clone(), af.fn_name.clone()))
        .collect()
}
