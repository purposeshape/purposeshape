# Native-dep runtime loader path

**Task #8654 (S21 γ) | 2026-10-15** — owning PRD:
`docs/prds/v0_6/native-dep-table-and-loader-path.md` (D5–D8).

This note covers which directories a process gets on `LD_LIBRARY_PATH` at
**run** time, and why. Build-time discovery of the same deps (include/lib
candidates, `has_<dep>` cfgs) is a separate concern that lives in
`reify_build_utils`.

## The two consumer classes

`scripts/lib_native_ld_path.sh` is the one place that makes this decision.
Each consumer names its class and gets the class's dirs in loader search order.

| Class | Consumers | Dirs, in search order | Why |
|---|---|---|---|
| `cargo-target` | every binary cargo/nextest runs, via `.cargo/run-with-occt.sh` | `/opt/reify-deps/lib` if it holds `libTKernel.so*`; then `/snap/freecad/current/usr/lib` if it exists AND no non-snap OCCT lib dir holds `libTKernel.so` | a test binary's RUNPATH can miss a deps lib it `NEED`s (below) |
| `workspace-bin` | `reify`, `reify-gui`, via `gui_launch_env_pin` in `scripts/lib_gui_launch.sh` | `/snap/freecad/current/usr/lib` under the same condition | their RUNPATH already covers all three deps, and the deps dir is a conda prefix that is hostile to their non-Rust children |

All three roots can be overridden: `REIFY_NATIVE_LD_SNAP_DIR`,
`REIFY_NATIVE_LD_DEPS_DIR`, and `REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS`, the
colon-separated non-snap OCCT lib dirs (default
`/opt/reify-deps/lib:/usr/lib/x86_64-linux-gnu:/usr/lib:/usr/local/lib`, which
is `native-deps.toml`'s occt `lib_candidates` minus the snap, in order; the
"system" in the knob's name is the contrast with the snap). The helper prints
the effective list with `native_ld_path_occt_dirs`, and
`tests/infra/test_verify_ld_library_path_scope.sh` G14 holds the default equal
to the table on every host. Since #8269 the row leads with the deps prefix, so
the snap is withheld whenever `/opt/reify-deps/lib` holds `libTKernel.so`,
exactly as build-time discovery links the deps OCCT ahead of any snap. An empty value
means the default, for all three. The tests use them to drive the snap branch
on hosts that have no `/snap/freecad`, and to fake the system dirs on hosts
that have a system OCCT: an OCCT-less host is faked by pointing
`REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS` at an empty dir, never by emptying it.

## The snap is a fallback, never an override

Build-time discovery (`reify_build_utils`, the occt row of
`crates/reify-build-utils/native-deps.toml`) links the first `lib_candidates`
dir that holds the exact file `libTKernel.so`. The snap dir is the last
candidate, so on a host with a system OCCT the snap was never the link target.
`LD_LIBRARY_PATH` outranks RUNPATH (below), so a snap dir put there
unconditionally swapped a foreign OCCT build in under every binary.

Measured 2026-12-10 by the steward for esc-8638-1 (task 8638) on the `laptop`
verify runner. The snap `freecad 1.1-g4fd3bf32 rev 2904` ships OCCT 7.8.0
(`libTK*.so.7.8 -> .so.7.8.0`); the system OCCT is apt
`1:7.8.1+dfsg1-3~ubuntu24.04.1`. Under the runner every `libTK*.so.7.8`
resolved from the snap, and `reify-kernel-occt`'s tessellated-STEP test
`bounding_box_of_a_triangulation_only_body_is_the_conservative_box` failed
with `product TessBlock#1 has 0 solid(s)`. The same binary on the same host
passed 6/6 with `REIFY_NATIVE_LD_SNAP_DIR=/nonexistent`.

Since task 11727 both classes take the snap dir only when no non-snap OCCT lib
dir (`REIFY_NATIVE_LD_SYSTEM_OCCT_DIRS`, above) holds `libTKernel.so`:

- **Exact sentinel.** Only `libTKernel.so` counts, as at build time. A system
  dir with the runtime soname but no dev link does not count: such a host
  links the snap, so the snap must be on the path. (The deps-dir check keeps
  its `libTKernel.so*` glob: it asks a different question, whether the deps
  tree is installed.)
- **A copy of the table, held by a drift guard.** The helper does not read
  `native-deps.toml`, because the cargo runner sources it for every test
  process. G12 in Section G of `tests/infra/test_verify_ld_library_path_scope.sh`
  holds the copy to the table: at the default system dirs, the helper must take
  a fixture snap exactly when the table's non-snap candidates hold no sentinel
  on the host running the test. It discriminates only on that host's layout.
- **Not mirrored:** a build-time `OCCT_LIB_DIR` override. The runtime rule
  looks only at the knob's dirs, whatever dir a binary was linked against.

## Measurements

The PRD's premise check (§3 item 1) was measured on 2026-10-12, against main
`8e6ffcac9d` with binaries built 2026-10-11. It was re-measured on 2026-10-15
on the task-8654 branch:

- `target/debug/reify-gui` (built 2026-10-15):
  - RUNPATH is `[/opt/reify-deps/tbb-pin:/usr/lib/x86_64-linux-gnu:/opt/reify-deps/lib:/opt/reify-deps/lib]`.
  - `env -u LD_LIBRARY_PATH ldd` reports **0** `not found`.
- `target/debug/reify` (built 2026-10-13): **0** `not found`.
- The `reify_kernel_occt` lib-test binary (built 2026-10-15):
  - RUNPATH is `[/usr/lib/x86_64-linux-gnu]` only.
  - It `NEED`s `libgmsh.so.4.15` and `libopenvdb.so.13.0` through its
    dev-dependency on `reify-eval`, and both are `not found` without
    `LD_LIBRARY_PATH`.
  - Through the runner, `cargo nextest run -p reify-kernel-occt` passed all
    734 tests.

Re-measured on 2026-12-21 on the task-8269 branch, after reify-kernel-occt
moved to the deps tree's OCCT 7.9.3:

- `target/debug/reify`: RUNPATH
  `[/opt/reify-deps/tbb-pin:/usr/lib/x86_64-linux-gnu:/opt/reify-deps/lib:/opt/reify-deps/lib:/opt/reify-deps/lib:/opt/reify-deps/tbb-pin:/opt/reify-deps/lib]`;
  bare `ldd` reports **0** `not found` and one libTKernel,
  `libTKernel.so.7.9 => /opt/reify-deps/lib/libTKernel.so.7.9`.
- `target/debug/reify-gui`: RUNPATH
  `[/opt/reify-deps/tbb-pin:/usr/lib/x86_64-linux-gnu:/opt/reify-deps/lib:/opt/reify-deps/lib:/opt/reify-deps/lib]`;
  **0** `not found`.
- The `reify_kernel_occt` lib-test binary: RUNPATH `[/opt/reify-deps/lib]`,
  NEEDED `libTKernel.so.7.9`; bare `ldd` reports **0** `not found`, since its
  one RUNPATH entry is now also where libgmsh and libopenvdb live.

## Which packages bake which RUNPATH

**Rule:** a package's RUNPATH covers only the deps that its own `build.rs`
emits rpath for. A `cargo:rustc-link-arg` reaches that package's own targets,
never its dependents'.

| Mechanism | Packages (deps) |
|---|---|
| `emit_rpath_for_bins` | `reify-cli`, `gui/src-tauri` (occt, gmsh, openvdb) |
| `emit_rpath_for_tests` | `reify-cli` (openvdb); `reify-config` (occt, gmsh, openvdb); `reify-eval` (gmsh, openvdb); `reify-kernel-conformance` (occt, gmsh); `reify-mesh-morph` (gmsh); `reify-solver-elastic` (gmsh) |
| unscoped `-Wl,-rpath` | each of `reify-kernel-occt`, `-gmsh`, `-openvdb`, for its own dep only |
| `emit_tbb_pin_for_bins` / `_for_tests` | `reify-cli` (both), `gui/src-tauri` (bins) |
| `emit_system_lib_dir_for_bins` | `reify-cli`, `gui/src-tauri`: `/usr/lib/x86_64-linux-gnu`, after the tbb pin and before the deps prefix (#8269) |

`emit_system_lib_dir_for_bins` enforces one rule: a bin reaches the system
multiarch dir before `/opt/reify-deps/lib`. RUNPATH is searched per directory,
and the deps prefix is a conda prefix that ships its own libstdc++, libgcc_s
and glib/cairo/dbus family; before #8269 OCCT's lib dir (the system dir)
supplied that order by accident. The deps-owned sonames (`libTK*.so.8.0`,
`libgmsh.so.4.15`, `libopenvdb.so.13.0`) have no system copy, so they still
resolve from the deps prefix. Pinned by the
`*_binds_system_sonames_outside_the_deps_prefix` rpath_smoke tests.

To re-derive the table:
`git grep -n 'emit_rpath_for_\|emit_tbb_pin_for_\|-Wl,-rpath' -- 'crates/*/build.rs' gui/src-tauri/build.rs`.

## LD_LIBRARY_PATH outranks DT_RUNPATH

The loader searches `LD_LIBRARY_PATH` before `DT_RUNPATH` and before
`ld.so.cache`. Two consequences follow:

- **The deps conda prefix must not be on `LD_LIBRARY_PATH` without a
  reason.** `/opt/reify-deps/lib` ships hundreds of system sonames, and any
  dir on `LD_LIBRARY_PATH` hands its libraries to every child process. This is
  why `workspace-bin` never includes it. It is also why `scripts/verify.sh`
  scrubs it from tool plan lines; the hazard is detailed in the header of
  `tests/infra/test_verify_ld_library_path_scope.sh`.
- **The tbb pin must lead `LD_LIBRARY_PATH`.** Leading the RUNPATH is not
  enough. `gui_launch_env_pin` therefore prepends the pin last, so that it
  ends up first.

`/etc/ld.so.conf.d/reify-deps.conf` does not exist on the dev host (checked
with `ls` on 2026-10-15). So `/opt/reify-deps/lib` is on no default loader
path, and only RUNPATH or `LD_LIBRARY_PATH` can reach it.

Why a reify process maps exactly one OCCT (the deps tree's 8.0.2 since
#12857, linked directly and loaded by gmsh), the guards that hold it there, and the history of
the 7.8/7.9 split #8269 removed, are in `docs/notes/occt-dual-load.md`.

## Consumers

- `.cargo/run-with-occt.sh` uses `cargo-target`.
- `scripts/lib_gui_launch.sh`'s `gui_launch_env_pin` makes the only
  `LD_LIBRARY_PATH` mutation of a GUI launch: the `workspace-bin` dirs first,
  then the tbb pin. It is used by `scripts/run-gui.sh`,
  `scripts/run-gui-dev.sh` and `gui/test/visual/lib_e2e_smoke.sh`.
- `scripts/reify_verify/environment.py` takes the plan's loader path from the
  `cargo-target` class (`LOADER_DIRS`).
- Section I of `tests/infra/test_verify_ld_library_path_scope.sh` is a
  ratchet that keeps any other hand-rolled prepend out.

## Out of scope: the root fix

A `cargo-target` class without the conda prefix needs every package whose
test binaries `NEED` a deps lib to emit rpath for that lib. A
NEEDED-vs-RUNPATH scan would enforce this. That work is recorded in the
PRD's §5 and in the "RUNPATH completeness" breadcrumb in §9.
