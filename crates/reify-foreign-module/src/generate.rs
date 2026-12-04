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
use crate::identity::{IdentityTable, OccurrenceRecord, OmittedRecord, ProductRecord};
use crate::names::{
    IdentifierAllocator, MODULE_RESERVED, ROOT_MEMBER_RESERVED, occurrence_base, positional_base,
    product_base,
};
use crate::pose::{RigidPose, round_mm};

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
    if !emit::is_literal_safe(input.source) {
        return Err(GenerateError::UnrepresentablePath {
            path: input.source.to_string(),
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
    let structure_ids = allocate_structures(&emitted);
    let occurrence_ids: Vec<Vec<String>> = emitted
        .iter()
        .map(|product| allocate_occurrences(product, &product.node.product == first_root))
        .collect();

    let identity = IdentityTable {
        products: emitted
            .iter()
            .zip(&structure_ids)
            .map(|(product, structure)| ProductRecord {
                structure: structure.clone(),
                product: (&product.node.product).into(),
                diagonal_mm: bounds
                    .get(&product.node.product)
                    .map(|bounds| round_mm(bounds.diagonal())),
            })
            .collect(),
        occurrences: occurrence_records(&emitted, &occurrence_ids),
        retired: Vec::new(),
        rematched: Vec::new(),
        omitted: omitted
            .iter()
            .map(|product| OmittedRecord {
                product: (*product).into(),
            })
            .collect(),
    };
    let delta = Delta {
        occurrences: identity
            .occurrences
            .iter()
            .map(|record| OccurrenceChange {
                scope: (&record.scope).into(),
                identifier: record.id.clone(),
                change: Change::Added,
            })
            .collect(),
        root_count: input.tree.roots().len(),
    };

    let plan = module_plan(input, &emitted, &structure_ids, &occurrence_ids, first_root);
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
        text: render_module(&header, &identity, &emit::module_body(&plan)),
        delta,
    })
}

/// Every non-omitted product in tree order with its non-omitted components
/// posed; the first improper placement is an error. Components of omitted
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
                        .map_err(|improper| GenerateError::ImproperPlacement {
                            parent: node.product.clone(),
                            component_index: index,
                            instance: component.instance_name.clone(),
                            determinant: improper.determinant,
                        })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Emitted { node, components })
        })
        .collect()
}

fn allocate_structures(emitted: &[Emitted<'_>]) -> Vec<String> {
    let mut names = IdentifierAllocator::new(MODULE_RESERVED);
    emitted
        .iter()
        .map(|product| names.allocate(&product_base(&product.node.product.name), "Product"))
        .collect()
}

/// One identifier per emitted component, in component order. The first
/// root's scope also holds `Assembly`'s own members.
fn allocate_occurrences(product: &Emitted<'_>, is_first_root: bool) -> Vec<String> {
    let reserved: &[&str] = if is_first_root {
        ROOT_MEMBER_RESERVED
    } else {
        &[]
    };
    let mut names = IdentifierAllocator::new(reserved);
    product
        .components
        .iter()
        .map(|posed| {
            names.allocate(
                &occurrence_base(&posed.component.instance_name),
                &positional_base(&posed.component.product.name),
            )
        })
        .collect()
}

fn occurrence_records(emitted: &[Emitted<'_>], ids: &[Vec<String>]) -> Vec<OccurrenceRecord> {
    emitted
        .iter()
        .zip(ids)
        .flat_map(|(product, ids)| {
            product
                .components
                .iter()
                .zip(ids)
                .map(|(posed, id)| OccurrenceRecord {
                    scope: (&product.node.product).into(),
                    id: id.clone(),
                    instance: posed.component.instance_name.clone(),
                    product: (&posed.component.product).into(),
                    at_mm: posed.component.location.translation.map(round_mm),
                })
        })
        .collect()
}

fn module_plan<'a>(
    input: &GenerationInput<'a>,
    emitted: &[Emitted<'_>],
    structure_ids: &[String],
    occurrence_ids: &[Vec<String>],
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
        Some(&root) if emitted[root].is_assembly() => {
            members(&emitted[root], &occurrence_ids[root])
        }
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
