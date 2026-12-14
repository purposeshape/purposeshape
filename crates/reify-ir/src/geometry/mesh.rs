//! The tessellated [`Mesh`] value and its producer contract (INV-GEO-1).

use std::borrow::Cow;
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
// `Mesh::into_validated` (the mint) and `Mesh::check_mesh_contract` (the
// borrowing check) check the producer obligations every kernel emitting a
// `Mesh` must satisfy; `Mesh::weldedness` reports the orthogonal
// consumer-capability axis (raw index welding), which is NOT gated by the
// contract — OCCT's per-face-block tessellation output
// (`occt_wrapper.cpp:5847`) is unwelded by design and still fully valid.

/// A [`Mesh`] admitted through the mesh contract, carrying what its mint
/// computed: the [`MeshInvariant::NonDegenerate`] `tol` it was checked
/// under, the position weld its Closed/ConsistentWinding obligations ran
/// on, and the waiver, if any, its posture granted.
///
/// Minted only by [`Mesh::into_validated`]; there is no public constructor,
/// so holding a `ValidatedMesh` is itself evidence the checks ran. Every
/// witness satisfies Finite and IndexValid. One minted under
/// [`MeshContractMode::Enforce`] satisfies every obligation and has no
/// [`Self::waiver`]; one minted under [`MeshContractMode::Warn`] may carry a
/// waived NonDegenerate, Closed or ConsistentWinding violation.
#[derive(Debug, Clone)]
pub struct ValidatedMesh {
    mesh: Mesh,
    tol: f64,
    weld: (Vec<[f32; 3]>, WeldRemap),
    waiver: Option<MeshContractViolation>,
}

impl ValidatedMesh {
    /// Borrow the validated mesh.
    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// Consume the wrapper and recover the plain [`Mesh`].
    pub fn into_inner(self) -> Mesh {
        self.mesh
    }

    /// The [`MeshInvariant::NonDegenerate`] twice-area epsilon the mesh was
    /// checked under.
    // G-allow: witness API of kernel-interface-typed-seam.md §4.3; its &ValidatedMesh consumers land in ζ₂ #8971
    pub fn tol(&self) -> f64 {
        self.tol
    }

    /// The mint's position weld, [`Mesh::weld_remap`] of this mesh: the
    /// canonical positions and the raw-to-canonical remap.
    // G-allow: consumer is Manifold ingest in ζ₂ #8971, replacing its own weld (kernel-interface-typed-seam.md §4.3)
    pub fn welded(&self) -> (&[[f32; 3]], &WeldRemap) {
        (&self.weld.0, &self.weld.1)
    }

    /// [`Mesh::weldedness`] of this mesh, read from the stored weld.
    // G-allow: witness API of kernel-interface-typed-seam.md §4.3; its &ValidatedMesh consumers land in ζ₂ #8971
    pub fn weldedness(&self) -> WeldednessReport {
        WeldednessReport::from_counts(self.weld.1.as_slice().len(), self.weld.0.len())
    }

    /// The violation the minting posture waived, or `None` when the mesh
    /// satisfied every obligation.
    ///
    /// A waiver is the FIRST waivable violation found; the obligations after
    /// it were not evaluated, so `Some(NonDegenerate)` says nothing about
    /// Closed or ConsistentWinding.
    // G-allow: consumer is admit_mesh's Warn diagnostic in ζ₂ #8971 (kernel-interface-typed-seam.md §4.3)
    pub fn waiver(&self) -> Option<&MeshContractViolation> {
        self.waiver.as_ref()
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
/// Orthogonal to [`Mesh::check_mesh_contract`]'s producer obligations — an
/// unwelded mesh can still be a fully valid mesh; this is reported, not
/// gated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeldednessReport {
    /// `true` if the raw vertex buffer contained no duplicate positions
    /// (equivalently, `weld_merged_verts == 0`).
    pub raw_welded: bool,
    /// Number of raw vertices collapsed away by position-welding
    /// (`raw vertex count - welded vertex count`).
    pub weld_merged_verts: usize,
}

impl WeldednessReport {
    /// The report for a weld that collapsed `raw_vertex_count` raw
    /// vertices to `canonical_vertex_count` canonical positions.
    fn from_counts(raw_vertex_count: usize, canonical_vertex_count: usize) -> Self {
        let weld_merged_verts = raw_vertex_count.saturating_sub(canonical_vertex_count);
        WeldednessReport {
            raw_welded: weld_merged_verts == 0,
            weld_merged_verts,
        }
    }
}

/// A single producer obligation checked by [`Mesh::check_mesh_contract`] and
/// [`Mesh::into_validated`]. See `docs/prds/kernel-seam-contracts.md` §2 for
/// the full obligation ladder.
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

impl MeshInvariant {
    /// Whether a [`MeshContractMode::Warn`] posture may waive a violation
    /// of this obligation (ruling R3). Finite and IndexValid never are:
    /// OpenVDB and gmsh read meshes in C++, so a non-finite coordinate or a
    /// malformed buffer is unsafe whatever the posture.
    fn is_waivable(self) -> bool {
        match self {
            MeshInvariant::Finite | MeshInvariant::IndexValid => false,
            MeshInvariant::NonDegenerate
            | MeshInvariant::Closed
            | MeshInvariant::ConsistentWinding => true,
        }
    }
}

/// Per-category offender counts of a [`MeshContractViolation`]. Only the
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

/// Kernel-agnostic mesh-contract violation reported by
/// [`Mesh::check_mesh_contract`] and [`Mesh::into_validated`].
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

/// Enforcement posture for the mesh contract (INV-GEO-1): which violations
/// [`Mesh::into_validated`] may waive, and how the kernel seam wiring sites
/// (task #5105 δ) treat a violation.
///
/// [`MeshContractMode::Enforce`] is the default and waives nothing: a
/// violating mesh is refused, and at a wiring site the operation aborts
/// with a structured `GeometryError::MeshContractViolation`.
/// `REIFY_MESH_CONTRACT=warn` selects [`MeshContractMode::Warn`], the
/// break-glass escape hatch. Under Warn, [`Mesh::into_validated`] waives
/// only a NonDegenerate, Closed or ConsistentWinding violation, minting a
/// [`ValidatedMesh`] that carries it as its waiver; Finite and IndexValid
/// are never waived (ruling R3 of
/// `docs/prds/v0_6/kernel-interface-typed-seam.md`).
///
/// The two wiring sites do not mint yet: under Warn they downgrade EVERY
/// violation, Finite and IndexValid included, to a diagnostic and let the
/// mesh through, until #8971 routes them through [`Mesh::into_validated`].
///
/// Lives in `reify-ir` — the only crate both wiring sites can share (site 1
/// is in `reify-eval`, site 2 in `reify-kernel-manifold`, whose dependency on
/// `reify-eval` is dev-only) — next to the rest of the mesh-contract
/// mechanism. Reading an env var is not a kernel dependency, so the layering
/// stays clean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MeshContractMode {
    /// Break-glass: report a violation (diagnostic / log) but let the mesh
    /// through (`REIFY_MESH_CONTRACT=warn`). [`Mesh::into_validated`] lets
    /// only a semantic one through; see the enum docs.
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

    /// Whether this posture lets [`Mesh::into_validated`] mint over a
    /// violation of `invariant`: only [`MeshContractMode::Warn`] does, and
    /// only for an obligation [`MeshInvariant::is_waivable`] admits.
    fn waives(self, invariant: MeshInvariant) -> bool {
        self == MeshContractMode::Warn && invariant.is_waivable()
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
    /// implementation shared by the mesh-contract checks and
    /// [`Mesh::weldedness`];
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
    /// Orthogonal to [`Mesh::check_mesh_contract`]'s obligations — OCCT's per-face-block
    /// tessellation output (`occt_wrapper.cpp:5847`) is unwelded by design
    /// and still a fully valid mesh.
    ///
    /// `tol` is accepted for forward API symmetry with [`Mesh::check_mesh_contract`] but
    /// currently unused: welding is bit-exact (§13 Q2); distance-tolerant
    /// welding is deferred.
    pub fn weldedness(&self, _tol: f64) -> WeldednessReport {
        let (canon_verts, _) = self.weld_positions();
        WeldednessReport::from_counts(self.vertices.len() / 3, canon_verts.len())
    }

    /// The obligation sequence behind every contract entry point, in
    /// priority order: each obligation may assume every one before it held.
    /// See [`Self::into_validated`] for the full mesh contract.
    ///
    /// `welded` is this mesh's position-weld remap (the second element of
    /// [`Self::weld_positions`]); precondition:
    /// `welded.len() == self.vertices.len() / 3`.
    fn check_contract(&self, tol: f64, welded: &[u32]) -> Result<(), MeshContractViolation> {
        check_buffer_shape(self)?;
        check_finite(self)?;
        check_index_bounds(self)?;
        check_non_degenerate(self, tol)?;
        check_closed_and_consistently_wound(self, welded)
    }

    /// The mesh contract's only mint: check every producer obligation and
    /// move `self` into a [`ValidatedMesh`] carrying `tol`, the weld and any
    /// waiver. See `docs/prds/kernel-seam-contracts.md` §2/§3 for the full
    /// contract; real rustdoc naming each obligation lives on
    /// [`GeometryKernel::tessellate`] and [`GeometryKernel::ingest_mesh`].
    ///
    /// `tol` is the [`MeshInvariant::NonDegenerate`] twice-area epsilon (a
    /// length-scale value; a triangle is degenerate when the magnitude of
    /// its `(b-a) × (c-a)` cross product is `<= tol * tol`). It does NOT
    /// affect the weld, which is always bit-exact.
    ///
    /// The mesh is welded once, by [`Self::weld_remap`]; that weld feeds the
    /// Closed/ConsistentWinding obligations and is stored in the witness. A
    /// violation `posture` waives (see [`MeshContractMode`]) still mints,
    /// with the violation as [`ValidatedMesh::waiver`]. Obligations run in
    /// priority order and stop at the first violation, so a waived violation
    /// implies Finite and IndexValid held, and the obligations after it went
    /// unchecked. Any other violation hands `self` back alongside it, boxed per
    /// `clippy::result_large_err`: the tuple carries a whole [`Mesh`].
    ///
    /// [`GeometryKernel::tessellate`]: crate::geometry::GeometryKernel::tessellate
    /// [`GeometryKernel::ingest_mesh`]: crate::geometry::GeometryKernel::ingest_mesh
    // G-allow: production mint is admit_mesh in ζ₂ #8971 (kernel-interface-typed-seam.md §4.3)
    pub fn into_validated(
        self,
        tol: f64,
        posture: MeshContractMode,
    ) -> Result<ValidatedMesh, Box<(Mesh, MeshContractViolation)>> {
        let weld = self.weld_remap();
        let waiver = match self.check_contract(tol, weld.1.as_slice()) {
            Ok(()) => None,
            Err(violation) if posture.waives(violation.invariant) => Some(violation),
            Err(violation) => return Err(Box::new((self, violation))),
        };
        Ok(ValidatedMesh {
            mesh: self,
            tol,
            weld,
            waiver,
        })
    }

    /// The borrowing entry point: runs the producer-obligation checks of
    /// [`Self::into_validated`] under [`MeshContractMode::Enforce`] (see
    /// that method's docs for the full mesh contract) and returns only the
    /// verdict, so `self` is neither moved nor cloned into a
    /// [`ValidatedMesh`]. Use it for assertions and preflight checks that
    /// need no witness.
    ///
    /// This is the precondition-free general entry point: unlike
    /// [`Self::check_mesh_contract_welded`], it always (re)computes its own
    /// weld internally, so it is safe to call on any `Mesh` regardless of
    /// whether the caller has already welded it — the right choice for
    /// external/cross-crate callers, and for any caller that hasn't already
    /// computed a bit-exact position weld of this exact mesh.
    ///
    /// `tol` has the same [`MeshInvariant::NonDegenerate`] semantics as
    /// [`Self::into_validated`]'s `tol`.
    pub fn check_mesh_contract(&self, tol: f64) -> Result<(), MeshContractViolation> {
        self.check_contract(tol, &self.weld_positions().1)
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
        // A length mismatch would make `check_contract` index out of bounds
        // in release builds, where `debug_assert_eq!` does not fire, so it is
        // checked in every build mode and defended by an internal reweld:
        // this public method never panics. The assert still fires first in
        // debug/test builds, so the caller bug is caught loudly there.
        //
        // A same-length remap with the wrong content has no
        // `MeshContractViolation` shape, so in release builds it stays
        // garbage in, garbage out. Debug builds compare it with a freshly
        // recomputed `weld_positions().1`, which re-runs the O(n) weld on
        // every call and so negates this method's saving in that profile:
        // benchmark this path with `--release`.
        let threaded = welded_indices.as_slice();
        let welded: Cow<'_, [u32]> = if threaded.len() == self.vertices.len() / 3 {
            debug_assert_eq!(
                threaded,
                self.weld_positions().1.as_slice(),
                "check_mesh_contract_welded: threaded weld remap content must match \
                 self.weld_positions().1 — a same-length-but-wrong-content \
                 remap is an undetected caller bug (GIGO) in release builds"
            );
            Cow::Borrowed(threaded)
        } else {
            debug_assert_eq!(
                threaded.len(),
                self.vertices.len() / 3,
                "check_mesh_contract_welded: threaded weld remap length must equal \
                 vertex count — falling back to an internal reweld in release builds"
            );
            Cow::Owned(self.weld_positions().1)
        };
        self.check_contract(tol, &welded)
    }
}

// ── Mesh-contract obligations, in `Mesh::check_contract`'s order ─────────────

/// IndexValid, buffer-shape half: `vertices` holds whole XYZ triples and a
/// present `normals` buffer has the same length. Runs before
/// [`check_finite`], which scans `vertices.len() / 3` vertices and reads a
/// normal only when `base + 3 <= normals.len()`: without this check a
/// non-finite value could hide in a truncated `vertices` tail or an
/// unmatched `normals` region. Counted as one `oob_indices` offender, like
/// [`check_index_bounds`]'s dangling index tail, since it is the same
/// malformed-buffer category.
fn check_buffer_shape(mesh: &Mesh) -> Result<(), MeshContractViolation> {
    let normals_mismatched = mesh
        .normals
        .as_ref()
        .is_some_and(|normals| normals.len() != mesh.vertices.len());
    if mesh.vertices.len().is_multiple_of(3) && !normals_mismatched {
        return Ok(());
    }
    Err(MeshContractViolation {
        invariant: MeshInvariant::IndexValid,
        counts: MeshViolationCounts {
            oob_indices: 1,
            ..Default::default()
        },
        witness: MeshWitness::Vertex {
            index: (mesh.vertices.len() / 3) as u32,
            coord: [f32::NAN, f32::NAN, f32::NAN],
        },
    })
}

/// Finite: every vertex coordinate and present normal component is finite
/// (no NaN or ±Infinity). Runs before the index and geometric obligations,
/// since a non-finite coordinate poisons area and winding tests. The
/// witness is the first offending vertex, carrying whichever of its
/// position or normal holds the non-finite value, so the coordinate is
/// diagnostic rather than a finite decoy.
fn check_finite(mesh: &Mesh) -> Result<(), MeshContractViolation> {
    let mut nan_verts = 0usize;
    let mut first_witness: Option<(u32, [f32; 3])> = None;
    for i in 0..mesh.vertices.len() / 3 {
        let base = i * 3;
        let pos = [
            mesh.vertices[base],
            mesh.vertices[base + 1],
            mesh.vertices[base + 2],
        ];
        let pos_finite = pos.iter().all(|c| c.is_finite());
        let normal = mesh.normals.as_ref().and_then(|normals| {
            (base + 3 <= normals.len())
                .then(|| [normals[base], normals[base + 1], normals[base + 2]])
        });
        let normal_finite = normal.is_none_or(|nv| nv.iter().all(|c| c.is_finite()));
        if !pos_finite || !normal_finite {
            nan_verts += 1;
            if first_witness.is_none() {
                let coord = if !pos_finite { pos } else { normal.unwrap() };
                first_witness = Some((i as u32, coord));
            }
        }
    }
    let Some((index, coord)) = first_witness else {
        return Ok(());
    };
    Err(MeshContractViolation {
        invariant: MeshInvariant::Finite,
        counts: MeshViolationCounts {
            nan_verts,
            ..Default::default()
        },
        witness: MeshWitness::Vertex { index, coord },
    })
}

/// IndexValid, index half: `indices` holds whole triangles and every index
/// names an in-bounds vertex. Runs before the obligations that index
/// `vertices` or the weld remap, so an out-of-bounds index cannot panic
/// them. A dangling trailing group counts as one offender, not one per
/// leftover index, and its witness pads the missing slots with `u32::MAX`.
fn check_index_bounds(mesh: &Mesh) -> Result<(), MeshContractViolation> {
    let mut oob_indices = 0usize;
    let mut index_witness: Option<(usize, [u32; 3])> = None;
    for (tri, tri_indices) in triangles(mesh) {
        let oob_here = tri_indices
            .iter()
            .filter(|&&idx| mesh_vertex(&mesh.vertices, idx).is_none())
            .count();
        if oob_here > 0 {
            oob_indices += oob_here;
            index_witness.get_or_insert((tri, tri_indices));
        }
    }
    let tail = mesh.indices.chunks_exact(3).remainder();
    if !tail.is_empty() {
        oob_indices += 1;
        let mut padded = [u32::MAX; 3];
        padded[..tail.len()].copy_from_slice(tail);
        index_witness.get_or_insert((mesh.indices.len() / 3, padded));
    }
    let Some((tri, indices)) = index_witness else {
        return Ok(());
    };
    Err(MeshContractViolation {
        invariant: MeshInvariant::IndexValid,
        counts: MeshViolationCounts {
            oob_indices,
            ..Default::default()
        },
        witness: MeshWitness::Triangle { tri, indices },
    })
}

/// NonDegenerate: no triangle's twice-area is `<= tol * tol`. This also
/// catches a repeated raw index, or two distinct indices at coincident
/// positions: either collapses one edge to the zero vector, so no separate
/// index-repeat check is needed. Indices are in bounds because
/// [`check_index_bounds`] ran first.
fn check_non_degenerate(mesh: &Mesh, tol: f64) -> Result<(), MeshContractViolation> {
    let tol_area = tol * tol;
    let mut degenerate_tris = 0usize;
    let mut degenerate_witness: Option<(usize, [u32; 3])> = None;
    for (tri, tri_indices) in triangles(mesh) {
        let [a, b, c] = tri_indices.map(|idx| {
            mesh_vertex(&mesh.vertices, idx)
                .expect("index bounds already checked by the IndexValid obligation")
        });
        let twice_area = length(edge_cross(a, b, c)) as f64;
        if twice_area <= tol_area {
            degenerate_tris += 1;
            degenerate_witness.get_or_insert((tri, tri_indices));
        }
    }
    let Some((tri, indices)) = degenerate_witness else {
        return Ok(());
    };
    Err(MeshContractViolation {
        invariant: MeshInvariant::NonDegenerate,
        counts: MeshViolationCounts {
            degenerate_tris,
            ..Default::default()
        },
        witness: MeshWitness::Triangle { tri, indices },
    })
}

/// ConsistentWinding and Closed, on the position-welded quotient topology:
/// every directed edge must have its reverse exactly once. Welding first is
/// essential: OCCT's per-face tessellation (`occt_wrapper.cpp:5847`) emits
/// each corner once per incident face, so its raw index buffer is never
/// closed by design; only the welded quotient is.
///
/// One directed-edge occurrence map serves both obligations:
/// `reversed_edges` counts edges occurring more than once in the same
/// direction (a winding inconsistency), and `open_edges` counts edges whose
/// reverse never occurs (a boundary hole). A same-direction duplicate also
/// leaves its true reverse absent, so both counts populate together, but
/// ConsistentWinding is reported first (PRD §11.1) as the more specific
/// diagnosis. Totals are per-key sums and the witness is the first
/// offending edge in triangle-emission order, so neither depends on
/// hash-map iteration order.
///
/// Precondition: `welded.len() == mesh.vertices.len() / 3`, and every index
/// is in bounds ([`check_index_bounds`] ran first).
fn check_closed_and_consistently_wound(
    mesh: &Mesh,
    welded: &[u32],
) -> Result<(), MeshContractViolation> {
    let edges: Vec<(u32, u32)> = triangles(mesh)
        .flat_map(|(_, tri)| directed_edges(tri.map(|idx| welded[idx as usize])))
        .collect();
    let edge_count = count_directed_edges(&edges);
    let occurrences = |edge: (u32, u32)| edge_count.get(&edge).copied().unwrap_or(0);
    let counts = MeshViolationCounts {
        reversed_edges: edge_count.values().filter(|&&n| n >= 2).count(),
        open_edges: edge_count
            .keys()
            .filter(|&&(u, v)| occurrences((v, u)) == 0)
            .count(),
        ..Default::default()
    };
    let (invariant, witness) = if counts.reversed_edges > 0 {
        let doubled = edges.iter().find(|&&edge| occurrences(edge) >= 2);
        (MeshInvariant::ConsistentWinding, doubled)
    } else if counts.open_edges > 0 {
        let open = edges.iter().find(|&&(u, v)| occurrences((v, u)) == 0);
        (MeshInvariant::Closed, open)
    } else {
        return Ok(());
    };
    let &(u, v) = witness.expect("a nonzero edge total implies an offending edge");
    Err(MeshContractViolation {
        invariant,
        counts,
        witness: MeshWitness::Edge { u, v },
    })
}

/// Each complete triangle of `mesh.indices`, with its 0-based triangle
/// index; a dangling trailing group is not yielded.
fn triangles(mesh: &Mesh) -> impl Iterator<Item = (usize, [u32; 3])> + '_ {
    mesh.indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]])
        .enumerate()
}

/// The directed edges `a→b`, `b→c`, `c→a` of a triangle wound `[a, b, c]`.
fn directed_edges([a, b, c]: [u32; 3]) -> [(u32, u32); 3] {
    [(a, b), (b, c), (c, a)]
}

/// How many times each directed edge occurs in `edges`.
fn count_directed_edges(edges: &[(u32, u32)]) -> HashMap<(u32, u32), usize> {
    let mut edge_count = HashMap::new();
    for &edge in edges {
        *edge_count.entry(edge).or_insert(0) += 1;
    }
    edge_count
}

/// `(b-a) × (c-a)`: its direction is the triangle's right-hand normal and
/// its length is twice the triangle's area.
fn edge_cross(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ]
}

/// Euclidean length of `v`.
fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Compute the geometric facet normal for a triangle given its three XYZ
/// vertices as `[f32; 3]` arrays.  Returns the normalized cross product of
/// `(b-a) × (c-a)`.  Returns `[0.0, 0.0, 0.0]` for a degenerate (zero-area)
/// triangle.  The result is independent of `Mesh::normals` (per-vertex, optional)
/// and is the canonical value written into STL binary/ascii files.
pub(super) fn compute_facet_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let n = edge_cross(a, b, c);
    let len = length(n);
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
