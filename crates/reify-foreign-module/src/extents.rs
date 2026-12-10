//! Product extents and the re-match bound (Q2): a part's box comes from the
//! provider, an assembly's is composed here from its components' boxes.

use std::collections::HashMap;

use reify_ir::ProductRef;

use crate::pose::RigidPose;

/// An axis-aligned box in metres, in its product's local frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Aabb {
    pub fn union(&self, other: &Aabb) -> Aabb {
        Aabb {
            min: [0, 1, 2].map(|axis| self.min[axis].min(other.min[axis])),
            max: [0, 1, 2].map(|axis| self.max[axis].max(other.max[axis])),
        }
    }

    /// The box around this box's eight corners placed by `pose`.
    pub fn transformed(&self, pose: &RigidPose) -> Aabb {
        let corner = |index: usize| {
            [0, 1, 2].map(|axis| {
                if (index >> axis) & 1 == 1 {
                    self.max[axis]
                } else {
                    self.min[axis]
                }
            })
        };
        let placed = pose.transform_point(corner(0));
        let start = Aabb {
            min: placed,
            max: placed,
        };
        (1..8).fold(start, |bounds, index| {
            let point = pose.transform_point(corner(index));
            bounds.union(&Aabb {
                min: point,
                max: point,
            })
        })
    }

    /// The length of the box's diagonal, in metres.
    pub fn diagonal(&self) -> f64 {
        let [dx, dy, dz] = [0, 1, 2].map(|axis| self.max[axis] - self.min[axis]);
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

/// The emitted components of each assembly: target product and pose.
pub(crate) type PlacedComponents<'t> = HashMap<&'t ProductRef, Vec<(&'t ProductRef, RigidPose)>>;

/// Every product's box: a part's from `part_aabbs`, an assembly's the union of
/// its placed components' boxes. A product with no extent has no entry.
pub(crate) fn product_bounds<'t>(
    products: impl Iterator<Item = &'t ProductRef>,
    part_aabbs: &HashMap<ProductRef, Aabb>,
    placed: &PlacedComponents<'t>,
) -> HashMap<&'t ProductRef, Aabb> {
    let mut memo: HashMap<&'t ProductRef, Option<Aabb>> = HashMap::new();
    for product in products {
        bound_of(product, part_aabbs, placed, &mut memo);
    }
    memo.into_iter()
        .filter_map(|(product, bounds)| bounds.map(|bounds| (product, bounds)))
        .collect()
}

fn bound_of<'t>(
    product: &'t ProductRef,
    part_aabbs: &HashMap<ProductRef, Aabb>,
    placed: &PlacedComponents<'t>,
    memo: &mut HashMap<&'t ProductRef, Option<Aabb>>,
) -> Option<Aabb> {
    if let Some(bounds) = memo.get(product) {
        return *bounds;
    }
    let bounds = match placed.get(product) {
        None => part_aabbs.get(product).copied(),
        Some(components) => {
            let mut bounds: Option<Aabb> = None;
            for (target, pose) in components {
                if let Some(child) = bound_of(target, part_aabbs, placed, memo) {
                    let child = child.transformed(pose);
                    bounds = Some(bounds.map_or(child, |bounds| bounds.union(&child)));
                }
            }
            bounds
        }
    };
    memo.insert(product, bounds);
    bounds
}
