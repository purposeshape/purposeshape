# One OCCT in the reify process

Introduced by #7440, which guarded a dual load of two OCCT builds; rewritten
by #8269 (B1), which removed it. The filename is kept because several readers
point here. This note holds the measured state, the guards that hold it, the
re-baseline from OCCT 7.8.1 to 7.9.3, and the history.

## What is loaded

- A reify binary (`reify`, `reify-gui`) maps exactly one OCCT: the deps tree's
  conda `occt-7.9.3` (`/opt/reify-deps/lib/libTK*.so.7.9.3`, SONAME
  `libTK*.so.7.9`). It NEEDs it directly, and libgmsh's own RUNPATH
  (`$ORIGIN/.:$ORIGIN/../lib`) reaches the same files, so the loader maps each
  toolkit once.
- The `occt` row of `crates/reify-build-utils/native-deps.toml` leads with
  `/opt/reify-deps/{include/opencascade,lib}`; `reify-kernel-occt/build.rs`
  links the exact SONAME file it finds there (`:libTK*.so.7.9.3`), so no other
  `-L` dir of the link can supply OCCT. The row's system and snap entries are
  fallbacks the preflight refuses unless they carry the accepted SONAME.
- The version is pinned in four places, held equal by
  `tests/infra/test_occt_deps_preflight.sh` section 7: `environment.yml`
  (`occt=7.9.3`), `environment.linux-64.lock` (the package
  `scripts/setup-dev.sh` installs), `OCCT_ACCEPTED_SONAMES=(7.9)` in
  `scripts/check-manifold-deps.sh`, and `PROCESS_OCCT` in
  `scripts/occt_closure.py`.
- Measured 2026-12-21 on the task-8269 branch: bare
  `env -u LD_LIBRARY_PATH ldd target/debug/reify` lists one libTKernel line,
  `libTKernel.so.7.9 => /opt/reify-deps/lib/libTKernel.so.7.9`;
  `reify_kernel_occt::OCCT_KERNEL_VERSION` is `7.9.3`.
- The deps prefix is a conda prefix that also ships system sonames
  (libstdc++, libgcc_s, the glib/cairo/dbus family). Each workspace bin's
  RUNPATH therefore reaches `/usr/lib/x86_64-linux-gnu` before it
  (`reify_build_utils::emit_system_lib_dir_for_bins`), and those sonames bind
  the system copies: `docs/notes/native-dep-loader-path.md`.

## The guards

1. **Runtime, at first OCCT use.** `reify-kernel-occt`'s `runtime_version`
   module compares the OCCT the C++ wrapper was compiled against
   (`OCC_VERSION_COMPLETE`, read by build.rs from `Standard_Version.hxx` and
   checked against the linked SONAME) with the OCCT its calls actually bind
   to. The binding is read from where the wrapper's `Standard::Allocate`
   resolves, located in `/proc/self/maps`; the version is taken from that
   mapped file's name. The comparison is at major.minor, the SONAME unit, so
   a patch upgrade passes. The check runs once per process, at whichever
   entry comes first. A mismatch, or a binding that names no version, panics
   at `OcctKernel::new`; on an `OcctKernelHandle` every request then refuses
   with text naming expected and found. `StepDocument::read`, which already
   returns a `Result`, instead fails with `StepReadError::OcctRuntime`,
   carrying the same structured error. The same check emits one DEBUG event
   (target `reify_kernel_occt::runtime_version`) listing every mapped OCCT
   toolkit by version and directory, visible only under a tracing subscriber
   (tests and the capture helpers in `reify-test-support`). Unchanged by
   #8269: it still catches a second OCCT that a future closure or an
   inherited `LD_LIBRARY_PATH` brings in ahead of the linked one.
2. **Closure, before compile and after build.** `scripts/occt_closure.py`
   walks a resolved NEEDED closure with bare `ldd` (loader variables removed)
   and reads its `libTKernel` copies. It owns the one exact pin,
   `PROCESS_OCCT`. `scripts/check-manifold-deps.sh`'s closure arm runs it on
   the resolved libgmsh before any compile: exactly one OCCT, at the pin.
   After the build, the `rpath_smoke` tests of `reify-cli` and `gui/src-tauri`
   (`*_maps_exactly_one_occt`) run its binary mode with `--linked` set to the
   linked SONAME: exactly one OCCT copy, exactly `PROCESS_OCCT`, linked at its
   major.minor. A regression to two copies, or a link off the pin, reds there.
   `occt_kernel_version_is_the_process_occt` holds the kernel stamp to the pin.

## Bumping `PROCESS_OCCT`

A conda refresh that changes the deps tree's OCCT reds the preflight's closure
arm (and its SONAME arm, if major.minor moves), naming the expected and found
versions. Either restore the deps env with `scripts/setup-dev.sh`, or accept
the new OCCT as ONE coordinated change: `environment.yml`'s `occt=`, a
re-exported `environment.linux-64.lock`, `PROCESS_OCCT`, and
`OCCT_ACCEPTED_SONAMES`. Before it, re-validate the kernel against the new
copy: the runtime check, the reify-kernel-occt suite (its STEP tests and the
history golden), the reify-eval topology/STEP suites, and both rpath_smoke
files; record every moved pin in a table like the one below. The closure
tests never restate the pin: they read it from the walker's `pinned`
subcommand.

## Re-baseline, OCCT 7.8.1 -> 7.9.3 (#8269)

Measured 2026-12-21 on the task-8269 branch, one `cargo nextest run -p <crate>`
per crate. Apart from the one moved row below, every test passed unchanged on
7.9.3: reify-kernel-occt 976, reify-eval 6838 (33 skipped), reify-cli 867,
reify-config 87, reify-kernel-conformance 18, reify-step-import 9. The 7.8
provenance comments on the held pins now say they were re-validated on 7.9.3
by #8269; no value changed.

| file::test | quantity | 7.8.1 | 7.9.3 | note |
|---|---|---|---|---|
| reify-kernel-occt `tests/harness_occt_kernel/history_transport_golden.rs`::history_transport_records_match_the_golden | `boolean_fuse` edge_modified / face_modified `result_subshape_index` | e.g. parent 0 edge 9 -> 5; parent 0 face 2 -> 1 | e.g. parent 0 edge 9 -> 11; parent 0 face 2 -> 5 | moved: 8 records per list and the (parent_index, parent_subshape_index) set unchanged; 7.9.3 enumerates the fused result in another TopExp order. Golden regenerated via `REIFY_UPDATE_GOLDEN=1` |
| reify-eval `harness_topology_selector/rounded_box_curated_fillet_e2e.rs` | `FILLETED_VOLUME_MM3`; filleted face count | 118218.498221; 18 | 118218.498221; 18 | held |
| reify-eval `harness_topology_selector/topology_attribute_primitives_direct.rs` | tube face count | 4 | 4 | held |
| reify-eval `harness_topology_selector/topology_attribute_primitives_e2e.rs` | tube topology total (`>=` bound) | 11 | passes | held |
| reify-eval `step_schema_e2e.rs`; reify-kernel-occt `handle_step_export.rs` | FILE_SCHEMA identifiers (AP203, AP214, AP242) | CONFIG_CONTROL_DESIGN, AUTOMOTIVE_DESIGN, AP242… | same | held |
| reify-kernel-occt `tests/harness_step_export/step_plane_angle_guard_integration.rs` (#6184) | SI radian plane-angle unit in every context | pass | pass | held |
| reify-eval `representation_within_assertion.rs` (`OCCT_SOURCE_FINE`, BT7); reify-cli `cli_determinacy_gate` and the fixtures citing it | sampled facet deviation, 1 m sphere at `#precision(0.3mm)` | 6.202e-4 m | 6.2016e-4 m | held; re-measured 2026-12-24 with the constant's own recipe (`reify check --verbose`). The grid's 0.48 mm (9.988e-4 -> 9.9878e-4) and 0.50 mm tooth (3.807e-4 -> 3.8066e-4) read the same, so BRepMesh's staircase carried over |
| reify-eval `harness_sweep/idler_seat_e2e.rs` | idler seat expectations | pass | pass | held |
| reify-kernel-occt `cpp/boolean_ops.cpp` | disjoint `fuse_all` timings (comment, release build) | measured | not re-timed | dated as 7.8 history; no test pins them |

## STEP on 7.9.3

- A real export (`reify build examples/bracket.ri -o bracket.step`) carries
  `FILE_NAME(…,'Open CASCADE STEP processor 7.9','Open CASCADE 7.9',…)`.
- The wrapper's `Interface_Static` parameters (`write.step.schema`,
  `step.angleunit.mode`, `xstep.cascade.unit`) and its unit-context walk
  still drive 7.9.3's `DESTEP_Parameters`-based writer with no code change:
  every reify-kernel-occt STEP test passed. A future OCCT (8.0) may stop
  honouring the statics; that is B2's concern.
- The `StepRepr_RepresentationContext` descendants and the two
  `…GlobalUnitAssignedContext` composites `step_io.cpp` enumerates are the
  same in the 7.9.3 headers.
- Committed STEP fixtures that carry the 7.8 header are read inputs and were
  left as they are.

## printer.ri and the tbb pin

- `tests/infra/test_printer_v01_check_clean.sh`, #7383's gate probe for
  `reify check prj/printer_v01/printer.ri`, run against the 7.9.3 debug
  binary (`REIFY_BIN=target/debug/reify`): 2 passed, 0 failed. #7383's fix in
  reify's own code holds on 7.9.3.
- No `/opt/reify-deps/lib/libTK*.so.7.9.3` NEEDs libtbb (0 of 51; system
  7.8.1's libTKernel did). In reify's bare closure only libopenvdb NEEDs
  `libtbb.so.12`, and its own RUNPATH (`$ORIGIN/`) binds the deps 12.18, so a
  bare launch would bind the right copy even without the pin. The pin stays
  load-bearing for an inherited `LD_LIBRARY_PATH`, which outranks every
  RUNPATH: with `LD_LIBRARY_PATH=/usr/lib/x86_64-linux-gnu`, `ldd reify` binds
  the system `libtbb.so.12` (12.11); with `/opt/reify-deps/tbb-pin` prepended,
  as the GUI launchers do, it binds the pin. So the pin is kept.

## History: the 7.8/7.9 split (#7440 to #8269)

Until #8269, reify NEEDed system OCCT 7.8.1 (the FreeCAD PPA's `libTK*.so.7.8`
in `/usr/lib/x86_64-linux-gnu`, which `setup-dev.sh` installed), while libgmsh
pulled the deps tree's 7.9.3, so most of the OCCT module graph was mapped
twice. Neither copy used symbol versioning; 7.8 was loaded first and won every
symbol both defined, including those gmsh's 7.9 code called. #7440 added the
two guards above in their interim form: the walker's pin was
`INTERIM_GMSH_OCCT`, and a binary's closure had to be exactly
{linked, pin} at major.minor. #8269 moved reify onto the deps tree's OCCT,
flipped the binary rule to exactly one OCCT, and renamed the pin
`PROCESS_OCCT`.

## Later

- A gmsh worker binary that links no OCCT of its own (the meshing-service
  direction) would make the rule one OCCT per process rather than per
  workspace binary.
- B2: OCCT 8.0.x, a `PROCESS_OCCT` bump as above.
