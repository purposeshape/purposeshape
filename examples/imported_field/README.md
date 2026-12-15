# examples/imported_field/openvdb_stress.ri

Demonstrates the `source = imported { format = OpenVDB }` field source kind
(PRD `docs/prds/v0_3/multi-kernel-phase-3.md` §8 Phase 4 task θ).

## What the example models

`fea_stress` is a scalar volumetric field backed by an OpenVDB FloatGrid.  The
file `fixtures/sample.vdb` stores a **cube signed-distance function (SDF)**:

- Grid name: `"vonMises"`
- Half-extent: 1.0 (unit cube)
- Voxel size: 0.1
- Half-width (narrow band): 3.0 voxels → band ≈ ±0.3

`StressProbe` samples the field at three near-surface coordinates on the cube's
+X face (surface at x = 1.0):

| Cell        | x      | Expected sign  |
|-------------|--------|----------------|
| `s_inside`  | 0.85   | SDF < 0 (interior) |
| `s_surface` | 1.00   | SDF ≈ 0 (surface) |
| `s_outside` | 1.15   | SDF > 0 (exterior) |

In a real FEA workflow you would replace `fixtures/sample.vdb` with an actual
von-Mises stress field exported from your solver.

## Why the fixture is not checked in

The repo has zero committed binary fixtures (convention: generate at runtime).
The smoke test at `crates/reify-cli/tests/harness_cli/cli_imported_field_eval.rs`
copies the example into a tempdir, generates `fixtures/sample.vdb` beside it,
and runs `reify eval` on it from two working directories. Run it with:

```
cargo test -p reify-cli --test harness_cli -- openvdb_stress_cli_eval_prints_sampled_values
```

## Generating the fixture manually

If you want to generate `fixtures/sample.vdb` by hand for interactive use,
the canonical parameters are:

```
half_extent = 1.0    # cube half-extent in all three axes
voxel_size  = 0.1
half_width  = 3.0    # narrow-band width in voxels (band ≈ ±0.3)
grid_name   = "vonMises"
```

The smoke test above does not leave a fixture behind: it writes the grid into
a temporary directory that is deleted when the test ends. To get a standalone
`examples/imported_field/fixtures/sample.vdb`, run the code below from a small
program or test of your own. `write_vdb_grid` is a test-fixtures probe, so
that program needs `reify-kernel-openvdb = { ..., features = ["test-fixtures"] }`.
The snippet's `fixtures/sample.vdb` is relative to the working directory, so
run it from `examples/imported_field/` or give it that full path. The
corresponding Rust code (from the smoke test) is:

```rust
let mut kernel = reify_kernel_openvdb::OpenVdbKernel::new();
let handle = kernel
    .realize_voxel_from_mesh(&verts, &tris, 0.1_f64, 3.0_f64)
    .expect("realize_voxel_from_mesh");
kernel
    .write_vdb_grid(handle, Path::new("fixtures/sample.vdb"), "vonMises")
    .expect("write_vdb_grid");
```

## Running the example

After generating the fixture at `examples/imported_field/fixtures/sample.vdb`,
evaluate the example from the repository root or any other directory:

```bash
reify eval examples/imported_field/openvdb_stress.ri
```

A relative imported `path` resolves against the directory of the `.ri` file
that declares it, not the working directory; an absolute path is used as
written.

## Graceful degradation

Without the fixture, `reify eval` emits a `FieldImportFailed` runtime diagnostic
naming the resolved absolute path, the probe cells resolve to `Undef`, and
`reify eval` exits non-zero.  The file still **compiles clean** — the imported
block does not read the file at compile time.
