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
//! * **Prefix rule.** Before a pulled-ahead entity compiles, every local entity
//!   declared above it compiles first, except its own pull-chain ancestors, so
//!   it sees every template a source-order compile showed it.
//! * **Recursive sub structures** (one side of a cycle is necessarily compiled
//!   before the other) keep the forward-declared path, on the cycle's back edge
//!   only.
//! * **Every other declaration keeps its source position**, so a fn body still
//!   compiles where it is declared (PRD stdlib-namespace D-8) and
//!   `fn_decl_index` stays aligned. One residual: a fn declared between a pull
//!   origin and the entity it pulls compiles after that entity (so treats it as
//!   declared above), and the entity sees the fn's signature stub, so omitting
//!   a template-dependent default of that fn draws `FnDefaultNotYetAvailable`.
//! * **Purpose-nested structures are scheduled like top-level ones**, ranked
//!   at their position inside the purpose and compiled at their purpose's
//!   ambient-default scope; a purpose yields no step of its own.
//! * **`CompiledModule::templates` keeps declaration order**:
//!   [`PassSchedule::restore_declaration_order`] undoes the compile order.

use std::collections::HashMap;

use reify_ast::{
    Declaration, MemberDecl, OccurrenceDef, StructureDef, TypeExprKind, walk_all_member_bodies,
};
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
        // The source-order slots the walk visits: an entity's index, or a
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
        let sub_targets = entities
            .iter()
            .map(|e| local_sub_targets(e.members(), &entity_index))
            .collect();

        let mut walk = Walk {
            entities: &entities,
            sub_targets,
            state: vec![VisitState::Unvisited; entities.len()],
            steps: Vec::with_capacity(declarations.len()),
        };
        for slot in slots {
            match slot {
                Slot::Entity(e) => walk.visit(e),
                Slot::Declaration(decl) => walk.steps.push(PassStep::Declaration(decl)),
            }
        }

        PassSchedule {
            steps: walk.steps,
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

/// The local entities `members` names as sub targets, in member order: a
/// sub's `structure_name` or any top-level named type argument of it (a
/// keyed sub's element type), over every member body the AST nests.
///
/// A deliberate superset of the Sub pre-pass's element-type rule: an extra
/// edge can only move a compile earlier.
fn local_sub_targets(members: &[MemberDecl], entity_index: &HashMap<&str, usize>) -> Vec<usize> {
    let mut targets = Vec::new();
    walk_all_member_bodies(members, &mut |member| {
        let MemberDecl::Sub(sub) = member else {
            return;
        };
        let type_arg_names = sub.type_args.iter().filter_map(|t| match &t.kind {
            TypeExprKind::Named { name, .. } => Some(name.as_str()),
            _ => None,
        });
        for name in std::iter::once(sub.structure_name.as_str()).chain(type_arg_names) {
            targets.extend(entity_index.get(name).copied());
        }
    });
    targets
}

/// One source-order position of the walk.
enum Slot<'a> {
    Entity(usize),
    Declaration(&'a Declaration),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Unvisited,
    OnStack,
    Done,
}

/// The depth-first walk that emits each entity after what it needs.
struct Walk<'s, 'a> {
    entities: &'s [ScheduledEntity<'a>],
    sub_targets: Vec<Vec<usize>>,
    state: Vec<VisitState>,
    steps: Vec<PassStep<'a>>,
}

impl Walk<'_, '_> {
    fn visit(&mut self, entity: usize) {
        if self.state[entity] != VisitState::Unvisited {
            return;
        }
        self.state[entity] = VisitState::OnStack;
        // The prefix rule: everything declared above compiles first.
        for above in 0..entity {
            self.visit(above);
        }
        for target in self.sub_targets[entity].clone() {
            self.visit(target);
        }
        self.state[entity] = VisitState::Done;
        self.steps.push(PassStep::Entity(self.entities[entity]));
    }
}

#[cfg(test)]
mod tests;
