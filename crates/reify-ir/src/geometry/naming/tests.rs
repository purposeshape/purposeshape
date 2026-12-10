use super::*;
use crate::geometry_id::{CapKind, KernelId};

// --- task 5a (#2573): SweepOpHistoryRecords (single-parent sweep ops) ---

#[test]
fn sweep_op_history_records_default_is_empty() {
    let records = SweepOpHistoryRecords::default();
    assert!(records.face_modified.is_empty());
    assert!(records.face_generated.is_empty());
    assert!(records.face_deleted.is_empty());
    assert!(records.edge_modified.is_empty());
    assert!(records.edge_generated.is_empty());
    assert!(records.edge_deleted.is_empty());
    assert!(records.start_cap_face_indices.is_empty());
    assert!(records.end_cap_face_indices.is_empty());
}

#[test]
fn sweep_op_history_records_construct_with_all_vec_fields() {
    // Smoke-test that every field is a populated `Vec<...>` of the expected
    // record type. Mirrors the BooleanOpHistoryRecords field shape but with
    // explicit cap-index lists for caps (Modified/Generated alone do not
    // identify which faces are caps; the cap lists come from
    // BRepBuilderAPI_Sweep::FirstShape()/LastShape()).
    let records = SweepOpHistoryRecords {
        silent_drop_count: 0,
        face_modified: vec![HistoryRecord {
            parent_index: 0,
            parent_subshape_index: 1,
            result_subshape_index: 2,
        }],
        face_generated: vec![HistoryRecord {
            parent_index: 0,
            parent_subshape_index: 0,
            result_subshape_index: 7,
        }],
        face_deleted: vec![DeletedRecord {
            parent_index: 0,
            parent_subshape_index: 9,
        }],
        edge_modified: vec![HistoryRecord {
            parent_index: 0,
            parent_subshape_index: 3,
            result_subshape_index: 4,
        }],
        edge_generated: vec![HistoryRecord {
            parent_index: 0,
            parent_subshape_index: 5,
            result_subshape_index: 6,
        }],
        edge_deleted: vec![DeletedRecord {
            parent_index: 0,
            parent_subshape_index: 8,
        }],
        start_cap_face_indices: vec![5, 6],
        end_cap_face_indices: vec![7],
        unsynthesized_profile_edge_count: 0,
        duplicate_parent_subshape_index_count: 0,
    };
    assert_eq!(records.face_modified.len(), 1);
    assert_eq!(records.face_generated.len(), 1);
    assert_eq!(records.face_deleted.len(), 1);
    assert_eq!(records.edge_modified.len(), 1);
    assert_eq!(records.edge_generated.len(), 1);
    assert_eq!(records.edge_deleted.len(), 1);
    assert_eq!(records.start_cap_face_indices, vec![5_u32, 6]);
    assert_eq!(records.end_cap_face_indices, vec![7_u32]);
}

#[test]
fn sweep_op_history_records_clone_preserves_value() {
    let records = SweepOpHistoryRecords {
        silent_drop_count: 0,
        face_modified: Vec::new(),
        face_generated: vec![HistoryRecord {
            parent_index: 0,
            parent_subshape_index: 0,
            result_subshape_index: 7,
        }],
        face_deleted: Vec::new(),
        edge_modified: Vec::new(),
        edge_generated: Vec::new(),
        edge_deleted: Vec::new(),
        start_cap_face_indices: vec![5],
        end_cap_face_indices: vec![6],
        unsynthesized_profile_edge_count: 0,
        duplicate_parent_subshape_index_count: 0,
    };
    let cloned = records.clone();
    assert_eq!(records, cloned);
    assert_eq!(cloned.start_cap_face_indices, vec![5_u32]);
    assert_eq!(cloned.end_cap_face_indices, vec![6_u32]);
}

#[test]
fn sweep_op_history_records_full_revolution_has_empty_cap_lists() {
    // For a full-2π revolve, FirstShape() and LastShape() reference the
    // same closed surface; the FFI layer leaves both cap lists empty in
    // that case. The record type allows expressing this directly.
    let records = SweepOpHistoryRecords {
        face_generated: vec![HistoryRecord {
            parent_index: 0,
            parent_subshape_index: 0,
            result_subshape_index: 0,
        }],
        ..SweepOpHistoryRecords::default()
    };
    assert!(records.start_cap_face_indices.is_empty());
    assert!(records.end_cap_face_indices.is_empty());
    assert_eq!(records.face_generated.len(), 1);
}

// --- task 5a (#2573): AttributeHistory enum + execute_with_history default ---

#[test]
fn attribute_history_variants_construct_and_match() {
    // None — used by non-OCCT kernels and non-attributable ops.
    let none = AttributeHistory::None;
    match &none {
        AttributeHistory::None => {}
        _ => panic!("expected AttributeHistory::None"),
    }

    // Extrude — wraps SweepOpHistoryRecords.
    let extrude = AttributeHistory::Extrude(SweepOpHistoryRecords {
        start_cap_face_indices: vec![5],
        end_cap_face_indices: vec![6],
        ..SweepOpHistoryRecords::default()
    });
    match &extrude {
        AttributeHistory::Extrude(records) => {
            assert_eq!(records.start_cap_face_indices, vec![5_u32]);
            assert_eq!(records.end_cap_face_indices, vec![6_u32]);
        }
        _ => panic!("expected AttributeHistory::Extrude"),
    }

    // Revolve — same shape as Extrude but a distinct variant so the
    // dispatch site can route per-op.
    let revolve = AttributeHistory::Revolve(SweepOpHistoryRecords::default());
    match &revolve {
        AttributeHistory::Revolve(records) => {
            assert!(records.start_cap_face_indices.is_empty());
            assert!(records.end_cap_face_indices.is_empty());
        }
        _ => panic!("expected AttributeHistory::Revolve"),
    }
}

#[test]
fn attribute_history_variants_are_distinct_via_partial_eq() {
    let none = AttributeHistory::None;
    let extrude = AttributeHistory::Extrude(SweepOpHistoryRecords::default());
    let revolve = AttributeHistory::Revolve(SweepOpHistoryRecords::default());

    assert_ne!(none, extrude);
    assert_ne!(none, revolve);
    // Same SweepOpHistoryRecords payload, different enum tag → !=.
    assert_ne!(extrude, revolve);
}

#[test]
fn attribute_history_clone_round_trips() {
    let extrude = AttributeHistory::Extrude(SweepOpHistoryRecords {
        start_cap_face_indices: vec![1, 2],
        end_cap_face_indices: vec![3],
        ..SweepOpHistoryRecords::default()
    });
    let cloned = extrude.clone();
    assert_eq!(extrude, cloned);
}

#[test]
fn attribute_history_debug_includes_variant_name() {
    let dbg = format!("{:?}", AttributeHistory::None);
    assert!(dbg.contains("None"), "expected None in {dbg}");
    let dbg = format!(
        "{:?}",
        AttributeHistory::Extrude(SweepOpHistoryRecords::default())
    );
    assert!(dbg.contains("Extrude"), "expected Extrude in {dbg}");
    let dbg = format!(
        "{:?}",
        AttributeHistory::Revolve(SweepOpHistoryRecords::default())
    );
    assert!(dbg.contains("Revolve"), "expected Revolve in {dbg}");
}

// --- task 5b (#2619): LoftOpHistoryRecords (multi-parent loft op) ---

#[test]
fn loft_op_history_records_default_is_empty() {
    let records = LoftOpHistoryRecords::default();
    assert!(records.face_modified.is_empty());
    assert!(records.face_generated.is_empty());
    assert!(records.face_deleted.is_empty());
    assert!(records.edge_modified.is_empty());
    assert!(records.edge_generated.is_empty());
    assert!(records.edge_deleted.is_empty());
    assert!(records.start_cap_face_indices.is_empty());
    assert!(records.end_cap_face_indices.is_empty());
}

#[test]
fn loft_op_history_records_construct_with_all_vec_fields() {
    // For loft, parent_index = section index (0..N-1 across N profiles).
    // Field shape mirrors SweepOpHistoryRecords without the diagnostic
    // counters (those are revolve-synthesis-specific).
    let records = LoftOpHistoryRecords {
        face_modified: vec![HistoryRecord {
            parent_index: 0,
            parent_subshape_index: 1,
            result_subshape_index: 2,
        }],
        face_generated: vec![
            HistoryRecord {
                parent_index: 0,
                parent_subshape_index: 0,
                result_subshape_index: 4,
            },
            HistoryRecord {
                parent_index: 1,
                parent_subshape_index: 0,
                result_subshape_index: 5,
            },
        ],
        face_deleted: vec![DeletedRecord {
            parent_index: 0,
            parent_subshape_index: 9,
        }],
        edge_modified: vec![HistoryRecord {
            parent_index: 1,
            parent_subshape_index: 3,
            result_subshape_index: 4,
        }],
        edge_generated: vec![HistoryRecord {
            parent_index: 0,
            parent_subshape_index: 5,
            result_subshape_index: 6,
        }],
        edge_deleted: vec![DeletedRecord {
            parent_index: 1,
            parent_subshape_index: 8,
        }],
        start_cap_face_indices: vec![5, 6],
        end_cap_face_indices: vec![7],
    };
    assert_eq!(records.face_modified.len(), 1);
    assert_eq!(records.face_generated.len(), 2);
    assert_eq!(records.face_deleted.len(), 1);
    assert_eq!(records.edge_modified.len(), 1);
    assert_eq!(records.edge_generated.len(), 1);
    assert_eq!(records.edge_deleted.len(), 1);
    assert_eq!(records.start_cap_face_indices, vec![5_u32, 6]);
    assert_eq!(records.end_cap_face_indices, vec![7_u32]);
    // Confirm parent_index distinguishes sections.
    assert_eq!(records.face_generated[0].parent_index, 0);
    assert_eq!(records.face_generated[1].parent_index, 1);
}

#[test]
fn loft_op_history_records_clone_preserves_value() {
    let records = LoftOpHistoryRecords {
        face_modified: Vec::new(),
        face_generated: vec![HistoryRecord {
            parent_index: 1,
            parent_subshape_index: 0,
            result_subshape_index: 7,
        }],
        face_deleted: Vec::new(),
        edge_modified: Vec::new(),
        edge_generated: Vec::new(),
        edge_deleted: Vec::new(),
        start_cap_face_indices: vec![5],
        end_cap_face_indices: vec![6],
    };
    let cloned = records.clone();
    assert_eq!(records, cloned);
    assert_eq!(cloned.start_cap_face_indices, vec![5_u32]);
    assert_eq!(cloned.end_cap_face_indices, vec![6_u32]);
}

// --- task 5b (#2619): AttributeHistory::Sweep + AttributeHistory::Loft ---

#[test]
fn attribute_history_sweep_and_loft_variants_construct_and_match() {
    // Sweep wraps SweepOpHistoryRecords (single parent).
    let sweep = AttributeHistory::Sweep(SweepOpHistoryRecords {
        start_cap_face_indices: vec![5],
        end_cap_face_indices: vec![6],
        ..SweepOpHistoryRecords::default()
    });
    match &sweep {
        AttributeHistory::Sweep(records) => {
            assert_eq!(records.start_cap_face_indices, vec![5_u32]);
            assert_eq!(records.end_cap_face_indices, vec![6_u32]);
        }
        _ => panic!("expected AttributeHistory::Sweep"),
    }

    // Loft wraps LoftOpHistoryRecords (multi-parent).
    let loft = AttributeHistory::Loft(LoftOpHistoryRecords {
        start_cap_face_indices: vec![1],
        end_cap_face_indices: vec![2],
        ..LoftOpHistoryRecords::default()
    });
    match &loft {
        AttributeHistory::Loft(records) => {
            assert_eq!(records.start_cap_face_indices, vec![1_u32]);
            assert_eq!(records.end_cap_face_indices, vec![2_u32]);
        }
        _ => panic!("expected AttributeHistory::Loft"),
    }
}

#[test]
fn attribute_history_sweep_and_loft_variants_distinct_from_extrude_revolve_none() {
    let none = AttributeHistory::None;
    let extrude = AttributeHistory::Extrude(SweepOpHistoryRecords::default());
    let revolve = AttributeHistory::Revolve(SweepOpHistoryRecords::default());
    let sweep = AttributeHistory::Sweep(SweepOpHistoryRecords::default());
    let loft = AttributeHistory::Loft(LoftOpHistoryRecords::default());

    assert_ne!(sweep, none);
    assert_ne!(sweep, extrude);
    assert_ne!(sweep, revolve);
    assert_ne!(sweep, loft);

    assert_ne!(loft, none);
    assert_ne!(loft, extrude);
    assert_ne!(loft, revolve);
}

#[test]
fn attribute_history_sweep_and_loft_clone_round_trips() {
    let sweep = AttributeHistory::Sweep(SweepOpHistoryRecords {
        start_cap_face_indices: vec![1, 2],
        end_cap_face_indices: vec![3],
        ..SweepOpHistoryRecords::default()
    });
    let cloned = sweep.clone();
    assert_eq!(sweep, cloned);

    let loft = AttributeHistory::Loft(LoftOpHistoryRecords {
        start_cap_face_indices: vec![4],
        end_cap_face_indices: vec![5, 6],
        ..LoftOpHistoryRecords::default()
    });
    let cloned = loft.clone();
    assert_eq!(loft, cloned);
}

#[test]
fn attribute_history_sweep_and_loft_debug_format() {
    let dbg = format!(
        "{:?}",
        AttributeHistory::Sweep(SweepOpHistoryRecords::default())
    );
    assert!(dbg.contains("Sweep"), "expected Sweep in {dbg}");
    let dbg = format!(
        "{:?}",
        AttributeHistory::Loft(LoftOpHistoryRecords::default())
    );
    assert!(dbg.contains("Loft"), "expected Loft in {dbg}");
}

#[test]
fn topology_attribute_full_construction_pattern_match() {
    let attr = TopologyAttribute {
        feature_id: FeatureId::realization("Boss", 0),
        role: Role::Cap(CapKind::Top),
        local_index: 4,
        user_label: Some("top_face".to_string()),
        mod_history: vec![ModEntry {
            splitting_feature_id: FeatureId::realization("Slot", 0),
            split_index: 1,
        }],
    };
    let TopologyAttribute {
        feature_id,
        role,
        local_index,
        user_label,
        mod_history,
    } = &attr;
    assert_eq!(*feature_id, FeatureId::realization("Boss", 0));
    assert_eq!(*role, Role::Cap(CapKind::Top));
    assert_eq!(*local_index, 4);
    assert_eq!(user_label.as_deref(), Some("top_face"));
    assert_eq!(mod_history.len(), 1);
}

#[test]
fn topology_attribute_default_no_label_no_history() {
    let attr = TopologyAttribute {
        feature_id: FeatureId::realization("Boss", 0),
        role: Role::Side,
        local_index: 0,
        user_label: None,
        mod_history: Vec::new(),
    };
    assert!(attr.user_label.is_none());
    assert!(attr.mod_history.is_empty());
}

#[test]
fn topology_attribute_equality_field_by_field() {
    let baseline = TopologyAttribute {
        feature_id: FeatureId::realization("X", 0),
        role: Role::Side,
        local_index: 1,
        user_label: None,
        mod_history: Vec::new(),
    };
    let same = baseline.clone();
    assert_eq!(baseline, same);

    let mut diff_feature = baseline.clone();
    diff_feature.feature_id = FeatureId::realization("Y", 0);
    assert_ne!(baseline, diff_feature);

    let mut diff_role = baseline.clone();
    diff_role.role = Role::NewEdge;
    assert_ne!(baseline, diff_role);

    let mut diff_idx = baseline.clone();
    diff_idx.local_index = 2;
    assert_ne!(baseline, diff_idx);

    let mut diff_label = baseline.clone();
    diff_label.user_label = Some("foo".into());
    assert_ne!(baseline, diff_label);

    let mut diff_history = baseline.clone();
    diff_history.mod_history = vec![ModEntry {
        splitting_feature_id: FeatureId::realization("S", 0),
        split_index: 0,
    }];
    assert_ne!(baseline, diff_history);
}

#[test]
fn topology_attribute_clone_preserves_label_and_history() {
    let attr = TopologyAttribute {
        feature_id: FeatureId::realization("Boss", 0),
        role: Role::Cap(CapKind::Bottom),
        local_index: 2,
        user_label: Some("bottom".to_string()),
        mod_history: vec![
            ModEntry {
                splitting_feature_id: FeatureId::realization("S1", 0),
                split_index: 0,
            },
            ModEntry {
                splitting_feature_id: FeatureId::realization("S2", 0),
                split_index: 1,
            },
        ],
    };
    let cloned = attr.clone();
    assert_eq!(attr, cloned);
    assert_eq!(cloned.user_label.as_deref(), Some("bottom"));
    assert_eq!(cloned.mod_history.len(), 2);
}

#[test]
fn same_parent_as_returns_true_iff_parent_key_fields_match_excluding_mod_history() {
    // Baseline: two attributes sharing identical (feature_id, role, local_index,
    // user_label) but with DIFFERENT mod_history. The split-children signature.
    let a = TopologyAttribute {
        feature_id: FeatureId::realization("Boss", 0),
        role: Role::Side,
        local_index: 7,
        user_label: Some("seam".to_string()),
        mod_history: Vec::new(),
    };
    let b = TopologyAttribute {
        feature_id: FeatureId::realization("Boss", 0),
        role: Role::Side,
        local_index: 7,
        user_label: Some("seam".to_string()),
        mod_history: vec![ModEntry {
            splitting_feature_id: FeatureId::realization("Fuse", 0),
            split_index: 0,
        }],
    };
    // mod_history differs but parent-key fields all match → predicate true.
    assert!(a.same_parent_as(&b));
    // Symmetry: predicate is order-independent.
    assert!(b.same_parent_as(&a));

    // Diverging on each parent-key field in turn flips the predicate to false.
    let mut diff_feature = b.clone();
    diff_feature.feature_id = FeatureId::realization("Slot", 0);
    assert!(!a.same_parent_as(&diff_feature));

    let mut diff_role = b.clone();
    diff_role.role = Role::NewEdge;
    assert!(!a.same_parent_as(&diff_role));

    let mut diff_idx = b.clone();
    diff_idx.local_index = 8;
    assert!(!a.same_parent_as(&diff_idx));

    let mut diff_label = b.clone();
    diff_label.user_label = Some("rim".to_string());
    assert!(!a.same_parent_as(&diff_label));

    // None vs Some on user_label is also a parent-key difference.
    let mut diff_label_none = b.clone();
    diff_label_none.user_label = None;
    assert!(!a.same_parent_as(&diff_label_none));
}

fn make_attr(feature: &str, idx: u32) -> TopologyAttribute {
    TopologyAttribute {
        feature_id: FeatureId::realization(feature, 0),
        role: Role::Side,
        local_index: idx,
        user_label: None,
        mod_history: Vec::new(),
    }
}

#[test]
fn topology_attribute_table_default_is_empty() {
    let table = TopologyAttributeTable::default();
    assert!(table.is_empty());
    assert_eq!(table.len(), 0);
}

#[test]
fn topology_attribute_table_record_then_lookup() {
    let mut table = TopologyAttributeTable::default();
    let attr = make_attr("F", 0);
    let handle = KernelHandle {
        kernel: KernelId::Occt,
        id: GeometryHandleId(1),
    };
    table.record(handle, attr.clone());
    assert_eq!(table.lookup(handle), Some(&attr));
    assert_eq!(table.len(), 1);
    assert!(!table.is_empty());
}

#[test]
fn topology_attribute_table_lookup_unknown_returns_none() {
    let mut table = TopologyAttributeTable::default();
    table.record(
        KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(1),
        },
        make_attr("F", 0),
    );
    assert_eq!(
        table.lookup(KernelHandle {
            kernel: KernelId::Occt,
            id: GeometryHandleId(99),
        }),
        None
    );
}

#[test]
fn topology_attribute_table_record_overwrites_last_write_wins() {
    let mut table = TopologyAttributeTable::default();
    let first = make_attr("F", 0);
    let second = make_attr("G", 7);
    let handle = KernelHandle {
        kernel: KernelId::Occt,
        id: GeometryHandleId(1),
    };
    table.record(handle, first);
    table.record(handle, second.clone());
    assert_eq!(table.lookup(handle), Some(&second));
    assert_eq!(table.len(), 1);
}

#[test]
fn topology_attribute_table_iter_yields_all_recorded_entries() {
    let mut table = TopologyAttributeTable::default();
    let attr0 = make_attr("F", 0);
    let attr1 = make_attr("F", 1);
    let attr2 = make_attr("G", 0);
    let h1 = KernelHandle {
        kernel: KernelId::Occt,
        id: GeometryHandleId(1),
    };
    let h2 = KernelHandle {
        kernel: KernelId::Occt,
        id: GeometryHandleId(2),
    };
    let h3 = KernelHandle {
        kernel: KernelId::Occt,
        id: GeometryHandleId(3),
    };
    table.record(h1, attr0.clone());
    table.record(h2, attr1.clone());
    table.record(h3, attr2.clone());

    // iter() must yield exactly len() entries.
    assert_eq!(table.iter().count(), 3);

    // Collect into a HashMap so membership is order-agnostic
    // (TopologyAttributeTable iteration order is unspecified — HashMap-backed).
    let collected: std::collections::HashMap<KernelHandle, &TopologyAttribute> =
        table.iter().collect();
    assert_eq!(collected.len(), 3);
    assert_eq!(collected.get(&h1), Some(&&attr0));
    assert_eq!(collected.get(&h2), Some(&&attr1));
    assert_eq!(collected.get(&h3), Some(&&attr2));
}

/// The core behavioral RED for task #4351: `GeometryHandleId` is only
/// unique WITHIN a kernel, so the same numeric id minted by two
/// different kernels must resolve to two independent entries once the
/// table is keyed by the full `KernelHandle` — not collapse onto one
/// key the way a bare-`GeometryHandleId` key would.
#[test]
fn topology_attribute_table_distinguishes_same_id_across_kernels() {
    let mut table = TopologyAttributeTable::default();
    let attr_a = make_attr("F", 0);
    let attr_b = make_attr("G", 1);
    let occt_handle = KernelHandle {
        kernel: KernelId::Occt,
        id: GeometryHandleId(1),
    };
    let manifold_handle = KernelHandle {
        kernel: KernelId::Manifold,
        id: GeometryHandleId(1),
    };
    table.record(occt_handle, attr_a.clone());
    table.record(manifold_handle, attr_b.clone());
    assert_eq!(
        table.len(),
        2,
        "same numeric id minted by different kernels must not collide"
    );
    assert_eq!(table.lookup(occt_handle), Some(&attr_a));
    assert_eq!(table.lookup(manifold_handle), Some(&attr_b));
}

#[test]
fn boolean_op_parents_binary_constructor_and_accessors() {
    let lf: Vec<GeometryHandleId> = vec![GeometryHandleId(1), GeometryHandleId(2)];
    let rf: Vec<GeometryHandleId> = vec![GeometryHandleId(3), GeometryHandleId(4)];
    let le: Vec<GeometryHandleId> = vec![GeometryHandleId(5)];
    let re: Vec<GeometryHandleId> = vec![GeometryHandleId(6)];

    let parents = BooleanOpParents::Binary {
        faces: [&lf, &rf],
        edges: [&le, &re],
    };

    assert_eq!(parents.face_slices().len(), 2);
    assert_eq!(parents.face_slices()[0], &lf[..]);
    assert_eq!(parents.face_slices()[1], &rf[..]);

    assert_eq!(parents.edge_slices().len(), 2);
    assert_eq!(parents.edge_slices()[0], &le[..]);
    assert_eq!(parents.edge_slices()[1], &re[..]);
}

#[test]
fn boolean_op_parents_nary_constructor_and_accessors() {
    let f0: Vec<GeometryHandleId> = vec![GeometryHandleId(1)];
    let f1: Vec<GeometryHandleId> = vec![GeometryHandleId(2), GeometryHandleId(3)];
    let f2: Vec<GeometryHandleId> = vec![];
    let e0: Vec<GeometryHandleId> = vec![GeometryHandleId(10)];
    let e1: Vec<GeometryHandleId> = vec![];
    let e2: Vec<GeometryHandleId> = vec![GeometryHandleId(11), GeometryHandleId(12)];

    let face_inputs: [&[GeometryHandleId]; 3] = [&f0, &f1, &f2];
    let edge_inputs: [&[GeometryHandleId]; 3] = [&e0, &e1, &e2];

    let parents = BooleanOpParents::NAry {
        faces: &face_inputs,
        edges: &edge_inputs,
    };

    assert_eq!(parents.face_slices().len(), 3);
    assert_eq!(parents.face_slices()[0], &f0[..]);
    assert_eq!(parents.face_slices()[1], &f1[..]);
    assert_eq!(parents.face_slices()[2], &f2[..]);

    assert_eq!(parents.edge_slices().len(), 3);
    assert_eq!(parents.edge_slices()[0], &e0[..]);
    assert_eq!(parents.edge_slices()[1], &e1[..]);
    assert_eq!(parents.edge_slices()[2], &e2[..]);
}

#[test]
fn boolean_op_parents_try_nary_accepts_matched_lengths() {
    let f0: Vec<GeometryHandleId> = vec![GeometryHandleId(1)];
    let f1: Vec<GeometryHandleId> = vec![GeometryHandleId(2), GeometryHandleId(3)];
    let f2: Vec<GeometryHandleId> = vec![];
    let e0: Vec<GeometryHandleId> = vec![GeometryHandleId(10)];
    let e1: Vec<GeometryHandleId> = vec![];
    let e2: Vec<GeometryHandleId> = vec![GeometryHandleId(11), GeometryHandleId(12)];

    let face_inputs: [&[GeometryHandleId]; 3] = [&f0, &f1, &f2];
    let edge_inputs: [&[GeometryHandleId]; 3] = [&e0, &e1, &e2];

    let parents = BooleanOpParents::try_nary(&face_inputs, &edge_inputs)
        .expect("matched-length inputs should succeed");

    assert_eq!(parents.face_slices().len(), 3);
    assert_eq!(parents.face_slices()[0], &f0[..]);
    assert_eq!(parents.face_slices()[1], &f1[..]);
    assert_eq!(parents.face_slices()[2], &f2[..]);

    assert_eq!(parents.edge_slices().len(), 3);
    assert_eq!(parents.edge_slices()[0], &e0[..]);
    assert_eq!(parents.edge_slices()[1], &e1[..]);
    assert_eq!(parents.edge_slices()[2], &e2[..]);
}

#[test]
fn boolean_op_parents_try_nary_rejects_length_mismatch() {
    let f0: Vec<GeometryHandleId> = vec![GeometryHandleId(1)];
    let face_inputs: [&[GeometryHandleId]; 1] = [&f0];
    let e0: Vec<GeometryHandleId> = vec![GeometryHandleId(10)];
    let e1: Vec<GeometryHandleId> = vec![GeometryHandleId(11)];
    let edge_inputs: [&[GeometryHandleId]; 2] = [&e0, &e1];

    let result = BooleanOpParents::try_nary(&face_inputs, &edge_inputs);
    assert_eq!(
        result,
        Err(BooleanOpParentsError::LengthMismatch { faces: 1, edges: 2 })
    );
}

#[test]
fn boolean_op_parents_nary_constructor_accepts_matched_lengths() {
    let f0: Vec<GeometryHandleId> = vec![GeometryHandleId(1)];
    let f1: Vec<GeometryHandleId> = vec![GeometryHandleId(2), GeometryHandleId(3)];
    let f2: Vec<GeometryHandleId> = vec![];
    let e0: Vec<GeometryHandleId> = vec![GeometryHandleId(10)];
    let e1: Vec<GeometryHandleId> = vec![];
    let e2: Vec<GeometryHandleId> = vec![GeometryHandleId(11), GeometryHandleId(12)];

    let face_inputs: [&[GeometryHandleId]; 3] = [&f0, &f1, &f2];
    let edge_inputs: [&[GeometryHandleId]; 3] = [&e0, &e1, &e2];

    let parents = BooleanOpParents::nary(&face_inputs, &edge_inputs);

    assert_eq!(parents.face_slices().len(), 3);
    assert_eq!(parents.face_slices()[0], &f0[..]);
    assert_eq!(parents.face_slices()[1], &f1[..]);
    assert_eq!(parents.face_slices()[2], &f2[..]);

    assert_eq!(parents.edge_slices().len(), 3);
    assert_eq!(parents.edge_slices()[0], &e0[..]);
    assert_eq!(parents.edge_slices()[1], &e1[..]);
    assert_eq!(parents.edge_slices()[2], &e2[..]);
}

#[test]
#[should_panic(expected = "faces.len()")]
fn boolean_op_parents_nary_constructor_panics_on_length_mismatch() {
    // faces.len() == 1, edges.len() == 2 → should panic
    BooleanOpParents::nary(&[&[][..]], &[&[][..], &[][..]]);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "faces.len()")]
fn boolean_op_parents_face_slices_debug_asserts_length_mismatch() {
    // Direct-literal NAry construction with mismatched lengths: faces.len() == 1, edges.len() == 2.
    // Calling face_slices() must panic in debug builds via the shared helper.
    let parents = BooleanOpParents::NAry {
        faces: &[&[][..]],
        edges: &[&[][..], &[][..]],
    };
    let _ = parents.face_slices();
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "faces.len()")]
fn boolean_op_parents_edge_slices_debug_asserts_length_mismatch() {
    // Direct-literal NAry construction with mismatched lengths.
    // Calling edge_slices() must panic in debug builds via the shared helper.
    let parents = BooleanOpParents::NAry {
        faces: &[&[][..]],
        edges: &[&[][..], &[][..]],
    };
    let _ = parents.edge_slices();
}

// ── TopologyAttributeTable::remove unit tests (task 4349) ─────────────────

fn make_topology_attribute() -> TopologyAttribute {
    TopologyAttribute {
        feature_id: FeatureId::realization("test_entity", 0),
        role: Role::Side,
        local_index: 0,
        user_label: None,
        mod_history: Vec::new(),
    }
}

/// `remove` returns `Some(attr)` after a `record` and the entry is gone.
#[test]
fn topology_attribute_table_remove_returns_some_and_empties_entry() {
    let mut table = TopologyAttributeTable::default();
    let id = KernelHandle {
        kernel: KernelId::Occt,
        id: GeometryHandleId(1),
    };
    table.record(id, make_topology_attribute());
    let removed = table.remove(id);
    assert!(removed.is_some(), "remove must return Some after record");
    assert!(table.lookup(id).is_none(), "entry must be gone after remove");
    assert!(table.is_empty(), "table must be empty after removing the only entry");
}

/// `remove` returns `None` when the id was never recorded.
#[test]
fn topology_attribute_table_remove_absent_returns_none() {
    let mut table = TopologyAttributeTable::default();
    let removed = table.remove(KernelHandle {
        kernel: KernelId::Occt,
        id: GeometryHandleId(99),
    });
    assert!(removed.is_none(), "remove of absent id must return None");
}

// ── TopologyAttributeTable::result_faces descriptor store (task 4637) ──

/// A second, distinct `TopologyAttribute` — pairs with
/// `make_topology_attribute`'s `Role::Side`/`local_index: 0` so tests can
/// tell the two apart.
fn make_topology_attribute_b() -> TopologyAttribute {
    TopologyAttribute {
        feature_id: FeatureId::realization("test_entity_b", 1),
        role: Role::NewEdge,
        local_index: 1,
        user_label: None,
        mod_history: Vec::new(),
    }
}

/// `result_faces` is a separate descriptor-keyed store (task #4637,
/// substrate for #4263): independently keyed by `ResultFaceDescriptor`
/// (`KernelHandle` + `run_original_id` + `face_id`), last-write-wins on
/// `record_result_face`, and orthogonal to the existing `entries` map —
/// `record`/`lookup`/`iter` must never observe a `record_result_face`
/// write. That orthogonality is load-bearing: the engine's per-
/// realization diagnostic scan (`reify_eval::engine_build`) walks
/// `entries` via `iter()` only, so keeping result-face writes out of
/// `entries` keeps them invisible to that scan.
#[test]
fn topology_attribute_table_result_face_store_records_and_looks_up() {
    let handle = KernelHandle {
        kernel: KernelId::Manifold,
        id: GeometryHandleId(7),
    };
    let d1 = ResultFaceDescriptor {
        handle,
        run_original_id: 10,
        face_id: 100,
    };
    // d2 differs only in face_id.
    let d2 = ResultFaceDescriptor { face_id: 200, ..d1 };
    // d3 differs only in handle.
    let d3 = ResultFaceDescriptor {
        handle: KernelHandle {
            kernel: KernelId::Manifold,
            id: GeometryHandleId(8),
        },
        ..d1
    };

    let attr_a = make_topology_attribute();
    let attr_b = make_topology_attribute_b();

    let mut table = TopologyAttributeTable::default();
    assert!(
        table.lookup_result_face(d1).is_none(),
        "result-face store must start empty"
    );

    table.record_result_face(d1, attr_a.clone());
    assert_eq!(
        table.lookup_result_face(d1),
        Some(&attr_a),
        "d1 must resolve to attr_a after record_result_face"
    );
    assert!(
        table.lookup_result_face(d2).is_none(),
        "d2 (distinct face_id) must remain independent of d1"
    );

    table.record_result_face(d2, attr_b.clone());
    table.record_result_face(d3, attr_a.clone());
    assert_eq!(
        table.iter_result_faces().count(),
        3,
        "three independently-keyed descriptors must yield three entries"
    );
    assert_eq!(table.result_face_len(), 3);

    // Last-write-wins on a repeat `record_result_face` for the same key.
    table.record_result_face(d1, attr_b.clone());
    assert_eq!(
        table.lookup_result_face(d1),
        Some(&attr_b),
        "record_result_face must overwrite d1's prior entry (last-write-wins)"
    );
    assert_eq!(
        table.result_face_len(),
        3,
        "overwriting d1 must not add a fourth entry"
    );

    // Orthogonal to `entries`: none of the above writes are visible there.
    assert!(
        table.lookup(handle).is_none(),
        "result-face writes must not create an `entries` entry at the same KernelHandle"
    );
    assert_eq!(
        table.iter().count(),
        0,
        "result-face writes must not be visible via the `entries`-only iter()"
    );
}
