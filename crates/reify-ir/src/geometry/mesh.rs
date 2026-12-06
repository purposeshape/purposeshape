//! The tessellated [`Mesh`] value and its producer contract (INV-GEO-1).

use std::collections::HashMap;

/// Tessellated mesh for visualization.
///
/// **Units:** `vertices` are in SI METRES — reify model space. Every kernel
/// tessellation produces metres, and every consumer that needs another unit
/// converts at its own boundary. In particular every export writer that carries
/// a unit DECLARATION or targets a format with a settled unit CONVENTION scales
/// to millimetres at its own vertex-emit site — [`write_3mf`] to match the
/// `unit="millimeter"` it declares, [`write_stl_binary`] / [`write_stl_ascii`]
/// to match STL's de-facto millimetre convention — so callers hand these
/// writers metres and never pre-scale. Leaving this unstated is the root
/// ambiguity that produced the 1000× STEP/3MF unit mislabel, so state it here
/// rather than at each use site.
///
/// `normals` carry NO length unit: they are dimensionless unit direction
/// vectors, invariant under the uniform positive metre→millimetre scale the
/// export writers apply, so no writer converts them (and none must).
///
/// [`write_3mf`]: crate::geometry::write_3mf
/// [`write_stl_binary`]: crate::geometry::write_stl_binary
/// [`write_stl_ascii`]: crate::geometry::write_stl_ascii
#[derive(Debug, Clone)]
pub struct Mesh {
    /// Vertex positions in SI metres, flat [x0, y0, z0, x1, y1, z1, ...].
    pub vertices: Vec<f32>,
    /// Triangle indices, flat [i0, i1, i2, i3, i4, i5, ...].
    pub indices: Vec<u32>,
    /// Optional vertex normals, flat like vertices.
    pub normals: Option<Vec<f32>>,
}

// ── MeshContract (INV-GEO-1) ─────────────────────────────────────────────────
//
// See `docs/prds/kernel-seam-contracts.md` §2/§3 for the full contract. This
// is the seam between `reify-ir` (kernel-agnostic) and the kernel crates:
// `Mesh::validate` checks the producer obligations every kernel emitting a
// `Mesh` must satisfy; `Mesh::weldedness` reports the orthogonal
// consumer-capability axis (raw index welding), which is NOT gated by
// `validate` — OCCT's per-face-block tessellation output
// (`occt_wrapper.cpp:5847`) is unwelded by design and still fully valid.

/// A [`Mesh`] that has passed [`Mesh::validate`] — a proof-carrying newtype
/// witnessing that the wrapped mesh satisfies every producer obligation of
/// the mesh contract (finite, index-valid, non-degenerate, closed, and
/// consistently wound on its position-welded quotient topology).
///
/// Minted only by [`Mesh::validate`]; there is no public constructor, so
/// holding a `ValidatedMesh` is itself evidence the checks ran and passed.
#[derive(Debug, Clone)]
pub struct ValidatedMesh(Mesh);

impl ValidatedMesh {
    /// Borrow the validated mesh.
    pub fn mesh(&self) -> &Mesh {
        &self.0
    }

    /// Consume the wrapper and recover the plain [`Mesh`].
    pub fn into_inner(self) -> Mesh {
        self.0
    }
}

/// A position-weld remap proven to come from [`Mesh::weld_remap`] — a
/// proof-carrying newtype witnessing that the wrapped `Vec<u32>` is exactly
/// some mesh's bit-exact `weld_positions().1` output, using the identical
/// keying (never a caller-hand-rolled reimplementation that might, say,
/// skip the `-0.0` normalization).
///
/// Minted only by [`Mesh::weld_remap`]; there is no public constructor, so
/// an external (cross-crate) caller cannot hand
/// [`Mesh::check_mesh_contract_welded`] a remap whose *keying* diverges from
/// `weld_positions`'s — the precondition that method documents becomes
/// structurally guaranteed rather than merely caller-trusted. This does NOT
/// prove the remap was computed from *this specific* mesh (a same-length
/// `WeldRemap` minted for a different mesh can still be threaded in); that
/// residual case is defended by `check_mesh_contract_welded`'s existing
/// length/content checks, unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeldRemap(Vec<u32>);

impl WeldRemap {
    /// Borrow the underlying old-vertex-index → canonical-vertex-index remap.
    pub fn as_slice(&self) -> &[u32] {
        &self.0
    }

    /// Consume the wrapper and recover the plain `Vec<u32>`.
    pub fn into_inner(self) -> Vec<u32> {
        self.0
    }
}

/// Consumer-CAPABILITY report: whether a mesh's raw (unwelded) index buffer
/// already references each distinct vertex position exactly once, as opposed
/// to per-face vertex blocks (each corner duplicated per incident face).
///
/// Orthogonal to [`Mesh::validate`]'s producer obligations — an unwelded mesh
/// can still be a fully valid mesh; this is reported, not gated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeldednessReport {
    /// `true` if the raw vertex buffer contained no duplicate positions
    /// (equivalently, `weld_merged_verts == 0`).
    pub raw_welded: bool,
    /// Number of raw vertices collapsed away by position-welding
    /// (`raw vertex count - welded vertex count`).
    pub weld_merged_verts: usize,
}

/// A single producer obligation checked by [`Mesh::validate`]. See
/// `docs/prds/kernel-seam-contracts.md` §2 for the full obligation ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshInvariant {
    /// Every vertex coordinate and (if present) normal component is finite
    /// (no NaN or ±Infinity).
    Finite,
    /// Buffer shapes are well-formed and self-consistent: `vertices.len()`
    /// and `indices.len()` are each a multiple of 3, every index is in
    /// bounds for `vertices`, and (if present) `normals.len() ==
    /// vertices.len()`.
    IndexValid,
    /// No triangle has a repeated welded vertex index or (near-)zero area.
    NonDegenerate,
    /// On the position-welded quotient topology, every directed edge has its
    /// reverse exactly once (no open boundary).
    Closed,
    /// On the position-welded quotient topology, no directed edge appears
    /// twice in the same direction (consistent, orientable winding).
    ConsistentWinding,
}

/// Per-category offender counts populated by [`Mesh::validate`]. Only the
/// categories belonging to the obligation that actually failed are nonzero
/// — except [`MeshInvariant::ConsistentWinding`] and [`MeshInvariant::Closed`]
/// which share one directed-edge pass and so populate both
/// `reversed_edges` and `open_edges` together regardless of which is
/// reported as `invariant`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MeshViolationCounts {
    /// Vertices (or normals) with a non-finite coordinate.
    pub nan_verts: usize,
    /// Triangle index entries referencing an out-of-bounds vertex; or, for
    /// a buffer-shape defect (a non-multiple-of-3 `indices`/`vertices`
    /// length, or a `normals` buffer whose length doesn't match
    /// `vertices`), the one dangling/malformed buffer counted as a single
    /// offender.
    pub oob_indices: usize,
    /// Triangles with a repeated welded index or (near-)zero area.
    pub degenerate_tris: usize,
    /// Directed edges (on the welded quotient) missing their reverse.
    pub open_edges: usize,
    /// Directed edges (on the welded quotient) that occur more than once in
    /// the same direction.
    pub reversed_edges: usize,
}

/// A single concrete offender pinpointing a [`MeshContractViolation`] — kept
/// minimal (§13 Q3 of the PRD: start with one witness variant per failure
/// shape, widen additively).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MeshWitness {
    /// The first non-finite vertex found: its raw index and coordinate
    /// (the coordinate carries the NaN/Inf value itself for diagnostics).
    ///
    /// Also reused by the `IndexValid` buffer-shape guard (a malformed
    /// `vertices`/`normals` length) with a `[NaN; 3]` sentinel coordinate,
    /// standing in for "no single vertex is at fault — the whole buffer's
    /// shape is."
    Vertex { index: u32, coord: [f32; 3] },
    /// The first offending triangle: its 0-based triangle index (into
    /// `indices.len() / 3`) and its raw (unwelded) vertex indices.
    Triangle { tri: usize, indices: [u32; 3] },
    /// The first offending directed edge, as welded (canonical) vertex
    /// indices `(u, v)`.
    Edge { u: u32, v: u32 },
}

/// Kernel-agnostic mesh-contract violation returned by [`Mesh::validate`].
///
/// Deliberately has no `kernel` field: `reify-ir` has no kernel dependencies
/// and cannot know which kernel produced the mesh. The kernel-aware wiring
/// site attaches the kernel name with
/// `GeometryError::from_mesh_violation` to obtain a
/// `GeometryError::MeshContractViolation`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshContractViolation {
    /// The first obligation that failed.
    pub invariant: MeshInvariant,
    /// Per-category offender counts (see [`MeshViolationCounts`] for which
    /// categories are populated together).
    pub counts: MeshViolationCounts,
    /// One concrete offender illustrating `invariant`.
    pub witness: MeshWitness,
}

/// Enforcement posture for the mesh contract (INV-GEO-1) at the kernel
/// seam wiring sites (task #5105 δ).
///
/// After the δ rollout flip, [`MeshContractMode::Enforce`] is the default:
/// a mesh failing [`Mesh::validate`] aborts the operation with a structured
/// `GeometryError::MeshContractViolation`. `REIFY_MESH_CONTRACT=warn` is the
/// break-glass escape hatch that downgrades a violation to a diagnostic and
/// lets the mesh through.
///
/// Lives in `reify-ir` — the only crate both wiring sites can share (site 1
/// is in `reify-eval`, site 2 in `reify-kernel-manifold`, whose dependency on
/// `reify-eval` is dev-only) — next to the rest of the mesh-contract
/// mechanism. Reading an env var is not a kernel dependency, so the layering
/// stays clean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MeshContractMode {
    /// Break-glass: report a violation (diagnostic / log) but let the mesh
    /// through (`REIFY_MESH_CONTRACT=warn`).
    Warn,
    /// Fail closed: a violation aborts the operation with a structured
    /// `GeometryError::MeshContractViolation`. The default.
    #[default]
    Enforce,
}

impl MeshContractMode {
    /// Environment variable consulted by [`MeshContractMode::from_env`].
    pub const ENV_VAR: &'static str = "REIFY_MESH_CONTRACT";

    /// Pure parser: map an optional configuration string to a mode.
    ///
    /// Fails **CLOSED**. Only `Some("warn")` (case-insensitive, surrounding
    /// whitespace tolerated) yields [`MeshContractMode::Warn`]; every other
    /// value — `None`, empty, `"enforce"`, garbage, a typo like `"enfroce"`
    /// — yields [`MeshContractMode::Enforce`]. Unlike the usual
    /// "unparseable → benign default" convention, the safe fallback here is
    /// the STRICT one: a typo must never silently disable INV-GEO-1.
    pub fn from_env_value(value: Option<&str>) -> Self {
        let normalized = value.map(|v| v.trim().to_ascii_lowercase());
        match normalized.as_deref() {
            Some("warn") => MeshContractMode::Warn,
            _ => MeshContractMode::Enforce,
        }
    }

    /// Production selection: read `REIFY_MESH_CONTRACT`.
    ///
    /// # Unit-test coverage
    ///
    /// This thin env-reading wrapper delegates to the pure
    /// [`MeshContractMode::from_env_value`] parser, which carries the
    /// exhaustive string→mode cases (`mesh_contract_mode_from_env_value_parsing`).
    /// Mirroring the codebase convention, the wrapper is intentionally NOT
    /// unit-tested with `std::env::set_var`/`remove_var` — both are `unsafe`
    /// in Rust 2024 and race-prone across parallel tests. A same-process
    /// "delegates to the parser" test is not written either: with `ENV_VAR`
    /// unset (the normal suite environment) both sides of such an assertion
    /// evaluate to `Enforce`, so it would pass equally against a `from_env`
    /// that hard-codes `Enforce` and ignores the environment — no
    /// discriminating power. Pinning it honestly would need a child process
    /// with the var set. The one behavioral line here is instead covered
    /// indirectly by the site-1/site-2 integration tests.
    pub fn from_env() -> Self {
        Self::from_env_value(std::env::var(Self::ENV_VAR).ok().as_deref())
    }
}

impl Mesh {
    /// Position-weld the raw vertex buffer: map every distinct `(x, y, z)`
    /// triple to one canonical index, in first-seen order.
    ///
    /// Keying is bit-exact — `(c + 0.0f32).to_bits()`, which normalizes
    /// `-0.0` to `+0.0` so origin-plane corners weld — pinned to Manifold's
    /// `from_mesh_f64` default weld for cross-consumer consistency
    /// (`docs/prds/kernel-seam-contracts.md` §13 Q2). This is the canonical
    /// implementation shared by [`Mesh::validate`] and [`Mesh::weldedness`];
    /// distance-tolerant welding is deferred (no current consumer needs it).
    ///
    /// Returns `(canonical_vertices, old_to_canonical)` where
    /// `old_to_canonical[old_idx] == canonical_idx`.
    pub fn weld_positions(&self) -> (Vec<[f32; 3]>, Vec<u32>) {
        let n = self.vertices.len() / 3;
        let mut key_to_canon: HashMap<(u32, u32, u32), u32> = HashMap::new();
        let mut canon_verts: Vec<[f32; 3]> = Vec::new();
        let mut remap = Vec::with_capacity(n);
        for i in 0..n {
            let x = self.vertices[i * 3];
            let y = self.vertices[i * 3 + 1];
            let z = self.vertices[i * 3 + 2];
            let key = (
                (x + 0.0_f32).to_bits(),
                (y + 0.0_f32).to_bits(),
                (z + 0.0_f32).to_bits(),
            );
            let next_idx = canon_verts.len() as u32;
            let canon_idx = *key_to_canon.entry(key).or_insert_with(|| {
                canon_verts.push([x, y, z]);
                next_idx
            });
            remap.push(canon_idx);
        }
        (canon_verts, remap)
    }

    /// Sealed sibling of [`Self::weld_positions`] for cross-crate callers
    /// that intend to thread the remap into
    /// [`Self::check_mesh_contract_welded`]: identical computation (calls
    /// `weld_positions` directly — single source of truth for the keying),
    /// but wraps the remap in a [`WeldRemap`] witness instead of a bare
    /// `Vec<u32>` so that method's precondition is structurally guaranteed
    /// rather than merely documented.
    ///
    /// Returns `(canonical_vertices, remap)` — the same first element as
    /// [`Self::weld_positions`]; use this when a single weld pass needs to
    /// feed both the canonical positions AND a
    /// `check_mesh_contract_welded`-ready remap (e.g. a kernel ingest hot
    /// path that also needs the canonical positions for its own output).
    pub fn weld_remap(&self) -> (Vec<[f32; 3]>, WeldRemap) {
        let (canon_verts, remap) = self.weld_positions();
        (canon_verts, WeldRemap(remap))
    }

    /// Report the CONSUMER-CAPABILITY axis: does the raw index buffer
    /// already reference each distinct vertex position exactly once?
    ///
    /// Orthogonal to [`Mesh::validate`]'s obligations — OCCT's per-face-block
    /// tessellation output (`occt_wrapper.cpp:5847`) is unwelded by design
    /// and still a fully valid mesh.
    ///
    /// `tol` is accepted for forward API symmetry with [`Mesh::validate`] but
    /// currently unused: welding is bit-exact (§13 Q2); distance-tolerant
    /// welding is deferred.
    pub fn weldedness(&self, _tol: f64) -> WeldednessReport {
        let (canon_verts, _) = self.weld_positions();
        let raw_len = self.vertices.len() / 3;
        let weld_merged_verts = raw_len.saturating_sub(canon_verts.len());
        WeldednessReport {
            raw_welded: weld_merged_verts == 0,
            weld_merged_verts,
        }
    }

    /// Shared obligation-checking body for [`Self::validate`] (borrowing;
    /// clones `self` into the witness on success) and
    /// [`Self::into_validated`] (by-value; moves `self` instead, to avoid
    /// the clone on hot paths) — see those methods' docs for the full mesh
    /// contract.
    ///
    /// `welded`, when `Some`, is a caller-supplied position-weld remap (see
    /// [`Self::weld_positions`]) threaded into the Closed/ConsistentWinding
    /// obligation in place of a redundant internal re-weld; `None`
    /// recomputes it via `weld_positions()`.
    fn check_contract(
        &self,
        tol: f64,
        welded: Option<&[u32]>,
    ) -> Result<(), MeshContractViolation> {
        // Obligation 2, part A — IndexValid (buffer shape): `vertices.len()`
        // must be a multiple of 3, and if `normals` is present its length
        // must equal `vertices.len()`. Checked FIRST, before Obligation 1
        // (Finite) below, because Finite's scan walks `vertices.len() / 3`
        // vertices and only inspects a normal when `base + 3 <=
        // normals.len()` — a shape defect here would otherwise let a
        // non-finite value hide in a truncated `vertices` tail or an
        // unmatched/out-of-sync `normals` region rather than being caught.
        // Reported as `IndexValid` (reusing its `oob_indices` counter,
        // parallel to the dangling index-tail case in part B below) rather
        // than a new invariant, since it's the same "malformed buffer
        // shape" category.
        if !self.vertices.len().is_multiple_of(3)
            || self
                .normals
                .as_ref()
                .is_some_and(|normals| normals.len() != self.vertices.len())
        {
            return Err(MeshContractViolation {
                invariant: MeshInvariant::IndexValid,
                counts: MeshViolationCounts {
                    oob_indices: 1,
                    ..Default::default()
                },
                witness: MeshWitness::Vertex {
                    index: (self.vertices.len() / 3) as u32,
                    coord: [f32::NAN, f32::NAN, f32::NAN],
                },
            });
        }

        // Obligation 1 — Finite: every vertex coordinate and (if present)
        // normal component must be finite (no NaN/±Infinity). Runs before
        // every other check since a non-finite coordinate poisons all
        // downstream geometric tests (bounds, area, winding).
        let n = self.vertices.len() / 3;
        let mut nan_verts = 0usize;
        let mut first_witness: Option<(u32, [f32; 3])> = None;
        for i in 0..n {
            let pos = [
                self.vertices[i * 3],
                self.vertices[i * 3 + 1],
                self.vertices[i * 3 + 2],
            ];
            let pos_finite = pos.iter().all(|c| c.is_finite());
            let normal = self.normals.as_ref().and_then(|normals| {
                let base = i * 3;
                (base + 3 <= normals.len())
                    .then(|| [normals[base], normals[base + 1], normals[base + 2]])
            });
            let normal_finite = normal.is_none_or(|nv| nv.iter().all(|c| c.is_finite()));
            if !pos_finite || !normal_finite {
                nan_verts += 1;
                if first_witness.is_none() {
                    // Report whichever of position/normal actually carries
                    // the non-finite value, so the witness coordinate is
                    // diagnostic rather than a finite decoy.
                    let coord = if !pos_finite { pos } else { normal.unwrap() };
                    first_witness = Some((i as u32, coord));
                }
            }
        }
        if let Some((index, coord)) = first_witness {
            return Err(MeshContractViolation {
                invariant: MeshInvariant::Finite,
                counts: MeshViolationCounts {
                    nan_verts,
                    ..Default::default()
                },
                witness: MeshWitness::Vertex { index, coord },
            });
        }

        // Obligation 2, part B — IndexValid (index bounds): `indices.len()`
        // must be a multiple of 3 and every index must reference an
        // in-bounds vertex. Runs before welding (later obligations) so an
        // out-of-bounds index cannot panic the weld remap.
        let mut oob_indices = 0usize;
        let mut index_witness: Option<(usize, [u32; 3])> = None;
        let complete_tris = self.indices.len() / 3;
        for tri in 0..complete_tris {
            let base = tri * 3;
            let tri_indices = [
                self.indices[base],
                self.indices[base + 1],
                self.indices[base + 2],
            ];
            let oob_here = tri_indices
                .iter()
                .filter(|&&idx| mesh_vertex(&self.vertices, idx).is_none())
                .count();
            if oob_here > 0 {
                oob_indices += oob_here;
                if index_witness.is_none() {
                    index_witness = Some((tri, tri_indices));
                }
            }
        }
        if !self.indices.len().is_multiple_of(3) {
            // A dangling trailing group that doesn't form a full triangle —
            // counted as the one offending group (not per leftover index).
            oob_indices += 1;
            if index_witness.is_none() {
                let base = complete_tris * 3;
                let mut tail = [u32::MAX; 3];
                for (slot, &v) in tail.iter_mut().zip(&self.indices[base..]) {
                    *slot = v;
                }
                index_witness = Some((complete_tris, tail));
            }
        }
        if let Some((tri, tri_indices)) = index_witness {
            return Err(MeshContractViolation {
                invariant: MeshInvariant::IndexValid,
                counts: MeshViolationCounts {
                    oob_indices,
                    ..Default::default()
                },
                witness: MeshWitness::Triangle {
                    tri,
                    indices: tri_indices,
                },
            });
        }

        // Obligation 3 — NonDegenerate: no triangle may have (near-)zero
        // area. This also catches a repeated raw index or two distinct
        // indices at coincident positions: either collapses one edge to
        // the zero vector, so the cross product is exactly zero regardless
        // of the third corner — no separate index-repeat check is needed.
        // Reuses the same `(b-a) × (c-a)` cross-product math as
        // `compute_facet_normal`, but keeps the raw magnitude (twice the
        // triangle's area) instead of a normalized direction, since that
        // magnitude is what `tol` gates. Indices are already bounds-checked
        // by the IndexValid obligation above, so `mesh_vertex` cannot fail
        // here.
        let mut degenerate_tris = 0usize;
        let mut degenerate_witness: Option<(usize, [u32; 3])> = None;
        let tol_area = tol * tol;
        for tri in 0..complete_tris {
            let base = tri * 3;
            let tri_indices = [
                self.indices[base],
                self.indices[base + 1],
                self.indices[base + 2],
            ];
            let [a, b, c] = tri_indices.map(|idx| {
                mesh_vertex(&self.vertices, idx)
                    .expect("index bounds already checked by the IndexValid obligation")
            });
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let cross = [
                ab[1] * ac[2] - ab[2] * ac[1],
                ab[2] * ac[0] - ab[0] * ac[2],
                ab[0] * ac[1] - ab[1] * ac[0],
            ];
            let twice_area =
                (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt() as f64;
            if twice_area <= tol_area {
                degenerate_tris += 1;
                if degenerate_witness.is_none() {
                    degenerate_witness = Some((tri, tri_indices));
                }
            }
        }
        if let Some((tri, tri_indices)) = degenerate_witness {
            return Err(MeshContractViolation {
                invariant: MeshInvariant::NonDegenerate,
                counts: MeshViolationCounts {
                    degenerate_tris,
                    ..Default::default()
                },
                witness: MeshWitness::Triangle {
                    tri,
                    indices: tri_indices,
                },
            });
        }

        // Obligations 4/5 — ConsistentWinding + Closed: on the
        // position-welded quotient topology, every directed edge must have
        // its reverse exactly once. Position-welding first is essential:
        // OCCT's per-face tessellation output (`occt_wrapper.cpp:5847`)
        // emits each corner once per incident face, so the RAW index buffer
        // is (by design) never closed — only the welded quotient is. Lifted
        // from the closed-orientable-manifold invariant in
        // `tessellation_winding_integration.rs` (task 4336): a single
        // directed-edge occurrence map serves both obligations —
        // `reversed_edges` counts directed edges occurring more than once
        // in the SAME direction (two triangles agreeing on a shared edge's
        // direction, which is a winding inconsistency), `open_edges` counts
        // directed edges whose reverse never occurs at all (a boundary
        // hole). A same-direction duplicate always also leaves its true
        // reverse absent, so both counts populate together for that input
        // — but ConsistentWinding is reported first (PRD §11.1): it is the
        // more specific diagnosis of the two.
        // Reuse the caller's weld remap when threaded (already computed on
        // this exact mesh — see `check_mesh_contract_welded`'s precondition),
        // else recompute via `weld_positions()` as before. The owned
        // `Vec<u32>` is declared here (outside the match) so a borrow of it
        // can outlive the match and unify with the `Some`/fallback arms'
        // `&[u32]`.
        //
        // A length mismatch would otherwise panic on out-of-bounds indexing
        // below in release builds, where `debug_assert_eq!` alone doesn't
        // fire — so it is checked in ALL build modes and defended by
        // falling back to an internal reweld, keeping this public API
        // panic-free even if a future caller violates the precondition.
        // The `debug_assert_eq!` still fires first in debug/test builds, so
        // a length mismatch is caught loudly during development rather
        // than silently repaired.
        //
        // A same-length-but-wrong-content remap can't be defended the same
        // way — there is no `MeshContractViolation` shape for "caller
        // passed a bogus remap", so it remains an undetected "garbage in,
        // garbage out" caller bug in release builds, per
        // `check_mesh_contract_welded`'s precondition. The matching-length
        // arm below does `debug_assert_eq!` the supplied remap's CONTENT
        // against a freshly recomputed `weld_positions().1`, so a
        // divergence is still caught loudly in debug/test builds even
        // though release builds pay no cost for it.
        //
        // NOTE: that content check re-runs the full O(n) `weld_positions()`
        // on EVERY threaded call whenever `debug_assertions` are on — which
        // includes plain `cargo test` / dev-profile builds — fully negating
        // this method's hot-path saving in that profile. This is intentional
        // (see above), but it means dev-profile timing of
        // `check_mesh_contract_welded` does not reflect its release-mode
        // cost; benchmark or profile this path with `--release`.
        let recomputed_weld: Vec<u32>;
        let welded_indices: &[u32] = match welded {
            Some(w) if w.len() == self.vertices.len() / 3 => {
                debug_assert_eq!(
                    w,
                    self.weld_positions().1.as_slice(),
                    "check_contract: threaded weld remap content must match \
                     self.weld_positions().1 — a same-length-but-wrong-content \
                     remap is an undetected caller bug (GIGO) in release builds, \
                     per check_mesh_contract_welded's precondition"
                );
                w
            }
            Some(w) => {
                debug_assert_eq!(
                    w.len(),
                    self.vertices.len() / 3,
                    "check_contract: threaded weld remap length must equal vertex count \
                     — falling back to an internal reweld in release builds"
                );
                recomputed_weld = self.weld_positions().1;
                &recomputed_weld
            }
            None => {
                recomputed_weld = self.weld_positions().1;
                &recomputed_weld
            }
        };
        let remapped: Vec<u32> = self
            .indices
            .iter()
            .map(|&idx| welded_indices[idx as usize])
            .collect();
        let mut edge_count: HashMap<(u32, u32), usize> = HashMap::new();
        for tri in 0..complete_tris {
            let base = tri * 3;
            let a = remapped[base];
            let b = remapped[base + 1];
            let c = remapped[base + 2];
            *edge_count.entry((a, b)).or_insert(0) += 1;
            *edge_count.entry((b, c)).or_insert(0) += 1;
            *edge_count.entry((c, a)).or_insert(0) += 1;
        }
        // Totals: a sum of a per-key predicate over the whole map, so the
        // result doesn't depend on (nondeterministic) hash-map iteration
        // order.
        let mut reversed_edges = 0usize;
        let mut open_edges = 0usize;
        for (&(u, v), &count) in &edge_count {
            if count >= 2 {
                reversed_edges += 1;
            }
            if *edge_count.get(&(v, u)).unwrap_or(&0) == 0 {
                open_edges += 1;
            }
        }
        // Witnesses: a separate, deterministic pass in triangle-emission
        // order so the reported offender doesn't depend on hash-map
        // iteration order, even though the totals above don't need it.
        let mut winding_witness: Option<(u32, u32)> = None;
        let mut open_witness: Option<(u32, u32)> = None;
        'witness_search: for tri in 0..complete_tris {
            let base = tri * 3;
            let tri_edges = [
                (remapped[base], remapped[base + 1]),
                (remapped[base + 1], remapped[base + 2]),
                (remapped[base + 2], remapped[base]),
            ];
            for (u, v) in tri_edges {
                if winding_witness.is_none() && *edge_count.get(&(u, v)).unwrap_or(&0) >= 2 {
                    winding_witness = Some((u, v));
                }
                if open_witness.is_none() && *edge_count.get(&(v, u)).unwrap_or(&0) == 0 {
                    open_witness = Some((u, v));
                }
                if winding_witness.is_some() && open_witness.is_some() {
                    break 'witness_search;
                }
            }
        }
        if reversed_edges > 0 {
            let (u, v) =
                winding_witness.expect("reversed_edges > 0 implies a winding witness was found");
            return Err(MeshContractViolation {
                invariant: MeshInvariant::ConsistentWinding,
                counts: MeshViolationCounts {
                    open_edges,
                    reversed_edges,
                    ..Default::default()
                },
                witness: MeshWitness::Edge { u, v },
            });
        }
        if open_edges > 0 {
            let (u, v) = open_witness.expect("open_edges > 0 implies an open witness was found");
            return Err(MeshContractViolation {
                invariant: MeshInvariant::Closed,
                counts: MeshViolationCounts {
                    open_edges,
                    reversed_edges,
                    ..Default::default()
                },
                witness: MeshWitness::Edge { u, v },
            });
        }

        Ok(())
    }

    /// Check every producer obligation of the mesh contract and, on success,
    /// mint a [`ValidatedMesh`] witnessing it. See
    /// `docs/prds/kernel-seam-contracts.md` §2/§3 for the full contract;
    /// real rustdoc naming each obligation lives on
    /// [`GeometryKernel::tessellate`] and [`GeometryKernel::ingest_mesh`].
    ///
    /// `tol` is the [`MeshInvariant::NonDegenerate`] twice-area epsilon (a
    /// length-scale value; a triangle is degenerate when the magnitude of
    /// its `(b-a) × (c-a)` cross product is `<= tol * tol`). It does NOT
    /// affect [`Mesh::weld_positions`], which is always bit-exact.
    ///
    /// Clones `self` to mint the witness — this sits on the kernel
    /// tessellation/ingest hot path, so if the caller doesn't need the
    /// original `Mesh` back after a successful check, prefer
    /// [`Self::into_validated`] to move it in instead and skip the clone.
    ///
    /// [`GeometryKernel::tessellate`]: crate::geometry::GeometryKernel::tessellate
    /// [`GeometryKernel::ingest_mesh`]: crate::geometry::GeometryKernel::ingest_mesh
    pub fn validate(&self, tol: f64) -> Result<ValidatedMesh, MeshContractViolation> {
        self.check_contract(tol, None)?;
        Ok(ValidatedMesh(self.clone()))
    }

    /// By-value sibling of [`Self::validate`]: moves `self` into the minted
    /// [`ValidatedMesh`] on success instead of cloning it, for callers
    /// (e.g. kernel tessellation/ingest paths) that don't need to retain
    /// the original `Mesh` once it's been validated.
    ///
    /// On failure, hands `self` back alongside the [`MeshContractViolation`]
    /// so the mesh isn't lost; callers that must retain ownership on
    /// failure too should use the borrowing [`Self::validate`] instead.
    /// Boxed per `clippy::result_large_err` — the tuple carries a whole
    /// [`Mesh`], so returning it unboxed would bloat every `Ok` path too.
    pub fn into_validated(
        self,
        tol: f64,
    ) -> Result<ValidatedMesh, Box<(Mesh, MeshContractViolation)>> {
        match self.check_contract(tol, None) {
            Ok(()) => Ok(ValidatedMesh(self)),
            Err(violation) => Err(Box::new((self, violation))),
        }
    }

    /// Non-cloning by-reference sibling of [`Self::validate`]: runs the
    /// identical producer-obligation checks (see that method's docs for the
    /// full mesh contract) but returns `Result<(), MeshContractViolation>`
    /// without minting — and therefore without cloning `self` into — a
    /// [`ValidatedMesh`] witness. Prefer this over `validate` on hot paths
    /// (e.g. kernel ingest paths) that only need the `Err` side and don't
    /// need the witness back.
    ///
    /// This is the precondition-free general entry point: unlike
    /// [`Self::check_mesh_contract_welded`], it always (re)computes its own
    /// weld internally, so it is safe to call on any `Mesh` regardless of
    /// whether the caller has already welded it — the right choice for
    /// external/cross-crate callers, and for any caller that hasn't already
    /// computed a bit-exact position weld of this exact mesh.
    ///
    /// `tol` has the same [`MeshInvariant::NonDegenerate`] semantics as
    /// `validate`'s `tol`.
    pub fn check_mesh_contract(&self, tol: f64) -> Result<(), MeshContractViolation> {
        self.check_contract(tol, None)
    }

    /// Weld-threaded sibling of [`Self::check_mesh_contract`], for callers
    /// that have already position-welded this exact mesh via
    /// [`Self::weld_remap`] and want to avoid a redundant internal re-weld
    /// inside the Closed/ConsistentWinding obligation.
    ///
    /// # Precondition
    ///
    /// `welded_indices` MUST have been minted by [`Self::weld_remap`] on
    /// THIS mesh, with length `self.vertices.len() / 3`. Taking a sealed
    /// [`WeldRemap`] (rather than a bare `&[u32]`) rules out the *keying*
    /// half of that precondition structurally: a [`WeldRemap`] cannot be
    /// hand-rolled by an external caller, so it can never diverge from
    /// `weld_positions`'s bit-exact `-0.0`-normalizing keying (e.g. by
    /// skipping that normalization). It does NOT rule out threading a
    /// same-length [`WeldRemap`] minted for a *different* mesh — that
    /// residual "right shape, wrong mesh" case is still only a documented
    /// caller obligation, defended exactly as before: a length mismatch is
    /// defended in ALL build modes (debug builds assert it loudly; release
    /// builds silently fall back to an internal reweld instead of indexing
    /// out of bounds, so this method never panics), while a
    /// same-length-but-wrong-content remap is checked by content against a
    /// freshly recomputed `weld_positions().1` via `debug_assert_eq!` (loud
    /// in debug/test builds) but remains a silent caller bug (garbage in,
    /// garbage out) in release. Callers that cannot guarantee the
    /// precondition must use [`Self::check_mesh_contract`] instead, which
    /// recomputes the weld internally.
    pub fn check_mesh_contract_welded(
        &self,
        tol: f64,
        welded_indices: &WeldRemap,
    ) -> Result<(), MeshContractViolation> {
        self.check_contract(tol, Some(welded_indices.as_slice()))
    }
}

/// Compute the geometric facet normal for a triangle given its three XYZ
/// vertices as `[f32; 3]` arrays.  Returns the normalized cross product of
/// `(b-a) × (c-a)`.  Returns `[0.0, 0.0, 0.0]` for a degenerate (zero-area)
/// triangle.  The result is independent of `Mesh::normals` (per-vertex, optional)
/// and is the canonical value written into STL binary/ascii files.
pub(super) fn compute_facet_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    // Edge vectors
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    // Cross product ab × ac
    let n = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len == 0.0 {
        [0.0, 0.0, 0.0]
    } else {
        [n[0] / len, n[1] / len, n[2] / len]
    }
}

/// Fetch the XYZ position of vertex `idx` from the flat `vertices` buffer.
/// Returns `None` if `idx` is out of bounds.
pub(super) fn mesh_vertex(vertices: &[f32], idx: u32) -> Option<[f32; 3]> {
    let base = (idx as usize).checked_mul(3)?;
    let end = base.checked_add(3)?;
    if end > vertices.len() {
        return None;
    }
    Some([vertices[base], vertices[base + 1], vertices[base + 2]])
}

#[cfg(test)]
mod tests;
