//! The order the unified pass (`entities_phase::phase_entities`) compiles
//! declarations in.
//!
//! A structure's local sub targets compile BEFORE it. `compile_entity`'s Sub
//! pre-pass fills a sub's member maps (types, realization names, port
//! directions, declared member names, assoc-fn keys, match-arm clusters) only
//! from an already-compiled child template; a target compiled later leaves the
//! sub "forward-declared", and a read of one of its members took the optimistic
//! cross-sub-geometry path: a value read lowered as a geometry realization,
//! silently (tasks 5903 / 6960).
//!
//! * **Order.** Entities compile in the earliest order by declaration rank in
//!   which every local sub target compiles before the entity that subs it,
//!   unless the two share a sub cycle; a sub cycle keeps source order. So a
//!   sub is left forward-declared only when its target shares a sub cycle with
//!   it and is declared after it, as in a source-order compile, or the target
//!   is not a local entity. With no forward reference the order is source
//!   order. An entity compiles after one declared below it only while it waits
//!   for a sub target, and is then absent from that entity's constructor view
//!   (`name_env::overlay_local_templates`), as a later-declared entity is in a
//!   source-order compile.
//! * **Every other declaration keeps its source position**, so a fn body still
//!   compiles where it is declared (PRD stdlib-namespace D-8) and
//!   `fn_decl_index` stays aligned. One residual: a fn declared between the
//!   entity that subs a later target and that target compiles after the
//!   target (so treats it as declared above), and the target sees the fn's
//!   signature stub, so omitting a template-dependent default of that fn draws
//!   `FnDefaultNotYetAvailable`.
//! * **Purpose-nested structures are scheduled like top-level ones**, ranked
//!   at their position inside the purpose and compiled at their purpose's
//!   ambient-default scope; a purpose yields no step of its own.
//! * **`CompiledModule::templates` keeps declaration order**:
//!   [`PassSchedule::restore_declaration_order`] undoes the compile order.

use std::collections::{BTreeSet, HashMap};

use reify_ast::{Declaration, MemberDecl, OccurrenceDef, StructureDef, walk_all_member_bodies};
use reify_core::SourceSpan;

use crate::entity_def_ref::EntityDefRef;
use crate::types::{EntityKind, TopologyTemplate};

/// One step of the unified pass.
pub(crate) enum PassStep<'a> {
    /// A declaration that is not a structure, occurrence or purpose, at its
    /// source position.
    Declaration(&'a Declaration),
    /// A first-defined structure or occurrence, top-level or purpose-nested,
    /// in dependency-aware order.
    Entity(ScheduledEntity<'a>),
}

/// A structure or occurrence the pass compiles.
#[derive(Clone, Copy)]
pub(crate) struct ScheduledEntity<'a> {
    def: EntityDef<'a>,
    /// The enclosing purpose, for a purpose-nested structure: the scope its
    /// ambient defaults resolve at. `None` at file scope.
    purpose: Option<&'a str>,
}

#[derive(Clone, Copy)]
enum EntityDef<'a> {
    Structure(&'a StructureDef),
    Occurrence(&'a OccurrenceDef),
}

impl<'a> ScheduledEntity<'a> {
    /// The entities `decl` defines, in source order: itself for a structure or
    /// occurrence, its nested structures for a purpose.
    fn defined_by(decl: &'a Declaration) -> Vec<Self> {
        let top_level = |def| ScheduledEntity { def, purpose: None };
        match decl {
            Declaration::Structure(s) => vec![top_level(EntityDef::Structure(s))],
            Declaration::Occurrence(o) => vec![top_level(EntityDef::Occurrence(o))],
            // SINGLE-LEVEL ASSUMPTION: the grammar allows `structure_definition`
            // only one level under `purpose_member` (purpose-within-purpose
            // nesting is not in the grammar), so `p.name` is the purpose a
            // nested structure's ambient defaults resolve at (DD6
            // innermost-wins, task 4639). If deeper nesting were ever added,
            // `p.name` would only be the immediately-enclosing purpose and a
            // structure two levels deep would resolve at the wrong scope. This
            // is the invariant's owner; keep it in sync with grammar.js.
            Declaration::Purpose(p) => p
                .structures
                .iter()
                .map(|s| ScheduledEntity {
                    def: EntityDef::Structure(s),
                    purpose: Some(p.name.as_str()),
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The enclosing purpose of a purpose-nested structure; `None` at file
    /// scope.
    pub(crate) fn purpose(&self) -> Option<&'a str> {
        self.purpose
    }

    pub(crate) fn name(&self) -> &'a str {
        match self.def {
            EntityDef::Structure(s) => &s.name,
            EntityDef::Occurrence(o) => &o.name,
        }
    }

    pub(crate) fn kind(&self) -> EntityKind {
        match self.def {
            EntityDef::Structure(_) => EntityKind::Structure,
            EntityDef::Occurrence(_) => EntityKind::Occurrence,
        }
    }

    pub(crate) fn entity_ref(&self) -> EntityDefRef<'a> {
        match self.def {
            EntityDef::Structure(s) => EntityDefRef::from(s),
            EntityDef::Occurrence(o) => EntityDefRef::from(o),
        }
    }

    fn span(&self) -> SourceSpan {
        match self.def {
            EntityDef::Structure(s) => s.span,
            EntityDef::Occurrence(o) => o.span,
        }
    }

    fn members(&self) -> &'a [MemberDecl] {
        match self.def {
            EntityDef::Structure(s) => &s.members,
            EntityDef::Occurrence(o) => &o.members,
        }
    }
}

/// The unified pass's steps, plus each compiled template's declaration rank.
pub(crate) struct PassSchedule<'a> {
    steps: Vec<PassStep<'a>>,
    declaration_rank: HashMap<&'a str, usize>,
}

impl<'a> PassSchedule<'a> {
    /// Schedule `declarations`. `is_first_def` decides whether a structure or
    /// occurrence is the first definition of its name; one that is not is
    /// skipped, as the pass skips it.
    pub(crate) fn build(
        declarations: &'a [Declaration],
        is_first_def: impl Fn(&str, SourceSpan) -> bool,
    ) -> Self {
        // The first-defined local entities, top-level and purpose-nested, in
        // source order: index = rank.
        let mut entities: Vec<ScheduledEntity<'a>> = Vec::new();
        // The source-order slots: an entity's index, or a
        // passthrough declaration.
        let mut slots: Vec<Slot<'a>> = Vec::with_capacity(declarations.len());
        // Every template the pass compiles, by name, in declaration order.
        let mut declaration_rank: HashMap<&'a str, usize> = HashMap::new();
        for decl in declarations {
            if matches!(
                decl,
                Declaration::Structure(_) | Declaration::Occurrence(_) | Declaration::Purpose(_)
            ) {
                // A duplicate definition is skipped; a purpose yields no step
                // (its defaults are collected before the pass, and the purpose
                // itself is compiled after it, by `phase_purposes`).
                for e in ScheduledEntity::defined_by(decl) {
                    if is_first_def(e.name(), e.span()) {
                        let next = declaration_rank.len();
                        declaration_rank.entry(e.name()).or_insert(next);
                        slots.push(Slot::Entity(entities.len()));
                        entities.push(e);
                    }
                }
            } else {
                slots.push(Slot::Declaration(decl));
            }
        }

        let entity_index: HashMap<&str, usize> = entities
            .iter()
            .enumerate()
            .rev()
            .map(|(i, e)| (e.name(), i))
            .collect();
        let sub_targets: Vec<Vec<usize>> = entities
            .iter()
            .map(|e| local_sub_targets(e.members(), &entity_index))
            .collect();

        let order = compile_order(&sub_targets);
        let mut position = vec![0; entities.len()];
        for (pos, &e) in order.iter().enumerate() {
            position[e] = pos;
        }
        // An entity's slot emits the compile order up to and including it;
        // `emitted` counts the entries of `order` already emitted.
        let mut steps = Vec::with_capacity(declarations.len());
        let mut emitted = 0;
        for slot in slots {
            match slot {
                Slot::Entity(e) => {
                    while emitted <= position[e] {
                        steps.push(PassStep::Entity(entities[order[emitted]]));
                        emitted += 1;
                    }
                }
                Slot::Declaration(decl) => steps.push(PassStep::Declaration(decl)),
            }
        }

        PassSchedule {
            steps,
            declaration_rank,
        }
    }

    pub(crate) fn steps(&self) -> &[PassStep<'a>] {
        &self.steps
    }

    /// Sort `templates`, built in this schedule's compile order, back into
    /// declaration order. A template the schedule does not know sorts last.
    pub(crate) fn restore_declaration_order(&self, templates: &mut [TopologyTemplate]) {
        templates.sort_by_key(|t| {
            self.declaration_rank
                .get(t.name.as_str())
                .copied()
                .unwrap_or(usize::MAX)
        });
    }
}

/// The local entities `members` names as sub targets, in member order, over
/// every member body the AST nests. A sub's target is the name the Sub
/// pre-pass resolves a template for, [`reify_ast::SubDecl::element_structure_name`].
fn local_sub_targets(members: &[MemberDecl], entity_index: &HashMap<&str, usize>) -> Vec<usize> {
    let mut targets = Vec::new();
    walk_all_member_bodies(members, &mut |member| {
        if let MemberDecl::Sub(sub) = member {
            targets.extend(entity_index.get(sub.element_structure_name()).copied());
        }
    });
    targets
}

/// The order the entities compile in, as a permutation of their ranks: the
/// earliest by rank in which each entity compiles after its sub targets
/// outside its own sub cycle, and each sub cycle's members compile in rank
/// order.
fn compile_order(sub_targets: &[Vec<usize>]) -> Vec<usize> {
    let n = sub_targets.len();
    let sccs = crate::scc::strongly_connected_components(sub_targets);
    let mut component = vec![0; n];
    for (c, scc) in sccs.iter().enumerate() {
        for &e in scc {
            component[e] = c;
        }
    }

    // `waits_on[e]`: the entities that must compile before `e`.
    let mut waits_on: Vec<Vec<usize>> = sub_targets
        .iter()
        .enumerate()
        .map(|(e, targets)| {
            targets
                .iter()
                .copied()
                .filter(|&t| component[t] != component[e])
                .collect()
        })
        .collect();
    let mut last_member: Vec<Option<usize>> = vec![None; sccs.len()];
    for e in 0..n {
        if let Some(previous) = last_member[component[e]].replace(e) {
            waits_on[e].push(previous);
        }
    }

    // Kahn's algorithm, always taking the lowest-ranked ready entity.
    let mut unmet: Vec<usize> = Vec::with_capacity(n);
    let mut unblocks: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (e, waits) in waits_on.iter_mut().enumerate() {
        waits.sort_unstable();
        waits.dedup();
        unmet.push(waits.len());
        for &t in waits.iter() {
            unblocks[t].push(e);
        }
    }
    let mut ready: BTreeSet<usize> = (0..n).filter(|&e| unmet[e] == 0).collect();
    let mut order = Vec::with_capacity(n);
    while let Some(e) = ready.pop_first() {
        order.push(e);
        for &waiter in &unblocks[e] {
            unmet[waiter] -= 1;
            if unmet[waiter] == 0 {
                ready.insert(waiter);
            }
        }
    }

    let unscheduled: Vec<usize> = (0..n).filter(|&e| unmet[e] > 0).collect();
    assert!(
        order.len() == n && unscheduled.is_empty(),
        "invariant broken: compile-order constraints are acyclic (cross-cycle \
         sub targets follow the SCC condensation, in-cycle waits follow rank), \
         yet entities {unscheduled:?} were never scheduled",
    );
    order
}

/// One source-order position of the schedule.
enum Slot<'a> {
    Entity(usize),
    Declaration(&'a Declaration),
}

#[cfg(test)]
mod tests;
