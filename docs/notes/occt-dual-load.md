# OCCT dual load: two OCCT builds in one reify process

Introduced by #7440. This note holds the measured state, the two guards that
watch it, and the decision not to change the split there.

## What is loaded

- A reify binary (`reify`, `reify-gui`) NEEDs system OCCT 7.8.1 directly:
  the FreeCAD PPA's `libTK*.so.7.8` in `/usr/lib/x86_64-linux-gnu`. The `occt`
  row of `crates/reify-build-utils/native-deps.toml` lists system paths first,
  and `reify-kernel-occt/build.rs` links the exact SONAME it finds there.
- It also NEEDs `libgmsh.so.4.15` from `/opt/reify-deps/lib`. libgmsh's own
  RPATH (`$ORIGIN/.:$ORIGIN/../lib`) pulls the deps tree's OCCT 7.9.3
  (`libTK*.so.7.9`), so most of the OCCT module graph is mapped twice.
- Neither copy uses symbol versioning, so a single global lookup decides which
  body each OCCT symbol binds to. 7.8 is loaded first, so it wins every symbol
  both copies define, including those gmsh's 7.9 code calls. reify never runs
  OCCT modelling through gmsh: gmsh only receives mesh data through its C API.
- OCCT 7.8.1's libTKernel exports no runtime version query (7.9.3's does).

## The two guards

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
   toolkit by version and directory. That event is visible only under a
   tracing subscriber, which today means tests and the capture helpers in
   `reify-test-support`: the shipped `reify` and `reify-gui` binaries install
   none, so it reaches no log there.
2. **Closure, before compile and after build.** `scripts/occt_closure.py`
   walks a resolved NEEDED closure with bare `ldd` (loader variables removed)
   and reads its `libTKernel` copies. It owns the one interim pin,
   `INTERIM_GMSH_OCCT` (exact). `scripts/check-manifold-deps.sh`'s closure
   arm runs it on the resolved libgmsh before any compile: exactly one OCCT,
   at the pin. After the build, the `rpath_smoke` tests of `reify-cli` and
   `gui/src-tauri` run its binary mode with `--linked` set to the linked
   SONAME: exactly {linked, pin} at major.minor, the gmsh side exactly at the
   pin.

## Decision: no alignment change here

The split stays as it is, and is now guarded instead of silent.
`scripts/build-manifold-deps.sh` builds neither gmsh nor OCCT. gmsh 4.15.2 is
the conda-forge binary named in `environment.yml` and installed by
`scripts/setup-dev.sh`, and its OCCT 7.9.3 is a transitive conda pin. reify's
OCCT 7.8.1 comes from the FreeCAD PPA (`OCCT_ACCEPTED_SONAMES` in the
preflight, the `occt` native-deps row).

- **B1, task #8269:** move reify onto the deps tree's OCCT 7.9.3. The linked
  and pinned major.minor then coincide, and the walker's binary rule becomes
  "exactly one OCCT" with no logic change.
- **The switch, task #10551:** replaces the interim form with a per-binary one.
- **B2:** both sides to OCCT 8.0.x, later.

## Bumping `INTERIM_GMSH_OCCT`

A conda refresh that changes gmsh's OCCT reds the preflight's closure arm,
naming the expected and found versions. Either restore the deps env with
`scripts/setup-dev.sh`, or accept the new OCCT. To accept it, re-validate the
dual-load process against the new copy: the runtime check and its DEBUG
event, plus the reify-kernel-occt, reify-kernel-gmsh and rpath_smoke suites.
Then change the one constant in `scripts/occt_closure.py` in a reviewed
one-line diff. The closure tests do not restate the pin: they read it from
the walker's `pinned` subcommand, and the `rpath_smoke` pins delegate the
rule to the walker.
