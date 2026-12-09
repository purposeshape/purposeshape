//! Kernel-free product trees mirroring the two STEP fixtures α pins in
//! crates/reify-kernel-occt/tests/harness_occt/step_document_integration.rs,
//! with hand-chosen part boxes (metres), plus the shared generator inputs.

use std::collections::HashMap;

use reify_core::ModulePath;
use reify_foreign_module::{
    Aabb, FreshnessKey, GENERATOR_VERSION, GenerateError, GeneratedModule, Generation,
    GenerationInput, ReaderVersion, Sha256Digest, generate,
};
use reify_ir::{Component, Placement, ProductKind, ProductNode, ProductRef, ProductTree};

pub const MODULE_KEY: &str = "site.generated.container";
pub const SOURCE: &str = "../vendor/container.step";
pub const OCCT_SONAME: &str = "7.8";
pub const REGENERATED_AT: &str = "2026-12-04T00:00:00Z";

pub const IDENTITY: [[f64; 3]; 3] = Placement::IDENTITY.rotation;

/// A product tree and the boxes of its parts, as a provider would measure them.
#[derive(Clone)]
pub struct Fixture {
    pub products: Vec<ProductNode>,
    pub roots: Vec<ProductRef>,
    pub part_aabbs: HashMap<ProductRef, Aabb>,
}

impl Fixture {
    pub fn tree(&self) -> ProductTree {
        ProductTree::new(self.products.clone(), self.roots.clone())
            .expect("fixture trees are well formed")
    }

    /// The components of the assembly product `name#1`, for editing.
    pub fn components_mut(&mut self, name: &str) -> &mut Vec<Component> {
        let node = self
            .products
            .iter_mut()
            .find(|node| node.product == pref(name, 1))
            .unwrap_or_else(|| panic!("fixture has no product {name}#1"));
        match &mut node.kind {
            ProductKind::Assembly { components } => components,
            ProductKind::Part { .. } => panic!("{name}#1 is a part"),
        }
    }

    pub fn generate(
        &self,
        previous: Option<&GeneratedModule>,
        regenerated_at: &str,
    ) -> Result<Generation, GenerateError> {
        self.generate_from(SOURCE, previous, regenerated_at)
    }

    pub fn generate_from(
        &self,
        source: &str,
        previous: Option<&GeneratedModule>,
        regenerated_at: &str,
    ) -> Result<Generation, GenerateError> {
        let tree = self.tree();
        let module_key = module_key();
        let freshness = freshness();
        generate(&GenerationInput {
            tree: &tree,
            part_aabbs: &self.part_aabbs,
            module_key: &module_key,
            source,
            freshness: &freshness,
            occt_soname: OCCT_SONAME,
            regenerated_at,
            previous,
        })
    }

    /// The first generation's text with the shared inputs.
    pub fn first_text(&self) -> String {
        self.generate(None, REGENERATED_AT)
            .expect("fixture generates")
            .text
    }
}

pub fn module_key() -> ModulePath {
    ModulePath::from_dotted(MODULE_KEY).unwrap()
}

pub fn source_digest() -> Sha256Digest {
    Sha256Digest::of(b"fixture: ../vendor/container.step")
}

pub fn freshness() -> FreshnessKey {
    FreshnessKey {
        source_sha256: source_digest(),
        generator: GENERATOR_VERSION,
        reader: ReaderVersion { major: 7, minor: 8 },
    }
}

pub fn pref(name: &str, dedupe_index: u32) -> ProductRef {
    ProductRef {
        name: name.to_string(),
        dedupe_index,
    }
}

pub fn rz(degrees: f64) -> [[f64; 3]; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

pub fn rx(degrees: f64) -> [[f64; 3]; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

pub fn component(
    product: ProductRef,
    instance_name: &str,
    rotation: [[f64; 3]; 3],
    translation: [f64; 3],
) -> Component {
    Component {
        product,
        instance_name: instance_name.to_string(),
        location: Placement {
            translation,
            rotation,
        },
    }
}

pub fn assembly(name: &str, dedupe_index: u32, components: Vec<Component>) -> ProductNode {
    ProductNode {
        product: pref(name, dedupe_index),
        kind: ProductKind::Assembly { components },
    }
}

pub fn part(name: &str, dedupe_index: u32, solid_count: u32) -> ProductNode {
    ProductNode {
        product: pref(name, dedupe_index),
        kind: ProductKind::Part { solid_count },
    }
}

pub fn aabb(max: [f64; 3]) -> Aabb {
    Aabb { min: [0.0; 3], max }
}

/// step_assembly_small: Container → CornerCasting-1..4 (one shared
/// CornerCasting#1), SideWall-1 → {Panel-1, Rail-1}, Weldment-1 (2 solids).
pub fn small() -> Fixture {
    let casting = pref("CornerCasting", 1);
    Fixture {
        products: vec![
            assembly(
                "Container",
                1,
                vec![
                    component(
                        casting.clone(),
                        "CornerCasting-1",
                        IDENTITY,
                        [0.0, 0.0, 0.0],
                    ),
                    component(
                        casting.clone(),
                        "CornerCasting-2",
                        IDENTITY,
                        [1.0, 0.0, 0.0],
                    ),
                    component(
                        casting.clone(),
                        "CornerCasting-3",
                        IDENTITY,
                        [0.0, 0.8, 0.0],
                    ),
                    component(casting, "CornerCasting-4", IDENTITY, [1.0, 0.8, 0.0]),
                    component(pref("SideWall", 1), "SideWall-1", IDENTITY, [0.0, 0.0, 0.5]),
                    component(pref("Weldment", 1), "Weldment-1", IDENTITY, [0.4, 0.4, 0.0]),
                ],
            ),
            part("CornerCasting", 1, 1),
            assembly(
                "SideWall",
                1,
                vec![
                    component(pref("Panel", 1), "Panel-1", IDENTITY, [0.0, 0.0, 0.0]),
                    component(pref("Rail", 1), "Rail-1", IDENTITY, [0.0, 0.3, 0.0]),
                ],
            ),
            part("Panel", 1, 1),
            part("Rail", 1, 1),
            part("Weldment", 1, 2),
        ],
        roots: vec![pref("Container", 1)],
        part_aabbs: HashMap::from([
            (pref("CornerCasting", 1), aabb([0.178, 0.162, 0.118])),
            (pref("Panel", 1), aabb([1.0, 0.02, 0.5])),
            (pref("Rail", 1), aabb([1.0, 0.04, 0.04])),
            (pref("Weldment", 1), aabb([0.23, 0.05, 0.05])),
        ]),
    }
}

/// step_assembly_rotated: roots Frame and Spare; Frame → Bracket-1 (Rz90),
/// Hinge-1 (Rx30) → Pin-1 (Pin#1, Rz45), Pin-2 (Pin#2), Label-1 (0 solids).
pub fn rotated() -> Fixture {
    Fixture {
        products: vec![
            assembly(
                "Frame",
                1,
                vec![
                    component(pref("Bracket", 1), "Bracket-1", rz(90.0), [0.2, 0.0, 0.0]),
                    component(pref("Hinge", 1), "Hinge-1", rx(30.0), [0.0, 0.1, 0.05]),
                    component(pref("Pin", 2), "Pin-2", IDENTITY, [0.3, 0.3, 0.0]),
                    component(pref("Label", 1), "Label-1", IDENTITY, [0.1, 0.0, 0.0]),
                ],
            ),
            part("Bracket", 1, 1),
            assembly(
                "Hinge",
                1,
                vec![component(
                    pref("Pin", 1),
                    "Pin-1",
                    rz(45.0),
                    [0.005, 0.0, 0.0],
                )],
            ),
            part("Pin", 1, 1),
            part("Pin", 2, 1),
            part("Label", 1, 0),
            part("Spare", 1, 1),
        ],
        roots: vec![pref("Frame", 1), pref("Spare", 1)],
        part_aabbs: HashMap::from([
            (pref("Bracket", 1), aabb([0.1, 0.05, 0.02])),
            (pref("Pin", 1), aabb([0.01, 0.01, 0.06])),
            (pref("Pin", 2), aabb([0.008, 0.008, 0.04])),
            (pref("Spare", 1), aabb([0.05, 0.05, 0.05])),
        ]),
    }
}
