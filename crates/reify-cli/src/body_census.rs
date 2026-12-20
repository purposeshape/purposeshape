//! The design-health manifest's `bodies` and `census` sections (task 5390):
//! every surfaced realization with its template, module, world-frame bbox,
//! volume, centroid and (where a material density is known) mass, and their
//! count per `(module, template)`.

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

    fn report() -> Json {
        // Deliberately out of path order.
        let surfaces = [
            surface("A.f.r#realization[0]", "Rail", [0.0, 0.05, 0.0]),
            surface("A#realization[0]", "A", [0.0, 0.0, -0.1]),
            surface("A.f.l#realization[0]", "Rail", [0.0, 0.0, 0.0]),
            surface("A.f#realization[1]", "Frame", [0.0, 0.0, 0.02]),
        ];
        BodyCensus::of(&surfaces, &modules(), &steel_on_a()).to_json()
    }

    #[test]
    fn bodies_are_sorted_by_path_and_carry_their_identity_and_measures() {
        let report = report();
        let bodies = report["bodies"].as_array().expect("bodies is an array");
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

        for body in bodies {
            for key in ["bbox", "volume", "centroid", "mass"] {
                assert!(body.get(key).is_some(), "{key} missing from {body}");
            }
        }
    }

    #[test]
    fn mass_is_volume_times_the_instances_own_material_density_else_null() {
        let report = report();
        for body in report["bodies"].as_array().unwrap() {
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
            report()["census"],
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
        let report = BodyCensus::of(&surfaces, &modules(), &ValueMap::new()).to_json();
        assert_eq!(report["bodies"][0]["module"], Json::Null);
        assert_eq!(report["census"][0]["module"], Json::Null);
        assert_eq!(report["census"][0]["template"], "Orphan");
    }

    #[test]
    fn an_unparsable_entity_path_keeps_the_body_with_a_null_instance() {
        let surfaces = [surface("not a realization path", "Rail", [0.0; 3])];
        let report = BodyCensus::of(&surfaces, &modules(), &ValueMap::new()).to_json();
        let body = &report["bodies"][0];
        assert_eq!(body["path"], "not a realization path");
        assert_eq!(body["instance"], Json::Null);
        assert_eq!(body["realization"], Json::Null);
        assert_eq!(report["census"][0]["bodies"], 1);
        assert_eq!(report["census"][0]["instances"], 0);
    }
}
