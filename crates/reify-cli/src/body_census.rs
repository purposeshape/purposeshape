//! The design-health manifest's `bodies` and `census` sections (task 5390):
//! every surfaced realization with its template, module, world-frame bbox,
//! volume, centroid and (where a material density is known) mass, and their
//! count per `(module, template)`.

use std::collections::{BTreeMap, BTreeSet};

use reify_compiler::TopologyTemplate;
use reify_compiler::program::CompiledProgram;
use reify_compiler::program_scope::bind_program;
use reify_core::{DimensionVector, RealizationNodeId, ValueCellId};
use reify_eval::MeshSurface;
use reify_ir::{Value, ValueMap};
use serde_json::{Value as Json, json};

use crate::mesh_properties::{Bounds, MeshProperties};

/// Every template `program` binds, by name, to the dotted path of the module
/// declaring it: the entry's own templates to the entry module, an imported
/// one to its import. The binding rule is the one the evaluation module's
/// templates come from (`DefEnv::user_templates`), so every template a
/// surfaced body names is here.
pub(crate) fn template_modules(program: &CompiledProgram) -> BTreeMap<String, String> {
    let entry = &program.entry().path;
    bind_program::<TopologyTemplate>(program, &[])
        .winning_candidates()
        .iter()
        .map(|candidate| {
            let module = candidate.origin.module().unwrap_or(entry);
            (candidate.definition.name.clone(), module.to_dotted())
        })
        .collect()
}

/// The surfaced bodies of one realized design, held in surfacing order and
/// rendered sorted by the `*_json` projections.
pub(crate) struct BodyCensus {
    bodies: Vec<Body>,
}

/// One surfaced realization and what its world-placed mesh measures.
struct Body {
    /// The surface's `entity_path` as the engine rendered it.
    path: String,
    /// The path parsed back; `None` when it does not parse (never guessed).
    node: Option<RealizationNodeId>,
    template: String,
    /// `None` for a template absent from the module map.
    module: Option<String>,
    default_visible: bool,
    properties: MeshProperties,
    /// kg; `None` unless the owning instance's own `material` gives a density.
    mass: Option<f64>,
}

impl BodyCensus {
    /// Measure every surface, attribute its template to a module through
    /// `template_modules`, and weigh it with the density `values` give its
    /// owning instance's `material` cell.
    pub(crate) fn of(
        surfaces: &[MeshSurface],
        template_modules: &BTreeMap<String, String>,
        values: &ValueMap,
    ) -> Self {
        let bodies = surfaces
            .iter()
            .map(|surface| {
                let node: Option<RealizationNodeId> = surface.entity_path.parse().ok();
                let properties = MeshProperties::of(&surface.mesh);
                let density = node
                    .as_ref()
                    .and_then(|node| material_density(values, &node.entity));
                Body {
                    path: surface.entity_path.clone(),
                    template: surface.template.clone(),
                    module: template_modules.get(&surface.template).cloned(),
                    default_visible: surface.default_visible,
                    mass: properties.volume.zip(density).map(|(v, rho)| v * rho),
                    properties,
                    node,
                }
            })
            .collect();
        Self { bodies }
    }

    /// The report's `bodies` section: every body, sorted by `path`.
    pub(crate) fn bodies_json(&self) -> Vec<Json> {
        let mut bodies: Vec<&Body> = self.bodies.iter().collect();
        bodies.sort_by(|a, b| a.path.cmp(&b.path));
        bodies.into_iter().map(Body::to_json).collect()
    }

    /// The report's `census` section: one row per `(module, template)`, in
    /// that order (a null module first), counting its distinct instances and
    /// its bodies.
    pub(crate) fn census_json(&self) -> Vec<Json> {
        #[derive(Default)]
        struct Row<'a> {
            instances: BTreeSet<&'a str>,
            bodies: usize,
        }
        let mut rows: BTreeMap<(Option<&str>, &str), Row> = BTreeMap::new();
        for body in &self.bodies {
            let row = rows
                .entry((body.module.as_deref(), body.template.as_str()))
                .or_default();
            row.bodies += 1;
            if let Some(node) = &body.node {
                row.instances.insert(node.entity.as_str());
            }
        }
        rows.into_iter()
            .map(|((module, template), row)| {
                json!({
                    "module": module,
                    "template": template,
                    "instances": row.instances.len(),
                    "bodies": row.bodies,
                    "instance_paths": row.instances,
                })
            })
            .collect()
    }
}

impl Body {
    fn to_json(&self) -> Json {
        let MeshProperties {
            bbox,
            volume,
            centroid,
        } = self.properties;
        json!({
            "path": self.path,
            "instance": self.node.as_ref().map(|node| node.entity.as_str()),
            "realization": self.node.as_ref().map(|node| node.index),
            "template": self.template,
            "module": self.module,
            "default_visible": self.default_visible,
            "bbox": bbox.map(|Bounds { min, max }| json!({"min": min, "max": max})),
            "volume": volume,
            "centroid": centroid,
            "mass": self.mass,
        })
    }
}

/// The SI mass density of `instance`'s own `material` cell: a structure
/// instance (the stdlib `Material` convention) whose `density` field is a
/// mass-density scalar. `None` for anything else.
fn material_density(values: &ValueMap, instance: &str) -> Option<f64> {
    let Value::StructureInstance(material) = values.get(&ValueCellId::new(instance, "material"))?
    else {
        return None;
    };
    match material.fields.get("density")? {
        Value::Scalar {
            si_value,
            dimension,
        } if *dimension == DimensionVector::MASS_DENSITY => Some(*si_value),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use reify_core::{DimensionVector, ValueCellId};
    use reify_eval::MeshSurface;
    use reify_ir::{Mesh, PersistentMap, StructureInstanceData, Value, ValueMap};
    use serde_json::{Value as Json, json};

    use super::BodyCensus;

    const SIDE: f32 = 0.01;

    /// An outward-wound tetrahedron with its right-angle corner at `origin`
    /// and legs of `SIDE` along +x, +y and +z.
    fn tetrahedron(origin: [f32; 3]) -> Mesh {
        let [x, y, z] = origin;
        #[rustfmt::skip]
        let vertices = vec![
            x, y, z,   x + SIDE, y, z,   x, y + SIDE, z,   x, y, z + SIDE,
        ];
        Mesh {
            vertices,
            indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
            normals: None,
        }
    }

    fn surface(path: &str, template: &str, origin: [f32; 3]) -> MeshSurface {
        MeshSurface {
            entity_path: path.to_string(),
            mesh: tetrahedron(origin),
            default_visible: true,
            template: template.to_string(),
        }
    }

    fn modules() -> BTreeMap<String, String> {
        [("A", "main"), ("Frame", "frames"), ("Rail", "frames")]
            .into_iter()
            .map(|(template, module)| (template.to_string(), module.to_string()))
            .collect()
    }

    /// `A.material` is a structure instance carrying a 7850 kg/m^3 density.
    fn steel_on_a() -> ValueMap {
        let fields: PersistentMap<String, Value> = [(
            "density".to_string(),
            Value::Scalar {
                si_value: 7850.0,
                dimension: DimensionVector::MASS_DENSITY,
            },
        )]
        .into_iter()
        .collect();
        let material = Value::StructureInstance(Box::new(StructureInstanceData::registry_free(
            "Material", fields,
        )));
        let mut values = ValueMap::new();
        values.insert(ValueCellId::new("A", "material"), material);
        values
    }

    fn census() -> BodyCensus {
        // Deliberately out of path order.
        let surfaces = [
            surface("A.f.r#realization[0]", "Rail", [0.0, 0.05, 0.0]),
            surface("A#realization[0]", "A", [0.0, 0.0, -0.1]),
            surface("A.f.l#realization[0]", "Rail", [0.0, 0.0, 0.0]),
            surface("A.f#realization[1]", "Frame", [0.0, 0.0, 0.02]),
        ];
        BodyCensus::of(&surfaces, &modules(), &steel_on_a())
    }

    #[test]
    fn bodies_are_sorted_by_path_and_carry_their_identity_and_measures() {
        let bodies = census().bodies_json();
        let paths: Vec<&str> = bodies.iter().map(|b| b["path"].as_str().unwrap()).collect();
        assert_eq!(
            paths,
            [
                "A#realization[0]",
                "A.f#realization[1]",
                "A.f.l#realization[0]",
                "A.f.r#realization[0]",
            ]
        );

        let frame = &bodies[1];
        assert_eq!(frame["instance"], "A.f");
        assert_eq!(frame["realization"], 1);
        assert_eq!(frame["template"], "Frame");
        assert_eq!(frame["module"], "frames");
        assert_eq!(frame["default_visible"], true);
        let s = f64::from(SIDE);
        let z0 = f64::from(0.02_f32);
        assert_eq!(
            frame["bbox"],
            json!({"min": [0.0, 0.0, z0], "max": [s, s, f64::from(0.02_f32 + SIDE)]})
        );
        let volume = frame["volume"]
            .as_f64()
            .expect("a closed body has a volume");
        // The z leg is 0.03f32 - 0.02f32, not exactly `SIDE`: f32 rounding.
        assert!(
            (volume - s * s * s / 6.0).abs() <= 1e-5 * volume,
            "{volume}"
        );
        let centroid = frame["centroid"].as_array().expect("a centroid triple");
        assert_eq!(centroid.len(), 3);

        for body in &bodies {
            for key in ["bbox", "volume", "centroid", "mass"] {
                assert!(body.get(key).is_some(), "{key} missing from {body}");
            }
        }
    }

    #[test]
    fn mass_is_volume_times_the_instances_own_material_density_else_null() {
        for body in census().bodies_json() {
            if body["instance"] == "A" {
                let volume = body["volume"].as_f64().unwrap();
                assert_eq!(body["mass"].as_f64(), Some(volume * 7850.0), "{body}");
            } else {
                assert_eq!(body["mass"], Json::Null, "{body}");
            }
        }
    }

    #[test]
    fn census_counts_instances_and_bodies_per_module_and_template() {
        assert_eq!(
            Json::Array(census().census_json()),
            json!([
                {"module": "frames", "template": "Frame", "instances": 1, "bodies": 1,
                 "instance_paths": ["A.f"]},
                {"module": "frames", "template": "Rail", "instances": 2, "bodies": 2,
                 "instance_paths": ["A.f.l", "A.f.r"]},
                {"module": "main", "template": "A", "instances": 1, "bodies": 1,
                 "instance_paths": ["A"]},
            ])
        );
    }

    #[test]
    fn a_template_with_no_module_binding_renders_module_null() {
        let surfaces = [surface("B#realization[0]", "Orphan", [0.0; 3])];
        let census = BodyCensus::of(&surfaces, &modules(), &ValueMap::new());
        assert_eq!(census.bodies_json()[0]["module"], Json::Null);
        let rows = census.census_json();
        assert_eq!(rows[0]["module"], Json::Null);
        assert_eq!(rows[0]["template"], "Orphan");
    }

    #[test]
    fn a_null_module_row_sorts_before_every_named_module() {
        let surfaces = [
            surface("A.f#realization[0]", "Frame", [0.0; 3]),
            surface("B#realization[0]", "Orphan", [0.0; 3]),
        ];
        let census = BodyCensus::of(&surfaces, &modules(), &ValueMap::new());
        let row_modules: Vec<Json> = census
            .census_json()
            .iter()
            .map(|row| row["module"].clone())
            .collect();
        assert_eq!(row_modules, [Json::Null, json!("frames")]);
    }

    #[test]
    fn an_unparsable_entity_path_keeps_the_body_with_a_null_instance() {
        let surfaces = [surface("not a realization path", "Rail", [0.0; 3])];
        let census = BodyCensus::of(&surfaces, &modules(), &ValueMap::new());
        let body = &census.bodies_json()[0];
        assert_eq!(body["path"], "not a realization path");
        assert_eq!(body["instance"], Json::Null);
        assert_eq!(body["realization"], Json::Null);
        let rows = census.census_json();
        assert_eq!(rows[0]["bodies"], 1);
        assert_eq!(rows[0]["instances"], 0);
    }
}
