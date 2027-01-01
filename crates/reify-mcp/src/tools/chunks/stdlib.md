# Standard Library Overview

The Reify standard library (`std.*`) provides domain-specific functionality.

## Module Tree

- `std.math` — numeric, trig, linalg, complex
- `std.units` — dimensions, SI, imperial, constants
- `std.geometry` — constructors, primitives, booleans, modify, sweep, transform, pattern, query, traits
- `std.structural` — structural analysis traits
- `std.ports` — base ports, mechanical, electrical, thermal, fluid
- `std.materials` — base, mechanical, thermal, electrical, optical, chemical
- `std.tolerancing` — dimensional, geometric (GD&T), surface
- `std.process` — manufacturing process traits, DFM rules
- `std.io` — export occurrences (`STEPOutput`, `STLOutput`, `ThreeMFOutput`, `DisplayOutput`; see **Exporting a part** below), source/sink traits
- `std.analysis` — analysis trait, stress analysis, results
- `std.fields` — field operations, interpolation, spatial operators
- `std.determinacy` — determinacy predicates, standard purposes
- `std.tensegrity` — strut/cable/membrane networks: form-finding and load analysis

## Key Math Functions

`abs`, `min`, `max`, `clamp`, `lerp`, `sqrt`, `pow`, `log`, `exp`
`sin`, `cos`, `tan` (take `Angle`)
`asin`, `acos`, `atan`, `atan2` (return `Angle`)
`dot`, `cross`, `normalize`, `magnitude`, `determinant`, `inverse`, `dir` (three dimensionless components, or a `Vector3<Dimensionless>`, to a unit `Direction`), `vector` (a `Direction` back to `Vector3<Dimensionless>`)
`matrix`, `transpose`, `outer`

**Matrix products** are written with `*`: `A * v` (matrix × vector, a vector) and `A * B` (matrix × matrix). Build an operand with `matrix([[1.0, 2.0], [3.0, 4.0]])`. Quantities multiply, and the left operand's column count must equal the right operand's row count (for a vector, its component count). `v * A` is not defined; write `transpose(A) * v`.

## Key Geometry Operations

<!-- SYNC: signatures verified by crates/reify-compiler/tests/harness_doc_chunks/stdlib_chunk_geometry_ops_smoke.rs -->

Positions/lengths take a `Length` (e.g. `5mm`); angles take an `Angle` (e.g. `90deg`), and a bare number at an angle position is rejected, `circular_pattern`'s angle included; a direction or normal argument is a `Direction`, written `dir(x, y, z)`; counts are plain numbers.

**Booleans:** `union(a, b)`, `difference(a, b)`, `intersection(a, b)`; variadic `union_all(a, b, …)`, `intersection_all(a, b, …)`
**Modify:** `fillet(solid, radius)` or `fillet(solid, edges, radius)`, `fillet_all(solid, radius)`, `chamfer(solid, distance)` or `chamfer(solid, edges, distance)`, `chamfer_asymmetric(solid, edges, d1, d2)` (the edge selector is mandatory here, unlike `chamfer`), `shell(solid, thickness, faces…)` (thickness first, then optional face indices to remove), `shell_open(solid, thickness, faces)` (takes a curated face SELECTOR, e.g. the result of `faces`, where `shell` takes numeric face indices), `offset_solid(solid, distance)`, `offset_surface(surface, distance)`, `thicken(solid, offset)`, `thicken_asymmetric(surface, above, below)` (a planar face in, a Solid out spanning −below..+above along the face normal), `draft(solid, angle, plane)` or `draft(solid, faces, angle, plane)`, `offset_curve(curve, distance)`
**Sweep:** `extrude(profile, distance)`, `extrude_symmetric(profile, total_distance)` (the distance is the TOTAL extent, half each way), `extrude_infinite(profile, direction)` (yields an UNBOUNDED solid, semi-infinite along `direction`, a `Direction`; negate it for the other side), `extrude_infinite_symmetric(profile, direction)` (UNBOUNDED both ways), `revolve(profile, origin, direction, angle)` (`origin` a `Point3`, `direction` a `Direction`), `revolve(profile, axis, angle)` (`axis` an `Axis` datum), `revolve_full(profile, origin, direction)` (a full turn, so it takes no angle), `sweep(profile, path)` (the profile is transported exactly as posed, never re-oriented onto the path; it is refused when the path's start tangent lies within 4 degrees of the profile's plane — topic `geometry` has the details), `sweep_guided(profile, path, guide)`, `pipe(path, radius)` (the path comes FIRST and there is no profile argument — the circular section is built from the radius), `loft(profile1, profile2, …)`, `loft_guided(profile1, profile2, …, guide)` (the guide is the TRAILING argument)
**Transform:** `translate(geo, dx, dy, dz)`, `rotate(geo, axis, angle)` (the axis is a Direction, built with `dir`) or `rotate(geo, orientation)`, `rotate_around(geo, pivot, axis, angle)` (turns about an arbitrary point, not the origin; the pivot is a `point3` of lengths and the axis a Direction), `mirror(geo, plane)` or `mirror(geo, origin, normal)` (a `point3` origin of lengths and a Direction normal), `scale(geo, factor)` (the factor is a plain number; a unit on it is rejected), `apply_transform(geo, transform)` (takes a RIGID transform — rotation plus translation), `affine_apply(geo, map)` (takes a GENERAL affine map, so it may also scale non-uniformly or shear)
**Pattern:** `linear_pattern(geo, direction, count, spacing)` (the direction is a Direction, built with `dir`), `linear_pattern_2d(geo, direction1, count1, spacing1, direction2, count2, spacing2)` (each axis is ordered direction, then count, then spacing; each direction is a Direction, built with `dir`), `circular_pattern(geo, axis, count, angle)` (`axis` an `Axis` datum, e.g. `axis_z(point3(0mm, 0mm, 0mm))`), `arbitrary_pattern(geo, transforms)` (a list of transforms) or `arbitrary_pattern(geo, dx1, dy1, dz1, …)` (explicit offset triples); each count is a plain number; a unit on it is rejected
**Split:** `split(solid, plane)` → `List<Geometry>` — a topology selector (returns the pieces on each side of the plane), not a CSG boolean
**Curves:** `line_segment(x1, y1, z1, x2, y2, z2)`, `arc(center, radius, start_angle, end_angle, normal)`, `helix(radius, pitch, height)`, `interp(x1, y1, z1, …)` (coordinate triples), `bezier(x1, y1, z1, …)` (coordinate triples), `nurbs(degree, n_points, coords…, weights…)`
Curve coordinates are length-semantic and must be dimensioned — `0mm`, not `0`; a bare number is rejected rather than read as SI metres. That covers every `interp` and `bezier` argument and `nurbs`' `coords…`. `arc`'s start and end angles are Angles (`0deg`, `90deg`), and its normal is a Direction, written `dir(x, y, z)`. What stays dimensionless: `nurbs`' `degree` and `n_points` (counts), its `weights…` (rational blending factors) and its trailing knots (parameter-space values).

## Interference & Clearance Queries
<!-- ORACLE-XREF -->

<!--
PLACEMENT IS LOAD-BEARING — do NOT tidy this pointer back into "Key Geometry Operations"
as a `**Queries:**` row. stdlib_chunk_geometry_ops_smoke.rs::documented_geometry_op_forms
scans ONLY that section's `**`-prefixed lines, and two live tests then hold every name it
finds to GEOMETRY_FUNCTION_NAMES + GEOMETRY_TOPOLOGY_SELECTOR_NAMES — which EXCLUDE the
query family — and to having a call in crates/reify-compiler/tests/fixtures/stdlib_geometry_ops_smoke.ri. So
`intersects` and `distance` on such a row are RED as phantom names. Its own `##` heading
resets that scanner, leaving the scanned line set above byte-identical.

The region below is guarded by
crates/reify-compiler/tests/harness_doc_chunks/oracle_xref_smoke.rs, matched on the
`ORACLE-XREF` marker line, never on this heading — retitling is free.
-->

`intersection(a, b)` above is the CSG boolean: it BUILDS the solid two bodies have in common. To
ASK whether two bodies foul, or how far apart they are, reach for the query pair instead —
`intersects(a, b) -> Bool` (do they overlap?) and `distance(a, b) -> Length` (the true minimum
surface gap) — both over let-bound geometry.

Both need a realized geometry kernel, and there are traps that make a wrong answer read as a PASS
rather than an error. Those, the posed and multi-body form, and a worked example are in the
`geometry` chunk — topic `geometry` of `reify_language_reference`.

## Tensegrity analysis

<!-- SYNC: signatures verified by crates/reify-compiler/tests/harness_doc_chunks/unfenced_signature_gate.rs over crates/reify-compiler/tests/fixtures/unfenced_signatures_smoke.ri -->

`import std.tensegrity`. A network is `Tensegrity(nodes, struts, cables, surfaces)`: `nodes` is a list of points, `struts` and `cables` are lists of `[from, to]` node-index pairs, and the optional `surfaces` is a list of `[i0, i1, i2]` membrane triangles. Every per-member list, input or result, is ordered struts first, then cables.

**Find the shape of a net pinned at anchors:** `form_find(structure, force_densities, anchors) -> FormFindResult`, or `form_find(structure, force_densities, anchors, surface_stresses) -> FormFindResult` when the net carries membranes. Force densities are plain numbers, one per member: positive for cables, negative for struts.

**Find the self-stressed shape of a free-standing tensegrity (e.g. a T-prism):** `form_find_free(structure, group_ids, seed_ratios, reference_group) -> FormFindResult`, or `form_find_free(structure, group_ids, seed_ratios, reference_group, surface_stresses) -> FormFindResult`. Read `.nodes`, `.member_forces` and `.converged` from the result.

**Check that a free-standing tensegrity is prestress-stable:** `prestress_stability(structure, force_densities) -> StabilityResult`. Pass the form-found net (rebuild it with `nodes: form.nodes`) and the form-find result's `.force_densities`: when the net admits a self-stress, the force densities must be one, in equilibrium at every node, or the call fails with `E_PrestressStabilityInfeasible` (densities from another form, or unsolved seed ratios, give no meaningful verdict). The result has `.self_stress_states`, `.mechanisms` (internal mechanisms, rigid-body modes excluded), `.maxwell` (members minus 3 × nodes), `.stable` and `.super_stable`; write `constraint stability.stable`. The net is analysed as free-standing, and only line members are modelled: a net with surfaces fails with `E_PrestressStabilityInfeasible`.

**Load a strut/cable tensegrity:** `tensegrity_load(structure, prestress, youngs_modulus, area, loads, supports) -> TensegrityLoadResult`. Pass one prestress `Force` per member (a form-find result's `.member_forces` fits), one `Vector3<Force>` load per node, and `supports` as the indices of the pinned nodes. The result has `.displacements` (one per node), `.member_forces` (the total axial force per member, prestress plus the load's delta; 0 for a slack cable), `.member_force_deltas` (one per member), `.slack` (one flag per member, true for a cable that went slack) and `.converged`. To load the form-found geometry, rebuild the net with `nodes: form.nodes`.

**Load a pavilion with membranes:** `membrane_load(structure, prestress, youngs_modulus, area, loads, supports, surface_prestress, membrane_thickness, membrane_youngs, membrane_poisson) -> MembraneLoadResult`, which adds per-patch stress deltas, principal stresses and slack flags.

Worked examples: `examples/tensegrity_t_prism.ri` (free-standing form-finding, then `prestress_stability`), `examples/tensegrity_pavilion.ri` (form-finding, then a membrane load), `tests/prd-gate/fixtures/s5_tensegrity_load_eval.ri` (form-finding, then `tensegrity_load`) and `tests/prd-gate/fixtures/tensegrity_t2_floppy_square.ri` (a floppy net reported not stable).

## Exporting a part

`import std.io` brings the export occurrences into scope; there is no `std.io.formats` module. Declare one occurrence per file as a `sub` of the structure that owns the solid. A file export takes `subject:` (the `Solid`) and `path:` (a `String`). Always pass `path:`: an occurrence without one writes no file. The occurrence type fixes the format, so never pass `format:`.

```reify
import std.io

structure def Bracket {
    let body = box(40mm, 20mm, 5mm)
    sub step_out = STEPOutput(subject: body, path: "bracket.step")
    sub stl_out = STLOutput(subject: body, path: "bracket.stl")
}
```

`reify build bracket.ri` writes every declared file, resolving each `path` against the directory that holds the `.ri` file. `reify build bracket.ri --out-dir <dir>` resolves them against `<dir>` instead.

**Optional parameters:** `STEPOutput` takes `version:`, one of `STEPVersion.AP203`, `STEPVersion.AP214` (the default) or `STEPVersion.AP242`. `STLOutput` declares `resolution:` (default `0.1mm`), but the STL writer does not read it, so changing it does not change the written mesh. `ThreeMFOutput` takes `include_materials:` and `include_colors:`, both `true` by default.

**Display:** `DisplayOutput` takes `subject:` plus an optional `pane:` and `style:`. It targets a viewport pane and writes no file.

**One-off file:** `reify build bracket.ri -o bracket.step` writes one file whose suffix picks the format: `.step` or `.stp`, `.stl`, or `.3mf`. This mode does not use the Output occurrences.

Every export occurrence in use, plus a `DisplayStyle`: `examples/io_formats.ri`.

## Constants

`pi`, `e`, `g` (gravity), `c` (light speed), `boltzmann`, `avogadro`, `planck`

## Prelude (Auto-imported)

Point/vector constructors, basic geometry constructors, `pi`, `e`, `true`, `false`, primitive types, `Option`, `List`, `Set`, `Map`, `Range`.
