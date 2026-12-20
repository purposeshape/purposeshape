//! The crate-wide gmsh option-table discipline: one scope for every writer.
//!
//! # The invariant
//!
//! Gmsh's option table is **process-global** and `gmshClear()` clears MODELS,
//! not OPTIONS. Any option written by one entry point therefore survives for
//! the life of the process and is inherited by every later call that does not
//! write it. So:
//!
//! > **Every option this crate writes rests at its resting value outside an
//! > [`OptionScope`].**
//!
//! The resting values are two tables: [`GMSH_SIZE_OPTION_DEFAULTS`], the
//! size-deciding options, and [`SEQUENCE_OPTION_RESTING_VALUES`], the other
//! options a writer sets before generating (thread count, 3D algorithm,
//! element order, recombination, terminal echo). A long-lived meshing worker
//! serves many requests in one process, so a P2 request's `Mesh.ElementOrder`
//! or one call's thread count would otherwise reach every later request
//! (#7389).
//!
//! [`OptionScope`] enforces that from both ends. [`OptionScope::entered`]
//! writes every entry of both tables on the way IN, and `drop` writes them
//! again on the way OUT — on every exit path, early `?`-returns included. An
//! entry point layers its own deviations on top of the resting values the
//! scope established, and they die with the scope.
//!
//! Taking both halves in one type is what makes the invariant total, and
//! either half alone is why this defect survived two earlier attempts at it.
//! Inbound-at-defaults means no entry point's output depends on call order
//! even if some future writer forgets to restore. Outbound-at-defaults means
//! no entry point poisons a later one even if that one forgets to set. A hole
//! in either direction is silent rather than loud: the victim still produces a
//! mesh, just not the one it asked for.
//!
//! A `Drop` guard specifically — rather than restores at the end of each
//! function — is forced by the many `?` early-return paths in
//! [`crate::refine_volume::refine_volume_with_size_field`] and
//! [`crate::kernel_real::GmshKernel::mesh_to_volume`], each of which would
//! otherwise need its own restore before every `?`.
//!
//! # Why DEFAULTS rather than "as found"
//!
//! Entering at the resting values makes "as found" always the resting values
//! (the initialiser leaves the table there too, `General.Terminal` included,
//! so this holds for a process's first call as well), so neither half
//! ever needs to read the table to know what to WRITE. The getter
//! [`crate::ffi::option_get_number`] (task #6968) is used only to check that a
//! write landed — see [`OptionScope::entered`]'s "Why each write is read
//! back" — and, in `tests/`, so the per-entry-point guards can OBSERVE the
//! invariant directly instead of inferring it from mesh density.
//!
//! Defaults are the right target on their own merits anyway: they are what a
//! caller that writes no size option of its own expects to get.
//!
//! # The victim is real, not hypothetical
//!
//! [`crate::mesh_profile_2d::mesh_plane_2d`] puts its clamp writes behind
//! `if let Some(s) = mesh_size && s > 0.0`, and `geo_add_point` passes
//! meshSize `0.0` — "no prescribed size here" — so with
//! `Mesh.MeshSizeFromPoints` on and no point sizes, the process-global table
//! alone decides element size. Measured on the unit-square probe in
//! `tests/common/clamp_probe.rs`: 162 triangles with
//! `Mesh.MeshSizeExtendFromBoundary` at its default of `1`, and 48 with the
//! `0` that `refine_volume_with_size_field` used to leak — a 3.4x error in an
//! unrelated 2D mesh, decided by nothing but which entry point ran first.
//! `reify_solver_elastic::mesher` reaches that path for real, passing
//! `mesh_size: None` whenever `auto_mesh_size_from_boundary` returns `0.0`.
//!
//! # Consumers
//!
//! Every entry point in this crate that writes an option, each with its own
//! guard:
//!
//! * [`crate::refine_volume::refine_volume_with_size_field`] — guarded by
//!   `tests/refine_volume_tests.rs::refine_volume_leaves_every_size_option_at_gmsh_defaults`.
//! * [`crate::kernel_real::GmshKernel::mesh_to_volume`] — guarded by
//!   `tests/mesh_to_volume_tests.rs::mesh_to_volume_leaves_every_size_option_at_gmsh_defaults`,
//!   with the poisoned-table form of the same read in
//!   `tests/mesh_size_option_hermeticity.rs::mesh_to_volume_enters_and_leaves_gmshs_size_defaults_whatever_the_table_held`
//!   (this producer never writes the size-SOURCE trio, so only a poisoned
//!   table makes those three rows bite).
//! * [`crate::mesh_profile_2d::mesh_plane_2d`] — guarded by
//!   `tests/mesh_plane_2d_tests.rs::mesh_plane_2d_leaves_every_size_option_at_gmsh_defaults`.
//! * `mesh_boundary::mesh_surface_to_volume_with_attribution`, via its
//!   `run_meshing_with_entity_queries` helper — guarded by
//!   `tests/mesh_surface_to_volume_attributed.rs::mesh_surface_to_volume_with_attribution_leaves_every_size_option_at_gmsh_defaults`.
//!   Named rather than linked because `mesh_boundary` is
//!   `#[cfg(feature = "mesh-morph")]`, so an intra-doc link to it is
//!   unresolvable in a default-feature `cargo doc`.
//! * [`crate::run_mesh::run_mesh_topological`] — guarded by
//!   `tests/run_mesh_topological.rs::every_option_written_is_restored_on_every_exit`,
//!   which reads both tables after each exit of the sequence, failures
//!   included.
//!
//! [`OptionScope::entered`]'s own failure path — the `Result` the writers
//! above only ever see as `Ok` — is pinned separately by
//! `tests/option_scope_uninitialized.rs`, which is its own binary because
//! it needs a process where `init::ensure_initialized` has never run.
//!
//! One guard per writer, each reading the table through
//! [`crate::ffi::option_get_number`] (the size guards via one shared loop,
//! `tests/common/clamp_probe.rs`), so none can rot into a comment. Both
//! call-order directions are pinned together, in one process, by
//! `tests/mesh_size_option_hermeticity.rs`, whose
//! `every_entry_point_measures_the_same_whatever_ran_before_it` runs every
//! ordered pair of the writers it names (the attributed producer's entry
//! there is `#[cfg(feature = "mesh-morph")]`; the crate's self
//! dev-dependency enables that feature for every `tests/` binary, so the gate
//! always sees that entry).
//!
//! # Adding a writer
//!
//! A new entry point that writes an option must arm a scope, and any
//! process-global option it writes must join one of the two tables with its
//! resting value MEASURED, not assumed: a size-deciding one joins
//! [`GMSH_SIZE_OPTION_DEFAULTS`] (including one that constant's "Membership"
//! note lists as excluded, since what excludes it is precisely that nothing
//! here writes it), any other joins [`SEQUENCE_OPTION_RESTING_VALUES`]. The
//! size guards above iterate the size table and `tests/option_scope_resting_values.rs`
//! reads both, so a new entry is asserted on the day it lands — but nothing
//! forces a new WRITER to arm a scope, which is why each one carries its own
//! guard.
//!
//! Per-entity mesh settings such as `ffi::mesh_set_recombine` are model state,
//! not options: `gmshClear()` removes them with the model, so no scope tracks
//! them.

use reify_ir::GeometryError;

/// Gmsh's documented default for `Mesh.MeshSizeMin` — no floor.
///
/// `pub` (like [`crate::init::GMSH_LOCK`], and for the same reason) so this
/// crate's `tests/` binaries — separate compilation units — can restore the
/// process-global clamp to gmsh's defaults without re-declaring the literal.
/// A test-local copy could drift silently away from the value this module
/// actually writes, which would quietly weaken the "from gmsh's defaults"
/// leg of the clamp guards' assertions rather than fail it.
pub const GMSH_MESH_SIZE_MIN_DEFAULT: f64 = 0.0;

/// Gmsh's documented default for `Mesh.MeshSizeMax` — effectively no cap.
///
/// `pub` for the same reason as [`GMSH_MESH_SIZE_MIN_DEFAULT`].
pub const GMSH_MESH_SIZE_MAX_DEFAULT: f64 = 1.0e22;

/// Every size-deciding process-global gmsh option *this crate writes*, paired
/// with gmsh's default for it.
///
/// The single source of truth for both halves of the discipline: what
/// [`OptionScope::entered`] establishes inbound and what `drop` restores
/// outbound, and what each entry point's guard in `tests/` asserts. A future
/// author adding a sixth such option needs to find exactly this list.
///
/// The two CLAMP options say how sizes are bounded; the three SOURCE options
/// say where they come from. Both decide element size, so both belong here —
/// the distinction matters only when reading a density-based probe, which can
/// observe the clamp but not the sources (their effect vanishes whenever
/// `MeshSizeMin == MeshSizeMax`).
///
/// # Membership: what this crate writes
///
/// Gmsh has size-deciding globals beyond these five, and they are out
/// deliberately rather than by oversight: `Mesh.MeshSizeFactor` (measured
/// default `1`), which scales every size the options here produce, and
/// `Mesh.MeshSizeFromParametricPoints` (measured default `0`). No entry point
/// in this crate writes either, so no call's output can depend on call order
/// through one — and entering at a default this crate never chose would
/// override an embedder's deliberate global scaling rather than close a leak
/// of ours. A writer added here changes that, which is why the rule is stated
/// rather than left to be inferred from the list.
///
/// Every default MEASURED against the shipped library rather than assumed:
/// `/opt/reify-deps/bin/gmsh` 4.15.2 `-0` on a `.geo` of
/// `Printf("%g", Mesh.MeshSizeMin)` and friends prints `0`, `1e+22`, `1`, `0`,
/// `1`. Note the last one in particular:
/// `refine_volume_with_size_field` WRITES `Mesh.MeshSizeExtendFromBoundary =
/// 0` as its own deliberate deviation, but gmsh's DEFAULT is `1` — restoring
/// `0` here would entrench the very leak this seam closes, and was the entire
/// measured content of it (task #6968). Since task #7447 it writes
/// `Mesh.MeshSizeFromPoints = 0` against a default of `1` as well, so its
/// background size field is the only size source.
pub const GMSH_SIZE_OPTION_DEFAULTS: [(&str, f64); 5] = [
    ("Mesh.MeshSizeMin", GMSH_MESH_SIZE_MIN_DEFAULT),
    ("Mesh.MeshSizeMax", GMSH_MESH_SIZE_MAX_DEFAULT),
    ("Mesh.MeshSizeFromPoints", 1.0),
    ("Mesh.MeshSizeFromCurvature", 0.0),
    ("Mesh.MeshSizeExtendFromBoundary", 1.0),
];

/// Every process-global option a writer in this crate sets before generating,
/// other than the size options, paired with its resting value.
///
/// # Membership: what this crate writes
///
/// An option joins when a writer in this crate first writes it, and only
/// then: entering at a value this crate never chose would override an
/// embedder's deliberate setting rather than close a leak of ours. Which
/// writer sets which option is read from the writers' own code; it is not
/// copied here, where it would drift.
///
/// # Resting values
///
/// Each is gmsh's default, MEASURED against the shipped library rather than
/// assumed: `/opt/reify-deps/bin/gmsh` 4.15.2 `-0` on a `.geo` of
/// `Printf("%g", General.NumThreads)` and friends prints `1`, `1`, `1`, `1`,
/// and libgmsh reads the same right after `gmshInitialize`
/// (`tests/option_scope_resting_values.rs`) — except `General.Terminal`, whose
/// gmsh default is `1`. It rests at `0`, the crate's own value, which
/// [`crate::init::try_ensure_initialized`] writes right after
/// `gmshInitialize`: every writer silences gmsh, and resting it at `1` would
/// make the next caller's `ffi::clear()` print to stdout.
pub const SEQUENCE_OPTION_RESTING_VALUES: [(&str, f64); 5] = [
    ("General.NumThreads", 1.0),
    ("Mesh.Algorithm3D", 1.0),
    ("Mesh.ElementOrder", 1.0),
    ("Mesh.RecombinationAlgorithm", 1.0),
    ("General.Terminal", 0.0),
];

/// The scope's whole table: the size options first, then the sequence
/// options. The order is load-bearing for [`OptionScope::entered`]'s failure
/// on an uninitialised library, which trips on `Mesh.MeshSizeMax`, the first
/// entry whose resting value differs from the getter's `0.0` seed.
fn scoped_options() -> impl Iterator<Item = (&'static str, f64)> {
    GMSH_SIZE_OPTION_DEFAULTS
        .into_iter()
        .chain(SEQUENCE_OPTION_RESTING_VALUES)
}

/// RAII scope over gmsh's process-global option table: enters at every
/// scoped option's resting value and leaves at it, covering the
/// early-`?`-return paths as well as success.
///
/// Arm one immediately after `init::ensure_initialized()`, then write the
/// entry point's own deviations on top. Both directions matter and neither is
/// redundant — see this module's doc for why either half alone leaves a silent
/// hole.
///
/// # Why it borrows the lock guard
///
/// The FFI writes in [`Self::entered`] and in `drop` mutate gmsh's
/// process-global option table and must therefore happen while
/// `init::GMSH_LOCK` is held. The `PhantomData<&'g MutexGuard<'g, ()>>` makes
/// that structural rather than a comment a refactor can quietly violate:
/// [`Self::entered`] can only be called with a live guard in hand, so the
/// binding cannot be hoisted above the `let _guard = …` line, and because this
/// type has a `Drop` impl (no `#[may_dangle]`) dropck requires the borrow to
/// still be live when it drops — which forces the restore to land *before* the
/// lock is released.
///
/// # Why `pub`
///
/// `pub` rather than `pub(crate)` because several PUBLIC doc surfaces name
/// this type as the mechanism enforcing their stated contract — this module's
/// own doc, `refine_volume`'s module doc, `mesh_plane_2d`'s and
/// `GmshKernel::mesh_to_volume`'s. A `pub(crate)` target makes each of those
/// an unresolvable `rustdoc::private_intra_doc_links` link that renders as
/// dead text, so the reader of `mesh_to_volume`'s docs is pointed at a type
/// they cannot navigate to. Exporting it costs nothing in encapsulation:
/// [`Self::entered`] needs a live `&MutexGuard` borrowed from
/// [`crate::init::GMSH_LOCK`] (itself `pub` for the same order of reason), so
/// the only way to construct one is to already hold the lock this crate
/// serialises every gmsh call on.
pub struct OptionScope<'g>(std::marker::PhantomData<&'g std::sync::MutexGuard<'g, ()>>);

impl<'g> OptionScope<'g> {
    /// Enter the scope: write every entry of [`GMSH_SIZE_OPTION_DEFAULTS`] and
    /// then of [`SEQUENCE_OPTION_RESTING_VALUES`], so the caller starts from a
    /// known table rather than from whatever a sibling entry point last left
    /// behind.
    ///
    /// Takes the live `GMSH_LOCK` guard by reference purely for its lifetime —
    /// the guard itself is never touched.
    ///
    /// Fallible, unlike `drop`'s best-effort restore, and deliberately so:
    /// failing to establish a known table means the caller's output is a
    /// function of call order, which is exactly the defect this type exists to
    /// remove. That must be reported, not swallowed.
    ///
    /// # Why each write is read back
    ///
    /// Because a WRITE alone does not report failure. MEASURED against the
    /// shipped `libgmsh.so` 4.15.2: `gmshOptionSetNumber` called before
    /// `gmshInitialize` logs `Error : Gmsh has not been initialized` to stderr,
    /// changes nothing, and returns `ierr = 0`. A set-only `entered` therefore
    /// returns `Ok` having established nothing — the silent hole its own
    /// `Result` claims to close. And since every name in
    /// [`GMSH_SIZE_OPTION_DEFAULTS`] is a compile-time constant today's gmsh
    /// accepts, that `Result` would be unreachable on a live library and
    /// vacuous on a dead one: a type whose whole claim is that its numbers are
    /// measured cannot carry a failure path nothing can take.
    ///
    /// Verifying through [`crate::ffi::option_get_number`] catches both
    /// failures that can actually happen. An UNINITIALISED library: pre-init
    /// `gmshOptionGetNumber` leaves the out-param untouched and also returns
    /// `ierr = 0`, so the wrapper reads its own `0.0` seed and every resting
    /// value but `Mesh.MeshSizeMin`'s own `0.0` mismatches. A RENAMED OR REMOVED
    /// option after a gmsh version bump: `ierr = 1`, so the getter itself
    /// returns `Err`. The cost is ten option-table lookups against a mesh
    /// generation measured in milliseconds.
    ///
    /// A partial write before the failure needs no unwinding — `Self` is not
    /// yet constructed, so the caller propagates the error and the NEXT scope
    /// re-establishes the resting values on entry.
    pub fn entered(_guard: &'g std::sync::MutexGuard<'g, ()>) -> Result<Self, GeometryError> {
        for (option, default) in scoped_options() {
            crate::ffi::option_set_number(option, default)?;
            let observed = crate::ffi::option_get_number(option)?;
            if observed != default {
                return Err(GeometryError::OperationFailed(format!(
                    "OptionScope::entered: gmsh reported success writing {option} = \
                     {default} but the table reads {observed}. The option table is \
                     not at its resting values, so this call's output would be a function of \
                     what ran before it rather than of its own arguments. The usual cause \
                     is gmsh not being initialized — init::ensure_initialized() must run \
                     before a scope is entered"
                )));
            }
        }
        Ok(Self(std::marker::PhantomData))
    }
}

impl Drop for OptionScope<'_> {
    fn drop(&mut self) {
        // Best-effort, like the trailing `ffi::clear()`: a failure here cannot
        // be reported from `drop` and must not mask the real result.
        for (option, default) in scoped_options() {
            let _ = crate::ffi::option_set_number(option, default);
        }
    }
}
