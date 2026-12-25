# One OCCT in the reify process

Introduced by #7440, which guarded a dual load of two OCCT builds; rewritten
by #8269 (B1), which removed it. The filename is kept because several readers
point here. This note holds the measured state, the guards that hold it, the
re-baselines from OCCT 7.8.1 to 7.9.3 (#8269) and from 7.9.3 to 8.0.2
(#12857), the host cut-over runbook, and the history.

## What is loaded

- A reify binary (`reify`, `reify-gui`) maps exactly one OCCT: the deps tree's
  conda `occt-8.0.2` (`/opt/reify-deps/lib/libTK*.so.8.0.2`, SONAME
  `libTK*.so.8.0`), since #12857. It NEEDs it directly, and libgmsh's own
  RUNPATH (`$ORIGIN/.:$ORIGIN/../lib`) reaches the same files, so the loader
  maps each toolkit once. libgmsh is conda's build against the same OCCT
  (`gmsh 4.15.2 hc0d6055_13`, which depends on `occt >=8.0.2,<8.0.3`).
- The `occt` row of `crates/reify-build-utils/native-deps.toml` leads with
  `/opt/reify-deps/{include/opencascade,lib}`; `reify-kernel-occt/build.rs`
  links the exact SONAME file it finds there (`:libTK*.so.8.0.2`), so no other
  `-L` dir of the link can supply OCCT. The row's system and snap entries are
  fallbacks the preflight refuses unless they carry the accepted SONAME.
- The version is pinned in four places, held equal by
  `tests/infra/test_occt_deps_preflight.sh` section 7: `environment.yml`
  (`occt=8.0.2`), `environment.linux-64.lock` (the package
  `scripts/setup-dev.sh` installs), `OCCT_ACCEPTED_SONAMES=(8.0)` in
  `scripts/check-manifold-deps.sh`, and `PROCESS_OCCT` in
  `scripts/occt_closure.py`.
- Measured 2026-12-24 on the task-12857 branch, against the scratch 8.0.2
  prefix: bare `env -u LD_LIBRARY_PATH ldd target/debug/reify` lists one
  libTKernel line (`libTKernel.so.8.0`, from that prefix), and
  `reify_kernel_occt::OCCT_KERNEL_VERSION` is `8.0.2`. #8269's measurement on
  7.9.3 (2026-12-21) read `libTKernel.so.7.9 =>
  /opt/reify-deps/lib/libTKernel.so.7.9` and `7.9.3`.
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

### Cutting the hosts over

`/opt/reify-deps` is one host-global prefix: every lane and the merge gate on
a verify host build against it. A deps move therefore lands as one
maintenance window per verify host, run by a human. The verify hosts are the
workstation (the local runner) and every host in dark-factory's private
verify-runner roster (dark-factory `SETUP.md` §12). Read the roster before
the window: once the move lands, a host left on the old tree reds every
preflight it runs. #12857 cut
over three: the laptop, verify-trial and the workstation (esc-12857-3). No
agent writes `/opt/reify-deps`. Until the moving task lands, its own
acceptance runs against a scratch prefix created from the new lock and
reached through the native-deps overrides (`OCCT_*`, `GMSH_*` and
`OPENVDB_*` `_INCLUDE_DIR`/`_LIB_DIR`, plus `REIFY_NATIVE_LD_DEPS_DIR` for the
cargo runner). #12857 did that with `/tmp/t12857/deps-802`.

1. Hold the merge queue and pause dispatch. Once a host is cut over, every
   lane whose branch still pins the old OCCT reds the preflight's SONAME and
   closure arms. That lasts until the branch rebases onto the landed move.

   Neither hold stops the offline lane. It builds main against
   `/opt/reify-deps` from its own `_offline-deep` worktree, starts a pass at
   every advance of main (a direct commit included) and re-observes a held red
   after `git.offline_lane_recheck_secs`. To stop its numeric leg, set
   `git.offline_lane_legacy_numeric_enabled` to `false`. The key is absent from
   `dark-factory-orchestrator.yaml` and defaults to `true`, so add the line
   `offline_lane_legacy_numeric_enabled: false` under the `git:` mapping, beside
   `offline_lane_infra_enabled`, then run `mcp__escalation__reload_config`.
   The key is green tier: read the returned `applied`, not just `reloaded`.
   Commit the edit before the reload, as CLAUDE.md "Deploying the
   orchestrator" says, and reload promptly after committing. That commit is
   itself an advance of main, and the numeric leg is still enabled until the
   reload applies, so the lane may start a pass at the new head. Read the
   records only after the reload returns, so the wait below covers that pass
   too. The reload stops no pass that is already running, so
   before moving the tree wait until the newest
   `data/orchestrator/offline-lane/legacy_numeric/<pass>/record.json` under
   project_root carries a non-null `effect`. Every pass writes that field
   when it ends, green or red; `outcome` stays null on a green pass, so do
   not wait on it. A pass cut off by an orchestrator stop writes neither
   field. If `effect` stays null, check that nothing still runs from reify's
   `_offline-deep` worktree, for example `pgrep -af '[_]offline-deep/scripts/'`
   lists nothing, before moving the tree.

   Evidence: in the #12857 window one pass built while the prefix was being
   re-created (`openvdb` not found, then `-l:libTKernel.so.7.9.3` unresolved
   at link). The next pass ran a 7.9-pinned head against the 8.0.2 tree and
   the preflight refused it. The lane filed both as one red naming no test
   (#12902). The infra leg (`legacy_infra`) stayed green through the same
   window and needs no pause.
2. Per host, from a checkout of the task branch:

   ```sh
   sudo mv /opt/reify-deps /opt/reify-deps.occt-<old>
   sudo mkdir /opt/reify-deps && sudo chown "$USER:$USER" /opt/reify-deps
   micromamba create -y -p /opt/reify-deps --file environment.linux-64.lock
   cp -a /opt/reify-deps.occt-<old>/manifold /opt/reify-deps/
   scripts/build-manifold-deps.sh
   scripts/check-manifold-deps.sh
   ```

   manifold is OCCT-free and its VERSION stamp is unchanged, so the copy
   makes `build-manifold-deps.sh` a no-op build that only re-creates
   `tbb-pin`. `check-manifold-deps.sh` must exit 0, naming the new OCCT.
3. Alternatively, `scripts/setup-dev.sh` does step 2's move-aside itself when
   its detection misses on an existing env, then runs `build-manifold-deps.sh`
   (run `check-manifold-deps.sh` after it by hand). The detection reads the
   gmsh, openvdb and occt versions from the lock (`scripts/occt_closure.py
   lock-version`). The script moves the old prefix aside to
   `/opt/reify-deps.occt-<old>` (with a UTC timestamp suffix if that name is
   taken), creates into a fresh, empty, user-owned `/opt/reify-deps` and copies
   `manifold/` back. If the new env still misses the detection, it exits 1 on
   that first run, rather than moving the env aside again on every later run.
   It never creates over an existing prefix. Measured by #12857 with
   micromamba 2.6.0: `micromamba create -y -p <existing prefix> --file
   <lock>` removes the existing prefix whole, with no prompt or warning, and
   `manifold/` and `tbb-pin/` go with it. That was measured on a scratch
   prefix whose parent directory was writable. Under `/opt`, whose parent is
   root-owned, re-creating the removed prefix is unmeasured.
4. Resume the task: VERIFY, REVIEW, MERGE.
5. After landing, the warm-lane base rebuilds the OCCT crates once in each
   lane (build.rs reruns on the `Standard_Version.hxx` change). That lasts
   until `refresh-warm-base.sh` advances the base from the `_merge-verify`
   lane.
6. Unpause dispatch and release the queue. Set
   `git.offline_lane_legacy_numeric_enabled` back to `true`, or delete the line
   step 1 added (the key then returns to its default, `true`), and run
   `mcp__escalation__reload_config` again, reading `applied`.
7. Rollback: swap the two directories back
   (`sudo mv /opt/reify-deps /opt/reify-deps.occt-<new>` and
   `sudo mv /opt/reify-deps.occt-<old> /opt/reify-deps`), then revert the
   move on main. Running processes keep the mappings they already have.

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

## Re-baseline, OCCT 7.9.3 -> 8.0.2 (#12857)

Measured 2026-12-24 on the task-12857 branch, before either host was cut
over. The 8.0.2 runs built and ran against a scratch prefix created from the
committed `environment.linux-64.lock`: occt 8.0.2 `all_h8c344e9_201`, gmsh
4.15.2 `hc0d6055_13`, openvdb 13.0.0 `py314hc42ffe5_4` and tbb 2023.2.0. The
native-deps overrides reach it: `OCCT_*`, `GMSH_*` and `OPENVDB_*`
`_INCLUDE_DIR`/`_LIB_DIR`, plus `REIFY_NATIVE_LD_DEPS_DIR` for the cargo
runner. Each crate group was one `cargo nextest run --no-fail-fast`, counted
with `scripts/cargo-test-tally.py`. No test was edited, re-baselined or
skipped to pass. A crate's skips are its own `#[ignore]` tests, the same set
as on 7.9.3.

| crate | passed | skipped | failed |
|---|---|---|---|
| reify-kernel-occt | 976 | 0 | 0 |
| reify-kernel-gmsh | 241 | 0 | 0 |
| reify-solver-elastic | 1257 | 18 | 0 |
| reify-eval | 6918 | 33 | 0 |
| reify-cli | 917 | 0 | 0 |
| reify-config | 87 | 0 | 0 |
| reify-kernel-conformance | 18 | 0 | 0 |
| reify-step-import | 9 | 0 | 0 |
| reify-gui `rpath_smoke` (`--features gui`) | 8 | 0 | 0 |

The infra checks also passed under the scratch prefix:
`scripts/check-manifold-deps.sh` (its `[ok]` lines name OCCT 8.0.2 and the
closure pin 8.0.2), `tests/infra/test_occt_deps_preflight.sh` (116/116),
`tests/infra/test_occt_closure_guard.sh` (3/3) and
`tests/infra/test_printer_v01_check_clean.sh` against the 8.0.2 debug binary
(2/2).

Every failure falls in one of four classes. (i) A port defect is fixed in
`crates/reify-kernel-occt/cpp/`. (ii) A scratch-path artefact is a test that
reads host paths the scratch prefix cannot stand in for; it is re-checked on
the host after the cut-over. (iii) A pre-existing or flaky failure also fails
on the base. (iv) A real 8.x behaviour change is escalated, never
re-baselined.

- (i) Three port defects, all compile errors fixed before the sweep:
  - five `NCollection_IndexedMap::FindKey(uint32)` calls had become
    ambiguous, and now cast to `int` (1-based, unchanged);
  - `standard_failure_detail` reads `ExceptionType()` and `what()`, because
    `Standard_Failure` is a `std::exception` with no `DynamicType()`;
  - 8.0.2 no longer ships `TopTools_ListIteratorOfListOfShape.hxx`, so its
    include was dropped. The deprecated typedef now lives in
    `TopTools_ListOfShape.hxx`.
  The fault-envelope tests still read `Standard_ConstructionError (no
  message)`.
- (ii) None failed. These tests passed only against the host deps tree,
  because a workspace bin's RUNPATH names `/opt/reify-deps/tbb-pin` whatever
  prefix it was built against. Both rpath_smoke files'
  `*_ldd_resolves_libtbb_to_deps_lib`,
  `*_has_direct_needed_libtbb_and_pin_first_in_runpath`,
  `*_collateral_libs_do_not_shift_to_tbb_pin` and
  `*_binds_system_sonames_outside_the_deps_prefix`, and reify-cli's
  `reify_binary_binds_every_symbol_eagerly_against_pinned_tbb`. They are
  re-run on each host after its cut-over.
- (iii) None. (iv) None.

| file::test | quantity | 7.9.3 | 8.0.2 | note |
|---|---|---|---|---|
| reify-kernel-occt `history_transport_golden.rs`::history_transport_records_match_the_golden | `boolean_fuse` history records | #8269's golden | passes | held: the golden was not regenerated |
| reify-eval `rounded_box_curated_fillet_e2e.rs` | `FILLETED_VOLUME_MM3`; filleted face count | 118218.498221; 18 | passes | held |
| reify-eval `topology_attribute_primitives_direct.rs` / `_e2e.rs` | tube face count; tube topology total | 4; 11 | passes | held |
| reify-eval `step_schema_e2e.rs`; reify-kernel-occt `handle_step_export.rs` | FILE_SCHEMA identifiers (AP203, AP214, AP242) | CONFIG_CONTROL_DESIGN, AUTOMOTIVE_DESIGN, AP242… | passes | held |
| reify-kernel-occt `step_plane_angle_guard_integration.rs` (#6184) | SI radian plane-angle unit in every context | pass | pass | held |
| reify-eval `representation_within_assertion.rs` (`OCCT_SOURCE_FINE`, BT7) | sampled facet deviation, 1 m sphere at `#precision(0.3mm)` | 6.201581760532955e-4 m | 6.201581760532955e-4 m | held, bit-identical; re-measured with the constant's own recipe (`reify check --verbose`, bound tightened to 0.01 mm) on both builds. 0.48 mm reads 9.987838168663075e-4 and the 0.50 mm tooth 3.806558409419758e-4 on both |
| reify-eval `harness_sweep/idler_seat_e2e.rs` | idler seat expectations (5 tests) | pass | pass | held |

Symbol versions, for the laptop (Ubuntu 24.04.5: libstdc++6 14.x, which
provides GLIBCXX_3.4.33, and glibc 2.39). `objdump -T`, undefined
references:

- `libTK*.so.8.0.2`: at most GLIBCXX_3.4.30, CXXABI_1.3.15 and GLIBC_2.14;
- `libgmsh.so.4.15.2`: the same;
- `libopenvdb.so.13.0.0`: GLIBCXX_3.4.29;
- `libtbb.so.12.20`: GLIBCXX_3.4.21.

The whole 8.0.2 deps `lib/` needs at most GLIBCXX_3.4.32, CXXABI_1.3.15 and
GLIBC_2.17. None of this is above what the laptop provides.

GUI launch smoke, on this host's display (`DISPLAY=:0`). The 8.0.2-built
debug `reify-gui` was launched bare, with `LD_LIBRARY_PATH` set only to a
tbb-only pin into the scratch prefix, against its own vite and
`REIFY_DEBUG=1`. With no file it reached the Start view: `store_state` read
`document.loaded=false` and `error=null`, with the Recent list populated.
With `examples/bracket.ri` it loaded the document with no error, evaluation
went idle, the `design-main` viewport held one mesh
(`Bracket#realization[0]`), and the constraints were satisfied. Both
processes mapped exactly one libTKernel, the scratch `libTKernel.so.8.0.2`,
and `libtbb.so.12.20`.

## STEP on 8.0.2

Measured 2026-12-24 by #12857, against the scratch 8.0.2 prefix.

- A real export (`reify build examples/bracket.ri -o bracket.step`) carries
  `FILE_NAME(…,'Open CASCADE STEP processor 8.0','Open CASCADE 8.0',…)`.
  Against the 7.9.3 build of the base commit, the file's 350 entities differ
  only in one `PRODUCT`.
- The wrapper's `Interface_Static` parameters (`write.step.schema`,
  `step.angleunit.mode`, `xstep.cascade.unit`) and its unit-context walk
  still drive 8.0.2's writer with no code change. Every reify-kernel-occt
  STEP test passed on it, including `handle_step_export` and
  `step_plane_angle_guard_integration`, and so did reify-eval's
  `step_schema_e2e`. `step_io.cpp` compiles unchanged against the 8.0.2
  headers.
- Release bench: the base commit's 7.9.3 `reify` against the branch's 8.0.2
  `reify`. Each ran bare: no loader variables for 7.9.3, and for 8.0.2 only
  `LD_LIBRARY_PATH` set to a tbb-only pin into the scratch prefix, the
  host's tbb pin reproduced. `ldd` showed every libTK*, libgmsh, libopenvdb
  and libtbb of the 8.0.2 binary inside the scratch prefix. Three reps,
  variants interleaved within each rep, a fresh `REIFY_CACHE_DIR` per run,
  `reify build <design> -o <out>.step`. The host was shared and its load
  average ran at about 150-200, so wall clock is noise; user CPU leads.

  | design | user CPU s, median [range], 7.9.3 | 8.0.2 | change | wall s, median, 7.9.3 / 8.0.2 | maxrss MiB, 7.9.3 / 8.0.2 |
  |---|---|---|---|---|---|
  | `examples/perforated_plate.ri` | 0.28 [0.25-0.28] | 0.26 [0.23-0.28] | -7% | 1.62 / 1.09 | 66 / 67 |
  | `designs/litter_tray/top_deck.ri` | 407.4 [393.1-422.7] | 359.2 [358.9-368.3] | -12% | 368.9 / 359.7 | 1198 / 919 |
  | `prj/printer_v01/printer.ri` | 52.7 [49.8-54.2] | 46.4 [45.7-49.0] | -12% | 109.2 / 114.0 | 529 / 529 |

- STEP output, entity by entity, against the 7.9.3 export of the same
  design. Every design has the same entity count and the same count per
  entity type.
  - perforated_plate (1442 entities) differs in 13 `DIRECTION` and 1
    `PRODUCT`;
  - top_deck (388572 entities) differs in 4584 `DIRECTION` and 1 `PRODUCT`;
  - in both, every `DIRECTION` difference is a signed zero (`-0.` written as
    `0.`), so it is numerically identical;
  - printer (62589 entities) has, besides the signed-zero `DIRECTION`s
    (603) and the `PRODUCT`s (105), 152 differing 2D `CARTESIAN_POINT`s.
    All are pcurve points under a `DEFINITIONAL_REPRESENTATION`, with a
    maximum deviation of 4.7e-11. There are also 4 `B_SPLINE_CURVE_WITH_KNOTS`
    pcurves spanning 0..2π whose `closed_curve` flag reads `.T.` where 7.9.3
    wrote `.F.`; their degree, knots and multiplicities are unchanged. That
    flag is the 8.0 curve `IsClosed()` tolerance change below.
  - No 3D point and no topology count moved.
  #8272's 8.0.1 cross-check saw the same 4 structural B-splines and the
  same -12% on top_deck, but a maximum deviation of 2.6e-15.
  Accepted by Leo 2026-12-25 (esc-12857-3, item 61): the signed-zero
  `DIRECTION`s, the 4 `closed_curve` flags and the 2D moves up to 4.7e-11.
- STL: every `-o <out>.stl` build of these three designs exits 1 on BOTH
  builds. The error is "dispatcher named target kernel 'manifold' not
  present in engine.geometry_kernels for a conversion plan", which is #6104,
  pre-existing. Only printer still writes a partial STL. Both builds' STL
  has 4980 triangles, volume 13828725.1, area 1126078.93 and bbox
  [-400,-50.9781,-22.294]..[695,800,955]. 252 of the triangles are
  re-triangulations of 125 planar faces, with each face's triangle count and
  area unchanged.

History, 7.9.3 (#8269): exports carried `'Open CASCADE STEP processor
7.9','Open CASCADE 7.9'`, and the same statics drove 7.9.3's
`DESTEP_Parameters`-based writer unchanged. The
`StepRepr_RepresentationContext` descendants and the two
`…GlobalUnitAssignedContext` composites `step_io.cpp` enumerates were the same
in the 7.9.3 headers. Committed STEP fixtures that carry the 7.8 header are
read inputs and were left as they are.

## OCCT 8.0 risks checked (#12857)

- **TopoDS_TShape layout.** The 8.0 upgrade guide: "`ShapeType()` is
  non-virtual and embedded in a compact uint16_t bit-packed state field on
  TopoDS_TShape … a binary-incompatible change". Nothing compiled against
  7.9 headers can reach an 8.0 process:
  - `reify-kernel-occt/build.rs` reruns on `<include>/Standard_Version.hxx`,
    so the wrapper is rebuilt;
  - its link directives splice the resolved SONAME (`:libTK*.so.8.0.2`);
  - libgmsh is conda's 8.0.2 build: `gmsh 4.15.2 hc0d6055_13` depends on
    `occt >=8.0.2,<8.0.3.0a0`, and it NEEDs only `libTK*.so.8.0`;
  - libopenvdb NEEDs no toolkit;
  - manifold's static libs carry no `TopoDS_`/`Standard_` symbol;
  - the preflight's closure arm, both `*_maps_exactly_one_occt` tests and the
    runtime binding check all passed on 8.0.2.
  None of the 52 `libTK*.so.8.0.2` (7.9.3's 51 plus TKHelix) NEEDs libtbb.
- **IsClosed/IsPeriodic tolerance.** The upgrade guide says curve and
  surface `IsClosed()` "previously used gp::Resolution() (~1e-290), making
  the check practically unusable". 8.0 compares at
  `Precision::Computational()` instead, and trimmed curves and surfaces also
  detect integer-period spans. reify calls neither directly. Its only calls
  are the topological `BRep_Tool::IsClosed(edge, face)`, which is true when
  the edge has two pcurves on the face:
  - `cpp/shape_queries.cpp`'s `is_closed`, where a seam edge is not free;
  - `cpp/tessellation.cpp`, which sets an edge's `Seam` kind.
  The upgrade guide does not name `BRep_Tool`, and `BRep_Tool.hxx` documents
  that overload identically in 7.9.3 and 8.0.2. These tests passed on 8.0.2:
  `tessellate_with_topology_integration`'s
  `cylinder_side_channel_types_its_seam` and
  `sphere_side_channel_types_its_seam_and_poles`; `conformance_integration`'s
  `box_is_closed_connected_bounded` and
  `closed_nonmanifold_shell_distinguishes_is_closed_from_is_manifold`; and
  reify-eval's
  `edge_class_selectors_e2e::cylinder_rims_are_convex_and_its_seam_is_neither`.
  The indirect dependence is visible in STEP output only. The writer now flags
  4 printer pcurves `closed_curve=.T.` (above), with no change to their knots
  or to any 3D entity.
- **FreeCAD's "severe bug".** conda-forge PR `freecad-feedstock#168`
  ("Rebuild for occt 8.0.0") was closed on 2026-09-21: "occt==8.0.0 having a
  severe bug we do not want to support". conda-forge PR
  `conda-forge-pinning-feedstock#8800`, merged 2026-09-18, says: "8.0.1
  includes a very important bugfix". Neither names the bug, and FreeCAD issue
  `FreeCAD#25496` ("Core: Adapt to OCCT 8", closed by PR `FreeCAD#25502`)
  does not name one either.
  - The 8.0.0p1 notes have candidates: crash fixes in
    `BRepFill_CompatibleWires`, `BRepExtrema_DistanceSS` and allocator
    finalization, and a thread-local `Standard_Strtod` pool against "random
    numeric mis-parses" in parallel reads.
  - So do the 8.0.1 notes (OCCT discussion `Open-Cascade-SAS/OCCT#1415`):
    `Open-Cascade-SAS/OCCT#1374`, reentrant fillet reconstruction across
    threads; `Open-Cascade-SAS/OCCT#1329`, an infinite loop in
    `Geom_BSplineCurve::PeriodicNormalization`; `Open-Cascade-SAS/OCCT#1323`,
    `ShapeFix_Face` heap corruption.
  Which bug FreeCAD meant could not be identified. 8.0.2 comes later in the
  same linear maintenance series, so it carries the 8.0.0p1 and 8.0.1
  fixes.

## printer.ri and the tbb pin

- On 8.0.2 (#12857, scratch prefix): `test_printer_v01_check_clean.sh` passed
  2 of 2 against the 8.0.2 debug binary. None of the 52 `libTK*.so.8.0.2`
  NEEDs libtbb, and only libopenvdb's own `$ORIGIN/` RUNPATH reaches the deps
  `libtbb.so.12` (12.20 in the 8.0.2 lock). The pin's reason below is
  unchanged.

Measured by #8269 on 7.9.3:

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
