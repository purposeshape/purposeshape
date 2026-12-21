//! The order the unified pass (`entities_phase::phase_entities`) compiles
//! declarations in.
//!
//! A structure's local sub targets, like every local entity it reads, compile
//! BEFORE it. `compile_entity`'s Sub pre-pass fills a sub's member maps (types,
//! realization names, port directions, declared member names, assoc-fn keys,
//! match-arm clusters) only from an already-compiled child template; a target
//! compiled later leaves the sub "forward-declared", and a read of one of its
//! members took the optimistic cross-sub-geometry path: a value read lowered as
//! a geometry realization, silently (tasks 5903 / 6960).
//!
//! * **Reads.** An entity reads every local entity whose name it writes, in
//!   any member body and any role (a sub target, a constructor call, a type
//!   annotation or type argument), directly, through a local declaration it
//!   names (a fn, a type alias, a trait, …), or through an ambient default in
//!   its scope (an injected default compiles at the entity's scope). This is a
//!   deliberate SUPERSET of the templates `compile_entity` looks up: an extra
//!   read only adds a constraint or merges a read cycle, which keeps source
//!   order, while a missed one would compile an entity before a template it
//!   reads that a source-order compile showed it. One shape the superset
//!   leaves unreached: every entity reads the names of the file's ambient
//!   defaults, so a local entity a file default names is read back by every
//!   entity it reads, and it forms one read cycle with its whole read closure.
//!   A forward sub inside it stays forward-declared, as in a source-order
//!   compile.
//! * **Order.** Entities compile in the earliest order by declaration rank in
//!   which every entity compiles after each local entity it reads, unless the
//!   two share a read cycle; a read cycle keeps source order. So every local
//!   template an entity reads that a source-order compile showed it is
//!   compiled before it, and a sub is left forward-declared only when its
//!   target shares a read cycle with it and is declared after it, as in a
//!   source-order compile, or the target is not a local entity. With no
//!   forward reference the order is source order. An entity can compile
//!   before one declared above it only when it does not read that entity.
//! * **Every other declaration keeps its source position**, so a fn body still
//!   compiles where it is declared (PRD stdlib-namespace D-8) and
//!   `fn_decl_index` stays aligned. The residual: an entity's slot emits the
//!   compile order up to and including that entity, and the order takes the
//!   lowest-ranked READY entity first. So ANY entity the schedule emits
//!   before a fn's slot compiles before that fn, even one declared below it.
//!   That is not only an entity a pulled target reads: an entity ranked
//!   between a forward subber and its later target is emitted at the
//!   subber's slot when it is ready, though nothing reads it. Such an entity
//!   sees the fn's signature stub, so omitting a template-dependent default
//!   of that fn draws `FnDefaultNotYetAvailable`, and the fn's body sees its
//!   template, so constructing it draws no `StructureDeclaredAfterFunction`.
//!   For a fn, "declared below" thus means "no template compiled before the
//!   fn's slot"
//!   (`an_unrelated_entity_emitted_at_a_forward_subbers_slot_precedes_a_fn_declared_above_it`
//!   and `an_entity_emitted_at_a_forward_subbers_slot_precedes_a_fn_declared_above_it`
//!   in this module's tests pin both shapes).
//! * **Purpose-nested structures are scheduled like top-level ones**, ranked
//!   at their position inside the purpose and compiled at their purpose's
//!   ambient-default scope; a purpose yields no step of its own.
//! * **`CompiledModule::templates` keeps declaration order**:
//!   [`PassSchedule::restore_declaration_order`] undoes the compile order, and
//!   [`PassSchedule::restore_declaration_order_by`] does so for the `auto:`
//!   use sites whose monomorphs are appended after the pass.

use std::collections::{BTreeSet, HashMap, HashSet};

use reify_ast::{Declaration, OccurrenceDef, StructureDef};
use reify_core::SourceSpan;

use crate::entity_def_ref::EntityDefRef;
use crate::name_uses::{names_written_by, names_written_by_default, names_written_by_structure};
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

    /// The names this entity writes, `decl` being the declaration that
    /// defines it; a purpose-nested structure also writes its purpose's
    /// ambient defaults.
    fn names_written(&self, decl: &Declaration) -> Vec<String> {
        match (decl, self.def) {
            (Declaration::Purpose(p), EntityDef::Structure(s)) => {
                let mut names = names_written_by_structure(s);
                names.extend(p.defaults.iter().flat_map(names_written_by_default));
                names
            }
            _ => names_written_by(decl),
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
        // The names each of `entities` writes.
        let mut entity_names: Vec<Vec<String>> = Vec::new();
        // The source-order slots: an entity's index, or a
        // passthrough declaration.
        let mut slots: Vec<Slot<'a>> = Vec::with_capacity(declarations.len());
        // Every template the pass compiles, by name, in declaration order.
        let mut declaration_rank: HashMap<&'a str, usize> = HashMap::new();
        // The names written by each named local declaration that is not an
        // entity, by its name: what an entity naming it reads through it.
        let mut written_through: HashMap<&'a str, Vec<String>> = HashMap::new();
        // The names the file's ambient defaults write; every entity reads them.
        let mut file_default_names: Vec<String> = Vec::new();
        for decl in declarations {
            if let Some(name) = non_entity_name(decl) {
                written_through
                    .entry(name)
                    .or_default()
                    .extend(names_written_by(decl));
            }
            if let Declaration::Default(_) = decl {
                file_default_names.extend(names_written_by(decl));
            }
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
                        entity_names.push(e.names_written(decl));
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
        let reads: Vec<Vec<usize>> = entity_names
            .iter()
            .map(|names| {
                let written = names.iter().chain(&file_default_names);
                local_reads(written.map(String::as_str), &entity_index, &written_through)
            })
            .collect();

        let order = compile_order(&reads);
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
        self.restore_declaration_order_by(templates, |t| &t.name);
    }

    /// Stably sort `items`, built in this schedule's compile order, into the
    /// declaration order of the template each belongs to (`template_of`).
    /// An item of a template the schedule does not know sorts last.
    pub(crate) fn restore_declaration_order_by<T>(
        &self,
        items: &mut [T],
        template_of: impl Fn(&T) -> &str,
    ) {
        items.sort_by_key(|item| {
            self.declaration_rank
                .get(template_of(item))
                .copied()
                .unwrap_or(usize::MAX)
        });
    }
}

/// The name a declaration that is not a structure or occurrence binds at file
/// scope, through which an entity naming it reads the names it writes.
fn non_entity_name(decl: &Declaration) -> Option<&str> {
    match decl {
        Declaration::Enum(d) => Some(&d.name),
        Declaration::Function(d) => Some(&d.name),
        Declaration::Trait(d) => Some(&d.name),
        Declaration::Field(d) => Some(&d.name),
        Declaration::Purpose(d) => Some(&d.name),
        Declaration::Constraint(d) => Some(&d.name),
        Declaration::Unit(d) => Some(&d.name),
        Declaration::TypeAlias(d) => Some(&d.name),
        Declaration::Joint(d) => Some(&d.name),
        // An entity is read itself, never through.
        Declaration::Structure(_) | Declaration::Occurrence(_) => None,
        // No name: a default is read by every entity in its scope instead.
        Declaration::Import(_) | Declaration::Default(_) | Declaration::Module(_) => None,
    }
}

/// The local entities a body writing `names` reads (see the module doc's
/// Reads bullet): each entity named, plus, transitively, each entity named by
/// a non-entity declaration named. An entity is not read through.
fn local_reads<'n>(
    names: impl Iterator<Item = &'n str>,
    entity_index: &HashMap<&str, usize>,
    written_through: &'n HashMap<&str, Vec<String>>,
) -> Vec<usize> {
    let mut reads = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut pending: Vec<&str> = names.collect();
    while let Some(name) = pending.pop() {
        if !seen.insert(name) {
            continue;
        }
        reads.extend(entity_index.get(name).copied());
        if let Some(through) = written_through.get(name) {
            pending.extend(through.iter().map(String::as_str));
        }
    }
    reads
}

/// The order the entities compile in, as a permutation of their ranks: the
/// earliest by rank in which each entity compiles after the entities it reads
/// outside its own read cycle, and each read cycle's members compile in rank
/// order.
fn compile_order(reads: &[Vec<usize>]) -> Vec<usize> {
    let n = reads.len();
    let sccs = crate::scc::strongly_connected_components(reads);
    let mut component = vec![0; n];
    for (c, scc) in sccs.iter().enumerate() {
        for &e in scc {
            component[e] = c;
        }
    }

    // `waits_on[e]`: the entities that must compile before `e`.
    let mut waits_on: Vec<Vec<usize>> = reads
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
         reads follow the SCC condensation, in-cycle waits follow rank), \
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
