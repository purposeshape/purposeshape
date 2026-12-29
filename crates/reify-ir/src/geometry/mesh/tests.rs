use super::*;

// ── MeshContract (INV-GEO-1): check_mesh_contract() / into_validated() / weld_positions() ──

/// V0=(0,0,0) V1=(1,0,0) V2=(0,1,0) V3=(0,0,1) — a minimal outward-wound
/// closed tetrahedron shared by every `MeshContract` test below.
fn tetra_positions() -> [[f32; 3]; 4] {
    [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ]
}

/// The four outward-wound faces of [`tetra_positions`] (verified by
/// cross-product sign against the tetrahedron centroid).
fn tetra_faces() -> [[u32; 3]; 4] {
    [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]]
}

/// The tetrahedron with each corner referenced once — already
/// position-welded.
fn welded_tetra_mesh() -> Mesh {
    let positions = tetra_positions();
    let vertices: Vec<f32> = positions.iter().flat_map(|v| v.iter().copied()).collect();
    let indices: Vec<u32> = tetra_faces().into_iter().flatten().collect();
    Mesh {
        vertices,
        indices,
        normals: None,
    }
}

/// The same tetrahedron emitted as 12 per-face-block vertices (each
/// corner duplicated per incident face), mirroring OCCT's per-face
/// tessellation output (occt_wrapper.cpp:5847), which is unwelded by
/// design.
fn per_face_block_tetra_mesh() -> Mesh {
    let positions = tetra_positions();
    let mut vertices = Vec::with_capacity(12 * 3);
    for face in tetra_faces() {
        for corner in face {
            vertices.extend_from_slice(&positions[corner as usize]);
        }
    }
    let indices: Vec<u32> = (0..12).collect();
    Mesh {
        vertices,
        indices,
        normals: None,
    }
}

/// The welded tetra with a NaN x-coordinate on vertex 1.
fn nan_vertex_mesh() -> Mesh {
    let mut mesh = welded_tetra_mesh();
    mesh.vertices[3] = f32::NAN;
    mesh
}

/// The welded tetra with an all-finite position buffer but a `+Inf`
/// y-component on vertex 2's normal.
fn inf_normal_mesh() -> Mesh {
    let mut mesh = welded_tetra_mesh();
    let mut normals = vec![0.0_f32; mesh.vertices.len()];
    normals[2 * 3 + 1] = f32::INFINITY;
    mesh.normals = Some(normals);
    mesh
}

/// The welded tetra with its last index bumped to 4; only 0..=3 exist.
fn oob_index_mesh() -> Mesh {
    let mut mesh = welded_tetra_mesh();
    let last = mesh.indices.len() - 1;
    mesh.indices[last] = 4;
    mesh
}

/// The welded tetra with a dangling trailing index group.
fn truncated_indices_mesh() -> Mesh {
    let mut mesh = welded_tetra_mesh();
    mesh.indices.pop();
    mesh
}

/// The welded tetra with one dangling trailing float in `vertices`.
fn ragged_vertices_mesh() -> Mesh {
    let mut mesh = welded_tetra_mesh();
    mesh.vertices.push(0.0);
    mesh
}

/// The welded tetra with a `normals` buffer one vertex short.
fn short_normals_mesh() -> Mesh {
    let mut mesh = welded_tetra_mesh();
    mesh.normals = Some(vec![0.0_f32; mesh.vertices.len() - 3]);
    mesh
}

/// The welded tetra with a `normals` buffer one vertex too long.
fn long_normals_mesh() -> Mesh {
    let mut mesh = welded_tetra_mesh();
    mesh.normals = Some(vec![0.0_f32; mesh.vertices.len() + 3]);
    mesh
}

/// One triangle whose repeated raw index collapses two corners: zero area
/// whatever `tol` is.
fn repeated_index_mesh() -> Mesh {
    Mesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 1],
        normals: None,
    }
}

/// One triangle with three distinct raw indices, two of them at coincident
/// positions: zero area at `tol == 0.0`.
fn coincident_positions_mesh() -> Mesh {
    Mesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        indices: vec![0, 1, 2],
        normals: None,
    }
}

/// One non-degenerate triangle: its three directed edges have no reverse,
/// so the mesh is open.
fn open_triangle_mesh() -> Mesh {
    Mesh {
        vertices: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        indices: vec![0, 1, 2],
        normals: None,
    }
}

/// The welded tetra with face (0,2,1) rewound as (0,1,2): three directed
/// edges occur twice in the same direction and their true reverses never
/// occur, tripping both ConsistentWinding and Closed.
fn reversed_winding_tetra_mesh() -> Mesh {
    let mut faces = tetra_faces();
    faces[0] = [faces[0][0], faces[0][2], faces[0][1]];
    let vertices: Vec<f32> = tetra_positions().into_iter().flatten().collect();
    let indices: Vec<u32> = faces.into_iter().flatten().collect();
    Mesh {
        vertices,
        indices,
        normals: None,
    }
}

/// Two closed unit boxes, `[0,1]^3` and the same box moved by (1, 1, 0),
/// touching along the vertical edge at x = y = 1. On the welded quotient four
/// triangles meet there, two in each direction.
fn edge_touching_boxes_mesh() -> Mesh {
    #[rustfmt::skip]
    let corners: [[f32; 3]; 8] = [
        [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0],
    ];
    let box_indices: Vec<u32> = include!("../../box_triangle_indices.rs").to_vec();
    let vertices: Vec<f32> = [0.0, 1.0]
        .into_iter()
        .flat_map(|shift| corners.map(|[x, y, z]| [x + shift, y + shift, z]))
        .flatten()
        .collect();
    let indices: Vec<u32> = [0, 8]
        .into_iter()
        .flat_map(|first| box_indices.iter().map(move |&i| i + first))
        .collect();
    Mesh {
        vertices,
        indices,
        normals: None,
    }
}

/// Every contract fixture, labelled for assertion messages: valid meshes,
/// then at least one violation of each obligation.
fn contract_fixtures() -> Vec<(&'static str, Mesh)> {
    vec![
        ("welded tetra", welded_tetra_mesh()),
        ("per-face-block tetra", per_face_block_tetra_mesh()),
        ("edge-touching boxes", edge_touching_boxes_mesh()),
        ("NaN vertex", nan_vertex_mesh()),
        ("+Inf normal", inf_normal_mesh()),
        ("out-of-bounds index", oob_index_mesh()),
        ("truncated indices", truncated_indices_mesh()),
        ("non-multiple-of-3 vertices", ragged_vertices_mesh()),
        ("short normals", short_normals_mesh()),
        ("long normals", long_normals_mesh()),
        ("repeated index", repeated_index_mesh()),
        ("coincident positions", coincident_positions_mesh()),
        ("open triangle", open_triangle_mesh()),
        ("reversed winding", reversed_winding_tetra_mesh()),
    ]
}

/// Bit-exact [`Mesh`] equality: several fixtures carry an injected NaN,
/// and NaN is never `==` to itself.
fn assert_mesh_bits_eq(actual: &Mesh, expected: &Mesh, ctx: &str) {
    let bits = |floats: &[f32]| floats.iter().map(|f| f.to_bits()).collect::<Vec<_>>();
    assert_eq!(
        bits(&actual.vertices),
        bits(&expected.vertices),
        "{ctx}: vertices must be unchanged"
    );
    assert_eq!(
        actual.indices, expected.indices,
        "{ctx}: indices must be unchanged"
    );
    assert_eq!(
        actual.normals.as_deref().map(bits),
        expected.normals.as_deref().map(bits),
        "{ctx}: normals must be unchanged"
    );
}

#[test]
fn check_mesh_contract_accepts_valid_closed_welded_tetra() {
    welded_tetra_mesh()
        .check_mesh_contract(0.0)
        .expect("closed outward-wound welded tetra must satisfy the mesh contract");
}

#[test]
fn check_mesh_contract_accepts_unwelded_per_face_blocks() {
    per_face_block_tetra_mesh().check_mesh_contract(0.0).expect(
        "unwelded per-face-block tetra (OCCT-style) must be accepted; internal \
             position-welding makes it closed and consistently wound",
    );
}

#[test]
fn weldedness_reports_merges() {
    let unwelded = per_face_block_tetra_mesh().weldedness(0.0);
    assert!(!unwelded.raw_welded);
    assert_eq!(unwelded.weld_merged_verts, 8);

    let welded = welded_tetra_mesh().weldedness(0.0);
    assert!(welded.raw_welded);
    assert_eq!(welded.weld_merged_verts, 0);

    // `tol` is documented as unused — welding is always bit-exact (§13
    // Q2 of the PRD) — so wildly different `tol` values must produce an
    // identical report; pins that documented behavior against drift.
    assert_eq!(
        per_face_block_tetra_mesh().weldedness(0.0),
        per_face_block_tetra_mesh().weldedness(999.0)
    );
    assert_eq!(
        welded_tetra_mesh().weldedness(0.0),
        welded_tetra_mesh().weldedness(999.0)
    );
}

/// Pins [`Mesh::weld_positions`]'s two documented keying edge cases: a
/// corner encoded as `-0.0` in one triangle vs `+0.0` in another (must
/// normalize to the same canonical vertex) and a bit-for-bit duplicate
/// corner (plain shared-vertex welding). Without a direct test of the
/// remap's actual content, only end-to-end `into_validated`/
/// `check_mesh_contract*` tests exercise `weld_positions` indirectly —
/// those only check the final Ok/Err verdict, so a keying regression
/// (e.g. dropping the `-0.0` normalization) could silently produce a
/// different-but-still-valid remap without any of them failing.
#[test]
fn weld_positions_normalizes_signed_zero_and_dedups_bit_exact_duplicates() {
    let mesh = Mesh {
        vertices: vec![
            // triangle 0
            -0.0, 0.0, 0.0, // corner A, encoded as -0.0
            1.0, 0.0, 0.0, // corner B
            0.0, 1.0, 0.0, // corner C
            // triangle 1
            0.0, 0.0, 0.0, // corner A again, encoded as +0.0 this time
            1.0, 0.0, 0.0, // corner B again, bit-for-bit duplicate
            0.0, 0.0, 1.0, // corner D
        ],
        indices: vec![0, 1, 2, 3, 4, 5],
        normals: None,
    };

    let (_, remap) = mesh.weld_positions();

    assert_eq!(
        remap,
        vec![0, 1, 2, 0, 1, 3],
        "weld_positions must collapse the -0.0/+0.0 corner pair (idx 0 \
             and 3) and the bit-exact duplicate (idx 1 and 4) to shared \
             canonical indices in first-seen order; got {remap:?}"
    );
}

#[test]
fn check_mesh_contract_rejects_non_finite() {
    let err = nan_vertex_mesh()
        .check_mesh_contract(0.0)
        .expect_err("a mesh with a NaN vertex coordinate must fail the mesh contract");
    assert_eq!(err.invariant, MeshInvariant::Finite);
    assert!(err.counts.nan_verts >= 1);
    match err.witness {
        MeshWitness::Vertex { index, .. } => {
            assert_eq!(index, 1, "witness must name the offending vertex")
        }
        other => panic!("expected MeshWitness::Vertex naming the offender, got {other:?}"),
    }

    // The vertex positions stay all-finite; only a normal is not.
    let err = inf_normal_mesh()
        .check_mesh_contract(0.0)
        .expect_err("a mesh with a +Inf normal component must fail the mesh contract");
    assert_eq!(err.invariant, MeshInvariant::Finite);
    assert!(err.counts.nan_verts >= 1);
    match err.witness {
        MeshWitness::Vertex { coord, .. } => assert!(
            coord.iter().any(|c| !c.is_finite()),
            "witness coord must carry the non-finite NORMAL value, not a finite \
                 position decoy: {coord:?}"
        ),
        other => panic!("expected MeshWitness::Vertex naming the offender, got {other:?}"),
    }
}

#[test]
fn check_mesh_contract_rejects_out_of_bounds_index() {
    let err = oob_index_mesh()
        .check_mesh_contract(0.0)
        .expect_err("a mesh with an out-of-bounds triangle index must fail the mesh contract");
    assert_eq!(err.invariant, MeshInvariant::IndexValid);
    assert!(err.counts.oob_indices >= 1);
    match err.witness {
        MeshWitness::Triangle { .. } => {}
        other => panic!("expected MeshWitness::Triangle naming the offender, got {other:?}"),
    }

    // A dangling trailing group (indices.len() % 3 != 0) is also
    // reported as IndexValid.
    let truncated_mesh = truncated_indices_mesh();
    assert_ne!(truncated_mesh.indices.len() % 3, 0);
    let err = truncated_mesh.check_mesh_contract(0.0).expect_err(
        "a mesh whose index buffer length is not a multiple of 3 must fail the mesh contract",
    );
    assert_eq!(err.invariant, MeshInvariant::IndexValid);
}

#[test]
fn check_mesh_contract_rejects_malformed_vertex_buffer_length() {
    // A `vertices` buffer whose length isn't a multiple of 3 must be a
    // first-class IndexValid violation rather than silently truncated
    // away by `len() / 3`, mirroring the analogous `indices` check above.
    let mesh = ragged_vertices_mesh();
    assert_ne!(mesh.vertices.len() % 3, 0);
    let err = mesh.check_mesh_contract(0.0).expect_err(
        "a vertices buffer whose length isn't a multiple of 3 must fail the mesh contract",
    );
    assert_eq!(err.invariant, MeshInvariant::IndexValid);
    assert!(err.counts.oob_indices >= 1);
}

#[test]
fn check_mesh_contract_rejects_mismatched_normals_length() {
    // A `normals` buffer present but not the same length as `vertices`
    // must be rejected rather than silently under/over-scanned by the
    // Finite check's `base + 3 <= normals.len()` guard (which would
    // otherwise let a non-finite value hide in the unmatched region).
    let err = short_normals_mesh()
        .check_mesh_contract(0.0)
        .expect_err("a normals buffer shorter than vertices must fail the mesh contract");
    assert_eq!(err.invariant, MeshInvariant::IndexValid);

    let err = long_normals_mesh()
        .check_mesh_contract(0.0)
        .expect_err("a normals buffer longer than vertices must fail the mesh contract");
    assert_eq!(err.invariant, MeshInvariant::IndexValid);
}

#[test]
fn check_mesh_contract_rejects_degenerate_triangle() {
    let err = repeated_index_mesh()
        .check_mesh_contract(0.0)
        .expect_err("a triangle with a repeated index must fail the mesh contract");
    assert_eq!(err.invariant, MeshInvariant::NonDegenerate);
    assert!(err.counts.degenerate_tris >= 1);
    match err.witness {
        MeshWitness::Triangle { .. } => {}
        other => panic!("expected MeshWitness::Triangle naming the offender, got {other:?}"),
    }

    let err = coincident_positions_mesh()
        .check_mesh_contract(0.0)
        .expect_err("a triangle with coincident vertex positions must fail the mesh contract");
    assert_eq!(err.invariant, MeshInvariant::NonDegenerate);
    assert!(err.counts.degenerate_tris >= 1);

    // A real (non-degenerate) tetra face must NOT be flagged at
    // tol=0.0 — guards against false-rejecting valid geometry.
    welded_tetra_mesh()
        .check_mesh_contract(0.0)
        .expect("a closed outward-wound tetra has no degenerate triangles");
}

#[test]
fn check_mesh_contract_rejects_open_boundary() {
    let err = open_triangle_mesh()
        .check_mesh_contract(0.0)
        .expect_err("a single open triangle must fail the mesh contract");
    assert_eq!(err.invariant, MeshInvariant::Closed);
    assert!(err.counts.open_edges > 0);
    match err.witness {
        MeshWitness::Edge { .. } => {}
        other => panic!("expected MeshWitness::Edge naming the offender, got {other:?}"),
    }
}

#[test]
fn check_mesh_contract_rejects_reversed_winding() {
    // The rewound face trips both ConsistentWinding (same-direction
    // duplicate) and Closed (missing reverse); winding must be reported
    // with priority over closedness.
    let err = reversed_winding_tetra_mesh()
        .check_mesh_contract(0.0)
        .expect_err("a mesh with one face's winding reversed must fail the mesh contract");
    assert_eq!(
        err.invariant,
        MeshInvariant::ConsistentWinding,
        "winding must be reported with priority over closedness when both trip"
    );
    assert!(err.counts.reversed_edges > 0);
    assert!(
        err.counts.open_edges > 0,
        "the doubled edge's true reverse is entirely absent, so open_edges must also be \
             nonzero even though ConsistentWinding is the reported invariant"
    );
    match err.witness {
        MeshWitness::Edge { .. } => {}
        other => panic!("expected MeshWitness::Edge naming the offender, got {other:?}"),
    }
}

#[test]
fn check_mesh_contract_accepts_solids_touching_along_an_edge() {
    let witness = edge_touching_boxes_mesh()
        .into_validated(0.0, MeshContractMode::Enforce)
        .expect("two closed boxes sharing an edge are closed and consistently wound");
    assert!(witness.waiver().is_none());
}

#[test]
fn check_mesh_contract_rejects_duplicated_face() {
    let mut mesh = welded_tetra_mesh();
    mesh.indices.extend_from_within(..3);

    let err = mesh
        .check_mesh_contract(0.0)
        .expect_err("a face emitted twice unbalances its three edges");
    assert_eq!(err.invariant, MeshInvariant::ConsistentWinding);
    assert_eq!(err.counts.reversed_edges, 3);
    assert_eq!(err.counts.open_edges, 0);
}

/// Verdict-equivalence comparison shared by every `check_mesh_contract*`
/// equivalence test: given two `Result<(), MeshContractViolation>`
/// verdicts that are expected to agree (because both call sites
/// ultimately wrap the same private `check_contract` body), assert they
/// do — same `Ok`/`Err`, and on `Err` the same `invariant`/`counts`,
/// with a witness naming the same offender (compared via
/// [`assert_witness_bits_eq`]). `ctx` names the two methods being
/// compared, for the panic messages.
fn assert_verdicts_equivalent(
    a: Result<(), MeshContractViolation>,
    b: Result<(), MeshContractViolation>,
    ctx: &str,
) {
    match (a, b) {
        (Ok(()), Ok(())) => {}
        (Err(a), Err(b)) => {
            assert_eq!(
                a.invariant, b.invariant,
                "{ctx} must report the same invariant"
            );
            assert_eq!(a.counts, b.counts, "{ctx} must report the same counts");
            assert_witness_bits_eq(a.witness, b.witness);
        }
        (a, b) => panic!("{ctx} must agree on verdict: {a:?} vs {b:?}"),
    }
}

/// NaN-safe structural comparison of two [`MeshWitness`] values — used
/// by [`assert_verdicts_equivalent`] because several witnesses embed
/// the mesh's own injected `f32::NAN` coordinate (or a synthetic
/// `[NAN, NAN, NAN]` marker), and IEEE-754 NaN is never equal to itself
/// under `PartialEq` — this is exactly why `MeshWitness` derives
/// `PartialEq` but not `Eq`.
fn assert_witness_bits_eq(a: MeshWitness, b: MeshWitness) {
    match (a, b) {
        (
            MeshWitness::Vertex {
                index: i1,
                coord: c1,
            },
            MeshWitness::Vertex {
                index: i2,
                coord: c2,
            },
        ) => {
            assert_eq!(i1, i2, "witness must name the same vertex");
            assert_eq!(
                c1.map(f32::to_bits),
                c2.map(f32::to_bits),
                "witness coord bit patterns must match"
            );
        }
        (
            MeshWitness::Triangle {
                tri: t1,
                indices: idx1,
            },
            MeshWitness::Triangle {
                tri: t2,
                indices: idx2,
            },
        ) => {
            assert_eq!(t1, t2, "witness must name the same triangle");
            assert_eq!(idx1, idx2, "witness must name the same triangle indices");
        }
        (MeshWitness::Edge { u: u1, v: v1 }, MeshWitness::Edge { u: u2, v: v2 }) => {
            assert_eq!(u1, u2, "witness must name the same edge start");
            assert_eq!(v1, v2, "witness must name the same edge end");
        }
        // Same-variant pair that didn't match one of the explicit arms
        // above: a `MeshWitness` variant added after this function was
        // written. Panic instead of silently falling back to derived
        // `PartialEq` — the whole reason this function exists is that
        // derived `PartialEq` mishandles NaN in `f32` fields (as
        // `Vertex`'s `[f32; 3]` coord does today), so a new variant
        // carrying its own float field would reintroduce that exact
        // pitfall and could let a genuine mismatch pass. Forcing a panic
        // here means adding a variant requires consciously adding an
        // explicit bit-exact arm above, not just falling through. A
        // genuine cross-variant mismatch (different discriminants)
        // still falls through to the panic below.
        (a, b) if std::mem::discriminant(&a) == std::mem::discriminant(&b) => {
            panic!("unhandled MeshWitness variant {a:?} vs {b:?} — add an explicit bit-exact comparison arm")
        }
        (a, b) => panic!("witness variant mismatch: {a:?} vs {b:?}"),
    }
}

// --- MeshContractMode env-knob parser (task #5105 δ, INV-GEO-1) ---

/// Exhaustive string→mode cases for the pure `from_env_value` parser.
///
/// Mirrors `build_scheduler_from_env_value_parsing` (engine_fixpoint.rs).
/// The critical property is that the parser fails **CLOSED**: only an
/// exact (trimmed, case-insensitive) `warn` downgrades the contract to a
/// diagnostic; unset / empty / unrecognized values all resolve to
/// `Enforce` so a typo can never silently disable INV-GEO-1.
#[test]
fn mesh_contract_mode_from_env_value_parsing() {
    // Unset: post-flip default is the strict mode.
    assert_eq!(
        MeshContractMode::from_env_value(None),
        MeshContractMode::Enforce,
        "an unset REIFY_MESH_CONTRACT must enforce (post-flip default)"
    );
    // Shell `VAR=` yields an empty string — treated as absent.
    assert_eq!(
        MeshContractMode::from_env_value(Some("")),
        MeshContractMode::Enforce,
        "an empty REIFY_MESH_CONTRACT must be treated as absent, i.e. enforce"
    );

    // The one break-glass string that flips the default off.
    assert_eq!(
        MeshContractMode::from_env_value(Some("warn")),
        MeshContractMode::Warn
    );
    assert_eq!(
        MeshContractMode::from_env_value(Some("WARN")),
        MeshContractMode::Warn,
        "matching must be case-insensitive"
    );
    assert_eq!(
        MeshContractMode::from_env_value(Some("  warn  ")),
        MeshContractMode::Warn,
        "surrounding whitespace must be tolerated"
    );

    // Explicit strict spelling.
    assert_eq!(
        MeshContractMode::from_env_value(Some("enforce")),
        MeshContractMode::Enforce
    );

    // Fail-closed: an unrecognized value must NEVER disable the contract.
    assert_eq!(
        MeshContractMode::from_env_value(Some("bogus")),
        MeshContractMode::Enforce,
        "an unknown REIFY_MESH_CONTRACT value must fail CLOSED, never silently \
             disable the mesh contract"
    );
    assert_eq!(
        MeshContractMode::from_env_value(Some("enfroce")),
        MeshContractMode::Enforce,
        "a typo'd strict spelling must still enforce"
    );
}

/// `Default` must agree with the unset-env parse: enforce.
#[test]
fn mesh_contract_mode_default_is_enforce() {
    assert_eq!(MeshContractMode::default(), MeshContractMode::Enforce);
    assert_eq!(
        MeshContractMode::default(),
        MeshContractMode::from_env_value(None)
    );
}

#[test]
fn into_validated_witness_holds_the_input_mesh() {
    let validated = welded_tetra_mesh()
        .into_validated(0.0, MeshContractMode::Enforce)
        .expect("closed outward-wound welded tetra must satisfy the mesh contract");
    assert_mesh_bits_eq(validated.mesh(), &welded_tetra_mesh(), "welded tetra");
}

#[test]
fn into_validated_returns_mesh_back_on_failure() {
    let (returned, err) = *nan_vertex_mesh()
        .into_validated(0.0, MeshContractMode::Enforce)
        .expect_err("a mesh with a NaN vertex coordinate must fail the mesh contract");
    assert_eq!(err.invariant, MeshInvariant::Finite);
    assert_mesh_bits_eq(&returned, &nan_vertex_mesh(), "NaN vertex handed back");
}

/// BT-ζ1 (PRD `kernel-interface-typed-seam.md` §5 C3, ruling R3): the
/// `Warn` posture mints a witness over a semantic violation (NonDegenerate,
/// Closed or ConsistentWinding) and carries that violation as the
/// witness's waiver, but never waives Finite or IndexValid, which hand the
/// mesh back unchanged. The `Enforce` control shows the waiver comes from
/// the posture.
#[test]
fn into_validated_under_warn_waives_semantic_but_not_index_valid() {
    for (label, mesh, waived) in [
        ("welded tetra", welded_tetra_mesh(), None),
        (
            "open triangle",
            open_triangle_mesh(),
            Some(MeshInvariant::Closed),
        ),
        (
            "repeated index",
            repeated_index_mesh(),
            Some(MeshInvariant::NonDegenerate),
        ),
        (
            "reversed winding",
            reversed_winding_tetra_mesh(),
            Some(MeshInvariant::ConsistentWinding),
        ),
    ] {
        let expected = mesh.clone();
        let witness = mesh
            .into_validated(0.0, MeshContractMode::Warn)
            .unwrap_or_else(|refused| {
                panic!("{label}: Warn must mint over a semantic violation; got {refused:?}")
            });
        assert_eq!(
            witness.waiver().map(|violation| violation.invariant),
            waived,
            "{label}: the witness must carry exactly the waived violation"
        );
        assert_mesh_bits_eq(witness.mesh(), &expected, label);
    }

    for (label, mesh, refused) in [
        (
            "out-of-bounds index",
            oob_index_mesh(),
            MeshInvariant::IndexValid,
        ),
        (
            "truncated indices",
            truncated_indices_mesh(),
            MeshInvariant::IndexValid,
        ),
        (
            "non-multiple-of-3 vertices",
            ragged_vertices_mesh(),
            MeshInvariant::IndexValid,
        ),
        (
            "short normals",
            short_normals_mesh(),
            MeshInvariant::IndexValid,
        ),
        (
            "long normals",
            long_normals_mesh(),
            MeshInvariant::IndexValid,
        ),
        ("NaN vertex", nan_vertex_mesh(), MeshInvariant::Finite),
        ("+Inf normal", inf_normal_mesh(), MeshInvariant::Finite),
    ] {
        let expected = mesh.clone();
        let (returned, violation) = *mesh
            .into_validated(0.0, MeshContractMode::Warn)
            .expect_err("Warn must never waive Finite or IndexValid");
        assert_eq!(violation.invariant, refused, "{label}");
        assert_mesh_bits_eq(&returned, &expected, label);
    }

    let (_, violation) = *open_triangle_mesh()
        .into_validated(0.0, MeshContractMode::Enforce)
        .expect_err("Enforce waives nothing");
    assert_eq!(violation.invariant, MeshInvariant::Closed);
}

/// BT-ζ1: the witness carries the weld its mint computed, equal to what
/// [`Mesh::weld_positions`] and [`Mesh::weldedness`] report for the same
/// mesh, along with the minting `tol`. A waived witness carries its weld
/// too. The per-face-block row has a non-identity weld (12 raw vertices to
/// 4 canonical corners), so an identity or empty weld cannot pass.
#[test]
fn witness_weld_equals_weld_positions() {
    let tol = 1e-9;
    for (label, mesh, posture, canonical_vertices) in [
        (
            "per-face-block tetra",
            per_face_block_tetra_mesh(),
            MeshContractMode::Enforce,
            4,
        ),
        (
            "welded tetra",
            welded_tetra_mesh(),
            MeshContractMode::Enforce,
            4,
        ),
        (
            "open triangle (waived)",
            open_triangle_mesh(),
            MeshContractMode::Warn,
            3,
        ),
    ] {
        let (positions, remap) = mesh.weld_positions();
        let weldedness = mesh.weldedness(0.0);
        assert_eq!(positions.len(), canonical_vertices, "{label}");
        let witness = mesh
            .into_validated(tol, posture)
            .unwrap_or_else(|refused| panic!("{label}: must mint; got {refused:?}"));
        let (witness_positions, witness_remap) = witness.welded();
        assert_eq!(witness_positions, positions.as_slice(), "{label}");
        assert_eq!(witness_remap.as_slice(), remap.as_slice(), "{label}");
        assert_eq!(witness.weldedness(), weldedness, "{label}");
        assert_eq!(witness.tol(), tol, "{label}");
    }
}

/// Bounds the mint's weld from the OPEN side, as `witness_weld_equals_weld_positions`
/// bounds it from the closed side: a per-face-block (unwelded) tetra with one
/// face dropped still welds to a 4-corner quotient, but that quotient is open
/// where the dropped face closed it. An over-collapsing weld would close it
/// and mint. Removing a whole face only removes edges, so no winding conflict
/// appears. (Moved from reify-kernel-manifold's inline tests when Manifold
/// stopped re-validating its input, kernel-interface ζ₂.)
#[test]
fn into_validated_reports_closed_on_the_welded_quotient_of_an_open_unwelded_solid() {
    let mut mesh = per_face_block_tetra_mesh();
    mesh.indices.truncate(mesh.indices.len() - 3);

    let (_, violation) = *mesh
        .into_validated(0.0, MeshContractMode::Enforce)
        .expect_err("an unwelded tetra missing one face must not mint under Enforce");
    assert_eq!(violation.invariant, MeshInvariant::Closed);
    assert!(
        violation.counts.open_edges > 0,
        "the dropped face's boundary edges lack a reverse on the welded quotient; got {:?}",
        violation.counts
    );
    assert_eq!(
        violation.counts.reversed_edges, 0,
        "removing a whole face introduces no winding conflict; got {:?}",
        violation.counts
    );
}

/// The two contract entry points agree: minting under `Enforce` refuses
/// exactly what [`Mesh::check_mesh_contract`] rejects, with the same
/// violation, and every `Enforce` witness carries no waiver.
#[test]
fn into_validated_under_enforce_agrees_with_check_mesh_contract() {
    for (label, mesh) in contract_fixtures() {
        let via_check = mesh.check_mesh_contract(0.0);
        let via_mint = match mesh.into_validated(0.0, MeshContractMode::Enforce) {
            Ok(witness) => {
                assert!(
                    witness.waiver().is_none(),
                    "{label}: an Enforce witness must carry no waiver"
                );
                Ok(())
            }
            Err(refused) => Err(refused.1),
        };
        assert_verdicts_equivalent(
            via_mint,
            via_check,
            &format!("{label}: into_validated(Enforce) and check_mesh_contract"),
        );
    }
}
