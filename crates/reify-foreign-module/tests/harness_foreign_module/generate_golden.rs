//! First generation over α's fixture trees: the emitted text is pinned byte
//! for byte by tests/golden/, and its shape is asserted structurally beside
//! the goldens.
//!
//! Rewrite the goldens after an intended change to the emitted text with
//! `REIFY_UPDATE_GOLDEN=1 cargo test -p reify-foreign-module --test harness_foreign_module generate_golden`,
//! then review the diff line by line (and bump GENERATOR_VERSION).

use std::collections::HashMap;
use std::path::PathBuf;

use reify_ast::{Declaration, ImportDecl};
use reify_foreign_module::{Change, GenerateError, GenerateWarning, GeneratedModule, Integrity};

use crate::fixture_trees::{
    Fixture, REGENERATED_AT, aabb, component, module_key, part, pref, rotated, small, source_digest,
};
use crate::module_text::{structure_block, sub_line, sub_names};

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn assert_matches_golden(text: &str, name: &str) {
    let path = golden_path(name);
    if std::env::var_os("REIFY_UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, text).expect("write golden");
        return;
    }
    let golden = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "{}: {error}; regenerate with REIFY_UPDATE_GOLDEN=1",
            path.display()
        )
    });
    assert!(
        text == golden,
        "{name} differs from the golden; generated text:\n{text}"
    );
}

fn hex() -> String {
    source_digest().to_string()
}

#[test]
fn small_fixture_matches_its_golden() {
    assert_matches_golden(&small().first_text(), "step_assembly_small.ri");
}

#[test]
fn rotated_fixture_matches_its_golden() {
    assert_matches_golden(&rotated().first_text(), "step_assembly_rotated.ri");
}

#[test]
fn generated_text_is_an_intact_generated_module() {
    for text in [small().first_text(), rotated().first_text()] {
        let module = GeneratedModule::parse(&text).expect("generated text parses");
        assert_eq!(module.integrity(), Integrity::Intact);
        assert_eq!(module.module_key(), &module_key());
        assert_eq!(module.source(), "../vendor/container.step");
        assert_eq!(module.header().regenerated_at, REGENERATED_AT);
    }
}

#[test]
fn assembly_holds_the_first_roots_components_then_source() {
    let text = small().first_text();
    let assembly = structure_block(&text, "Assembly");
    assert_eq!(
        sub_names(&assembly),
        [
            "corner_casting_1",
            "corner_casting_2",
            "corner_casting_3",
            "corner_casting_4",
            "side_wall_1",
            "weldment_1",
            "source"
        ]
    );
    for line in &assembly[..6] {
        let (_, pose) = line
            .split_once("() at ")
            .unwrap_or_else(|| panic!("{line}"));
        assert!(pose.starts_with("transform3(orient_basis(dir("), "{line}");
        assert!(pose.ends_with("mm))"), "{line}");
    }
    assert_eq!(
        sub_line(&assembly, "source"),
        format!(
            "    sub source = STEPInput(source: \"../vendor/container.step\", \
             provenance: Provenance(source_tool: \"reify step-import\", source_version: \"7.8\", \
             source_hash: \"{}\", timestamp: \"2026-12-04T00:00:00Z\", \
             tolerance_guarantee: 0.001mm))",
            hex()
        )
    );
}

#[test]
fn flat_lists_every_leaf_part_occurrence_with_composed_poses() {
    let text = small().first_text();
    let flat = structure_block(&text, "Flat");
    assert_eq!(
        sub_names(&flat),
        [
            "corner_casting_1",
            "corner_casting_2",
            "corner_casting_3",
            "corner_casting_4",
            "side_wall_1__panel_1",
            "side_wall_1__rail_1",
            "weldment_1"
        ]
    );
    assert!(
        sub_line(&flat, "side_wall_1__rail_1")
            .starts_with("    sub side_wall_1__rail_1 = Rail() at ")
    );
    assert!(sub_line(&flat, "side_wall_1__rail_1").ends_with("vec3(0.0mm, 300.0mm, 500.0mm))"));
}

#[test]
fn a_single_solid_part_reads_its_geometry_by_product_address() {
    let text = small().first_text();
    assert_eq!(
        structure_block(&text, "CornerCasting"),
        [format!(
            "    param geometry : Solid = step_solid(\"../vendor/container.step\", \
             \"CornerCasting#1\", \"{}\")",
            hex()
        )]
    );
}

#[test]
fn a_multi_body_part_gets_one_body_structure_per_solid() {
    let text = small().first_text();
    assert_eq!(
        structure_block(&text, "Weldment"),
        [
            "    sub body_1 = Weldment__Body1()",
            "    sub body_2 = Weldment__Body2()"
        ]
    );
    for (structure, index) in [("Weldment__Body1", 0), ("Weldment__Body2", 1)] {
        assert_eq!(
            structure_block(&text, structure),
            [format!(
                "    param geometry : Solid = step_body(\"../vendor/container.step\", \
                 \"Weldment#1\", \"{}\", {index})",
                hex()
            )]
        );
    }
}

#[test]
fn rotated_poses_print_the_rotation_columns() {
    let text = rotated().first_text();
    let frame = structure_block(&text, "Frame");
    assert!(
        sub_line(&frame, "bracket_1")
            .contains("orient_basis(dir(0.0, 1.0, 0.0), dir(-1.0, 0.0, 0.0), dir(0.0, 0.0, 1.0))")
    );
    assert!(sub_line(&frame, "hinge_1").contains(
        "orient_basis(dir(1.0, 0.0, 0.0), dir(0.0, 0.866025403784439, 0.5), \
         dir(0.0, -0.5, 0.866025403784439))"
    ));
    let flat = structure_block(&text, "Flat");
    let pin = sub_line(&flat, "hinge_1__pin_1");
    assert!(
        pin.starts_with("    sub hinge_1__pin_1 = Pin() at "),
        "{pin}"
    );
    assert!(
        pin.contains("dir(0.0, -0.5, 0.866025403784439))"),
        "Rx30∘Rz45 keeps Rx30's z column: {pin}"
    );
    assert!(
        pin.contains("dir(0.707106781186548, 0.612372435695794, 0.353553390593274)"),
        "Rx30∘Rz45 x column: {pin}"
    );
    assert!(pin.ends_with("vec3(5.0mm, 100.0mm, 50.0mm))"), "{pin}");
}

#[test]
fn same_named_products_get_distinct_structures_and_addresses() {
    let text = rotated().first_text();
    for (structure, address) in [("Pin", "Pin#1"), ("Pin_2", "Pin#2")] {
        let block = structure_block(&text, structure);
        assert_eq!(block.len(), 1);
        assert!(block[0].contains(&format!("\"{address}\"")), "{block:?}");
    }
}

#[test]
fn a_zero_solid_product_is_omitted_and_warned_about() {
    let text = rotated().first_text();
    assert!(!text.contains("structure def Label"), "{text}");
    let body = text.split_once("\n\nmodule ").unwrap().1;
    assert!(!body.contains("label_1"), "{body}");
    let module = GeneratedModule::parse(&text).unwrap();
    let warnings = module.warnings();
    assert_eq!(
        warnings,
        [GenerateWarning::ProductNoSolids(pref("Label", 1))]
    );
    assert_eq!(warnings[0].code(), "W_STEP_PRODUCT_NO_SOLIDS");
}

#[test]
fn a_first_root_that_is_a_part_is_placed_once_at_the_identity() {
    let bracket = pref("Bracket", 1);
    let fixture = Fixture {
        products: vec![part("Bracket", 1, 1)],
        roots: vec![bracket.clone()],
        part_aabbs: HashMap::from([(bracket, aabb([0.1, 0.05, 0.02]))]),
    };
    let generation = fixture.generate(None, REGENERATED_AT).unwrap();
    let text = &generation.text;
    let placed = "    sub bracket = Bracket() at transform3(orient_basis(dir(1.0, 0.0, 0.0), \
                  dir(0.0, 1.0, 0.0), dir(0.0, 0.0, 1.0)), vec3(0.0mm, 0.0mm, 0.0mm))";

    let assembly = structure_block(text, "Assembly");
    assert_eq!(sub_names(&assembly), ["bracket", "source"]);
    assert_eq!(sub_line(&assembly, "bracket"), placed);
    assert_eq!(structure_block(text, "Flat"), [placed]);
    assert_eq!(structure_block(text, "Bracket").len(), 1);
    assert_eq!(generation.delta.root_count, 1);
    let parsed = reify_syntax::parse(text, module_key());
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
}

#[test]
fn every_root_gets_a_structure_and_the_delta_counts_them() {
    let fixture = rotated();
    let generation = fixture.generate(None, REGENERATED_AT).unwrap();
    assert_eq!(generation.delta.root_count, 2);
    assert_eq!(structure_block(&generation.text, "Spare").len(), 1);
}

#[test]
fn generated_text_parses_cleanly_with_its_declarations() {
    for (text, structures) in [
        (
            small().first_text(),
            vec![
                "Assembly",
                "Flat",
                "Container",
                "CornerCasting",
                "SideWall",
                "Panel",
                "Rail",
                "Weldment",
                "Weldment__Body1",
                "Weldment__Body2",
            ],
        ),
        (
            rotated().first_text(),
            vec![
                "Assembly", "Flat", "Frame", "Bracket", "Hinge", "Pin", "Pin_2", "Spare",
            ],
        ),
    ] {
        let parsed = reify_syntax::parse(&text, module_key());
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert_eq!(parsed.declared_module_path, Some(module_key()));
        assert!(parsed.declarations.iter().any(|declaration| matches!(
            declaration,
            Declaration::Import(ImportDecl { path, .. }) if path == "std.io"
        )));
        let declared: Vec<&str> = parsed
            .declarations
            .iter()
            .filter_map(|declaration| match declaration {
                Declaration::Structure(structure) => Some(structure.name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(declared, structures);
    }
}

#[test]
fn generation_is_deterministic() {
    let fixture = small();
    assert_eq!(fixture.first_text(), fixture.first_text());

    let mut reordered = fixture.clone();
    let mut entries: Vec<_> = fixture.part_aabbs.clone().into_iter().collect();
    entries.reverse();
    let mut rebuilt = HashMap::new();
    for (product, aabb) in entries {
        rebuilt.insert(product, aabb);
    }
    reordered.part_aabbs = rebuilt;
    assert_eq!(reordered.first_text(), fixture.first_text());
}

#[test]
fn a_first_generation_adds_every_occurrence() {
    let generation = small().generate(None, REGENERATED_AT).unwrap();
    let added: Vec<(String, &str)> = generation
        .delta
        .occurrences
        .iter()
        .map(|change| {
            assert_eq!(change.change, Change::Added, "{change:?}");
            (change.scope.to_string(), change.identifier.as_str())
        })
        .collect();
    assert_eq!(
        added,
        [
            ("Container#1".to_string(), "corner_casting_1"),
            ("Container#1".to_string(), "corner_casting_2"),
            ("Container#1".to_string(), "corner_casting_3"),
            ("Container#1".to_string(), "corner_casting_4"),
            ("Container#1".to_string(), "side_wall_1"),
            ("Container#1".to_string(), "weldment_1"),
            ("SideWall#1".to_string(), "panel_1"),
            ("SideWall#1".to_string(), "rail_1"),
        ]
    );
    assert_eq!(generation.delta.root_count, 1);
}

const REFLECTION: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];

#[test]
fn a_reflected_placement_is_an_improper_placement_error() {
    let mut fixture = small();
    fixture.components_mut("Container")[5].location.rotation = REFLECTION;
    let error = fixture
        .generate(None, REGENERATED_AT)
        .expect_err("a reflection cannot be posed");
    match &error {
        GenerateError::ImproperPlacement {
            parent,
            component_index,
            instance,
            determinant,
        } => {
            assert_eq!(parent, &pref("Container", 1));
            assert_eq!(*component_index, 5);
            assert_eq!(instance, "Weldment-1");
            assert_eq!(*determinant, -1.0);
        }
        other => panic!("expected ImproperPlacement, got {other:?}"),
    }
    assert_eq!(error.code(), "E_STEP_IMPROPER_PLACEMENT");
    let message = error.to_string();
    assert!(
        message.starts_with("E_STEP_IMPROPER_PLACEMENT"),
        "{message}"
    );
    for needle in ["Weldment-1", "Container#1", "-1"] {
        assert!(message.contains(needle), "{needle} in {message}");
    }
}

#[test]
fn a_non_finite_placement_is_a_typed_error_naming_the_occurrence() {
    for poison in [f64::NAN, f64::INFINITY] {
        let mut translated = small();
        translated.components_mut("Container")[1]
            .location
            .translation[0] = poison;
        let mut rotated = small();
        rotated.components_mut("Container")[1].location.rotation[2][1] = poison;
        for fixture in [translated, rotated] {
            let error = fixture
                .generate(None, REGENERATED_AT)
                .expect_err("a non-finite placement cannot be posed");
            assert_eq!(
                error,
                GenerateError::NonFinitePlacement {
                    parent: pref("Container", 1),
                    component_index: 1,
                    instance: "CornerCasting-2".to_string(),
                }
            );
            assert_eq!(error.code(), "E_STEP_NON_FINITE_PLACEMENT");
            let message = error.to_string();
            assert!(
                message.starts_with("E_STEP_NON_FINITE_PLACEMENT"),
                "{message}"
            );
            for needle in ["CornerCasting-2", "Container#1"] {
                assert!(message.contains(needle), "{needle} in {message}");
            }
        }
    }
}

#[test]
fn an_omitted_products_placement_is_not_posed() {
    let mut fixture = rotated();
    fixture.components_mut("Frame")[3].location.rotation = REFLECTION;
    assert!(fixture.generate(None, REGENERATED_AT).is_ok());
}

#[test]
fn awkward_product_names_are_representable() {
    let mut fixture: Fixture = small();
    let bolt = pref("Bolt \"M8\" {x}", 1);
    fixture.components_mut("Container").push(component(
        bolt.clone(),
        "Bolt-1",
        crate::fixture_trees::IDENTITY,
        [0.5, 0.5, 0.0],
    ));
    fixture.products.push(part(&bolt.name, 1, 1));
    fixture.part_aabbs.insert(bolt, aabb([0.008, 0.008, 0.03]));

    let text = fixture.first_text();
    assert_eq!(
        structure_block(&text, "Bolt_M8_x"),
        [format!(
            "    param geometry : Solid = step_solid(\"../vendor/container.step\", \
             \"Bolt %22M8%22 %7Bx%7D#1\", \"{}\")",
            hex()
        )]
    );
    let parsed = reify_syntax::parse(&text, module_key());
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
}

#[test]
fn names_of_the_builtins_the_text_calls_are_never_handed_out() {
    let mut fixture: Fixture = small();
    let vec3 = pref("vec3", 1);
    fixture.components_mut("Container").push(component(
        vec3.clone(),
        "dir",
        crate::fixture_trees::IDENTITY,
        [0.5, 0.5, 0.0],
    ));
    fixture.products.push(part(&vec3.name, 1, 1));
    fixture.part_aabbs.insert(vec3, aabb([0.01, 0.01, 0.01]));

    let text = fixture.first_text();
    assert!(!text.contains("pub structure def vec3 {"), "{text}");
    assert_eq!(structure_block(&text, "vec3_2").len(), 1);
    let assembly = structure_block(&text, "Assembly");
    assert!(
        sub_line(&assembly, "dir_2").starts_with("    sub dir_2 = vec3_2() at transform3("),
        "{assembly:#?}"
    );
    let parsed = reify_syntax::parse(&text, module_key());
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
}

#[test]
fn a_part_named_with_a_c1_control_generates_and_parses() {
    let mut fixture: Fixture = small();
    let bracket = pref("Bracket\u{96}A", 1);
    fixture.components_mut("Container").push(component(
        bracket.clone(),
        "Bracket-1",
        crate::fixture_trees::IDENTITY,
        [0.5, 0.5, 0.0],
    ));
    fixture.products.push(part(&bracket.name, 1, 1));
    fixture
        .part_aabbs
        .insert(bracket.clone(), aabb([0.02, 0.02, 0.01]));

    let text = fixture
        .generate(None, REGENERATED_AT)
        .expect("a C1 control in a part name generates")
        .text;
    let expected = format!(
        "param geometry : Solid = step_solid(\"../vendor/container.step\", \
         \"Bracket%C2%96A#1\", \"{}\")",
        hex()
    );
    assert!(
        text.lines().any(|line| line.trim() == expected),
        "no `{expected}` line in the generated text:\n{text}"
    );
    let parsed = reify_syntax::parse(&text, module_key());
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let module = GeneratedModule::parse(&text).expect("the generated module reads back");
    assert!(
        module
            .identity()
            .products
            .iter()
            .any(|record| record.product.name == bracket.name && record.product.dedupe == 1),
        "{:#?}",
        module.identity().products
    );
}

#[test]
fn a_string_no_literal_can_carry_is_a_typed_error_not_a_panic() {
    let cases = [
        ("2026-12-04T00:00:00Z\"", '"'),
        ("2026-12-04T00:00:00Z\u{96}", '\u{96}'),
    ];
    for (regenerated_at, offending) in cases {
        let error = small()
            .generate(None, regenerated_at)
            .expect_err(&format!("{regenerated_at:?} must be rejected"));
        assert!(
            matches!(
                &error,
                GenerateError::UnrepresentableLiteral { text, character }
                    if text == regenerated_at && *character == offending
            ),
            "{error:?}"
        );
        assert_eq!(error.code(), "E_STEP_UNREPRESENTABLE_LITERAL");
        assert!(
            error
                .to_string()
                .starts_with("E_STEP_UNREPRESENTABLE_LITERAL"),
            "{error}"
        );
    }
}

#[test]
fn a_source_path_a_string_literal_cannot_carry_is_rejected() {
    for (source, offending) in [
        ("../vendor/{container}.step", '{'),
        ("../vendor/\"container\".step", '"'),
    ] {
        let error = small()
            .generate_from(source, None, REGENERATED_AT)
            .expect_err(&format!("{source:?} must be rejected"));
        assert!(
            matches!(
                &error,
                GenerateError::UnrepresentablePath { path, character }
                    if path == source && *character == offending
            ),
            "{error:?}"
        );
        assert_eq!(error.code(), "E_STEP_UNREPRESENTABLE_PATH");
        let message = error.to_string();
        assert!(
            message.starts_with("E_STEP_UNREPRESENTABLE_PATH"),
            "{message}"
        );
        assert!(
            message.contains(&format!("{offending:?}")),
            "{offending:?} in {message}"
        );
    }
}
