//! Identity-preserving regeneration (D8): a regeneration from the previous
//! module keeps every identifier it can match, records the matches that
//! deserve review, and retires the rest for good.

use reify_foreign_module::{
    Change, GeneratedModule, Generation, OccurrenceChange, ProductKey, Rematch, RetiredRecord,
};
use reify_ir::{Component, ProductKind};

use crate::fixture_trees::{
    Fixture, IDENTITY, REGENERATED_AT, aabb, component, part, pref, rotated, small,
};
use crate::generate_golden::{structure_block, sub_line, sub_names};

const SECOND_AT: &str = "2026-12-05T00:00:00Z";
const THIRD_AT: &str = "2026-12-06T00:00:00Z";
/// CornerCasting's re-match bound: the diagonal of its 178 × 162 × 118 mm box.
const CASTING_BOUND_MM: f64 = 268.052233716;
const TOLERANCE_MM: f64 = 1e-6;

fn parse(text: &str) -> GeneratedModule {
    GeneratedModule::parse(text).expect("generated text parses")
}

fn regenerate(fixture: &Fixture, previous: &str, regenerated_at: &str) -> Generation {
    fixture
        .generate(Some(&parse(previous)), regenerated_at)
        .expect("fixture regenerates")
}

fn key(name: &str) -> ProductKey {
    ProductKey {
        name: name.to_string(),
        dedupe: 1,
    }
}

fn casting(fixture: &mut Fixture, number: usize) -> &mut Component {
    let components = fixture.components_mut("Container");
    let instance = format!("CornerCasting-{number}");
    components
        .iter_mut()
        .find(|component| component.instance_name == instance)
        .unwrap_or_else(|| panic!("no {instance}"))
}

fn remove_casting(fixture: &mut Fixture, number: usize) {
    let instance = format!("CornerCasting-{number}");
    fixture
        .components_mut("Container")
        .retain(|component| component.instance_name != instance);
}

fn change(scope: &str, identifier: &str, change: Change) -> OccurrenceChange {
    OccurrenceChange {
        scope: pref(scope, 1),
        identifier: identifier.to_string(),
        change,
    }
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= TOLERANCE_MM,
        "{what}: {actual} != {expected}"
    );
}

fn assembly_subs(text: &str) -> Vec<String> {
    sub_names(&structure_block(text, "Assembly"))
}

fn assert_flat_keeps_nested_identifiers(text: &str) {
    let flat = sub_names(&structure_block(text, "Flat"));
    for nested in ["side_wall_1__panel_1", "side_wall_1__rail_1"] {
        assert!(flat.iter().any(|id| id == nested), "{nested} in {flat:?}");
    }
}

/// `small` with every reference to the product `from#1` renamed `to#1`.
fn with_product_renamed(mut fixture: Fixture, from: &str, to: &str) -> Fixture {
    for node in &mut fixture.products {
        if node.product.name == from {
            node.product.name = to.to_string();
        }
        if let ProductKind::Assembly { components } = &mut node.kind {
            for component in components {
                if component.product.name == from {
                    component.product.name = to.to_string();
                }
            }
        }
    }
    if let Some(bounds) = fixture.part_aabbs.remove(&pref(from, 1)) {
        fixture.part_aabbs.insert(pref(to, 1), bounds);
    }
    fixture
}

/// Adds the part `Side-Wall#1` as Container's first component and as the
/// tree's second product, ahead of any `Side Wall` in traversal order.
fn with_dashed_side_wall(mut fixture: Fixture) -> Fixture {
    let dashed = pref("Side-Wall", 1);
    fixture.products.insert(1, part(&dashed.name, 1, 1));
    fixture
        .part_aabbs
        .insert(dashed.clone(), aabb([0.5, 0.02, 0.3]));
    fixture.components_mut("Container").insert(
        0,
        component(dashed, "SidePanel-1", IDENTITY, [0.0, 0.0, 1.0]),
    );
    fixture
}

/// `small` plus a part `Bolt#1` placed by two components both named
/// "Bolt", at `placements` in component order.
fn with_two_bolts(placements: [[f64; 3]; 2]) -> Fixture {
    let mut fixture = small();
    let bolt = pref("Bolt", 1);
    for at in placements {
        fixture
            .components_mut("Container")
            .push(component(bolt.clone(), "Bolt", IDENTITY, at));
    }
    fixture.products.push(part(&bolt.name, 1, 1));
    fixture.part_aabbs.insert(bolt, aabb([0.008, 0.008, 0.03]));
    fixture
}

#[test]
fn same_named_instances_reordered_keep_their_identifiers_in_place() {
    const NEAR: [f64; 3] = [0.5, 0.5, 0.0];
    const FAR: [f64; 3] = [0.6, 0.5, 0.0];
    let gen1 = with_two_bolts([NEAR, FAR]).first_text();
    let assembly = structure_block(&gen1, "Assembly");
    assert!(sub_line(&assembly, "bolt").ends_with("vec3(500.0mm, 500.0mm, 0.0mm))"));
    assert!(sub_line(&assembly, "bolt_2").ends_with("vec3(600.0mm, 500.0mm, 0.0mm))"));

    let gen2 = regenerate(&with_two_bolts([FAR, NEAR]), &gen1, SECOND_AT);
    assert!(
        gen2.delta.occurrences.is_empty(),
        "{:?}",
        gen2.delta.occurrences
    );
    let module = parse(&gen2.text);
    assert!(module.identity().rematched.is_empty(), "{module:#?}");
    assert!(module.identity().retired.is_empty(), "{module:#?}");
    let assembly = structure_block(&gen2.text, "Assembly");
    assert!(
        sub_line(&assembly, "bolt").ends_with("vec3(500.0mm, 500.0mm, 0.0mm))"),
        "{assembly:#?}"
    );
    assert!(
        sub_line(&assembly, "bolt_2").ends_with("vec3(600.0mm, 500.0mm, 0.0mm))"),
        "{assembly:#?}"
    );
}

#[test]
fn a_move_within_the_bound_keeps_the_identifier_and_reports_the_move() {
    let gen1 = small().first_text();
    let mut moved = small();
    casting(&mut moved, 2).location.translation = [1.05, 0.0, 0.0];
    let gen2 = regenerate(&moved, &gen1, SECOND_AT);

    let assembly = structure_block(&gen2.text, "Assembly");
    assert!(
        sub_line(&assembly, "corner_casting_2").ends_with("vec3(1050.0mm, 0.0mm, 0.0mm))"),
        "{assembly:#?}"
    );
    let [moved_change] = &gen2.delta.occurrences[..] else {
        panic!("one change expected: {:?}", gen2.delta.occurrences);
    };
    assert_eq!(moved_change.scope, pref("Container", 1));
    assert_eq!(moved_change.identifier, "corner_casting_2");
    match moved_change.change {
        Change::Moved { distance_mm } => assert_close(distance_mm, 50.0, "distance"),
        ref other => panic!("expected Moved, got {other:?}"),
    }
    assert!(parse(&gen2.text).identity().rematched.is_empty());
    assert_flat_keeps_nested_identifiers(&gen2.text);
}

#[test]
fn a_move_beyond_the_bound_keeps_the_identifier_and_records_a_rematch() {
    let gen1 = small().first_text();
    let mut moved = small();
    casting(&mut moved, 2).location.translation = [1.5, 0.0, 0.0];
    let gen2 = regenerate(&moved, &gen1, SECOND_AT);

    let assembly = structure_block(&gen2.text, "Assembly");
    assert!(
        sub_line(&assembly, "corner_casting_2").ends_with("vec3(1500.0mm, 0.0mm, 0.0mm))"),
        "{assembly:#?}"
    );
    let module = parse(&gen2.text);
    let [record] = &module.identity().rematched[..] else {
        panic!("one rematched record expected: {module:#?}");
    };
    assert_eq!(record.scope, key("Container"));
    assert_eq!(record.id, "corner_casting_2");
    assert_eq!(record.previous_instance, "CornerCasting-2");
    assert_eq!(record.instance, "CornerCasting-2");
    assert_eq!(record.previous_at_mm, [1000.0, 0.0, 0.0]);
    assert_eq!(record.at_mm, [1500.0, 0.0, 0.0]);
    assert_eq!(record.rematched_at, SECOND_AT);
    match record.reason {
        Rematch::MovedBeyondBound {
            distance_mm,
            bound_mm,
        } => {
            assert_close(distance_mm, 500.0, "distance");
            assert_close(bound_mm, CASTING_BOUND_MM, "bound");
        }
        other => panic!("expected MovedBeyondBound, got {other:?}"),
    }
    assert_eq!(
        gen2.delta.occurrences,
        [change(
            "Container",
            "corner_casting_2",
            Change::Rematched(record.reason)
        )]
    );
    assert_flat_keeps_nested_identifiers(&gen2.text);
}

#[test]
fn an_instance_renamed_in_place_keeps_its_identifier_by_placement() {
    let gen1 = small().first_text();
    let mut renamed = small();
    casting(&mut renamed, 3).instance_name = "CC-3".to_string();
    let gen2 = regenerate(&renamed, &gen1, SECOND_AT);

    assert_eq!(
        assembly_subs(&gen2.text),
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
    let module = parse(&gen2.text);
    let occurrence = module
        .identity()
        .occurrences
        .iter()
        .find(|record| record.id == "corner_casting_3")
        .expect("corner_casting_3 is kept");
    assert_eq!(occurrence.instance, "CC-3");
    let [record] = &module.identity().rematched[..] else {
        panic!("one rematched record expected: {module:#?}");
    };
    assert_eq!(record.id, "corner_casting_3");
    assert_eq!(record.reason, Rematch::ByPlacement { distance_mm: 0.0 });
    assert_eq!(record.previous_instance, "CornerCasting-3");
    assert_eq!(record.instance, "CC-3");
    assert_eq!(record.previous_at_mm, [0.0, 800.0, 0.0]);
    assert_eq!(record.at_mm, [0.0, 800.0, 0.0]);
    assert_eq!(record.rematched_at, SECOND_AT);
    assert_eq!(
        gen2.delta.occurrences,
        [change(
            "Container",
            "corner_casting_3",
            Change::Rematched(Rematch::ByPlacement { distance_mm: 0.0 })
        )]
    );
    assert_flat_keeps_nested_identifiers(&gen2.text);
}

#[test]
fn a_renamed_instance_moved_beyond_the_bound_is_retired_and_replaced() {
    let gen1 = small().first_text();
    let mut renamed = small();
    let cc3 = casting(&mut renamed, 3);
    cc3.instance_name = "CC-3".to_string();
    cc3.location.translation = [0.0, 1.3, 0.0];
    let gen2 = regenerate(&renamed, &gen1, SECOND_AT);

    assert_eq!(
        assembly_subs(&gen2.text),
        [
            "corner_casting_1",
            "corner_casting_2",
            "cc_3",
            "corner_casting_4",
            "side_wall_1",
            "weldment_1",
            "source"
        ]
    );
    let module = parse(&gen2.text);
    assert!(module.identity().rematched.is_empty(), "{module:#?}");
    assert_eq!(
        module.identity().retired,
        [RetiredRecord::Occurrence {
            scope: key("Container"),
            id: "corner_casting_3".to_string(),
            instance: "CornerCasting-3".to_string(),
            product: key("CornerCasting"),
            retired_at: SECOND_AT.to_string(),
        }]
    );
    assert_eq!(
        gen2.delta.occurrences,
        [
            change("Container", "cc_3", Change::Added),
            change("Container", "corner_casting_3", Change::Retired),
        ]
    );
    assert_flat_keeps_nested_identifiers(&gen2.text);
}

#[test]
fn a_removed_occurrence_is_retired() {
    let gen1 = small().first_text();
    let mut removed = small();
    remove_casting(&mut removed, 4);
    let gen2 = regenerate(&removed, &gen1, SECOND_AT);

    assert_eq!(
        assembly_subs(&gen2.text),
        [
            "corner_casting_1",
            "corner_casting_2",
            "corner_casting_3",
            "side_wall_1",
            "weldment_1",
            "source"
        ]
    );
    let flat = sub_names(&structure_block(&gen2.text, "Flat"));
    assert!(!flat.iter().any(|id| id == "corner_casting_4"), "{flat:?}");
    assert_eq!(
        parse(&gen2.text).identity().retired,
        [RetiredRecord::Occurrence {
            scope: key("Container"),
            id: "corner_casting_4".to_string(),
            instance: "CornerCasting-4".to_string(),
            product: key("CornerCasting"),
            retired_at: SECOND_AT.to_string(),
        }]
    );
    assert_eq!(
        gen2.delta.occurrences,
        [change("Container", "corner_casting_4", Change::Retired)]
    );
    assert_flat_keeps_nested_identifiers(&gen2.text);
}

#[test]
fn an_added_occurrence_gets_a_fresh_identifier() {
    let gen1 = small().first_text();
    let mut added = small();
    added.components_mut("Container").insert(
        4,
        component(
            pref("CornerCasting", 1),
            "CornerCasting-5",
            IDENTITY,
            [0.5, 0.0, 0.0],
        ),
    );
    let gen2 = regenerate(&added, &gen1, SECOND_AT);

    assert_eq!(
        assembly_subs(&gen2.text),
        [
            "corner_casting_1",
            "corner_casting_2",
            "corner_casting_3",
            "corner_casting_4",
            "corner_casting_5",
            "side_wall_1",
            "weldment_1",
            "source"
        ]
    );
    assert_eq!(
        gen2.delta.occurrences,
        [change("Container", "corner_casting_5", Change::Added)]
    );
    assert_flat_keeps_nested_identifiers(&gen2.text);
}

#[test]
fn a_retired_identifier_is_never_handed_out_again() {
    let gen1 = small().first_text();
    let mut removed = small();
    remove_casting(&mut removed, 4);
    let gen2 = regenerate(&removed, &gen1, SECOND_AT);
    let gen3 = regenerate(&small(), &gen2.text, THIRD_AT);

    assert_eq!(
        assembly_subs(&gen3.text),
        [
            "corner_casting_1",
            "corner_casting_2",
            "corner_casting_3",
            "corner_casting_4_2",
            "side_wall_1",
            "weldment_1",
            "source"
        ]
    );
    let retired = parse(&gen2.text).identity().retired.clone();
    assert_eq!(retired.len(), 1);
    assert_eq!(parse(&gen3.text).identity().retired, retired);
    assert_eq!(
        gen3.delta.occurrences,
        [change("Container", "corner_casting_4_2", Change::Added)]
    );
    assert_flat_keeps_nested_identifiers(&gen3.text);
}

#[test]
fn rematched_records_live_one_regeneration_and_retired_records_forever() {
    let gen1 = small().first_text();
    let mut edited = small();
    casting(&mut edited, 2).location.translation = [1.5, 0.0, 0.0];
    remove_casting(&mut edited, 4);
    let gen2 = regenerate(&edited, &gen1, SECOND_AT);
    let module2 = parse(&gen2.text);
    assert_eq!(module2.identity().rematched.len(), 1, "{module2:#?}");
    assert_eq!(module2.identity().retired.len(), 1, "{module2:#?}");

    let gen3 = regenerate(&edited, &gen2.text, THIRD_AT);
    let module3 = parse(&gen3.text);
    assert!(module3.identity().rematched.is_empty(), "{module3:#?}");
    assert_eq!(module3.identity().retired, module2.identity().retired);
    assert!(
        gen3.delta.occurrences.is_empty(),
        "{:?}",
        gen3.delta.occurrences
    );
    assert_flat_keeps_nested_identifiers(&gen3.text);
}

#[test]
fn a_structure_identifier_survives_a_colliding_newcomer_that_comes_first() {
    let spaced = with_product_renamed(small(), "SideWall", "Side Wall");
    let gen1 = spaced.first_text();
    assert_eq!(
        sub_names(&structure_block(&gen1, "Side_Wall")),
        ["panel_1", "rail_1"]
    );

    let grown = with_dashed_side_wall(spaced);
    let gen2 = regenerate(&grown, &gen1, SECOND_AT);

    assert_eq!(
        sub_names(&structure_block(&gen2.text, "Side_Wall")),
        ["panel_1", "rail_1"]
    );
    let dashed = structure_block(&gen2.text, "Side_Wall_2");
    assert_eq!(dashed.len(), 1, "{dashed:#?}");
    assert!(dashed[0].contains("\"Side-Wall#1\""), "{dashed:#?}");
    let products: Vec<(String, ProductKey)> = parse(&gen2.text)
        .identity()
        .products
        .iter()
        .map(|record| (record.structure.clone(), record.product.clone()))
        .collect();
    assert!(products.contains(&("Side_Wall".to_string(), key("Side Wall"))));
    assert!(products.contains(&("Side_Wall_2".to_string(), key("Side-Wall"))));
    let assembly = structure_block(&gen2.text, "Assembly");
    assert!(sub_line(&assembly, "side_panel_1").contains("= Side_Wall_2() at "));
    assert!(sub_line(&assembly, "side_wall_1").contains("= Side_Wall() at "));
    assert_flat_keeps_nested_identifiers(&gen2.text);
}

#[test]
fn a_vanished_products_structure_identifier_is_retired_for_good() {
    let spaced = with_product_renamed(small(), "SideWall", "Side Wall");
    let gen1 = spaced.first_text();
    let mut shrunk = spaced.clone();
    shrunk
        .components_mut("Container")
        .retain(|component| component.product.name != "Side Wall");
    shrunk
        .products
        .retain(|node| node.product.name != "Side Wall");
    let gen2 = regenerate(&shrunk, &gen1, SECOND_AT);

    let retired = parse(&gen2.text).identity().retired.clone();
    for expected in [
        RetiredRecord::Product {
            structure: "Side_Wall".to_string(),
            product: key("Side Wall"),
            retired_at: SECOND_AT.to_string(),
        },
        RetiredRecord::Occurrence {
            scope: key("Container"),
            id: "side_wall_1".to_string(),
            instance: "SideWall-1".to_string(),
            product: key("Side Wall"),
            retired_at: SECOND_AT.to_string(),
        },
    ] {
        assert!(retired.contains(&expected), "{expected:?} in {retired:#?}");
    }

    let regrown = with_dashed_side_wall(shrunk);
    let gen3 = regenerate(&regrown, &gen2.text, THIRD_AT);
    assert!(
        gen3.text.contains("\npub structure def Side_Wall_2 {\n"),
        "{}",
        gen3.text
    );
    assert!(
        !gen3.text.contains("\npub structure def Side_Wall {\n"),
        "{}",
        gen3.text
    );
}

#[test]
fn regenerating_an_unchanged_tree_at_the_same_instant_is_a_fixpoint() {
    for fixture in [small(), rotated()] {
        let gen1 = fixture.first_text();
        let again = regenerate(&fixture, &gen1, REGENERATED_AT);
        assert!(
            again.text == gen1,
            "the regeneration differs from its previous module:\n{}",
            again.text
        );
        assert!(
            again.delta.occurrences.is_empty(),
            "{:?}",
            again.delta.occurrences
        );
    }
}

#[test]
fn a_regeneration_is_deterministic() {
    let gen1 = small().first_text();
    let mut edited = small();
    casting(&mut edited, 2).location.translation = [1.5, 0.0, 0.0];
    casting(&mut edited, 3).instance_name = "CC-3".to_string();
    remove_casting(&mut edited, 4);
    edited.components_mut("Container").push(component(
        pref("CornerCasting", 1),
        "CornerCasting-5",
        IDENTITY,
        [0.5, 0.0, 0.0],
    ));
    let first = regenerate(&edited, &gen1, SECOND_AT);
    let second = regenerate(&edited, &gen1, SECOND_AT);
    assert_eq!(first, second);
    assert_flat_keeps_nested_identifiers(&first.text);
}

#[test]
fn an_unnamed_instance_keeps_its_identifier_by_placement() {
    let mut unnamed = small();
    casting(&mut unnamed, 3).instance_name = String::new();
    let gen1 = unnamed.first_text();
    assert_eq!(
        assembly_subs(&gen1)[..4],
        [
            "corner_casting_1",
            "corner_casting_2",
            "corner_casting_3",
            "corner_casting_4"
        ]
    );

    let unchanged = regenerate(&unnamed, &gen1, REGENERATED_AT);
    assert!(
        unchanged.text == gen1,
        "an unnamed instance in its previous place is unchanged:\n{}",
        unchanged.text
    );
    assert!(unchanged.delta.occurrences.is_empty());

    let mut moved = unnamed.clone();
    let cc3 = moved
        .components_mut("Container")
        .iter_mut()
        .find(|component| component.instance_name.is_empty())
        .unwrap();
    cc3.location.translation = [0.0, 0.85, 0.0];
    let gen2 = regenerate(&moved, &gen1, SECOND_AT);
    let module = parse(&gen2.text);
    let [record] = &module.identity().rematched[..] else {
        panic!("one rematched record expected: {module:#?}");
    };
    assert_eq!(record.id, "corner_casting_3");
    match record.reason {
        Rematch::ByPlacement { distance_mm } => assert_close(distance_mm, 50.0, "distance"),
        other => panic!("expected ByPlacement, got {other:?}"),
    }
}
