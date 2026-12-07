//! The generator: a product tree in, a complete generated module out
//! (C2, D6, D7, D9, D14–D16). Byte-identical output for identical inputs:
//! every ordering follows tree and component order, never map iteration.

use std::collections::{HashMap, HashSet};

use reify_core::ModulePath;
use reify_ir::{Component, ProductKind, ProductNode, ProductRef, ProductTree};

use crate::delta::{Change, Delta, OccurrenceChange};
use crate::diagnostics::GenerateError;
use crate::emit::{self, MemberPlan, ModulePlan, StructureBody, StructurePlan};
use crate::extents::{Aabb, PlacedComponents, product_bounds};
use crate::freshness::FreshnessKey;
use crate::header::{GeneratedModule, HEADER_FORMAT, ModuleHeader, render_module};
use crate::identity::{
    IdentityTable, OccurrenceRecord, OmittedRecord, ProductRecord, RetiredRecord,
};
use crate::matching::{
    Candidate, ScopeIdentity, scope_identity, structure_identifiers, vanished_scope_retirements,
};
use crate::names::{
    IdentifierAllocator, MEMBER_RESERVED, ROOT_MEMBER_RESERVED, occurrence_base, positional_base,
};
use crate::pose::{RigidPose, UnposablePlacement, round_mm};

pub struct GenerationInput<'a> {
    pub tree: &'a ProductTree,
    /// Each part's product-local box in metres, as the provider measured it.
    pub part_aabbs: &'a HashMap<ProductRef, Aabb>,
    pub module_key: &'a ModulePath,
    /// The source path as the module spells it: relative to the generated
    /// file's directory, `/`-separated.
    pub source: &'a str,
    pub freshness: &'a FreshnessKey,
    pub occt_soname: &'a str,
    /// RFC 3339 UTC; an input so identical inputs give identical text.
    pub regenerated_at: &'a str,
    pub previous: Option<&'a GeneratedModule>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Generation {
    pub text: String,
    pub delta: Delta,
}

/// A component that is emitted, with its validated pose.
struct Posed<'t> {
    component: &'t Component,
    pose: RigidPose,
}

/// A product that is emitted, with the components it emits.
struct Emitted<'t> {
    node: &'t ProductNode,
    components: Vec<Posed<'t>>,
}

impl Emitted<'_> {
    fn is_assembly(&self) -> bool {
        matches!(self.node.kind, ProductKind::Assembly { .. })
    }
}

pub fn generate(input: &GenerationInput<'_>) -> Result<Generation, GenerateError> {
    if let Some(character) = reify_ir::first_unrepresentable_char(input.source) {
        return Err(GenerateError::UnrepresentablePath {
            path: input.source.to_string(),
            character,
        });
    }
    let omitted: Vec<&ProductRef> = input
        .tree
        .products()
        .iter()
        .filter(|node| matches!(node.kind, ProductKind::Part { solid_count: 0 }))
        .map(|node| &node.product)
        .collect();
    let emitted = pose_emitted(input.tree, &omitted)?;
    let placed: PlacedComponents<'_> = emitted
        .iter()
        .filter(|product| product.is_assembly())
        .map(|product| {
            let components = product
                .components
                .iter()
                .map(|posed| (&posed.component.product, posed.pose))
                .collect();
            (&product.node.product, components)
        })
        .collect();
    let bounds = product_bounds(
        emitted.iter().map(|product| &product.node.product),
        input.part_aabbs,
        &placed,
    );
    let first_root = &input.tree.roots()[0];
    let first_generation = IdentityTable::default();
    let previous = input
        .previous
        .map_or(&first_generation, GeneratedModule::identity);
    let products: Vec<&ProductRef> = emitted
        .iter()
        .map(|product| &product.node.product)
        .collect();
    let structures = structure_identifiers(&products, previous, input.regenerated_at);
    let scopes: Vec<ScopeIdentity> = emitted
        .iter()
        .map(|product| {
            let candidates: Vec<Candidate<'_>> = product
                .components
                .iter()
                .map(|posed| Candidate {
                    product: &posed.component.product,
                    instance: &posed.component.instance_name,
                    at_mm: at_mm(posed.component),
                    bound_mm: bound_mm(&bounds, &posed.component.product).unwrap_or(0.0),
                })
                .collect();
            let reserved = if &product.node.product == first_root {
                ROOT_MEMBER_RESERVED
            } else {
                MEMBER_RESERVED
            };
            scope_identity(
                &product.node.product,
                &candidates,
                reserved,
                previous,
                input.regenerated_at,
            )
        })
        .collect();
    let retired_occurrences: Vec<RetiredRecord> = scopes
        .iter()
        .flat_map(|scope| scope.retired.iter().cloned())
        .chain(vanished_scope_retirements(
            &products,
            previous,
            input.regenerated_at,
        ))
        .collect();

    let delta = Delta {
        occurrences: occurrence_changes(&emitted, &scopes)
            .chain(retired_occurrences.iter().filter_map(retired_change))
            .collect(),
        root_count: input.tree.roots().len(),
    };
    let identity = IdentityTable {
        products: emitted
            .iter()
            .zip(&structures.ids)
            .map(|(product, structure)| ProductRecord {
                structure: structure.clone(),
                product: (&product.node.product).into(),
                diagonal_mm: bound_mm(&bounds, &product.node.product),
            })
            .collect(),
        occurrences: occurrence_records(&emitted, &scopes),
        retired: previous
            .retired
            .iter()
            .cloned()
            .chain(structures.retired)
            .chain(retired_occurrences)
            .collect(),
        rematched: scopes
            .iter()
            .flat_map(|scope| scope.rematched.iter().cloned())
            .collect(),
        omitted: omitted
            .iter()
            .map(|product| OmittedRecord {
                product: (*product).into(),
            })
            .collect(),
    };

    let occurrence_ids: Vec<&[String]> = scopes.iter().map(|scope| &scope.ids[..]).collect();
    let plan = module_plan(
        input,
        &emitted,
        &structures.ids,
        &occurrence_ids,
        first_root,
    );
    let header = ModuleHeader {
        format: HEADER_FORMAT,
        generator: input.freshness.generator,
        reader: input.freshness.reader,
        module: input.module_key.clone(),
        source: input.source.to_string(),
        source_sha256: input.freshness.source_sha256,
        occt_soname: input.occt_soname.to_string(),
        regenerated_at: input.regenerated_at.to_string(),
    };
    Ok(Generation {
        text: render_module(&header, &identity, &emit::module_body(&plan)?),
        delta,
    })
}

/// Every non-omitted product in tree order with its non-omitted components
/// posed; the first unposable placement is an error. Components of omitted
/// products are never posed.
fn pose_emitted<'t>(
    tree: &'t ProductTree,
    omitted: &[&ProductRef],
) -> Result<Vec<Emitted<'t>>, GenerateError> {
    let omitted: HashSet<&ProductRef> = omitted.iter().copied().collect();
    tree.products()
        .iter()
        .filter(|node| !omitted.contains(&node.product))
        .map(|node| {
            let components = node
                .components()
                .iter()
                .enumerate()
                .filter(|(_, component)| !omitted.contains(&component.product))
                .map(|(index, component)| {
                    RigidPose::from_placement(&component.location)
                        .map(|pose| Posed { component, pose })
                        .map_err(|unposable| {
                            let parent = node.product.clone();
                            let instance = component.instance_name.clone();
                            match unposable {
                                UnposablePlacement::NonFinite => {
                                    GenerateError::NonFinitePlacement {
                                        parent,
                                        component_index: index,
                                        instance,
                                    }
                                }
                                UnposablePlacement::Improper { determinant } => {
                                    GenerateError::ImproperPlacement {
                                        parent,
                                        component_index: index,
                                        instance,
                                        determinant,
                                    }
                                }
                            }
                        })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Emitted { node, components })
        })
        .collect()
}

/// A component's translation as the header records it and the module text
/// prints it.
fn at_mm(component: &Component) -> [f64; 3] {
    component.location.translation.map(round_mm)
}

/// A product's re-match bound (Q2): its box diagonal, rounded as recorded.
fn bound_mm(bounds: &HashMap<&ProductRef, Aabb>, product: &ProductRef) -> Option<f64> {
    bounds
        .get(product)
        .map(|bounds| round_mm(bounds.diagonal()))
}

fn occurrence_records(emitted: &[Emitted<'_>], scopes: &[ScopeIdentity]) -> Vec<OccurrenceRecord> {
    emitted
        .iter()
        .zip(scopes)
        .flat_map(|(product, scope)| {
            product
                .components
                .iter()
                .zip(&scope.ids)
                .map(|(posed, id)| OccurrenceRecord {
                    scope: (&product.node.product).into(),
                    id: id.clone(),
                    instance: posed.component.instance_name.clone(),
                    product: (&posed.component.product).into(),
                    at_mm: at_mm(posed.component),
                })
        })
        .collect()
}

/// Every added, moved or rematched occurrence, in scope and component order.
fn occurrence_changes<'a>(
    emitted: &'a [Emitted<'_>],
    scopes: &'a [ScopeIdentity],
) -> impl Iterator<Item = OccurrenceChange> + 'a {
    emitted.iter().zip(scopes).flat_map(|(product, scope)| {
        scope
            .ids
            .iter()
            .zip(&scope.changes)
            .filter_map(|(id, change)| {
                change.clone().map(|change| OccurrenceChange {
                    scope: product.node.product.clone(),
                    identifier: id.clone(),
                    change,
                })
            })
    })
}

fn retired_change(record: &RetiredRecord) -> Option<OccurrenceChange> {
    match record {
        RetiredRecord::Occurrence { scope, id, .. } => Some(OccurrenceChange {
            scope: scope.into(),
            identifier: id.clone(),
            change: Change::Retired,
        }),
        RetiredRecord::Product { .. } => None,
    }
}

fn module_plan<'a>(
    input: &GenerationInput<'a>,
    emitted: &[Emitted<'_>],
    structure_ids: &[String],
    occurrence_ids: &[&[String]],
    first_root: &ProductRef,
) -> ModulePlan<'a> {
    let index_of: HashMap<&ProductRef, usize> = emitted
        .iter()
        .enumerate()
        .map(|(index, product)| (&product.node.product, index))
        .collect();
    let members = |product: &Emitted<'_>, ids: &[String]| -> Vec<MemberPlan> {
        product
            .components
            .iter()
            .zip(ids)
            .map(|(posed, id)| MemberPlan {
                identifier: id.clone(),
                structure: index_of[&posed.component.product],
                pose: posed.pose,
            })
            .collect()
    };
    let structures: Vec<StructurePlan> = emitted
        .iter()
        .zip(structure_ids)
        .zip(occurrence_ids)
        .map(|((product, identifier), ids)| StructurePlan {
            identifier: identifier.clone(),
            address: product.node.product.address(),
            body: match product.node.kind {
                ProductKind::Part { solid_count } => StructureBody::Part { solid_count },
                ProductKind::Assembly { .. } => StructureBody::Assembly {
                    members: members(product, ids),
                },
            },
        })
        .collect();
    let assembly = match index_of.get(first_root) {
        None => Vec::new(),
        Some(&root) if emitted[root].is_assembly() => members(&emitted[root], occurrence_ids[root]),
        Some(&root) => {
            let mut names = IdentifierAllocator::new(ROOT_MEMBER_RESERVED);
            vec![MemberPlan {
                identifier: names.allocate(
                    &occurrence_base(&first_root.name),
                    &positional_base(&first_root.name),
                ),
                structure: root,
                pose: RigidPose::IDENTITY,
            }]
        }
    };
    ModulePlan {
        module_key: input.module_key,
        source: input.source,
        source_hash: input.freshness.source_sha256.to_string(),
        occt_soname: input.occt_soname,
        regenerated_at: input.regenerated_at,
        assembly,
        structures,
    }
}
